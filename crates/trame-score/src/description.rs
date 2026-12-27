//! The bits of a description: a count over the model.
//!
//! Each thing that a description says is given the bits that telling it
//! among its alternatives takes, by the table below. No coder of
//! descriptions is written: [`Score::stored_bytes`](crate::Score::stored_bytes)
//! stands beside the count, the size of a real message, which holds the
//! names as well.
//!
//! # The lengths of a prefix code
//!
//! The count is the lengths of a prefix code over descriptions, where two
//! descriptions that differ by their names alone are one. What a
//! description is worth on files rests on it: a search chooses a
//! description after it has seen the files, and what it chose is paid by
//! the bits that tell it apart from every other one, so that `2^-bits` add
//! up to one at most over all descriptions.
//!
//! It holds because every part pays for its alternatives, and a decoder
//! that has read what comes before knows which alternatives there are:
//!
//! - one of the `K` variants of an enum of the model costs `log2 K`: the
//!   `K` variants share one;
//! - something that may be absent costs a bit, then itself; a list costs
//!   how many things it holds, then each; a whole number costs the code of
//!   Elias, a text its length and its bytes: each is a prefix code;
//! - a name is one of a set that the decoder has: the fields, instances
//!   and parameters of the types, whose counts it has read (they are paid
//!   where they stand, and a code with the same lengths puts them first),
//!   or the names that the language gives, which are a list of its own. A
//!   name that is of neither pays its letters;
//! - how many types there are is paid, and so is everything that changes
//!   what a type reads: its byte order, its bit order, its encoding,
//!   whether a type that is not found is bytes, and the values of the
//!   enums once an expression names a label or a `valid` is `in-enum`.
//!
//! The tests hold it part by part: for each thing that can be said in
//! many ways, the ways add up to one at most beside the description that
//! does not say it.
//!
//! | What is said | Bits |
//! |---|---|
//! | an identifier, the name of an enum on a field | 0 |
//! | an enum and its values, when no expression names a label and no `valid` is `in-enum` | 0 |
//! | else: how many enums each type has, how many values each enum has, and each value | as lists and whole numbers that may be negative |
//! | imports | 0 |
//! | how many types count, less one | `2 * floor(log2(n + 1)) + 1` |
//! | the byte order of a type, its bit order, its encoding | something that may be absent; an order is a bit, an order that a value chooses is its expression and its cases |
//! | whether a type that is not found is bytes | 1 |
//! | evidence | 0 |
//! | a type that nothing reaches from the first type | 0 |
//! | one of the `K` variants of an enum of the model | `log2 K` |
//! | something that may be absent, a truth | 1 |
//! | a whole number `n`, and how many things a list holds | `2 * floor(log2(n + 1)) + 1` |
//! | a whole number that may be negative | the same of its size, and 1 |
//! | a byte: of `contents`, a terminator, padding | 8 |
//! | a text: an encoding, a literal, the name of a routine | its length, and 8 for each byte |
//! | a float | 64 |
//! | a set of bytes | 256 |
//! | a type, by its name | `log2` of how many types count |
//! | a composite, by its hash | `log2` of how many descriptions the library has |
//! | a type parameter, by its name | `log2` of how many the first type declares |
//! | a name in an expression | `log2` of the fields, instances and parameters of the type it stands in, and 5 |
//! | a name after a dot, the name of a method | `log2 3`, and: `log2` of the fields, instances and parameters of all the types that count when it is one of them; `log2 16` when it is one that the language gives; else its text |
//! | the type of a cast, of a size, of a parameter | `log2 3`, and: a type by its name when it is one that counts; `log2` of the numbers of the language when it is one; else its text |
//! | joined streams | the list, the bytes of each, and which |
//! | a label of an enum in an expression | `log2` of the values of all the enums |
//! | a node of an expression | `log2 16`, and what the node holds |
//!
//! The 5 are the names that every type has: `_`, `_parent`, `_root`, `_io`
//! and `_index`. The types that count are the first type and those that it
//! reaches ([`Deps::reachable`]). A type is its parameters, its fields and
//! its instances; where it is nested says nothing, as its name.

use std::cell::Cell;
use std::collections::HashSet;

use trame_core::expr::Expr;
use trame_core::model::deps::Deps;
use trame_core::model::tree::Tree;
use trame_core::model::{
    Attr, Codec, Coding, Constant, Endian, Enum, Extent, InstanceBody, Layer, Level, Library,
    Meaning, Number, Own, Process, Quantity, Region, Relation, Repeat, Size, Terminator, Text,
    Type, Valid, ValueType, What,
};
use trame_core::prim::Prim;

use crate::code::length_bits;

/// The names that every type has.
const OWN_NAMES: usize = 5;

/// The names that the language gives after a dot, as its documentation
/// lists them: what a structure, a stream and a list have, and the methods
/// of the values.
const GIVEN: &[&str] = &[
    "_io",
    "_parent",
    "_root",
    "_sizeof",
    "eof",
    "first",
    "last",
    "length",
    "max",
    "min",
    "pos",
    "reverse",
    "size",
    "substring",
    "to_i",
    "to_s",
];

/// The bits of one among so many: none when there is no choice.
fn among(count: usize) -> f64 {
    (count.max(1) as f64).log2()
}

/// The bits of a whole number that is not negative.
fn whole(number: u64) -> f64 {
    length_bits(number)
}

/// The bits of how many things a list holds.
fn count<T>(list: &[T]) -> f64 {
    whole(list.len() as u64)
}

fn text(text: &str) -> f64 {
    whole(text.len() as u64) + 8.0 * text.len() as f64
}

/// The bits of something that may be absent.
fn option<T>(one: &Option<T>, cost: impl FnOnce(&T) -> f64) -> f64 {
    1.0 + one.as_ref().map_or(0.0, cost)
}

/// What is known where a type is counted: the bits of each kind of name.
struct Names<'a> {
    /// A name of the type.
    name: f64,
    /// A name of any type that counts.
    member: f64,
    /// A type.
    ty: f64,
    /// A description of the library.
    root: f64,
    /// A type parameter.
    type_param: f64,
    /// A label of an enum.
    label: f64,
    /// The names of the fields, instances and parameters of the types that
    /// count, and the names of these types.
    members: &'a HashSet<&'a str>,
    types: &'a HashSet<&'a str>,
    /// Whether something names a label of an enum, or the values of one.
    labelled: &'a Cell<bool>,
}

/// The bits of a description: see the table of the module.
pub fn description_bits(library: &Library) -> f64 {
    let tree = Tree::new(library);
    let Some(&first) = tree.roots().first() else {
        return 0.0;
    };
    let nodes = tree.nodes();
    let mut counted = Deps::of(&tree).reachable(first);
    if !counted.contains(&first) {
        counted.push(first);
    }
    let names = |ty: &Type| ty.seq.len() + ty.instances.len() + ty.params.len();
    let members: usize = counted.iter().map(|&ty| names(nodes[ty].ty)).sum();
    let labels = nodes.iter().flat_map(|node| &node.ty.enums);
    let labels: usize = labels.map(|one| one.values.len()).sum();
    let named = |ty: &Type| {
        let fields = ty.seq.iter().filter_map(|one| one.id.clone());
        let instances = ty.instances.iter().map(|one| one.id.clone());
        let params = ty.params.iter().map(|one| one.id.clone());
        fields
            .chain(instances)
            .chain(params)
            .collect::<Vec<String>>()
    };
    let member_names: Vec<String> = counted.iter().flat_map(|&ty| named(nodes[ty].ty)).collect();
    let member_names: HashSet<&str> = member_names.iter().map(String::as_str).collect();
    let type_names: HashSet<&str> = counted.iter().map(|&ty| nodes[ty].ty.id.as_str()).collect();
    let labelled = Cell::new(false);
    // How many types count: one at least.
    let mut bits = whole(counted.len() as u64 - 1);
    for &ty in &counted {
        let ty = nodes[ty].ty;
        let names = Names {
            name: among(names(ty) + OWN_NAMES),
            member: among(members),
            ty: among(counted.len()),
            root: among(library.roots.len()),
            type_param: among(nodes[first].ty.type_params.len()),
            label: among(labels),
            members: &member_names,
            types: &type_names,
            labelled: &labelled,
        };
        bits += names.ty(ty);
    }
    // The values of the enums change what is read once something names a
    // label, or the values that an enum has.
    if labelled.get() {
        let value = |(value, _): &(i128, String)| {
            whole(u64::try_from(value.unsigned_abs()).unwrap_or(u64::MAX)) + 1.0
        };
        let values = |one: &Enum| count(&one.values) + one.values.iter().map(value).sum::<f64>();
        for node in nodes {
            bits += count(&node.ty.enums) + node.ty.enums.iter().map(values).sum::<f64>();
        }
    }
    bits
}

impl Names<'_> {
    /// A name after a dot: one of the fields, instances and parameters of
    /// the types that count, one that the language gives, or its letters.
    fn member(&self, name: &str) -> f64 {
        among(3)
            + match name {
                _ if self.members.contains(name) => self.member,
                _ if GIVEN.contains(&name) => among(GIVEN.len()),
                _ => text(name),
            }
    }

    /// A type by its name: one of those that count, a number of the
    /// language, or its letters.
    fn named_type(&self, name: &str) -> f64 {
        among(3)
            + match name {
                _ if self.types.contains(name) => self.ty,
                _ if Prim::from_name(name).is_some() => among(Prim::ALL.len()),
                _ => text(name),
            }
    }

    /// What a type says of how all its fields are read.
    fn header(&self, ty: &Type) -> f64 {
        let endian = |endian: &Endian| {
            1.0 + match endian {
                Endian::Fixed(_) => 1.0,
                Endian::Switch(switch) => {
                    let cases = switch.cases.iter();
                    let cases = cases.map(|(key, _)| self.maybe(key) + 1.0);
                    self.expr(&switch.on) + count(&switch.cases) + cases.sum::<f64>()
                }
            }
        };
        option(&ty.endian, endian)
            + option(&ty.bit_endian, |_| 1.0)
            + option(&ty.encoding, |name| text(name))
            + 1.0
    }

    fn ty(&self, ty: &Type) -> f64 {
        let param = |ty: &Option<ValueType>| option(ty, |ty| self.value_type(ty));
        let params: f64 = ty.params.iter().map(|one| param(&one.ty)).sum();
        let seq: f64 = ty.seq.iter().map(|attr| self.attr(attr)).sum();
        let instance = |body: &InstanceBody| match body {
            InstanceBody::Value { value, cond, .. } => self.expr(value) + self.maybe(cond),
            InstanceBody::Read { pos, io, attr } => {
                self.maybe(pos) + self.maybe(io) + self.attr(attr)
            }
        };
        let instances = ty.instances.iter().map(|one| 1.0 + instance(&one.body));
        self.header(ty)
            + count(&ty.params)
            + params
            + count(&ty.type_params)
            + count(&ty.seq)
            + seq
            + count(&ty.instances)
            + instances.sum::<f64>()
    }

    fn maybe(&self, expr: &Option<Expr>) -> f64 {
        option(expr, |expr| self.expr(expr))
    }

    fn exprs(&self, list: &[Expr]) -> f64 {
        count(list) + list.iter().map(|one| self.expr(one)).sum::<f64>()
    }

    fn attr(&self, attr: &Attr) -> f64 {
        self.what(&attr.what)
            + option(&attr.extent, extent(self))
            + option(&attr.process, |process| self.process(process))
            + option(&attr.valid, |valid| self.valid(valid))
            + option(&attr.repeat, |repeat| self.repeat(repeat))
            + self.maybe(&attr.cond)
            + self.maybe(&attr.parent)
            + option(&attr.relation, |relation| self.relation(relation))
            + count(&attr.layers)
            + attr.layers.iter().map(|one| self.layer(one)).sum::<f64>()
            + option(&attr.means, meaning)
            + option(&attr.joined, |joined| {
                self.expr(&joined.of) + self.expr(&joined.each) + self.maybe(&joined.cond)
            })
    }

    fn what(&self, what: &What) -> f64 {
        let whats =
            |list: &[What]| count(list) + list.iter().map(|one| self.what(one)).sum::<f64>();
        among(11)
            + match what {
                What::Magic(bytes) => count(bytes) + 8.0 * bytes.len() as f64,
                What::Bytes | What::Opaque => 0.0,
                What::Str { encoding, .. } => option(encoding, |name| text(name)) + 1.0,
                What::Number(number) => 1.0 + number_bits(number),
                What::Bits { width, order } => whole(u64::from(*width)) + option(order, |_| 1.0),
                What::User { args, .. } => self.ty + self.exprs(args),
                What::Composite { args, types, .. } => self.root + self.exprs(args) + whats(types),
                What::TypeParam(_) => self.type_param,
                What::Switch(switch) => {
                    let case =
                        |(key, what): &(Option<Expr>, What)| self.maybe(key) + self.what(what);
                    self.expr(&switch.on)
                        + count(&switch.cases)
                        + switch.cases.iter().map(case).sum::<f64>()
                }
                What::Text(Text::Run { max, min, .. }) => {
                    2.0 + 256.0 + whole(*min) + option(max, |max| whole(*max))
                }
                What::Text(Text::Choice(attrs)) => {
                    2.0 + count(attrs) + attrs.iter().map(|one| self.attr(one)).sum::<f64>()
                }
                What::Text(Text::Ahead(what) | Text::Not(what)) => 2.0 + self.what(what),
            }
    }

    fn process(&self, process: &Process) -> f64 {
        among(5)
            + match process {
                Process::Xor(by) | Process::Rol(by) | Process::Ror(by) => self.expr(by),
                Process::Zlib => 0.0,
                Process::Custom { name, args } => text(name) + self.exprs(args),
            }
    }

    fn valid(&self, valid: &Valid) -> f64 {
        if valid.in_enum {
            self.labelled.set(true);
        }
        self.maybe(&valid.eq)
            + self.maybe(&valid.min)
            + self.maybe(&valid.max)
            + self.exprs(&valid.any_of)
            + self.maybe(&valid.expr)
            + 1.0
    }

    fn repeat(&self, repeat: &Repeat) -> f64 {
        2.0 + match repeat {
            Repeat::Times(by) | Repeat::Until(by) => self.expr(by),
            Repeat::ToEnd => 0.0,
            Repeat::Many { min } => whole(*min),
        }
    }

    fn relation(&self, relation: &Relation) -> f64 {
        let region = |region: &Region| {
            self.expr(&region.first) + self.expr(&region.last) + option(&region.decoded, codec)
        };
        let quantity = |one: &Quantity| {
            2.0 + match one {
                Quantity::Len(of) => region(of),
                Quantity::Count(of) | Quantity::Offset(of) => self.expr(of),
                // An algorithm is one of those that the codecs know: a byte.
                Quantity::Checksum {
                    region: of, own, ..
                } => {
                    let own_bits = |own: &Own| match own {
                        Own::Byte(_) => 1.0 + 8.0,
                        Own::LeftOut => 1.0,
                    };
                    8.0 + region(of) + option(own, own_bits)
                }
            }
        };
        count(&relation.of)
            + relation.of.iter().map(quantity).sum::<f64>()
            + self.expr(&relation.value)
            + self.maybe(&relation.cond)
            + option(&relation.base, |base| whole(u64::from(*base)))
    }

    fn layer(&self, layer: &Layer) -> f64 {
        let level = match &layer.level {
            Level::Exact(settings) => {
                let setting = settings.iter().map(|one| 3.0 + self.maybe(&one.value));
                count(settings) + setting.sum::<f64>()
            }
            Level::Tree | Level::Frozen => 0.0,
        };
        self.coding(&layer.codec) + among(3) + level
    }

    /// What a layer is decoded by: a codec, or one that a value chooses
    /// among cases, each of a codec or of none.
    fn coding(&self, coding: &Coding) -> f64 {
        1.0 + match coding {
            Coding::Fixed(one) => codec(one),
            Coding::Switch(choice) => {
                let case = |(key, one): &(Option<Expr>, Option<Codec>)| {
                    self.maybe(key) + option(one, codec)
                };
                self.expr(&choice.on)
                    + count(&choice.cases)
                    + choice.cases.iter().map(case).sum::<f64>()
            }
        }
    }

    fn expr(&self, expr: &Expr) -> f64 {
        let parts: f64 = expr.parts().into_iter().map(|part| self.expr(part)).sum();
        among(16)
            + parts
            + match expr {
                Expr::Int(number) => {
                    let size = u64::try_from(number.unsigned_abs()).unwrap_or(u64::MAX);
                    whole(size) + 1.0
                }
                Expr::Float(_) => 64.0,
                Expr::Str(literal) => text(literal),
                Expr::Bool(_) => 1.0,
                Expr::Name(_) => self.name,
                Expr::EnumLit { .. } => {
                    self.labelled.set(true);
                    self.label
                }
                Expr::Array(items) | Expr::Interp(items) => count(items),
                Expr::Unary(..) => among(3),
                Expr::Binary(..) => among(18),
                Expr::Ternary(..) | Expr::Index(..) => 0.0,
                Expr::Member(_, name) => self.member(name),
                Expr::Call(_, name, args) => self.member(name) + count(args),
                Expr::Cast(_, ty) => self.named_type(ty),
                Expr::SizeOf { ty, .. } => self.named_type(ty) + 1.0,
            }
    }
}

/// The bits of how far a field goes, for [`option`].
fn extent<'a>(names: &'a Names<'a>) -> impl FnOnce(&Extent) -> f64 + 'a {
    move |extent| {
        let ender = |_: &Terminator| 8.0 + 3.0;
        1.0 + match extent {
            Extent::Sized {
                size,
                terminator,
                pad_right,
            } => {
                let size = match size {
                    Size::Bytes(size) => names.expr(size),
                    Size::ToEnd => 0.0,
                };
                1.0 + size + option(terminator, ender) + option(pad_right, |_| 8.0)
            }
            Extent::Terminated(terminator) => ender(terminator),
        }
    }
}

fn number_bits(number: &Number) -> f64 {
    match number {
        Number::Exact(_) => among(Prim::ALL.len()),
        Number::Default { bytes, .. } => among(3) + whole(*bytes as u64),
    }
}

impl Names<'_> {
    fn value_type(&self, ty: &ValueType) -> f64 {
        among(10)
            + match ty {
                ValueType::Number(number) => 1.0 + number_bits(number),
                ValueType::Bits(width) => whole(u64::from(*width)),
                ValueType::Array(of) => self.value_type(of),
                // Which of the ten it is says it all.
                ValueType::Bool
                | ValueType::Str
                | ValueType::Bytes
                | ValueType::Struct
                | ValueType::Io
                | ValueType::Any => 0.0,
                // A type by its name, as free as the name of an enum on a field:
                // nothing is read with it.
                ValueType::User(name) => self.named_type(name.last().map_or("", |name| name)),
            }
    }
}

fn codec(codec: &Codec) -> f64 {
    // Each is named, so that one more does not compile until it is counted.
    among(11)
        + match codec {
            Codec::Base64(_) => 1.0,
            Codec::Hex
            | Codec::Zlib
            | Codec::Gzip
            | Codec::Deflate
            | Codec::Lz4
            | Codec::Lz4Block
            | Codec::Zstd
            | Codec::Snappy
            | Codec::Json
            | Codec::Yaml => 0.0,
        }
}

fn meaning(meaning: &Meaning) -> f64 {
    among(6)
        + match meaning {
            Meaning::Is(constant) => {
                among(5)
                    + match constant {
                        Constant::Bool(_) | Constant::Infinite { .. } => 1.0,
                        Constant::Str(literal) => text(literal),
                        Constant::Null | Constant::NotANumber => 0.0,
                    }
            }
            Meaning::Number { base } => whole(u64::from(*base)),
            Meaning::Text | Meaning::Char | Meaning::List | Meaning::Map => 0.0,
        }
}
