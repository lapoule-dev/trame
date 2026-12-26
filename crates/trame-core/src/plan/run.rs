//! The reference engine: a plan run in plain Rust.
//!
//! It is written to be read against the rules stated in the module above,
//! not to be fast. Generated code is checked against it.

use super::explain::{Reason, Step as Named};
use super::function::{Broken, Functions};
use super::reader::Left;
use super::same::{Opened, Same};
use super::stream::{How, Over, Stream, Streams, Typed, bytes_at, most_decoded, stream_at};
use super::{
    Bound, Case, Decoder, LEVEL_SLOTS, MAX_DEPTH, MAX_NESTING, MAX_SLOTS, Make, Num, Op, Plan,
    PlanError, Rule,
};
use std::fmt;

/// The most fields a run holds at once, those of what fails later
/// included: room is asked for when a field starts. A run that needs more
/// is an error, [`Error::TooManyFields`].
pub const MAX_FIELDS: usize = u32::MAX as usize;

/// How many bytes of a run of bytes are one step: a run counts one for each
/// time it goes over that many. What is left of it, a whole run when it is
/// short, counts nothing.
///
/// Going over a byte takes the reference engine about a tenth of what an
/// operation does, and compiled code reads sixteen at once.
pub const RUN_STEP: u64 = 16;

/// The most steps a run may take over an input of `len` bytes when its
/// caller gives no bound of its own. The one place that holds the rule:
/// both engines ask it.
pub fn most_steps(len: usize) -> u64 {
    FREE_STEPS.saturating_add(BYTE_STEPS.saturating_mul(len as u64))
}

/// The steps a run may take however short its input. What is sound may cost
/// more than its length: 400 elements each found by reading again those
/// before it take 160 000 steps for 1 600 bytes. A run that gives up after
/// this many has taken milliseconds.
const FREE_STEPS: u64 = 1 << 18;

/// The steps a run may take for each byte of its input.
///
/// Of the 201 files of the corpus that are read, the one that takes the most
/// for its size, a program for the 6502 where nearly every byte is an
/// instruction, takes 1.83 for each byte. This is about nine times that. It
/// is kept low because it is also what a run that explodes costs before it
/// gives up, in time and in the fields it holds.
const BYTE_STEPS: u64 = 16;

/// The bytes of one field, from an address to another: in the input, or in
/// a stream the run decoded.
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
    /// another may be inside it or after it. While it is being read it is
    /// [`Span::OPEN`].
    pub inside: u32,
}

impl Span {
    /// What [`Span::inside`] is for a field that is still being read, whose
    /// end is not known. No other has as much: a run records [`MAX_FIELDS`]
    /// fields at most, those that hold others included.
    pub const OPEN: u32 = u32::MAX;

    /// Whether the field is still being read.
    pub fn is_open(&self) -> bool {
        self.inside == Span::OPEN
    }

    /// The place after the last field inside this one, which is at the place
    /// `index`, when what holds it ends at `limit`. One that is still being
    /// read holds all that was recorded since.
    pub(crate) fn after(&self, index: usize, limit: usize) -> usize {
        match self.is_open() {
            true => limit,
            false => (index + 1).saturating_add(self.inside as usize),
        }
    }
}

const _: () = assert!(MAX_FIELDS <= Span::OPEN as usize);

/// What a plan found in an input that it matches.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Parsed {
    /// Where the first rule stopped.
    pub end: usize,
    /// The fields, in the order of a walk from the root.
    pub spans: Vec<Span>,
    /// The streams the run decoded or made, in the order of their
    /// addresses.
    pub streams: Vec<Stream>,
}

/// What a run recorded: all of it, or what there is of it while it goes on.
#[derive(Clone, Copy, Debug)]
pub struct Recorded<'a> {
    /// As [`Parsed::spans`].
    pub spans: &'a [Span],
    /// As [`Parsed::streams`].
    pub streams: &'a [Stream],
}

impl<'a> Recorded<'a> {
    /// As [`Parsed::bytes`].
    pub fn bytes(&self, input: &'a [u8], span: &Span) -> Option<&'a [u8]> {
        bytes_at(input, self.streams, span.start, span.end)
    }
}

impl Parsed {
    /// What the run recorded.
    pub fn recorded(&self) -> Recorded<'_> {
        Recorded {
            spans: &self.spans,
            streams: &self.streams,
        }
    }

    /// The bytes of a field found in `input`: those of the input, or of
    /// the stream the field is in. Nothing for a span that no run gives.
    pub fn bytes<'a>(&'a self, input: &'a [u8], span: &Span) -> Option<&'a [u8]> {
        bytes_at(input, &self.streams, span.start, span.end)
    }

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
    /// that holds no other and ends furthest in the input
    /// ([`Parsed::end_of`]) without passing [`Parsed::end`]; of those that
    /// end there, the last in the list. What is read at a position past
    /// that end does not count.
    pub fn last(&self) -> Option<usize> {
        let leaves = (0..self.spans.len()).filter(|index| self.spans[*index].inside == 0);
        let ends = leaves.map(|index| (self.end_of(index), index));
        let read = ends.filter(|(end, _)| *end <= self.end as u64);
        read.max().map(|(_, index)| index)
    }

    /// Where in the input the field at this place of [`Parsed::spans`]
    /// ends. A field found in decoded bytes ends where the bytes they were
    /// decoded from end. One found in bytes that were made ends nowhere in
    /// the input: what is given is its end among those, past the input.
    pub fn end_of(&self, index: usize) -> u64 {
        let mut end = self.spans[index].end;
        // A stream is decoded from bytes that come before it.
        while let Some(stream) = stream_at(&self.streams, end)
            && !stream.is_made()
        {
            end = stream.read.end;
        }
        end
    }
}

/// Why a plan could not be run to an answer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Error {
    /// The plan itself is wrong.
    Plan(PlanError),
    /// Operations nested more than [`MAX_DEPTH`] deep at run time, counted
    /// as [`Rule::depth`](super::Rule::depth) counts each rule.
    TooDeep,
    /// More than [`MAX_FIELDS`] fields to record.
    TooManyFields,
    /// The run was to take more than its bound, `most`, in steps.
    TooManySteps { most: u64 },
    /// The streams of the run were to hold more than their bound, `most`,
    /// in bytes.
    TooMuchDecoded { most: u64 },
    /// The run came to a function that it was not given, or that panicked.
    Function(Broken),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::Plan(error) => write!(f, "{error}"),
            Error::TooDeep => write!(f, "operations nested more than {MAX_DEPTH} deep"),
            Error::TooManyFields => write!(f, "more than {MAX_FIELDS} fields"),
            Error::TooManySteps { most } => write!(f, "more than {most} steps"),
            Error::TooMuchDecoded { most } => write!(f, "more than {most} bytes decoded"),
            Error::Function(broken) => write!(f, "{broken}"),
        }
    }
}

impl std::error::Error for Error {}

/// What a run asked of the reference engine, whatever its answer. It is
/// counted, not timed: the same plan over the same input always asks the
/// same.
///
/// These are the operations of this engine, which tell how long it takes.
/// What bounds a run is counted apart, in steps that both engines take: see
/// the module above.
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
    let (answer, work, _) = run_bounded(plan, input, most_steps(input.len()));
    (answer, work)
}

/// As [`run_counted`], taking `most` steps at most in place of what
/// [`most_steps`] says. The last number is how many steps the run took: all
/// it had, when it gives up for want of one more.
pub fn run_bounded(
    plan: &Plan,
    input: &[u8],
    most: u64,
) -> (Result<Option<Parsed>, Error>, Work, u64) {
    run_with(plan, input, most, &Functions::new())
}

/// As [`run_bounded`], with the functions that the plan names: a run that
/// comes to one that is not there ends with [`Error::Function`].
pub fn run_with(
    plan: &Plan,
    input: &[u8],
    most: u64,
    functions: &Functions,
) -> (Result<Option<Parsed>, Error>, Work, u64) {
    let bounds = Bounds {
        steps: most,
        functions,
        ..Bounds::usual(input)
    };
    let ran = run_watched(plan, input, bounds, Plain);
    (ran.answer, ran.work, ran.steps)
}

/// A plan that was checked, for whoever runs it more than once: each other
/// way to run a plan checks it first, whatever the input.
#[derive(Clone, Debug)]
pub struct Ready {
    plan: Plan,
    depths: Vec<usize>,
}

impl Ready {
    pub fn new(plan: Plan) -> Result<Ready, PlanError> {
        let depths = plan.depths()?;
        Ok(Ready { plan, depths })
    }

    pub fn plan(&self) -> &Plan {
        &self.plan
    }

    /// As [`run_with`].
    pub fn run_with(
        &self,
        input: &[u8],
        most: u64,
        functions: &Functions,
    ) -> (Result<Option<Parsed>, Error>, Work, u64) {
        let bounds = Bounds {
            steps: most,
            functions,
            ..Bounds::usual(input)
        };
        let ran = run_ready(self.ready(), input, bounds, Plain);
        (ran.answer, ran.work, ran.steps)
    }

    fn ready(&self) -> (&Plan, &[usize]) {
        (&self.plan, &self.depths)
    }

    /// Runs the plan inside another run, for what reads a type with a plan
    /// of its own ([`Reader::read_within`](super::Reader::read_within)): it
    /// takes the steps it needs from those that are `left`, and nests no
    /// deeper than the levels that are.
    pub fn run_inside(
        &self,
        input: &[u8],
        functions: &Functions,
        left: &mut Left,
    ) -> (Result<Option<Parsed>, Error>, Work) {
        let ran = self.watched_inside(input, functions, left, Plain);
        (ran.answer, ran.work)
    }

    pub(super) fn watched_inside<W: Watch>(
        &self,
        input: &[u8],
        functions: &Functions,
        left: &mut Left,
        watch: W,
    ) -> Ran<W> {
        let bounds = Bounds {
            steps: left.steps,
            inside: true,
            functions,
            depth: MAX_DEPTH.saturating_sub(left.levels),
            ..Bounds::usual(input)
        };
        let ran = run_ready(self.ready(), input, bounds, watch);
        left.steps -= ran.steps;
        ran
    }
}

/// What a run may not pass, and the functions it may call.
#[derive(Clone, Copy)]
pub(super) struct Bounds<'a> {
    /// Fields recorded at once.
    pub fields: usize,
    pub steps: u64,
    /// Bytes that the streams hold, all together.
    pub decoded: u64,
    /// How deep it is where it starts: inside another run, as deep as that
    /// one is.
    pub depth: usize,
    /// Whether it is inside another run: what it tries then has no steps of
    /// its own.
    pub inside: bool,
    pub functions: &'a Functions,
}

impl Bounds<'_> {
    /// Those of a run whose caller gives none, which has no function.
    pub fn usual(input: &[u8]) -> Bounds<'static> {
        static NONE: Functions = Functions::new();
        Bounds {
            fields: MAX_FIELDS,
            steps: most_steps(input.len()),
            decoded: most_decoded(input.len()),
            depth: 0,
            inside: false,
            functions: &NONE,
        }
    }
}

/// How a run ended.
pub(super) struct Ran<W> {
    pub answer: Result<Option<Parsed>, Error>,
    pub work: Work,
    pub steps: u64,
    pub watch: W,
    /// The streams of a run that did not match, which no answer holds.
    pub streams: Vec<Stream>,
}

/// Checks a plan, then runs it.
pub(super) fn run_watched<W: Watch>(
    plan: &Plan,
    input: &[u8],
    bounds: Bounds<'_>,
    watch: W,
) -> Ran<W> {
    match plan.depths() {
        Ok(depths) => run_ready((plan, &depths), input, bounds, watch),
        Err(error) => Ran {
            answer: Err(Error::Plan(error)),
            work: Work::default(),
            steps: 0,
            watch,
            streams: Vec::new(),
        },
    }
}

/// The one run of a plan that was checked, with the depth of each of its
/// rules, watched or not: a run that is watched does what the plain one does
/// and no other thing, so both give the same answer.
fn run_ready<W: Watch>(
    (plan, depths): (&Plan, &[usize]),
    input: &[u8],
    bounds: Bounds<'_>,
    watch: W,
) -> Ran<W> {
    // Room for what the rule that gives the most gives back.
    let most_given = plan.rules.iter().map(|rule| rule.gives.len()).max();
    let mut machine = Machine {
        plan,
        input,
        spans: Vec::new(),
        room: bounds.fields,
        left: bounds.steps,
        apart: bounds.steps,
        trying: bounds.inside,
        opened: Opened::default(),
        depths,
        moves: None,
        given: vec![0; most_given.unwrap_or(0)],
        work: Work::default(),
        watch,
        streams: Streams::new(input.len(), bounds.decoded),
        functions: bounds.functions,
        broken: None,
        here: Here {
            stream: None,
            start: 0,
            end: input.len(),
        },
    };
    // No rule alone goes deeper than a run may: the first one is refused
    // only inside another run.
    const { assert!(MAX_SLOTS / LEVEL_SLOTS + MAX_NESTING <= MAX_DEPTH) };
    let (first, end, depth) = (&plan.rules[0], input.len(), bounds.depth);
    let step = match first.slots {
        _ if depth + depths[0] > MAX_DEPTH => Err(Stop::TooDeep),
        ..=LEVEL_SLOTS => machine.rule::<false, Few>(first, &mut [0; LEVEL_SLOTS], 0, end, depth),
        slots => machine.rule::<false, [i64]>(first, &mut vec![0; slots], 0, end, depth),
    };
    let mut streams = machine.streams.into_list();
    let broken = machine.broken.map(Error::Function);
    let answer = match step {
        Ok(end) => Ok(Some(Parsed {
            end,
            spans: machine.spans,
            streams: std::mem::take(&mut streams),
        })),
        Err(Stop::Fail) => Ok(None),
        Err(Stop::TooDeep) => Err(Error::TooDeep),
        Err(Stop::TooMany) => Err(Error::TooManyFields),
        Err(Stop::TooLong) => Err(Error::TooManySteps { most: bounds.steps }),
        Err(Stop::TooMuch) => Err(Error::TooMuchDecoded {
            most: bounds.decoded,
        }),
        // It is kept where the run is abandoned so, and nowhere else.
        Err(Stop::Broken) => broken.map_or(Ok(None), Err),
    };
    Ran {
        answer,
        work: machine.work,
        // Those of what was tried, and the others: a run that ends inside an
        // `Op::Tried` has turned from the ones to the others.
        steps: (bounds.steps - machine.left) + (bounds.steps - machine.apart),
        watch: machine.watch,
        streams,
    }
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
    /// The whole run is abandoned, as for each that follows, unless what
    /// came to it is tried and it is a [`Bound`].
    TooDeep,
    /// The whole run is abandoned: no room for one more field.
    TooMany,
    /// The whole run is abandoned: it has no step left.
    TooLong,
    /// The whole run is abandoned: its streams would hold too much.
    TooMuch,
    /// The whole run is abandoned: a function ended it, as
    /// [`Machine::broken`] says.
    Broken,
}

impl Stop {
    /// The bound of the run that was to be passed, of those that an
    /// [`Op::Tried`] goes on past. `broken` is the function that ended the
    /// run, if one did.
    fn bound(&self, broken: Option<&Broken>) -> Option<Bound> {
        match self {
            Stop::TooDeep => Some(Bound::Depth),
            Stop::TooLong => Some(Bound::Steps),
            Stop::TooMuch => Some(Bound::Decoded),
            Stop::Broken => broken.is_some_and(Broken::gave_up).then_some(Bound::Reader),
            Stop::Fail | Stop::TooMany => None,
        }
    }
}

type Step = Result<usize, Stop>;

/// The slots of a rule being run. A rule that has [`LEVEL_SLOTS`] of them at
/// most, as nearly every rule does, has them on the stack, in an array of
/// that size ([`Few`]); any other has as many as it says, outside the stack
/// (`[i64]`). The engine is compiled for each, so that the first costs what
/// an array of known size costs, whatever the second allows.
trait Slots: std::ops::IndexMut<usize, Output = i64> {
    /// The levels of depth these slots count for:
    /// [`Rule::levels`](super::Rule::levels).
    fn levels(&self) -> usize;
}

/// The slots of a rule that has few.
type Few = [i64; LEVEL_SLOTS];

impl Slots for Few {
    #[inline(always)]
    fn levels(&self) -> usize {
        0
    }
}

impl Slots for [i64] {
    fn levels(&self) -> usize {
        super::levels(self.len())
    }
}

/// The first field that an operation reads itself, calls aside.
fn first_field(op: &Op) -> Option<u32> {
    match op {
        Op::Field { field, .. } => Some(*field),
        Op::Seq(items) => items.iter().find_map(first_field),
        Op::Also(body) => first_field(body),
        _ => None,
    }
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

/// The stream being read: which one, the input when none, and the
/// addresses of its first byte and of its end.
#[derive(Clone, Copy)]
struct Here {
    stream: Option<usize>,
    start: usize,
    end: usize,
}

/// The bytes from an address to another of the stream being read.
#[inline(always)]
fn view<'a>(
    input: &'a [u8],
    streams: &'a Streams,
    here: Here,
    pos: usize,
    limit: usize,
) -> &'a [u8] {
    match here.stream {
        None => &input[pos..limit],
        Some(index) => &streams.get(index).bytes[pos - here.start..limit - here.start],
    }
}

struct Machine<'a, W> {
    plan: &'a Plan,
    input: &'a [u8],
    spans: Vec<Span>,
    /// How many spans the run may record.
    room: usize,
    /// How many steps the run may still take where it is.
    left: u64,
    /// How many it may take elsewhere: in what is tried, or while that is
    /// tried in what is not.
    apart: u64,
    /// Whether it is in an [`Op::Tried`], or in a run inside another.
    trying: bool,
    /// What is being read by the rules that say so.
    opened: Opened,
    /// How deep each rule goes: [`Rule::depth`](super::Rule::depth).
    depths: &'a [usize],
    /// Which rules cannot match without moving, once it was asked.
    moves: Option<Vec<bool>>,
    /// What the rule that last matched gives back: room for as many
    /// numbers as the rule of the plan that gives the most.
    given: Vec<i64>,
    work: Work,
    watch: W,
    streams: Streams,
    functions: &'a Functions,
    /// The function that ended the run, and how.
    broken: Option<Broken>,
    here: Here,
}

// Each operation that contains others has its own function, kept out of
// line: a frame of the recursion then holds what one operation needs and no
// more, which is what lets MAX_DEPTH be large.
//
// Each is compiled twice, by `S`: for what is read in the input, where
// nothing asks which stream is being read, and for what is read in a
// stream of the run. A plan that decodes nothing runs the first
// alone: the bytes it reads are those of the input, as they always were.
//
// And twice again, by `F`: for a rule whose slots are few and on the stack,
// and for one that has more. A plan whose rules all have few runs the first
// alone.
impl<W: Watch> Machine<'_, W> {
    /// Runs a rule whose call stands at depth `depth`, and found there that
    /// the rule goes no deeper than a run may. Its slots hold the arguments
    /// of the call, then zeros: they are made by the call, so that the stack
    /// holds them once for each rule being run.
    fn rule<const S: bool, F: Slots + ?Sized>(
        &mut self,
        rule: &Rule,
        slots: &mut F,
        pos: usize,
        limit: usize,
        depth: usize,
    ) -> Step {
        self.step(1)?;
        // The operations of a rule stand below the levels of its slots.
        let at = Place {
            pos,
            limit,
            depth: depth + slots.levels() + 1,
        };
        // One that says what it reads says so here, for as long as its body
        // runs: that is no level of depth, so it has no frame of its own.
        let body = match &rule.body {
            Op::Open {
                rule,
                numbers,
                body,
            } => {
                self.open::<S, F>((*rule, numbers), slots, at);
                body
            }
            body => body,
        };
        let step = self.op::<S, F>(body, slots, at);
        if let Op::Open { .. } = rule.body {
            self.opened.close();
        }
        let end = step?;
        self.give::<S, F>(&rule.gives, slots, at.moved(end));
        Ok(end)
    }

    /// Takes `count` steps, or what is left when there are fewer, and then
    /// gives up.
    #[inline(always)]
    fn step(&mut self, count: u64) -> Result<(), Stop> {
        let enough = count <= self.left;
        self.left -= count.min(self.left);
        match enough {
            true => Ok(()),
            false => Err(Stop::TooLong),
        }
    }

    /// Works out what a rule gives back, where it ended. Out of line, as
    /// [`Machine::keep`] is: the frames of the recursion stay small.
    #[inline(never)]
    fn give<const S: bool, F: Slots + ?Sized>(&mut self, gives: &[Num], slots: &F, at: Place) {
        for (index, give) in gives.iter().enumerate() {
            self.given[index] = self.num::<S, F>(give, slots, at);
        }
    }

    /// Puts what the rule just called gave back in the slots a call has
    /// for it.
    #[inline(never)]
    fn keep<F: Slots + ?Sized>(&self, into: &[Option<usize>], slots: &mut F) {
        for (given, into) in self.given.iter().zip(into) {
            if let Some(slot) = into {
                slots[*slot] = *given;
            }
        }
    }

    fn op<const S: bool, F: Slots + ?Sized>(&mut self, op: &Op, slots: &mut F, at: Place) -> Step {
        self.work.ops += 1;
        let inside = Place {
            depth: at.depth + 1,
            ..at
        };
        match op {
            Op::Seq(items) => self.seq::<S, F>(items, slots, inside),
            Op::Choice(alternatives) => self.choice::<S, F>(alternatives, slots, inside),
            Op::Tried { ways, past } => self.tried::<S, F>(ways, past, slots, inside),
            Op::Many { min, body } => self.many::<S, F>(*min, body, slots, inside),
            Op::Times { count, body } => self.times::<S, F>(count, body, slots, inside),
            Op::While { more, body } => self.as_long_as::<S, F>(more, body, slots, inside),
            Op::Sub { len, body } => self.sub::<S, F>(len, body, slots, inside),
            Op::Switch { on, cases, default } => {
                self.switch::<S, F>(on, cases, default.as_deref(), slots, inside)
            }
            Op::Ahead(body) => self.ahead::<S, F>(body, slots, inside),
            Op::Not(body) => self.not::<S, F>(body, slots, inside),
            Op::Also(body) => self.also::<S, F>(body, slots, inside),
            Op::At { pos, end, body } => self.at::<S, F>(pos, end, body, slots, inside),
            Op::Decode { decoder, body } => self.decode::<S, F>(decoder, body, slots, inside),
            Op::Call { rule, args, into } => self.call::<S, F>(*rule, args, into, slots, at),
            Op::Field { field, body } => self.field::<S, F>(*field, body, slots, inside),
            leaf => self.leaf::<S, F>(leaf, slots, at),
        }
    }

    /// A failure that starts here, told to whoever watches.
    #[inline(always)]
    fn fail<T>(&mut self, pos: usize, why: impl FnOnce() -> Reason) -> Result<T, Stop> {
        self.watch.fail(pos, why);
        Err(Stop::Fail)
    }

    #[inline(never)]
    fn seq<const S: bool, F: Slots + ?Sized>(
        &mut self,
        items: &[Op],
        slots: &mut F,
        at: Place,
    ) -> Step {
        let mut pos = at.pos;
        for item in items {
            pos = self.op::<S, F>(item, slots, at.moved(pos))?;
        }
        Ok(pos)
    }

    #[inline(never)]
    fn choice<const S: bool, F: Slots + ?Sized>(
        &mut self,
        alternatives: &[Op],
        slots: &mut F,
        at: Place,
    ) -> Step {
        let (mark, seen) = (self.spans.len(), self.watch.mark());
        for alternative in alternatives {
            match self.op::<S, F>(alternative, slots, at) {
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

    /// As [`Machine::choice`], until one of the ways passes a bound of the
    /// run: the operation for it is then run in place of them.
    #[inline(never)]
    fn tried<const S: bool, F: Slots + ?Sized>(
        &mut self,
        ways: &[Op],
        past: &[Op; 4],
        slots: &mut F,
        at: Place,
    ) -> Step {
        let (mark, seen) = (self.spans.len(), self.watch.mark());
        let outermost = !self.trying;
        if outermost {
            self.turn(true);
        }
        if ways.is_empty() {
            self.watch.fail(at.pos, || Reason::Check);
        }
        let (mut step, mut left) = (Err(Stop::Fail), ways.iter());
        while matches!(step, Err(Stop::Fail))
            && let Some(op) = left.next()
        {
            step = self.op::<S, F>(op, slots, at);
            // Of what stopped here, nothing stays but the slots.
            if let Err(stop) = &step {
                let bound = stop.bound(self.broken.as_ref());
                self.spans.truncate(mark);
                self.watch.back(seen);
                if let Some(bound) = bound {
                    step = self.op::<S, F>(bound.of(past), slots, at);
                    break;
                }
            }
        }
        if outermost {
            self.turn(false);
        }
        step
    }

    /// Turns to the steps and to the room for streams of what is tried, or
    /// back to those of what is not.
    fn turn(&mut self, trying: bool) {
        std::mem::swap(&mut self.left, &mut self.apart);
        self.streams.turn(trying);
        self.trying = trying;
    }

    /// What `rule` does here with these numbers is being read from here on.
    #[inline(never)]
    fn open<const S: bool, F: Slots + ?Sized>(
        &mut self,
        same: (usize, &[Num]),
        slots: &F,
        at: Place,
    ) {
        let fields = self.spans.len() as u64;
        self.with_same::<S, F, _>(same, slots, at, |machine, same| {
            machine.opened.open(same, fields);
        });
    }

    /// One that finds nothing is no reason why a file does not match: what
    /// is read in its place says so.
    #[inline(never)]
    fn again<const S: bool, F: Slots + ?Sized>(
        &mut self,
        same: (usize, &[Num]),
        into: usize,
        slots: &mut F,
        at: Place,
    ) -> Step {
        let find = |machine: &mut Self, same: Same<'_>| machine.opened.find(same);
        let (steps, found) = self.with_same::<S, F, _>(same, slots, at, find);
        self.step(steps)?;
        slots[into] = found.ok_or(Stop::Fail)? as i64;
        Ok(at.pos)
    }

    /// What `rule` reads here with these numbers. Out of line, as
    /// [`Machine::give`] is.
    #[inline(never)]
    fn with_same<const S: bool, F: Slots + ?Sized, T>(
        &mut self,
        (rule, numbers): (usize, &[Num]),
        slots: &F,
        at: Place,
        then: impl FnOnce(&mut Self, Same<'_>) -> T,
    ) -> T {
        let num = |number: &Num| self.num::<S, F>(number, slots, at);
        let numbers: Vec<i64> = numbers.iter().map(num).collect();
        let same = Same {
            rule: rule as u64,
            pos: at.pos as u64,
            limit: at.limit as u64,
            numbers: &numbers,
        };
        then(self, same)
    }

    #[inline(never)]
    fn switch<const S: bool, F: Slots + ?Sized>(
        &mut self,
        on: &Num,
        cases: &[Case],
        default: Option<&Op>,
        slots: &mut F,
        at: Place,
    ) -> Step {
        let value = self.num::<S, F>(on, slots, at);
        let case = cases
            .iter()
            .find(|case| case.lo <= value && value <= case.hi);
        match case.map(|case| &case.body).or(default) {
            Some(body) => self.op::<S, F>(body, slots, at),
            None => self.fail(at.pos, || Reason::NoCase(value)),
        }
    }

    #[inline(never)]
    fn many<const S: bool, F: Slots + ?Sized>(
        &mut self,
        min: u32,
        body: &Op,
        slots: &mut F,
        at: Place,
    ) -> Step {
        let (mut pos, mut rounds) = (at.pos, 0u32);
        loop {
            self.step(1)?;
            let (mark, seen) = (self.spans.len(), self.watch.mark());
            match self.op::<S, F>(body, slots, at.moved(pos)) {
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
    fn times<const S: bool, F: Slots + ?Sized>(
        &mut self,
        count: &Num,
        body: &Op,
        slots: &mut F,
        at: Place,
    ) -> Step {
        let rounds = self.rounds::<S, F>(count, body, slots, at)?;
        let mut pos = at.pos;
        for _ in 0..rounds {
            self.step(1)?;
            pos = self.op::<S, F>(body, slots, at.moved(pos))?;
        }
        Ok(pos)
    }

    #[inline(never)]
    fn as_long_as<const S: bool, F: Slots + ?Sized>(
        &mut self,
        more: &Num,
        body: &Op,
        slots: &mut F,
        at: Place,
    ) -> Step {
        let mut pos = at.pos;
        while self.num::<S, F>(more, slots, at.moved(pos)) != 0 {
            self.step(1)?;
            pos = self.op::<S, F>(body, slots, at.moved(pos))?;
        }
        Ok(pos)
    }

    /// How many rounds a repetition is given. A number that is negative
    /// fails, and so does one larger than what is left of the view when a
    /// round takes a byte at least.
    #[inline(never)]
    fn rounds<const S: bool, F: Slots + ?Sized>(
        &mut self,
        count: &Num,
        body: &Op,
        slots: &F,
        at: Place,
    ) -> Result<u64, Stop> {
        let count = self.num::<S, F>(count, slots, at);
        let left = (at.limit - at.pos) as u64;
        let Ok(rounds) = u64::try_from(count) else {
            return self.fail(at.pos, || Reason::BadLength(count));
        };
        if rounds > left {
            let plan = self.plan;
            let moves = self.moves.get_or_insert_with(|| plan.moves());
            if body.moves(moves) {
                return self.fail(at.pos, || Reason::Rounds { rounds, left });
            }
        }
        Ok(rounds)
    }

    #[inline(never)]
    fn sub<const S: bool, F: Slots + ?Sized>(
        &mut self,
        len: &Num,
        body: &Op,
        slots: &mut F,
        at: Place,
    ) -> Step {
        let end = at.pos + self.length::<S, F>(len, slots, at)?;
        let stopped = self.op::<S, F>(body, slots, Place { limit: end, ..at })?;
        match stopped == end {
            true => Ok(end),
            false => self.fail(stopped, || Reason::Left((end - stopped) as u64)),
        }
    }

    #[inline(never)]
    fn ahead<const S: bool, F: Slots + ?Sized>(
        &mut self,
        body: &Op,
        slots: &mut F,
        at: Place,
    ) -> Step {
        let (mark, seen) = (self.spans.len(), self.watch.mark());
        self.op::<S, F>(body, slots, at)?;
        self.spans.truncate(mark);
        self.watch.back(seen);
        Ok(at.pos)
    }

    #[inline(never)]
    fn also<const S: bool, F: Slots + ?Sized>(
        &mut self,
        body: &Op,
        slots: &mut F,
        at: Place,
    ) -> Step {
        self.op::<S, F>(body, slots, at)?;
        Ok(at.pos)
    }

    #[inline(never)]
    fn at<const S: bool, F: Slots + ?Sized>(
        &mut self,
        pos: &Num,
        end: &Num,
        body: &Op,
        slots: &mut F,
        at: Place,
    ) -> Step {
        let (pos, end) = (
            self.num::<S, F>(pos, slots, at),
            self.num::<S, F>(end, slots, at),
        );
        let (start, last) = match S {
            true => (self.here.start, self.here.end),
            false => (0, self.input.len()),
        };
        // Past the end there is nothing left, as there is at the end.
        let from = pos.min(end);
        // In the stream being read, as nearly every place is.
        let place = |value: i64| usize::try_from(value).ok();
        let near = place(from).zip(place(end));
        let near = near.filter(|(pos, limit)| start <= *pos && pos <= limit && *limit <= last);
        let aside = self.watch.leap();
        let step = match near {
            Some((pos, limit)) => self.op::<S, F>(body, slots, Place { pos, limit, ..at }),
            None => match self.elsewhere(from, end) {
                Ok(there) => {
                    let outer = std::mem::replace(&mut self.here, there);
                    let view = Place {
                        pos: from as usize,
                        limit: end as usize,
                        ..at
                    };
                    let step = match there.stream {
                        None => self.op::<false, F>(body, slots, view),
                        Some(_) => self.op::<true, F>(body, slots, view),
                    };
                    self.here = outer;
                    step
                }
                Err(other) => self.outside(at.pos, (pos, end), other, body),
            },
        };
        let step = match step {
            // What was asked for past the end is told as it was asked for.
            Err(Stop::Fail) if from < pos => {
                self.watch.leap();
                let other = self.elsewhere(pos, end).err().flatten();
                self.outside(at.pos, (pos, end), other, body)
            }
            step => step,
        };
        self.watch.land(aside, step.is_ok());
        step?;
        Ok(at.pos)
    }

    /// Fails at `at`: two addresses, in this order, are of no stream of the
    /// run. `other` is what [`Machine::elsewhere`] gives for them.
    #[inline(never)]
    fn outside<T>(
        &mut self,
        at: usize,
        (pos, end): (i64, i64),
        other: Option<Here>,
        body: &Op,
    ) -> Result<T, Stop> {
        let kept = other.and_then(|other| other.stream);
        let made = kept.is_some_and(|index| self.streams.get(index).is_made());
        self.fail(at, || {
            let field = first_field(body);
            match other {
                None => Reason::Outside { pos, end, field },
                Some(other) => Reason::OutsideAnother {
                    pos,
                    end,
                    stream: other.start as u64..other.end as u64,
                    made,
                    field,
                },
            }
        })
    }

    /// The stream that two addresses are both of, in this order: any
    /// stream of the run, the input included. When there is none, the one
    /// that the second is of, unless it is the one being read. Out of
    /// line: a plan that decodes nothing asks it only for a place that is
    /// not one.
    #[inline(never)]
    fn elsewhere(&self, pos: i64, end: i64) -> Result<Here, Option<Here>> {
        let around = |pos: i64| {
            let around = self.streams.around(self.input, pos, end)?;
            let start = around.start as usize;
            Some(Here {
                stream: around.stream,
                start,
                end: start + around.bytes.len(),
            })
        };
        around(pos).ok_or_else(|| around(end).filter(|other| other.stream != self.here.stream))
    }

    #[inline(never)]
    fn decode<const S: bool, F: Slots + ?Sized>(
        &mut self,
        decoder: &Decoder,
        body: &Op,
        slots: &mut F,
        at: Place,
    ) -> Step {
        let index = self.stream::<S, F>(decoder, body, slots, at)?;
        let (pos, limit) = (at.pos as u64, at.limit as u64);
        let stream = self.streams.get(index);
        let (start, len) = (stream.start as usize, stream.bytes.len());
        // What follows a type is read after what the type read.
        let after = match decoder {
            Decoder::Type { .. } => stream.read.end,
            _ => limit,
        };
        self.work.bytes += (after - pos) + len as u64;
        let inner = Here {
            stream: Some(index),
            start,
            end: start + len,
        };
        let outer = std::mem::replace(&mut self.here, inner);
        // As for `Op::At`: a place in the stream says nothing of how far
        // the run went.
        let aside = self.watch.leap();
        let view = Place {
            pos: start,
            limit: inner.end,
            ..at
        };
        let step = match self.op::<true, F>(body, slots, view) {
            Ok(stopped) if stopped != inner.end => {
                self.fail(stopped, || Reason::Left((inner.end - stopped) as u64))
            }
            step => step,
        };
        self.watch.land(aside, step.is_ok());
        self.here = outer;
        step?;
        Ok(after as usize)
    }

    /// Decodes a view into a new stream and gives its place in the list.
    /// Out of line, as [`Machine::give`] is: the frame of
    /// [`Machine::decode`] holds nothing of this while its body runs.
    #[inline(never)]
    fn stream<const S: bool, F: Slots + ?Sized>(
        &mut self,
        decoder: &Decoder,
        body: &Op,
        slots: &F,
        at: Place,
    ) -> Step {
        let num = |value: &Num| self.num::<S, F>(value, slots, at);
        let levels = MAX_DEPTH.saturating_sub(at.depth);
        let args: Vec<_>;
        let how = match decoder {
            Decoder::Xor(key) => How::Xor(num(key)),
            Decoder::XorBytes(key) => How::Key(key),
            Decoder::XorAt { pos, len } => How::KeyAt {
                pos: num(pos),
                len: num(len),
            },
            Decoder::Rotate(by) => How::Rotate(num(by)),
            Decoder::Codec(codec) => How::Codec(*codec),
            Decoder::Layer(number) => How::Layer(num(number)),
            Decoder::Function { name, args: given } => {
                args = given.iter().map(|arg| arg.worked_out(num)).collect();
                How::Function {
                    functions: self.functions,
                    name,
                    args: &args,
                    spans: &self.spans,
                    levels,
                    called_for: body.first_field(),
                }
            }
            Decoder::Type {
                name,
                args: given,
                asked,
            } => {
                args = given.iter().map(|arg| arg.worked_out(num)).collect();
                How::Type(Typed {
                    functions: self.functions,
                    name,
                    args: &args,
                    asked,
                    spans: &self.spans,
                    levels,
                    called_for: body.first_field(),
                })
            }
        };
        let (pos, limit) = (at.pos as u64, at.limit as u64);
        let decoded = (self.streams).decode(self.input, how, pos, limit, &mut self.left);
        match decoded {
            Ok(Ok(index)) => Ok(index),
            Ok(Err(why)) => self.fail(at.pos, || Reason::Undecoded(why)),
            Err(over) => Err(self.over(over)),
        }
    }

    /// Makes a new stream, and keeps in two slots where it starts and how
    /// long it is. Out of line: the other leaves hold nothing of this.
    #[inline(never)]
    fn make<const S: bool, F: Slots + ?Sized>(
        &mut self,
        make: &Make,
        [pos, len]: [usize; 2],
        slots: &mut F,
        at: Place,
    ) -> Step {
        let (parts, turns) = make.worked_out(|value| self.num::<S, F>(value, slots, at));
        let made = (self.streams).make(self.input, &parts, &turns, &mut self.left);
        let index = match made {
            Ok(Ok(index)) => index,
            Ok(Err(why)) => return self.fail(at.pos, || Reason::Unmade(why)),
            Err(over) => return Err(self.over(over)),
        };
        let stream = self.streams.get(index);
        slots[pos] = stream.start as i64;
        slots[len] = stream.bytes.len() as i64;
        self.work.bytes += stream.bytes.len() as u64;
        Ok(at.pos)
    }

    /// The run is abandoned where a stream was to be.
    fn over(&mut self, over: Over) -> Stop {
        match over {
            Over::Steps => Stop::TooLong,
            Over::Bytes => Stop::TooMuch,
            Over::Function(broken) => {
                self.broken = Some(broken);
                Stop::Broken
            }
        }
    }

    /// The bytes of a view: those of the stream being read.
    #[inline(always)]
    fn view<const S: bool>(&self, pos: usize, limit: usize) -> &[u8] {
        match S {
            true => view(self.input, &self.streams, self.here, pos, limit),
            false => &self.input[pos..limit],
        }
    }

    /// The byte at an address of the stream being read.
    #[inline(always)]
    fn byte<const S: bool>(&self, pos: usize) -> u8 {
        match (S, self.here.stream) {
            (true, Some(index)) => self.streams.get(index).bytes[pos - self.here.start],
            _ => self.input[pos],
        }
    }

    #[inline(never)]
    fn not<const S: bool, F: Slots + ?Sized>(
        &mut self,
        body: &Op,
        slots: &mut F,
        at: Place,
    ) -> Step {
        let (mark, seen) = (self.spans.len(), self.watch.mark());
        self.watch.mute(true);
        let step = self.op::<S, F>(body, slots, at);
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

    /// Calls a rule. The call looks at the rule once, here: for how deep it
    /// goes, for how many slots it has, and to run it.
    #[inline(never)]
    fn call<const S: bool, F: Slots + ?Sized>(
        &mut self,
        rule: usize,
        args: &[Num],
        into: &[Option<usize>],
        slots: &mut F,
        at: Place,
    ) -> Step {
        if at.depth + self.depths[rule] > MAX_DEPTH {
            return Err(Stop::TooDeep);
        }
        let rule = &self.plan.rules[rule];
        if rule.slots > LEVEL_SLOTS {
            return self.call_wide::<S, F>(rule, args, into, slots, at);
        }
        let mut values = [0; LEVEL_SLOTS];
        if !args.is_empty() {
            self.hand::<S, F>(args, slots, at, &mut values);
        }
        let end = self.rule::<S, Few>(rule, &mut values, at.pos, at.limit, at.depth)?;
        self.keep(into, slots);
        Ok(end)
    }

    /// Works out the arguments of a call, into the first slots of the rule
    /// it calls. Out of line, as [`Machine::give`] is: a call that hands
    /// nothing does not come here, and the frame of a call holds nothing of
    /// this while the rule runs.
    #[inline(never)]
    fn hand<const S: bool, F: Slots + ?Sized>(
        &self,
        args: &[Num],
        slots: &F,
        at: Place,
        values: &mut Few,
    ) {
        for (value, arg) in values.iter_mut().zip(args) {
            *value = self.num::<S, F>(arg, slots, at);
        }
    }

    /// Calls a rule that has more slots than a call keeps on the stack: as
    /// many as it says, outside the stack. Out of line: a call of a rule
    /// with few slots holds nothing of this.
    #[inline(never)]
    fn call_wide<const S: bool, F: Slots + ?Sized>(
        &mut self,
        rule: &Rule,
        args: &[Num],
        into: &[Option<usize>],
        slots: &mut F,
        at: Place,
    ) -> Step {
        let mut values = vec![0; rule.slots];
        for (value, arg) in values.iter_mut().zip(args) {
            *value = self.num::<S, F>(arg, slots, at);
        }
        let end = self.rule::<S, [i64]>(rule, &mut values, at.pos, at.limit, at.depth)?;
        self.keep(into, slots);
        Ok(end)
    }

    #[inline(never)]
    fn field<const S: bool, F: Slots + ?Sized>(
        &mut self,
        field: u32,
        body: &Op,
        slots: &mut F,
        at: Place,
    ) -> Step {
        let index = self.spans.len();
        self.record(field, at.pos as u64, Span::OPEN)?;
        self.watch.enter(field);
        let step = self.op::<S, F>(body, slots, at);
        self.watch.leave(step.is_ok());
        let end = step?;
        // Every span recorded since is one of a field found in the body:
        // those of what failed in it were dropped.
        let inside = self.spans.len() - index - 1;
        self.spans[index].end = end as u64;
        self.spans[index].inside = inside as u32;
        Ok(end)
    }

    /// Records a field at this address, which ends there as far as is known.
    fn record(&mut self, field: u32, at: u64, inside: u32) -> Result<(), Stop> {
        if self.spans.len() >= self.room {
            return Err(Stop::TooMany);
        }
        let (start, end) = (at, at);
        self.spans.push(Span {
            start,
            end,
            field,
            inside,
        });
        Ok(())
    }

    /// The operations that contain no other.
    #[inline(never)]
    fn leaf<const S: bool, F: Slots + ?Sized>(
        &mut self,
        op: &Op,
        slots: &mut F,
        at: Place,
    ) -> Step {
        let Place { pos, limit, .. } = at;
        let left = (limit - pos) as u64;
        let short = |wanted: usize| Reason::Short {
            wanted: wanted as u64,
            left,
        };
        match op {
            Op::Lit(bytes) => {
                if self.view::<S>(pos, limit).starts_with(bytes) {
                    return Ok(pos + bytes.len());
                }
                // Why is worked out only for who watches: the view is
                // read again there, and nowhere else.
                let (input, streams, here) = (self.input, &self.streams, self.here);
                let cut = || bytes.starts_with(view(input, streams, here, pos, limit));
                self.watch.fail(pos, || match cut() {
                    true => short(bytes.len()),
                    false => Reason::NotBytes(bytes.clone()),
                });
                Err(Stop::Fail)
            }
            Op::Byte(set) => {
                if pos < limit && set.has(self.byte::<S>(pos)) {
                    return Ok(pos + 1);
                }
                self.fail(pos, || match pos < limit {
                    true => Reason::NotInSet(*set),
                    false => short(1),
                })
            }
            Op::Run { set, min } => {
                let run = (self.view::<S>(pos, limit).iter())
                    .take_while(|&&b| set.has(b))
                    .count();
                self.work.bytes += run as u64;
                self.step(run as u64 / RUN_STEP)?;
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
                let Some(word) = prim.read(self.view::<S>(pos, limit)) else {
                    return self.fail(pos, || short(prim.size()));
                };
                if let Some(slot) = into {
                    slots[*slot] = word as i64;
                }
                Ok(pos + prim.size())
            }
            Op::Skip(len) => Ok(pos + self.length::<S, F>(len, slots, at)?),
            Op::Worth { field, value } => {
                let value = self.num::<S, F>(value, slots, at);
                self.record(*field, value as u64, 0)?;
                Ok(pos)
            }
            Op::Let { slot, value } => {
                slots[*slot] = self.num::<S, F>(value, slots, at);
                Ok(pos)
            }
            Op::Make { make, pos: to, len } => self.make::<S, F>(make, [*to, *len], slots, at),
            Op::Again {
                rule,
                numbers,
                into,
            } => self.again::<S, F>((*rule, numbers), *into, slots, at),
            Op::Check(value) => match self.num::<S, F>(value, slots, at) {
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
    fn length<const S: bool, F: Slots + ?Sized>(
        &mut self,
        value: &Num,
        slots: &F,
        at: Place,
    ) -> Result<usize, Stop> {
        let value = self.num::<S, F>(value, slots, at);
        let left = at.limit - at.pos;
        match usize::try_from(value) {
            Ok(len) if len <= left => Ok(len),
            _ => self.fail(at.pos, || match u64::try_from(value) {
                Ok(wanted) => Reason::Short {
                    wanted,
                    left: left as u64,
                },
                Err(_) => Reason::BadLength(value),
            }),
        }
    }

    fn num<const S: bool, F: Slots + ?Sized>(&self, value: &Num, slots: &F, at: Place) -> i64 {
        match value {
            Num::Const(value) => *value,
            Num::Slot(slot) => slots[*slot],
            Num::Pos => at.pos as i64,
            Num::Left => (at.limit - at.pos) as i64,
            Num::Peek(ahead) => match self.view::<S>(at.pos, at.limit).get(*ahead as usize) {
                Some(byte) => i64::from(*byte),
                None => -1,
            },
            Num::Found => self.spans.len() as i64,
            Num::Bin(op, a, b) => op.apply(
                self.num::<S, F>(a, slots, at),
                self.num::<S, F>(b, slots, at),
            ),
        }
    }
}
