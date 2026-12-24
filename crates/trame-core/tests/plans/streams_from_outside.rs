//! `Op::At` reads in any stream of a run, whatever stream the run is in: the
//! reference engine, held to the rules at the head of `trame_core::plan`,
//! and what a unit is in a plan that decodes.

use trame_core::plan::build::*;
use trame_core::plan::{
    ByteSet, Codec, Decoder, Error, MAX_DEPTH, Num, Op, Parsed, Plan, Reason, Rule, known, run,
    run_bounded, run_explained,
};
use trame_core::prim::Prim;

const PNG: &[u8] = include_bytes!("../data/tiny.png");

const A: u32 = 0;
const B: u32 = 1;

fn rule(params: usize, slots: usize, body: Op) -> Rule {
    Rule {
        name: "rule".into(),
        params,
        slots,
        body,
        gives: Vec::new(),
    }
}

fn plan(rules: impl Into<Vec<Rule>>) -> Plan {
    Plan {
        rules: rules.into(),
        fields: vec!["a".into(), "b".into()],
    }
}

fn one(slots: usize, body: Op) -> Plan {
    plan([rule(0, slots, body)])
}

fn xor(key: i64) -> Decoder {
    Decoder::Xor(num(key))
}

fn found(plan: &Plan, input: &[u8]) -> Option<Parsed> {
    run(plan, input).unwrap()
}

fn matches(plan: &Plan, input: &[u8]) -> bool {
    found(plan, input).is_some()
}

/// The fields a plan finds, each with its first address and its bytes.
fn fields(plan: &Plan, input: &[u8]) -> Vec<(u32, u64, String)> {
    let parsed = found(plan, input).expect("no match");
    let spans = parsed.spans.iter().map(|span| {
        let bytes = parsed.bytes(input, span).expect("bytes of the run");
        let bytes = String::from_utf8_lossy(bytes).into_owned();
        (span.field, span.start, bytes)
    });
    spans.collect()
}

fn told(field: u32, start: u64, bytes: &str) -> (u32, u64, String) {
    (field, start, bytes.into())
}

/// Three streams besides the input: `cdef`, which holds `ef` from which
/// `dg` is decoded, then `CDEF` again. In each place `here` is run, the
/// streams decoded before it are there: from the first place to the last,
/// in the innermost stream, in the one around it, in the last one and in
/// the input.
fn placed(here: [Op; 4]) -> Plan {
    let [innermost, middle, last, input] = here;
    let inner = decode(xor(1), seq([innermost, skip(Num::Left)]));
    let outer = seq([lit(b"cd"), also(inner), middle, skip(Num::Left)]);
    one(
        1,
        seq([
            lit(b"ab"),
            also(decode(xor(0x20), outer)),
            also(decode(xor(0), seq([last, skip(Num::Left)]))),
            input,
        ]),
    )
}

const INPUT: &[u8] = b"abCDEF";

/// The streams of a run of [`placed`]: the address of the first byte, the
/// bytes, and how many of the four places come once the stream is there.
const STREAMS: [(i64, &str, usize); 4] = [
    (0, "abCDEF", 0),
    (7, "cdef", 0),
    (12, "dg", 0),
    (15, "CDEF", 2),
];

#[test]
fn two_addresses_of_one_stream_are_read_from_any_other() {
    for place in 0..4 {
        for pos in -2..22 {
            for end in -2..22 {
                let mut here = [seq([]), seq([]), seq([]), seq([])];
                here[place] = at(pos, end, field(A, skip(Num::Left)));
                let plan = placed(here);
                // Past the end nothing is left, as there. The one stream
                // that both are then of, its end included.
                let pos = pos.min(end);
                let read = STREAMS.iter().find(|(start, bytes, since)| {
                    let last = start + bytes.len() as i64;
                    place >= *since && *start <= pos && end <= last
                });
                let expected = read.map(|(start, bytes, _)| {
                    let within = (pos - start) as usize..(end - start) as usize;
                    vec![told(A, pos as u64, &bytes[within])]
                });
                let got = matches(&plan, INPUT).then(|| fields(&plan, INPUT));
                assert_eq!(got, expected, "{place}: {pos} {end}");
            }
        }
    }
}

#[test]
fn addresses_of_no_stream_are_told_where_the_run_is() {
    // Where the run stands in each place, and which stream it reads.
    let stands = [(12, 2), (9, 1), (15, 3), (2, 0)];
    let ends = STREAMS.map(|(start, bytes, _)| (start, start + bytes.len() as i64));
    for (place, (stands, own)) in stands.into_iter().enumerate() {
        // From one stream to the next, in no order, past the last address,
        // before the first, and the greatest there are.
        for (pos, end) in [
            (0, 7),
            (6, 7),
            (7, 6),
            (11, 12),
            (12, 11),
            (3, 2),
            (14, 13),
            (18, 17),
            (20, 20),
            (-1, 3),
            (3, -1),
            (i64::MAX, i64::MAX),
            (i64::MIN, i64::MAX),
        ] {
            let mut here = [seq([]), seq([]), seq([]), seq([])];
            // There is one more byte than there are.
            here[place] = at(pos, end, field(B, skip(Num::Left + 1)));
            let (answer, stopped) = run_explained(&placed(here), INPUT);
            assert_eq!(answer, Ok(None), "{place}: {pos} {end}");
            let mut stopped = stopped.expect("a reason");
            let field = Some(B);
            // When the end is of another stream that is there, that is the
            // one that was meant.
            let other = (0..4).find(|&index| {
                let (first, last) = ends[index];
                index != own && place >= STREAMS[index].2 && (first..=last).contains(&end)
            });
            let why = match other.map(|index| ends[index]) {
                None => Reason::Outside { pos, end, field },
                Some((first, last)) => Reason::OutsideAnother {
                    pos,
                    end,
                    stream: first as u64..last as u64,
                    made: false,
                    field,
                },
            };
            let tried = stopped.tries.remove(0);
            assert_eq!((stopped.at, tried.why), (stands, why), "{pos} {end}");
        }
    }
}

#[test]
fn bytes_that_were_made_are_read_where_they_stand() {
    // `12` and a number: the text `129`, read from the input as any bytes
    // are, one place after the other, in a plan that decodes nothing.
    let make = || make([held(1, 2), decimal(peek(0) - 0x57)], [], 0, 1);
    let there = |from: i64, body: Op| at(slot(0) + from, slot(0) + slot(1), body);
    let body = seq([
        make(),
        there(0, seq([field(A, lit(b"12")), field(B, lit(b"9")), end()])),
        // From the made bytes, the input again.
        there(1, seq([lit(b"2"), at(0, 1, field(A, lit(b"`")))])),
        skip(Num::Left),
    ]);
    let expected = [told(A, 5, "12"), told(B, 7, "9"), told(A, 0, "`")];
    assert_eq!(fields(&one(2, body), b"`12."), expected);

    // A place past their end is told in those bytes.
    let past = |body| seq([make(), at(slot(0) + 4, slot(0) + 3, field(B, body))]);
    assert_eq!(fields(&one(2, past(end())), b"`12."), [told(B, 8, "")]);
    let past = past(skip(1));
    let (answer, stopped) = run_explained(&one(2, past), b"`12.");
    assert_eq!(answer, Ok(None));
    let why = Reason::OutsideAnother {
        pos: 9,
        end: 8,
        stream: 5..8,
        made: true,
        field: Some(B),
    };
    assert_eq!(stopped.expect("a reason").tries.remove(0).why, why);
}

#[test]
fn every_operation_works_in_the_stream_that_is_read() {
    // From inside the stream (8..=12) that holds `cdef`, the input; and
    // from the input, the stream.
    let words = || {
        seq([
            // Bytes one by one, as a constant, as a run and as a number.
            lit(b"ab"),
            check(Num::Pos.is(2)),
            check(Num::Left.is(5)),
            check(peek(0).is(i64::from(b'C'))),
            check(peek(4).is(i64::from(b'!'))),
            check(peek(5).is(-1)),
            field(A, bytes(ByteSet::span(b'C', b'D'))),
            keep(Prim::U16Be, 0),
            check(slot(0).is(0x4546)),
            sub(1, seq([byte(ByteSet::of(b"!")), end()])),
            end(),
        ])
    };
    let back = seq([
        check(Num::Pos.is(10)),
        check(Num::Left.is(2)),
        check(peek(0).is(i64::from(b'e'))),
        field(B, lit(b"ef")),
    ]);
    let inside = seq([lit(b"cd"), at(0, 7, words()), back]);
    let plan = one(
        1,
        seq([lit(b"ab"), sub(4, decode(xor(0x20), inside)), lit(b"!")]),
    );
    assert_eq!(
        fields(&plan, b"abCDEF!"),
        [told(A, 2, "CD"), told(B, 10, "ef")]
    );
    let words = seq([
        lit(b"cd"),
        check(Num::Pos.is(10)),
        check(Num::Left.is(2)),
        check(peek(1).is(i64::from(b'f'))),
        check(peek(2).is(-1)),
        field(A, bytes(ByteSet::span(b'a', b'z'))),
        end(),
    ]);
    let after = seq([
        check(Num::Pos.is(6)),
        check(Num::Left.is(1)),
        check(peek(0).is(i64::from(b'!'))),
        field(B, lit(b"!")),
    ]);
    let whole = decode(xor(0x20), skip(Num::Left));
    let plan = one(1, seq([lit(b"ab"), sub(4, whole), at(8, 12, words), after]));
    assert_eq!(
        fields(&plan, b"abCDEF!"),
        [told(A, 10, "ef"), told(B, 6, "!")]
    );
}

#[test]
fn places_nest_from_stream_to_stream_and_each_comes_back() {
    // From the input to the stream, from there to the input, and so on:
    // each body reads on where it was.
    let deepest = seq([lit(b"D"), field(A, lit(b"E"))]);
    let third = seq([lit(b"d"), at(3, 5, deepest), field(B, lit(b"e"))]);
    let second = seq([lit(b"b"), at(8, 11, third), field(A, lit(b"C"))]);
    let first = seq([lit(b"c"), at(1, 4, second), field(B, lit(b"d"))]);
    let plan = one(
        0,
        seq([
            lit(b"ab"),
            also(decode(xor(0x20), skip(Num::Left))),
            at(7, 11, first),
            field(A, lit(b"CD")),
        ]),
    );
    assert_eq!(
        fields(&plan, INPUT),
        [
            told(A, 4, "E"),
            told(B, 9, "e"),
            told(A, 2, "C"),
            told(B, 8, "d"),
            told(A, 2, "CD"),
        ]
    );
    // A stream decoded in the body starts after those there are, and is
    // read once the body is left.
    let more = decode(xor(0x20), field(A, lit(b"AB")));
    let plan = one(
        0,
        seq([
            lit(b"ab"),
            decode(
                xor(0x20),
                seq([
                    lit(b"cd"),
                    at(0, 2, more),
                    at(13, 14, field(B, lit(b"B"))),
                    lit(b"ef"),
                ]),
            ),
        ]),
    );
    assert_eq!(fields(&plan, INPUT), [told(A, 12, "AB"), told(B, 13, "B")]);
    let parsed = found(&plan, INPUT).unwrap();
    assert_eq!(
        (parsed.streams[1].start, parsed.streams[1].read.clone()),
        (12, 0..2)
    );
}

#[test]
fn a_body_that_fails_there_leaves_the_run_where_it_was() {
    let there = |body: Op| at(0, 6, seq([field(A, lit(b"ab")), body]));
    // What is tried next reads the stream the run is in, from where it was.
    let inside = |tried: Op, next: Op| {
        let body = seq([lit(b"cd"), choice([tried, next]), skip(Num::Left)]);
        one(0, seq([lit(b"ab"), decode(xor(0x20), body)]))
    };
    let next = || seq([check(Num::Pos.is(9)), field(B, lit(b"ef"))]);
    assert_eq!(
        fields(&inside(there(fail()), next()), INPUT),
        [told(B, 9, "ef")]
    );
    assert_eq!(
        fields(&inside(seq([there(seq([])), fail()]), next()), INPUT),
        [told(B, 9, "ef")]
    );
    // A stream the body decoded and gave up keeps its addresses.
    let decoded = there(seq([decode(xor(0), skip(Num::Left)), fail()]));
    let plan = inside(decoded, seq([at(12, 16, lit(b"CDEF")), next()]));
    assert_eq!(fields(&plan, INPUT), [told(B, 9, "ef")]);
    // From the input: what fails in the stream, or finds nothing there.
    let outside = |tried: Op| {
        one(
            0,
            seq([
                lit(b"ab"),
                also(decode(xor(0x20), skip(Num::Left))),
                choice([tried, seq([])]),
                check(Num::Pos.is(2)),
                field(B, lit(b"CDEF")),
            ]),
        )
    };
    for tried in [
        at(7, 11, fail()),
        at(7, 11, lit(b"CDEF")),
        at(7, 12, seq([])),
        not(at(7, 11, lit(b"cdef"))),
    ] {
        assert_eq!(fields(&outside(tried), INPUT), [told(B, 2, "CDEF")]);
    }
}

#[test]
fn a_rule_called_there_reads_there_and_gives_back_what_it_found() {
    // The rule reads whatever stream it is called in, and gives the
    // address where it stops.
    let word = Rule {
        gives: vec![Num::Pos, peek(0)],
        ..rule(1, 1, seq([skip(slot(0)), field(A, skip(1))]))
    };
    let body = seq([
        at(0, 6, call_into(1, [num(2)], [Some(0), Some(1)])),
        check(slot(0).is(3)),
        check(slot(1).is(i64::from(b'D'))),
        call_into(1, [num(2)], [Some(0), Some(1)]),
        check(slot(0).is(10)),
        check(slot(1).is(i64::from(b'f'))),
        skip(1),
    ]);
    let top = rule(0, 2, seq([lit(b"ab"), decode(xor(0x20), body)]));
    assert_eq!(
        fields(&plan([top, word]), INPUT),
        [told(A, 2, "C"), told(A, 9, "e")]
    );
}

#[test]
fn going_from_stream_to_stream_costs_what_a_place_costs() {
    let cost = |pos: i64, end: i64| {
        let body = seq([at(pos, end, seq([])), skip(Num::Left)]);
        let plan = one(0, seq([lit(b"ab"), decode(xor(0x20), body)]));
        let (answer, work, steps) = run_bounded(&plan, INPUT, 100);
        assert!(answer.unwrap().is_some());
        (work, steps)
    };
    // One step for the rule and one for the stream.
    assert_eq!(cost(7, 11).1, 2);
    assert_eq!(cost(0, 6), cost(7, 11));
}

#[test]
fn a_rule_that_goes_from_stream_to_stream_for_ever_is_an_error() {
    // From the input to the stream and back, each time one call deeper.
    let to_stream = rule(0, 0, at(7, 11, call(2, [])));
    let to_input = rule(0, 0, at(0, 6, call(1, [])));
    let top = rule(
        0,
        0,
        seq([
            lit(b"ab"),
            also(decode(xor(0x20), skip(Num::Left))),
            call(1, []),
        ]),
    );
    assert_eq!(
        run(&plan([top, to_stream, to_input]), INPUT),
        Err(Error::TooDeep)
    );
    // As deep as a run may go, there and back at each level.
    let deep = |levels: usize| {
        let rules = [
            rule(
                0,
                0,
                seq([
                    also(decode(xor(0x20), skip(Num::Left))),
                    call(1, [num(levels as i64)]),
                ]),
            ),
            rule(
                1,
                1,
                switch_or(
                    slot(0),
                    [case(0, lit(b""))],
                    at(slot(0) % 2 * 7, slot(0) % 2 * 7 + 6, call(1, [slot(0) - 1])),
                ),
            ),
        ];
        run(&plan(rules), INPUT)
    };
    let most = (1..MAX_DEPTH).take_while(|levels| deep(*levels).is_ok());
    let most = most.last().unwrap();
    // A level is a switch, a place, a call and the literal of a rule that
    // calls nothing: three at least, five at most.
    assert!((MAX_DEPTH / 5..MAX_DEPTH / 3).contains(&most), "{most}");
    assert_eq!(deep(most + 1), Err(Error::TooDeep));
}

/// A real PNG of three pixels by two: from inside its decompressed bytes
/// the width and the height are read in the file, and from the file the
/// bytes that say how each line is filtered are read in the decompressed
/// ones.
#[test]
fn the_lines_of_a_png_are_read_with_the_size_that_the_file_says() {
    let first = PNG.len() as i64 + 1;
    // Slots: the width, the height, where the decompressed bytes start.
    let size = seq([keep(Prim::U32Be, 0), keep(Prim::U32Be, 1)]);
    let line = seq([field(A, byte(ByteSet::of(&[0]))), skip(slot(0) * 3)]);
    let lines = seq([
        at(16, 24, size),
        set(2, Num::Pos),
        times(slot(1), line),
        end(),
    ]);
    let filter = |row: i64| {
        let place = slot(2) + (slot(0) * 3 + 1) * row;
        at(place.clone(), place + 1, field(B, lit(&[0])))
    };
    let plan = one(
        3,
        seq([
            skip(41),
            sub(28, decode(Decoder::Codec(Codec::Zlib), lines)),
            filter(0),
            filter(1),
            skip(Num::Left),
        ]),
    );
    let parsed = found(&plan, PNG).expect("no match");
    let spans: Vec<_> = (parsed.spans.iter())
        .map(|span| (span.field, span.start as i64 - first))
        .collect();
    assert_eq!(spans, [(A, 0), (A, 10), (B, 0), (B, 10)]);
    assert_eq!(parsed.streams[0].bytes.len(), 20);
    // A file that says another size is not one.
    let mut wrong = PNG.to_vec();
    wrong[23] = 3;
    assert!(!matches(&plan, &wrong));
}

#[test]
fn a_unit_says_whether_its_places_may_be_in_another_stream() {
    let placed = rule(0, 0, at(0, 1, end()));
    let plain = rule(0, 0, seq([lit(b"a"), end()]));
    let decoding = rule(0, 0, decode(xor(1), skip(Num::Left)));
    let nested = rule(0, 0, field(0, choice([seq([at(1, 1, end())]), end()])));
    // In a plan that decodes nothing, the units are those of the rules.
    let alone = plan([plain.clone(), placed.clone(), nested.clone()]);
    let units = alone.units();
    for (unit, rule) in units.iter().zip(&alone.rules) {
        assert_eq!(*unit, rule.unit());
        assert!(!unit.crosses);
    }
    // In one that does, wherever it does and whether or not that rule is
    // called, those of the rules that hold an `Op::At` are others.
    let with = plan([plain, placed, nested, decoding]);
    let units = with.units();
    let crosses: Vec<bool> = units.iter().map(|unit| unit.crosses).collect();
    assert_eq!(crosses, [false, true, true, false]);
    for (unit, rule) in units.iter().zip(&with.rules) {
        assert_eq!(unit.key != rule.unit().key, unit.crosses, "{rule:?}");
        assert_eq!(unit.size, rule.unit().size);
        assert_eq!(unit.calls, rule.unit().calls);
        assert_eq!(unit.fields, rule.unit().fields);
    }
    // Bytes that a plan makes are such a stream as well.
    let making = rule(0, 2, make([], [], 0, 1));
    let made = plan([rule(0, 0, at(0, 1, end())), making]).units();
    assert_eq!([made[0].crosses, made[1].crosses], [true, false]);
    assert_eq!(made[0].key, units[1].key);
    // The key is frozen, as every other: it names code that is kept.
    assert_eq!(
        units[1].key.to_string(),
        "9c153d232e95b021348e85b9745babe965c4756e5fa7cb5dbf0f9c85010410a2"
    );
    // It is seen whatever holds it.
    let held = || decode(xor(1), skip(Num::Left));
    let holders: [fn(Op) -> Op; 13] = [
        |held| seq([end(), held]),
        |held| choice([end(), held]),
        many,
        |held| times(2, held),
        |held| sub(1, held),
        ahead,
        not,
        also,
        |held| at(0, 0, held),
        |held| field(A, held),
        |held| switch(0, [case(1, end()), case(2, held)]),
        |held| switch_or(0, [case(1, end())], held),
        |held| switch_or(0, [case(1, held)], end()),
    ];
    for holder in holders {
        let crosses = |held: Op| {
            let holding = rule(0, 0, holder(held));
            plan([rule(0, 0, at(0, 0, end())), holding]).units()[0].crosses
        };
        assert!(crosses(held()), "{:?}", holder(held()));
        assert!(!crosses(skip(1)), "{:?}", holder(skip(1)));
    }
    // The known plans decode nothing.
    for plan in [known::zip(), known::json(), known::png()] {
        assert!(plan.units().iter().all(|unit| !unit.crosses));
    }
}
