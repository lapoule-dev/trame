//! Generated code against the reference engine.
//!
//! Every test here asks one thing: does the compiled program give the answer
//! of `trame_core::plan::run`? On the real files, on damaged copies of them,
//! on plans and inputs drawn at random, at the bounds.

use crate::emit::{Context, few_ranges, ranges, record};
use crate::tier::{compiling, due, reference};
use crate::{Bounds, CompileError, Program, Tiered, Units, ir, more_room, units};
use std::cell::Cell;
use std::collections::HashMap;
use std::mem::offset_of;
use std::sync::Arc;
use std::time::Duration;
use trame_core::hash::Hash;
use trame_core::plan::build::*;
use trame_core::plan::{
    ByteSet, Codec, Decoder, Error, Functions, MAX_DEPTH, MAX_SLOTS, Num, NumOp, Op, Parsed, Plan,
    Rule, Span, Work, known, most_decoded, most_steps, run, run_bounded, run_counted, run_with,
};
use trame_core::prim::Prim;
use trame_testing::drawn::Choices;
use trame_testing::tag;

mod decode;
mod drawn;
mod functions;
mod handed;
mod layers;
mod limits;
mod made;
mod numbers;
mod opaque;
mod outside;
mod pack;
mod room;
mod same;
mod side_by_side;
pub(crate) mod store;
mod streams_handed;
mod trees_handed;
mod tried;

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

fn agree(plan: &Plan, program: &Program, input: &[u8], what: &dyn Fn() -> String) {
    let _ = agree_within(plan, program, input, most_steps(input.len()), what);
}

/// The answer of a run that takes `most` steps at most, which must be the
/// same from both engines, and the number of steps it takes. The program has
/// been given the same functions.
fn agree_with(
    (plan, program): (&Plan, &Program),
    input: &[u8],
    most: u64,
    functions: &Functions,
    what: &dyn Fn() -> String,
) -> (Result<Option<Parsed>, Error>, u64) {
    let (answer, _, steps) = run_with(plan, input, most, functions);
    let reference = (answer, steps);
    let (mut spans, mut streams) = (Vec::new(), Vec::new());
    let (end, steps) = program.run_bounded(input, &mut spans, &mut streams, most);
    let parsed = |end| Parsed {
        end,
        spans,
        streams,
    };
    let compiled = (end.map(|end| end.map(parsed)), steps);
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

/// The same, with no function.
fn agree_within(
    plan: &Plan,
    program: &Program,
    input: &[u8],
    most: u64,
    what: &dyn Fn() -> String,
) -> (Result<Option<Parsed>, Error>, u64) {
    agree_with((plan, program), input, most, &Functions::new(), what)
}

/// The answer of a run with the usual bound and its steps, the same from
/// both engines. Both pass with as many steps as that, and give up with one
/// fewer.
fn agree_and_give_up(
    of: (&Plan, &Program),
    input: &[u8],
    functions: &Functions,
    what: &dyn Fn() -> String,
) -> (Result<Option<Parsed>, Error>, u64) {
    let agree = |most| agree_with(of, input, most, functions, what);
    let (answer, steps) = agree(most_steps(input.len()));
    // Streams that would hold too much end a run as steps do: with the
    // steps it took and no more, it has none left to find that out.
    let gives_up = matches!(
        answer,
        Err(Error::TooManySteps { .. } | Error::TooMuchDecoded { .. })
    );
    if !gives_up {
        assert_eq!(agree(steps), (answer.clone(), steps), "{}", what());
    }
    let most = steps - 1;
    let gave_up = Err(Error::TooManySteps { most });
    assert_eq!(agree(most).0, gave_up, "{}", what());
    (answer, steps)
}

/// The steps of a run that is held to them.
fn agree_at_the_bound(
    plan: &Plan,
    program: &Program,
    input: &[u8],
    what: &dyn Fn() -> String,
) -> u64 {
    agree_and_give_up((plan, program), input, &Functions::new(), what).1
}

/// The answer of a plan, held to its steps.
fn same_with(plan: &Plan, input: &[u8], functions: &Functions) -> Result<Option<Parsed>, Error> {
    let program = Program::compile(plan).unwrap();
    let program = program.with_functions(functions.clone());
    let what = || format!("{plan:?}\non {input:?}");
    agree_and_give_up((plan, &program), input, functions, &what).0
}

fn same(plan: &Plan, input: &[u8]) -> Result<Option<Parsed>, Error> {
    same_with(plan, input, &Functions::new())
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
fn damaged(c: &mut Choices, sample: &[u8]) -> Vec<u8> {
    let mut bytes = sample.to_vec();
    for _ in 0..1 + c.below(3) {
        if bytes.is_empty() {
            break;
        }
        let at = c.below(bytes.len());
        match c.below(6) {
            0 => bytes.truncate(at),
            1 => bytes[at] ^= 1 << c.below(8),
            2 => bytes[at] = c.byte(),
            3 => drop(bytes.remove(at)),
            4 => bytes.insert(at, sample[c.below(sample.len())]),
            _ => {
                let len = c.below(16).min(bytes.len() - at);
                let piece = bytes[at..at + len].to_vec();
                bytes.splice(at..at, piece);
            }
        }
    }
    bytes
}

#[tag(drawn)]
#[test]
fn the_known_plans_agree_on_damaged_files() {
    let known = known_plans().map(|(plan, own)| {
        let program = Program::compile(&plan).unwrap();
        (plan, program, own)
    });
    let seen = known.each_ref().map(|_| [Cell::new(0), Cell::new(0)]);
    trame_testing::drawn::drawn(3000, 20, |c| {
        let which = c.below(known.len());
        let (plan, program, own) = &known[which];
        let input = damaged(c, own);
        let what = || format!("{}, damaged: {input:?}", plan.rules[0].name);
        let usual = most_steps(input.len());
        let (answer, _) = agree_within(plan, program, &input, usual, &what);
        let of = &seen[which][usize::from(matches!(answer, Ok(Some(_))))];
        of.set(of.get() + 1);
    });
    // Both answers are exercised: some damage is harmless, most is not.
    let enough = seen.iter().flatten().all(|of| of.get() > 0);
    assert!(enough, "{seen:?}");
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
        let alone = Program::from_ir(&plan, &texts).unwrap();
        for sample in SAMPLES {
            for program in [&program, &alone] {
                agree(&plan, program, sample, &|| format!("{name} from text"));
            }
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
    // Nor is one that Cranelift would not have: it gives another type.
    let text = &ir(&without).unwrap()[0].1;
    let head = &text[..text.find('{').unwrap()];
    let block = "block0(v0: i64, v1: i64, v2: i64, v3: i64, v4: i64):";
    let body = "v5 = iconst.i32 0\n return v5\n";
    let wrong = refused(&without, key, &format!("{head}{{\n{block}\n{body}}}\n"));
    assert!(wrong.contains("result 0 has type i32"), "{wrong}");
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
        [10, 100, 100]
    );
    assert_eq!(nanos(859, 407, 1), 100 + 8_590 + 407);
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
    let order = &mut Choices::of(vec![1, 2, 0, 3, 1]);
    assert_eq!(cost(&drawn::shuffled(&json, order)), Duration::ZERO);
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
    // 9.1 µs, and compiling the plan 4.19 ms: 461 files.
    let tiered = new();
    assert!(!tiered.compiled());
    assert_eq!(tiered.cost().as_nanos(), 4_193_000);
    assert_eq!(compiled_at(&tiered, JSON, 0, 2_000), Some(461));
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
    tiered.expect(files(500));
    assert_eq!(compiled_at(&tiered, JSON, files(500), 10), Some(2));
    let tiered = new();
    tiered.expect(files(400));
    assert_eq!(compiled_at(&tiered, JSON, files(400), 2_000), Some(461));
    // What is announced counts the runs already made.
    let tiered = new();
    assert_eq!(compiled_at(&tiered, JSON, 0, 400), None);
    tiered.expect(files(500));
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
            scope.spawn(|| (0..50).for_each(|_| assert_eq!(program.run(JSON), expected)));
        }
    });
    // Built on one thread, dropped on another.
    std::thread::spawn(move || drop(program)).join().unwrap();
    for _ in 0..8 {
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

/// Places at the edges of an input, and far out of it: what a plan drawn
/// at random reads is most often in it.
#[test]
fn a_place_is_in_the_input_or_not_for_both_engines() {
    let places = [i64::MIN, -1, 0, 1, 2, 3, 4, 5, 6, i64::MAX];
    // Each way of reading is bounded by the view: nothing, one byte, a run,
    // a primitive, several bytes at once, and what is left.
    let any = ByteSet::EMPTY.inverted();
    let bodies = [
        seq([]),
        byte(any),
        bytes(any),
        prim(Prim::U16Le),
        lit(b"bcd"),
        skip(Num::Left),
        check((Num::Pos * 10 + Num::Left).is(23)),
    ];
    let mut matched = 0;
    for body in bodies {
        // What stands after it is read where the plan was.
        let place = at(slot(0), slot(1), field(0, body));
        let inside = seq([place, skip(Num::Left)]);
        let read = seq([sub(num(2), inside), field(1, skip(Num::Left))]);
        let kept = [keep(Prim::S64Le, 0), keep(Prim::S64Le, 1)];
        let plan = one(2, seq([&kept[..], &[read]].concat()));
        let program = Program::compile(&plan).unwrap();
        for pos in places {
            for end in places {
                // The places are counted from after the two numbers.
                let words = [pos, end].map(|at| at.saturating_add(16).to_le_bytes());
                let input = [&words.concat()[..], b"abcde"].concat();
                let what = || format!("{plan:?} from {pos} to {end}");
                agree_at_the_bound(&plan, &program, &input, &what);
                matched += usize::from(program.run(&input).unwrap().is_some());
            }
        }
    }
    assert!(matched > 100, "{matched}");
}

#[test]
fn a_run_records_a_bounded_number_of_fields() {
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
    let digit = ByteSet::span(b'0', b'9');
    let digits = one(0, seq([many(field(0, byte(digit))), end()]));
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
    // Runs of bytes of a set of each kind: any, read sixteen at once, one
    // by one.
    let any = ByteSet::EMPTY.inverted();
    let digits = ByteSet::span(b'0', b'9');
    for set in [any, digits.inverted(), ByteSet::of(b"a")] {
        for (length, steps) in [(0, 1), (15, 1), (16, 2), (31, 2), (32, 3), (95, 6)] {
            let input = vec![b'a'; length];
            assert_eq!(taken(&one(0, bytes(set)), &input), steps, "{set:?}");
        }
    }
    // Room for spans takes no step.
    let plan = one(0, many(field(0, byte(digits))));
    assert_eq!(taken(&plan, &[b'7'; 5000]), 5002);
    // As deep as may be: a call that is refused is not counted.
    assert_eq!(taken(&one(0, call(0, [])), b""), MAX_DEPTH as u64);

    // Work that doubles at each level: nothing that catches a failure hides
    // that it is too much.
    assert_eq!(taken(&doubling(10), b""), 2047);
    for body in [
        doubling(1).rules[0].body.clone(),
        choice([call(1, []), seq([])]),
        many(call(1, [])),
        not(call(1, [])),
        ahead(call(1, [])),
    ] {
        let mut plan = doubling(40);
        plan.rules[0].body = body;
        let program = Program::compile(&plan).unwrap();
        for most in [0, 1, 100, 262_144] {
            let caught = agree_within(&plan, &program, b"", most, &|| format!("{plan:?}"));
            assert_eq!(caught, (Err(Error::TooManySteps { most }), most));
        }
        let usual = Err(Error::TooManySteps { most: 262_176 });
        assert_eq!(program.run(b"ab"), usual);
    }
}

#[test]
fn counted_rounds_may_read_nothing_and_end_as_in_the_reference_engine() {
    // A huge count ends at the bound when a round may be empty, at once when
    // none can.
    let nothing = || seq([]);
    let counts = [i64::MIN, -1, 0, 1, 3, 4, 9, i64::MAX];
    for (body, matched) in [(nothing(), 5), (field(0, nothing()), 5), (skip(1), 3)] {
        let plan = |count| one(0, times(num(count), body.clone()));
        let matches = counts.map(|count| {
            let plan = plan(count);
            let program = Program::compile(&plan).unwrap();
            agree_at_the_bound(&plan, &program, b"abc", &|| format!("{plan:?}"));
            usize::from(matches!(program.run(b"abc"), Ok(Some(_))))
        });
        assert_eq!(matches.iter().sum::<usize>(), matched, "{body:?}");
    }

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
