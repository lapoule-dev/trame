//! `Op::Tried`: compiled code goes on past the bounds of a run where the
//! reference engine does.

use super::*;
use trame_core::found::Found;
use trame_core::plan::{Broken, Given, Left, MAX_FIELDS, NotRead, Reader};

fn nothing() -> Op {
    seq([])
}

/// The answer of a run that takes `most` steps at most, the same from both
/// engines, and the steps it takes.
fn within(plan: &Plan, input: &[u8], most: u64) -> (Result<Option<Parsed>, Error>, u64) {
    let program = Program::compile(plan).unwrap();
    agree_within(plan, &program, input, most, &|| format!("{plan:?}"))
}

/// The fields that both engines find, with how many bytes each covers.
fn found(plan: &Plan, input: &[u8], most: u64) -> Vec<(u32, u64)> {
    let parsed = within(plan, input, most).0.unwrap().expect("no match");
    let spans = parsed.spans.iter();
    spans
        .map(|span| (span.field, span.end - span.start))
        .collect()
}

/// These ways, and for each bound the field `c` as many times as it is far
/// in the list of them, and that number in a slot.
fn marked(ways: impl Into<Vec<Op>>) -> Op {
    let mark = |code: usize| {
        let mut all = vec![field(2, nothing()); code];
        all.push(set(0, code as i64));
        seq(all)
    };
    tried(ways, [1, 2, 3, 4].map(mark))
}

#[test]
fn a_call_too_deep_is_given_up_where_the_reference_engine_does() {
    let inside = marked([call(0, []), nothing()]);
    let mut plan = one(1, field(0, seq([lit(b"("), inside])));
    for slots in [1, 16, 17, 40] {
        plan.rules[0].slots = slots;
        let fields = found(&plan, &[b'('; 5000], 1 << 20);
        let deepest = fields.len() - 1;
        assert!((100..300).contains(&deepest), "{slots}: {deepest}");
        assert_eq!(fields[0], (0, deepest as u64));
        assert_eq!(fields[deepest], (2, 0));
        // One fewer is not too deep.
        let fewer = found(&plan, &vec![b'('; deepest - 1], 1 << 20);
        assert_eq!(fewer.last(), Some(&(0, 1)), "{slots}");
    }
}

#[test]
fn compiled_code_comes_back_from_wherever_a_bound_was_met() {
    // What is around is as it was: the position, the fields, the view and
    // the stream, however deep in calls and streams the bound was met.
    let xor = |body: Op| decode(Decoder::Xor(num(1)), body);
    let last = || times(1 << 40, nothing());
    let stops = [
        last(),
        call(2, []),
        xor(seq([skip(1), last()])),
        xor(seq([skip(1), call(2, [])])),
        at(0, 5, seq([skip(2), last()])),
        xor(at(1, 5, call(2, []))),
        xor(xor(xor(call(2, [])))),
        // Bytes that take several steps at once.
        seq([
            at(5, 5 + 400, bytes(ByteSet::EMPTY.inverted())),
            skip(1),
            last(),
        ]),
    ];
    let input = [&b"(abc)"[..], &[b'x'; 400]].concat();
    for stop in stops {
        for around in [
            nothing(),
            xor(skip(Num::Left)),
            seq([skip(1), xor(skip(Num::Left))]),
        ] {
            let read = seq([field(0, skip(1)), stop.clone()]);
            // What follows reads in a rule that it calls, somewhere else,
            // and here.
            let begins = |body: Op| at(Num::Pos - 1, Num::Pos, body);
            let body = seq([
                lit(b"("),
                ahead(around),
                marked([read]),
                check(slot(0).is(2)),
                call(3, []),
                field(1, begins(lit(b"("))),
                sub(3, seq([field(1, lit(b"abc")), end()])),
                skip(Num::Left),
            ]);
            let list = |body: Op| {
                rules(vec![
                    (0, 1, body),
                    (0, 0, last()),
                    (0, 0, seq([field(0, nothing()), last()])),
                    (0, 0, field(1, ahead(lit(b"abc)")))),
                ])
            };
            let expected = [(2, 0), (2, 0), (1, 0), (1, 0), (1, 3)];
            assert_eq!(found(&list(body.clone()), &input, 200), expected);
            // All of it in a stream.
            let coded: Vec<u8> = input.iter().map(|byte| byte ^ 1).collect();
            assert_eq!(found(&list(xor(body)), &coded, 200), expected);
        }
    }
}

#[test]
fn a_field_too_many_and_a_function_that_breaks_end_a_run_that_tries() {
    let input = [b'7'; 3000];
    let digits = many(field(0, byte(ByteSet::of(b"7"))));
    let plan = one(1, seq([marked([digits]), field(1, skip(Num::Left))]));
    let program = Program::compile(&plan).unwrap();
    let count = |most: usize| {
        let bounds = Bounds {
            fields: most,
            steps: most_steps(input.len()),
            decoded: most_decoded(input.len()),
        };
        let (mut spans, mut streams) = (Vec::new(), Vec::new());
        let answer = program.run_within(&input, &mut spans, &mut streams, bounds);
        (answer.0.map(|end| end.map(|_| spans.len())), answer.1)
    };
    // The run that finds no room starts again with more, from nothing.
    assert_eq!(count(MAX_FIELDS), (Ok(Some(3001)), 3002));
    assert_eq!(count(3001), (Ok(Some(3001)), 3002));
    assert_eq!(count(3000).0, Err(Error::TooManyFields));
    assert_eq!(count(20).0, Err(Error::TooManyFields));
    // Rounds that are too many are given up, with all they found.
    let few = within(&plan, &input, 2000).0.unwrap().unwrap();
    assert_eq!(few.spans.len(), 3);
    let broken = decode(
        Decoder::Function {
            name: "none".into(),
            args: Vec::new(),
        },
        skip(Num::Left),
    );
    let answer = within(&one(1, marked([broken, nothing()])), b"a", 100);
    let missing = Broken::NotGiven("none".into());
    assert_eq!(answer.0, Err(Error::Function(missing)));
}

#[test]
fn what_is_tried_decodes_as_much_as_the_rest_in_compiled_code_too() {
    let input = [b'x'; 1 << 16];
    let (bound, most) = (most_decoded(input.len()), u64::MAX / 4);
    // As many bytes given by a function, again and again, or made: 64 KiB
    // each time.
    let zeros = Decoder::Function {
        name: "zeros".into(),
        args: vec![Given::Int(num(1 << 16))],
    };
    let zeros = sub(0, decode(zeros, skip(Num::Left)));
    let made = make([held(num(0), num(1 << 16))], [], 1, 2);
    let functions = trame_testing::plans::functions();
    let fits = (bound >> 16) as i64;
    for add in [zeros, made] {
        let ran = |tried: i64, after: i64| {
            let (tried, after) = (times(tried, add.clone()), times(after, add.clone()));
            let plan = one(3, seq([marked([tried]), after]));
            let program = Program::compile(&plan).unwrap();
            let program = program.with_functions(functions.clone());
            let what = || format!("{plan:?}");
            let (answer, _) = agree_with((&plan, &program), &input, most, &functions, &what);
            answer.map(|parsed| parsed.expect("no match").spans.len())
        };
        assert_eq!(ran(fits, 0), Ok(0));
        assert_eq!(ran(fits + 1, fits), Ok(3));
        let over = Err(Error::TooMuchDecoded { most: bound });
        assert_eq!(ran(fits, fits + 1), over);
    }
}

/// Gives up on what starts with `?`, and takes a step for each byte.
struct Unsure;

impl Reader for Unsure {
    fn read(&self, _: &[u8]) -> Result<(usize, Found), String> {
        unreachable!("it is asked with what is left")
    }

    fn read_within(&self, bytes: &[u8], left: &mut Left) -> Result<(usize, Found), NotRead> {
        left.steps = left.steps.saturating_sub(bytes.len() as u64);
        match bytes.first() {
            Some(b'?') => Err(NotRead::GaveUp("it is not sure".into())),
            Some(_) => Ok((1, Found::int(left.steps as i64))),
            None => Err(NotRead::No("nothing is there".into())),
        }
    }
}

fn unsure() -> Op {
    let decoder = Decoder::Type {
        name: "unsure".into(),
        args: Vec::new(),
        asked: Vec::new(),
    };
    decode(decoder, skip(Num::Left))
}

fn functions() -> Functions {
    Functions::new().with_type("unsure", |_| Ok(Box::new(Unsure)))
}

#[test]
fn a_reader_that_gives_up_is_gone_past_in_compiled_code_too() {
    let plan = one(1, seq([marked([unsure()]), field(1, skip(Num::Left))]));
    let program = Program::compile(&plan).unwrap();
    let program = program.with_functions(functions());
    for (input, code, starts) in [
        (&b"ab"[..], 0, 1),
        (b"?b", 4, 0),
        // Out of steps, whatever it says.
        (b"?23456789", 2, 0),
    ] {
        let what = || format!("{input:?}");
        let (answer, _) = agree_with((&plan, &program), input, 8, &functions(), &what);
        let parsed = answer.unwrap().unwrap();
        assert_eq!(parsed.spans.last().unwrap().start, starts, "{input:?}");
        assert_eq!(parsed.spans.len(), 1 + code);
    }
    let bare = Program::compile(&one(0, unsure())).unwrap();
    let ends = bare.with_functions(functions()).run(b"?");
    assert!(matches!(
        ends,
        Err(Error::Function(Broken::GaveUp { ref name, .. })) if name == "unsure"
    ));
}
