//! What a plan asks of the tree of a syntax.
//!
//! A syntax is read by the structure that the model holds for it, as any
//! structure is, and what it writes is then a tree of fields: a map, a list,
//! a text, a number, a constant ([`Sort`]). A description speaks of that tree
//! (`_io["key"]`, `_io[2]`), and the lowering writes each thing that it asks
//! as a decoder of the plan whose name starts with a space ([`is_own`]): no
//! description can write such a name, and nobody gives these functions. The
//! run answers them itself, here, from the fields that it recorded, so both
//! engines answer the same.
//!
//! A node is the place of its field among those of the run, a number as any
//! other of a plan. Each function but the first is handed a node, and then
//! the steps that lead from it to the node that it is about: a key for a
//! member of a map, a number for an element of a list. What is asked is
//! answered as bytes, which the plan then reads as it reads any stream:
//!
//! | name | handed | answer |
//! |---|---|---|
//! | [`ROOT`] | the structure that read the text | its node, 8 bytes |
//! | [`NODE`] | a node, steps | the node they lead to, 8 bytes |
//! | [`COUNT`] | a node, steps | how many keys or elements, 8 bytes |
//! | [`HAS`] | a node, steps, a key or a number | whether it is there, 1 byte |
//! | [`ITEMS`] | a node, steps | the nodes of the elements of a list, 8 bytes each |
//! | [`TEXT`] | a node, steps | the text of a leaf, what stands for something else undone |
//! | [`AS`] and a type | a node, steps | the value of a leaf, as that type is read |
//!
//! Numbers are little-endian. The stream of an answer says where the node
//! stands ([`Stream::read`](super::Stream::read)): the bytes of the text that
//! it was made of, in the file when the text is read there as it is.
//!
//! A key is any text that a function may be handed: one that the plan
//! writes, one that stands in the run ([`function`](super::function)), as a
//! field of the file or the text of another leaf, or one made of these.
//!
//! What is asked of a node that is not there, or that is of another sort,
//! is not answered, nor what is asked by a key that has no value: there is
//! no match where the answer is needed, and elsewhere what asked is left out
//! by name. Of several members of a map with the same key, the first is the
//! one that the key leads to, and the others are neither found nor counted: a
//! map has as many members as it has keys. Going through the members of a map
//! or the elements of a list takes steps of the run, one for each [`RUN_STEP`]
//! of them. Counting the members of a map takes one more for each of them,
//! and one for each [`RUN_STEP`] bytes of a key.

use std::borrow::Cow;
use std::collections::HashSet;
use std::ops::Range;

use super::function::{Arg, Each, Handed, SoFar, Trees};
use super::{RUN_STEP, Span};

/// What the names of these functions start with.
const OWN: &str = " ";

/// The node of the tree that a structure read.
pub const ROOT: &str = " tree";
/// The member of a map by its key, or the element of a list by its number.
pub const NODE: &str = " node";
/// How many keys a map has, or how many elements a list.
pub const COUNT: &str = " count";
/// Whether a map has a key, or a list an element of that number.
pub const HAS: &str = " has";
/// The nodes of the elements of a list.
pub const ITEMS: &str = " items";
/// The text of a leaf.
pub const TEXT: &str = " text";
/// The value of a leaf: the name of the type follows.
pub const AS: &str = " as ";

/// The types that a leaf may be asked as, with how many bytes each is
/// answered in.
pub const TYPES: [(&str, usize); 12] = [
    ("s1", 1),
    ("s2", 2),
    ("s4", 4),
    ("s8", 8),
    ("u1", 1),
    ("u2", 2),
    ("u4", 4),
    ("u8", 8),
    ("f4", 4),
    ("f8", 8),
    ("bool", 1),
    ("str", 0),
];

/// Whether a function is one that the run answers itself.
pub fn is_own(name: &str) -> bool {
    name.starts_with(OWN)
}

/// What a field is in the tree of a syntax.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sort {
    Map,
    List,
    Text,
    Number,
    Bool,
    Null,
}

/// What is answered, and the addresses of the node that it is about.
pub(super) struct Answer {
    pub(super) bytes: Vec<u8>,
    pub(super) from: Range<u64>,
}

/// Why nothing is answered.
pub(super) enum Unanswered {
    /// No step is left.
    Steps,
    /// Nothing tells what the fields of the run are.
    Told,
    /// The tree does not hold what is asked, in these words.
    Not(String),
}

type Answered<T> = Result<T, Unanswered>;

fn not<T>(why: impl Into<String>) -> Answered<T> {
    Err(Unanswered::Not(why.into()))
}

/// A key of a map.
#[derive(PartialEq, Eq, Hash)]
enum Key<'a> {
    Text(Cow<'a, [u8]>),
    /// One that has no value, as one that writes half of a character: it is
    /// no text that anyone asks for, and is as it is written.
    Nothing(&'a [u8]),
}

/// The tree, as the fields of a run.
struct Tree<'a> {
    run: SoFar<'a>,
    trees: &'a dyn Trees,
}

impl<'a> Tree<'a> {
    fn spans(&self) -> &'a [Span] {
        self.run.found.spans
    }

    /// The field at a place, and what it is in the tree.
    fn node(&self, at: i64) -> Answered<(usize, &'a Span, Sort)> {
        let index = usize::try_from(at).ok();
        let span = index.and_then(|index| Some((index, self.spans().get(index)?)));
        let known = span.and_then(|(index, span)| {
            let sort = self.trees.sort(span.field)?;
            (!span.is_open()).then_some((index, span, sort))
        });
        match known {
            Some(known) => Ok(known),
            None => not("no node of a tree stands there"),
        }
    }

    /// The places of what a node holds, in order: the elements of a list, or
    /// the keys and the values of a map, in turn.
    fn held(&self, index: usize, left: &mut u64) -> Answered<Vec<usize>> {
        let spans = self.spans();
        let end = spans[index].after(index, spans.len());
        if end > spans.len() {
            return not("no node of a tree stands there");
        }
        let (mut held, mut at) = (Vec::new(), index + 1);
        while at < end {
            held.push(at);
            at = spans[at].after(at, end);
        }
        take(left, held.len() as u64 / RUN_STEP)?;
        Ok(held)
    }

    /// The bytes of a field as they are written.
    fn written(&self, span: &Span) -> Answered<&'a [u8]> {
        match self.run.found.bytes(self.run.input, span) {
            Some(bytes) => Ok(bytes),
            None => not("no node of a tree stands there"),
        }
    }

    /// What a key of a map is asked by.
    fn key(&self, at: usize, left: &mut u64) -> Answered<Key<'a>> {
        let span = &self.spans()[at];
        let written = self.written(span)?;
        match (self.trees.sort(span.field), span.inside) {
            // What stands for something else is undone first.
            (Some(Sort::Text), 1..) => {
                let text = match self.worth(at, left) {
                    Ok(worth) => worth.root().as_str().map(|text| text.as_bytes().to_vec()),
                    Err(Unanswered::Not(_)) => None,
                    Err(why) => return Err(why),
                };
                Ok(text.map_or(Key::Nothing(written), |text| Key::Text(text.into())))
            }
            _ => Ok(Key::Text(written.into())),
        }
    }

    /// How many keys a map has, whose fields these are.
    fn keys(&self, held: &[usize], left: &mut u64) -> Answered<usize> {
        let mut known = HashSet::new();
        for pair in held.chunks_exact(2) {
            let long = self.written(&self.spans()[pair[0]])?.len();
            take(left, 1 + long as u64 / RUN_STEP)?;
            known.insert(self.key(pair[0], left)?);
        }
        Ok(known.len())
    }

    /// What a leaf is worth.
    fn worth(&self, at: usize, left: &mut u64) -> Answered<crate::contents::Contents<'a>> {
        take(left, 1)?;
        match self.trees.worth(self.run, at, left) {
            Some(Ok(worth)) => Ok(worth),
            Some(Err(why)) => not(why),
            None => Err(Unanswered::Steps),
        }
    }

    /// The member of a map or the element of a list.
    fn step(&self, node: i64, by: &Arg<'_>, left: &mut u64) -> Answered<Option<usize>> {
        let (index, _, sort) = self.node(node)?;
        let held = self.held(index, left)?;
        match (sort, by) {
            (Sort::Map, Arg::Str(key)) => {
                let key = Key::Text(key.as_bytes().into());
                for pair in held.chunks_exact(2) {
                    if self.key(pair[0], left)? == key {
                        return Ok(Some(pair[1]));
                    }
                }
                Ok(None)
            }
            (Sort::List, Arg::Int(number)) => {
                let place = usize::try_from(*number).ok();
                Ok(place.and_then(|place| held.get(place).copied()))
            }
            (_, Arg::Str(_)) => not("a key is asked of what is no map"),
            (_, Arg::Int(_)) => not("an element is asked of what is no list"),
            _ => not("neither a key nor the number of an element"),
        }
    }

    fn about(&self, at: usize) -> Range<u64> {
        let span = &self.spans()[at];
        span.start..span.end
    }
}

/// Takes steps, when there are as many left.
fn take(left: &mut u64, steps: u64) -> Answered<()> {
    match left.checked_sub(steps) {
        Some(rest) => {
            *left = rest;
            Ok(())
        }
        None => {
            *left = 0;
            Err(Unanswered::Steps)
        }
    }
}

/// An argument that is no structure.
fn plain<'a, 'h>(arg: Option<&'h Handed<'a>>) -> Answered<&'h Arg<'a>> {
    match arg {
        Some(Handed::Known(arg)) => Ok(arg),
        _ => not("not what such a function is handed"),
    }
}

/// The node that the arguments of a function lead to: the first is a node,
/// and each of the others a step from there.
fn led_to(tree: &Tree<'_>, args: &[Handed<'_>], left: &mut u64) -> Answered<i64> {
    let mut node = match plain(args.first())? {
        Arg::Int(node) => *node,
        _ => return not("not what such a function is handed"),
    };
    for by in &args[1..] {
        let by = plain(Some(by))?;
        node = match (tree.step(node, by, left)?, by) {
            (Some(found), _) => found as i64,
            (None, Arg::Str(key)) => return not(format!("no key {key:?}")),
            (None, Arg::Int(place)) => return not(format!("no element {place}")),
            (None, _) => return not("neither a key nor the number of an element"),
        };
    }
    Ok(node)
}

/// Answers what the function of this name asks of the tree, when it is one
/// of those that a run answers ([`is_own`]).
pub(super) fn asked(
    run: SoFar<'_>,
    trees: Option<&dyn Trees>,
    name: &str,
    args: &[Handed<'_>],
    left: &mut u64,
) -> Answered<Answer> {
    take(left, 1)?;
    let Some(trees) = trees else {
        return Err(Unanswered::Told);
    };
    let tree = Tree { run, trees };
    let number = |number: i64, at: usize| Answer {
        bytes: number.to_le_bytes().to_vec(),
        from: tree.about(at),
    };
    match name {
        ROOT => {
            let place = match args.first() {
                Some(Handed::Held { of, at, .. }) if (of.lists, of.each) == (0, Each::Tree) => {
                    usize::try_from(*at).ok().and_then(|at| at.checked_sub(1))
                }
                _ => return not("not what such a function is handed"),
            };
            let spans = tree.spans();
            let read = place.and_then(|place| Some((place, spans.get(place)?)));
            let Some((place, read)) = read.filter(|(_, read)| !read.is_open()) else {
                return not("no structure that read a tree stands there");
            };
            // A structure that is the one value that it holds is handed as
            // that value. Any other holds it as its first field, which
            // holds all the others.
            let root = match trees.sort(read.field) {
                Some(_) => place,
                None => {
                    let end = read.after(place, spans.len());
                    let (root, ..) = tree.node(place as i64 + 1)?;
                    if root >= end || spans[root].after(root, end) != end {
                        return not("no structure that read a tree stands there");
                    }
                    root
                }
            };
            Ok(number(root as i64, root))
        }
        NODE => {
            let (found, ..) = tree.node(led_to(&tree, args, left)?)?;
            Ok(number(found as i64, found))
        }
        HAS => {
            let Some((by, before)) = args.split_last().filter(|(_, before)| !before.is_empty())
            else {
                return not("not what such a function is handed");
            };
            let (node, by) = (led_to(&tree, before, left)?, plain(Some(by))?);
            let (index, _, sort) = tree.node(node)?;
            let has = match (sort, by) {
                (Sort::Map, Arg::Str(_)) | (Sort::List, Arg::Int(_)) => {
                    tree.step(node, by, left)?.is_some()
                }
                (_, Arg::Str(_) | Arg::Int(_)) => false,
                _ => return not("neither a key nor the number of an element"),
            };
            Ok(Answer {
                bytes: vec![u8::from(has)],
                from: tree.about(index),
            })
        }
        COUNT | ITEMS => {
            let (index, _, sort) = tree.node(led_to(&tree, args, left)?)?;
            let held = tree.held(index, left)?;
            match (name, sort) {
                (COUNT, Sort::Map) => {
                    let keys = tree.keys(&held, left)?;
                    Ok(number(keys as i64, index))
                }
                (COUNT, Sort::List) => Ok(number(held.len() as i64, index)),
                (COUNT, _) => not("neither a list nor a map"),
                (_, Sort::List) => {
                    let each = held.iter().flat_map(|at| (*at as i64).to_le_bytes());
                    Ok(Answer {
                        bytes: each.collect(),
                        from: tree.about(index),
                    })
                }
                _ => not("an element is asked of what is no list"),
            }
        }
        TEXT => leaf(&tree, led_to(&tree, args, left)?, "str", left),
        _ => match name.strip_prefix(AS) {
            Some(ty) if TYPES.iter().any(|(known, _)| *known == ty) => {
                leaf(&tree, led_to(&tree, args, left)?, ty, left)
            }
            _ => not("no such thing is asked of a tree"),
        },
    }
}

/// Whether these bytes write a whole number that is zero, with a minus.
fn is_minus_zero(written: &[u8]) -> bool {
    let digits = written.strip_prefix(b"-");
    digits.is_some_and(|digits| digits.iter().all(|digit| *digit == b'0'))
}

/// What a leaf is worth, as a type that is one of [`TYPES`] is read. It is
/// answered when the type holds it: a whole number as it is, a float as the
/// nearest that there is.
///
/// Which numbers are whole is said by how they are written, as the documents
/// of the syntaxes have it: a sign and digits, `-0` included, and not what has
/// a point or an exponent, be it `1.0` or `1e3`. JSON has an integer to which
/// a fraction and an exponent may be added (RFC 8259, section 6), and YAML
/// takes for a float what has either (1.2.2, sections 10.2.2 and 10.3.2).
fn leaf(tree: &Tree<'_>, node: i64, ty: &str, left: &mut u64) -> Answered<Answer> {
    let (index, span, sort) = tree.node(node)?;
    let is = |what: &str| match sort {
        Sort::Null => not("nothing is written there"),
        _ => not(format!("{what} is asked of what is none")),
    };
    let bytes = match (ty, sort) {
        ("str", Sort::Text) => {
            let worth = tree.worth(index, left)?;
            match worth.root().as_str() {
                Some(text) => text.as_bytes().to_vec(),
                None => return not("a text that has no value"),
            }
        }
        ("str", _) => return is("a text"),
        ("bool", Sort::Bool) => {
            let worth = tree.worth(index, left)?;
            match worth.root().as_bool() {
                Some(truth) => vec![u8::from(truth)],
                None => return not("a condition that has no value"),
            }
        }
        ("bool", _) => return is("a condition"),
        ("f4" | "f8", Sort::Number) => {
            let worth = tree.worth(index, left)?;
            match (worth.root().as_float(), ty) {
                (Some(float), "f4") => {
                    let single = float as f32;
                    // An infinite one may be written as such.
                    if single.is_infinite() && float.is_finite() {
                        return not(format!("{float:e} is more than `f4` holds"));
                    }
                    single.to_le_bytes().to_vec()
                }
                (Some(float), _) => float.to_le_bytes().to_vec(),
                (None, _) => return not("a number that has no value"),
            }
        }
        (_, Sort::Number) => {
            let worth = tree.worth(index, left)?;
            let whole = match worth.root().as_int() {
                Some(whole) => whole,
                // The data has it as a float, which keeps the minus.
                None if is_minus_zero(tree.written(span)?) => 0,
                None => return not("a whole number of 64 bits is asked of one that is none"),
            };
            let (signed, size) = (ty.starts_with('s'), ty[1..].parse::<u32>().unwrap_or(8));
            let bits = 8 * size;
            let (least, most) = match signed {
                true => (-(1i128 << (bits - 1)), (1i128 << (bits - 1)) - 1),
                false => (0, (1i128 << bits) - 1),
            };
            if whole < least || whole > most {
                return not(format!("{whole} is more than `{ty}` holds"));
            }
            // The low bytes of a number in two's complement are those of
            // every width.
            whole.to_le_bytes()[..size as usize].to_vec()
        }
        _ => return is("a number"),
    };
    Ok(Answer {
        bytes,
        from: tree.about(index),
    })
}
