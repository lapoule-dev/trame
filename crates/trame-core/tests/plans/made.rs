//! Bytes that a run makes ([`Op::Make`]): what they are, where they stand,
//! what stops them, what they cost and what a plan may hold of them, by the
//! reference engine.

use trame_core::encoding::Encoding;
use trame_core::expr::{Env, EvalError, Value, eval, parse};
use trame_core::plan::build::*;
use trame_core::plan::{
    ByteSet, Change, Decoder, Error, MAX_CHANGES, MAX_NESTING, MAX_PIECES, Num, Op, Parsed, Piece,
    Plan, Reason, Rule, SHALLOW, Span, Stream, Unmade, most_decoded, run, run_bounded, run_counted,
    run_explained,
};
use trame_core::prim::Prim;

fn rules(list: Vec<(usize, usize, Op)>) -> Plan {
    let rule = |(params, slots, body)| Rule {
        name: String::new(),
        params,
        slots,
        body,
        gives: Vec::new(),
    };
    Plan {
        rules: list.into_iter().map(rule).collect(),
        fields: vec!["a".into(), "b".into()],
    }
}

fn one(slots: usize, body: Op) -> Plan {
    rules(vec![(0, slots, body)])
}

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

/// The streams of a run that matches.
fn streams(plan: &Plan, input: &[u8]) -> Vec<Stream> {
    run(plan, input).unwrap().expect("no match").streams
}

/// The only bytes that a plan makes over an input.
fn made(pieces: &[Piece], changes: &[Change], input: &[u8]) -> Vec<u8> {
    let plan = one(2, make(pieces, changes, 0, 1));
    let [stream] = &streams(&plan, input)[..] else {
        panic!("not one stream");
    };
    stream.bytes.clone()
}

/// Why bytes are not made, where the operation stands at byte 1.
fn unmade(pieces: &[Piece], changes: &[Change], input: &[u8]) -> Unmade {
    let plan = one(2, seq([skip(1), make(pieces, changes, 0, 1)]));
    let (answer, stopped) = run_explained(&plan, input);
    assert_eq!(answer, Ok(None));
    let mut stopped = stopped.unwrap();
    assert_eq!((stopped.at, stopped.tries.len()), (1, 1));
    match stopped.tries.remove(0).why {
        Reason::Unmade(why) => why,
        other => panic!("{other:?}"),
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

#[test]
fn pieces_are_joined_in_order_and_two_slots_say_where_they_are() {
    let pieces = [
        text(b"<"),
        held(1, 3),
        Piece::Byte(slot(2)),
        text(b""),
        decimal(slot(2) - 100),
        unsigned(-1),
        held(0, 0),
    ];
    let body = seq([
        keep(Prim::U8, 2),
        skip(1),
        make(pieces, [], 0, 1),
        // The view has the addresses 0 to 5, both included: what is made
        // stands after them.
        check(slot(0).is(6)),
        check(slot(1).is(28)),
        check(Num::Pos.is(2)),
        lit(b"arp"),
    ]);
    let parsed = run(&one(3, body), b"Awarp").unwrap().unwrap();
    let stream = Stream {
        start: 6,
        bytes: b"<warA-3518446744073709551615".to_vec(),
        read: 6..6,
    };
    assert_eq!((parsed.end, &parsed.streams), (5, &vec![stream]));
    assert!(parsed.streams[0].is_made());
    // Nothing joined is no byte, at an address all the same.
    let nothing = one(
        2,
        seq([set(1, 9), make([], [], 0, 1), check(slot(1).is(0))]),
    );
    let [stream] = &streams(&nothing, b"ab")[..] else {
        panic!("not one stream");
    };
    assert_eq!((stream.start, stream.bytes.len()), (3, 0));
    assert!(stream.is_made());
    // Both numbers in one slot: the length is what stays.
    let one_slot = one(
        1,
        seq([make([text(b"abc")], [], 0, 0), check(slot(0).is(3))]),
    );
    assert_eq!(streams(&one_slot, b"").len(), 1);
}

#[test]
fn a_number_is_written_in_decimal_with_a_sign_or_without() {
    let edges = [
        0,
        1,
        -1,
        9,
        10,
        -10,
        255,
        1 << 32,
        i64::MAX,
        i64::MIN,
        i64::MIN + 1,
    ];
    for value in edges {
        // With a sign, as the expression language writes it.
        let said = eval(&parse(&format!("({value}).to_s")).unwrap(), &Nothing);
        let signed = made(&[decimal(value)], &[], b"");
        assert_eq!(said, Ok(Value::Str(String::from_utf8(signed).unwrap())));
        let bytes = made(&[unsigned(value)], &[], b"");
        assert_eq!(bytes, (value as u64).to_string().as_bytes());
    }
}

struct Nothing;

impl Env for Nothing {
    fn name(&self, name: &str) -> Result<Value, EvalError> {
        Err(EvalError::UnknownName(name.into()))
    }
}

#[test]
fn a_piece_is_bytes_of_any_stream_of_the_run() {
    let xor = |body| decode(Decoder::Xor(num(0x20)), body);
    let whole = [
        // Before the view and after it, whatever the view.
        held(0, 2),
        held(6, 2),
        // In the stream being read, in the one made before, and the end of
        // the input, which is an address and no byte.
        held(Num::Pos, 2),
        held(slot(0), slot(1)),
        held(8, 0),
    ];
    let inside = seq([
        make([held(2, 3)], [Change::Reversed], 0, 1),
        lit(b"w"),
        make(whole, [], 2, 3),
        skip(Num::Left),
    ]);
    let plan = one(4, seq([skip(2), sub(4, xor(inside)), skip(2)]));
    let streams = streams(&plan, b"abWARPcd");
    let found: Vec<_> = (streams.iter())
        .map(|stream| (stream.start, &stream.bytes[..], stream.is_made()))
        .collect();
    let expected: [(u64, &[u8], bool); 3] = [
        (9, b"warp", false),
        (14, b"RAW", true),
        (18, b"abcdarRAW", true),
    ];
    assert_eq!(found, expected);
    // A stream decoded from nothing is no made one, though it is as empty.
    let empty = one(0, seq([skip(2), xor(end())]));
    let [stream] = &self::streams(&empty, b"ab")[..] else {
        panic!("not one stream");
    };
    assert_eq!((stream.start, &stream.read), (3, &(2..2)));
    assert!(!stream.is_made());
}

#[test]
fn what_is_no_bytes_of_the_run_or_no_byte_is_not_joined() {
    let piece = |pos: i64, len: i64| {
        let why = unmade(&[text(b"a"), held(pos, len)], &[], b"abc");
        assert_eq!(why, Unmade::Piece { pos, len });
    };
    // Past the end, across it, before the start, backward, and so far that
    // the end is no number.
    piece(0, 4);
    piece(3, 1);
    piece(4, 0);
    piece(-1, 1);
    piece(-1, 0);
    piece(2, -1);
    piece(1, i64::MAX);
    piece(i64::MAX, i64::MAX);
    piece(i64::MIN, i64::MIN);
    for value in [-1, 256, i64::MIN, i64::MAX] {
        let why = unmade(&[Piece::Byte(value.into())], &[], b"abc");
        assert_eq!(why, Unmade::Byte(value));
    }
    assert_eq!(made(&[Piece::Byte(0.into())], &[], b""), [0]);
    assert_eq!(made(&[Piece::Byte(255.into())], &[], b""), [255]);
    // Bytes that go from a stream to the next are no bytes of either.
    let across = one(
        2,
        seq([
            make([text(b"ab")], [], 0, 1),
            make([text(b"cd")], [], 0, 1),
            make([held(slot(0) - 1, 2)], [], 0, 1),
        ]),
    );
    assert_eq!(run(&across, b""), Ok(None));
}

#[test]
fn bytes_that_cannot_be_made_leave_both_slots_as_they_were() {
    let body = |piece| {
        seq([
            set(0, 7),
            set(1, 8),
            choice([make([text(b"abc"), piece], [], 0, 1), skip(1)]),
            check(slot(0).is(7) & slot(1).is(8)),
        ])
    };
    assert_eq!(streams(&one(2, body(held(9, 1))), b"a"), []);
    assert_eq!(run(&one(2, body(held(0, 1))), b"a"), Ok(None));
}

/// Texts of one to four bytes a character.
const TEXTS: [&str; 7] = [
    "",
    "warp",
    "tr\u{e2}me",
    "\u{44f}\u{43d}\u{432}",
    "\u{65e5}\u{672c}\u{8a9e} text",
    "\u{1f9f5}a\u{1f9f5}",
    "e\u{301}\r\n\0",
];

#[test]
fn a_text_goes_from_an_encoding_to_another_as_the_rest_of_the_language_does_it() {
    let all = [
        Encoding::Ascii,
        Encoding::Utf8,
        Encoding::Utf16Le,
        Encoding::Utf16Be,
        Encoding::Latin1,
        Encoding::Ibm437,
        Encoding::Windows1251,
        Encoding::Windows1252,
        Encoding::ShiftJis,
    ];
    let (mut done, mut refused) = (0, 0);
    for from in all {
        for written in TEXTS {
            let Some(input) = from.encode(written) else {
                continue;
            };
            let there = [held(0, input.len() as i64)];
            for to in all {
                match to.encode(written) {
                    Some(bytes) => {
                        assert_eq!(made(&there, &[recoded(from, to)], &input), bytes);
                        done += 1;
                    }
                    None => {
                        let plan = one(2, make(there.clone(), [recoded(from, to)], 0, 1));
                        let stopped = run_explained(&plan, &input).1.unwrap();
                        let why = Reason::Unmade(Unmade::NotWritten(to));
                        assert_eq!((stopped.at, &stopped.tries[0].why), (0, &why));
                        refused += 1;
                    }
                }
            }
        }
    }
    assert!(done > 100 && refused > 50, "{done} {refused}");
    // What is no text in the encoding it is read in.
    let not_text = |encoding: Encoding, bytes: &[u8]| {
        for to in [encoding, Encoding::Utf8] {
            let why = unmade(&[text(bytes)], &[recoded(encoding, to)], b"a");
            assert_eq!(why, Unmade::NotText(encoding));
        }
    };
    not_text(Encoding::Ascii, b"\x80");
    not_text(Encoding::Utf8, b"a\xff");
    not_text(Encoding::Utf8, b"\xc3");
    not_text(Encoding::Utf16Le, b"abc");
    not_text(Encoding::Utf16Be, b"\xd8\x00");
    not_text(Encoding::Windows1252, b"\x81");
}

/// What the expression language gives for a string and a method of it.
fn evaluated(written: &str, method: &str) -> Option<Vec<u8>> {
    struct Of<'a>(&'a str);
    impl Env for Of<'_> {
        fn name(&self, _: &str) -> Result<Value, EvalError> {
            Ok(Value::Str(self.0.into()))
        }
    }
    match eval(&parse(&format!("s.{method}")).unwrap(), &Of(written)) {
        Ok(Value::Str(found)) => Some(found.into_bytes()),
        Ok(other) => panic!("{other:?}"),
        Err(_) => None,
    }
}

#[test]
fn characters_are_counted_as_the_expression_language_counts_them() {
    let real = std::fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/data/sample.yaml"
    ));
    let real = real.unwrap();
    for written in TEXTS.into_iter().chain([&real[..]]) {
        let there = [held(0, written.len() as i64)];
        assert_eq!(
            Some(made(&there, &[Change::Reversed], written.as_bytes())),
            evaluated(written, "reverse")
        );
        let count = written.chars().count() as i64;
        for from in (-1..=count.min(9) + 1).chain([count - 1, count]) {
            for to in (-1..=count.min(9) + 1).chain([count - 1, count, count + 1]) {
                let method = format!("substring({from}, {to})");
                let part = one(2, make(there.clone(), [between(from, to)], 0, 1));
                let (answer, stopped) = run_explained(&part, written.as_bytes());
                let found = answer
                    .unwrap()
                    .map(|parsed| parsed.streams[0].bytes.clone());
                assert_eq!(found, evaluated(written, &method), "{written:?}.{method}");
                if let Some(stopped) = stopped {
                    let why = Reason::Unmade(Unmade::NoPart { from, to });
                    assert_eq!(stopped.tries[0].why, why);
                }
            }
        }
    }
}

/// `reverse` and `substring` ask no more of bytes than to be cut where a
/// character starts, as the length of a string does in a plan.
#[test]
fn bytes_that_are_no_text_are_cut_where_a_character_would_start() {
    let odd: &[u8] = b"a\xff\xbf\xbf\xc3b\xe2\x82";
    let there = [text(odd)];
    assert_eq!(
        made(&there, &[Change::Reversed], b""),
        b"\xe2\x82b\xc3\xff\xbf\xbfa"
    );
    assert_eq!(made(&there, &[between(1, 3)], b""), b"\xff\xbf\xbf\xc3");
    assert_eq!(made(&there, &[between(5, 5)], b""), b"");
    assert_eq!(
        unmade(&there, &[between(0, 6)], b"a"),
        Unmade::NoPart { from: 0, to: 6 }
    );
    // A byte that goes on with a character and follows none is in none.
    for change in [Change::Reversed, between(0, 0), between(0, 9)] {
        let why = unmade(&[text(b"\x80a")], &[change], b"a");
        assert_eq!(why, Unmade::NotText(Encoding::Utf8));
    }
}

#[test]
fn changes_are_made_in_order_to_the_whole() {
    let pieces = [text(b"tr"), text(b"\xe2me "), decimal(12)];
    let to_utf8 = || recoded(Encoding::Latin1, Encoding::Utf8);
    let changed = |changes: &[Change]| String::from_utf8(made(&pieces, changes, b"")).unwrap();
    assert_eq!(changed(&[to_utf8()]), "tr\u{e2}me 12");
    let last = [to_utf8(), Change::Reversed, between(1, 5)];
    assert_eq!(changed(&last), "1 em");
    let first = [to_utf8(), between(1, 5), Change::Reversed];
    assert_eq!(changed(&first), "em\u{e2}r");
    // A number of a change is one of the plan as any other, and a text is
    // written in another encoding once it is what it is to be.
    let written = [
        between(slot(1), slot(1) + 2),
        recoded(Encoding::Utf8, Encoding::Utf16Le),
    ];
    let changes: Vec<Change> = first.into_iter().chain(written).collect();
    let plan = one(2, seq([set(1, 2), make(pieces.clone(), changes, 0, 1)]));
    assert_eq!(streams(&plan, b"")[0].bytes, b"\xe2\0r\0");
}

/// How many steps a run takes that has as many as it wants.
fn steps(plan: &Plan, input: &[u8]) -> u64 {
    let (answer, _, steps) = run_bounded(plan, input, u64::MAX);
    answer.unwrap();
    steps
}

#[test]
fn what_is_made_costs_a_step_and_one_for_each_sixteen_bytes_it_goes_through() {
    let nothing = steps(&one(2, set(0, 0)), b"");
    let cost = |pieces: &[Piece], changes: &[Change]| {
        steps(&one(2, make(pieces, changes, 0, 1)), b"") - nothing
    };
    assert_eq!(cost(&[], &[]), 1);
    let ascii = |count: usize| text(&vec![b'a'; count]);
    assert_eq!(
        [0, 15, 16, 31, 32].map(|count| cost(&[ascii(count)], &[])),
        [1, 1, 2, 2, 3]
    );
    // All pieces together, not each.
    assert_eq!(cost(&[ascii(15), ascii(1)], &[]), 2);
    assert_eq!(cost(&[ascii(12), decimal(1234)], &[]), 2);
    // Each change, by what it gives: 80 bytes read in one encoding are 160
    // in another.
    let wide = || recoded(Encoding::Utf8, Encoding::Utf16Le);
    assert_eq!(cost(&[ascii(80)], &[]), 1 + 5);
    assert_eq!(cost(&[ascii(80)], &[wide()]), 1 + 5 + 10);
    assert_eq!(
        cost(&[ascii(80)], &[Change::Reversed, wide()]),
        1 + 5 + 5 + 10
    );
    assert_eq!(
        cost(&[ascii(80)], &[between(0, 32), Change::Reversed]),
        1 + 5 + 2 + 2
    );
    assert_eq!(cost(&[ascii(80)], &[between(80, 80)]), 1 + 5);
    // The bytes made are part of the work of a run.
    let plan = one(2, make([ascii(80)], [between(0, 32)], 0, 1));
    let (_, work) = run_counted(&plan, b"");
    assert_eq!((work.ops, work.bytes), (1, 32));
    // What fails has cost what was made before.
    let failed = |pieces: &[Piece], changes: &[Change]| {
        let tried = |op| steps(&one(2, choice([op, skip(0)])), b"");
        tried(make(pieces, changes, 0, 1)) - tried(fail())
    };
    let bad = || held(-1, 0);
    assert_eq!(failed(&[bad(), ascii(80)], &[]), 1);
    assert_eq!(failed(&[ascii(80), bad()], &[]), 1 + 5);
    assert_eq!(failed(&[ascii(80)], &[between(0, 81)]), 1 + 5);
    assert_eq!(
        failed(
            &[ascii(80)],
            &[
                wide(),
                recoded(Encoding::Ascii, Encoding::Ascii),
                wide(),
                Change::Reversed,
                between(1000, 0)
            ]
        ),
        1 + 5 + 10 + 10 + 20 + 20
    );
}

/// What a run answers with so many steps at most, and those it took.
fn within(plan: &Plan, input: &[u8], most: u64) -> (Result<Option<usize>, Error>, u64) {
    let (answer, _, steps) = run_bounded(plan, input, most);
    (answer.map(|parsed| parsed.map(|parsed| parsed.end)), steps)
}

#[test]
fn a_run_that_cannot_pay_for_what_it_makes_gives_up() {
    let wide = recoded(Encoding::Utf8, Encoding::Utf16Le);
    let plans = [
        one(2, make([text(&[b'a'; 200])], [], 0, 1)),
        one(2, make([held(0, 40), held(0, 40)], [], 0, 1)),
        one(2, make([held(0, 40)], [wide, Change::Reversed], 0, 1)),
        // A failure that something catches is no way round.
        one(
            2,
            choice([make([held(0, 40)], [between(0, 41)], 0, 1), skip(0)]),
        ),
        one(
            2,
            choice([make([held(0, 40), held(0, 41)], [], 0, 1), skip(0)]),
        ),
    ];
    for plan in &plans {
        let input = [b'a'; 40];
        let enough = steps(plan, &input);
        assert_eq!(
            within(plan, &input, enough),
            (Ok(Some(0)), enough),
            "{plan:?}"
        );
        for most in 0..enough {
            let over = Err(Error::TooManySteps { most });
            assert_eq!(within(plan, &input, most), (over, most), "{plan:?}");
        }
    }
}

/// Fills the streams of a run over no input but for the last 16 bytes: a
/// text of 16 bytes, and 17 times the one before twice.
fn filled(then: Op) -> Plan {
    let twice = make([held(slot(0), slot(1)), held(slot(0), slot(1))], [], 0, 1);
    let first = make([text(&[b'a'; 16])], [], 0, 1);
    one(4, seq([first, times(17, twice), then]))
}

#[test]
fn a_run_that_makes_more_than_its_streams_may_hold_gives_up() {
    let most = most_decoded(0);
    let answer = |then: Op| within(&filled(then), b"", u64::MAX).0;
    let over = Err(Error::TooMuchDecoded { most });
    let of = |count: i64, changes: &[Change]| make([held(slot(0), count)], changes, 2, 3);
    // The bound is as many bytes as they may hold, all together.
    let held_by = |plan: &Plan| -> usize {
        let parsed = run_bounded(plan, b"", u64::MAX).0.unwrap().unwrap();
        parsed.streams.iter().map(|stream| stream.bytes.len()).sum()
    };
    assert_eq!(held_by(&filled(skip(0))) as u64, most - 16);
    assert_eq!(held_by(&filled(of(16, &[]))) as u64, most);
    assert_eq!(answer(of(16, &[])), Ok(Some(0)));
    assert_eq!(answer(of(17, &[])), over);
    assert_eq!(answer(seq([of(9, &[]), of(7, &[])])), Ok(Some(0)));
    assert_eq!(answer(seq([of(9, &[]), of(8, &[])])), over);
    assert_eq!(answer(seq([of(16, &[]), of(0, &[])])), Ok(Some(0)));
    // What is joined is held to it, and what each change gives, whatever
    // is left of it at the end; they are not counted together.
    let wide = || recoded(Encoding::Utf8, Encoding::Utf16Le);
    assert_eq!(answer(of(17, &[between(0, 1)])), over);
    assert_eq!(answer(of(16, &[Change::Reversed])), Ok(Some(0)));
    assert_eq!(answer(of(8, &[wide()])), Ok(Some(0)));
    assert_eq!(answer(of(9, &[wide()])), over);
    assert_eq!(answer(of(9, &[wide(), between(0, 1)])), over);
    // A failure that something catches is no way round, and one that comes
    // first is a failure.
    let or_not = |op| choice([op, skip(0)]);
    assert_eq!(answer(or_not(of(17, &[]))), over);
    let bad = || held(-1, 0);
    let after = make([held(slot(0), 17), bad()], [], 2, 3);
    let before = make([bad(), held(slot(0), 17)], [], 2, 3);
    assert_eq!(answer(or_not(after)), over);
    assert_eq!(answer(or_not(before)), Ok(Some(0)));
    // The steps of an ordinary run end it before that.
    let plan = filled(of(17, &[]));
    assert!(matches!(run(&plan, b""), Err(Error::TooManySteps { .. })));
    // Bytes doubled without end end by one bound or the other.
    let twice = make([held(slot(0), slot(1)), held(slot(0), slot(1))], [], 0, 1);
    let forever = seq([make([text(b"a")], [], 0, 1), times(1 << 40, twice)]);
    assert!(run(&one(2, forever.clone()), b"").is_err());
    assert_eq!(within(&one(2, forever), b"", u64::MAX).0, over);
}

#[test]
fn a_plan_that_says_too_much_to_make_is_refused() {
    let refused = |body: Op| {
        let plan = one(2, body);
        let error = plan.check().unwrap_err();
        assert_eq!(run(&plan, b""), Err(Error::Plan(error.clone())));
        error.to_string()
    };
    let fits = |body: Op| assert_eq!(one(2, body).check(), Ok(()));
    let pieces = |count: usize| make(vec![text(b"a"); count], [], 0, 1);
    fits(pieces(MAX_PIECES));
    assert!(refused(pieces(MAX_PIECES + 1)).ends_with("made of 65 pieces, at most 64"));
    let changes = |count: usize| make([], vec![Change::Reversed; count], 0, 1);
    fits(changes(MAX_CHANGES));
    assert!(refused(changes(MAX_CHANGES + 1)).ends_with("changed 17 times, at most 16"));
    // Every slot and every number is one of the rule.
    fits(make([], [], 1, 1));
    let wrong = [
        make([], [], 2, 1),
        make([], [], 1, 2),
        make([held(slot(2), 0)], [], 0, 1),
        make([held(0, slot(2))], [], 0, 1),
        make([Piece::Byte(slot(2))], [], 0, 1),
        make([decimal(slot(2))], [], 0, 1),
        make([], [between(slot(2), 0)], 0, 1),
        make([text(b"a"), decimal(0)], [between(0, slot(2))], 0, 1),
    ];
    for op in wrong {
        assert!(refused(op.clone()).contains("slot 2"), "{op:?}");
    }
    // A number nests as deep there as anywhere else, and no deeper.
    let nested = |levels: usize| (0..levels).fold(slot(0), |inner, _| inner + 1);
    let deepest = |body: &dyn Fn(Num) -> Op| {
        let fits = |levels: &usize| one(2, body(nested(*levels))).check().is_ok();
        (0..MAX_NESTING + 2).take_while(fits).last().unwrap()
    };
    let elsewhere = deepest(&|value| set(0, value));
    assert_eq!(
        deepest(&|value| make([decimal(value)], [], 0, 1)),
        elsewhere
    );
    assert_eq!(
        deepest(&|value| make([decimal(0)], [between(0, value)], 0, 1)),
        elsewhere
    );
    // And counts for the depth of its rule, once it is deep.
    let depth = |body: Op| one(2, body).rules[0].depth();
    let deep = || nested(SHALLOW + 9);
    assert!(depth(set(0, deep())) > depth(set(0, 0)));
    let made = [
        make([decimal(deep())], [], 0, 1),
        make([held(0, deep()), text(b"a")], [], 0, 1),
        make([], [Change::Reversed, between(deep(), 0)], 0, 1),
    ];
    for op in made {
        assert_eq!(depth(op), depth(set(0, deep())));
    }
}

#[test]
fn what_is_made_does_not_move_and_holds_no_operation() {
    let op = make([decimal(0)], [], 0, 1);
    assert_eq!(one(2, op.clone()).moves(), [false]);
    assert_eq!(op.counted(), Vec::<&Op>::new());
    let whole = one(2, field(0, op.clone())).bare();
    assert_eq!(whole.rules, one(2, op.clone()).rules);
    // A repetition of it alone ends with the round that does not move.
    assert_eq!(streams(&one(2, many(op)), b"a").len(), 1);
}

/// Two operations that make other bytes are two units, and a key names code
/// in caches that outlive a process: this one is written down.
#[test]
fn what_is_made_is_in_the_key_of_its_unit() {
    let piece = |piece: Piece| make([piece], [], 0, 1);
    let change = |change: Change| make([], [change], 0, 1);
    let (utf8, ascii) = (Encoding::Utf8, Encoding::Ascii);
    let ops = [
        make([], [], 0, 1),
        make([], [], 1, 0),
        make([], [], 0, 0),
        make([text(b""), text(b"")], [], 0, 1),
        make([text(b"a"), text(b"b")], [], 0, 1),
        make([text(b"b"), text(b"a")], [], 0, 1),
        piece(text(b"")),
        piece(text(b"ab")),
        piece(held(1, 2)),
        piece(held(2, 1)),
        piece(Piece::Byte(1.into())),
        piece(decimal(1)),
        piece(unsigned(1)),
        piece(decimal(2)),
        change(recoded(utf8, ascii)),
        change(recoded(ascii, utf8)),
        change(recoded(ascii, ascii)),
        change(Change::Reversed),
        change(between(1, 2)),
        change(between(2, 1)),
        make([], [Change::Reversed, between(1, 2)], 0, 1),
        make([], [between(1, 2), Change::Reversed], 0, 1),
    ];
    let key = |op: &Op| one(2, op.clone()).rules[0].unit().key.to_string();
    let mut keys: Vec<String> = ops.iter().map(key).collect();
    keys.sort();
    keys.dedup();
    assert_eq!(keys.len(), ops.len());
    let all = make(
        [
            text(b"a"),
            held(1, 2),
            Piece::Byte(3.into()),
            decimal(4),
            unsigned(5),
        ],
        [
            recoded(utf8, Encoding::ShiftJis),
            Change::Reversed,
            between(6, 7),
        ],
        0,
        1,
    );
    assert_eq!(
        key(&all),
        "9e9499c44173bcfa6dcad543ac78089ef06279db2c37c4a2ce19765254216551"
    );
}

/// An encoding is known by the first of its names in keys and in stored
/// code: these do not change, whatever encodings are added.
#[test]
fn every_encoding_has_one_name_that_names_it() {
    let names = [
        (Encoding::Ascii, "ASCII"),
        (Encoding::Utf8, "UTF-8"),
        (Encoding::Utf16Le, "UTF-16LE"),
        (Encoding::Utf16Be, "UTF-16BE"),
        (Encoding::Utf16, "UTF-16"),
        (Encoding::Utf32Le, "UTF-32LE"),
        (Encoding::Utf32Be, "UTF-32BE"),
        (Encoding::Utf32, "UTF-32"),
        (Encoding::Latin1, "ISO-8859-1"),
        (Encoding::Iso8859_2, "ISO-8859-2"),
        (Encoding::Iso8859_3, "ISO-8859-3"),
        (Encoding::Iso8859_4, "ISO-8859-4"),
        (Encoding::Iso8859_5, "ISO-8859-5"),
        (Encoding::Iso8859_6, "ISO-8859-6"),
        (Encoding::Iso8859_7, "ISO-8859-7"),
        (Encoding::Iso8859_8, "ISO-8859-8"),
        (Encoding::Iso8859_9, "ISO-8859-9"),
        (Encoding::Iso8859_10, "ISO-8859-10"),
        (Encoding::Iso8859_11, "ISO-8859-11"),
        (Encoding::Iso8859_13, "ISO-8859-13"),
        (Encoding::Iso8859_14, "ISO-8859-14"),
        (Encoding::Iso8859_15, "ISO-8859-15"),
        (Encoding::Iso8859_16, "ISO-8859-16"),
        (Encoding::Windows1250, "WINDOWS-1250"),
        (Encoding::Windows1251, "WINDOWS-1251"),
        (Encoding::Windows1252, "WINDOWS-1252"),
        (Encoding::Windows1253, "WINDOWS-1253"),
        (Encoding::Windows1254, "WINDOWS-1254"),
        (Encoding::Windows1255, "WINDOWS-1255"),
        (Encoding::Windows1256, "WINDOWS-1256"),
        (Encoding::Windows1257, "WINDOWS-1257"),
        (Encoding::Windows1258, "WINDOWS-1258"),
        (Encoding::Ibm437, "IBM437"),
        (Encoding::Ibm866, "IBM866"),
        (Encoding::Koi8R, "KOI8-R"),
        (Encoding::ShiftJis, "SHIFT_JIS"),
        (Encoding::EucJp, "EUC-JP"),
        (Encoding::EucKr, "EUC-KR"),
        (Encoding::Big5, "BIG5"),
        (Encoding::Gb2312, "GB2312"),
        (Encoding::Gbk, "GBK"),
        (Encoding::Gb18030, "GB18030"),
    ];
    assert!(Encoding::all().eq(names.map(|(encoding, _)| encoding)));
    for (encoding, name) in names {
        assert_eq!(encoding.name(), name);
        assert_eq!(Encoding::named(name), Some(encoding));
    }
}

/// Bytes that were made were decoded from none: a field found there ends
/// nowhere in the input, and is not the last one read.
#[test]
fn a_field_of_made_bytes_ends_nowhere_in_the_input() {
    let span = |start, end| Span {
        start,
        end,
        field: 0,
        inside: 0,
    };
    let stream = |start: u64, read| Stream {
        start,
        bytes: b"warp".to_vec(),
        read,
    };
    // A made stream, then one decoded from two of its bytes, then one
    // decoded from the input.
    let parsed = Parsed {
        end: 5,
        spans: vec![span(0, 2), span(6, 8), span(11, 15), span(16, 17)],
        streams: vec![stream(6, 6..6), stream(11, 7..9), stream(16, 2..4)],
    };
    let ends: Vec<_> = (0..4).map(|index| parsed.end_of(index)).collect();
    assert_eq!(ends, [2, 8, 9, 4]);
    assert_eq!(parsed.last(), Some(3));
    let only = Parsed {
        spans: vec![span(6, 8)],
        ..parsed
    };
    assert_eq!(only.last(), None);
}

/// A number, then the same number in decimal.
#[test]
fn a_number_read_is_compared_with_the_text_that_follows_it() {
    let plan = one(
        3,
        seq([
            field(0, keep(Prim::S16Le, 2)),
            make([decimal(slot(2))], [], 0, 1),
            field(1, same_as(0, 1)),
            lit(b";"),
        ]),
    );
    let holds = |value: i16, text: &str| {
        let mut input = value.to_le_bytes().to_vec();
        input.extend(text.as_bytes());
        run(&plan, &input).unwrap().is_some()
    };
    for value in [0, 7, -7, 300, i16::MIN, i16::MAX] {
        assert!(holds(value, &format!("{value};")));
        assert!(!holds(value, &format!("{value}0;")));
        assert!(!holds(value, &format!("0{value};")));
        assert!(!holds(value, &format!("{};", i32::from(value) + 1)));
    }
}

/// A PDF file says at its end, in decimal, at which byte the table of its
/// objects starts.
const PDF: &[u8] = b"%PDF-1.4
1 0 obj
<< /Type /Catalog /Pages 2 0 R >>
endobj
2 0 obj
<< /Type /Pages /Kids [] /Count 0 >>
endobj
xref
0 3
0000000000 65535 f\x20
0000000009 00000 n\x20
0000000058 00000 n\x20
trailer
<< /Size 3 /Root 1 0 R >>
startxref
110
%%EOF
";

/// The lines of a PDF file, its table and what says where that is.
fn pdf() -> Plan {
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
    one(3, body)
}

#[test]
fn a_file_that_says_in_text_where_its_table_starts_is_held_to_it() {
    let parsed = run(&pdf(), PDF).unwrap().expect("a PDF file");
    let found: Vec<_> = (parsed.spans.iter())
        .map(|span| (span.field, parsed.bytes(PDF, span).unwrap()))
        .collect();
    assert_eq!(found.len(), 2);
    assert!(found[0].1.starts_with(b"xref\n0 3\n"));
    assert_eq!(found[1], (1, &b"110"[..]));
    assert_eq!(parsed.streams[0].bytes, b"110");
    // One byte more before the table, and what the file says is wrong.
    let said = String::from_utf8(PDF.to_vec()).unwrap();
    let moved = said.replace("/Kids []", "/Kids [ ]");
    assert_eq!(run(&pdf(), moved.as_bytes()), Ok(None));
    let right = moved.replace("\n110\n", "\n111\n");
    assert!(run(&pdf(), right.as_bytes()).unwrap().is_some());
}
