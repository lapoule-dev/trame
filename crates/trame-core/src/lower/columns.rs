//! Arrays of numbers, found all at once.
//!
//! An array of numbers of one type is so many bytes: there is nothing to
//! read in them to know where it ends. So it is read as one field, whatever
//! its length, and its numbers stay in the file ([`Reading::Column`]),
//! where they were a field each.
//!
//! That is for the arrays that no expression names, whose elements have no
//! name of an enum, and that are read a number of times or up to the end.
//! What finds the elements of the others needs a field for each.

use super::text::each;
use super::{Lowerer, Reading};
use crate::computed::Known;
use crate::plan::build::{check, field, num, seq, skip};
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
        // A field may be read in several places: in each it is a number, or
        // in each a column.
        let mut places = vec![0isize; self.fields.len()];
        for rule in self.rules.iter().flatten() {
            let deep = rule.body.nesting().max(rule.body.numbers(1));
            rule.body.each(&mut |op| {
                if let Op::Field { field, .. } = op {
                    places[*field as usize] += 1;
                }
                if let Some(array) = Array::of(op)
                    && deep + DEEPER <= MAX_NESTING
                {
                    places[array.field as usize] -= 1;
                }
            });
        }
        let known = Known::alone(self.library);
        for (shape, places) in self.shapes.iter_mut().zip(&mut places) {
            match shape.reading {
                Reading::Number(prim)
                    if *places == 0 && shape.names.is_none() && !known.names(&shape.name) =>
                {
                    shape.reading = Reading::Column(prim);
                }
                _ => *places = 1,
            }
        }
        for rule in self.rules.iter_mut().flatten() {
            each(&mut rule.body, &mut |op| {
                if let Some(array) = Array::of(op)
                    && places[array.field as usize] == 0
                {
                    *op = array.at_once();
                }
            });
        }
    }
}

/// An array of numbers of which nothing is kept.
struct Array<'a> {
    /// What each element is found as.
    field: u32,
    prim: Prim,
    /// How many there are: as many as there are up to the end without it.
    count: Option<&'a Num>,
}

impl Array<'_> {
    fn of(op: &Op) -> Option<Array<'_>> {
        let (body, count) = match op {
            Op::Times { count, body } => (body, Some(count)),
            Op::While { more, body } if *more == bin(NumOp::Ne, Num::Left, num(0)) => (body, None),
            _ => return None,
        };
        let Op::Field { field, body } = alone(body) else {
            return None;
        };
        match alone(body) {
            Op::Prim { prim, into: None } => Some(Array {
                field: *field,
                prim: *prim,
                count,
            }),
            _ => None,
        }
    }

    /// The same bytes as one field: it fails where one of them would.
    fn at_once(&self) -> Op {
        let size = self.prim.size() as i64;
        let body = match self.count {
            _ if size == 1 => skip(self.count.cloned().unwrap_or(Num::Left)),
            // The whole ones, then one more when there is something left,
            // which is too short.
            None => {
                let short = bin(NumOp::Rem, Num::Left, num(size));
                let more = bin(NumOp::Ne, Num::Left, num(0));
                seq([
                    skip(bin(NumOp::Sub, Num::Left, short)),
                    skip(bin(NumOp::Mul, more, num(size))),
                ])
            }
            Some(count) => {
                let bytes = skip(bin(NumOp::Mul, count.clone(), num(size)));
                match count {
                    Num::Const(0..MANY) => bytes,
                    // So many, or a negative one, fail before their bytes
                    // are counted: 64 bits might not hold that.
                    _ => seq([check(bin(NumOp::ULt, count.clone(), num(MANY))), bytes]),
                }
            }
        };
        field(self.field, body)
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
