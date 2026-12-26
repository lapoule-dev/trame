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
//! What is written here is what the printer writes, but where that gives up a
//! way too soon: it tries alternatives that cannot take the value, and one of
//! them may go against what was before the choice. Here they are not tried,
//! and that way is taken.

use std::borrow::Cow;
use std::rc::Rc;

use super::worth::{self, Form, Forms, Is};
use super::{Of as Start, Put, Sort, Types};
use crate::model::Meaning;

mod ahead;
mod choices;
mod own;
mod program;
mod steps;
#[cfg(test)]
mod tests;

use ahead::{Ahead, Asks, Has};
use choices::{Least, Tried};
use own::{Owed, Own, Rest};
use program::{Id, Often, Program, Scope, What};
use steps::{Block, Named, Pick, Step, Steps, Text, Unit, Units};

/// How many types are written, and alternatives and lengths tried, for a value
/// or a byte of the values.
const WORK: u64 = 64;

/// How many bytes are written before something is looked at that they may
/// settle, the first time. It is twice as many each time after that.
const SOON: usize = 64;

/// Why it is not written.
#[derive(Clone, Copy, Debug)]
enum Stop {
    /// The values are not what is asked for.
    No,
    /// What a choice led to is wrong. Another alternative of a choice inside
    /// it may do, when that is not said to be in doubt.
    Wrong { by: u32, doubt: bool },
    /// The printer is to say it.
    Unsure,
}

impl Stop {
    /// The same, or one that is against what this choice led to.
    fn or(self, by: u32) -> Stop {
        match self {
            Stop::No => Stop::Wrong { by, doubt: false },
            Stop::Wrong { by: one, .. } => Stop::Wrong {
                by: one.min(by),
                doubt: false,
            },
            Stop::Unsure => Stop::Unsure,
        }
    }
}

type Done = Result<(), Stop>;

/// Something that has to hold of the bytes written next.
#[derive(Clone, Copy)]
struct Due {
    rest: Rest,
    /// The choice that it is of, and how many were made then.
    by: u32,
    made: u32,
}

/// The same where the first of these bytes does not say it.
struct Late {
    asks: Asks,
    scope: Rc<Scope>,
    at: usize,
    by: u32,
    made: u32,
    doubt: bool,
    /// How many bytes there were when it was looked at.
    seen: usize,
    /// How many choices were made when it was found to hold.
    held: Option<u32>,
}

impl Late {
    fn is_open(&self) -> bool {
        self.held.is_none()
    }
}

/// The choice of what is in another that is over.
const OVER: u32 = u32::MAX;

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
    late: Vec<Late>,
    /// How many of them there were where the innermost choice goes back to.
    kept: usize,
    /// How many bytes there are when they are looked at again.
    soon: usize,
    /// The choices that are being made where another alternative may do, and
    /// the lengths that are guessed.
    active: Vec<u32>,
    guesses: Vec<u32>,
    made: u32,
    nested: usize,
    /// How many numbers are written in another base than ten.
    based: usize,
    work: u64,
    /// How many values were taken of each name of the structures that are
    /// being written, one inside the other.
    named: Vec<Vec<usize>>,
    alone: Rc<Scope>,
    digits: Vec<u8>,
    owed: Vec<Owed>,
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
            late: Vec::new(),
            kept: 0,
            soon: usize::MAX,
            active: Vec::new(),
            guesses: Vec::new(),
            made: 0,
            nested: 1,
            based: 0,
            work: WORK.saturating_mul(data.map_or(1, worth::count)),
            named: Vec::new(),
            alone: Rc::default(),
            digits: Vec::new(),
            owed: Vec::new(),
        };
        let mut values = match (data, self.program.sort) {
            (None, _) => Values::none(),
            (Some(data), Sort::Value) => Values::one(Is::of(data)),
            (Some(data), Sort::Names) => writer.names(data)?,
            (Some(_), Sort::Bytes) => return None,
        };
        let (Start::Type(frame) | Start::Field(frame, _)) = start;
        let scope = Rc::new(Scope::of(types, frame));
        let written = writer.steps(self.steps.start, &mut values, &scope);
        let is_right = written.is_ok() && values.is_whole() && writer.holds_to_the_end();
        is_right.then_some(writer.out)
    }
}

impl Writer<'_, '_> {
    /// Counts what is tried. Past what there is for these values, the printer
    /// is to say what there is to say.
    fn spend(&mut self, work: u64) -> Done {
        self.work = self.work.checked_sub(work).ok_or(Stop::Unsure)?;
        Ok(())
    }

    fn put(&mut self, bytes: &[u8]) -> Done {
        if let Some(first) = bytes.first() {
            self.out.extend_from_slice(bytes);
            if !self.dues.is_empty() || self.out.len() >= self.soon {
                return self.look(*first, bytes.len());
            }
        }
        Ok(())
    }

    /// Looks at what was to hold, now that so many bytes more are there.
    fn look(&mut self, first: u8, long: usize) -> Done {
        let at = self.out.len() - long;
        let ahead = Ahead::new(self.program, &self.out, false);
        let mut wrong = None;
        for due in &self.dues {
            let rest = due.rest;
            let is = match ahead.after(rest.has, Some(first)) {
                None if long > 1 => ahead.holds(rest.has, &self.alone, at),
                is => is,
            };
            match is {
                Some(true) => {}
                Some(false) => {
                    wrong = Some((due.by, rest.doubt));
                    break;
                }
                None => {
                    self.soon = self.soon.min(self.out.len() + SOON);
                    self.late.push(Late {
                        asks: Asks::Has(rest.has),
                        scope: Rc::clone(&self.alone),
                        at,
                        by: due.by,
                        made: due.made,
                        doubt: rest.doubt,
                        seen: self.out.len(),
                        held: None,
                    });
                }
            }
        }
        self.dues.clear();
        match wrong.is_some() || self.out.len() >= self.soon {
            true => self.settle(wrong),
            false => Ok(()),
        }
    }

    /// Looks at all that is not known yet. `last`: what is wrong of what was
    /// asked for last, of which choice and whether that is in doubt. What was
    /// asked for first is told, as the printer does.
    fn settle(&mut self, last: Option<(u32, bool)>) -> Done {
        let ahead = Ahead::new(self.program, &self.out, false);
        let (mut wrong, mut soon) = (None, usize::MAX);
        let now = self.out.len();
        for late in self.late.iter_mut().filter(|late| late.is_open()) {
            let is = match late.seen == now {
                true => None,
                false => ahead.is(&late.asks, &late.scope, late.at),
            };
            late.seen = now;
            match is {
                Some(true) => late.held = Some(self.made),
                Some(false) => {
                    wrong = Some((late.by, late.doubt));
                    break;
                }
                None => soon = soon.min(late.at + 2 * (now - late.at)),
            }
        }
        self.drop_held();
        self.soon = soon.max(self.out.len() + SOON);
        match wrong.or(last) {
            Some((by, doubt)) => Err(self.wrong(by, doubt)),
            None => Ok(()),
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

    /// What it is to have been wrong in what a choice led to.
    fn wrong(&self, by: u32, doubt: bool) -> Stop {
        match by {
            0 => Stop::No,
            by if self.active.contains(&by) || self.guesses.contains(&by) => Stop::Wrong {
                by,
                doubt: doubt || self.active.last() == Some(&by),
            },
            _ => Stop::Unsure,
        }
    }

    /// What it is that no alternative of the next choice can be written, where
    /// those that are not tried may be against what was before them.
    fn none(&self) -> Stop {
        let last = |all: &[u32]| all.last().copied().unwrap_or(0);
        let (choice, guess) = (last(&self.active), last(&self.guesses));
        let mut against: Option<u32> = None;
        let late = self.late.iter().filter(|late| late.is_open());
        let late = late.map(|late| (late.by, late.doubt));
        let dues = self.dues.iter().map(|due| (due.by, due.rest.doubt));
        for (by, doubt) in dues.chain(late) {
            // Who made that choice goes on with another one in any case.
            if by == 0 || by == choice.max(guess) && by != OVER {
                continue;
            }
            if doubt || guess > by || !self.active.contains(&by) || by == OVER {
                return Stop::Unsure;
            }
            against = Some(against.map_or(by, |one| one.min(by)));
        }
        match against {
            Some(by) => Stop::Wrong { by, doubt: false },
            None => Stop::No,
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

    /// Whether something is not known yet.
    fn is_open(&self) -> bool {
        !self.dues.is_empty() || self.late.iter().any(Late::is_open)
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
        self.dues.push(Due {
            rest,
            by: self.active.last().copied().unwrap_or(0),
            made: self.made,
        });
    }

    fn wait(&mut self, asks: Asks, scope: &Rc<Scope>, at: usize, doubt: bool) -> Done {
        let ahead = Ahead::new(self.program, &self.out, false);
        let is = ahead.is(&asks, scope, at);
        let by = self.active.last().copied().unwrap_or(0);
        match is {
            Some(true) => {}
            Some(false) => return Err(self.wrong(by, true)),
            None => {
                self.soon = self.soon.min(self.out.len() + SOON);
                self.late.push(Late {
                    asks,
                    scope: Rc::clone(scope),
                    at,
                    by,
                    made: self.made,
                    doubt,
                    seen: self.out.len(),
                    held: None,
                });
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
                Step::Many(piece, block, rest) => {
                    self.many(*piece, *block, values, scope)?;
                    self.rest(*rest, scope)?;
                }
                Step::Named(piece, how) => self.by_name(*piece, *how, values, scope)?,
                Step::Same(block) => self.inside(*block, values, scope)?,
                Step::Alone(block) => {
                    let alone = Rc::clone(&self.alone);
                    self.inside(*block, values, &alone)?;
                }
                Step::Handed(piece, block) => {
                    let What::Type(call) = &program.pieces[*piece].what else {
                        return Err(Stop::Unsure);
                    };
                    let inside = program.inside(call, scope).ok_or(Stop::Unsure)?;
                    self.inside(*block, values, &Rc::new(inside))?;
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
                            if let Some(first) = self.out.get(at) {
                                self.look(*first, self.out.len() - at)?;
                            }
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
    fn inside(&mut self, block: Block, values: &mut Values, scope: &Rc<Scope>) -> Done {
        self.nested += 1;
        if self.nested > self.steps.most {
            return Err(Stop::Unsure);
        }
        self.spend(1)?;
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
            let next = place.and_then(|place| {
                let done = self.named.last_mut()?.get_mut(place)?;
                let next = worth::next_of(&items[place].1, *done)?;
                *done += 1;
                Some(next)
            });
            let Some(next) = next else {
                break;
            };
            count += 1;
            values.done += 1;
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
        if count < min {
            return Err(Stop::No);
        }
        if is_repeated {
            let (has, doubt) = (Has::NoMore(id), false);
            return match piece.is_fixed {
                true => {
                    self.due(Rest { has, doubt });
                    Ok(())
                }
                false => self.wait(Asks::Has(has), scope, self.out.len(), doubt),
            };
        }
        Ok(())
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
                return Ok(());
            }
            let before = values.done;
            self.spend(1)?;
            match self.steps(block, values, scope) {
                Ok(()) if !is_enough || values.done > before => count += 1,
                Ok(()) | Err(Stop::No) if is_enough => return Err(Stop::Unsure),
                written => return written,
            }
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
        for guess in 0.. {
            let long = long(scope, guess).ok_or(Stop::No)?;
            let found = program.found(of, long, 0).ok_or(Stop::Unsure)?;
            let mut inside = Scope::clone(scope);
            inside.found.push((name, found.clone()));
            let inside = Rc::new(inside);
            if !self.may_go_on(then, values, &inside) {
                // One look at a condition is less than an alternative.
                self.spend(u64::from(guess % 64 == 63))?;
                continue;
            }
            self.spend(1)?;
            self.made += 1;
            let number = self.made;
            self.guesses.push(number);
            self.active.push(number);
            let found = Asks::Found(of, found);
            let waits = self.wait(found, scope, self.out.len(), true);
            // A wrong one is seen with the first bytes.
            self.soon = self.out.len();
            self.active.pop();
            let written = waits.and_then(|()| self.steps(then, values, &inside));
            let is_open = |late: &Late| late.by == number && late.is_open();
            let written = match self.late.iter().any(is_open) {
                true => written.and_then(|()| self.settle(None)),
                false => written,
            };
            self.guesses.pop();
            match written {
                Err(Stop::No) => {}
                Err(Stop::Wrong { by, .. }) if by == number => {}
                written => return written,
            }
            *values = start;
            self.back_to(mark);
        }
        Err(Stop::No)
    }

    /// Whether one of the alternatives that come first may be there.
    fn may_go_on(&self, then: Block, values: &mut Values, scope: &Scope) -> bool {
        let Some(Step::Pick(pick)) = self.steps.blocks[then].first() else {
            return true;
        };
        let pick = &self.steps.picks[*pick];
        let tried = &pick.lists[usize::from(pick.of[values.form() as usize])];
        let mut all = tried.all.iter().map(|at| pick.all[*at].piece);
        all.any(|one| self.program.holds(&self.program.pieces[one], scope) == Some(true))
    }

    /// Where to go back to. What is due there is forgotten with
    /// [`Writer::forget`].
    fn mark(&mut self) -> Mark {
        let dues = self.saved.len();
        self.saved.extend_from_slice(&self.dues);
        Mark {
            out: self.out.len(),
            dues,
            late: self.late.len(),
            kept: std::mem::replace(&mut self.kept, self.late.len()),
            made: self.made,
            soon: self.soon,
            based: self.based,
            nested: self.nested,
            named: self.named.len(),
        }
    }

    fn back_to(&mut self, mark: &Mark) {
        self.out.truncate(mark.out);
        self.dues.clear();
        self.dues.extend_from_slice(&self.saved[mark.dues..]);
        self.late.truncate(mark.late);
        for late in &mut self.late {
            late.held = late.held.filter(|made| *made < mark.made);
            late.seen = 0;
        }
        self.named.truncate(mark.named);
        (self.soon, self.based, self.nested) = (mark.soon, mark.based, mark.nested);
    }

    fn forget(&mut self, mark: &Mark) {
        self.saved.truncate(mark.dues);
        self.kept = mark.kept;
        self.drop_held();
    }

    fn pick(&mut self, pick: &Pick, values: &mut Values, scope: &Rc<Scope>) -> Done {
        self.made += 1;
        let number = self.made;
        let form = values.form();
        let tried = &pick.lists[usize::from(pick.of[form as usize])];
        if let [one] = tried.all[..] {
            let is_open = self.is_open();
            let none = match is_open {
                true => self.none(),
                false => Stop::No,
            };
            if is_open {
                self.active.push(number);
            }
            let written = self.alternative(pick, one, values, scope);
            if is_open {
                self.active.pop();
            }
            return match written {
                Err(Stop::No) => Err(none),
                Err(Stop::Wrong { by, .. }) if by == number => Err(none),
                Err(Stop::Wrong { by, doubt: false }) => Err(none.or(by)),
                written => written,
            };
        }
        let mark = self.mark();
        let written = self.best(pick, tried, values, scope, &mark);
        self.forget(&mark);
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
        let mut against: Option<u32> = None;
        for (turn, alternative) in tried.all.iter().copied().enumerate() {
            if best.as_ref().is_some_and(|best| is_beaten(best.rank, turn)) {
                continue;
            }
            self.active.push(number);
            let written = self.alternative(pick, alternative, values, scope);
            // It goes with what is before it, as far as that is known.
            let written = written.and_then(|()| self.settle(None));
            self.active.pop();
            match written {
                Ok(()) => {
                    let doubts = |late: &Late| late.doubt && late.made >= number && late.is_open();
                    let is_doubtful = self.late.iter().any(doubts)
                        || (self.dues.iter()).any(|due| due.rest.doubt && due.made >= number);
                    let is_idle = !kind.is_whole && values.done == start.done;
                    let is_least = is_alone || is_idle;
                    if !is_least && !is_doubtful {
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
                        if (turn + 1..tried.all.len()).all(|turn| is_beaten(rank, turn)) {
                            return Ok(());
                        }
                        best = Some(Best {
                            rank,
                            bytes: self.out.split_off(mark.out),
                            dues: std::mem::take(&mut self.dues),
                            late: self.late.split_off(mark.late),
                            based: self.based,
                            done: values.done,
                            named: self.named.last().cloned(),
                        });
                    }
                }
                Err(Stop::No) => {}
                Err(Stop::Wrong { by, .. }) if by == number => {}
                Err(Stop::Wrong { by, doubt: false }) => {
                    against = Some(against.map_or(by, |one| one.min(by)));
                }
                Err(why) => return Err(why),
            }
            *values = start;
            self.back_to(mark);
            if let (Some(named), Some(last)) = (&named, self.named.last_mut()) {
                last.clone_from(named);
            }
        }
        let Some(best) = best else {
            let none = self.none();
            return Err(against.map_or(none, |by| none.or(by)));
        };
        self.out.extend(best.bytes);
        self.dues = best.dues;
        self.late.extend(best.late);
        self.soon = self.soon.min(self.out.len() + SOON);
        self.based = best.based;
        (values.done, values.form) = (best.done, None);
        if let (Some(named), Some(last)) = (best.named, self.named.last_mut()) {
            *last = named;
        }
        Ok(())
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
        self.spend(1)?;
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
        let mut written = Err(Stop::No);
        for rank in 0.. {
            digits.clear();
            if !worth::digits(&mut digits, is, *base, rank) {
                break;
            }
            written = self.bytes(&digits, how);
            if !matches!(written, Err(Stop::No)) {
                break;
            }
            self.back_to(&mark);
        }
        self.forget(&mark);
        self.digits = digits;
        written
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
                    if let Some(rest) = units.past_run {
                        self.due(rest);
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
                    self.active.push(OVER);
                    self.whole(*block, Values::one(Is::Char(first.into())), &alone)?;
                    self.active.pop();
                    let ahead = Ahead::new(self.program, &self.out, false);
                    let is_not = |one: &Id| ahead.holds(Has::NoField(*one), &alone, start);
                    let is_open = self.dues.iter().any(|due| due.by == OVER)
                        || (self.late.iter()).any(|late| late.by == OVER && late.is_open());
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
        self.due(units.no_more);
        Ok(())
    }

    /// Writes a text as it is, when a piece reads it so.
    fn own(&mut self, own: &Own, text: &[u8]) -> Done {
        self.owed.clear();
        match own.reads(self.program, text, &mut self.owed) {
            Some(true) => {}
            Some(false) => return Err(Stop::No),
            None => return Err(Stop::Unsure),
        }
        let start = self.out.len();
        self.put(text)?;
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
                true => self.dues.push(Due { rest, by, made }),
                false => {
                    self.soon = self.soon.min(self.out.len() + SOON);
                    self.late.push(Late {
                        asks: Asks::Has(rest.has),
                        scope: Rc::clone(&self.alone),
                        at: start + at,
                        by,
                        made,
                        doubt: rest.doubt,
                        seen: 0,
                        held: None,
                    });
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
    late: usize,
    kept: usize,
    made: u32,
    soon: usize,
    based: usize,
    nested: usize,
    named: usize,
}

/// The alternative that was the best until now, and what is so after it.
struct Best {
    rank: (Rank, usize),
    bytes: Vec<u8>,
    dues: Vec<Due>,
    late: Vec<Late>,
    based: usize,
    done: usize,
    named: Option<Vec<usize>>,
}
