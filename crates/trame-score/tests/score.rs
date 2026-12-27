//! The score of a description on files: what is possible, what each thing
//! costs, and what does not change it.

use std::num::NonZero;

use trame_cli::{Engine, Parser};
use trame_core::expr::Expr;
use trame_core::model::{Attr, Enum, Evidence, Instance, InstanceBody, Library, Type, Valid, What};
use trame_core::prim::Order;
use trame_score::code::{Bytes, Whole, length_bits};
use trame_score::{
    Files, Impossible, NoScore, Score, Why, description_bits, free_bits_parser, null, score,
    score_on,
};
use trame_testing::drawn::drawn;
use trame_testing::lowering::library;
use trame_testing::model::{literal, named, number, sized, ty};
use trame_testing::tag;

/// Why a description is not possible, when that is why it has no score.
#[track_caller]
fn impossible(why: NoScore) -> Impossible {
    match why {
        NoScore::Impossible(why) => why,
        NoScore::Unscored(why) => panic!("{why}"),
    }
}

/// What the coder of numbers of a width says of these values, one after the
/// other: its formula is held by its own tests.
fn whole(width: u32, values: &[u64]) -> f64 {
    let mut coder = Whole::new(width);
    values.iter().map(|value| coder.take(*value)).sum()
}

fn close(one: f64, other: f64) {
    assert!(
        (one - other).abs() <= 1e-9 * one.abs().max(1.0),
        "{one} and {other}"
    );
}

fn seen<'a>(files: &'a [&'a [u8]]) -> Files<'a> {
    Files {
        seen: files,
        held: &[],
    }
}

/// Bytes to the end of the stream.
fn rest() -> Attr {
    named("rest", What::Bytes).to_end()
}

trait ToEnd {
    fn to_end(self) -> Attr;
}

impl ToEnd for Attr {
    fn to_end(self) -> Attr {
        use trame_core::model::{Extent, Size};
        let extent = Extent::Sized {
            size: Size::ToEnd,
            terminator: None,
            pad_right: None,
        };
        Attr {
            extent: Some(extent),
            ..self
        }
    }
}

/// `AB`, a byte that is a number, and bytes to the end.
fn marked() -> Library {
    let fields = vec![
        named("magic", literal("AB")),
        named("n", number("u1")),
        rest(),
    ];
    Library::alone(ty("marked", fields))
}

fn field<'a>(score: &'a Score, path: &str) -> &'a trame_score::Field {
    let found = score.fields.iter().find(|field| field.path == path);
    found.unwrap_or_else(|| panic!("no field {path}"))
}

#[tag(drawn)]
#[test]
fn the_null_is_possible_on_any_bytes_and_pays_each_byte_in_order() {
    drawn(60, 200, |choices| {
        let files: Vec<Vec<u8>> = (0..choices.below(4)).map(|_| choices.bytes(60)).collect();
        let files: Vec<&[u8]> = files.iter().map(Vec::as_slice).collect();
        let score = score(&null(), &seen(&files)).unwrap_or_else(|why| panic!("{files:?}: {why}"));
        // The same, written apart: the lengths, then one coder for all.
        let (mut coder, mut bits) = (Bytes::new(), 0.0);
        for file in &files {
            bits += length_bits(file.len() as u64);
            for byte in *file {
                bits += coder.take(*byte);
            }
        }
        close(score.data_bits, bits);
        assert_eq!(score.data_bits, score.null_bits, "{files:?}");
        let bytes: usize = files.iter().map(|file| file.len()).sum();
        assert_eq!((score.files, score.bytes), (files.len(), bytes as u64));
        assert_eq!((score.explained_bytes, score.gaps.bytes), (0, 0));
    });
}

#[test]
fn a_constant_that_a_file_does_not_hold_makes_the_description_impossible() {
    let files: [&[u8]; 3] = [b"AB\x01", b"AC\x01", b"XY"];
    let Impossible { file, why } = impossible(score(&marked(), &seen(&files)).unwrap_err());
    // The first file that fails, and where: nothing of what it holds.
    assert_eq!(file, Some(1));
    let Why::NotRead { at, field, reason } = &why else {
        panic!("{why}");
    };
    assert_eq!((*at, field.as_str()), (0, "magic"));
    assert!(!reason.contains("found"), "{reason}");
    assert!(
        why.to_string()
            .starts_with("not read: at byte 0, in magic: "),
        "{why}"
    );
}

#[test]
fn a_description_that_reads_less_than_a_file_is_impossible() {
    let short = Library::alone(ty("short", vec![named("n", number("u2be"))]));
    let files: [&[u8]; 2] = [b"ab", b"abc"];
    let why = impossible(score(&short, &seen(&files)).unwrap_err());
    assert_eq!(why.file, Some(1));
    assert_eq!(why.why, Why::Short { read: 2, of: 3 });
    assert_eq!(why.to_string(), "file 1: 2 bytes read of 3");
}

#[test]
fn a_description_that_gives_no_parser_is_impossible() {
    // A size that names a field which is not there.
    let fields = vec![sized(named("body", What::Bytes), "missing")];
    let why = score(&Library::alone(ty("t", fields)), &seen(&[b"ab"])).unwrap_err();
    let why = impossible(why);
    assert_eq!(why.file, None);
    assert!(matches!(why.why, Why::NoParser(_)), "{why}");
}

#[test]
fn constants_cost_nothing_and_a_number_costs_what_the_formula_says() {
    let files: [&[u8]; 3] = [b"AB\x05xy", b"AB\x05", b"AB\x07zz"];
    let score = score(&marked(), &seen(&files)).unwrap();
    // The lengths 5, 3 and 5 cost five bits each.
    assert_eq!(score.length_bits, 15.0);
    let magic = field(&score, "marked/magic");
    assert_eq!(
        (magic.what.as_str(), magic.found, magic.bytes, magic.bits),
        ("constant", 3, 6, 0.0)
    );
    // 5 costs its eight bits, then it comes back, and 7 is new among three.
    let n = field(&score, "marked/n");
    let by_hand = whole(8, &[5, 5, 7]);
    assert_eq!((n.what.as_str(), n.found, n.bytes), ("u1", 3, 3));
    close(n.bits, by_hand);
    // x, y, z and z, by a coder of bytes of their own.
    let rest = field(&score, "marked/rest");
    let bytes = Bytes::new().take_all(b"xyzz");
    assert_eq!(
        (rest.what.as_str(), rest.found, rest.bytes),
        ("bytes", 3, 4)
    );
    close(rest.bits, bytes);
    close(score.data_bits, 15.0 + by_hand + bytes);
    // The constant and the number are explained, the bytes are not.
    assert_eq!((score.bytes, score.explained_bytes), (13, 9));
    // The null pays the same thirteen bytes with one coder.
    let all = Bytes::new().take_all(b"AB\x05xyAB\x05AB\x07zz");
    close(score.null_bits, 15.0 + all);
    close(magic.null_bits + n.null_bits + rest.null_bits, all);
}

#[test]
fn a_number_that_has_to_be_a_constant_costs_nothing() {
    let is = |value| Valid {
        eq: Some(Expr::Int(value)),
        ..Valid::default()
    };
    let fixed = Attr {
        valid: Some(is(7)),
        ..named("n", number("u1"))
    };
    let library = Library::alone(ty("t", vec![fixed, rest()]));
    let files: [&[u8]; 2] = [b"\x07a", b"\x07b"];
    let score = score(&library, &seen(&files)).unwrap();
    let n = field(&score, "t/n");
    assert_eq!(
        (n.what.as_str(), n.found, n.bytes, n.bits),
        ("constant", 2, 2, 0.0)
    );
    assert_eq!(score.explained_bytes, 2);
}

/// A number, bytes to the end, and the first two bytes read again at their
/// place.
fn read_twice() -> Library {
    let again = Instance {
        id: "again".into(),
        body: InstanceBody::Read {
            pos: Some(Expr::Int(0)),
            io: None,
            attr: Box::new(Attr::new(number("u2be"))),
        },
    };
    let first = Type {
        instances: vec![again],
        ..ty("t", vec![named("first", number("u2be")), rest()])
    };
    Library::alone(first)
}

#[test]
fn an_instance_that_is_read_has_no_score() {
    let files: [&[u8]; 2] = [b"abcd", b"abef"];
    let why = score(&read_twice(), &seen(&files)).unwrap_err();
    let why = why.unscored().expect("no rule").clone();
    assert_eq!(why.at, "t/again");
    assert!(why.construct.contains("an instance that is read"), "{why}");
    // What paid the bytes of a file is not told either.
    let why = trame_score::leaves(&read_twice(), b"abcd").unwrap_err();
    assert_eq!(why.unscored().map(|why| why.at.as_str()), Some("t/again"));
}

/// Four bytes that hold a structure which reads none of them.
fn padded() -> Library {
    let padded = sized(named("pad", trame_testing::model::user("nothing")), "4");
    let first = Type {
        types: vec![ty("nothing", Vec::new())],
        ..ty("t", vec![padded])
    };
    Library::alone(first)
}

#[test]
fn the_bytes_that_no_leaf_reads_are_paid_by_one_coder() {
    let files: [&[u8]; 2] = [b"aaXY", b"aaXY"];
    let score = score(&padded(), &seen(&files)).unwrap();
    assert_eq!((score.gaps.bytes, score.explained_bytes), (8, 0));
    close(score.gaps.bits, Bytes::new().take_all(b"aaXYaaXY"));
    close(score.data_bits, score.length_bits + score.gaps.bits);
}

#[test]
fn bits_are_paid_by_their_width_and_those_that_no_field_reads_one_each() {
    // From the highest bit: 101 twice on three bits, then 001011 and 001010
    // on six. From the lowest: 101 twice, then 110100 and 010100.
    bits_are_paid(None, [b"\xa5\x80z", b"\xa5\x00z"]);
    bits_are_paid(Some(Order::Little), [b"\xa5\x01z", b"\xa5\x00z"]);
}

fn bits_are_paid(order: Option<Order>, files: [&[u8]; 2]) {
    let bits = |id: &str, width| named(id, What::Bits { width, order });
    let library = Library::alone(ty("t", vec![bits("high", 3), bits("low", 6), rest()]));
    let score = score(&library, &seen(&files)).unwrap();
    let high = whole(3, &[5, 5]);
    let low = match order {
        None => whole(6, &[0b001011, 0b001010]),
        Some(_) => whole(6, &[0b110100, 0b010100]),
    };
    let (found_high, found_low) = (field(&score, "t/high"), field(&score, "t/low"));
    assert_eq!(
        (found_high.what.as_str(), found_low.what.as_str()),
        ("b3", "b6")
    );
    close(found_high.bits, high);
    close(found_low.bits, low);
    // Seven bits of the second byte are read by no field, in each file.
    assert_eq!((score.loose_bits, score.gaps.bytes), (14, 0));
    let z = Bytes::new().take_all(b"zz");
    close(score.data_bits, score.length_bits + high + low + 14.0 + z);
    // Nine bits are explained in each file: two bytes and a quarter in all.
    assert_eq!(score.explained_bytes, 2);
}

#[test]
fn a_file_kept_out_that_is_not_read_is_counted_and_is_no_error() {
    let files: [&[u8]; 2] = [b"AB\x01x", b"AB\x02y"];
    let held: [&[u8]; 3] = [b"AB\x01z", b"nothing of the kind", b"AB\x03"];
    let all = Files {
        seen: &files,
        held: &held,
    };
    let score = score(&marked(), &all).unwrap();
    assert_eq!(
        (score.held.files, score.held.possible, score.held.bytes),
        (3, 2, 7)
    );
    // What the files seen took does not move.
    let alone = trame_score::score(&marked(), &seen(&files)).unwrap();
    assert_eq!(
        (score.data_bits, score.null_bits),
        (alone.data_bits, alone.null_bits)
    );
    assert_eq!(score.fields, alone.fields);
    // Coded after them, by the coders as the files seen left them: the two
    // lengths, 1 seen once among two, z after x and y, and 3 that is new.
    let lengths = length_bits(4) + length_bits(3);
    let numbers = whole(8, &[1, 2, 1, 3]) - whole(8, &[1, 2]);
    let last = Bytes::new().take_all(b"xyz") - Bytes::new().take_all(b"xy");
    close(score.held.bits, lengths + numbers + last);
    let mut null = Bytes::new();
    null.take_all(b"AB\x01xAB\x02y");
    close(
        score.held.null_bits,
        lengths + null.take_all(b"AB\x01zAB\x03"),
    );
}

/// The engine gives up on what nests too deep: nothing says then whether
/// the description reads the file, and it is not one that it does not read.
#[test]
fn a_file_that_the_engine_gives_up_on_is_told_apart() {
    let nested = library(
        "meta: {id: node}
seq:
  - {id: more, type: u1, valid: {max: 1}}
  - {id: next, type: node, if: more == 1}
",
    );
    let deep = vec![1u8; 100_000];
    let files: [&[u8]; 3] = [&[1, 1, 0], &[7], &deep];
    let score = score(
        &nested,
        &Files {
            seen: &files[..1],
            held: &files,
        },
    )
    .unwrap();
    let held = score.held;
    assert_eq!((held.files, held.possible, held.gave_up), (3, 1, 1));
    let parser = Parser::new(&nested, Engine::Reference).unwrap();
    let free = free_bits_parser(&parser, &files[..2]).unwrap();
    assert_eq!(free, [Some(3.0), None]);
    let why = free_bits_parser(&parser, &files).expect_err("too deep");
    assert!(why.gave_up());
    let NoScore::Impossible(why) = why else {
        panic!("{why}");
    };
    assert_eq!(why.file, Some(2));
    assert!(matches!(why.why, Why::GaveUp(_)), "{why}");
    assert!(why.gave_up());
    // One that is not read is not one that the engine gave up on.
    let seen = &files[1..2];
    let files = Files { seen, held: &[] };
    let why = trame_score::score(&nested, &files).expect_err("not read");
    assert!(!why.gave_up(), "{why}");
}

#[tag(drawn)]
#[test]
fn the_bits_of_the_files_kept_out_do_not_depend_on_their_order() {
    drawn(40, 200, |choices| {
        let file = |choices: &mut trame_testing::drawn::Choices| {
            let mut file = b"AB".to_vec();
            file.push(choices.below(4) as u8);
            file.extend(choices.bytes(12));
            file
        };
        let files: Vec<Vec<u8>> = (0..1 + choices.below(3)).map(|_| file(choices)).collect();
        let mut held: Vec<Vec<u8>> = (0..choices.below(5)).map(|_| file(choices)).collect();
        // One that is not read, somewhere among them.
        held.insert(choices.below(held.len() + 1), b"other".to_vec());
        let files: Vec<&[u8]> = files.iter().map(Vec::as_slice).collect();
        let of = |held: &[Vec<u8>]| {
            let held: Vec<&[u8]> = held.iter().map(Vec::as_slice).collect();
            let files = Files {
                seen: &files,
                held: &held,
            };
            score(&marked(), &files).unwrap().held
        };
        let one = of(&held);
        held.reverse();
        let rotate = choices.below(held.len());
        held.rotate_left(rotate);
        let other = of(&held);
        assert_eq!(
            (one.possible, one.bytes),
            (other.possible, other.bytes),
            "{held:?}"
        );
        close(one.bits, other.bits);
        close(one.null_bits, other.null_bits);
    });
}

#[tag(drawn)]
#[test]
fn a_score_is_the_same_on_one_thread_and_on_four() {
    drawn(20, 400, |choices| {
        let file = |choices: &mut trame_testing::drawn::Choices| {
            let mut file = b"AB".to_vec();
            file.extend(choices.bytes(30));
            file
        };
        let files: Vec<Vec<u8>> = (0..choices.below(12)).map(|_| file(choices)).collect();
        let held: Vec<Vec<u8>> = (0..choices.below(6)).map(|_| file(choices)).collect();
        let files: Vec<&[u8]> = files.iter().map(Vec::as_slice).collect();
        let held: Vec<&[u8]> = held.iter().map(Vec::as_slice).collect();
        let files = Files {
            seen: &files,
            held: &held,
        };
        let on = |threads| score_on(&marked(), &files, NonZero::new(threads).unwrap());
        // A file of two bytes has no number: the same file fails on both.
        assert_eq!(on(1), on(4), "{files:?}");
    });
}

#[test]
fn the_bits_of_a_description_grow_with_a_field_and_not_with_a_name() {
    let library = |fields: Vec<Attr>| Library::alone(ty("t", fields));
    let plain = library(vec![named("n", number("u1")), rest()]);
    let longer = library(vec![
        named("n", number("u1")),
        named("m", number("u1")),
        rest(),
    ]);
    assert!(description_bits(&longer) > description_bits(&plain));
    // A byte more of a constant is eight bits more, when the bits of its
    // length are as many.
    let constant = library(vec![named("magic", literal("ABC")), rest()]);
    let wider = library(vec![named("magic", literal("ABCD")), rest()]);
    assert_eq!(description_bits(&wider), description_bits(&constant) + 8.0);
    // Another name, an enum for its values, and evidence: nothing is said
    // that a reader reads with.
    let mut told = library(vec![named("a_longer_name", number("u1")), rest()]);
    told.roots[0].id = "another".into();
    told.roots[0].enums.push(Enum {
        id: "kinds".into(),
        values: vec![(1, "one".into()), (2, "two".into())],
    });
    told.roots[0].seq[0].enum_name = Some(vec!["kinds".into()]);
    told.roots[0].seq[0].evidence = Some(Evidence {
        support: 3,
        cost: 2,
        trials: 1,
        confidence: None,
    });
    assert_eq!(description_bits(&told), description_bits(&plain));
    // A type that nothing reaches is free, and one that is reached is not.
    let mut apart = plain.clone();
    apart.roots[0]
        .types
        .push(ty("unused", vec![named("x", number("u4le"))]));
    assert_eq!(description_bits(&apart), description_bits(&plain));
    let mut used = apart.clone();
    used.roots[0]
        .seq
        .insert(1, named("x", trame_testing::model::user("unused")));
    assert!(description_bits(&used) > description_bits(&longer));
}

#[test]
fn the_bits_of_the_null_are_counted_by_the_table() {
    // One type, which is said. No parameter, no type parameter, one field,
    // no instance. The field: bytes among eleven, an extent that is a size
    // to the end with no terminator and no padding, eight things that it
    // has not, and no layer. Nothing in it takes a byte order, a bit order
    // or an encoding.
    let lists = 1.0 + 1.0 + 1.0 + 3.0 + 1.0;
    let field = 11.0f64.log2() + (1.0 + 1.0 + 1.0 + 1.0 + 1.0) + 8.0 + 1.0;
    close(description_bits(&null()), lists + field);
    let score = score(&null(), &seen(&[b"abc"])).unwrap();
    close(score.description_bits, lists + field);
    assert_eq!(
        score.stored_bytes,
        trame_core::model::store::to_bytes(&null()).len()
    );
}

#[test]
fn the_leaves_of_the_first_file_take_the_bits_of_its_score() {
    let files: [&[u8]; 1] = [b"AB\x05xy"];
    let leaves = trame_score::leaves(&marked(), files[0]).unwrap();
    let told =
        |leaf: &trame_score::Leaf| (leaf.start, leaf.end, leaf.path.clone(), leaf.what.clone());
    let all: Vec<_> = leaves.iter().map(told).collect();
    let expected = [
        (0, 2, "marked/magic", "constant"),
        (2, 3, "marked/n", "u1"),
        (3, 5, "marked/rest", "bytes"),
    ];
    let expected =
        expected.map(|(start, end, path, what)| (start, end, path.to_string(), what.to_string()));
    assert_eq!(all, expected);
    let score = score(&marked(), &seen(&files)).unwrap();
    let bits: f64 = leaves.iter().map(|leaf| leaf.bits).sum();
    close(score.data_bits, score.length_bits + bits);
    // The bytes that no leaf paid are told as a run, after the leaves.
    let leaves = trame_score::leaves(&padded(), b"aaXY").unwrap();
    let all: Vec<_> = leaves.iter().map(told).collect();
    assert_eq!(all, [(0, 4, String::new(), "gap".to_string())]);
    close(leaves[0].bits, Bytes::new().take_all(b"aaXY"));
    let short = Library::alone(ty("short", vec![named("n", number("u2be"))]));
    let why = impossible(trame_score::leaves(&short, b"abc").unwrap_err());
    assert_eq!(why.why, Why::Short { read: 2, of: 3 });
}
