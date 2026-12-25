//! Generated code against the reference engine.
//!
//! Every test here asks one thing: does the compiled program give the answer
//! of `trame_core::plan::run`? On the real files, on damaged copies of them,
//! on plans and inputs drawn at random, at the bounds.

use crate::emit::{Context, few_ranges, ranges, record};
use crate::tier::{compiling, due, reference};
use crate::{Bounds, CompileError, Program, Tiered, Units, ir, more_room, units};
use std::collections::HashMap;
use std::mem::offset_of;
use std::sync::Arc;
use std::time::Duration;
use trame_core::hash::Hash;
use trame_core::plan::build::*;
use trame_core::plan::{
    ByteSet, Case, Codec, Decoder, Error, MAX_DEPTH, MAX_SLOTS, Num, NumOp, Op, Parsed, Plan, Rule,
    Span, Work, known, most_decoded, most_steps, run, run_bounded, run_counted,
};
use trame_core::prim::Prim;

mod decode;
mod floats;
mod functions;
mod handed;
mod limits;
mod made;
mod opaque;
mod outside;
mod remainder;
mod same;
mod store;
mod streams_handed;
mod trees_handed;
mod tried;
mod unsigned;

const PNG: &[u8] = include_bytes!("../../trame-core/tests/data/tiny.png");
const WAV: &[u8] = include_bytes!("../../trame-core/tests/data/tiny.wav");
const JPEG: &[u8] = include_bytes!("../../trame-core/tests/data/tiny.jpg");
const BASE64: &[u8] = include_bytes!("../../trame-core/tests/data/tiny.png.b64");
const JSON: &[u8] = include_bytes!("../../trame-core/tests/data/sample.json");
const COMPACT_JSON: &[u8] = include_bytes!("../../trame-core/tests/data/compact.json");
const YAML: &[u8] = include_bytes!("../../trame-core/tests/data/sample.yaml");
const LICENCE: &[u8] = include_bytes!("../../../LICENSE");
const ZIP: &[u8] = include_bytes!("../../trame-core/tests/data/tiny.zip");

const SAMPLES: [&[u8]; 9] = [
    PNG,
    WAV,
    JPEG,
    BASE64,
    JSON,
    COMPACT_JSON,
    YAML,
    LICENCE,
    ZIP,
];

/// Each known plan with a file it matches.
fn known_plans() -> [(Plan, &'static [u8]); 8] {
    [
        (known::png(), PNG),
        (known::riff(), WAV),
        (known::jpeg(), JPEG),
        (known::base64(), BASE64),
        (known::json(), JSON),
        (known::yaml(), YAML),
        (known::ascii_lines(), LICENCE),
        (known::zip(), ZIP),
    ]
}

/// xorshift64*: the tests draw from it and from nothing else.
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        self.0.wrapping_mul(0x2545_f491_4f6c_dd1d)
    }

    fn below(&mut self, bound: usize) -> usize {
        (self.next() % bound as u64) as usize
    }

    fn one_in(&mut self, n: usize) -> bool {
        self.below(n) == 0
    }

    fn pick<T: Copy>(&mut self, items: &[T]) -> T {
        items[self.below(items.len())]
    }
}

/// How many cases a test draws: `default`, or what `TRAME_JIT_CASES` says.
fn cases_to_draw(default: usize) -> usize {
    let asked = std::env::var("TRAME_JIT_CASES")
        .ok()
        .and_then(|count| count.parse().ok());
    asked.unwrap_or(default)
}

fn agree(plan: &Plan, program: &Program, input: &[u8], what: &dyn Fn() -> String) {
    let _ = agree_within(plan, program, input, most_steps(input.len()), what);
}

/// The answer of a run that takes `most` steps at most, which must be the
/// same from both engines, and the number of steps it takes.
fn agree_within(
    plan: &Plan,
    program: &Program,
    input: &[u8],
    most: u64,
    what: &dyn Fn() -> String,
) -> (Result<Option<Parsed>, Error>, u64) {
    let (answer, _, steps) = run_bounded(plan, input, most);
    let reference = (answer, steps);
    let (mut spans, mut streams) = (Vec::new(), Vec::new());
    let (end, steps) = program.run_bounded(input, &mut spans, &mut streams, most);
    let parsed = |end| Parsed {
        end,
        spans,
        streams,
    };
    let parsed = end.map(|end| end.map(parsed));
    let compiled = (parsed, steps);
    assert!(
        compiled == reference,
        "{}\ncompiled:  {compiled:?}\nreference: {reference:?}",
        what()
    );
    if let Ok(Some(parsed)) = &reference.0 {
        assert!(parsed.end > 0 || !plan.moves()[0], "{}", what());
    }
    reference
}

/// Both engines pass with as many steps as the run takes, and give up with
/// one fewer.
fn agree_at_the_bound(
    plan: &Plan,
    program: &Program,
    input: &[u8],
    what: &dyn Fn() -> String,
) -> u64 {
    let usual = most_steps(input.len());
    let (answer, steps) = agree_within(plan, program, input, usual, what);
    // Streams that would hold too much end a run as steps do: with the
    // steps it took and no more, it has none left to find that out.
    let gives_up = matches!(
        answer,
        Err(Error::TooManySteps { .. } | Error::TooMuchDecoded { .. })
    );
    if !gives_up {
        let exact = agree_within(plan, program, input, steps, what);
        assert_eq!(exact, (answer, steps), "{}", what());
    }
    let most = steps - 1;
    let (fewer, _) = agree_within(plan, program, input, most, what);
    assert_eq!(fewer, Err(Error::TooManySteps { most }), "{}", what());
    steps
}

#[test]
fn the_known_plans_find_the_same_fields_in_real_files() {
    for (plan, own) in known_plans() {
        let name = plan.rules[0].name.clone();
        let program = Program::compile(&plan).unwrap();
        // Its own file matches, with spans: the comparison is not of two refusals.
        let parsed = program.run(own).unwrap().expect("its own file matches");
        assert_eq!(parsed.end, own.len(), "{name}");
        assert!(!parsed.spans.is_empty(), "{name}");
        // Without its fields, it stops at the same place and records
        // nothing.
        let bare = plan.bare();
        let unrecorded = Program::compile(&bare).unwrap();
        let nothing = Parsed {
            end: own.len(),
            spans: Vec::new(),
            streams: Vec::new(),
        };
        assert_eq!(unrecorded.run(own), Ok(Some(nothing)), "{name}");
        for (index, sample) in SAMPLES.iter().enumerate() {
            agree_at_the_bound(&plan, &program, sample, &|| {
                format!("{name} on sample {index}")
            });
            agree(&bare, &unrecorded, sample, &|| {
                format!("{name} without its fields on sample {index}")
            });
        }
    }
}

#[test]
fn the_known_plans_agree_on_every_beginning_of_every_file() {
    for (plan, _) in known_plans() {
        let name = plan.rules[0].name.clone();
        let program = Program::compile(&plan).unwrap();
        for (index, sample) in SAMPLES.iter().enumerate() {
            for len in 0..sample.len() {
                agree(&plan, &program, &sample[..len], &|| {
                    format!("{name} on the first {len} bytes of sample {index}")
                });
            }
        }
    }
}

/// A copy of `sample` with a few changes: bytes replaced, removed, inserted
/// or repeated, or the end cut off.
fn damaged(rng: &mut Rng, sample: &[u8]) -> Vec<u8> {
    let mut bytes = sample.to_vec();
    for _ in 0..1 + rng.below(3) {
        if bytes.is_empty() {
            break;
        }
        let at = rng.below(bytes.len());
        match rng.below(6) {
            0 => bytes[at] = rng.next() as u8,
            1 => bytes[at] ^= 1 << rng.below(8),
            2 => drop(bytes.remove(at)),
            3 => bytes.insert(at, sample[rng.below(sample.len())]),
            4 => {
                let len = rng.below(16).min(bytes.len() - at);
                let piece = bytes[at..at + len].to_vec();
                bytes.splice(at..at, piece);
            }
            _ => bytes.truncate(at),
        }
    }
    bytes
}

#[test]
fn the_known_plans_agree_on_damaged_files() {
    let cases = cases_to_draw(1_500);
    for (number, (plan, own)) in known_plans().into_iter().enumerate() {
        let name = plan.rules[0].name.clone();
        let program = Program::compile(&plan).unwrap();
        let mut rng = Rng(0x7261_6d65 + number as u64);
        let mut matched = 0;
        for case in 0..cases {
            let input = damaged(&mut rng, own);
            agree(&plan, &program, &input, &|| {
                format!("{name}, damaged file {case}: {input:?}")
            });
            matched += usize::from(program.run(&input).unwrap().is_some());
        }
        // Both answers are exercised: some damage is harmless, most is not.
        assert!(
            matched > 0 && matched < cases,
            "{name}: {matched} of {cases} still match"
        );
    }
}

#[test]
fn nesting_too_deep_is_the_same_error_at_the_same_depth() {
    let plan = known::json();
    let program = Program::compile(&plan).unwrap();
    let nested = |depth: usize| [vec![b'['; depth], vec![b']'; depth]].concat();
    let refused = |depth: &usize| run(&plan, &nested(*depth)).is_err();
    let first = (1..MAX_DEPTH)
        .find(refused)
        .expect("no depth of JSON is refused");
    for depth in [1, first - 1, first, first + 1, MAX_DEPTH, 100_000] {
        agree(&plan, &program, &nested(depth), &|| {
            format!("{depth} levels of JSON")
        });
    }
    assert!(program.run(&nested(first - 1)).unwrap().is_some());
    assert_eq!(program.run(&nested(first)), Err(Error::TooDeep));
    // A rule that calls itself without moving.
    let forever = one(0, call(0, []));
    assert_eq!(
        Program::compile(&forever).unwrap().run(b"abc"),
        Err(Error::TooDeep)
    );
    // The error is not a failure: nothing that catches failures hides it.
    for catcher in [
        choice([call(1, []), seq([])]),
        not(call(1, [])),
        many(call(1, [])),
        ahead(call(1, [])),
    ] {
        let plan = rules(vec![(0, 0, catcher), (0, 0, call(1, []))]);
        let program = Program::compile(&plan).unwrap();
        assert_eq!(program.run(b""), Err(Error::TooDeep));
        agree(&plan, &program, b"", &|| {
            "a catcher around a rule that never ends".into()
        });
    }
}

/// The sum of these numbers, added two by two so that it does not nest as
/// deep as there are numbers.
fn total(mut terms: Vec<Num>) -> Num {
    while terms.len() > 1 {
        let pairs = terms.chunks(2).map(|pair| match pair {
            [a, b] => a.clone() + b.clone(),
            _ => pair[0].clone(),
        });
        terms = pairs.collect();
    }
    terms.pop().unwrap_or(num(0))
}

/// A rule with every slot in use on both sides of a call to itself, called
/// as deep as the bound allows: the largest frames, the most of them.
fn deepest_recursion() -> Plan {
    let slots = trame_core::plan::MAX_SLOTS;
    let args: Vec<Num> = (0..slots).map(|index| slot(index) + 1).collect();
    let sum = total((0..slots).map(slot).collect());
    let body = seq([call(1, args), check(sum.above(0))]);
    let start: Vec<Num> = (0..slots).map(|index| num(index as i64)).collect();
    rules(vec![(0, 0, call(1, start)), (slots, slots, body)])
}

#[test]
fn the_deepest_recursion_runs_in_the_stack_of_an_ordinary_thread() {
    let plan = deepest_recursion();
    let program = Program::compile(&plan).unwrap();
    // 2 MiB is what Rust gives a thread by default. TRAME_TEST_STACK, in
    // bytes, is there to measure how much is really needed.
    let asked = std::env::var("TRAME_TEST_STACK")
        .ok()
        .and_then(|size| size.parse().ok());
    let thread = std::thread::Builder::new().stack_size(asked.unwrap_or(2 << 20));
    let compiled = thread
        .spawn(move || program.run(b""))
        .unwrap()
        .join()
        .unwrap();
    assert_eq!(compiled, Err(Error::TooDeep));
    assert_eq!(run(&plan, b""), Err(Error::TooDeep));
}

#[test]
fn more_spans_than_there_was_room_for_are_all_kept() {
    let plan = known::json();
    let program = Program::compile(&plan).unwrap();
    for count in [0, 1, 255, 256, 257, 1023, 1024, 1025, 20_000] {
        let numbers: Vec<String> = (0..count).map(|number| number.to_string()).collect();
        let input = format!("[{}]", numbers.join(","));
        agree(&plan, &program, input.as_bytes(), &|| {
            format!("an array of {count} numbers")
        });
        let parsed = program.run(input.as_bytes()).unwrap().unwrap();
        assert_eq!(parsed.spans.len(), count + 1);
    }
    // A list that is kept between runs is emptied, and holds the spans of the last one.
    let (mut spans, mut streams) = (Vec::new(), Vec::new());
    assert_eq!(
        program.run_into(b"[1,2,3]", &mut spans, &mut streams),
        Ok(Some(7))
    );
    assert_eq!(spans.len(), 4);
    assert_eq!(
        program.run_into(b"[1,2", &mut spans, &mut streams),
        Ok(None)
    );
    assert_eq!(
        program.run_into(b"7", &mut spans, &mut streams),
        Ok(Some(1))
    );
    assert_eq!(spans, run(&plan, b"7").unwrap().unwrap().spans);
}

/// Every text of the units of a plan, one after the other.
fn text(plan: &Plan) -> String {
    let texts = ir(plan).unwrap();
    texts.into_iter().map(|(_, text)| text).collect()
}

#[test]
fn a_unit_travels_as_text() {
    for (plan, _) in known_plans() {
        let name = plan.rules[0].name.clone();
        let texts = ir(&plan).unwrap();
        // The same unit gives the same text: it can be the value of a cache.
        assert_eq!(texts, ir(&plan).unwrap(), "{name}");
        // One text per unit, under its key, and one function per text.
        let mut keys: Vec<Hash> = plan.rules.iter().map(|rule| rule.unit().key).collect();
        keys.dedup();
        let mut distinct = keys.clone();
        distinct.sort();
        distinct.dedup();
        assert_eq!(texts.len(), distinct.len(), "{name}");
        for (key, text) in &texts {
            assert!(keys.contains(key), "{name}");
            assert_eq!(text.matches("function ").count(), 1, "{name}");
        }
        // What was learnt from the texts is not compiled from the plan.
        let units = Units::new();
        units.learn(&plan, &texts).unwrap();
        assert_eq!(units.len(), texts.len(), "{name}");
        let learnt: Vec<Arc<_>> = texts.iter().map(|(key, _)| kept(&units, key)).collect();
        let program = units.compile(&plan).unwrap();
        assert_eq!(units.len(), texts.len(), "{name}");
        for code in &program.codes {
            assert!(
                learnt.iter().any(|known| Arc::ptr_eq(known, code)),
                "{name}"
            );
        }
        // Learning again changes nothing.
        units.learn(&plan, &texts).unwrap();
        assert!(
            Arc::ptr_eq(&kept(&units, &texts[0].0), &learnt[0]),
            "{name}"
        );
        for (index, sample) in SAMPLES.iter().enumerate() {
            agree(&plan, &program, sample, &|| {
                format!("{name} from text, on sample {index}")
            });
            agree(
                &plan,
                &Program::from_ir(&plan, &texts).unwrap(),
                sample,
                &|| format!("{name} from text by itself, on sample {index}"),
            );
        }
    }
    let (png, json) = (known::png(), known::json());
    // Texts of other units are left alone, and so are units without a text.
    let units = Units::new();
    units.learn(&json, &ir(&png).unwrap()).unwrap();
    assert!(units.is_empty());
    let some = &ir(&json).unwrap()[..2];
    units.learn(&json, some).unwrap();
    assert_eq!(units.len(), 2);
    assert_eq!(units.compile(&json).unwrap().run(JSON), run(&json, JSON));
    assert_eq!(units.len(), json.rules.len());
    // A text that is not the function of its unit is refused.
    let refused = |plan: &Plan, key: Hash, text: &str| {
        let units = Units::new();
        let answer = units.learn(plan, &[(key, text.to_string())]);
        assert!(units.is_empty());
        match answer {
            Err(CompileError::Ir(what)) => what,
            Err(other) => panic!("another error: {other}"),
            Ok(()) => panic!("accepted"),
        }
    };
    let key = png.rules[0].unit().key;
    assert!(refused(&png, key, "function nonsense").contains("1:"));
    let both = text(&png);
    assert_eq!(
        refused(&png, key, &both),
        format!("2 functions for unit {key}")
    );
    assert_eq!(
        refused(&png, key, ""),
        format!("0 functions for unit {key}")
    );
    // A rule with a parameter is not a rule without one.
    let with = rules(vec![(0, 0, call(1, [num(1)])), (1, 1, seq([]))]);
    let without = one(0, seq([]));
    let key = without.rules[0].unit().key;
    let taking_one = &ir(&with).unwrap()[1].1;
    assert_eq!(
        refused(&without, key, taking_one),
        format!("unit {key} has another signature")
    );
}

/// The code kept for a unit.
fn kept(units: &Units, key: &Hash) -> Arc<crate::Code> {
    units.known().get(key).unwrap().clone()
}

#[test]
fn a_rule_already_compiled_is_not_compiled_again() {
    let units = Units::new();
    assert!(units.is_empty());
    let json = known::json();
    let first = units.compile(&json).unwrap();
    assert_eq!(units.len(), json.rules.len());
    assert!(!units.is_empty());
    let second = units.compile(&json).unwrap();
    assert_eq!(units.len(), json.rules.len());
    for (once, again) in first.codes.iter().zip(&second.codes) {
        assert!(Arc::ptr_eq(once, again));
    }
    assert_eq!(second.run(JSON), run(&json, JSON));
    // Inside one plan too: the mapping and the sequence of YAML are one
    // unit, which records another field and calls another rule in each.
    let yaml = known::yaml();
    let program = units.compile(&yaml).unwrap();
    assert_eq!(units.len(), json.rules.len() + yaml.rules.len() - 1);
    let rule = |name: &str| yaml.rules.iter().position(|rule| rule.name == name);
    let (map, seq) = (rule("map").unwrap(), rule("seq").unwrap());
    assert!(Arc::ptr_eq(&program.codes[map], &program.codes[seq]));
    assert_eq!(program.run(YAML), run(&yaml, YAML));
    let fields = |name: &str| {
        let field = yaml.fields.iter().position(|field| field == name).unwrap();
        let spans = program.run(YAML).unwrap().unwrap().spans;
        spans
            .iter()
            .filter(|span| span.field == field as u32)
            .count()
    };
    assert!(fields("map") > 0 && fields("seq") > 0);
    // A program compiled by itself shares nothing.
    let alone = Program::compile(&json).unwrap();
    assert!(!Arc::ptr_eq(&alone.codes[0], &first.codes[0]));
    // Programs keep their code when the units are forgotten.
    units.clear();
    assert!(units.is_empty());
    drop(units);
    assert_eq!(first.run(JSON), run(&json, JSON));
    assert_eq!(program.run(YAML), run(&yaml, YAML));
}

#[test]
fn a_plan_is_due_when_the_reference_engine_has_cost_what_compiling_would() {
    // Nothing to compile: due before the first run.
    assert!(due(0, 0, 0, 0));
    assert!(due(0, 0, 1_000, 0));
    // Something to compile, and nothing known of the pace of the reference
    // engine: not yet, whatever is announced.
    assert!(!due(0, 0, 1 << 40, 1));
    // What was spent, alone.
    assert!(!due(99, 10, 0, 100));
    assert!(due(100, 10, 0, 100));
    assert!(due(101, 10, 0, 100));
    // What is to come, at the pace of what came: here 5 ns a byte, then 2.5.
    assert!(!due(50, 10, 9, 100));
    assert!(due(50, 10, 10, 100));
    assert!(!due(50, 20, 19, 100));
    assert!(due(50, 20, 20, 100));
    // Numbers too large to hold are as large as can be, not small again.
    assert!(due(1 << 40, 1, 1 << 40, u64::MAX));
    assert!(due(u64::MAX, 1, u64::MAX, u64::MAX));
}

#[test]
fn what_engines_are_expected_to_take_is_computed_from_what_is_counted() {
    let nanos = |ops, bytes, runs| reference(Work { ops, bytes }, runs).as_nanos();
    assert_eq!(nanos(0, 0, 0), 0);
    assert_eq!(
        [nanos(1, 0, 0), nanos(0, 100, 0), nanos(0, 0, 1)],
        [6, 65, 150]
    );
    assert_eq!(nanos(859, 407, 1), 150 + 5_154 + 264);
    assert_eq!(nanos(u64::MAX, u64::MAX, u64::MAX), u128::from(u64::MAX));
    assert_eq!(compiling(0).as_nanos(), 100_000);
    assert_eq!(compiling(1_000).as_nanos(), 1_600_000);

    let units = Units::new();
    let cost = |plan: &Plan| units.cost(plan).unwrap();
    // What the units of a plan are expected to take, a shared one once.
    let all = |plan: &Plan| {
        let sizes: HashMap<Hash, usize> = plan
            .rules
            .iter()
            .map(|rule| (rule.unit().key, rule.unit().size))
            .collect();
        sizes
            .values()
            .map(|size| compiling(*size))
            .sum::<Duration>()
    };
    let (json, yaml) = (known::json(), known::yaml());
    assert_eq!(cost(&json), all(&json));
    assert_eq!(cost(&json).as_nanos(), 5 * 100_000 + 2_462 * 1_500);
    let rule = |name: &str| yaml.rules.iter().find(|rule| rule.name == name).unwrap();
    let each: Duration = yaml
        .rules
        .iter()
        .map(|rule| compiling(rule.unit().size))
        .sum();
    assert_eq!(cost(&yaml), each - compiling(rule("seq").unit().size));

    // Once compiled, a plan costs nothing, in whatever order its rules come,
    // and another plan costs what it does not share.
    units.compile(&json).unwrap();
    assert_eq!(cost(&json), Duration::ZERO);
    assert_eq!(cost(&shuffled(&json, &mut Rng(1))), Duration::ZERO);
    assert_eq!(cost(&yaml), all(&yaml));
    let mut longer = json.clone();
    longer.rules.push(Rule {
        name: "more".into(),
        params: 0,
        slots: 0,
        body: lit(b"more"),
        gives: Vec::new(),
    });
    assert_eq!(cost(&longer), compiling(longer.rules[5].unit().size));
    units.clear();
    assert_eq!(cost(&json), all(&json));
    assert!(matches!(
        units.cost(&one(0, call(3, []))),
        Err(CompileError::Plan(_))
    ));
}

/// Runs a tiered plan over the same file until it is compiled, checking at
/// each file that it answers as the reference engine and is compiled when
/// the rule says, not before. Gives the file it is compiled at, from one.
fn compiled_at(tiered: &Tiered, input: &[u8], corpus: u64, most: usize) -> Option<usize> {
    let plan = tiered.plan().clone();
    let (expected, work) = run_counted(&plan, input);
    let (mut spans, mut streams) = (Vec::new(), Vec::new());
    for file in 1..=most {
        let before = file as u64 - 1;
        let spent = reference(
            Work {
                ops: work.ops * before,
                bytes: work.bytes * before,
            },
            before,
        );
        assert_eq!(tiered.spent(), spent, "before file {file}");
        let bytes = input.len() as u64 * before;
        let coming = corpus.saturating_sub(bytes).max(input.len() as u64);
        let now = due(
            spent.as_nanos() as u64,
            bytes,
            coming,
            tiered.cost().as_nanos() as u64,
        );
        // By turns, the two ways to run.
        if file % 2 == 0 {
            assert_eq!(tiered.run(input), expected, "file {file}");
        } else {
            let end = tiered.run_into(input, &mut spans, &mut streams).unwrap();
            let parsed = end.map(|end| Parsed {
                end,
                spans: spans.clone(),
                streams: streams.clone(),
            });
            assert_eq!(Ok(parsed), expected, "file {file}");
        }
        assert_eq!(tiered.compiled(), now, "file {file}");
        if now {
            return Some(file);
        }
    }
    None
}

#[test]
fn a_tiered_plan_is_compiled_when_the_reference_engine_has_cost_as_much() {
    let json = known::json();
    let new = || Tiered::new(json.clone(), Arc::new(Units::new())).unwrap();
    // A file of `sample.json` is expected to take the reference engine
    // 5.57 µs, and compiling the plan 4.19 ms: 753 files.
    let tiered = new();
    assert!(!tiered.compiled());
    assert_eq!(tiered.cost().as_nanos(), 4_193_000);
    assert_eq!(compiled_at(&tiered, JSON, 0, 2_000), Some(753));
    // Machine code from there on: nothing more is spent in the reference
    // engine, and the answers are the same.
    let spent = tiered.spent();
    assert_eq!(tiered.run(JSON), run(&json, JSON));
    assert_eq!(tiered.run(b"[1,"), Ok(None));
    assert_eq!(tiered.spent(), spent);

    // Announced, 800 such files are compiled for at the second: the first
    // gives the pace of the reference engine. 700 are not worth compiling
    // for, until more of them come than were announced.
    let files = |count: u64| JSON.len() as u64 * count;
    let tiered = new();
    tiered.expect(files(800));
    assert_eq!(compiled_at(&tiered, JSON, files(800), 10), Some(2));
    let tiered = new();
    tiered.expect(files(700));
    assert_eq!(compiled_at(&tiered, JSON, files(700), 2_000), Some(753));
    // What is announced counts the runs already made.
    let tiered = new();
    assert_eq!(compiled_at(&tiered, JSON, 0, 400), None);
    tiered.expect(files(800));
    let (answer, one_run) = run_counted(&json, JSON);
    assert_eq!(tiered.run(JSON), answer);
    assert!(tiered.compiled());
    let work = Work {
        ops: one_run.ops * 400,
        bytes: one_run.bytes * 400,
    };
    assert_eq!(tiered.spent(), reference(work, 400));

    // Inputs that do not match, and errors, cost and count like the others.
    let forever = one(0, call(0, []));
    let tiered = Tiered::new(forever.clone(), Arc::new(Units::new())).unwrap();
    let mut streams = Vec::new();
    let mut spans = vec![Span {
        start: 9,
        end: 9,
        field: 9,
        inside: 0,
    }];
    assert_eq!(tiered.run(b"abc"), Err(Error::TooDeep));
    assert_eq!(
        tiered.run_into(b"abc", &mut spans, &mut streams),
        Err(Error::TooDeep)
    );
    assert!(!tiered.compiled() && tiered.spent() > Duration::ZERO);
    tiered.expect(u64::MAX);
    assert_eq!(tiered.run(b"abc"), Err(Error::TooDeep));
    assert!(tiered.compiled());
    assert_eq!(
        tiered.run_into(b"abc", &mut spans, &mut streams),
        Err(Error::TooDeep)
    );
    let tiered = new();
    assert_eq!(tiered.run_into(b"[1,", &mut spans, &mut streams), Ok(None));
    assert_eq!(spans, []);
    assert_eq!(tiered.spent(), reference(run_counted(&json, b"[1,").1, 1));

    let wrong = Tiered::new(one(0, call(3, [])), Arc::new(Units::new()));
    assert!(matches!(wrong, Err(CompileError::Plan(_))));
}

#[test]
fn a_tiered_plan_costs_what_is_left_to_compile_whoever_compiled_the_rest() {
    let (json, yaml) = (known::json(), known::yaml());
    // Nothing left to compile: machine code before the first run.
    let units = Arc::new(Units::new());
    units.compile(&yaml).unwrap();
    let ready = Tiered::new(yaml.clone(), units.clone()).unwrap();
    assert!(ready.compiled());
    assert_eq!(ready.cost(), Duration::ZERO);
    assert_eq!(ready.run(YAML), run(&yaml, YAML));
    assert_eq!(ready.spent(), Duration::ZERO);

    // A plan that waits costs less once another plan had one of its units
    // compiled, and nothing once they all are.
    let waiting = Tiered::new(json.clone(), units.clone()).unwrap();
    let whole = units.cost(&json).unwrap();
    assert_eq!(waiting.cost(), whole);
    let alone = |rule: &&Rule| rule.unit().calls.is_empty();
    let shared = json
        .rules
        .iter()
        .find(alone)
        .expect("a rule that calls none");
    let mut other = one(0, lit(b"another plan"));
    other.rules.push(shared.clone());
    other.fields = json.fields.clone();
    units.compile(&other).unwrap();
    assert!(!waiting.compiled());
    assert_eq!(waiting.cost(), whole - compiling(shared.unit().size));
    assert_eq!(waiting.run(JSON), run(&json, JSON));
    assert!(!waiting.compiled());
    units.compile(&json).unwrap();
    assert_eq!(waiting.cost(), Duration::ZERO);
    assert_eq!(waiting.run(JSON), run(&json, JSON));
    assert!(waiting.compiled());
    // And all of it again when the units are forgotten.
    let late = Tiered::new(json.clone(), Arc::new(Units::new())).unwrap();
    let cost = late.cost();
    late.units().compile(&json).unwrap();
    assert_eq!(late.cost(), Duration::ZERO);
    late.units().clear();
    assert_eq!(late.cost(), cost);
}

#[test]
fn a_tiered_plan_is_compiled_once_while_threads_run_it() {
    let json = known::json();
    let units = Arc::new(Units::new());
    let tiered = Tiered::new(json.clone(), units.clone()).unwrap();
    tiered.expect(u64::MAX);
    let expected = run(&json, JSON);
    std::thread::scope(|scope| {
        for _ in 0..4 {
            scope.spawn(|| (0..200).for_each(|_| assert_eq!(tiered.run(JSON), expected)));
        }
    });
    assert!(tiered.compiled());
    assert_eq!(units.len(), json.rules.len());
}

/// The same rules in another order, their fields numbered otherwise.
fn shuffled(plan: &Plan, rng: &mut Rng) -> Plan {
    // The first rule stays the first: it is where a plan starts.
    let mut order: Vec<usize> = (0..plan.rules.len()).collect();
    for index in (2..order.len()).rev() {
        order.swap(index, 1 + rng.below(index));
    }
    let mut place = vec![0; order.len()];
    for (new, old) in order.iter().enumerate() {
        place[*old] = new;
    }
    let turn = 1 + rng.below(plan.fields.len() + 1);
    let count = plan.fields.len() + 2;
    let renumber = |field: u32| (field + turn as u32) % count as u32;
    fn moved(op: &Op, place: &[usize], renumber: &dyn Fn(u32) -> u32) -> Op {
        let go = |op: &Op| moved(op, place, renumber);
        let boxed = |op: &Op| Box::new(moved(op, place, renumber));
        match op {
            Op::Seq(items) => Op::Seq(items.iter().map(go).collect()),
            Op::Choice(items) => Op::Choice(items.iter().map(go).collect()),
            Op::Many { min, body } => Op::Many {
                min: *min,
                body: boxed(body),
            },
            Op::Times { count, body } => Op::Times {
                count: count.clone(),
                body: boxed(body),
            },
            Op::While { more, body } => Op::While {
                more: more.clone(),
                body: boxed(body),
            },
            Op::Sub { len, body } => Op::Sub {
                len: len.clone(),
                body: boxed(body),
            },
            Op::Switch { on, cases, default } => Op::Switch {
                on: on.clone(),
                cases: cases
                    .iter()
                    .map(|case| Case {
                        lo: case.lo,
                        hi: case.hi,
                        body: go(&case.body),
                    })
                    .collect(),
                default: default.as_deref().map(boxed),
            },
            Op::Ahead(body) => Op::Ahead(boxed(body)),
            Op::Not(body) => Op::Not(boxed(body)),
            Op::Also(body) => Op::Also(boxed(body)),
            Op::At { pos, end, body } => Op::At {
                pos: pos.clone(),
                end: end.clone(),
                body: boxed(body),
            },
            Op::Decode { decoder, body } => Op::Decode {
                decoder: decoder.clone(),
                body: boxed(body),
            },
            Op::Call { rule, args, into } => Op::Call {
                rule: place[*rule],
                args: args.clone(),
                into: into.clone(),
            },
            Op::Field { field, body } => Op::Field {
                field: renumber(*field),
                body: boxed(body),
            },
            other => other.clone(),
        }
    }
    let mut fields = vec![String::new(); count];
    for (field, name) in plan.fields.iter().enumerate() {
        fields[renumber(field as u32) as usize] = name.clone();
    }
    let rules = order.iter().map(|old| Rule {
        name: format!("moved {}", plan.rules[*old].name),
        body: moved(&plan.rules[*old].body, &place, &renumber),
        ..plan.rules[*old].clone()
    });
    Plan {
        rules: rules.collect(),
        fields,
    }
}

#[test]
fn units_are_shared_by_plans_that_use_them_otherwise() {
    // A rule that records two fields and calls two rules, and two rules to
    // be called, used by one plan in one way and by another the other way.
    let pair = |first: usize, second: usize, x: u32, y: u32| {
        seq([
            field(x, call(first, [num(1)])),
            many(field(y, call(second, [num(2)]))),
            end(),
        ])
    };
    let letters = |set: &[u8]| times(slot(0), byte(ByteSet::of(set)));
    let plan = |list: Vec<(usize, usize, Op)>| Plan {
        fields: (0..6).map(|field| format!("f{field}")).collect(),
        ..rules(list)
    };
    let here = plan(vec![
        (0, 0, pair(1, 2, 0, 1)),
        (1, 1, letters(b"a")),
        (1, 1, letters(b"b")),
    ]);
    let there = plan(vec![
        (0, 0, field(5, call(3, []))),
        (1, 1, letters(b"b")),
        (1, 1, letters(b"a")),
        (0, 0, pair(1, 2, 4, 2)),
    ]);
    let units = Units::new();
    let (first, second) = (
        units.compile(&here).unwrap(),
        units.compile(&there).unwrap(),
    );
    // The three rules of the first plan, and the first rule of the second.
    assert_eq!(units.len(), 4);
    assert!(Arc::ptr_eq(&first.codes[0], &second.codes[3]));
    assert!(Arc::ptr_eq(&first.codes[1], &second.codes[2]));
    assert!(Arc::ptr_eq(&first.codes[2], &second.codes[1]));
    for input in [&b"abbbb"[..], b"baaaa", b"a", b"b", b"abb", b"aab", b""] {
        agree(&here, &first, input, &|| format!("here, {input:?}"));
        agree(&there, &second, input, &|| format!("there, {input:?}"));
    }
    // Each plan finds its own fields: what one reads as `a` then `b`s, the
    // other reads as `b` then `a`s.
    let fields = |program: &Program, input: &[u8]| {
        let spans = program.run(input).unwrap().unwrap().spans;
        spans.iter().map(|span| span.field).collect::<Vec<u32>>()
    };
    assert_eq!(fields(&first, b"abbbb"), [0, 1, 1]);
    assert_eq!(fields(&second, b"baaaa"), [5, 4, 2, 2]);
    assert_eq!(second.run(b"abbbb"), Ok(None));
}

#[test]
fn a_unit_reaches_many_rules_and_fields_and_not_too_many() {
    // Far more than one byte counts, each rule and each field its own.
    let many_of = 300;
    let mut list = vec![(
        0,
        0,
        seq((0..many_of)
            .map(|index| field(index as u32, call(1 + index, [])))
            .collect::<Vec<Op>>()),
    )];
    list.extend((0..many_of).map(|index| (0, 0, lit(&[index as u8, (index >> 8) as u8]))));
    let plan = Plan {
        fields: (0..many_of).map(|field| format!("f{field}")).collect(),
        ..rules(list)
    };
    let program = Program::compile(&plan).unwrap();
    let mut input: Vec<u8> = (0..many_of)
        .flat_map(|index| [index as u8, (index >> 8) as u8])
        .collect();
    let parsed = program.run(&input).unwrap().unwrap();
    assert_eq!(Ok(Some(parsed.clone())), run(&plan, &input));
    assert_eq!(parsed.spans.len(), many_of);
    assert_eq!(parsed.spans[299].field, 299);
    // The last rule called is the one that reads the last two bytes.
    input[2 * many_of - 1] ^= 1;
    agree(&plan, &program, &input, &|| "the last rule".to_string());
    assert_eq!(program.run(&input), Ok(None));

    // A record has room for so many rules and fields, and the plan is
    // refused past that, before anything is compiled.
    let calling = |count: usize| {
        let mut list = vec![(
            0,
            0,
            seq((0..count)
                .map(|index| call(1 + index, []))
                .collect::<Vec<Op>>()),
        )];
        list.extend((0..count).map(|_| (0, 0, end())));
        rules(list)
    };
    let recording = |count: usize| Plan {
        fields: vec![String::new(); count],
        ..one(
            0,
            seq((0..count)
                .map(|index| field(index as u32, end()))
                .collect::<Vec<Op>>()),
        )
    };
    let refusal = |plan: &Plan| match units(plan) {
        Err(CompileError::Plan(error)) => error.to_string(),
        Err(other) => panic!("another error: {other}"),
        Ok(_) => "accepted".to_string(),
    };
    assert_eq!(record::MOST, 65_536);
    assert_eq!(refusal(&calling(record::MOST)), "accepted");
    assert_eq!(
        refusal(&calling(record::MOST + 1)),
        "rule 0: 65537 rules called, at most 65536"
    );
    assert_eq!(refusal(&recording(record::MOST)), "accepted");
    assert_eq!(
        refusal(&recording(record::MOST + 1)),
        "rule 0: 65537 fields recorded, at most 65536"
    );
    let repeating = |count: usize| one(0, seq(vec![times(1, end()); count]));
    assert_eq!(refusal(&repeating(record::MOST)), "accepted");
    assert_eq!(
        refusal(&repeating(record::MOST + 1)),
        "rule 0: 65537 counted repetitions, at most 65536"
    );
    let too_many = recording(record::MOST + 1);
    assert!(matches!(
        Program::compile(&too_many),
        Err(CompileError::Plan(_))
    ));
    assert!(matches!(ir(&too_many), Err(CompileError::Plan(_))));
    assert!(matches!(
        Units::new().learn(&too_many, &[]),
        Err(CompileError::Plan(_))
    ));
    // The record of a unit: its tables, two words a call, one a field and
    // one a counted repetition.
    assert_eq!(record::words(0, 0, 0), 1);
    assert_eq!(record::words(3, 5, 2), 14);
    assert_eq!([record::rounds(0, 0, 0), record::rounds(3, 5, 1)], [1, 13]);
    assert_eq!([record::code(0), record::code(2)], [1, 5]);
    assert_eq!([record::field(0, 0), record::field(3, 4)], [1, 11]);
}

#[test]
fn a_plan_that_fails_its_check_is_not_compiled() {
    let wrong = one(0, call(3, []));
    match Program::compile(&wrong) {
        Err(CompileError::Plan(error)) => {
            assert_eq!(error.to_string(), "rule 0: call to rule 3 of 1")
        }
        _ => panic!("compiled"),
    }
    assert!(matches!(ir(&wrong), Err(CompileError::Plan(_))));
    assert!(matches!(
        Program::from_ir(&wrong, &[]),
        Err(CompileError::Plan(_))
    ));
    let units = Units::new();
    assert!(matches!(units.compile(&wrong), Err(CompileError::Plan(_))));
    assert!(matches!(
        units.learn(&wrong, &[]),
        Err(CompileError::Plan(_))
    ));
    assert!(units.is_empty());
}

#[test]
fn one_program_runs_on_several_threads_and_programs_are_freed() {
    let plan = known::json();
    let program = Program::compile(&plan).unwrap();
    let expected = run(&plan, JSON);
    std::thread::scope(|scope| {
        for _ in 0..4 {
            scope.spawn(|| (0..200).for_each(|_| assert_eq!(program.run(JSON), expected)));
        }
    });
    // Built on one thread, dropped on another.
    std::thread::spawn(move || drop(program)).join().unwrap();
    for _ in 0..50 {
        let program = Program::compile(&plan).unwrap();
        assert_eq!(
            program.run(b"[]").unwrap().map(|parsed| parsed.end),
            Some(2)
        );
    }
}

#[test]
fn literals_of_every_length_match_exactly() {
    for len in 0..=26usize {
        // Bytes that are all different, some of them above 0x7f.
        let literal: Vec<u8> = (0..len).map(|index| 0x79 + index as u8 * 5).collect();
        let plan = one(0, seq([skip(1), lit(&literal), end()]));
        let program = Program::compile(&plan).unwrap();
        let exact = [b"!", &literal[..]].concat();
        assert_eq!(
            program.run(&exact).unwrap().map(|parsed| parsed.end),
            Some(len + 1),
            "{len}"
        );
        agree(&plan, &program, &exact, &|| {
            format!("a literal of {len} bytes")
        });
        for at in 0..len {
            for flip in [0x01, 0x80] {
                let mut wrong = exact.clone();
                wrong[at + 1] ^= flip;
                assert_eq!(
                    program.run(&wrong),
                    Ok(None),
                    "{len} bytes, byte {at} changed"
                );
                agree(&plan, &program, &wrong, &|| {
                    format!("{len} bytes, byte {at} changed")
                });
            }
        }
        if len > 0 {
            // One byte short, and a view one byte short of a literal that is all there.
            assert_eq!(
                program.run(&exact[..len]),
                Ok(None),
                "{len} bytes, cut short"
            );
            let view = one(0, seq([sub(num(len as i64 - 1), lit(&literal)), skip(1)]));
            let program = Program::compile(&view).unwrap();
            assert_eq!(
                program.run(&literal),
                Ok(None),
                "{len} bytes in a view of one less"
            );
            agree(&view, &program, &literal, &|| {
                format!("{len} bytes in a view of one less")
            });
        }
    }
}

#[test]
fn compiled_code_divides_every_pair_of_edge_values_without_a_trap() {
    let edges = [
        0,
        1,
        -1,
        2,
        -2,
        3,
        -3,
        7,
        -7,
        1 << 32,
        i64::MIN,
        i64::MIN + 1,
        i64::MAX,
        i64::MAX - 1,
    ];
    for op in [NumOp::Div, NumOp::Rem] {
        let bin = |a, b| Num::Bin(op, Box::new(a), Box::new(b));
        // Operands read from the input, which the compiler cannot know.
        let word = |into| keep(Prim::U64Le, into);
        let read = one(
            3,
            seq([
                word(0),
                word(1),
                word(2),
                check(bin(slot(0), slot(1)).is(slot(2))),
            ]),
        );
        let program = Program::compile(&read).unwrap();
        // And written in the plan, which it may work out itself.
        let mut written = Vec::new();
        for a in edges {
            for b in edges {
                let wanted = op.apply(a, b);
                written.push(check(bin(num(a), num(b)).is(wanted)));
                for (answer, matches) in [(wanted, true), (wanted.wrapping_add(1), false)] {
                    let input = [a, b, answer].map(i64::to_le_bytes).concat();
                    let found = program.run(&input).unwrap();
                    assert_eq!(found.is_some(), matches, "{a} {op:?} {b} = {answer}");
                    agree(&read, &program, &input, &|| format!("{a} {op:?} {b}"));
                }
            }
        }
        let written = one(0, seq(written));
        let program = Program::compile(&written).unwrap();
        assert!(program.run(b"").unwrap().is_some(), "{op:?}");
    }
}

#[test]
fn arguments_reach_their_slots_and_the_other_slots_start_at_zero() {
    let callee = |wanted: [i64; 5]| {
        let checks = wanted
            .iter()
            .enumerate()
            .map(|(index, value)| check(slot(index).is(*value)));
        let zeroes = (5..7).map(|index| check(slot(index).is(0)));
        seq(checks
            .chain(zeroes)
            .chain([skip(slot(0) - 10)])
            .collect::<Vec<_>>())
    };
    let caller = seq([
        skip(2),
        set(1, 99),
        call(1, [num(11), num(22), slot(1) - 66, Num::Pos, Num::Left]),
    ]);
    let plan = |wanted| rules(vec![(0, 2, caller.clone()), (5, 7, callee(wanted))]);
    // Called at position 2 of 5 bytes, with 3 left.
    let right = plan([11, 22, 33, 2, 3]);
    let program = Program::compile(&right).unwrap();
    assert_eq!(
        program.run(b"abcde").unwrap().map(|parsed| parsed.end),
        Some(3)
    );
    agree(&right, &program, b"abcde", &|| "five arguments".into());
    for index in 0..5 {
        let mut wanted = [11, 22, 33, 2, 3];
        wanted[index] += 1;
        let wrong = plan(wanted);
        let program = Program::compile(&wrong).unwrap();
        assert_eq!(program.run(b"abcde"), Ok(None), "argument {index}");
        agree(&wrong, &program, b"abcde", &|| format!("argument {index}"));
    }
}

#[test]
fn what_catches_a_failure_forgets_the_spans_recorded_before_it() {
    let any = ByteSet::EMPTY.inverted();
    // Records one span and moves one byte.
    let inner = || field(0, byte(any));
    type Wrap = fn(Op) -> Op;
    let wrappers: [(&str, Wrap); 12] = [
        ("itself", |op| op),
        ("seq", |op| seq([op])),
        ("choice", |op| choice([fail(), op])),
        ("many", many1),
        ("times", |op| times(num(1), op)),
        ("sub", |op| sub(num(1), op)),
        ("case", |op| switch(peek(0), [cases(0, 255, op)])),
        ("default", |op| switch_or(num(7), [case(0, fail())], op)),
        ("field", |op| field(1, op)),
        ("call", |_| call(1, [])),
        ("not not", |op| seq([not(not(op.clone())), op])),
        ("also", |op| seq([also(op.clone()), op])),
    ];
    for (name, wrap) in wrappers {
        let recorded = || wrap(inner());
        let plain = || field(2, skip(1));
        let catchers = [
            ("choice", choice([seq([recorded(), fail()]), plain()])),
            (
                "choice, second try",
                choice([fail(), seq([recorded(), fail()]), plain()]),
            ),
            (
                "many",
                seq([many(seq([recorded(), check(Num::Pos.below(2))])), plain()]),
            ),
            ("not", seq([not(seq([recorded(), fail()])), plain()])),
            ("ahead", seq([ahead(recorded()), plain()])),
            (
                "not, matching",
                choice([seq([not(recorded()), plain()]), plain()]),
            ),
        ];
        for (catcher, body) in catchers {
            let plan = rules(vec![(0, 0, body), (0, 0, inner())]);
            let program = Program::compile(&plan).unwrap();
            let what = || format!("{name} under {catcher}");
            agree(&plan, &program, b"abc", &what);
            let parsed = program
                .run(b"abc")
                .unwrap()
                .unwrap_or_else(|| panic!("no match: {}", what()));
            // The span of `plain` is always the last, and nothing of a failed try is left before it.
            let last = parsed.spans.last().unwrap();
            assert_eq!((last.field, last.end - last.start), (2, 1), "{}", what());
            // Under `many`, the first round stands: one span, two when the
            // wrapper adds its own, none when the wrapper took every byte.
            let kept = match (catcher, name) {
                ("many", "many") => 0,
                ("many", "field" | "also") => 2,
                ("many", _) => 1,
                _ => 0,
            };
            assert_eq!(
                parsed.spans.len() - 1,
                kept,
                "{}: {:?}",
                what(),
                parsed.spans
            );
        }
    }
}

#[test]
fn reading_again_keeps_its_spans_and_does_not_move() {
    let found = |plan: &Plan, input: &[u8]| {
        let program = Program::compile(plan).unwrap();
        agree(plan, &program, input, &|| format!("{plan:?}"));
        program.run(input).unwrap().map(|parsed| {
            let spans = parsed.spans.iter();
            let spans: Vec<_> = spans
                .map(|span| (span.field, span.start, span.end))
                .collect();
            (parsed.end, spans)
        })
    };
    let plan = one(0, seq([also(field(0, lit(b"ab"))), field(1, lit(b"a"))]));
    assert_eq!(found(&plan, b"ab"), Some((1, vec![(0, 0, 2), (1, 0, 1)])));
    assert_eq!(found(&plan, b"ac"), None);
    // Through a call, where another unit records the spans.
    let body = seq([also(call(1, [])), field(1, skip(1))]);
    let plan = rules(vec![(0, 0, body), (0, 0, field(0, skip(2)))]);
    assert_eq!(found(&plan, b"ab"), Some((1, vec![(0, 0, 2), (1, 0, 1)])));
    assert_eq!(found(&plan, b"a"), None);
    // Within a view, with a slot that it sets, and under what catches a failure.
    let boxed = seq([also(seq([field(0, skip(1)), set(0, 1)])), skip(slot(0))]);
    let plan = one(1, seq([sub(num(1), boxed), field(1, skip(1))]));
    assert_eq!(found(&plan, b"ab"), Some((2, vec![(0, 0, 1), (1, 1, 2)])));
    assert_eq!(found(&one(0, sub(num(1), also(skip(2)))), b"ab"), None);
    let tried = seq([also(field(0, lit(b"a"))), lit(b"ab")]);
    let plan = one(0, choice([tried, field(1, lit(b"a"))]));
    assert_eq!(found(&plan, b"ab"), Some((2, vec![(0, 0, 1)])));
    assert_eq!(found(&plan, b"ac"), Some((1, vec![(1, 0, 1)])));
    let plan = one(0, seq([many(also(field(0, skip(1)))), field(1, skip(1))]));
    assert_eq!(found(&plan, b"a"), Some((1, vec![(1, 0, 1)])));
}

#[test]
fn reading_somewhere_else_keeps_its_spans_and_does_not_move() {
    let found = |plan: &Plan, input: &[u8]| {
        let program = Program::compile(plan).unwrap();
        agree(plan, &program, input, &|| format!("{plan:?}"));
        program.run(input).unwrap().map(|parsed| {
            let spans = parsed.spans.iter();
            let spans: Vec<_> = spans
                .map(|span| (span.field, span.start, span.end, span.inside))
                .collect();
            (parsed.end, spans)
        })
    };
    let whole = || Num::Pos + Num::Left;
    let body = seq([at(3, whole(), field(0, lit(b"de"))), field(1, lit(b"ab"))]);
    let plan = one(0, body);
    let spans = vec![(0, 3, 5, 0), (1, 0, 2, 0)];
    assert_eq!(found(&plan, b"abcde"), Some((2, spans)));
    assert_eq!(found(&plan, b"abcdx"), None);
    // Its view ends at `end`, and what is left is counted to there.
    let inside = |end: i64, body: Op| found(&one(0, at(3, end, body)), b"abcde");
    let nothing = Some((0, Vec::new()));
    assert_eq!(inside(4, lit(b"de")), None);
    assert_eq!(inside(4, lit(b"d")), nothing);
    assert_eq!(inside(4, seq([skip(1), end()])), nothing);
    assert_eq!(inside(5, seq([skip(1), end()])), None);
    assert_eq!(
        inside(5, check((Num::Pos * 10 + Num::Left).is(32))),
        nothing
    );
    // Each way of reading is bounded by it: one byte, a run, a primitive,
    // several bytes at once.
    let digits = ByteSet::span(b'0', b'9');
    let read = |end: i64, body: Op| {
        let plan = one(0, at(1, end, field(0, body)));
        found(&plan, b"x12345678901234567890").map(|(_, spans)| spans[0].2)
    };
    assert_eq!(read(3, bytes(digits)), Some(3));
    assert_eq!(read(20, bytes(digits)), Some(20));
    assert_eq!(read(1, byte(digits)), None);
    assert_eq!(read(2, byte(digits)), Some(2));
    assert_eq!(read(4, prim(Prim::U32Le)), None);
    assert_eq!(read(5, prim(Prim::U32Le)), Some(5));
    assert_eq!(read(9, lit(b"123456789")), None);
    assert_eq!(read(10, lit(b"123456789")), Some(10));
    // Both are 0 or more, and `end` is at most the length of the input, or
    // it fails. Past `end` nothing is left, as there.
    let placed = |pos: i64, end: i64| found(&one(0, at(pos, end, seq([]))), b"abcde");
    for (pos, end) in [(0, 0), (0, 5), (5, 5), (2, 2), (3, 2), (i64::MAX, 5)] {
        assert_eq!(placed(pos, end), nothing, "{pos} {end}");
    }
    let past = |body: Op| found(&one(0, at(9, 2, body)), b"abcde");
    assert_eq!(past(check((Num::Pos * 10 + Num::Left).is(20))), nothing);
    assert_eq!(past(skip(1)), None);
    let outside = [
        (0, 6),
        (6, 6),
        (-1, 5),
        (-2, -1),
        (0, -1),
        (i64::MIN, i64::MAX),
        (0, i64::MAX),
        (i64::MAX, i64::MIN),
    ];
    for (pos, end) in outside {
        assert_eq!(placed(pos, end), None, "{pos} {end}");
    }
    // Outside the view it is in, which is the same after; and through a
    // call, where another unit reads in the view it was handed.
    let out = seq([at(3, 5, call(1, [])), field(1, skip(Num::Left))]);
    let plan = rules(vec![
        (0, 0, seq([sub(2, out), skip(3)])),
        (0, 0, field(0, skip(Num::Left))),
    ]);
    let spans = vec![(0, 3, 5, 0), (1, 0, 2, 0)];
    assert_eq!(found(&plan, b"abcde"), Some((5, spans)));
    // Under what catches a failure, with a slot that it sets, and in a
    // round that it does not move.
    let tried = seq([at(1, 2, field(0, lit(b"b"))), lit(b"x")]);
    let plan = one(0, choice([tried, field(1, lit(b"a"))]));
    assert_eq!(found(&plan, b"ab"), Some((1, vec![(1, 0, 1, 0)])));
    let plan = one(1, seq([at(1, 2, set(0, 2)), field(0, skip(slot(0)))]));
    assert_eq!(found(&plan, b"abc"), Some((2, vec![(0, 0, 2, 0)])));
    let rounds = many(at(0, 1, field(0, skip(1))));
    let plan = one(0, seq([rounds, field(1, skip(1))]));
    assert_eq!(found(&plan, b"a"), Some((1, vec![(1, 0, 1, 0)])));
    // A field found there is inside the field that was being read.
    let plan = one(0, field(0, seq([skip(1), at(3, 5, field(1, skip(2)))])));
    let spans = vec![(0, 0, 1, 1), (1, 3, 5, 0)];
    assert_eq!(found(&plan, b"abcde"), Some((1, spans)));
    // A rule that reads itself there never moves: it is stopped by depth,
    // by both engines.
    let forever = one(0, at(0, 0, call(0, [])));
    let program = Program::compile(&forever).unwrap();
    assert_eq!(program.run(b""), Err(Error::TooDeep));
    assert_eq!(program.run(b""), run(&forever, b""));
}

/// The plan with what one of its rules gives back.
fn gives(mut plan: Plan, rule: usize, gives: impl Into<Vec<Num>>) -> Plan {
    plan.rules[rule].gives = gives.into();
    plan
}

#[test]
fn a_rule_gives_numbers_back_to_the_call_that_has_slots_for_them() {
    let stop = |plan: &Plan, input: &[u8]| {
        let program = Program::compile(plan).unwrap();
        agree(plan, &program, input, &|| format!("{plan:?}"));
        program.run(input).unwrap().map(|parsed| parsed.end)
    };
    // Rule 1 reads a length. It gives it back, with where it ended and how
    // much is left there.
    let header = || seq([keep(Prim::U8, 0), lit(b":")]);
    let plan = |into: [Option<usize>; 3], body: Op| {
        let first = seq([call_into(1, [], into), body]);
        let plan = rules(vec![(0, 3, first), (0, 1, header())]);
        gives(plan, 1, [slot(0), Num::Pos, Num::Left])
    };
    let sized = plan([Some(0), None, None], seq([skip(slot(0)), end()]));
    assert_eq!(stop(&sized, b"\x02:ab"), Some(4));
    assert_eq!(stop(&sized, b"\x03:ab"), None);
    // A number with no place is not kept, and the others go where the call says.
    let checks = [
        check(slot(2).is(2)),
        check(slot(1).is(3)),
        check(slot(0).is(0)),
    ];
    let placed = plan([None, Some(2), Some(1)], seq(checks));
    assert_eq!(stop(&placed, b"\x09:abc"), Some(2));
    assert_eq!(stop(&placed, b"\x09:ab"), None);
    // What is left is counted to the end of the view the call stands in.
    let boxed = seq([call_into(1, [], [Some(0)]), skip(1)]);
    let first = seq([sub(num(3), boxed), check(slot(0).is(1))]);
    let plan = gives(rules(vec![(0, 1, first), (0, 0, skip(2))]), 1, [Num::Left]);
    assert_eq!(stop(&plan, b"abcdef"), Some(3));
    // A call that fails leaves the slots as they were.
    let tried = choice([call_into(1, [], [Some(0)]), seq([])]);
    let first = seq([set(0, 4), tried, skip(slot(0))]);
    let plan = gives(rules(vec![(0, 1, first), (0, 0, lit(b"x"))]), 1, [num(1)]);
    assert_eq!(stop(&plan, b"xabcd"), Some(2));
    assert_eq!(stop(&plan, b"abcd"), Some(4));

    // What a rule gives back is its own, whatever it called: rule 2 gives 5
    // and 8, rule 1 takes the first and gives one more, and 9.
    let first = seq([
        call_into(1, [], [Some(0), Some(1)]),
        check(slot(0).is(6)),
        check(slot(1).is(9)),
    ]);
    let plan = rules(vec![
        (0, 2, first),
        (0, 1, call_into(2, [], [Some(0), None])),
        (0, 0, seq([])),
    ]);
    let plan = gives(plan, 1, [slot(0) + 1, num(9)]);
    assert_eq!(stop(&gives(plan, 2, [num(5), num(8)]), b""), Some(0));
    // A rule that calls itself counts on the way back.
    let more = seq([lit(b"a"), call_into(1, [], [Some(0)]), set(0, slot(0) + 1)]);
    let first = seq([
        call_into(1, [], [Some(0)]),
        times(slot(0), lit(b"b")),
        end(),
    ]);
    let plan = rules(vec![(0, 1, first), (0, 1, choice([more, seq([])]))]);
    let plan = gives(plan, 1, [slot(0)]);
    assert_eq!(stop(&plan, b"aaabbb"), Some(6));
    assert_eq!(stop(&plan, b"aaabb"), None);
    assert_eq!(stop(&plan, b"aabbb"), None);
    assert_eq!(stop(&plan, b""), Some(0));
    // As many numbers as a rule may give, each in its place.
    let all: Vec<Num> = (0..MAX_SLOTS as i64)
        .map(|index| num(100 + index))
        .collect();
    let into: Vec<Option<usize>> = (0..MAX_SLOTS).rev().map(Some).collect();
    let sum = total(
        (0..MAX_SLOTS)
            .map(|index| slot(index) * (index as i64 + 1))
            .collect(),
    );
    // Slot i holds what was given last but i.
    let last = 100 + MAX_SLOTS as i64 - 1;
    let expected: i64 = (0..MAX_SLOTS as i64)
        .map(|index| (last - index) * (index + 1))
        .sum();
    let first = seq([call_into(1, [], into), check(sum.is(expected))]);
    let plan = gives(rules(vec![(0, MAX_SLOTS, first), (0, 0, seq([]))]), 1, all);
    assert_eq!(stop(&plan, b""), Some(0));
}

#[test]
fn a_span_says_how_many_fields_it_holds_and_a_run_records_a_bounded_number() {
    let digit = || ByteSet::span(b'0', b'9');
    let held = |plan: &Plan, input: &[u8]| -> Vec<(u32, u32)> {
        let program = Program::compile(plan).unwrap();
        agree(plan, &program, input, &|| format!("{plan:?}"));
        let parsed = program.run(input).unwrap().expect("no match");
        let held = |span: &Span| (span.field, span.inside);
        parsed.spans.iter().map(held).collect()
    };
    // Two empty fields at the same place, one inside the first field and
    // one after it.
    let inner = seq([field(0, lit(b"a")), field(1, seq([]))]);
    let plan = one(0, seq([field(0, field(1, inner)), field(1, seq([]))]));
    assert_eq!(held(&plan, b"a"), [(0, 3), (1, 2), (0, 0), (1, 0), (1, 0)]);
    // What failed is not counted.
    let first = seq([field(1, lit(b"a")), field(1, lit(b"b")), lit(b"x")]);
    let plan = one(0, field(0, choice([first, field(1, lit(b"ab"))])));
    assert_eq!(held(&plan, b"ab"), [(0, 1), (1, 0)]);
    let round = seq([field(1, byte(digit())), lit(b",")]);
    let plan = one(0, field(0, many(round)));
    assert_eq!(held(&plan, b"1,2,3"), [(0, 2), (1, 0), (1, 0)]);
    let twice = [
        ahead(field(1, lit(b"a"))),
        also(field(1, field(0, lit(b"a")))),
        lit(b"a"),
    ];
    let plan = one(0, field(0, seq(twice)));
    assert_eq!(held(&plan, b"a"), [(0, 2), (1, 1), (0, 0)]);
    // The fields of a rule that is called are inside the field that calls.
    let called = seq([field(1, lit(b"a")), field(1, lit(b"b"))]);
    let plan = rules(vec![
        (0, 0, seq([field(0, call(1, [])), field(0, lit(b"c"))])),
        (0, 0, called),
    ]);
    assert_eq!(held(&plan, b"abc"), [(0, 2), (1, 0), (1, 0), (0, 0)]);

    // As many fields as there is room for, and no more: an error, not a
    // failure that a choice or a repetition catches.
    let within = |plan: &Plan, input: &[u8], most: usize| {
        let program = Program::compile(plan).unwrap();
        let (mut spans, mut streams) = (Vec::new(), Vec::new());
        let bounds = Bounds {
            fields: most,
            steps: most_steps(input.len()),
            decoded: most_decoded(input.len()),
        };
        let answer = (program.run_within(input, &mut spans, &mut streams, bounds)).0;
        answer.map(|end| end.map(|_| spans.len()))
    };
    let digits = one(0, seq([many(field(0, byte(digit()))), end()]));
    // Room is asked for when a field starts, whatever becomes of it: the
    // round that finds no fourth digit starts a field too.
    assert_eq!(within(&digits, b"123", 4), Ok(Some(3)));
    assert_eq!(within(&digits, b"123", 3), Err(Error::TooManyFields));
    assert_eq!(within(&digits, b"123", 0), Err(Error::TooManyFields));
    assert_eq!(within(&digits, b"12x", 3), Ok(None));
    assert_eq!(within(&one(0, lit(b"a")), b"a", 0), Ok(Some(0)));
    // More fields than the room a run starts with, and one too many.
    let long = vec![b'7'; 5000];
    assert_eq!(within(&digits, &long, 5001), Ok(Some(5000)));
    assert_eq!(within(&digits, &long, 5000), Err(Error::TooManyFields));
    let first = seq([field(0, lit(b"a")), field(0, lit(b"b")), fail()]);
    let plan = one(0, choice([first, field(1, lit(b"ab"))]));
    assert_eq!(within(&plan, b"ab", 2), Ok(Some(1)));
    assert_eq!(within(&plan, b"ab", 1), Err(Error::TooManyFields));
    let plan = one(0, choice([field(0, lit(b"a")), seq([])]));
    assert_eq!(within(&plan, b"a", 0), Err(Error::TooManyFields));
}

/// `levels` rules that call the next one twice each, and one that reads
/// nothing.
fn doubling(levels: usize) -> Plan {
    let twice = |next| (0, 0, seq([call(next, []), call(next, [])]));
    let mut list: Vec<_> = (1..=levels).map(twice).collect();
    list.push((0, 0, seq([])));
    rules(list)
}

#[test]
fn a_run_gives_up_at_the_same_step_as_the_reference_engine() {
    let taken = |plan: &Plan, input: &[u8]| {
        let program = Program::compile(plan).unwrap();
        agree_at_the_bound(plan, &program, input, &|| format!("{plan:?}"))
    };
    let digits = || ByteSet::span(b'0', b'9');
    // The rule; four rounds; three rules more, one of them failing.
    assert_eq!(taken(&one(0, seq([])), b""), 1);
    assert_eq!(taken(&one(0, many(byte(digits()))), b"123"), 5);
    assert_eq!(taken(&one(0, times(3, byte(digits()))), b"123"), 4);
    let calls = seq([call(1, []), choice([call(1, []), call(1, [])])]);
    let plan = rules(vec![(0, 0, calls), (0, 0, lit(b"a"))]);
    assert_eq!(taken(&plan, b"ab"), 4);
    // Runs of bytes of a set of each kind: any, read sixteen at once, one
    // by one. The byte that a run is not over with is not counted.
    let any = ByteSet::EMPTY.inverted();
    for set in [any, digits().inverted(), ByteSet::of(b"a")] {
        for (length, steps) in [(0, 1), (1, 1), (15, 1), (16, 2), (31, 2), (32, 3), (95, 6)] {
            let input = vec![b'a'; length];
            assert_eq!(taken(&one(0, bytes(set)), &input), steps, "{set:?}");
        }
    }
    // Each run counts by itself, and one that is too short counts too.
    let halves = one(0, times(2, sub(15, bytes(any))));
    assert_eq!(taken(&halves, &[b'a'; 30]), 3);
    let more = one(0, Op::Run { set: any, min: 99 });
    assert_eq!(taken(&more, &[b'a'; 48]), 4);
    // A run that needs room for spans starts again, and its count with it.
    let long = vec![b'7'; 5000];
    let plan = one(0, many(field(0, byte(digits()))));
    assert_eq!(taken(&plan, &long), 5002);
    // As deep as may be: a call that is refused is not counted.
    assert_eq!(taken(&one(0, call(0, [])), b""), MAX_DEPTH as u64);

    // Work that doubles at each level.
    assert_eq!(taken(&doubling(10), b""), 2047);
    let forty = doubling(40);
    let program = Program::compile(&forty).unwrap();
    let within = |most| agree_within(&forty, &program, b"", most, &|| "forty levels".into());
    for most in [0, 1, 100, 262_144] {
        let gave_up = Err(Error::TooManySteps { most });
        assert_eq!(within(most), (gave_up.clone(), most));
        // Nothing that catches a failure hides it.
        for catcher in [
            choice([call(1, []), seq([])]),
            many(call(1, [])),
            not(call(1, [])),
            ahead(call(1, [])),
        ] {
            let mut plan = doubling(40);
            plan.rules[0].body = catcher;
            let program = Program::compile(&plan).unwrap();
            let caught = agree_within(&plan, &program, b"", most, &|| format!("{plan:?}"));
            assert_eq!(caught, (gave_up.clone(), most));
        }
    }
    assert_eq!(
        program.run(b"ab"),
        Err(Error::TooManySteps { most: 262_176 })
    );
}

#[test]
fn counted_rounds_may_read_nothing_and_end_as_in_the_reference_engine() {
    let taken = |plan: &Plan, input: &[u8]| {
        let program = Program::compile(plan).unwrap();
        let steps = agree_at_the_bound(plan, &program, input, &|| format!("{plan:?}"));
        (
            program.run(input).map(|parsed| parsed.map(|p| p.end)),
            steps,
        )
    };
    let nothing = || seq([]);
    assert_eq!(
        taken(&one(0, times(9, nothing())), b"abc"),
        (Ok(Some(0)), 10)
    );
    let spanned = one(0, times(9, field(0, nothing())));
    assert_eq!(taken(&spanned, b""), (Ok(Some(0)), 10));
    assert_eq!(taken(&one(0, times(-1, nothing())), b"abc"), (Ok(None), 1));
    let lowest = one(0, times(i64::MIN, nothing()));
    assert_eq!(taken(&lowest, b"abc"), (Ok(None), 1));
    let sized = seq([keep(Prim::U8, 0), field(0, skip(slot(0)))]);
    let sized = one(1, times(3, sized));
    assert_eq!(taken(&sized, b"\x01x\0\x02xy"), (Ok(Some(6)), 4));
    // A huge count: at the bound when a round may be empty, at once when
    // none can.
    let huge = |body: Op| one(1, times(i64::MAX, body));
    let most = most_steps(3);
    let gave_up = (Err(Error::TooManySteps { most }), most);
    assert_eq!(taken(&huge(field(0, nothing())), b"abc"), gave_up);
    assert_eq!(taken(&huge(skip(1)), b"abc"), (Ok(None), 1));
    assert_eq!(taken(&one(0, times(4, skip(1))), b"abc"), (Ok(None), 1));
    assert_eq!(taken(&one(0, times(3, skip(1))), b"abc"), (Ok(Some(3)), 4));
    // With no count, a round that reads nothing ends the repetition.
    let still = one(0, seq([many(nothing()), end()]));
    assert_eq!(taken(&still, b"abc"), (Ok(None), 2));

    // Whether a round can be empty is not in the code of the rule: the same
    // unit serves rules that call one that can and one that cannot. Of two
    // repetitions, each has its own answer.
    let calling = |first: Op, second: Op| {
        let both = seq([
            field(1, choice([times(5, call(1, [])), nothing()])),
            field(2, choice([times(5, call(2, [])), nothing()])),
        ]);
        rules(vec![(0, 0, both), (0, 0, first), (0, 0, second)])
    };
    let any = ByteSet::EMPTY.inverted();
    let units = Units::new();
    for (first, second, steps) in [
        (skip(1), skip(1), 1),
        (skip(1), bytes(any), 11),
        (bytes(any), skip(1), 11),
        (bytes(any), bytes(any), 21),
    ] {
        let plan = calling(first, second);
        let program = units.compile(&plan).unwrap();
        let what = || format!("{plan:?}");
        assert_eq!(agree_at_the_bound(&plan, &program, b"abc", &what), steps);
    }
    assert_eq!(units.len(), 3);
}

#[test]
fn a_tiered_plan_keeps_the_bound_of_its_caller_in_both_tiers() {
    let plan = one(0, many(field(0, skip(1))));
    let tiered = Tiered::new(plan.clone(), Arc::new(Units::new())).unwrap();
    let (mut spans, mut streams) = (Vec::new(), Vec::new());
    for compiled in [false, true] {
        assert_eq!(tiered.compiled(), compiled);
        assert_eq!(
            tiered.run_bounded(b"abc", &mut spans, &mut streams, 5),
            Ok(Some(3))
        );
        assert_eq!(spans.len(), 3);
        let gave_up = Error::TooManySteps { most: 4 };
        assert_eq!(
            tiered.run_bounded(b"abc", &mut spans, &mut streams, 4),
            Err(gave_up)
        );
        // Without one, the usual bound.
        assert_eq!(
            tiered.run_into(b"abc", &mut spans, &mut streams),
            Ok(Some(3))
        );
        assert_eq!(tiered.run(b"abc"), run(&plan, b"abc"));
        tiered.expect(u64::MAX);
        tiered.run(b"abc").unwrap();
    }
    let twenty = Tiered::new(doubling(20), Arc::new(Units::new())).unwrap();
    let gave_up = Err(Error::TooManySteps { most: 262_144 });
    assert_eq!(twenty.run_into(b"", &mut spans, &mut streams), gave_up);
    assert!(!twenty.compiled());
    assert_eq!(twenty.run_into(b"", &mut spans, &mut streams), gave_up);
}

#[test]
fn errors_say_what_went_wrong_and_room_for_spans_grows_fourfold() {
    let wrong = one(0, call(3, []));
    let error = Program::compile(&wrong).err().unwrap();
    assert_eq!(error.to_string(), "rule 0: call to rule 3 of 1");
    let png = known::png();
    let nonsense = [(png.rules[0].unit().key, "function nonsense".to_string())];
    let error = Program::from_ir(&png, &nonsense).err().unwrap();
    assert!(
        error
            .to_string()
            .starts_with("intermediate representation: "),
        "{error}"
    );
    assert_eq!(
        CompileError::Machine("pointers of 4 bytes".into()).to_string(),
        "no code generator for this machine: pointers of 4 bytes"
    );
    assert_eq!(
        CompileError::Codegen("x".into()).to_string(),
        "code generation: x"
    );
    assert_eq!([0, 1, 256, 1024].map(more_room), [256, 256, 1024, 4096]);
    assert_eq!(more_room(usize::MAX), usize::MAX);
}

/// Sets of every shape a run is compiled for: one to four ranges, what is
/// outside one to four ranges, more than four both ways, everything, nothing.
fn sets_of_every_shape() -> Vec<ByteSet> {
    let few = [
        ByteSet::of(b"a"),
        ByteSet::span(0x20, 0x7e),
        ByteSet::span(0x00, 0x1f),
        ByteSet::span(0x80, 0xff),
        ByteSet::span(b'a', b'z').and_bytes(b"_"),
        ByteSet::span(0x00, 0x08).and_span(0xf0, 0xff),
        ByteSet::span(b'a', b'z')
            .and_span(b'A', b'Z')
            .and_span(b'0', b'9'),
        ByteSet::of(b"\t\n\r "),
        ByteSet::span(b'a', b'z')
            .and_span(b'A', b'Z')
            .and_span(b'0', b'9')
            .and_bytes(b"+"),
        ByteSet::of(b"\x10\x40\x80\xc0"),
        ByteSet::of(b"\x10\x20\x40\x80\xa0"),
        ByteSet::span(0x00, 0x0f).and_bytes(b"\x20\x40\x80\xa0"),
        ByteSet::span(b'a', b'o'),
        ByteSet::span(b'a', b'p'),
        ByteSet::EMPTY,
    ];
    few.iter().flat_map(|set| [*set, set.inverted()]).collect()
}

#[test]
fn a_set_is_cut_into_its_ranges() {
    assert_eq!(ranges(ByteSet::EMPTY), []);
    assert_eq!(ranges(ByteSet::EMPTY.inverted()), [(0x00, 0xff)]);
    assert_eq!(ranges(ByteSet::of(b"a")), [(b'a', b'a')]);
    assert_eq!(ranges(ByteSet::of(b"ac")), [(b'a', b'a'), (b'c', b'c')]);
    assert_eq!(
        ranges(ByteSet::of(b"\x00\xff")),
        [(0x00, 0x00), (0xff, 0xff)]
    );
    assert_eq!(
        ranges(ByteSet::of(b"abc xyz")),
        [(b' ', b' '), (b'a', b'c'), (b'x', b'z')]
    );
    // The fewer ranges are taken, of the set or of what is outside it, and
    // the set itself when both count the same.
    let printable = ByteSet::span(0x20, 0x7e);
    assert_eq!(few_ranges(printable), Some((vec![(0x20, 0x7e)], true)));
    let not_at = ByteSet::of(b"@").inverted();
    assert_eq!(few_ranges(not_at), Some((vec![(b'@', b'@')], false)));
    let not_last = ByteSet::of(b"\xff").inverted();
    assert_eq!(few_ranges(not_last), Some((vec![(0x00, 0xfe)], true)));
    let line = ByteSet::of(b"\r\n").inverted();
    assert_eq!(
        few_ranges(line),
        Some((vec![(b'\n', b'\n'), (b'\r', b'\r')], false))
    );
    let digits = ByteSet::span(b'a', b'z')
        .and_span(b'A', b'Z')
        .and_span(b'0', b'9')
        .and_bytes(b"+");
    let four = vec![(b'+', b'+'), (b'0', b'9'), (b'A', b'Z'), (b'a', b'z')];
    assert_eq!(few_ranges(digits), Some((four, true)));
    let singles = ByteSet::of(b"\x10\x40\x80\xc0").inverted();
    let four = vec![(0x10, 0x10), (0x40, 0x40), (0x80, 0x80), (0xc0, 0xc0)];
    assert_eq!(few_ranges(singles), Some((four, false)));
    // Nothing to compare with, or too much.
    assert_eq!(few_ranges(ByteSet::EMPTY), None);
    assert_eq!(few_ranges(ByteSet::EMPTY.inverted()), None);
    let five = ByteSet::span(0x00, 0x0f).and_bytes(b"\x20\x40\x80\xa0");
    assert_eq!(few_ranges(five), None);
    assert_eq!(few_ranges(five.inverted()), None);
    assert_eq!(
        few_ranges(ByteSet::span(0x01, 0x10).and_bytes(b"\x20\x40\x80\xa0")),
        None
    );
    // A small set makes short runs: sixteen bytes are the least.
    assert_eq!(few_ranges(ByteSet::span(b'a', b'o')), None);
    assert_eq!(
        few_ranges(ByteSet::span(b'a', b'p')),
        Some((vec![(b'a', b'p')], true))
    );
    assert_eq!(few_ranges(ByteSet::of(b"a")), None);
    assert_eq!(few_ranges(ByteSet::of(b"\t\n\r ")), None);
}

#[test]
fn a_run_ends_at_the_first_byte_outside_its_set_whatever_its_length() {
    let any = ByteSet::EMPTY.inverted();
    for set in sets_of_every_shape() {
        let (inside, outside): (Vec<u8>, Vec<u8>) = (0..=u8::MAX).partition(|byte| set.has(*byte));
        // One byte to skip, the run, then the rest.
        let open = one(0, seq([skip(1), field(0, bytes(set)), bytes(any)]));
        let open_program = Program::compile(&open).unwrap();
        // The first byte says how long the view of the run is.
        let view = seq([
            keep(Prim::U8, 0),
            sub(slot(0), field(0, bytes1(set))),
            bytes(any),
        ]);
        let view = one(1, view);
        let view_program = Program::compile(&view).unwrap();
        let ran = |program: &Program, input: &[u8]| {
            let parsed = program.run(input).unwrap()?;
            Some((parsed.spans[0].start, parsed.spans[0].end))
        };
        let run_of = |length: usize| -> Vec<u8> {
            (0..length)
                .map(|at| inside[(at * 7 + length) % inside.len().max(1)])
                .collect()
        };
        for length in 0..=50usize {
            if inside.is_empty() && length > 0 {
                break;
            }
            let run = run_of(length);
            let what = || format!("{set:?}, a run of {length}");
            // To the end of the input.
            let input = [b"!", &run[..]].concat();
            assert_eq!(
                ran(&open_program, &input),
                Some((1, 1 + length as u64)),
                "{}",
                what()
            );
            agree(&open, &open_program, &input, &what);
            // To a byte outside the set, with more of the set after it.
            let every = [0, 1, 2, 15, 16, 17, 18, 33].contains(&length);
            let ends: Vec<u8> = match outside.len() {
                0 => Vec::new(),
                _ if every => outside.clone(),
                count => vec![outside[0], outside[count / 2], outside[count - 1]],
            };
            for end in ends {
                let input = [b"!", &run[..], &[end], &run[..]].concat();
                assert_eq!(
                    ran(&open_program, &input),
                    Some((1, 1 + length as u64)),
                    "{}, then {end:#04x}",
                    what()
                );
                agree(&open, &open_program, &input, &what);
            }
            // To the limit of a view, with more of the set after it: the
            // run stops at the limit, and fills the view or the view fails.
            if length > 0 {
                let more = run_of(20);
                let input = [&[length as u8], &run[..], &more[..]].concat();
                assert_eq!(
                    ran(&view_program, &input),
                    Some((1, 1 + length as u64)),
                    "{}, in a view",
                    what()
                );
                agree(&view, &view_program, &input, &what);
                for cut in outside.iter().take(1) {
                    let mut input = input.clone();
                    input[length] = *cut;
                    assert_eq!(
                        view_program.run(&input),
                        Ok(None),
                        "{}, cut short in a view",
                        what()
                    );
                    agree(&view, &view_program, &input, &what);
                }
            }
        }
        // Every byte at every place of the sixteen that are read at once.
        if let Some(filler) = inside.first() {
            for byte in 0..=u8::MAX {
                for place in 0..18 {
                    let mut input = vec![*filler; 40];
                    input[2 + place] = byte;
                    let end = if set.has(byte) { 40 } else { 2 + place as u64 };
                    assert_eq!(
                        ran(&open_program, &input),
                        Some((1, end)),
                        "{set:?}, {byte:#04x} at {place}"
                    );
                }
            }
        }
    }
}

fn one(slots: usize, body: Op) -> Plan {
    rules(vec![(0, slots, body)])
}

fn rules(list: Vec<(usize, usize, Op)>) -> Plan {
    let rule = |(params, slots, body)| Rule {
        name: String::new(),
        params,
        slots,
        body,
        gives: Vec::new(),
    };
    Plan {
        rules: list.into_iter().map(rule).collect(),
        fields: vec!["a".into(), "b".into(), "c".into()],
    }
}

/// Bytes that inputs and plans are both drawn from, so that they often meet.
const ALPHABET: &[u8] = b"ab01 \n\x00\xff";

/// Draws plans that pass the check: every index points somewhere.
struct Draw<'a> {
    rng: &'a mut Rng,
    /// The number of parameters of every rule of the plan.
    params: Vec<usize>,
    /// How many numbers every rule of the plan gives back.
    gives: Vec<usize>,
    /// The slots of the rule being drawn.
    slots: usize,
}

impl Draw<'_> {
    fn set(&mut self) -> ByteSet {
        let letter = |draw: &mut Self| draw.rng.pick(ALPHABET);
        let (a, b) = (letter(self), letter(self));
        let set = match self.rng.below(7) {
            0 => ByteSet::EMPTY,
            1 => ByteSet::of(&[a]),
            2 => ByteSet::span(a.min(b), a.max(b)),
            3 => ByteSet::of(&[a, b, b'0']),
            4 => ByteSet::span(b'0', b'9').and_span(b'a', b'z'),
            5 => ByteSet::of(&[a]).and_bytes(b" \n").and_span(0x80, 0xff),
            _ => ByteSet::EMPTY.inverted(),
        };
        if self.rng.one_in(3) {
            set.inverted()
        } else {
            set
        }
    }

    fn num(&mut self, budget: usize) -> Num {
        let leaves = if self.slots > 0 { 6 } else { 5 };
        if budget > 0 && self.rng.one_in(3) {
            const OPS: [NumOp; 14] = [
                NumOp::Add,
                NumOp::Sub,
                NumOp::Mul,
                NumOp::And,
                NumOp::Or,
                NumOp::Xor,
                NumOp::Shl,
                NumOp::Shr,
                NumOp::Eq,
                NumOp::Ne,
                NumOp::Lt,
                NumOp::Le,
                NumOp::Div,
                NumOp::Rem,
            ];
            let op = self.rng.pick(&OPS);
            return Num::Bin(
                op,
                Box::new(self.num(budget - 1)),
                Box::new(self.num(budget - 1)),
            );
        }
        match self.rng.below(leaves) {
            0 => Num::Const(self.rng.below(6) as i64 - 1),
            1 => Num::Const(
                self.rng
                    .pick(&[i64::MIN, i64::MAX, -1, 63, 64, 65, 255, 1 << 32]),
            ),
            2 => Num::Pos,
            3 => Num::Left,
            4 => Num::Peek(self.rng.pick(&[0, 0, 1, 2, 5, u32::MAX])),
            _ => Num::Slot(self.rng.below(self.slots)),
        }
    }

    fn op(&mut self, budget: usize) -> Op {
        if budget == 0 || self.rng.one_in(3) {
            return self.leaf();
        }
        let inner = budget - 1;
        let several = |draw: &mut Self| {
            (0..draw.rng.below(4))
                .map(|_| draw.op(inner))
                .collect::<Vec<_>>()
        };
        match self.rng.below(15) {
            0 | 1 => Op::Seq(several(self)),
            14 => Op::While {
                more: self.num(1),
                body: Box::new(self.op(inner)),
            },
            2 => Op::Choice(several(self)),
            3 => Op::Many {
                min: self.rng.below(3) as u32,
                body: Box::new(self.op(inner)),
            },
            4 => Op::Times {
                count: self.num(1),
                body: Box::new(self.op(inner)),
            },
            5 => Op::Sub {
                len: self.num(1),
                body: Box::new(self.op(inner)),
            },
            6 => {
                let cases = (0..self.rng.below(4))
                    .map(|_| {
                        let (a, b) = (
                            self.rng.below(260) as i64 - 2,
                            self.rng.below(260) as i64 - 2,
                        );
                        Case {
                            lo: a.min(b),
                            hi: if self.rng.one_in(2) {
                                a.min(b)
                            } else {
                                a.max(b)
                            },
                            body: self.op(inner),
                        }
                    })
                    .collect();
                let default = self.rng.one_in(2).then(|| Box::new(self.op(inner)));
                Op::Switch {
                    on: self.num(1),
                    cases,
                    default,
                }
            }
            7 => Op::Ahead(Box::new(self.op(inner))),
            8 => Op::Not(Box::new(self.op(inner))),
            10 => Op::Also(Box::new(self.op(inner))),
            11 => {
                // Most often a place near the start of the input or near
                // this one, which is a place of whatever stream is read, in
                // a view that ends where this one does; sometimes any two
                // numbers.
                let near = match self.rng.below(3) {
                    0 => Num::Pos - Num::Const(self.rng.below(3) as i64),
                    _ => Num::Const(self.rng.below(5) as i64),
                };
                let whole = Num::Bin(NumOp::Add, Box::new(Num::Pos), Box::new(Num::Left));
                let pos = if self.rng.one_in(4) {
                    self.num(1)
                } else {
                    near
                };
                let end = if self.rng.one_in(4) {
                    self.num(1)
                } else {
                    whole
                };
                Op::At {
                    pos,
                    end,
                    body: Box::new(self.op(inner)),
                }
            }
            12 => {
                // Most often a key that leaves letters letters, and a
                // decoder that takes any bytes.
                let decoder = match self.rng.below(10) {
                    0 => Decoder::Xor(self.num(1)),
                    1 | 2 => Decoder::Xor(Num::Const(self.rng.below(2) as i64)),
                    3 => {
                        let len = 1 + self.rng.below(3);
                        Decoder::XorBytes((0..len).map(|_| self.rng.pick(ALPHABET)).collect())
                    }
                    4 => Decoder::XorBytes(vec![0, 1]),
                    5 => Decoder::XorAt {
                        pos: Num::Const(self.rng.below(4) as i64),
                        len: Num::Const(1 + self.rng.below(2) as i64),
                    },
                    6 => Decoder::XorAt {
                        pos: self.num(1),
                        len: self.num(1),
                    },
                    7 => Decoder::Rotate(self.num(1)),
                    8 => Decoder::Rotate(Num::Const(8 * self.rng.below(2) as i64)),
                    _ => Decoder::Codec(self.rng.pick(&Codec::ALL)),
                };
                // The body is to use up the stream: most often something
                // skips what it leaves, and a field holds it all.
                let body = self.op(inner);
                let rest = Op::Seq(vec![body.clone(), Op::Skip(Num::Left)]);
                let body = match self.rng.below(4) {
                    0 => body,
                    1 => rest,
                    _ => Op::Field {
                        field: self.rng.below(3) as u32,
                        body: Box::new(rest),
                    },
                };
                Op::Decode {
                    decoder,
                    body: Box::new(body),
                }
            }
            9 => {
                let rule = self.rng.below(self.params.len());
                let args = (0..self.params[rule]).map(|_| self.num(1)).collect();
                let kept = |draw: &mut Self| {
                    let keeps = draw.slots > 0 && draw.rng.one_in(2);
                    keeps.then(|| draw.rng.below(draw.slots))
                };
                let into = (0..self.gives[rule]).map(|_| kept(self)).collect();
                Op::Call { rule, args, into }
            }
            _ => Op::Field {
                field: self.rng.below(3) as u32,
                body: Box::new(self.op(inner)),
            },
        }
    }

    fn leaf(&mut self) -> Op {
        let kinds = if self.slots > 0 { 9 } else { 7 };
        match self.rng.below(kinds) {
            0 => {
                let len = self.rng.pick(&[0, 1, 1, 2, 3, 4, 5, 7, 8, 9, 12, 16, 17]);
                Op::Lit((0..len).map(|_| self.rng.pick(ALPHABET)).collect())
            }
            1 => Op::Byte(self.set()),
            2 => Op::Run {
                set: self.set(),
                min: self.rng.below(3) as u32,
            },
            3 => Op::Prim {
                prim: self.rng.pick(Prim::ALL),
                into: None,
            },
            4 => Op::Skip(self.num(1)),
            5 => Op::Check(self.num(2)),
            6 => Op::End,
            7 => Op::Prim {
                prim: self.rng.pick(Prim::ALL),
                into: Some(self.rng.below(self.slots)),
            },
            _ => Op::Let {
                slot: self.rng.below(self.slots),
                value: self.num(2),
            },
        }
    }
}

fn drawn_plan(rng: &mut Rng) -> Plan {
    let count = 1 + rng.below(3);
    let params: Vec<usize> = (0..count)
        .map(|rule| if rule == 0 { 0 } else { rng.below(3) })
        .collect();
    // One rule in four gives numbers back.
    let gives: Vec<usize> = (0..count)
        .map(|_| if rng.one_in(4) { 1 + rng.below(2) } else { 0 })
        .collect();
    let rules = (0..count)
        .map(|index| {
            let slots = params[index] + rng.below(3);
            let mut draw = Draw {
                rng,
                params: params.clone(),
                gives: gives.clone(),
                slots,
            };
            let body = draw.op(4);
            Rule {
                name: format!("r{index}"),
                params: params[index],
                slots,
                body,
                gives: (0..gives[index]).map(|_| draw.num(2)).collect(),
            }
        })
        .collect();
    Plan {
        rules,
        fields: vec!["a".into(), "b".into(), "c".into()],
    }
}

fn drawn_input(rng: &mut Rng) -> Vec<u8> {
    let len = rng.pick(&[0, 1, 2, 3, 4, 6, 8, 9, 12, 17, 20, 33, 40]);
    // Half of the inputs repeat their bytes: runs long enough to be read
    // sixteen bytes at a time.
    let stretched = rng.one_in(2);
    let mut input: Vec<u8> = Vec::with_capacity(len);
    for _ in 0..len {
        let byte = match input.last() {
            Some(last) if stretched && !rng.one_in(8) => *last,
            _ => rng.pick(ALPHABET),
        };
        input.push(byte);
    }
    input
}

#[test]
fn plans_drawn_at_random_agree_on_inputs_drawn_at_random() {
    let cases = cases_to_draw(2_000);
    let mut rng = Rng(0x0074_7261_6d65);
    let (mut matched, mut failed, mut too_deep) = (0, 0, 0);
    // Runs that match with bytes they decoded, and with fields found there.
    let (mut decoded, mut read_there) = (0, 0);
    // Every plan is compiled through the same units, so that plans share
    // code with the plans before them whenever a rule comes back.
    let units = Units::new();
    let (mut rules, mut compiled) = (0, 0);
    let mut texts: HashMap<Hash, String> = HashMap::new();
    for case in 0..cases {
        if case % 500 == 0 {
            // Programs keep their code; a long draw does not keep it all.
            compiled += units.len();
            units.clear();
        }
        let plan = drawn_plan(&mut rng);
        assert_eq!(plan.check(), Ok(()), "case {case}: {plan:?}");
        let program = units
            .compile(&plan)
            .unwrap_or_else(|error| panic!("case {case}: {error}\n{plan:?}"));
        rules += plan.rules.len();
        // The same rules in another order, with other fields: nothing new
        // to compile, and the answer of the reference engine for that plan.
        let twin = shuffled(&plan, &mut rng);
        let before = units.len();
        let twin_program = units.compile(&twin).unwrap();
        assert_eq!(units.len(), before, "case {case}: {plan:?}\n{twin:?}");
        if case < 300 {
            // One key, one text, whatever plan the unit comes from.
            for (key, text) in ir(&plan).unwrap().into_iter().chain(ir(&twin).unwrap()) {
                let known = texts.entry(key).or_insert_with(|| text.clone());
                assert_eq!(*known, text, "case {case}: {plan:?}\n{twin:?}");
            }
        }
        for _ in 0..6 {
            let input = drawn_input(&mut rng);
            agree_at_the_bound(&plan, &program, &input, &|| {
                format!("case {case}, input {input:?}\n{plan:?}")
            });
            agree(&twin, &twin_program, &input, &|| {
                format!("case {case}, input {input:?}\n{twin:?}")
            });
            match run(&plan, &input) {
                Ok(Some(parsed)) => {
                    matched += 1;
                    decoded += usize::from(!parsed.streams.is_empty());
                    let there = |span: &Span| span.start > input.len() as u64;
                    read_there += usize::from(parsed.spans.iter().any(there));
                }
                Ok(None) => failed += 1,
                Err(_) => too_deep += 1,
            }
        }
    }
    // The draw is worth something only if all three answers come up.
    let share = |count: usize| count * 100 / (cases * 6);
    assert!(
        share(matched) >= 10 && share(failed) >= 10 && too_deep > 0,
        "{matched} {failed} {too_deep}"
    );
    // And for decoding only if streams are made, and read.
    assert!(
        decoded * 50 >= matched && read_there * 200 >= matched,
        "{decoded} {read_there} of {matched}"
    );
    // And the sharing only if rules did come back: one in twenty at least.
    // The more a rule can say, the fewer rules drawn at random are the same.
    compiled += units.len();
    assert!(
        compiled * 20 < rules * 19,
        "{compiled} units for {rules} rules"
    );
}

/// These choices change no answer, so nothing above would notice them gone.
/// They are why the code is generated at all: the text of the code is read.
#[test]
fn generated_code_takes_the_short_way() {
    let count = |plan: &Plan, what: &str| text(plan).matches(what).count();
    // A literal is compared with the widest loads that cover it, the last
    // one overlapping the one before when the literal is long.
    let loads = |len: usize| {
        let plan = one(0, lit(&vec![b'x'; len]));
        ["load.i64 notrap little", "load.i32", "load.i16", "load.i8"].map(|load| count(&plan, load))
    };
    assert_eq!(loads(0), [0, 0, 0, 0]);
    assert_eq!(loads(1), [0, 0, 0, 1]);
    assert_eq!(loads(2), [0, 0, 1, 0]);
    assert_eq!(loads(3), [0, 0, 1, 1]);
    assert_eq!(loads(4), [0, 1, 0, 0]);
    assert_eq!(loads(7), [0, 1, 1, 1]);
    assert_eq!(loads(8), [1, 0, 0, 0]);
    assert_eq!(loads(11), [2, 0, 0, 0]);
    assert_eq!(loads(16), [2, 0, 0, 0]);
    assert_eq!(loads(17), [3, 0, 0, 0]);
    // Without a minimum, a repetition counts nothing and compares nothing.
    let any = ByteSet::EMPTY.inverted();
    let at_least = "icmp uge";
    assert_eq!(count(&one(0, many(byte(any))), at_least), 1);
    assert_eq!(count(&one(0, many1(byte(any))), at_least), 2);
    assert_eq!(
        count(&one(0, many(byte(any))), "iadd"),
        count(&one(0, many1(byte(any))), "iadd") - 1
    );
    // A run of any byte asks for its steps at once: one comparison.
    assert_eq!(count(&one(0, bytes(any)), at_least), 1);
    assert_eq!(count(&one(0, bytes1(any)), at_least), 2);
    // A run is read sixteen bytes at a time when its set, or what is outside
    // it, is a few ranges: one comparison each, one byte compared as it is.
    // One byte at a time, a set that is not one range is looked up in a
    // table: a second load. With vectors that is written twice, for the
    // first byte and for those that are left.
    let wide = |set: ByteSet| {
        let plan = one(0, bytes(set));
        ["load.i8x16", "splat.i8x16", "load.i8 "].map(|what| count(&plan, what))
    };
    assert_eq!(wide(ByteSet::of(b"a").inverted()), [1, 1, 2]);
    assert_eq!(wide(ByteSet::span(0x00, 0x1f)), [1, 1, 2]);
    assert_eq!(wide(ByteSet::span(0x20, 0x7e)), [1, 2, 2]);
    assert_eq!(wide(ByteSet::span(0x20, 0x7e).and_bytes(b"\t")), [1, 3, 4]);
    let singles = ByteSet::of(b"\x10\x40\x80\xc0");
    assert_eq!(wide(singles.inverted()), [1, 4, 4]);
    // Too many ranges, or too few bytes for its runs to be long.
    let five = ByteSet::span(0x00, 0x0f).and_bytes(b"\x20\x40\x80\xa0");
    assert_eq!(wide(five), [0, 0, 2]);
    assert_eq!(wide(singles), [0, 0, 2]);
    assert_eq!(wide(ByteSet::of(b"a")), [0, 0, 1]);
    assert_eq!(wide(ByteSet::span(b'a', b'o')), [0, 0, 1]);
    assert_eq!(wide(ByteSet::span(b'a', b'p')), [1, 2, 2]);
    // A run of any byte is the rest of the view, and a run of none is nothing.
    assert_eq!(wide(any), [0, 0, 0]);
    assert_eq!(wide(ByteSet::EMPTY), [0, 0, 0]);
    assert_eq!(
        count(&one(0, bytes(ByteSet::EMPTY)), "brif"),
        count(&one(0, seq([])), "brif")
    );
    // What can record no span leaves the count of spans alone.
    let place = format!("v0+{}", offset_of!(Context, span_len));
    let span_count = |plan: &Plan| {
        let text = text(plan);
        text.split_whitespace()
            .filter(|word| *word == place)
            .count()
    };
    let quiet = [
        choice([lit(b"a"), lit(b"b")]),
        many(byte(any)),
        not(lit(b"a")),
        ahead(seq([
            skip(1),
            switch_or(
                peek(0),
                [case(1, end())],
                times(num(2), sub(num(1), skip(1))),
            ),
        ])),
    ];
    for body in quiet {
        assert_eq!(span_count(&one(0, body.clone())), 0, "{body:?}");
    }
    let recording = [
        choice([field(0, lit(b"a")), lit(b"b")]),
        many(call(0, [])),
        not(switch(peek(0), [case(1, field(0, end()))])),
        ahead(switch_or(peek(0), [], field(0, end()))),
        choice([times(num(1), sub(num(1), field(0, skip(1))))]),
    ];
    for body in recording {
        assert!(span_count(&one(0, body.clone())) > 0, "{body:?}");
    }
}
