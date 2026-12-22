//! Plans compiled to machine code with Cranelift.
//!
//! [`Program::compile`] turns a plan into native code and [`Program::run`]
//! runs it over an input. The answer is the one the reference engine of
//! `trame_core::plan` gives, for every plan and every input: same match,
//! same end, same spans, same error. The tests of this crate compare the two.
//!
//! A program can also travel. [`ir`] prints the intermediate representation
//! of a plan as text, and [`Program::from_ir`] compiles that text on a
//! machine of the same kind without building it again.
//!
//! This is the only crate of the workspace that generates code and calls
//! it, and so the only one with `unsafe`. Each use says why it is sound.

mod emit;
#[cfg(test)]
mod tests;

use cranelift_codegen::ir::Function;
use cranelift_codegen::isa::OwnedTargetIsa;
use cranelift_codegen::settings::{self, Configurable};
use cranelift_jit::{JITBuilder, JITModule};
use cranelift_module::{Linkage, Module, default_libcall_names};
use emit::Context;
use std::fmt;
use std::sync::OnceLock;
use trame_core::plan::{Error, Parsed, Plan, PlanError, Span};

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
}

impl fmt::Display for CompileError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            CompileError::Plan(error) => write!(f, "{error}"),
            CompileError::Machine(what) => write!(f, "no code generator for this machine: {what}"),
            CompileError::Ir(what) => write!(f, "intermediate representation: {what}"),
            CompileError::Codegen(what) => write!(f, "code generation: {what}"),
        }
    }
}

impl std::error::Error for CompileError {}

/// The code generator for the machine this process runs on.
fn machine() -> Result<&'static OwnedTargetIsa, CompileError> {
    static MACHINE: OnceLock<Result<OwnedTargetIsa, String>> = OnceLock::new();
    let build = || {
        let mut flags = settings::builder();
        flags
            .set("opt_level", "speed")
            .map_err(|error| error.to_string())?;
        let isa = cranelift_native::builder().map_err(str::to_string)?;
        let isa = isa
            .finish(settings::Flags::new(flags))
            .map_err(|error| error.to_string())?;
        match isa.pointer_bytes() {
            8 => Ok(isa),
            bytes => Err(format!("pointers of {bytes} bytes")),
        }
    };
    MACHINE
        .get_or_init(build)
        .as_ref()
        .map_err(|what| CompileError::Machine(what.clone()))
}

/// The intermediate representation of a plan, as text: one Cranelift
/// function per rule. The same plan gives the same text.
pub fn ir(plan: &Plan) -> Result<String, CompileError> {
    plan.check().map_err(CompileError::Plan)?;
    let (functions, _) = emit::functions(plan, machine()?.as_ref());
    Ok(functions
        .iter()
        .map(|function| function.display().to_string())
        .collect())
}

type Entry = unsafe extern "C" fn(*mut Context, i64, i64, i64) -> i64;

/// A plan compiled to machine code.
pub struct Program {
    /// Kept only to free the code when the program is dropped.
    module: Option<JITModule>,
    entry: Entry,
    tables: Vec<u8>,
}

// SAFETY: once built, a program is only read. `run` uses `entry`, a pointer
// to code that is never written again, and `tables`; it never touches
// `module`, whose only later use is to be freed by `drop`, which has
// exclusive access. Nothing in it is tied to the thread that built it.
unsafe impl Send for Program {}
// SAFETY: as above: `run` takes `&self` and shares nothing that changes.
unsafe impl Sync for Program {}

impl Program {
    /// Compiles a plan.
    pub fn compile(plan: &Plan) -> Result<Program, CompileError> {
        plan.check().map_err(CompileError::Plan)?;
        let (functions, tables) = emit::functions(plan, machine()?.as_ref());
        Program::build(functions, tables.bytes())
    }

    /// Compiles the text that [`ir`] gave for this plan, here or on another
    /// machine of the same kind.
    ///
    /// The text is trusted: a plan is checked before it runs, generated code
    /// is not. Give this only what [`ir`] printed for the same plan.
    pub fn from_ir(plan: &Plan, text: &str) -> Result<Program, CompileError> {
        plan.check().map_err(CompileError::Plan)?;
        let (expected, tables) = emit::functions(plan, machine()?.as_ref());
        let functions = cranelift_reader::parse_functions(text)
            .map_err(|error| CompileError::Ir(error.to_string()))?;
        if functions.len() != expected.len() {
            let (found, wanted) = (functions.len(), expected.len());
            return Err(CompileError::Ir(format!(
                "{found} functions for {wanted} rules"
            )));
        }
        for (index, (function, expected)) in functions.iter().zip(&expected).enumerate() {
            if function.signature != expected.signature {
                return Err(CompileError::Ir(format!(
                    "rule {index} has another signature"
                )));
            }
        }
        Program::build(functions, tables.bytes())
    }

    fn build(functions: Vec<Function>, tables: Vec<u8>) -> Result<Program, CompileError> {
        let codegen =
            |error: cranelift_module::ModuleError| CompileError::Codegen(format!("{error:?}"));
        let mut module = JITModule::new(JITBuilder::with_isa(
            machine()?.clone(),
            default_libcall_names(),
        ));
        // Rules call each other by index: a function's id is its rule's.
        let mut ids = Vec::new();
        for (index, function) in functions.iter().enumerate() {
            let id = module.declare_function(
                &format!("rule{index}"),
                Linkage::Local,
                &function.signature,
            );
            let id = id.map_err(codegen)?;
            assert_eq!(
                id.as_u32() as usize,
                index,
                "function ids follow rule indices"
            );
            ids.push(id);
        }
        let mut context = module.make_context();
        for (id, function) in ids.iter().zip(functions) {
            context.func = function;
            module.define_function(*id, &mut context).map_err(codegen)?;
            module.clear_context(&mut context);
        }
        module.finalize_definitions().map_err(codegen)?;
        let code = module.get_finalized_function(ids[0]);
        // SAFETY: `code` is the finished code of rule 0, which `emit` built
        // with the signature (context, position, limit, depth) -> result,
        // four 64-bit integers in the default calling convention of this
        // machine, which for integers is that of `extern "C"`.
        let entry = unsafe { std::mem::transmute::<*const u8, Entry>(code) };
        Ok(Program {
            module: Some(module),
            entry,
            tables,
        })
    }

    /// Runs the program over an input. `Ok(None)` means the input does not
    /// match. The answer is that of `trame_core::plan::run` for the plan.
    pub fn run(&self, input: &[u8]) -> Result<Option<Parsed>, Error> {
        let mut spans = Vec::new();
        let end = self.run_into(input, &mut spans)?;
        Ok(end.map(|end| Parsed { end, spans }))
    }

    /// As [`Program::run`], with the spans written into a list the caller
    /// keeps from one run to the next. The list is emptied first; it holds
    /// the spans only when the answer is `Ok(Some(end))`.
    pub fn run_into(&self, input: &[u8], spans: &mut Vec<Span>) -> Result<Option<usize>, Error> {
        spans.clear();
        loop {
            let mut context = Context {
                input: input.as_ptr(),
                spans: spans.as_mut_ptr(),
                span_len: 0,
                span_cap: spans.capacity() as u64,
                tables: self.tables.as_ptr(),
            };
            // SAFETY: the code was generated by `emit` from a checked plan,
            // or is the text `ir` printed for one. It reads `input` only
            // below a limit that starts at `input.len()` and only shrinks:
            // each read, of one byte or of several, comes after a
            // comparison of what it takes with what is left to that limit. It
            // writes spans only below `span_cap`, the capacity of `spans`.
            // It reads tables only at `256 * index + byte` for the indices
            // `emit` handed out, all inside `tables`. It keeps no pointer
            // after it returns. A slice is never longer than `isize::MAX`,
            // so the length fits.
            let end = unsafe { (self.entry)(&mut context, 0, input.len() as i64, 0) };
            match end {
                emit::SPANS_FULL => {
                    // Start again with more room: the run has no other effect.
                    *spans = Vec::with_capacity(more_room(spans.capacity()));
                }
                emit::TOO_DEEP => return Err(Error::TooDeep),
                emit::FAIL => return Ok(None),
                end => {
                    // SAFETY: the code wrote the three fields of every span
                    // below `span_len`, which it never raises past
                    // `span_cap`, the capacity of this list.
                    unsafe { spans.set_len(context.span_len as usize) };
                    return Ok(Some(end as usize));
                }
            }
        }
    }
}

/// The room for spans to try after `capacity` was not enough. It grows
/// fourfold, so that starting again costs a third more at most.
fn more_room(capacity: usize) -> usize {
    capacity.saturating_mul(4).max(256)
}

impl Drop for Program {
    fn drop(&mut self) {
        if let Some(module) = self.module.take() {
            // SAFETY: `entry` points into this memory and is not used again:
            // `drop` has the only reference to the program, and no run
            // outlives the `&self` it borrowed.
            unsafe { module.free_memory() };
        }
    }
}
