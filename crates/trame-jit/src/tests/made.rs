//! Bytes that a run makes: `Op::Make` in machine code, against the
//! reference engine.

use super::*;
use crate::emit::Context;
use trame_core::encoding::Encoding;
use trame_core::plan::{Change, MAX_CHANGES, MAX_PIECES, Make, Piece, Stream};

fn text(bytes: &[u8]) -> Piece {
    Piece::Const(bytes.to_vec())
}

fn unsigned(value: impl Into<Num>) -> Piece {
    Piece::Decimal {
        value: value.into(),
        signed: false,
    }
}

fn recoded(from: Encoding, to: Encoding) -> Change {
    Change::Encoding { from, to }
}

fn between(from: impl Into<Num>, to: impl Into<Num>) -> Change {
    Change::Between {
        from: from.into(),
        to: to.into(),
    }
}

/// A list, in the slot 0, whose elements are the bytes of the input from the
/// first of two numbers to the second.
fn listed(parts: &[(i64, i64)]) -> Op {
    let add = |&(from, to): &(i64, i64)| record(0, (num(from), num(to - from)), 1);
    let ops = [set(0, 1)].into_iter().chain(parts.iter().map(add));
    seq(ops.collect::<Vec<Op>>())
}

/// The streams of a run that matches, as `(start, bytes, made)`.
fn streams(plan: &Plan, input: &[u8]) -> Vec<(u64, Vec<u8>, bool)> {
    let parsed = same(plan, input).unwrap().expect("no match");
    let stream = |stream: Stream| (stream.start, stream.bytes.clone(), stream.is_made());
    parsed.streams.into_iter().map(stream).collect()
}

/// One of each piece, then one of each change.
fn everything(pos: usize, len: usize) -> Op {
    let pieces = [
        text("tr\u{e2}me ".as_bytes()),
        held(Num::Pos, 4),
        Piece::Byte(peek(0) + 1),
        decimal(num(0) - Num::Left),
        unsigned(-1),
        text(b""),
    ];
    let changes = [
        Change::Reversed,
        between(num(14), slot(pos) + 30),
        recoded(Encoding::Utf8, Encoding::Utf16Be),
    ];
    make(pieces, changes, pos, len)
}

#[test]
fn compiled_code_makes_every_piece_and_every_change() {
    let body = seq([
        everything(0, 1),
        check(slot(0).is(5)),
        check(slot(1).is(32)),
        check(Num::Pos.is(0)),
        lit(b"warp"),
    ]);
    // What the pieces are, backwards, and what stands from its fifteenth
    // character to its thirtieth.
    let whole = "tr\u{e2}me warpx-418446744073709551615";
    let part: String = whole.chars().rev().skip(14).take(16).collect();
    assert_eq!(part, "7644814-xpraw em");
    let part: Vec<u8> = part.encode_utf16().flat_map(u16::to_be_bytes).collect();
    let found = streams(&one(2, body), b"warp");
    assert_eq!(found, [(5, part, true)]);
    // Nothing to do is a stream all the same, and both numbers may go to
    // one slot, where the length stays.
    let nothing = one(
        1,
        seq([set(0, 9), make([], [], 0, 0), check(slot(0).is(0))]),
    );
    assert_eq!(streams(&nothing, b"a"), [(2, vec![], true)]);
    let one_slot = one(
        1,
        seq([make([text(b"abc")], [], 0, 0), check(slot(0).is(3))]),
    );
    assert_eq!(streams(&one_slot, b""), [(1, b"abc".to_vec(), true)]);
}

#[test]
fn as_many_pieces_and_changes_as_a_plan_may_hold_reach_the_host() {
    // Each piece and each change has two numbers, all of them others.
    let pieces: Vec<Piece> = (0..MAX_PIECES as i64)
        .map(|place| held(place, slot(2) + place % 3))
        .collect();
    let input: Vec<u8> = (0..70).map(|byte| byte + b'0').collect();
    let mut joined = Vec::new();
    for place in 0..MAX_PIECES {
        joined.extend_from_slice(&input[place..place + 1 + place % 3]);
    }
    let changes: Vec<Change> = (1..=MAX_CHANGES as i64)
        .map(|place| between(place % 2, slot(1) + 126 - place * 3))
        .collect();
    let mut left = joined;
    for place in 1..=MAX_CHANGES {
        left = left[place % 2..126 - place * 3].to_vec();
    }
    let body = seq([set(2, 1), make(pieces, changes, 0, 1)]);
    assert_eq!(streams(&one(3, body), &input), [(71, left, true)]);
}

/// What a compiled run answers when its streams may hold so many bytes,
/// with as many steps as it wants.
fn holding(plan: &Plan, input: &[u8], decoded: u64) -> Result<Option<usize>, Error> {
    let program = Program::compile(plan).unwrap();
    let bounds = Bounds {
        fields: usize::MAX,
        steps: u64::MAX,
        decoded,
    };
    let (mut spans, mut streams) = (Vec::new(), Vec::new());
    (program.run_within(input, &mut spans, &mut streams, bounds)).0
}

/// Fills the streams of a run over no input but for the last `left` bytes,
/// 16 at most, in the slots 0 and 1; then does something else.
fn filled(slots: usize, left: usize, then: Op) -> Plan {
    let twice = make([held(slot(0), slot(1)), held(slot(0), slot(1))], [], 0, 1);
    let first = make([text(&[b'a'; 16])], [], 0, 1);
    let last = make([held(slot(0), 16 - left as i64)], [], 0, 1);
    one(slots, seq([first, times(17, twice), last, then]))
}

#[test]
fn both_engines_give_up_where_what_is_made_is_too_much() {
    let wide = || recoded(Encoding::Utf8, Encoding::Utf16Le);
    let forty = || vec![held(0, 40)];
    let or_not = |op| choice([op, skip(0)]);
    let joined = || make([each_of(0, 3)], [], 0, 1);
    // As many steps as each takes, and what the streams hold at most while
    // it runs: with one fewer of either, the run ends.
    let cases = [
        (make(forty(), [], 0, 1), 1 + 1 + 2, 40),
        (make([text(&[b'a'; 40])], [], 0, 1), 1 + 1 + 2, 40),
        // Each element of a list takes a step more, one of no byte too, and
        // the records of the list were made before.
        (
            seq([listed(&[(0, 24), (9, 9), (3, 19)]), joined()]),
            1 + 3 * (1 + 1) + 1 + 3 + 2,
            3 * 24 + 40,
        ),
        // What was joined before a list is paid for once the list is read.
        (
            seq([
                listed(&[(0, 0)]),
                make([held(0, 40), each_of(0, 1)], [], 0, 1),
            ]),
            1 + (1 + 1) + 1 + 1 + 2,
            24 + 40,
        ),
        (make(forty(), [wide()], 0, 1), 1 + 1 + 2 + 5, 80),
        (make(forty(), [between(0, 1)], 0, 1), 1 + 1 + 2, 40),
        (
            make(forty(), [wide(), between(0, 1)], 0, 1),
            1 + 1 + 2 + 5,
            80,
        ),
        (or_not(make(forty(), [between(0, 41)], 0, 1)), 1 + 1 + 2, 40),
        (
            or_not(make([held(0, 40), held(0, 41)], [], 0, 1)),
            1 + 1 + 2,
            40,
        ),
    ];
    let input = [b'a'; 40];
    for (body, steps, held) in cases {
        let plan = one(2, body);
        let program = Program::compile(&plan).unwrap();
        let what = || format!("{plan:?}");
        for most in 0..=steps {
            let (answer, took) = agree_within(&plan, &program, &input, most, &what);
            let answer = answer.map(|parsed| parsed.map(|parsed| parsed.end));
            let expected = match most == steps {
                true => Ok(Some(0)),
                false => Err(Error::TooManySteps { most }),
            };
            assert_eq!((answer, took), (expected, most), "{plan:?}");
        }
        assert_eq!(holding(&plan, &input, held), Ok(Some(0)), "{plan:?}");
        for most in [0, held - 1] {
            let over = Err(Error::TooMuchDecoded { most });
            assert_eq!(holding(&plan, &input, most), over, "{plan:?}");
        }
    }
    // At the bound of bytes that a run has, in both engines.
    for (left, count) in [(0, 0), (0, 1), (7, 7), (7, 8), (16, 16), (16, 17)] {
        let last = field(0, make([text(&vec![b'b'; count])], [], 0, 1));
        let plan = filled(2, left, last);
        let program = Program::compile(&plan).unwrap();
        let what = || format!("{left} left, {count} made");
        let answer = agree_within(&plan, &program, b"", u64::MAX, &what).0;
        let most = most_decoded(0);
        let expected = match count <= left {
            true => Ok(true),
            false => Err(Error::TooMuchDecoded { most }),
        };
        let answer = answer.map(|parsed| parsed.is_some());
        assert_eq!(answer, expected, "{}", what());
    }
}

#[test]
fn a_unit_that_makes_bytes_holds_no_address_and_is_kept_as_any_other() {
    let plan = one(2, seq([everything(0, 1), skip(Num::Left)]));
    let texts = ir(&plan).unwrap();
    let text = &texts[0].1;
    // The address of the function is found in the context.
    let make = std::mem::offset_of!(Context, make);
    assert_eq!(text.matches(&format!("v0+{make}")).count(), 1, "{text}");
    assert_eq!(text.matches("call_indirect").count(), 1, "{text}");
    assert_eq!(ir(&plan).unwrap(), texts);
    // From its text, and from a store, it runs as when it was compiled.
    let input = b"warp and weft";
    let expected = run(&plan, input);
    assert!(expected.as_ref().unwrap().is_some());
    let learned = Program::from_ir(&plan, &texts).unwrap();
    assert_eq!(learned.run(input), expected);
    let dir = store::Dir::new();
    for taken in [0, 1] {
        let units = dir.units();
        assert_eq!(units.compile(&plan).unwrap().run(input), expected);
        assert_eq!(units.counts().taken, taken);
    }
}

/// What is not what the host is handed is told, and not taken for something
/// else.
#[test]
fn what_is_constant_in_bytes_to_make_is_read_as_it_was_written() {
    use trame_core::plan::{Part, Turn};
    let Op::Make { make, .. } = everything(0, 1) else {
        panic!("not a make");
    };
    let written = crate::make::written(&make);
    let numbers = |index: usize| 100 + index as i64;
    let (parts, turns) = crate::make::read(&written, numbers).unwrap();
    let expected = [
        Part::Const("tr\u{e2}me ".as_bytes()),
        Part::At { pos: 100, len: 101 },
        Part::Byte(102),
        Part::Decimal {
            value: 103,
            signed: true,
        },
        Part::Decimal {
            value: 104,
            signed: false,
        },
        Part::Const(b""),
    ];
    assert_eq!(parts, expected);
    let expected = [
        Turn::Reversed,
        Turn::Between { from: 105, to: 106 },
        Turn::Encoding {
            from: Encoding::Utf8,
            to: Encoding::Utf16Be,
        },
    ];
    assert_eq!(turns, expected);
    // Every encoding, by its name.
    for from in Encoding::all() {
        let make = Make {
            pieces: Vec::new(),
            changes: vec![recoded(from, Encoding::Utf8)],
        };
        let written = crate::make::written(&make);
        let turn = Turn::Encoding {
            from,
            to: Encoding::Utf8,
        };
        assert_eq!(crate::make::read(&written, numbers).unwrap().1, [turn]);
    }
    for cut in 0..written.len() {
        assert!(
            crate::make::read(&written[..cut], numbers).is_none(),
            "{cut}"
        );
    }
    let longer = [&written[..], &[0]].concat();
    assert!(crate::make::read(&longer, numbers).is_none());
}

#[test]
fn both_engines_put_the_elements_of_a_list_end_to_end() {
    let all = [(6, 9), (2, 2), (0, 1), (6, 8)];
    let joined = |count: i64, around: &str| {
        let pieces = [text(around.as_bytes()), each_of(0, count), text(b".")];
        let made = make(pieces, [], 0, 1);
        streams(&one(2, seq([listed(&all), made])), b"abcdefghi")
    };
    // The first is first, whatever is around, and no more than are asked
    // for are read: they are the last ones.
    let cases = [(4, "ghiagh."), (3, "agh."), (1, "gh."), (0, "."), (-1, ".")];
    for (count, expected) in cases {
        for around in ["", "<"] {
            let found = joined(count, around).pop().unwrap().1;
            assert_eq!(found, [around, expected].concat().as_bytes(), "{count}");
        }
    }
}

#[test]
fn a_list_that_does_not_stand_there_is_no_match() {
    let one_list = |last: i64, count: i64| {
        let made = make([each_of(0, count)], [], 0, 1);
        let records = [
            record(0, (num(0), num(3)), 1),
            record(0, (num(2), num(3)), 1),
        ];
        let [good, bad] = records;
        seq([
            set(0, 1),
            good,
            set(2, slot(0)),
            bad,
            set(0, slot(2) + last),
            made,
        ])
    };
    let cases = [
        // The first alone, then the second, whose bytes end past the input.
        (0, 1, true),
        (24 + 1, 1, false),
        // More than there are: before the first there is no record.
        (0, 2, false),
        (-8, 1, false),
        (i64::MIN, 1, false),
        (1 << 40, 1, false),
        // No record is looked at.
        (1 << 40, 0, true),
    ];
    for (last, count, there) in cases {
        let found = same(&one(3, one_list(last, count)), b"abcd").unwrap();
        assert_eq!(found.is_some(), there, "{last} {count}");
    }
}
