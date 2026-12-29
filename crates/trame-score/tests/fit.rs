//! A number that sizes what follows it is one of the values that fit in
//! what is left of its stream: what a chain of records determines, record
//! by record.

use trame_cli::{Engine, Parser};
use trame_core::model::{Library, Number, What};
use trame_core::prim::Kind;
use trame_score::fit::{Fit, Tail, Takes};
use trame_score::{
    Files, Leaf, NoScore, Score, free_bits_parser, leaves, score, score_parser, score_where_read,
};
use trame_testing::drawn::{Choices, drawn};
use trame_testing::lowering::library;

fn scored(library: &Library, files: &[Vec<u8>]) -> Score {
    let seen: Vec<&[u8]> = files.iter().map(|file| &file[..]).collect();
    let files = Files {
        seen: &seen,
        held: &[],
    };
    score(library, &files).expect("a score")
}

#[track_caller]
fn close(one: f64, other: f64) {
    assert!(
        (one - other).abs() <= 1e-9 * one.abs().max(1.0),
        "{one} and {other}"
    );
}

/// Records to the end of the file: a tag, a length of 16 bits that counts
/// itself, and what is left of the record.
const CHAIN: &str = "meta: {id: t}
seq:
  - {id: records, type: record, repeat: eos}
types:
  record:
    seq:
      - {id: tag, type: u1}
      - {id: len, type: u2be}
      - {id: body, size: len - 2}
";

/// So many records of [`CHAIN`], each of `3 + body` bytes.
fn chain(records: usize, body: usize) -> Vec<u8> {
    let mut file = Vec::new();
    for record in 0..records {
        file.push(record as u8);
        file.extend((body as u16 + 2).to_be_bytes());
        file.extend((0..body).map(|at| (7 * at + record) as u8));
    }
    file
}

/// The free bits of the leaves of a field, in the order of the file.
fn free_of(leaves: &[Leaf], path: &str) -> Vec<f64> {
    let its = leaves.iter().filter(|leaf| leaf.path == path);
    its.map(|leaf| leaf.free_bits).collect()
}

#[test]
fn the_lengths_of_a_chain_are_determined_record_by_record() {
    let description = library(CHAIN);
    let mut before = 0.0;
    for records in [6, 12, 24] {
        let file = chain(records, 28);
        assert_eq!(file.len(), 31 * records);
        // After the length of a record, `left` bytes: the body is all of
        // them, or leaves three at least for the next record.
        let lengths = (0..records).map(|record| {
            let left = 31 * (records - record) - 3;
            (left as f64 - 1.0).log2()
        });
        let lengths: Vec<f64> = lengths.collect();
        let found = leaves(&description, &file).expect("leaves");
        let free = free_of(&found, "t::record/len");
        assert_eq!(free.len(), records);
        for (free, expected) in free.iter().zip(&lengths) {
            close(*free, *expected);
        }
        // The last length is one of 27: 28 bytes, or 25 at most.
        close(free[records - 1], 27f64.log2());
        let score = scored(&description, &[file]);
        let determined: f64 = lengths.iter().map(|free| 16.0 - free).sum();
        close(score.structure.determined_bits, determined);
        let length = score
            .fields
            .iter()
            .find(|field| field.path == "t::record/len");
        let length = length.expect("the field");
        assert_eq!(length.found, records as u64);
        close(length.determined_bits, determined);
        // Each record adds what its length determines: more than seven
        // bits, and more as less is left after it.
        assert!(determined > before, "{determined}");
        assert!(determined / records as f64 > 7.4, "{determined}");
        before = determined;
    }
    // The records of one file count as those of several: 24 in one file,
    // and 6 in each of four.
    let one = scored(&description, &[chain(24, 28)]);
    let four = scored(&description, &vec![chain(6, 28); 4]);
    assert!(one.structure.determined_bits > 24.0 * 7.4);
    assert!(four.structure.determined_bits > one.structure.determined_bits);
}

#[test]
fn a_length_that_every_value_fits_determines_nothing() {
    let description = library(
        "meta: {id: t}
seq:
  - {id: records, type: record, repeat: eos}
types:
  record:
    seq:
      - {id: len, type: u1}
      - {id: body, size: len}
",
    );
    let record = |body: usize| [vec![body as u8], vec![0x55; body]].concat();
    let file = [record(200), record(200), record(200), record(200)].concat();
    assert_eq!(file.len(), 804);
    let found = leaves(&description, &file).expect("leaves");
    // 803, 602 and 401 bytes are left: every value of a byte fits. Then
    // 200: the body is all of them or fewer, 201 values.
    let free = free_of(&found, "t::record/len");
    assert_eq!(free[..3], [8.0, 8.0, 8.0]);
    close(free[3], 201f64.log2());
    let score = scored(&description, &[file]);
    close(score.structure.determined_bits, 8.0 - 201f64.log2());
}

#[test]
fn a_length_that_has_to_fill_the_file_is_given() {
    let description = library(
        "meta: {id: t}
seq:
  - {id: len, type: u2le}
  - {id: body, size: len}
",
    );
    let file = [&[5, 0][..], b"abcde"].concat();
    let score = scored(&description, std::slice::from_ref(&file));
    assert_eq!(score.structure.free_bits, 40.0);
    assert_eq!(score.structure.determined_bits, 16.0);
    // A length that does not fill the file leaves it impossible: it is
    // not paid as a length that is cheap.
    let short = [&[4, 0][..], b"abcde"].concat();
    let seen: [&[u8]; 2] = [&file, &short];
    let files = Files {
        seen: &seen,
        held: &[],
    };
    let why = score_of(&description, &files).expect_err("no score");
    assert_eq!(why.impossible().and_then(|why| why.file), Some(1));
}

fn score_of(library: &Library, files: &Files) -> Result<Score, NoScore> {
    score(library, files)
}

#[test]
fn a_count_is_one_of_those_whose_elements_fit() {
    let description = library(
        "meta: {id: t}
seq:
  - {id: n, type: u1}
  - {id: items, type: u2le, repeat: expr, repeat-expr: n}
  - {id: rest, size-eos: true}
",
    );
    let file = [&[2][..], b"abcd", b"xyz"].concat();
    let found = leaves(&description, &file).expect("leaves");
    // Seven bytes are left: three numbers of two bytes at most, or none.
    assert_eq!(free_of(&found, "t/n"), [2.0]);
    let score = scored(&description, &[file]);
    assert_eq!(score.structure.determined_bits, 6.0);
    // With nothing after them, the numbers fill the file: the count is
    // given.
    let description = library(
        "meta: {id: t}
seq:
  - {id: n, type: u1}
  - {id: items, type: u2le, repeat: expr, repeat-expr: n}
",
    );
    let score = scored(&description, &[[&[2][..], b"abcd"].concat()]);
    assert_eq!(score.structure.determined_bits, 8.0);
}

/// A length in bytes of their own fits in them, whatever follows them.
const BLOCK: &str = "meta: {id: t}
seq:
  - {id: n, type: u1}
  - {id: block, type: inner, size: n}
  - {id: rest, size-eos: true}
types:
  inner:
    seq:
      - {id: len, type: u1}
      - {id: body, size: len}
";

#[test]
fn in_bytes_of_its_own_a_length_fits_in_them() {
    let description = library(BLOCK);
    let file = [&[5, 2][..], b"ab", b"..", b"xyz"].concat();
    let found = leaves(&description, &file).expect("leaves");
    // Eight bytes follow the size of the block: nine values. Four follow
    // the length in the block: five values, and what the body leaves of
    // the block is paid as bytes.
    close(free_of(&found, "t/n")[0], 9f64.log2());
    close(free_of(&found, "t::inner/len")[0], 5f64.log2());
    let score = scored(&description, &[file]);
    close(
        score.structure.free_bits,
        9f64.log2() + 5f64.log2() + 8.0 * 7.0,
    );
}

/// The sum, over the files of each length up to `longest` that a
/// description reads, of `2^-free`. The files are all those of the bytes
/// below `bytes`: the description reads no file with another byte.
fn shares(library: &Library, bytes: u32, longest: usize) -> Vec<f64> {
    let parser = Parser::new(library, Engine::Reference).expect("a parser");
    let mut shares = Vec::new();
    for length in 1..=longest {
        let count = bytes.pow(length as u32);
        let file = |mut number: u32| {
            let mut file = vec![0u8; length];
            for byte in file.iter_mut() {
                *byte = (number % bytes) as u8;
                number /= bytes;
            }
            file
        };
        let files: Vec<Vec<u8>> = (0..count).map(file).collect();
        let files: Vec<&[u8]> = files.iter().map(|file| &file[..]).collect();
        let free = free_bits_parser(&parser, &files).expect("a rule for everything");
        shares.push(free.iter().flatten().map(|free| (-free).exp2()).sum());
    }
    shares
}

#[test]
fn the_files_that_a_length_fits_share_one_at_most() {
    // Every file of two bytes at most: 256 and 65 536.
    let all = |source: &str| shares(&library(source), 256, 2);
    let chain = "meta: {id: t}
seq:
  - {id: records, type: record, repeat: eos}
types:
  record:
    seq:
      - {id: len, type: u1}
      - {id: body, size: len}
";
    // A chain is read one way only, and every length that is counted ends
    // a file that is read: the files share one exactly.
    for share in all(chain) {
        close(share, 1.0);
    }
    let filled = "meta: {id: t}
seq:
  - {id: len, type: u1}
  - {id: body, size: len}
";
    for share in all(filled) {
        close(share, 1.0);
    }
    let counted = "meta: {id: t}
seq:
  - {id: n, type: u1}
  - {id: items, type: u1, repeat: expr, repeat-expr: n}
  - {id: rest, size-eos: true}
";
    for share in all(counted) {
        close(share, 1.0);
    }
    for share in all(BLOCK) {
        assert!(share <= 1.0 + 1e-9, "{share}");
    }
}

/// A count below nothing is one of no element, which the run reads: it is
/// one of the values that may come.
#[test]
fn the_files_that_a_count_below_nothing_reads_share_one_at_most() {
    let all = |fields: &str| shares(&library(&format!("meta: {{id: t}}\n{fields}")), 256, 2);
    let rest = "  - {id: rest, size-eos: true}\n";
    let signed = "seq:
  - {id: n, type: s1}
  - {id: items, type: u1, repeat: expr, repeat-expr: n}
";
    let less = "seq:
  - {id: n, type: u1}
  - {id: items, type: one, repeat: expr, repeat-expr: n - 3}
";
    let one = "types:\n  one:\n    seq:\n      - {id: v, type: u1}\n";
    // Every value that is counted reads some file: they share one exactly.
    for fields in [
        format!("{signed}{rest}"),
        format!("{less}{rest}{one}"),
        signed.into(),
        format!(
            "seq:\n  - {{id: records, type: record, repeat: eos}}\ntypes:\n  record:\n{}",
            {
                let inside = signed.replace("\n  ", "\n      ");
                inside.replacen("seq:", "    seq:", 1)
            }
        ),
    ] {
        for share in all(&fields) {
            close(share, 1.0);
        }
    }
}

/// A run keeps 64 bits of a size: where a product leaves the same there for
/// two values, both are read, and neither is told by the other.
#[test]
fn the_files_that_a_product_that_wraps_reads_share_one_at_most() {
    let of = |number: &str, sized: &str| {
        let rest = "  - {id: rest, size-eos: true}";
        library(&format!(
            "meta: {{id: t}}\nseq:\n  - {{id: n, type: {number}}}\n  - {{id: body, {sized}}}\n{rest}\n"
        ))
    };
    let sizes = [
        "size: n * 0x8000000000000000 * 2",
        "type: u1, repeat: expr, repeat-expr: n * 0x100000000 * 0x100000000",
    ];
    for sized in sizes {
        for share in shares(&of("u1", sized), 256, 2) {
            close(share, 1.0);
        }
    }
    // Of eight bytes: the values that give a size of nothing, and one byte
    // after them.
    let files = [
        0u64,
        1,
        1 << 61,
        1 << 62,
        1 << 63,
        3 << 62,
        u64::MAX,
        u64::MAX - 7,
        8,
        9,
    ];
    let files = files.map(|n| [&n.to_le_bytes()[..], b"a"].concat());
    let files: Vec<&[u8]> = files.iter().map(|file| &file[..]).collect();
    let share = |sized: &str| {
        let library = of("u8le", sized);
        let parser = Parser::new(&library, Engine::Reference).expect("a parser");
        let free = free_bits_parser(&parser, &files).expect("a rule for everything");
        let free: Vec<f64> = free.into_iter().flatten().collect();
        (
            free.len(),
            free.iter().map(|free| (-free).exp2()).sum::<f64>(),
        )
    };
    let count = |of: &str| format!("type: u1, repeat: expr, repeat-expr: {of}");
    for by in ["n * 2", "n * 4", "n * 8"] {
        for sized in [format!("size: {by}"), count(by)] {
            let (read, share) = share(&sized);
            assert!(
                read > 1 && share <= 1.0,
                "{sized}: {read} files share {share}"
            );
        }
    }
    // The number itself, and less a constant: no two values give one size,
    // and the number is one of the two that fit, or of those and of the
    // eight that are no element.
    let byte = 0.5f64.powi(8);
    for (sized, read, each) in [
        ("size: n".to_string(), 2, byte / 2.0),
        (count("n"), 2, byte / 2.0),
        ("size: n - 8".to_string(), 2, byte / 2.0),
        (count("n - 8"), 4, byte / 10.0),
    ] {
        let (found, share) = share(&sized);
        assert_eq!(found, read, "{sized}");
        close(share, each * f64::from(read as u32));
    }
}

/// A description that reads any bytes at all, as records whose count is
/// always below nothing: it determines nothing of them.
#[test]
fn records_that_any_bytes_are_have_no_evidence() {
    let description = library(
        "meta: {id: t}
seq:
  - {id: records, type: record, repeat: eos}
types:
  record:
    seq:
      - {id: n, type: u1}
      - {id: items, type: u1, repeat: expr, repeat-expr: n - 255}
",
    );
    let mut state = 1u32;
    let bytes = std::iter::repeat_with(|| {
        state = state.wrapping_mul(0x0019_660d).wrapping_add(0x3c6e_f35f);
        (state >> 24) as u8
    });
    let file: Vec<u8> = bytes.take(1000).collect();
    let score = scored(&description, &[file]);
    assert_eq!(score.structure.determined_bits, 0.0);
    assert_eq!(score.structure.evidence_bits, -score.description_bits);
}

/// A chain whose bodies are zeros: it reads no file with a byte above the
/// length of the file, so that the files of six values are all those it
/// reads of five bytes at most.
const ZEROS: &str = "meta: {id: t}
seq:
  - {id: records, type: record, repeat: eos}
types:
  record:
    seq:
      - {id: len, type: u1}
      - {id: body, type: zeros, size: len}
  zeros:
    seq:
      - {id: zero, contents: [0], repeat: eos}
";

#[test]
fn the_chains_of_a_few_bytes_share_one_exactly() {
    let shares = shares(&library(ZEROS), 6, 5);
    assert_eq!(shares.len(), 5);
    for share in shares {
        close(share, 1.0);
    }
}

#[test]
fn a_length_that_is_not_seen_to_size_costs_its_width() {
    // The same files, read by a size that is no sum of the length and a
    // constant: nothing is counted, and the length is any value.
    let unseen = CHAIN.replace("len - 2", "(len & 0xffff) - 2");
    let files = vec![chain(6, 28), chain(12, 28)];
    let seen = scored(&library(CHAIN), &files);
    let unseen = scored(&library(&unseen), &files);
    assert_eq!(unseen.structure.determined_bits, 0.0);
    assert!(seen.structure.determined_bits > 18.0 * 7.4);
    // The code that learns pays the lengths the same.
    assert_eq!(seen.data_bits, unseen.data_bits);
    assert_eq!(seen.null_bits, unseen.null_bits);
}

#[test]
fn a_length_that_fits_and_is_allowed_is_one_of_those_that_are_both() {
    let ranged = CHAIN.replace(
        "{id: len, type: u2be}",
        "{id: len, type: u2be, valid: {min: 20}}",
    );
    let description = library(&ranged);
    let file = chain(2, 28);
    let found = leaves(&description, &file).expect("leaves");
    // 59 bytes are left: a body of 18 to 56 bytes, or of 59. Then 28: a
    // body of 18 to 25 bytes, or of 28.
    let free = free_of(&found, "t::record/len");
    close(free[0], 40f64.log2());
    close(free[1], 9f64.log2());
    // What the `valid` determines is counted against the values that fit,
    // not against those of the width.
    let score = scored(&description, &[file]);
    let valid = score.constructions.iter().find(|said| said.what == "valid");
    let valid = valid.expect("the valid");
    close(
        valid.determined_bits,
        58f64.log2() + 27f64.log2() - 40f64.log2() - 9f64.log2(),
    );
}

#[test]
fn every_engine_gives_the_same_lengths() {
    let description = library(CHAIN);
    let files = [chain(3, 28), chain(1, 0), chain(7, 5)];
    let seen: Vec<&[u8]> = files.iter().map(|file| &file[..]).collect();
    let files = Files {
        seen: &seen,
        held: &seen[..1],
    };
    let expected = score_where_read(&description, &files).unwrap().score;
    assert_eq!(expected.fields, score(&description, &files).unwrap().fields);
    for engine in Engine::ALL {
        let parser = Parser::new(&description, engine).expect("a parser");
        let partial = score_parser(&parser, &files).expect("a rule for everything");
        assert_eq!(partial.score, expected, "{engine:?}");
    }
}

/// A chain drawn at random: what a record holds beside its length, how
/// wide the length is, and what it counts.
fn drawn_chain(choices: &mut Choices) -> (String, usize) {
    let width = choices.pick(&[1usize, 2]);
    let before = choices.below(3);
    let less = choices.below(3).min(width + before);
    let ty = ["", "u1", "u2le"][width];
    let tags: String = (0..before)
        .map(|at| format!("      - {{id: tag{at}, type: u1}}\n"))
        .collect();
    let source = format!(
        "meta: {{id: t}}
seq:
  - {{id: records, type: record, repeat: eos}}
types:
  record:
    seq:
{tags}      - {{id: len, type: {ty}}}
      - {{id: body, size: len - {less}}}
"
    );
    (source, before + width)
}

#[test]
fn drawn_chains_determine_more_with_each_record() {
    drawn(24, 16, |choices| {
        let (source, head) = drawn_chain(choices);
        let description = library(&source);
        let less: usize = source
            .rsplit("len - ")
            .next()
            .and_then(|rest| rest.trim().trim_end_matches('}').parse().ok())
            .expect("what the length counts");
        let width = if source.contains("u2le") { 2 } else { 1 };
        let record = |body: usize| {
            let mut record = vec![0xa5; head - width];
            let length = (body + less) as u16;
            record.extend(&length.to_le_bytes()[..width]);
            record.extend(vec![0x11; body]);
            record
        };
        let bodies: Vec<usize> = (0..2 + choices.below(4))
            .map(|_| choices.below(20))
            .collect();
        let mut file = Vec::new();
        let mut before = -1.0;
        for body in bodies {
            // A record in front of the others: what was determined stays,
            // and its own length adds to it.
            file = [record(body), file].concat();
            let score = scored(&description, std::slice::from_ref(&file));
            assert!(
                score.structure.determined_bits > before,
                "{source}: {} after {before}",
                score.structure.determined_bits
            );
            assert!(score.structure.free_bits >= 0.0);
            before = score.structure.determined_bits;
        }
    });
}

#[test]
fn what_a_length_leaves_free_is_told_without_a_description() {
    // Two bytes that count themselves and the body, in records of a tag and
    // that: what the search has is where each stands.
    let file = chain(5, 11);
    let found = leaves(&library(CHAIN), &file).expect("leaves");
    let told = Fit::sizes(16, false, (1, -2), 1).expect("a size");
    for leaf in found.iter().filter(|leaf| leaf.path == "t::record/len") {
        let left = file.len() as u64 - leaf.end;
        close(told.free_bits(left, Tail::Rounds(3)), leaf.free_bits);
    }
    // With other fields of the sequence around what is sized.
    let description = library(
        "meta: {id: t}
seq:
  - {id: n, type: u1}
  - {id: skip, type: u2le}
  - {id: items, type: u4le, repeat: expr, repeat-expr: n}
  - {id: rest, size-eos: true}
",
    );
    let file = [&[1][..], b"ab", b"abcd", b"xyzxyz"].concat();
    let found = leaves(&description, &file).expect("leaves");
    let told = Fit::sizes(8, false, (1, 0), 4).expect("a count");
    let told = told.around(Takes::exactly(2), Takes::UNKNOWN);
    // Ten bytes for the items: none, one or two.
    close(told.free_bits(12, Tail::Nothing), 3f64.log2());
    assert_eq!(free_of(&found, "t/n"), [3f64.log2()]);
    // Every value of its width where all fit, and no size that is less when
    // the number is more.
    assert_eq!(told.free_bits(5000, Tail::Any), 8.0);
    assert!(Fit::sizes(8, false, (-1, 9), 1).is_none());
    assert!(Fit::sizes(0, false, (1, 0), 1).is_none());
}

/// How many bytes the fields around what a number sizes take is counted by
/// what they may take, and no less: a value that is left out would be read
/// all the same.
#[test]
fn what_other_fields_may_take_is_left_to_them() {
    let sized = "  - {id: n, type: u1}\n  - {id: body, size: n}\n";
    let rest = "  - {id: rest, size-eos: true}\n";
    let sub = "types:\n  sub:\n    seq:\n      - {id: x, type: u1}\n";
    let cases = [
        // One that is there for some files only: at least nothing.
        (
            format!("{sized}  - {{id: x, type: u1, if: n > 1}}\n{rest}"),
            "",
        ),
        (format!("{sized}  - {{id: x, type: u1, if: n > 1}}\n"), ""),
        // Bits that share a byte: at least nothing, each.
        (
            format!("{sized}  - {{id: a, type: b4}}\n  - {{id: b, type: b4}}\n{rest}"),
            "",
        ),
        (
            format!("{sized}  - {{id: a, type: b4}}\n  - {{id: b, type: b4}}\n"),
            "",
        ),
        // A structure whose size is told by what it reads.
        (
            format!("{sized}  - {{id: s, type: sub}}\n"),
            "      - {id: y, type: u1, if: x > 9}\n",
        ),
        (
            format!("{sized}  - {{id: s, type: sub}}\n"),
            "      - {id: y, type: b4}\n      - {id: z, type: b4}\n",
        ),
        // Elements until one of them says so: any number of them.
        (
            format!("{sized}  - {{id: all, type: u1, repeat: until, repeat-until: _ > 9}}\n"),
            "",
        ),
        (
            format!("{sized}  - {{id: all, type: sub, repeat: eos}}\n"),
            "",
        ),
        // As many as a field says, and so many.
        (
            format!("{sized}  - {{id: all, type: u1, repeat: expr, repeat-expr: n}}\n"),
            "",
        ),
        (
            format!("{sized}  - {{id: all, type: u1, repeat: expr, repeat-expr: 1}}\n"),
            "",
        ),
    ];
    for (fields, more) in cases {
        let types = match more.is_empty() && !fields.contains("sub") {
            true => "",
            false => sub,
        };
        let library = library(&format!("meta: {{id: t}}\nseq:\n{fields}{types}{more}"));
        for share in shares(&library, 256, 2)
            .into_iter()
            .chain(shares(&library, 12, 4))
        {
            assert!(share <= 1.0 + 1e-9, "{fields}: {share}");
        }
    }
}

/// Files with no structure, of a hundred bytes and more, as chains of
/// records: some are chains by chance, and each length gives what it is
/// worth among those that fit, counted here apart, and not a bit more.
/// Chosen among all the files, those are no evidence.
#[test]
fn files_with_no_structure_that_are_chains_by_chance_have_what_chance_gives() {
    let description = library(
        "meta: {id: t}
seq:
  - {id: records, type: record, repeat: eos}
types:
  record:
    seq:
      - {id: len, type: u1}
      - {id: body, size: len}
",
    );
    let parser = Parser::new(&description, Engine::Reference).expect("a parser");
    // A step of a generator of 64 bits, whose top byte is taken.
    let mut state = 7u64;
    let mut random = || {
        state = state
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        (state >> 56) as u8
    };
    let files: Vec<Vec<u8>> = (0..40_000)
        .map(|at| (0..100 + at % 200).map(|_| random()).collect())
        .collect();
    let slices: Vec<&[u8]> = files.iter().map(|file| &file[..]).collect();
    let free = free_bits_parser(&parser, &slices).expect("a rule for everything");
    // What the lengths of a chain determine: none that is more than what is
    // left, and any other, since a record may take one byte.
    let lengths = |file: &[u8]| {
        let (mut at, mut determined) = (0, 0.0);
        while at < file.len() {
            let left = file.len() - at - 1;
            determined += 8.0 - (left.min(255) as f64 + 1.0).log2();
            at += 1 + usize::from(file[at]);
        }
        (at == file.len()).then_some(determined)
    };
    let mut read = Vec::new();
    for (free, file) in free.iter().zip(&files) {
        let determined = lengths(file);
        assert_eq!(free.is_some(), determined.is_some());
        if let (Some(free), Some(determined)) = (free, determined) {
            close(8.0 * file.len() as f64 - free, determined);
            read.push(determined);
        }
    }
    // One in about 129 falls on the end.
    assert!((200..450).contains(&read.len()), "{}", read.len());
    // The bound: `2^determined` over all the files, nothing for one that is
    // not read, is one at most in the mean.
    let mean = read.iter().map(|determined| determined.exp2()).sum::<f64>() / files.len() as f64;
    assert!(mean < 1.0, "{mean}");
    // Those that are read, chosen among all, are no evidence.
    let files = Files {
        seen: &slices,
        held: &[],
    };
    let score = score_where_read(&description, &files)
        .expect("a score")
        .score;
    assert_eq!(score.files as usize, read.len());
    assert!(
        score.structure.determined_bits > 500.0,
        "{}",
        score.structure.determined_bits
    );
    assert!(
        score.structure.evidence_bits < 0.0,
        "{}",
        score.structure.evidence_bits
    );
}

#[test]
fn a_length_with_a_sign_is_one_of_those_that_fit_below_nothing_too() {
    let description = library(
        "meta: {id: t}
seq:
  - {id: n, type: s2be}
  - {id: body, size: n + 10}
  - {id: rest, size-eos: true}
",
    );
    // Seven bytes, as three below ten: twelve are left, so thirteen sizes
    // fit, from nothing to all.
    let file = [&(-3i16).to_be_bytes()[..], b"sevenby", b"tes.."].concat();
    let found = leaves(&description, &file).expect("leaves");
    assert_eq!(free_of(&found, "t/n"), [13f64.log2()]);
}

/// What a type takes is worked out once, however often the type is used: a
/// description of `m` fields a type, `n` types deep, has `m^n` fields.
#[test]
fn a_type_is_sized_once_however_often_it_is_used() {
    let deep = 40;
    let mut source = "meta: {id: t}
seq:
  - {id: n, type: u1}
  - {id: body, size: n}
  - {id: more, type: t0, if: n > 100}
types:
"
    .to_string();
    for at in 0..deep {
        source.push_str(&format!("  t{at}:\n    seq:\n"));
        for field in 0..10 {
            source.push_str(&format!("      - {{id: f{field}, type: t{}}}\n", at + 1));
        }
    }
    source.push_str(&format!(
        "  t{deep}:\n    seq:\n      - {{id: v, type: u1}}\n"
    ));
    let score = scored(&library(&source), &[b"\x02ab".to_vec()]);
    close(score.structure.determined_bits, 8.0 - 3f64.log2());
}

/// Types of a known size are known however deep they are, and those that
/// hold each other take at least what they do without each other.
#[test]
fn a_type_takes_what_the_types_in_it_do() {
    let nested = |inside: &str| {
        let mut source = "meta: {id: t}
seq:
  - {id: n, type: u1}
  - {id: body, size: n}
  - {id: end, type: t0}
types:
"
        .to_string();
        for at in 0..30 {
            source.push_str(&format!(
                "  t{at}:\n    seq:\n      - {{id: v, type: t{}}}\n",
                at + 1
            ));
        }
        source.push_str(&format!("  t30:\n    seq:\n{inside}"));
        library(&source)
    };
    // Two bytes after the body, whatever: its size is the only one.
    let score = scored(
        &nested("      - {id: v, type: u2le}\n"),
        &[b"\x02abcd".to_vec()],
    );
    assert_eq!(score.structure.determined_bits, 8.0);
    // Two bytes or more: the size is one of three.
    let more = "      - {id: v, type: u2le}\n      - {id: next, type: t0, if: v == 0}\n";
    let score = scored(&nested(more), &[b"\x02abcd".to_vec()]);
    let determined = score.structure.determined_bits;
    close(determined, 8.0 - 3f64.log2());
}

/// A model can hold a number of a width that nothing reads: it has no
/// score, and no crash either.
#[test]
fn a_number_of_no_width_that_is_read_has_no_score() {
    for bytes in [0, 9, 16, 17, 1 << 40] {
        let mut described = library(CHAIN);
        for kind in [Kind::Unsigned, Kind::Signed, Kind::Float] {
            described.roots[0].types[0].seq[1].what = What::Number(Number::Default { kind, bytes });
            let file = chain(3, 4);
            let files = Files {
                seen: &[&file],
                held: &[],
            };
            score(&described, &files).expect_err("no such number");
        }
    }
}

/// A structure in bytes of which a terminator or padding tells the end: what
/// is in it, and what is said of these bytes.
const CUT: &[(&str, &str)] = &[
    (
        "size-eos: true, terminator: 0",
        "{id: i, type: v, repeat: eos}",
    ),
    (
        "size-eos: true, pad-right: 0",
        "{id: i, type: v, repeat: eos}",
    ),
    (
        "size-eos: true, terminator: 7, pad-right: 0",
        "{id: i, type: v, repeat: eos}",
    ),
    (
        "size: _io.size, terminator: 0, include: true",
        "{id: x, contents: [1], repeat: eos}",
    ),
    (
        "size-eos: true, terminator: 0",
        "{id: x, contents: [1], repeat: eos}",
    ),
    (
        "size-eos: true, terminator: 0",
        "{id: x, type: u1, if: _io.size > 0, valid: {eq: _io.size}}, {id: r, size-eos: true}",
    ),
    (
        "size-eos: true, pad-right: 1",
        "{id: n, type: u1, if: _io.size > 0}, {id: x, size: n, if: _io.size > 0}",
    ),
];

fn cut(extent: &str, inside: &str) -> Library {
    library(&format!(
        "meta: {{id: t}}
seq: [{{id: all, type: b, {extent}}}]
types:
  b: {{seq: [{inside}]}}
  v: {{seq: [{{id: x, type: u1, valid: {{min: 1}}}}]}}
"
    ))
}

/// Where a region ends is told by its bytes: nothing in it is counted as if
/// the decoder knew.
#[test]
fn an_end_that_the_bytes_tell_is_not_known_to_what_is_in_it() {
    for (extent, inside) in CUT {
        // Every file of one byte. Counted as if the end were known, these
        // files shared 257 parts of 256.
        let share = shares(&cut(extent, inside), 256, 1)[0];
        assert!(
            share > 0.4 && share <= 1.0 + 1e-9,
            "{extent} {inside}: {share}"
        );
    }
    // Bytes and text that end so say nothing of their end.
    let text = library("meta: {id: t}\nseq: [{id: all, size-eos: true, terminator: 0}]\n");
    let found = scored(&text, &[b"ab\0c".to_vec()]).structure;
    assert_eq!(found.determined_bits, 0.0);
}
