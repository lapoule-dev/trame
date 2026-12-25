//! `Op::At` in any stream of a run, whatever stream the run is in: compiled
//! code against the reference engine.

use super::*;
use crate::emit;

fn xor(key: i64) -> Decoder {
    Decoder::Xor(num(key))
}

fn matches(plan: &Plan, input: &[u8]) -> bool {
    same(plan, input).unwrap().is_some()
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
fn compiled_code_comes_back_from_another_stream_however_it_leaves_it() {
    // What is tried in another stream and fails, then what reads on where
    // the run was: bytes, a place, a rule that is called, a stream.
    let tried = |inside: i64, end: i64| {
        [
            decode(xor(0), fail()),
            at(inside, end, fail()),
            at(inside, end, lit(b"never")),
            at(inside, end, seq([decode(xor(0), skip(Num::Left)), fail()])),
            at(inside, end, at(inside, end, fail())),
            seq([at(inside, end, seq([])), fail()]),
            not(at(inside, end, skip(Num::Left))),
            seq([ahead(at(inside, end, skip(1))), fail()]),
        ]
    };
    let next = |here: u8, pos: i64| {
        [
            lit(&[here]),
            seq([at(pos, pos + 1, lit(&[here])), skip(1)]),
            call(1, []),
            seq([call(2, []), skip(1)]),
            sub(1, decode(xor(0), lit(&[here]))),
        ]
    };
    for (stream, (inside, end), (here, pos)) in [
        // In the stream (7..=11), reading in the input; then the reverse.
        (true, (0, 6), (b'c', 7)),
        (false, (7, 11), (b'C', 2)),
    ] {
        for tried in tried(inside, end) {
            for next in next(here, pos) {
                let body = seq([choice([tried.clone(), next]), skip(Num::Left)]);
                let body = match stream {
                    true => decode(xor(0x20), body),
                    false => seq([also(decode(xor(0x20), skip(Num::Left))), body]),
                };
                let plan = rules(vec![
                    (0, 0, seq([lit(b"ab"), body])),
                    (0, 0, lit(&[here])),
                    (0, 0, at(pos, pos + 1, lit(&[here]))),
                ]);
                assert!(matches(&plan, INPUT), "{plan:?}");
            }
        }
    }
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
