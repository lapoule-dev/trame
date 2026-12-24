//! Numbers of eight bytes without a sign: what a number of the plan stands
//! for, and what an operation makes of one that a number with a sign does
//! not hold.
//!
//! A plan keeps a number as 64 bits and says nothing of its sign. A field
//! of eight bytes without a sign (`u8`, `b64`) may be `2^63` and more, and
//! its 64 bits are then those of a negative number. Adding, subtracting,
//! multiplying, shifting to the left and the operations on bits give the
//! right 64 bits all the same. Whatever looks at a number as a whole does
//! not: a comparison, a division, a shift to the right, a cast to a
//! narrower number, a float or a text made of it.
//!
//! So the lowering tells, from the description alone, the least and the
//! greatest number that an expression may be ([`Span`]), in numbers wide
//! enough for all of them, and writes each such operation by what its
//! numbers may be:
//!
//! - both are held with a sign: the operation is the one of numbers with a
//!   sign, as in every description without such a field. The plan of a
//!   description that has none is what it always was;
//! - both are held without a sign: the operation is the one that reads 64
//!   bits so;
//! - otherwise the numbers are worked out in full, as 128 bits ([`Wide`]):
//!   the difference of two numbers without a sign is one or the other.
//!   The 64 low bits are those that the plan keeps. The others are written
//!   from the same parts, only where such an operation asks for them.
//!
//! Kaitai's guide says that integers of any size and origin may be mixed
//! (section 6.3.1), and nothing of what a mix of signs compares as. Here
//! it compares as the numbers that are written: a field `u8` that holds
//! `2^64 - 1` is not equal to a field `s8` that holds -1, although their
//! bytes are the same.
//!
//! What keeps a number keeps 64 bits, and is read with a sign or without:
//! a parameter as its type says, a computed instance as what it is worked
//! out from. A number that is handed to a parameter that cannot hold it is
//! no match. An instance that may be either is asked for its high bits as
//! well, under a name of its own ([`HIGH`]), by whoever compares it: they
//! are handed and given back as any other value is, and kept with the
//! number where it depends on where the stream is.
//!
//! Where 128 bits do not hold a result that is looked at, or where it is
//! divided or made a float and 64 bits hold it neither way, there is no
//! match, only where Kaitai looks for it.
//!
//! What stays as it was: an expression in which no number of eight bytes
//! without a sign has a part wraps at 64 bits, so the product of two
//! fields of four bytes that is `2^63` and more is a negative number, in a
//! description that has such a field as in one that has none. One of the
//! two seen as `u8` gives the product. The number that a string of the
//! file writes wraps in the same way. A size, a count or a place is taken
//! by its 64 low bits: `2^63` and more is a negative number there, which
//! fails as it should, and a sum past `2^64` is what is left of it. A count
//! that is less than zero by what it is worked out from is zero.

use std::collections::HashMap;

use crate::expr::{self, BinOp, Expr, UnOp};
use crate::model::{Instance, InstanceBody, Number, Param, ValueType, What};
use crate::plan::build::{num, set, slot};
use crate::plan::{Num, NumOp, Op};
use crate::prim::Kind;

use super::casts::Cast;
use super::divisions::{divides, sound};
use super::floats::{Nature, worked};
use super::instances::{fills, moved, moves};
use super::once::either;
use super::reached::known_as;
use super::refusals::{EITHER, EITHER_THERE};
use super::scope::{It, Scope};
use super::{Lowerer, Reading};

/// The member of a number that is what it has above its 64 low bits, as 64
/// bits more. No description can write it.
pub(super) const HIGH: &str = "its high bits";

/// All the numbers an expression may be: from the first to the second.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Span {
    lo: i128,
    hi: i128,
    /// Whether a number of eight bytes without a sign has a part in it.
    /// Where none has, both ends are numbers that 64 bits hold with a
    /// sign, and what is worked out from it wraps as it always did.
    wide: bool,
}

/// The highest power of two that a number of a plan has with a sign.
const HALF: i128 = 1 << 63;

impl Span {
    /// What 64 bits hold with a sign, and without.
    pub(super) const SIGNED: Span = Span::new(-HALF, HALF - 1);
    pub(super) const UNSIGNED: Span = Span::new(0, 2 * HALF - 1);
    /// What they hold in one way or in the other.
    const HELD: Span = Span::new(-HALF, 2 * HALF - 1);
    /// A size, a place or a count.
    pub(super) const COUNT: Span = Span::new(0, HALF - 1);
    pub(super) const CONDITION: Span = Span::new(0, 1);
    pub(super) const BYTE: Span = Span::new(0, 255);
    /// Whatever 128 bits hold: nothing is known.
    pub(super) const ANY: Span = Span::new(i128::MIN, i128::MAX);

    const fn new(lo: i128, hi: i128) -> Span {
        let wide = lo < -HALF || HALF <= hi;
        Span { lo, hi, wide }
    }

    /// The same numbers, worked out from others.
    fn from(self, others: bool) -> Span {
        Span {
            wide: self.wide || others,
            ..self
        }
    }

    pub(super) const fn one(value: i128) -> Span {
        Span::new(value, value)
    }

    /// What an integer of this many bits holds.
    pub(super) fn of_bits(bits: u32, signed: bool) -> Span {
        match (bits, signed) {
            (0, _) => Span::one(0),
            (bits, true) => Span::new(-1 << (bits - 1), (1 << (bits - 1)) - 1),
            (bits, false) => Span::new(0, (1 << bits) - 1),
        }
    }

    pub(super) fn within(self, other: Span) -> bool {
        other.lo <= self.lo && self.hi <= other.hi
    }

    /// Whether the plan's operations of numbers with a sign are right for
    /// all of them.
    pub(super) fn signed(self) -> bool {
        self.within(Span::SIGNED)
    }

    fn unsigned(self) -> bool {
        self.within(Span::UNSIGNED)
    }

    /// The least span that holds both.
    pub(super) fn or(self, other: Span) -> Span {
        let all = Span::new(self.lo.min(other.lo), self.hi.max(other.hi));
        all.from(self.wide || other.wide)
    }

    /// Those that the other holds: all of the other when it holds none.
    fn cut(self, other: Span) -> Span {
        let (lo, hi) = (self.lo.max(other.lo), self.hi.min(other.hi));
        match lo <= hi {
            true => Span::new(lo, hi),
            false => other,
        }
    }

    /// What an operation makes of numbers of these, as the plan keeps it.
    /// One that no number of eight bytes without a sign has a part in
    /// wraps, and gives a number with a sign.
    pub(super) fn of(op: BinOp, a: Span, b: Span) -> Span {
        let reach = Span::reach(op, a, b).unwrap_or(Span::ANY);
        let wide = a.wide || b.wide;
        match op {
            _ if !(wide || reach.signed()) => Span::SIGNED,
            BinOp::Eq | BinOp::Ne | BinOp::Lt | BinOp::Le | BinOp::Gt | BinOp::Ge => reach,
            _ => reach.from(wide),
        }
    }

    /// The numbers that these are once they are seen as integers of a type:
    /// eight bytes keep the 64 bits, and a narrower type the number. They
    /// are then numbers of that type.
    pub(super) fn seen_as(self, bits: u32, signed: bool) -> Span {
        let of_type = Span::of_bits(bits, signed);
        let seen = match bits >= 64 && !self.within(of_type) {
            true => of_type,
            false => self.cut(of_type),
        };
        seen.from(of_type.wide)
    }

    pub(super) fn negated(self) -> Span {
        Span::of(BinOp::Sub, Span::one(0), self)
    }

    /// Every bit the other way round: -1 less the number.
    pub(super) fn inverted(self) -> Span {
        Span::new(!self.hi, !self.lo).from(self.wide)
    }

    /// What an operation makes of them, in numbers that do not wrap.
    /// Nothing where 128 bits may not hold it.
    fn reach(op: BinOp, a: Span, b: Span) -> Option<Span> {
        let span = |lo: Option<i128>, hi: Option<i128>| Some(Span::new(lo?, hi?));
        // An operation that grows or falls all along each side is at its
        // least and at its greatest at an end of both.
        let ends = |with: &[i128], of: &dyn Fn(i128, i128) -> Option<i128>| {
            let mut found: Option<Span> = None;
            for x in [a.lo, a.hi] {
                for y in with {
                    let value = Span::one(of(x, *y)?);
                    found = Some(found.map_or(value, |span| span.or(value)));
                }
            }
            found
        };
        // A shift is by the low six bits of a number.
        let by = match b.within(Span::new(0, 63)) {
            true => [b.lo, b.hi],
            false => [0, 63],
        };
        match op {
            BinOp::Add => span(a.lo.checked_add(b.lo), a.hi.checked_add(b.hi)),
            BinOp::Sub => span(a.lo.checked_sub(b.hi), a.hi.checked_sub(b.lo)),
            BinOp::Mul => ends(&[b.lo, b.hi], &i128::checked_mul),
            BinOp::Shl => ends(&by, &|a, by| a.checked_mul(1 << by)),
            BinOp::Shr => ends(&by, &|a, by| Some(a >> by)),
            BinOp::Div => {
                let within = |by: &i128| b.lo <= *by && *by <= b.hi && *by != 0;
                let by: Vec<i128> = [b.lo, b.hi, -1, 1].into_iter().filter(within).collect();
                match by.is_empty() {
                    // By zero alone: no match.
                    true => Some(Span::one(0)),
                    false => ends(&by, &|a, by| {
                        let (cut, left) = (a.checked_div(by)?, a.checked_rem(by)?);
                        Some(cut - i128::from(left != 0 && (left < 0) != (by < 0)))
                    }),
                }
            }
            BinOp::Rem => {
                let most = match a.lo >= 0 && b.lo >= 0 {
                    true => a.hi.min(b.hi - 1),
                    false => b.hi - 1,
                };
                Some(Span::new(b.lo.saturating_add(1).min(0), most.max(0)))
            }
            BinOp::BitAnd | BinOp::BitOr | BinOp::BitXor => {
                // As many bits as the longest of them has.
                let longest = [a.lo, a.hi, b.lo, b.hi].map(|end| if end < 0 { !end } else { end });
                let bits = longest.into_iter().max().unwrap_or(0) as u128;
                let all = (u128::MAX >> 1 >> (bits.leading_zeros() - 1)) as i128;
                Some(match (op, a.lo >= 0, b.lo >= 0) {
                    (BinOp::BitAnd, true, true) => Span::new(0, a.hi.min(b.hi)),
                    (BinOp::BitAnd, true, false) => Span::new(0, a.hi),
                    (BinOp::BitAnd, false, true) => Span::new(0, b.hi),
                    (_, true, true) => Span::new(0, all),
                    _ => Span::new(!all, all),
                })
            }
            _ => Some(Span::CONDITION),
        }
    }
}

/// What the lowering keeps of numbers without a sign.
#[derive(Default)]
pub(super) struct Unsigned {
    /// Whether the library has such a number of eight bytes at all: a
    /// field or a parameter, or one written or cast to in a computed
    /// instance. Looked for once.
    any: Option<bool>,
    /// What a member of this name is, of a structure whose type is not
    /// known.
    pub(super) named: HashMap<String, Nature>,
}

/// A number worked out in full: its 64 low bits, which are what the plan
/// keeps of it, and the 64 above them.
struct Wide {
    low: Num,
    high: Num,
    span: Span,
}

/// How a number of 64 bits is told from what the plan keeps of it.
fn high_of(low: &Num, span: Span) -> Num {
    match span.lo >= 0 {
        true => num(0),
        false => worked(NumOp::Shr, low.clone(), num(63)),
    }
}

/// The high bits of a number that is held in one way or the other, `unsigned`
/// being 1 when what was read has no sign and 0 otherwise.
pub(super) fn high_beside(low: &Num, unsigned: Num) -> Num {
    high_of(low, Span::HELD) & (unsigned - 1)
}

/// Whether a member is the high bits of a number.
pub(super) fn is_high(member: &Expr) -> bool {
    matches!(member, Expr::Name(name) if name == HIGH)
}

fn plus(a: Num, b: Num) -> Num {
    match (a, b) {
        (Num::Const(0), sum) | (sum, Num::Const(0)) => sum,
        (a, b) => worked(NumOp::Add, a, b),
    }
}

fn less(a: Num, b: Num) -> Num {
    match b {
        Num::Const(0) => a,
        b => worked(NumOp::Sub, a, b),
    }
}

/// An integer of 64 bits on the same side of every number of 41 bits, zeros
/// after them, and that a float of eight bytes is: itself when it is one,
/// and otherwise with its last bits as one, that says on which side it is.
pub(super) fn on_the_side(scope: &mut Scope, value: Num, signed: bool) -> Num {
    let value = light(scope, value);
    // The bits past the 53 that such a float has.
    let above = worked(NumOp::Shr, value.clone(), num(53));
    let long = match signed {
        true => worked(NumOp::ULt, num(1), above + 1),
        false => worked(NumOp::Ne, above, num(0)),
    };
    let last = value.clone() & 0x7ff;
    let side = (value.clone() & !0x7ff) | (last.is_not(0) << 11);
    either(long, side, value)
}

/// Two conditions at once, each 0 or 1.
fn and(a: Num, b: Num) -> Num {
    match (a, b) {
        (Num::Const(0), _) | (_, Num::Const(0)) => num(0),
        (Num::Const(_), other) | (other, Num::Const(_)) => other,
        (a, b) => a & b,
    }
}

/// One condition or the other.
fn or(a: Num, b: Num) -> Num {
    match (a, b) {
        (Num::Const(0), other) | (other, Num::Const(0)) => other,
        (Num::Const(_), _) | (_, Num::Const(_)) => num(1),
        (a, b) => a | b,
    }
}

/// A number that is written several times, kept in a slot by `ops`.
fn light_in(scope: &mut Scope, ops: &mut Vec<Op>, value: Num) -> Num {
    let kept = scope.borrow();
    ops.push(set(kept, value));
    slot(kept)
}

/// A number, or the one that has the other sign where `negative` is 1.
fn turned(value: Num, negative: &Num) -> Num {
    match negative {
        Num::Const(0) => value,
        negative => (value ^ (num(0) - negative.clone())) + negative.clone(),
    }
}

/// A number that is written several times by what follows, or not at all:
/// kept in a slot when it is more than a few numbers, and when it divides.
/// Kaitai stops at a division by zero whatever the comparison would make
/// of the number, and the sign of the other one may be all that tells.
fn light(scope: &mut Scope, value: Num) -> Num {
    let few = |value: &Num| matches!(value, Num::Const(_) | Num::Slot(_) | Num::Pos);
    let light = match &value {
        Num::Bin(_, a, b) => few(a) && few(b) && !divides(&value),
        value => few(value),
    };
    match light {
        true => value,
        false => kept(scope, value),
    }
}

/// A number kept in a slot of its own, unless it is a constant.
fn kept(scope: &mut Scope, value: Num) -> Num {
    if let Num::Const(_) = value {
        return value;
    }
    let kept = scope.borrow();
    scope.before.push(set(kept, value));
    slot(kept)
}

impl Wide {
    /// The same number, each half of it light enough to be written again.
    fn light(self, scope: &mut Scope) -> Wide {
        let low = light(scope, self.low);
        let high = match self.span.signed() || self.span.unsigned() {
            true => high_of(&low, self.span),
            false => light(scope, self.high),
        };
        Wide {
            low,
            high,
            span: self.span,
        }
    }
}

/// How two numbers compare, 1 or 0. Each is written where it is needed,
/// so neither is more than a slot or a few numbers when one may be
/// negative and the other `2^63` and more.
fn compared(op: BinOp, a: &Wide, b: &Wide) -> Num {
    let of = |with: NumOp, a: &Num, b: &Num| worked(with, a.clone(), b.clone());
    let not_negative = |one: &Wide| worked(NumOp::Le, num(0), one.low.clone());
    let both = |held: Span| a.span.within(held) && b.span.within(held);
    let (signed, unsigned) = (both(Span::SIGNED), both(Span::UNSIGNED));
    // One of each kind, which one comes first.
    let mixed = match (a.span, b.span) {
        (a, b) if a.unsigned() && b.signed() => Some(false),
        (a, b) if a.signed() && b.unsigned() => Some(true),
        _ => None,
    };
    let below = |plain: NumOp, with: NumOp| match mixed {
        _ if signed => of(plain, &a.low, &b.low),
        _ if unsigned => of(with, &a.low, &b.low),
        Some(false) => and(not_negative(b), of(with, &a.low, &b.low)),
        Some(true) => {
            let negative = worked(NumOp::Lt, a.low.clone(), num(0));
            or(negative, of(with, &a.low, &b.low))
        }
        None => {
            let same = of(NumOp::Eq, &a.high, &b.high);
            let low = of(with, &a.low, &b.low);
            or(of(NumOp::Lt, &a.high, &b.high), and(same, low))
        }
    };
    match op {
        BinOp::Lt => below(NumOp::Lt, NumOp::ULt),
        BinOp::Le => below(NumOp::Le, NumOp::ULe),
        BinOp::Gt => compared(BinOp::Lt, b, a),
        BinOp::Ge => compared(BinOp::Le, b, a),
        _ => {
            let (alike, other) = match op {
                BinOp::Ne => (NumOp::Ne, true),
                _ => (NumOp::Eq, false),
            };
            if signed || unsigned {
                return of(alike, &a.low, &b.low);
            }
            let above = match mixed {
                Some(false) => not_negative(b),
                Some(true) => not_negative(a),
                None => of(NumOp::Eq, &a.high, &b.high),
            };
            let same = and(of(NumOp::Eq, &a.low, &b.low), above);
            match other {
                true => worked(NumOp::Eq, same, num(0)),
                false => same,
            }
        }
    }
}

/// The integers that what is read may be: nothing for anything else.
pub(super) fn integers(what: &What) -> Option<Span> {
    let number = |kind: Kind, bytes: usize| match kind {
        Kind::Float => None,
        kind => Some(Span::of_bits(8 * bytes as u32, kind == Kind::Signed)),
    };
    match what {
        What::Number(Number::Exact(prim)) => number(prim.kind(), prim.size()),
        What::Number(Number::Default { kind, bytes }) => number(*kind, *bytes),
        What::Bits { width, .. } => Some(Span::of_bits((*width).into(), false)),
        What::Switch(choice) => {
            // A field that no case reads is 0, which all of them hold.
            let mut spans = choice.cases.iter().map(|(_, what)| integers(what));
            let first = spans.next()??;
            spans.try_fold(first, |all, one| Some(all.or(one?)))
        }
        _ => None,
    }
}

/// Whether what is read is a number that 64 bits hold without a sign
/// alone, or may be one.
pub(super) fn read_unsigned(what: &What) -> bool {
    integers(what).is_some_and(|span| !span.signed())
}

/// Whether what is read may be such a number and may be a negative one: a
/// choice between types of both kinds. What the field keeps of its number
/// does not say which, so it keeps beside it whether the type that was
/// read has no sign.
pub(super) fn signs_apart(what: &What) -> bool {
    integers(what).is_some_and(|span| !(span.signed() || span.unsigned()))
}

/// What 64 bits hold of a field read this way: numbers with a sign, or
/// without one for eight bytes that have none.
pub(super) fn held_as(reading: &Reading) -> Span {
    let span = match reading {
        Reading::Number(prim) => integers(&What::Number(Number::Exact(*prim))),
        Reading::Bits { width, .. } => Some(Span::of_bits((*width).into(), false)),
        _ => None,
    };
    span.unwrap_or(Span::SIGNED).held()
}

/// Whether a number is the same 64 bits with a sign and without, and no
/// other number is.
pub(super) fn either_way(value: i128) -> bool {
    Span::one(value).within(Span::COUNT)
}

/// Whether a constant may be the number of what is read: its 64 bits may
/// be those of another number.
pub(super) fn may_read(what: &What, value: i128) -> bool {
    let read = integers(what).unwrap_or(Span::SIGNED);
    Span::one(value).within(read.held())
}

/// The name under which a rule keeps the high bits of a computed instance.
/// No instance has such a name.
fn high_as(name: &str) -> String {
    format!("{name} {HIGH}")
}

/// What a parameter holds: a number of eight bytes without a sign when its
/// type is one, and a number with a sign otherwise.
pub(super) fn held_by(ty: Option<&ValueType>) -> Span {
    let wide = match ty {
        Some(ValueType::Number(number)) => read_unsigned(&What::Number(*number)),
        Some(ValueType::Bits(width)) => *width >= 64,
        _ => false,
    };
    match wide {
        true => Span::UNSIGNED,
        false => Span::SIGNED,
    }
}

impl Nature {
    /// The numbers that a value of this nature may be. What is no number
    /// is asked nothing that depends on it.
    pub(super) fn span(self) -> Span {
        match self {
            Nature::Integer(span) => span,
            Nature::Unknown => Span::ANY,
            _ => Span::SIGNED,
        }
    }
}

impl Lowerer<'_> {
    /// Whether the library has a number of eight bytes without a sign that
    /// a name may stand for.
    pub(super) fn any_wide(&mut self) -> bool {
        if let Some(any) = self.unsigned.any {
            return any;
        }
        let mut any = false;
        for (index, node) in self.nodes.iter().enumerate() {
            let ty = node.ty;
            let instance = |instance: &Instance| match &instance.body {
                InstanceBody::Read { attr, .. } => read_unsigned(&attr.what),
                InstanceBody::Value { value, .. } => self.writes_wide(index, value),
            };
            let takes = |param: &Param| !held_by(param.ty.as_ref()).signed();
            any |= ty.params.iter().any(takes)
                || ty.seq.iter().any(|attr| read_unsigned(&attr.what))
                || ty.instances.iter().any(instance);
        }
        self.unsigned.any = Some(any);
        any
    }

    /// Whether an expression writes a number that is held without a sign
    /// alone, or sees one as such.
    fn writes_wide(&self, ty: usize, expr: &Expr) -> bool {
        let writes = |expr: &Expr| self.writes_wide(ty, expr);
        let any = |items: &[Expr]| items.iter().any(writes);
        let cast = |written: &str| {
            let of = written.strip_suffix("[]").unwrap_or(written);
            let wide = Cast::Integer {
                bits: 64,
                signed: false,
            };
            self.cast(ty, of) == wide
        };
        match expr {
            Expr::Int(_) | Expr::EnumLit { .. } => {
                let value = self.known(ty, expr);
                value.is_some_and(|value| !Span::one(value).signed())
            }
            Expr::Cast(base, written) => cast(written) || writes(base),
            Expr::Member(base, _) | Expr::Unary(_, base) => writes(base),
            Expr::Index(a, b) | Expr::Binary(_, a, b) => writes(a) || writes(b),
            Expr::Ternary(a, b, c) => writes(a) || writes(b) || writes(c),
            Expr::Call(base, _, args) => writes(base) || any(args),
            Expr::Array(items) | Expr::Interp(items) => any(items),
            _ => false,
        }
    }

    /// Whether what an expression is worth may be held without a sign
    /// alone. Where it may not, it is written as it always was, and
    /// nothing is looked up for it.
    pub(super) fn concerned(&mut self, scope: &Scope, expr: &Expr) -> bool {
        self.any_wide() || self.writes_wide(scope.ty, expr)
    }

    /// The numbers that an expression may be where it is written.
    fn span(&mut self, scope: &Scope, expr: &Expr) -> Span {
        self.nature_here(scope, expr).span()
    }

    /// A number that is no match unless 64 bits hold it, with a sign or
    /// without.
    fn fit(&mut self, scope: &mut Scope, wide: Wide) -> Wide {
        let wide = wide.light(scope);
        if wide.span.within(Span::HELD) {
            return wide;
        }
        let span = wide.span.cut(Span::HELD);
        let small = worked(NumOp::Eq, wide.high.clone(), num(0));
        let holds = match span.lo >= 0 {
            true => small,
            false => {
                let below = worked(NumOp::Eq, wide.high.clone(), num(-1));
                let negative = worked(NumOp::Lt, wide.low.clone(), num(0));
                or(small, and(below, negative))
            }
        };
        scope.demand(holds, Vec::new());
        let high = match span.lo >= 0 {
            true => num(0),
            false => wide.high,
        };
        Wide {
            low: wide.low,
            high,
            span,
        }
    }

    /// An expression worked out in full.
    fn full(&mut self, scope: &mut Scope, expr: &Expr) -> Wide {
        let span = self.span(scope, expr);
        if span.signed() || span.unsigned() {
            let low = self.num(scope, expr);
            let low = match span.lo >= 0 {
                true => low,
                false => light(scope, low),
            };
            let high = high_of(&low, span);
            return Wide { low, high, span };
        }
        // What an element that is read again is handed is worked out where
        // its fields are.
        if scope.home.is_some() {
            let value = self.carried_home(scope, expr, Self::full);
            return value.unwrap_or_else(|| written(0));
        }
        if scope.depth >= expr::MAX_DEPTH || !self.spend(&scope.at, 1) {
            // Refused there, or not worth writing.
            let low = self.num(scope, expr);
            return Wide {
                low,
                high: num(0),
                span,
            };
        }
        scope.depth += 1;
        let value = self.full_of(scope, expr, span);
        scope.depth -= 1;
        value
    }

    /// The same, of an expression that may be held neither with a sign
    /// nor without: from its parts, or as two values where it is one that
    /// something keeps.
    fn full_of(&mut self, scope: &mut Scope, expr: &Expr, span: Span) -> Wide {
        if let Some(value) = self.known(scope.ty, expr) {
            return written(value);
        }
        match expr {
            Expr::Unary(UnOp::Neg, inner) => {
                let zero = written(0);
                let inner = self.full(scope, inner);
                self.ring(scope, BinOp::Sub, zero, inner)
            }
            Expr::Unary(UnOp::BitNot, inner) => {
                let inner = self.full(scope, inner);
                Wide {
                    low: inner.low ^ num(-1),
                    high: inner.high ^ num(-1),
                    span: inner.span.inverted(),
                }
            }
            Expr::Binary(BinOp::Div | BinOp::Rem | BinOp::Shr, a, b) => {
                let Expr::Binary(op, ..) = expr else {
                    unreachable!("a binary operation");
                };
                self.parted(scope, *op, a, b)
            }
            Expr::Binary(op, a, b) => {
                let a = self.full(scope, a);
                let b = self.full(scope, b);
                self.ring(scope, *op, a, b)
            }
            Expr::Ternary(cond, then, other) => {
                let cond = self.num(scope, cond);
                let cond = light(scope, cond);
                let refused = worked(NumOp::Eq, cond.clone(), num(0));
                let mut side = |side, holds| {
                    self.only_when(scope, holds, |own, scope| {
                        let side = own.full(scope, side);
                        side.light(scope)
                    })
                };
                let then = side(then, &cond);
                let other = side(other, &refused);
                // What divides is in a slot, which is filled only on the
                // side that is taken.
                Wide {
                    low: either(cond.clone(), then.low, other.low),
                    high: either(cond, then.high, other.high),
                    span: then.span.or(other.span),
                }
            }
            Expr::Member(inner, name) if name == "to_i" => self.full_of(scope, inner, span),
            Expr::Name(name) => match self.choice_named(scope, name) {
                Some(place) => {
                    let low = self.num(scope, expr);
                    let high = self.high_of_read(scope, place, &low);
                    Wide { low, high, span }
                }
                None => {
                    let low = self.num(scope, expr);
                    let high = self.high_named(scope, name);
                    Wide { low, high, span }
                }
            },
            // Whoever has it is asked for both. Where there is no number,
            // that is refused, and not its high bits too.
            _ => {
                let low = self.num(scope, expr);
                if self.refused.iter().any(|one| one.at == scope.at) {
                    let high = num(0);
                    return Wide { low, high, span };
                }
                let high = Expr::Member(Box::new(expr.clone()), HIGH.into());
                let high = self.num(scope, &high);
                Wide { low, high, span }
            }
        }
    }

    /// The high bits of the number that a field of this type has just read,
    /// one that may have a sign or not: which it is is kept beside it.
    pub(super) fn high_of_read(&mut self, scope: &mut Scope, place: usize, low: &Num) -> Num {
        self.changed |= self.told_apart.insert((scope.ty, place));
        high_beside(low, slot(scope.kind(place)))
    }

    /// Keeps the least or the greatest of an array whose numbers may have a
    /// sign or not, once an element of it is read in the slot `value`: its
    /// high bits are kept beside it, under a name of their own.
    pub(super) fn extreme_apart(
        &mut self,
        scope: &mut Scope,
        value: usize,
        (kept_as, least): (&String, bool),
    ) -> Vec<Op> {
        let (kept, high) = (scope.hold(Some(kept_as)), high_as(kept_as));
        let high = scope.hold(Some(&high));
        let of = |low: usize, high: Num| Wide {
            low: slot(low),
            high,
            span: Span::HELD,
        };
        let mut ops = Vec::new();
        let since = scope.busy.len();
        let read = self.high_of_read(scope, scope.place(), &slot(value));
        let one = of(value, light_in(scope, &mut ops, read));
        let before = of(kept, slot(high));
        let better = match least {
            true => compared(BinOp::Lt, &one, &before),
            false => compared(BinOp::Lt, &before, &one),
        };
        // The first element is both, whatever the slots held.
        let first = self.name(scope, "_index").is(0);
        let better = light_in(scope, &mut ops, better | first);
        let moved =
            |from: usize, to: Num| set(from, slot(from) + (to - slot(from)) * better.clone());
        ops.extend([moved(kept, one.low), moved(high, one.high)]);
        scope.give_back(since, &[]);
        ops
    }

    /// The high bits of the least or the greatest of an array of this type,
    /// kept under this name.
    pub(super) fn high_of_extreme(&mut self, scope: &mut Scope, kept_as: &str) -> Num {
        slot(scope.hold(Some(&high_as(kept_as))))
    }

    /// The place of a field of this type that chooses between integers
    /// with a sign and integers of eight bytes without one: which was read
    /// is kept beside its number.
    fn choice_named(&self, scope: &Scope, name: &str) -> Option<usize> {
        let ty = self.nodes[scope.ty].ty;
        if name == "_" {
            return matches!(scope.it, It::Value(_)).then(|| scope.place());
        }
        if ty.params.iter().any(|param| param.id == name) {
            return None;
        }
        let mut fields = ty.seq.iter();
        let field = fields.position(|attr| attr.id.as_deref() == Some(name));
        field.or_else(|| self.instance_at(scope.ty, name))
    }

    /// The high bits of a computed instance, whose number was just asked
    /// for: those of its value, as it is written out where it is named.
    /// Where the number is kept because it depends on where the stream is,
    /// so are they: asking is what makes them kept, the next time
    /// everything is written.
    fn high_named(&mut self, scope: &mut Scope, name: &str) -> Num {
        let kept_as = high_as(name);
        if let Some(index) = self.instance_place(scope, name)
            && (scope.done.contains(&index) || scope.held.contains_key(&known_as(name)))
            && let Some(kept) = scope.held.get(&kept_as)
        {
            return slot(*kept);
        }
        let mark = scope.mark();
        let high = self.high_out(scope, name);
        // So are they where the number is what it was before.
        let ahead = scope.ahead || scope.held.contains_key(name);
        let kept = ahead && (moves(&high) || scope.before[mark.0..].iter().any(moved));
        match kept {
            true if self.kept.insert((scope.ty, kept_as)) => {
                self.changed = true;
                high
            }
            true => self.bad(scope, EITHER_THERE),
            false => high,
        }
    }

    /// The place of a computed instance among those of the type being
    /// written.
    fn instance_place(&self, scope: &Scope, name: &str) -> Option<usize> {
        let instances = &self.nodes[scope.ty].ty.instances;
        instances.iter().position(|instance| instance.id == name)
    }

    /// The high bits of the value of a computed instance, written out here
    /// under its condition.
    fn high_out(&mut self, scope: &mut Scope, name: &str) -> Num {
        let ty = self.nodes[scope.ty].ty;
        let instance = self.instance_place(scope, name);
        let body = instance.map(|index| &ty.instances[index].body);
        let Some(InstanceBody::Value { value, cond, .. }) = body else {
            return self.bad(scope, EITHER);
        };
        let high = Expr::Member(Box::new(value.clone()), HIGH.into());
        self.expanded(scope, name, &high, cond.as_ref())
    }

    /// Keeps the high bits of a computed instance that was just kept, when
    /// something asks for them: from where the stream is for both.
    pub(super) fn high_kept(&mut self, scope: &mut Scope, name: &str) {
        let kept_as = high_as(name);
        if !self.kept.contains(&(scope.ty, kept_as.clone())) {
            return;
        }
        let mark = scope.mark();
        let high = self.high_out(scope, name);
        // What it is worked out from is kept before the field too. A check
        // is not made there: whoever asks may be left aside.
        let filled = scope.before[mark.0..].iter().all(|op| fills(op, false));
        if filled && scope.doubt.is_none() {
            let ops = scope.before.split_off(mark.0);
            let kept = scope.hold(Some(&kept_as));
            scope.first(ops.into_iter().chain([set(kept, high)]));
        }
    }

    /// The high bits of a computed instance that is kept when it is
    /// reached, and the slot that keeps them, when something asks for them.
    pub(super) fn high_when_reached(
        &mut self,
        scope: &mut Scope,
        name: &str,
    ) -> Option<(usize, Num)> {
        let kept_as = high_as(name);
        if !self.kept.contains(&(scope.ty, kept_as.clone())) {
            return None;
        }
        let high = self.high_out(scope, name);
        Some((scope.hold(Some(&kept_as)), high))
    }

    /// How many elements a repetition is given. Fewer than none are none, as
    /// in all the languages of Kaitai. A number without a sign that is
    /// `2^63` and more is still more than any stream has.
    pub(super) fn times_asked(&mut self, scope: &mut Scope, said: &Expr) -> Num {
        let count = self.num(scope, said);
        let span = self.span(scope, said);
        if span.lo >= 0 {
            return count;
        }
        let count = light(scope, count);
        let sign = match span.signed() {
            true => None,
            false => self.high(scope, said),
        };
        let sign = sign.unwrap_or_else(|| count.clone());
        worked(NumOp::Mul, worked(NumOp::Le, num(0), sign), count)
    }

    /// What is asked of the high bits of an expression, where this type
    /// can tell them. Nothing where another structure is to be asked.
    pub(super) fn high(&mut self, scope: &mut Scope, of: &Expr) -> Option<Num> {
        let span = self.span(scope, of);
        let elsewhere =
            matches!(of, Expr::Member(_, name) if name != "to_i") || matches!(of, Expr::Index(..));
        let here = span.signed() || span.unsigned() || !elsewhere;
        here.then(|| self.full(scope, of).high)
    }

    /// An operation whose low bits come from the low bits of its numbers
    /// alone, with what it has above them.
    fn ring(&mut self, scope: &mut Scope, op: BinOp, a: Wide, b: Wide) -> Wide {
        // Past 128 bits, each number is held to 64 first.
        let (a, b) = match Span::reach(op, a.span, b.span) {
            Some(_) => (a.light(scope), b.light(scope)),
            None => (self.fit(scope, a), self.fit(scope, b)),
        };
        let reach = Span::reach(op, a.span, b.span);
        let (low, high) = match op {
            BinOp::Add => {
                let low = worked(NumOp::Add, a.low.clone(), b.low);
                let low = light(scope, low);
                let over = worked(NumOp::ULt, low.clone(), a.low);
                (low, plus(plus(a.high, b.high), over))
            }
            BinOp::Sub => {
                let under = worked(NumOp::ULt, a.low.clone(), b.low.clone());
                let low = worked(NumOp::Sub, a.low, b.low);
                (low, less(less(a.high, b.high), under))
            }
            BinOp::Mul => {
                let times = |a: &Num, b: &Num| match (a, b) {
                    (Num::Const(0), _) | (_, Num::Const(0)) => num(0),
                    (a, b) => worked(NumOp::Mul, a.clone(), b.clone()),
                };
                let above = worked(NumOp::UMulHigh, a.low.clone(), b.low.clone());
                let high = plus(above, times(&a.high, &b.low));
                let mut high = plus(high, times(&a.low, &b.high));
                if reach.is_none() {
                    // Past 2^127 it would be read as below zero: that is
                    // so where both are of one sign and it is not above.
                    high = light(scope, high);
                    let apart = worked(NumOp::Xor, a.high, b.high);
                    let alike = worked(NumOp::Xor, apart, num(-1));
                    let past = worked(NumOp::And, high.clone(), alike);
                    scope.demand(worked(NumOp::Le, num(0), past), Vec::new());
                }
                (worked(NumOp::Mul, a.low, b.low), high)
            }
            BinOp::Shl => {
                // A shift by 64 less the count, in two steps: a shift is
                // by less than 64.
                let rest = worked(NumOp::Xor, b.low.clone(), num(63));
                let out = worked(NumOp::UShr, a.low.clone(), num(1));
                let out = worked(NumOp::UShr, out, rest);
                let high = worked(NumOp::Shl, a.high, b.low.clone());
                (worked(NumOp::Shl, a.low, b.low), high | out)
            }
            _ => {
                let with = match op {
                    BinOp::BitAnd => NumOp::And,
                    BinOp::BitOr => NumOp::Or,
                    _ => NumOp::Xor,
                };
                (worked(with, a.low, b.low), worked(with, a.high, b.high))
            }
        };
        Wide {
            low,
            high,
            span: reach.unwrap_or(Span::ANY),
        }
    }

    /// The operations whose low bits depend on all the bits of their
    /// numbers: a division, a remainder, a shift to the right.
    fn parted(&mut self, scope: &mut Scope, op: BinOp, a: &Expr, b: &Expr) -> Wide {
        let spans = (self.span(scope, a), self.span(scope, b));
        let span = Span::of(op, spans.0, spans.1);
        let power = self.known(scope.ty, b).filter(|by| by.count_ones() == 1);
        let power = power.filter(|by| (1..=HALF).contains(by));
        match (op, power) {
            // What a power of two leaves is the low bits, whatever the
            // others are.
            (BinOp::Rem, Some(by)) => {
                let low = self.num(scope, a) & num((by - 1) as i64);
                return Wide {
                    low,
                    high: num(0),
                    span,
                };
            }
            (BinOp::Div, Some(by)) => {
                let a = self.full(scope, a);
                return self.shifted(scope, a, num(by.trailing_zeros().into()), span);
            }
            (BinOp::Shr, _) => {
                let a = self.full(scope, a);
                let by = self.num(scope, b);
                return self.shifted(scope, a, by, span);
            }
            _ => {}
        }
        let divided = |op: BinOp, a: Num, by: Num| match op {
            BinOp::Div => a.u_div(by),
            _ => a.u_rem(by),
        };
        if spans.0.unsigned() && spans.1.unsigned() {
            let a = self.num(scope, a);
            let by = self.num(scope, b);
            let by = sound(scope, by);
            return Wide {
                low: divided(op, a, by),
                high: num(0),
                span,
            };
        }
        // By the sizes of both, with the signs set apart.
        let a = self.full(scope, a);
        let b = self.full(scope, b);
        let since = scope.busy.len();
        let a = self.fit(scope, a);
        let b = self.fit(scope, b);
        let negative = |one: &Wide| match one.span.lo >= 0 {
            true => num(0),
            false => worked(NumOp::Lt, one.high.clone(), num(0)),
        };
        let (minus, by_minus) = (negative(&a), negative(&b));
        let size = light(scope, turned(a.low, &minus));
        let by = light(scope, turned(b.low, &by_minus));
        let by = sound(scope, by);
        let by = light(scope, by);
        let left = light(scope, divided(BinOp::Rem, size.clone(), by.clone()));
        let apart = worked(NumOp::Xor, minus, by_minus.clone());
        // Rounded down: where the signs are apart and something is left,
        // it is one further from zero.
        let more = and(apart.clone(), left.clone().is_not(0));
        let (value, sign) = match op {
            BinOp::Div => (plus(divided(BinOp::Div, size, by), more), apart),
            _ => (either(more, by - left.clone(), left), by_minus),
        };
        // The rest is only for these two: a rule has few slots.
        let value = kept(scope, value);
        let sign = kept(scope, sign);
        scope.give_back(since, &[&value, &sign]);
        let high = match &sign {
            Num::Const(0) => num(0),
            sign => num(0) - (sign.clone() & value.clone().is_not(0)),
        };
        Wide {
            low: turned(value, &sign),
            high,
            span,
        }
    }

    /// A number shifted to the right, by the low six bits of `by`.
    fn shifted(&mut self, scope: &mut Scope, value: Wide, by: Num, span: Span) -> Wide {
        if value.span.signed() || value.span.unsigned() {
            let with = match value.span.unsigned() {
                true => NumOp::UShr,
                false => NumOp::Shr,
            };
            let low = worked(with, value.low, by);
            let low = match span.lo >= 0 {
                true => low,
                false => light(scope, low),
            };
            let high = high_of(&low, span);
            return Wide { low, high, span };
        }
        let value = value.light(scope);
        let by = light(scope, by);
        let rest = worked(NumOp::Xor, by.clone(), num(63));
        let down = worked(NumOp::Shl, value.high.clone(), num(1));
        let down = worked(NumOp::Shl, down, rest);
        Wide {
            low: worked(NumOp::UShr, value.low, by.clone()) | down,
            high: worked(NumOp::Shr, value.high, by),
            span,
        }
    }

    /// An operation that looks at the whole of its numbers, when one of
    /// them may be held without a sign alone. Nothing for any other, which
    /// is written as it always was.
    pub(super) fn whole(
        &mut self,
        scope: &mut Scope,
        op: BinOp,
        a: &Expr,
        b: &Expr,
    ) -> Option<Num> {
        let parts = matches!(op, BinOp::Div | BinOp::Rem | BinOp::Shr);
        let compares = matches!(
            op,
            BinOp::Eq | BinOp::Ne | BinOp::Lt | BinOp::Le | BinOp::Gt | BinOp::Ge
        );
        if !(parts || compares) || !(self.concerned(scope, a) || self.concerned(scope, b)) {
            return None;
        }
        let (of_a, of_b) = (self.span(scope, a), self.span(scope, b));
        // By how much a number is shifted is in its low bits.
        if of_a.signed() && (of_b.signed() || op == BinOp::Shr) {
            return None;
        }
        if parts {
            return Some(self.parted(scope, op, a, b).low);
        }
        let mut a = self.full(scope, a);
        let mut b = self.full(scope, b);
        if !(of_a.unsigned() && of_b.unsigned()) {
            a = a.light(scope);
            b = b.light(scope);
        }
        Some(compared(op, &a, &b))
    }

    /// How a number that was just read, which a slot keeps, compares with
    /// an expression. Nothing where both are held with a sign.
    pub(super) fn read_against(
        &mut self,
        scope: &mut Scope,
        op: BinOp,
        (kept, what): (usize, &What),
        with: &Expr,
    ) -> Option<Num> {
        let span = integers(what)?;
        if span.signed() && !self.concerned(scope, with) {
            return None;
        }
        let of_with = self.span(scope, with);
        if span.signed() && of_with.signed() {
            return None;
        }
        let read = self.as_read(scope, kept, span);
        let with = self.full(scope, with);
        let with = match span.unsigned() && of_with.unsigned() {
            true => with,
            false => with.light(scope),
        };
        Some(compared(op, &read, &with))
    }

    /// The number of the field that was just read, in full.
    fn as_read(&mut self, scope: &mut Scope, kept: usize, span: Span) -> Wide {
        let low = slot(kept);
        let mut high = high_of(&low, span);
        if !(span.signed() || span.unsigned()) {
            let place = scope.place();
            self.changed |= self.told_apart.insert((scope.ty, place));
            high = high & (slot(scope.kind(place)) - 1);
        }
        Wide { low, high, span }
    }

    /// Whether a number that was just read is this constant.
    pub(super) fn read_is(
        &mut self,
        scope: &mut Scope,
        (kept, what): (usize, &What),
        value: i128,
    ) -> Num {
        let read = self.as_read(scope, kept, integers(what).unwrap_or(Span::SIGNED));
        compared(BinOp::Eq, &read, &written(value))
    }

    /// What a choice between constants is made on, when the 64 bits of the
    /// number do not say which of them it is: the place of the constant,
    /// from 1 on, or 0. Nothing where they do.
    pub(super) fn chosen_wide(
        &mut self,
        scope: &mut Scope,
        on: &Expr,
        among: &[Option<i128>],
    ) -> Option<Num> {
        let past = |one: &Option<i128>| one.is_some_and(|value| !Span::one(value).signed());
        if !(self.concerned(scope, on) || among.iter().any(past)) {
            return None;
        }
        let span = self.span(scope, on);
        let known = |value: &i128| Span::one(*value).within(span.held());
        if (span.signed() || span.unsigned()) && among.iter().flatten().all(known) {
            return None;
        }
        let on = self.full(scope, on);
        let on = on.light(scope);
        let mut found = num(0);
        for (place, value) in among.iter().enumerate() {
            // The first of two that are the same is the one.
            let Some(value) = value.filter(|_| !among[..place].contains(value)) else {
                continue;
            };
            let is = compared(BinOp::Eq, &on, &written(value));
            found = plus(found, times(is, place as i64 + 1));
        }
        Some(found)
    }

    /// The number that an expression is, for what holds only these: no
    /// match for any other. `held` is what 64 bits hold with a sign or
    /// without.
    pub(super) fn held_in(&mut self, scope: &mut Scope, expr: &Expr, held: Span) -> Num {
        if !self.concerned(scope, expr) {
            return self.num(scope, expr);
        }
        let span = self.span(scope, expr);
        if span.within(held) {
            return self.num(scope, expr);
        }
        let value = self.full(scope, expr);
        let value = value.light(scope);
        self.demand_within(scope, &value, held);
        value.low
    }

    /// No match unless a number is one of these.
    fn demand_within(&mut self, scope: &mut Scope, value: &Wide, held: Span) {
        let least = match value.span.lo >= held.lo {
            true => num(1),
            false => compared(BinOp::Ge, value, &written(held.lo)),
        };
        let most = match value.span.hi <= held.hi {
            true => num(1),
            false => compared(BinOp::Le, value, &written(held.hi)),
        };
        scope.demand(and(least, most), Vec::new());
    }

    /// Asks that a value that a type is handed is one that the type reads
    /// as it is: `key` is the value as the type `ty` writes it, and
    /// `given` the same as the rule being written does. What a parameter
    /// declares of the structure it is handed may be another thing than
    /// what it is.
    pub(super) fn handed_whole_number(
        &mut self,
        scope: &mut Scope,
        (ty, key): (usize, &Expr),
        given: &Expr,
    ) {
        if !self.any_wide() {
            return;
        }
        let taken = self.nature_in(ty, key).span();
        if !(taken.signed() || taken.unsigned()) {
            return;
        }
        let span = self.span(scope, given);
        if !span.within(taken.held()) {
            let value = self.full(scope, given);
            let value = value.light(scope);
            self.demand_within(scope, &value, taken.held());
        }
    }

    /// A number seen as one of another type of integers, when it may be
    /// held without a sign alone: itself, and no match when the type does
    /// not hold it. Eight bytes keep the 64 bits as they are.
    pub(super) fn seen_as_integer(
        &mut self,
        scope: &mut Scope,
        base: &Expr,
        (bits, signed): (u32, bool),
    ) -> Option<Num> {
        if bits >= 64 || !self.concerned(scope, base) || self.span(scope, base).signed() {
            return None;
        }
        let value = self.full(scope, base);
        let value = value.light(scope);
        self.casts += 1;
        self.demand_within(scope, &value, Span::of_bits(bits, signed));
        Some(value.low)
    }

    /// Whether an integer is any but zero.
    pub(super) fn but_zero(&mut self, scope: &mut Scope, expr: &Expr) -> Num {
        let span = self.span(scope, expr);
        if span.signed() || span.unsigned() {
            let value = self.num(scope, expr);
            return match span.within(Span::CONDITION) {
                true => value,
                false => worked(NumOp::Ne, value, num(0)),
            };
        }
        let value = self.full(scope, expr);
        worked(NumOp::Ne, value.low | value.high, num(0))
    }

    /// The float nearest to an integer.
    pub(super) fn nearest(&mut self, scope: &mut Scope, expr: &Expr) -> Num {
        self.nearest_by(scope, expr, |_, low, _| low)
    }

    /// The same of what `by` makes of the 64 bits of the integer, being told
    /// whether they are read with a sign.
    pub(super) fn nearest_by(
        &mut self,
        scope: &mut Scope,
        expr: &Expr,
        by: impl Fn(&mut Scope, Num, bool) -> Num,
    ) -> Num {
        let span = match self.concerned(scope, expr) {
            true => self.span(scope, expr),
            false => Span::SIGNED,
        };
        if span.signed() || span.unsigned() {
            let with = match span.signed() {
                true => NumOp::FromInt,
                false => NumOp::FromUnsigned,
            };
            let value = self.num(scope, expr);
            return worked(with, by(scope, value, span.signed()), num(0));
        }
        let value = self.full(scope, expr);
        let value = self.fit(scope, value);
        let unsigned = by(scope, value.low.clone(), false);
        let unsigned = worked(NumOp::FromUnsigned, unsigned, num(0));
        match value.span.lo >= 0 {
            true => unsigned,
            false => {
                let negative = worked(NumOp::Lt, value.high.clone(), num(0));
                let signed = by(scope, value.low.clone(), true);
                either(negative, worked(NumOp::FromInt, signed, num(0)), unsigned)
            }
        }
    }

    /// Which of these numbers an expression is, as the number that stands
    /// beside it, or 0: nothing where all are held with a sign.
    pub(super) fn which_whole(
        &mut self,
        scope: &mut Scope,
        of: &Expr,
        among: &[(i128, i64)],
    ) -> Option<Num> {
        if !self.concerned(scope, of) || self.span(scope, of).signed() {
            return None;
        }
        let value = self.full(scope, of);
        let value = value.light(scope);
        let is = |(one, number): &(i128, i64)| {
            times(compared(BinOp::Eq, &value, &written(*one)), *number)
        };
        Some(among.iter().map(is).fold(num(0), plus))
    }

    /// A number that is written in decimal, as the 64 bits that hold it, and
    /// whether it is below zero: nothing where it is held with a sign.
    pub(super) fn number_to_write(&mut self, scope: &mut Scope, of: &Expr) -> (Num, Option<Num>) {
        if !self.concerned(scope, of) || self.span(scope, of).signed() {
            return (self.num(scope, of), None);
        }
        let value = self.full(scope, of);
        let value = self.fit(scope, value).light(scope);
        let negative = match value.span.lo >= 0 {
            true => num(0),
            false => worked(NumOp::Lt, value.high, num(0)),
        };
        (value.low, Some(negative))
    }

    /// The least or the greatest of numbers that are written out one by
    /// one, when one of them may be held without a sign alone: `least`
    /// says which, and `high` which half is asked for.
    pub(super) fn extreme_whole(
        &mut self,
        scope: &mut Scope,
        items: &[Expr],
        least: bool,
        high: bool,
    ) -> Option<Num> {
        let concerned = items.iter().any(|item| self.concerned(scope, item));
        if !concerned || items.iter().all(|item| self.span(scope, item).signed()) {
            return None;
        }
        let spans: Vec<Span> = items.iter().map(|item| self.span(scope, item)).collect();
        let all = spans.into_iter().reduce(Span::or)?;
        let kept = (scope.borrow(), scope.borrow());
        let best = || Wide {
            low: slot(kept.0),
            high: slot(kept.1),
            span: all,
        };
        for (place, item) in items.iter().enumerate() {
            let one = self.full(scope, item);
            let one = one.light(scope);
            if place == 0 {
                scope
                    .before
                    .extend([set(kept.0, one.low), set(kept.1, one.high)]);
                continue;
            }
            let better = match least {
                true => compared(BinOp::Lt, &one, &best()),
                false => compared(BinOp::Gt, &one, &best()),
            };
            let better = light(scope, better);
            scope.before.extend([
                set(kept.0, either(better.clone(), one.low, slot(kept.0))),
                set(kept.1, either(better, one.high, slot(kept.1))),
            ]);
        }
        Some(slot(if high { kept.1 } else { kept.0 }))
    }
}

impl Span {
    /// What 64 bits hold when they are read as these numbers are.
    fn held(self) -> Span {
        match self.signed() {
            true => Span::SIGNED,
            false => Span::UNSIGNED,
        }
    }
}

/// A number that a description writes.
fn written(value: i128) -> Wide {
    Wide {
        low: num(value as i64),
        high: num((value >> 64) as i64),
        span: Span::one(value),
    }
}

fn times(condition: Num, by: i64) -> Num {
    match condition {
        Num::Const(0) => num(0),
        condition => worked(NumOp::Mul, condition, num(by)),
    }
}
