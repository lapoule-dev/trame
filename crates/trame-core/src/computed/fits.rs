//! Which numbers a part of an expression may be, for the whole to be what it
//! has to be: for `n / 2` to be 3, `n` is 6 or 7.
//!
//! An expression is turned round from the outside in. What its other parts
//! are is known, and each operation is undone on all the numbers at once.

use super::turned::{Among, Unturned};
use crate::expr::BinOp;

/// The numbers that do: from one to another, both of them too.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Fits {
    first: i128,
    last: i128,
    /// Whether the least is taken when several do. It is when a number was
    /// divided: nobody says what was left.
    least: bool,
}

type Undone = Result<Fits, Unturned>;

/// By how many bits a number is moved at most: far more than a file says.
const MOST: u32 = 126;

/// `a / b` toward the greater number, for `b` above zero.
fn up(a: i128, b: i128) -> i128 {
    a.div_euclid(b) + i128::from(a.rem_euclid(b) != 0)
}

impl Fits {
    /// One number.
    pub fn one(number: i128) -> Fits {
        Fits {
            first: number,
            last: number,
            least: true,
        }
    }

    pub fn has(&self, number: i128) -> bool {
        (self.first..=self.last).contains(&number)
    }

    fn with(self, first: i128, last: i128) -> Undone {
        match first > last {
            true => Err(Unturned::OneWay),
            false => Ok(Fits {
                first,
                last,
                ..self
            }),
        }
    }

    /// The same, where none is chosen among several.
    fn strictly(self, first: i128, last: i128) -> Undone {
        Fits {
            least: false,
            ..self
        }
        .with(first, last)
    }

    /// The least and the greatest that do, of those from one to another.
    pub fn ends(&self, (from, to): (i128, i128)) -> Option<(i128, i128)> {
        let (first, last) = (self.first.max(from), self.last.min(to));
        (first <= last).then_some((first, last))
    }

    /// The number to take of those from one to another, and what else would
    /// do. The one that is there stays when it does.
    pub fn pick(
        &self,
        within: (i128, i128),
        now: Option<i128>,
    ) -> Result<(i128, Option<Among>), Unturned> {
        let (first, last) = self.ends(within).ok_or(Unturned::OneWay)?;
        if first == last {
            return Ok((first, None));
        }
        match (self.least, now.filter(|now| (first..=last).contains(now))) {
            (true, now) => Ok((now.unwrap_or(first), Some(Among::To(last)))),
            (false, Some(now)) => Ok((now, Some(Among::Any))),
            (false, None) => Err(Unturned::Several),
        }
    }

    /// For what is taken from zero.
    pub fn negated(self) -> Undone {
        let zero = 0i128;
        self.with(
            zero.saturating_sub(self.last),
            zero.saturating_sub(self.first),
        )
    }

    /// Those that are this much more.
    fn moved(self, by: i128) -> Undone {
        self.with(self.first.saturating_add(by), self.last.saturating_add(by))
    }

    /// Those that give these once they are multiplied.
    fn divided(self, by: i128) -> Undone {
        if by < 0 {
            return self
                .negated()?
                .divided(by.checked_neg().ok_or(Unturned::OneWay)?);
        }
        match by {
            0 => Err(Unturned::OneWay),
            _ => self.with(up(self.first, by), self.last.div_euclid(by)),
        }
    }

    /// Those that give these once they are divided.
    fn times(self, by: i128) -> Undone {
        let times = |one: i128| one.saturating_mul(by);
        match by {
            0 => Err(Unturned::OneWay),
            1.. => self.with(times(self.first), times(self.last).saturating_add(by - 1)),
            _ => self.with(times(self.last).saturating_add(by + 1), times(self.first)),
        }
    }

    /// What the left side of an operation is, for the whole to be one of
    /// these.
    pub fn of_left(self, op: BinOp, right: i128) -> Undone {
        let power = |shift: i128| {
            let shift = u32::try_from(shift).ok().filter(|shift| *shift <= MOST);
            shift.map(|shift| 1i128 << shift).ok_or(Unturned::OneWay)
        };
        match op {
            BinOp::Add => self.moved(right.saturating_neg()),
            BinOp::Sub => self.moved(right),
            BinOp::Mul => self.divided(right),
            BinOp::Div => self.times(right),
            BinOp::Shl => self.divided(power(right)?),
            BinOp::Shr => self.times(power(right)?),
            // Of one number only, each of whose bits is changed or not.
            BinOp::BitXor if self.first == self.last => {
                self.with(self.first ^ right, self.first ^ right)
            }
            _ => Err(Unturned::OneWay),
        }
    }

    /// The same of the right side.
    pub fn of_right(self, op: BinOp, left: i128) -> Undone {
        match op {
            BinOp::Add | BinOp::Mul | BinOp::BitXor => self.of_left(op, left),
            BinOp::Sub => self.moved(left.saturating_neg())?.negated(),
            // By how much one was divided.
            BinOp::Div if left > 0 => match (self.first, self.last) {
                (first, last) if first >= 0 => {
                    let most = if first > 0 { left / first } else { i128::MAX };
                    let least = left / last.saturating_add(1) + 1;
                    self.strictly(least, most)
                }
                (_, last) if last < 0 => Err(Unturned::OneWay),
                _ => Err(Unturned::Several),
            },
            // By how many bits one was moved.
            BinOp::Shl | BinOp::Shr => {
                let fits = |by: &u32| {
                    let moved = match op {
                        BinOp::Shl => left.checked_mul(1 << by),
                        _ => Some(left >> by),
                    };
                    moved.is_some_and(|moved| self.has(moved))
                };
                let all: Vec<u32> = (0..=MOST).filter(fits).collect();
                let (Some(first), Some(last)) = (all.first(), all.last()) else {
                    return Err(Unturned::OneWay);
                };
                match (last - first) as usize + 1 == all.len() {
                    true => self.strictly((*first).into(), (*last).into()),
                    false => Err(Unturned::Several),
                }
            }
            _ => Err(Unturned::OneWay),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use BinOp::*;

    /// What an expression is worth here.
    fn worth(op: BinOp, a: i128, b: i128) -> Option<i128> {
        Some(match op {
            Add => a + b,
            Sub => a - b,
            Mul => a * b,
            Div => a.div_euclid(b) - i128::from(b < 0 && a.rem_euclid(b) != 0),
            Shl => a.checked_mul(1 << b)?,
            Shr => a >> b,
            _ => return None,
        })
    }

    /// The operations that were undone, each with its other side, and
    /// whether that is the right one.
    type Before = Vec<(BinOp, i128, bool)>;

    /// Every number that is found does, and no other: or it is said why
    /// none is found.
    #[test]
    fn each_operation_is_undone_on_all_the_numbers_at_once() {
        let within = (-64, 63);
        let wanted: Vec<Fits> = (-9..=20).map(Fits::one).collect();
        let deeper = [Fits::one(0), Fits::one(6), Fits::one(8)];
        let undone = |fits: Fits, op, side: i128, is_left| match is_left {
            true => fits.of_left(op, side),
            false => fits.of_right(op, side),
        };
        let all = [Add, Sub, Mul, Div, Shl, Shr];
        // One operation, then another on what it gave.
        let mut left: Vec<(Fits, Before)> = wanted.into_iter().map(|fits| (fits, vec![])).collect();
        let (mut found, mut several) = (0, 0);
        while let Some((fits, before)) = left.pop() {
            for (op, side, is_left) in all.iter().flat_map(|op| {
                let sides = [-4, -1, 0, 1, 2, 3, 4, 7, 8, 12].into_iter();
                sides.flat_map(move |side| [(*op, side, true), (*op, side, false)])
            }) {
                let is_known = match op {
                    Div => !(is_left && side == 0),
                    Shl | Shr => side >= 0,
                    _ => true,
                };
                if !is_known {
                    continue;
                }
                let whole = |number: i128| {
                    let (a, b) = if is_left {
                        (number, side)
                    } else {
                        (side, number)
                    };
                    let is_done = match op {
                        Div => b != 0,
                        Shl | Shr => (0..=i128::from(MOST)).contains(&b),
                        _ => true,
                    };
                    is_done.then(|| worth(op, a, b)).flatten()
                };
                let fit = |number: &i128| whole(*number).is_some_and(|whole| fits.has(whole));
                let fitting: Vec<i128> = (within.0..=within.1).filter(fit).collect();
                let said = format!("{fits:?} {op:?} {side} {is_left} after {before:?}");
                match undone(fits, op, side, is_left) {
                    Ok(now) => {
                        let is: Vec<i128> =
                            (within.0..=within.1).filter(|one| now.has(*one)).collect();
                        assert_eq!(is, fitting, "{said}: {now:?}");
                        let ends = is.first().zip(is.last());
                        let ends = ends.map(|(first, last)| (*first, *last));
                        assert_eq!(now.ends(within), ends, "{said}: {now:?}");
                        found += 1;
                        if before.is_empty() && deeper.contains(&fits) {
                            left.push((now, vec![(op, side, is_left)]));
                        }
                    }
                    Err(Unturned::Several) => {
                        // Of two in a row, one may leave nothing but the
                        // number that another needs, and that is not seen.
                        let is_one = fitting.len() == 1 && before.is_empty();
                        assert!(!is_one, "{said}: {fitting:?}");
                        several += 1;
                    }
                    // Nothing is divided by less than zero in a file.
                    Err(_) if op == Div && !is_left && fitting.iter().all(|one| *one < 0) => {}
                    Err(_) if op == Div && !is_left && side <= 0 => {}
                    Err(_) if op == Mul && side == 0 => {}
                    Err(_) => assert!(fitting.is_empty(), "{said}: {fitting:?}"),
                }
            }
        }
        assert!(found > 20_000 && several > 0, "{found} {several}");
    }

    #[test]
    fn what_is_there_stays_and_else_the_least_is_taken() {
        let byte = (0, 255);
        let half = Fits::one(3).of_left(Div, 2).unwrap();
        assert_eq!(half.pick(byte, Some(7)), Ok((7, Some(Among::To(7)))));
        assert_eq!(half.pick(byte, Some(9)), Ok((6, Some(Among::To(7)))));
        assert_eq!(half.pick((0, 6), None), Ok((6, None)));
        assert_eq!(half.pick((0, 5), None), Err(Unturned::OneWay));
        // By how much one was divided is not chosen.
        let by = Fits::one(3).of_right(Div, 100).unwrap();
        assert_eq!(by.pick(byte, Some(2)), Err(Unturned::Several));
        assert_eq!(by.pick(byte, Some(30)), Ok((30, Some(Among::Any))));
        assert_eq!(by.pick((0, 26), None), Ok((26, None)));
    }
}
