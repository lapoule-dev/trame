//! What a file holds, in memory.
//!
//! [`Contents`] is every value of a file, in the order of the file: what
//! [`crate::json`] writes, before it is written. A structure is a map whose
//! keys are the names of its fields, and a map that a syntax writes is one
//! whose keys are what it wrote.
//!
//! The values stand in one list, each before those it holds, so a file of
//! any size takes a few allocations. Numbers of one type that follow one
//! another in the file are left there ([`Column`]): however many, they are one
//! value of that list. Text and bytes are borrowed from the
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
mod column;
mod does;
mod event;
mod hold;
mod leaf;
mod mean;
mod pass;
pub(crate) mod print;
mod shown;
mod walk;

use std::fmt;

use crate::prim::{self, Prim};

pub use build::{Builder, Opened};
pub use column::Column;
pub use event::Event;
pub(crate) use leaf::{bits, kept};
pub use pass::{Pass, Stopped};
pub use print::{Json, quoted};
pub(crate) use print::{name as key, name_of};
pub use shown::Shown;
pub(crate) use walk::within;
pub use walk::{Filled, Malformed, NoValue, Unwritten, contents, with_computed};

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
    /// How many numbers the columns hold.
    in_columns: usize,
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
    /// A list too.
    Column(Column<'a>),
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

impl<'a> Node<'a> {
    fn of_unsigned(value: u64) -> Node<'a> {
        i64::try_from(value).map_or(Node::Unsigned(value), Node::Int)
    }

    /// The word that a number is read as.
    #[inline]
    fn of_number(prim: Prim, word: u64) -> Node<'a> {
        match prim.kind() {
            prim::Kind::Float if prim.size() == 4 => Node::Single(f32::from_bits(word as u32)),
            prim::Kind::Float => Node::Float(f64::from_bits(word)),
            prim::Kind::Signed => Node::Int(word as i64),
            prim::Kind::Unsigned => Node::of_unsigned(word),
        }
    }

    /// What it is when it says all of it.
    #[inline]
    fn alone(self) -> Option<Kind<'a>> {
        Some(match self {
            Node::Null => Kind::Null,
            Node::Bool(value) => Kind::Bool(value),
            Node::Int(value) => Kind::Int(value.into()),
            Node::Unsigned(value) => Kind::Int(value.into()),
            Node::Float(value) => Kind::Float(value),
            Node::Single(value) => Kind::Single(value),
            Node::Str(text) => Kind::Str(text),
            Node::Bytes(bytes) => Kind::Bytes(bytes),
            _ => return None,
        })
    }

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
    /// A float of four bytes: it is written with the digits of four.
    Single(f32),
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
    /// One more than its place in the column that stands there, when it is
    /// a number of one.
    element: usize,
}

impl<'a> Contents<'a> {
    /// The value of the whole file.
    pub fn root(&self) -> Item<'_> {
        self.item(0)
    }

    fn item(&self, at: usize) -> Item<'_> {
        let (of, element) = (self, 0);
        Item { of, at, element }
    }

    /// How many values there are, those that hold others and the keys
    /// included.
    pub fn len(&self) -> usize {
        self.nodes.len() + self.in_columns
    }

    /// As JSON, on one line: see [`crate::json`].
    pub fn to_json(&self) -> String {
        let mut json = Json::default();
        self.root().tell(|event| json.write(event));
        json.finish()
    }

    /// Whether there is none: no file gives this.
    pub fn is_empty(&self) -> bool {
        self.nodes.is_empty()
    }

    fn node(&self, at: usize) -> Node<'a> {
        self.nodes.get(at).copied().unwrap_or(Node::Null)
    }

    fn text_at(&self, at: usize) -> &str {
        self.text_of(self.node(at))
    }

    fn text_of<'c>(&'c self, node: Node<'c>) -> &'c str {
        match node {
            Node::Str(text) => text,
            Node::MadeStr(start, end) => &self.text[start..end],
            _ => "",
        }
    }

    fn bytes_at(&self, at: usize) -> &[u8] {
        self.bytes_of(self.node(at))
    }

    fn bytes_of<'c>(&'c self, node: Node<'c>) -> &'c [u8] {
        match node {
            Node::Bytes(bytes) => bytes,
            Node::MadeBytes(start, end) => &self.bytes[start..end],
            _ => &[],
        }
    }

    fn int_at(&self, at: usize) -> i128 {
        self.int_of(self.node(at))
    }

    fn int_of(&self, node: Node) -> i128 {
        match node {
            Node::Int(value) => value.into(),
            Node::Unsigned(value) => value.into(),
            Node::Wide(at) => self.wide[at],
            _ => 0,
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
        use Node::*;
        // Each list or map says how many it holds: two whose nodes are the
        // same one after the other, as far as they hold some, are the same.
        let (mut one, mut two, mut left) = (*self, *other, 1);
        while left > 0 {
            left -= 1;
            let nodes = (one.node(), two.node());
            let same = match nodes {
                (Null, Null) => true,
                (Bool(one), Bool(two)) => one == two,
                (Int(_) | Unsigned(_) | Wide(_), Int(_) | Unsigned(_) | Wide(_)) => {
                    one.of.int_of(nodes.0) == two.of.int_of(nodes.1)
                }
                (Float(one), Float(two)) => one.to_bits() == two.to_bits(),
                (Single(one), Single(two)) => one.to_bits() == two.to_bits(),
                (Str(_) | MadeStr(..), Str(_) | MadeStr(..)) => {
                    one.of.text_of(nodes.0) == two.of.text_of(nodes.1)
                }
                (Bytes(_) | MadeBytes(..), Bytes(_) | MadeBytes(..)) => {
                    one.of.bytes_of(nodes.0) == two.of.bytes_of(nodes.1)
                }
                (Column(a), Column(b)) if a.prim() == b.prim() => {
                    if a.bytes() != b.bytes() {
                        return false;
                    }
                    (one, two) = (one.after(), two.after());
                    continue;
                }
                (List(_) | Column(_), List(_) | Column(_)) | (Map(_), Map(_)) => {
                    let (held, other) = (one.count_in(), two.count_in());
                    left += held;
                    held == other
                }
                (Named, Named) | (Undecoded, Undecoded) | (Path, Path) => {
                    left += one.count_in();
                    true
                }
                _ => false,
            };
            if !same {
                return false;
            }
            (one, two) = (one.following(), two.following());
        }
        true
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
    fn node(self) -> Node<'c> {
        match (self.of.node(self.at), self.element.checked_sub(1)) {
            (Node::Column(column), Some(index)) => column.node(index),
            (node, _) => node,
        }
    }

    /// The first value in it.
    fn first(self) -> Item<'c> {
        let within = matches!(self.node(), Node::Column(_));
        Item {
            at: self.at + usize::from(!within),
            element: usize::from(within),
            ..self
        }
    }

    pub fn kind(self) -> Kind<'c> {
        let (of, node) = (self.of, self.node());
        if let Some(kind) = node.alone() {
            return kind;
        }
        match node {
            Node::Wide(at) => Kind::Int(of.wide[at]),
            Node::MadeStr(..) => Kind::Str(of.text_of(node)),
            Node::MadeBytes(..) => Kind::Bytes(of.bytes_of(node)),
            Node::List(Held { count, .. }) => Kind::List(self.list(count)),
            Node::Column(column) => Kind::List(self.list(column.len())),
            Node::Map(Held { count, .. }) => Kind::Map(Map {
                first: self.first(),
                count,
            }),
            Node::Named => Kind::Named {
                name: of.text_at(self.at + 1),
                value: of.int_at(self.at + 2),
            },
            Node::Undecoded => Kind::Undecoded {
                encoding: self.first().as_str(),
                bytes: of.bytes_at(self.at + 2),
            },
            Node::Path => Kind::Path(of.text_at(self.at + 1)),
            // The others say all that they are.
            _ => Kind::Null,
        }
    }

    fn list(self, count: usize) -> List<'c> {
        let first = self.first();
        List { first, count }
    }

    /// How many values follow it that are part of it, and of none that is.
    fn count_in(self) -> usize {
        match self.node() {
            Node::List(held) => held.count,
            Node::Map(held) => 2 * held.count,
            Node::Column(column) => column.len(),
            Node::Named | Node::Undecoded => 2,
            Node::Path => 1,
            _ => 0,
        }
    }

    /// The value that follows it, in it when it holds some.
    fn following(self) -> Item<'c> {
        match self.node() {
            Node::Column(column) if !column.is_empty() => self.first(),
            _ if self.element == 0 => self.of.item(self.at + 1),
            _ => self.after(),
        }
    }

    /// The value that follows it and is not in it. After the last number of
    /// a column it is what follows the column.
    fn after(self) -> Item<'c> {
        let node = self.of.node(self.at);
        match node {
            Node::Column(column) if (1..column.len()).contains(&self.element) => Item {
                element: self.element + 1,
                ..self
            },
            _ => self.of.item(self.at + 1 + node.inside()),
        }
    }

    pub fn is_null(self) -> bool {
        matches!(self.node(), Node::Null)
    }

    pub fn as_bool(self) -> Option<bool> {
        match self.node() {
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
            Kind::Single(value) => Some(value.into()),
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

    /// The numbers of a list, when they follow one another in the file.
    pub fn as_column(self) -> Option<Column<'c>> {
        match self.node() {
            Node::Column(column) => Some(column),
            _ => None,
        }
    }

    /// The element of this number in a list, from 0. It passes over those
    /// before it, unless none of them holds others: to look at them all,
    /// go through the [`List`].
    pub fn nth(self, index: usize) -> Option<Item<'c>> {
        let (first, there) = (self.first(), index < self.count_in());
        match self.node() {
            Node::Column(_) => there.then(|| Item {
                element: 1 + index,
                ..first
            }),
            Node::List(Held { count, nodes }) if count == nodes => {
                there.then(|| self.of.item(first.at + index))
            }
            _ => self.as_list()?.nth(index),
        }
    }
}

/// The elements of a list, in order.
#[derive(Clone, Copy)]
pub struct List<'c> {
    first: Item<'c>,
    count: usize,
}

impl<'c> Iterator for List<'c> {
    type Item = Item<'c>;

    fn next(&mut self) -> Option<Item<'c>> {
        self.count = self.count.checked_sub(1)?;
        let item = self.first;
        self.first = item.after();
        Some(item)
    }

    fn size_hint(&self) -> (usize, Option<usize>) {
        (self.count, Some(self.count))
    }
}

impl ExactSizeIterator for List<'_> {}

/// The keys and the values of a structure or a map, in the order of the
/// file. A key that comes twice is there twice.
#[derive(Clone, Copy)]
pub struct Map<'c> {
    first: Item<'c>,
    count: usize,
}

impl<'c> Iterator for Map<'c> {
    type Item = (Item<'c>, Item<'c>);

    fn next(&mut self) -> Option<(Item<'c>, Item<'c>)> {
        self.count = self.count.checked_sub(1)?;
        let key = self.first;
        let value = key.after();
        self.first = value.after();
        Some((key, value))
    }

    fn size_hint(&self) -> (usize, Option<usize>) {
        (self.count, Some(self.count))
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
