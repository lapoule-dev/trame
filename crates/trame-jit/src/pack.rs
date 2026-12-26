//! Compiled units in one block of bytes, which a program carries in itself:
//! what was compiled when it was built is not compiled when it runs.
//!
//! A pack says which features of a processor its code was made for, then has
//! a table of the entries it holds, in the order of their names, then the
//! entries. They are those of a [`Store`](crate::store): the same writing,
//! under the same name, which covers the unit and what made its code. One
//! unit is found by its name in the table, and the others are not read.
//!
//! The code is not made for the machine that makes the pack: it uses the
//! features that the pack states ([`WANTED`]) and no other. A machine whose
//! processor has them all runs it, whatever else it has. One that lacks a
//! feature, or that is of another kind, takes nothing from the pack: what it
//! needs is compiled there, as it is without a pack.
//!
//! **The code of a pack is run, and nothing checks what it does**: a pack is
//! trusted as the program it is in is. What is only damaged is found: an
//! entry has its own hash. A name that is damaged is found under no name, and
//! features that are damaged give other names.

use crate::store::{Found, Loose, Maker, chunk, entry_name, take, take_chunk};
use crate::{CompileError, Part, Reads, generate, generator, units, write};
use cranelift_codegen::Context as Compiler;
use cranelift_codegen::isa::{self, OwnedTargetIsa, TargetIsa};
use cranelift_codegen::settings::Configurable;
use std::collections::BTreeMap;
use std::sync::{Mutex, MutexGuard, PoisonError};
use trame_core::hash::Hash;
use trame_core::plan::Plan;
use trame_core::write::writing::Writing;

/// The first line of a pack: another way of writing one has another line.
const VERSION: &[u8] = b"trame pack of units 1\n";

/// The features of a processor that the code of a pack is made for, by the
/// names that Cranelift gives them, besides what every processor of its kind
/// has: none. All units compile without, and what they lose beside the
/// features of a recent processor is hardly measured (`cargo bench -p
/// trame-jit --bench compare`, `from a pack`).
pub(crate) const WANTED: &[&str] = &[];

/// How many bytes a line of the table takes: the name of an entry, where it
/// starts after the table, and its length.
const LINE: usize = 32 + 8 + 8;

/// The code generator for machines of the kind of `like` whose processor has
/// these features, and no other that it need have. It verifies nothing: the
/// settings are part of the name of an entry, and a program built for tests
/// and one that is not take the same packs.
pub(crate) fn made_for(
    like: &dyn TargetIsa,
    features: &[&str],
) -> Result<OwnedTargetIsa, CompileError> {
    let wrong = |what: String| CompileError::Machine(what);
    let mut isa = isa::lookup(like.triple().clone()).map_err(|error| wrong(error.to_string()))?;
    for feature in features {
        isa.enable(feature)
            .map_err(|error| wrong(format!("{feature}: {error}")))?;
    }
    generator(isa, false).map_err(wrong)
}

/// Whether the processor of a machine has all of these features.
fn has_all(host: &dyn TargetIsa, features: &[&str]) -> bool {
    let has = host.isa_flags();
    (features.iter()).all(|feature| {
        has.iter()
            .any(|value| value.name == *feature && value.as_bool() == Some(true))
    })
}

/// A pack that is being made.
pub struct Packing {
    machine: OwnedTargetIsa,
    features: String,
    maker: Hash,
    /// The entries so far, by name.
    entries: Mutex<BTreeMap<Hash, Vec<u8>>>,
}

impl Packing {
    /// An empty pack for machines of the kind of this one. See the head of
    /// this file for which of them run its code.
    pub fn new() -> Result<Packing, CompileError> {
        Packing::for_features(WANTED)
    }

    pub(crate) fn for_features(features: &[&str]) -> Result<Packing, CompileError> {
        let machine = made_for(crate::machine()?.as_ref(), features)?;
        Ok(Packing {
            maker: Maker::new(machine.as_ref()).hash(),
            machine,
            features: features.join("\n"),
            entries: Mutex::default(),
        })
    }

    /// Nothing leaves it half-changed.
    fn entries(&self) -> MutexGuard<'_, BTreeMap<Hash, Vec<u8>>> {
        self.entries.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Compiles the units of a plan that are not in the pack yet. Several
    /// threads may add plans at once. Says how many units could not be put
    /// there, because their code names something outside itself: where the
    /// plan runs, they are compiled.
    pub fn add(&self, plan: &Plan) -> Result<usize, CompileError> {
        let units = units(plan)?;
        let all = plan.rules.iter().zip(&units);
        self.add_parts(all.map(|(rule, unit)| Reads { rule, unit }))
    }

    /// The same of what writes the files of a description.
    pub fn add_writing(&self, writing: &Writing) -> Result<usize, CompileError> {
        self.add_parts(write::parts(writing))
    }

    fn add_parts(&self, parts: impl IntoIterator<Item = impl Part>) -> Result<usize, CompileError> {
        let mut left = 0;
        for part in parts {
            let name = entry_name(&self.maker, &part.key());
            if self.entries().contains_key(&name) {
                continue;
            }
            // Made outside the lock: other threads go on meanwhile.
            let machine = self.machine.as_ref();
            let (function, tables) = part.function(machine);
            let mut compiler = Compiler::for_function(function);
            let (loose, outside) = generate(machine, &mut compiler, tables)?;
            match outside.is_empty() {
                true => _ = self.entries().insert(name, loose.write(&name)),
                false => left += 1,
            }
        }
        Ok(left)
    }

    /// How many units it has.
    pub fn len(&self) -> usize {
        self.entries().len()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// The pack: the same for the same units, in whatever order they were
    /// added.
    pub fn bytes(&self) -> Vec<u8> {
        let word = |number: usize| (number as u64).to_le_bytes();
        let entries = self.entries();
        let mut out = VERSION.to_vec();
        chunk(&mut out, self.features.as_bytes());
        out.extend(word(entries.len()));
        let mut at = 0;
        for (name, entry) in entries.iter() {
            out.extend(name.bytes());
            out.extend(word(at));
            out.extend(word(entry.len()));
            at += entry.len();
        }
        entries.values().for_each(|entry| out.extend(entry));
        out
    }
}

/// A pack whose code runs here.
pub(crate) struct Pack {
    maker: Hash,
    table: &'static [[u8; LINE]],
    entries: &'static [u8],
}

impl Pack {
    /// Nothing when `host` cannot run its code, or when it is no pack.
    pub fn open(bytes: &'static [u8], host: &dyn TargetIsa) -> Option<Pack> {
        let mut rest = bytes.strip_prefix(VERSION)?;
        let features = str::from_utf8(take_chunk(&mut rest)?).ok()?;
        let features: Vec<&str> = features.lines().collect();
        if !has_all(host, &features) {
            return None;
        }
        let maker = Maker::new(made_for(host, &features).ok()?.as_ref()).hash();
        let count = u64::from_le_bytes(take(&mut rest, 8)?.try_into().ok()?);
        let table = usize::try_from(count).ok()?.checked_mul(LINE)?;
        let (table, _) = take(&mut rest, table)?.as_chunks();
        Some(Pack {
            maker,
            table,
            entries: rest,
        })
    }

    /// Where the entry of this name is among the others, as the table says.
    fn place(&self, name: &Hash) -> Option<(u64, u64)> {
        let of = |line: &[u8; LINE]| line[..32].try_into().map(Hash::from_bytes).ok();
        let line = self.table.binary_search_by_key(&Some(*name), of).ok()?;
        let word = |at: usize| {
            let word = self.table[line][at..at + 8].try_into();
            word.map(u64::from_le_bytes).ok()
        };
        Some((word(32)?, word(40)?))
    }

    /// Whether there is an entry for the unit `key`, damaged or not.
    pub fn has(&self, key: &Hash) -> bool {
        self.place(&entry_name(&self.maker, key)).is_some()
    }

    pub fn get(&self, key: &Hash) -> Found {
        let name = entry_name(&self.maker, key);
        let Some((at, len)) = self.place(&name) else {
            return Found::Nothing;
        };
        let entry = || {
            let (at, len) = (usize::try_from(at).ok()?, usize::try_from(len).ok()?);
            Loose::read(self.entries.get(at..at.checked_add(len)?)?, &name)
        };
        entry().map_or(Found::Damaged, Found::Code)
    }
}
