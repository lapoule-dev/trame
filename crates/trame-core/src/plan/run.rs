//! The reference engine: a plan run in plain Rust.
//!
//! It is written to be read against the rules stated in the module above,
//! not to be fast. Generated code is checked against it.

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
    if let Err(error) = plan.check() {
        return (Err(Error::Plan(error)), Work::default());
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
    (answer, machine.work)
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

struct Machine<'a> {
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
}

// Each operation that contains others has its own function, kept out of
// line: a frame of the recursion then holds what one operation needs and no
// more, which is what lets MAX_DEPTH be large.
impl Machine<'_> {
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
                    None => Err(Stop::Fail),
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
        let mark = self.spans.len();
        for alternative in alternatives {
            match self.op(alternative, slots, at) {
                Err(Stop::Fail) => self.spans.truncate(mark),
                step => return step,
            }
        }
        Err(Stop::Fail)
    }

    #[inline(never)]
    fn many(&mut self, min: u32, body: &Op, slots: &mut Slots, at: Place) -> Step {
        let (mut pos, mut rounds) = (at.pos, 0u32);
        loop {
            let mark = self.spans.len();
            match self.op(body, slots, at.moved(pos)) {
                Ok(next) if next > pos => pos = next,
                Ok(_) | Err(Stop::Fail) => {
                    self.spans.truncate(mark);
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
        let rounds = self.length(count, slots, at)?;
        let mut pos = at.pos;
        for _ in 0..rounds {
            let next = self.op(body, slots, at.moved(pos))?;
            if next == pos {
                return Err(Stop::Fail);
            }
            pos = next;
        }
        Ok(pos)
    }

    #[inline(never)]
    fn sub(&mut self, len: &Num, body: &Op, slots: &mut Slots, at: Place) -> Step {
        let end = at.pos + self.length(len, slots, at)?;
        match self.op(body, slots, Place { limit: end, ..at })? == end {
            true => Ok(end),
            false => Err(Stop::Fail),
        }
    }

    #[inline(never)]
    fn ahead(&mut self, body: &Op, slots: &mut Slots, at: Place) -> Step {
        let mark = self.spans.len();
        self.op(body, slots, at)?;
        self.spans.truncate(mark);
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
        let (Ok(pos), Ok(limit)) = (place(pos), place(end)) else {
            return Err(Stop::Fail);
        };
        if pos > limit || limit > self.input.len() {
            return Err(Stop::Fail);
        }
        self.op(body, slots, Place { pos, limit, ..at })?;
        Ok(at.pos)
    }

    #[inline(never)]
    fn not(&mut self, body: &Op, slots: &mut Slots, at: Place) -> Step {
        let mark = self.spans.len();
        match self.op(body, slots, at) {
            Ok(_) => Err(Stop::Fail),
            Err(Stop::Fail) => {
                self.spans.truncate(mark);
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
        let end = self.op(body, slots, at)?;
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
        let matched = |matches: bool, end: usize| if matches { Ok(end) } else { Err(Stop::Fail) };
        match op {
            Op::Lit(bytes) => matched(self.input[pos..limit].starts_with(bytes), pos + bytes.len()),
            Op::Byte(set) => matched(pos < limit && set.has(self.input[pos]), pos + 1),
            Op::Run { set, min } => {
                let run = self.input[pos..limit]
                    .iter()
                    .take_while(|&&b| set.has(b))
                    .count();
                self.work.bytes += run as u64;
                matched(run >= *min as usize, pos + run)
            }
            Op::Prim { prim, into } => {
                let word = prim.read(&self.input[pos..limit]).ok_or(Stop::Fail)?;
                if let Some(slot) = into {
                    slots[*slot] = word as i64;
                }
                Ok(pos + prim.size())
            }
            Op::Skip(len) => Ok(pos + self.length(len, slots, at)?),
            Op::Let { slot, value } => {
                slots[*slot] = self.num(value, slots, at);
                Ok(pos)
            }
            Op::Check(value) => matched(self.num(value, slots, at) != 0, pos),
            Op::End => matched(pos == limit, pos),
            _ => unreachable!("an operation that contains others is not a leaf"),
        }
    }

    /// A length is good when it is neither negative nor past the view.
    fn length(&self, value: &Num, slots: &Slots, at: Place) -> Result<usize, Stop> {
        match usize::try_from(self.num(value, slots, at)) {
            Ok(len) if len <= at.limit - at.pos => Ok(len),
            _ => Err(Stop::Fail),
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
