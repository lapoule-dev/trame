//! Functions that decode and are not in the plan, called from machine code:
//! what the reference engine answers, whatever they do.

use super::store::Dir;
use super::*;
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
use trame_core::plan::{Arg, Broken, Given, MAX_ARGS};
use trame_testing::threads::on_an_ordinary_stack;

/// Functions for every way that one may end.
fn functions() -> Functions {
    Functions::new()
        .with("shift", |args| match *args {
            [Arg::Int(by)] => Ok(Box::new(move |bytes: &[u8]| match bytes.first() {
                Some(b'!') => Err("it starts with `!`".into()),
                _ => Ok(bytes
                    .iter()
                    .map(|byte| byte.wrapping_add(by as u8))
                    .collect()),
            })),
            _ => Err("it takes one number".into()),
        })
        // What it was handed, as text, then the bytes.
        .with("handed", |args| {
            let handed = format!("{args:?} ").into_bytes();
            Ok(Box::new(move |bytes: &[u8]| {
                Ok([&handed[..], bytes].concat())
            }))
        })
        .with("zeros", |args| match *args {
            [Arg::Int(count)] => Ok(Box::new(move |_: &[u8]| Ok(vec![0; count as usize]))),
            _ => Err("it takes one number".into()),
        })
        .with("panics.making", |_| panic!("nothing is made"))
        .with("panics.decoding", |_| {
            Ok(Box::new(|bytes: &[u8]| panic!("{} bytes", bytes.len())))
        })
}

fn function(name: &str, args: impl Into<Vec<Given>>) -> Decoder {
    Decoder::Function {
        name: name.into(),
        args: args.into(),
    }
}

/// The function over all that is left, whose stream is one field.
fn all(name: &str, args: impl Into<Vec<Given>>) -> Op {
    decode(function(name, args), field(0, skip(Num::Left)))
}

fn shift(by: impl Into<Num>) -> [Given; 1] {
    [Given::Int(by.into())]
}

fn same(plan: &Plan, input: &[u8]) -> Result<Option<Parsed>, Error> {
    same_with(plan, input, &functions())
}

fn stream(plan: &Plan, input: &[u8]) -> String {
    let parsed = same(plan, input).unwrap().expect("no match");
    String::from_utf8(parsed.streams.last().unwrap().bytes.clone()).unwrap()
}

#[test]
fn compiled_code_reads_what_a_function_gives() {
    let inside = seq([field(0, lit(b"weft")), field(1, skip(Num::Left))]);
    let body = sub(6, decode(function("shift", shift(-1)), inside));
    let plan = one(0, seq([lit(b"<"), body, field(2, lit(b">"))]));
    let parsed = same(&plan, b"<xfguvq>").unwrap().unwrap();
    let spans: Vec<_> = (parsed.spans.iter())
        .map(|span| (span.field, span.start, span.end))
        .collect();
    assert_eq!(spans, [(0, 9, 13), (1, 13, 15), (2, 7, 8)]);
    // One inside another, and none of its bytes.
    let nested = one(
        0,
        decode(function("shift", shift(1)), all("shift", shift(1))),
    );
    assert_eq!(stream(&nested, b"ab"), "cd");
    assert_eq!(stream(&nested, b""), "");
}

#[test]
fn compiled_code_hands_a_function_what_the_reference_engine_does() {
    let text = |on: Num| Given::Str {
        on,
        of: vec!["warp".into(), "\u{e9}t\u{e9}".into(), String::new()],
    };
    let bytes = |on: Num| Given::Bytes {
        on,
        of: vec![vec![1, 2], (0..=255).collect::<Vec<u8>>(), vec![255]],
    };
    let args = vec![
        Given::Int(slot(1)),
        Given::Int(Num::Pos),
        Given::Int(Num::Left * 100),
        Given::Bool(num(0)),
        Given::Bool(slot(1)),
        Given::Float(float(1.5)),
        Given::Float(slot(1).from_int().f_div(float(4.0))),
        text(slot(0)),
        text(num(2)),
        bytes(slot(0)),
        bytes(num(2)),
        Given::Int(num(i64::MIN)),
    ];
    let first = seq([keep(Prim::S8, 0), keep(Prim::S8, 1)]);
    let plan = one(2, seq([first, all("handed", args.clone())]));
    assert_eq!(
        stream(&plan, b"\x00\xffabc"),
        "[Int(-1), Int(2), Int(300), Bool(false), Bool(true), Float(1.5), Float(-0.25), \
         Str(\"warp\"), Str(\"\"), Bytes([1, 2]), Bytes([255]), Int(-9223372036854775808)] abc"
    );
    // The number that chooses a constant is that of the file: every place,
    // and none.
    for on in 0..=255u8 {
        let said = stream(&plan, &[on, 7]);
        let chosen = match on {
            0 => "Str(\"warp\")",
            1 => "Str(\"\u{e9}t\u{e9}\")",
            _ => "Str(\"\")",
        };
        assert!(
            said.contains(&format!("{chosen}, Str(\"\")")),
            "{on}: {said}"
        );
    }
    // As many as there may be, and none.
    let most = one(0, all("handed", vec![Given::Int(num(3)); MAX_ARGS]));
    assert_eq!(stream(&most, b"").matches("Int(3)").count(), MAX_ARGS);
    assert_eq!(stream(&one(0, all("handed", [])), b"ab"), "[] ab");
}

#[test]
fn what_a_rule_gives_back_is_not_what_a_function_is_handed() {
    // The numbers of both stand in one place, one after the other: the
    // rule gives 11 and 12, the function is handed 21 and 22 meanwhile.
    let gives = Rule {
        gives: vec![num(11), num(12)],
        ..rules(vec![(0, 0, skip(1))]).rules.remove(0)
    };
    let handed = |a: Num, b: Num| all("handed", [Given::Int(a), Given::Int(b)]);
    let body = seq([
        call_into(1, [], [Some(0), Some(1)]),
        sub(1, handed(num(21), num(22))),
        sub(1, handed(slot(0), slot(1))),
        sub(1, handed(slot(1), slot(0))),
    ]);
    let mut plan = one(2, body);
    plan.rules.push(gives);
    let parsed = same(&plan, b"abcd").unwrap().unwrap();
    let said: Vec<_> = (parsed.streams.iter())
        .map(|stream| str::from_utf8(&stream.bytes).unwrap())
        .collect();
    assert_eq!(
        said,
        [
            "[Int(21), Int(22)] b",
            "[Int(11), Int(12)] c",
            "[Int(12), Int(11)] d"
        ]
    );
}

#[test]
fn the_constants_of_functions_stand_among_the_tables_of_sets() {
    // Sets that need a table, before, between and after functions with
    // constants of their own.
    let (one_set, other) = (ByteSet::of(b"ax"), ByteSet::of(b"bqy"));
    let long = |byte: u8| Given::Bytes {
        on: num(0),
        of: vec![vec![byte; 300]],
    };
    let named = |byte: u8| all("handed", [long(byte), Given::Int(num(5))]);
    let plan = one(
        0,
        seq([
            bytes1(one_set),
            sub(1, named(1)),
            bytes1(other),
            sub(1, named(2)),
            bytes1(one_set),
            sub(1, named(1)),
            bytes1(other),
        ]),
    );
    let parsed = same(&plan, b"xa_bqy_axx_bby").unwrap().unwrap();
    assert_eq!(parsed.end, 14);
    let held: Vec<u8> = (parsed.streams.iter())
        .map(|stream| stream.bytes[b"[Bytes([".len()])
        .collect();
    assert_eq!(held, *b"121");
    assert_eq!(same(&plan, b"xa_bqa_axx_bby"), Ok(None));
}

#[test]
fn a_function_that_ends_a_run_ends_that_of_compiled_code() {
    let caught = |body: Op| {
        [
            body.clone(),
            choice([body.clone(), seq([])]),
            not(body.clone()),
            seq([many(body), skip(Num::Left)]),
        ]
    };
    let ended = [
        (
            "nested.custom_fx",
            Broken::NotGiven("nested.custom_fx".into()),
        ),
        (
            "panics.making",
            Broken::Panicked {
                name: "panics.making".into(),
                said: "nothing is made".into(),
            },
        ),
        (
            "panics.decoding",
            Broken::Panicked {
                name: "panics.decoding".into(),
                said: "3 bytes".into(),
            },
        ),
    ];
    for (name, broken) in ended {
        for body in caught(all(name, [])) {
            // From the first rule, and through others that called it.
            for plan in [
                one(0, body.clone()),
                rules(vec![(0, 0, call(1, [])), (0, 0, body)]),
            ] {
                assert_eq!(same(&plan, b"abc"), Err(Error::Function(broken.clone())));
            }
        }
    }
    // The same program goes on running after it.
    let plan = one(
        0,
        choice([
            seq([lit(b"p"), all("panics.decoding", [])]),
            all("shift", shift(1)),
        ]),
    );
    let program = Program::compile(&plan).unwrap();
    let program = program.with_functions(functions());
    for _ in 0..3 {
        let ended = program.run(b"p").unwrap_err();
        assert_eq!(
            ended.to_string(),
            "the function `panics.decoding` panicked: 0 bytes"
        );
        let parsed = program.run(b"abc").unwrap().unwrap();
        assert_eq!(parsed.streams[0].bytes, b"bcd");
    }
}

#[test]
fn a_function_that_fails_and_the_bounds_are_told_as_by_the_reference_engine() {
    let failing = one(0, choice([all("shift", shift(1)), field(1, lit(b"!abc"))]));
    assert_eq!(same(&failing, b"!abc").unwrap().unwrap().spans[0].field, 1);
    assert_eq!(same(&failing, b"!abd"), Ok(None));
    let wrong = one(0, all("shift", [Given::Bool(num(1))]));
    assert_eq!(same(&wrong, b"abc"), Ok(None));
    // What it gives is counted in steps and in bytes.
    for given in [0, 15, 16, 160] {
        let zeros = one(0, all("zeros", shift(given)));
        assert!(same(&zeros, &[1; 33]).unwrap().is_some());
    }
    let functions = functions();
    let most = most_decoded(3);
    for (given, answer) in [
        (most, None),
        (most + 1, Some(Error::TooMuchDecoded { most })),
    ] {
        let zeros = one(0, all("zeros", shift(given as i64)));
        let program = Program::compile(&zeros).unwrap();
        let program = program.with_functions(functions.clone());
        let what = || format!("{given} zeros");
        let most = u64::MAX / 16;
        let ran = agree_with((&zeros, &program), b"abc", most, &functions, &what);
        assert_eq!(ran.0.err(), answer);
    }
    let rounds = one(0, times(1 << 40, all("zeros", shift(1600))));
    let most = most_steps(0);
    assert_eq!(same(&rounds, b""), Err(Error::TooManySteps { most }));
}

#[test]
fn functions_that_nest_without_end_are_too_deep_in_both_engines() {
    // In the stack of an ordinary thread: a function is called at the
    // greatest depth there is.
    let deep = || {
        let plan = one(0, decode(function("shift", shift(0)), call(0, [])));
        let ended = same(&plan, b"abc").map(|parsed| parsed.is_some());
        assert_eq!(ended, Err(Error::TooDeep));
    };
    on_an_ordinary_stack(deep);
}

#[test]
fn a_run_that_needs_more_room_goes_on_and_asks_each_function_once() {
    // 601 fields, each inside the first: more than the room that there is
    // at first, whose end is met inside a field.
    static ASKED: AtomicUsize = AtomicUsize::new(0);
    let counting = Functions::new().with("counts", |_| {
        Ok(Box::new(|bytes: &[u8]| {
            ASKED.fetch_add(1, Relaxed);
            Ok(bytes.to_vec())
        }))
    });
    let each = field(1, sub(1, all("counts", [])));
    let plan = one(0, field(2, many(each)));
    let program = Program::compile(&plan).unwrap().with_functions(counting);
    let parsed = program.run(&[b'a'; 300]).unwrap().unwrap();
    assert_eq!((parsed.spans.len(), parsed.streams.len()), (601, 300));
    assert_eq!((parsed.spans[0].end, parsed.spans[0].inside), (300, 600));
    assert_eq!(ASKED.load(Relaxed), 300);
    assert_eq!(
        same(&one(0, field(1, many(field(0, skip(1))))), &[b'a'; 300])
            .unwrap()
            .unwrap()
            .spans
            .len(),
        301
    );
}

#[test]
fn a_stored_unit_names_its_function_and_holds_no_address() {
    let given = |name: &str| {
        let bytes = Given::Bytes {
            on: slot(0),
            of: vec![vec![1, 2], vec![3]],
        };
        one(1, seq([keep(Prim::U8, 0), all(name, [bytes])]))
    };
    let plan = given("handed");
    let (first, second) = (Dir::new(), Dir::new());
    let program = first.units().compile(&plan).unwrap();
    // The same bytes, whoever compiles it and with whatever functions.
    second.units().compile(&plan).unwrap();
    let entry = |dir: &Dir| {
        let [name] = &dir.files()[..] else {
            panic!("one unit")
        };
        (name.clone(), std::fs::read(dir.path().join(name)).unwrap())
    };
    assert_eq!(entry(&first), entry(&second));
    // Taken by another, it calls what that one is given under that name.
    let units = first.units();
    let taken = units.compile(&plan).unwrap();
    assert_eq!((units.counts().taken, units.counts().compiled), (1, 0));
    let bytes = |program: &Program| {
        let parsed = program.run(b"\x01ab").unwrap().unwrap();
        String::from_utf8(parsed.streams[0].bytes.clone()).unwrap()
    };
    let other = Functions::new().with("handed", |args| {
        let count = args.len();
        Ok(Box::new(move |_: &[u8]| Ok(format!("{count} here").into())))
    });
    let (program, taken) = (
        program.with_functions(functions()),
        taken.with_functions(other),
    );
    assert_eq!(bytes(&program), "[Bytes([3])] ab");
    assert_eq!(bytes(&taken), "1 here");
    // So does what travels as text.
    let texts = ir(&plan).unwrap();
    let travelled = Program::from_ir(&plan, &texts).unwrap();
    assert_eq!(
        bytes(&travelled.with_functions(functions())),
        "[Bytes([3])] ab"
    );
    // Another name is another unit: no code is taken for it.
    let renamed = units.compile(&given("Handed")).unwrap();
    assert_eq!((units.counts().taken, units.counts().compiled), (1, 1));
    assert_eq!(
        renamed.with_functions(functions()).run(b"\x01ab"),
        Err(Error::Function(Broken::NotGiven("Handed".into())))
    );
}

#[test]
fn a_tiered_plan_calls_its_functions_in_either_engine() {
    let plan = one(0, all("shift", shift(1)));
    let shifted = |tiered: &Tiered| {
        tiered.run(b"abc").unwrap().unwrap().streams[0]
            .bytes
            .clone()
    };
    let units = Arc::new(Units::new());
    let tiered = Tiered::new(plan.clone(), units.clone()).unwrap();
    let missing = Err(Error::Function(Broken::NotGiven("shift".into())));
    assert_eq!(tiered.run(b"abc"), missing);
    let tiered = tiered.with_functions(functions());
    assert!(!tiered.compiled());
    assert_eq!(shifted(&tiered), b"bcd");
    tiered.expect(u64::MAX);
    assert_eq!(shifted(&tiered), b"bcd");
    assert!(tiered.compiled());
    // One that is compiled from the start is given them too.
    let ready = Tiered::new(plan, units).unwrap();
    assert!(ready.compiled());
    assert_eq!(ready.run(b"abc"), missing);
    assert_eq!(shifted(&ready.with_functions(functions())), b"bcd");
}
