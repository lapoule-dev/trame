//! The work of a lowering, counted in steps, and its bound.
//!
//! A description can say in a few lines what takes a power of their number
//! to write: a value that names another several times, which names the
//! next, is written out at each place. Nothing in a description says how
//! much its plan costs to write, so the work is counted as it is done, and
//! what passes the bound is refused by name: a lowering ends, whatever it
//! is given.
//!
//! One step is counted for each rule that is written, for each field of
//! it and each instance read at a position, for each expression that is
//! written as a number, and for each number that this number is made of
//! and that no expression inside it was written as. So what is written
//! once counts once, and a value that is written out at each place that
//! names it counts at each. The unit is what a description makes grow: a
//! lowering does little else than write numbers, and what it does besides
//! for one of them does not grow with what is written.
//!
//! One thing does: a rule that takes values from outside is handed each
//! of them wherever it is called, and each is looked for among the
//! others, where the rule asks for it and where it is handed. So a step
//! is counted for each value handed, and one for each value that it is
//! compared with, there and where it is asked for.
//!
//! [`lower`](super::lower) writes the plan several times: once for each
//! try of the instances it reads. A try takes [`MAX_TRY`] steps at most,
//! and all of them together [`MAX_WORK`]. A try that would pass either
//! bound is given up as one that meets a construct no plan can say: the
//! instances it added are left unread, or tried again by halves. Once
//! nothing is left of [`MAX_WORK`], the instances that were not tried are
//! left unread without a try.

use crate::plan::Num;
use crate::plan::build::num;

use super::scope::Scope;
use super::{Lowerer, Unsupported, unsupported};

/// Steps one lowering may take, all its tries together.
///
/// The steps are cheap, and the bound is what lets a lowering be waited
/// for: a lowering that takes them all on values written out again and
/// again ends in about half a second, and in a few seconds where the
/// compiler was not asked for speed, which is where the tests of the bound
/// run. Of the descriptions of Kaitai's gallery, the one that takes the
/// most, `executable/elf` with its 29 tries, takes less than a tenth of
/// it.
pub const MAX_WORK: usize = 1 << 22;

/// Steps one try may take: one writing of the plan until its values
/// settle. Eight tries that each take it all are what a lowering may take.
///
/// The try of the gallery that takes the most, of `ml/gguf`, takes less
/// than a tenth of it; no description of Kaitai's test suite takes two
/// thousand steps in a try.
pub const MAX_TRY: usize = MAX_WORK / 8;

/// How the bound that a try met is named: its own, or what was left of
/// that of the lowering when it was less.
pub(super) fn out_of_work(at: &str, granted: usize) -> Unsupported {
    let construct = match granted < MAX_TRY {
        true => format!("work/more than {MAX_WORK} steps in all"),
        false => format!("work/more than {MAX_TRY} steps in one try"),
    };
    unsupported(at, construct)
}

impl Lowerer<'_> {
    /// Counts this many steps more. Says whether the try may take them:
    /// where it may not it is over, and where it stood is kept for the
    /// refusal.
    pub(super) fn spend(&mut self, at: &str, steps: usize) -> bool {
        if steps <= self.left {
            self.left -= steps;
            return true;
        }
        self.left = 0;
        if self.stopped.is_none() {
            self.stopped = Some(at.to_string());
        }
        false
    }

    /// Whether the try has met its bound: nothing more is worth writing.
    pub(super) fn is_stopped(&self) -> bool {
        self.stopped.is_some()
    }

    /// Counts a number that an expression was just written as, and gives
    /// it back: nothing in its place once the try is over.
    ///
    /// It counts for the numbers it is made of, itself included, less
    /// those that the expressions inside it were written as, which were
    /// counted then: `around` is that count for the expression around
    /// this one, so far. A number is so counted once where it is written
    /// once, and again where it is written again. It is not looked at
    /// further than the try may still go.
    pub(super) fn weighed(&mut self, scope: &Scope, value: Num, around: usize) -> Num {
        let inside = std::mem::replace(&mut self.written, around);
        let most = inside.saturating_add(self.left);
        let (mut size, mut left) = (0, vec![&value]);
        while let Some(part) = left.pop() {
            size += 1;
            if size > most {
                break;
            }
            if let Num::Bin(_, a, b) = part {
                left.extend([&**a, &**b]);
            }
        }
        self.written = self.written.saturating_add(size);
        match self.spend(&scope.at, size.saturating_sub(inside)) {
            true => value,
            false => num(0),
        }
    }
}
