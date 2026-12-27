//! A text written straight on: one look at the next value, or at its next
//! byte, says what comes, and nothing is written to be taken back.
//!
//! The [`Printer`](super::Printer) follows a description piece by piece and
//! tries the alternatives of each choice, whatever the value is. Most of a
//! text asks for none of that. So a description is made into steps once
//! ([`steps`]), and what is left to do for a value is to take the step that
//! its form says.
//!
//! What was written has to be read as it was meant, so some of it rests on
//! what follows. The next byte settles most of that, by a table. What it does
//! not settle is looked at when there is more, and before the next
//! alternative of a choice is dropped.
//!
//! Where one look does not say all, or where something turns out wrong that
//! was chosen in a choice that is over, this stops and the printer writes the
//! text. So does it where nothing can be written: the printer says why.
//!
//! What is written here is what the printer writes. An alternative that is
//! left out here is one that the printer tries for nothing, and what it goes
//! against matters only where the choice has no other: then this stops too,
//! when something else than another alternative may follow from it.

use std::borrow::Cow;
use std::rc::Rc;

use super::worth::{self, Form, Forms, Is};
use super::{LONG, LOOKS, Of as Start, Put, Sort, Types, work};
use crate::model::Meaning;
use crate::plan::ByteSet;

mod ahead;
mod choices;
mod costs;
mod follow;
mod own;
mod program;
mod steps;
#[cfg(test)]
mod tests;

use ahead::{Ahead, Asks, Has};
use choices::{Least, Tried};
use costs::Cost;
use own::{Owed, Own, Rest};
use program::{Id, Often, Program, Scope, What};
use steps::{Block, Named, Past, Pick, Step, Steps, Text, Unit, Units};

/// Why it is not written.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Stop {
    /// The values are not what is asked for, or what is written does not go
    /// with what is before it: the choice that is being made goes on with
    /// another alternative.
    No,
    /// The printer is to say it.
    Unsure,
}

/// How many bytes of a text are looked at once more with each byte that may
/// follow.
const SHORT: usize = 64;

/// How much less is looked at here than the printer may: what is counted for
/// it is not all that it looks at.
const SAFE: u64 = 2;

type Done = Result<(), Stop>;

/// Something that has to hold of the bytes written next.
#[derive(Clone, Copy)]
struct Due {
    rest: Rest,
    /// The choice that it is of, and how many were made then.
    by: u32,
    made: u32,
    /// What was left to count then.
    left: u64,
}

/// The same where the first of these bytes does not say it.
struct Late {
    asks: Asks,
    scope: Rc<Scope>,
    at: usize,
    by: u32,
    made: u32,
    doubt: bool,
    /// How many ways had been taken when it was looked at and was not wrong.
    taken: u32,
    /// How many bytes there were when it was looked at, and how many there
    /// are when it is looked at again: twice as many past where it is.
    seen: usize,
    next: usize,
    /// How many choices were made when it was found to hold.
    held: Option<u32>,
    /// What was left to count when it was looked at, and how many pieces that
    /// took.
    left: u64,
    looked: u64,
}

impl Late {
    fn is_open(&self) -> bool {
        self.held.is_none()
    }

    /// It is not known yet, where there are so many bytes and so many ways
    /// were taken.
    fn waits(&mut self, now: usize, taken: u32) {
        self.next = now + (now - self.at).max(1);
        (self.seen, self.taken) = (now, taken);
    }
}

/// What waits for the next bytes and is settled, whichever they are: the
/// printer looks at it all the same.
#[derive(Clone, Copy, Default)]
struct Settled {
    /// How many pieces it looks at each time that it puts bytes.
    reads: u64,
    /// What was left to count when there was last more of it, and how many
    /// pieces had been looked at then.
    left: u64,
    looked: u64,
}

impl Settled {
    fn add(&mut self, reads: u64, left: u64) {
        self.looked = self.looked(left);
        self.reads = self.reads.saturating_add(reads);
        self.left = left;
    }

    /// How many pieces were looked at, now that this is left to count.
    fn looked(&self, left: u64) -> u64 {
        let times = self.left.saturating_sub(left);
        self.looked.saturating_add(self.reads.saturating_mul(times))
    }
}

/// How many things that are due are copied in the time of one piece.
const COPIED: u64 = 64;

/// The choice of what was written in one that is over, and that of what is
/// written for a character.
const OVER: u32 = u32::MAX;
const CHAR: u32 = OVER - 1;

/// Values that are written one after the other.
#[derive(Clone, Copy)]
struct Values<'v> {
    of: Of<'v>,
    all: usize,
    done: usize,
    /// The next one, once it was asked for.
    is: Is<'v>,
    form: Option<Form>,
}

#[derive(Clone, Copy)]
enum Of<'v> {
    One(Is<'v>),
    List(&'v [Put]),
    Map(&'v [(String, Put)]),
    /// The fields of a structure, which are taken by their names.
    Names(&'v [(String, Put)]),
}

impl<'v> Values<'v> {
    fn new(of: Of<'v>, all: usize) -> Values<'v> {
        Values {
            of,
            all,
            done: 0,
            is: Is::Null,
            form: None,
        }
    }

    fn one(is: Is<'v>) -> Values<'v> {
        Values::new(Of::One(is), 1)
    }

    fn none() -> Values<'v> {
        Values::new(Of::One(Is::Null), 0)
    }

    fn names(value: &'v Put) -> Option<Values<'v>> {
        match value {
            Put::Map(items) => Some(Values::new(Of::Names(items), worth::named(items))),
            _ => None,
        }
    }

    /// The form of the next one, which is then known.
    fn form(&mut self) -> Form {
        if let Some(form) = self.form {
            return form;
        }
        self.is = match self.of {
            _ if self.done == self.all => return Form::End,
            Of::One(is) => is,
            Of::List(all) => Is::of(&all[self.done]),
            Of::Map(all) => match self.done % 2 {
                0 => Is::Name(&all[self.done / 2].0),
                _ => Is::of(&all[self.done / 2].1),
            },
            Of::Names(_) => return Form::End,
        };
        *self.form.insert(self.is.form())
    }

    fn take(&mut self) -> Option<Is<'v>> {
        if self.form() == Form::End {
            return None;
        }
        self.done += 1;
        self.form = None;
        Some(self.is)
    }

    fn is_whole(&self) -> bool {
        self.done == self.all
    }
}

struct Writer<'p, 'a> {
    program: &'p Program<'a>,
    steps: &'p Steps,
    out: Vec<u8>,
    dues: Vec<Due>,
    /// Those that were due where something goes back to.
    saved: Vec<Due>,
    settled: Settled,
    late: Vec<Late>,
    /// How many of them there were where the innermost choice goes back to.
    kept: usize,
    /// How many bytes there are when one of them is looked at again.
    soon: usize,
    /// The choices that are being made where another alternative may do, and
    /// the lengths that are guessed.
    active: Vec<u32>,
    guesses: Vec<u32>,
    made: u32,
    /// How many ways were taken for good, whatever turns out wrong after:
    /// alternatives, lengths, digits, and one more element.
    taken: u32,
    nested: usize,
    /// How many numbers are written in another base than ten.
    based: usize,
    /// How many pieces may still be written, and be looked at ahead.
    work: u64,
    looks: u64,
    /// How many values were taken of each name of the structures that are
    /// being written, one inside the other.
    named: Vec<Vec<usize>>,
    alone: Rc<Scope>,
    digits: Vec<u8>,
    owed: Vec<Owed>,
    /// Why it cannot go on, when that is what was written before.
    wrong: Option<Stop>,
}

/// A description, or a field of one, ready to write texts.
pub(super) struct Straight<'a> {
    program: Program<'a>,
    steps: Steps,
}

impl<'a> Straight<'a> {
    /// `is_worth`: whether there is a value to write. Nothing when the
    /// description is too long.
    pub fn new(types: &Types<'a>, start: &Start<'a>, is_worth: bool) -> Option<Straight<'a>> {
        let program = Program::new(types, start, is_worth)?;
        let steps = Steps::new(&program);
        Some(Straight { program, steps })
    }

    /// The text that a value makes, when it can be written straight on.
    pub fn write(&self, types: &Types, start: &Start, data: Option<&Put>) -> Option<Vec<u8>> {
        let mut writer = Writer {
            program: &self.program,
            steps: &self.steps,
            out: Vec::new(),
            dues: Vec::new(),
            saved: Vec::new(),
            settled: Settled::default(),
            late: Vec::new(),
            kept: 0,
            soon: usize::MAX,
            active: Vec::new(),
            guesses: Vec::new(),
            made: 0,
            taken: 0,
            nested: 1,
            based: 0,
            work: work(data) / SAFE,
            looks: work(data).saturating_mul(LOOKS) / SAFE,
            named: Vec::new(),
            alone: Rc::default(),
            digits: Vec::new(),
            owed: Vec::new(),
            wrong: None,
        };
        let mut values = match (data, self.program.sort) {
            (None, _) => Values::none(),
            (Some(data), Sort::Value) => Values::one(Is::of(data)),
            (Some(data), Sort::Names) => writer.names(data)?,
            (Some(_), Sort::Bytes) => return None,
        };
        let (Start::Type(frame) | Start::Field(frame, _)) = start;
        let scope = Rc::new(Scope::of(types, frame));
        let cost = self.program.cost();
        let written = writer.go(cost, &scope, 0);
        let written = written.and_then(|()| writer.steps(self.steps.start, &mut values, &scope));
        let is_right = written.is_ok() && values.is_whole() && writer.holds_to_the_end();
        is_right.then_some(writer.out)
    }
}

impl Writer<'_, '_> {
    /// Counts what the printer may look at. Past what it may look at for these
    /// values, it is to say what there is to say.
    fn spend(&mut self, work: u64) -> Done {
        self.work = self.work.checked_sub(work).ok_or(Stop::Unsure)?;
        Ok(())
    }

    /// The same for what is looked at ahead: the printer looks again with each
    /// piece that puts bytes, and there are no more of these than are counted.
    fn looked(&mut self, looks: u64) -> Done {
        self.looks = self.looks.checked_sub(looks).ok_or(Stop::Unsure)?;
        Ok(())
    }

    /// Counts an alternative that is not tried, but by the printer, which
    /// looks at what is before it with what it puts.
    fn leave(&mut self, cost: Cost, scope: &Scope, long: usize, mark: &Mark) -> Done {
        let before = self.work;
        self.go(cost, scope, long)?;
        let reads = |due: &Due| self.program.costs.reads[due.rest.has.piece()];
        let dues = self.saved[mark.dues..].iter().map(reads);
        let late = self.late[..mark.late].iter();
        let late = late.filter(|late| late.held.is_none_or(|made| made >= mark.made));
        let settled = [mark.settled.reads].into_iter();
        let all = dues.chain(late.map(|late| late.looked)).chain(settled);
        let all = all.fold(0, u64::saturating_add);
        self.looked(all.saturating_mul(before - self.work))
    }

    /// The same for something that costs this, with a text of so many bytes.
    fn go(&mut self, cost: Cost, scope: &Scope, long: usize) -> Done {
        self.spend(match cost.alone() {
            Some(all) => all,
            None => cost.at(scope.widest(), long),
        })
    }

    fn put(&mut self, bytes: &[u8]) -> Done {
        self.out.extend_from_slice(bytes);
        self.has_put(bytes.len())
    }

    /// Looks at what waits for more bytes, so many of which were just put.
    fn has_put(&mut self, long: usize) -> Done {
        if long == 0 {
            return Ok(());
        }
        if self.settled.reads > 0 {
            let settled = std::mem::take(&mut self.settled);
            // Where it was asked for too.
            let looked = settled.looked(self.work).saturating_add(settled.reads);
            self.looked(looked)?;
        }
        match self.dues.is_empty() && self.out.len() < self.soon {
            true => Ok(()),
            false => self.look(long),
        }
    }

    /// Looks at what was to hold, now that so many bytes more are there.
    fn look(&mut self, long: usize) -> Done {
        let (at, now) = (self.out.len() - long, self.out.len());
        let ahead = Ahead::new(self.program, &self.out, false);
        let mut is_wrong = false;
        let mut looked = 0u64;
        for due in &self.dues {
            let rest = due.rest;
            let is = ahead.holds(rest.has, &self.alone, at);
            let reads = self.program.costs.reads[rest.has.piece()];
            let reads = reads.max(ahead.looked());
            // Where it was asked for too.
            let times = (due.left - self.work).saturating_add(1);
            looked = looked.saturating_add(reads.saturating_mul(times));
            let is = match is {
                Some(true) => continue,
                None if ahead.was_past() => return Err(Stop::Unsure),
                is => is,
            };
            let mut late = Late {
                asks: Asks::Has(rest.has),
                scope: Rc::clone(&self.alone),
                at,
                by: due.by,
                made: due.made,
                doubt: rest.doubt,
                taken: self.taken,
                seen: 0,
                next: now,
                held: None,
                left: self.work,
                looked: reads,
            };
            match is {
                None => late.waits(now, self.taken),
                _ => is_wrong = true,
            }
            self.soon = self.soon.min(late.next);
            self.late.push(late);
        }
        self.dues.clear();
        self.looked(looked)?;
        match is_wrong || now >= self.soon {
            true => self.look_again(is_wrong),
            false => Ok(()),
        }
    }

    /// Looks at all that is not known yet.
    fn settle(&mut self) -> Done {
        self.look_again(true)
    }

    /// The same, but for what is to be looked at later when not all are.
    fn look_again(&mut self, is_all: bool) -> Done {
        let ahead = Ahead::new(self.program, &self.out, false);
        let now = self.out.len();
        self.soon = usize::MAX;
        // Whether some of them are wrong, and whether that is to go on with
        // another alternative of a choice that is being made.
        let (mut is_wrong, mut is_sure) = (false, true);
        let mut looked = 0u64;
        for late in &mut self.late {
            if !late.is_open() {
                continue;
            }
            let is = match late.seen == now || !is_all && late.next > now {
                true => None,
                false => {
                    let is = ahead.is(&late.asks, &late.scope, late.at);
                    late.looked = late.looked.max(ahead.looked());
                    let times = late.left - self.work;
                    looked = looked.saturating_add(late.looked.saturating_mul(times));
                    late.left = self.work;
                    is
                }
            };
            match is {
                Some(true) => late.held = Some(self.made),
                Some(false) => {
                    // A way that was taken since may be one that the printer
                    // does not take.
                    let by = late.by;
                    let is_active =
                        by == 0 || self.active.contains(&by) || self.guesses.contains(&by);
                    is_sure &= is_active && late.taken == self.taken;
                    is_wrong = true;
                }
                None => {
                    if is_all || late.next <= now {
                        late.waits(now, self.taken);
                    }
                    self.soon = self.soon.min(late.next);
                }
            }
        }
        if ahead.was_past() {
            return Err(Stop::Unsure);
        }
        self.looked(looked)?;
        if !is_wrong {
            self.drop_held();
            return Ok(());
        }
        if !is_all {
            return self.look_again(true);
        }
        let stop = match is_sure {
            true => Stop::No,
            false => Stop::Unsure,
        };
        self.wrong = Some(stop);
        Err(stop)
    }

    /// Why the last way was not written: something that was before it may
    /// have turned out wrong already.
    fn told(&mut self, stop: Stop) -> Stop {
        match self.wrong {
            _ if stop == Stop::Unsure => stop,
            Some(wrong) => wrong,
            None => self.settle().err().unwrap_or(stop),
        }
    }

    /// Forgets those that hold, but for those that something goes back to.
    fn drop_held(&mut self) {
        let mut place = 0;
        self.late.retain(|late| {
            place += 1;
            place <= self.kept || late.is_open()
        });
    }

    /// Whether a choice is being made, or is none: what goes against it goes
    /// on with another alternative. The printer goes back to one that is over.
    fn is_active(&self, by: u32) -> bool {
        by == 0 || self.active.contains(&by) || self.guesses.contains(&by)
    }

    /// Why alternatives that are not tried would not be written, which start
    /// with one of these bytes: they may go against something that a choice
    /// that is over led to, and that such a byte does not settle.
    fn left_out(&self, first: ByteSet) -> Stop {
        let is_over = |by: u32| !self.is_active(by);
        let mut dues = self.dues.iter().filter(|due| is_over(due.by)).peekable();
        let late = self
            .late
            .iter()
            .filter(|late| late.is_open() && is_over(late.by));
        let mut late = late.peekable();
        if first.is_empty() || dues.peek().is_none() && late.peek().is_none() {
            return Stop::No;
        }
        let ahead = Ahead::new(self.program, &self.out, false);
        let is_apart = |has: Has, byte: u8| ahead.after(has, Some(byte)) == Some(true);
        let bytes = || (0..=255).filter(|byte| first.has(*byte));
        // What was written since is looked at with that byte.
        let mut text = Vec::new();
        let mut is_settled = |late: &Late, byte: u8| {
            let left = &self.out[late.at..];
            if let (Asks::Has(has), true) = (&late.asks, left.is_empty())
                && is_apart(*has, byte)
            {
                return true;
            }
            text.clear();
            text.extend_from_slice(left);
            text.push(byte);
            left.len() < SHORT
                && Ahead::new(self.program, &text, false).is(&late.asks, &late.scope, 0)
                    == Some(true)
        };
        let is_known = dues.all(|due| bytes().all(|byte| is_apart(due.rest.has, byte)))
            && late.all(|late| bytes().all(|byte| is_settled(late, byte)));
        match is_known {
            true => Stop::No,
            false => Stop::Unsure,
        }
    }

    /// Whether what is left to hold does at the end of the text.
    fn holds_to_the_end(&self) -> bool {
        let ahead = Ahead::new(self.program, &self.out, true);
        let at = self.out.len();
        let mut dues = self.dues.iter().map(|due| due.rest.has);
        let mut late = self.late.iter().filter(|late| late.is_open());
        dues.all(|has| ahead.holds(has, &self.alone, at) == Some(true))
            && late.all(|late| ahead.is(&late.asks, &late.scope, late.at) == Some(true))
    }

    /// Whether nothing that is before goes against this byte.
    fn is_free(&self, first: u8) -> bool {
        let ahead = Ahead::new(self.program, &self.out, false);
        let holds = |due: &Due| ahead.after(due.rest.has, Some(first)) == Some(true);
        self.dues.iter().all(holds) && !self.late.iter().any(Late::is_open)
    }

    fn rest(&mut self, rest: usize, scope: &Rc<Scope>) -> Done {
        let rest = self.steps.rests[rest];
        if self.program.pieces[rest.has.piece()].is_fixed {
            self.due(rest);
            return Ok(());
        }
        self.wait(Asks::Has(rest.has), scope, self.out.len(), rest.doubt)
    }

    /// The same for what no expression is asked for.
    fn due(&mut self, rest: Rest) {
        let by = self.active.last().copied().unwrap_or(0);
        self.due_by(rest, by);
    }

    fn due_by(&mut self, rest: Rest, by: u32) {
        self.dues.push(Due {
            rest,
            by,
            made: self.made,
            left: self.work,
        });
    }

    fn wait(&mut self, asks: Asks, scope: &Rc<Scope>, at: usize, doubt: bool) -> Done {
        let ahead = Ahead::new(self.program, &self.out, false);
        let is = ahead.is(&asks, scope, at);
        let by = self.active.last().copied().unwrap_or(0);
        match is {
            Some(true) => {}
            // The choice that is being made asks for it.
            Some(false) => return Err(Stop::No),
            None if ahead.was_past() => return Err(Stop::Unsure),
            None => {
                let mut late = Late {
                    asks,
                    scope: Rc::clone(scope),
                    at,
                    by,
                    made: self.made,
                    doubt,
                    taken: 0,
                    seen: 0,
                    next: 0,
                    held: None,
                    left: self.work,
                    looked: ahead.looked(),
                };
                late.waits(self.out.len(), self.taken);
                self.soon = self.soon.min(late.next);
                self.late.push(late);
            }
        }
        Ok(())
    }

    fn steps(&mut self, block: Block, values: &mut Values, scope: &Rc<Scope>) -> Done {
        let (program, steps) = (self.program, self.steps);
        for step in &steps.blocks[block] {
            match step {
                Step::Put(bytes) => self.put(bytes)?,
                Step::Rest(rest) => self.rest(*rest, scope)?,
                Step::Past(rest) => self.due_by(steps.rests[*rest], OVER),
                Step::Settled(reads) => self.settled.add(*reads, self.work),
                Step::Pick(pick) => self.pick(&steps.picks[*pick], values, scope)?,
                Step::Least(first, block, pick) => match self.is_free(*first) {
                    true => self.steps(*block, values, scope)?,
                    false => self.pick(&steps.picks[*pick], values, scope)?,
                },
                Step::Text(piece, text) => {
                    let means = program.pieces[*piece].means;
                    let (Some(is), Some(means)) = (values.take(), means) else {
                        return Err(Stop::No);
                    };
                    let long = is.text().map_or(0, |text| text.len()) as u64;
                    let each = program.costs.each[*piece];
                    self.spend(each.saturating_mul(long + 1))?;
                    self.text(&is, means, &steps.texts[*text])?;
                }
                Step::Meant(piece, block) => {
                    let means = program.pieces[*piece].means;
                    let (Some(is), Some(means)) = (values.take(), means) else {
                        return Err(Stop::No);
                    };
                    let held = held(&is, means).ok_or(Stop::No)?;
                    self.whole(*block, held, scope)?;
                }
                Step::Many(piece, block) => self.many(*piece, *block, values, scope)?,
                Step::Named(piece, how) => self.by_name(*piece, *how, values, scope)?,
                Step::Same(piece, block) => self.inside(*piece, *block, values, scope)?,
                Step::Alone(piece, block) => {
                    let alone = Rc::clone(&self.alone);
                    self.inside(*piece, *block, values, &alone)?;
                }
                Step::Handed(piece, block) => {
                    let What::Type(call) = &program.pieces[*piece].what else {
                        return Err(Stop::Unsure);
                    };
                    let inside = program.inside(call, scope).ok_or(Stop::Unsure)?;
                    self.inside(*piece, *block, values, &Rc::new(inside))?;
                }
                Step::Times(piece, one) => {
                    let Often::Times(times) = &program.pieces[*piece].often else {
                        return Err(Stop::Unsure);
                    };
                    let times = program.number(times, scope).ok_or(Stop::Unsure)?;
                    let times = u64::try_from(times).unwrap_or(0);
                    match one {
                        Ok(bytes) => {
                            let each = bytes.len().max(1) as u64;
                            self.spend(times.saturating_mul(each) / 16)?;
                            let at = self.out.len();
                            (0..times).for_each(|_| self.out.extend_from_slice(bytes));
                            self.has_put(self.out.len() - at)?;
                        }
                        Err(block) => {
                            for _ in 0..times {
                                self.spend(1)?;
                                self.steps(*block, values, scope)?;
                            }
                        }
                    }
                }
                Step::If(piece, block) => match program.holds(&program.pieces[*piece], scope) {
                    Some(true) => self.steps(*block, values, scope)?,
                    Some(false) => {}
                    None => return Err(Stop::Unsure),
                },
                Step::Must(piece) => {
                    if program.holds(&program.pieces[*piece], scope) != Some(true) {
                        return Err(Stop::No);
                    }
                }
                Step::Guess(piece, then) => self.guess(*piece, *then, values, scope)?,
                Step::Unsure => return Err(Stop::Unsure),
            }
        }
        Ok(())
    }

    /// Writes values that all have to be taken.
    fn whole(&mut self, block: Block, mut values: Values, scope: &Rc<Scope>) -> Done {
        self.steps(block, &mut values, scope)?;
        match values.is_whole() {
            true => Ok(()),
            false => Err(Stop::No),
        }
    }

    /// A type that is not written where it is named, which may be in itself.
    fn inside(&mut self, piece: Id, block: Block, values: &mut Values, scope: &Rc<Scope>) -> Done {
        self.nested += 1;
        if self.nested > self.steps.most {
            return Err(Stop::Unsure);
        }
        if let What::Type(call) = &self.program.pieces[piece].what {
            self.go(self.program.costs.bodies[call.body], scope, 0)?;
        }
        self.steps(block, values, scope)?;
        self.nested -= 1;
        Ok(())
    }

    /// The values of a structure, of which none is taken yet.
    fn names<'v>(&mut self, value: &'v Put) -> Option<Values<'v>> {
        let values = Values::names(value)?;
        if let Of::Names(items) = values.of {
            self.named.push(vec![0; items.len()]);
        }
        Some(values)
    }

    /// Writes what a name is worth, and what is left of it when that is
    /// repeated.
    fn by_name(&mut self, id: Id, how: Named, values: &mut Values, scope: &Rc<Scope>) -> Done {
        let piece = &self.program.pieces[id];
        let (Of::Names(items), Some(name)) = (values.of, piece.name) else {
            return Err(Stop::Unsure);
        };
        let place = items.iter().position(|(one, _)| one == name.is);
        let (is_repeated, min) = match piece.often {
            Often::Many(min) => (true, min),
            Often::ToEnd => (true, 0),
            _ => (false, 1),
        };
        let mut count = 0;
        while is_repeated || count == 0 {
            let mut next = None;
            if let (Some(place), Some(named)) = (place, self.named.last_mut()) {
                let (value, done) = (&items[place].1, &mut named[place]);
                next = worth::next_of(value, *done, is_repeated);
                let taken = match next {
                    Some((_, taken)) => taken,
                    // That there are none is taken too.
                    None => worth::taken_of(value).saturating_sub(*done),
                };
                *done += taken;
                values.done += taken;
            }
            let next = match (next, &piece.what, piece.means) {
                // A constant is what it is, whether it is given or not.
                (None | Some((Put::Null, _)), What::Lit(bytes), None) if !is_repeated => {
                    self.go(self.program.costs.own[id], scope, 0)?;
                    return self.put(bytes);
                }
                (None | Some((Put::Null, _)), _, Some(Meaning::Is(_))) if !is_repeated => {
                    return Err(Stop::Unsure);
                }
                (Some((next, _)), ..) => next,
                (None, ..) if is_repeated => break,
                (None, ..) => return Err(Stop::No),
            };
            count += 1;
            let long = Is::of(next).text().map_or(0, |text| text.len());
            self.go(self.program.costs.own[id], scope, 0)?;
            self.spend(self.program.costs.each[id].saturating_mul(long as u64))?;
            match how {
                Named::Value(block) => self.whole(block, Values::one(Is::of(next)), scope)?,
                Named::Names(block) => {
                    let names = self.names(next).ok_or(Stop::No)?;
                    self.whole(block, names, scope)?;
                    self.named.pop();
                }
                Named::Bytes(text) => {
                    let bytes = Is::of(next).text().ok_or(Stop::No)?;
                    let steps = self.steps;
                    self.bytes(&bytes, &steps.texts[text])?;
                }
            }
        }
        match count < min {
            true => Err(Stop::No),
            false => Ok(()),
        }
    }

    fn many(&mut self, id: Id, block: Block, values: &mut Values, scope: &Rc<Scope>) -> Done {
        let piece = &self.program.pieces[id];
        let min = match piece.often {
            Often::Many(min) => min,
            _ => 0,
        };
        let mut count = 0;
        loop {
            let is_enough = count >= min;
            if is_enough && !piece.element.takes.meets(Forms::of(&[values.form()])) {
                return match values.is_whole() {
                    true => Ok(()),
                    false => self.go(self.program.costs.past[id], scope, 0),
                };
            }
            let before = values.done;
            self.go(self.program.costs.own[id], scope, 0)?;
            match self.steps(block, values, scope) {
                Ok(()) if !is_enough || values.done > before => count += 1,
                Err(Stop::Unsure) => return Err(Stop::Unsure),
                // The printer goes on with what follows.
                _ if is_enough => return Err(Stop::Unsure),
                written => return written,
            }
            self.taken += 1;
        }
    }

    /// Writes what follows a length that is read ahead: each is tried in turn.
    fn guess(&mut self, id: Id, then: Block, values: &mut Values, scope: &Rc<Scope>) -> Done {
        let piece = &self.program.pieces[id];
        let (What::Ahead(of), Some(name)) = (&piece.what, &piece.name) else {
            return Err(Stop::Unsure);
        };
        let mark = self.mark();
        let written = self.guessed(name.id, *of, then, values, scope, &mark);
        self.forget(&mark);
        written
    }

    fn guessed(
        &mut self,
        name: usize,
        of: Id,
        then: Block,
        values: &mut Values,
        scope: &Rc<Scope>,
        mark: &Mark,
    ) -> Done {
        let (program, start) = (self.program, *values);
        let mut is_left_out = false;
        for guess in 0.. {
            let Some(long) = long(scope, guess) else {
                break;
            };
            // An expression that asks for its length has all of it.
            self.spend(long as u64 / LONG)?;
            let found = program.found(of, long, 0).ok_or(Stop::Unsure)?;
            let mut inside = Scope::clone(scope);
            inside.found.push((name, found.clone()));
            let inside = Rc::new(inside);
            if let Some(cost) = self.goes_past(then, values, &inside) {
                self.go(cost, scope, 0)?;
                is_left_out = true;
                continue;
            }
            self.spend(1)?;
            self.made += 1;
            let number = self.made;
            self.guesses.push(number);
            self.active.push(number);
            let found = Asks::Found(of, found);
            let waits = self.wait(found, scope, self.out.len(), true);
            self.active.pop();
            let written = waits.and_then(|()| self.steps(then, values, &inside));
            let is_open = |late: &Late| late.by == number && late.is_open();
            let written = match self.late.iter().any(is_open) {
                true => written.and_then(|()| self.settle()),
                false => written,
            };
            let written = written.map_err(|stop| self.told(stop));
            self.guesses.pop();
            if written.is_ok() {
                self.taken += 1;
            }
            if written != Err(Stop::No) {
                return written;
            }
            *values = start;
            self.back_to(mark);
        }
        Err(match is_left_out {
            true => self.left_out(ByteSet::EMPTY.inverted()),
            false => Stop::No,
        })
    }

    /// What it costs the printer to see that none of the alternatives that
    /// come first is there, when that is so.
    fn goes_past(&self, then: Block, values: &mut Values, scope: &Scope) -> Option<Cost> {
        let Some(Step::Pick(pick)) = self.steps.blocks[then].first() else {
            return None;
        };
        let pick = &self.steps.picks[*pick];
        let tried = &pick.lists[usize::from(pick.of[values.form() as usize])];
        let mut all = tried.all.iter().map(|at| pick.all[*at].piece);
        let holds = |one| self.program.holds(&self.program.pieces[one], scope) == Some(true);
        let looked = Cost::of(pick.all.len() as u64 + 2);
        (!all.any(holds)).then(|| tried.cost.and(looked))
    }

    /// Where to go back to. What is due there is forgotten with
    /// [`Writer::forget`].
    fn mark(&mut self) -> Mark {
        // Copying what is due is quick, but there may be many.
        let copied = (self.dues.len() + self.late.len()) as u64 / COPIED;
        self.work = self.work.saturating_sub(copied);
        let dues = self.saved.len();
        self.saved.extend_from_slice(&self.dues);
        Mark {
            out: self.out.len(),
            dues,
            settled: self.settled,
            late: self.late.len(),
            kept: std::mem::replace(&mut self.kept, self.late.len()),
            made: self.made,
            taken: self.taken,
            based: self.based,
            nested: self.nested,
            named: self.named.len(),
        }
    }

    fn back_to(&mut self, mark: &Mark) {
        self.wrong = None;
        self.out.truncate(mark.out);
        self.dues.clear();
        self.dues.extend_from_slice(&self.saved[mark.dues..]);
        self.settled = mark.settled;
        self.late.truncate(mark.late);
        self.soon = usize::MAX;
        for late in &mut self.late {
            let was_open = late.is_open();
            late.held = late.held.filter(|made| *made < mark.made);
            if !late.is_open() {
                continue;
            }
            // What is not known with more bytes is not known here either, and
            // what was not wrong there is not wrong here.
            if late.seen > mark.out {
                late.waits(mark.out, late.taken.min(mark.taken));
            }
            if !was_open {
                late.seen = 0;
            }
            self.soon = self.soon.min(late.next);
        }
        self.taken = mark.taken;
        self.named.truncate(mark.named);
        (self.based, self.nested) = (mark.based, mark.nested);
    }

    fn forget(&mut self, mark: &Mark) {
        self.saved.truncate(mark.dues);
        self.kept = mark.kept;
        self.drop_held();
    }

    fn pick(&mut self, pick: &Pick, values: &mut Values, scope: &Rc<Scope>) -> Done {
        self.made += 1;
        let form = values.form();
        let tried = &pick.lists[usize::from(pick.of[form as usize])];
        self.go(tried.cost, scope, 0)?;
        let mark = self.mark();
        let written = match tried.all[..] {
            [one] => self.only(pick, one, values, scope),
            _ => self.best(pick, tried, values, scope, &mark),
        };
        let written = written.map_err(|stop| match stop {
            Stop::Unsure => stop,
            Stop::No => {
                self.back_to(&mark);
                self.left_out(tried.left)
            }
        });
        self.forget(&mark);
        written
    }

    /// Writes the only alternative that is tried.
    fn only(&mut self, pick: &Pick, one: usize, values: &mut Values, scope: &Rc<Scope>) -> Done {
        self.active.push(self.made);
        let written = self.alternative(pick, one, values, scope);
        let written = written.map_err(|stop| self.told(stop));
        self.active.pop();
        self.taken += u32::from(written.is_ok());
        written
    }

    /// Writes the best of several alternatives.
    fn best(
        &mut self,
        pick: &Pick,
        tried: &Tried,
        values: &mut Values,
        scope: &Rc<Scope>,
        mark: &Mark,
    ) -> Done {
        let (number, form) = (self.made, values.form());
        let is_alone = form == Form::End || !values.is.holds_others();
        let kind = Next {
            is_whole: values.is_whole(),
            is_alone,
            form,
            text: match values.is {
                Is::Name(text) | Is::Text(text) if form != Form::End => Some(text.as_bytes()),
                _ => None,
            },
        };
        let is_beaten = |by: (Rank, usize), turn: usize| {
            let alternative = tried.all[turn];
            let one = &self.program.pieces[pick.all[alternative].piece];
            let least = kind.least(&one.least, turn < tried.taking);
            !one.facts.stops && (least, alternative) > by
        };
        let start = *values;
        let named = match pick.is_named {
            true => self.named.last().cloned(),
            false => None,
        };
        let mut best: Option<Best> = None;
        for (turn, alternative) in tried.all.iter().copied().enumerate() {
            if best.as_ref().is_some_and(|best| is_beaten(best.rank, turn)) {
                self.leave(tried.costs[turn], scope, kind.long(), mark)?;
                continue;
            }
            self.active.push(number);
            let written = self.alternative(pick, alternative, values, scope);
            // It goes with what is before it, as far as that is known.
            let written = written.and_then(|()| self.settle());
            let written = written.map_err(|stop| self.told(stop));
            self.active.pop();
            match written {
                Ok(()) => {
                    let doubts = |late: &Late| late.doubt && late.made >= number && late.is_open();
                    let is_doubtful = self.late.iter().any(doubts)
                        || (self.dues.iter()).any(|due| due.rest.doubt && due.made >= number);
                    let is_idle = !kind.is_whole && values.done == start.done;
                    let is_least = is_alone || is_idle;
                    if !is_least && !is_doubtful {
                        self.take();
                        return Ok(());
                    }
                    let (based, long) = (self.based - mark.based, self.out.len() - mark.out);
                    let rank = match is_least {
                        true => (is_idle, is_doubtful, based, long),
                        false => (is_idle, is_doubtful, 0, 0),
                    };
                    let rank = (rank, alternative);
                    if best.as_ref().is_none_or(|best| rank < best.rank) {
                        // It stays where it is when no other can be better.
                        // That is for the time that it takes to put it aside
                        // and back: the next turns would leave out the same
                        // alternatives and count the same for them, so that
                        // no test sees whether this is here.
                        if (turn + 1..tried.all.len()).all(|turn| is_beaten(rank, turn)) {
                            let left = tried.costs[turn + 1..].iter().copied();
                            let left = left.fold(Cost::default(), Cost::and);
                            self.leave(left, scope, kind.long(), mark)?;
                            self.take();
                            return Ok(());
                        }
                        best = Some(Best {
                            rank,
                            bytes: self.out.split_off(mark.out),
                            dues: std::mem::take(&mut self.dues),
                            settled: self.settled,
                            late: self.late.split_off(mark.late),
                            based: self.based,
                            done: values.done,
                            taken: self.taken,
                            named: self.named.last().cloned(),
                        });
                    }
                }
                Err(Stop::No) => {}
                Err(Stop::Unsure) => return written,
            }
            *values = start;
            self.back_to(mark);
            if let (Some(named), Some(last)) = (&named, self.named.last_mut()) {
                last.clone_from(named);
            }
        }
        let Some(best) = best else {
            return Err(Stop::No);
        };
        self.out.extend(best.bytes);
        self.dues = best.dues;
        self.settled = best.settled;
        self.late.extend(best.late);
        self.based = best.based;
        (values.done, values.form) = (best.done, None);
        self.taken = best.taken;
        self.take();
        if let (Some(named), Some(last)) = (best.named, self.named.last_mut()) {
            *last = named;
        }
        Ok(())
    }

    /// An alternative is taken for good, once all that is late was looked at.
    fn take(&mut self) {
        self.taken += 1;
        self.soon = usize::MAX;
        let now = self.out.len();
        for late in self.late.iter_mut().filter(|late| late.is_open()) {
            if late.seen != now {
                // It was looked at with this, before another alternative was.
                late.waits(now, self.taken);
                late.seen = 0;
            }
            late.taken = self.taken;
            self.soon = self.soon.min(late.next);
        }
    }

    fn alternative(
        &mut self,
        pick: &Pick,
        at: usize,
        values: &mut Values,
        scope: &Rc<Scope>,
    ) -> Done {
        let start = self.out.len();
        let one = &pick.all[at];
        self.go(one.cost, scope, 0)?;
        self.steps(one.block, values, scope)?;
        if one.is_apart {
            return Ok(());
        }
        let first = self.out.get(start).copied();
        if pick.is_apart(self.program, at, first) {
            return Ok(());
        }
        for before in &pick.all[..at] {
            let has = Asks::Has(Has::NoField(before.piece));
            self.wait(has, scope, start, first.is_some())?;
        }
        Ok(())
    }

    /// Writes a value that is a text, or a number as one.
    fn text(&mut self, is: &Is, means: &Meaning, how: &Text) -> Done {
        let Meaning::Number { base } = means else {
            let text = is.text().ok_or(Stop::No)?;
            return self.bytes(&text, how);
        };
        self.based += usize::from(*base != 10 && !matches!(is, Is::Char(_)));
        let mark = self.mark();
        let mut digits = std::mem::take(&mut self.digits);
        let written = self.ranks(is, *base, how, &mut digits, &mark);
        self.forget(&mark);
        self.digits = digits;
        written
    }

    /// Writes a number in the first of the ways that it has which can be.
    fn ranks(&mut self, is: &Is, base: u32, how: &Text, digits: &mut Vec<u8>, mark: &Mark) -> Done {
        for rank in 0.. {
            digits.clear();
            if !worth::digits(digits, is, base, rank) {
                break;
            }
            let written = self.bytes(digits, how);
            let written = written.map_err(|stop| self.told(stop));
            self.taken += u32::from(written.is_ok());
            if written != Err(Stop::No) {
                return written;
            }
            self.back_to(mark);
        }
        Err(Stop::No)
    }

    fn bytes(&mut self, text: &[u8], how: &Text) -> Done {
        match how {
            Text::Own(own) => self.own(own, text),
            Text::Units(units) => self.units(units, text),
            Text::Unsure => Err(Stop::Unsure),
        }
    }

    /// Writes a text one part after the other.
    fn units(&mut self, units: &Units, text: &[u8]) -> Done {
        let (mut at, mut count) = (0, 0);
        while let Some(byte) = text.get(at) {
            match &units.all[usize::from(units.of[usize::from(*byte)])] {
                Unit::Own { .. } => {
                    let long = units.set.run_of(&text[at..]);
                    self.put(&text[at..at + long])?;
                    at += long;
                    if let Some(past) = units.past_run {
                        self.past(past);
                    }
                }
                Unit::Fixed(bytes) => {
                    self.put(bytes)?;
                    at += 1;
                }
                Unit::Char(block, before) => {
                    let first = worth::first(&text[at..]).ok_or(Stop::No)?;
                    let start = self.out.len();
                    let alone = Rc::clone(&self.alone);
                    self.active.push(CHAR);
                    let one = Values::one(Is::Char(first.into()));
                    // There may be another alternative for it.
                    (self.whole(*block, one, &alone)).map_err(|_| Stop::Unsure)?;
                    self.active.pop();
                    let ahead = Ahead::new(self.program, &self.out, false);
                    let is_not = |one: &Id| ahead.holds(Has::NoField(*one), &alone, start);
                    let is_open = self.dues.iter().any(|due| due.by == CHAR)
                        || (self.late.iter()).any(|late| late.by == CHAR && late.is_open());
                    if is_open || !before.iter().all(|one| is_not(one) == Some(true)) {
                        return Err(Stop::Unsure);
                    }
                    at += first.len_utf8();
                }
                Unit::None => return Err(Stop::No),
                Unit::Unsure => return Err(Stop::Unsure),
            }
            count += 1;
        }
        if count < units.min {
            return Err(Stop::No);
        }
        self.past(units.no_more);
        Ok(())
    }

    fn past(&mut self, past: Past) {
        match past {
            Past::Rest(rest) => self.due(rest),
            Past::Settled(reads) => self.settled.add(reads, self.work),
        }
    }

    /// Writes a text as it is, when a piece reads it so.
    fn own(&mut self, own: &Own, text: &[u8]) -> Done {
        self.owed.clear();
        let read = own.reads(self.program, text, &mut self.owed);
        let each = self.program.costs.each[own.piece];
        self.looked(read.looked.saturating_mul(each))?;
        match read.is_read {
            Some(true) => {}
            Some(false) => {
                // The printer writes it as far as it is read.
                let written = self.put(text).and_then(|()| self.settle());
                let stop = written.err().unwrap_or(Stop::No);
                self.wrong = Some(stop);
                return Err(stop);
            }
            None => return Err(Stop::Unsure),
        }
        let start = self.out.len();
        self.put(text)?;
        self.settled.add(read.settled, self.work);
        let by = self.active.last().copied().unwrap_or(0);
        for Owed {
            rest,
            at,
            is_inside,
        } in &self.owed
        {
            let by = match is_inside {
                true => OVER,
                false => by,
            };
            let (rest, made) = (*rest, self.made);
            match *at == text.len() {
                true => self.dues.push(Due {
                    rest,
                    by,
                    made,
                    left: self.work,
                }),
                false => {
                    let mut late = Late {
                        asks: Asks::Has(rest.has),
                        scope: Rc::clone(&self.alone),
                        at: start + at,
                        by,
                        made,
                        doubt: rest.doubt,
                        taken: 0,
                        seen: 0,
                        next: 0,
                        held: None,
                        left: self.work,
                        looked: self.program.costs.reads[rest.has.piece()],
                    };
                    late.waits(self.out.len(), self.taken);
                    self.soon = self.soon.min(late.next);
                    self.late.push(late);
                }
            }
        }
        Ok(())
    }
}

/// What a value holds, when it is what is meant.
fn held<'v>(is: &Is<'v>, means: &Meaning) -> Option<Values<'v>> {
    match (means, is) {
        (Meaning::Is(constant), is) => is.is(constant).then(Values::none),
        (Meaning::List, Is::List(items)) => Some(Values::new(Of::List(items), items.len())),
        (Meaning::Map, Is::Map(_, items)) => Some(Values::new(Of::Map(items), 2 * items.len())),
        (Meaning::Char, is) => {
            let text: Cow<[u8]> = is.text()?;
            let first = worth::first(&text)?;
            (first.len_utf8() == text.len()).then(|| Values::one(Is::Char(first.into())))
        }
        _ => None,
    }
}

/// How long a run is that is guessed, each length in turn: the even ones
/// first, so that what is indented is by two.
fn long(scope: &Scope, guess: usize) -> Option<usize> {
    let most = usize::try_from(scope.most().unwrap_or(0)).unwrap_or(0);
    let most = most.saturating_add(2);
    let even = most / 2 + 1;
    let long = match guess < even {
        true => 2 * guess,
        false => 2 * (guess - even) + 1,
    };
    (long <= most).then_some(long)
}

/// What a choice is made for.
struct Next<'v> {
    is_whole: bool,
    /// Whether it holds no other value.
    is_alone: bool,
    form: Form,
    text: Option<&'v [u8]>,
}

impl Next<'_> {
    fn long(&self) -> usize {
        self.text.map_or(0, <[u8]>::len)
    }

    /// No better rank can be that of an alternative. `takes`: whether it may
    /// take something.
    fn least(&self, least: &Least, takes: bool) -> Rank {
        let is_idle = !takes && !self.is_whole;
        if !self.is_alone && !is_idle {
            return (false, least.is_open, 0, 0);
        }
        let is_based = takes && self.form == Form::Whole && !least.in_ten;
        let text = self.text.filter(|_| takes);
        (
            is_idle,
            least.is_open,
            usize::from(is_based),
            least.bytes(text),
        )
    }
}

/// Whether nothing was taken, whether it could be read as something else, how
/// many numbers have a base, and how many bytes there are: the least is best.
type Rank = (bool, bool, usize, usize);

/// Where to go back to.
struct Mark {
    out: usize,
    dues: usize,
    settled: Settled,
    late: usize,
    kept: usize,
    made: u32,
    taken: u32,
    based: usize,
    nested: usize,
    named: usize,
}

/// The alternative that was the best until now, and what is so after it.
struct Best {
    rank: (Rank, usize),
    bytes: Vec<u8>,
    dues: Vec<Due>,
    settled: Settled,
    late: Vec<Late>,
    based: usize,
    done: usize,
    taken: u32,
    named: Option<Vec<usize>>,
}
