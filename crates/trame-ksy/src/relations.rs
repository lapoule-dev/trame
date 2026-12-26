//! What the value of a field is worth, said in a description by the key
//! `-relation`: one that Kaitai's own tools pass over, as all those that
//! start with `-`.
//!
//! ```yaml
//! seq:
//!   - id: len
//!     type: u4
//!     -relation: {len: body}
//!   - id: type
//!     size: 4
//!   - id: body
//!     size: len
//!   - id: crc
//!     type: u4
//!     -relation: {checksum: crc32, first: type, last: body}
//! ```
//!
//! What is measured is one of these:
//!
//! - `len: body`: how many bytes a field takes, or `len: {first: type, last:
//!   body}`, those from the start of one to the end of another;
//! - `count: entries`: how many elements a repeated field holds;
//! - `offset: body`: where a field starts, in the stream that holds it;
//! - `checksum: crc32`: the checksum of a field (`field: body`) or of all
//!   those from one to another (`first: type`, `last: body`), by one of the
//!   algorithms of [`Algorithm::ALL`]. With `self: 0` the region may hold the
//!   field of the checksum, whose bytes count for so many of this one, and
//!   with `self: skipped` they count for nothing. `checksum: unknown` is one
//!   that trame cannot work out: that is told, and what it is over is not
//!   changed.
//!
//! `decoded: deflate`, beside the ends of a region, measures what its bytes
//! decode to, by a codec of [`crate::layers`]. `_io` is a stream: from its
//! start, or to its end.
//!
//! Beside what is measured, `value` is the value of the field, in which
//! `_[0]` is what is measured: that is what it is when nothing says. `if`
//! says of which structures the relation is stated, and `base: 8` that the
//! field is a text, of digits in that base. A relation of several things
//! has a list of them, `of`: `{of: [{offset: end}, {offset: data}], value:
//! '_[0] - _[1]'}`. `_index` is the number of the field among the elements
//! of a repeated one, or else that of the structure that holds it.

use trame_core::model::check::{self, Step, Wrong};
use trame_core::model::deps::Place;
use trame_core::model::enrich::measured;
use trame_core::model::tree::Tree;
use trame_core::model::{Algorithm, Own, Quantity, Region, Relation};
use trame_core::typing;

use crate::import::{Res, byte, expression, integer, key_text, mapping, refuse, text};
use crate::layers;
use crate::yaml::Yaml;

pub mod table;

/// The key of a field that says its relation.
pub(crate) const KEY: &str = "-relation";

/// The keys that say one thing to measure.
const MEASURES: [&str; 9] = [
    "len", "count", "offset", "checksum", "field", "first", "last", "decoded", "self",
];

/// A relation, as the value of the key says it.
pub(crate) fn relation(node: &Yaml) -> Res<Relation> {
    let mut relation = Relation::worth(Vec::new(), measured(0));
    let mut alone = Vec::new();
    let mut value = None;
    for pair in mapping(node, "relation/not a mapping")? {
        let (key, given) = pair;
        match key_text(key, "relation")? {
            "of" => {
                let Yaml::Seq(all) = given else {
                    return refuse(given, "relation/of", "a list is expected");
                };
                relation.of = all.iter().map(one).collect::<Res<_>>()?;
            }
            "value" => value = Some(expression(given, "relation/value")?),
            "if" => relation.cond = Some(expression(given, "relation/if")?),
            "base" => {
                let base = integer(given, "relation/base")?;
                let base = u32::try_from(base);
                let base = base.ok().filter(|base| (2..=36).contains(base));
                let said = "a base is a number from 2 to 36";
                relation.base =
                    Some(base.map_or_else(|| refuse(given, "relation/base", said), Ok)?);
            }
            name if MEASURES.contains(&name) => alone.push(pair.clone()),
            name => return unknown(key, name),
        }
    }
    let listed = node.get("of").is_some();
    match (listed, alone.is_empty()) {
        (true, false) => {
            let said = "what is measured is in the list of `of` or beside it";
            return refuse(node, "relation/of", said);
        }
        (false, false) => relation.of = vec![quantity(node, &alone)?],
        _ => {}
    }
    relation.value = match (value, &relation.of[..]) {
        (Some(value), _) => value,
        (None, [_]) => measured(0),
        (None, _) => {
            let said = "one thing is measured, or a value says what is made of them";
            return refuse(node, "relation/value", said);
        }
    };
    Ok(relation)
}

fn unknown<T>(key: &Yaml, name: &str) -> Res<T> {
    refuse(key, format!("unknown key/relation: {name}"), "not known")
}

/// One of the things of a list.
fn one(node: &Yaml) -> Res<Quantity> {
    let pairs = mapping(node, "relation/not a mapping")?;
    for (key, _) in pairs {
        match key_text(key, "relation")? {
            name if MEASURES.contains(&name) => {}
            name => return unknown(key, name),
        }
    }
    quantity(node, pairs)
}

/// What these keys measure, each of which is one of [`MEASURES`].
fn quantity(node: &Yaml, pairs: &[(Yaml, Yaml)]) -> Res<Quantity> {
    let get = |name: &str| {
        let mut pairs = pairs.iter();
        Some(&pairs.find(|(key, _)| key.text() == Some(name))?.1)
    };
    let what: Vec<&str> = (MEASURES[..4].iter().copied())
        .filter(|name| get(name).is_some())
        .collect();
    let &[what] = &what[..] else {
        let said = "one of `len`, `count`, `offset` and `checksum` is expected";
        return refuse(node, "relation/what is measured", said);
    };
    let measured = get(what).unwrap_or(node);
    if what != "checksum" && pairs.len() != 1 {
        let said = format!("nothing goes beside `{what}` but what is made of it");
        return refuse(node, format!("relation/{what}"), said);
    }
    Ok(match what {
        "len" => Quantity::Len(match measured {
            Yaml::Map(ends) => {
                let known = |(key, _): &&(Yaml, Yaml)| {
                    let ends = ["field", "first", "last", "decoded"];
                    !key.word().is_some_and(|key| ends.contains(&key))
                };
                if let Some((key, _)) = ends.iter().find(known) {
                    return unknown(key, key_text(key, "relation")?);
                }
                region(measured, |name| measured.get(name))?
            }
            field => {
                let field = expression(field, "relation/len")?;
                Region::between(field.clone(), field)
            }
        }),
        "count" => Quantity::Count(expression(measured, "relation/count")?),
        "offset" => Quantity::Offset(expression(measured, "relation/offset")?),
        _ => Quantity::Checksum {
            algorithm: {
                let name = text(measured, "relation/checksum")?;
                let known = Algorithm::named(name);
                let said = || refuse(measured, "relation/checksum", format!("`{name}` is none"));
                known.map_or_else(said, Ok)?
            },
            region: region(node, get)?,
            own: match get("self") {
                None => None,
                Some(own) if own.word() == Some("skipped") => Some(Own::LeftOut),
                Some(own) => Some(Own::Byte(byte(own, "relation/self")?)),
            },
        },
    })
}

/// The region that `field`, or `first` and `last`, are the ends of.
fn region<'y>(node: &Yaml, get: impl Fn(&str) -> Option<&'y Yaml>) -> Res<Region> {
    let end = |end: &Yaml| expression(end, "relation/region");
    let (first, last) = match (get("field"), get("first"), get("last")) {
        (Some(field), None, None) => (end(field)?, end(field)?),
        (None, Some(first), Some(last)) => (end(first)?, end(last)?),
        _ => {
            let said = "a region is a `field`, or goes from `first` to `last`";
            return refuse(node, "relation/region", said);
        }
    };
    let codec = |node: &Yaml| layers::codec(node, "relation/decoded");
    Ok(Region {
        decoded: get("decoded").map(codec).transpose()?,
        ..Region::between(first, last)
    })
}

/// Something in a relation that cannot mean anything.
pub struct Fault {
    /// The description, by its index in the library.
    pub file: usize,
    /// The way of keys to it.
    pub at: Vec<typing::Step>,
    pub said: String,
}

impl Fault {
    /// Where it is, as a path of keys: `/types/header/seq/0/-relation`.
    pub fn path(&self) -> String {
        typing::path(&self.at)
    }
}

/// What cannot mean anything in the relations and in the layers of a
/// library.
pub fn faults(tree: &Tree) -> impl Iterator<Item = Fault> {
    let mut nodes = tree.nodes().iter();
    let mut found = match nodes.any(|node| node.ty.has_relation() || node.ty.has_layer()) {
        true => check::faults(tree),
        false => Vec::new(),
    };
    found.retain(|fault| {
        let mut inside = fault.inside.iter();
        inside.any(|step| matches!(step, Step::Relation | Step::Layer(_)))
    });
    found.into_iter().map(|fault| Fault {
        file: tree.nodes()[fault.ty].file,
        at: way(tree, &fault),
        said: said(&fault.wrong),
    })
}

/// The way of keys to the relation, or to the layer, that a fault is in.
fn way(tree: &Tree, fault: &check::Fault) -> Vec<typing::Step> {
    let node = &tree.nodes()[fault.ty];
    let layer = fault.inside.iter().find_map(|step| match step {
        Step::Layer(index) => Some(*index),
        _ => None,
    });
    let mut way = match layer {
        Some(index) => vec![typing::Step::Item(index), typing::Step::Key(layers::KEY)],
        None => vec![typing::Step::Key(KEY)],
    };
    way.extend(match fault.place {
        Some(Place::Seq(index)) => vec![typing::Step::Item(index), typing::Step::Key("seq")],
        Some(Place::Instance(index)) => {
            let name = node.ty.instances[index].id.clone();
            vec![typing::Step::Name(name), typing::Step::Key("instances")]
        }
        _ => Vec::new(),
    });
    let mut at = fault.ty;
    while let Some(parent) = tree.nodes()[at].parent {
        way.push(typing::Step::Name(tree.nodes()[at].ty.id.clone()));
        way.push(typing::Step::Key("types"));
        at = parent;
    }
    way.reverse();
    way
}

/// What is told of something wrong in a relation, or in a layer.
fn said(wrong: &Wrong) -> String {
    let said = match wrong {
        Wrong::NoField(name) => return format!("`{name}` is no field here"),
        Wrong::NotRead(name) => {
            return format!("`{name}` is computed, and takes no bytes");
        }
        Wrong::NotRepeated(name) => {
            return format!("`{name}` is not repeated: it has no elements");
        }
        Wrong::NotFollowed => "a field is named in a way that is not followed",
        Wrong::NoParent => "nothing is around this type",
        Wrong::NoIndex => "neither the field nor what holds it is repeated: it has no `_index`",
        Wrong::NotMeasured => "`_[i]` has the number of one of the things that are measured",
        Wrong::Underscore => "`_` stands for nothing here: `_[0]` is what is measured",
        Wrong::OwnValue => "the value uses the field that it is the value of",
        Wrong::NotWhole => {
            "the field holds no whole number, nor digits with a `base`, nor the bytes of a digest"
        }
        Wrong::Backwards => "the region ends before it starts",
        Wrong::Apart => "the two ends of the region are not in one run of bytes",
        Wrong::MidByte => "what is measured starts or ends inside a byte",
        Wrong::HoldsItself => {
            "the region holds the field itself: `self` says what its bytes count for"
        }
        Wrong::ForeignSetting(knob) => {
            return format!("this codec is not told `{}`", layers::told(*knob));
        }
        Wrong::SettingTwice(knob) => {
            return format!("`{}` is said twice", layers::told(*knob));
        }
        Wrong::SettingValue(knob) => {
            return format!("`{}` has no such value", layers::told(*knob));
        }
        Wrong::ChosenTree => "one codec of a choice gives a tree, where the others give bytes",
        other => return format!("{other:?}"),
    };
    said.into()
}
