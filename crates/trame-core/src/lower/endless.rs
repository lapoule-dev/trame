//! Instances that go on without end, or for longer than a run does.
//!
//! Kaitai reads an instance when it is asked for, so one that is as deep as
//! the file says costs nothing to a file nobody goes through. A plan tries
//! them all, and a run has bounds: how deep it goes, how many steps it takes,
//! how much it decodes. An instance that nothing the file needs asks for is
//! left out where reading it passes one, as it is where its bytes do not
//! match, and the file is read on ([`Op::Tried`]). Each bound has a reason of
//! its own ([`Missing`]).
//!
//! One that cannot pass a bound is written as it was: a run counts its depth
//! where it calls a rule, and its steps where it calls one, begins a round,
//! goes through a run of bytes or gives bytes. One that the file needs is no
//! different from a field: a bound it passes is an error.
//!
//! All of it is written once the rules are: what is said here is said of the
//! plan, and no value that an expression works out depends on it.

use std::collections::HashMap;

use crate::plan::{Bound, Op};

use super::text::each;
use super::{Lowerer, Missing, Reading};

impl Missing {
    /// The reason for passing this bound.
    fn past(bound: Bound) -> Missing {
        match bound {
            Bound::Depth => Missing::TooDeep,
            Bound::Steps => Missing::TooLong,
            Bound::Decoded => Missing::TooMuch,
            Bound::Reader => Missing::GaveUp,
        }
    }
}

impl Lowerer<'_> {
    /// Has the instances that a file may do without left out where they pass
    /// a bound of the run.
    pub(super) fn leave_past_bounds(&mut self) {
        // The marks of each instance: one for each bound.
        let mut known: HashMap<String, [u32; 4]> = HashMap::new();
        let mut rules = std::mem::take(&mut self.rules);
        for rule in rules.iter_mut().flatten() {
            each(&mut rule.body, &mut |op| {
                let Op::Choice(ways) = op else {
                    return;
                };
                // The last way is that of an instance left out, whatever
                // the reason.
                let left_out = ways.last().and_then(|way| self.left_out_by(way));
                let Some((way, mark)) = left_out.filter(|_| ways.iter().any(may_pass)) else {
                    return;
                };
                let marks = *(known.entry(self.fields[mark as usize].clone()))
                    .or_insert_with(|| Bound::ALL.map(|bound| self.mark_past(mark, bound)));
                let past = marks.map(|other| with_mark(way, mark, other));
                *op = Op::Tried {
                    ways: std::mem::take(ways),
                    past: Box::new(past),
                };
            });
        }
        self.rules = rules;
    }

    /// The way of an instance that is left out and the field that marks it,
    /// when it is one.
    fn left_out_by<'w>(&self, way: &'w Op) -> Option<(&'w Op, u32)> {
        let mark = |op: &Op| match op {
            Op::Field { field, .. } => {
                let shape = self.shapes.get(*field as usize)?;
                matches!(shape.reading, Reading::LeftOut(_)).then_some(*field)
            }
            _ => None,
        };
        let found = match way {
            Op::Seq(items) => items.iter().find_map(mark),
            op => mark(op),
        };
        found.map(|field| (way, field))
    }

    /// The mark of the same instance as another, for this bound.
    fn mark_past(&mut self, mark: u32, bound: Bound) -> u32 {
        let id = self.fields.len() as u32;
        self.fields.push(self.fields[mark as usize].clone());
        let mut shape = self.shapes[mark as usize].clone();
        shape.reading = Reading::LeftOut(Missing::past(bound));
        self.shapes.push(shape);
        id
    }
}

/// The same way with another mark.
fn with_mark(way: &Op, mark: u32, other: u32) -> Op {
    let mut way = way.clone();
    each(&mut way, &mut |op| {
        if let Op::Field { field, .. } = op
            && *field == mark
        {
            *field = other;
        }
    });
    way
}

/// Whether running an operation may pass a bound: whether it takes a step or
/// calls a rule.
fn may_pass(op: &Op) -> bool {
    match op {
        Op::Call { .. }
        | Op::Many { .. }
        | Op::Times { .. }
        | Op::Run { .. }
        | Op::Decode { .. }
        | Op::Make { .. }
        | Op::Again { .. } => true,
        Op::Seq(items) | Op::Choice(items) => items.iter().any(may_pass),
        Op::Tried { ways, past } => ways.iter().chain(&past[..]).any(may_pass),
        Op::Sub { body, .. }
        | Op::Ahead(body)
        | Op::Not(body)
        | Op::Also(body)
        | Op::Field { body, .. }
        | Op::Open { body, .. }
        | Op::At { body, .. } => may_pass(body),
        Op::Switch { cases, default, .. } => {
            cases.iter().any(|case| may_pass(&case.body))
                || default.as_deref().is_some_and(may_pass)
        }
        // Named one by one: an operation added later must say here whether
        // it takes a step.
        Op::Lit(_)
        | Op::Byte(_)
        | Op::Prim { .. }
        | Op::Skip(_)
        | Op::Let { .. }
        | Op::Check(_)
        | Op::End => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::plan::build::{
        again, ahead, also, at, byte, bytes, call, case, check, choice, decode, end, field, lit,
        make, many, not, num, open, prim, seq, set, skip, sub, switch, switch_or, times, tried,
    };
    use crate::plan::{ByteSet, Decoder, Piece};
    use crate::prim::Prim;

    #[test]
    fn what_may_pass_a_bound_is_known_wherever_it_is() {
        let any = ByteSet::of(b"a");
        let never = [
            seq([]),
            lit(b"a"),
            byte(any),
            prim(Prim::U8),
            skip(1),
            set(0, 1),
            check(1),
            end(),
        ];
        let may = [
            call(0, []),
            many(byte(any)),
            times(2, skip(1)),
            bytes(any),
            decode(Decoder::Rotate(num(1)), end()),
            make([Piece::Byte(num(1))], [], 0, 1),
            again(0, [], 0),
        ];
        let none = || [(); 4].map(|_| seq([]));
        let holding: [fn(Op) -> Op; 12] = [
            |op| seq([skip(1), op]),
            |op| choice([skip(1), op]),
            |op| tried([skip(1), op], [(); 4].map(|_| seq([]))),
            |op| tried([], [op, seq([]), seq([]), seq([])]),
            |op| sub(1, op),
            ahead,
            not,
            also,
            |op| field(0, op),
            |op| open(0, [], op),
            |op| at(0, 1, op),
            |op| switch(0, [case(1, op)]),
        ];
        for op in &never {
            assert!(!may_pass(op), "{op:?}");
            for hold in holding {
                assert!(!may_pass(&hold(op.clone())), "{op:?}");
            }
        }
        for op in &may {
            assert!(may_pass(op), "{op:?}");
            for hold in holding {
                assert!(may_pass(&hold(op.clone())), "{op:?}");
            }
            assert!(may_pass(&switch_or(0, [case(1, skip(1))], op.clone())));
        }
        assert!(!may_pass(&switch_or(0, [case(1, skip(1))], end())));
        assert!(!may_pass(&tried([], none())));
    }
}
