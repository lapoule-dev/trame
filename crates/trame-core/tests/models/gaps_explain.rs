//! Why a file does not match, where no test looked: what fails several
//! times at one place that is read by position, the field read before
//! something that was given up, and the way to a field of a file that
//! matches, which a walk that ends finds.

use std::sync::mpsc::{self, RecvTimeoutError};
use std::thread;
use std::time::Duration;

use trame_core::plan::build::*;
use trame_core::plan::{
    self, ByteSet, Op, Plan, Reason, Rule, Span, Step, Stopped, TRIES, Try, run, run_explained,
};

const PNG: &[u8] = include_bytes!("../data/tiny.png");
const WAV: &[u8] = include_bytes!("../data/tiny.wav");
const ZIP: &[u8] = include_bytes!("../data/tiny.zip");
const JSON: &[u8] = include_bytes!("../data/sample.json");
/// Four lines, each ended by a carriage return and a line feed.
const LINES: &[u8] = include_bytes!("../data/text/dos.txt");

/// A plan of one rule.
fn one(body: Op) -> Plan {
    let rule = Rule {
        name: "file".into(),
        params: 0,
        slots: 0,
        body,
        gives: Vec::new(),
    };
    Plan {
        rules: vec![rule],
        fields: Vec::new(),
    }
}

/// Where a run that does not match stopped.
fn stopped(plan: &Plan, input: &[u8]) -> Stopped {
    let (answer, stopped) = run_explained(plan, input);
    assert_eq!(answer, Ok(None));
    stopped.expect("no place told")
}

fn step(field: u32, nth: usize) -> Step {
    Step { field, nth }
}

/// The field of a plan that has this name.
fn field_of(plan: &Plan, name: &str) -> u32 {
    let at = plan.fields.iter().position(|field| field == name);
    at.expect("a field") as u32
}

/// These bytes were not found, outside every field.
fn not_bytes(bytes: &[u8]) -> Try {
    Try {
        fields: Vec::new(),
        after: None,
        why: Reason::NotBytes(bytes.to_vec()),
    }
}

/// How other formats start.
const SIGNATURES: [&[u8]; 10] = [
    b"RIFF",
    b"PK\x03\x04",
    b"\xff\xd8\xff",
    b"GIF8",
    b"%PDF",
    b"\x7fELF",
    b"BM",
    b"OggS",
    b"fLaC",
    b"ID3",
];

/// A file that starts as one of these: each is looked for by position, at
/// the start of the file.
fn starting_as(signatures: &[&[u8]]) -> Plan {
    let ways: Vec<Op> = signatures
        .iter()
        .map(|signature| at(0, 8, lit(signature)))
        .collect();
    one(choice(ways))
}

/// A real PNG starts as none of them. All fail at one place, each read by
/// position: they are told in the order met, [`TRIES`] of them at most.
#[test]
fn no_more_failures_are_told_for_a_place_read_by_position_than_for_any_other() {
    for count in 1..=SIGNATURES.len() {
        let told = stopped(&starting_as(&SIGNATURES[..count]), PNG);
        let expected: Vec<Try> = SIGNATURES[..count.min(TRIES)]
            .iter()
            .map(|signature| not_bytes(signature))
            .collect();
        assert_eq!(told.at, 0, "{count}");
        assert_eq!(told.tries, expected, "{count}");
    }
}

/// Two layouts that start alike fail alike on a file that is neither: that
/// is told once, though each was read by position.
#[test]
fn what_fails_twice_alike_at_a_place_read_by_position_is_told_once() {
    let riff = |form: &[u8]| at(0, 12, seq([lit(b"RIFF"), skip(4), lit(form)]));
    let forms = one(choice([riff(b"AVI "), riff(b"WEBP"), riff(b"ACON")]));
    let told = stopped(&forms, PNG);
    assert_eq!((told.at, told.tries), (0, vec![not_bytes(b"RIFF")]));
    // A real WAV is one more form: each of these fails for its own.
    let told = stopped(&forms, WAV);
    let expected = [b"AVI ", b"WEBP", b"ACON"].map(|form| not_bytes(form));
    assert_eq!((told.at, told.tries), (8, expected.to_vec()));
    // The same signature looked for again and again, among others.
    let again = [0, 1, 0, 1, 1, 0].map(|which| SIGNATURES[which]);
    let told = stopped(&starting_as(&again), PNG);
    let expected = [not_bytes(SIGNATURES[0]), not_bytes(SIGNATURES[1])];
    assert_eq!(told.tries, expected);
}

/// What is tried and given up after a field leaves that field as the one
/// last read: a real PNG with a line end after its last chunk, as a
/// transfer in text mode leaves one.
#[test]
fn the_field_read_before_what_was_given_up_is_still_the_one_read_before() {
    let png = plan::known::png();
    let (chunk, length) = (field_of(&png, "chunk"), field_of(&png, "length"));
    let expected = Stopped {
        at: PNG.len(),
        stream: None,
        tries: vec![
            // A fourth chunk is tried: the fifth field of the file, after
            // its signature and three chunks.
            Try {
                fields: vec![step(chunk, 4), step(length, 0)],
                after: None,
                why: Reason::Short { wanted: 4, left: 2 },
            },
            // It is given up, and the file does not end after the third.
            Try {
                fields: Vec::new(),
                after: Some(step(chunk, 3)),
                why: Reason::Left(2),
            },
        ],
    };
    assert_eq!(stopped(&png, &[PNG, b"\r\n"].concat()), expected);
}

/// The fields that follow what was given up are counted from those read
/// before it: real lines of text, then a picture, whose first byte is no
/// text.
#[test]
fn the_fields_after_what_was_given_up_are_counted_from_those_before_it() {
    let lines = plan::known::ascii_lines();
    let line = field_of(&lines, "line");
    let text = ByteSet::span(0x20, 0x7e).and_bytes(b"\t");
    let after = |nth, why| Try {
        fields: Vec::new(),
        after: Some(step(line, nth)),
        why,
    };
    let expected = Stopped {
        at: LINES.len(),
        stream: None,
        tries: vec![
            // A fifth line, empty, has no end.
            after(4, Reason::NotBytes(b"\r\n".to_vec())),
            after(4, Reason::NotBytes(b"\n".to_vec())),
            // It is given up. A last line without an end would be the
            // fifth too, and has no byte.
            Try {
                fields: vec![step(line, 4)],
                after: None,
                why: Reason::NotInSet(text),
            },
            // That is given up, and the file does not end after the fourth.
            after(3, Reason::Left(PNG.len() as u64)),
        ],
    };
    assert_eq!(stopped(&lines, &[LINES, PNG].concat()), expected);
}

/// How long the ways to the fields of a small file may take to find: far
/// more than they do.
const IN_TIME: Duration = Duration::from_secs(300);

/// What this gives, when it ends in time. When it does not it is left
/// running, and ends with the tests.
fn in_time<T: Send + 'static>(work: impl FnOnce() -> T + Send + 'static) -> T {
    let (done, wait) = mpsc::channel();
    thread::spawn(move || done.send(work()));
    match wait.recv_timeout(IN_TIME) {
        Ok(given) => given,
        Err(RecvTimeoutError::Timeout) => panic!("not ended after {IN_TIME:?}"),
        Err(RecvTimeoutError::Disconnected) => panic!("it failed"),
    }
}

/// The way to a field, from what each field says is inside it and not from
/// a walk: the fields that hold it, outermost first, and itself, each with
/// how many fields come before it in the one that holds it.
fn way(spans: &[Span], index: usize) -> Vec<Step> {
    let holds = |at: usize, other: usize| at < other && other <= at + spans[at].inside as usize;
    // The field that holds another is the nearest before it that does.
    let holder = |of: usize| (0..of).rev().find(|&at| holds(at, of));
    let mut way = Vec::new();
    let mut at = Some(index);
    while let Some(field) = at {
        let before = (0..field).filter(|&other| holder(other) == holder(field));
        way.push(step(spans[field].field, before.count()));
        at = holder(field);
    }
    way.reverse();
    way
}

/// The walk that finds the way to a field ends, whichever field it is: on
/// real files, of fields one after the other and one in the other, some
/// read by position.
#[test]
fn the_way_to_every_field_of_a_real_file_is_found_by_a_walk_that_ends() {
    let files = [
        (plan::known::png(), PNG),
        (plan::known::zip(), ZIP),
        (plan::known::json(), JSON),
        (plan::known::ascii_lines(), LINES),
    ];
    for (plan, input) in files {
        let parsed = run(&plan, input).unwrap().expect("a match");
        let spans = parsed.spans.clone();
        assert!(spans.len() > 3, "{}", plan.rules[0].name);
        // One more than there are fields: no field, and no way.
        let ways = in_time(move || {
            let all = 0..=parsed.spans.len();
            all.map(|index| parsed.path(index)).collect::<Vec<_>>()
        });
        for (index, found) in ways.iter().enumerate() {
            let expected = match index < spans.len() {
                true => way(&spans, index),
                false => Vec::new(),
            };
            assert_eq!(found, &expected, "{}, {index}", plan.rules[0].name);
        }
    }
    // The data of the second chunk of the PNG, and its last field.
    let png = plan::known::png();
    let parsed = run(&png, PNG).unwrap().expect("a match");
    let field = |name| field_of(&png, name);
    let ways = in_time(move || [9, 15, 16].map(|index| parsed.path(index)));
    assert_eq!(ways[0], [step(field("chunk"), 2), step(field("data"), 2)]);
    assert_eq!(ways[1], [step(field("chunk"), 3), step(field("crc"), 3)]);
    assert_eq!(ways[2], []);
}
