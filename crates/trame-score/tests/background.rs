//! What a description determines against the background of the files: bytes
//! that are drawn each alone, by the law that suits these files.

use trame_cli::{Engine, Parser};
use trame_core::model::Library;
use trame_score::evidence::without;
use trame_score::{
    Background, Files, Score, Structure, null, score, score_parser, score_where_read,
};
use trame_testing::lowering::library;

/// The score of a description on files that are all seen.
#[track_caller]
fn scored(library: &Library, files: &[Vec<u8>]) -> Score {
    let seen: Vec<&[u8]> = files.iter().map(|file| &file[..]).collect();
    let files = Files {
        seen: &seen,
        held: &[],
    };
    score(library, &files).unwrap_or_else(|why| panic!("{why}"))
}

/// The same, over the files that it reads: how many these are is paid.
fn read_by(library: &Library, files: &[Vec<u8>]) -> Score {
    let seen: Vec<&[u8]> = files.iter().map(|file| &file[..]).collect();
    let files = Files {
        seen: &seen,
        held: &[],
    };
    score_where_read(library, &files).expect("a rule").score
}

#[track_caller]
fn close(one: f64, other: f64) {
    let near = (one - other).abs() <= 1e-9 * one.abs().max(other.abs()).max(1.0);
    assert!(near, "{one} and {other}");
}

/// Bytes drawn one after the other from a generator of 64 bits.
struct Drawn(u64);

impl Drawn {
    fn byte(&mut self) -> u8 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut word = self.0;
        word = (word ^ (word >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        word = (word ^ (word >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        (word ^ (word >> 31)) as u8
    }

    /// So many bytes, each made by this of drawn ones.
    fn bytes(&mut self, count: usize, one: impl Fn(&mut Drawn) -> u8) -> Vec<u8> {
        (0..count).map(|_| one(self)).collect()
    }
}

/// A letter from `a` to `z`.
fn letter(from: &mut Drawn) -> u8 {
    b'a' + (u32::from(from.byte()) * 26 / 256) as u8
}

/// A zero three times in four, and a small number the fourth.
fn mostly_zero(from: &mut Drawn) -> u8 {
    match from.byte() < 192 {
        true => 0,
        false => 1 + from.byte() % 15,
    }
}

const CHAIN: &str = "meta: {id: t}
seq:
  - {id: records, type: record, repeat: eos}
types:
  record:
    seq:
      - {id: len, type: u1}
      - {id: body, size: len}
";

/// The parts of the evidence are what they are said to be.
#[track_caller]
fn adds_up(structure: &Structure, described: f64) {
    let Background {
        null_bits,
        free_bits,
        determined_bits,
        regret_bits,
        evidence_bits,
    } = structure.background;
    close(null_bits - free_bits, determined_bits);
    close(
        evidence_bits,
        determined_bits - regret_bits - described - structure.which_bits,
    );
    assert!(determined_bits >= 0.0 && regret_bits >= 0.0 && free_bits >= -1e-6);
}

/// Letters that are drawn at random are letters, and nothing else: that is
/// a large evidence against bytes that are all as likely, and none against
/// the background of the files.
#[test]
fn letters_drawn_at_random_have_no_evidence_as_letters() {
    let letters = library(
        "meta: {id: t}\nseq:\n  - {id: all, type: u1, repeat: eos, valid: {min: 97, max: 122}}\n",
    );
    for (count, known) in [(1000, 476.9), (100_000, 1229.9)] {
        let file = Drawn(3).bytes(count, letter);
        let score = scored(&letters, &[file]);
        let structure = &score.structure;
        adds_up(structure, score.description_bits);
        assert!(structure.evidence_bits > 3.2 * count as f64);
        // What the estimate spares by it is large, and the same for any
        // letters: without its regret it would be evidence.
        let background = structure.background;
        println!(
            "{count} letters, {:.1}, {background:?}",
            structure.evidence_bits
        );
        assert!(
            (background.determined_bits - known).abs() < 0.1,
            "{background:?}"
        );
        assert!(background.evidence_bits < 0.0, "{background:?}");
    }
}

/// Files of zeros three times in four are read as chains of records more
/// often than others are, and each length that is a small number fits: that
/// is no evidence of a chain.
#[test]
fn bytes_that_are_mostly_zero_have_no_evidence_as_a_chain() {
    let chain = library(CHAIN);
    let mut from = Drawn(5);
    let files: Vec<Vec<u8>> = (0..600).map(|_| from.bytes(40, mostly_zero)).collect();
    let score = read_by(&chain, &files);
    assert!(score.files > 150, "{}", score.files);
    adds_up(&score.structure, score.description_bits);
    let (uniform, background) = (score.structure.evidence_bits, score.structure.background);
    println!("{} files, {uniform:.1}, {background:?}", score.files);
    assert!(uniform > 3000.0, "{uniform}");
    assert!(background.evidence_bits < 0.0, "{background:?}");
}

/// Files that are chains have evidence of it as far as a length is not like
/// the other bytes. Among letters it is one of the few small numbers; among
/// bytes that are all small, nearly any of them would have fitted, and what
/// the description says of these files is little.
#[test]
fn chains_have_evidence_where_a_length_is_not_like_the_other_bytes() {
    let chain = library(CHAIN);
    let mut from = Drawn(7);
    let mut evidence = |one: fn(&mut Drawn) -> u8| {
        let mut chain_of = || {
            let mut file = Vec::new();
            while file.len() < 40 {
                let left = 39 - file.len();
                let body = (usize::from(from.byte()) % 12).min(left);
                file.push(body as u8);
                file.extend(from.bytes(body, one));
            }
            file
        };
        let files: Vec<Vec<u8>> = (0..600).map(|_| chain_of()).collect();
        let structure = scored(&chain, &files).structure;
        println!(
            "chains, {:.1}, {:?}",
            structure.evidence_bits, structure.background
        );
        (structure.evidence_bits, structure.background.evidence_bits)
    };
    let (uniform, background) = evidence(letter);
    assert!(
        uniform > 10_000.0 && background > 3000.0,
        "{uniform} {background}"
    );
    let (uniform, background) = evidence(mostly_zero);
    assert!(
        uniform > 10_000.0 && background < 0.0,
        "{uniform} {background}"
    );
}

/// A constant at one place weighs at every file as at the others, once the
/// estimate knows the files: so many bits a file, for as many files as
/// there are.
#[test]
fn a_constant_at_one_place_weighs_at_every_file() {
    let described = library(
        "meta: {id: t}\nseq:\n  - {id: magic, contents: AB01}\n  - {id: rest, size-eos: true}\n",
    );
    for one in [letter as fn(&mut Drawn) -> u8, mostly_zero, Drawn::byte] {
        let mut from = Drawn(11);
        let files: Vec<Vec<u8>> = (0..800)
            .map(|_| [&b"AB01"[..], &from.bytes(28, one)].concat())
            .collect();
        let determined = |count: usize| {
            let score = scored(&described, &files[..count]);
            adds_up(&score.structure, score.description_bits);
            let magic = &score.constructions[0];
            close(
                magic.background_bits,
                score.structure.background.determined_bits,
            );
            close(
                magic.background_bits,
                score.fields[score.fields.len() - 2]
                    .background_bits
                    .max(magic.background_bits),
            );
            magic.background_bits
        };
        let each: Vec<f64> = [200, 400, 600, 800].map(determined).to_vec();
        let more: Vec<f64> = each.windows(2).map(|two| two[1] - two[0]).collect();
        // Each letter of the constant is one byte in 32, and a few more:
        // near five bits each.
        assert!(
            more.iter()
                .all(|more| (17.0..25.0).contains(&(more / 200.0))),
            "{more:?}"
        );
        assert!((more[2] / more[1] - 1.0).abs() < 0.02, "{more:?}");
    }
}

/// One more file that is read never lowers what is determined, and what a
/// description says at a place adds what its construction is worth; the
/// regret is of the files, whatever is said of them.
#[test]
fn what_is_determined_grows_with_the_files_and_with_what_is_said() {
    // With a text, the numbers that nothing asks for are coded after the
    // others: without what is said of one, the estimate knows less of it
    // when it comes to the others, and the difference is not exact.
    grows("rest, size-eos: true", 1e-9);
    grows("texts, terminator: 0, repeat: eos", 0.25);
}

#[track_caller]
fn grows(last: &str, within: f64) {
    let described = library(&format!(
        "meta: {{id: t}}
seq:
  - {{id: kind, type: u2be, valid: {{eq: 7}}}}
  - {{id: level, type: s1, valid: {{min: -1, max: 4}}}}
  - {{id: flags, type: b4, valid: {{any-of: [1, 2, 9]}}}}
  - {{id: rest_of, type: b12, valid: {{max: 700}}}}
  - {{id: len, type: u2le, valid: {{max: 12}}}}
  - {{id: body, size: len}}
  - {{id: {last}}}
",
    ));
    let mut from = Drawn(17);
    let files: Vec<Vec<u8>> = (0..12u8)
        .map(|at| {
            let mut file = vec![
                0,
                7,
                [255, 0, 4][usize::from(at) % 3],
                0x92,
                from.byte() / 2,
                at,
                0,
            ];
            file.extend(from.bytes(usize::from(at), letter));
            file.extend(from.bytes(5, letter));
            file.extend(from.bytes(20, mostly_zero));
            file.push(0);
            file
        })
        .collect();
    let mut before = 0.0;
    for count in 1..=files.len() {
        let files = &files[..count];
        let all = scored(&described, files);
        adds_up(&all.structure, all.description_bits);
        let background = all.structure.background;
        assert!(background.determined_bits > before);
        before = background.determined_bits;
        // The null determines nothing, and has the same regret.
        let nothing = scored(&null(), files).structure.background;
        assert_eq!(nothing.determined_bits, 0.0);
        close(nothing.null_bits, background.null_bits);
        close(nothing.regret_bits, background.regret_bits);
        // Without one thing that is said, no more is determined: less by
        // what the construction is worth.
        for one in &all.constructions {
            let weaker = without(&described, &one.path, one.what).expect("it is said");
            let less = scored(&weaker, files).structure.background;
            assert!(one.background_bits > 0.0, "{one:?}");
            let more = background.determined_bits - less.determined_bits;
            let near = (more / one.background_bits - 1.0).abs();
            assert!(near < within, "{count} {more} {one:?}");
        }
        // What the fields determine and the end of the text, which is no
        // field, are all that is determined.
        let fields: f64 = all.fields.iter().map(|field| field.background_bits).sum();
        // The last byte ends a text.
        assert_eq!(all.gaps.background_bits > 0.0, last.starts_with("texts"));
        close(
            fields + all.gaps.background_bits,
            background.determined_bits,
        );
    }
}

/// The regret is over the bytes of the files that are read, and those that
/// are not read change nothing else than what saying which ones costs. In
/// another order the files have the same regret, and nearly as much is
/// determined.
#[test]
fn the_regret_is_that_of_the_files_that_are_read() {
    let chain = library(CHAIN);
    let mut from = Drawn(29);
    let files: Vec<Vec<u8>> = (0..600).map(|_| from.bytes(40, mostly_zero)).collect();
    let slices: Vec<&[u8]> = files.iter().map(|file| &file[..]).collect();
    let all = Files {
        seen: &slices,
        held: &[],
    };
    let partial = score_where_read(&chain, &all).expect("a score");
    let left_out: Vec<usize> = partial.not_read.iter().filter_map(|one| one.file).collect();
    assert!((100..500).contains(&left_out.len()), "{}", left_out.len());
    let read = files.iter().enumerate();
    let read = read.filter(|(at, _)| !left_out.contains(at));
    let mut read: Vec<Vec<u8>> = read.map(|(_, file)| file.clone()).collect();
    let alone = scored(&chain, &read).structure;
    let some = partial.score.structure;
    assert_eq!(some.background.null_bits, alone.background.null_bits);
    assert_eq!(some.background.regret_bits, alone.background.regret_bits);
    assert_eq!(
        some.background.determined_bits,
        alone.background.determined_bits
    );
    close(
        alone.background.evidence_bits - some.background.evidence_bits,
        some.which_bits,
    );
    // The regret, counted apart: the bits of the estimate, less those of
    // the bytes as often as they are found.
    let mut found = [0u64; 256];
    read.concat()
        .iter()
        .for_each(|byte| found[usize::from(*byte)] += 1);
    let count = found.iter().sum::<u64>() as f64;
    let best = found.iter().filter(|of| **of > 0);
    let best: f64 = best
        .map(|of| *of as f64 * (count / *of as f64).log2())
        .sum();
    close(
        some.background.regret_bits,
        some.background.null_bits - best,
    );
    // In three other orders.
    for by in [7, 11, 13] {
        let count = read.len();
        read = (0..count).map(|at| read[at * by % count].clone()).collect();
        let mut sorted = read.clone();
        sorted.sort();
        sorted.dedup();
        let other = scored(&chain, &read).structure.background;
        println!("{count} files, {} apart: {other:?}", sorted.len());
        close(other.null_bits, alone.background.null_bits);
        assert!((other.regret_bits - alone.background.regret_bits).abs() < 1e-6);
        let moves = other.determined_bits / alone.background.determined_bits - 1.0;
        assert!(moves.abs() < 0.05, "{moves}");
    }
}

/// Files kept out have an estimate of their own: what is said of them is
/// what is said of these files alone. Every engine gives the same.
#[test]
fn files_kept_out_are_against_their_own_background() {
    let chain = library(CHAIN);
    let mut from = Drawn(23);
    let mut file = |at: usize, one: fn(&mut Drawn) -> u8| -> Vec<u8> {
        let mut record = |body: usize| [vec![body as u8], from.bytes(body, one)].concat();
        (0..4).flat_map(|one| record((at + 3 * one) % 9)).collect()
    };
    let seen: Vec<Vec<u8>> = (0..20).map(|at| file(at, letter)).collect();
    let held: Vec<Vec<u8>> = (0..10)
        .map(|at| file(at, |from| from.byte() | 0x80))
        .collect();
    let [seen, held] =
        [&seen, &held].map(|files| -> Vec<&[u8]> { files.iter().map(|file| &file[..]).collect() });
    let files = Files {
        seen: &seen,
        held: &held,
    };
    let expected = score_where_read(&chain, &files).expect("a score").score;
    adds_up(&expected.held.structure, 0.0);
    let alone = Files {
        seen: &held,
        held: &[],
    };
    let alone = score_where_read(&chain, &alone).expect("a score").score;
    let (one, other) = (
        expected.held.structure.background,
        alone.structure.background,
    );
    assert_eq!(one.determined_bits, other.determined_bits);
    assert_eq!(one.regret_bits, other.regret_bits);
    assert_eq!(one.null_bits, other.null_bits);
    for engine in Engine::ALL {
        let parser = Parser::new(&chain, engine).expect("a parser");
        let partial = score_parser(&parser, &files).expect("a rule for everything");
        assert_eq!(partial.score.structure, expected.structure, "{engine:?}");
        assert_eq!(partial.score.held, expected.held, "{engine:?}");
    }
}

/// The estimate takes what the run takes, in its order: a number that comes
/// after a text is among the values that it may have by what the text
/// taught.
#[test]
fn a_number_after_a_text_is_known_by_the_bytes_of_the_text() {
    let described = library(
        "meta: {id: t}\nseq:\n  - {id: text, terminator: 0}\n  - {id: n, type: u1, valid: {max: 9}}\n",
    );
    let score = scored(&described, &[b"\x01\x02\x01a\0\x07".to_vec()]);
    let number = score.fields.iter().find(|field| field.path == "t/n");
    // The ten values, and twice the three small ones of the text and its
    // end, of 256 and twice five.
    close(
        number.expect("a number").background_bits,
        (266.0f64 / 18.0).log2(),
    );
}
