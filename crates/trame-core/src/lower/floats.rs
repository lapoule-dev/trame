//! Floats: the expressions that are floats, and what `valid` says of one.
//!
//! A plan has no type for a float: one is the 64 bits of a float of eight
//! bytes, in a slot like any number, and nothing in the slot says so. The
//! lowering does: before an expression is written it is asked what it is
//! ([`Nature`]), from the description alone. A number written with a
//! point is a float, and so are a field that reads one, a parameter of
//! that type, what is worked out from a float by `+ - * / %` or `-`, the
//! side of a `?:` when either side is one, and what a computed instance
//! or a member of a structure is when its own value is one.
//!
//! An integer that meets a float becomes the nearest float, and the
//! operation is that of floats; comparing a float gives a condition.
//! `to_i` cuts a float toward zero. A float that no integer of 64 bits
//! holds, or that is no number, has none: there is no match, only where
//! Kaitai looks for it, as for a division by zero. Dividing a float by
//! zero is no error: it gives an infinity, or what is no number, and its
//! remainder is what is no number.
//!
//! A float of four bytes is kept as the same float of eight: where a
//! field that an expression names is read, and where an element is read
//! again. A field that chooses between numbers is a float when one of them
//! is, and what it takes is kept as a float of eight there, an integer too.
//! So every float in a slot, handed to a rule or given back by
//! one is of eight bytes, whatever was read.
//!
//! What takes an integer refuses a float, by name: a size, a count, a
//! condition, a place, a parameter that is an integer. An expression is
//! written as a float only when whoever takes it was told that it is one
//! ([`Floats`]), so a float never passes for an integer: what the
//! lowering cannot tell is taken for an integer, and the float inside it
//! is then refused where it is read.
//!
//! A value that a rule hands another, or gives back to it, is a float
//! when the rule that works it out writes it as one. It is handed to
//! what takes it for the same alone: a float where an integer is taken,
//! or an integer where a float is, is refused each time it is handed.
//!
//! A float seen as an integer is cut as `to_i` cuts it, and is then seen as
//! that integer is; seen as a condition, it is true unless it is zero. What
//! is seen as a float of four bytes is the nearest of those, kept as the
//! same float of eight.
//!
//! Refused as well: a float in an operation on bits or on conditions, and
//! any method of a float but `to_i`.
//!
//! # What `valid` says of a float
//!
//! It is said with the integers of a plan, from the bits as they were
//! read. Their order is that of the floats all the same once the sign is
//! set apart, because the other bits grow with the size of the number. So a
//! float has a place on a line of integers: its bits without the sign,
//! counted downwards below zero. Two floats compare as their places do, and the two zeros are one
//! place. What is not a number has bits above those of every float: it
//! has no place, is equal to nothing and is in no range, so no number that
//! `valid` says lets it pass. An expression alone says what it lets pass.
//!
//! What a float is compared with is a number written out, which is given
//! its place when the plan is written. A float of four bytes is compared
//! as the number it is: a constant that no float of four bytes is stands
//! between two of them, and nothing is equal to it.
//!
//! Where one of these numbers has to be worked out, the float is compared
//! with each as two floats are in an expression. An integer that no float
//! is counts for the nearest in both ways, as in an expression.

use std::cmp::Ordering;
use std::collections::HashMap;

use crate::expr::{self, BinOp, Expr, UnOp};
use crate::model::{Attr, Instance, InstanceBody, Number, Param, Valid, ValueType, What};
use crate::plan::build::{check, float as float_of, num, set, slot};
use crate::plan::{Num, NumOp, Op};

use super::Lowerer;
use super::cases::once;
use super::casts::{Cast, seen};
use super::divisions::under;
use super::fields::sort;
use super::later::IN_THE_END;
use super::once::either;
use super::scope::{It, Scope};
use super::sides::spread;
use super::sizes::bytes_for;
use super::unsigned::{HIGH, Span, held_by, integers, on_the_side, read_unsigned};

/// A float where an integer is taken.
pub(super) const WANTED: &str = "expr/a float where an integer is wanted";

/// A float in an operation that integers and conditions have alone.
const BITS: &str = "expr/bits or logic on a float";

/// How many expressions inside one another are looked through to tell
/// what one is, computed instances and members included. Past that it is
/// not known, and what is not known to be a float is not taken for one.
const LEVELS: usize = 4 * expr::MAX_DEPTH;

/// The first float that is too great for an integer of 64 bits: 2^63.
const PAST: f64 = 9_223_372_036_854_775_808.0;

/// What an expression is, as far as a float, or a number of eight bytes
/// without a sign, may be it or be found through it.
#[derive(Clone, Copy, PartialEq)]
pub(super) enum Nature {
    Float,
    /// An array of floats.
    Floats,
    /// A structure of this type.
    Structure(usize),
    /// An array of structures of this type.
    Structures(usize),
    /// An integer or a condition, which is one of these.
    Integer(Span),
    /// An array of such integers.
    Integers(Span),
    /// Arrays or lists inside one another, this many more than one around
    /// what the innermost are of.
    Inside(u8, Of),
    /// None of these, and nothing any of them is named through: bytes, a
    /// string, a stream. An integer that nothing says more of is taken
    /// for one that has a sign.
    Plain,
    /// It cannot be told: a member of a structure whose type is not
    /// known, or what is nested too deep. It is taken for an integer.
    Unknown,
}

/// What the innermost of lists that are inside one another are of.
#[derive(Clone, Copy, PartialEq)]
pub(super) enum Of {
    Floats,
    Structures(usize),
    Integers(Span),
}

impl Of {
    fn many(self) -> Nature {
        match self {
            Of::Floats => Nature::Floats,
            Of::Structures(of) => Nature::Structures(of),
            Of::Integers(span) => Nature::Integers(span),
        }
    }
}

impl Nature {
    /// What a list is of items that are each this.
    fn listed(self) -> Nature {
        match self {
            Nature::Float => Nature::Floats,
            Nature::Structure(of) => Nature::Structures(of),
            Nature::Integer(span) => Nature::Integers(span),
            Nature::Floats => Nature::Inside(1, Of::Floats),
            Nature::Structures(of) => Nature::Inside(1, Of::Structures(of)),
            Nature::Integers(span) => Nature::Inside(1, Of::Integers(span)),
            Nature::Inside(levels, of) => match levels.checked_add(1) {
                Some(levels) => Nature::Inside(levels, of),
                None => Nature::Unknown,
            },
            Nature::Plain => Nature::Plain,
            Nature::Unknown => Nature::Unknown,
        }
    }

    /// What an element is of an array or a list that is this.
    fn element(self) -> Nature {
        match self {
            Nature::Floats => Nature::Float,
            Nature::Structures(of) => Nature::Structure(of),
            Nature::Integers(span) => Nature::Integer(span),
            Nature::Inside(1, of) => of.many(),
            Nature::Inside(levels, of) => Nature::Inside(levels - 1, of),
            Nature::Unknown => Nature::Unknown,
            _ => Nature::Plain,
        }
    }

    /// What is one of these two, by a condition or by a place in a list. A
    /// float is enough: the integer beside it is then made one.
    fn or(self, other: Nature) -> Nature {
        match (self, other) {
            (Nature::Float, _) | (_, Nature::Float) => Nature::Float,
            (Nature::Plain, Nature::Plain) => Nature::Plain,
            (Nature::Integer(_) | Nature::Plain, Nature::Integer(_) | Nature::Plain) => {
                Nature::Integer(self.span().or(other.span()))
            }
            // Two arrays, whose elements are then what one is.
            (Nature::Floats, Nature::Floats | Nature::Integers(_))
            | (Nature::Integers(_), Nature::Floats) => Nature::Floats,
            (Nature::Integers(one), Nature::Integers(other)) => Nature::Integers(one.or(other)),
            (Nature::Inside(..), Nature::Inside(..)) => match self.element().or(other.element()) {
                Nature::Unknown => Nature::Unknown,
                each => each.listed(),
            },
            // Two structures, or two arrays of them, of one type.
            (one, other) if one == other => one,
            _ => Nature::Unknown,
        }
    }
}

/// What the lowering keeps of floats.
#[derive(Default)]
pub(super) struct Floats {
    /// Whether the library has a float at all: a field or a parameter
    /// that is one, or one written out in a computed instance. Looked
    /// for once.
    any: Option<bool>,
    /// What each computed instance is, as a type and the place of the
    /// instance in it. Nothing while it is being looked for.
    pub(super) values: HashMap<(usize, usize), Option<Nature>>,
    /// How deep the expression is that may be a float: whoever takes it
    /// knows that it is one. The first float written at that depth is the
    /// one, and none below it.
    open: Option<usize>,
}

/// The place of a float of eight bytes.
fn place(value: f64) -> i64 {
    let size = (value.to_bits() & (u64::MAX >> 1)) as i64;
    match value.is_sign_negative() {
        true => -size,
        false => size,
    }
}

/// The place of a float of four bytes among those of four bytes.
fn narrow(value: f32) -> i64 {
    let size = i64::from(value.to_bits() & (u32::MAX >> 1));
    match value.is_sign_negative() {
        true => -size,
        false => size,
    }
}

/// Where a number stands among the floats of a width: the place of the
/// greatest that is not above it, and that of the least that is not below
/// it. They are one place when the number is a float of that width.
fn around(value: f64, wide: bool) -> (i64, i64) {
    if wide {
        return (place(value), place(value));
    }
    let near = value as f32;
    let at = narrow(near);
    match f64::from(near).partial_cmp(&value) {
        Some(Ordering::Less) => (at, at + 1),
        Some(Ordering::Greater) => (at - 1, at),
        _ => (at, at),
    }
}

/// A number that a description writes out, as the nearest float of eight
/// bytes. One below zero is read as one number, with its sign.
fn written(expr: &Expr) -> Option<f64> {
    match expr {
        Expr::Float(value) => Some(*value),
        Expr::Int(value) => Some(*value as f64),
        _ => None,
    }
}

/// The name under which a rule keeps the float that a field reads when
/// nothing can name it: no name of a description has a space.
pub(super) fn unnamed(place: usize) -> String {
    format!("{place} read")
}

/// Whether a float that is read is kept as one of eight bytes, and not
/// of four. A choice keeps one of eight whatever it takes.
fn wide(what: &What) -> bool {
    match what {
        What::Switch(_) => true,
        What::Number(Number::Exact(prim)) => prim.size() == 8,
        What::Number(Number::Default { bytes, .. }) => *bytes == 8,
        _ => false,
    }
}

impl Lowerer<'_> {
    /// What a float must be, as checks after it: `bits` is the slot that
    /// keeps its bits, which is left with its place.
    pub(super) fn valid_float(
        &mut self,
        scope: &mut Scope,
        what: &What,
        valid: &Valid,
        bits: usize,
    ) -> Vec<Op> {
        let ends = [&valid.eq, &valid.min, &valid.max];
        let ends = ends.into_iter().flatten().chain(&valid.any_of);
        match ends.map(written).collect::<Option<Vec<_>>>().as_deref() {
            // An expression alone says what it lets pass.
            Some([]) => Vec::new(),
            Some(_) => placed(what, valid, bits),
            None => self.valid_worked(scope, what, valid, bits),
        }
    }

    /// The same where a number has to be worked out: the float itself is
    /// compared with each.
    fn valid_worked(
        &mut self,
        scope: &mut Scope,
        what: &What,
        valid: &Valid,
        bits: usize,
    ) -> Vec<Op> {
        let mut ops = Vec::new();
        ops.extend(widened(what, Some(bits)));
        let read = || slot(bits);
        if let Some(eq) = &valid.eq {
            let eq = self.real(scope, eq);
            scope.flush(&mut ops);
            ops.push(check(worked(NumOp::FEq, read(), eq)));
        }
        if let Some(min) = &valid.min {
            let min = self.real(scope, min);
            scope.flush(&mut ops);
            ops.push(check(worked(NumOp::FLe, min, read())));
        }
        if let Some(max) = &valid.max {
            let max = self.real(scope, max);
            scope.flush(&mut ops);
            ops.push(check(worked(NumOp::FLe, read(), max)));
        }
        let mut any: Option<Num> = None;
        for one in &valid.any_of {
            let same = |own: &mut Self, scope: &mut Scope| {
                worked(NumOp::FEq, read(), own.real(scope, one))
            };
            // Kaitai stops at the first that is the number.
            any = Some(match any {
                Some(any) => {
                    let open = any.clone().is(0);
                    let same = self.only_when(scope, &open, same);
                    any | under(same, &open)
                }
                None => same(self, scope),
            });
        }
        scope.flush(&mut ops);
        ops.extend(any.map(check));
        ops
    }
}

/// What a float must be, where every number that it is compared with is
/// written out: by its place among the floats, which `bits` is left with.
fn placed(what: &What, valid: &Valid, bits: usize) -> Vec<Op> {
    let wide = wide(what);
    // Where the sign is, the other bits, and the bits of infinity.
    let (sign, rest, most) = match wide {
        true => (63, i64::MAX, f64::INFINITY.to_bits() as i64),
        false => (31, i64::from(i32::MAX), i64::from(f32::INFINITY.to_bits())),
    };
    let size = slot(bits) & rest;
    let below = (slot(bits) >> sign) & 1;
    let mut ops = vec![
        check(size.clone().at_most(most)),
        set(bits, size * (num(1) - below * 2)),
    ];
    let at = || slot(bits);
    let beside = |with: &Expr| written(with).map(|value| around(value, wide));
    if let Some((under, over)) = valid.eq.as_ref().and_then(beside) {
        ops.push(check(at().is(under) & i64::from(under == over)));
    }
    if let Some((_, over)) = valid.min.as_ref().and_then(beside) {
        ops.push(check(at().at_least(over)));
    }
    if let Some((under, _)) = valid.max.as_ref().and_then(beside) {
        ops.push(check(at().at_most(under)));
    }
    if !valid.any_of.is_empty() {
        let mut any: Num = num(0);
        for one in &valid.any_of {
            if let Some((under, over)) = beside(one) {
                any = any | (at().is(under) & i64::from(under == over));
            }
        }
        ops.push(check(any));
    }
    ops
}

/// Whether what an attribute reads is a float: for a choice, when each of
/// its cases is a number, and one of them a float.
pub(crate) fn reads_float(what: &What) -> bool {
    sort(what) == Some("a float")
}

/// Whether a float is written out in an expression.
fn writes_float(expr: &Expr) -> bool {
    let any = |items: &[Expr]| items.iter().any(writes_float);
    match expr {
        Expr::Float(_) => true,
        Expr::Cast(base, written) => Cast::to_floats(written) || writes_float(base),
        Expr::Member(base, _) | Expr::Unary(_, base) => writes_float(base),
        Expr::Index(a, b) | Expr::Binary(_, a, b) => writes_float(a) || writes_float(b),
        Expr::Ternary(a, b, c) => [a, b, c].into_iter().any(|one| writes_float(one)),
        Expr::Call(base, _, args) => writes_float(base) || any(args),
        Expr::Array(items) | Expr::Interp(items) => any(items),
        _ => false,
    }
}

/// Whether a parameter is a float.
fn takes_float(param: &Param) -> bool {
    param.ty.as_ref().is_some_and(is_float)
}

/// Whether a parameter is a list of floats.
fn takes_floats(param: &Param) -> bool {
    matches!(&param.ty, Some(ValueType::Array(of)) if is_float(of))
}

/// Whether what is passed is a float.
fn is_float(ty: &ValueType) -> bool {
    matches!(ty, ValueType::Number(number)
        if sort(&What::Number(*number)) == Some("a float"))
}

/// The number that a string of the description writes.
fn written_as(text: &str, radix: u32) -> Nature {
    let known = i128::from_str_radix(text, radix).ok();
    known.map_or(Nature::Plain, |value| Nature::Integer(Span::one(value)))
}

/// An operation of a plan on these numbers: worked out here when both
/// are written out, by the definition that both engines follow.
pub(super) fn worked(op: NumOp, a: Num, b: Num) -> Num {
    match (&a, &b) {
        (Num::Const(a), Num::Const(b)) => num(op.apply(*a, *b)),
        _ => Num::Bin(op, Box::new(a), Box::new(b)),
    }
}

/// What makes the bits of a float of four bytes, kept in a slot as they
/// were read, those of the same float of eight bytes. Nothing for
/// anything else that is read.
pub(super) fn widened(what: &What, kept: Option<usize>) -> Option<Op> {
    let narrow = sort(what) == Some("a float") && !wide(what);
    let kept = kept.filter(|_| narrow)?;
    Some(set(kept, worked(NumOp::FromSingle, slot(kept), num(0))))
}

/// What makes the number that a case of a choice left in a slot the float
/// that the choice is. Nothing for a choice that is no float.
pub(super) fn float_of_case(choice: &What, case: &What, kept: Option<usize>) -> Option<Op> {
    let kept = kept.filter(|_| reads_float(choice))?;
    let from = match (reads_float(case), read_unsigned(case)) {
        (true, _) => return widened(case, Some(kept)),
        (false, true) => NumOp::FromUnsigned,
        (false, false) => NumOp::FromInt,
    };
    Some(set(kept, worked(from, slot(kept), num(0))))
}

/// A size that a description says without a file.
fn sizing(known: Option<u64>) -> Nature {
    Nature::Integer(known.map_or(Span::COUNT, |known| Span::one(known.into())))
}

impl Lowerer<'_> {
    /// Whether the library has a float at all. In one that has none, only
    /// a number written out with a point is a float, and it is seen where
    /// it is written.
    fn any_float(&mut self) -> bool {
        if let Some(any) = self.floats.any {
            return any;
        }
        let read = |instance: &Instance| match &instance.body {
            InstanceBody::Read { attr, .. } => reads_float(&attr.what),
            InstanceBody::Value { value, .. } => writes_float(value),
        };
        let any = self.nodes.iter().any(|node| {
            let ty = node.ty;
            ty.params
                .iter()
                .any(|param| takes_float(param) || takes_floats(param))
                || ty.seq.iter().any(|attr| reads_float(&attr.what))
                || ty.instances.iter().any(read)
        });
        self.floats.any = Some(any);
        any
    }

    /// What an expression is, as a type writes it. `it` is the place of
    /// the field that `_` stands for, and `left` how many levels may still
    /// be looked through.
    fn nature(&mut self, ty: usize, it: Option<usize>, expr: &Expr, left: usize) -> Nature {
        let Some(left) = left.checked_sub(1) else {
            return Nature::Unknown;
        };
        match expr {
            Expr::Float(_) => Nature::Float,
            Expr::Int(_) | Expr::Bool(_) | Expr::EnumLit { .. } => {
                let known = self.known(ty, expr).map(Span::one);
                known.map_or(Nature::Plain, Nature::Integer)
            }
            Expr::Name(name) => self.named(ty, it, name, left),
            Expr::Array(items) => {
                let items: Vec<Nature> = (items.iter())
                    .map(|item| self.nature(ty, it, item, left))
                    .collect();
                let spans = items.iter().map(|item| match item {
                    Nature::Integer(_) | Nature::Plain => Some(item.span()),
                    _ => None,
                });
                let spans: Option<Vec<Span>> = spans.collect();
                let known = !items.contains(&Nature::Unknown);
                match spans.and_then(|spans| spans.into_iter().reduce(Span::or)) {
                    _ if items.contains(&Nature::Float) => Nature::Floats,
                    Some(span) => Nature::Integers(span),
                    // Structures, or other lists.
                    None => match items.into_iter().reduce(Nature::or) {
                        // Of several sorts, each of which is known.
                        Some(Nature::Unknown) if known => Nature::Plain,
                        Some(each) => each.listed(),
                        None => Nature::Plain,
                    },
                }
            }
            Expr::Unary(op, inner) => {
                let inner = self.nature(ty, it, inner, left);
                match (op, inner) {
                    (UnOp::Neg, Nature::Float) => Nature::Float,
                    (UnOp::Neg, inner) => Nature::Integer(self.numbers(inner).negated()),
                    (UnOp::BitNot, inner) => Nature::Integer(self.numbers(inner).inverted()),
                    (UnOp::Not, _) => Nature::Integer(Span::CONDITION),
                }
            }
            Expr::Binary(op, a, b) => {
                let (a, b) = (self.nature(ty, it, a, left), self.nature(ty, it, b, left));
                let float = matches!(
                    op,
                    BinOp::Add | BinOp::Sub | BinOp::Mul | BinOp::Div | BinOp::Rem
                );
                match (a, b) {
                    _ if float && (a == Nature::Float || b == Nature::Float) => Nature::Float,
                    // Two strings that are joined, or two integers of
                    // which nothing is known.
                    (Nature::Plain, Nature::Plain) => Nature::Plain,
                    (a, b) => Nature::Integer(Span::of(*op, self.numbers(a), self.numbers(b))),
                }
            }
            // One side is enough: the other is then made a float.
            Expr::Ternary(_, then, other) => {
                let then = self.nature(ty, it, then, left);
                then.or(self.nature(ty, it, other, left))
            }
            Expr::Cast(base, written) => match self.cast(ty, written) {
                Cast::Type(seen) => Nature::Structure(seen),
                Cast::Integer { bits, signed } => {
                    let base = self.nature(ty, it, base, left);
                    Nature::Integer(self.numbers(base).seen_as(bits, signed))
                }
                Cast::Float { .. } => Nature::Float,
                Cast::Condition => Nature::Integer(Span::CONDITION),
                _ => self.cast_to_many(ty, written),
            },
            Expr::Member(base, name) => {
                if let Some(seen) = seen(name) {
                    return Nature::Structure(seen);
                }
                if name == HIGH {
                    return Nature::Integer(Span::SIGNED);
                }
                if let (Expr::Str(text), "to_i") = (&**base, name.as_str()) {
                    return written_as(text, 10);
                }
                let base = self.nature(ty, it, base, left);
                match (base, name.as_str()) {
                    (base, IN_THE_END) => base,
                    (Nature::Structure(of), _) => self.named(of, None, name, left),
                    (Nature::Floats, "first" | "last" | "min" | "max") => Nature::Float,
                    (Nature::Structures(_) | Nature::Inside(..), "first" | "last") => {
                        base.element()
                    }
                    (Nature::Integers(span), "first" | "last" | "min" | "max") => {
                        Nature::Integer(span)
                    }
                    (Nature::Integer(span), "to_i") => Nature::Integer(span),
                    (Nature::Unknown, _) => self.somewhere(name, left),
                    (_, "size" | "length" | "pos") => Nature::Integer(Span::THERE),
                    (_, "_sizeof") => Nature::Integer(Span::COUNT),
                    _ => Nature::Plain,
                }
            }
            Expr::Index(base, _) => self.nature(ty, it, base, left).element(),
            Expr::SizeOf { ty: name, bits } => {
                let known = self.bits_of_name(ty, name);
                sizing(known.map(|known| if *bits { known } else { bytes_for(known) }))
            }
            Expr::Call(base, name, args) => match (&**base, name.as_str(), &args[..]) {
                (Expr::Str(text), "to_i", [Expr::Int(radix @ 2..=36)]) => {
                    written_as(text, *radix as u32)
                }
                _ => Nature::Plain,
            },
            _ => Nature::Plain,
        }
    }

    /// What a member of this name is, of a structure whose type is not
    /// known: an integer when it is one in every type that has it, and
    /// not known otherwise.
    fn somewhere(&mut self, name: &str, left: usize) -> Nature {
        if let Some(known) = self.unsigned.named.get(name) {
            return *known;
        }
        // It may be asked of itself.
        self.unsigned.named.insert(name.into(), Nature::Unknown);
        let mut all = match name {
            // What an array, bytes or a string has too.
            "size" | "length" | "pos" => Some(Span::THERE),
            "_sizeof" => Some(Span::COUNT),
            _ => None,
        };
        let more = matches!(name, "first" | "last" | "min" | "max" | "to_i");
        let known = !more && !name.starts_with('_') || name == "_sizeof";
        for ty in 0..self.nodes.len() {
            let node = self.nodes[ty].ty;
            let has = node.params.iter().any(|param| param.id == name)
                || (node.seq.iter()).any(|attr| attr.id.as_deref() == Some(name))
                || node.instances.iter().any(|instance| instance.id == name);
            if !known || !has {
                continue;
            }
            let span = match self.named(ty, None, name, left) {
                one @ (Nature::Integer(_) | Nature::Plain) => one.span(),
                _ => return Nature::Unknown,
            };
            all = Some(all.map_or(span, |all| all.or(span)));
        }
        let found = all.map_or(Nature::Unknown, Nature::Integer);
        self.unsigned.named.insert(name.into(), found);
        found
    }

    /// What a cast to bytes or to an array is.
    fn cast_to_many(&self, ty: usize, written: &str) -> Nature {
        let of = match written {
            "bytes" => "u1",
            written => written.strip_suffix("[]").unwrap_or_default(),
        };
        match self.cast(ty, of) {
            Cast::Integer { bits, signed } => Nature::Integers(Span::ANY.seen_as(bits, signed)),
            Cast::Float { .. } => Nature::Floats,
            Cast::Condition => Nature::Integers(Span::CONDITION),
            _ => Nature::Plain,
        }
    }

    /// What a name is in a type: looked up as a name is where it is
    /// written, a parameter before a field, a field before an instance.
    fn named(&mut self, ty: usize, it: Option<usize>, name: &str, left: usize) -> Nature {
        if let Some(seen) = seen(name) {
            return Nature::Structure(seen);
        }
        match name {
            "_" => {
                let read = it.and_then(|place| self.read_at_place(ty, place));
                return read.map_or(Nature::Plain, |attr| self.nature_read(ty, attr, true));
            }
            "_root" => return Nature::Structure(self.top(ty)),
            "_parent" => return self.above[ty].map_or(Nature::Unknown, Nature::Structure),
            "_index" => return Nature::Integer(Span::THERE),
            "_sizeof" => return sizing(self.bits_of_type(ty).map(bytes_for)),
            "_io" => return Nature::Plain,
            _ => {}
        }
        let node = self.nodes[ty].ty;
        if let Some(param) = node.params.iter().find(|param| param.id == name) {
            return self.nature_handed(ty, param);
        }
        let is = |attr: &&Attr| attr.id.as_deref() == Some(name);
        if let Some(attr) = node.seq.iter().find(is) {
            return self.nature_read(ty, attr, false);
        }
        let Some(index) = node.instances.iter().position(|one| one.id == name) else {
            return Nature::Plain;
        };
        let value = match &node.instances[index].body {
            InstanceBody::Read { attr, .. } => return self.nature_read(ty, attr, false),
            InstanceBody::Value { value, .. } => value,
        };
        match self.floats.values.get(&(ty, index)) {
            Some(Some(known)) => return *known,
            // It is worked out from itself.
            Some(None) => return Nature::Unknown,
            None => {}
        }
        self.floats.values.insert((ty, index), None);
        let found = self.nature(ty, None, value, left);
        // Kept even when it is not known, so that an instance is the same
        // thing to whoever hands it and to whoever takes it.
        self.floats.values.insert((ty, index), Some(found));
        found
    }

    /// The attribute that is read at a place of a type, if one is.
    fn read_at_place(&self, ty: usize, place: usize) -> Option<&Attr> {
        let ty = self.nodes[ty].ty;
        match (ty.seq.get(place), place.checked_sub(ty.seq.len())) {
            (Some(attr), _) => Some(attr),
            (None, Some(index)) => match &ty.instances.get(index)?.body {
                InstanceBody::Read { attr, .. } => Some(attr),
                InstanceBody::Value { .. } => None,
            },
            (None, None) => None,
        }
    }

    /// What a field of a type reads: `one` for a single element of it.
    fn nature_read(&self, ty: usize, attr: &Attr, one: bool) -> Nature {
        let many = attr.repeat.is_some() && !one;
        match (sort(&attr.what), self.type_of(ty, &attr.what), many) {
            (Some("a float"), _, false) => Nature::Float,
            (Some("a float"), _, true) => Nature::Floats,
            (_, Some(of), false) => Nature::Structure(of),
            (_, Some(of), true) => Nature::Structures(of),
            // One of several types, or a type that is not found.
            (Some("a structure"), None, _) => Nature::Unknown,
            _ => match (integers(&attr.what), many) {
                (Some(span), false) => Nature::Integer(span),
                (Some(span), true) => Nature::Integers(span),
                (None, _) => Nature::Plain,
            },
        }
    }

    /// What a parameter of a type is, by the type it is given.
    fn nature_handed(&self, ty: usize, param: &Param) -> Nature {
        let one = |value: &ValueType| match value {
            ValueType::Number(number) if sort(&What::Number(*number)).is_some() => Nature::Float,
            ValueType::Number(_) | ValueType::Bits(_) => Nature::Integer(held_by(Some(value))),
            ValueType::User(path) => match self.find_type(ty, path) {
                Some(of) => Nature::Structure(of),
                None => Nature::Unknown,
            },
            ValueType::Struct | ValueType::Any => Nature::Unknown,
            _ => Nature::Plain,
        };
        match &param.ty {
            None => Nature::Plain,
            Some(ValueType::Array(inner)) => match one(inner) {
                Nature::Float => Nature::Floats,
                Nature::Structure(of) => Nature::Structures(of),
                Nature::Integer(span) => Nature::Integers(span),
                other => other,
            },
            Some(value) => one(value),
        }
    }

    /// What an expression is where it is written.
    pub(super) fn nature_here(&mut self, scope: &Scope, expr: &Expr) -> Nature {
        let it = (!matches!(scope.it, It::Nothing)).then(|| scope.place());
        self.nature_from(scope.ty, it, expr)
    }

    /// What a value is as this type writes it.
    pub(super) fn nature_in(&mut self, ty: usize, value: &Expr) -> Nature {
        self.nature_from(ty, None, value)
    }

    fn nature_from(&mut self, ty: usize, it: Option<usize>, expr: &Expr) -> Nature {
        self.any_wide();
        self.nature(ty, it, expr, LEVELS)
    }

    /// Whether an expression is a float where it is written.
    pub(super) fn is_float(&mut self, scope: &Scope, expr: &Expr) -> bool {
        self.nature_here(scope, expr) == Nature::Float
    }

    /// The type of the structure that an expression names from a type, as
    /// far as the description says it.
    pub(super) fn structure_named(&mut self, ty: usize, expr: &Expr) -> Option<usize> {
        // Names are looked up here whether the library has a float or not.
        let any = self.floats.any.replace(true);
        let nature = self.nature_in(ty, expr);
        self.floats.any = any;
        match nature {
            Nature::Structure(of) => Some(of),
            _ => None,
        }
    }

    /// What is written with one float let through: the first expression
    /// that is a float, one level down from here. An integer written there
    /// before it leaves it to the float, and what is deeper is not asked.
    fn opening(
        &mut self,
        scope: &mut Scope,
        write: impl FnOnce(&mut Self, &mut Scope) -> Num,
    ) -> Num {
        let around = self.floats.open.replace(scope.depth + 1);
        let value = write(self, scope);
        self.floats.open = around;
        value
    }

    /// A number that is taken as a float: itself when it is one, and the
    /// nearest float to an integer.
    pub(super) fn real(&mut self, scope: &mut Scope, expr: &Expr) -> Num {
        match self.is_float(scope, expr) {
            true => self.opening(scope, |lowerer, scope| lowerer.num(scope, expr)),
            false => self.nearest(scope, expr),
        }
    }

    /// What a call hands for a parameter that is a number: a float for one
    /// that is a float, and an integer for any other.
    pub(super) fn argued(&mut self, scope: &mut Scope, param: &Param, arg: &Expr) -> Num {
        match takes_float(param) {
            true => self.real(scope, arg),
            false => self.held_in(scope, arg, held_by(param.ty.as_ref())),
        }
    }

    /// An integer that a list of floats has, handed as `key` for the type
    /// `ty`, as the nearest float: a list is of floats when one of its
    /// elements is one. Nothing for anything else.
    pub(super) fn among_floats(
        &mut self,
        scope: &Scope,
        (ty, key): (usize, &Expr),
        written: &Expr,
    ) -> Option<Expr> {
        let element = match key {
            Expr::Index(..) => true,
            Expr::Member(_, name) => matches!(name.as_str(), "first" | "last"),
            _ => false,
        };
        if !element || !self.any_float() || self.nature_in(ty, key) != Nature::Float {
            return None;
        }
        let said = self.written(written).clone();
        let whole = matches!(self.nature_here(scope, &said), Nature::Integer(_));
        let one = || Box::new(Expr::Float(1.0));
        whole.then(|| Expr::Binary(BinOp::Mul, Box::new(said), one()))
    }

    /// Refuses a value that is handed as what whoever takes it does not
    /// take it for. `key` is the value for the type `ty`, which takes a
    /// float when the key is one there, and `written` is the same as the
    /// rule being written writes it. It is asked each time a value is
    /// handed: one that was worked out for another key is handed as it
    /// was written then.
    pub(super) fn handed_as(&mut self, scope: &Scope, (ty, key): (usize, &Expr), written: &Expr) {
        if !self.any_float() {
            return;
        }
        let wanted = self.nature_in(ty, key) == Nature::Float;
        let written = self.written(written);
        match (wanted, self.is_float(scope, written)) {
            (true, false) => self.refuse(scope, "expr/an integer handed where a float is taken"),
            (false, true) => self.refuse(scope, WANTED),
            _ => {}
        }
    }

    /// A value that a type gives back or is handed, worked out where it
    /// is handed: a float when it is written as one, whoever takes it.
    pub(super) fn handed_out(&mut self, scope: &mut Scope, written: &Expr) -> Num {
        match self.any_float() && self.is_float(scope, written) {
            true => self.opening(scope, |lowerer, scope| lowerer.worked_out(scope, written)),
            false => self.worked_out(scope, written),
        }
    }

    /// Whether a float is let through for the expression being written
    /// here: what it names may be one.
    fn taking(&self, scope: &Scope) -> bool {
        self.floats.open == Some(scope.depth + 1)
    }

    /// What an attribute reads when no slot keeps it for the expression
    /// being written: neither an integer, nor a float where one is let
    /// through.
    pub(super) fn not_kept(&self, scope: &Scope, what: &What) -> Option<&'static str> {
        sort(what).filter(|sort| *sort != "a float" || !self.taking(scope))
    }

    /// An expression that floats decide: an operation on a float, a float
    /// where none may be, or a float that is named. Nothing for an
    /// expression that is written as any other: every one that is no
    /// float and has none to work on.
    pub(super) fn float(&mut self, scope: &mut Scope, expr: &Expr) -> Option<Num> {
        // In a library without a float, only a number written with a point
        // is one.
        if !self.any_float() && !writes_float(expr) {
            return None;
        }
        let float = self.is_float(scope, expr);
        let open = float && self.floats.open == Some(scope.depth);
        if open {
            self.floats.open = None;
        }
        let value = match expr {
            Expr::Unary(op, inner) if self.is_float(scope, inner) => match op {
                UnOp::Neg if open => {
                    let inner = self.real(scope, inner);
                    worked(NumOp::FSub, float_of(-0.0), inner)
                }
                UnOp::Neg => self.bad(scope, WANTED),
                UnOp::BitNot | UnOp::Not => self.bad(scope, BITS),
            },
            // Bytes and strings come first, as they do for integers.
            Expr::Binary(op, a, b) if self.is_float(scope, a) || self.is_float(scope, b) => {
                match self.on_texts(scope, *op, a, b) {
                    Some(said) => said,
                    None => self.mixed(scope, open, *op, a, b),
                }
            }
            // A condition that is a float is refused where it is written.
            Expr::Ternary(cond, then, other) if float => match open {
                true => self.one_of_two(scope, cond, then, other),
                false => self.bad(scope, WANTED),
            },
            // A member that no description writes is asked of the value
            // itself.
            Expr::Member(base, name) if !name.contains(' ') && self.is_float(scope, base) => {
                match name.as_str() {
                    "to_i" => self.cut(scope, base),
                    _ => self.bad(scope, format!("expr/method: {name}")),
                }
            }
            Expr::Cast(base, written) if float || self.is_float(scope, base) => {
                match self.cast(scope.ty, written) {
                    Cast::Float { .. } if !open => self.bad(scope, WANTED),
                    Cast::Float { single: false } => self.real(scope, base),
                    Cast::Float { single: true } => self.single(scope, base),
                    Cast::Integer { bits, signed } => self.cut_to(scope, base, (bits, signed)),
                    Cast::Condition => {
                        let value = self.real(scope, base);
                        worked(NumOp::FNe, value, float_of(0.0))
                    }
                    _ => return None,
                }
            }
            // Which element, at any place of what is written.
            _ if self.float_inside(scope, expr) => self.bad(scope, WANTED),
            _ if !float => return None,
            _ if !open => self.bad(scope, WANTED),
            Expr::Name(name) => self.named_float(scope, name),
            Expr::Index(..) | Expr::Member(..) => match self.float_asked(scope, expr) {
                Some(value) => value,
                // Written another way, or kept by the rule as an integer
                // is, it is the same float.
                None => self.opening(scope, |lowerer, scope| match (expr, spread(expr)) {
                    (_, Some(either)) => lowerer.num(scope, &either),
                    (Expr::Member(base, name), _) => lowerer.member(scope, expr, base, name),
                    _ => lowerer.element_of(scope, expr),
                }),
            },
            _ => return None,
        };
        Some(value)
    }

    /// A float that is asked of an item of a list that an expression makes,
    /// or of the list.
    fn float_asked(&mut self, scope: &mut Scope, expr: &Expr) -> Option<Num> {
        let asked = self.of_item(scope, expr, Self::real);
        asked.or_else(|| self.float_listed(scope, expr))
    }

    /// Whether an element is asked for at a place that is a float, in
    /// what a member or an element is taken of.
    fn float_inside(&mut self, scope: &Scope, mut expr: &Expr) -> bool {
        loop {
            expr = match expr {
                Expr::Index(_, at) if self.is_float(scope, at) => return true,
                Expr::Index(base, _) | Expr::Member(base, _) | Expr::Cast(base, _) => base,
                _ => return false,
            };
        }
    }

    /// A name that is a float, where one may be.
    fn named_float(&mut self, scope: &mut Scope, name: &str) -> Num {
        if name == "_" {
            // The float just read is kept under the name of its field,
            // once something asks for it as a number, or under one of its
            // own: an instance that has the name of a field cannot be
            // named.
            let place = scope.place();
            let kept = self.name_at(scope.ty, place);
            let fields = self.nodes[scope.ty].ty.seq.len();
            let named = place < fields || self.instance_at(scope.ty, kept) == Some(place);
            let kept = match named && !kept.is_empty() {
                true => kept.to_string(),
                false => unnamed(place),
            };
            return match scope.held.get(&kept) {
                Some(&held) => slot(held),
                None if self.kept.insert((scope.ty, kept)) => {
                    self.changed = true;
                    num(0)
                }
                None => self.bad(scope, "expr/a float as a value"),
            };
        }
        // The value of a computed instance is written next: it is a float
        // as the instance is.
        self.opening(scope, |lowerer, scope| lowerer.name(scope, name))
    }

    /// An operation of two numbers one of which is a float.
    fn mixed(&mut self, scope: &mut Scope, open: bool, op: BinOp, a: &Expr, b: &Expr) -> Num {
        let (with, gives_float) = match op {
            BinOp::Add => (NumOp::FAdd, true),
            BinOp::Sub => (NumOp::FSub, true),
            BinOp::Mul => (NumOp::FMul, true),
            BinOp::Div => (NumOp::FDiv, true),
            BinOp::Rem => (NumOp::FRem, true),
            BinOp::Eq => (NumOp::FEq, false),
            BinOp::Ne => (NumOp::FNe, false),
            BinOp::Lt | BinOp::Gt => (NumOp::FLt, false),
            BinOp::Le | BinOp::Ge => (NumOp::FLe, false),
            _ => return self.bad(scope, BITS),
        };
        if gives_float && !open {
            return self.bad(scope, WANTED);
        }
        let a = self.real(scope, a);
        let b = self.real(scope, b);
        match op {
            BinOp::Gt | BinOp::Ge => worked(with, b, a),
            _ => worked(with, a, b),
        }
    }

    /// One float or another, by a condition: written as it is for
    /// integers, the bits of the one that is chosen being kept as they
    /// are.
    fn one_of_two(&mut self, scope: &mut Scope, cond: &Expr, then: &Expr, other: &Expr) -> Num {
        let cond = self.num(scope, cond);
        let refused = cond.clone().is(0);
        let then = self.only_when(scope, &cond, |own, scope| own.real(scope, then));
        let other = self.only_when(scope, &refused, |own, scope| own.real(scope, other));
        let then = under(then, &cond);
        let other = under(other, &refused);
        either(cond, then, other)
    }

    /// A number as a float of four bytes, kept as the same one of eight: the
    /// nearest to it, and the even one of two that are as near.
    fn single(&mut self, scope: &mut Scope, expr: &Expr) -> Num {
        let value = match self.nature_here(scope, expr) {
            Nature::Float => self.real(scope, expr),
            // As many bits as a float of four bytes has.
            whole if whole.span().within(Span::of_bits(25, true)) => {
                return self.nearest(scope, expr);
            }
            // It is brought near once, not to eight bytes and then to four.
            _ => self.nearest_by(scope, expr, on_the_side),
        };
        if let Num::Const(bits) = value {
            return float_of(f64::from(f64::from_bits(bits as u64) as f32));
        }
        // A float of eight bytes has 29 bits more after its point. Without
        // its sign, one float is above another as its bits are.
        let value = once(scope, value);
        let size = once(scope, value.clone() & i64::MAX);
        let (half, more) = (1 << 28, (1 << 29) - 1);
        let even = (size.clone() >> 29) & 1;
        let near = once(scope, (size.clone() + (half - 1) + even) & !more);
        let bits = |value: f32| f64::from(value).to_bits() as i64;
        let past = near.clone().above(bits(f32::MAX));
        let near = either(past, num(bits(f32::INFINITY)), near);
        // What is no number stays one.
        let none = size.clone().above(bits(f32::INFINITY));
        let near = either(none, size.clone(), near);
        // The least floats of four bytes are all as far apart: so are those
        // of eight about this number, and a sum is brought near to them.
        let about = || float_of(1.5 * 2f64.powi(-97));
        let sum = worked(NumOp::FAdd, size.clone(), about());
        let least = worked(NumOp::FSub, sum, about());
        let small = size.below(bits(f32::MIN_POSITIVE));
        either(small, least, near) | (value & i64::MIN)
    }

    /// A float seen as an integer: cut toward zero, then seen as any integer
    /// is. Eight bytes without a sign hold more of them.
    fn cut_to(&mut self, scope: &mut Scope, whole: &Expr, (bits, signed): (u32, bool)) -> Num {
        if bits < 64 || signed {
            let value = self.cut(scope, whole);
            return self.number_as(scope, value, bits, signed);
        }
        let value = self.real(scope, whole);
        let value = once(scope, value);
        let least = worked(NumOp::FLe, float_of(-PAST), value.clone());
        let most = worked(NumOp::FLt, value.clone(), float_of(2.0 * PAST));
        scope.demand(least & most, Vec::new());
        // The highest bit is set apart: it is the sign of what is cut.
        let high = worked(NumOp::FLe, float_of(PAST), value.clone());
        let past = high.clone() * float_of(PAST);
        let low = worked(NumOp::ToInt, worked(NumOp::FSub, value, past), num(0));
        low ^ (high << 63)
    }

    /// A float cut toward zero to the integer it holds. One that no
    /// integer of 64 bits holds, or that is no number, is no match.
    fn cut(&mut self, scope: &mut Scope, whole: &Expr) -> Num {
        let value = match self.real(scope, whole) {
            Num::Const(bits) => {
                let value = f64::from_bits(bits as u64);
                if !(-PAST..PAST).contains(&value) {
                    scope.demand(num(0), Vec::new());
                }
                return num(NumOp::ToInt.apply(bits, 0));
            }
            // Written three times below: once is enough for what is not
            // a slot already.
            Num::Slot(kept) => slot(kept),
            heavy => {
                let kept = scope.borrow();
                scope.before.push(set(kept, heavy));
                slot(kept)
            }
        };
        let least = worked(NumOp::FLe, float_of(-PAST), value.clone());
        let most = worked(NumOp::FLt, value.clone(), float_of(PAST));
        scope.demand(least & most, Vec::new());
        worked(NumOp::ToInt, value, num(0))
    }
}
