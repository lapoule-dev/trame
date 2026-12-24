//! What a file holds, in memory.
//!
//! [`Contents`] is every value of a file, in the order of the file: what
//! [`crate::json`] writes, before it is written. A structure is a map whose
//! keys are the names of its fields, and a map that a syntax writes is one
//! whose keys are what it wrote.
//!
//! The values stand in one list, each before those it holds, so a file of
//! any size takes a few allocations. Text and bytes are borrowed from the
//! file, or from what its bytes decode to, whenever they are there as they
//! are; what had to be made (an escape undone, a text in another encoding)
//! stands with what else was made, end to end. The names of the fields are
//! those of the description.
//!
//! [`contents`] goes through the fields that an engine found in a file and
//! gives its values, and [`with_computed`] gives those that the description
//! computes too. [`Contents::root`] gives the first value, and [`Item`] goes
//! from a value to those it holds. [`Builder`] fills one. What a function
//! found of a type ([`crate::found`]) is there as any other value, and a
//! value is made one of those to be held once the file is gone. Nothing here
//! calls itself, however deep a file nests.

mod build;
mod hold;
mod mean;
mod print;
mod shown;
mod walk;

use std::fmt;

pub use build::{Builder, Opened};
pub use shown::Shown;
pub use walk::{Filled, Malformed, NoValue, Unwritten, contents, with_computed};
pub(crate) use walk::{bits, kept, within};

/// The values of a file.
#[derive(Clone, Default)]
pub struct Contents<'a> {
    nodes: Vec<Node<'a>>,
    /// The text that stands nowhere as it is, end to end.
    text: String,
    /// Likewise for bytes.
    bytes: Vec<u8>,
    /// The whole numbers that 64 bits do not hold.
    wide: Vec<i128>,
}

/// One value, or the start of one that holds others: they follow it.
#[derive(Clone, Copy, Debug)]
enum Node<'a> {
    Null,
    Bool(bool),
    Int(i64),
    /// A number past those of [`Node::Int`].
    Unsigned(u64),
    /// Its place in [`Contents::wide`].
    Wide(usize),
    Float(f64),
    /// A float of four bytes: it is written with the digits of four.
    Single(f32),
    Str(&'a str),
    /// Where it is in [`Contents::text`].
    MadeStr(usize, usize),
    Bytes(&'a [u8]),
    MadeBytes(usize, usize),
    List(Held),
    /// Keys and values, in turn.
    Map(Held),
    /// A name, then the number it is that of.
    Named,
    /// An encoding, or null, then bytes that are not decoded.
    Undecoded,
    /// The path of a structure.
    Path,
}

/// A file has as many of these as it has values.
#[cfg(target_pointer_width = "64")]
const _: () = assert!(size_of::<Node>() == 24);

/// What a list or a map holds.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Held {
    /// How many elements, or how many keys.
    count: usize,
    /// How many nodes in all, those that its values hold included.
    nodes: usize,
}

impl Node<'_> {
    /// How many nodes of those that follow are part of it.
    fn inside(&self) -> usize {
        match self {
            Node::List(held) | Node::Map(held) => held.nodes,
            Node::Named | Node::Undecoded => 2,
            Node::Path => 1,
            _ => 0,
        }
    }
}

/// What a value is.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Kind<'c> {
    Null,
    Bool(bool),
    /// A whole number: of a file it is within 64 bits, with or without a
    /// sign, and one that a description computes may be past them.
    Int(i128),
    Float(f64),
    Str(&'c str),
    Bytes(&'c [u8]),
    List(List<'c>),
    /// A structure, or a map that a syntax writes.
    Map(Map<'c>),
    /// A number that an enum gives a name.
    Named {
        name: &'c str,
        value: i128,
    },
    /// Text in an encoding that is not known, or that is not text in its
    /// own, as its bytes.
    Undecoded {
        encoding: Option<&'c str>,
        bytes: &'c [u8],
    },
    /// A structure that stands elsewhere in the same file: the names that
    /// lead to it from the first, joined by `/`.
    Path(&'c str),
}

/// A value of a file.
///
/// Two are equal when they hold the same, in the same order, wherever each
/// is kept: a whole number is not a float, and floats are the same when
/// their bits are.
#[derive(Clone, Copy)]
pub struct Item<'c> {
    of: &'c Contents<'c>,
    at: usize,
}

impl<'a> Contents<'a> {
    /// The value of the whole file.
    pub fn root(&self) -> Item<'_> {
        Item { of: self, at: 0 }
    }

    /// How many values there are, those that hold others and the keys
    /// included.
    pub fn len(&self) -> usize {
        self.nodes.len()
    }

    /// As JSON, on one line: see [`crate::json`].
    pub fn to_json(&self) -> String {
        let mut out = String::new();
        print::print(&mut out, self.root(), print::Style::Json).expect("a string takes it all");
        out
    }

    /// Whether there is none: no file gives this.
    pub fn is_empty(&self) -> bool {
        self.nodes.is_empty()
    }

    fn node(&self, at: usize) -> Node<'a> {
        self.nodes.get(at).copied().unwrap_or(Node::Null)
    }

    fn text_at(&self, at: usize) -> &str {
        match self.node(at) {
            Node::Str(text) => text,
            Node::MadeStr(start, end) => &self.text[start..end],
            _ => "",
        }
    }

    fn bytes_at(&self, at: usize) -> &[u8] {
        match self.node(at) {
            Node::Bytes(bytes) => bytes,
            Node::MadeBytes(start, end) => &self.bytes[start..end],
            _ => &[],
        }
    }

    fn int_at(&self, at: usize) -> i128 {
        match self.node(at) {
            Node::Int(value) => value.into(),
            Node::Unsigned(value) => value.into(),
            Node::Wide(at) => self.wide[at],
            _ => 0,
        }
    }

    /// Whether two nodes are the same, but for what they hold.
    fn same(&self, other: &Contents, at: usize, there: usize) -> bool {
        use Node::*;
        match (self.node(at), other.node(there)) {
            (Null, Null) | (Named, Named) | (Undecoded, Undecoded) | (Path, Path) => true,
            (Bool(one), Bool(two)) => one == two,
            (Int(_) | Unsigned(_) | Wide(_), Int(_) | Unsigned(_) | Wide(_)) => {
                self.int_at(at) == other.int_at(there)
            }
            (Float(one), Float(two)) => one.to_bits() == two.to_bits(),
            (Single(one), Single(two)) => one.to_bits() == two.to_bits(),
            (Str(_) | MadeStr(..), Str(_) | MadeStr(..)) => {
                self.text_at(at) == other.text_at(there)
            }
            (Bytes(_) | MadeBytes(..), Bytes(_) | MadeBytes(..)) => {
                self.bytes_at(at) == other.bytes_at(there)
            }
            (List(one), List(two)) | (Map(one), Map(two)) => one == two,
            _ => false,
        }
    }
}

impl PartialEq for Contents<'_> {
    fn eq(&self, other: &Self) -> bool {
        self.root() == other.root()
    }
}

impl PartialEq for Item<'_> {
    fn eq(&self, other: &Self) -> bool {
        // Each list or map says how many nodes it holds: two that follow
        // the same nodes hold the same.
        (0..=self.of.node(self.at).inside())
            .all(|next| self.of.same(other.of, self.at + next, other.at + next))
    }
}

/// On one line, as JSON, but for what JSON has no way to tell apart: bytes
/// are `x"00ff"`, a float is always seen to be one, a number with a name is
/// `name=1`, a structure that stands elsewhere is `@"path"`.
impl fmt::Debug for Contents<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Debug::fmt(&self.root(), f)
    }
}

impl fmt::Debug for Item<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        print::print(f, *self, print::Style::Debug)
    }
}

/// As JSON, on one line: see [`crate::json`].
impl fmt::Display for Contents<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Display::fmt(&self.root(), f)
    }
}

impl fmt::Display for Item<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        print::print(f, *self, print::Style::Json)
    }
}

impl<'c> Item<'c> {
    pub fn kind(self) -> Kind<'c> {
        let Item { of, at } = self;
        let first = Item { of, at: at + 1 };
        match of.node(at) {
            Node::Null => Kind::Null,
            Node::Bool(value) => Kind::Bool(value),
            Node::Int(_) | Node::Unsigned(_) | Node::Wide(_) => Kind::Int(of.int_at(at)),
            Node::Float(value) => Kind::Float(value),
            Node::Single(value) => Kind::Float(value.into()),
            Node::Str(_) | Node::MadeStr(..) => Kind::Str(of.text_at(at)),
            Node::Bytes(_) | Node::MadeBytes(..) => Kind::Bytes(of.bytes_at(at)),
            Node::List(held) => Kind::List(List { first, held }),
            Node::Map(held) => Kind::Map(Map { first, held }),
            Node::Named => Kind::Named {
                name: of.text_at(at + 1),
                value: of.int_at(at + 2),
            },
            Node::Undecoded => Kind::Undecoded {
                encoding: first.as_str(),
                bytes: of.bytes_at(at + 2),
            },
            Node::Path => Kind::Path(of.text_at(at + 1)),
        }
    }

    /// The value that follows it and is not in it.
    fn after(self) -> Item<'c> {
        Item {
            of: self.of,
            at: self.at + 1 + self.of.node(self.at).inside(),
        }
    }

    pub fn is_null(self) -> bool {
        matches!(self.of.node(self.at), Node::Null)
    }

    pub fn as_bool(self) -> Option<bool> {
        match self.of.node(self.at) {
            Node::Bool(value) => Some(value),
            _ => None,
        }
    }

    /// A whole number, one that has a name included.
    pub fn as_int(self) -> Option<i128> {
        match self.kind() {
            Kind::Int(value) | Kind::Named { value, .. } => Some(value),
            _ => None,
        }
    }

    /// A number, a whole one as the float nearest to it.
    pub fn as_float(self) -> Option<f64> {
        match self.kind() {
            Kind::Float(value) => Some(value),
            _ => self.as_int().map(|value| value as f64),
        }
    }

    pub fn as_str(self) -> Option<&'c str> {
        match self.of.node(self.at) {
            Node::Str(_) | Node::MadeStr(..) => Some(self.of.text_at(self.at)),
            _ => None,
        }
    }

    pub fn as_bytes(self) -> Option<&'c [u8]> {
        match self.of.node(self.at) {
            Node::Bytes(_) | Node::MadeBytes(..) => Some(self.of.bytes_at(self.at)),
            _ => None,
        }
    }

    pub fn as_list(self) -> Option<List<'c>> {
        match self.kind() {
            Kind::List(list) => Some(list),
            _ => None,
        }
    }

    pub fn as_map(self) -> Option<Map<'c>> {
        match self.kind() {
            Kind::Map(map) => Some(map),
            _ => None,
        }
    }

    /// The value of this name in a structure or a map, the last one when
    /// the name is there several times.
    pub fn get(self, name: &str) -> Option<Item<'c>> {
        let named = |(key, _): &(Item, Item)| key.as_str() == Some(name);
        self.as_map()?.filter(named).last().map(|(_, value)| value)
    }

    /// The element of this number in a list, from 0. It passes over those
    /// before it, unless none of them holds others: to look at them all,
    /// go through the [`List`].
    pub fn nth(self, index: usize) -> Option<Item<'c>> {
        let list = self.as_list()?;
        let Held { count, nodes } = list.held;
        match count == nodes {
            true => (index < count).then(|| Item {
                of: self.of,
                at: list.first.at + index,
            }),
            false => { list }.nth(index),
        }
    }
}

/// The elements of a list, in order.
#[derive(Clone, Copy)]
pub struct List<'c> {
    first: Item<'c>,
    held: Held,
}

impl<'c> Iterator for List<'c> {
    type Item = Item<'c>;

    fn next(&mut self) -> Option<Item<'c>> {
        self.held.count = self.held.count.checked_sub(1)?;
        let item = self.first;
        self.first = item.after();
        Some(item)
    }

    fn size_hint(&self) -> (usize, Option<usize>) {
        (self.held.count, Some(self.held.count))
    }
}

impl ExactSizeIterator for List<'_> {}

/// The keys and the values of a structure or a map, in the order of the
/// file. A key that comes twice is there twice.
#[derive(Clone, Copy)]
pub struct Map<'c> {
    first: Item<'c>,
    held: Held,
}

impl<'c> Iterator for Map<'c> {
    type Item = (Item<'c>, Item<'c>);

    fn next(&mut self) -> Option<(Item<'c>, Item<'c>)> {
        self.held.count = self.held.count.checked_sub(1)?;
        let key = self.first;
        let value = key.after();
        self.first = value.after();
        Some((key, value))
    }

    fn size_hint(&self) -> (usize, Option<usize>) {
        (self.held.count, Some(self.held.count))
    }
}

impl ExactSizeIterator for Map<'_> {}

impl PartialEq for List<'_> {
    fn eq(&self, other: &Self) -> bool {
        Iterator::eq(*self, *other)
    }
}

impl PartialEq for Map<'_> {
    fn eq(&self, other: &Self) -> bool {
        Iterator::eq(*self, *other)
    }
}

impl fmt::Debug for List<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_list().entries(*self).finish()
    }
}

impl fmt::Debug for Map<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_map().entries(*self).finish()
    }
}
