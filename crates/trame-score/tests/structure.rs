//! The criterion of structure: files under the code of what a description
//! allows, which learns nothing from them.

use trame_cli::{Engine, Parser};
use trame_core::model::Library;
use trame_score::{
    Files, Score, description_bits, free_bits_parser, leaves_parser, null, score, score_parser,
    score_where_read,
};
use trame_testing::lowering::library;

/// A description written as Kaitai writes one, named `t`: each line is a
/// field.
fn described(fields: &[&str]) -> Library {
    let fields: Vec<String> = fields
        .iter()
        .map(|field| format!("  - {field}\n"))
        .collect();
    library(&format!("meta: {{id: t}}\nseq:\n{}", fields.concat()))
}

/// The score of a description on files that are all seen.
fn scored(library: &Library, files: &[&[u8]]) -> Score {
    let files = Files {
        seen: files,
        held: &[],
    };
    score(library, &files).expect("a score")
}

/// A constant, a number that has to be the length of the file, a number of
/// which nothing is said, and bytes to the end: the constant and the length
/// are 24 bits that the description gives of every file.
const RULE: &[&str] = &[
    "{id: magic, contents: AB}",
    "{id: size, type: u1, valid: {eq: _io.size}}",
    "{id: n, type: u2be}",
    "{id: rest, size-eos: true}",
];

/// A file that [`RULE`] reads, with these bytes after its number.
fn obeying(number: u16, rest: &[u8]) -> Vec<u8> {
    let mut file = b"AB".to_vec();
    file.push(5 + rest.len() as u8);
    file.extend(number.to_be_bytes());
    file.extend(rest);
    file
}

/// The files of two bytes at most are all enumerated: 256 of one byte and
/// 65 536 of two.
const LONGEST: usize = 2;

/// The sum, over the files of each length up to [`LONGEST`] that a
/// description reads, of `2^-free`.
fn shares(library: &Library) -> [f64; LONGEST] {
    let parser = Parser::new(library, Engine::Reference).expect("a parser");
    let mut shares = [0.0; LONGEST];
    for length in 1..=LONGEST {
        let files: Vec<[u8; 4]> = (0..1u32 << (8 * length)).map(u32::to_be_bytes).collect();
        let files: Vec<&[u8]> = files.iter().map(|file| &file[4 - length..]).collect();
        let free = free_bits_parser(&parser, &files).expect("a rule for everything");
        // A file that the description does not read has no share.
        shares[length - 1] = free.iter().flatten().map(|free| (-free).exp2()).sum();
    }
    shares
}

/// Holds that the files of each length that a description reads share one
/// at most, and exactly this.
#[track_caller]
fn shared(fields: &[&str], expected: [f64; LONGEST]) {
    let shares = shares(&described(fields));
    for (share, expected) in shares.iter().zip(expected) {
        assert!(*share <= 1.0 + 1e-9, "{fields:?}: {shares:?}");
        assert!((share - expected).abs() < 1e-9, "{fields:?}: {shares:?}");
    }
}

#[test]
fn the_files_that_a_description_reads_share_one_at_most() {
    const REST: &str = "{id: rest, size-eos: true}";
    // Nothing is said: every file is read, and has all its bits.
    shared(&[REST], [1.0, 1.0]);
    shared(&["{id: a, type: u1}", REST], [1.0, 1.0]);
    // A constant: one file of a byte, 256 of two.
    shared(&["{id: magic, contents: A}", REST], [1.0, 1.0]);
    // A number that another gives: the 256 files of two equal bytes.
    let equal = ["{id: a, type: u1}", "{id: b, type: u1, valid: {eq: a}}"];
    shared(&equal, [0.0, 1.0]);
    // A number that has to be the length of the file.
    let length = ["{id: a, type: u1, valid: {eq: _io.size}}", REST];
    shared(&length, [1.0, 1.0]);
    // Bits, and the byte after them.
    let bits = [
        "{id: a, type: b3}",
        "{id: b, type: b5}",
        "{id: c, type: u1}",
    ];
    shared(&bits, [0.0, 1.0]);
    // A field that is there when another says so: the files of one byte
    // that say no, and those of two that say yes.
    let cond = ["{id: a, type: u1}", "{id: b, type: u1, if: a == 1}"];
    shared(&cond, [255.0 / 256.0, 1.0 / 256.0]);
    // A size that a number says: no bytes, or one. The number is the one
    // that fills the file, and is given.
    let sized = ["{id: n, type: u1}", "{id: body, size: n}"];
    shared(&sized, [1.0, 1.0]);
    // Bytes may follow: the number is one of those that fit.
    let sized = ["{id: n, type: u1}", "{id: body, size: n}", REST];
    shared(&sized, [1.0, 1.0]);
}

#[test]
fn a_value_that_is_one_of_some_shares_one_with_the_others() {
    const REST: &str = "{id: rest, size-eos: true}";
    // From a bound to the end of the type, between two bounds, in a list,
    // and named by an enum: the values allowed share one, alone and before
    // a byte of which nothing is said.
    let forms = [
        "valid: {min: 250}",
        "valid: {max: 2}",
        "valid: {min: 3, max: 7}",
        "valid: {any-of: [1, 2, 9]}",
        "valid: {any-of: [1, 2, 9, 2, 300]}",
        "valid: {min: -5, max: 300}",
        "valid: {min: 7, max: 7}",
    ];
    for form in forms {
        let field = format!("{{id: n, type: u1, {form}}}");
        shared(&[&field, REST], [1.0, 1.0]);
    }
    // A signed number: its type is from -128 to 127.
    shared(
        &["{id: n, type: s1, valid: {min: -3, max: 300}}", REST],
        [1.0, 1.0],
    );
    // Bits: three of the eight values of three bits, then five bits.
    let bits = ["{id: n, type: b3, valid: {max: 2}}", "{id: m, type: b5}"];
    shared(&bits, [1.0, 0.0]);
    // Each number of a repeat is one of the values allowed.
    let each = ["{id: n, type: u1, repeat: eos, valid: {any-of: [4, 5]}}"];
    shared(&each, [1.0, 1.0]);
    // The values that an enum names, and those of them that a list has.
    let named = |form: &str| {
        let source = format!(
            "meta: {{id: t}}\nseq:\n  - {{id: n, type: u1, enum: kind, valid: {form}}}\n  \
             - {REST}\nenums:\n  kind:\n    1: one\n    2: two\n    7: seven\n    300: far\n"
        );
        shares(&library(&source))
    };
    // Three of its values are those of a byte.
    let shares = named("{in-enum: true}");
    assert!(
        shares.iter().all(|share| (share - 1.0).abs() < 1e-9),
        "{shares:?}"
    );
}

#[test]
fn a_value_that_is_one_of_some_costs_the_logarithm_of_how_many() {
    let files: [&[u8]; 4] = [b"\x01", b"\x02", b"\x09", b"\x01"];
    let free = |form: &str| {
        let field = format!("{{id: n, type: u1{form}}}");
        let score = scored(&described(&[&field]), &files);
        (score.structure.free_bits, score.structure.determined_bits)
    };
    assert_eq!(free(""), (32.0, 0.0));
    // Three values of 256: `log2 3` bits each, and the rest is determined.
    let three = 4.0 * 3f64.log2();
    assert_eq!(free(", valid: {any-of: [1, 2, 9]}"), (three, 32.0 - three));
    // Sixteen values: four bits each.
    assert_eq!(free(", valid: {max: 15}"), (16.0, 16.0));
    assert_eq!(free(", valid: {min: 1, max: 16}"), (16.0, 16.0));
    // A bound outside the type changes nothing.
    assert_eq!(free(", valid: {min: -4, max: 1000}"), (32.0, 0.0));
    // The code that learns pays a value never seen `log2 K` and not its
    // width: fewer bits than without the claim, and more than none.
    let bits = |form: &str| {
        let field = format!("{{id: n, type: u1{form}}}");
        let score = scored(&described(&[&field]), &files);
        score.data_bits - score.length_bits
    };
    let (claimed, plain) = (bits(", valid: {any-of: [1, 2, 9]}"), bits(""));
    assert!(
        claimed < plain - 12.0 && claimed > 3f64.log2(),
        "{claimed} and {plain}"
    );
    // A wide type: a range of 2^20 values of 2^64.
    let wide: [&[u8]; 1] = [b"\x00\x00\x00\x00\x00\x0f\xff\xff"];
    let field = "{id: n, type: u8be, valid: {max: 0xfffff}}";
    let score = scored(&described(&[field]), &wide);
    assert_eq!(score.structure.free_bits, 20.0);
    assert_eq!(score.data_bits - score.length_bits, 20.0);
}

#[test]
fn a_value_that_is_not_allowed_makes_the_file_impossible() {
    // A claim, a value that it allows and one that it does not.
    let claims: [(&str, &[u8], &[u8]); 4] = [
        ("{id: n, type: u1, valid: {max: 3}}", b"\x02", b"\x04"),
        ("{id: n, type: u1, valid: {min: 5}}", b"\x09", b"\x04"),
        (
            "{id: n, type: u1, valid: {any-of: [1, 2, 9]}}",
            b"\x02",
            b"\x04",
        ),
        (
            "{id: n, type: u1, repeat: eos, valid: {any-of: [1, 2, 9]}}",
            b"\x02\x09",
            b"\x02\x04",
        ),
    ];
    for (claim, obeying, breaking) in claims {
        let library = described(&[claim]);
        let obeyed = [obeying, obeying];
        let files = Files {
            seen: &obeyed,
            held: &[],
        };
        assert!(score(&library, &files).is_ok(), "{claim}");
        let broken = [obeying, breaking];
        let files = Files {
            seen: &broken,
            held: &[],
        };
        let why = score(&library, &files).expect_err(claim);
        assert!(why.to_string().starts_with("file 1: "), "{claim}: {why}");
    }
}

#[test]
fn what_a_structure_of_a_size_leaves_is_eight_bits_a_byte() {
    let source = "meta: {id: t}\nseq:\n  - {id: body, type: sub, size: 2}\n\
                  types:\n  sub:\n    seq:\n      - {id: a, type: u1, valid: 7}\n";
    // The 256 files of two bytes that start with the constant.
    let shares = shares(&library(source));
    assert_eq!(shares, [0.0, 1.0]);
}

#[test]
fn a_structure_that_many_files_share_is_counted_in_each() {
    let rule = described(RULE);
    for count in [1u16, 2, 2000] {
        let files: Vec<Vec<u8>> = (0..count).map(|at| obeying(at, b"end")).collect();
        let files: Vec<&[u8]> = files.iter().map(|file| &file[..]).collect();
        let score = scored(&rule, &files);
        let (all, count) = (u64::from(count), f64::from(count));
        // The constant and the length: 24 bits of each file of 8 bytes.
        assert_eq!(score.structure.determined_bits, 24.0 * count);
        assert_eq!(score.structure.free_bits, 40.0 * count);
        // The null gives nothing of any file.
        let nothing = scored(&null(), &files);
        assert_eq!(nothing.structure.determined_bits, 0.0);
        assert_eq!(nothing.structure.free_bits, 64.0 * count);
        // Field by field, with the files where each was found.
        let field = |path: &str| {
            let found = score.fields.iter().find(|field| field.path == path);
            found.unwrap_or_else(|| panic!("{path}")).clone()
        };
        let said = |path: &str| {
            let field = field(path);
            (field.files, field.free_bits, field.determined_bits)
        };
        assert_eq!(said("t/magic"), (all, 0.0, 16.0 * count));
        assert_eq!(said("t/size"), (all, 0.0, 8.0 * count));
        assert_eq!(said("t/n"), (all, 16.0 * count, 0.0));
        assert_eq!(said("t/rest"), (all, 24.0 * count, 0.0));
        // The first code learns what the description does not say: the
        // bytes after the number are the same in every file.
        let rest = field("t/rest");
        assert!(all < 2000 || rest.bits < rest.free_bits / 4.0, "{rest:?}");
    }
}

#[test]
fn a_field_is_counted_once_in_each_file_where_it_is_found() {
    // A structure that is read as many times as a file says, and in no
    // file that says none.
    let source = "meta: {id: t}\nseq:\n  - {id: count, type: u1}\n  \
                  - {id: items, type: item, repeat: expr, repeat-expr: count}\n\
                  types:\n  item:\n    seq:\n      - {id: v, type: u1}\n";
    let files: [&[u8]; 3] = [b"\x02ab", b"\x00", b"\x03abc"];
    let score = scored(&library(source), &files);
    let field = |path: &str| {
        let found = score.fields.iter().find(|field| field.path == path);
        let found = found.unwrap_or_else(|| panic!("{path}: {:?}", score.fields));
        (found.found, found.files, found.free_bits)
    };
    // The count is the one whose items fill the file: it is given.
    assert_eq!(field("t/count"), (3, 3, 0.0));
    assert_eq!(field("t::item/v"), (5, 2, 40.0));
}

#[test]
fn nothing_is_learned_from_the_other_files() {
    let rule = described(RULE);
    let (one, other, third) = (
        obeying(1, b"aaa"),
        obeying(1, b"aaa"),
        obeying(7, b"zzzzzz"),
    );
    let free = |files: &[&[u8]]| scored(&rule, files).structure.free_bits;
    let alone = free(&[&one]);
    assert_eq!(alone, 40.0);
    // The same file again costs what it cost.
    assert_eq!(free(&[&one, &other]), 2.0 * alone);
    // Whatever the other files are, and whatever their order.
    let third_alone = free(&[&third]);
    assert_eq!(third_alone, 64.0);
    assert_eq!(free(&[&one, &third]), alone + third_alone);
    assert_eq!(free(&[&third, &one]), alone + third_alone);
    // A file kept out costs what it costs when it is seen.
    let seen: [&[u8]; 2] = [&one, &other];
    let held: [&[u8]; 2] = [&third, b"not read"];
    let files = Files {
        seen: &seen,
        held: &held,
    };
    let kept = score(&rule, &files).unwrap().held;
    assert_eq!((kept.files, kept.possible), (2, 1));
    assert_eq!(kept.structure.free_bits, third_alone);
    assert_eq!(kept.structure.determined_bits, 24.0);
    // The leaves of a file have its bits, and so has the file alone.
    let parser = Parser::new(&rule, Engine::Reference).unwrap();
    let leaves = leaves_parser(&parser, &third).unwrap();
    let of_leaves: f64 = leaves.iter().map(|leaf| leaf.free_bits).sum();
    assert_eq!(of_leaves, third_alone);
    let each = free_bits_parser(&parser, &[&third, b"not read", &one]).unwrap();
    assert_eq!(each, [Some(third_alone), None, Some(alone)]);
    // The first code does learn: the same file again costs less.
    let bits = |files: &[&[u8]]| scored(&rule, files).data_bits;
    assert!(bits(&[&one, &other]) < 2.0 * bits(&[&one]));
}

#[test]
fn bits_that_no_field_reads_are_free_and_bytes_that_no_leaf_paid() {
    // Three bits of a byte, then a structure of three bytes that reads
    // one: five loose bits, and two bytes that no leaf paid.
    let source = "meta: {id: t}\nseq:\n  - {id: a, type: b3}\n  - {id: body, type: sub, size: 3}\n\
                  types:\n  sub:\n    seq:\n      - {id: n, type: u1, valid: 7}\n";
    let score = scored(&library(source), &[b"\xe0\x07xy"]);
    assert_eq!((score.loose_bits, score.gaps.bytes), (5, 2));
    // The bits of the field, the loose ones, and the two bytes: the
    // number is the 8 bits that the description gives.
    assert_eq!(score.structure.free_bits, 3.0 + 5.0 + 16.0);
    assert_eq!(score.structure.determined_bits, 8.0);
}

#[test]
fn one_file_shows_no_constant() {
    // What a description gives of one file, less what it costs to say.
    let net = |library: &Library, file: &[u8]| {
        scored(library, &[file]).structure.determined_bits - description_bits(library)
    };
    let file = b"ABCDEFGHxyz";
    let nothing = net(&null(), file);
    assert_eq!(nothing, -description_bits(&null()));
    // A constant of so many bytes costs its description 8 bits a byte and
    // more: on one file it is never above the null.
    for size in 1..=8 {
        let bytes: Vec<String> = file[..size].iter().map(u8::to_string).collect();
        let magic = format!("{{id: magic, contents: [{}]}}", bytes.join(", "));
        let constant = described(&[&magic, "{id: rest, size-eos: true}"]);
        let given = scored(&constant, &[file]).structure.determined_bits;
        assert_eq!(given, 8.0 * size as f64);
        assert!(net(&constant, file) <= nothing, "{size}");
    }
    // So does a number that has to be a constant, when the constant is not
    // a small one.
    let wide = described(&[
        "{id: n, type: u4be, valid: {eq: 0x41424344}}",
        "{id: rest, size-eos: true}",
    ]);
    assert_eq!(scored(&wide, &[file]).structure.determined_bits, 32.0);
    assert!(net(&wide, file) <= nothing);
}

/// To confirm: the count of a description gives a small number few bits,
/// whatever the width of the field that has to be that number. A field of
/// eight bytes that has to be 7 is said in fewer bits than the 64 that it
/// determines: on one file such a description is above the null. It is what
/// the count of `description.rs` says of a small number, and the code of
/// the data is not bent to hide it.
#[test]
fn one_file_shows_a_small_number_in_a_wide_field() {
    let file = b"\x07\x00\x00\x00\x00\x00\x00\x00xyz";
    let small = described(&[
        "{id: n, type: u8le, valid: {eq: 7}}",
        "{id: rest, size-eos: true}",
    ]);
    let given = scored(&small, &[file]).structure.determined_bits;
    assert_eq!(given, 64.0);
    let above = (given - description_bits(&small)) + description_bits(&null());
    assert!(above > 0.0 && above < 64.0, "{above}");
}

#[test]
fn every_engine_gives_the_same_structure() {
    let rule = described(RULE);
    let files = [obeying(1, b"aaa"), obeying(2, b""), obeying(3, b"zzzzzz")];
    let seen: Vec<&[u8]> = files.iter().map(|file| &file[..]).collect();
    let held: [&[u8]; 1] = [&files[0]];
    let files = Files {
        seen: &seen,
        held: &held,
    };
    let expected = score_where_read(&rule, &files).unwrap().score;
    assert_eq!(expected.fields, score(&rule, &files).unwrap().fields);
    assert_eq!(expected.structure.determined_bits, 72.0);
    assert_eq!(expected.held.structure.determined_bits, 24.0);
    for engine in Engine::ALL {
        let parser = Parser::new(&rule, engine).expect("a parser");
        let partial = score_parser(&parser, &files).expect("a rule for everything");
        assert_eq!(partial.score, expected, "{engine:?}");
        let each = free_bits_parser(&parser, &seen).unwrap();
        assert_eq!(each, [Some(40.0), Some(16.0), Some(64.0)], "{engine:?}");
    }
}
