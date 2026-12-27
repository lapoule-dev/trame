//! The structure language: the grammar of Kaitai Struct as typed Rust.
//!
//! A [`Type`] says what a description says, construct for construct: fields
//! read in order, instances found on demand, parameters, enums and the
//! types nested inside. Everything that is computed is an expression of
//! [`crate::expr`].
//!
//! This is a model, written from Kaitai's public documentation. It reads no
//! file: `trame-ksy` builds these values from a `.ksy` description, and is
//! the only place that knows that format. It runs nothing either: a
//! structure is run as a plan ([`crate::plan`]).
//!
//! The types of a library are listed, and their names resolved, by
//! [`tree`]. Each has a content hash ([`hash`]). A library is kept as bytes
//! in its stored form ([`store`]).
//!
//! What the model keeps is structure. Documentation, titles, licences and
//! cross-references of a description are not part of it.
//!
//! What Kaitai's grammar cannot say (brief, section 5.2) is in [`enrich`]. A
//! structure that uses none of it means what it means in Kaitai. What of it
//! cannot mean anything is listed by [`check`].

use crate::expr::Expr;
use crate::hash::Hash;
use crate::prim::{Kind, Order, Prim};

pub mod check;
pub mod deps;
pub mod elements;
pub mod enrich;
pub mod hash;
pub mod known;
pub mod store;
pub mod tree;

pub use enrich::{
    Algorithm, Alphabet, Codec, Coding, Constant, Evidence, Joined, Knob, Layer, Level, Meaning,
    Own, Quantity, Region, Relation, Setting, Text,
};

/// A description and those it imports, directly or not.
///
/// A name that a description does not define is looked up among the
/// descriptions it imports, by the name of their root type, then among all
/// that were read with it: see [`Library::loaded`].
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Library {
    /// The first is the description that is read with. The others are read
    /// through it: those it imports, by name, and the composites, by their
    /// hash ([`What::Composite`]).
    pub roots: Vec<Type>,
    /// For each description, where those it imports are in `roots`.
    pub imports: Vec<Vec<usize>>,
}

impl Library {
    /// A description that imports nothing.
    pub fn alone(root: Type) -> Library {
        Library {
            roots: vec![root],
            imports: vec![Vec::new()],
        }
    }

    /// The descriptions that the first one brings in, itself included, in
    /// the order of the library: those it imports, those that these import,
    /// and so on. Each knows all of them by name, whichever imports them, as
    /// in Kaitai. A composite stands alone, and is not one of them.
    pub fn loaded(&self) -> Vec<usize> {
        let mut found = vec![false; self.roots.len()];
        let mut todo = vec![0];
        while let Some(file) = todo.pop() {
            // An import that is no description of the library is passed over.
            if found.get(file) == Some(&false) {
                found[file] = true;
                todo.extend(self.imports.get(file).into_iter().flatten());
            }
        }
        (0..found.len()).filter(|&file| found[file]).collect()
    }

    /// Keeps a composite: a structure with a name and parameters, for any
    /// structure of the library to use by the hash this gives. One that is
    /// there already, under whatever name, is not kept twice, and keeps the
    /// evidence it had.
    ///
    /// It stands alone. The names it uses are its own, and it takes nothing
    /// from the structure around a use but its arguments, values and types.
    pub fn define(&mut self, composite: Type) -> Hash {
        let hash = Library::alone(composite.clone()).hash();
        let tree = tree::Tree::new(self);
        let known = hash::Hashes::of(&tree).root(&tree, hash).is_some();
        if !known {
            self.roots.push(composite);
            self.imports.resize(self.roots.len(), Vec::new());
        }
        hash
    }
}

/// The name of a type or of an enum as it is written where it is used:
/// `a::b` is `["a", "b"]`. It is looked up from the type that uses it
/// outwards.
pub type Path = Vec<String>;

/// A type: the root of a description, or a type nested in another.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Type {
    pub id: String,
    /// Byte order of the numbers that do not give theirs, for this type and
    /// the types inside it. `None`: that of the enclosing type.
    pub endian: Option<Endian>,
    /// Bit order of the bit fields that do not give theirs, likewise.
    pub bit_endian: Option<Order>,
    /// Encoding of the strings that do not give theirs, likewise.
    pub encoding: Option<String>,
    /// Other descriptions whose types this one uses, as written.
    pub imports: Vec<String>,
    pub params: Vec<Param>,
    /// The types a composite is given by whoever uses it, by the names its
    /// fields give them ([`What::TypeParam`]). Only the first type of a
    /// description is a composite, and only it declares any.
    pub type_params: Vec<String>,
    /// What is read, in order, from where the type starts.
    pub seq: Vec<Attr>,
    /// What is found on demand: computed, or read somewhere else.
    pub instances: Vec<Instance>,
    pub types: Vec<Type>,
    pub enums: Vec<Enum>,
    /// Whether the description may name types that nothing defines
    /// (`ks-opaque-types`): each is then read by a function that whoever
    /// reads the file gives ([`crate::plan::Reader`]). It is the first type
    /// of a description that says it, for all of that description: said by
    /// a type nested in it, it is kept and means nothing.
    pub opaque_types: bool,
    pub evidence: Option<Evidence>,
}

/// A byte order, fixed or chosen by a value.
#[derive(Clone, Debug, PartialEq)]
pub enum Endian {
    Fixed(Order),
    Switch(Switch<Order>),
}

/// One of several, chosen by the value of an expression.
#[derive(Clone, Debug, PartialEq)]
pub struct Switch<T> {
    pub on: Expr,
    /// The cases as written. The first whose key equals the value is taken;
    /// the case with no key, written `_`, is taken when no other is.
    pub cases: Vec<(Option<Expr>, T)>,
}

impl<T> Switch<T> {
    /// What it is chosen by, then the keys of its cases.
    pub fn exprs(&self) -> impl Iterator<Item = &Expr> {
        let keys = self.cases.iter().filter_map(|(key, _)| key.as_ref());
        std::iter::once(&self.on).chain(keys)
    }

    pub(crate) fn exprs_mut(&mut self) -> impl Iterator<Item = &mut Expr> {
        let keys = self.cases.iter_mut().filter_map(|(key, _)| key.as_mut());
        std::iter::once(&mut self.on).chain(keys)
    }

    /// What is taken when no key equals the value.
    pub fn default(&self) -> Option<&T> {
        let keyless = |(key, _): &&(Option<Expr>, T)| key.is_none();
        self.cases.iter().find(keyless).map(|(_, case)| case)
    }
}

/// A value a type is given by whoever uses it.
#[derive(Clone, Debug, PartialEq)]
pub struct Param {
    pub id: String,
    pub ty: Option<ValueType>,
    pub enum_name: Option<Path>,
}

/// The type of a value that is passed or computed, not read.
#[derive(Clone, Debug, PartialEq)]
pub enum ValueType {
    Number(Number),
    Bits(u8),
    Bool,
    Str,
    Bytes,
    /// Any user type.
    Struct,
    /// A stream.
    Io,
    Any,
    User(Path),
    Array(Box<ValueType>),
}

/// An integer or a float of a fixed width.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Number {
    /// Its byte order is written, or it is one byte wide.
    Exact(Prim),
    /// Its byte order is that of the type it stands in.
    Default { kind: Kind, bytes: usize },
}

impl Number {
    /// How many bytes it takes.
    pub fn size(self) -> usize {
        match self {
            Number::Exact(prim) => prim.size(),
            Number::Default { bytes, .. } => bytes,
        }
    }

    /// The primitive this number is under a byte order.
    pub fn prim(self, order: Order) -> Prim {
        match self {
            Number::Exact(prim) => prim,
            Number::Default { kind, bytes } => *Prim::ALL
                .iter()
                .find(|prim| (prim.kind(), prim.size(), prim.order()) == (kind, bytes, Some(order)))
                .expect("the importer accepts only numbers the table holds"),
        }
    }
}

/// A field: what stands in the bytes, how far it goes, and when and how
/// many times it is read.
#[derive(Clone, Debug, PartialEq)]
pub struct Attr {
    /// `None` for a field nothing refers to.
    pub id: Option<String>,
    pub what: What,
    /// The bytes the field takes, when the field itself says so: bytes, a
    /// string, or a view that bounds a user type.
    pub extent: Option<Extent>,
    /// A transformation undone on the bytes before they are read as `what`.
    pub process: Option<Process>,
    /// The enum the number read is a value of.
    pub enum_name: Option<Path>,
    pub valid: Option<Valid>,
    pub repeat: Option<Repeat>,
    /// `if`: the field is there only when this holds.
    pub cond: Option<Expr>,
    /// What `_parent` is inside the user type read here, when it is not the
    /// type that reads it.
    pub parent: Option<Expr>,
    /// What the number read is, when it follows from the structure.
    pub relation: Option<Relation>,
    /// The layers over the bytes the extent gives, the outer one first.
    /// `what` reads what comes out of the last. A `process`, which is what
    /// a Kaitai description says, is undone before them.
    pub layers: Vec<Layer>,
    /// Where its bytes are, when it is not in the stream around it: in what
    /// several elements hold. Only an instance has it, and its extent says
    /// how many of these bytes it takes.
    pub joined: Option<Joined>,
    /// What this piece of a text is worth, when it is not the text itself.
    pub means: Option<Meaning>,
    pub evidence: Option<Evidence>,
}

impl Attr {
    /// A field of which nothing more is said.
    pub fn new(what: What) -> Attr {
        Attr {
            id: None,
            what,
            extent: None,
            process: None,
            enum_name: None,
            valid: None,
            repeat: None,
            cond: None,
            parent: None,
            relation: None,
            layers: Vec::new(),
            joined: None,
            means: None,
            evidence: None,
        }
    }

    /// Whether its bytes are decoded before anything is read of them, by a
    /// `process` or by a layer, or are those of several elements put end to
    /// end: what it reads is then in a stream of its own.
    pub fn is_decoded(&self) -> bool {
        self.process.is_some() || self.is_layered()
    }

    /// Whether whatever it holds, numbers and strings too, is read in what
    /// comes out of its layers, or in the bytes that are joined.
    pub fn is_layered(&self) -> bool {
        !self.layers.is_empty() || self.joined.is_some()
    }
}

/// What stands in the bytes of a field.
#[derive(Clone, Debug, PartialEq)]
pub enum What {
    /// `contents`: these bytes and no others.
    Magic(Vec<u8>),
    /// Bytes of which nothing more is said.
    Bytes,
    Str {
        encoding: Option<String>,
        /// `strz`: the string ends at a zero byte, unless the field names
        /// another terminator.
        zero_ended: bool,
    },
    Number(Number),
    /// A field `width` bits wide.
    Bits {
        width: u8,
        order: Option<Order>,
    },
    User {
        path: Path,
        args: Vec<Expr>,
    },
    /// A composite: a description of the library, by its content hash. So
    /// another composite of the same name is not taken for it, and none can
    /// hold itself this way.
    Composite {
        hash: Hash,
        args: Vec<Expr>,
        /// What it is given for each of its type parameters, in order: a
        /// type by its name, another composite, a number, or a type
        /// parameter of the composite this stands in. The model holds any
        /// other content here, and [`check`] says that it cannot be given:
        /// what is given must read by itself, whatever the field that holds
        /// it says.
        ///
        /// Names, byte order and expressions in it are those of the type
        /// that writes the use, not of the composite.
        types: Vec<What>,
    },
    /// What the use gives for the type parameter of this name, declared by
    /// the first type of the description. It is no path: a type of the
    /// description with the same name is [`What::User`], and neither is
    /// taken for the other.
    ///
    /// An extent, a layer or a `process` on the field gives the bytes that
    /// it is read in, whatever it is, a number included.
    TypeParam(String),
    /// `switch-on`. A case is never itself a switch.
    Switch(Switch<What>),
    /// Bytes left unexplained, and said to be: not a field that holds bytes
    /// but a part of the file nothing is known of. The extent of the field
    /// says how far they go.
    Opaque,
    /// Content as a syntax writes it.
    Text(Text),
}

/// How far a field goes.
#[derive(Clone, Debug, PartialEq)]
pub enum Extent {
    /// A number of bytes, or all that is left. What is kept of them may be
    /// cut short at a terminator, or of padding at its end when no
    /// terminator is found.
    Sized {
        size: Size,
        terminator: Option<Terminator>,
        pad_right: Option<u8>,
    },
    /// Up to a terminator.
    Terminated(Terminator),
}

#[derive(Clone, Debug, PartialEq)]
pub enum Size {
    Bytes(Expr),
    /// `size-eos`: to the end of the stream.
    ToEnd,
}

/// A byte that ends a field.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Terminator {
    pub byte: u8,
    /// Whether the byte is part of the value.
    pub include: bool,
    /// Whether the byte is passed over: if not, the next field starts on it.
    pub consume: bool,
    /// Whether a stream that ends before the byte is an error.
    pub eos_error: bool,
}

impl Terminator {
    /// A terminator as Kaitai reads one when nothing more is said.
    pub fn new(byte: u8) -> Terminator {
        Terminator {
            byte,
            include: false,
            consume: true,
            eos_error: true,
        }
    }
}

/// A transformation of bytes, named with its arguments.
#[derive(Clone, Debug, PartialEq)]
pub enum Process {
    Xor(Expr),
    /// Rotation of each byte to the left by a number of bits.
    Rol(Expr),
    Ror(Expr),
    Zlib,
    /// A routine the description names and does not define.
    Custom {
        name: String,
        args: Vec<Expr>,
    },
}

/// What the value read must satisfy.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Valid {
    pub eq: Option<Expr>,
    pub min: Option<Expr>,
    pub max: Option<Expr>,
    pub any_of: Vec<Expr>,
    /// An expression over the value, written `_`.
    pub expr: Option<Expr>,
    /// The value is one the enum of the field names.
    pub in_enum: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Repeat {
    /// This many times.
    Times(Expr),
    /// To the end of the stream.
    ToEnd,
    /// Until this holds of the last one read, written `_`.
    Until(Expr),
    /// As long as an element reads and moves forward, `min` times at least.
    /// What stops it is not an error, and is read by what follows.
    Many { min: u64 },
}

/// A value found on demand.
#[derive(Clone, Debug, PartialEq)]
pub struct Instance {
    pub id: String,
    pub body: InstanceBody,
}

#[derive(Clone, Debug, PartialEq)]
pub enum InstanceBody {
    /// Computed from other values.
    Value {
        value: Expr,
        enum_name: Option<Path>,
        cond: Option<Expr>,
        evidence: Option<Evidence>,
    },
    /// Read like a field, at a position when one is given, in another stream
    /// when one is given.
    Read {
        pos: Option<Expr>,
        io: Option<Expr>,
        attr: Box<Attr>,
    },
}

/// Names for the values of an integer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Enum {
    pub id: String,
    pub values: Vec<(i128, String)>,
}

impl Type {
    /// This type and every type inside it, parents first.
    pub fn all(&self) -> Vec<&Type> {
        let mut found = vec![self];
        let mut next = 0;
        while let Some(ty) = found.get(next).copied() {
            found.extend(&ty.types);
            next += 1;
        }
        found
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_description_alone_is_a_library_that_imports_nothing() {
        let root = Type {
            id: "alone".into(),
            ..Type::default()
        };
        let library = Library::alone(root.clone());
        assert_eq!(library.roots, [root]);
        assert_eq!(library.imports, [Vec::<usize>::new()]);
    }

    #[test]
    fn what_the_first_description_brings_in_is_loaded() {
        let imports = [vec![3, 9], vec![0], vec![2], vec![4, 0], vec![3], vec![]];
        let library = Library {
            roots: vec![Type::default(); 6],
            imports: imports.to_vec(),
        };
        // Not 1, which imports the first, nor 2 and 5, that nothing does.
        assert_eq!(library.loaded(), [0, 3, 4]);
        assert_eq!(Library::alone(Type::default()).loaded(), [0]);
        assert_eq!(Library::default().loaded(), [0; 0]);
        // Lists that are not said are lists of nothing.
        let roots = vec![Type::default(); 2];
        let imports = Vec::new();
        assert_eq!(Library { roots, imports }.loaded(), [0]);
    }

    #[test]
    fn a_number_takes_the_order_it_is_given_unless_it_has_its_own() {
        let default = |kind, bytes| Number::Default { kind, bytes };
        assert_eq!(
            default(Kind::Unsigned, 4).prim(Order::Little).name(),
            "u4le"
        );
        assert_eq!(default(Kind::Unsigned, 4).prim(Order::Big).name(), "u4be");
        assert_eq!(default(Kind::Signed, 2).prim(Order::Big).name(), "s2be");
        assert_eq!(default(Kind::Float, 8).prim(Order::Little).name(), "f8le");
        let exact = Number::Exact(Prim::from_name("s8be").unwrap());
        assert_eq!(exact.prim(Order::Little).name(), "s8be");
        let byte = Number::Exact(Prim::from_name("u1").unwrap());
        assert_eq!(byte.prim(Order::Big).name(), "u1");
    }

    #[test]
    fn the_default_of_a_switch_is_its_case_with_no_key() {
        let key = |value| Some(Expr::Int(value));
        let mut switch = Switch {
            on: Expr::Name("tag".into()),
            cases: vec![(key(1), "one"), (key(2), "two")],
        };
        assert_eq!(switch.default(), None);
        switch.cases.insert(1, (None, "other"));
        assert_eq!(switch.default(), Some(&"other"));
    }

    #[test]
    fn a_terminator_is_passed_over_and_left_out_unless_said_otherwise() {
        let zero = Terminator::new(0);
        assert_eq!(
            (zero.byte, zero.include, zero.consume, zero.eos_error),
            (0, false, true, true)
        );
    }

    #[test]
    fn the_types_of_a_type_are_listed_parents_first() {
        let named = |id: &str, types: Vec<Type>| Type {
            id: id.into(),
            types,
            ..Type::default()
        };
        let root = named(
            "root",
            vec![
                named("a", vec![named("a1", vec![]), named("a2", vec![])]),
                named("b", vec![named("b1", vec![])]),
            ],
        );
        let ids: Vec<&str> = root.all().iter().map(|ty| ty.id.as_str()).collect();
        assert_eq!(ids, ["root", "a", "b", "a1", "a2", "b1"]);
    }
}
