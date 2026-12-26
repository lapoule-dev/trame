//! Short names to write plans by hand.

use super::{ByteSet, Case, Change, Decoder, Given, Make, Num, NumOp, Op, Piece};
use crate::prim::Prim;
use std::ops;

pub fn seq(items: impl Into<Vec<Op>>) -> Op {
    Op::Seq(items.into())
}

pub fn choice(alternatives: impl Into<Vec<Op>>) -> Op {
    Op::Choice(alternatives.into())
}

/// The first of these ways that matches, or what there is for the bound that
/// one of them passes: how deep, the steps, what is decoded, what a reader
/// gave up for.
pub fn tried(ways: impl Into<Vec<Op>>, past: [Op; 4]) -> Op {
    Op::Tried {
        ways: ways.into(),
        past: Box::new(past),
    }
}

/// What a rule does, which reads what `rule` does with these numbers, for as
/// long as it reads it.
pub fn open(rule: usize, numbers: impl Into<Vec<Num>>, body: Op) -> Op {
    Op::Open {
        rule,
        numbers: numbers.into(),
        body: Box::new(body),
    }
}

/// What `rule` would read here with these numbers is being read already: how
/// many fields were found before it goes to the slot `into`.
pub fn again(rule: usize, numbers: impl Into<Vec<Num>>, into: usize) -> Op {
    Op::Again {
        rule,
        numbers: numbers.into(),
        into,
    }
}

/// The body any number of times.
pub fn many(body: Op) -> Op {
    Op::Many {
        min: 0,
        body: Box::new(body),
    }
}

/// The body at least once.
pub fn many1(body: Op) -> Op {
    Op::Many {
        min: 1,
        body: Box::new(body),
    }
}

/// The body, or nothing.
pub fn opt(body: Op) -> Op {
    Op::Choice(vec![body, Op::Seq(Vec::new())])
}

pub fn times(count: impl Into<Num>, body: Op) -> Op {
    Op::Times {
        count: count.into(),
        body: Box::new(body),
    }
}

/// The body as long as `more` is not 0.
pub fn as_long_as(more: impl Into<Num>, body: Op) -> Op {
    Op::While {
        more: more.into(),
        body: Box::new(body),
    }
}

pub fn lit(bytes: &[u8]) -> Op {
    Op::Lit(bytes.to_vec())
}

pub fn byte(set: ByteSet) -> Op {
    Op::Byte(set)
}

/// The longest run of bytes of the set, possibly empty.
pub fn bytes(set: ByteSet) -> Op {
    Op::Run { set, min: 0 }
}

/// The longest run of bytes of the set, at least one.
pub fn bytes1(set: ByteSet) -> Op {
    Op::Run { set, min: 1 }
}

pub fn prim(prim: Prim) -> Op {
    Op::Prim { prim, into: None }
}

/// A primitive whose word is kept in a slot.
pub fn keep(prim: Prim, slot: usize) -> Op {
    Op::Prim {
        prim,
        into: Some(slot),
    }
}

pub fn skip(len: impl Into<Num>) -> Op {
    Op::Skip(len.into())
}

pub fn sub(len: impl Into<Num>, body: Op) -> Op {
    Op::Sub {
        len: len.into(),
        body: Box::new(body),
    }
}

pub fn switch(on: impl Into<Num>, cases: impl Into<Vec<Case>>) -> Op {
    Op::Switch {
        on: on.into(),
        cases: cases.into(),
        default: None,
    }
}

pub fn switch_or(on: impl Into<Num>, cases: impl Into<Vec<Case>>, default: Op) -> Op {
    Op::Switch {
        on: on.into(),
        cases: cases.into(),
        default: Some(Box::new(default)),
    }
}

/// A case for one value.
pub fn case(value: i64, body: Op) -> Case {
    Case {
        lo: value,
        hi: value,
        body,
    }
}

/// A case for a range of values, both ends included.
pub fn cases(lo: i64, hi: i64, body: Op) -> Case {
    Case { lo, hi, body }
}

pub fn ahead(body: Op) -> Op {
    Op::Ahead(Box::new(body))
}

pub fn not(body: Op) -> Op {
    Op::Not(Box::new(body))
}

pub fn also(body: Op) -> Op {
    Op::Also(Box::new(body))
}

/// The body from `pos`, in a view that ends at `end`.
pub fn at(pos: impl Into<Num>, end: impl Into<Num>, body: Op) -> Op {
    Op::At {
        pos: pos.into(),
        end: end.into(),
        body: Box::new(body),
    }
}

/// The body over the bytes left in the view, once decoded.
pub fn decode(decoder: Decoder, body: Op) -> Op {
    Op::Decode {
        decoder,
        body: Box::new(body),
    }
}

/// A type that is not in the plan, handed these. Each member that is asked
/// for, by the names that lead to it, is kept in two slots: whether it was
/// found, then the number it is. The body is over the bytes that say what
/// was found.
pub fn typed(
    name: &str,
    args: impl Into<Vec<Given>>,
    asked: impl IntoIterator<Item = (Vec<String>, [usize; 2])>,
    body: Op,
) -> Op {
    let (asked, slots): (Vec<_>, Vec<_>) = asked.into_iter().unzip();
    let decoder = Decoder::Type {
        name: name.into(),
        args: args.into(),
        asked,
    };
    let kept = slots.into_iter();
    let kept = kept.flat_map(|[found, value]| [keep(Prim::U8, found), keep(Prim::S64Le, value)]);
    decode(decoder, seq(kept.chain([body]).collect::<Vec<_>>()))
}

pub fn call(rule: usize, args: impl Into<Vec<Num>>) -> Op {
    call_into(rule, args, [])
}

/// A call that keeps the numbers the rule gives back: for each, the slot
/// that takes it, or nothing.
pub fn call_into(
    rule: usize,
    args: impl Into<Vec<Num>>,
    into: impl Into<Vec<Option<usize>>>,
) -> Op {
    Op::Call {
        rule,
        args: args.into(),
        into: into.into(),
    }
}

pub fn field(field: u32, body: Op) -> Op {
    Op::Field {
        field,
        body: Box::new(body),
    }
}

/// A field that is worth this number, which no byte says.
pub fn worth(field: u32, value: impl Into<Num>) -> Op {
    let value = value.into();
    Op::Worth { field, value }
}

/// Bytes joined from pieces and then changed: a slot takes their address,
/// another how many they are.
pub fn make(
    pieces: impl Into<Vec<Piece>>,
    changes: impl Into<Vec<Change>>,
    pos: usize,
    len: usize,
) -> Op {
    let make = Make {
        pieces: pieces.into(),
        changes: changes.into(),
    };
    Op::Make {
        make: Box::new(make),
        pos,
        len,
    }
}

/// The bytes that stand at an address of the run, to make others of.
pub fn held(pos: impl Into<Num>, len: impl Into<Num>) -> Piece {
    Piece::At {
        pos: pos.into(),
        len: len.into(),
    }
}

/// The bytes of each element of a list, end to end, from the slot that holds
/// where its last record is ([`record`]) and how many there are.
pub fn each_of(last: usize, count: impl Into<Num>) -> Piece {
    Piece::Each {
        last: slot(last),
        count: count.into(),
    }
}

/// The eight bytes of a number, the lowest first.
pub fn word(value: impl Into<Num>) -> Piece {
    Piece::Word(value.into())
}

/// Adds an element to a list that a function is handed: `last` is the slot
/// that holds where its last record is, and holds where the new one is
/// after. What the element is takes two numbers, as [`Held`](super::Held) says. `size`
/// is a slot that is written over.
pub fn record(last: usize, element: (Num, Num), size: usize) -> Op {
    let pieces = [word(slot(last)), word(element.0), word(element.1)];
    make(pieces, [], last, size)
}

/// A number in decimal, read with a sign.
pub fn decimal(value: impl Into<Num>) -> Piece {
    Piece::Decimal {
        value: value.into(),
        signed: true,
    }
}

pub fn set(slot: usize, value: impl Into<Num>) -> Op {
    Op::Let {
        slot,
        value: value.into(),
    }
}

pub fn check(value: impl Into<Num>) -> Op {
    Op::Check(value.into())
}

/// Never matches.
pub fn fail() -> Op {
    Op::Check(Num::Const(0))
}

pub fn end() -> Op {
    Op::End
}

pub fn slot(index: usize) -> Num {
    Num::Slot(index)
}

pub fn num(value: i64) -> Num {
    Num::Const(value)
}

pub fn peek(ahead: u32) -> Num {
    Num::Peek(ahead)
}

/// How many fields were recorded so far: [`Num::Found`].
pub fn found() -> Num {
    Num::Found
}

impl From<i64> for Num {
    fn from(value: i64) -> Num {
        Num::Const(value)
    }
}

impl Num {
    fn bin(self, op: NumOp, other: impl Into<Num>) -> Num {
        Num::Bin(op, Box::new(self), Box::new(other.into()))
    }

    /// 1 when both are equal.
    pub fn is(self, other: impl Into<Num>) -> Num {
        self.bin(NumOp::Eq, other)
    }

    pub fn is_not(self, other: impl Into<Num>) -> Num {
        self.bin(NumOp::Ne, other)
    }

    pub fn below(self, other: impl Into<Num>) -> Num {
        self.bin(NumOp::Lt, other)
    }

    pub fn at_most(self, other: impl Into<Num>) -> Num {
        self.bin(NumOp::Le, other)
    }

    pub fn above(self, other: impl Into<Num>) -> Num {
        other.into().bin(NumOp::Lt, self)
    }

    pub fn at_least(self, other: impl Into<Num>) -> Num {
        other.into().bin(NumOp::Le, self)
    }
}

/// A float written out: the number that holds its bits.
pub fn float(value: f64) -> Num {
    Num::Const(value.to_bits() as i64)
}

/// The operations of floats. Both sides are numbers that hold floats: an
/// integer is made one first, with [`Num::from_int`].
impl Num {
    pub fn f_add(self, other: Num) -> Num {
        self.bin(NumOp::FAdd, other)
    }

    pub fn f_sub(self, other: Num) -> Num {
        self.bin(NumOp::FSub, other)
    }

    pub fn f_mul(self, other: Num) -> Num {
        self.bin(NumOp::FMul, other)
    }

    pub fn f_div(self, other: Num) -> Num {
        self.bin(NumOp::FDiv, other)
    }

    /// What is left of a float, 0 or of the sign of the other.
    pub fn f_rem(self, other: Num) -> Num {
        self.bin(NumOp::FRem, other)
    }

    /// 1 when both are equal, as floats are.
    pub fn f_is(self, other: Num) -> Num {
        self.bin(NumOp::FEq, other)
    }

    pub fn f_is_not(self, other: Num) -> Num {
        self.bin(NumOp::FNe, other)
    }

    pub fn f_below(self, other: Num) -> Num {
        self.bin(NumOp::FLt, other)
    }

    pub fn f_at_most(self, other: Num) -> Num {
        self.bin(NumOp::FLe, other)
    }

    pub fn f_above(self, other: Num) -> Num {
        other.bin(NumOp::FLt, self)
    }

    pub fn f_at_least(self, other: Num) -> Num {
        other.bin(NumOp::FLe, self)
    }

    /// The float nearest to this integer.
    pub fn from_int(self) -> Num {
        self.bin(NumOp::FromInt, 0)
    }

    /// The float of eight bytes that this float of four bytes is.
    pub fn from_single(self) -> Num {
        self.bin(NumOp::FromSingle, 0)
    }

    /// The integer this float is without what follows its point.
    pub fn to_int(self) -> Num {
        self.bin(NumOp::ToInt, 0)
    }
}

/// The operations that read both sides as numbers without a sign.
impl Num {
    pub fn u_below(self, other: impl Into<Num>) -> Num {
        self.bin(NumOp::ULt, other)
    }

    pub fn u_at_most(self, other: impl Into<Num>) -> Num {
        self.bin(NumOp::ULe, other)
    }

    pub fn u_div(self, other: impl Into<Num>) -> Num {
        self.bin(NumOp::UDiv, other)
    }

    pub fn u_rem(self, other: impl Into<Num>) -> Num {
        self.bin(NumOp::URem, other)
    }

    /// The bits moved down, zeros coming in.
    pub fn u_shr(self, other: impl Into<Num>) -> Num {
        self.bin(NumOp::UShr, other)
    }

    /// What the product has above its 64 low bits.
    pub fn u_mul_high(self, other: impl Into<Num>) -> Num {
        self.bin(NumOp::UMulHigh, other)
    }

    /// The float nearest to this number, read without a sign.
    pub fn from_unsigned(self) -> Num {
        self.bin(NumOp::FromUnsigned, 0)
    }
}

macro_rules! operators {
    ($($trait:ident, $method:ident, $op:ident;)*) => {$(
        impl<T: Into<Num>> ops::$trait<T> for Num {
            type Output = Num;
            fn $method(self, other: T) -> Num {
                self.bin(NumOp::$op, other)
            }
        }
    )*};
}
operators! {
    Add, add, Add;
    Sub, sub, Sub;
    Mul, mul, Mul;
    Div, div, Div;
    Rem, rem, Rem;
    BitAnd, bitand, And;
    BitOr, bitor, Or;
    BitXor, bitxor, Xor;
    Shl, shl, Shl;
    Shr, shr, Shr;
}
