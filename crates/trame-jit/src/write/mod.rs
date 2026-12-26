//! What makes files from their values, compiled to machine code.
//!
//! The reference engine is `trame_core::write`: it follows a description
//! along the values, and looks names up and works expressions out as it goes.
//! Here each type of the description is compiled as a unit
//! (`trame_core::write::writing::Rule`), kept, stored and packed as those that
//! read ([`Units`]), and a structure is written by the code of its type.
//!
//! A value is found once by its name, when its structure is come to: the code
//! has it by its place. What the code does not do, it asks of the reference,
//! which does it for that field alone and as it always does, so the file is the
//! same. How often is counted, field by field ([`Program::asked`]).

mod emit;
mod host;
#[cfg(test)]
mod tests;
pub mod tier;

use std::collections::BTreeMap;
use std::rc::Rc;
use std::sync::{Arc, Mutex, PoisonError};

use cranelift_codegen::ir::{Function, Signature};
use cranelift_codegen::isa::{CallConv, TargetIsa};
use trame_core::hash::Hash;
use trame_core::write::code::{Code as Written, Run};
use trame_core::write::writing::{Rule, Writing};

use crate::{Code, CompileError, Part, Units};
use emit::tie;
use host::Running;

pub(crate) use emit::CODE;

/// How much there is to compile for a byte of the writing of a rule, next to
/// one of a rule that reads: a field that is written takes few bytes to say
/// and much code, for each way in which its value may be told.
const BYTE: usize = 12;

/// The most types that one may name, and the most fields.
const MOST: usize = 1 << 16;

impl Part for Rule {
    fn key(&self) -> Hash {
        self.key
    }

    fn size(&self) -> usize {
        self.size.saturating_mul(BYTE)
    }

    fn signature(&self, conv: CallConv) -> Signature {
        emit::signature(conv)
    }

    fn function(&self, machine: &dyn TargetIsa) -> (Function, Vec<u8>) {
        emit::function(&self.body, machine)
    }
}

/// Whether code writes the structures of a type.
fn is_part(rule: &Rule) -> bool {
    rule.is_code && rule.types.len() < MOST && rule.fields.len() < MOST
}

/// The types of a description that code writes.
pub(crate) fn parts(writing: &Writing) -> Vec<&dyn Part> {
    let parts = writing.rules.iter().filter(|rule| is_part(rule));
    parts.map(|rule| rule as &dyn Part).collect()
}

/// A field that code left to the reference: its type and its place there.
pub type Asked = BTreeMap<(usize, usize), u64>;

/// The writer of a description, as machine code.
pub struct Program {
    writing: Arc<Writing>,
    /// Kept for as long as the ties point into them.
    _codes: Vec<Option<Arc<Code>>>,
    /// The ties of all types, and where that of each starts.
    ties: Vec<u64>,
    starts: Vec<usize>,
    asked: Mutex<Asked>,
}

impl Units {
    /// Compiles what writes the files of a description, as
    /// [`Units::compile`] does for a plan.
    pub fn compile_writing(&self, writing: Arc<Writing>) -> Result<Program, CompileError> {
        let made = self.compile_parts(&parts(&writing))?;
        let code = |rule: &Rule| is_part(rule).then(|| Arc::clone(&made[&rule.key]));
        let codes = writing.rules.iter().map(code).collect();
        Ok(Program::link(writing, codes))
    }
}

impl Program {
    fn link(writing: Arc<Writing>, codes: Vec<Option<Arc<Code>>>) -> Program {
        let mut starts = Vec::with_capacity(codes.len());
        let mut words = 0;
        for rule in &writing.rules {
            starts.push(words);
            words += tie::TYPES + rule.types.len() + rule.fields.len();
        }
        let mut ties = vec![0u64; words];
        let base = ties.as_ptr();
        for (ty, (rule, code)) in writing.rules.iter().zip(&codes).enumerate() {
            let tie = &mut ties[starts[ty]..];
            if let Some(code) = code {
                tie[tie::CODE] = code.start as u64;
                tie[tie::TABLES] = code.tables.as_ptr() as u64;
            }
            tie[tie::TYPE] = ty as u64;
            let types = rule.types.iter();
            let types = types.map(|ty| base.wrapping_add(starts[*ty]) as u64);
            let fields = rule.fields.iter().map(|field| u64::from(*field));
            for (word, is) in tie[tie::TYPES..].iter_mut().zip(types.chain(fields)) {
                *word = is;
            }
        }
        Program {
            writing,
            _codes: codes,
            ties,
            starts,
            asked: Mutex::default(),
        }
    }

    /// The fields that the reference wrote while code wrote what holds them,
    /// and how many times each, since the program was made: what the code
    /// did not do.
    pub fn asked(&self) -> Asked {
        self.asked
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    fn has_asked(&self, more: Asked) {
        let mut asked = self.asked.lock().unwrap_or_else(PoisonError::into_inner);
        for (field, times) in more {
            *asked.entry(field).or_default() += times;
        }
    }

    /// The address of the tie of a type.
    fn tie(&self, ty: usize) -> u64 {
        self.ties[self.starts[ty]..].as_ptr() as u64
    }
}

// SAFETY: what the ties point at, code and tables, is only read, and is kept
// by the program itself.
unsafe impl Send for Program {}
// SAFETY: as above.
unsafe impl Sync for Program {}

impl Written for Program {
    fn writing(&self) -> &Writing {
        &self.writing
    }

    fn start(&self) -> Rc<dyn Run + '_> {
        Rc::new(Running::new(self))
    }
}
