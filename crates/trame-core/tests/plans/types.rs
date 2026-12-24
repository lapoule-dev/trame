//! Types that are not in the plan: what the function that reads one is
//! shown and handed, where what follows is read, what is kept of what it
//! found, how one that fails ends, what the check says of them and the key
//! of a unit that names one.

use trame_core::found::{Found, Item, MAX_NESTED};
use trame_core::plan::build::*;
use trame_core::plan::{
    Arg, Broken, Decoder, Error, Functions, Given, Left, MAX_ARGS, MAX_DEPTH, MAX_SLOTS, NotRead,
    Num, Op, Parsed, Plan, RUN_STEP, Reader, Reason, Rule, Undecoded, most_decoded, most_steps,
    run_explained_with, run_with,
};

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

fn path(names: &str) -> Vec<String> {
    names.split('.').map(str::to_string).collect()
}

/// The type, handed these, of which nothing is asked.
fn plain(name: &str, args: impl Into<Vec<Given>>) -> Op {
    typed(name, args, [], field(0, skip(Num::Left)))
}

/// A list of lists, so many times.
fn lists(deep: usize) -> Found {
    (0..deep).fold(Found::null(), |inside, _| Found::list([inside]))
}

/// Says what it is told is left, takes the steps it is handed, and gives up
/// when there are fewer.
struct Counts(u64);

impl Reader for Counts {
    fn read(&self, _: &[u8]) -> Result<(usize, Found), String> {
        panic!("it is asked with what is left")
    }

    fn read_within(&self, _: &[u8], left: &mut Left) -> Result<(usize, Found), NotRead> {
        let levels = Found::int(left.levels as i64);
        match left.steps.checked_sub(self.0) {
            Some(steps) => left.steps = steps,
            None => {
                left.steps = 0;
                return Err(NotRead::GaveUp("it takes more".into()));
            }
        }
        Ok((0, Found::structure([("levels", levels)])))
    }
}

fn functions() -> Functions {
    Functions::new()
        // Bytes that say how many they are, and how many of them are `a`.
        .with_type("run", |args| match args {
            [] => Ok(Box::new(|bytes: &[u8]| {
                let len = *bytes.first().ok_or("no byte says how many")? as usize;
                let held = bytes.get(1..1 + len).ok_or("they are not all there")?;
                let of_a = held.iter().filter(|byte| **byte == b'a').count();
                let counts = Found::structure([
                    ("a", Found::int(of_a as i64)),
                    ("all", Found::bool(of_a == len)),
                ]);
                let found = [
                    ("len", Found::named("length", len as i64)),
                    ("counts", counts),
                    ("bytes", Found::bytes(held)),
                    ("big", Found::int(u64::MAX)),
                ];
                Ok((1 + len, Found::structure(found)))
            })),
            _ => Err("it takes nothing".into()),
        })
        // What it was handed and shown, as text, and it reads two bytes.
        .with_type("handed", |args| {
            let handed = format!("{args:?}");
            Ok(Box::new(move |bytes: &[u8]| {
                Ok((2, Found::text(&format!("{handed} {}", bytes.len()))))
            }))
        })
        .with_type("nested", |args| match *args {
            [Arg::Int(deep)] => Ok(Box::new(move |_: &[u8]| Ok((0, lists(deep as usize))))),
            _ => Err("it takes one number".into()),
        })
        .with_type("zeros", |args| match *args {
            [Arg::Int(count)] => Ok(Box::new(move |_: &[u8]| {
                Ok((0, Found::bytes(&vec![0; count as usize])))
            })),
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

fn ran(plan: &Plan, input: &[u8]) -> Result<Option<Parsed>, Error> {
    run_with(plan, input, most_steps(input.len()), &functions()).0
}

fn matched(plan: &Plan, input: &[u8]) -> Parsed {
    ran(plan, input).unwrap().expect("no match")
}

/// The parts of what was found, which is a field.
fn said(parsed: &Parsed, input: &[u8], span: usize) -> String {
    let bytes = parsed.bytes(input, &parsed.spans[span]).unwrap();
    let mut found = Vec::new();
    let item = Item::of(bytes).unwrap();
    for event in item.events() {
        found.push(format!("{event:?}"));
    }
    found.join(" ")
}

#[test]
fn a_type_is_read_and_what_follows_is_read_after_it() {
    let kept = [
        (path("len"), [0, 1]),
        (path("counts.a"), [2, 3]),
        (path("counts.all"), [4, 5]),
    ];
    let run = typed("run", [], kept, field(0, skip(Num::Left)));
    let checks = [(0, 1), (1, 3), (2, 1), (3, 2), (4, 1), (5, 0)];
    let checks = checks.map(|(kept, value)| check(slot(kept).is(value)));
    let plan = one(
        6,
        seq([lit(b"<"), run, seq(checks), field(1, lit(b">")), lit(b"!")]),
    );
    let input = b"<\x03aba>!";
    let parsed = matched(&plan, input);
    assert_eq!(parsed.end, 7);
    // The stream was decoded from the bytes that were read, and holds what
    // was asked for before what was found.
    let [stream] = &parsed.streams[..] else {
        panic!("{:?}", parsed.streams);
    };
    assert_eq!((stream.start, stream.read.clone()), (8, 1..5));
    let asked: Vec<u8> = [3, 2, 0]
        .iter()
        .flat_map(|&word| [1, word, 0, 0, 0, 0, 0, 0, 0])
        .collect();
    assert_eq!(stream.bytes[..27], asked);
    let spans: Vec<_> = (parsed.spans.iter())
        .map(|span| (span.field, span.start, span.end))
        .collect();
    let after = 8 + stream.bytes.len() as u64;
    assert_eq!(spans, [(0, 8 + 27, after), (1, 5, 6)]);
    let run = said(&parsed, input, 0);
    assert!(
        run.contains(r#"Key("bytes") Value(Bytes([97, 98, 97]))"#),
        "{run}"
    );
    // It is read again at each place, after what the one before read.
    let input = b"\x01a\x00\x02bb";
    let plan = one(0, seq([many(plain("run", [])), end()]));
    let read: Vec<_> = (matched(&plan, input).streams.iter())
        .map(|stream| stream.read.clone())
        .collect();
    assert_eq!(read, [0..2, 2..3, 3..6]);
}

#[test]
fn a_member_is_kept_only_when_it_is_a_number_that_64_bits_hold() {
    let asked = |name: &str| {
        let plan = one(
            2,
            typed(
                "run",
                [],
                [(path(name), [0, 1])],
                seq([check(slot(0).is(0)), check(slot(1).is(0)), skip(Num::Left)]),
            ),
        );
        ran(&plan, b"\x01a").unwrap().is_some()
    };
    for none in [
        "no",
        "bytes",
        "counts",
        "counts.no",
        "len.name",
        "bytes.len",
        "big",
    ] {
        assert!(asked(none), "{none}");
    }
    assert!(!asked("len") && !asked("counts.a"));
}

#[test]
fn a_type_is_shown_its_view_and_handed_its_arguments() {
    let args = [
        Given::Int(Num::Pos),
        Given::Bool(num(1)),
        Given::Int(Num::Left),
    ];
    let plan = one(
        0,
        seq([
            skip(1),
            sub(4, seq([plain("handed", args), skip(2)])),
            skip(1),
        ]),
    );
    let input = b"abcdef";
    let parsed = matched(&plan, input);
    let said = said(&parsed, input, 0);
    assert_eq!(said, r#"Value(Text("[Int(1), Bool(true), Int(4)] 4"))"#);
}

/// Why nothing matched.
fn why(plan: &Plan, input: &[u8]) -> Reason {
    let (answer, refusal) = run_explained_with(plan, input, &functions());
    assert_eq!(answer, Ok(None));
    refusal.unwrap().tries.remove(0).why
}

#[test]
fn a_type_that_the_bytes_are_not_is_no_match() {
    let not = |name: &str, why: &str| {
        let (name, why) = (name.into(), why.into());
        Reason::Undecoded(Undecoded::Type { name, why })
    };
    let run = one(0, plain("run", []));
    assert_eq!(why(&run, b""), not("run", "no byte says how many"));
    assert_eq!(why(&run, b"\x02a"), not("run", "they are not all there"));
    let handed = one(0, plain("run", [Given::Int(num(1))]));
    assert_eq!(why(&handed, b"\x00"), not("run", "it takes nothing"));
    // It cannot have read more than it was shown.
    let more = one(0, sub(1, plain("handed", [])));
    let said = "it says that it read 2 bytes of 1";
    assert_eq!(why(&more, b"abc"), not("handed", said));
    // Another way is then tried.
    let other = one(0, choice([plain("run", []), skip(Num::Left)]));
    assert_eq!(matched(&other, b"\x05a").streams, []);
}

/// These, tried and given up in every way there is.
fn caught(body: Op) -> [Op; 4] {
    [
        body.clone(),
        choice([body.clone(), seq([])]),
        not(body.clone()),
        seq([many(body), skip(Num::Left)]),
    ]
}

#[test]
fn a_type_that_cannot_be_read_at_all_ends_the_run() {
    let deep = |nested: usize| plain("nested", [Given::Int(num(nested as i64))]);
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
            deep(MAX_NESTED + 1),
            Broken::GaveUp {
                name: "nested".into(),
                why: "what was found nests more than 1024 deep".into(),
            },
        ),
    ];
    for (body, broken) in ended {
        for body in caught(body) {
            let answer = ran(&one(0, body), b"abc");
            assert_eq!(answer, Err(Error::Function(broken.clone())));
        }
    }
    let plan = one(0, deep(MAX_NESTED));
    assert_eq!(matched(&plan, b"abc").end, 0);
    // One of `process` is not one that reads a type.
    let shift = Functions::new().with("absent", |_| {
        Ok(Box::new(|bytes: &[u8]| Ok(bytes.to_vec())))
    });
    let (answer, ..) = run_with(&one(0, plain("absent", [])), b"", 100, &shift);
    assert_eq!(
        answer,
        Err(Error::Function(Broken::TypeNotGiven("absent".into())))
    );
}

/// The steps of a run that matches.
fn steps(plan: &Plan, input: &[u8]) -> u64 {
    let (answer, _, steps) = run_with(plan, input, most_steps(input.len()), &functions());
    assert!(matches!(answer, Ok(Some(_))), "{answer:?}");
    // It is one step short with one fewer, and not with as many.
    let (same, _, _) = run_with(plan, input, steps, &functions());
    assert_eq!(same, answer);
    let most = steps - 1;
    let (fewer, _, _) = run_with(plan, input, most, &functions());
    assert_eq!(fewer, Err(Error::TooManySteps { most }));
    steps
}

#[test]
fn a_type_takes_steps_for_what_it_reads_and_for_what_it_finds() {
    // What it is shown and does not read costs nothing.
    let zeros = |count: i64| {
        one(
            0,
            seq([plain("zeros", [Given::Int(num(count))]), skip(Num::Left)]),
        )
    };
    let base = steps(&zeros(0), b"");
    assert_eq!(steps(&zeros(0), &[0; 4096]), base);
    // What it finds costs a step for each `RUN_STEP` bytes.
    let more = steps(&zeros(64 * RUN_STEP as i64), b"") - base;
    assert!((64..=64 + 1).contains(&more), "{more}");
    // And again for each name that is asked for.
    let asked = |members: usize| {
        let asked = (0..members).map(|_| (path("a"), [0, 1]));
        let count = Given::Int(num(64 * RUN_STEP as i64));
        steps(
            &one(2, typed("zeros", [count], asked, skip(Num::Left))),
            b"",
        )
    };
    // Each is read as well, which takes steps of its own.
    let looked = asked(3) - asked(2);
    assert!((64..=64 + 4).contains(&looked), "{looked}");
    // What it read costs as much as bytes passed over.
    let run = |len: u8| {
        let input = [&[len][..], &[b'b'; 255][..len as usize]].concat();
        let asked: [(Vec<String>, [usize; 2]); 0] = [];
        let first = typed("run", [], asked, skip(Num::Left));
        (
            steps(&one(0, first), &input),
            matched(&one(0, plain("run", [])), &input),
        )
    };
    let ((few, short), (many, long)) = (run(0), run(240));
    let found = (long.streams[0].bytes.len() - short.streams[0].bytes.len()) as u64;
    let expected = (240 + found) / RUN_STEP;
    assert!(
        (expected - 1..=expected + 1).contains(&(many - few)),
        "{few} {many} {expected}"
    );
}

#[test]
fn a_type_takes_the_steps_it_asks_for() {
    let counts = |steps: i64| one(0, plain("counts", [Given::Int(num(steps))]));
    let base = steps(&counts(0), b"");
    assert_eq!(steps(&counts(1000), b""), base + 1000);
    // One that gives up with none left gives up for want of steps.
    let most = most_steps(0);
    let answer = ran(&counts(most as i64), b"");
    assert_eq!(answer, Err(Error::TooManySteps { most }));
    // How deep the run is, is said.
    let levels = |body: Op| {
        let parsed = matched(&one(0, body), b"");
        said(&parsed, b"", 0)
    };
    let shallow = levels(plain("counts", [Given::Int(num(0))]));
    let deeper = levels(seq([seq([seq([plain("counts", [Given::Int(num(0))])])])]));
    let found = |said: &str| -> usize {
        let after = said.split("Value(Int(").nth(1).unwrap();
        after.split(')').next().unwrap().parse().unwrap()
    };
    // The operation, and what it reads the type in.
    assert_eq!(found(&shallow), MAX_DEPTH - 2);
    assert_eq!(found(&deeper), MAX_DEPTH - 5);
}

#[test]
fn what_is_found_counts_among_the_streams() {
    let most = most_decoded(0);
    // Beside its bytes: how long the names are, what it is, and its length
    // in four bytes.
    let beside = 8 + 1 + 4;
    let zeros = |count: u64| {
        let plan = one(
            0,
            typed(
                "zeros",
                [Given::Int(num(count as i64))],
                [],
                skip(Num::Left),
            ),
        );
        run_with(&plan, b"", u64::MAX, &functions()).0
    };
    assert!(matches!(zeros(most - beside), Ok(Some(_))));
    let more = Err(Error::TooMuchDecoded { most });
    assert_eq!(zeros(most - beside + 1), more);
}

#[test]
fn the_check_says_what_no_type_can_be() {
    let checked = |name: &str, args: Vec<Given>, asked: usize| {
        let asked = vec![path("a"); asked];
        let name = name.into();
        let decoder = Decoder::Type { name, args, asked };
        let plan = one(0, decode(decoder, skip(Num::Left)));
        plan.check().map_err(|error| error.what)
    };
    let int = Given::Int(num(0));
    assert_eq!(checked("a", vec![int.clone(); MAX_ARGS], MAX_SLOTS), Ok(()));
    let said = |what: &str| Err(what.to_string());
    assert_eq!(checked("", vec![], 0), said("a type with no name"));
    assert_eq!(
        checked("a", vec![int; MAX_ARGS + 1], 0),
        said("the type `a` handed 17 arguments, at most 16")
    );
    let none = Given::Str {
        on: num(0),
        of: Vec::new(),
    };
    assert_eq!(
        checked("a", vec![none], 0),
        said("argument 0 of the type `a` is one of no constant")
    );
    let most = format!(
        "the type `a` asked for {} members, at most {MAX_SLOTS}",
        MAX_SLOTS + 1
    );
    assert_eq!(checked("a", vec![], MAX_SLOTS + 1), said(&most));
}

#[test]
fn a_unit_is_known_by_the_types_it_names() {
    let key = |body: Op| one(2, body).rules[0].unit().key;
    let of = |name: &str, args: &[Given], asked: &[&str]| {
        let asked = asked.iter().map(|names| (path(names), [0, 1]));
        key(typed(
            name,
            args,
            asked.collect::<Vec<_>>(),
            skip(Num::Left),
        ))
    };
    let int = |value: i64| Given::Int(num(value));
    let keys = [
        of("ab", &[], &[]),
        of("a", &[], &[]),
        of("a", &[int(1)], &[]),
        of("a", &[int(2)], &[]),
        of("a", &[Given::Bool(num(1))], &[]),
        of("a", &[], &["b"]),
        of("a", &[], &["c"]),
        of("a", &[], &["b.c"]),
        of("a", &[], &["b", "c"]),
        key(decode(
            Decoder::Function {
                name: "a".into(),
                args: Vec::new(),
            },
            skip(Num::Left),
        )),
    ];
    for (place, one) in keys.iter().enumerate() {
        assert!(!keys[..place].contains(one), "{place}");
    }
    assert_eq!(of("a", &[int(1)], &["b.c"]), of("a", &[int(1)], &["b.c"]));
}

#[test]
fn a_plan_says_which_types_it_reads_and_where() {
    let process = Decoder::Function {
        name: "shift".into(),
        args: Vec::new(),
    };
    let read = |name: &str| typed(name, [], [], skip(Num::Left));
    let inside = field(1, read("inner"));
    let plan = one(0, seq([read("outer"), decode(process, inside)]));
    let called = |called: Vec<trame_core::plan::Called>| -> Vec<(String, Option<u32>)> {
        let one = |one: &trame_core::plan::Called| (one.function.to_string(), one.field);
        called.iter().map(one).collect()
    };
    let types = [("outer".into(), None), ("inner".into(), Some(1))];
    assert_eq!(called(plan.types()), types);
    assert_eq!(called(plan.functions()), [("shift".into(), Some(1))]);
}

#[test]
fn functions_and_types_have_names_apart() {
    let functions = functions().with("run", |_| Err("it decodes nothing".into()));
    assert!(functions.has_type("run") && functions.has("run"));
    assert!(functions.has_type("zeros") && !functions.has("zeros"));
    let few = Functions::new()
        .with_type("b", |_| Err("no".into()))
        .with("a", |_| Err("no".into()));
    assert_eq!(format!("{few:?}"), r#"{"a", "type b"}"#);
}
