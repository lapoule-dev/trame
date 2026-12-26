//! The elements of a repeated field, as they are given.

use std::fmt;
use std::ops::{Deref, DerefMut, RangeBounds};
use std::sync::OnceLock;

use super::Put;
use crate::contents::Column;
use crate::expr::Value;
use crate::prim::{Kind, Prim};

/// Values that follow one another.
///
/// Numbers of one type are kept one after the other as in a file
/// ([`List::of_numbers`]), and take no more room than there. It is the same
/// list all the same: whoever looks at it value by value finds them, and it
/// is equal to one that was given them one by one. What writes or compares
/// numbers takes them all at once.
#[derive(Clone)]
pub struct List(Held);

#[derive(Clone)]
enum Held {
    Each(Vec<Put>),
    Numbers(Box<Numbers>),
}

#[derive(Clone)]
struct Numbers {
    prim: Prim,
    bytes: Vec<u8>,
    is_in_digits: bool,
    /// Each by itself, once something looks at one.
    each: OnceLock<Vec<Put>>,
}

impl Numbers {
    fn column(&self) -> Column<'_> {
        Column::new(self.prim, &self.bytes)
    }

    fn each(&self) -> &Vec<Put> {
        self.each.get_or_init(|| {
            let one = |bytes: &[u8]| {
                let word = self.prim.read(bytes).unwrap_or_default();
                match self.prim.value(word) {
                    Value::Int(number) if self.is_in_digits => Put::Word(number.to_string()),
                    Value::Int(number) => Put::Int(number),
                    Value::Float(number) => Put::Float(number),
                    _ => Put::Null,
                }
            };
            let all = self.column().bytes().chunks_exact(self.prim.size());
            all.map(one).collect()
        })
    }
}

impl List {
    /// The numbers of a column, each a number.
    pub fn of_numbers(column: Column<'_>) -> List {
        List::kept(column.prim(), column.bytes().to_vec(), false)
    }

    /// Whole numbers that a text gives in digits of ten, without a sign for
    /// those from zero on and without zeros before them: each is the
    /// [`Put::Word`] of its digits.
    pub fn of_digits(numbers: &[i64]) -> List {
        let least = numbers.iter().copied().min().unwrap_or(0);
        let most = numbers.iter().copied().max().unwrap_or(0);
        // The narrowest that has them all, which is most often that of the
        // file they are of.
        let all = [Prim::S8, Prim::S16Le, Prim::S32Le];
        let has = |prim: &Prim| prim.fits(least as u64) && prim.fits(most as u64);
        let prim = all.into_iter().find(has).unwrap_or(Prim::S64Le);
        let mut bytes = Vec::new();
        let written = prim.write_wholes(numbers, &mut bytes);
        written.expect("a type that has them all");
        List::kept(prim, bytes, true)
    }

    fn kept(prim: Prim, bytes: Vec<u8>, is_in_digits: bool) -> List {
        List(Held::Numbers(Box::new(Numbers {
            prim,
            bytes,
            is_in_digits,
            each: OnceLock::new(),
        })))
    }

    /// How many values there are.
    pub fn len(&self) -> usize {
        match &self.0 {
            Held::Each(all) => all.len(),
            Held::Numbers(numbers) => numbers.column().len(),
        }
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// The numbers, when they are kept one after the other, and whether each
    /// is given in digits.
    pub(super) fn numbers(&self) -> Option<(Column<'_>, bool)> {
        match &self.0 {
            Held::Each(_) => None,
            Held::Numbers(numbers) => Some((numbers.column(), numbers.is_in_digits)),
        }
    }

    /// Whether its values are numbers that are kept one after the other: they
    /// hold no others.
    pub fn is_numbers(&self) -> bool {
        self.numbers().is_some()
    }

    /// The values one by one from then on, to be changed.
    fn each_mut(&mut self) -> &mut Vec<Put> {
        if let Held::Numbers(numbers) = &mut self.0 {
            numbers.each();
            let each = numbers.each.take().unwrap_or_default();
            self.0 = Held::Each(each);
        }
        match &mut self.0 {
            Held::Each(all) => all,
            Held::Numbers(_) => unreachable!("they are one by one"),
        }
    }

    pub fn push(&mut self, value: Put) {
        self.each_mut().push(value);
    }

    pub fn pop(&mut self) -> Option<Put> {
        self.each_mut().pop()
    }

    pub fn insert(&mut self, at: usize, value: Put) {
        self.each_mut().insert(at, value);
    }

    pub fn remove(&mut self, at: usize) -> Put {
        self.each_mut().remove(at)
    }

    /// Puts values in the place of others.
    pub fn splice(&mut self, range: impl RangeBounds<usize>, by: impl IntoIterator<Item = Put>) {
        self.each_mut().splice(range, by);
    }
}

impl Default for List {
    fn default() -> List {
        List(Held::Each(Vec::new()))
    }
}

impl Deref for List {
    type Target = [Put];

    fn deref(&self) -> &[Put] {
        match &self.0 {
            Held::Each(all) => all,
            Held::Numbers(numbers) => numbers.each(),
        }
    }
}

impl DerefMut for List {
    fn deref_mut(&mut self) -> &mut [Put] {
        self.each_mut()
    }
}

impl From<Vec<Put>> for List {
    fn from(all: Vec<Put>) -> List {
        List(Held::Each(all))
    }
}

impl From<List> for Vec<Put> {
    fn from(mut list: List) -> Vec<Put> {
        std::mem::take(list.each_mut())
    }
}

impl FromIterator<Put> for List {
    fn from_iter<I: IntoIterator<Item = Put>>(all: I) -> List {
        List(Held::Each(all.into_iter().collect()))
    }
}

impl Extend<Put> for List {
    fn extend<I: IntoIterator<Item = Put>>(&mut self, more: I) {
        self.each_mut().extend(more);
    }
}

impl<'l> IntoIterator for &'l List {
    type Item = &'l Put;
    type IntoIter = std::slice::Iter<'l, Put>;

    fn into_iter(self) -> Self::IntoIter {
        self.iter()
    }
}

/// However each is kept.
impl PartialEq for List {
    fn eq(&self, other: &List) -> bool {
        match (self.numbers(), other.numbers()) {
            // A float is not the same as itself when it is no number.
            (Some((one, in_digits)), Some((two, too)))
                if in_digits == too
                    && one.prim() == two.prim()
                    && one.prim().kind() != Kind::Float =>
            {
                one.bytes() == two.bytes()
            }
            _ => self[..] == other[..],
        }
    }
}

impl fmt::Debug for List {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self[..].fmt(f)
    }
}
