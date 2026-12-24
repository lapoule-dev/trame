//! `Op::At` in any stream of a run, whatever stream the run is in: compiled
//! code against the reference engine.

use super::*;
use crate::emit;

fn xor(key: i64) -> Decoder {
    Decoder::Xor(num(key))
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

fn matches(plan: &Plan, input: &[u8]) -> bool {
    same(plan, input).unwrap().is_some()
}

/// The fields of a run that matches, as `(field, start, bytes)`.
fn fields(plan: &Plan, input: &[u8]) -> Vec<(u32, u64, String)> {
    let parsed = same(plan, input).unwrap().expect("no match");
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

const INPUT: &[u8] = b"abCDEF";

/// Three streams besides the input, whose first two bytes are two addresses
/// and the others `CDEF`: `cdef` (7..=11), which holds `ef` from which `dg`
/// (12..=14) is decoded, then `CDEF` again (15..=19). A place between the
/// two addresses is read in the innermost stream, in the one around it, in
/// the last one or in the input.
fn placed(place: usize, [pos, end]: [Num; 2]) -> Plan {
    let there = at(pos, end, field(0, skip(Num::Left)));
    let here = |index: usize| match index == place {
        true => there.clone(),
        false => seq([]),
    };
    let inner = decode(xor(1), seq([here(0), skip(Num::Left)]));
    let outer = seq([lit(b"cd"), also(inner), here(1), skip(Num::Left)]);
    let last = decode(xor(0), seq([here(2), skip(Num::Left)]));
    let body = seq([
        keep(Prim::S8, 0),
        keep(Prim::S8, 1),
        also(decode(xor(0x20), outer)),
        also(last),
        here(3),
    ]);
    one(2, body)
}

#[test]
fn compiled_code_reads_two_addresses_of_one_stream_from_any_other() {
    // Where each stream starts and ends, and the first place that comes
    // once it is there.
    let streams = [(0, 6, 0), (7, 11, 0), (12, 14, 0), (15, 19, 2)];
    let input = |pos: i8, end: i8| [&[pos as u8, end as u8][..], b"CDEF"].concat();
    for place in 0..4 {
        let plan = placed(place, [slot(0), slot(1)]);
        let program = Program::compile(&plan).unwrap();
        for pos in -1..21 {
            for end in -1..21 {
                let input = input(pos, end);
                let what = || format!("{place}: {pos} {end}");
                agree_at_the_bound(&plan, &program, &input, &what);
                // Past the end nothing is left, as there.
                let (pos, end) = (i64::from(pos.min(end)), i64::from(end));
                let read = streams
                    .iter()
                    .any(|(start, last, since)| place >= *since && *start <= pos && end <= *last);
                let spans = program.run(&input).unwrap().map(|parsed| parsed.spans);
                let ends = |span: &Span| (span.start as i64, span.end as i64);
                let ends = spans.map(|spans| spans.iter().map(ends).collect());
                assert_eq!(ends, read.then(|| vec![(pos, end)]), "{}", what());
            }
        }
        for (pos, end) in [
            (i64::MAX, i64::MAX),
            (i64::MIN, i64::MIN),
            (i64::MIN, 3),
            (3, i64::MAX),
            (-1, -1),
        ] {
            assert!(!matches(&placed(place, [num(pos), num(end)]), &input(0, 0)));
        }
    }
}

#[test]
fn compiled_code_reads_all_that_it_reads_in_another_stream() {
    // The bytes of the stream come sixteen at a time too, and what is
    // read there is told apart from what stands at the same distance in
    // the input.
    let input: Vec<u8> = [&b"ab"[..], &[b'Q'; 40], b"!"].concat();
    let start = input.len() as i64 + 1;
    let words = || {
        seq([
            check(Num::Left.is(40)),
            check(Num::Pos.is(start)),
            check(peek(0).is(i64::from(b'q'))),
            check(peek(39).is(i64::from(b'q'))),
            check(peek(40).is(-1)),
            field(0, bytes(ByteSet::span(b'a', b'z'))),
            end(),
        ])
    };
    let whole = || decode(xor(0x20), skip(Num::Left));
    let after = || {
        seq([
            check(Num::Pos.is(42)),
            check(Num::Left.is(1)),
            check(peek(0).is(i64::from(b'!'))),
            field(1, bytes(ByteSet::of(b"!"))),
        ])
    };
    let plan = one(
        0,
        seq([
            lit(b"ab"),
            sub(40, whole()),
            at(start, start + 40, words()),
            after(),
        ]),
    );
    let q = "q".repeat(40);
    assert_eq!(
        fields(&plan, &input),
        [told(0, start as u64, &q), told(1, 42, "!")]
    );
    // From inside the stream: the input as it stands, then the stream
    // again, with a primitive, a constant and a run.
    let raw = seq([
        lit(b"ab"),
        keep(Prim::U64Le, 0),
        check(slot(0).is(0x5151_5151_5151_5151)),
        field(0, bytes(ByteSet::span(b'A', b'Z'))),
        lit(b"!"),
        end(),
    ]);
    let inside = seq([
        lit(b"qq"),
        at(0, 43, raw),
        check(Num::Pos.is(start + 2)),
        check(Num::Left.is(38)),
        field(1, bytes(ByteSet::span(b'a', b'z'))),
    ]);
    let plan = one(
        1,
        seq([skip(2), sub(40, decode(xor(0x20), inside)), after()]),
    );
    assert_eq!(
        fields(&plan, &input),
        [
            told(0, 10, &"Q".repeat(32)),
            told(1, start as u64 + 2, &q[2..]),
            told(1, 42, "!")
        ]
    );
}

#[test]
fn compiled_code_comes_back_from_another_stream_however_it_leaves_it() {
    // What is tried in another stream, then what reads on where the run
    // was: bytes, a place, a rule that is called, a stream.
    let tried = |inside: i64, end: i64| {
        [
            at(inside, end, fail()),
            at(inside, end, lit(b"never")),
            at(inside, end, seq([decode(xor(0), skip(Num::Left)), fail()])),
            at(inside, end, at(inside, end, fail())),
            seq([at(inside, end, seq([])), fail()]),
            not(at(inside, end, skip(Num::Left))),
            // Matched, and kept or not.
            seq([ahead(at(inside, end, skip(1))), fail()]),
        ]
    };
    let next = |here: u8, pos: i64| {
        [
            field(1, lit(&[here])),
            seq([at(pos, pos + 1, field(1, lit(&[here]))), skip(1)]),
            call(1, []),
            seq([call(2, []), skip(1)]),
            sub(1, decode(xor(0), field(1, lit(&[here])))),
        ]
    };
    for (stream, (inside, end), (here, pos)) in [
        // In the stream (7..=11), reading in the input; then the reverse.
        (true, (0, 6), (b'c', 7)),
        (false, (7, 11), (b'C', 2)),
    ] {
        for tried in tried(inside, end) {
            for next in next(here, pos) {
                let body = seq([choice([tried.clone(), next.clone()]), skip(Num::Left)]);
                let body = match stream {
                    true => decode(xor(0x20), body),
                    false => seq([also(decode(xor(0x20), skip(Num::Left))), body]),
                };
                let plan = rules(vec![
                    (0, 0, seq([lit(b"ab"), body])),
                    (0, 0, field(1, lit(&[here]))),
                    (0, 0, at(pos, pos + 1, field(1, lit(&[here])))),
                ]);
                let found = fields(&plan, INPUT);
                assert_eq!(found.len(), 1, "{plan:?}");
                assert_eq!(found[0].2.as_bytes(), [here], "{plan:?}");
            }
        }
    }
    // Rounds that go there and back each time.
    let round = seq([at(0, 2, field(0, lit(b"ab"))), field(1, skip(1))]);
    let plan = one(0, seq([lit(b"ab"), decode(xor(0x20), many(round))]));
    let found = fields(&plan, INPUT);
    let ones: Vec<&str> = (found.iter()).map(|(_, _, bytes)| bytes.as_str()).collect();
    assert_eq!(ones, ["ab", "c", "ab", "d", "ab", "e", "ab", "f"]);
}

#[test]
fn streams_decoded_in_another_stream_are_read_from_everywhere() {
    // From inside `cdef`, a stream is decoded from the input; once back,
    // both are read.
    let more = at(0, 2, decode(xor(0x20), field(0, lit(b"AB"))));
    let body = seq([
        lit(b"cd"),
        more,
        at(13, 14, field(1, lit(b"B"))),
        at(8, 9, field(1, lit(b"d"))),
        lit(b"ef"),
    ]);
    let plan = one(0, seq([lit(b"ab"), decode(xor(0x20), body)]));
    assert_eq!(
        fields(&plan, INPUT),
        [told(0, 12, "AB"), told(1, 13, "B"), told(1, 8, "d")]
    );
    // A key that stands in a third stream, and a rule that gives an
    // address of it back.
    let gives = Rule {
        gives: vec![Num::Pos],
        ..rules(vec![(0, 0, decode(xor(0x20), set_aside()))]).rules[0].clone()
    };
    let key = |pos: Num| Decoder::XorAt { pos, len: num(1) };
    let mut plan = rules(vec![
        (
            0,
            1,
            seq([
                sub(2, call_into(1, [], [Some(0)])),
                decode(key(num(7)), field(1, skip(Num::Left))),
                at(7, 8, field(1, skip(1))),
                check(slot(0).is(2)),
            ]),
        ),
        (0, 0, seq([])),
    ]);
    plan.rules[1] = gives;
    assert_eq!(
        fields(&plan, INPUT),
        [
            told(0, 7, "AB"),
            told(1, 10, "\u{2}\u{5}\u{4}\u{7}"),
            told(1, 7, "A")
        ]
    );
}

fn set_aside() -> Op {
    field(0, skip(Num::Left))
}

#[test]
fn a_rule_that_goes_from_stream_to_stream_for_ever_is_an_error_in_both() {
    let body = seq([
        lit(b"ab"),
        also(decode(xor(0x20), skip(Num::Left))),
        call(1, []),
    ]);
    let plan = rules(vec![
        (0, 0, body),
        (0, 0, at(7, 11, call(2, []))),
        (0, 0, at(0, 6, call(1, []))),
    ]);
    assert_eq!(same(&plan, INPUT), Err(Error::TooDeep));
    // The same, with a stream more at each level: the steps or the bytes
    // that streams may hold end it, or its depth.
    let body = decode(xor(0x20), at(0, 6, call(0, [])));
    assert_eq!(same(&one(0, body), INPUT), Err(Error::TooDeep));
}

#[test]
fn only_what_may_leave_its_stream_has_code_for_it() {
    let placed = || at(0, 1, field(0, skip(1)));
    let plain = seq([lit(b"ab"), placed(), skip(Num::Left)]);
    let alone = rules(vec![(0, 0, plain.clone()), (0, 0, lit(b"x"))]);
    let decoding = rules(vec![
        (0, 0, plain),
        (0, 0, lit(b"x")),
        (0, 0, decode(xor(1), skip(Num::Left))),
    ]);
    let (ours, theirs) = (ir(&alone).unwrap(), ir(&decoding).unwrap());
    // A plan that decodes nothing asks nothing of the host, and its code
    // is what it was before a place could be in another stream.
    let calls = |text: &str| text.matches("call_indirect").count();
    assert_eq!(calls(&ours[0].1), 0, "{}", ours[0].1);
    assert_eq!(calls(&theirs[0].1), 1, "{}", theirs[0].1);
    // The code is another one, so its key is: neither is ever taken for
    // the other. That of a rule without a place is one and the same.
    assert_ne!(ours[0].0, theirs[0].0);
    assert_eq!(ours[1], theirs[1]);
    // What a unit is kept as follows its key, on disk too.
    let dir = store::Dir::new();
    let first = dir.units();
    first.compile(&alone).unwrap();
    assert_eq!((first.counts().compiled, first.counts().taken), (2, 0));
    let second = dir.units();
    let program = second.compile(&decoding).unwrap();
    assert_eq!((second.counts().compiled, second.counts().taken), (2, 1));
    agree(&decoding, &program, b"abc", &|| "from the store".into());
    let third = dir.units();
    let (one, two) = (
        third.compile(&alone).unwrap(),
        third.compile(&decoding).unwrap(),
    );
    assert_eq!((third.counts().compiled, third.counts().taken), (0, 4));
    agree(&alone, &one, b"abc", &|| "from the store".into());
    agree(&decoding, &two, b"abc", &|| "from the store".into());
    // What the host is asked for a place is no way to decode bytes.
    let kinds = [
        emit::decoding::XOR,
        emit::decoding::KEY,
        emit::decoding::KEY_AT,
        emit::decoding::ROTATE,
        emit::decoding::CODEC,
        emit::decoding::FUNCTION,
    ];
    assert!(!kinds.contains(&emit::decoding::VIEW));
}

#[test]
fn a_plan_in_tiers_reads_across_streams_whichever_engine_runs() {
    let body = seq([at(0, 2, field(0, lit(b"ab"))), field(1, skip(Num::Left))]);
    let plan = one(0, seq([lit(b"ab"), decode(xor(0x20), body)]));
    let expected = run(&plan, INPUT);
    assert_eq!(expected.as_ref().unwrap().as_ref().unwrap().spans.len(), 2);
    let tiered = Tiered::new(plan, Arc::new(Units::new())).unwrap();
    assert_eq!(tiered.run(INPUT), expected);
    tiered.expect(u64::MAX);
    assert_eq!(tiered.run(INPUT), expected);
    assert!(tiered.compiled());
}

/// Draws plans that decode and go from stream to stream. Most places are
/// addresses kept where the run was before, in whatever stream that was,
/// or numbers near the addresses the first streams have; some are any.
struct Far<'a> {
    draw: Draw<'a>,
    /// The first address after the input.
    after: i64,
}

/// The slots of a rule of [`Far`]: two addresses of one stream, two of
/// another, and one more for what the leaves keep.
const KEPT: usize = 5;

impl Far<'_> {
    fn place(&mut self) -> (Num, Num) {
        let rng = &mut *self.draw.rng;
        let pair = 2 * rng.below(2);
        match rng.below(8) {
            // Where the run was, up to the end of what it read there.
            0..=3 => (slot(pair), slot(pair + 1)),
            4 => (slot(pair) + 1, slot(pair + 1)),
            // The input, whatever is being read.
            5 => (num(0), num(self.after - 1)),
            // The streams that come first.
            6 => {
                let from = self.after + rng.below(12) as i64;
                (num(from), num(from + rng.below(4) as i64))
            }
            // Two addresses that may be of two streams, or of none.
            _ => (
                slot(2 * rng.below(2)) - 1,
                slot(2 * rng.below(2) + 1) + rng.below(3) as i64,
            ),
        }
    }

    fn op(&mut self, budget: usize) -> Op {
        if budget == 0 || self.draw.rng.one_in(6) {
            return match self.draw.rng.below(3) {
                0 => self.keeping(),
                1 => field(self.draw.rng.below(3) as u32, skip(Num::Left)),
                _ => self.draw.leaf(),
            };
        }
        let inner = budget - 1;
        match self.draw.rng.below(15) {
            0..=2 => {
                let several = 1 + self.draw.rng.below(3);
                Op::Seq((0..several).map(|_| self.op(inner)).collect())
            }
            3 => choice([self.op(inner), self.op(inner)]),
            4..=7 => {
                // Most often a field says what was read there.
                let (pos, end) = self.place();
                let read = field(self.draw.rng.below(3) as u32, skip(Num::Left));
                match self.draw.rng.below(3) {
                    0 => at(pos, end, self.op(inner)),
                    1 => at(pos, end, read),
                    _ => at(pos, end, seq([also(read), self.op(inner)])),
                }
            }
            8..=10 => {
                let decoder = match self.draw.rng.below(5) {
                    0 | 1 => xor(self.draw.rng.below(2) as i64),
                    2 => Decoder::Rotate(num(8)),
                    3 => Decoder::XorAt {
                        pos: self.place().0,
                        len: num(1),
                    },
                    _ => Decoder::Codec(Codec::Hex),
                };
                let body = seq([self.keeping(), self.op(inner), skip(Num::Left)]);
                let field = self.draw.rng.below(3) as u32;
                decode(
                    decoder,
                    Op::Field {
                        field,
                        body: Box::new(body),
                    },
                )
            }
            11 => {
                let body = self.op(inner);
                match self.draw.rng.below(4) {
                    0 => ahead(body),
                    1 => not(body),
                    2 => also(body),
                    _ => many(seq([body, skip(1)])),
                }
            }
            12..=13 => {
                let rule = self.draw.rng.below(self.draw.params.len());
                let args = (0..self.draw.params[rule]).map(|_| slot(self.draw.rng.below(4)));
                let args: Vec<Num> = args.collect();
                call(rule, args)
            }
            _ => field(self.draw.rng.below(3) as u32, self.op(inner)),
        }
    }

    /// Keeps where the run is and where its view ends.
    fn keeping(&mut self) -> Op {
        let pair = 2 * self.draw.rng.below(2);
        seq([set(pair, Num::Pos), set(pair + 1, Num::Pos + Num::Left)])
    }
}

/// A plan that goes from stream to stream, over inputs of `len` bytes.
fn drawn_far(rng: &mut Rng, len: usize) -> Plan {
    let count = 1 + rng.below(3);
    // Every rule but the first is handed addresses.
    let params: Vec<usize> = (0..count)
        .map(|rule| if rule == 0 { 0 } else { 4 })
        .collect();
    let body = |rng: &mut Rng| {
        let mut far = Far {
            draw: Draw {
                rng,
                params: params.clone(),
                gives: vec![0; count],
                slots: KEPT,
            },
            after: len as i64 + 1,
        };
        seq([far.keeping(), far.op(5)])
    };
    let list = (0..count).map(|rule| (params[rule], KEPT, body(rng)));
    rules(list.collect())
}

/// Whether a field was found from inside a stream in one that comes before
/// it, which is what only a place reads.
fn crossed(parsed: &Parsed, len: usize) -> bool {
    let stream = |address: u64| match address <= len as u64 {
        true => 0,
        false => parsed.streams.partition_point(|one| one.start <= address),
    };
    let mut open: Vec<(usize, usize)> = Vec::new();
    for (index, span) in parsed.spans.iter().enumerate() {
        while open.pop_if(|(end, _)| *end <= index).is_some() {}
        let own = stream(span.start);
        if open.last().is_some_and(|(_, held)| own < *held) {
            return true;
        }
        open.push((index + 1 + span.inside as usize, own));
    }
    false
}

#[test]
fn plans_drawn_to_go_from_stream_to_stream_agree() {
    let cases = cases_to_draw(3_000);
    let mut rng = Rng(0x6f75_7473_6964);
    let (mut matched, mut failed, mut errors, mut far) = (0, 0, 0, 0);
    let units = Units::new();
    for case in 0..cases {
        if case % 500 == 0 {
            units.clear();
        }
        let len = rng.pick(&[0, 1, 2, 3, 4, 6, 8, 17]);
        let plan = drawn_far(&mut rng, len);
        assert_eq!(plan.check(), Ok(()), "case {case}: {plan:?}");
        let program = units.compile(&plan).unwrap();
        for _ in 0..4 {
            let input: Vec<u8> = (0..len).map(|_| rng.pick(ALPHABET)).collect();
            agree_at_the_bound(&plan, &program, &input, &|| {
                format!("case {case}, input {input:?}\n{plan:?}")
            });
            match run(&plan, &input) {
                Ok(Some(parsed)) => {
                    matched += 1;
                    far += usize::from(crossed(&parsed, len));
                }
                Ok(None) => failed += 1,
                Err(_) => errors += 1,
            }
        }
    }
    // The draw is worth something only if all of it comes up: one run that
    // matches in twenty goes from a stream back to one before it.
    let share = |count: usize| count * 100 / (cases * 4);
    assert!(
        share(matched) >= 20 && share(failed) >= 20 && errors > 0 && far * 20 >= matched,
        "{matched} {failed} {errors} {far}"
    );
}
