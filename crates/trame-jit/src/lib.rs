//! Plans compiled to machine code with Cranelift.
//!
//! [`Program::compile`] turns a plan into native code and [`Program::run`]
//! runs it over an input. The answer is the one the reference engine of
//! `trame_core::plan` gives, for every plan and every input: same match,
//! same end, same spans, same error. The tests of this crate compare the two.
//!
//! Code is compiled piece by piece. Each rule is compiled as a unit
//! (`trame_core::plan::Unit`): code that depends on the body of the rule
//! and on nothing else of its plan. [`Units`] keeps what it compiled, so a
//! rule that is the same unit as one already compiled, in the same plan or
//! in another, is not compiled again. A program is the code of its rules
//! and one record per rule that ties them together.
//!
//! A plan need not be compiled before it runs: a [`Tiered`] plan starts in
//! the reference engine and is compiled when that pays.
//!
//! A unit can also travel. [`ir`] prints the intermediate representation
//! of the units of a plan as text, and [`Units::learn`] compiles that text
//! on a machine of the same kind without building it again.
//!
//! Compiled units can outlive the process: [`Units::with_store`] keeps them
//! in a directory, where another process takes them up. **Whoever can write
//! to that directory can run code in this process**: it is trusted as the
//! program itself is.
//!
//! They can also come with the program: a [`pack`] is one block of bytes made
//! when the program is built, for the processors it is meant for, and
//! [`Units::with_pack`] takes units up from there. It is trusted in the same
//! way.
//!
//! A plan may name functions that decode and are not in it. The code names
//! them too, and a program is given them apart
//! ([`Program::with_functions`]): no code that is kept or that travels holds
//! their addresses.
//!
//! What makes files from their values is compiled in the same way ([`mod@write`]):
//! a unit for each type of the description, kept, stored and packed as those of
//! a plan are.
//!
//! This is the only crate of the workspace that generates code and calls
//! it, and so the only one with `unsafe`. Each use says why it is sound.

mod emit;
mod function;
mod make;
pub mod pack;
mod store;
#[cfg(test)]
mod tests;
pub mod tier;
pub mod write;

pub use tier::Tiered;

use cranelift_codegen::Context as Compiler;
use cranelift_codegen::MachReloc;
use cranelift_codegen::ir::{Function, Signature};
use cranelift_codegen::isa::{self, CallConv, OwnedTargetIsa, TargetIsa};
use cranelift_codegen::settings::{self, Configurable};
use cranelift_jit::{JITBuilder, JITModule};
use cranelift_module::{FuncId, Linkage, Module, ModuleReloc, default_libcall_names};
use emit::{Context, decoding, record};
use pack::Pack;
use std::cmp::Reverse;
use std::collections::{HashMap, HashSet};
use std::fmt;
use std::iter;
use std::mem::MaybeUninit;
use std::num::NonZero;
use std::panic::resume_unwind;
use std::path::Path;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError};
use std::thread;
use std::time::Duration;
use store::{Found, Loose, Maker, Store};
use trame_core::hash::Hash;
use trame_core::plan::{
    Broken, Codec, Error, Functions, How, Left, MAX_DEPTH, MAX_FIELDS, NumOp, Op, Opened, Over,
    Parsed, Plan, PlanError, Rule, Same, Span, Stream, Streams, Typed, Unit, most_decoded,
    most_steps,
};

/// Why a plan could not be compiled.
#[derive(Debug)]
pub enum CompileError {
    /// The plan itself is wrong.
    Plan(PlanError),
    /// This kind of machine is not one Cranelift generates code for here.
    Machine(String),
    /// The intermediate representation is not what the plan calls for.
    Ir(String),
    /// Cranelift refused the code.
    Codegen(String),
    /// The directory of a store cannot be used.
    Store(String),
}

impl fmt::Display for CompileError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            CompileError::Plan(error) => write!(f, "{error}"),
            CompileError::Machine(what) => write!(f, "no code generator for this machine: {what}"),
            CompileError::Ir(what) => write!(f, "intermediate representation: {what}"),
            CompileError::Codegen(what) => write!(f, "code generation: {what}"),
            CompileError::Store(what) => write!(f, "store of compiled units: {what}"),
        }
    }
}

impl std::error::Error for CompileError {}

/// The code generator for a kind of machine, which verifies what it is given
/// or not.
fn generator(isa: isa::Builder, verified: bool) -> Result<OwnedTargetIsa, String> {
    let mut flags = settings::builder();
    let verified = verified.to_string();
    for (name, value) in [("opt_level", "speed"), ("enable_verifier", &verified)] {
        flags.set(name, value).map_err(|error| error.to_string())?;
    }
    let isa = isa
        .finish(settings::Flags::new(flags))
        .map_err(|error| error.to_string())?;
    match isa.pointer_bytes() {
        8 => Ok(isa),
        bytes => Err(format!("pointers of {bytes} bytes")),
    }
}

/// The code generator for the machine this process runs on.
fn machine() -> Result<&'static OwnedTargetIsa, CompileError> {
    static MACHINE: OnceLock<Result<OwnedTargetIsa, String>> = OnceLock::new();
    let build = || {
        let isa = cranelift_native::builder().map_err(str::to_string)?;
        // Cranelift verifies its input before it compiles it, in two fifths
        // of the time. `emit` writes the same function for a rule every time,
        // so that is for tests; code that came as text is verified always
        // (`Units::learn`).
        generator(isa, cfg!(debug_assertions))
    };
    MACHINE
        .get_or_init(build)
        .as_ref()
        .map_err(|what| CompileError::Machine(what.clone()))
}

/// Each rule of a plan as a unit, once the plan is checked and every unit
/// is known to fit a record.
fn units(plan: &Plan) -> Result<Vec<Unit>, CompileError> {
    plan.check().map_err(CompileError::Plan)?;
    let units = plan.units();
    for (rule, (unit, held)) in units.iter().zip(&plan.rules).enumerate() {
        let refused = |count: usize, things: &str| {
            let what = format!("{count} {things}, at most {}", record::MOST);
            Err(CompileError::Plan(PlanError { rule, what }))
        };
        if unit.calls.len() > record::MOST {
            return refused(unit.calls.len(), "rules called");
        }
        if unit.fields.len() > record::MOST {
            return refused(unit.fields.len(), "fields recorded");
        }
        let counted = held.body.counted().len();
        if counted > record::MOST {
            return refused(counted, "counted repetitions");
        }
    }
    Ok(units)
}

/// The intermediate representation of each unit of a plan, as text, with
/// the key of the unit: one Cranelift function each. A unit that several
/// rules share comes once. The same unit gives the same text.
pub fn ir(plan: &Plan) -> Result<Vec<(Hash, String)>, CompileError> {
    let (units, machine) = (units(plan)?, machine()?);
    let mut seen = HashSet::new();
    let mut texts = Vec::new();
    for (rule, unit) in plan.rules.iter().zip(&units) {
        if seen.insert(unit.key) {
            let (function, _) = emit::function(rule, unit, machine.as_ref());
            texts.push((unit.key, function.display().to_string()));
        }
    }
    Ok(texts)
}

/// A unit that code is made for, and kept by its key: it reads, or it writes.
trait Part: Sync {
    /// Two units with the same key run the same code.
    fn key(&self) -> Hash;
    /// How much there is to compile.
    fn size(&self) -> usize;
    fn signature(&self, conv: CallConv) -> Signature;
    /// Its code, and the constants that this reads.
    fn function(&self, machine: &dyn TargetIsa) -> (Function, Vec<u8>);
}

impl<P: Part + ?Sized> Part for &P {
    fn key(&self) -> Hash {
        (**self).key()
    }

    fn size(&self) -> usize {
        (**self).size()
    }

    fn signature(&self, conv: CallConv) -> Signature {
        (**self).signature(conv)
    }

    fn function(&self, machine: &dyn TargetIsa) -> (Function, Vec<u8>) {
        (**self).function(machine)
    }
}

/// A rule of a plan.
struct Reads<'p> {
    rule: &'p Rule,
    unit: &'p Unit,
}

impl Part for Reads<'_> {
    fn key(&self) -> Hash {
        self.unit.key
    }

    fn size(&self) -> usize {
        self.unit.size
    }

    fn signature(&self, conv: CallConv) -> Signature {
        emit::signature(conv, self.rule.params)
    }

    fn function(&self, machine: &dyn TargetIsa) -> (Function, Vec<u8>) {
        let (function, tables) = emit::function(self.rule, self.unit, machine);
        (function, tables.bytes())
    }
}

/// The machine code of one unit.
struct Code {
    /// Kept only to free the code when its last user is dropped.
    module: Option<JITModule>,
    start: *const u8,
    /// What the code reads and never writes: `emit::Tables`.
    tables: Vec<u8>,
}

// SAFETY: once built, code is only run and its tables only read. `start`
// points to code that is never written again, and nothing touches `module`
// but `drop`, which has exclusive access. Nothing in it is tied to the
// thread that built it.
unsafe impl Send for Code {}
// SAFETY: as above: whoever shares it only reads.
unsafe impl Sync for Code {}

/// An error of Cranelift's.
fn codegen(error: impl fmt::Debug) -> CompileError {
    CompileError::Codegen(format!("{error:?}"))
}

/// The machine code of a unit, and what it refers to outside itself: no unit
/// does, but that is for Cranelift to say.
fn generate(
    machine: &dyn TargetIsa,
    compiler: &mut Compiler,
    tables: Vec<u8>,
) -> Result<(Loose, Vec<MachReloc>), CompileError> {
    let compiled = compiler
        .compile(machine, &mut Default::default())
        .map_err(|error| codegen(error.inner))?;
    let loose = Loose {
        align: compiled.buffer.min_alignment,
        code: compiled.code_buffer().to_vec(),
        tables,
    };
    Ok((loose, compiled.buffer.relocs().to_vec()))
}

/// A module for one unit alone, and the unit in it: its code names no other
/// function, so it is freed by itself.
fn module(signature: &Signature) -> Result<(JITModule, FuncId), CompileError> {
    let mut module = JITModule::new(JITBuilder::with_isa(
        machine()?.clone(),
        default_libcall_names(),
    ));
    let id = module
        .declare_function("unit", Linkage::Local, signature)
        .map_err(codegen)?;
    Ok((module, id))
}

impl Code {
    /// Compiles a unit and places its code. The code also comes back as it
    /// can be placed again, unless it refers to something outside itself.
    fn build(function: Function, tables: Vec<u8>) -> Result<(Code, Option<Loose>), CompileError> {
        let (module, id) = module(&function.signature)?;
        let mut compiler = Compiler::for_function(function);
        let (loose, found) = generate(module.isa(), &mut compiler, tables)?;
        let outside: Vec<ModuleReloc> = (found.iter())
            .map(|reloc| ModuleReloc::from_mach_reloc(reloc, &compiler.func, id))
            .collect();
        let code = Code::define(module, id, &loose, &outside)?;
        Ok((code, outside.is_empty().then_some(loose)))
    }

    /// Places code compiled before, by this process or by another, that
    /// refers to nothing outside itself.
    fn place(loose: &Loose, signature: &Signature) -> Result<Code, CompileError> {
        let (module, id) = module(signature)?;
        Code::define(module, id, loose, &[])
    }

    fn define(
        mut module: JITModule,
        id: FuncId,
        loose: &Loose,
        outside: &[ModuleReloc],
    ) -> Result<Code, CompileError> {
        module
            .define_function_bytes(id, u64::from(loose.align), &loose.code, outside)
            .map_err(codegen)?;
        module.finalize_definitions().map_err(codegen)?;
        Ok(Code {
            start: module.get_finalized_function(id),
            module: Some(module),
            tables: loose.tables.clone(),
        })
    }
}

impl Drop for Code {
    fn drop(&mut self) {
        if let Some(module) = self.module.take() {
            // SAFETY: `start` points into this memory and is not used again:
            // every program that runs this code holds a reference to it,
            // and `drop` runs when the last one is gone.
            unsafe { module.free_memory() };
        }
    }
}

/// The units compiled so far, kept for the programs to come.
///
/// Programs compiled through one `Units` share the code of the rules they
/// have in common. A program keeps the code it uses: dropping or clearing
/// the `Units` takes nothing from it.
///
/// With a store ([`Units::with_store`]), what is compiled is also kept on
/// disk, and a unit that is there is not compiled. Nor is one that is in the
/// pack, when there is one ([`Units::with_pack`]).
#[derive(Default)]
pub struct Units {
    known: Mutex<HashMap<Hash, Arc<Code>>>,
    /// How many times what is kept has changed: a plan that waits to be
    /// compiled works its cost out again when this moves.
    changes: AtomicU64,
    pack: Option<Pack>,
    store: Option<Store>,
    /// How many threads compile a plan: one when it was not said.
    threads: Option<NonZero<usize>>,
    compiled: AtomicU64,
    taken: AtomicU64,
    damaged: AtomicU64,
    unsaved: AtomicU64,
}

/// What became of the units that a [`Units`] was asked for and did not keep
/// yet.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Counts {
    /// Units compiled here.
    pub compiled: u64,
    /// Units taken from the pack or from the store.
    pub taken: u64,
    /// Entries of the pack or of the store that could not be used: their units were
    /// compiled.
    pub damaged: u64,
    /// Units compiled that the store could not take: the disk is full, say.
    pub unsaved: u64,
}

fn add_one(count: &AtomicU64) {
    count.fetch_add(1, Ordering::Relaxed);
}

impl Units {
    pub fn new() -> Units {
        Units::default()
    }

    /// Units kept on disk too, in `dir`, which is made when it is not
    /// there. What another process compiled there is not compiled again, if
    /// this program and this machine would give the same code.
    ///
    /// The code found in `dir` is run, and nothing checks what it does:
    /// **whoever can write to `dir` can run code in this process.** Trust it
    /// as the program itself. An entry that is only damaged is found out,
    /// and its unit compiled again.
    ///
    /// Several processes may use one directory at once. Nothing is removed
    /// from it.
    pub fn with_store(dir: impl AsRef<Path>) -> Result<Units, CompileError> {
        Units::made_by(dir.as_ref(), &Maker::new(machine()?.as_ref()))
    }

    /// The same, for code made by `maker`.
    fn made_by(dir: &Path, maker: &Maker) -> Result<Units, CompileError> {
        let store = Store::open(dir, maker)
            .map_err(|error| CompileError::Store(format!("{}: {error}", dir.display())))?;
        Ok(Units {
            store: Some(store),
            ..Units::default()
        })
    }

    /// The same, that take up units from a pack too: what
    /// [`Packing`](pack::Packing) made. The pack is looked in first, and
    /// nothing is added to it. When this processor lacks a feature that the
    /// code was made for, when the code was made for another kind of machine
    /// or by another version of this crate, and when these bytes are no pack,
    /// it is as if there were none.
    ///
    /// The code found there is run, and nothing checks what it does: **trust
    /// the bytes as the program itself.** An entry that is only damaged is
    /// found out, and its unit is compiled.
    pub fn with_pack(self, pack: &'static [u8]) -> Units {
        // Without a code generator nothing is run at all.
        let host = machine().ok();
        let pack = host.and_then(|host| Pack::open(pack, host.as_ref()));
        Units { pack, ..self }
    }

    /// The same, that compile a plan on so many threads at most, the one
    /// that calls among them. Without this, that one works alone.
    pub fn side_by_side(self, threads: NonZero<usize>) -> Units {
        let threads = Some(threads);
        Units { threads, ..self }
    }

    /// What was compiled and what was taken from elsewhere since this
    /// `Units` was made. When two threads compile the same unit at the same
    /// time, both count.
    pub fn counts(&self) -> Counts {
        Counts {
            compiled: self.compiled.load(Ordering::Relaxed),
            taken: self.taken.load(Ordering::Relaxed),
            damaged: self.damaged.load(Ordering::Relaxed),
            unsaved: self.unsaved.load(Ordering::Relaxed),
        }
    }

    /// The map of units. Nothing leaves it half-changed, so it is still
    /// good after a thread that held it panicked.
    fn known(&self) -> MutexGuard<'_, HashMap<Hash, Arc<Code>>> {
        self.known.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// How many units are kept.
    pub fn len(&self) -> usize {
        self.known().len()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// Forgets every unit. Programs keep theirs, and so does the store.
    pub fn clear(&self) {
        self.known().clear();
        self.changes.fetch_add(1, Ordering::Relaxed);
    }

    /// Keeps `code` for the unit `key`, unless another thread was first:
    /// the code that is kept is the one every program gets.
    fn keep(&self, key: Hash, code: Code) -> Arc<Code> {
        let mut known = self.known();
        self.changes.fetch_add(1, Ordering::Relaxed);
        known.entry(key).or_insert_with(|| Arc::new(code)).clone()
    }

    /// The code of a unit that is not kept yet: from the pack or from the
    /// store if it is there, compiled and stored if not.
    fn make(&self, part: &dyn Part) -> Result<Code, CompileError> {
        let key = part.key();
        let machine = machine()?;
        let packed = self.pack.as_ref().map(|pack| pack.get(&key));
        let stored = || self.store.as_ref().map(|store| store.get(&key));
        for found in packed.into_iter().chain(iter::once_with(stored).flatten()) {
            match found {
                Found::Code(loose) => {
                    let signature = part.signature(machine.default_call_conv());
                    let code = Code::place(&loose, &signature)?;
                    add_one(&self.taken);
                    return Ok(code);
                }
                Found::Damaged => add_one(&self.damaged),
                Found::Nothing => {}
            }
        }
        let (function, tables) = part.function(machine.as_ref());
        let (code, loose) = Code::build(function, tables)?;
        add_one(&self.compiled);
        if let Some(store) = &self.store {
            // A store that takes nothing more costs time, not the program.
            let saved = loose.is_some_and(|loose| store.put(&key, &loose).is_ok());
            if !saved {
                add_one(&self.unsaved);
            }
        }
        Ok(code)
    }

    /// Compiles a plan: the rules whose unit is neither kept yet nor in the
    /// store are compiled, the others reuse the code there is.
    pub fn compile(&self, plan: &Plan) -> Result<Program, CompileError> {
        let units = units(plan)?;
        let reads: Vec<Reads> = (plan.rules.iter().zip(&units))
            .map(|(rule, unit)| Reads { rule, unit })
            .collect();
        let parts: Vec<&dyn Part> = reads.iter().map(|one| one as &dyn Part).collect();
        let codes = self.compile_parts(&parts)?;
        let codes = units.iter().map(|unit| codes[&unit.key].clone()).collect();
        Ok(Program::link(plan, &units, codes))
    }

    /// The code of each of these units, by its key.
    fn compile_parts(&self, parts: &[&dyn Part]) -> Result<HashMap<Hash, Arc<Code>>, CompileError> {
        let kept = |key: &Hash| self.known().get(key).cloned();
        let all = parts.iter().map(|part| part.key());
        let mut codes: HashMap<Hash, Arc<Code>> =
            all.filter_map(|key| Some((key, kept(&key)?))).collect();
        // Each unit once, the longest first: threads that take the next one
        // when they are done then end about together.
        let mut left: Vec<&dyn Part> = (parts.iter().copied())
            .filter(|part| !codes.contains_key(&part.key()))
            .collect();
        left.sort_by_key(|part| (Reverse(part.size()), part.key()));
        left.dedup_by_key(|part| part.key());
        let next = AtomicUsize::new(0);
        let work = || {
            let mut made = Vec::new();
            while let Some(part) = left.get(next.fetch_add(1, Ordering::Relaxed)) {
                let key = part.key();
                // Made outside the lock: other threads go on meanwhile.
                let code = match kept(&key) {
                    Some(code) => code,
                    None => self.keep(key, self.make(*part)?),
                };
                made.push((key, code));
            }
            Ok(made)
        };
        // Taking a unit from the pack ends before a thread has started.
        let packed = |part: &dyn Part| self.pack.as_ref().is_some_and(|pack| pack.has(&part.key()));
        let others = left.iter().filter(|part| !packed(**part)).count();
        let threads = self.threads.map_or(1, NonZero::get).min(others);
        thread::scope(|scope| {
            // Where the system gives no thread, the others do its work.
            let start = |_| thread::Builder::new().spawn_scoped(scope, work).ok();
            let started: Vec<_> = (1..threads).filter_map(start).collect();
            codes.extend(work()?);
            for other in started {
                codes.extend(other.join().unwrap_or_else(|panic| resume_unwind(panic))?);
            }
            Ok(())
        })?;
        Ok(codes)
    }

    /// How long compiling this plan is expected to take: nothing for the
    /// units that are kept, the same time for each of those that are in the
    /// pack or in the store ([`tier::taking`]), and for each of the others a time that
    /// follows its size ([`tier::compiling`]). It is computed, not measured:
    /// the same plan with the same units kept and stored always costs the
    /// same.
    pub fn cost(&self, plan: &Plan) -> Result<Duration, CompileError> {
        let parts: Vec<(Hash, usize)> = units(plan)?
            .iter()
            .map(|unit| (unit.key, unit.size))
            .collect();
        Ok(self.expected(&parts))
    }

    /// The same, for units given by key and size.
    pub(crate) fn expected(&self, parts: &[(Hash, usize)]) -> Duration {
        let known = self.known();
        let missing: HashMap<Hash, usize> = parts
            .iter()
            .filter(|(key, _)| !known.contains_key(key))
            .copied()
            .collect();
        // The store is asked outside the lock: other threads go on meanwhile.
        drop(known);
        let stored = |key: &Hash| {
            self.pack.as_ref().is_some_and(|pack| pack.has(key))
                || self.store.as_ref().is_some_and(|store| store.has(key))
        };
        missing
            .iter()
            .map(|(key, size)| match stored(key) {
                true => tier::taking(),
                false => tier::compiling(*size),
            })
            .sum()
    }

    /// How many times what is kept has changed.
    pub(crate) fn changes(&self) -> u64 {
        self.changes.load(Ordering::Relaxed)
    }

    /// Compiles the units of this plan that are not kept yet from the text
    /// [`ir`] gave for them, here or on another machine of the same kind.
    /// Texts of other units are ignored. The store is neither read nor
    /// written: what it holds was generated here from a plan.
    ///
    /// A text is trusted: a plan is checked before it runs, generated code
    /// is not. Give this only what [`ir`] printed.
    pub fn learn(&self, plan: &Plan, texts: &[(Hash, String)]) -> Result<(), CompileError> {
        let (units, machine) = (units(plan)?, machine()?);
        let texts: HashMap<&Hash, &String> = texts.iter().map(|(key, text)| (key, text)).collect();
        for (rule, unit) in plan.rules.iter().zip(&units) {
            let Some(text) = texts.get(&unit.key) else {
                continue;
            };
            if self.known().contains_key(&unit.key) {
                continue;
            }
            let mut functions = cranelift_reader::parse_functions(text)
                .map_err(|error| CompileError::Ir(error.to_string()))?;
            let function = match (functions.pop(), functions.len()) {
                (Some(function), 0) => function,
                (found, others) => {
                    let count = others + usize::from(found.is_some());
                    return Err(CompileError::Ir(format!(
                        "{count} functions for unit {}",
                        unit.key
                    )));
                }
            };
            cranelift_codegen::verify_function(&function, machine.as_ref())
                .map_err(|errors| CompileError::Ir(errors.to_string()))?;
            let (expected, tables) = emit::function(rule, unit, machine.as_ref());
            if function.signature != expected.signature {
                return Err(CompileError::Ir(format!(
                    "unit {} has another signature",
                    unit.key
                )));
            }
            let (code, _) = Code::build(function, tables.bytes())?;
            add_one(&self.compiled);
            self.keep(unit.key, code);
        }
        Ok(())
    }
}

type Entry = unsafe extern "C" fn(*mut Context, *const u64, i64, i64, i64) -> i64;

/// What a run decodes and makes bytes with: its input, its streams, the
/// functions it was given and what is being read. Generated code hands its
/// address on to [`decode`] and to [`make`], and reads nothing of it.
struct Host<'a> {
    input: &'a [u8],
    /// Where the spans are written, which is empty until the run is over,
    /// and how many of them there may be.
    spans: &'a mut Vec<Span>,
    fields: usize,
    /// The places where [`NONE`] was written: the first that no span is to
    /// reach, when there is room for it, and in tests the one after the room
    /// there is.
    marks: (Option<usize>, Option<usize>),
    streams: Streams,
    functions: &'a Functions,
    /// The function that ended the run, and how.
    broken: Option<Broken>,
    /// What is being read, the first so many of it that the context says.
    opened: Opened,
}

impl Host<'_> {
    /// What generated code is told when the run ends where a stream was to
    /// be.
    fn over(&mut self, over: Over) -> i64 {
        match over {
            Over::Steps => emit::TOO_LONG,
            Over::Bytes => emit::TOO_MUCH,
            Over::Function(broken) => {
                let gave_up = broken.gave_up();
                self.broken = Some(broken);
                match gave_up {
                    true => emit::GAVE_UP,
                    false => emit::BROKEN,
                }
            }
        }
    }
}

/// What a run may not pass.
#[derive(Clone, Copy)]
struct Bounds {
    /// Fields recorded at once.
    fields: usize,
    steps: u64,
    /// Bytes that the streams hold, all together.
    decoded: u64,
}

impl Context {
    /// Makes these bytes the stream being read, the first of them at the
    /// address `start`, and gives that address.
    fn read(&mut self, start: u64, bytes: &[u8]) -> i64 {
        // Not a place of the buffer unless the stream starts at 0, as the
        // input alone does: it is only ever used with an address of the
        // stream added to it, by generated code.
        self.input = bytes.as_ptr().wrapping_sub(start as usize);
        self.input_len = bytes.len() as u64;
        self.base = start;
        start as i64
    }
}

/// What the list of spans holds where none is to be written, to see that
/// none was: no plan has a field of this number.
const NONE: Span = Span {
    start: 0,
    end: 0,
    field: u32::MAX,
    inside: 0,
};

impl Host<'_> {
    /// Whether there were ever more spans than there may be. Room is made
    /// for all the fields of a rule at once, so there may be room for more
    /// than that: the first place past it is then one of [`Host::marks`].
    fn passed(&self) -> bool {
        let (past, end) = self.marks;
        debug_assert!(end.is_none_or(|end| self.kept(end)), "past the room");
        past.is_some_and(|past| !self.kept(past))
    }

    fn kept(&self, mark: usize) -> bool {
        // SAFETY: there is room for more spans than this, and `grow` wrote
        // this one when it made that room.
        unsafe { (*self.spans.as_ptr().add(mark)).field == NONE.field }
    }
}

/// Makes room for more spans: [`emit::Grow`].
///
/// # Safety
///
/// `context` is as for [`decode`], and each span below `span_len` was
/// written whole.
unsafe extern "C" fn grow(context: *mut Context, more: i64) -> i64 {
    // SAFETY: as in `decode`.
    let context = unsafe { &mut *context };
    // SAFETY: as in `decode`.
    let host = unsafe { &mut *context.host.cast::<Host<'_>>() };
    let written = context.span_len as usize;
    if host.passed() {
        return emit::SPANS_FULL;
    }
    // SAFETY: there is room for `span_cap` of them, which is never passed,
    // and the caller says that these were written.
    unsafe { host.spans.set_len(written) };
    let room = more_room(written).min(host.fields);
    let room = room.max(written + more as usize);
    let watched = cfg!(debug_assertions);
    host.spans
        .reserve_exact(room + usize::from(watched) - written);
    // They are the list's again when the run is over.
    host.spans.clear();
    host.marks = (
        (room > host.fields).then_some(host.fields),
        watched.then_some(room),
    );
    for mark in [host.marks.0, host.marks.1].into_iter().flatten() {
        // SAFETY: there is room for more spans than this.
        unsafe { host.spans.as_mut_ptr().add(mark).write(NONE) };
    }
    context.spans = host.spans.as_mut_ptr();
    context.span_cap = room as u64;
    0
}

/// Decodes the bytes of a view for generated code, or finds the stream a
/// view is of: [`emit::Decode`]. Both are done by what the reference engine
/// asks, `Streams::decode` and `Streams::around`: the same bytes, the same
/// steps taken, the same place to give up.
///
/// # Safety
///
/// `context` is the context of a run started by [`Program::run_within`],
/// which no one else reads or writes during the call, and `host` in it is
/// the [`Host`] of that run. For [`decoding::KEY`], for
/// [`decoding::FUNCTION`] and for [`decoding::TYPE`], `a` is the address of
/// `b` bytes that may be read during the call, and that nothing writes
/// meanwhile. For the second, they are what [`function::written`] wrote, and
/// `given` in the context holds the numbers of each argument they say, then
/// one number more. For the third, they are what [`function::written_type`]
/// wrote, with the same numbers. For both, each span below `span_len` was
/// written whole.
unsafe extern "C" fn decode(
    context: *mut Context,
    pos: i64,
    limit: i64,
    kind: i64,
    a: i64,
    b: i64,
) -> i64 {
    // SAFETY: the caller says so. Generated code keeps nothing of the
    // context in a register over a call: it reads it again after.
    let context = unsafe { &mut *context };
    // SAFETY: `run_within` put there the address of a `Host` that lives
    // as long as the run and that it does not touch until the run is over.
    let host = unsafe { &mut *context.host.cast::<Host<'_>>() };
    if kind == decoding::VIEW {
        return match host.streams.around(host.input, pos, limit) {
            Some(around) => context.read(around.start, around.bytes),
            None => emit::FAIL,
        };
    }
    if kind == decoding::OPEN || kind == decoding::AGAIN {
        let given = context.given.as_ptr().cast::<i64>();
        host.opened.keep(context.opened as usize);
        let same = Same {
            rule: a as u64,
            pos: pos as u64,
            limit: limit as u64,
            // SAFETY: for these kinds generated code wrote that many numbers
            // at the start of `given`, just before this call: `Emit::same`. A
            // checked plan has no more of them than there are places, and
            // nothing writes there before this function returns.
            numbers: unsafe { std::slice::from_raw_parts(given, b as usize) },
        };
        if kind == decoding::OPEN {
            host.opened.open(same, context.span_len);
            context.opened += 1;
            return 0;
        }
        let (steps, found) = host.opened.find(same);
        if context.steps < steps {
            return emit::TOO_LONG;
        }
        context.steps -= steps;
        return found.map_or(emit::FAIL, |spans| spans as i64);
    }
    let (named, args, at, typed);
    // What the run recorded so far, for a function that is handed some of
    // it.
    let spans = match kind {
        // SAFETY: `run_from` put there the address of a list that has room
        // for `span_cap` of them, which it does not touch until the run is
        // over. Generated code wrote each of those below `span_len`, all four
        // words, before it raised that number, and writes none during this
        // call.
        decoding::FUNCTION | decoding::TYPE => unsafe {
            std::slice::from_raw_parts(context.spans, context.span_len as usize)
        },
        _ => &[],
    };
    let levels = |depth: i64| MAX_DEPTH.saturating_sub(depth as usize);
    let given = context.given.as_mut_ptr().cast::<i64>();
    // SAFETY: generated code writes a number at each place that is asked for
    // here, just before this call: see each kind that asks. There are fewer
    // of them than there are places.
    let number = |index: usize| unsafe { given.add(index).read() };
    let how = match kind {
        decoding::XOR => How::Xor(a),
        decoding::ROTATE => How::Rotate(a),
        decoding::LAYER => How::Layer(a),
        decoding::KEY_AT => How::KeyAt { pos: a, len: b },
        // SAFETY: for this kind generated code hands the address and the
        // length of a constant key, which stands among the tables of its
        // unit: `Emit::constant`. The program keeps them, and nothing writes
        // them, as long as it runs.
        decoding::KEY => {
            How::Key(unsafe { std::slice::from_raw_parts(a as *const u8, b as usize) })
        }
        decoding::FUNCTION => {
            // SAFETY: for this kind generated code hands the address and
            // the length of what `emit::Tables` holds for this call, in the
            // tables of its unit: `Emit::function`. The program keeps them,
            // and nothing writes them, as long as it runs.
            let written = unsafe { std::slice::from_raw_parts(a as *const u8, b as usize) };
            // The code wrote the numbers of each argument it says in
            // `written`, one after the other, and no other is asked for. As
            // for the number of a codec below: there is no other writing.
            match function::read(written, number) {
                Some(read) => (named, args, at) = read,
                None => return emit::FAIL,
            }
            How::Function {
                functions: host.functions,
                name: named,
                args: &args,
                spans,
                levels: levels(at.depth),
                called_for: at.called_for,
            }
        }
        decoding::TYPE => {
            // SAFETY: as for a function, in `Emit::op`.
            let written = unsafe { std::slice::from_raw_parts(a as *const u8, b as usize) };
            // As for a function, and after those where the run calls it.
            match function::read_type(written, number) {
                Some(read) => typed = read,
                None => return emit::FAIL,
            }
            How::Type(Typed {
                functions: host.functions,
                name: typed.name,
                args: &typed.args,
                asked: &typed.asked,
                spans,
                levels: levels(typed.at.depth),
                called_for: typed.at.called_for,
            })
        }
        // The number of a codec is its place among all of them.
        _ => match usize::try_from(a)
            .ok()
            .and_then(|number| Codec::ALL.get(number))
        {
            Some(codec) => How::Codec(*codec),
            None => return emit::FAIL,
        },
    };
    let (pos, limit) = (pos as u64, limit as u64);
    host.streams.turn(context.trying != 0);
    let decoded = (host.streams).decode(host.input, how, pos, limit, &mut context.steps);
    match decoded {
        Ok(Ok(index)) => {
            let stream = host.streams.get(index);
            if kind == decoding::TYPE {
                // SAFETY: the first of the places of `given`, whose numbers
                // were all read.
                unsafe { given.write(stream.read.end as i64) };
            }
            context.read(stream.start, &stream.bytes)
        }
        Ok(Err(_)) => emit::FAIL,
        Err(over) => host.over(over),
    }
}

/// Makes bytes for generated code: [`emit::Making`]. The making itself is
/// that of the reference engine, `Streams::make`: the same bytes, the same
/// steps taken, the same place to give up.
///
/// # Safety
///
/// `context` is as for [`decode`]. `address` is that of `len` bytes that may
/// be read during the call, and that nothing writes meanwhile: what
/// [`make::written`] wrote. `given` in the context holds each number that
/// goes with them.
unsafe extern "C" fn make(context: *mut Context, address: i64, len: i64) -> i64 {
    // SAFETY: the caller says so. Generated code keeps nothing of the
    // context in a register over a call: it reads it again after.
    let context = unsafe { &mut *context };
    // SAFETY: as in `decode`.
    let host = unsafe { &mut *context.host.cast::<Host<'_>>() };
    // SAFETY: generated code hands the address and the length of what
    // `emit::Tables` holds for this call, in the tables of its unit:
    // `Emit::making`. The program keeps them, and nothing writes them, as
    // long as it runs.
    let written = unsafe { std::slice::from_raw_parts(address as *const u8, len as usize) };
    let given = context.given.as_mut_ptr().cast::<i64>();
    // SAFETY: just before this call the code wrote there each number that
    // the pieces and the changes in `written` work with, one after the
    // other. No other place is asked for, and a checked plan has fewer of
    // them than there are places.
    let number = |index: usize| unsafe { given.add(index).read() };
    let Some((parts, turns)) = make::read(written, number) else {
        // `written` is what `make::written` wrote: there is no other.
        return emit::FAIL;
    };
    host.streams.turn(context.trying != 0);
    match (host.streams).make(host.input, &parts, &turns, &mut context.steps) {
        Ok(Ok(index)) => {
            let stream = host.streams.get(index);
            // SAFETY: the first of the places of `given`, whose numbers were
            // all read.
            unsafe { given.write(stream.bytes.len() as i64) };
            stream.start as i64
        }
        Ok(Err(_)) => emit::FAIL,
        Err(over) => host.over(over),
    }
}

/// `NumOp::FRem` for generated code: [`emit::Remainder`]. It is the
/// definition that the reference engine works with.
extern "C" fn remainder(a: i64, b: i64) -> i64 {
    NumOp::FRem.apply(a, b)
}

/// A plan compiled to machine code.
pub struct Program {
    /// The code of each rule. Records point into it and into its tables.
    codes: Vec<Arc<Code>>,
    /// One record per rule, one after the other, that of the first rule
    /// first. Never changed or moved once the program is put together.
    records: Vec<u64>,
    /// What `Op::Decode` calls by name.
    functions: Functions,
}

impl Program {
    /// Compiles a plan by itself, sharing code with no other program.
    pub fn compile(plan: &Plan) -> Result<Program, CompileError> {
        Units::new().compile(plan)
    }

    /// Compiles a plan from the text [`ir`] gave for it. See
    /// [`Units::learn`]: a unit without a text is compiled from the plan.
    pub fn from_ir(plan: &Plan, texts: &[(Hash, String)]) -> Result<Program, CompileError> {
        let units = Units::new();
        units.learn(plan, texts)?;
        units.compile(plan)
    }

    /// Puts a program together: the record of each rule gets the address
    /// of the code and of the record of every rule it calls, and whether
    /// each of its counted repetitions may have more rounds than bytes.
    fn link(plan: &Plan, units: &[Unit], codes: Vec<Arc<Code>>) -> Program {
        let counted: Vec<Vec<&Op>> = (plan.rules.iter())
            .map(|rule| rule.body.counted())
            .collect();
        let moves = plan.moves();
        let mut starts = Vec::with_capacity(units.len());
        let mut words = 0;
        for (unit, counted) in units.iter().zip(&counted) {
            starts.push(words);
            words += record::words(unit.calls.len(), unit.fields.len(), counted.len());
        }
        let mut records = vec![0u64; words];
        let base = records.as_ptr();
        for (((unit, code), start), counted) in units.iter().zip(&codes).zip(&starts).zip(&counted)
        {
            let record = &mut records[*start..];
            record[record::TABLES] = code.tables.as_ptr() as u64;
            for (number, called) in unit.calls.iter().enumerate() {
                let word = record::code(number);
                record[word] = codes[*called].start as u64;
                record[word + 1] = base.wrapping_add(starts[*called]) as u64;
            }
            for (number, field) in unit.fields.iter().enumerate() {
                record[record::field(unit.calls.len(), number)] = u64::from(*field);
            }
            for (number, body) in counted.iter().enumerate() {
                let word = record::rounds(unit.calls.len(), unit.fields.len(), number);
                record[word] = match body.moves(&moves) {
                    true => 0,
                    false => i64::MAX as u64,
                };
            }
        }
        Program {
            codes,
            records,
            functions: Functions::new(),
        }
    }

    /// The same program, given the functions that the plan names. The code
    /// is what it was: it holds their names. A run that comes to one that
    /// was not given ends with [`Error::Function`], as in the reference
    /// engine (`trame_core::plan::run_with`).
    pub fn with_functions(self, functions: Functions) -> Program {
        Program { functions, ..self }
    }

    /// Runs the program over an input. `Ok(None)` means the input does not
    /// match. The answer is that of `trame_core::plan::run` for the plan.
    pub fn run(&self, input: &[u8]) -> Result<Option<Parsed>, Error> {
        let (mut spans, mut streams) = (Vec::new(), Vec::new());
        let end = self.run_into(input, &mut spans, &mut streams)?;
        let parsed = |end| Parsed {
            end,
            spans,
            streams,
        };
        Ok(end.map(parsed))
    }

    /// As [`Program::run`], with the spans and the streams written into
    /// lists the caller keeps from one run to the next. The lists are
    /// emptied first; they hold the spans and the streams only when the
    /// answer is `Ok(Some(end))`.
    pub fn run_into(
        &self,
        input: &[u8],
        spans: &mut Vec<Span>,
        streams: &mut Vec<Stream>,
    ) -> Result<Option<usize>, Error> {
        let most = most_steps(input.len());
        self.run_bounded(input, spans, streams, most).0
    }

    /// As [`Program::run_into`], taking `most` steps at most in place of
    /// what [`most_steps`] says. The number is how many steps the run took:
    /// the answer and the number are those of
    /// `trame_core::plan::run_bounded`.
    pub fn run_bounded(
        &self,
        input: &[u8],
        spans: &mut Vec<Span>,
        streams: &mut Vec<Stream>,
        most: u64,
    ) -> (Result<Option<usize>, Error>, u64) {
        let bounds = Bounds {
            fields: MAX_FIELDS,
            steps: most,
            decoded: most_decoded(input.len()),
        };
        self.run_within(input, spans, streams, bounds)
    }

    /// Runs the plan inside another run, as
    /// [`Ready::run_inside`](trame_core::plan::Ready::run_inside) does.
    pub fn run_inside(&self, input: &[u8], left: &mut Left) -> Result<Option<Parsed>, Error> {
        let bounds = Bounds {
            fields: MAX_FIELDS,
            steps: left.steps,
            decoded: most_decoded(input.len()),
        };
        let depth = MAX_DEPTH.saturating_sub(left.levels);
        let (mut spans, mut streams) = (Vec::new(), Vec::new());
        let (end, steps) = self.run_from(Some(depth), input, &mut spans, &mut streams, bounds);
        left.steps -= steps;
        let parsed = |end| Parsed {
            end,
            spans,
            streams,
        };
        Ok(end?.map(parsed))
    }

    /// As [`Program::run_bounded`], within bounds that are all given.
    fn run_within(
        &self,
        input: &[u8],
        spans: &mut Vec<Span>,
        streams: &mut Vec<Stream>,
        bounds: Bounds,
    ) -> (Result<Option<usize>, Error>, u64) {
        self.run_from(None, input, spans, streams, bounds)
    }

    /// The same, inside another run when it says how deep that one is:
    /// [`MAX_DEPTH`] levels at most. What it tries then has no steps of its
    /// own.
    fn run_from(
        &self,
        inside: Option<usize>,
        input: &[u8],
        spans: &mut Vec<Span>,
        streams: &mut Vec<Stream>,
        bounds: Bounds,
    ) -> (Result<Option<usize>, Error>, u64) {
        let Bounds { fields, steps, .. } = bounds;
        spans.clear();
        streams.clear();
        // SAFETY: `start` is the finished code of the first rule, which
        // `emit` built with the signature
        // (context, record, position, limit, depth) -> result, five 64-bit
        // integers in the default calling convention of this machine, which
        // for integers is that of `extern "C"`. A checked plan gives its
        // first rule no parameter.
        let entry = unsafe { std::mem::transmute::<*const u8, Entry>(self.codes[0].start) };
        let (start, room) = (spans.as_mut_ptr(), spans.capacity().min(fields));
        let mut host = Host {
            input,
            spans,
            fields,
            marks: (None, None),
            streams: Streams::new(input.len(), bounds.decoded),
            functions: &self.functions,
            broken: None,
            opened: Opened::default(),
        };
        let mut context = Context {
            input: input.as_ptr(),
            spans: start,
            span_len: 0,
            span_cap: room as u64,
            input_len: input.len() as u64,
            steps,
            base: 0,
            decode,
            host: (&raw mut host).cast(),
            remainder,
            make,
            grow,
            given: MaybeUninit::uninit(),
            apart: steps,
            trying: inside.is_some().into(),
            opened: 0,
        };
        // SAFETY: the code of every rule was generated by `emit` from a
        // checked plan, or is the text `ir` printed for the same unit,
        // or was read from a store, which is trusted to hold what this
        // same program generated for the same unit on the same kind of
        // machine: the name of an entry covers all of that. It reads
        // bytes only at `context.input` plus an address, from its
        // position to a limit, both addresses of the stream being read:
        // the input at first, whose addresses are its offsets,
        // `context.input` being its start. The limit starts at
        // `input.len()`, `Op::Sub` only shrinks it, and `Op::At` sets it
        // to a number it has just found to be `base + input_len` of the
        // context at most, and the position to one between `base` and
        // that limit; or, in a plan that has streams, to those for which
        // `decode` has just put in the context the stream that both are
        // of, in that order: the input, or a buffer that `host` keeps,
        // as below. Each read, of one byte or of several, comes after
        // a comparison of what it takes with what is left to the limit.
        // `Op::Decode` calls `context.decode`, which is `decode` above,
        // with the context it was handed, and for a constant key the
        // address and the length of the key, which `emit` put among the
        // tables of the unit. For a function that is not in the plan,
        // these are the address and the length of what `emit` wrote for
        // that call in the same tables, and the code has just written
        // in `given` the one or two numbers of each argument that says,
        // and the two that say where it is: a checked plan hands
        // `MAX_ARGS` arguments at most, and `given` has places for two
        // of each and these, which `emit` asserts. A type that is not in
        // the plan is said the same way. For both, `decode` reads the
        // spans below `span_len`, each of which the code wrote whole
        // before it counted it.
        // For a type the first place of `given` says, when that call
        // gives a stream, where the bytes that were read end: an address
        // from the position to the limit that the call was given. The
        // code reads it there before any other call, and what follows
        // the body goes on from it. When that
        // call gives a stream, the context says where its bytes are,
        // the address of the first and how many: a buffer that `host`
        // keeps, and never changes, until this function has the answer,
        // so past every read. The body then runs from that
        // first address to the end of the stream as the whole run does
        // over the input, and the three words of the context are put
        // back as they were before what follows the body reads again,
        // whether it matched or not. The body of an `Op::At` that goes
        // to another stream runs between two addresses of that one, and
        // the same three words are put back after it. Code that returns
        // a result that ends the run reads nothing more, unless an
        // `Op::Tried` that it is in stops that result: this one keeps
        // the three words, the number of spans and that of what is being
        // read from before what it tries, in its own frame, and puts them
        // back before it runs anything else. `Op::Open` and `Op::Again`
        // call `decode` too, with the address of the record of a rule of
        // this program, which is only compared there, and how many
        // numbers the code has just written in `given`: `MAX_SLOTS` at
        // most in a checked plan. They put nothing in the context but
        // how much is being read and the steps left, which are part of
        // no address. It writes spans only below `span_cap`, the
        // capacity of the list of the host at most, each whole before
        // `span_len` counts it. Where there is no more room it calls
        // `context.grow`, which is `grow` above, and it reads where the
        // spans are again after whatever may have moved them. It writes
        // what a rule gives back only in `given`, at the index of each number: a
        // checked rule gives `MAX_SLOTS` at most. `given` starts with
        // nothing written. Generated code reads there, after a call that
        // matched and before any other, one number for each place the
        // call has; `decode` reads what was written for it, above. A
        // checked plan gives a call as many places as the rule it calls
        // gives numbers, and that rule wrote each of them before it
        // returned.
        // `NumOp::FRem` calls `context.remainder`, which is `remainder`
        // above, with two numbers and nothing else.
        // `Op::Make` calls `context.make`, which is `make` above, with
        // the context it was handed and the address and the length of
        // what `emit` wrote for it among the tables of the unit, once it
        // has written in `given` each number that goes with that: two
        // for each piece and each change of a checked plan at most, which
        // are fewer than `MAX_SLOTS`. When that call gives a stream, the
        // first place of `given` says how long it is, and the code reads
        // it there before any other call; the stream being read is the
        // same as before. Its start and its length are numbers to the
        // code, which reads no byte with them but as said of `Op::At`.
        // The steps left are a number of the context, read and written
        // there alone, and so are the steps of what is tried and whether
        // something is: they are part of no address. How deep the run
        // is where it starts, `MAX_DEPTH` at most, is compared with
        // that bound before each rule runs, the first included, and is
        // part of no address. Of its record it reads the words `link` filled
        // for its unit and no other: the address of its tables, which
        // it reads only at a place `emit` put the 256 bytes of a set,
        // plus a byte, all inside them, and hands to `decode` and `make`
        // only as said above; the code and the record of each
        // rule it calls, both kept by this program as long as it lives,
        // the code having the signature the call gives it since a
        // checked plan passes each rule as many arguments as it takes;
        // its fields; a number for each of its counted repetitions,
        // which bounds rounds and no address. It keeps no pointer after
        // it returns. A slice is never longer than `isize::MAX`, so the
        // length fits.
        let end = unsafe {
            entry(
                &mut context,
                self.records.as_ptr(),
                0,
                input.len() as i64,
                inside.unwrap_or(0) as i64,
            )
        };
        let answer = match end {
            // Whatever came after: the reference engine had stopped there.
            _ if host.passed() => Err(Error::TooManyFields),
            emit::SPANS_FULL => Err(Error::TooManyFields),
            emit::TOO_DEEP => Err(Error::TooDeep),
            emit::TOO_LONG => {
                // The steps of a run of bytes may be asked for at once.
                context.steps = 0;
                Err(Error::TooManySteps { most: steps })
            }
            emit::TOO_MUCH => Err(Error::TooMuchDecoded {
                most: bounds.decoded,
            }),
            emit::FAIL => Ok(None),
            // `decode` says which function it was where it gives this.
            emit::BROKEN | emit::GAVE_UP => host
                .broken
                .map_or(Ok(None), |broken| Err(Error::Function(broken))),
            end => {
                // SAFETY: the code wrote the four fields of every span
                // below `span_len`, which it never raises past
                // `span_cap`, the capacity of this list at most.
                unsafe { host.spans.set_len(context.span_len as usize) };
                *streams = host.streams.into_list();
                Ok(Some(end as usize))
            }
        };
        // Those of what was tried and the others, whichever is which.
        (answer, (steps - context.steps) + (steps - context.apart))
    }
}

/// The room for spans where there was some for `capacity`. It grows
/// fourfold: few of them are ever moved.
fn more_room(capacity: usize) -> usize {
    capacity.saturating_mul(4).max(256)
}
