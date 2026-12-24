//! Compiled units on disk: taken up as they were left, and only when they
//! are whole and were made by the same generator for the same machine.

use super::*;
use crate::store::{Found, Loose, Maker, Store};
use crate::tier::taking;
use crate::{Code, Counts, emit, machine};
use cranelift_codegen::ir::{ExtFuncData, ExternalName, InstBuilder, LibCall, UserFuncName};
use cranelift_frontend::{FunctionBuilder, FunctionBuilderContext};
use std::mem::{offset_of, size_of};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

/// A directory that is removed at the end of the test, passed or not.
pub(super) struct Dir(PathBuf);

impl Dir {
    pub(super) fn new() -> Dir {
        static NUMBER: AtomicUsize = AtomicUsize::new(0);
        let number = NUMBER.fetch_add(1, Ordering::Relaxed);
        let name = format!("trame-jit-test-{}-{number}", std::process::id());
        let dir = Dir(std::env::temp_dir().join(name));
        // Left by a process that had the same number and was killed.
        let _ = std::fs::remove_dir_all(&dir.0);
        dir
    }

    pub(super) fn units(&self) -> Units {
        Units::with_store(&self.0).unwrap()
    }

    pub(super) fn path(&self) -> &Path {
        &self.0
    }

    /// The names of the files there are.
    pub(super) fn files(&self) -> Vec<String> {
        let files = std::fs::read_dir(&self.0).unwrap();
        files
            .map(|file| file.unwrap().file_name().into_string().unwrap())
            .collect()
    }
}

impl Drop for Dir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn counts(compiled: u64, taken: u64, damaged: u64, unsaved: u64) -> Counts {
    Counts {
        compiled,
        taken,
        damaged,
        unsaved,
    }
}

fn maker() -> Maker {
    Maker::new(machine().unwrap().as_ref())
}

#[test]
fn the_known_plans_are_taken_from_the_store_and_not_compiled() {
    let dir = Dir::new();
    let first = dir.units();
    for (plan, _) in known_plans() {
        first.compile(&plan).unwrap();
    }
    let distinct = first.len() as u64;
    assert_eq!(first.counts(), counts(distinct, 0, 0, 0));
    assert_eq!(dir.files().len(), first.len());
    let second = dir.units();
    for (plan, _) in known_plans() {
        let name = plan.rules[0].name.clone();
        let program = second.compile(&plan).unwrap();
        for (index, sample) in SAMPLES.iter().enumerate() {
            agree(&plan, &program, sample, &|| {
                format!("{name} from the store, on sample {index}")
            });
        }
    }
    assert_eq!(second.counts(), counts(0, distinct, 0, 0));
    // What was forgotten is taken again: the store keeps it.
    second.clear();
    second.compile(&known::json()).unwrap();
    let json = known::json().rules.len() as u64;
    assert_eq!(second.counts(), counts(0, distinct + json, 0, 0));
    // Without a store everything is compiled.
    let alone = Units::new();
    alone.compile(&known::json()).unwrap();
    assert_eq!(alone.counts(), counts(json, 0, 0, 0));
}

/// The one unit of a small plan, stored, with what its file holds.
struct Small {
    dir: Dir,
    plan: Plan,
    path: PathBuf,
    entry: Vec<u8>,
}

fn small() -> Small {
    let (dir, plan) = (Dir::new(), one(0, field(0, bytes(ByteSet::of(b"ax")))));
    dir.units().compile(&plan).unwrap();
    let store = Store::open(&dir.0, &maker()).unwrap();
    let path = store.path(&plan.rules[0].unit().key);
    let entry = std::fs::read(&path).unwrap();
    // It has a table, so that every part of an entry has something in it.
    let name = store.name(&plan.rules[0].unit().key);
    assert_eq!(Loose::read(&entry, &name).unwrap().tables.len(), 256);
    Small {
        dir,
        plan,
        path,
        entry,
    }
}

impl Small {
    /// Puts `entry` where that of the unit is, and checks that it is not
    /// run: the unit is compiled, right, and its entry written again.
    fn refused(&self, entry: &[u8], what: &str) {
        std::fs::write(&self.path, entry).unwrap();
        let units = self.dir.units();
        let program = units.compile(&self.plan).unwrap();
        assert_eq!(units.counts(), counts(1, 0, 1, 0), "{what}");
        agree(&self.plan, &program, b"xaab", &|| what.to_string());
        self.whole(what);
    }

    /// The entry is there as it was first written, and is used.
    fn whole(&self, what: &str) {
        assert_eq!(std::fs::read(&self.path).unwrap(), self.entry, "{what}");
        let units = self.dir.units();
        units.compile(&self.plan).unwrap();
        assert_eq!(units.counts(), counts(0, 1, 0, 0), "{what}");
    }

    /// The entry with something changed before its checksum, which is made
    /// right again.
    fn resealed(&self, change: impl FnOnce(&mut Vec<u8>)) -> Vec<u8> {
        let mut entry = self.entry[..self.entry.len() - 32].to_vec();
        change(&mut entry);
        let checksum = Hash::of(&entry);
        entry.extend_from_slice(checksum.bytes());
        entry
    }
}

#[test]
fn an_entry_cut_short_is_compiled_again() {
    let small = small();
    small.whole("untouched");
    let len = small.entry.len();
    for keep in [0, 1, 31, 32, 33, len / 2, len - 33, len - 32, len - 1] {
        small.refused(&small.entry[..keep], &format!("{keep} bytes of {len}"));
    }
    let longer = [&small.entry[..], b"\0"].concat();
    small.refused(&longer, "one byte more");
}

#[test]
fn an_entry_whose_checksum_is_wrong_is_compiled_again() {
    let small = small();
    let key = small.plan.rules[0].unit().key;
    let name = Store::open(&small.dir.0, &maker()).unwrap().name(&key);
    // One bit, in every byte there is.
    for at in 0..small.entry.len() {
        let mut entry = small.entry.clone();
        entry[at] ^= 1 << (at % 8);
        assert_eq!(Loose::read(&entry, &name), None, "byte {at}");
    }
    let mut entry = small.entry.clone();
    entry[100] ^= 1;
    small.refused(&entry, "a bit of the code");
}

#[test]
fn an_entry_written_another_way_is_compiled_again() {
    let small = small();
    assert_eq!(small.resealed(|_| {}), small.entry);
    let line = b"trame machine code 1\n";
    assert!(small.entry.starts_with(line));
    let other = small.resealed(|entry| entry[line.len() - 2] = b'2');
    small.refused(&other, "another version of the writing");
    // The checksum is right, and the lengths are not those of what follows.
    let code_len = line.len() + 32 + 4;
    let longer = small.resealed(|entry| entry[code_len + 7] = 0x7f);
    small.refused(&longer, "code longer than the entry");
    let more = small.resealed(|entry| entry.push(0));
    small.refused(&more, "a byte after the tables");
    let less = small.resealed(|entry| entry.truncate(entry.len() - 1));
    small.refused(&less, "a table without its last byte");
}

/// A name for each part of what makes the code, and a maker that differs
/// by that part alone.
fn other_makers() -> Vec<(&'static str, Maker)> {
    let changed = |change: &dyn Fn(&mut Maker)| {
        let mut other = maker();
        change(&mut other);
        other
    };
    vec![
        ("Cranelift", changed(&|m| m.cranelift.push('1'))),
        ("target", changed(&|m| m.target.push('x'))),
        ("features", changed(&|m| m.features.push('x'))),
        ("settings", changed(&|m| m.settings.push('x'))),
        ("layout", changed(&|m| m.layout += 1)),
        ("code", changed(&|m| m.code += 1)),
    ]
}

#[test]
fn an_entry_made_for_another_machine_is_compiled_again() {
    let small = small();
    let key = small.plan.rules[0].unit().key;
    for (what, other) in other_makers() {
        // Beside the others it is under another name, and is not looked at.
        let units = Units::made_by(&small.dir.0, &other).unwrap();
        units.compile(&small.plan).unwrap();
        assert_eq!(units.counts(), counts(1, 0, 0, 0), "{what}");
        small.whole(what);
        // Under the name of ours, it is known for what it is.
        let theirs = Store::open(&small.dir.0, &other).unwrap().path(&key);
        assert_ne!(theirs, small.path, "{what}");
        small.refused(&std::fs::read(theirs).unwrap(), what);
    }
    // So is the entry of another unit.
    let other = one(0, field(0, end()));
    small.dir.units().compile(&other).unwrap();
    let store = Store::open(&small.dir.0, &maker()).unwrap();
    let theirs = store.path(&other.rules[0].unit().key);
    small.refused(&std::fs::read(theirs).unwrap(), "another unit");
}

/// Code from before steps were counted would run without a bound, code
/// from before a counted round could read nothing would refuse one, and
/// code from before bytes were decoded would read the input of a run where
/// the stream it is in begins.
#[test]
fn a_unit_stored_by_a_version_before_is_not_taken() {
    (1..emit::CODE).for_each(not_taken_from);
}

fn not_taken_from(version: u32) {
    let (dir, plan) = (Dir::new(), doubling(20));
    let before = Maker {
        layout: version,
        code: version,
        ..maker()
    };
    let units = Units::made_by(&dir.0, &before).unwrap();
    units.compile(&plan).unwrap();
    let stored = units.len() as u64;
    assert_eq!(units.counts(), counts(stored, 0, 0, 0));
    // As it was left, for whoever generates that code.
    let again = Units::made_by(&dir.0, &before).unwrap();
    again.compile(&plan).unwrap();
    assert_eq!(again.counts(), counts(0, stored, 0, 0));
    let ours = dir.units();
    let program = ours.compile(&plan).unwrap();
    assert_eq!(ours.counts(), counts(stored, 0, 0, 0));
    assert_eq!(program.run(b""), Err(Error::TooManySteps { most: 262_144 }));
}

#[test]
fn the_name_of_an_entry_covers_the_unit_and_all_that_made_the_code() {
    let (first, second) = (Hash::of(b"a unit"), Hash::of(b"another"));
    let dir = Dir::new();
    let mut names = Vec::new();
    let makers = other_makers().into_iter().map(|(_, other)| other);
    for maker in makers.chain([maker()]) {
        let store = Store::open(&dir.0, &maker).unwrap();
        names.extend([store.name(&first), store.name(&second)]);
        // The same parts give the same name.
        let again = Store::open(&dir.0, &maker.clone()).unwrap();
        assert_eq!(again.name(&first), store.name(&first));
    }
    // What moves from one part to the next is not the same either.
    let mut moved = maker();
    let last = moved.target.pop().unwrap();
    moved.features.insert(0, last);
    names.push(Store::open(&dir.0, &moved).unwrap().name(&first));
    let count = names.len();
    names.sort();
    names.dedup();
    assert_eq!((count, names.len()), (15, 15));
    // The parts are those of the compiler that is used.
    let (ours, machine) = (maker(), machine().unwrap());
    assert_eq!(ours.cranelift, cranelift_codegen::VERSION);
    assert!(ours.target.contains(&machine.triple().to_string()));
    assert!(ours.settings.contains("opt_level = \"speed\""));
    assert_eq!(ours.features.lines().count(), machine.isa_flags().len());
    for value in machine.isa_flags() {
        assert!(ours.features.contains(&value.to_string()), "{value}");
    }
    assert_eq!((ours.layout, ours.code), (emit::LAYOUT, emit::CODE));
}

/// Where generated code finds what it reads, for each version there was.
/// When this fails, raise `emit::LAYOUT` and add a row: a row that is there
/// is never changed.
#[test]
fn what_generated_code_reads_changes_with_its_version() {
    use crate::emit::Context;
    let ever: [(u32, &[usize]); 9] = [
        (
            1,
            &[
                0, 8, 16, 24, 32, 160, 168, // the context
                0, 8, 16, 20, 24, // a span
                0, 1, 5, 7, 11, 16, // a record
            ],
        ),
        // The steps that are left, after the length of the input.
        (
            2,
            &[
                0, 8, 16, 24, 32, 160, 168, 176, // the context
                0, 8, 16, 20, 24, // a span
                0, 1, 5, 7, 11, 16, // a record
            ],
        ),
        // The rounds of counted repetitions, after the fields.
        (
            3,
            &[
                0, 8, 16, 24, 32, 160, 168, 176, // the context
                0, 8, 16, 20, 24, // a span
                0, 1, 5, 7, 11, 16, 20, 21, // a record
            ],
        ),
        // Where the stream being read begins, what decodes and what it is
        // handed, after the steps.
        (
            4,
            &[
                0, 8, 16, 24, 32, 160, 168, 176, 184, 192, 200, // the context
                0, 8, 16, 20, 24, // a span
                0, 1, 5, 7, 11, 16, 20, 21, // a record
            ],
        ),
        // What a rule gives back, last: as many numbers as a rule may
        // give, which is more than it was.
        (
            5,
            &[
                0, 8, 16, 24, 72, 32, 40, 48, 56, 64, 2120, // the context
                0, 8, 16, 20, 24, // a span
                0, 1, 5, 7, 11, 16, 20, 21, // a record
            ],
        ),
        // What works out the remainder of floats, before what a rule gives
        // back.
        (
            6,
            &[
                0, 8, 16, 24, 80, 32, 40, 48, 56, 64, 72, 2128, // the context
                0, 8, 16, 20, 24, // a span
                0, 1, 5, 7, 11, 16, 20, 21, // a record
            ],
        ),
        // What makes bytes, at the same place.
        (
            7,
            &[
                0, 8, 16, 24, 88, 32, 40, 48, 56, 64, 72, 80, 2136, // the context
                0, 8, 16, 20, 24, // a span
                0, 1, 5, 7, 11, 16, 20, 21, // a record
            ],
        ),
        // The steps of what is tried and whether something is, after all
        // that: nothing else moved.
        (
            8,
            &[
                0, 8, 16, 24, 88, 32, 40, 48, 56, 64, 72, 80, 2136, 2144, 2152, // the context
                0, 8, 16, 20, 24, // a span
                0, 1, 5, 7, 11, 16, 20, 21, // a record
            ],
        ),
        // How much of what the host keeps is being read, after those.
        (
            9,
            &[
                0, 8, 16, 24, 88, 32, 40, 48, 56, 64, 72, 80, 2136, 2144, 2152,
                2160, // the context
                0, 8, 16, 20, 24, // a span
                0, 1, 5, 7, 11, 16, 20, 21, // a record
            ],
        ),
    ];
    let now = [
        offset_of!(Context, input),
        offset_of!(Context, spans),
        offset_of!(Context, span_len),
        offset_of!(Context, span_cap),
        offset_of!(Context, given),
        offset_of!(Context, input_len),
        offset_of!(Context, steps),
        offset_of!(Context, base),
        offset_of!(Context, decode),
        offset_of!(Context, host),
        offset_of!(Context, remainder),
        offset_of!(Context, make),
        offset_of!(Context, apart),
        offset_of!(Context, trying),
        offset_of!(Context, opened),
        size_of::<Context>(),
        offset_of!(Span, start),
        offset_of!(Span, end),
        offset_of!(Span, field),
        offset_of!(Span, inside),
        size_of::<Span>(),
        record::TABLES,
        record::code(0),
        record::code(2),
        record::field(3, 0),
        record::field(3, 4),
        record::rounds(3, 9, 0),
        record::rounds(3, 9, 4),
        record::words(3, 9, 5),
    ];
    assert_eq!(ever[ever.len() - 1], (emit::LAYOUT, &now[..]));
    for (index, (version, _)) in ever.iter().enumerate() {
        assert_eq!(*version as usize, index + 1);
    }
}

/// The code generated for the known plans and for plans drawn at random.
/// When this fails, what is generated has changed, or what is drawn: raise
/// `emit::CODE` and put the new hash here. A number raised for nothing only
/// costs units compiled once more; one that is not raised leaves the code
/// from before in every store.
#[test]
fn the_code_of_a_unit_changes_with_its_version() {
    let mut rng = Rng(0x636f_6465);
    let mut plans: Vec<Plan> = known_plans().into_iter().map(|(plan, _)| plan).collect();
    plans.extend((0..200).map(|_| drawn_plan(&mut rng)));
    let machine = machine().unwrap();
    // The only word that depends on the kind of machine.
    let conv = machine.default_call_conv().to_string();
    let mut generated = String::new();
    for rule in plans.iter().flat_map(|plan| &plan.rules) {
        let (function, tables) = emit::function(rule, &rule.unit(), machine.as_ref());
        generated += &function.display().to_string().replace(&conv, "conv");
        generated += &Hash::of(&tables.bytes()).to_string();
    }
    assert_eq!(
        (emit::CODE, &*Hash::of(generated.as_bytes()).to_string()),
        (
            10,
            "1b6971a0c80613b0a048358d2a22aa656d53e1b390fbd73452d3b546fcf36a5a"
        )
    );
}

#[test]
fn plans_drawn_at_random_agree_with_an_empty_store_and_with_a_full_one() {
    let cases = cases_to_draw(300);
    let mut rng = Rng(0x0073_746f_7265);
    let dir = Dir::new();
    let (empty, mut asked) = (dir.units(), 0);
    let drawn: Vec<(Plan, Vec<u8>)> = (0..cases)
        .map(|_| (drawn_plan(&mut rng), drawn_input(&mut rng)))
        .collect();
    let same = |units: &Units, what: &str| {
        for (case, (plan, input)) in drawn.iter().enumerate() {
            let program = units.compile(plan).unwrap();
            let alone = Program::compile(plan).unwrap();
            assert_eq!(program.run(input), alone.run(input), "{what}, case {case}");
            agree(plan, &program, input, &|| {
                format!("{what}, case {case}, input {input:?}\n{plan:?}")
            });
        }
    };
    same(&empty, "empty store");
    asked += empty.len() as u64;
    // Every unit could be stored: none refers to something outside itself.
    assert_eq!(empty.counts(), counts(asked, 0, 0, 0));
    let full = dir.units();
    same(&full, "full store");
    assert_eq!(full.counts(), counts(0, asked, 0, 0));
}

#[test]
fn a_unit_in_the_store_costs_a_plan_that_waits_little() {
    let (dir, json) = (Dir::new(), known::json());
    // One rule of five is there: the others are to be compiled.
    let whole = dir.units().cost(&json).unwrap();
    assert_eq!(whole, Units::new().cost(&json).unwrap());
    let alone = json.rules.iter().find(|rule| rule.unit().calls.is_empty());
    let mut other = one(0, lit(b"another plan"));
    other.rules.push(alone.unwrap().clone());
    other.fields = json.fields.clone();
    dir.units().compile(&other).unwrap();
    let left = whole - compiling(alone.unwrap().unit().size) + taking();
    assert_eq!(dir.units().cost(&json).unwrap(), left);
    // All five are: 100 µs, where a file of `sample.json` is expected to
    // take the reference engine 5.57 µs. Without a store it is 753 files.
    dir.units().compile(&json).unwrap();
    assert_eq!(dir.units().cost(&json).unwrap(), taking() * 5);
    let tiered = Tiered::new(json.clone(), Arc::new(dir.units())).unwrap();
    assert!(!tiered.compiled());
    assert_eq!(compiled_at(&tiered, JSON, 0, 100), Some(18));
    assert_eq!(tiered.units().counts(), counts(0, 5, 0, 0));
    // Once they are kept here they cost nothing.
    assert_eq!(tiered.units().cost(&json).unwrap(), Duration::ZERO);
}

#[test]
fn a_reader_never_sees_half_an_entry() {
    let dir = Dir::new();
    let store = Store::open(&dir.0, &maker()).unwrap();
    let key = Hash::of(b"a unit");
    // Large, so that writing one takes a while.
    let entry = |byte: u8| Loose {
        align: 16,
        code: vec![byte; 1 << 20],
        tables: vec![byte; 256],
    };
    assert_eq!(store.get(&key), Found::Nothing);
    store.put(&key, &entry(0)).unwrap();
    std::thread::scope(|scope| {
        let writers: Vec<_> = (0..2)
            .map(|byte| {
                let (store, entry) = (&store, entry(byte));
                scope.spawn(move || (0..20).for_each(|_| store.put(&key, &entry).unwrap()))
            })
            .collect();
        let mut reads = 0;
        while reads < 10 || !writers.iter().all(|writer| writer.is_finished()) {
            match store.get(&key) {
                Found::Code(found) => assert_eq!(found, entry(found.code[0])),
                other => panic!("read {reads}: {other:?}"),
            }
            reads += 1;
        }
    });
    // Nothing is left of what was being written.
    assert_eq!(dir.files(), [store.name(&key).to_string()]);
}

#[test]
fn a_store_that_takes_nothing_costs_no_program() {
    let dir = Dir::new();
    let units = dir.units();
    std::fs::remove_dir_all(&dir.0).unwrap();
    let plan = known::png();
    let program = units.compile(&plan).unwrap();
    assert_eq!(program.run(PNG), run(&plan, PNG));
    let count = units.len() as u64;
    assert_eq!(units.counts(), counts(count, 0, 0, count));
    // An entry that cannot be read is damage, and what was being written in
    // its place is not left behind.
    let small = small();
    std::fs::remove_file(&small.path).unwrap();
    std::fs::create_dir(&small.path).unwrap();
    let units = small.dir.units();
    let program = units.compile(&small.plan).unwrap();
    agree(&small.plan, &program, b"xaab", &|| "a directory".into());
    assert_eq!(units.counts(), counts(1, 0, 1, 1));
    assert_eq!(small.dir.files().len(), 1);
    // A directory that cannot be is said at once.
    let file = small.dir.0.join("file");
    std::fs::write(&file, b"").unwrap();
    let refused = |path: &Path| match Units::with_store(path) {
        Err(error @ CompileError::Store(_)) => error.to_string(),
        Err(other) => panic!("another error: {other}"),
        Ok(_) => panic!("accepted"),
    };
    let expected = format!("store of compiled units: {}: ", file.display());
    assert!(refused(&file).starts_with(&expected));
}

#[test]
fn what_is_learnt_from_a_text_is_not_stored() {
    let (dir, plan) = (Dir::new(), known::png());
    let units = dir.units();
    units.learn(&plan, &ir(&plan).unwrap()).unwrap();
    assert_eq!(units.counts(), counts(units.len() as u64, 0, 0, 0));
    assert!(dir.files().is_empty());
}

/// No unit is like that. Were one to be, its code would still run here, and
/// would not be stored: the address it holds is that of this process.
#[test]
fn code_that_refers_to_something_outside_itself_is_not_to_be_stored() {
    let build = |outside: bool| {
        let conv = machine().unwrap().default_call_conv();
        let signature = emit::signature(conv, 0);
        let name = UserFuncName::user(0, 0);
        let mut function =
            cranelift_codegen::ir::Function::with_name_signature(name, signature.clone());
        let mut context = FunctionBuilderContext::new();
        let mut b = FunctionBuilder::new(&mut function, &mut context);
        let entry = b.create_block();
        b.append_block_params_for_function_params(entry);
        b.switch_to_block(entry);
        let mut value = b.block_params(entry)[0];
        if outside {
            let signature = b.import_signature(signature);
            let called = b.import_function(ExtFuncData {
                name: ExternalName::LibCall(LibCall::Memcpy),
                signature,
                colocated: false,
                patchable: false,
            });
            value = b.ins().func_addr(cranelift_codegen::ir::types::I64, called);
        }
        b.ins().return_(&[value]);
        b.seal_all_blocks();
        b.finalize(machine().unwrap().frontend_config());
        Code::build(function, Vec::new()).unwrap().1
    };
    assert!(build(false).is_some());
    assert_eq!(build(true), None);
}
