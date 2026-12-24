//! Which operations cannot match without moving forward.
//!
//! It is worked out from the plan, before any run. A counted repetition asks
//! for it: a count larger than what is left of the view fails at once where
//! each round takes a byte at least, and only there.
//!
//! What is said to move never matches without taking a byte, whatever the
//! input. The other way is not promised: an operation that always moves for
//! a reason that depends on numbers read, a length that is never 0 say, is
//! said to be able to stay.

use super::{Num, Op, Plan};

impl Plan {
    /// For each rule, whether it moves by one byte at least each time it
    /// matches.
    ///
    /// Call it on checked plans only, as [`Op::moves`].
    pub fn moves(&self) -> Vec<bool> {
        // Every rule is taken to move until an operation of it says that it
        // may not. A rule that matches does so through a finite number of
        // calls: the innermost ones are right by what they do themselves,
        // so the others are by what they call. A rule that never matches is
        // said to move, and no run shows otherwise.
        let mut moves = vec![true; self.rules.len()];
        loop {
            let mut changed = false;
            // A rule most often calls later ones.
            for (index, rule) in self.rules.iter().enumerate().rev() {
                if moves[index] && !rule.body.moves(&moves) {
                    moves[index] = false;
                    changed = true;
                }
            }
            if !changed {
                return moves;
            }
        }
    }
}

impl Op {
    /// Whether this operation moves by one byte at least each time it
    /// matches, given which rules do ([`Plan::moves`]).
    ///
    /// Call it on operations of checked plans only: it recurses as deep as
    /// they nest.
    pub fn moves(&self, rules: &[bool]) -> bool {
        let positive = |num: &Num| matches!(num, Num::Const(1..));
        match self {
            // None goes back, so one that moves is enough.
            Op::Seq(items) => items.iter().any(|item| item.moves(rules)),
            Op::Choice(items) => items.iter().all(|item| item.moves(rules)),
            Op::Tried { ways, past } => {
                (ways.iter().chain(&past[..])).all(|item| item.moves(rules))
            }
            // A round that does not move is not one.
            Op::Many { min, .. } => *min > 0,
            Op::Times { count, body } => positive(count) && body.moves(rules),
            Op::Lit(bytes) => !bytes.is_empty(),
            Op::Byte(_) | Op::Prim { .. } => true,
            Op::Run { min, .. } => *min > 0,
            Op::Skip(len) => positive(len),
            Op::Sub { len, body } => positive(len) || body.moves(rules),
            Op::Switch { cases, default, .. } => {
                let default = default.as_deref().is_none_or(|body| body.moves(rules));
                default && cases.iter().all(|case| case.body.moves(rules))
            }
            Op::Call { rule, .. } => rules[*rule],
            Op::Field { body, .. } | Op::Open { body, .. } => body.moves(rules),
            // One that never matches: `build::fail`.
            Op::Check(Num::Const(0)) => true,
            // It moves by what is left of the view, which may be nothing.
            Op::Decode { .. } => false,
            Op::Ahead(_)
            | Op::Not(_)
            | Op::Also(_)
            | Op::At { .. }
            | Op::Let { .. }
            | Op::Make { .. }
            | Op::Again { .. }
            | Op::Check(_)
            | Op::End => false,
        }
    }

    /// The body of each counted repetition in this operation, itself
    /// included, in the order they are written: one before those inside it.
    ///
    /// Call it on operations of checked plans only: it recurses as deep as
    /// they nest.
    pub fn counted(&self) -> Vec<&Op> {
        let mut found = Vec::new();
        self.add_counted(&mut found);
        found
    }

    fn add_counted<'a>(&'a self, found: &mut Vec<&'a Op>) {
        match self {
            Op::Times { body, .. } => {
                found.push(body);
                body.add_counted(found);
            }
            Op::Seq(items) | Op::Choice(items) => {
                items.iter().for_each(|item| item.add_counted(found));
            }
            Op::Tried { ways, past } => {
                (ways.iter().chain(&past[..])).for_each(|item| item.add_counted(found));
            }
            Op::Switch { cases, default, .. } => {
                cases.iter().for_each(|case| case.body.add_counted(found));
                default.iter().for_each(|body| body.add_counted(found));
            }
            Op::Many { body, .. }
            | Op::Sub { body, .. }
            | Op::At { body, .. }
            | Op::Decode { body, .. }
            | Op::Field { body, .. }
            | Op::Open { body, .. }
            | Op::Ahead(body)
            | Op::Not(body)
            | Op::Also(body) => body.add_counted(found),
            // Named one by one: an operation added later that holds others
            // must say so here.
            Op::Lit(_)
            | Op::Byte(_)
            | Op::Run { .. }
            | Op::Prim { .. }
            | Op::Skip(_)
            | Op::Call { .. }
            | Op::Let { .. }
            | Op::Make { .. }
            | Op::Again { .. }
            | Op::Check(_)
            | Op::End => {}
        }
    }
}
