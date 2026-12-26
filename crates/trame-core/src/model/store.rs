//! The stored form of a [`Library`]: bytes that hold all that the model
//! holds, read back exactly (brief, section 11.1).
//!
//! The first line is the version. Then come the descriptions, then the table
//! of who imports whom. All is written, in the order of the model: what the
//! content hash ([`super::hash`]) leaves out too. One byte says what comes,
//! whatever has a length is preceded by it, and numbers have one width (8
//! bytes, 16 for the values of an enum, 2 for a confidence), little endian.
//! A text is its length and its UTF-8. An expression is the text of its
//! storage form ([`crate::expr`]), which keeps a float to the bit.
//!
//! What concerns the type parameters of composites, and what a piece of a
//! text means, are written only where there are any, under tags of their
//! own: a structure without them takes no byte for them. So is it of a
//! description that may name types which it does not define: a tag of its
//! own says so, and nothing says the other.
//!
//! One library has one writing: [`parse`] accepts only what [`to_bytes`]
//! writes, so no two byte strings read as the same library.
//!
//! The bytes read are not trusted. Nothing is reserved from a length that
//! they give, and what nests is bounded: types by [`MAX_TYPE_DEPTH`], arrays
//! of value types by [`MAX_ARRAY_DEPTH`], text in one field by
//! [`MAX_TEXT_DEPTH`], types given to composites by [`MAX_TYPE_ARG_DEPTH`],
//! expressions by [`crate::expr::MAX_DEPTH`], and a case
//! of a switch is never a switch.
//!
//! Writing never fails. A model built by hand can hold what cannot be read
//! back: nesting beyond those bounds, a number the table of primitives does
//! not have, or an expression whose text reads as another tree (a float that
//! is not finite, a name that is no name). Its bytes are then refused by
//! [`parse`], never read as something else.
//!
//! Changing the writing makes what is stored unreadable: it takes a new
//! version line.

use std::fmt;

use super::enrich::{from_bitmap, to_bitmap};
use super::{
    Algorithm, Alphabet, Attr, Codec, Coding, Constant, Endian, Enum, Evidence, Extent, Instance,
    InstanceBody, Joined, Knob, Layer, Level, Library, Meaning, Number, Own, Param, Path, Process,
    Quantity, Region, Relation, Repeat, Setting, Size, Switch, Terminator, Text, Type, Valid,
    ValueType, What,
};
use crate::expr::{Expr, MAX_DEPTH, ParseError, parse_stored};
use crate::hash::Hash;
use crate::prim::{Kind, Order, Prim};

const VERSION: &[u8] = b"trame model 5\n";

/// What the version line starts with, whatever the version.
const FORM: &[u8] = b"trame model ";

/// The tag of a type whose description may name types that nothing defines.
/// It comes before the tag of the evidence, and is none of those.
const OPAQUE_TYPES: u8 = 3;

/// Before a codec that a value chooses, where the tag of a fixed one stands.
const CHOSEN_CODEC: u8 = 11;

/// How many types may be inside one another, the root of a description
/// included.
pub const MAX_TYPE_DEPTH: usize = 64;

/// How many arrays of arrays a value type may be.
pub const MAX_ARRAY_DEPTH: usize = 32;

/// How many [`Text`] nodes may be inside one another in one field.
pub const MAX_TEXT_DEPTH: usize = 32;

/// How many composites that are given types may be inside one another in one
/// field: a list of lists of numbers is two.
pub const MAX_TYPE_ARG_DEPTH: usize = 32;

/// Why bytes are not a stored library, and where in them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Error {
    pub at: usize,
    pub kind: ErrorKind,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ErrorKind {
    /// The bytes do not start as a stored library does.
    NotAModel,
    /// A stored library of a version that is not this one, as written.
    Version(String),
    /// The input ends in the middle of something.
    Truncated,
    /// There are bytes after the library.
    Trailing,
    /// A byte that says nothing where one says what comes.
    Tag { what: &'static str, tag: u8 },
    /// A list with nothing in it, where that is written another way.
    Empty(&'static str),
    /// A length, or a number of items, beyond what is left of the input.
    Length(u64),
    /// A text that is not UTF-8.
    Utf8,
    /// The text of an expression that does not read, or is too deep.
    Expr(ParseError),
    /// The text of an expression that reads, but is not how it is written.
    ExprWriting,
    /// Types, arrays, text or types given to composites nested beyond their
    /// bound, or a switch in a switch.
    Nesting(Nesting),
    /// A name that no number has.
    NumberName,
    /// A number of a kind and width that no primitive has in both orders.
    Number { kind: Kind, bytes: u64 },
    /// A confidence above [`Evidence::CERTAIN`].
    Confidence(u16),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Nesting {
    Types,
    Arrays,
    Texts,
    TypeArgs,
    Switches,
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match &self.kind {
            ErrorKind::NotAModel => f.write_str("not a stored model"),
            ErrorKind::Version(found) => {
                write!(f, "a stored model of version `{found}`, not 3")
            }
            ErrorKind::Truncated => f.write_str("the input is cut short"),
            ErrorKind::Trailing => f.write_str("bytes after the end"),
            ErrorKind::Tag { what, tag } => write!(f, "unknown tag {tag} for {what}"),
            ErrorKind::Empty(what) => write!(f, "no {what}, where some are said to be"),
            ErrorKind::Length(length) => {
                write!(f, "a length of {length}, beyond the input")
            }
            ErrorKind::Utf8 => f.write_str("text that is not UTF-8"),
            ErrorKind::Expr(error) => write!(f, "an expression: {error}"),
            ErrorKind::ExprWriting => f.write_str("an expression not written in its storage form"),
            ErrorKind::Nesting(Nesting::Types) => {
                write!(f, "types nested more than {MAX_TYPE_DEPTH} deep")
            }
            ErrorKind::Nesting(Nesting::Arrays) => {
                write!(f, "arrays nested more than {MAX_ARRAY_DEPTH} deep")
            }
            ErrorKind::Nesting(Nesting::Texts) => {
                write!(
                    f,
                    "text nested more than {MAX_TEXT_DEPTH} deep in one field"
                )
            }
            ErrorKind::Nesting(Nesting::TypeArgs) => {
                write!(
                    f,
                    "types given to composites nested more than {MAX_TYPE_ARG_DEPTH} deep in one field"
                )
            }
            ErrorKind::Nesting(Nesting::Switches) => f.write_str("a switch in a case of a switch"),
            ErrorKind::NumberName => f.write_str("a name no number has"),
            ErrorKind::Number { kind, bytes } => {
                write!(f, "no number of kind {kind:?} and {bytes} bytes")
            }
            ErrorKind::Confidence(of) => {
                write!(f, "a confidence of {of}, above {}", Evidence::CERTAIN)
            }
        }?;
        write!(f, ", at byte {}", self.at)
    }
}

impl std::error::Error for Error {}

/// The stored form of a library.
pub fn to_bytes(library: &Library) -> Vec<u8> {
    let Library { roots, imports } = library;
    let mut writer = Writer {
        out: VERSION.to_vec(),
        depth: 0,
        given: 0,
    };
    writer.list(roots, |writer, root| writer.ty(root, 1));
    writer.list(imports, |writer, of| {
        writer.list(of, |writer, &at| writer.count(at));
    });
    writer.out
}

/// The library that bytes hold.
pub fn parse(bytes: &[u8]) -> Result<Library, Error> {
    let mut reader = Reader {
        bytes,
        at: 0,
        depth: 0,
        given: 0,
    };
    reader.version()?;
    let roots = reader.list(|reader| reader.ty(1))?;
    let imports = reader.list(|reader| reader.list(Reader::index))?;
    if reader.at < bytes.len() {
        return reader.fail(ErrorKind::Trailing);
    }
    Ok(Library { roots, imports })
}

/// Whether a tree is no deeper than one that is read. It recurses over
/// nothing, so it is asked before anything that does.
fn shallow(expr: &Expr) -> bool {
    let mut todo = vec![(expr, 1)];
    while let Some((expr, depth)) = todo.pop() {
        if depth > MAX_DEPTH {
            return false;
        }
        let mut below = |expr| todo.push((expr, depth + 1));
        match expr {
            Expr::Int(_)
            | Expr::Float(_)
            | Expr::Str(_)
            | Expr::Bool(_)
            | Expr::Name(_)
            | Expr::EnumLit { .. }
            | Expr::SizeOf { .. } => {}
            Expr::Array(items) | Expr::Interp(items) => items.iter().for_each(below),
            Expr::Unary(_, a) | Expr::Member(a, _) | Expr::Cast(a, _) => below(a),
            Expr::Binary(_, a, b) | Expr::Index(a, b) => {
                below(a);
                below(b);
            }
            Expr::Ternary(a, b, c) => {
                below(a);
                below(b);
                below(c);
            }
            Expr::Call(base, _, args) => {
                below(base);
                args.iter().for_each(below);
            }
        }
    }
    true
}

struct Writer {
    out: Vec<u8>,
    /// How deep what is written is in the texts of its field.
    depth: usize,
    /// How deep, likewise, in the types given to composites.
    given: usize,
}

impl Writer {
    // Pieces.

    fn tag(&mut self, tag: u8) {
        self.out.push(tag);
    }

    fn flag(&mut self, flag: bool) {
        self.tag(u8::from(flag));
    }

    fn word(&mut self, word: u64) {
        self.out.extend_from_slice(&word.to_le_bytes());
    }

    fn count(&mut self, count: usize) {
        self.word(count as u64);
    }

    fn bytes(&mut self, bytes: &[u8]) {
        self.count(bytes.len());
        self.out.extend_from_slice(bytes);
    }

    fn text(&mut self, text: &str) {
        self.bytes(text.as_bytes());
    }

    fn option<T: ?Sized>(&mut self, value: Option<&T>, write: impl FnOnce(&mut Self, &T)) {
        match value {
            None => self.tag(0),
            Some(value) => {
                self.tag(1);
                write(self, value);
            }
        }
    }

    fn list<T>(&mut self, items: &[T], mut write: impl FnMut(&mut Self, &T)) {
        self.count(items.len());
        items.iter().for_each(|item| write(self, item));
    }

    fn path(&mut self, path: &Path) {
        self.list(path, |writer, part| writer.text(part));
    }

    /// The text of an expression, or nothing, which is no expression, when
    /// the text would not be read as this one.
    fn expr(&mut self, expr: &Expr) {
        let text = shallow(expr)
            .then(|| expr.to_string())
            .filter(|text| parse_stored(text).as_ref() == Ok(expr));
        self.text(text.as_deref().unwrap_or_default());
    }

    // The model. Each value is taken apart whole, so that what is added to
    // the model is not left out unseen.

    /// A type, `depth` deep. The types inside one at the bound are counted
    /// and not written: the count alone is refused.
    fn ty(&mut self, ty: &Type, depth: usize) {
        let Type {
            id,
            endian,
            bit_endian,
            encoding,
            imports,
            params,
            type_params,
            seq,
            instances,
            types,
            enums,
            opaque_types,
            evidence,
        } = ty;
        self.text(id);
        self.option(endian.as_ref(), Self::endian);
        self.option(bit_endian.as_ref(), |writer, order| writer.order(*order));
        self.option(encoding.as_deref(), Self::text);
        self.list(imports, |writer, import| writer.text(import));
        self.list(params, Self::param);
        self.list(seq, Self::attr);
        self.list(instances, Self::instance);
        self.count(types.len());
        if depth < MAX_TYPE_DEPTH {
            types.iter().for_each(|inner| self.ty(inner, depth + 1));
        }
        self.list(enums, Self::enumeration);
        // Before the tag of the evidence, a tag that says none of it.
        if !type_params.is_empty() {
            self.tag(2);
            self.list(type_params, |writer, name| writer.text(name));
        }
        if *opaque_types {
            self.tag(OPAQUE_TYPES);
        }
        self.option(evidence.as_ref(), Self::evidence);
    }

    fn evidence(&mut self, evidence: &Evidence) {
        let Evidence {
            support,
            cost,
            trials,
            confidence,
        } = *evidence;
        self.word(support);
        self.word(cost);
        self.word(trials);
        self.option(confidence.as_ref(), |writer, confidence| {
            writer.out.extend_from_slice(&confidence.to_le_bytes());
        });
    }

    fn endian(&mut self, endian: &Endian) {
        match endian {
            Endian::Fixed(order) => {
                self.tag(0);
                self.order(*order);
            }
            Endian::Switch(choice) => {
                self.tag(1);
                self.switch(choice, |writer, order| writer.order(*order));
            }
        }
    }

    fn order(&mut self, order: Order) {
        self.tag(match order {
            Order::Little => 0,
            Order::Big => 1,
        });
    }

    fn switch<T>(&mut self, choice: &Switch<T>, mut write: impl FnMut(&mut Self, &T)) {
        let Switch { on, cases } = choice;
        self.expr(on);
        self.list(cases, |writer, (key, case)| {
            writer.option(key.as_ref(), Self::expr);
            write(writer, case);
        });
    }

    fn param(&mut self, param: &Param) {
        let Param { id, ty, enum_name } = param;
        self.text(id);
        self.option(ty.as_ref(), Self::value_type);
        self.option(enum_name.as_ref(), Self::path);
    }

    fn value_type(&mut self, mut ty: &ValueType) {
        // Arrays of arrays go as deep as written: a loop.
        while let ValueType::Array(item) = ty {
            self.tag(9);
            ty = item;
        }
        match ty {
            ValueType::Number(number) => {
                self.tag(0);
                self.number(*number);
            }
            ValueType::Bits(width) => {
                self.tag(1);
                self.tag(*width);
            }
            ValueType::Bool => self.tag(2),
            ValueType::Str => self.tag(3),
            ValueType::Bytes => self.tag(4),
            ValueType::Struct => self.tag(5),
            ValueType::Io => self.tag(6),
            ValueType::Any => self.tag(7),
            ValueType::User(path) => {
                self.tag(8);
                self.path(path);
            }
            ValueType::Array(_) => unreachable!("taken off above"),
        }
    }

    /// A primitive by its name, which outlives its place in the table.
    fn number(&mut self, number: Number) {
        match number {
            Number::Exact(prim) => {
                self.tag(0);
                self.text(prim.name());
            }
            Number::Default { kind, bytes } => {
                self.tag(1);
                self.tag(match kind {
                    Kind::Unsigned => 0,
                    Kind::Signed => 1,
                    Kind::Float => 2,
                });
                self.count(bytes);
            }
        }
    }

    fn attr(&mut self, attr: &Attr) {
        let Attr {
            id,
            what,
            extent,
            process,
            enum_name,
            valid,
            repeat,
            cond,
            parent,
            relation,
            layers,
            joined,
            means,
            evidence,
        } = attr;
        // Before the tag of the name, tags that say none of it, in order.
        if let Some(means) = means {
            self.tag(2);
            self.meaning(means);
        }
        if let Some(joined) = joined {
            self.tag(3);
            self.joined(joined);
        }
        self.option(id.as_deref(), Self::text);
        self.what(what);
        self.option(extent.as_ref(), Self::extent);
        self.option(process.as_ref(), Self::process);
        self.option(enum_name.as_ref(), Self::path);
        self.option(valid.as_ref(), Self::valid);
        self.option(repeat.as_ref(), Self::repeat);
        self.option(cond.as_ref(), Self::expr);
        self.option(parent.as_ref(), Self::expr);
        self.option(relation.as_ref(), Self::relation);
        self.list(layers, Self::layer);
        self.option(evidence.as_ref(), Self::evidence);
    }

    fn what(&mut self, what: &What) {
        match what {
            What::Magic(fixed) => {
                self.tag(0);
                self.bytes(fixed);
            }
            What::Bytes => self.tag(1),
            What::Str {
                encoding,
                zero_ended,
            } => {
                self.tag(2);
                self.option(encoding.as_deref(), Self::text);
                self.flag(*zero_ended);
            }
            What::Number(number) => {
                self.tag(3);
                self.number(*number);
            }
            What::Bits { width, order } => {
                self.tag(4);
                self.tag(*width);
                self.option(order.as_ref(), |writer, order| writer.order(*order));
            }
            What::User { path, args } => {
                self.tag(5);
                self.path(path);
                self.list(args, Self::expr);
            }
            What::Switch(choice) => {
                self.tag(6);
                // A switch as a case is left at its tag, which is refused.
                self.switch(choice, |writer, case| match case {
                    What::Switch(_) => writer.tag(6),
                    case => writer.what(case),
                });
            }
            What::Opaque => self.tag(7),
            What::Composite { hash, args, types } if types.is_empty() => {
                self.tag(9);
                self.out.extend_from_slice(hash.bytes());
                self.list(args, Self::expr);
            }
            What::Composite { hash, args, types } => {
                self.tag(10);
                // Beyond the bound, it is left at its tag, which is refused.
                if self.given < MAX_TYPE_ARG_DEPTH {
                    self.given += 1;
                    self.out.extend_from_slice(hash.bytes());
                    self.list(args, Self::expr);
                    self.list(types, Self::what);
                    self.given -= 1;
                }
            }
            What::TypeParam(name) => {
                self.tag(11);
                self.text(name);
            }
            What::Text(text) => {
                self.tag(8);
                // Beyond the bound, it is left at its tag, which is refused.
                if self.depth < MAX_TEXT_DEPTH {
                    self.depth += 1;
                    self.content(text);
                    self.depth -= 1;
                }
            }
        }
    }

    fn content(&mut self, text: &Text) {
        match text {
            Text::Run { set, min, max } => {
                self.tag(0);
                self.out.extend_from_slice(&to_bitmap(*set));
                self.word(*min);
                self.option(max.as_ref(), |writer, max| writer.word(*max));
            }
            Text::Choice(alternatives) => {
                self.tag(1);
                self.list(alternatives, Self::attr);
            }
            Text::Ahead(what) => {
                self.tag(2);
                self.what(what);
            }
            Text::Not(what) => {
                self.tag(3);
                self.what(what);
            }
        }
    }

    fn extent(&mut self, extent: &Extent) {
        match extent {
            Extent::Sized {
                size,
                terminator,
                pad_right,
            } => {
                self.tag(0);
                match size {
                    Size::Bytes(length) => {
                        self.tag(0);
                        self.expr(length);
                    }
                    Size::ToEnd => self.tag(1),
                }
                self.option(terminator.as_ref(), Self::terminator);
                self.option(pad_right.as_ref(), |writer, pad| writer.tag(*pad));
            }
            Extent::Terminated(terminator) => {
                self.tag(1);
                self.terminator(terminator);
            }
        }
    }

    fn terminator(&mut self, terminator: &Terminator) {
        let Terminator {
            byte,
            include,
            consume,
            eos_error,
        } = *terminator;
        self.tag(byte);
        self.flag(include);
        self.flag(consume);
        self.flag(eos_error);
    }

    fn process(&mut self, process: &Process) {
        match process {
            Process::Xor(key) => {
                self.tag(0);
                self.expr(key);
            }
            Process::Rol(by) => {
                self.tag(1);
                self.expr(by);
            }
            Process::Ror(by) => {
                self.tag(2);
                self.expr(by);
            }
            Process::Zlib => self.tag(3),
            Process::Custom { name, args } => {
                self.tag(4);
                self.text(name);
                self.list(args, Self::expr);
            }
        }
    }

    fn valid(&mut self, valid: &Valid) {
        let Valid {
            eq,
            min,
            max,
            any_of,
            expr,
            in_enum,
        } = valid;
        self.option(eq.as_ref(), Self::expr);
        self.option(min.as_ref(), Self::expr);
        self.option(max.as_ref(), Self::expr);
        self.list(any_of, Self::expr);
        self.option(expr.as_ref(), Self::expr);
        self.flag(*in_enum);
    }

    fn repeat(&mut self, repeat: &Repeat) {
        match repeat {
            Repeat::Times(count) => {
                self.tag(0);
                self.expr(count);
            }
            Repeat::ToEnd => self.tag(1),
            Repeat::Until(ended) => {
                self.tag(2);
                self.expr(ended);
            }
            Repeat::Many { min } => {
                self.tag(3);
                self.word(*min);
            }
        }
    }

    fn joined(&mut self, joined: &Joined) {
        let Joined { of, each, cond } = joined;
        self.expr(of);
        self.expr(each);
        self.option(cond.as_ref(), Self::expr);
    }

    fn meaning(&mut self, meaning: &Meaning) {
        match meaning {
            Meaning::Is(constant) => {
                self.tag(0);
                self.constant(constant);
            }
            Meaning::Number { base } => {
                self.tag(1);
                self.word(u64::from(*base));
            }
            Meaning::Text => self.tag(2),
            Meaning::Char => self.tag(3),
            Meaning::List => self.tag(4),
            Meaning::Map => self.tag(5),
        }
    }

    fn constant(&mut self, constant: &Constant) {
        match constant {
            Constant::Null => self.tag(0),
            Constant::Bool(value) => {
                self.tag(1);
                self.flag(*value);
            }
            Constant::Str(text) => {
                self.tag(2);
                self.text(text);
            }
            Constant::Infinite { negative } => {
                self.tag(3);
                self.flag(*negative);
            }
            Constant::NotANumber => self.tag(4),
        }
    }

    fn relation(&mut self, relation: &Relation) {
        let Relation {
            of,
            value,
            cond,
            base,
            evidence,
        } = relation;
        self.list(of, Self::quantity);
        self.expr(value);
        self.option(cond.as_ref(), Self::expr);
        self.option(base.as_ref(), |out, base| out.word(u64::from(*base)));
        self.option(evidence.as_ref(), Self::evidence);
    }

    fn quantity(&mut self, quantity: &Quantity) {
        match quantity {
            Quantity::Len(region) => {
                self.tag(0);
                self.region(region);
            }
            Quantity::Count(of) => {
                self.tag(1);
                self.expr(of);
            }
            Quantity::Offset(of) => {
                self.tag(2);
                self.expr(of);
            }
            Quantity::Checksum {
                algorithm,
                region,
                own,
            } => {
                self.tag(3);
                self.tag(*algorithm as u8);
                self.region(region);
                self.option(own.as_ref(), |out, own| match own {
                    Own::Byte(byte) => {
                        out.tag(0);
                        out.tag(*byte);
                    }
                    Own::LeftOut => out.tag(1),
                });
            }
        }
    }

    fn layer(&mut self, layer: &Layer) {
        let Layer {
            codec,
            level,
            evidence,
        } = layer;
        self.coding(codec);
        match level {
            Level::Exact(settings) => {
                self.tag(0);
                self.list(settings, Self::setting);
            }
            Level::Tree => self.tag(1),
            Level::Frozen => self.tag(2),
        }
        self.option(evidence.as_ref(), Self::evidence);
    }

    /// A codec that is fixed is written as one was before any could be
    /// chosen: the tag of a choice is that of no codec.
    fn coding(&mut self, coding: &Coding) {
        match coding {
            Coding::Fixed(codec) => self.codec(*codec),
            Coding::Switch(choice) => {
                self.tag(CHOSEN_CODEC);
                self.switch(choice, |writer, codec| {
                    writer.option(codec.as_ref(), |writer, codec| writer.codec(*codec));
                });
            }
        }
    }

    fn codec(&mut self, codec: Codec) {
        self.tag(match codec {
            Codec::Base64(_) => 0,
            Codec::Hex => 1,
            Codec::Zlib => 2,
            Codec::Gzip => 3,
            Codec::Deflate => 4,
            Codec::Lz4 => 5,
            Codec::Zstd => 6,
            Codec::Json => 7,
            Codec::Yaml => 8,
            Codec::Snappy => 9,
            Codec::Lz4Block => 10,
        });
        if let Codec::Base64(alphabet) = codec {
            self.tag(match alphabet {
                Alphabet::Standard => 0,
                Alphabet::Url => 1,
            });
        }
    }

    fn setting(&mut self, setting: &Setting) {
        let Setting { knob, value } = setting;
        self.tag(match knob {
            Knob::Padding => 0,
            Knob::LineWidth => 1,
            Knob::LineEnd => 2,
            Knob::Upper => 3,
            Knob::Effort => 4,
            Knob::Window => 5,
            Knob::Memory => 6,
            Knob::Strategy => 7,
        });
        self.option(value.as_ref(), Self::expr);
    }

    fn region(&mut self, region: &Region) {
        let Region {
            first,
            last,
            decoded,
        } = region;
        self.expr(first);
        self.expr(last);
        self.option(decoded.as_ref(), |out, codec| out.codec(*codec));
    }

    fn instance(&mut self, instance: &Instance) {
        let Instance { id, body } = instance;
        self.text(id);
        match body {
            InstanceBody::Value {
                value,
                enum_name,
                cond,
                evidence,
            } => {
                self.tag(0);
                self.expr(value);
                self.option(enum_name.as_ref(), Self::path);
                self.option(cond.as_ref(), Self::expr);
                self.option(evidence.as_ref(), Self::evidence);
            }
            InstanceBody::Read { pos, io, attr } => {
                self.tag(1);
                self.option(pos.as_ref(), Self::expr);
                self.option(io.as_ref(), Self::expr);
                self.attr(attr);
            }
        }
    }

    fn enumeration(&mut self, of: &Enum) {
        let Enum { id, values } = of;
        self.text(id);
        self.list(values, |writer, (value, label)| {
            writer.out.extend_from_slice(&value.to_le_bytes());
            writer.text(label);
        });
    }
}

struct Reader<'a> {
    bytes: &'a [u8],
    at: usize,
    /// How deep what is read is in the texts of its field.
    depth: usize,
    /// How deep, likewise, in the types given to composites.
    given: usize,
}

impl<'a> Reader<'a> {
    // Pieces.

    fn fail<T>(&self, kind: ErrorKind) -> Result<T, Error> {
        Err(Error { at: self.at, kind })
    }

    fn version(&mut self) -> Result<(), Error> {
        if self.bytes.starts_with(VERSION) {
            self.at = VERSION.len();
            return Ok(());
        }
        if VERSION.starts_with(self.bytes) {
            self.at = self.bytes.len();
            return self.fail(ErrorKind::Truncated);
        }
        match self.bytes.strip_prefix(FORM) {
            Some(rest) => {
                // No more of it than a version could be.
                let line = rest.split(|&byte| byte == b'\n').next().unwrap_or_default();
                let found = String::from_utf8_lossy(&line[..line.len().min(16)]);
                self.fail(ErrorKind::Version(found.into_owned()))
            }
            None => self.fail(ErrorKind::NotAModel),
        }
    }

    fn take(&mut self, length: usize) -> Result<&'a [u8], Error> {
        let rest = &self.bytes[self.at..];
        let Some(taken) = rest.get(..length) else {
            return self.fail(ErrorKind::Truncated);
        };
        self.at += length;
        Ok(taken)
    }

    fn array<const N: usize>(&mut self) -> Result<[u8; N], Error> {
        let taken = self.take(N)?;
        Ok(taken.try_into().expect("as many as asked"))
    }

    fn byte(&mut self) -> Result<u8, Error> {
        let [byte] = self.array()?;
        Ok(byte)
    }

    /// The error of the tag just read.
    fn unknown<T>(&self, what: &'static str, tag: u8) -> Result<T, Error> {
        Err(Error {
            at: self.at - 1,
            kind: ErrorKind::Tag { what, tag },
        })
    }

    fn flag(&mut self) -> Result<bool, Error> {
        match self.byte()? {
            0 => Ok(false),
            1 => Ok(true),
            tag => self.unknown("a flag", tag),
        }
    }

    fn word(&mut self) -> Result<u64, Error> {
        Ok(u64::from_le_bytes(self.array()?))
    }

    /// A place in the table of descriptions.
    fn index(&mut self) -> Result<usize, Error> {
        let at = self.at;
        let word = self.word()?;
        usize::try_from(word).map_err(|_| Error {
            at,
            kind: ErrorKind::Length(word),
        })
    }

    /// A length or a number of items. Each item takes a byte or more, so
    /// there are no more of them than bytes left.
    fn length(&mut self) -> Result<usize, Error> {
        let at = self.at;
        let word = self.word()?;
        match usize::try_from(word) {
            Ok(length) if length <= self.bytes.len() - self.at => Ok(length),
            _ => Err(Error {
                at,
                kind: ErrorKind::Length(word),
            }),
        }
    }

    fn bytes(&mut self) -> Result<&'a [u8], Error> {
        let length = self.length()?;
        self.take(length)
    }

    fn str(&mut self) -> Result<&'a str, Error> {
        let bytes = self.bytes()?;
        std::str::from_utf8(bytes).map_err(|error| Error {
            at: self.at - bytes.len() + error.valid_up_to(),
            kind: ErrorKind::Utf8,
        })
    }

    fn text(&mut self) -> Result<String, Error> {
        Ok(self.str()?.to_string())
    }

    fn option<T>(
        &mut self,
        read: impl FnOnce(&mut Self) -> Result<T, Error>,
    ) -> Result<Option<T>, Error> {
        match self.byte()? {
            0 => Ok(None),
            1 => read(self).map(Some),
            tag => self.unknown("what may be absent", tag),
        }
    }

    /// Room is made as the items are read, never from their number.
    fn list<T>(
        &mut self,
        mut read: impl FnMut(&mut Self) -> Result<T, Error>,
    ) -> Result<Vec<T>, Error> {
        let count = self.length()?;
        let mut items = Vec::new();
        for _ in 0..count {
            items.push(read(self)?);
        }
        Ok(items)
    }

    fn path(&mut self) -> Result<Path, Error> {
        self.list(Self::text)
    }

    fn expr(&mut self) -> Result<Expr, Error> {
        let text = self.str()?;
        let at = self.at - text.len();
        let failed = |kind| Error { at, kind };
        let expr = parse_stored(text).map_err(|error| failed(ErrorKind::Expr(error)))?;
        if expr.to_string() != text {
            return Err(failed(ErrorKind::ExprWriting));
        }
        Ok(expr)
    }

    // The model.

    fn ty(&mut self, depth: usize) -> Result<Type, Error> {
        Ok(Type {
            id: self.text()?,
            endian: self.option(Self::endian)?,
            bit_endian: self.option(Self::order)?,
            encoding: self.option(Self::text)?,
            imports: self.list(Self::text)?,
            params: self.list(Self::param)?,
            seq: self.list(Self::attr)?,
            instances: self.list(Self::instance)?,
            types: self.types(depth)?,
            enums: self.list(Self::enumeration)?,
            type_params: self.type_params()?,
            opaque_types: self.opaque_types(),
            evidence: self.option(Self::evidence)?,
        })
    }

    /// Whether the tag of opaque types is there. If it is not, what is
    /// there is left for what comes next.
    fn opaque_types(&mut self) -> bool {
        let there = self.bytes.get(self.at) == Some(&OPAQUE_TYPES);
        self.at += usize::from(there);
        there
    }

    /// The names of the type parameters, when their tag is there. If it is
    /// not, what is there is left for what comes next.
    fn type_params(&mut self) -> Result<Vec<String>, Error> {
        if self.bytes.get(self.at) != Some(&2) {
            return Ok(Vec::new());
        }
        self.at += 1;
        self.some("type parameters", Self::text)
    }

    /// A list written only when it holds something.
    fn some<T>(
        &mut self,
        what: &'static str,
        read: impl FnMut(&mut Self) -> Result<T, Error>,
    ) -> Result<Vec<T>, Error> {
        let at = self.at;
        let items = self.list(read)?;
        let kind = ErrorKind::Empty(what);
        (!items.is_empty())
            .then_some(items)
            .ok_or(Error { at, kind })
    }

    fn evidence(&mut self) -> Result<Evidence, Error> {
        Ok(Evidence {
            support: self.word()?,
            cost: self.word()?,
            trials: self.word()?,
            confidence: self.option(|reader| {
                let at = reader.at;
                let of = u16::from_le_bytes(reader.array()?);
                let kind = ErrorKind::Confidence(of);
                let possible = of <= Evidence::CERTAIN;
                possible.then_some(of).ok_or(Error { at, kind })
            })?,
        })
    }

    /// The types inside one that is `depth` deep. At the bound there may be
    /// none: their number is refused before it is taken for a length.
    fn types(&mut self, depth: usize) -> Result<Vec<Type>, Error> {
        if depth >= MAX_TYPE_DEPTH {
            let at = self.at;
            return match self.word()? {
                0 => Ok(Vec::new()),
                _ => Err(Error {
                    at,
                    kind: ErrorKind::Nesting(Nesting::Types),
                }),
            };
        }
        self.list(|reader| reader.ty(depth + 1))
    }

    fn endian(&mut self) -> Result<Endian, Error> {
        match self.byte()? {
            0 => Ok(Endian::Fixed(self.order()?)),
            1 => Ok(Endian::Switch(self.switch(Self::order)?)),
            tag => self.unknown("a byte order", tag),
        }
    }

    fn order(&mut self) -> Result<Order, Error> {
        match self.byte()? {
            0 => Ok(Order::Little),
            1 => Ok(Order::Big),
            tag => self.unknown("an order", tag),
        }
    }

    fn switch<T>(
        &mut self,
        mut case: impl FnMut(&mut Self) -> Result<T, Error>,
    ) -> Result<Switch<T>, Error> {
        Ok(Switch {
            on: self.expr()?,
            cases: self.list(|reader| Ok((reader.option(Self::expr)?, case(reader)?)))?,
        })
    }

    fn param(&mut self) -> Result<Param, Error> {
        Ok(Param {
            id: self.text()?,
            ty: self.option(Self::value_type)?,
            enum_name: self.option(Self::path)?,
        })
    }

    fn value_type(&mut self) -> Result<ValueType, Error> {
        let mut arrays = 0;
        let mut tag = self.byte()?;
        while tag == 9 {
            if arrays == MAX_ARRAY_DEPTH {
                self.at -= 1;
                return self.fail(ErrorKind::Nesting(Nesting::Arrays));
            }
            arrays += 1;
            tag = self.byte()?;
        }
        let mut ty = match tag {
            0 => ValueType::Number(self.number()?),
            1 => ValueType::Bits(self.byte()?),
            2 => ValueType::Bool,
            3 => ValueType::Str,
            4 => ValueType::Bytes,
            5 => ValueType::Struct,
            6 => ValueType::Io,
            7 => ValueType::Any,
            8 => ValueType::User(self.path()?),
            tag => return self.unknown("a type of value", tag),
        };
        for _ in 0..arrays {
            ty = ValueType::Array(Box::new(ty));
        }
        Ok(ty)
    }

    fn number(&mut self) -> Result<Number, Error> {
        match self.byte()? {
            0 => {
                let at = self.at;
                let name = self.str()?;
                let kind = ErrorKind::NumberName;
                let prim = Prim::from_name(name).ok_or(Error { at, kind })?;
                Ok(Number::Exact(prim))
            }
            1 => {
                let kind = match self.byte()? {
                    0 => Kind::Unsigned,
                    1 => Kind::Signed,
                    2 => Kind::Float,
                    tag => return self.unknown("a kind of number", tag),
                };
                let at = self.at;
                let bytes = self.word()?;
                // Whichever order the type gives, there is such a number.
                let has = |order| {
                    Prim::ALL.iter().any(|prim| {
                        (prim.kind(), prim.size() as u64, prim.order())
                            == (kind, bytes, Some(order))
                    })
                };
                match usize::try_from(bytes) {
                    Ok(width) if has(Order::Little) && has(Order::Big) => {
                        Ok(Number::Default { kind, bytes: width })
                    }
                    _ => Err(Error {
                        at,
                        kind: ErrorKind::Number { kind, bytes },
                    }),
                }
            }
            tag => self.unknown("a number", tag),
        }
    }

    fn attr(&mut self) -> Result<Attr, Error> {
        Ok(Attr {
            means: self.means()?,
            joined: self.joined()?,
            id: self.option(Self::text)?,
            what: self.what(false)?,
            extent: self.option(Self::extent)?,
            process: self.option(Self::process)?,
            enum_name: self.option(Self::path)?,
            valid: self.option(Self::valid)?,
            repeat: self.option(Self::repeat)?,
            cond: self.option(Self::expr)?,
            parent: self.option(Self::expr)?,
            relation: self.option(Self::relation)?,
            layers: self.list(Self::layer)?,
            evidence: self.option(Self::evidence)?,
        })
    }

    /// Whether a tag is there, which is then passed. If it is not, what is
    /// there is left for what comes next.
    fn tagged(&mut self, tag: u8) -> bool {
        let there = self.bytes.get(self.at) == Some(&tag);
        self.at += usize::from(there);
        there
    }

    /// The bytes of several elements that are read as one stream, when their
    /// tag is there.
    fn joined(&mut self) -> Result<Option<Joined>, Error> {
        if !self.tagged(3) {
            return Ok(None);
        }
        Ok(Some(Joined {
            of: self.expr()?,
            each: self.expr()?,
            cond: self.option(Self::expr)?,
        }))
    }

    /// What a piece of a text is worth, when its tag is there.
    fn means(&mut self) -> Result<Option<Meaning>, Error> {
        if !self.tagged(2) {
            return Ok(None);
        }
        Ok(Some(match self.byte()? {
            0 => Meaning::Is(self.constant()?),
            1 => Meaning::Number { base: self.base()? },
            2 => Meaning::Text,
            3 => Meaning::Char,
            4 => Meaning::List,
            5 => Meaning::Map,
            tag => return self.unknown("a meaning", tag),
        }))
    }

    fn constant(&mut self) -> Result<Constant, Error> {
        Ok(match self.byte()? {
            0 => Constant::Null,
            1 => Constant::Bool(self.flag()?),
            2 => Constant::Str(self.text()?),
            3 => Constant::Infinite {
                negative: self.flag()?,
            },
            4 => Constant::NotANumber,
            tag => return self.unknown("a constant", tag),
        })
    }

    /// What a field holds; `case` when it is a case of a switch.
    fn what(&mut self, case: bool) -> Result<What, Error> {
        Ok(match self.byte()? {
            0 => What::Magic(self.bytes()?.to_vec()),
            1 => What::Bytes,
            2 => What::Str {
                encoding: self.option(Self::text)?,
                zero_ended: self.flag()?,
            },
            3 => What::Number(self.number()?),
            4 => What::Bits {
                width: self.byte()?,
                order: self.option(Self::order)?,
            },
            5 => What::User {
                path: self.path()?,
                args: self.list(Self::expr)?,
            },
            6 if case => {
                self.at -= 1;
                return self.fail(ErrorKind::Nesting(Nesting::Switches));
            }
            6 => What::Switch(self.switch(|reader| reader.what(true))?),
            7 => What::Opaque,
            8 if self.depth == MAX_TEXT_DEPTH => {
                self.at -= 1;
                return self.fail(ErrorKind::Nesting(Nesting::Texts));
            }
            8 => {
                self.depth += 1;
                let text = self.content()?;
                self.depth -= 1;
                What::Text(text)
            }
            9 => What::Composite {
                hash: Hash::from_bytes(self.array()?),
                args: self.list(Self::expr)?,
                types: Vec::new(),
            },
            10 if self.given == MAX_TYPE_ARG_DEPTH => {
                self.at -= 1;
                return self.fail(ErrorKind::Nesting(Nesting::TypeArgs));
            }
            10 => {
                self.given += 1;
                let hash = Hash::from_bytes(self.array()?);
                let args = self.list(Self::expr)?;
                let types = self.some("type arguments", |reader| reader.what(false))?;
                self.given -= 1;
                What::Composite { hash, args, types }
            }
            11 => What::TypeParam(self.text()?),
            tag => return self.unknown("what a field holds", tag),
        })
    }

    fn content(&mut self) -> Result<Text, Error> {
        Ok(match self.byte()? {
            0 => Text::Run {
                set: from_bitmap(self.array()?),
                min: self.word()?,
                max: self.option(Self::word)?,
            },
            1 => Text::Choice(self.list(Self::attr)?),
            2 => Text::Ahead(Box::new(self.what(false)?)),
            3 => Text::Not(Box::new(self.what(false)?)),
            tag => return self.unknown("a text", tag),
        })
    }

    fn extent(&mut self) -> Result<Extent, Error> {
        match self.byte()? {
            0 => Ok(Extent::Sized {
                size: match self.byte()? {
                    0 => Size::Bytes(self.expr()?),
                    1 => Size::ToEnd,
                    tag => return self.unknown("a size", tag),
                },
                terminator: self.option(Self::terminator)?,
                pad_right: self.option(Self::byte)?,
            }),
            1 => Ok(Extent::Terminated(self.terminator()?)),
            tag => self.unknown("an extent", tag),
        }
    }

    fn terminator(&mut self) -> Result<Terminator, Error> {
        Ok(Terminator {
            byte: self.byte()?,
            include: self.flag()?,
            consume: self.flag()?,
            eos_error: self.flag()?,
        })
    }

    fn process(&mut self) -> Result<Process, Error> {
        Ok(match self.byte()? {
            0 => Process::Xor(self.expr()?),
            1 => Process::Rol(self.expr()?),
            2 => Process::Ror(self.expr()?),
            3 => Process::Zlib,
            4 => Process::Custom {
                name: self.text()?,
                args: self.list(Self::expr)?,
            },
            tag => return self.unknown("a process", tag),
        })
    }

    fn valid(&mut self) -> Result<Valid, Error> {
        Ok(Valid {
            eq: self.option(Self::expr)?,
            min: self.option(Self::expr)?,
            max: self.option(Self::expr)?,
            any_of: self.list(Self::expr)?,
            expr: self.option(Self::expr)?,
            in_enum: self.flag()?,
        })
    }

    fn repeat(&mut self) -> Result<Repeat, Error> {
        match self.byte()? {
            0 => Ok(Repeat::Times(self.expr()?)),
            1 => Ok(Repeat::ToEnd),
            2 => Ok(Repeat::Until(self.expr()?)),
            3 => Ok(Repeat::Many { min: self.word()? }),
            tag => self.unknown("a repetition", tag),
        }
    }

    fn relation(&mut self) -> Result<Relation, Error> {
        Ok(Relation {
            of: self.list(Self::quantity)?,
            value: self.expr()?,
            cond: self.option(Self::expr)?,
            base: self.option(Self::base)?,
            evidence: self.option(Self::evidence)?,
        })
    }

    fn quantity(&mut self) -> Result<Quantity, Error> {
        Ok(match self.byte()? {
            0 => Quantity::Len(self.region()?),
            1 => Quantity::Count(self.expr()?),
            2 => Quantity::Offset(self.expr()?),
            3 => Quantity::Checksum {
                algorithm: match self.byte()? {
                    tag if let Some(algorithm) = Algorithm::numbered(tag) => algorithm,
                    tag => return self.unknown("a checksum", tag),
                },
                region: self.region()?,
                own: self.option(|from| match from.byte()? {
                    0 => Ok(Own::Byte(from.byte()?)),
                    1 => Ok(Own::LeftOut),
                    tag => from.unknown("what a checksum takes for its field", tag),
                })?,
            },
            tag => return self.unknown("a quantity", tag),
        })
    }

    /// The base of the digits of a number.
    fn base(&mut self) -> Result<u32, Error> {
        let at = self.at;
        let base = self.word()?;
        u32::try_from(base).map_err(|_| Error {
            at,
            kind: ErrorKind::Length(base),
        })
    }

    fn coding(&mut self) -> Result<Coding, Error> {
        Ok(match self.byte()? {
            CHOSEN_CODEC => Coding::Switch(self.switch(|reader| reader.option(Self::codec))?),
            tag => Coding::Fixed(self.codec_of(tag)?),
        })
    }

    fn codec(&mut self) -> Result<Codec, Error> {
        let tag = self.byte()?;
        self.codec_of(tag)
    }

    fn codec_of(&mut self, tag: u8) -> Result<Codec, Error> {
        Ok(match tag {
            0 => Codec::Base64(match self.byte()? {
                0 => Alphabet::Standard,
                1 => Alphabet::Url,
                tag => return self.unknown("an alphabet", tag),
            }),
            1 => Codec::Hex,
            2 => Codec::Zlib,
            3 => Codec::Gzip,
            4 => Codec::Deflate,
            5 => Codec::Lz4,
            6 => Codec::Zstd,
            7 => Codec::Json,
            8 => Codec::Yaml,
            9 => Codec::Snappy,
            10 => Codec::Lz4Block,
            tag => return self.unknown("a codec", tag),
        })
    }

    fn layer(&mut self) -> Result<Layer, Error> {
        Ok(Layer {
            codec: self.coding()?,
            level: match self.byte()? {
                0 => Level::Exact(self.list(Self::setting)?),
                1 => Level::Tree,
                2 => Level::Frozen,
                tag => return self.unknown("a level of round trip", tag),
            },
            evidence: self.option(Self::evidence)?,
        })
    }

    fn setting(&mut self) -> Result<Setting, Error> {
        Ok(Setting {
            knob: match self.byte()? {
                0 => Knob::Padding,
                1 => Knob::LineWidth,
                2 => Knob::LineEnd,
                3 => Knob::Upper,
                4 => Knob::Effort,
                5 => Knob::Window,
                6 => Knob::Memory,
                7 => Knob::Strategy,
                tag => return self.unknown("a setting", tag),
            },
            value: self.option(Self::expr)?,
        })
    }

    fn region(&mut self) -> Result<Region, Error> {
        Ok(Region {
            first: self.expr()?,
            last: self.expr()?,
            decoded: self.option(Self::codec)?,
        })
    }

    fn instance(&mut self) -> Result<Instance, Error> {
        Ok(Instance {
            id: self.text()?,
            body: match self.byte()? {
                0 => InstanceBody::Value {
                    value: self.expr()?,
                    enum_name: self.option(Self::path)?,
                    cond: self.option(Self::expr)?,
                    evidence: self.option(Self::evidence)?,
                },
                1 => InstanceBody::Read {
                    pos: self.option(Self::expr)?,
                    io: self.option(Self::expr)?,
                    attr: Box::new(self.attr()?),
                },
                tag => return self.unknown("an instance", tag),
            },
        })
    }

    fn enumeration(&mut self) -> Result<Enum, Error> {
        Ok(Enum {
            id: self.text()?,
            values: self
                .list(|reader| Ok((i128::from_le_bytes(reader.array()?), reader.text()?)))?,
        })
    }
}
