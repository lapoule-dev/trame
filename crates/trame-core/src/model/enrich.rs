//! What the model says that Kaitai's grammar cannot (brief, section 5.2).
//!
//! Text is read, and so is a composite: the lowering writes each as a
//! plan. A relation changes nothing of how a file is read: it is checked
//! once the file is, and followed by who writes one ([`crate::write`]). A
//! layer of bytes is decoded as a `process` is, and the bytes of several
//! elements are put end to end before what reads them is. Nothing else here
//! is read yet: the lowering refuses each of the others by name, and a layer
//! that is a syntax.

use super::{Attr, InstanceBody, Library, Switch, Type, What};
use crate::expr::{BinOp, Expr};
use crate::plan::ByteSet;
use serde::{Deserialize, Serialize};

pub use trame_codec::sums::Algorithm;

/// The value of a field, stated as following from the structure, so that a
/// writer works it out again and a reader can check it.
///
/// It is stated on the field, apart from the expressions that use the
/// field: `size: len` on `data` says how to read `data`; the relation on
/// `len` says that `len` is the length of `data`.
#[derive(Clone, Debug, PartialEq)]
pub struct Relation {
    /// What is measured in the structure. What the value does not ask for
    /// is not measured.
    pub of: Vec<Quantity>,
    /// The value of the field, from what is measured: `_[0]` is the first
    /// of `of`, `_[1]` the second. It may name other fields.
    pub value: Expr,
    /// The structures that it is stated of: all of them when nothing says.
    /// It may name the field itself.
    pub cond: Option<Expr>,
    /// The base of the digits that say the value, from 2 to 36, for a field
    /// that is a text.
    pub base: Option<u32>,
    pub evidence: Option<Evidence>,
}

impl Relation {
    /// The field is this quantity, and nothing is done to it.
    pub fn is(quantity: Quantity) -> Relation {
        Relation::worth(vec![quantity], measured(0))
    }

    /// The field has this value, from what is measured.
    pub fn worth(of: Vec<Quantity>, value: Expr) -> Relation {
        Relation {
            of,
            value,
            cond: None,
            base: None,
            evidence: None,
        }
    }

    /// Whether the value takes a checksum.
    pub fn is_checksum(&self) -> bool {
        self.algorithms().next().is_some()
    }

    /// Those of the checksums that it measures.
    pub fn algorithms(&self) -> impl Iterator<Item = Algorithm> {
        self.of.iter().filter_map(|of| match of {
            Quantity::Checksum { algorithm, .. } => Some(*algorithm),
            _ => None,
        })
    }
}

impl Type {
    /// Whether one of its own fields, or of its instances that are read, has
    /// a relation.
    pub fn has_relation(&self) -> bool {
        self.read().any(|attr| attr.relation.is_some())
    }

    /// Whether one of its fields has a layer.
    pub fn has_layer(&self) -> bool {
        self.read().any(Attr::is_layered)
    }

    /// Its fields and what its instances read.
    fn read(&self) -> impl Iterator<Item = &Attr> {
        let read = self.instances.iter().filter_map(|one| match &one.body {
            InstanceBody::Read { attr, .. } => Some(&**attr),
            InstanceBody::Value { .. } => None,
        });
        self.seq.iter().chain(read)
    }
}

impl Library {
    /// Whether a field of one of its types has a relation.
    pub fn has_relations(&self) -> bool {
        let mut left: Vec<&Type> = self.roots.iter().collect();
        while let Some(ty) = left.pop() {
            if ty.has_relation() {
                return true;
            }
            left.extend(&ty.types);
        }
        false
    }
}

/// `_[index]`: a quantity in the value of a [`Relation`].
pub fn measured(index: usize) -> Expr {
    let it = Box::new(Expr::Name("_".into()));
    Expr::Index(it, Box::new(Expr::Int(index as i128)))
}

/// `x` rounded up to a multiple of `n`, in the expression language:
/// `(x + (n - 1)) / n * n`.
pub fn align(x: Expr, n: u32) -> Expr {
    let binary = |op, a, b| Expr::Binary(op, Box::new(a), Box::new(b));
    let n = i128::from(n);
    let past = binary(BinOp::Add, x, Expr::Int(n - 1));
    binary(
        BinOp::Mul,
        binary(BinOp::Div, past, Expr::Int(n)),
        Expr::Int(n),
    )
}

/// Something measured in a structure, once it is laid out.
///
/// A field is named as an expression of the type names it: `data`,
/// `_parent.data`, `entries[_index]`. The whole of a repeated field is the
/// bytes of all its elements.
#[derive(Clone, Debug, PartialEq)]
pub enum Quantity {
    /// `len_of`: how many bytes a region takes.
    Len(Region),
    /// `count_of`: how many elements a repeated field has.
    Count(Expr),
    /// `offset_of`: where a field starts, in bytes from the start of the
    /// stream it stands in, as the position of an instance is counted.
    Offset(Expr),
    /// The checksum of the bytes of a region.
    Checksum {
        algorithm: Algorithm,
        region: Region,
        /// What the field of the checksum counts for, in a region that holds
        /// it. Nothing: the region does not.
        own: Option<Own>,
    },
}

impl Quantity {
    /// The checksum of a region that does not hold the field.
    pub fn checksum(algorithm: Algorithm, region: Region) -> Quantity {
        Quantity::Checksum {
            algorithm,
            region,
            own: None,
        }
    }
}

/// What a checksum takes in the place of its own field.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Own {
    /// As many times this byte: 0 for IPv4 and Ogg, a space for tar.
    Byte(u8),
    /// Nothing: what comes after it follows what comes before.
    LeftOut,
}

/// The bytes from the start of one field to the end of another, both
/// included, as they stand in the file. It holds no position, so it moves
/// with its fields.
///
/// `_io` is a stream: from its start, or to its end.
#[derive(Clone, Debug, PartialEq)]
pub struct Region {
    pub first: Expr,
    pub last: Expr,
    /// What decodes them, when what is measured is what they decode to, as
    /// the checksum of gzip.
    pub decoded: Option<Codec>,
}

impl Region {
    /// The bytes of one field.
    pub fn field(name: &str) -> Region {
        Region::span(name, name)
    }

    /// The bytes from one field to another.
    pub fn span(first: &str, last: &str) -> Region {
        Region::between(Expr::Name(first.into()), Expr::Name(last.into()))
    }

    /// The bytes from one end to the other, not decoded.
    pub fn between(first: Expr, last: Expr) -> Region {
        Region {
            first,
            last,
            decoded: None,
        }
    }
}

/// Content that is delimited, nested or made of lines, as a syntax writes
/// it. What comes one after the other is a type, as anywhere else, and a
/// type refers to itself for what nests; these are what a type lacks to
/// follow text. [`super::Repeat::Many`] goes with them.
///
/// Each **reads**, or **fails** and leaves the position where it was. What
/// a field of any kind requires (fixed bytes, a `valid`) fails the same way
/// inside [`Text::Choice`], [`Text::Not`] and [`super::Repeat::Many`], which
/// catch it. An optional piece is a choice whose last alternative is no
/// bytes; the end of the content is where no byte can be read.
///
/// These hold one another, [`super::store::MAX_TEXT_DEPTH`] deep at most in
/// one field. What nests in the text itself goes through a type.
#[derive(Clone, Debug, PartialEq)]
pub enum Text {
    /// The longest run of bytes of a class, no more than `max`. It fails
    /// under `min`.
    Run {
        set: ByteSet,
        min: u64,
        max: Option<u64>,
    },
    /// The first alternative that reads. The id of an alternative says in
    /// the data which one it was. One whose `if` does not hold is passed
    /// over.
    Choice(Vec<Attr>),
    /// Reads what is ahead and does not move. The value can be used, and is
    /// no part of the data: its bytes are read again by what follows.
    Ahead(Box<What>),
    /// Reads nothing, where this fails.
    Not(Box<What>),
}

/// What a piece of text is worth, where that is not the text itself: `12`
/// is a number, `\n` the end of a line.
///
/// It is said of a field of a sequence, or of an alternative of a
/// [`Text::Choice`], in a type that is text. Said of a field that is
/// repeated, it is the meaning of all its elements together. The piece is
/// then one value in the data, whatever it is made of, and it needs no name:
/// a structure that holds one value without a name, and nothing else, is
/// that value.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Meaning {
    /// This value, whatever is written.
    Is(Constant),
    /// A number, written in this base, from 2 to 36: a sign or none, then
    /// digits. In base ten a point, digits after it and a power of ten may
    /// follow, and the number is then a float. What says the base
    /// (`0x`) is no part of the piece.
    Number { base: u32 },
    /// Text: what is written, but for the pieces in it that are worth some
    /// text ([`Constant::Str`]) or a character ([`Meaning::Char`]), each of
    /// which stands for that. Quotes are no part of the piece, and what
    /// says that a piece stands for another (a backslash) is part of that
    /// piece.
    Text,
    /// The character that the number in it is the one of, in Unicode. Two
    /// that follow each other in a text may be the two halves of one, as
    /// UTF-16 writes it.
    Char,
    /// The values in it, in order.
    List,
    /// The values in it, two by two: a key, and what it is the key of.
    Map,
}

/// A value that a [`Meaning`] states.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Constant {
    Null,
    Bool(bool),
    Str(String),
    /// The float past every other, or before.
    Infinite {
        negative: bool,
    },
    /// The float that is no number.
    NotANumber,
}

/// A layer over the bytes of a field: they are decoded, and what comes out
/// is what the field reads. It generalises Kaitai's `process`, with a
/// format of its own and what is needed to encode again.
#[derive(Clone, Debug, PartialEq)]
pub struct Layer {
    pub codec: Coding,
    pub level: Level,
    pub evidence: Option<Evidence>,
}

impl Layer {
    /// A layer nothing is known of but what it is.
    pub fn new(codec: impl Into<Coding>, level: Level) -> Layer {
        Layer {
            codec: codec.into(),
            level,
            evidence: None,
        }
    }

    /// The expressions that it says, in the order they are written: what the
    /// codec is chosen by, the keys of its cases, then its settings.
    pub fn exprs(&self) -> impl Iterator<Item = &Expr> {
        let settings = match &self.level {
            Level::Exact(settings) => settings.as_slice(),
            Level::Tree | Level::Frozen => &[],
        };
        let values = settings.iter().filter_map(|one| one.value.as_ref());
        let choice = self.codec.choice().into_iter();
        choice.flat_map(Switch::exprs).chain(values)
    }
}

/// Bytes that a file holds in several pieces, and that are one stream once
/// put end to end: the compressed data of a PNG, cut over chunks that each
/// have a header and a checksum. An instance reads them as one stream, from
/// its position on.
///
/// Each byte still belongs to the field that holds it in the file. This says
/// how they are read together and changes nothing of that field.
#[derive(Clone, Debug, PartialEq)]
pub struct Joined {
    /// The list, a repeated field. Its elements are taken in order.
    pub of: Expr,
    /// The bytes that an element holds. `_` is the element.
    pub each: Expr,
    /// Which elements hold some, where not all do. `_` is the element.
    pub cond: Option<Expr>,
}

impl Joined {
    /// The expressions that it says, in the order they are written.
    pub fn exprs(&self) -> impl Iterator<Item = &Expr> {
        [&self.of, &self.each].into_iter().chain(&self.cond)
    }
}

impl Attr {
    /// What chooses the codecs of its layers, where one does.
    pub fn codec_choices(&self) -> impl Iterator<Item = &Switch<Option<Codec>>> {
        self.layers.iter().filter_map(|layer| layer.codec.choice())
    }

    pub(crate) fn codec_choices_mut(&mut self) -> impl Iterator<Item = &mut Switch<Option<Codec>>> {
        self.layers
            .iter_mut()
            .filter_map(|layer| match &mut layer.codec {
                Coding::Fixed(_) => None,
                Coding::Switch(choice) => Some(choice),
            })
    }
}

/// What a layer is decoded by, fixed or chosen by a value.
#[derive(Clone, Debug, PartialEq)]
pub enum Coding {
    Fixed(Codec),
    /// One of several codecs of bytes, or none (`None`): the bytes are then
    /// read as they stand. Where no case is that of the value and none is
    /// said for any other, nothing says what the bytes are in: there is no
    /// match.
    Switch(Switch<Option<Codec>>),
}

impl Coding {
    /// What chooses the codec, unless it is fixed.
    pub fn choice(&self) -> Option<&Switch<Option<Codec>>> {
        match self {
            Coding::Fixed(_) => None,
            Coding::Switch(choice) => Some(choice),
        }
    }

    /// The codecs that it may be.
    pub fn codecs(&self) -> impl Iterator<Item = Codec> {
        let (fixed, cases) = match self {
            Coding::Fixed(codec) => (Some(*codec), &[][..]),
            Coding::Switch(choice) => (None, &choice.cases[..]),
        };
        fixed
            .into_iter()
            .chain(cases.iter().filter_map(|(_, one)| *one))
    }
}

impl From<Codec> for Coding {
    fn from(codec: Codec) -> Coding {
        Coding::Fixed(codec)
    }
}

impl From<Switch<Option<Codec>>> for Coding {
    fn from(choice: Switch<Option<Codec>>) -> Coding {
        Coding::Switch(choice)
    }
}

/// What a layer decodes.
///
/// A byte codec gives bytes. A syntax gives a tree, and a type read there
/// finds the leaves with instances: `_io` is the tree, `_io["key"]` a member
/// of an object, `_io[2]` an item of a list, each a stream in its turn. The
/// stream of a leaf holds its text, with its escapes undone.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Codec {
    Base64(Alphabet),
    Hex,
    Zlib,
    Gzip,
    /// Deflate alone, with no header and no checksum.
    Deflate,
    /// The frame format of LZ4.
    Lz4,
    /// A block of LZ4, with no frame around it.
    Lz4Block,
    Zstd,
    /// A block of Snappy, with no frame around it.
    Snappy,
    Json,
    Yaml,
}

impl Codec {
    /// The codec of bytes that it is. Nothing for a syntax, which gives a
    /// tree.
    pub fn of_bytes(self) -> Option<trame_codec::Codec> {
        Some(match self {
            Codec::Base64(Alphabet::Standard) => trame_codec::Codec::Base64,
            Codec::Base64(Alphabet::Url) => trame_codec::Codec::Base64Url,
            Codec::Hex => trame_codec::Codec::Hex,
            Codec::Zlib => trame_codec::Codec::Zlib,
            Codec::Gzip => trame_codec::Codec::Gzip,
            Codec::Deflate => trame_codec::Codec::Deflate,
            Codec::Lz4 => trame_codec::Codec::Lz4,
            Codec::Lz4Block => trame_codec::Codec::Lz4Block,
            Codec::Zstd => trame_codec::Codec::Zstd,
            Codec::Snappy => trame_codec::Codec::Snappy,
            Codec::Json | Codec::Yaml => return None,
        })
    }
}

/// The two characters of base64 that differ (RFC 4648).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Alphabet {
    /// `+` and `/`.
    Standard,
    /// `-` and `_`.
    Url,
}

/// How a use of a layer gives the bytes of the file back.
#[derive(Clone, Debug, PartialEq)]
pub enum Level {
    /// Encoding again with these settings gives the same bytes.
    Exact(Vec<Setting>),
    /// The tree keeps all that the syntax wrote: spaces, comments, the text
    /// of scalars.
    Tree,
    /// The bytes are kept, and written back while the content is what it
    /// was. Changed content is encoded with settings by default.
    Frozen,
}

/// A choice an encoder makes that decoding does not need.
#[derive(Clone, Debug, PartialEq)]
pub struct Setting {
    pub knob: Knob,
    /// Its value, when the structure says it. `None`: it is recorded with
    /// the data, each time the layer is met.
    pub value: Option<Expr>,
}

/// What an encoder can be told.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Knob {
    /// Whether base64 is padded.
    Padding,
    /// Characters on a line; 0 for a single line.
    LineWidth,
    /// What ends a line.
    LineEnd,
    /// Whether the letters of hex are capitals.
    Upper,
    /// The compression level.
    Effort,
    /// The size of the window, as a power of two.
    Window,
    /// The memory level of deflate.
    Memory,
    /// The strategy of deflate.
    Strategy,
}

/// What the data says for a node of a structure: a type, a field, a computed
/// instance, a relation or a layer. It is no part of the structure: two
/// structures that differ by it only have one hash.
///
/// It is whole numbers, so that sums are exact.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct Evidence {
    /// How many examples of the node the data gave.
    pub support: u64,
    /// What the node and the data it covers cost, [`Evidence::BIT`] for one
    /// bit.
    pub cost: u64,
    /// How many hypotheses were tested to find it.
    pub trials: u64,
    /// The calibrated probability that it is right, from 0 to
    /// [`Evidence::CERTAIN`]. `None` before it is calibrated.
    pub confidence: Option<u16>,
}

impl Evidence {
    pub const BIT: u64 = 1 << 16;
    pub const CERTAIN: u16 = 10_000;
}

/// A class of bytes as 256 bits, byte 0 the lowest of the first.
pub(super) fn to_bitmap(set: ByteSet) -> [u8; 32] {
    let bit = |byte: usize, at: usize| u8::from(set.has((8 * byte + at) as u8)) << at;
    std::array::from_fn(|byte| (0..8).fold(0, |bits, at| bits | bit(byte, at)))
}

pub(super) fn from_bitmap(map: [u8; 32]) -> ByteSet {
    let has = |byte: &u8| map[usize::from(byte / 8)] >> (byte % 8) & 1 == 1;
    let bytes: Vec<u8> = (0..=255).filter(has).collect();
    ByteSet::of(&bytes)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::expr::{Env, EvalError, Value, eval};

    struct Of(i128);

    impl Env for Of {
        fn name(&self, name: &str) -> Result<Value, EvalError> {
            assert_eq!(name, "_");
            Ok(Value::Array(vec![Value::Int(self.0), Value::Int(-1)]))
        }
    }

    #[test]
    fn a_relation_that_is_a_quantity_has_its_value() {
        let relation = Relation::is(Quantity::Len(Region::field("data")));
        assert_eq!(relation.value.to_string(), "_[0]");
        assert_eq!(eval(&relation.value, &Of(7)), Ok(Value::Int(7)));
        assert_eq!(eval(&measured(1), &Of(7)), Ok(Value::Int(-1)));
    }

    #[test]
    fn a_class_of_bytes_is_kept_bit_by_bit() {
        let set = ByteSet::of(&[0, 9, 255]);
        let map = to_bitmap(set);
        assert_eq!((map[0], map[1], map[31]), (1, 2, 0x80));
        assert_eq!(map.iter().map(|byte| byte.count_ones()).sum::<u32>(), 3);
        for set in [
            set,
            set.inverted(),
            ByteSet::EMPTY,
            ByteSet::span(b'a', b'z'),
        ] {
            assert_eq!(from_bitmap(to_bitmap(set)), set);
        }
    }

    #[test]
    fn align_goes_up_to_the_next_multiple() {
        for (x, n, expected) in [(0, 4, 0), (1, 4, 4), (4, 4, 4), (5, 4, 8), (9, 1, 9)] {
            let aligned = eval(&align(measured(0), n), &Of(x));
            assert_eq!(aligned, Ok(Value::Int(expected)), "{x} to {n}");
        }
    }
}
