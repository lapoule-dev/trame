//! The reference engine: a plan run in plain Rust.
//!
//! It is written to be read against the rules stated in the module above,
//! not to be fast. Generated code is checked against it.

use super::explain::{Reason, Step as Named};
use super::{MAX_DEPTH, MAX_SLOTS, Num, Op, Plan, PlanError};
use std::fmt;

/// The most fields a run holds at once, those of what fails later
/// included: room is asked for when a field starts. A run that needs more
/// is an error, [`Error::TooManyFields`].
pub const MAX_FIELDS: usize = u32::MAX as usize;

/// The bytes of one field. Offsets count from the start of the input.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Span {
    pub start: u64,
    pub end: u64,
    /// Index into [`Plan::fields`].
    pub field: u32,
    /// How many of the spans that follow are inside this one: the fields
    /// that were found while this one was read, however deep. Where a
    /// field starts and ends does not say it: an empty field at the end of
    /// another may be inside it or after it.
    pub inside: u32,
}

/// What a plan found in an input that it matches.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Parsed {
    /// Where the first rule stopped.
    pub end: usize,
    /// The fields, in the order of a walk from the root.
    pub spans: Vec<Span>,
}

impl Parsed {
    /// The way to the field at this place of [`Parsed::spans`]: the fields
    /// that hold it, outermost first, and itself.
    pub fn path(&self, index: usize) -> Vec<Named> {
        let mut path = Vec::new();
        let (mut at, mut nth) = (0, 0);
        while let Some(span) = self.spans.get(at) {
            let after = at + 1 + span.inside as usize;
            if index < after {
                path.push(Named {
                    field: span.field,
                    nth,
                });
                if at == index {
                    break;
                }
                (at, nth) = (at + 1, 0);
            } else {
                (at, nth) = (after, nth + 1);
            }
        }
        path
    }

    /// The last field read: the place, in [`Parsed::spans`], of the field
    /// that holds no other and ends furthest without passing
    /// [`Parsed::end`]; of those that end there, the last in the list.
    /// What is read at a position past that end does not count.
    pub fn last(&self) -> Option<usize> {
        let spans = self.spans.iter().enumerate();
        spans
            .filter(|(_, span)| span.inside == 0 && span.end <= self.end as u64)
            .max_by_key(|(index, span)| (span.end, *index))
            .map(|(index, _)| index)
    }
}

/// Why a plan could not be run to an answer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Error {
    /// The plan itself is wrong.
    Plan(PlanError),
    /// Operations nested more than [`MAX_DEPTH`] deep at run time.
    TooDeep,
    /// More than [`MAX_FIELDS`] fields to record.
    TooManyFields,
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::Plan(error) => write!(f, "{error}"),
            Error::TooDeep => write!(f, "operations nested more than {MAX_DEPTH} deep"),
            Error::TooManyFields => write!(f, "more than {MAX_FIELDS} fields"),
        }
    }
}

impl std::error::Error for Error {}

/// What a run asked of the reference engine, whatever its answer. It is
/// counted, not timed: the same plan over the same input always asks the
/// same.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Work {
    /// Operations evaluated.
    pub ops: u64,
    /// Bytes that runs went over.
    pub bytes: u64,
}

/// Runs a plan over an input. `Ok(None)` means the input does not match.
pub fn run(plan: &Plan, input: &[u8]) -> Result<Option<Parsed>, Error> {
    run_counted(plan, input).0
}

/// As [`run`], and says what the run asked of the engine.
pub fn run_counted(plan: &Plan, input: &[u8]) -> (Result<Option<Parsed>, Error>, Work) {
    run_within(plan, input, MAX_FIELDS)
}

/// As [`run_counted`], recording `room` fields at most.
pub(super) fn run_within(
    plan: &Plan,
    input: &[u8],
    room: usize,
) -> (Result<Option<Parsed>, Error>, Work) {
    let (answer, work, Plain) = run_watched(plan, input, room, Plain);
    (answer, work)
}

/// The one run of a plan, watched or not: a run that is watched does what
/// the plain one does and no other thing, so both give the same answer.
pub(super) fn run_watched<W: Watch>(
    plan: &Plan,
    input: &[u8],
    room: usize,
    watch: W,
) -> (Result<Option<Parsed>, Error>, Work, W) {
    if let Err(error) = plan.check() {
        return (Err(Error::Plan(error)), Work::default(), watch);
    }
    let nesting = plan.rules.iter().map(|rule| rule.body.nesting()).collect();
    let mut machine = Machine {
        plan,
        input,
        spans: Vec::new(),
        room,
        nesting,
        given: [0; MAX_SLOTS],
        work: Work::default(),
        watch,
    };
    let answer = match machine.rule(0, &[], 0, input.len(), 0) {
        Ok(end) => Ok(Some(Parsed {
            end,
            spans: machine.spans,
        })),
        Err(Stop::Fail) => Ok(None),
        Err(Stop::TooDeep) => Err(Error::TooDeep),
        Err(Stop::TooMany) => Err(Error::TooManyFields),
    };
    (answer, machine.work, machine.watch)
}

/// What a run tells as it goes, to whoever wants to say why it did not
/// match. It only listens: nothing it does changes the run.
pub(super) trait Watch {
    /// What is put back when what was tried is given up.
    type Mark: Copy;
    /// What is set aside while an [`Op::At`] runs.
    type Aside;
    fn mark(&self) -> Self::Mark;
    /// What was tried since the mark is given up, and its fields dropped.
    fn back(&mut self, mark: Self::Mark);
    fn enter(&mut self, field: u32);
    fn leave(&mut self, matched: bool);
    /// An operation could not go on at `pos`.
    fn fail(&mut self, pos: usize, why: impl FnOnce() -> Reason);
    /// What fails from here on, until turned off, was meant to.
    fn mute(&mut self, on: bool);
    /// The run goes to read somewhere else.
    fn leap(&mut self) -> Self::Aside;
    /// It comes back.
    fn land(&mut self, aside: Self::Aside, matched: bool);
}

/// No one watches: the plain run.
pub(super) struct Plain;

impl Watch for Plain {
    type Mark = ();
    type Aside = ();
    #[inline(always)]
    fn mark(&self) {}
    #[inline(always)]
    fn back(&mut self, (): ()) {}
    #[inline(always)]
    fn enter(&mut self, _: u32) {}
    #[inline(always)]
    fn leave(&mut self, _: bool) {}
    #[inline(always)]
    fn fail(&mut self, _: usize, _: impl FnOnce() -> Reason) {}
    #[inline(always)]
    fn mute(&mut self, _: bool) {}
    #[inline(always)]
    fn leap(&mut self) {}
    #[inline(always)]
    fn land(&mut self, (): (), _: bool) {}
}

/// Why an operation did not match.
enum Stop {
    /// It does not match here: a choice may try something else.
    Fail,
    /// The whole run is abandoned.
    TooDeep,
    /// The whole run is abandoned: no room for one more field.
    TooMany,
}

type Step = Result<usize, Stop>;
type Slots = [i64; MAX_SLOTS];

/// The first field that an operation reads itself, calls aside.
fn first_field(op: &Op) -> Option<u32> {
    match op {
        Op::Field { field, .. } => Some(*field),
        Op::Seq(items) => items.iter().find_map(first_field),
        Op::Also(body) => first_field(body),
        _ => None,
    }
}

fn bytes_left(wanted: u64, left: u64) -> Reason {
    Reason::Short { wanted, left }
}

fn rounds_left(rounds: u64, left: u64) -> Reason {
    Reason::Rounds { rounds, left }
}

/// Where an operation stands: its position, the end of its view, and how
/// many operations enclose it at run time, calls included.
#[derive(Clone, Copy)]
struct Place {
    pos: usize,
    limit: usize,
    depth: usize,
}

impl Place {
    fn moved(self, pos: usize) -> Place {
        Place { pos, ..self }
    }
}

struct Machine<'a, W> {
    plan: &'a Plan,
    input: &'a [u8],
    spans: Vec<Span>,
    /// How many spans the run may record.
    room: usize,
    /// How deep the operations of each rule nest.
    nesting: Vec<usize>,
    /// What the rule that last matched gives back.
    given: Slots,
    work: Work,
    watch: W,
}

// Each operation that contains others has its own function, kept out of
// line: a frame of the recursion then holds what one operation needs and no
// more, which is what lets MAX_DEPTH be large.
impl<W: Watch> Machine<'_, W> {
    /// Runs a rule whose call stands at depth `depth`.
    fn rule(&mut self, index: usize, args: &[i64], pos: usize, limit: usize, depth: usize) -> Step {
        if depth + self.nesting[index] > MAX_DEPTH {
            return Err(Stop::TooDeep);
        }
        let mut slots = [0; MAX_SLOTS];
        slots[..args.len()].copy_from_slice(args);
        let rule = &self.plan.rules[index];
        let at = Place {
            pos,
            limit,
            depth: depth + 1,
        };
        let end = self.op(&rule.body, &mut slots, at)?;
        self.give(&rule.gives, &slots, at.moved(end));
        Ok(end)
    }

    /// Works out what a rule gives back, where it ended. Out of line, as
    /// [`Machine::keep`] is: the frames of the recursion stay small.
    #[inline(never)]
    fn give(&mut self, gives: &[Num], slots: &Slots, at: Place) {
        for (index, give) in gives.iter().enumerate() {
            self.given[index] = self.num(give, slots, at);
        }
    }

    /// Puts what the rule just called gave back in the slots a call has
    /// for it.
    #[inline(never)]
    fn keep(&self, into: &[Option<usize>], slots: &mut Slots) {
        for (given, into) in self.given.iter().zip(into) {
            if let Some(slot) = into {
                slots[*slot] = *given;
            }
        }
    }

    fn op(&mut self, op: &Op, slots: &mut Slots, at: Place) -> Step {
        self.work.ops += 1;
        let inside = Place {
            depth: at.depth + 1,
            ..at
        };
        match op {
            Op::Seq(items) => self.seq(items, slots, inside),
            Op::Choice(alternatives) => self.choice(alternatives, slots, inside),
            Op::Many { min, body } => self.many(*min, body, slots, inside),
            Op::Times { count, body } => self.times(count, body, slots, inside),
            Op::Sub { len, body } => self.sub(len, body, slots, inside),
            Op::Switch { on, cases, default } => {
                let value = self.num(on, slots, at);
                let case = cases
                    .iter()
                    .find(|case| case.lo <= value && value <= case.hi);
                match case.map(|case| &case.body).or(default.as_deref()) {
                    Some(body) => self.op(body, slots, inside),
                    None => self.fail(at.pos, || Reason::NoCase(value)),
                }
            }
            Op::Ahead(body) => self.ahead(body, slots, inside),
            Op::Not(body) => self.not(body, slots, inside),
            Op::Also(body) => self.also(body, slots, inside),
            Op::At { pos, end, body } => self.at(pos, end, body, slots, inside),
            Op::Call { rule, args, into } => self.call(*rule, args, into, slots, at),
            Op::Field { field, body } => self.field(*field, body, slots, inside),
            leaf => self.leaf(leaf, slots, at),
        }
    }

    /// A failure that starts here, told to whoever watches.
    #[inline(always)]
    fn fail<T>(&mut self, pos: usize, why: impl FnOnce() -> Reason) -> Result<T, Stop> {
        self.watch.fail(pos, why);
        Err(Stop::Fail)
    }

    #[inline(never)]
    fn seq(&mut self, items: &[Op], slots: &mut Slots, at: Place) -> Step {
        let mut pos = at.pos;
        for item in items {
            pos = self.op(item, slots, at.moved(pos))?;
        }
        Ok(pos)
    }

    #[inline(never)]
    fn choice(&mut self, alternatives: &[Op], slots: &mut Slots, at: Place) -> Step {
        let (mark, seen) = (self.spans.len(), self.watch.mark());
        for alternative in alternatives {
            match self.op(alternative, slots, at) {
                Err(Stop::Fail) => {
                    self.spans.truncate(mark);
                    self.watch.back(seen);
                }
                step => return step,
            }
        }
        if alternatives.is_empty() {
            self.watch.fail(at.pos, || Reason::Check);
        }
        Err(Stop::Fail)
    }

    #[inline(never)]
    fn many(&mut self, min: u32, body: &Op, slots: &mut Slots, at: Place) -> Step {
        let (mut pos, mut rounds) = (at.pos, 0u32);
        loop {
            let (mark, seen) = (self.spans.len(), self.watch.mark());
            match self.op(body, slots, at.moved(pos)) {
                Ok(next) if next > pos => pos = next,
                step @ (Ok(_) | Err(Stop::Fail)) => {
                    self.spans.truncate(mark);
                    self.watch.back(seen);
                    // It matched: only the position keeps it from going on.
                    if step.is_ok() {
                        self.watch.fail(pos, || Reason::Stuck);
                    }
                    break;
                }
                Err(stop) => return Err(stop),
            }
            rounds = rounds.saturating_add(1);
        }
        if rounds >= min {
            Ok(pos)
        } else {
            Err(Stop::Fail)
        }
    }

    #[inline(never)]
    fn times(&mut self, count: &Num, body: &Op, slots: &mut Slots, at: Place) -> Step {
        let rounds = self.length(count, slots, at, rounds_left)?;
        let mut pos = at.pos;
        for _ in 0..rounds {
            let next = self.op(body, slots, at.moved(pos))?;
            if next == pos {
                return self.fail(pos, || Reason::Stuck);
            }
            pos = next;
        }
        Ok(pos)
    }

    #[inline(never)]
    fn sub(&mut self, len: &Num, body: &Op, slots: &mut Slots, at: Place) -> Step {
        let end = at.pos + self.length(len, slots, at, bytes_left)?;
        let stopped = self.op(body, slots, Place { limit: end, ..at })?;
        match stopped == end {
            true => Ok(end),
            false => self.fail(stopped, || Reason::Left((end - stopped) as u64)),
        }
    }

    #[inline(never)]
    fn ahead(&mut self, body: &Op, slots: &mut Slots, at: Place) -> Step {
        let (mark, seen) = (self.spans.len(), self.watch.mark());
        self.op(body, slots, at)?;
        self.spans.truncate(mark);
        self.watch.back(seen);
        Ok(at.pos)
    }

    #[inline(never)]
    fn also(&mut self, body: &Op, slots: &mut Slots, at: Place) -> Step {
        self.op(body, slots, at)?;
        Ok(at.pos)
    }

    #[inline(never)]
    fn at(&mut self, pos: &Num, end: &Num, body: &Op, slots: &mut Slots, at: Place) -> Step {
        let place = |value: &Num| usize::try_from(self.num(value, slots, at));
        let places = match (place(pos), place(end)) {
            (Ok(pos), Ok(limit)) if pos <= limit && limit <= self.input.len() => Some((pos, limit)),
            _ => None,
        };
        let aside = self.watch.leap();
        let step = match places {
            Some((pos, limit)) => self.op(body, slots, Place { pos, limit, ..at }),
            None => {
                let (pos, end) = (self.num(pos, slots, at), self.num(end, slots, at));
                self.fail(at.pos, || Reason::Outside {
                    pos,
                    end,
                    field: first_field(body),
                })
            }
        };
        self.watch.land(aside, step.is_ok());
        step?;
        Ok(at.pos)
    }

    #[inline(never)]
    fn not(&mut self, body: &Op, slots: &mut Slots, at: Place) -> Step {
        let (mark, seen) = (self.spans.len(), self.watch.mark());
        self.watch.mute(true);
        let step = self.op(body, slots, at);
        self.watch.mute(false);
        match step {
            Ok(_) => {
                self.spans.truncate(mark);
                self.watch.back(seen);
                self.fail(at.pos, || Reason::Excluded)
            }
            Err(Stop::Fail) => {
                self.spans.truncate(mark);
                self.watch.back(seen);
                Ok(at.pos)
            }
            Err(stop) => Err(stop),
        }
    }

    #[inline(never)]
    fn call(
        &mut self,
        rule: usize,
        args: &[Num],
        into: &[Option<usize>],
        slots: &mut Slots,
        at: Place,
    ) -> Step {
        let mut values = [0; MAX_SLOTS];
        for (value, arg) in values.iter_mut().zip(args) {
            *value = self.num(arg, slots, at);
        }
        let end = self.rule(rule, &values[..args.len()], at.pos, at.limit, at.depth)?;
        self.keep(into, slots);
        Ok(end)
    }

    #[inline(never)]
    fn field(&mut self, field: u32, body: &Op, slots: &mut Slots, at: Place) -> Step {
        let index = self.spans.len();
        if index >= self.room {
            return Err(Stop::TooMany);
        }
        self.spans.push(Span {
            start: at.pos as u64,
            end: at.pos as u64,
            field,
            inside: 0,
        });
        self.watch.enter(field);
        let step = self.op(body, slots, at);
        self.watch.leave(step.is_ok());
        let end = step?;
        // Every span recorded since is one of a field found in the body:
        // those of what failed in it were dropped.
        let inside = self.spans.len() - index - 1;
        self.spans[index].end = end as u64;
        self.spans[index].inside = inside as u32;
        Ok(end)
    }

    /// The operations that contain no other.
    #[inline(never)]
    fn leaf(&mut self, op: &Op, slots: &mut Slots, at: Place) -> Step {
        let Place { pos, limit, .. } = at;
        let left = (limit - pos) as u64;
        let short = |wanted: usize| Reason::Short {
            wanted: wanted as u64,
            left,
        };
        match op {
            Op::Lit(bytes) => {
                let view = &self.input[pos..limit];
                if view.starts_with(bytes) {
                    return Ok(pos + bytes.len());
                }
                self.fail(pos, || match bytes.starts_with(view) {
                    true => short(bytes.len()),
                    false => Reason::NotBytes(bytes.clone()),
                })
            }
            Op::Byte(set) => {
                if pos < limit && set.has(self.input[pos]) {
                    return Ok(pos + 1);
                }
                self.fail(pos, || match pos < limit {
                    true => Reason::NotInSet(*set),
                    false => short(1),
                })
            }
            Op::Run { set, min } => {
                let run = self.input[pos..limit]
                    .iter()
                    .take_while(|&&b| set.has(b))
                    .count();
                self.work.bytes += run as u64;
                if run >= *min as usize {
                    return Ok(pos + run);
                }
                // At the byte that ends the run, or where the view does.
                match pos + run < limit {
                    true => self.fail(pos + run, || Reason::NotInSet(*set)),
                    false => self.fail(pos, || short(*min as usize)),
                }
            }
            Op::Prim { prim, into } => {
                let Some(word) = prim.read(&self.input[pos..limit]) else {
                    return self.fail(pos, || short(prim.size()));
                };
                if let Some(slot) = into {
                    slots[*slot] = word as i64;
                }
                Ok(pos + prim.size())
            }
            Op::Skip(len) => Ok(pos + self.length(len, slots, at, bytes_left)?),
            Op::Let { slot, value } => {
                slots[*slot] = self.num(value, slots, at);
                Ok(pos)
            }
            Op::Check(value) => match self.num(value, slots, at) {
                0 => self.fail(pos, || Reason::Check),
                _ => Ok(pos),
            },
            Op::End => match pos == limit {
                true => Ok(pos),
                false => self.fail(pos, || Reason::Left(left)),
            },
            _ => unreachable!("an operation that contains others is not a leaf"),
        }
    }

    /// A length is good when it is neither negative nor past the view.
    /// `past` says why one that is past it is not: it is a number of bytes,
    /// or a number of rounds, which take a byte each at least.
    fn length(
        &mut self,
        value: &Num,
        slots: &Slots,
        at: Place,
        past: fn(u64, u64) -> Reason,
    ) -> Result<usize, Stop> {
        let value = self.num(value, slots, at);
        let left = at.limit - at.pos;
        match usize::try_from(value) {
            Ok(len) if len <= left => Ok(len),
            _ => self.fail(at.pos, || match u64::try_from(value) {
                Ok(wanted) => past(wanted, left as u64),
                Err(_) => Reason::BadLength(value),
            }),
        }
    }

    fn num(&self, value: &Num, slots: &Slots, at: Place) -> i64 {
        match value {
            Num::Const(value) => *value,
            Num::Slot(slot) => slots[*slot],
            Num::Pos => at.pos as i64,
            Num::Left => (at.limit - at.pos) as i64,
            Num::Peek(ahead) => match self.input[at.pos..at.limit].get(*ahead as usize) {
                Some(byte) => i64::from(*byte),
                None => -1,
            },
            Num::Bin(op, a, b) => op.apply(self.num(a, slots, at), self.num(b, slots, at)),
        }
    }
}
