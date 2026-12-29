//! A number that says how far what follows it goes: one of the values that
//! fit in what is left of its stream.
//!
//! A run refuses a size that goes past the end of its stream, a size below
//! nothing, and elements that are not all there. A count below nothing is
//! not refused: it is a count of no element. A whole number that such a
//! size or such a count is made of is therefore not any value of its
//! width: it is one of those for which what it sizes fits. The decoder
//! knows which they are when it gets to the number, since it knows how
//! many bytes are left in the stream: the length of the file is paid
//! first, a structure in bytes of its own has a size that was decoded, and
//! the decoder is where the reader is. Where the bytes themselves tell the
//! size, by a terminator or by padding, they are all paid before the number
//! is read from them ([`crate::next`]), and it is then known.
//!
//! # What is counted
//!
//! The number is a field of a sequence, without a repeat. What it sizes is
//! the first field after it in the same sequence, without an `if`, whose
//! size, or whose count when it is repeated so many times, is the number,
//! times a constant, plus a constant, and nothing else: `len`, `len - 2`,
//! `4 * (n + 1)`. Any other expression names something that this rule
//! does not have, and the number is then any value of its width, which
//! the run may all take as far as the rule can tell.
//!
//! The run keeps a size as 64 bits, and takes what a product leaves there:
//! `n * 2` is the same size for two values of a number of eight bytes. So
//! the number is any value of its width too, unless one of these holds:
//!
//! - each step of the expression holds in 64 bits with a sign, for the
//!   least and for the greatest value of the type, and so for all those
//!   between: the run then has what the expression says;
//! - the size is the number, or the number less a constant. The 64 bits of
//!   the number are then those of the size and of the constant added, and
//!   no two values give one size. A value whose size does not hold with a
//!   sign is refused.
//!
//! With `left` bytes in the stream after the number, the values counted
//! are those for which the bytes sized, `s`, are such that
//!
//! - `s` is not below nothing, and with the least that the fields between
//!   the two and the fields after take, it is not more than `left`. Every
//!   number whose count is below nothing sizes nothing, and is counted
//!   wherever nothing may be sized;
//! - where the sequence is that of the first type, nothing may be left
//!   after it, since a file that is not read to its end has no score:
//!   with the most that the other fields take, `s` is not less than what
//!   has to be filled;
//! - where the sequence is that of an element which is repeated to the end
//!   of the stream, what is left after the element is nothing, or as much
//!   as one more element takes at least: a size that leaves less is
//!   refused when the next element is read. So the end of a repetition
//!   that has to fall on the end of the stream is counted: the last
//!   length of a chain is one of the few that end there;
//! - anywhere else, only the first bound holds.
//!
//! How many bytes a field takes at least and at most is read from the
//! description: a number its width, fixed bytes their length,
//! bytes of a size that is a constant that size, a type the sum of its
//! fields, a field under `if` nothing at least. What is not known is
//! nothing at least and anything at most.
//!
//! # Why nothing is given away
//!
//! The values counted hold every value that a file that is read may have
//! there: the bounds are those that the run checks, or weaker. Under the
//! code of what the description allows, the number is one of the `K`
//! values counted, all as likely, and costs `log2 K` bits: at each number
//! the files that are read share one among at most `K`, so that the
//! `2^-free` of the files of one length still add up to one at most. With
//! a `valid` that says which values are allowed, the values counted are
//! those that are allowed and fit.
//!
//! Under the code that learns, nothing changes: the coder of the field
//! learns among the values of its width, or among those that its `valid`
//! allows, which is a code whatever fits. How many values fit changes from
//! one place to the next, and a coder that learns among them is not
//! written.
//!
//! A chain of records, each a length and what it measures, to the end of
//! the file, is so determined record by record: a length of 16 bits in a
//! file of 200 bytes is one of 200 values at most, where it was one of
//! 65 536, and the bits determined grow with the records of one file as
//! they do from file to file.
//!
//! # Asking without a description
//!
//! A search that looks at a number as what sizes the bytes after it needs
//! no description, no plan and no run to know what the number would cost:
//! [`Fit::sizes`] says what the number is and what it sizes, and
//! [`Fit::free_bits`] gives the bits of one place from how many bytes its
//! stream has after the number. That is a few operations a place, whatever
//! the size of the file. It is the function that a score calls.

use trame_core::expr::{BinOp, Expr, UnOp};
use trame_core::model::deps::Deps;
use trame_core::model::tree::Tree;
use trame_core::model::{Attr, Extent, Number, Repeat, Size, What};
use trame_core::prim::Kind as NumberKind;

use crate::code::Whole;
use crate::rules::Allowed;

/// How many bytes something takes: at least, and at most when that is
/// known.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Takes {
    pub least: u64,
    pub most: Option<u64>,
}

impl Takes {
    /// No byte.
    pub const NOTHING: Takes = Takes::exactly(0);
    /// Of which nothing is known.
    pub const UNKNOWN: Takes = Takes {
        least: 0,
        most: None,
    };

    /// So many bytes, whatever is read.
    pub const fn exactly(bytes: u64) -> Takes {
        Takes {
            least: bytes,
            most: Some(bytes),
        }
    }

    /// This, then that.
    fn then(self, other: Takes) -> Takes {
        Takes {
            least: self.least.saturating_add(other.least),
            most: match (self.most, other.most) {
                (Some(one), Some(other)) => one.checked_add(other),
                _ => None,
            },
        }
    }

    /// This, so many times.
    fn times(self, count: u64) -> Takes {
        Takes {
            least: self.least.saturating_mul(count),
            most: self.most.and_then(|most| most.checked_mul(count)),
        }
    }

    /// This or nothing.
    fn or_nothing(self) -> Takes {
        Takes {
            least: 0,
            most: self.most,
        }
    }

    /// Whether it is so many bytes whatever is read.
    fn is_exact(self) -> bool {
        self.most == Some(self.least)
    }
}

/// How many times the types that hold each other are gone through at most:
/// what one takes at least is then told from what those that it holds do.
const ROUNDS: usize = 64;

/// How many bytes each type of a library takes.
pub(crate) struct Sizes<'t, 'a> {
    tree: &'t Tree<'a>,
    /// What each type takes, by its place in the tree.
    types: Vec<Takes>,
}

impl<'t, 'a> Sizes<'t, 'a> {
    /// Each type is gone through once, after all those that it holds. Types
    /// that hold each other are gone through together, from nothing known of
    /// them, until that tells nothing more, and [`ROUNDS`] times at most:
    /// what is told each time is so.
    pub(crate) fn of(tree: &'t Tree<'a>, deps: &Deps) -> Sizes<'t, 'a> {
        let types = vec![Takes::UNKNOWN; tree.nodes().len()];
        let mut sizes = Sizes { tree, types };
        for component in deps.components() {
            let rounds = match component.len() {
                1 => 1,
                _ => ROUNDS,
            };
            for _ in 0..rounds {
                let seq = |ty: usize| sizes.all(ty, &tree.nodes()[ty].ty.seq);
                let taken: Vec<Takes> = component.iter().map(|&ty| seq(ty)).collect();
                let mut told = false;
                for (&ty, takes) in component.iter().zip(taken) {
                    told |= sizes.types[ty] != takes;
                    sizes.types[ty] = takes;
                }
                if !told {
                    break;
                }
            }
        }
        sizes
    }

    /// The bytes that some fields of the sequence of a type take together.
    fn all(&self, ty: usize, seq: &[Attr]) -> Takes {
        let each = seq.iter().map(|attr| self.takes(ty, attr));
        each.fold(Takes::NOTHING, Takes::then)
    }

    /// The bytes that one element of a field takes: the field without its
    /// repeat and its `if`.
    fn element(&self, ty: usize, attr: &Attr) -> Takes {
        match &attr.extent {
            Some(Extent::Sized {
                size: Size::Bytes(Expr::Int(size)),
                ..
            }) => return u64::try_from(*size).map_or(Takes::UNKNOWN, Takes::exactly),
            Some(Extent::Sized { .. } | Extent::Terminated(_)) => return Takes::UNKNOWN,
            None => {}
        }
        match &attr.what {
            What::Number(number) => Takes::exactly(number.size() as u64),
            What::Magic(bytes) => Takes::exactly(bytes.len() as u64),
            // Bits share the bytes of those before them.
            What::Bits { width, .. } => Takes {
                least: 0,
                most: Some(u64::from(*width).div_ceil(8)),
            },
            What::User { path, .. } => {
                let found = self.tree.find_type(ty, path);
                found.map_or(Takes::UNKNOWN, |found| self.types[found])
            }
            _ => Takes::UNKNOWN,
        }
    }

    /// How many bytes a field of a type takes in the stream of its sequence.
    fn takes(&self, ty: usize, attr: &Attr) -> Takes {
        let one = self.element(ty, attr);
        let many = match &attr.repeat {
            None => one,
            Some(Repeat::Times(Expr::Int(count))) => {
                u64::try_from(*count).map_or(Takes::UNKNOWN, |count| one.times(count))
            }
            Some(Repeat::Times(_) | Repeat::ToEnd | Repeat::Until(_) | Repeat::Many { .. }) => {
                Takes::UNKNOWN
            }
        };
        match attr.cond {
            Some(_) => many.or_nothing(),
            None => many,
        }
    }

    /// How many bytes one element of a field that is repeated takes at least.
    pub(crate) fn round(&self, ty: usize, attr: &Attr) -> u64 {
        self.element(ty, attr).least
    }
}

/// An expression as a number times a constant plus a constant, when it is
/// made of the number, of constants, and of sums, differences and products
/// by a constant: `(times, plus)`. None where the 64 bits that a run keeps
/// of it may be those of another number, the number being from `low` to
/// `high`.
fn sized(expr: &Expr, name: &str, (low, high): (i128, i128)) -> Option<(i128, i128)> {
    let word = i128::from(i64::MIN)..=i128::from(i64::MAX);
    let mut holds = true;
    let (times, plus) = affine(expr, name, &mut |(times, plus)| {
        let ends = [low, high].map(|end| end.checked_mul(times)?.checked_add(plus));
        holds &= ends
            .iter()
            .all(|end| end.is_some_and(|end| word.contains(&end)));
    })?;
    let less = times == 1 && plus <= 0 && word.contains(&plus);
    (holds || less).then_some((times, plus))
}

/// The same whatever the numbers, with each step on the way told.
fn affine(expr: &Expr, name: &str, step: &mut impl FnMut((i128, i128))) -> Option<(i128, i128)> {
    let found = match expr {
        Expr::Int(value) => Some((0, *value)),
        Expr::Name(found) if found == name => Some((1, 0)),
        Expr::Unary(UnOp::Neg, of) => {
            let (times, plus) = affine(of, name, step)?;
            Some((times.checked_neg()?, plus.checked_neg()?))
        }
        Expr::Binary(op, left, right) => {
            let (left, right) = (affine(left, name, step)?, affine(right, name, step)?);
            match op {
                BinOp::Add => Some((left.0.checked_add(right.0)?, left.1.checked_add(right.1)?)),
                BinOp::Sub => Some((left.0.checked_sub(right.0)?, left.1.checked_sub(right.1)?)),
                BinOp::Mul => {
                    let (by, of) = match (left, right) {
                        ((0, by), of) | (of, (0, by)) => (by, of),
                        _ => return None,
                    };
                    Some((of.0.checked_mul(by)?, of.1.checked_mul(by)?))
                }
                _ => None,
            }
        }
        _ => None,
    }?;
    step(found);
    Some(found)
}

/// What a field that holds others is to the bytes that are left where its
/// fields are read.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Hold {
    /// It is read in the stream of what holds it.
    Same,
    /// It is read in bytes of its own, which end where it ends.
    Own,
    /// Its elements go to the end of the stream, each of so many bytes at
    /// least.
    ToEnd(u64),
}

/// What may be left of a stream after the sequence that holds a number.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tail {
    /// Nothing: the sequence is that of the first type, and a file is read
    /// to its end.
    Nothing,
    /// Nothing, or so many bytes at least: the sequence is that of an
    /// element which is repeated to the end of the stream.
    Rounds(u64),
    /// Anything.
    Any,
}

/// A whole number that sizes a field after it in its sequence.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Fit {
    /// What it sizes takes `unit * (times * value + plus)` bytes: exactly,
    /// or at least.
    times: i128,
    plus: i128,
    unit: u64,
    exact: bool,
    /// Whether it counts elements: a count below nothing is none of them,
    /// and a size below nothing is refused.
    counts: bool,
    /// What the fields between the two take, and those after.
    between: Takes,
    after: Takes,
    /// The values of its type.
    low: i128,
    high: i128,
    /// The values that its `valid` allows, when it says so.
    allowed: Option<Allowed>,
}

/// The least and the greatest value of a whole number of so many bits.
pub(crate) fn range(bits: u32, signed: bool) -> (i128, i128) {
    match signed {
        true => (-(1i128 << (bits - 1)), (1i128 << (bits - 1)) - 1),
        false => (0, (1i128 << bits) - 1),
    }
}

/// What the word that a run keeps of a whole number is worth: a number with
/// a sign has it on every bit that is above its own.
pub(crate) fn value_of(word: u64, signed: bool) -> i128 {
    match signed {
        true => i128::from(word as i64),
        false => i128::from(word),
    }
}

/// `value / by`, rounded down and rounded up: `by` is above nothing.
fn floor(value: i128, by: i128) -> i128 {
    value.div_euclid(by)
}

fn ceil(value: i128, by: i128) -> i128 {
    -(-value).div_euclid(by)
}

impl Fit {
    /// A whole number of so many bits, signed or not, that says how many
    /// bytes follow it: `unit * (times * value + plus)`, with nothing
    /// around them. None when more of the number is not more bytes, or when
    /// there is no such number.
    pub fn sizes(bits: u32, signed: bool, (times, plus): (i128, i128), unit: u64) -> Option<Fit> {
        if times < 1 || unit < 1 || !(1..=64).contains(&bits) {
            return None;
        }
        let (low, high) = range(bits, signed);
        Some(Fit {
            times,
            plus,
            unit,
            exact: true,
            counts: false,
            between: Takes::NOTHING,
            after: Takes::NOTHING,
            low,
            high,
            allowed: None,
        })
    }

    /// The same, where the number says how many elements of `unit` bytes
    /// follow it: below nothing it says that there is none, where a size
    /// below nothing is refused.
    pub fn counting(self) -> Fit {
        Fit {
            counts: true,
            ..self
        }
    }

    /// The same, where the fields of its sequence take so many bytes
    /// between the number and what it sizes, and after that.
    pub fn around(self, between: Takes, after: Takes) -> Fit {
        Fit {
            between,
            after,
            ..self
        }
    }

    /// The bits of the number at a place where so many bytes of its stream
    /// follow it, under the code of what the description allows: the
    /// logarithm of how many values fit, and the width of the number when
    /// all do.
    pub fn free_bits(&self, left: u64, tail: Tail) -> f64 {
        let width = (self.high.abs_diff(self.low) + 1).ilog2();
        Whole::among_bits(width, self.count(left, tail, true))
    }

    /// What the field at `place` of the sequence of a type sizes, when it
    /// is a whole number that sizes something.
    pub(crate) fn of(sizes: &Sizes, ty: usize, place: usize) -> Option<Fit> {
        let seq = &sizes.tree.nodes()[ty].ty.seq;
        let attr = seq.get(place)?;
        let name = attr.id.as_ref()?;
        if attr.repeat.is_some() {
            return None;
        }
        let (low, high) = match &attr.what {
            // A model may hold a width that no number has: it is no type
            // that is read.
            What::Number(number) if !(1..=8).contains(&number.size()) => return None,
            What::Number(number) => {
                let kind = match number {
                    Number::Exact(prim) => prim.kind(),
                    Number::Default { kind, .. } => *kind,
                };
                let bits = 8 * number.size() as u32;
                match kind {
                    NumberKind::Unsigned => range(bits, false),
                    NumberKind::Signed => range(bits, true),
                    NumberKind::Float => return None,
                }
            }
            What::Bits { width, .. } => range(u32::from(*width).min(64), false),
            _ => return None,
        };
        let later = seq.iter().enumerate().skip(place + 1);
        for (at, after) in later {
            if after.cond.is_some() {
                continue;
            }
            let found = match (&after.extent, &after.repeat) {
                (
                    Some(Extent::Sized {
                        size: Size::Bytes(size),
                        ..
                    }),
                    None,
                ) => sized(size, name, (low, high)).map(|by| (by, 1, true, false)),
                (_, Some(Repeat::Times(count))) => sized(count, name, (low, high)).and_then(|by| {
                    let one = sizes.element(ty, after);
                    (one.least > 0).then_some((by, one.least, one.is_exact(), true))
                }),
                _ => None,
            };
            let Some(((times, plus), unit, exact, counts)) = found else {
                continue;
            };
            if times < 1 {
                continue;
            }
            return Some(Fit {
                times,
                plus,
                unit,
                exact,
                counts,
                between: sizes.all(ty, &seq[place + 1..at]),
                after: sizes.all(ty, &seq[at + 1..]),
                low,
                high,
                allowed: None,
            });
        }
        None
    }

    /// The same, of a number whose `valid` allows these values only.
    pub(crate) fn allowing(self, allowed: Option<Allowed>) -> Fit {
        Fit { allowed, ..self }
    }

    /// The values for which what is sized takes from `least` to `most`
    /// bytes: the first and the last, when there is one.
    fn values(&self, least: i128, most: i128) -> Option<(i128, i128)> {
        // Nothing fits where not even nothing does.
        if most < 0 {
            return None;
        }
        let unit = i128::from(self.unit);
        // So many units: all of those that are whole, when the bytes are
        // taken exactly.
        let (first, last) = match self.exact {
            true => (ceil(least.max(0), unit), floor(most, unit)),
            false => (0, floor(most, unit)),
        };
        let first = match self.counts && first <= 0 {
            // Any count below nothing is that of no element.
            true => self.low,
            false => ceil(first.checked_sub(self.plus)?, self.times).max(self.low),
        };
        let last = floor(last.checked_sub(self.plus)?, self.times).min(self.high);
        (first <= last).then_some((first, last))
    }

    /// The values that fit when `left` bytes follow the number in its
    /// stream, with what may be left after its sequence: two ranges at
    /// most, which do not meet.
    pub(crate) fn ranges(&self, left: u64, tail: Tail) -> [Option<(i128, i128)>; 2] {
        let left = i128::from(left);
        let (between, after) = (self.between, self.after);
        let most = left - i128::from(between.least) - i128::from(after.least);
        // What is sized when nothing is left after the sequence.
        let filled = match (between.most, after.most, self.exact) {
            (Some(between), Some(after), true) => left - i128::from(between) - i128::from(after),
            _ => 0,
        };
        match tail {
            Tail::Any => [self.values(0, most), None],
            Tail::Nothing => [self.values(filled, most), None],
            Tail::Rounds(round) => {
                let last = self.values(filled, most);
                let more = self.values(0, most - i128::from(round));
                match (last, more) {
                    // The two as one, when they meet.
                    (Some(last), Some(more)) if last.0 <= more.1 + 1 => {
                        [Some((more.0.min(last.0), last.1.max(more.1))), None]
                    }
                    both => [both.0, both.1],
                }
            }
        }
    }

    /// How many values fit when `left` bytes follow the number in its
    /// stream, with what may be left after its sequence. With `allowed`,
    /// those that the `valid` of the number allows too.
    pub(crate) fn count(&self, left: u64, tail: Tail, allowed: bool) -> u128 {
        let within = |(first, last): (i128, i128)| match &self.allowed {
            Some(allowed_values) if allowed => allowed_values.count(first, last),
            _ => last.abs_diff(first) + 1,
        };
        let ranges = self.ranges(left, tail);
        ranges.into_iter().flatten().map(within).sum()
    }

    /// Whether a value, given as the word that a run keeps, is one of those
    /// counted: it is so in every file that a run reads, or what is counted
    /// is no code.
    pub(crate) fn has(&self, word: u64, left: u64, tail: Tail) -> bool {
        let value = value_of(word, self.low < 0);
        let mut ranges = self.ranges(left, tail).into_iter().flatten();
        ranges.any(|(first, last)| (first..=last).contains(&value))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn name(name: &str) -> Box<Expr> {
        Box::new(Expr::Name(name.into()))
    }

    fn int(value: i128) -> Box<Expr> {
        Box::new(Expr::Int(value))
    }

    #[test]
    fn a_size_is_a_number_times_a_constant_plus_a_constant_or_nothing() {
        let byte = |expr: &Expr, name: &str| sized(expr, name, (0, 255));
        let less = Expr::Binary(BinOp::Sub, name("len"), int(2));
        assert_eq!(byte(&less, "len"), Some((1, -2)));
        let more = Expr::Binary(BinOp::Add, name("n"), int(1));
        let scaled = Expr::Binary(BinOp::Mul, int(4), Box::new(more.clone()));
        assert_eq!(byte(&scaled, "n"), Some((4, 4)));
        assert_eq!(byte(&Expr::Name("other".into()), "n"), None);
        let squared = Expr::Binary(BinOp::Mul, name("n"), name("n"));
        assert_eq!(byte(&squared, "n"), None);
        let halved = Expr::Binary(BinOp::Div, name("n"), int(2));
        assert_eq!(byte(&halved, "n"), None);
        // A step that does not hold in 64 bits for some value: the last one,
        // one before it, and one of constants alone.
        let by = |of: Expr, by: i128| Expr::Binary(BinOp::Mul, Box::new(of), int(by));
        let n = || Expr::Name("n".into());
        assert_eq!(byte(&by(n(), 1 << 55), "n"), Some((1 << 55, 0)));
        assert_eq!(byte(&by(n(), 1 << 56), "n"), None);
        let back = Expr::Binary(
            BinOp::Sub,
            Box::new(by(n(), 1 << 56)),
            Box::new(by(n(), 1 << 56)),
        );
        assert_eq!(byte(&back, "n"), None);
        let constant = by(Expr::Int(1 << 62), 2);
        let constant = Expr::Binary(BinOp::Sub, Box::new(constant.clone()), Box::new(constant));
        let shifted = Expr::Binary(BinOp::Add, name("n"), Box::new(constant));
        assert_eq!(byte(&shifted, "n"), Some((1, 0)));
        assert_eq!(byte(&by(shifted, 2), "n"), None);
        // A number of eight bytes: itself, and less a constant.
        let word = |expr: &Expr| sized(expr, "n", (0, (1 << 64) - 1));
        assert_eq!(word(&n()), Some((1, 0)));
        assert_eq!(
            word(&Expr::Binary(BinOp::Sub, name("n"), int(8))),
            Some((1, -8))
        );
        assert_eq!(word(&more), None);
        assert_eq!(word(&by(n(), 2)), None);
    }

    /// A number of one byte that sizes bytes, with these fields around.
    fn fit(plus: i128, between: Takes, after: Takes) -> Fit {
        Fit {
            times: 1,
            plus,
            unit: 1,
            exact: true,
            counts: false,
            between,
            after,
            low: 0,
            high: 255,
            allowed: None,
        }
    }

    #[test]
    fn the_values_that_fit_are_counted_with_what_stands_around() {
        let alone = fit(0, Takes::NOTHING, Takes::NOTHING);
        // Any size up to what is left; one when nothing may be left; all
        // but those that leave less than an element.
        assert_eq!(alone.count(10, Tail::Any, false), 11);
        assert_eq!(alone.count(10, Tail::Nothing, false), 1);
        assert_eq!(alone.count(10, Tail::Rounds(3), false), 9);
        assert_eq!(alone.count(1, Tail::Rounds(3), false), 1);
        assert_eq!(alone.count(0, Tail::Rounds(3), false), 1);
        // Every value of the width when more is left than it can say.
        assert_eq!(alone.count(1000, Tail::Any, false), 256);
        assert_eq!(alone.count(1000, Tail::Nothing, false), 0);
        // A size that is the number less two: two values more are below
        // nothing.
        let less = fit(-2, Takes::NOTHING, Takes::NOTHING);
        assert_eq!(less.count(10, Tail::Any, false), 11);
        assert_eq!(less.count(254, Tail::Any, false), 254);
        // Two bytes between, and one to three after.
        let after = Takes {
            least: 1,
            most: Some(3),
        };
        let around = fit(0, Takes::exactly(2), after);
        assert_eq!(around.count(10, Tail::Any, false), 8);
        assert_eq!(around.count(10, Tail::Nothing, false), 3);
        assert_eq!(around.count(2, Tail::Any, false), 0);
        // What follows may take anything: nothing says what is filled.
        let open = fit(0, Takes::NOTHING, Takes::UNKNOWN);
        assert_eq!(open.count(10, Tail::Nothing, false), 11);
    }

    #[test]
    fn a_count_is_one_of_those_whose_elements_fit() {
        let count = |exact: bool| Fit {
            unit: 4,
            exact,
            ..fit(0, Takes::NOTHING, Takes::NOTHING)
        };
        assert_eq!(count(true).count(10, Tail::Any, false), 3);
        assert_eq!(count(true).count(12, Tail::Nothing, false), 1);
        assert_eq!(count(true).count(10, Tail::Nothing, false), 0);
        // Elements of four bytes at least: nothing says how many fill it.
        assert_eq!(count(false).count(12, Tail::Nothing, false), 4);
        // A count that is the number less two: nothing, one and two are no
        // element, where such sizes are refused; and none of them fills
        // four bytes.
        let less = |counts: bool| Fit {
            plus: -2,
            counts,
            ..count(true)
        };
        assert_eq!(less(false).count(9, Tail::Any, false), 3);
        assert_eq!(less(true).count(9, Tail::Any, false), 5);
        assert!(less(true).has(0, 9, Tail::Any));
        assert!(!less(false).has(0, 9, Tail::Any));
        assert_eq!(less(true).count(4, Tail::Nothing, false), 1);
        assert_eq!(less(true).count(0, Tail::Nothing, false), 3);
        // With a sign: the numbers below nothing are no element either.
        let signed = Fit {
            low: -128,
            high: 127,
            ..less(true)
        };
        assert_eq!(signed.count(9, Tail::Any, false), 133);
        // Where two bytes come between, and there is one: nothing fits.
        let around = Fit {
            between: Takes::exactly(2),
            ..less(true)
        };
        assert_eq!(around.count(1, Tail::Any, false), 0);
    }

    #[test]
    fn the_values_that_fit_and_are_allowed_are_counted_together() {
        let allowed = Allowed {
            least: Some(4),
            ..Allowed::default()
        };
        let both = Fit {
            allowed: Some(allowed),
            ..fit(0, Takes::NOTHING, Takes::NOTHING)
        };
        assert_eq!(both.count(10, Tail::Any, true), 7);
        assert_eq!(both.count(10, Tail::Any, false), 11);
    }
}
