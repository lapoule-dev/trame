//! Bytes and strings: how far one goes, what is taken off its end, and the
//! encoding of a string.

use crate::expr::Expr;
use crate::model::{Attr, Extent, Terminator};
use crate::plan::build::{ahead, byte, bytes, choice, end, field, skip};
use crate::plan::{ByteSet, Op};

use super::constants::Fixed;
use super::fields::sort;
use super::paths::chain;
use super::scope::{It, Scope};
use super::{Cut, Lowerer, Reading};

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
        let reading = |cut: Cut| match text.clone() {
            Some((encoding, _)) => Reading::Text { encoding, cut },
            None => Reading::Bytes(cut),
        };
        let ender = match &attr.extent {
            // A terminator or a padding inside counted bytes changes the
            // value, not what is read.
            Some(extent @ Extent::Sized { size, .. }) => {
                let id = self.field(scope, attr, reading(cut(extent, zero_ended)));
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
        let set = ByteSet::of(&[ender.byte]);
        let mut found = match ender.consume {
            true => byte(set),
            false => ahead(byte(set)),
        };
        if !ender.eos_error {
            found = choice([found, end()]);
        }
        let run = bytes(set.inverted());
        match (ender.include, ender.consume) {
            (false, _) => vec![field(id, run), found],
            (true, true) => vec![field(id, Op::Seq(vec![run, found]))],
            (true, false) => vec![self.no(scope, "attr/terminator kept and not consumed")],
        }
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

/// What is taken off the end of bytes that have this extent, or of a string
/// that a zero ends when nothing else is said to.
pub(super) fn cut(extent: &Extent, zero_ended: bool) -> Cut {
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
    Cut {
        pad,
        terminator: ender.or(zero),
    }
}
