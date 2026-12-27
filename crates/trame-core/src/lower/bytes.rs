//! Bytes and strings: how far one goes, what is taken off its end, and the
//! encoding of a string.

use crate::encoding::Charset;
use crate::encoding::Encoding;
use crate::expr::Expr;
use crate::model::{Attr, Extent, Size, Terminator};
use crate::plan::build::{
    ahead, also, byte, bytes, choice, end, field, lit, many, not, seq, set, skip,
};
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
        let unit = unit(encoding, zero_ended);
        let reading = |cut: Cut| match text.clone() {
            Some((encoding, _)) => Reading::Text {
                encoding: encoding.map(Charset::from),
                cut,
            },
            None => Reading::Bytes(cut),
        };
        let ender = match &attr.extent {
            // A terminator or a padding inside counted bytes changes the
            // value, not what is read.
            Some(extent @ Extent::Sized { size, .. }) => {
                let cut = cut(extent, zero_ended, unit);
                let id = self.field(scope, attr, reading(cut));
                let len = self.size(scope, size);
                let mut ops = Vec::new();
                scope.flush(&mut ops);
                ops.push(field(id, self.counted_bytes(scope, len, &cut)));
                return ops;
            }
            Some(Extent::Terminated(ender)) => *ender,
            None if zero_ended => Terminator::new(0),
            None => return vec![self.no(scope, "attr/bytes with no size")],
        };
        // The field stops where its value does.
        let id = self.field(scope, attr, reading(Cut::default()));
        let bytes = up_to(ender, width(ender.byte, unit));
        let read = self.ended_bytes(scope, field(id, bytes.value.clone()));
        bytes.around(read)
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

/// How many bytes the zero that ends a value is: those of one code unit of
/// this encoding for a string that a zero ends of itself, and one for
/// anything else. A terminator that is written is a byte, a zero too, in
/// any encoding.
pub(super) fn unit(encoding: Option<&str>, zero_ended: bool) -> u8 {
    match encoding.filter(|_| zero_ended).and_then(Encoding::named) {
        Some(Encoding::Utf16Le | Encoding::Utf16Be) => 2,
        Some(Encoding::Utf32Le | Encoding::Utf32Be) => 4,
        // Kaitai ends a string with one zero byte when the name of its
        // encoding says no order.
        _ => 1,
    }
}

/// How many bytes a terminator is where the zero is `unit` bytes: only the
/// zero is wider than a byte.
fn width(byte: u8, unit: u8) -> u8 {
    match byte {
        0 => unit,
        _ => 1,
    }
}

/// How many bytes the terminator of a string in this encoding is, given
/// whether a zero ends it of itself.
pub(crate) fn ender_width(byte: u8, encoding: Option<&str>, zero_ended: bool) -> u8 {
    width(byte, unit(encoding, zero_ended))
}

/// What is taken off the end of a string that has all the bytes there are:
/// the zero that ends it and what follows, when a zero does.
pub(super) fn cut_by_zero(encoding: Option<&str>, zero_ended: bool) -> Cut {
    let all = Extent::Sized {
        size: Size::ToEnd,
        terminator: None,
        pad_right: None,
    };
    cut(&all, zero_ended, unit(encoding, zero_ended))
}

/// What reads a value up to its terminator.
pub(super) struct UpTo {
    /// What passes over the bytes of the value.
    pub(super) value: Op,
    /// What follows the value: the terminator when it is not part of it. Or
    /// what passes over the value but for the terminator, from its start,
    /// when what follows reads the terminator again.
    rest: Option<Op>,
    again: bool,
}

impl UpTo {
    /// What passes over the value, and over its terminator when that is not
    /// left for what follows.
    pub(super) fn passes(&self) -> Op {
        let value = (!self.again).then_some(&self.value);
        Op::Seq(value.into_iter().chain(&self.rest).cloned().collect())
    }

    /// What reads a field whose bytes are the value, and what follows it.
    pub(super) fn around(self, mut read: Vec<Op>) -> Vec<Op> {
        if self.again {
            read = vec![also(Op::Seq(read))];
        }
        read.extend(self.rest);
        read
    }
}

/// What reads a value up to a terminator that is so many bytes.
pub(super) fn up_to(ender: Terminator, width: u8) -> UpTo {
    let wide = width > 1;
    let (mut run, one) = before_one(ender.byte, width);
    // A stream that ends inside a code unit ends the value there: what is
    // left of it is part of the value.
    if wide && !ender.eos_error {
        run = seq([run, choice([ahead(one.clone()), skip(Num::Left)])]);
    }
    let mut found = match ender.consume || ender.include {
        true => one,
        false => ahead(one),
    };
    if !ender.eos_error {
        found = choice([found, end()]);
    }
    let again = ender.include && !ender.consume;
    let (value, rest) = match ender.include {
        false => (run, Some(found)),
        true => {
            let rest = again.then_some(run.clone());
            (Op::Seq(vec![run, found]), rest)
        }
    };
    UpTo { value, rest, again }
}

/// What passes over the bytes before a terminator, and the terminator.
fn before_one(ender: u8, width: u8) -> (Op, Op) {
    let set = ByteSet::of(&[ender]);
    match width > 1 {
        false => (bytes(set.inverted()), byte(set)),
        // One code unit at a time, from the start of the value.
        true => {
            let one = lit(&vec![ender; usize::from(width)]);
            let other = seq([not(one.clone()), skip(i64::from(width))]);
            (many(other), one)
        }
    }
}

/// Matches a view that holds the bytes of a field, whatever they are, and
/// keeps in a slot where their value ends: at the first terminator, or
/// where the padding starts when there is no terminator.
pub(super) fn measured(cut: &Cut, end: usize) -> Op {
    let here = || set(end, Num::Pos);
    let mut ways = Vec::new();
    if let Some(ender) = cut.terminator {
        let (run, one) = before_one(ender.byte, ender.width);
        ways.push(match ender.included {
            true => seq([run, one, here()]),
            false => seq([run, here(), one]),
        });
    }
    ways.push(match cut.pad {
        // What ends with a byte that is not padding.
        Some(pad) => {
            let pad = ByteSet::of(&[pad]);
            let kept = seq([bytes(pad), byte(pad.inverted())]);
            seq([many(kept), here()])
        }
        None => seq([skip(Num::Left), here()]),
    });
    seq([choice(ways), skip(Num::Left)])
}

/// What is taken off the end of bytes that have this extent, or of a string
/// that a zero ends when nothing else is said to. `unit` is how many bytes
/// the zero that ends a string is, 1 for bytes.
///
/// Padding with the byte that ends the value is not taken off, as in
/// Kaitai: where there is a terminator, all there is after it is cut, and
/// where there is none, what looks like padding may be the end of the last
/// code unit.
pub(crate) fn cut(extent: &Extent, zero_ended: bool, unit: u8) -> Cut {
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
    let pad = pad.filter(|pad| terminator.is_none_or(|ender| ender.byte != *pad));
    Cut { pad, terminator }
}
