//! Bytes and strings: how far one goes, what is taken off its end, and the
//! encoding of a string.

use crate::expr::Expr;
use crate::model::{Attr, Extent, Terminator};
use crate::plan::build::{ahead, byte, bytes, choice, end, field, lit, many, not, seq, skip};
use crate::plan::{ByteSet, Num, Op};

use super::constants::Fixed;
use super::fields::sort;
use super::paths::chain;
use super::scope::{It, Scope};
use super::{Cut, Ender, Lowerer, Reading};

impl Lowerer<'_> {
    /// The encoding of the strings of a type that do not give theirs: its
    /// own, or that of the nearest type around it that gives one.
    pub(super) fn encoding(&self, ty: usize) -> Option<String> {
        let mut at = Some(ty);
        while let Some(index) = at {
            let node = &self.nodes[index];
            if node.ty.encoding.is_some() {
                return node.ty.encoding.clone();
            }
            at = node.parent;
        }
        None
    }

    /// Bytes or a string: a count of bytes, or a run up to a terminator.
    /// The field is the value: a terminator that is not part of it comes
    /// after the field.
    /// Bytes, or text when an encoding and whether a zero ends it are
    /// given.
    pub(super) fn raw(
        &mut self,
        scope: &mut Scope,
        attr: &Attr,
        text: Option<(Option<String>, bool)>,
    ) -> Vec<Op> {
        let zero_ended = matches!(text, Some((_, true)));
        let encoding = text.as_ref().and_then(|(encoding, _)| encoding.as_deref());
        let unit = unit(encoding);
        let reading = |cut: Cut| match text.clone() {
            Some((encoding, _)) => Reading::Text { encoding, cut },
            None => Reading::Bytes(cut),
        };
        let ender = match &attr.extent {
            // A terminator or a padding inside counted bytes changes the
            // value, not what is read.
            Some(extent @ Extent::Sized { size, .. }) => {
                let id = self.field(scope, attr, reading(cut(extent, zero_ended, unit)));
                let len = self.size(scope, size);
                let mut ops = Vec::new();
                scope.flush(&mut ops);
                ops.push(field(id, skip(len)));
                return ops;
            }
            Some(Extent::Terminated(ender)) => *ender,
            None if zero_ended => Terminator::new(0),
            None => return vec![self.no(scope, "attr/bytes with no size")],
        };
        // The field stops where its value does.
        let id = self.field(scope, attr, reading(Cut::default()));
        let Some((value, found)) = up_to(ender, width(ender.byte, unit)) else {
            return vec![self.no(scope, "attr/terminator kept and not consumed")];
        };
        let mut ops = vec![field(id, value)];
        ops.extend(found);
        ops
    }

    /// `bytes` or `a string` when an expression is known to be that: a
    /// constant, or a field named from the type it stands in.
    pub(super) fn text_of(&self, scope: &Scope, expr: &Expr) -> Option<&'static str> {
        if let Some(fixed) = Fixed::of(expr) {
            return Some(fixed.sort());
        }
        let plain = self.uncast(scope.ty, expr);
        let expr = plain.as_ref().unwrap_or(expr);
        let names = chain(expr)?;
        if let (["_"], It::Other(sort)) = (&names[..], &scope.it) {
            return text(Some(sort));
        }
        let (_, attr) = self.field_named(scope.ty, &names)?;
        text(sort(&attr.what)).filter(|_| attr.repeat.is_none())
    }
}

/// What an attribute reads when that is bytes or a string.
pub(super) fn text(sort: Option<&'static str>) -> Option<&'static str> {
    sort.filter(|sort| matches!(*sort, "bytes" | "a string"))
}

/// How many bytes the zero that ends a string is in this encoding: those of
/// one code unit.
pub(super) fn unit(encoding: Option<&str>) -> u8 {
    match encoding.map(str::to_ascii_uppercase).as_deref() {
        Some("UTF-16LE" | "UTF-16BE") => 2,
        Some("UTF-32LE" | "UTF-32BE") => 4,
        _ => 1,
    }
}

/// How many bytes a terminator is in a string whose zero is `unit` bytes:
/// only the zero is wider than a byte.
fn width(byte: u8, unit: u8) -> u8 {
    match byte {
        0 => unit,
        _ => 1,
    }
}

/// What reads a value up to its terminator, and what follows the value when
/// the terminator is not part of it. Nothing for a terminator that is part
/// of the value and left for the next field.
pub(super) fn up_to(ender: Terminator, width: u8) -> Option<(Op, Option<Op>)> {
    let set = ByteSet::of(&[ender.byte]);
    let wide = width > 1;
    let (mut run, one) = match wide {
        false => (bytes(set.inverted()), byte(set)),
        // One code unit at a time, from the start of the value.
        true => {
            let one = lit(&vec![ender.byte; usize::from(width)]);
            let other = seq([not(one.clone()), skip(i64::from(width))]);
            (many(other), one)
        }
    };
    // A stream that ends inside a code unit ends the value there: what is
    // left of it is part of the value.
    if wide && !ender.eos_error {
        run = seq([run, choice([ahead(one.clone()), skip(Num::Left)])]);
    }
    let mut found = match ender.consume {
        true => one,
        false => ahead(one),
    };
    if !ender.eos_error {
        found = choice([found, end()]);
    }
    match (ender.include, ender.consume) {
        (false, _) => Some((run, Some(found))),
        (true, true) => Some((Op::Seq(vec![run, found]), None)),
        (true, false) => None,
    }
}

/// What is taken off the end of bytes that have this extent, or of a string
/// that a zero ends when nothing else is said to. `unit` is how many bytes
/// the zero that ends a string is, 1 for bytes.
pub(super) fn cut(extent: &Extent, zero_ended: bool, unit: u8) -> Cut {
    let (terminator, pad) = match extent {
        Extent::Sized {
            terminator,
            pad_right,
            ..
        } => (*terminator, *pad_right),
        Extent::Terminated(ender) => (Some(*ender), None),
    };
    let zero = zero_ended.then_some((0, false));
    let ender = terminator.map(|ender| (ender.byte, ender.include));
    let terminator = ender.or(zero).map(|(byte, included)| Ender {
        byte,
        width: width(byte, unit),
        included,
    });
    Cut { pad, terminator }
}
