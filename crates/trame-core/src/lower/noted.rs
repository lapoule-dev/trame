//! Elements written down as they are read.
//!
//! An element that an expression asks for is read again from its bytes
//! (`arrays`), for that is what a plan has of it. Some cannot be: one that
//! asks for another element of its array as it is read, which would read
//! that one again, and so on; one that starts inside a byte, at a place that
//! those before it decide; one that is handed what the rule that asks for it
//! has no name for; one that hands a structure to a function, or of which one
//! is handed (`lists_handed`); one of an array that a type is handed, at a
//! place that only that type works out (`handed_arrays`). The array is then written down: once an
//! element is read, a record of what elements are asked for is made
//! ([`Op::Make`]), and an element that is asked for is found in the records.
//! Nothing of the array is read again.
//!
//! An array is written down where reading its elements again was refused,
//! and nowhere else: a lowering that ends with such refusals is done again
//! with those arrays written down
//! ([`Lowerer::written_otherwise`]). Every other plan is what it was.
//!
//! A record says what its element is asked for, whichever expression asks:
//! the number it is, where its bytes start and how many they are, which type
//! was read, and the values that its structure gives back. Those are what
//! they are where the element ends. Kaitai works a value out when it is
//! first asked for, so one that would be another by then is refused: one
//! that needs what the array is so far, or an element that may come later,
//! or where a stream stands. A field that is read after the array is not
//! known yet, and is refused as such.
//!
//! A record also says which element it is, where the record before it is,
//! and where one further back is, the jump. Going back from the last record
//! to any other so takes a number of steps that grows as the logarithm of
//! how many lie between, where a plain list would take as many as there are:
//! an array whose elements each ask for the first one is not read in a time
//! that grows as the square of its length. Adding a record reads two others,
//! however long the array is. How far a jump goes is that of a record whose
//! jump is as long as the jump of the record it leads to: it joins the two.
//!
//! What it costs:
//!
//! - One slot of the rule that reads the array says where the last record
//!   is, 0 as long as there is none: no record has the first address of a
//!   run. One more is needed for each value of a structure that is written
//!   down. What names an element of an array around it is handed the first
//!   of these numbers, as it is where it is read, or in the end for what is
//!   asked for later (`later`).
//! - A record is [`HEAD`] bytes and [`WORD`] for each value, which count in
//!   the bytes that a run may hold: past them the run gives up, with its
//!   error. For values that take less than that, elements of three bytes and
//!   more never reach it, however long the file.
//! - Looking for an element takes one step for each [`HOPS`] records on the
//!   way, and [`ROUNDS`] of them at most.

use std::collections::{BTreeMap, BTreeSet};

use crate::expr::{BinOp, Expr};
use crate::model::{Repeat, What};
use crate::plan::MAX_PIECES;
use crate::plan::build::{
    at, case, check, keep, make, not, num, set, skip, slot, switch_or, times, word,
};
use crate::plan::{Num, Op};
use crate::prim::Prim;

use super::arrays::{Array, Pick, Stage};
use super::cases::once;
use super::casts::seen;
use super::paths::{anchor, named_in, there};
use super::refusals::{NOT_YET, STANDS};
use super::rules::MAX_KEPT;
use super::scope::Scope;
use super::strings::Measure;
use super::unsigned::{high_beside, is_high};
use super::{Asked, Lowerer, Unsupported, unsupported};

/// The member of an array that is written down that says where the record of
/// its last element is. No description can write it.
pub(super) const NOTED: &str = "where it is written down";

/// Bytes of one number of a record.
const WORD: i64 = 8;

/// The numbers a record starts with: which element it is of, and which one
/// the jump leads to, then where the jump and the record before are.
const OWN: usize = 4;

/// How many bytes those are.
const HEAD: i64 = OWN as i64 * WORD;

/// What the bytes of a record are made of: those numbers, then the values.
/// Each that a structure gives back has a slot of the rule that reads the
/// array, and there are four others at most: which type was read, or the
/// number of an element that is none, and where its bytes are.
const _: () = assert!(OWN + MAX_KEPT + 4 <= MAX_PIECES);

/// How many records are gone through for one step of the run.
const HOPS: usize = 4;

/// How many times that many, at most. From the last of 2^63 records to any
/// other there are fewer than three on the way for each doubling.
const ROUNDS: i64 = 48;

/// What is written down of an element.
#[derive(Clone, PartialEq)]
enum Note {
    /// The number that it is.
    Number,
    /// Where its bytes start, one more than the address, and how many they
    /// are.
    Measured(Measure),
    /// Which type was read, for a choice of types.
    Kind,
    /// What its structure gives back.
    Given(Asked),
}

/// What is known of the arrays whose elements are written down.
#[derive(Default)]
pub(super) struct Noted {
    /// Those arrays, as a type and the place of the field in it: known
    /// before anything is written.
    arrays: BTreeSet<(usize, usize)>,
    /// What is written down of the elements of each: learnt from one pass
    /// to the next.
    notes: BTreeMap<(usize, usize), Vec<Note>>,
    /// What one pass refused that writing down the elements of an array
    /// would give.
    instead: BTreeMap<Unsupported, BTreeSet<(usize, usize)>>,
    /// The arrays of the elements that one pass gave up reading again, for
    /// there were too many of them.
    beside: BTreeSet<(usize, usize)>,
}

impl Noted {
    /// Forgets what one pass wrote.
    pub(super) fn again(&mut self) {
        self.instead.clear();
        self.beside.clear();
    }
}

/// The name under which a rule keeps where the last record of the array at
/// a place is. No field has such a name.
fn kept_as(place: usize) -> String {
    format!("{place} written down")
}

/// Reads numbers of the record that a slot holds the address of: each at its
/// place in the record, in this order, into a slot.
fn read(record: usize, numbers: &[(usize, usize)]) -> Op {
    let start = slot(record);
    let mut ops = Vec::new();
    let mut stands = 0;
    for &(nth, into) in numbers {
        if nth > stands {
            ops.push(skip((nth - stands) as i64 * WORD));
        }
        ops.push(keep(Prim::S64Le, into));
        stands = nth + 1;
    }
    at(start.clone(), start + stands as i64 * WORD, Op::Seq(ops))
}

impl Lowerer<'_> {
    /// Refuses an element that is read again: `field` is the place of its
    /// array in the type `owner`. The refusal is lifted where the elements
    /// of that array can be written down.
    pub(super) fn refuse_again(&mut self, at: &str, construct: &str, array: (usize, usize)) {
        let refused = unsupported(at, construct);
        if self.can_be_noted(array) {
            let arrays = self.noted.instead.entry(refused.clone());
            arrays.or_default().insert(array);
        }
        self.refused.insert(refused);
    }

    /// Whether an array is not written down and could be.
    fn can_be_noted(&self, array: (usize, usize)) -> bool {
        // A round of as many as read that fails has written its element
        // down as one that counts does.
        let ends = match &self.attr_at(array.0, array.1).repeat {
            Some(Repeat::Times(_) | Repeat::ToEnd | Repeat::Until(_)) => true,
            Some(Repeat::Many { .. }) | None => false,
        };
        ends && !self.noted.arrays.contains(&array)
    }

    /// Has an array written down where another is: too many elements are
    /// read again for one of it. That alone is refused.
    pub(super) fn noted_if_any(&mut self, array: &Array) {
        let array = (array.owner, array.field);
        if self.can_be_noted(array) {
            self.noted.beside.insert(array);
        }
    }

    /// The same where a number of the element was to be written, for the
    /// element that is being read again.
    pub(super) fn bad_again(&mut self, scope: &Scope, construct: impl Into<String>) -> Num {
        let construct = construct.into();
        match &scope.again {
            Some(again) => {
                let array = (again.owner, again.field);
                self.refuse_again(&scope.at, &construct, array);
            }
            None => self.refuse(scope, construct),
        }
        num(0)
    }

    /// The arrays to write down for less to be refused, those written down
    /// already included: nothing when that lifts nothing. What else is
    /// refused may come of reading elements again, as too many values kept
    /// does.
    pub(super) fn written_otherwise(&self) -> Option<BTreeSet<(usize, usize)>> {
        let lifted = self.refused.iter();
        let lifted = lifted.filter_map(|refused| self.noted.instead.get(refused));
        let mut arrays = self.noted.arrays.clone();
        arrays.extend(lifted.flatten());
        if !arrays.is_empty() {
            arrays.extend(&self.noted.beside);
        }
        (arrays.len() > self.noted.arrays.len()).then_some(arrays)
    }

    /// Has these arrays written down.
    pub(super) fn write_down(&mut self, arrays: BTreeSet<(usize, usize)>) {
        self.noted.arrays = arrays;
    }

    /// Whether the elements of an array are written down.
    pub(super) fn is_noted(&self, array: &Array) -> bool {
        let mut all = array.all().into_iter();
        all.all(|one| self.noted.arrays.contains(&one))
    }

    /// The place in a record of what is written down of each element. Asking
    /// is what has it written down, the next time everything is written.
    fn note(&mut self, array: &Array, note: Note) -> usize {
        let all = array.all();
        let notes = &mut self.noted.notes;
        for one in &all {
            notes.entry(*one).or_default();
        }
        let has = |one: &(usize, usize), place: usize| notes[one].get(place) == Some(&note);
        let count = all.iter().map(|one| notes[one].len()).max().unwrap_or(0);
        if let Some(place) = (0..count).find(|place| all.iter().all(|one| has(one, *place))) {
            return place;
        }
        // Several arrays write it at the same place: after what any has.
        for one in all {
            let notes = notes.entry(one).or_default();
            notes.resize(count + 1, note.clone());
        }
        self.changed = true;
        count
    }

    /// Where the last record is of an array of this type that is written
    /// down, 0 when it has none.
    pub(super) fn noted_here(&mut self, scope: &mut Scope, array: &Array) -> Num {
        let Some(stage) = self.arrive(scope, array) else {
            return match self.later(scope) {
                Some(later) => later,
                None => self.bad(scope, NOT_YET),
            };
        };
        // Asked for later, it is the array read to its end.
        if let Stage::Before | Stage::After = stage
            && self.in_the_end(scope)
        {
            return self.later(scope).unwrap_or(num(0));
        }
        // One of an instance that may have been left out is there if the
        // instance is.
        let after = self.nodes[scope.ty].ty.seq.len();
        let instance = array.field.checked_sub(after);
        if let Some(read) = instance.and_then(|index| self.may_be_left(scope, index)) {
            scope.demand(read, Vec::new());
        }
        // The slot is known before the array fills it: an element may ask.
        if stage != Stage::Past {
            self.is_so_far(scope);
        }
        let kept_as = kept_as(array.field);
        let last = scope.hold(Some(&kept_as));
        self.changed |= self.kept.insert((scope.ty, kept_as));
        slot(last)
    }

    /// Whether an element is before the one that is the structure being
    /// written, whatever the file says: its place is less than that of the
    /// structure, which is handed `_index` for a parameter.
    fn is_earlier(&self, scope: &Scope, array: &Array, pick: &Pick) -> bool {
        let Pick::At(Expr::Binary(BinOp::Sub, place, less)) = pick else {
            return false;
        };
        let (Expr::Name(place), Expr::Int(1..)) = (&**place, &**less) else {
            return false;
        };
        let params = &self.nodes[scope.ty].ty.params;
        let nth = params.iter().position(|param| param.id == *place);
        let of_parent = matches!(&array.of, Some(Expr::Name(of)) if of == "_parent");
        let index = |what: &What| match (what, nth) {
            (What::User { args, .. }, Some(nth)) => {
                matches!(args.get(nth), Some(Expr::Name(name)) if name == "_index")
            }
            _ => false,
        };
        let what = &self.attr_at(array.owner, array.field).what;
        of_parent
            && self.reads(array.owner, array.field, scope.ty)
            && match what {
                What::Switch(choice) => choice.cases.iter().all(|(_, what)| index(what)),
                what => index(what),
            }
    }

    /// Refuses an array of which something is written down that depends on
    /// where a stream stands: it would be where it stood once the element
    /// was read, and not when it is asked for.
    pub(super) fn refuse_moving_notes(&mut self) {
        let given = |note: &Note| match note {
            Note::Given(asked) => Some(asked.clone()),
            _ => None,
        };
        let mut moving = Vec::new();
        for (array, notes) in &self.noted.notes {
            let given: Vec<Asked> = notes.iter().filter_map(given).collect();
            if self.any_moves(given.iter()) {
                moving.push(*array);
            }
        }
        for (owner, field) in moving {
            let at = format!("{}/{}", self.nodes[owner].path, self.name_at(owner, field));
            self.refused.insert(unsupported(&at, STANDS));
        }
    }

    /// The slot that says where the last record of the array being read is,
    /// when something asks for it.
    fn noted_by(&self, scope: &mut Scope) -> Option<usize> {
        let kept_as = kept_as(scope.place());
        let asked = self.kept.contains(&(scope.ty, kept_as.clone()));
        asked.then(|| scope.hold(Some(&kept_as)))
    }

    /// What writes down the element that was just read, `value` being the
    /// slot of the number that it is.
    pub(super) fn noted_as_read(
        &mut self,
        scope: &mut Scope,
        value: Option<usize>,
        ops: &mut Vec<Op>,
    ) {
        let Some(last) = self.noted_by(scope) else {
            return;
        };
        let outer = std::mem::take(&mut scope.before);
        let since = scope.busy.len();
        let place = scope.place();
        let attr = self.attr_at(scope.ty, place);
        let notes = (self.noted.notes).get(&(scope.ty, place)).cloned();
        let mut values = Vec::new();
        for note in notes.unwrap_or_default() {
            values.push(match note {
                Note::Number => value.map_or(num(0), slot),
                Note::Measured(measure) => match &attr.what {
                    What::Magic(fixed) => match measure {
                        Measure::Start => Num::Pos - fixed.len() as i64 + 1,
                        _ => num(fixed.len() as i64),
                    },
                    _ => self.asked_here(scope, place, measure),
                },
                Note::Kind => slot(scope.kind(place)),
                Note::Given(asked) => self.keeps_of(scope, place, asked),
            });
        }
        ops.append(&mut scope.before);
        let added = record(scope, last, values);
        ops.append(&mut scope.before);
        ops.push(added);
        scope.give_back(since, &[]);
        scope.before = outer;
    }

    /// Has the field of an array say which type it read. Says whether that is
    /// new.
    fn tell_apart(&mut self, array: &Array) -> bool {
        let told = self.told_apart.len();
        self.told_apart.extend(array.all());
        self.told_apart.len() > told
    }

    /// Has the field of an array keep the number that it read. Says whether
    /// that is new.
    fn keep_numbers(&mut self, array: &Array) -> bool {
        let kept = self.kept.len();
        for (owner, field) in array.all() {
            let element = self.name_at(owner, field).to_string();
            self.kept.insert((owner, element));
        }
        self.kept.len() > kept
    }

    /// An element of an array that is written down, and what is asked of it,
    /// as [`Lowerer::again_at`] reads one again.
    pub(super) fn in_notes(
        &mut self,
        scope: &mut Scope,
        array: &Array,
        pick: &Pick,
        (member, size): (Option<Expr>, Option<usize>),
    ) -> Num {
        // The constants the value may be are those of the value alone.
        let among = std::mem::take(&mut scope.among);
        let since = scope.busy.len();
        let named = self.array_as(array);
        let noted = named_in(Some(named.clone()), NOTED);
        // One that is before whoever asks is the same element whenever it
        // is asked for. Any other may not be there yet.
        let last = match self.is_earlier(scope, array, pick) {
            true => self.bounding(scope, |lowerer, scope| lowerer.num(scope, &noted)),
            false => self.num(scope, &noted),
        };
        let wanted = match pick {
            Pick::Last => None,
            pick => {
                let index = self.num(scope, &pick.index(&named));
                Some(once(scope, index))
            }
        };
        let value = scope.borrow();
        // What is asked of the element, and the slot that takes it.
        let mut asked = Vec::new();
        let (mut sure, mut kind, mut high) = (None, None, None);
        match (&member, size) {
            // The high bits of a number are said by which type was read.
            (Some(member), _) if is_high(member) => {
                self.changed |= self.tell_apart(array);
                self.changed |= self.keep_numbers(array);
                let kept = scope.borrow();
                asked.extend([(Note::Number, value), (Note::Kind, kept)]);
                high = Some(kept);
            }
            (Some(member), _) => {
                let Some(of) = self.asked_of(array.owner, array.field, member) else {
                    return self.bad(scope, "type/not found");
                };
                scope.among.clone_from(&among);
                self.hand_on(scope, of.0, &of.1);
                scope.among.clear();
                if self.may_miss(&of) {
                    let kept = scope.borrow();
                    let there = (of.0, there(of.1.clone()));
                    asked.push((Note::Given(there), kept));
                    sure = Some(kept);
                }
                asked.push((Note::Given(of), value));
                let code = seen(anchor(member));
                let code = code.and_then(|ty| self.code(array.owner, array.field, ty));
                if let Some(code) = code {
                    self.changed |= self.tell_apart(array);
                    let kept = scope.borrow();
                    asked.push((Note::Kind, kept));
                    kind = Some((kept, code));
                }
            }
            (None, Some(size)) => {
                asked.push((Note::Measured(Measure::Start), value));
                asked.push((Note::Measured(Measure::Size), size));
            }
            (None, None) => {
                // The number of an element is what its field keeps.
                self.changed |= self.keep_numbers(array);
                asked.push((Note::Number, value));
            }
        }
        let mut taken: Vec<(usize, usize)> = Vec::new();
        for (note, kept) in asked {
            taken.push((self.note(array, note), kept));
        }
        taken.sort_unstable();
        if scope.doubt.is_some() {
            let kept = taken.iter().map(|(_, kept)| set(*kept, 0));
            scope.before.extend(kept);
        }
        let record = scope.borrow();
        scope.before.push(set(record, last));
        let mut there = slot(record).is_not(0);
        if let Some(wanted) = wanted {
            let which = scope.borrow();
            scope.before.push(gone_back(record, which, &wanted));
            there = there & slot(which).is(wanted);
        }
        let taken: Vec<_> = (taken.into_iter())
            .map(|(nth, kept)| (OWN + nth, kept))
            .collect();
        scope.demand(there, vec![read(record, &taken)]);
        if let Some((kind, code)) = kind {
            self.casts += 1;
            scope.demand(slot(kind).is(code), Vec::new());
        }
        if let Some(sure) = sure {
            scope.demand(slot(sure), Vec::new());
        }
        if let Some(kind) = high {
            let high = high_beside(&slot(value), slot(kind));
            scope.before.push(set(value, high));
        }
        scope.give_back(since, &[&slot(value)]);
        scope.among = among;
        slot(value)
    }
}

/// Goes back from the record that a slot holds the place of to that of the
/// element wanted: `which` then holds which element the record is of. It is
/// another one, or there is no record, where there is no such element.
///
/// It goes back until it cannot: that is no failure to tell of.
fn gone_back(record: usize, which: usize, wanted: &Num) -> Op {
    let start = slot(record);
    // The jump, unless it leads too far back: then the record before.
    let back = Op::Seq(vec![
        keep(Prim::S64Le, which),
        check(slot(which).above(wanted.clone())),
        keep(Prim::S64Le, which),
        skip(slot(which).below(wanted.clone()) * WORD),
        keep(Prim::S64Le, record),
    ]);
    let hop = at(start.clone(), start + HEAD, back);
    not(times(ROUNDS, Op::Seq(vec![hop; HOPS])))
}

/// Makes the record of the element after the one whose record a slot holds
/// the place of, and holds the new one after.
fn record(scope: &mut Scope, last: usize, values: Vec<Num>) -> Op {
    let [which, to, jump, first, second] = [(); 5].map(|()| scope.borrow());
    // The jump leads to the record before, or joins the two that follow one
    // another from there when they are as long.
    let before = Op::Seq(vec![set(to, slot(which)), set(jump, slot(last))]);
    let joined = Op::Seq(vec![set(to, slot(second)), read(jump, &[(2, jump)])]);
    let alike = (slot(which) - slot(to)).is(slot(first) - slot(second));
    let after_some = Op::Seq(vec![
        read(jump, &[(0, first), (1, second)]),
        switch_or(alike, [case(0, before.clone())], joined),
    ]);
    let found = Op::Seq(vec![
        read(last, &[(0, which), (1, to), (2, jump)]),
        switch_or(slot(jump), [case(0, before)], after_some),
        set(which, slot(which) + 1),
    ]);
    let none = Op::Seq([which, to, jump].map(|kept| set(kept, 0)).into());
    let own = [slot(which), slot(to), slot(jump), slot(last)];
    let size = scope.borrow();
    let pieces: Vec<_> = own.into_iter().chain(values).map(word).collect();
    Op::Seq(vec![
        switch_or(slot(last), [case(0, none)], found),
        make(pieces, [], last, size),
    ])
}
