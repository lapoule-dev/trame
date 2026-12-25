//! Arrays of numbers, found as one field.
//!
//! The numbers of an array follow one another, each of the same size: where
//! the array starts and where it ends say where each is. So it is found as one
//! field, whatever its length, and its numbers stay in the file
//! ([`Reading::Column`]), where they were a field each.
//!
//! Where nothing is kept of what is read, it is also read at once: so many
//! bytes. An array that goes on until a number says that it ends, or of which
//! something is kept in passing, is read number by number.
//!
//! That is not for the arrays whose elements have the names of an enum, nor
//! for those whose elements are checked: what a file is refused for says
//! which.

use super::text::each;
use super::{Lowerer, Reading};
use crate::plan::build::{check, num, seq, skip};
use crate::plan::{MAX_NESTING, Num, NumOp, Op};
use crate::prim::Prim;

/// How much deeper an operation may stand once it is written again, with
/// the numbers in it.
const DEEPER: usize = 4;

/// More elements than any file has.
const MANY: i64 = 1 << 56;

impl Lowerer<'_> {
    /// Writes again the arrays of numbers that can be found as one field.
    pub(super) fn columns(&mut self) {
        let bodies = self.rules.iter().flatten().map(|rule| &rule.body);
        let mut found = found_as(bodies, self.fields.len());
        for (array, found) in found.iter_mut().enumerate() {
            let Found::Array(each) = *found else {
                continue;
            };
            let of = &self.shapes[each as usize];
            match (&self.shapes[array].reading, &of.reading) {
                (Reading::Array, Reading::Number(prim)) if of.names.is_none() => {
                    self.shapes[array].reading = Reading::Column { of: *prim, each };
                }
                _ => *found = Found::Otherwise,
            }
        }
        for rule in self.rules.iter_mut().flatten() {
            each(&mut rule.body, &mut |op| {
                if let Op::Field { field, body } = op
                    && let Found::Array(element) = found[*field as usize]
                {
                    match Array::of(body).and_then(|array| array.at_once()) {
                        Some(at_once) => **body = at_once,
                        None => each(body, &mut |op| {
                            if matches!(op, Op::Field { field, .. } if *field == element) {
                                op.take_with(Op::bare);
                            }
                        }),
                    }
                }
            });
        }
    }
}

/// What each field is, of so many, in rules that do this. One may be read in
/// several places: in each it is such an array, of the same elements, or in
/// each it stays as it is.
fn found_as<'a>(bodies: impl Iterator<Item = &'a Op>, fields: usize) -> Vec<Found> {
    let mut found = vec![Found::Nowhere; fields];
    for body in bodies {
        let deep = body.nesting().max(body.numbers(1));
        body.each(&mut |op| {
            let Op::Field { field, body } = op else {
                return;
            };
            let array = Array::of(body).filter(|_| deep + DEEPER <= MAX_NESTING);
            let this = array.map_or(Found::Otherwise, |array| Found::Array(array.each));
            let place = &mut found[*field as usize];
            *place = match *place {
                Found::Nowhere => this,
                before if before == this => this,
                _ => Found::Otherwise,
            };
        });
    }
    found
}

/// What a field of the plan is wherever it is read.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Found {
    Nowhere,
    /// An array of numbers, each found as this field.
    Array(u32),
    Otherwise,
}

/// What reads an array of numbers.
struct Array<'a> {
    /// What each element is found as.
    each: u32,
    prim: Prim,
    rounds: Rounds<'a>,
    /// Whether something is kept of them, or worked out in passing.
    kept: bool,
}

/// How many numbers an array has.
enum Rounds<'a> {
    So(&'a Num),
    ToEnd,
    /// What was read says when to stop.
    Until,
}

impl Array<'_> {
    fn of(op: &Op) -> Option<Array<'_>> {
        let (body, rounds) = match alone(op) {
            Op::Times { count, body } => (body, Rounds::So(count)),
            Op::While { more, body } if *more == bin(NumOp::Ne, Num::Left, num(0)) => {
                (body, Rounds::ToEnd)
            }
            Op::While { body, .. } => (body, Rounds::Until),
            _ => return None,
        };
        let (mut read, mut kept) = (None, false);
        one_number(body, &mut read, &mut kept).then_some(())?;
        let (each, prim) = read?;
        Some(Array {
            each,
            prim,
            rounds,
            kept,
        })
    }

    /// The same bytes at once, when that is all there is to do: it fails where
    /// one of them would.
    fn at_once(&self) -> Option<Op> {
        let size = self.prim.size() as i64;
        Some(match self.rounds {
            _ if self.kept => return None,
            Rounds::Until => return None,
            Rounds::So(count) if size == 1 => skip(count.clone()),
            Rounds::ToEnd if size == 1 => skip(Num::Left),
            // The whole ones, then one more when there is something left,
            // which is too short.
            Rounds::ToEnd => {
                let short = bin(NumOp::Rem, Num::Left, num(size));
                let more = bin(NumOp::Ne, Num::Left, num(0));
                seq([
                    skip(bin(NumOp::Sub, Num::Left, short)),
                    skip(bin(NumOp::Mul, more, num(size))),
                ])
            }
            Rounds::So(count) => {
                let bytes = skip(bin(NumOp::Mul, count.clone(), num(size)));
                match count {
                    Num::Const(0..MANY) => bytes,
                    // So many, or a negative one, fail before their bytes
                    // are counted: 64 bits might not hold that.
                    _ => seq([check(bin(NumOp::ULt, count.clone(), num(MANY))), bytes]),
                }
            }
        })
    }
}

/// Whether a round reads one number at most, as a field, and does nothing else
/// that moves or may fail. It says which field and which type, and whether
/// something is kept in a slot.
fn one_number(op: &Op, read: &mut Option<(u32, Prim)>, kept: &mut bool) -> bool {
    match op {
        Op::Seq(all) => all.iter().all(|op| one_number(op, read, kept)),
        Op::Field { field, body } => match alone(body) {
            Op::Prim { prim, into } if read.is_none() => {
                *read = Some((*field, *prim));
                *kept |= into.is_some();
                true
            }
            _ => false,
        },
        Op::Let { .. } => {
            *kept = true;
            true
        }
        _ => false,
    }
}

fn bin(op: NumOp, a: Num, b: Num) -> Num {
    Num::Bin(op, Box::new(a), Box::new(b))
}

/// The operation that a sequence of one is.
fn alone(op: &Op) -> &Op {
    match op {
        Op::Seq(all) => match &all[..] {
            [one] => alone(one),
            _ => op,
        },
        _ => op,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::plan::build::{field, keep, prim, times};

    /// An array of so many numbers, each found as this field.
    fn array(each: u32, count: i64) -> Op {
        field(0, times(count, field(each, prim(Prim::U16Be))))
    }

    #[test]
    fn an_array_is_read_at_once_when_nothing_is_kept_of_it() {
        let one = || field(1, prim(Prim::U8));
        let worked_out = Op::Let {
            slot: 0,
            value: num(1),
        };
        let until = Op::While {
            more: num(0),
            body: Box::new(one()),
        };
        for (op, expected) in [
            (times(3, one()), Some(skip(num(3)))),
            (times(3, field(1, keep(Prim::U8, 0))), None),
            (times(3, seq([one(), worked_out])), None),
            (until, None),
        ] {
            let array = Array::of(&op).expect("an array of numbers");
            assert_eq!(array.at_once(), expected);
        }
        // Two fields in a round, or something that may fail beside one.
        for round in [seq([one(), one()]), seq([one(), check(num(1))])] {
            assert!(Array::of(&times(3, round)).is_none());
        }
    }

    #[test]
    fn a_field_is_an_array_of_numbers_when_it_is_one_in_each_place() {
        let deep = |op: Op, by: usize| (0..by).fold(op, |op, _| Op::Ahead(Box::new(op)));
        let least = array(1, 3).nesting().max(array(1, 3).numbers(1)) + DEEPER;
        let most = MAX_NESTING - least;
        let cases = [
            (vec![], Found::Nowhere),
            (vec![array(1, 3)], Found::Array(1)),
            (vec![array(1, 3), array(1, 4)], Found::Array(1)),
            (vec![array(1, 3), array(2, 3)], Found::Otherwise),
            (vec![array(1, 3), field(0, skip(num(6)))], Found::Otherwise),
            (vec![field(0, skip(num(6))), array(1, 3)], Found::Otherwise),
            (vec![array(1, 3), deep(array(1, 3), most)], Found::Array(1)),
            (
                vec![array(1, 3), deep(array(1, 3), most + 1)],
                Found::Otherwise,
            ),
        ];
        for (bodies, expected) in cases {
            assert_eq!(found_as(bodies.iter(), 3)[0], expected, "{}", bodies.len());
        }
    }
}
