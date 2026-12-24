//! Functions that decode and are not in the plan: what they are handed, what
//! becomes of what they give, how one that fails, that is missing or that
//! panics ends, what the check says of them and the key of a unit that
//! names one.

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use trame_core::plan::build::*;
use trame_core::plan::{
    Arg, Broken, Called, Decoder, Error, Function, Functions, Given, MAX_ARGS, MAX_NESTING, Num,
    Op, Parsed, Plan, RUN_STEP, Reason, Rule, Stream, Undecoded, most_decoded, most_steps, one_of,
    run_explained, run_explained_with, run_with,
};
use trame_core::prim::Prim;

fn rule(slots: usize, body: Op) -> Rule {
    Rule {
        name: "rule".into(),
        params: 0,
        slots,
        body,
        gives: Vec::new(),
    }
}

fn one(slots: usize, body: Op) -> Plan {
    Plan {
        rules: vec![rule(slots, body)],
        fields: vec!["a".into(), "b".into()],
    }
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

/// Adds a number to every byte, and says what it cannot read.
struct Shift(u8);

impl Function for Shift {
    fn decode(&self, bytes: &[u8]) -> Result<Vec<u8>, String> {
        match bytes.first() {
            Some(b'!') => Err(format!("{} bytes that start with `!`", bytes.len())),
            _ => Ok(bytes.iter().map(|byte| byte.wrapping_add(self.0)).collect()),
        }
    }
}

/// What a panic may hold that is not text. It panics again when dropped.
struct Falls;

impl Drop for Falls {
    fn drop(&mut self) {
        panic!("it fell");
    }
}

impl Function for Falls {
    fn decode(&self, bytes: &[u8]) -> Result<Vec<u8>, String> {
        Ok(bytes.to_vec())
    }
}

fn functions() -> Functions {
    Functions::new()
        .with("shift", |args| match args {
            [Arg::Int(by)] => Ok(Box::new(Shift(*by as u8))),
            _ => Err("it takes one number".into()),
        })
        // What it was handed, as text, whatever the bytes.
        .with("handed", |args| {
            let handed = format!("{args:?}").into_bytes();
            Ok(Box::new(move |_: &[u8]| Ok(handed.clone())))
        })
        .with("zeros", |args| match *args {
            [Arg::Int(count)] => Ok(Box::new(move |_: &[u8]| Ok(vec![0; count as usize]))),
            _ => Err("it takes one number".into()),
        })
        .with("panics.making", |_| panic!("nothing is made"))
        .with("panics.decoding", |_| {
            Ok(Box::new(|bytes: &[u8]| panic!("{} bytes", bytes.len())))
        })
        .with("panics.dropped", |_| Ok(Box::new(Falls)))
        .with("panics.badly", |_| std::panic::panic_any(Falls))
}

fn ran(plan: &Plan, input: &[u8]) -> Result<Option<Parsed>, Error> {
    run_with(plan, input, most_steps(input.len()), &functions()).0
}

/// The streams of a run that matches.
fn streams(plan: &Plan, input: &[u8]) -> Vec<Stream> {
    ran(plan, input).unwrap().expect("no match").streams
}

#[test]
fn a_function_makes_a_stream_of_the_bytes_of_its_view() {
    let inside = seq([field(0, lit(b"weft")), field(1, skip(Num::Left))]);
    let shift = function("shift", [Given::Int(num(-1))]);
    let plan = one(
        0,
        seq([lit(b"<"), sub(6, decode(shift, inside)), lit(b">")]),
    );
    let input = b"<xfguvq>";
    let parsed = ran(&plan, input).unwrap().unwrap();
    // The function is handed the view and no more, and its stream has
    // addresses of its own, as that of a codec.
    let stream = Stream {
        start: 9,
        bytes: b"weftup".to_vec(),
        read: 1..7,
    };
    assert_eq!((parsed.end, &parsed.streams[..]), (8, &[stream][..]));
    let spans: Vec<_> = (parsed.spans.iter())
        .map(|span| (span.field, span.start, span.end))
        .collect();
    assert_eq!(spans, [(0, 9, 13), (1, 13, 15)]);
    // Each time it is met it is asked again, with what it is handed there.
    let keyed = |slot_: usize| {
        let shift = function("shift", [Given::Int(slot(slot_))]);
        seq([keep(Prim::U8, slot_), sub(2, decode(shift, skip(2)))])
    };
    let twice = one(2, seq([keyed(0), keyed(1)]));
    let bytes: Vec<_> = (streams(&twice, b"\x01ab\x02ab").into_iter())
        .map(|stream| (stream.start, stream.bytes))
        .collect();
    assert_eq!(bytes, [(7, b"bc".to_vec()), (10, b"cd".to_vec())]);
    // The stream of one is decoded by another, and it may be empty.
    let nested = |by: i64| function("shift", [Given::Int(num(by))]);
    let plan = one(0, decode(nested(1), decode(nested(1), skip(Num::Left))));
    let found = streams(&plan, b"ab");
    assert_eq!(found[1].bytes, b"cd");
    assert_eq!(found[1].read, 3..5);
    assert_eq!(streams(&plan, b"")[1].bytes, b"");
}

#[test]
fn a_function_is_handed_numbers_worked_out_and_constants() {
    let handed = |args: Vec<Given>| {
        let plan = one(1, seq([keep(Prim::S8, 0), all("handed", args)]));
        let stream = streams(&plan, b"\xffabc").pop().unwrap();
        String::from_utf8(stream.bytes).unwrap()
    };
    // The slot holds -1, and three bytes are left from the position 1.
    let numbers = vec![
        Given::Int(slot(0)),
        Given::Int(Num::Pos),
        Given::Int(Num::Left * 100),
        Given::Int(peek(0)),
        Given::Bool(num(0)),
        Given::Bool(num(1)),
        Given::Bool(num(-2)),
        Given::Float(float(1.5)),
        Given::Float(float(-0.0)),
    ];
    assert_eq!(
        handed(numbers),
        "[Int(-1), Int(1), Int(300), Int(97), Bool(false), Bool(true), Bool(true), \
         Float(1.5), Float(-0.0)]"
    );
    let text = |on: Num| Given::Str {
        on,
        of: vec!["warp".into(), "\u{e9}t\u{e9}".into(), String::new()],
    };
    let bytes = |on: Num| Given::Bytes {
        on,
        of: vec![vec![1, 2], vec![255]],
    };
    let chosen = vec![text(num(0)), text(num(1)), text(num(2)), text(num(3))];
    assert_eq!(
        handed(chosen),
        "[Str(\"warp\"), Str(\"\u{e9}t\u{e9}\"), Str(\"\"), Str(\"\")]"
    );
    // A number that is no place takes the last.
    let chosen = vec![bytes(num(0)), bytes(num(1)), bytes(slot(0)), bytes(num(9))];
    assert_eq!(
        handed(chosen),
        "[Bytes([1, 2]), Bytes([255]), Bytes([255]), Bytes([255])]"
    );
    assert_eq!(handed(Vec::new()), "[]");
    assert_eq!(handed(vec![Given::Int(num(7)); MAX_ARGS]).len(), 16 * 8);
    assert_eq!(
        [-1, 0, 1, 2, i64::MIN, i64::MAX].map(|value| one_of(value, 2)),
        [1, 0, 1, 1, 1, 1]
    );
}

#[test]
fn a_function_that_says_that_it_failed_is_no_match_with_its_reason() {
    let plan = one(0, seq([lit(b"<"), all("shift", [Given::Int(num(1))])]));
    let (answer, stopped) = run_explained_with(&plan, b"<!abc", &functions());
    assert_eq!(answer, Ok(None));
    let stopped = stopped.unwrap();
    let why = Reason::Undecoded(Undecoded::Function {
        name: "shift".into(),
        why: "4 bytes that start with `!`".into(),
    });
    assert_eq!((stopped.at, &stopped.tries[0].why), (1, &why));
    // So is one that does not take its arguments.
    let wrong = one(0, all("shift", [Given::Bool(num(1))]));
    let (answer, stopped) = run_explained_with(&wrong, b"abc", &functions());
    assert_eq!(answer, Ok(None));
    let why = Reason::Undecoded(Undecoded::Function {
        name: "shift".into(),
        why: "it takes one number".into(),
    });
    assert_eq!(stopped.unwrap().tries[0].why, why);
    // A choice tries what comes after it.
    let or = one(
        0,
        choice([all("shift", [Given::Int(num(1))]), field(1, lit(b"!abc"))]),
    );
    let parsed = ran(&or, b"!abc").unwrap().unwrap();
    assert_eq!((parsed.spans[0].field, parsed.streams.len()), (1, 0));
    // A body that does not match what it gave fails as any other.
    let body = one(
        0,
        decode(function("shift", [Given::Int(num(1))]), lit(b"b")),
    );
    assert_eq!(ran(&body, b"b"), Ok(None));
    assert_eq!(ran(&body, b"ab"), Ok(None));
    assert!(ran(&body, b"a").unwrap().is_some());
}

/// Where nothing that catches a failure goes on past what ends a run.
fn caught(body: Op) -> [Op; 4] {
    [
        body.clone(),
        choice([body.clone(), seq([])]),
        not(body.clone()),
        seq([many(body), skip(Num::Left)]),
    ]
}

#[test]
fn a_function_that_is_not_given_ends_the_run_by_its_name() {
    let broken = Error::Function(Broken::NotGiven("nested.custom_fx".into()));
    assert_eq!(
        broken.to_string(),
        "no function `nested.custom_fx` was given"
    );
    for body in caught(all("nested.custom_fx", [Given::Int(num(7))])) {
        let plan = one(0, body);
        assert_eq!(ran(&plan, b"abc"), Err(broken.clone()));
        let (answer, stopped) = run_explained_with(&plan, b"abc", &functions());
        assert_eq!((answer, stopped), (Err(broken.clone()), None));
    }
    // A run that is given none: every way of running that takes none.
    let plan = one(0, all("shift", [Given::Int(num(1))]));
    let missing = Err(Error::Function(Broken::NotGiven("shift".into())));
    assert_eq!(trame_core::plan::run(&plan, b"abc"), missing);
    assert_eq!(run_explained(&plan, b"abc"), (missing, None));
    assert!(ran(&plan, b"abc").unwrap().is_some());
    // One that is not come to is not missed: whoever wants to know before
    // looks for its name in the plan.
    let never = one(0, choice([lit(b"a"), all("nested.custom_fx", [])]));
    assert!(ran(&never, b"abc").unwrap().is_some());
}

#[test]
fn a_function_that_panics_ends_the_run_and_nothing_else() {
    let said = [
        ("panics.making", "nothing is made"),
        ("panics.decoding", "3 bytes"),
        ("panics.dropped", "it fell"),
        ("panics.badly", "something that is not text"),
    ];
    for (name, said) in said {
        let broken = Error::Function(Broken::Panicked {
            name: name.into(),
            said: said.into(),
        });
        assert_eq!(
            broken.to_string(),
            format!("the function `{name}` panicked: {said}")
        );
        for body in caught(all(name, [])) {
            assert_eq!(ran(&one(0, body), b"abc"), Err(broken.clone()));
        }
    }
    // The run that comes after is as any other.
    let plan = one(0, all("shift", [Given::Int(num(1))]));
    assert_eq!(streams(&plan, b"abc")[0].bytes, b"bcd");
}

/// The answer of a run of `most` steps at most, and the steps it took.
fn within(plan: &Plan, input: &[u8], most: u64) -> (Result<Option<Parsed>, Error>, u64) {
    let (answer, _, steps) = run_with(plan, input, most, &functions());
    (answer, steps)
}

#[test]
fn what_a_function_gives_is_paid_for_in_steps() {
    // One for the rule, one for the stream, one for each sixteen whole
    // bytes read and one for each sixteen given.
    let costs = |given: i64, read: usize| {
        let plan = one(0, all("zeros", [Given::Int(num(given))]));
        let input = vec![1; read];
        let (answer, steps) = within(&plan, &input, 1000);
        assert!(answer.unwrap().is_some());
        // As many are enough, and one fewer is not.
        assert_eq!(within(&plan, &input, steps).1, steps);
        let most = steps - 1;
        let over = Err(Error::TooManySteps { most });
        assert_eq!(within(&plan, &input, most), (over, most));
        steps
    };
    assert_eq!(costs(0, 0), 2);
    assert_eq!(costs(15, 15), 2);
    assert_eq!(costs(16, 15), 3);
    assert_eq!(costs(15, 16), 3);
    assert_eq!(costs(160, 33), 14);
    // One that fails costs what it read.
    let fails = one(0, all("shift", [Given::Int(num(1))]));
    let input = [b'!'; 32];
    assert_eq!(within(&fails, &input, 1000), (Ok(None), 4));
    // Rounds over what a function gives stay within the bound of a run.
    let rounds = one(
        0,
        seq([times(1 << 40, all("zeros", [Given::Int(num(1600))]))]),
    );
    let most = most_steps(0);
    let over = Err(Error::TooManySteps { most });
    assert_eq!(within(&rounds, b"", most), (over, most));
}

#[test]
fn what_a_function_gives_is_held_within_the_bound_on_decoded_bytes() {
    let zeros = |count: u64| one(0, all("zeros", [Given::Int(num(count as i64))]));
    let most = most_decoded(3);
    let steps = u64::MAX / RUN_STEP;
    let full = within(&zeros(most), b"abc", steps).0.unwrap().unwrap();
    assert_eq!(full.streams[0].bytes.len() as u64, most);
    let over = Err(Error::TooMuchDecoded { most });
    assert_eq!(within(&zeros(most + 1), b"abc", steps).0, over);
    // All the streams together: one that fits alone does not after another.
    let half = |count: u64| all("zeros", [Given::Int(num(count as i64))]);
    let both = |first, second| one(0, seq([also(half(first)), half(second)]));
    let fits = within(&both(most / 2, most - most / 2), b"abc", steps).0;
    assert_eq!(fits.unwrap().unwrap().streams.len(), 2);
    let too_much = within(&both(most / 2, most - most / 2 + 1), b"abc", steps).0;
    assert_eq!(too_much, over);
    // The bound that is met first is the one told: two steps are taken
    // before the function is called, and those left pay for less.
    let few = (most / RUN_STEP) - 10;
    let told = within(&zeros(most + 1), b"abc", few);
    assert_eq!(told, (Err(Error::TooManySteps { most: few }), few));
    // When both pay for as much, it is the one on bytes. Three steps are
    // taken before the second call, and the first gave one byte.
    let level = (most - 16) / RUN_STEP + 3;
    let second = both(1, most);
    assert_eq!(within(&second, b"abc", level).0, over);
    let few = Err(Error::TooManySteps { most: level - 1 });
    assert_eq!(within(&second, b"abc", level - 1), (few, level - 1));
}

#[test]
fn a_function_is_made_from_its_arguments_each_time_and_asked_once() {
    let (made, asked) = (Arc::new(AtomicUsize::new(0)), Arc::new(AtomicUsize::new(0)));
    let counted = {
        let (made, asked) = (made.clone(), asked.clone());
        Functions::new().with("counted", move |_| {
            made.fetch_add(1, Ordering::Relaxed);
            let asked = asked.clone();
            Ok(Box::new(move |bytes: &[u8]| {
                asked.fetch_add(1, Ordering::Relaxed);
                Ok(bytes.to_vec())
            }))
        })
    };
    let each = sub(1, decode(function("counted", []), skip(1)));
    let plan = one(0, times(3, each));
    let (answer, ..) = run_with(&plan, b"abc", 1000, &counted);
    assert_eq!(answer.unwrap().unwrap().streams.len(), 3);
    let counts = || (made.load(Ordering::Relaxed), asked.load(Ordering::Relaxed));
    assert_eq!(counts(), (3, 3));
    // A copy shares the functions; a name given again takes the new one.
    let other = counted
        .clone()
        .with("counted", |_| Ok(Box::new(|_: &[u8]| Ok(vec![0]))));
    let of = |functions: &Functions| {
        let answer = run_with(&plan, b"abc", 1000, functions).0;
        answer.unwrap().unwrap().streams[0].bytes.clone()
    };
    assert_eq!(of(&other), [0]);
    assert_eq!(counts(), (3, 3));
    assert_eq!(of(&counted.clone()), b"a");
    assert_eq!(counts(), (6, 6));
    assert!(counted.has("counted") && !counted.has("Counted"));
    assert_eq!(format!("{counted:?}"), "{\"counted\"}");
}

#[test]
fn the_check_refuses_what_no_function_can_be_handed() {
    let refused = |slots: usize, decoder: Decoder| {
        let plan = one(slots, decode(decoder, skip(Num::Left)));
        plan.check().map_err(|error| error.what)
    };
    assert_eq!(refused(0, function("f", [])), Ok(()));
    let said = |what: &str| Err(what.to_string());
    assert_eq!(
        refused(0, function("", [])),
        said("a function with no name")
    );
    let given = |count: usize| vec![Given::Int(num(1)); count];
    assert_eq!(refused(0, function("f", given(MAX_ARGS))), Ok(()));
    assert_eq!(
        refused(0, function("f", given(MAX_ARGS + 1))),
        said("the function `f` handed 17 arguments, at most 16")
    );
    let (on, one_empty) = (num(0), vec![Vec::new()]);
    let bytes = |of: Vec<Vec<u8>>| Given::Bytes { on: on.clone(), of };
    let text = |of: Vec<String>| Given::Str { on: on.clone(), of };
    let first = Given::Int(num(1));
    assert_eq!(refused(0, function("f", [bytes(one_empty)])), Ok(()));
    for none in [bytes(Vec::new()), text(Vec::new())] {
        assert_eq!(
            refused(0, function("f", [first.clone(), none])),
            said("argument 1 of the function `f` is one of no constant")
        );
    }
    // The numbers of an argument are looked at as all others.
    let slotted = |slot_: usize| {
        [
            Given::Int(slot(slot_)),
            Given::Bool(slot(slot_)),
            Given::Float(slot(slot_)),
            Given::Str {
                on: slot(slot_),
                of: vec![String::new()],
            },
            Given::Bytes {
                on: slot(slot_),
                of: vec![Vec::new()],
            },
        ]
    };
    for arg in slotted(0) {
        assert_eq!(refused(1, function("f", [first.clone(), arg])), Ok(()));
    }
    for arg in slotted(1) {
        let refusal = refused(1, function("f", [first.clone(), arg]));
        assert_eq!(refusal, said("slot 1 of 1"));
    }
    let deep = |levels: usize| (0..levels).fold(num(1), |deep, _| deep + 1);
    let nested = |levels| function("f", [first.clone(), Given::Int(deep(levels))]);
    assert_eq!(refused(0, nested(MAX_NESTING - 2)), Ok(()));
    assert_eq!(
        refused(0, nested(MAX_NESTING - 1)),
        said("nested more than 256 deep")
    );
    // And they count in how deep a rule goes.
    let plan = |levels| one(0, decode(nested(levels), skip(0)));
    let depth = |levels| plan(levels).rules[0].depth();
    assert!(depth(200) > depth(100) && depth(100) > depth(1));
}

#[test]
fn the_key_of_a_unit_has_the_name_of_its_function() {
    let key = |decoder: Decoder| rule(1, decode(decoder, end())).unit().key.to_string();
    let bytes = |on: Num, of: &[&[u8]]| Given::Bytes {
        on,
        of: of.iter().map(|one| one.to_vec()).collect(),
    };
    let text = |of: &[&str]| Given::Str {
        on: num(0),
        of: of.iter().map(|one| one.to_string()).collect(),
    };
    let decoders = [
        function("f", []),
        function("g", []),
        function("n.f", []),
        function("f", [Given::Int(num(1))]),
        function("f", [Given::Int(num(2))]),
        function("f", [Given::Int(num(1)), Given::Int(num(1))]),
        function("f", [Given::Bool(num(1))]),
        function("f", [Given::Float(num(1))]),
        function("f", [Given::Int(slot(0))]),
        function("f", [text(&["1"])]),
        function("f", [text(&["1", ""])]),
        function("f", [text(&["", "1"])]),
        function("f", [bytes(num(0), &[b"1"])]),
        function("f", [bytes(num(1), &[b"1"])]),
        function("f", [bytes(num(0), &[b"2"])]),
        function("f", [bytes(num(0), &[b"1", b"2"])]),
        function("f", [bytes(num(0), &[b"12"])]),
        Decoder::Xor(num(1)),
        Decoder::Rotate(num(1)),
    ];
    let mut keys: Vec<_> = decoders.iter().cloned().map(key).collect();
    keys.sort();
    keys.dedup();
    assert_eq!(keys.len(), decoders.len());
    // It names code that outlives a process: it is written as it was, or
    // under another version.
    let frozen = function(
        "nested.deeply.custom_fx",
        [
            Given::Int(slot(0)),
            Given::Bool(num(1)),
            Given::Float(float(1.5)),
            text(&["warp", "weft"]),
            bytes(slot(0), &[&[32, 48], &[]]),
        ],
    );
    assert_eq!(
        key(frozen),
        "c0511a58c7ee7525fc44aaaade5dc1ba7476d31f1a4c3c8f72acdfe8a0dc3d12"
    );
}

#[test]
fn a_plan_says_which_functions_it_calls_and_where() {
    let calls = |name: &str| decode(function(name, []), end());
    let body = seq([
        calls("alone"),
        field(0, field(1, choice([calls("held"), calls("held")]))),
        field(1, decode(function("outer", []), calls("inner"))),
        field(0, many(times(2, sub(1, ahead(calls("deep")))))),
        field(0, seq([not(calls("deep")), also(at(0, 1, calls("away")))])),
        switch_or(0, [case(1, calls("case"))], calls("default")),
        call(1, []),
        decode(Decoder::Xor(num(1)), calls("alone")),
        field(1, calls("alone")),
        // What is read in the decoded bytes says more than what holds them.
        field(1, all("read", [])),
        decode(
            function("nested", []),
            choice([seq([end(), sub(1, times(1, all("all", [])))]), end()]),
        ),
        field(
            1,
            decode(
                function("chosen", []),
                switch_or(0, [case(1, end())], many(at(0, 1, field(0, end())))),
            ),
        ),
    ]);
    let mut plan = one(0, body);
    plan.rules.push(rule(0, calls("alone")));
    let called = |function, rule, field| Called {
        function,
        rule,
        field,
    };
    assert_eq!(
        plan.functions(),
        [
            called("alone", 0, None),
            called("held", 0, Some(1)),
            called("outer", 0, Some(1)),
            called("inner", 0, Some(1)),
            called("deep", 0, Some(0)),
            called("away", 0, Some(0)),
            called("case", 0, None),
            called("default", 0, None),
            called("alone", 0, Some(1)),
            called("read", 0, Some(0)),
            called("nested", 0, Some(0)),
            called("all", 0, Some(0)),
            called("chosen", 0, Some(0)),
            called("alone", 1, None),
        ]
    );
    assert_eq!(one(0, end()).functions(), []);
}
