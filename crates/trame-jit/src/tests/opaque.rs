//! Types that are not in the plan, read from machine code: what the
//! reference engine answers, whatever reads them does.

use super::store::Dir;
use super::*;
use trame_core::found::{Found, MAX_NESTED};
use trame_core::plan::{
    Arg, Broken, Functions, Given, Left, MAX_ARGS, NotRead, Reader, Ready, run_with,
};

/// Takes the steps it is handed, and says how many levels it is told are
/// left.
struct Counts(u64);

impl Reader for Counts {
    fn read(&self, _: &[u8]) -> Result<(usize, Found), String> {
        Err("it is asked with what is left".into())
    }

    fn read_within(&self, _: &[u8], left: &mut Left) -> Result<(usize, Found), NotRead> {
        let enough = left.steps >= self.0;
        left.steps = left.steps.saturating_sub(self.0);
        if !enough {
            return Err(NotRead::GaveUp("it takes more".into()));
        }
        let levels = Found::int(left.levels as i64);
        Ok((0, Found::structure([("levels", levels)])))
    }
}

/// Takes 50 steps to make, and reads a byte.
struct Made;

impl Reader for Made {
    fn read(&self, _: &[u8]) -> Result<(usize, Found), String> {
        Ok((1, Found::null()))
    }

    fn making(&self) -> u64 {
        50
    }
}

/// Readers for every way that one may end.
fn functions() -> Functions {
    Functions::new()
        // As many bytes as the first says, with what it was handed.
        .with_type("run", |args| {
            let handed = format!("{args:?}");
            Ok(Box::new(move |bytes: &[u8]| {
                let len = usize::from(*bytes.first().ok_or("no byte says how many")? & 7);
                let held = bytes.get(1..1 + len).ok_or("they are not all there")?;
                let sum: i64 = held.iter().map(|byte| i64::from(*byte)).sum();
                let found = Found::structure([
                    ("len", Found::int(len as i64)),
                    ("in", Found::structure([("odd", Found::bool(sum % 2 == 1))])),
                    ("sum", Found::int(-sum)),
                    ("bytes", Found::bytes(held)),
                    ("handed", Found::text(&handed)),
                ]);
                Ok((1 + len, found))
            }))
        })
        .with_type("greedy", |_| {
            Ok(Box::new(|bytes: &[u8]| {
                Ok((bytes.len() + 1, Found::null()))
            }))
        })
        .with_type("zeros", |args| match *args {
            [Arg::Int(count)] => Ok(Box::new(move |_: &[u8]| {
                Ok((0, Found::bytes(&vec![0; count as usize])))
            })),
            _ => Err("it takes one number".into()),
        })
        .with_type("nested", |args| match *args {
            [Arg::Int(deep)] => {
                let inside = |inside, _| Found::list([inside]);
                let found = (0..deep).fold(Found::null(), inside);
                Ok(Box::new(move |_: &[u8]| Ok((0, found.clone()))))
            }
            _ => Err("it takes one number".into()),
        })
        .with_type("counts", |args| match *args {
            [Arg::Int(steps)] => Ok(Box::new(Counts(steps as u64))),
            _ => Err("it takes one number".into()),
        })
        .with_type("panics", |_| {
            Ok(Box::new(|bytes: &[u8]| panic!("{} bytes", bytes.len())))
        })
}

fn path(names: &str) -> Vec<String> {
    names.split('.').map(str::to_string).collect()
}

/// The type, handed these, of which nothing is asked.
fn plain(name: &str, args: impl Into<Vec<Given>>) -> Op {
    typed(name, args, [], field(0, skip(Num::Left)))
}

fn int(value: impl Into<Num>) -> [Given; 1] {
    [Given::Int(value.into())]
}

/// The answer of a program and the steps it takes, which must be those of
/// the reference engine with the same functions.
fn agree_with(
    plan: &Plan,
    program: &Program,
    input: &[u8],
    most: u64,
    functions: &Functions,
) -> (Result<Option<Parsed>, Error>, u64) {
    let (answer, _, steps) = run_with(plan, input, most, functions);
    let (mut spans, mut streams) = (Vec::new(), Vec::new());
    let (end, taken) = program.run_bounded(input, &mut spans, &mut streams, most);
    let parsed = |end| Parsed {
        end,
        spans,
        streams,
    };
    let compiled = (end.map(|end| end.map(parsed)), taken);
    assert_eq!(compiled, (answer, steps), "{plan:?}\non {input:?}");
    compiled
}

/// Both engines give the same answer with the steps of a run, with as many
/// as it takes and with one fewer. Gives the answer.
fn same(plan: &Plan, input: &[u8]) -> Result<Option<Parsed>, Error> {
    let functions = functions();
    let program = Program::compile(plan).unwrap();
    let program = program.with_functions(functions.clone());
    let usual = most_steps(input.len());
    let (answer, steps) = agree_with(plan, &program, input, usual, &functions);
    let exact = agree_with(plan, &program, input, steps, &functions);
    assert_eq!(exact, (answer.clone(), steps));
    let most = steps - 1;
    let (fewer, _) = agree_with(plan, &program, input, most, &functions);
    assert_eq!(fewer, Err(Error::TooManySteps { most }));
    answer
}

/// Whether a stream holds this text.
fn holds(parsed: &Parsed, stream: usize, text: &str) -> bool {
    let bytes = &parsed.streams[stream].bytes;
    bytes.windows(text.len()).any(|at| at == text.as_bytes())
}

#[test]
fn compiled_code_reads_a_type_and_goes_on_after_it() {
    let kept = [
        (path("len"), [0, 1]),
        (path("in.odd"), [2, 3]),
        (path("sum"), [4, 5]),
        (path("no"), [6, 7]),
    ];
    let args = [
        Given::Int(Num::Pos),
        Given::Int(slot(8)),
        Given::Int(Num::Left),
    ];
    let run = typed("run", args, kept, field(0, skip(Num::Left)));
    // What it is asked for is used, and kept past another one.
    let after = seq([
        check(slot(0).is(1)),
        skip(slot(1)),
        check(slot(2).is(1)),
        check(slot(3).is(1)),
        check(slot(5).is(-(97 + 98 + 98))),
        check(slot(6).is(0)),
        field(1, lit(b">")),
        plain("run", []),
        check(slot(1).is(3)),
    ]);
    let plan = one(
        9,
        seq([keep(Prim::U8, 8), sub(9, seq([run, after])), end()]),
    );
    let input = b"\x05\x03abb...>\x00";
    let parsed = same(&plan, input).unwrap().expect("no match");
    let read: Vec<_> = (parsed.streams.iter())
        .map(|stream| stream.read.clone())
        .collect();
    assert_eq!((parsed.end, &read[..]), (10, &[1..5, 9..10][..]));
    assert!(holds(&parsed, 0, "[Int(1), Int(5), Int(9)]"));
    // As many arguments and members as there may be.
    let most = vec![Given::Int(Num::Left); MAX_ARGS];
    let asked = (0..MAX_SLOTS / 2).map(|at| (path("len"), [2 * at, 2 * at + 1]));
    let all = typed("run", most, asked, skip(Num::Left));
    let last = check(slot(MAX_SLOTS / 2 * 2 - 1).is(2));
    let plan = one(MAX_SLOTS, seq([all, last, lit(b"c")]));
    assert_eq!(same(&plan, b"\x02abc").unwrap().unwrap().end, 4);
}

#[test]
fn compiled_code_reads_types_inside_one_another_and_in_decoded_bytes() {
    // Each in the bytes that the one around was given, and what follows
    // each is in the stream it was in before.
    let run = || plain("run", []);
    let inner = seq([run(), run(), skip(Num::Left)]);
    let shifted = decode(Decoder::Xor(num(1)), inner);
    let body = seq([run(), sub(6, shifted), run()]);
    let plan = rules(vec![
        (0, 0, seq([times(2, call(1, [])), end()])),
        (0, 0, body),
    ]);
    let once = b"\x01a\x03`a`\x00\x07\x02ab";
    let input = [&once[..], &once[..]].concat();
    let parsed = same(&plan, &input).unwrap().expect("no match");
    assert_eq!((parsed.end, parsed.streams.len()), (22, 2 * 5));
    let read = |stream: usize| parsed.streams[stream].read.clone();
    assert_eq!((read(0), read(4)), (0..2, 8..11));
    let decoded = parsed.streams[1].start;
    assert_eq!(read(2), decoded..decoded + 3);
    assert_eq!(read(3), decoded + 3..decoded + 5);
}

#[test]
fn a_type_that_fails_and_the_bounds_are_told_as_by_the_reference_engine() {
    let other = one(
        0,
        seq([choice([plain("run", []), skip(2)]), field(1, end())]),
    );
    assert_eq!(same(&other, b"\x05a").unwrap().unwrap().streams, []);
    assert_eq!(same(&other, b"\x05ab"), Ok(None));
    assert_eq!(same(&one(0, plain("greedy", [])), b"ab"), Ok(None));
    assert_eq!(same(&one(0, plain("zeros", [])), b"ab"), Ok(None));
    // What it reads and what it gives is counted, whatever it is shown.
    for given in [0, 15, 16, 160] {
        let zeros = one(0, seq([plain("zeros", int(given)), skip(Num::Left)]));
        assert!(same(&zeros, &[1; 33]).unwrap().is_some());
    }
    for len in 0..8 {
        let run = one(0, seq([plain("run", []), skip(Num::Left)]));
        assert!(same(&run, &[len; 9]).unwrap().is_some());
    }
    let functions = functions();
    let most = most_decoded(3);
    // Beside the bytes: how long the names are, what it is, their length.
    let beside = 8 + 1 + 4;
    for (given, answer) in [
        (most - beside, None),
        (most - beside + 1, Some(Error::TooMuchDecoded { most })),
    ] {
        let zeros = one(0, plain("zeros", int(given as i64)));
        let program = Program::compile(&zeros).unwrap();
        let program = program.with_functions(functions.clone());
        let ran = agree_with(&zeros, &program, b"abc", u64::MAX / 16, &functions);
        assert_eq!(ran.0.err(), answer);
    }
    let rounds = one(0, times(1 << 40, plain("zeros", int(1600))));
    let most = most_steps(0);
    assert_eq!(same(&rounds, b""), Err(Error::TooManySteps { most }));
    // One that takes steps of its own.
    let counts = |steps: i64| one(0, seq([plain("counts", int(steps)), plain("run", [])]));
    assert!(same(&counts(1000), b"\x01a").unwrap().is_some());
    let most = most_steps(2);
    let all = same(&counts(most as i64), b"\x01a");
    assert_eq!(all, Err(Error::TooManySteps { most }));
}

#[test]
fn a_type_is_told_how_deep_the_run_is() {
    // Under calls, operations, and slots that count for levels.
    let mut plan = rules(vec![
        (0, 0, seq([call(1, []), call(2, [])])),
        (0, 40, seq([plain("counts", int(0)), seq([call(2, [])])])),
        (0, 0, seq([seq([plain("counts", int(0))])])),
    ]);
    plan.fields = vec!["a".into(), "b".into()];
    let parsed = same(&plan, b"").unwrap().expect("no match");
    let said: std::collections::BTreeSet<_> = (parsed.streams.iter())
        .map(|stream| stream.bytes.clone())
        .collect();
    assert_eq!((parsed.streams.len(), said.len()), (3, 3));
}

#[test]
fn a_type_that_cannot_be_read_at_all_ends_the_run_of_compiled_code() {
    let caught = |body: Op| {
        [
            body.clone(),
            choice([body.clone(), seq([])]),
            not(body.clone()),
            seq([many(body), skip(Num::Left)]),
        ]
    };
    let ended = [
        (plain("absent", []), Broken::TypeNotGiven("absent".into())),
        (
            plain("panics", []),
            Broken::Panicked {
                name: "panics".into(),
                said: "3 bytes".into(),
            },
        ),
        (
            plain("nested", int(MAX_NESTED as i64 + 1)),
            Broken::GaveUp {
                name: "nested".into(),
                why: "what was found nests more than 1024 deep".into(),
            },
        ),
    ];
    for (body, broken) in ended {
        for body in caught(body) {
            for plan in [
                one(0, body.clone()),
                rules(vec![(0, 0, call(1, [])), (0, 0, body)]),
            ] {
                assert_eq!(same(&plan, b"abc"), Err(Error::Function(broken.clone())));
            }
        }
    }
    assert!(same(&one(0, plain("nested", int(MAX_NESTED as i64))), b"").is_ok());
}

/// Every operation inside one, and itself, handed to `change`.
fn each(op: &mut Op, change: &mut dyn FnMut(&mut Op)) {
    match op {
        Op::Seq(items) | Op::Choice(items) => {
            items.iter_mut().for_each(|item| each(item, change));
        }
        Op::Many { body, .. }
        | Op::Times { body, .. }
        | Op::Sub { body, .. }
        | Op::Ahead(body)
        | Op::Not(body)
        | Op::Also(body)
        | Op::At { body, .. }
        | Op::Decode { body, .. }
        | Op::Field { body, .. } => each(body, change),
        Op::Switch { cases, default, .. } => {
            (cases.iter_mut()).for_each(|case| each(&mut case.body, change));
            if let Some(body) = default {
                each(body, change);
            }
        }
        _ => {}
    }
    change(op);
}

#[test]
fn plans_drawn_at_random_agree_when_they_read_types() {
    let cases = cases_to_draw(1200);
    let mut rng = Rng(0x6f70_6171_7565_7479);
    let functions = functions();
    let (mut named, mut matched, mut failed, mut broken) = (0, 0, 0, 0);
    for _ in 0..cases {
        let mut plan = drawn_plan(&mut rng);
        for rule in &mut plan.rules {
            // Two slots more, that nothing else reads or writes.
            let first = rule.slots;
            if first + 2 > MAX_SLOTS {
                continue;
            }
            rule.slots += 2;
            let mut change = |op: &mut Op| {
                // What passes over bytes reads a type instead, at times.
                if !matches!(op, Op::Skip(_) | Op::Run { .. } | Op::Lit(_)) || rng.below(2) == 0 {
                    return;
                }
                named += 1;
                let given = [Given::Int(Num::Left), Given::Int(slot(first + 1))];
                let asked = ["len", "in.odd", "bytes"][rng.below(3)];
                *op = match rng.below(40) {
                    0 => plain("panics", []),
                    1 => plain("nowhere", []),
                    2 => plain("greedy", []),
                    3 | 4 => plain("zeros", [Given::Int(slot(first + 1) & 63)]),
                    _ => typed(
                        "run",
                        given,
                        [(path(asked), [first, first + 1])],
                        skip(Num::Left),
                    ),
                };
            };
            each(&mut rule.body, &mut change);
        }
        // One whose rules now nest too deep, or stand still, is no plan.
        let Ok(program) = Program::compile(&plan) else {
            continue;
        };
        let program = program.with_functions(functions.clone());
        for _ in 0..6 {
            let mut input = drawn_input(&mut rng);
            for byte in &mut input {
                *byte = [*byte, *byte & 7][rng.below(2)];
            }
            let most = most_steps(input.len());
            let (answer, _) = agree_with(&plan, &program, &input, most, &functions);
            match answer {
                Ok(Some(parsed)) => matched += usize::from(!parsed.streams.is_empty()),
                Ok(None) => failed += 1,
                Err(Error::Function(_)) => broken += 1,
                Err(_) => {}
            }
        }
    }
    println!("{named} types; {matched} matched with a stream, {failed} failed, {broken} ended");
    if cases >= 1200 {
        assert!(named > 500 && matched > 500 && failed > 1000 && broken > 30);
    }
}

#[test]
fn a_stored_unit_names_its_type_and_what_is_asked_of_it() {
    let reads = |name: &str, asked: &str| {
        let asked = [(path(asked), [0, 1])];
        let run = typed(name, [Given::Int(num(7))], asked, field(0, skip(Num::Left)));
        one(2, seq([run, skip(slot(1))]))
    };
    let plan = reads("run", "len");
    let dir = Dir::new();
    dir.units().compile(&plan).unwrap();
    // Taken by another, it calls what that one is given under that name.
    let units = dir.units();
    let taken = units.compile(&plan).unwrap();
    assert_eq!((units.counts().taken, units.counts().compiled), (1, 0));
    let taken = taken.with_functions(functions());
    let parsed = taken.run(b"\x02ab..").unwrap().unwrap();
    assert_eq!(parsed.end, 5);
    assert!(holds(&parsed, 0, "[Int(7)]"));
    // So does what travels as text.
    let texts = ir(&plan).unwrap();
    let travelled = Program::from_ir(&plan, &texts).unwrap();
    let travelled = travelled.with_functions(functions());
    assert_eq!(travelled.run(b"\x02ab.."), Ok(Some(parsed)));
    // Another name, or another member, is another unit.
    for (count, other) in [reads("Run", "len"), reads("run", "sum")]
        .iter()
        .enumerate()
    {
        units.compile(other).unwrap();
        assert_eq!(units.counts().compiled, count as u64 + 1);
    }
}

#[test]
fn a_tiered_plan_reads_a_type_in_either_engine() {
    let plan = one(0, plain("run", []));
    let tiered = Tiered::new(plan, Arc::new(Units::new())).unwrap();
    let missing = Err(Error::Function(Broken::TypeNotGiven("run".into())));
    assert_eq!(tiered.run(b"\x01a"), missing);
    let tiered = tiered.with_functions(functions());
    let first = tiered.run(b"\x01a").unwrap().unwrap();
    assert!(!tiered.compiled());
    tiered.expect(u64::MAX);
    assert_eq!(tiered.run(b"\x01a"), Ok(Some(first)));
    assert!(tiered.compiled());
}

/// Parentheses inside one another, a type after each that opens and as many
/// bytes as it says.
fn nests() -> Plan {
    let run = typed(
        "run",
        int(slot(0)),
        [(path("len"), [1, 0])],
        field(0, skip(Num::Left)),
    );
    let inside = seq([lit(b"("), run, call(0, []), lit(b")")]);
    one(2, field(0, choice([inside, seq([])])))
}

/// Compiled code run inside another run answers as the reference engine
/// does there, takes the same steps and goes as deep.
#[test]
fn compiled_code_runs_inside_another_run() {
    let functions = functions().with_type("made", |_| Ok(Box::new(Made)));
    let made = |on: Num| typed("made", int(on), [], skip(Num::Left));
    let plans = [
        nests(),
        one(
            1,
            seq([made(Num::Pos), made(num(0)), many(made(Num::Pos & num(1)))]),
        ),
    ];
    let (mut told, mut random) = ([0; 5], Rng(11));
    for plan in &plans {
        let ready = Ready::new(plan.clone()).unwrap();
        let program = Program::compile(plan).unwrap();
        let program = program.with_functions(functions.clone());
        let tiered = Tiered::new(plan.clone(), Arc::new(Units::new())).unwrap();
        let tiered = tiered.with_functions(functions.clone());
        for _ in 0..600 {
            let deep = random.below(30);
            let input = [b"(\x02ab".repeat(deep), b")".repeat(deep)].concat();
            let left = Left {
                steps: [60, 400, 1 << 20][random.below(3)],
                levels: [20, 100, 1024][random.below(3)],
            };
            let mut taken = left;
            let (answer, _) = ready.run_inside(&input, &functions, &mut taken);
            for _ in 0..2 {
                let mut also = left;
                assert_eq!(program.run_inside(&input, &mut also), answer, "{left:?}");
                assert_eq!(also, taken);
                let mut also = left;
                assert_eq!(tiered.run_inside(&input, &mut also), answer, "{left:?}");
                assert_eq!(also, taken);
            }
            told[match answer {
                Ok(Some(_)) => 0,
                Ok(None) => 1,
                Err(Error::TooDeep) => 2,
                Err(Error::TooManySteps { most }) => {
                    assert_eq!((most, taken.steps), (left.steps, 0));
                    3
                }
                Err(_) => 4,
            }] += 1;
        }
        assert!(tiered.compiled());
    }
    assert!(told[0] > 100 && told[2] > 100 && told[3] > 100, "{told:?}");
}
