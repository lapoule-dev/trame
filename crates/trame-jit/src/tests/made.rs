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

/// Reads bytes that stand elsewhere in the run at the position, and fails
/// where they are others.
fn same_as(pos: usize, len: usize) -> Op {
    let decoder = Decoder::XorAt {
        pos: slot(pos),
        len: slot(len),
    };
    let zeros = seq([bytes(ByteSet::of(&[0])), end()]);
    sub(slot(len), decode(decoder, zeros))
}

/// Both engines give the same answer, the same fields, the same streams
/// and the same steps, with the steps of a run, with as many as it takes
/// and with one fewer. Gives the answer.
fn same(plan: &Plan, input: &[u8]) -> Result<Option<Parsed>, Error> {
    let program = Program::compile(plan).unwrap();
    let what = || format!("{plan:?}\non {input:?}");
    agree_at_the_bound(plan, &program, input, &what);
    agree_within(plan, &program, input, most_steps(input.len()), &what).0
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

#[test]
fn compiled_code_goes_on_in_the_stream_it_was_reading() {
    let inside = seq([
        make([held(1, 2), held(Num::Pos, 1)], [], 0, 1),
        field(0, lit(b"w")),
        make([held(slot(0), slot(1)), held(Num::Pos, 2)], [], 0, 1),
        field(1, skip(Num::Left)),
    ]);
    let plan = one(
        2,
        seq([
            skip(1),
            sub(4, decode(Decoder::Xor(num(0x20)), inside)),
            make([held(slot(0), slot(1))], [], 0, 1),
            field(2, lit(b".")),
        ]),
    );
    let input = b"<WARP.";
    let parsed = same(&plan, input).unwrap().unwrap();
    let bytes: Vec<_> = (parsed.streams.iter())
        .map(|stream| (&stream.bytes[..], stream.is_made()))
        .collect();
    let expected: [(&[u8], bool); 4] = [
        (b"warp", false),
        (b"WAw", true),
        (b"WAwar", true),
        (b"WAwar", true),
    ];
    assert_eq!(bytes, expected);
    let fields: Vec<_> = (parsed.spans.iter())
        .map(|span| parsed.bytes(input, span).unwrap())
        .collect();
    assert_eq!(fields, [&b"w"[..], b"arp", b"."]);
    // A rule makes bytes for the one that calls it, and is called again.
    let called = Rule {
        name: String::new(),
        params: 2,
        slots: 4,
        body: make([held(slot(0), slot(1)), Piece::Byte(peek(0))], [], 2, 3),
        gives: vec![slot(2), slot(3)],
    };
    let round = seq([
        call_into(1, [slot(0), slot(1)], [Some(0), Some(1)]),
        skip(1),
    ]);
    let mut plan = one(2, seq([many(round), field(0, end())]));
    plan.rules.push(called);
    let made: Vec<_> = streams(&plan, b"abc")
        .into_iter()
        .map(|made| made.1)
        .collect();
    assert_eq!(made, [&b"a"[..], b"ab", b"abc"]);
}

#[test]
fn compiled_code_reads_the_bytes_that_it_made() {
    // The digits of a number that the input writes as one byte, then the
    // input again, from there. The plan decodes nothing: what it makes is
    // the only stream besides its input.
    let there = |body: Op| at(slot(0), slot(0) + slot(1), body);
    let digits = seq([
        field(0, bytes(ByteSet::span(b'0', b'9'))),
        end(),
        at(1, 3, field(1, lit(b"ab"))),
    ]);
    let body = seq([
        make([decimal(peek(0))], [], 0, 1),
        there(digits.clone()),
        skip(1),
        check(slot(1).is(3)),
        field(2, lit(b"ab")),
    ]);
    let plan = Plan {
        rules: vec![Rule {
            name: "made".into(),
            params: 0,
            slots: 2,
            body,
            gives: Vec::new(),
        }],
        fields: vec!["digits".into(), "far".into(), "near".into()],
    };
    let parsed = same(&plan, b"\xc8ab").unwrap().expect("no match");
    let found: Vec<(u64, u64)> = parsed.spans.iter().map(|s| (s.start, s.end)).collect();
    assert_eq!(found, [(4, 7), (1, 3), (1, 3)]);
    assert_eq!(parsed.streams[0].bytes, b"200");
    // Two digits are not three, and `ax` is not `ab`.
    assert_eq!(same(&plan, b"\x63ab"), Ok(None));
    assert_eq!(same(&plan, b"\xc8ax"), Ok(None));
}

#[test]
fn bytes_that_cannot_be_made_do_not_match_in_compiled_code() {
    let utf8 = |to| recoded(Encoding::Utf8, to);
    let wrong: Vec<(Vec<Piece>, Vec<Change>)> = vec![
        (vec![held(0, 4)], vec![]),
        (vec![held(-1, 1)], vec![]),
        (vec![held(2, -1)], vec![]),
        (vec![held(1, i64::MAX)], vec![]),
        (vec![text(b"ab"), held(i64::MAX, i64::MAX)], vec![]),
        (vec![Piece::Byte(num(256))], vec![]),
        (vec![Piece::Byte(num(-1))], vec![]),
        (vec![text(b"\xff")], vec![utf8(Encoding::Latin1)]),
        (
            vec![text("\u{44f}".as_bytes())],
            vec![utf8(Encoding::Latin1)],
        ),
        (vec![text(b"abc")], vec![between(2, 1)]),
        (vec![text(b"abc")], vec![between(0, 4)]),
        (vec![text(b"abc")], vec![between(-1, 1)]),
        (vec![text(b"\x80")], vec![Change::Reversed]),
    ];
    for (pieces, changes) in wrong {
        let make = make(pieces, changes, 0, 1);
        assert_eq!(same(&one(2, make.clone()), b"abc"), Ok(None), "{make:?}");
        // The slots hold what they did, whatever was there before.
        let body = seq([
            set(0, 7),
            set(1, 8),
            choice([make.clone(), field(0, skip(1))]),
            check(slot(0).is(7) & slot(1).is(8)),
        ]);
        let parsed = same(&one(2, body), b"abc").unwrap();
        assert_eq!(parsed.expect("a match").streams, [], "{make:?}");
    }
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
    // As many steps as each takes, and what the streams hold at most while
    // it runs: with one fewer of either, the run ends.
    let cases = [
        (make(forty(), [], 0, 1), 1 + 1 + 2, 40),
        (make([text(&[b'a'; 40])], [], 0, 1), 1 + 1 + 2, 40),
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
    for left in [0, 1, 7, 16] {
        for count in 0..=17 {
            let last = field(0, make([text(&vec![b'b'; count])], [], 0, 1));
            let plan = filled(2, left, last);
            let program = Program::compile(&plan).unwrap();
            let what = || format!("{left} left, {count} made");
            let answer = agree_within(&plan, &program, b"", u64::MAX, &what).0;
            let expected = match count <= left {
                true => Ok(true),
                false => Err(Error::TooMuchDecoded {
                    most: most_decoded(0),
                }),
            };
            assert_eq!(
                answer.map(|parsed| parsed.is_some()),
                expected,
                "{}",
                what()
            );
        }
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

/// Real text, of one to three bytes a character and with an odd byte here
/// and there.
const REAL: [&[u8]; 4] = [
    include_bytes!("../../../trame-core/tests/data/sample.yaml"),
    include_bytes!("../../../trame-core/tests/data/text/poem.txt"),
    include_bytes!("../../../trame-core/tests/data/text/dos.txt"),
    include_bytes!("../../../trame-core/tests/data/tiny.png"),
];

/// Draws bytes to make over an input of so many bytes, once the slots 0 and
/// 1 say what was made before.
fn drawn_make(rng: &mut Rng, len: usize) -> Op {
    // Most often a place there is, sometimes any number.
    let place = |rng: &mut Rng, most: usize| match rng.below(16) {
        0 => rng.pick(&[-1, i64::MIN, i64::MAX, 1 << 40]),
        _ => rng.below(most + 1) as i64,
    };
    let pieces: Vec<Piece> = (0..rng.below(5))
        .map(|_| match rng.below(8) {
            0 => {
                let len = rng.below(20);
                text(&(0..len).map(|_| rng.pick(ALPHABET)).collect::<Vec<_>>())
            }
            1 => text("\u{65e5}\u{44f}tr\u{e2}me".as_bytes()),
            2 | 3 => {
                let from = place(rng, len);
                let rest = (len as i64).saturating_sub(from).clamp(0, 40);
                held(from, place(rng, rest as usize))
            }
            4 => held(slot(0), slot(1)),
            5 => Piece::Byte(place(rng, 0x7f).into()),
            6 => decimal(num(place(rng, 1000)) * place(rng, 1000)),
            _ => unsigned(num(place(rng, 1000)) - 500),
        })
        .collect();
    let encodings: Vec<Encoding> = Encoding::all().collect();
    let changes: Vec<Change> = (0..rng.below(4).saturating_sub(1))
        .map(|_| match rng.below(5) {
            0 => Change::Reversed,
            1 | 2 => {
                let from = place(rng, 3);
                between(from, num(from) + place(rng, 4))
            }
            3 => recoded(Encoding::Utf8, rng.pick(&encodings)),
            _ => recoded(rng.pick(&encodings), Encoding::Utf8),
        })
        .collect();
    make(pieces, changes, 0, 1)
}

#[test]
fn what_is_made_of_pieces_drawn_at_random_is_the_same_in_both_engines() {
    let cases = cases_to_draw(1_500);
    let mut rng = Rng(0x006d_6164_6521);
    let units = Units::new();
    let (mut matched, mut failed, mut over) = (0, 0, 0);
    for case in 0..cases {
        if case % 500 == 0 {
            units.clear();
        }
        let input = match rng.one_in(2) {
            true => drawn_input(&mut rng),
            false => {
                let real = rng.pick(&REAL);
                let start = rng.below(real.len());
                real[start..real.len().min(start + 1 + rng.below(80))].to_vec()
            }
        };
        // One made, then others made of it too; one that fails is left, or
        // ends the run.
        let several: Vec<Op> = (0..1 + rng.below(4))
            .map(|index| {
                let made = field(index as u32 % 3, drawn_make(&mut rng, input.len()));
                match rng.one_in(8) {
                    true => made,
                    false => choice([made, field(0, skip(0))]),
                }
            })
            .collect();
        // Sometimes over what is decoded, and at the bound of bytes.
        let body = match rng.below(4) {
            0 => decode(
                Decoder::Xor(num(rng.below(2) as i64)),
                seq([seq(several), skip(Num::Left)]),
            ),
            _ => seq(several),
        };
        let plan = one(2, body.clone());
        assert_eq!(plan.check(), Ok(()), "case {case}: {plan:?}");
        let program = units.compile(&plan).unwrap();
        let what = || format!("case {case}, input {input:?}\n{plan:?}");
        let steps = agree_at_the_bound(&plan, &program, &input, &what);
        let most = rng.below(steps as usize) as u64;
        let _ = agree_within(&plan, &program, &input, most, &what);
        match run(&plan, &input).unwrap() {
            Some(parsed) if !parsed.streams.is_empty() => matched += 1,
            Some(_) => {}
            None => failed += 1,
        }
        if case % 16 == 0 {
            // The bytes that the input allows are doubled away first.
            let plan = filled(2, rng.below(17), body);
            let program = units.compile(&plan).unwrap();
            let what = || format!("case {case}, at the bound\n{plan:?}");
            let answer = agree_within(&plan, &program, b"", u64::MAX, &what).0;
            over += usize::from(matches!(answer, Err(Error::TooMuchDecoded { .. })));
        }
    }
    assert!(
        matched * 2 > cases && failed * 50 > cases && over * 100 > cases,
        "{matched} {failed} {over} of {cases}"
    );
}

/// Plans of every kind of operation, with bytes made in the middle of them.
#[test]
fn plans_drawn_at_random_make_bytes_wherever_they_stand() {
    let cases = cases_to_draw(1_000);
    let mut rng = Rng(0x0065_7665_7279);
    let units = Units::new();
    let mut made = 0;
    for case in 0..cases {
        if case % 500 == 0 {
            units.clear();
        }
        let mut plan = drawn_plan(&mut rng);
        for rule in &mut plan.rules {
            rule.slots = rule.slots.max(2);
            let before = drawn_make(&mut rng, 6);
            let after = drawn_make(&mut rng, 6);
            let body = std::mem::replace(&mut rule.body, end());
            let last = choice([after, seq([])]);
            rule.body = seq([choice([before, seq([])]), body, last]);
        }
        assert_eq!(plan.check(), Ok(()), "case {case}: {plan:?}");
        let program = units.compile(&plan).unwrap();
        for _ in 0..4 {
            let input = drawn_input(&mut rng);
            agree_at_the_bound(&plan, &program, &input, &|| {
                format!("case {case}, input {input:?}\n{plan:?}")
            });
            if let Ok(Some(parsed)) = run(&plan, &input) {
                made += usize::from(parsed.streams.iter().any(Stream::is_made));
            }
        }
    }
    assert!(made * 5 > cases, "{made} of {cases}");
}

/// The lines of a PDF file, which says at its end, in decimal, at which
/// byte the table of its objects starts.
#[test]
fn a_file_that_says_in_text_where_its_table_starts_is_held_to_it_by_both() {
    let line = || seq([bytes(ByteSet::of(b"\n").inverted()), lit(b"\n")]);
    let until = |word: &[u8]| many(seq([not(lit(word)), line()]));
    let body = seq([
        lit(b"%PDF-"),
        until(b"xref\n"),
        set(2, Num::Pos),
        field(0, seq([lit(b"xref\n"), until(b"startxref\n")])),
        lit(b"startxref\n"),
        make([decimal(slot(2))], [], 0, 1),
        field(1, same_as(0, 1)),
        lit(b"\n%%EOF\n"),
        end(),
    ]);
    let plan = one(3, body);
    let head = "%PDF-1.4\n1 0 obj\n<< /Type /Catalog >>\nendobj\n";
    let table = "xref\n0 2\n0000000000 65535 f \n0000000009 00000 n \n\
                 trailer\n<< /Size 2 /Root 1 0 R >>\nstartxref\n";
    let file = |place: usize| format!("{head}{table}{place}\n%%EOF\n").into_bytes();
    let right = file(head.len());
    let parsed = same(&plan, &right).unwrap().expect("a PDF file");
    assert_eq!(parsed.bytes(&right, &parsed.spans[1]), Some(&b"45"[..]));
    for wrong in [head.len() + 1, 4, 450, 0] {
        assert_eq!(same(&plan, &file(wrong)), Ok(None), "{wrong}");
    }
}

/// How long it takes to make a few bytes, in each engine: a measure, not a
/// test. `cargo test --release -p trame-jit --lib made::one -- --ignored
/// --nocapture`.
#[test]
#[ignore = "a measure"]
fn one_make_of_a_few_bytes_takes_so_long() {
    const ROUNDS: i64 = 1 << 16;
    let input = b"warp and weft";
    let name = [held(0, 4), text(b"-"), decimal(slot(2))];
    let reversed = [Change::Reversed];
    let latin = [recoded(Encoding::Utf8, Encoding::Utf16Le)];
    let ops = [
        ("nothing, a slot set instead", set(0, 1)),
        ("four bytes of the input", make([held(0, 4)], [], 0, 1)),
        ("a number in decimal", make([decimal(slot(2))], [], 0, 1)),
        ("the two and a dash", make(name.clone(), [], 0, 1)),
        ("the same, reversed", make(name.clone(), reversed, 0, 1)),
        ("the same, in UTF-16", make(name, latin, 0, 1)),
        (
            "four bytes xored, for a measure",
            ahead(sub(4, decode(Decoder::Xor(num(1)), skip(Num::Left)))),
        ),
    ];
    for (what, op) in ops {
        let plan = one(3, seq([set(2, 1234), times(ROUNDS, op)]));
        let program = Program::compile(&plan).unwrap();
        let time = |ran: &dyn Fn()| {
            let once = || {
                let start = std::time::Instant::now();
                ran();
                start.elapsed().as_nanos() as f64 / ROUNDS as f64
            };
            (0..9).map(|_| once()).fold(f64::INFINITY, f64::min)
        };
        let compiled = time(&|| assert!(program.run(input).unwrap().is_some()));
        let reference = time(&|| assert!(run(&plan, input).unwrap().is_some()));
        println!("{what}: compiled {compiled:.0} ns, reference {reference:.0} ns");
    }
}
