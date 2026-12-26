//! Which numbers a part of an expression may be, for the whole to be what it
//! has to be: for `n / 2` to be 3, `n` is 6 or 7.
//!
//! An expression is turned round from the outside in. What its other parts
//! are is known, and each operation is undone on all the numbers at once.

use super::turned::{Among, Unturned};
use crate::expr::BinOp;

/// The numbers that do.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Which {
    /// From one to another, both of them too.
    Between(i128, i128),
    /// All but one.
    Not(i128),
    /// Those whose bits under a mask are these.
    Bits { mask: i128, bits: i128 },
    /// Those that are this much past a multiple of a number above zero.
    Every { by: i128, past: i128 },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Fits {
    which: Which,
    /// Whether the least is taken when several do. It is when a number was
    /// divided: nobody says what was left. It is not when it was rounded, or
    /// when what is asked is that something holds.
    least: bool,
}

type Undone = Result<Fits, Unturned>;

/// By how many bits a number is moved at most: far more than a file says.
const MOST: u32 = 126;

/// `a / b` toward the greater number, for `b` above zero.
fn up(a: i128, b: i128) -> i128 {
    a.div_euclid(b) + i128::from(a.rem_euclid(b) != 0)
}

/// The least number from one on that has these bits under a mask: of those
/// that are not under zero.
pub(super) fn least_with(from: i128, mask: i128, bits: i128) -> Option<i128> {
    if from & mask == bits || from < 0 || mask < 0 {
        return Some(from).filter(|from| from & mask == bits);
    }
    // It is greater from one bit on, the lowest that does: those above are
    // the same, and those under it are as few as they may be.
    let mut more = (0..127).map(|at| {
        let one = 1i128 << at;
        (from & one == 0).then(|| from & !(one - 1) | one | bits & (one - 1))
    });
    more.find_map(|more| more.filter(|more| more & mask == bits))
}

impl Fits {
    /// One number.
    pub fn one(number: i128) -> Fits {
        let which = Which::Between(number, number);
        Fits { which, least: true }
    }

    /// Those for which a comparison with a number holds. None is chosen among
    /// several.
    pub fn compared(op: BinOp, with: i128) -> Option<Fits> {
        let which = match op {
            BinOp::Eq => Which::Between(with, with),
            BinOp::Ne => Which::Not(with),
            BinOp::Lt => Which::Between(i128::MIN, with.checked_sub(1)?),
            BinOp::Le => Which::Between(i128::MIN, with),
            BinOp::Gt => Which::Between(with.checked_add(1)?, i128::MAX),
            BinOp::Ge => Which::Between(with, i128::MAX),
            _ => return None,
        };
        let least = false;
        Some(Fits { which, least })
    }

    pub fn has(&self, number: i128) -> bool {
        match self.which {
            Which::Between(first, last) => (first..=last).contains(&number),
            Which::Not(one) => number != one,
            Which::Bits { mask, bits } => number & mask == bits,
            Which::Every { by, past } => number.rem_euclid(by) == past.rem_euclid(by),
        }
    }

    fn with(self, which: Which) -> Undone {
        match which {
            Which::Between(first, last) if first > last => Err(Unturned::OneWay),
            which => Ok(Fits { which, ..self }),
        }
    }

    /// The same, where none is chosen among several.
    fn strictly(self, which: Which) -> Undone {
        Fits {
            least: false,
            ..self
        }
        .with(which)
    }

    /// As numbers that follow one another, when they do.
    fn as_between(self) -> Fits {
        match self.which {
            // The lowest bits are free, and no other.
            Which::Bits { mask, bits }
                if (!mask).checked_add(1).is_some_and(|one| one & !mask == 0) =>
            {
                Fits {
                    which: Which::Between(bits, bits | !mask),
                    least: self.least && mask == -1,
                }
            }
            _ => self,
        }
    }

    /// As those that have some bits, when that is what they are.
    fn as_bits(self) -> Option<(i128, i128)> {
        match self.which {
            Which::Bits { mask, bits } => Some((mask, bits)),
            Which::Between(first, last) => {
                let free = last.checked_sub(first)?;
                let is_block = free >= 0 && free & (free.checked_add(1)?) == 0;
                (is_block && first & free == 0).then_some((!free, first))
            }
            _ => None,
        }
    }

    /// The least and the greatest that do, of those from one to another:
    /// these are all that some bits hold, with a sign or without.
    pub fn ends(&self, (from, to): (i128, i128)) -> Option<(i128, i128)> {
        let (first, last) = match self.which {
            Which::Between(first, last) => (first.max(from), last.min(to)),
            Which::Not(one) => (from + i128::from(from == one), to - i128::from(to == one)),
            Which::Every { by, past } => (
                from.checked_add((past.checked_sub(from)?).rem_euclid(by))?,
                to - (to.checked_sub(past)?).rem_euclid(by),
            ),
            Which::Bits { mask, bits } => {
                // Those under zero have every bit past the ones that they
                // hold, and the others none.
                let low = to;
                let side = |high: i128| {
                    let high = high & !low;
                    let fits = high & mask == bits & !low;
                    fits.then_some((high | bits & low, high | bits & low | !mask & low))
                };
                let under = if from < 0 { side(-1) } else { None };
                let over = side(0);
                (under.or(over)?.0, over.or(under)?.1)
            }
        };
        (first <= last).then_some((first, last))
    }

    /// The number to take of those from one to another, and what else would
    /// do. The one that is there stays when it does, and so do its bits that
    /// may be any, and those under `held` when they can.
    pub fn pick(
        &self,
        within: (i128, i128),
        now: Option<i128>,
        held: i128,
    ) -> Result<(i128, Option<Among>), Unturned> {
        let now = now.filter(|now| (within.0..=within.1).contains(now));
        let (first, last) = self.ends(within).ok_or(Unturned::OneWay)?;
        if first == last {
            return Ok((first, None));
        }
        if let Which::Bits { mask, bits } = self.which {
            let number = now.unwrap_or(0) & !mask | bits;
            return Ok((number.max(first), Some(Among::Bits(mask))));
        }
        let fits = now.filter(|now| self.has(*now));
        match (self.least, fits) {
            (true, None) => {
                let same = now.and_then(|now| least_with(first, held, now & held));
                let number = same.filter(|same| *same <= last);
                Ok((number.unwrap_or(first), Some(Among::To(last))))
            }
            (true, Some(now)) => Ok((now, Some(Among::To(last)))),
            (false, Some(now)) => Ok((now, Some(Among::Any))),
            (false, None) => Err(Unturned::Several),
        }
    }

    /// For what is taken from zero.
    pub fn negated(self) -> Undone {
        let one = self.as_between();
        match one.which {
            Which::Between(first, last) => one.with(Which::Between(
                0i128.saturating_sub(last),
                0i128.saturating_sub(first),
            )),
            Which::Not(number) => one.with(Which::Not(number.saturating_neg())),
            Which::Every { by, past } => one.with(Which::Every { by, past: -past }),
            Which::Bits { .. } => Err(Unturned::Several),
        }
    }

    /// For what has each of its bits changed.
    pub fn flipped(self) -> Undone {
        match (self.which, self.as_bits()) {
            (Which::Between(first, last), _) => self.with(Which::Between(!last, !first)),
            (Which::Not(number), _) => self.with(Which::Not(!number)),
            (_, Some((mask, bits))) => self.with(Which::Bits {
                mask,
                bits: !bits & mask,
            }),
            _ => Err(Unturned::Several),
        }
    }

    /// Those that are this much more.
    fn moved(self, by: i128) -> Undone {
        let one = self.as_between();
        match one.which {
            Which::Between(first, last) => one.with(Which::Between(
                first.saturating_add(by),
                last.saturating_add(by),
            )),
            Which::Not(number) => one.with(Which::Not(number.saturating_add(by))),
            Which::Every { by: step, past } => {
                let past = past.checked_add(by).ok_or(Unturned::OneWay)?;
                one.with(Which::Every { by: step, past })
            }
            Which::Bits { .. } if by == 0 => Ok(one),
            Which::Bits { .. } => Err(Unturned::Several),
        }
    }

    /// Those that give these once they are multiplied.
    fn divided(self, by: i128) -> Undone {
        if by < 0 {
            return self
                .negated()?
                .divided(by.checked_neg().ok_or(Unturned::OneWay)?);
        }
        let one = self.as_between();
        match one.which {
            _ if by == 0 => Err(Unturned::OneWay),
            Which::Between(first, last) => {
                one.with(Which::Between(up(first, by), last.div_euclid(by)))
            }
            Which::Not(number) if number.rem_euclid(by) == 0 => one.with(Which::Not(number / by)),
            Which::Bits { mask, bits } if by & (by - 1) == 0 => match bits & mask & (by - 1) {
                0 => one.with(Which::Bits {
                    mask: mask >> by.trailing_zeros(),
                    bits: bits >> by.trailing_zeros(),
                }),
                _ => Err(Unturned::OneWay),
            },
            _ => Err(Unturned::Several),
        }
    }

    /// Those that give these once they are divided.
    fn times(self, by: i128) -> Undone {
        let one = self.as_between();
        match one.which {
            _ if by == 0 => Err(Unturned::OneWay),
            Which::Between(first, last) if by > 0 => one.with(Which::Between(
                first.saturating_mul(by),
                last.saturating_mul(by).saturating_add(by - 1),
            )),
            Which::Between(first, last) => one.with(Which::Between(
                last.saturating_mul(by).saturating_add(by + 1),
                first.saturating_mul(by),
            )),
            Which::Bits { mask, bits } if by & (by - 1) == 0 => {
                let shift = by.trailing_zeros();
                match mask << shift >> shift == mask {
                    true => one.with(Which::Bits {
                        mask: mask << shift,
                        bits: bits << shift,
                    }),
                    false => Err(Unturned::Several),
                }
            }
            _ => Err(Unturned::Several),
        }
    }

    /// Those that give these once only the bits of a mask are left.
    fn masked(self, by: i128) -> Undone {
        // Of one bit, it is there or not.
        if by > 0 && by & (by - 1) == 0 {
            return match (self.has(0), self.has(by)) {
                (false, false) => Err(Unturned::OneWay),
                (true, true) => Err(Unturned::Several),
                (_, is_there) => self.strictly(Which::Bits {
                    mask: by,
                    bits: if is_there { by } else { 0 },
                }),
            };
        }
        let (mask, bits) = self.as_bits().ok_or(Unturned::Several)?;
        match bits & !by {
            _ if mask & by == 0 => Err(Unturned::Several),
            0 => self.strictly(Which::Bits {
                mask: mask & by,
                bits,
            }),
            _ => Err(Unturned::OneWay),
        }
    }

    /// Those that give these once the bits of a mask are set.
    fn joined(self, by: i128) -> Undone {
        let (mask, bits) = self.as_bits().ok_or(Unturned::Several)?;
        match !bits & by & mask {
            _ if by == 0 => Ok(self),
            _ if mask & !by == 0 => Err(Unturned::Several),
            0 => self.strictly(Which::Bits {
                mask: mask & !by,
                bits: bits & !by,
            }),
            _ => Err(Unturned::OneWay),
        }
    }

    /// Those that give these once the bits of a mask are changed.
    fn crossed(self, by: i128) -> Undone {
        match (self.which, self.as_bits()) {
            (Which::Between(first, last), _) if first == last => {
                self.with(Which::Between(first ^ by, first ^ by))
            }
            (Which::Not(number), _) => self.with(Which::Not(number ^ by)),
            (_, Some((mask, bits))) => self.with(Which::Bits {
                mask,
                bits: (bits ^ by) & mask,
            }),
            _ => Err(Unturned::Several),
        }
    }

    /// Those that give these as what is left once they are divided.
    fn left(self, by: i128) -> Undone {
        if by <= 0 {
            return Err(Unturned::OneWay);
        }
        // Of some bits, only a power of two has all that they hold.
        if matches!(self.which, Which::Bits { .. }) && by & (by - 1) != 0 {
            return Err(Unturned::Several);
        }
        match self.ends((0, by - 1)) {
            None => Err(Unturned::OneWay),
            Some((one, last)) if one == last => self.strictly(Which::Every { by, past: one }),
            Some(_) => Err(Unturned::Several),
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
            BinOp::Rem => self.left(right),
            BinOp::Shl => self.divided(power(right)?),
            BinOp::Shr => self.times(power(right)?),
            BinOp::BitAnd => self.masked(right),
            BinOp::BitOr => self.joined(right),
            BinOp::BitXor => self.crossed(right),
            _ => Err(Unturned::OneWay),
        }
    }

    /// The same of the right side.
    pub fn of_right(self, op: BinOp, left: i128) -> Undone {
        match op {
            BinOp::Add | BinOp::Mul | BinOp::BitAnd | BinOp::BitOr | BinOp::BitXor => {
                self.of_left(op, left)
            }
            BinOp::Sub => self.moved(left.saturating_neg())?.negated(),
            // By how much one was divided.
            BinOp::Div if left > 0 => match self.as_between().which {
                Which::Between(first, last) if first >= 0 => {
                    let most = if first > 0 { left / first } else { i128::MAX };
                    let least = left / last.saturating_add(1) + 1;
                    self.strictly(Which::Between(least, most))
                }
                Which::Between(_, last) if last < 0 => Err(Unturned::OneWay),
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
                    true => self.strictly(Which::Between((*first).into(), (*last).into())),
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
            Rem => a.rem_euclid(b),
            Shl => a.checked_mul(1 << b)?,
            Shr => a >> b,
            BitAnd => a & b,
            BitOr => a | b,
            BitXor => a ^ b,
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
        let mut wanted: Vec<Fits> = (-9..=20).map(Fits::one).collect();
        for op in [Eq, Ne, Lt, Le, Gt, Ge] {
            wanted.extend([-3, 0, 1, 4, 6].map(|with| Fits::compared(op, with).unwrap()));
        }
        let deeper = [
            Fits::one(0),
            Fits::one(6),
            Fits::one(8),
            Fits::compared(Ne, 0).unwrap(),
            Fits::compared(Ge, 4).unwrap(),
        ];
        let undone = |fits: Fits, op, side: i128, is_left| match is_left {
            true => fits.of_left(op, side),
            false => fits.of_right(op, side),
        };
        let all = [Add, Sub, Mul, Div, Rem, Shl, Shr, BitAnd, BitOr, BitXor];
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
                    Rem => is_left && side > 0,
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
                        Rem => b > 0,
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
        assert!(found > 20_000 && several > 2_000, "{found} {several}");
    }

    #[test]
    fn what_is_there_stays_and_else_the_least_is_taken() {
        let byte = (0, 255);
        let half = Fits::one(3).of_left(Div, 2).unwrap();
        assert_eq!(half.pick(byte, Some(7), 0), Ok((7, Some(Among::To(7)))));
        assert_eq!(half.pick(byte, Some(9), 0), Ok((6, Some(Among::To(7)))));
        assert_eq!(half.pick((0, 6), None, 0), Ok((6, None)));
        // With the bits that something else asks for, when it can.
        let high = Fits::one(3).of_left(Shr, 4).unwrap();
        assert_eq!(
            high.pick(byte, Some(0x15), 0),
            Ok((0x30, Some(Among::To(0x3f))))
        );
        assert_eq!(
            high.pick(byte, Some(0x15), 0x0f),
            Ok((0x35, Some(Among::To(0x3f))))
        );
        assert_eq!(
            high.pick(byte, Some(0x15), 0x1f),
            Ok((0x35, Some(Among::To(0x3f))))
        );
        assert_eq!(
            high.pick(byte, Some(0x05), 0x1f),
            Ok((0x30, Some(Among::To(0x3f))))
        );
        assert_eq!(half.pick((0, 5), None, 0), Err(Unturned::OneWay));
        // What was rounded is not chosen.
        let rounded = Fits::one(8).of_left(BitAnd, !3).unwrap();
        assert_eq!(
            rounded.pick(byte, Some(2), 0),
            Ok((10, Some(Among::Bits(!3))))
        );
        let rounded = rounded.of_left(Add, 3).unwrap();
        assert_eq!(rounded.pick(byte, Some(2), 0), Err(Unturned::Several));
        assert_eq!(rounded.pick(byte, Some(6), 0), Ok((6, Some(Among::Any))));
        assert_eq!(rounded.pick((0, 5), None, 0), Ok((5, None)));
        // Nor is what is left, or what is asked to hold.
        let left = Fits::one(1).of_left(Rem, 4).unwrap();
        assert_eq!(left.pick(byte, Some(2), 0), Err(Unturned::Several));
        assert_eq!(left.pick((0, 3), Some(2), 0), Ok((1, None)));
        let holds = Fits::compared(Ge, 2).unwrap();
        assert_eq!(holds.pick(byte, Some(1), 0), Err(Unturned::Several));
        assert_eq!(holds.pick(byte, Some(9), 0), Ok((9, Some(Among::Any))));
        assert_eq!(
            Fits::compared(Ne, 0).unwrap().pick((0, 1), Some(0), 0),
            Ok((1, None))
        );
        // The other bits stay.
        let flag = Fits::compared(Ne, 0).unwrap().of_left(BitAnd, 4).unwrap();
        assert_eq!(flag.pick(byte, Some(3), 0), Ok((7, Some(Among::Bits(4)))));
        assert_eq!(
            flag.pick((-128, 127), Some(-128), 0),
            Ok((-124, Some(Among::Bits(4))))
        );
    }
}
