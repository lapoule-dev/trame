//! What a function is handed that stands in the run: strings, bytes and
//! lists, where one that is not there is no match, what looking for it
//! costs, what the check says of it and the key of a unit that hands it.

use trame_core::found::Found;
use trame_core::plan::build::*;
use trame_core::plan::{
    Arg, Decoder, Each, Error, Functions, Given, Held, MAX_ARGS, MAX_LISTS, Num, Op, Parsed, Piece,
    Plan, Reason, Rule, Undecoded, Unhanded, most_steps, run_explained_with, run_with,
};
use trame_core::prim::Prim;

fn one(slots: usize, body: Op) -> Plan {
    let rule = Rule {
        name: "rule".into(),
        params: 0,
        slots,
        body,
        gives: Vec::new(),
    };
    Plan {
        rules: vec![rule],
        fields: vec!["a".into(), "b".into()],
    }
}

fn fixed(bytes: &[u8]) -> Piece {
    Piece::Const(bytes.to_vec())
}

fn functions() -> Functions {
    let told = |args: &[Arg]| format!("{args:?}");
    Functions::new()
        // What it was handed, as text, whatever the bytes.
        .with("told", move |args| {
            let told = told(args).into_bytes();
            Ok(Box::new(move |_: &[u8]| Ok(told.clone())))
        })
        .with_type("told", move |args| {
            let told = Found::text(&told(args));
            Ok(Box::new(move |_: &[u8]| Ok((0, told.clone()))))
        })
        // How many elements the list that it is handed has.
        .with("count", |args| match args {
            [Arg::List(items)] => {
                let count = items.len().to_string().into_bytes();
                Ok(Box::new(move |_: &[u8]| Ok(count.clone())))
            }
            _ => Err("it takes one list".into()),
        })
}

fn held(of: (u8, Each), at: impl Into<Num>, len: impl Into<Num>) -> Given {
    Given::Held {
        of: Held {
            lists: of.0,
            each: of.1,
        },
        at: at.into(),
        len: len.into(),
    }
}

const TEXT: (u8, Each) = (0, Each::Str);
const BYTES: (u8, Each) = (0, Each::Bytes);

/// The function handed these, over nothing.
fn handing(name: &str, args: impl Into<Vec<Given>>) -> Op {
    let decoder = Decoder::Function {
        name: name.into(),
        args: args.into(),
    };
    sub(0, decode(decoder, field(0, skip(Num::Left))))
}

/// The answer of a run of `most` steps at most, and the steps it took.
fn within(plan: &Plan, input: &[u8], most: u64) -> (Result<Option<Parsed>, Error>, u64) {
    let (answer, _, steps) = run_with(plan, input, most, &functions());
    (answer, steps)
}

/// What the last function of a run gave.
fn given(plan: &Plan, input: &[u8]) -> String {
    let parsed = within(plan, input, most_steps(input.len())).0.unwrap();
    let last = parsed.expect("no match").streams.pop().unwrap();
    String::from_utf8(last.bytes).unwrap()
}

/// Why a run does not match: what the function was to be handed that is not
/// there.
fn missing(args: impl Into<Vec<Given>>, input: &[u8]) -> (usize, Unhanded) {
    let plan = one(0, seq([handing("told", args), skip(Num::Left)]));
    let (answer, stopped) = run_explained_with(&plan, input, &functions());
    assert_eq!(answer, Ok(None));
    match stopped.unwrap().tries.remove(0).why {
        Reason::Undecoded(Undecoded::Argument { name, place, why }) => {
            assert_eq!(name, "told");
            (place, why)
        }
        why => panic!("{why:?}"),
    }
}

#[test]
fn what_stands_in_the_file_is_handed_as_a_constant_is() {
    let args = [
        held(TEXT, 1, slot(0)),
        held(BYTES, Num::Pos, 2),
        held(TEXT, 0, 0),
        held(BYTES, 6, 0),
        Given::Int(slot(0)),
    ];
    let plan = one(1, seq([keep(Prim::U8, 0), handing("told", args), skip(5)]));
    assert_eq!(
        given(&plan, b"\x03\xc3\xa9t\x00\xff"),
        "[Str(\"\u{e9}t\"), Bytes([195, 169]), Str(\"\"), Bytes([]), Int(3)]"
    );
}

#[test]
fn what_stands_in_a_stream_of_the_run_is_handed_too() {
    // The whole of a stream that was made, and a part of one that was
    // decoded, once the run is out of it.
    let made = make([decimal(-12), fixed(b"!")], [], 0, 1);
    let decoded = decode(Decoder::Xor(num(1)), seq([set(2, Num::Pos), skip(2)]));
    let args = [held(TEXT, slot(0), slot(1)), held(BYTES, slot(2) + 1, 1)];
    let plan = one(3, seq([made, sub(2, decoded), handing("told", args)]));
    assert_eq!(given(&plan, b"ab"), "[Str(\"-12!\"), Bytes([99])]");
    // A type is handed the same.
    let args = [held(TEXT, 0, 2), Given::Bool(num(1)), held(BYTES, 1, 1)];
    let plan = one(0, typed("told", args, [], skip(Num::Left)));
    let parsed = within(&plan, b"ab", 100).0.unwrap().unwrap();
    let found = String::from_utf8_lossy(&parsed.streams[0].bytes).into_owned();
    assert!(
        found.contains("[Str(\"ab\"), Bool(true), Bytes([98])]"),
        "{found}"
    );
}

#[test]
fn what_is_not_in_the_run_is_no_match_where_it_is_handed() {
    let bytes = |at: i64, len: i64| missing([Given::Int(num(1)), held(BYTES, at, len)], b"abc");
    let nowhere = [
        (-1, 0),
        (-1, 1),
        (-1, 4),
        (2, 2),
        (3, -1),
        (4, 0),
        (4, 1),
        (i64::MAX, 1),
        (i64::MIN, 0),
        (0, i64::MAX),
        (0, -1),
    ];
    for (at, len) in nowhere {
        assert_eq!(bytes(at, len), (1, Unhanded::Nowhere), "{at} {len}");
    }
    // Of two that are not there, the first is told.
    let both = [held(BYTES, 1, 3), held(TEXT, 9, 1)];
    assert_eq!(missing(both, b"abc"), (0, Unhanded::Nowhere));
    // A string is text, and bytes are whatever they are.
    let text = [held(BYTES, 0, 1), held(TEXT, 0, 1)];
    assert_eq!(missing(text, b"\xe9t"), (1, Unhanded::NotText));
    // Bytes that go from the file into a stream are of neither.
    let across = [
        make([fixed(b"xy")], [], 0, 1),
        handing("told", [held(BYTES, 1, 2)]),
    ];
    assert_eq!(within(&one(2, seq(across)), b"ab", 100).0, Ok(None));
    // A choice goes on past it.
    let or = one(0, choice([handing("told", [held(TEXT, 9, 1)]), skip(1)]));
    assert_eq!(within(&or, b"a", 100).0.unwrap().unwrap().end, 1);
    // So does a type.
    let read = one(0, typed("told", [held(TEXT, 9, 1)], [], skip(0)));
    assert_eq!(within(&read, b"a", 100).0, Ok(None));
}

/// A list of numbers, each a byte that is read, and its last record in the
/// slot 0.
fn numbers(count: i64) -> Op {
    let each = seq([keep(Prim::U8, 1), record(0, (slot(1), num(0)), 2)]);
    times(count, each)
}

#[test]
fn a_list_is_handed_in_the_order_it_was_made() {
    let plan = |each, count: i64| {
        let args = [held((1, each), slot(0), count), Given::Int(num(7))];
        one(3, seq([numbers(count), handing("told", args)]))
    };
    assert_eq!(
        given(&plan(Each::Int, 3), b"\x05\x00\xff"),
        "[List([Int(5), Int(0), Int(255)]), Int(7)]"
    );
    assert_eq!(
        given(&plan(Each::Bool, 3), b"\x05\x00\xff"),
        "[List([Bool(true), Bool(false), Bool(true)]), Int(7)]"
    );
    assert_eq!(given(&plan(Each::Int, 0), b""), "[List([]), Int(7)]");
    let floats = seq([
        record(0, (float(1.5), num(0)), 1),
        record(0, (float(-0.0), num(0)), 1),
        handing("told", [held((1, Each::Float), slot(0), 2)]),
    ]);
    assert_eq!(
        given(&one(2, floats), b""),
        "[List([Float(1.5), Float(-0.0)])]"
    );
    // Strings and bytes are where they stand.
    let texts = |each| {
        let body = [
            record(0, (num(1), num(2)), 1),
            record(0, (num(0), num(0)), 1),
            record(0, (num(0), num(3)), 1),
            handing("told", [held((1, each), slot(0), 3)]),
            skip(3),
        ];
        one(2, seq(body))
    };
    assert_eq!(
        given(&texts(Each::Str), b"abc"),
        "[List([Str(\"bc\"), Str(\"\"), Str(\"abc\")])]"
    );
    assert_eq!(
        given(&texts(Each::Bytes), b"\x01\x02\xff"),
        "[List([Bytes([2, 255]), Bytes([]), Bytes([1, 2, 255])])]"
    );
}

#[test]
fn a_list_of_lists_is_handed_as_deep_as_it_goes() {
    // [[1, 2], [], [3]]
    let of = |kept: usize, items: &[i64]| {
        let item = |item: &i64| record(kept, (num(*item), num(0)), 3);
        seq(items.iter().map(item).collect::<Vec<_>>())
    };
    let body = [
        of(1, &[1, 2]),
        of(2, &[3]),
        record(0, (slot(1), num(2)), 3),
        record(0, (num(-1), num(0)), 3),
        record(0, (slot(2), num(1)), 3),
        handing("told", [held((2, Each::Int), slot(0), 3)]),
    ];
    assert_eq!(
        given(&one(4, seq(body)), b""),
        "[List([List([Int(1), Int(2)]), List([]), List([Int(3)])])]"
    );
    // One in another, as many times as there may be.
    let mut body = vec![record(0, (num(5), num(0)), 1)];
    for _ in 1..MAX_LISTS {
        body.push(record(0, (slot(0), num(1)), 1));
    }
    body.push(handing("told", [held((MAX_LISTS, Each::Int), slot(0), 1)]));
    let told = given(&one(2, seq(body)), b"");
    assert_eq!(told.matches("List").count(), usize::from(MAX_LISTS));
}

#[test]
fn a_list_that_was_not_made_is_no_match() {
    let list = |at: i64, len: i64| missing([held((1, Each::Int), at, len)], &[0; 24]);
    // No record is there, or too few.
    for (at, len) in [(-1, 1), (1, 1), (25, 1), (0, -1), (-1, -1), (0, i64::MIN)] {
        assert_eq!(list(at, len), (0, Unhanded::Nowhere), "{at} {len}");
    }
    // One element that is not there, or that is no text.
    let texts = |at: i64, len: i64, input: &[u8]| {
        let list = record(0, (num(at), num(len)), 1);
        let args = [Given::Int(num(1)), held((1, Each::Str), slot(0), 1)];
        let body = [list, handing("told", args), skip(Num::Left)];
        let (answer, stopped) = run_explained_with(&one(2, seq(body)), input, &functions());
        let why = stopped.map(|mut stopped| stopped.tries.remove(0).why);
        (answer.unwrap().is_some(), why)
    };
    let argument = |why| {
        let (name, place) = ("told".into(), 1);
        Some(Reason::Undecoded(Undecoded::Argument { name, place, why }))
    };
    assert_eq!(texts(0, 1, b"a"), (true, None));
    assert_eq!(texts(0, 2, b"a"), (false, argument(Unhanded::Nowhere)));
    assert_eq!(texts(-1, 0, b"a"), (false, argument(Unhanded::Nowhere)));
    assert_eq!(texts(0, 1, b"\xff"), (false, argument(Unhanded::NotText)));
}

/// The steps a plan takes, which are enough, and one fewer is not.
fn steps(plan: &Plan, input: &[u8]) -> u64 {
    let (answer, steps) = within(plan, input, 1_000_000);
    assert!(answer.unwrap().is_some());
    assert_eq!(within(plan, input, steps).1, steps);
    let most = steps - 1;
    let over = Err(Error::TooManySteps { most });
    assert_eq!(within(plan, input, most), (over, most));
    steps
}

#[test]
fn what_is_handed_costs_a_step_for_each_element_and_each_sixteen_bytes_of_text() {
    let input = [b'a'; 64];
    let handed = |args: Vec<Given>| steps(&one(0, seq([handing("told", args), skip(64)])), &input);
    // What it gives is counted too: the same text whatever is handed.
    let count = |given: Given| {
        let failing = one(0, choice([handing("count", [given]), skip(64)]));
        steps(&failing, &input)
    };
    let nothing = count(Given::Int(num(1)));
    assert_eq!(count(held(BYTES, 0, 64)), nothing);
    assert_eq!(count(held(TEXT, 0, 15)), nothing);
    assert_eq!(count(held(TEXT, 0, 16)), nothing + 1);
    assert_eq!(count(held(TEXT, 0, 64)), nothing + 4);
    assert!(handed(vec![held(TEXT, 0, 64); 2]) > handed(vec![held(BYTES, 0, 0); 2]));
    // Each element is a step, and each is a stream that was made: one step
    // for the stream and one for its sixteen whole bytes.
    let list = |count: i64| {
        let args = [held((1, Each::Int), slot(0), count)];
        let plan = one(3, seq([numbers(count), handing("count", args)]));
        steps(&plan, &input[..count as usize])
    };
    let made = |count: i64| steps(&one(3, numbers(count)), &input[..count as usize]);
    assert_eq!(list(9) - list(4), 5 + made(9) - made(4));
}

#[test]
fn a_list_that_says_it_goes_on_ends_with_the_run() {
    // A record whose element before is itself, and a length that no run
    // has steps for: an error, and no more memory than steps.
    let around = [
        make([word(1), word(1), word(0)], [], 0, 1),
        handing("count", [held((1, Each::Int), 1, i64::MAX)]),
    ];
    let plan = one(2, seq(around));
    let most = most_steps(0);
    let over = Err(Error::TooManySteps { most });
    assert_eq!(within(&plan, b"", most), (over, most));
    // Lists of one list, over and over: what they come to is bounded by
    // the steps too.
    let mut body = vec![
        record(0, (num(5), num(0)), 1),
        record(0, (num(5), num(0)), 1),
    ];
    for _ in 1..MAX_LISTS {
        body.push(seq([
            set(2, slot(0)),
            make([word(0), word(slot(2)), word(2)], [], 0, 1),
            make([word(slot(0)), word(slot(2)), word(2)], [], 0, 1),
        ]));
    }
    body.push(handing("count", [held((MAX_LISTS, Each::Int), slot(0), 2)]));
    let plan = one(3, seq(body));
    let most = 60_000;
    let over = Err(Error::TooManySteps { most });
    assert_eq!(within(&plan, b"", most), (over, most));
    assert!(within(&plan, b"", 200_000).0.unwrap().is_some());
}

#[test]
fn the_check_refuses_what_no_run_holds() {
    let checked = |of: (u8, Each)| {
        let plan = one(0, handing("f", [Given::Int(num(1)), held(of, 0, 0)]));
        plan.check().map_err(|error| error.what)
    };
    for each in Each::ALL {
        let alone = matches!(each, Each::Str | Each::Bytes | Each::Stream | Each::Tree);
        let refused = Err("argument 1 of the function `f` is nothing that a run holds".into());
        assert_eq!(
            checked((0, each)),
            if alone { Ok(()) } else { refused.clone() }
        );
        assert_eq!(checked((1, each)), Ok(()));
        assert_eq!(checked((MAX_LISTS, each)), Ok(()));
        assert_eq!(checked((MAX_LISTS + 1, each)), refused);
    }
    // Its two numbers are looked at as any others.
    let of = |given: Given| one(1, handing("f", [given])).check().is_ok();
    assert!(of(held(BYTES, slot(0), slot(0))));
    assert!(!of(held(BYTES, slot(1), 0)));
    assert!(!of(held(BYTES, 0, slot(1))));
    let most = vec![held(BYTES, 0, 0); MAX_ARGS];
    assert_eq!(one(0, handing("f", most)).check(), Ok(()));
}

#[test]
fn a_unit_has_the_key_of_all_that_it_hands() {
    let key = |given: Given| one(2, handing("f", [given])).rules[0].unit().key;
    let mut keys = vec![key(Given::Int(num(3)))];
    for each in Each::ALL {
        for lists in 0..3 {
            keys.push(key(held((lists, each), 3, 4)));
        }
    }
    keys.push(key(held(BYTES, 4, 3)));
    keys.push(key(held(BYTES, 3, 5)));
    keys.push(key(held(BYTES, slot(0), 4)));
    assert_eq!(key(held(BYTES, 3, 4)), keys[1 + 3 * 4]);
    let count = keys.len();
    keys.sort();
    keys.dedup();
    assert_eq!(keys.len(), count);
    // The piece that writes a number is not that of a byte.
    let made = |piece| one(2, make([piece], [], 0, 1)).rules[0].unit().key;
    let pieces = [word(3), Piece::Byte(num(3)), decimal(3), word(4)].map(made);
    let differ = |at: usize| pieces[at + 1..].iter().all(|other| *other != pieces[at]);
    assert!((0..pieces.len()).all(differ));
}

#[test]
fn a_word_is_the_eight_bytes_of_a_number() {
    for value in [0, 1, -1, 0x0102_0304_0506_0708, i64::MIN, i64::MAX] {
        let plan = one(2, make([fixed(b"<"), word(value), fixed(b">")], [], 0, 1));
        let parsed = within(&plan, b"", 100).0.unwrap().unwrap();
        let written = [b"<", &value.to_le_bytes()[..], b">"].concat();
        assert_eq!(parsed.streams[0].bytes, written);
    }
}
