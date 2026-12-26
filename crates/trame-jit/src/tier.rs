//! Tiers: a plan runs in the reference engine until compiling it pays.
//!
//! Compiled code is how a plan normally runs, whatever it runs over. But
//! compiling takes time, which follows the size of the plan, and that time
//! is earned back only over enough input. So, as a Java virtual machine
//! does, a [`Tiered`] plan may start in the reference engine.
//!
//! The rule: the plan is compiled as soon as the time it has spent in the
//! reference engine, plus the time it would spend there on the input that
//! is announced, reaches the time compiling is expected to take. A plan
//! that never gets that far is never compiled, and loses nothing. One that
//! does has spent in the reference engine what compiling costs, at most:
//! about twice the better of the two choices, without knowing what is to
//! come.
//!
//! No clock is read, here as in a Java virtual machine, which counts calls
//! and loops. The reference engine counts what a run asks of it
//! ([`Work`]), compiling is expected to take a time that follows the size
//! of the units that are not compiled yet ([`Units::cost`]), and the
//! constants below turn both into nanoseconds. So the same plan over the
//! same inputs is compiled at the same input, on any machine (brief, 8.4).
//!
//! A plan whose units are all compiled already costs nothing, and is
//! compiled at once. The cost of a plan that waits falls when another plan
//! has a unit of it compiled. A unit that is in the store on disk of the
//! [`Units`] costs what taking it from there does ([`taking`]), little beside
//! compiling it.
//!
//! The tier changes when an answer comes, never the answer: both engines
//! agree on every plan and every input.

use crate::{CompileError, Program, Units};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, OnceLock};
use std::time::Duration;
use trame_core::hash::Hash;
use trame_core::plan::{
    Error, Functions, Left, Parsed, Plan, Ready, Span, Stream, Work, most_steps,
};

// The constants are set from `cargo bench -p trame-bench --bench tiers`, over
// the files of the corpus and the plans of the gallery: it shows what they
// expect next to what was measured. What matters is how the first three
// compare with the last two, which a faster machine changes little. Those of
// what writes ([`crate::write::tier`]) are set from the same.

/// Nanoseconds the reference engine is expected to take for a run, before
/// its first operation.
const RUN: u64 = 100;
/// The same for an operation.
const OP: u64 = 10;
/// The same for a byte of a run of bytes, in hundredths of a nanosecond.
const RUN_BYTE: u64 = 100;
/// Nanoseconds compiling a unit is expected to take whatever its size.
const UNIT: u64 = 100_000;
/// The same for each byte of the writing of a unit.
const UNIT_BYTE: u64 = 1_500;
/// Nanoseconds taking a unit from a store on disk is expected to take
/// whatever its size, from `cargo bench -p trame-jit --bench store`.
const TAKE: u64 = 20_000;

/// What the reference engine is expected to take for this work, done in
/// this many runs.
pub fn reference(work: Work, runs: u64) -> Duration {
    let ops = work.ops.saturating_mul(OP);
    let bytes = work.bytes.saturating_mul(RUN_BYTE) / 100;
    let runs = runs.saturating_mul(RUN);
    Duration::from_nanos(ops.saturating_add(bytes).saturating_add(runs))
}

/// What compiling a unit of this size is expected to take.
pub fn compiling(size: usize) -> Duration {
    Duration::from_nanos(UNIT + UNIT_BYTE * size as u64)
}

/// What taking a unit from a store on disk is expected to take.
pub fn taking() -> Duration {
    Duration::from_nanos(TAKE)
}

/// Whether a plan is due to be compiled: it has spent `spent` nanoseconds
/// in the reference engine over `bytes` bytes, `coming` more bytes are
/// expected, and compiling is expected to take `cost` nanoseconds.
pub(crate) fn due(spent: u64, bytes: u64, coming: u64, cost: u64) -> bool {
    // What is to come is expected to go at the pace of what came.
    let ahead = match bytes {
        0 => 0,
        _ => u128::from(spent) * u128::from(coming) / u128::from(bytes),
    };
    let ahead = u64::try_from(ahead).unwrap_or(u64::MAX);
    spent.saturating_add(ahead) >= cost
}

/// Units that wait to be compiled, all at once.
pub(crate) struct Waits {
    units: Arc<Units>,
    /// The key and the size of each.
    parts: Vec<(Hash, usize)>,
    /// Raised by the thread that compiles. The others go on in the
    /// reference engine meanwhile.
    compiling: AtomicBool,
    /// What compiling is expected to take, in nanoseconds, and how many
    /// changes `units` had seen when that was worked out.
    cost: AtomicU64,
    seen: AtomicU64,
}

impl Waits {
    pub fn new(units: Arc<Units>, parts: Vec<(Hash, usize)>) -> Waits {
        Waits {
            units,
            parts,
            compiling: AtomicBool::new(false),
            cost: AtomicU64::new(0),
            // No store has seen this many changes: the cost is worked out
            // at the first question.
            seen: AtomicU64::new(u64::MAX),
        }
    }

    /// What compiling them is expected to take, now: nothing for the
    /// units that are compiled already, whoever had them compiled, and
    /// little for those that are in the store.
    pub fn cost(&self) -> Duration {
        let changes = self.units.changes();
        if self.seen.load(Ordering::Relaxed) != changes {
            let cost = self.units.expected(&self.parts).as_nanos() as u64;
            self.cost.store(cost, Ordering::Relaxed);
            self.seen.store(changes, Ordering::Relaxed);
        }
        Duration::from_nanos(self.cost.load(Ordering::Relaxed))
    }

    /// What `make` gives, for the first who asks. What cannot be compiled
    /// here goes on in the reference engine: nothing tries again.
    pub fn compile<T>(&self, make: impl FnOnce(&Units) -> T) -> Option<T> {
        match self.compiling.swap(true, Ordering::AcqRel) {
            true => None,
            false => Some(make(&self.units)),
        }
    }
}

/// A plan that runs in the reference engine until compiling it pays.
pub struct Tiered {
    plan: Ready,
    waits: Waits,
    /// What the plan calls by name, in either engine.
    functions: Functions,
    program: OnceLock<Program>,
    /// The runs made in the reference engine: how many, what they asked of
    /// it, and the bytes they were given.
    runs: AtomicU64,
    ops: AtomicU64,
    run_bytes: AtomicU64,
    bytes: AtomicU64,
    /// Bytes this plan is expected to run over in all, when that is known.
    corpus: AtomicU64,
}

impl Tiered {
    /// Takes a plan, whose code will be shared through `units`. The plan is
    /// compiled at once when nothing of it is left to compile.
    pub fn new(plan: Plan, units: Arc<Units>) -> Result<Tiered, CompileError> {
        let parts = crate::units(&plan)?
            .iter()
            .map(|unit| (unit.key, unit.size))
            .collect();
        let tiered = Tiered {
            plan: Ready::new(plan).map_err(CompileError::Plan)?,
            waits: Waits::new(units, parts),
            functions: Functions::new(),
            program: OnceLock::new(),
            runs: AtomicU64::new(0),
            ops: AtomicU64::new(0),
            run_bytes: AtomicU64::new(0),
            bytes: AtomicU64::new(0),
            corpus: AtomicU64::new(0),
        };
        if tiered.cost().is_zero() {
            tiered.compile();
        }
        Ok(tiered)
    }

    /// The same plan, given the functions that it names: see
    /// [`Program::with_functions`]. What they take is not counted in what
    /// the reference engine is expected to take.
    pub fn with_functions(mut self, functions: Functions) -> Tiered {
        self.functions = functions;
        if let Some(program) = self.program.take() {
            let program = program.with_functions(self.functions.clone());
            self.program = OnceLock::from(program);
        }
        self
    }

    pub fn plan(&self) -> &Plan {
        self.plan.plan()
    }

    /// Where the code of the plan is kept.
    pub fn units(&self) -> &Arc<Units> {
        &self.waits.units
    }

    /// Says how many bytes the plan will run over in all, runs already made
    /// included. Without it, only what was spent counts.
    pub fn expect(&self, corpus: u64) {
        self.corpus.store(corpus, Ordering::Relaxed);
    }

    /// Whether the plan now runs as machine code.
    pub fn compiled(&self) -> bool {
        self.program.get().is_some()
    }

    /// What compiling the plan is expected to take, now: nothing for the
    /// units that are compiled already, whoever had them compiled, and
    /// little for those that are in the store.
    pub fn cost(&self) -> Duration {
        self.waits.cost()
    }

    /// What the runs made in the reference engine are expected to have
    /// taken.
    pub fn spent(&self) -> Duration {
        let work = Work {
            ops: self.ops.load(Ordering::Relaxed),
            bytes: self.run_bytes.load(Ordering::Relaxed),
        };
        reference(work, self.runs.load(Ordering::Relaxed))
    }

    fn compile(&self) {
        let program = self.waits.compile(|units| units.compile(self.plan()));
        if let Some(Ok(program)) = program {
            let program = program.with_functions(self.functions.clone());
            let _ = self.program.set(program);
        }
    }

    /// The program, once there is one; compiles first when it is time,
    /// given that `next` more bytes are about to be run.
    fn program(&self, next: usize) -> Option<&Program> {
        if let Some(program) = self.program.get() {
            return Some(program);
        }
        let spent = self.spent().as_nanos() as u64;
        let bytes = self.bytes.load(Ordering::Relaxed);
        let left = self.corpus.load(Ordering::Relaxed).saturating_sub(bytes);
        let cost = self.cost().as_nanos() as u64;
        if due(spent, bytes, left.max(next as u64), cost) {
            self.compile();
        }
        self.program.get()
    }

    /// Runs the plan over an input, in the reference engine or as machine
    /// code. The answer is the same.
    pub fn run(&self, input: &[u8]) -> Result<Option<Parsed>, Error> {
        match self.program(input.len()) {
            Some(program) => program.run(input),
            None => self.reference(input, most_steps(input.len())),
        }
    }

    /// As [`Tiered::run`], with the spans and the streams in lists the
    /// caller keeps.
    pub fn run_into(
        &self,
        input: &[u8],
        spans: &mut Vec<Span>,
        streams: &mut Vec<Stream>,
    ) -> Result<Option<usize>, Error> {
        self.run_bounded(input, spans, streams, most_steps(input.len()))
    }

    /// As [`Tiered::run_into`], taking `most` steps at most in place of
    /// what [`most_steps`] says.
    pub fn run_bounded(
        &self,
        input: &[u8],
        spans: &mut Vec<Span>,
        streams: &mut Vec<Stream>,
        most: u64,
    ) -> Result<Option<usize>, Error> {
        if let Some(program) = self.program(input.len()) {
            return program.run_bounded(input, spans, streams, most).0;
        }
        spans.clear();
        streams.clear();
        Ok(self.reference(input, most)?.map(|parsed| {
            *spans = parsed.spans;
            *streams = parsed.streams;
            parsed.end
        }))
    }

    /// Runs the plan inside another run, as
    /// [`Ready::run_inside`](trame_core::plan::Ready::run_inside) does.
    pub fn run_inside(&self, input: &[u8], left: &mut Left) -> Result<Option<Parsed>, Error> {
        if let Some(program) = self.program(input.len()) {
            return program.run_inside(input, left);
        }
        let (answer, work) = self.plan.run_inside(input, &self.functions, left);
        self.count(input, work);
        answer
    }

    fn reference(&self, input: &[u8], most: u64) -> Result<Option<Parsed>, Error> {
        let (answer, work, _) = self.plan.run_with(input, most, &self.functions);
        self.count(input, work);
        answer
    }

    /// Adds a run of the reference engine to those that were made.
    fn count(&self, input: &[u8], work: Work) {
        self.runs.fetch_add(1, Ordering::Relaxed);
        self.ops.fetch_add(work.ops, Ordering::Relaxed);
        self.run_bytes.fetch_add(work.bytes, Ordering::Relaxed);
        self.bytes.fetch_add(input.len() as u64, Ordering::Relaxed);
    }
}
