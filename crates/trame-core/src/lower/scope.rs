//! What a rule keeps while its body is written: the slots it gave out and
//! what each one holds, what must run before the next operation, and from
//! where names are looked up.

use std::collections::{BTreeSet, HashMap};

use crate::expr::Expr;
use crate::plan::build::{case, check, choice, set, slot, switch_or};
use crate::plan::{Num, NumOp, Op};
use crate::prim::Order;

use super::arrays::Again;
use super::bits::Bits;
use super::instances::Away;
use super::later::When;
use super::numbers::{reads_here, reads_left};
use super::reached::Asker;
use super::values::Known;
use super::wandering::{Around, Where};
use super::{Asked, Key};

/// What `_` stands for.
pub(super) enum It {
    Nothing,
    Value(Num),
    /// Something that is not a number, by its kind.
    Other(&'static str),
}

/// The part of a [`Scope`] that says from where names are looked up.
pub(super) struct Frame {
    pub(super) ty: usize,
    pub(super) order: Option<Order>,
    pub(super) read: usize,
    pub(super) reading: Option<usize>,
    pub(super) stream: Option<Num>,
    pub(super) own: bool,
    pub(super) added: bool,
    pub(super) it: It,
    pub(super) bits: Option<Bits>,
    pub(super) at: String,
}

/// A value that was worked out to be handed to a structure, or given back.
pub(super) struct Handed {
    pub(super) value: Expr,
    /// The constants that it may be: which one it is is known among those.
    pub(super) among: BTreeSet<i64>,
    pub(super) number: Num,
    /// Whether what it needs is there.
    pub(super) sure: Num,
    /// Whether it is worked out whatever the rule is read for.
    pub(super) always: bool,
    /// When what it needs has to be known.
    pub(super) when: When,
    /// Where it was worked out, for one that depends on where the stream is.
    pub(super) around: Option<Around>,
    /// Whether it is for a value that is worked out when it is asked for.
    pub(super) for_after: bool,
}

/// Where a rule is in the writing of its body.
pub(super) struct Scope {
    pub(super) key: Key,
    pub(super) ty: usize,
    pub(super) order: Option<Order>,
    /// Slots given out so far.
    pub(super) slots: usize,
    /// The slot of each field whose number is kept.
    pub(super) held: HashMap<String, usize>,
    /// The slot of each value that the structure of a field gave back: the
    /// place of the field, the value, the slot.
    pub(super) members: Vec<(usize, Asked, usize)>,
    /// The slot that says which type a field was read as, by its place.
    pub(super) kinds: HashMap<usize, usize>,
    /// The slot that says which constant each field is, by its place.
    pub(super) which: HashMap<usize, usize>,
    /// The constants that the value being written may be: none unless it
    /// is [`WHICH`](super::paths::WHICH) of something.
    pub(super) among: BTreeSet<i64>,
    /// How many fields of the sequence are read.
    pub(super) read: usize,
    /// The instance being written, by its place after the sequence.
    pub(super) reading: Option<usize>,
    /// The instances that are written, by their places in the type: those
    /// read at a position, and the computed ones that are kept.
    pub(super) done: BTreeSet<usize>,
    /// What reads the instances that the field being written needs, before
    /// it.
    pub(super) early: Vec<Op>,
    /// While an instance is written: what reads those it needs, in place
    /// of `early`. It comes before the instance and stands by itself.
    pub(super) needed: Option<Vec<Op>>,
    /// Whether the instance being written is left out of a file where it
    /// cannot be read: nothing asks for it where the sequence is read.
    pub(super) leaving: bool,
    /// Whether Kaitai may not reach what is being written: what it names
    /// may then not be there ([`reached`](super::reached)).
    pub(super) perhaps: bool,
    /// Whether the instance being written was asked for where that may not
    /// be reached: it is read whether something asks for it there or not.
    pub(super) tried: bool,
    /// The instances that were asked for so, and are not the same wherever
    /// they are first asked for, each with the field that did.
    pub(super) unsettled: HashMap<usize, Asker>,
    /// The instances written that way, by their places among the
    /// instances of the type.
    pub(super) left: BTreeSet<usize>,
    /// The slot that says whether each of them was read, once something
    /// asks: the same wherever the instance is written in the rule.
    pub(super) flags: HashMap<usize, usize>,
    /// Where the instance about to be written is read.
    pub(super) away: Option<Away>,
    /// The slot that says where the last of the instances with no position
    /// ended, once several are read one after the other.
    pub(super) resumes: Option<usize>,
    /// Whether what is being written runs where the type is, before the
    /// field being written: what is put before the field finds the same
    /// position.
    pub(super) ahead: bool,
    /// The start of the stream being read, when it is not that of the type.
    pub(super) stream: Option<Num>,
    /// Whether the field being written is read too: its checks come after
    /// it, and may name it.
    pub(super) own: bool,
    /// Where the field being written stands in a byte, when it is a bit
    /// field, a choice of types that has some, or what may follow a byte
    /// that bit fields left unfinished.
    pub(super) bits: Option<Bits>,
    /// The slots that the bit fields of the rule share, once asked for: one
    /// for each [`Shared`](super::bits::Shared).
    pub(super) shared: [Option<usize>; 4],
    /// How many bits of a byte are taken where the expression being written
    /// is worked out.
    pub(super) taken: Num,
    /// Whether the plan is past the byte they are taken from, and not at
    /// its start.
    pub(super) past: bool,
    /// Whether the field being written asked, where a byte is begun, for an
    /// instance that has its stream forget it, and whether it asked if the
    /// stream ends there.
    pub(super) moved: bool,
    pub(super) ends: bool,
    /// Whether what a structure of the same stream is handed is being
    /// written.
    pub(super) calling: bool,
    pub(super) it: It,
    /// Inside a repetition: the slot that counts its rounds, once asked for.
    pub(super) index: Option<Option<usize>>,
    /// The place of the element being written in its round, when a round
    /// reads several.
    pub(super) step: usize,
    /// The type and the field being written, for what is refused.
    pub(super) at: String,
    /// How deep the expression being written is.
    pub(super) depth: usize,
    /// Computed instances being written out.
    pub(super) expanding: Vec<String>,

    /// What must run before the operation being written: elements read
    /// again for the numbers it uses.
    pub(super) before: Vec<Op>,
    /// Slots that the attribute being written uses only for itself: those
    /// of the numbers it names, those that [`Scope::only`] leaves alone, and
    /// those that earlier attributes no longer use.
    pub(super) busy: Vec<usize>,
    pub(super) lasting: Vec<usize>,
    pub(super) spare: Vec<usize>,
    /// Slots borrowed for the attribute being written and given back before
    /// its end. What was written before still fills them: only what is
    /// filled and read from now on may use them, so not a slot that is
    /// filled before something already written
    /// ([`Scope::borrow_for_long`]).
    pub(super) given_back: Vec<usize>,
    /// How many of those, the first ones, nothing used since the value
    /// being handed began to be written.
    pub(super) rested: usize,
    /// The slot that says where each array starts, and the number of its
    /// elements, by its place.
    pub(super) places: HashMap<usize, usize>,
    pub(super) counts: HashMap<usize, Num>,
    /// Whether the element being written is read: what follows is written
    /// after it.
    pub(super) added: bool,
    /// How many elements are read again so far for the one that nothing
    /// else is read again for, itself included.
    pub(super) within: usize,
    /// The element being read again.
    pub(super) again: Option<Again>,
    /// While its reading is written with the names of the structure that
    /// holds it: how that structure is named here, and what `self` was.
    pub(super) home: Option<(Option<Expr>, Frame)>,
    /// For a value worked out whether it is used or not: the slot that says
    /// that every element it needs is there, once it needs one.
    pub(super) doubt: Option<Option<usize>>,
    /// The computed instances that were worked out where the rule ends, by
    /// their places: whether each is there, and what it is ([`worth`]).
    ///
    /// [`worth`]: super::worth
    pub(super) worked: HashMap<usize, (Num, Num)>,
    /// Values handed so far, each with whether it is there.
    pub(super) handed: Vec<Handed>,
    /// Bytes and strings made for the attribute being written.
    pub(super) made: Vec<Known>,
    /// While a value is handed that is of no use where the rule is read for
    /// its values alone: the slot that says whether it is.
    pub(super) alone: Option<usize>,
    /// When what depends on where the stream is was asked for.
    pub(super) wanders: Where,
}

impl Scope {
    pub(super) fn take(&mut self) -> usize {
        self.slots += 1;
        self.slots - 1
    }

    /// The place in the type of the field being written.
    pub(super) fn place(&self) -> usize {
        self.reading.unwrap_or(self.read)
    }

    /// How many fields of the sequence can be named.
    pub(super) fn known(&self) -> usize {
        self.read + usize::from(self.own && self.reading.is_none())
    }

    /// The slot that keeps the number of a field.
    pub(super) fn hold(&mut self, id: Option<&String>) -> usize {
        let Some(id) = id else {
            return self.take();
        };
        if let Some(&held) = self.held.get(id) {
            return held;
        }
        let held = self.take();
        self.held.insert(id.clone(), held);
        held
    }

    /// The slot that keeps a value the structure of a field gives back.
    pub(super) fn member(&mut self, field: usize, value: &Asked) -> usize {
        let known = |(at, of, _): &&(usize, Asked, usize)| *at == field && of == value;
        if let Some((.., kept)) = self.members.iter().find(known) {
            return *kept;
        }
        let kept = self.take();
        self.members.push((field, value.clone(), kept));
        kept
    }

    /// The slot that says where an instance with no position ended.
    pub(super) fn resumes(&mut self) -> usize {
        let known = self.resumes.unwrap_or_else(|| self.take());
        self.resumes = Some(known);
        known
    }

    /// The slot that says which type a field was read as.
    pub(super) fn kind(&mut self, field: usize) -> usize {
        if let Some(&kept) = self.kinds.get(&field) {
            return kept;
        }
        let kept = self.take();
        self.kinds.insert(field, kept);
        kept
    }

    /// A slot for the attribute being written alone.
    pub(super) fn borrow(&mut self) -> usize {
        let free = self.given_back.pop();
        self.rested = self.rested.min(self.given_back.len());
        let slot = free.or_else(|| self.spare.pop());
        let slot = slot.unwrap_or_else(|| self.take());
        self.busy.push(slot);
        slot
    }

    /// Lets what follows use the slots borrowed since there were this many,
    /// but for these: nothing written from now on reads the others.
    pub(super) fn give_back(&mut self, since: usize, but: &[&Num]) {
        self.made.clear();
        for slot in self.busy.split_off(since) {
            match but.contains(&&Num::Slot(slot)) {
                true => self.busy.push(slot),
                false => self.given_back.push(slot),
            }
        }
    }

    /// The same for all the slots borrowed since there were `busy` of them:
    /// of the values that are made, the `made` first ones are still known.
    pub(super) fn give_back_all(&mut self, (busy, made): (usize, usize)) {
        let mut known = std::mem::take(&mut self.made);
        known.truncate(made);
        self.give_back(busy, &[]);
        self.made = known;
    }

    /// The same for slots that [`Scope::only`] left alone, among these
    /// numbers.
    pub(super) fn give_back_these(&mut self, slots: impl Iterator<Item = Num>) {
        for kept in slots {
            let is = |slot: &usize| kept == Num::Slot(*slot);
            if let Some(at) = self.lasting.iter().position(is) {
                self.given_back.push(self.lasting.swap_remove(at));
            }
        }
    }

    /// The slot that says that the value being worked out is there. It is
    /// filled before anything that is written for the value: so it is none
    /// that something written for it has used already.
    fn borrow_for_doubt(&mut self) -> usize {
        let Some(at) = self.rested.checked_sub(1) else {
            return self.borrow_for_long();
        };
        self.rested = at;
        let slot = self.given_back.remove(at);
        self.lasting.push(slot);
        slot
    }

    /// The same for a slot that [`Scope::only`] must leave alone: one that
    /// lasts from one round to the next, or that says whether an element is
    /// there.
    pub(super) fn borrow_for_long(&mut self) -> usize {
        let slot = self.spare.pop().unwrap_or_else(|| self.take());
        self.lasting.push(slot);
        slot
    }

    /// Lets the next attribute use the slots of the one before.
    pub(super) fn release(&mut self) {
        self.spare.append(&mut self.given_back);
        self.spare.append(&mut self.lasting);
        self.spare.append(&mut self.busy);
        self.handed.clear();
        self.made.clear();
    }

    /// Puts before the field being written what it needs read first.
    pub(super) fn first(&mut self, ops: impl IntoIterator<Item = Op>) {
        match &mut self.needed {
            Some(needed) => needed.extend(ops),
            None => self.early.extend(ops),
        }
    }

    /// Writes what must run before the next operation.
    pub(super) fn flush(&mut self, ops: &mut Vec<Op>) {
        ops.append(&mut self.before);
    }

    /// Where the operations and the slots of what is written next begin,
    /// for [`Scope::only`].
    pub(super) fn mark(&self) -> (usize, usize) {
        (self.before.len(), self.busy.len())
    }

    /// What was written since the mark runs only when `holds`. Its numbers
    /// are 0 otherwise.
    pub(super) fn only(&mut self, (ops, slots): (usize, usize), holds: &Num) {
        let (ops, slots) = (self.before.split_off(ops), self.busy.split_off(slots));
        self.only_these(ops, &slots, holds);
        self.busy.extend(slots);
    }

    /// The same for these operations, which fill these slots.
    pub(super) fn only_these(&mut self, ops: Vec<Op>, slots: &[usize], holds: &Num) {
        if !ops.is_empty() {
            let zeros = slots.iter().map(|kept| set(*kept, 0));
            let zeros = Op::Seq(zeros.collect());
            let either = switch_or(holds.clone(), [case(0, zeros)], Op::Seq(ops));
            self.before.push(either);
        }
    }

    /// Whether a value is there, as a number, when that is all that the
    /// operations written for the value say: `sure` is the slot that they
    /// say it in, which is then of no use. Nothing for a number that depends
    /// on where it is worked out.
    ///
    /// The operations fill no other slot: what the number names was filled
    /// before the value was asked for, and stays as it was for whatever is
    /// written with the value.
    pub(super) fn said_at_once(&mut self, sure: usize, ops: &[Op]) -> Option<Num> {
        let mut said: Vec<Num> = Vec::new();
        for op in ops {
            let there = asked_by(op, sure)?;
            if !said.contains(&there) {
                said.push(there);
            }
        }
        if said.len() > SAID || said.iter().any(reads_here) {
            return None;
        }
        self.give_back_these([slot(sure)].into_iter());
        said.into_iter().reduce(|all, one| all & one)
    }

    /// How many slots are borrowed: those for a while, and those for long.
    pub(super) fn borrowed(&self) -> (usize, usize) {
        (self.busy.len(), self.lasting.len())
    }

    /// What was written from `written` on, which fills the slots borrowed
    /// since there were `slots`, is of use only where the rule is not read
    /// for its values alone, which `alone` says. Where it is, nothing is
    /// read nor made for it: its numbers are 0, and are not there.
    pub(super) fn unless(
        &self,
        alone: usize,
        (busy, lasting): (usize, usize),
        ops: &mut Vec<Op>,
        written: usize,
    ) {
        if !ops[written..].iter().any(reads) {
            return;
        }
        let work = ops.split_off(written);
        let slots = self.busy[busy..].iter().chain(&self.lasting[lasting..]);
        let zeros = slots.map(|kept| set(*kept, 0)).collect();
        ops.push(switch_or(
            slot(alone),
            [case(0, Op::Seq(work))],
            Op::Seq(zeros),
        ));
    }

    /// Runs `then` when `there`, and is no match otherwise. For a value that
    /// may not be used, it only says that something is not there.
    pub(super) fn demand(&mut self, there: Num, then: Vec<Op>) {
        if let Some(sure) = self.doubt {
            let sure = sure.unwrap_or_else(|| self.borrow_for_doubt());
            self.doubt = Some(Some(sure));
            let missing = set(sure, 0);
            let either = switch_or(there, [case(0, missing)], Op::Seq(then));
            self.before.push(either);
        } else {
            self.before.push(check(there));
            self.before.extend(then);
        }
    }

    /// Runs what may fail. For a value that may not be used, it then only
    /// says that something is not there, and does `otherwise`.
    pub(super) fn attempt(&mut self, op: Op, otherwise: impl IntoIterator<Item = Op>) {
        let Some(sure) = self.doubt else {
            self.before.push(op);
            return;
        };
        let sure = sure.unwrap_or_else(|| self.borrow_for_doubt());
        self.doubt = Some(Some(sure));
        let missing = [set(sure, 0)].into_iter().chain(otherwise);
        self.before.push(choice([op, Op::Seq(missing.collect())]));
    }

    /// Exchanges from where names are looked up.
    pub(super) fn swap(&mut self, frame: &mut Frame) {
        std::mem::swap(&mut self.ty, &mut frame.ty);
        std::mem::swap(&mut self.order, &mut frame.order);
        std::mem::swap(&mut self.read, &mut frame.read);
        std::mem::swap(&mut self.reading, &mut frame.reading);
        std::mem::swap(&mut self.stream, &mut frame.stream);
        std::mem::swap(&mut self.own, &mut frame.own);
        std::mem::swap(&mut self.added, &mut frame.added);
        std::mem::swap(&mut self.it, &mut frame.it);
        std::mem::swap(&mut self.bits, &mut frame.bits);
        std::mem::swap(&mut self.at, &mut frame.at);
    }

    /// A number for an operation that runs in a narrower view: computed
    /// before it when it reads what is left of this one.
    pub(super) fn hoisted(&mut self, value: Num, narrowed: bool, before: &mut Vec<Op>) -> Num {
        if !(narrowed && reads_left(&value)) {
            return value;
        }
        let kept = self.take();
        before.push(set(kept, value));
        slot(kept)
    }
}

/// How many conditions say at once whether a value is there. More are
/// worked out one after the other.
const SAID: usize = 4;

/// The condition under which an operation leaves a slot as it is, when the
/// operation does nothing else: what [`Scope::demand`] writes for a value
/// that may not be used, where there is nothing to read.
fn asked_by(op: &Op, sure: usize) -> Option<Num> {
    let Op::Switch { on, cases, default } = op else {
        return None;
    };
    let [one] = &cases[..] else { return None };
    let missing = (one.lo, one.hi) == (0, 0) && one.body == set(sure, 0);
    let nothing = matches!(default.as_deref(), Some(Op::Seq(rest)) if rest.is_empty());
    (missing && nothing).then(|| match on {
        Num::Bin(NumOp::Eq | NumOp::Ne | NumOp::Lt | NumOp::Le, ..) => on.clone(),
        on => on.clone().is_not(0),
    })
}

/// Whether an operation reads a structure, or makes bytes or a string.
fn reads(op: &Op) -> bool {
    op.holds(&|op| matches!(op, Op::Call { .. } | Op::Make { .. }))
}
