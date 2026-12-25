//! Numbers of one type that follow one another in the file.

use super::{Kind, Node};
use crate::prim::{Number, Prim};

/// The elements of a list that are numbers, as they are in the file: one
/// after the other, of one type. They take no room but there.
///
/// [`Column::numbers`] gives them all at once, which is many times faster
/// than one by one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Column<'c> {
    prim: Prim,
    bytes: &'c [u8],
}

impl<'c> Column<'c> {
    /// The numbers that these bytes are: what is left after the last whole
    /// one is none.
    pub fn new(prim: Prim, bytes: &'c [u8]) -> Column<'c> {
        let whole = bytes.len() - bytes.len() % prim.size();
        let bytes = &bytes[..whole];
        Column { prim, bytes }
    }

    /// The type that each is of.
    pub fn prim(self) -> Prim {
        self.prim
    }

    pub fn bytes(self) -> &'c [u8] {
        self.bytes
    }

    pub fn len(self) -> usize {
        self.bytes.len() / self.prim.size()
    }

    pub fn is_empty(self) -> bool {
        self.bytes.is_empty()
    }

    /// All of them, when that is the type that they are of: `i16` for those
    /// of two bytes with a sign, whatever the order of the bytes.
    pub fn numbers<T: Number>(self) -> Option<Vec<T>> {
        T::all(self.prim, self.bytes)
    }

    /// The number at a place, as any other value.
    pub(super) fn node<'a>(self, index: usize) -> Node<'a> {
        let bytes = self.bytes.get(index * self.prim.size()..);
        let word = bytes.and_then(|bytes| self.prim.read(bytes));
        word.map_or(Node::Null, |word| Node::of_number(self.prim, word))
    }

    /// The same, as it is told.
    pub(super) fn kind<'a>(self, index: usize) -> Kind<'a> {
        self.node(index).alone().unwrap_or(Kind::Null)
    }
}
