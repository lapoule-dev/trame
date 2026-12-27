//! Numbers of one type that follow one another in the file.

use super::{Kind, Node};
use crate::prim::{self, Number, Prim};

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

    /// All of them when they are whole and 64 bits with a sign hold each.
    pub(crate) fn wholes(self) -> Option<Vec<i64>> {
        if self.prim.kind() == prim::Kind::Float {
            return None;
        }
        let mut words = Vec::with_capacity(self.len());
        self.prim
            .read_column(self.bytes, self.prim.size(), 0, &mut words)?;
        let all: Vec<i64> = words.into_iter().map(|word| word as i64).collect();
        // One without a sign that is past them has the highest bit.
        let is_past = self.prim.kind() == prim::Kind::Unsigned && all.iter().any(|one| *one < 0);
        (!is_past).then_some(all)
    }

    /// Whether one of them is a float that is no number.
    pub(crate) fn has_nan(self) -> bool {
        fn any<const N: usize>(bytes: &[u8], is_nan: impl Fn([u8; N]) -> bool) -> bool {
            let all = bytes.as_chunks().0.iter();
            all.fold(false, |any, one| any | is_nan(*one))
        }
        match self.prim {
            Prim::F32Le => any(self.bytes, |one| f32::from_le_bytes(one).is_nan()),
            Prim::F32Be => any(self.bytes, |one| f32::from_be_bytes(one).is_nan()),
            Prim::F64Le => any(self.bytes, |one| f64::from_le_bytes(one).is_nan()),
            Prim::F64Be => any(self.bytes, |one| f64::from_be_bytes(one).is_nan()),
            _ => false,
        }
    }

    /// All of them when they are floats.
    pub(crate) fn floats(self) -> Option<Vec<f64>> {
        let singles = |all: Vec<f32>| all.into_iter().map(f64::from).collect();
        self.numbers().or_else(|| self.numbers().map(singles))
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
