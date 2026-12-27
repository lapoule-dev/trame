//! What is around a leaf, and the moves that depend on it: the size of its
//! stream as a number, two fields of bits, a part sized by a field before
//! it, and bytes read by the value of a field before them. For each, files
//! where the thing is there, and files where it is not.

mod common;

use std::collections::BTreeMap;

use common::{ONE, Random, holds, proposed, record, slices};
use trame_core::expr::Expr;
use trame_core::model::{Attr, Extent, Library, Size, Type, What};
use trame_core::prim::Prim;
use trame_score::{Files, score};
use trame_search::moves::{Kind, Proposal};
use trame_search::views::{Is, Leaf, fields, leaves};
use trame_search::{Limits, Signed, outline, outline_with, search, start};

/// The move of these words on a description, when it is proposed.
fn the_move_on(library: &Library, files: &[Vec<u8>], words: &str) -> Option<Proposal> {
    let moves = proposed(library, files).moves.into_iter();
    moves.into_iter().find(|one| one.words == words)
}

/// The moves of these words, one after the other from the null: each is
/// proposed, gives a candidate that is possible, and gains what it was
/// estimated to gain.
#[track_caller]
fn the_moves(files: &[Vec<u8>], words: &[&str]) -> Proposal {
    let mut library = start();
    let mut last = None;
    for words in words {
        let Some(one) = the_move_on(&library, files, words) else {
            let all: Vec<String> = proposed(&library, files)
                .moves
                .into_iter()
                .map(|one| one.words)
                .collect();
            panic!("no move {words} among {all:#?}");
        };
        holds(&library, &one, files);
        library = one.library.clone();
        last = Some(one);
    }
    last.expect("a move")
}

/// Where the bodies of the records of a file are, and how many bytes each
/// has: for each, the tag of its record.
fn bodies(file: &[u8]) -> Vec<(u8, usize, usize)> {
    let mut all = Vec::new();
    let mut at = 0;
    while at + 3 <= file.len() {
        let length = usize::from(u16::from_be_bytes([file[at + 1], file[at + 2]]));
        all.push((file[at], at + 3, length - 2));
        at += 1 + length;
    }
    all
}

#[test]
fn a_leaf_comes_with_its_stream_and_what_the_fields_before_it_are_worth() {
    // Files of three records. The bodies of the tag 0xa0 start with a byte
    // that says how many bytes the body has.
    let mut random = Random::new(32);
    let file = |random: &mut Random| {
        let body = |random: &mut Random| {
            let len = 8 + random.below(20);
            [&[len as u8 + 1][..], &random.bytes(len)].concat()
        };
        let tags = [0xa0, 0xa1, 0xa0];
        let records = tags.map(|tag| record(tag, &body(random)));
        records.concat()
    };
    let seen: Vec<Vec<u8>> = (0..40).map(|_| file(&mut random)).collect();
    let words = [
        "null/f0: records of a tag of one byte, a length u2be and length - 2 bytes, to the end",
        "null::t0/f2: the bodies of the tag 0xa0 apart",
        "null::t0::t2_160/f0: its first 1 bytes apart",
    ];
    let cut = the_moves(&seen, &words);
    let all = fields(&cut.library, &slices(&seen), ONE).unwrap();
    let leaf = |path: &str| -> &Leaf {
        let leaf = all.iter().find(|leaf| leaf.path == path);
        leaf.unwrap_or_else(|| panic!("no leaf {path}"))
    };
    let of_tag = |tag: u8| {
        let of_file = |(at, file): (usize, &Vec<u8>)| {
            let bodies = bodies(file).into_iter().filter(move |body| body.0 == tag);
            bodies.map(move |(_, start, len)| (at, start, len))
        };
        let all = seen.iter().enumerate().flat_map(of_file);
        all.collect::<Vec<(usize, usize, usize)>>()
    };
    let (first, other) = (of_tag(0xa0), of_tag(0xa1));
    assert_eq!((first.len(), other.len()), (80, 40));
    // What is left of the bodies of the tag 0xa0: its stream is the body,
    // which is where its sequence starts, and the field before it is the
    // first byte of the body, there when there is room for it.
    let rest = leaf("null::t0::t2_160/f1");
    let streams: Vec<(usize, usize)> = first.iter().map(|body| (body.1, body.2)).collect();
    let starts: Vec<usize> = first.iter().map(|body| body.1).collect();
    assert_eq!(rest.context.is, Is::Bytes);
    assert_eq!(rest.context.streams, streams);
    assert_eq!(rest.context.seqs, starts);
    let [before] = &rest.context.before[..] else {
        panic!("{} fields before", rest.context.before.len());
    };
    assert_eq!((before.attr, before.name.as_str()), (0, "f0"));
    assert_eq!((before.is, before.room, before.bytes), (Is::Bytes, true, 1));
    let worth: Vec<Option<(u64, usize)>> = first
        .iter()
        .map(|body| Some((body.2 as u64, body.1)))
        .collect();
    assert_eq!(before.at, worth);
    assert!(!rest.context.more_before && rest.context.on.is_none());
    // The other bodies: their stream is the file, their sequence starts
    // where their record does, and they are read by the tag, which is one
    // of the two numbers before them.
    let body = leaf("null::t0/f2");
    let files: Vec<(usize, usize)> = other.iter().map(|body| (0, seen[body.0].len())).collect();
    let records: Vec<usize> = other.iter().map(|body| body.1 - 3).collect();
    assert_eq!(body.context.streams, files);
    assert_eq!(body.context.seqs, records);
    let u1 = Is::Number(Prim::from_name("u1").unwrap());
    let u2be = Is::Number(Prim::from_name("u2be").unwrap());
    let [tag, length] = &body.context.before[..] else {
        panic!("{} fields before", body.context.before.len());
    };
    assert_eq!((tag.attr, tag.name.as_str(), tag.is), (0, "tag", u1));
    assert_eq!((tag.room, tag.bytes), (false, 1));
    assert_eq!((length.attr, length.name.as_str()), (1, "length"));
    assert_eq!((length.is, length.room, length.bytes), (u2be, false, 2));
    let tags: Vec<Option<(u64, usize)>> = records.iter().map(|at| Some((0xa1, *at))).collect();
    assert_eq!(tag.at, tags);
    let lengths: Vec<Option<(u64, usize)>> = other
        .iter()
        .map(|body| Some((body.2 as u64 + 2, body.1 - 2)))
        .collect();
    assert_eq!(length.at, lengths);
    assert_eq!(body.context.on, Some(0));
    // The tag and the length are numbers that expressions of their
    // sequence name: they are fields, and no leaves of plain bytes.
    let tag = leaf("null::t0/tag");
    assert_eq!((tag.context.is, tag.views.len()), (u1, 120));
    assert_eq!(leaf("null::t0/length").context.is, u2be);
    let plain = leaves(&cut.library, &slices(&seen), ONE).unwrap();
    let paths: Vec<&str> = plain.iter().map(|leaf| leaf.path.as_str()).collect();
    let bytes = ["null::t0/f2", "null::t0::t2_160/f0", "null::t0::t2_160/f1"];
    assert_eq!(paths, bytes);
    assert_eq!(all.len(), 5);
}

#[test]
fn the_fields_before_a_leaf_are_the_nearest_as_many_as_the_bound() {
    // Bytes of any value, cut out one at a time as fields of their own.
    let mut random = Random::new(46);
    let seen: Vec<Vec<u8>> = (0..4).map(|_| random.bytes(40)).collect();
    let mut library = start();
    let mut before = Vec::new();
    for field in 0..17 {
        let words = format!("null/f{field}: its first 1 bytes apart");
        let cut = the_move_on(&library, &seen, &words).expect("a cut");
        library = cut.library;
        let all = fields(&library, &slices(&seen), ONE).unwrap();
        let last = all.last().expect("a leaf");
        let first = last.context.before.first().map(|one| one.name.clone());
        before.push((last.context.before.len(), first, last.context.more_before));
    }
    // Sixteen fields before the leaf are all looked at. Of seventeen, the
    // first is not, and it is told.
    assert_eq!(before[15], (16, Some("f0".into()), false));
    assert_eq!(before[16], (16, Some("f1".into()), true));
}

/// The moves of one kind that are proposed on a description.
fn of_kind(library: &Library, files: &[Vec<u8>], kind: Kind) -> Vec<String> {
    let moves = proposed(library, files).moves.into_iter();
    moves
        .filter(|one| one.kind == kind)
        .map(|one| one.words)
        .collect()
}

/// How many of the files never seen a description reads.
fn read(library: &Library, seen: &[Vec<u8>], held: &[Vec<u8>]) -> usize {
    let (seen, held) = (slices(seen), slices(held));
    let files = Files {
        seen: &seen,
        held: &held,
    };
    score(library, &files).expect("possible").held.possible
}

/// What a field of a description costs on files: what it is, and its bits.
fn paid(library: &Library, seen: &[Vec<u8>], path: &str) -> (String, f64) {
    let seen = slices(seen);
    let files = Files {
        seen: &seen,
        held: &[],
    };
    let score = score(library, &files).expect("possible");
    let field = score.fields.iter().find(|field| field.path == path);
    let field = field.unwrap_or_else(|| panic!("no field {path}"));
    (field.what.clone(), field.bits)
}

/// Files of a number of two bytes and of bytes of any value: the number is
/// what `number` makes of how many bytes the file has.
fn counted(files: usize, le: bool, number: impl Fn(usize) -> usize) -> Vec<Vec<u8>> {
    let mut random = Random::new(31);
    let file = |random: &mut Random| {
        let len = 5 + random.below(40);
        let number = number(2 + len) as u16;
        let number = match le {
            true => number.to_le_bytes(),
            false => number.to_be_bytes(),
        };
        [&number[..], &random.bytes(len)].concat()
    };
    (0..files).map(|_| file(&mut random)).collect()
}

const FIRST_TWO: &str = "null/f0: its first 2 bytes apart";

#[test]
fn the_size_of_its_stream_is_a_number_that_costs_nothing() {
    // A number that is the size of the file.
    let seen = counted(12, false, |size| size);
    let words = "null/f0: the size of its stream, u2be";
    let whole = the_moves(&seen, &[FIRST_TWO, words]);
    assert_eq!(
        (
            whole.kind,
            whole.claims(),
            whole.claim.as_ref().unwrap().files
        ),
        (Kind::Whole, Some(Kind::Whole), 12)
    );
    let said = "f0: u2be, when there is room, the size of its stream\nf1: bytes [to the end]\n";
    assert_eq!(outline(&whole.library), said);
    // The decoder knows the size: the number is given, and costs nothing.
    assert_eq!(
        paid(&whole.library, &seen, "null/f0"),
        ("constant".into(), 0.0)
    );
    // A file whose number is not its size is refused: it is a claim.
    let held = [&b"\x00\x05abc"[..], b"\x00\x06abc", b"\x00\x02", b""].map(<[u8]>::to_vec);
    assert_eq!(read(&whole.library, &seen, &held), 3);
    // On the number that the bytes were made already, it is the same.
    let number = the_moves(&seen, &[FIRST_TWO, "null/f0: a number, u2be", words]);
    assert_eq!(number.library, whole.library);
    // A number is changed by the moves that take one, and by no other.
    let number = the_moves(&seen, &[FIRST_TWO, "null/f0: a number, u2be"]);
    let moves = proposed(&number.library, &seen).moves;
    let of_number = |one: &&Proposal| one.words.starts_with("null/f0: ");
    let kinds: Vec<Kind> = moves.iter().filter(of_number).map(|one| one.kind).collect();
    assert!(kinds.contains(&Kind::Whole), "{kinds:?}");
    let takes = |kind: &Kind| matches!(kind, Kind::Whole | Kind::Bits | Kind::Within);
    assert!(kinds.iter().all(takes), "{kinds:?}");
    // A number that is the size less a constant, and the lowest byte
    // first.
    let seen = counted(12, false, |size| size - 6);
    let whole = the_moves(
        &seen,
        &[FIRST_TWO, "null/f0: the size of its stream less 6, u2be"],
    );
    let said =
        "f0: u2be, when there is room, the size of its stream less 6\nf1: bytes [to the end]\n";
    assert_eq!(outline(&whole.library), said);
    assert_eq!(
        paid(&whole.library, &seen, "null/f0"),
        ("constant".into(), 0.0)
    );
    let seen = counted(12, true, |size| size - 2);
    let whole = the_moves(
        &seen,
        &[FIRST_TWO, "null/f0: the size of its stream less 2, u2le"],
    );
    assert!(outline(&whole.library).starts_with("f0: u2le, when there is room, the size"));
    // A number that says more than its stream has, by a constant.
    let seen = counted(12, false, |size| size + 7);
    let words = "null/f0: the size of its stream plus 7, u2be";
    let whole = the_moves(&seen, &[FIRST_TWO, words]);
    let said =
        "f0: u2be, when there is room, the size of its stream plus 7\nf1: bytes [to the end]\n";
    assert_eq!(outline(&whole.library), said);
    assert_eq!(
        paid(&whole.library, &seen, "null/f0"),
        ("constant".into(), 0.0)
    );
}

#[test]
fn a_number_that_is_not_the_size_of_its_stream_is_no_whole() {
    let none = |seen: &[Vec<u8>]| {
        let cut = the_moves(seen, &[FIRST_TWO]);
        assert_eq!(of_kind(&cut.library, seen, Kind::Whole), [""; 0]);
        let number = the_move_on(&cut.library, seen, "null/f0: a number, u2be");
        let number = number.expect("a number");
        assert_eq!(of_kind(&number.library, seen, Kind::Whole), [""; 0]);
    };
    // A number that follows no rule, and one that is twice the size.
    none(&counted(12, false, |size| size * 7 % 5));
    none(&counted(12, false, |size| 2 * size));
    // Files that all have the same size: the number takes one value, and
    // is the size of nothing.
    let mut same = counted(12, false, |_| 12);
    same.iter_mut().for_each(|file| file.truncate(12));
    none(&same);
    // Two files of two sizes are enough, and one file is not.
    let seen = counted(12, false, |size| size);
    let two: Vec<Vec<u8>> = seen.iter().take(2).cloned().collect();
    assert_ne!(two[0].len(), two[1].len());
    the_moves(&two, &[FIRST_TWO, "null/f0: the size of its stream, u2be"]);
    let cut = the_moves(&two, &[FIRST_TWO]);
    assert_eq!(of_kind(&cut.library, &two[..1], Kind::Whole), [""; 0]);
    // A leaf that is two bytes in one file and more in the others is no
    // number: it starts with one, whose first byte is always nothing.
    let mut longer = counted(12, false, |size| size);
    longer[0] = vec![0, 2];
    let starts = "null/f0: starts with the size of its stream, u2be";
    let second = "null/f0: after 1 bytes, the size of its stream, u1";
    assert_eq!(of_kind(&start(), &longer, Kind::Whole), [starts, second]);
}

#[test]
fn the_size_of_a_stream_is_found_near_the_start_of_a_leaf() {
    // So many bytes of any value, the size of the file less three, and
    // bytes of any value. The number takes many values: cut out alone it
    // gains nothing.
    let after = |before: usize, width: usize| {
        let mut random = Random::new(52);
        let file = |random: &mut Random| {
            let len = 10 + random.below(200);
            let number = (before + width + len - 3) as u32;
            let number = &number.to_le_bytes()[..width];
            [&random.bytes(before), number, &random.bytes(len)].concat()
        };
        let files: Vec<Vec<u8>> = (0..48).map(|_| file(&mut random)).collect();
        files
    };
    let seen = after(0, 1);
    let words = "null/f0: starts with the size of its stream less 3, u1";
    assert_eq!(of_kind(&start(), &seen, Kind::Whole), [words]);
    let whole = the_moves(&seen, &[words]);
    let lines = "f0: u1, the size of its stream less 3\nf1: bytes [to the end]\n";
    assert_eq!(outline(&whole.library), lines);
    // After as many bytes as a cut takes at most, and no further.
    let seen = after(8, 2);
    let words = "null/f0: after 8 bytes, the size of its stream less 3, u2le";
    let whole = the_moves(&seen, &[words]);
    let lines = "f0: bytes [8]\nf1: u2le, the size of its stream less 3\nf2: bytes [to the end]\n";
    assert_eq!(outline(&whole.library), lines);
    let claim = whole.claim.as_ref().expect("a claim");
    assert_eq!((claim.kind, claim.field.as_str()), (Kind::Whole, "null/f1"));
    assert_eq!(claim.determined_bits_a_file, 16.0);
    assert_eq!(of_kind(&start(), &after(9, 2), Kind::Whole), [""; 0]);
    // A file too short for the number, or whose number says otherwise, is
    // refused.
    let mut held = vec![seen[0].clone(), seen[1].clone(), seen[2][..9].to_vec()];
    held[1].push(0);
    assert_eq!(read(&whole.library, &seen, &held), 1);
    // The size is that of the stream, not of the file: the body of a record
    // is a leaf of a size, and what a tag says of it a stream of its own.
    let mut random = Random::new(53);
    let file = |random: &mut Random| {
        let one = |random: &mut Random| {
            let tag = [0xa0, 0xa1][random.below(2)];
            let len = 6 + random.below(30);
            let body = match tag {
                0xa0 => [&[len as u8 + 1][..], &random.bytes(len)].concat(),
                _ => random.bytes(len),
            };
            record(tag, &body)
        };
        (0..4).map(|_| one(random)).collect::<Vec<_>>().concat()
    };
    let seen: Vec<Vec<u8>> = (0..40).map(|_| file(&mut random)).collect();
    let words = [
        "null/f0: records of a tag of one byte, a length u2be and length - 2 bytes, to the end",
        "null::t0/f2: the bodies of the tag 0xa0 apart",
        "null::t0::t2_160/f0: starts with the size of its stream, u1",
    ];
    the_moves(&seen, &words);
}

#[test]
fn the_length_of_a_record_that_is_the_size_of_its_stream_keeps_its_name() {
    // Files of one record: its length is the size of the file less the
    // byte of its tag.
    let mut random = Random::new(45);
    let file = |random: &mut Random| {
        let len = 10 + random.below(40);
        record([0xa0, 0xa1][random.below(2)], &random.bytes(len))
    };
    let seen: Vec<Vec<u8>> = (0..60).map(|_| file(&mut random)).collect();
    let words = [
        "null/f0: records of a tag of one byte, a length u2be and length - 2 bytes, to the end",
        "null::t0/length: the size of its stream less 1, u2be",
    ];
    let whole = the_moves(&seen, &words);
    // The body is as long as the length says still.
    let lines = [
        "f0: structure, repeated to the end",
        "  tag: u1",
        "  length: u2be, the size of its stream less 1",
        "  f2: bytes [length - 2]",
        "",
    ];
    assert_eq!(outline(&whole.library), lines.join("\n"));
    assert_eq!(
        paid(&whole.library, &seen, "null::t0/length"),
        ("constant".into(), 0.0)
    );
    // The length is named by the size of the body: it is not cut in bits.
    // The tag is named by nothing: it may be.
    let chain = the_moves(&seen, &words[..1]);
    let bits = of_kind(&chain.library, &seen, Kind::Bits);
    let of_length = |words: &String| words.starts_with("null::t0/length: ");
    assert!(!bits.iter().any(of_length), "{bits:?}");
    // The shapes refuse it, which is counted.
    let refused = proposed(&chain.library, &seen).refused;
    assert_eq!(refused, BTreeMap::from([(Kind::Bits, 1)]));
}

#[test]
fn the_tag_that_stops_a_chain_keeps_its_place() {
    // Records until one of the tag 0xee: the tag is named by what stops
    // the chain, in the type above its own.
    let seen = common::recorded(&mut Random::new(5), 48, false);
    let words = "null/f0: after 2 bytes, records of a tag of one byte, a length u2be and \
                 length - 2 bytes, until the tag 0xee";
    let chain = the_moves(&seen, &[words]);
    let proposed_there = proposed(&chain.library, &seen);
    let cut = |one: &Proposal| one.kind == Kind::Bits && one.words.starts_with("null::t1/");
    assert!(!proposed_there.moves.iter().any(cut));
    // The shapes refuse the cut that is drafted there.
    assert_eq!(proposed_there.refused, BTreeMap::from([(Kind::Bits, 1)]));
    // In a chain that goes to the end, nothing names the tag.
    let seen = common::recorded(&mut Random::new(5), 48, false);
    let ended: Vec<Vec<u8>> = seen
        .iter()
        .map(|file| file[2..file.len() - 41].to_vec())
        .collect();
    let words =
        "null/f0: records of a tag of one byte, a length u2be and length - 2 bytes, to the end";
    let chain = the_moves(&ended, &[words]);
    let refused = proposed(&chain.library, &ended).refused;
    assert_eq!(refused, BTreeMap::from([(Kind::Bits, 1)]));
}

#[test]
fn the_stream_of_a_number_is_the_structure_that_holds_it() {
    // Files of three records, whose bodies start with a byte that says how
    // many bytes the body has.
    let mut random = Random::new(32);
    let file = |random: &mut Random| {
        let body = |random: &mut Random| {
            let len = 8 + random.below(20);
            [&[len as u8 + 1][..], &random.bytes(len)].concat()
        };
        let tags = [0xa0, 0xa1, 0xa0];
        let records = tags.map(|tag| record(tag, &body(random)));
        records.concat()
    };
    let seen: Vec<Vec<u8>> = (0..40).map(|_| file(&mut random)).collect();
    let words = [
        "null/f0: records of a tag of one byte, a length u2be and length - 2 bytes, to the end",
        "null::t0/f2: the bodies of the tag 0xa0 apart",
        "null::t0::t2_160/f0: its first 1 bytes apart",
        "null::t0::t2_160/f0: the size of its stream, u1",
    ];
    let whole = the_moves(&seen, &words);
    assert_eq!(
        (whole.claims(), whole.claim.as_ref().unwrap().files),
        (Some(Kind::Whole), 40)
    );
    let lines = [
        "f0: structure, repeated to the end",
        "  tag: u1",
        "  length: u2be",
        "  f2: by tag [length - 2]",
        "    0xa0:",
        "      f0: u1, when there is room, the size of its stream",
        "      f1: bytes [to the end]",
        "    else: bytes",
        "",
    ];
    assert_eq!(outline(&whole.library), lines.join("\n"));
    // The body of a record is read by its tag, or by its length: once it
    // is read by its length, its cases are values of the length.
    let chain = the_moves(&seen, &words[..1]);
    let by = of_kind(&chain.library, &seen, Kind::Switch);
    let by_length = by.iter().find(|words| words.contains("read by length"));
    let by_length = the_move_on(&chain.library, &seen, by_length.expect("by length"));
    let by_length = by_length.expect("the move");
    holds(&chain.library, &by_length, &seen);
    assert!(outline(&by_length.library).contains("  f2: by length [length - 2]\n"));
    let cases = of_kind(&by_length.library, &seen, Kind::Case);
    let of_length = |words: &String| words.starts_with("null::t0/f2: the bytes of length 0x");
    assert!(
        !cases.is_empty() && cases.iter().all(of_length),
        "{cases:?}"
    );
    let case = the_move_on(&by_length.library, &seen, &cases[0]).expect("a case");
    holds(&by_length.library, &case, &seen);
}

/// A description of one byte, then bytes to the end: the byte is there
/// whatever the file.
fn one_byte() -> Library {
    let sized = |size: Size| Attr {
        extent: Some(Extent::Sized {
            size,
            terminator: None,
            pad_right: None,
        }),
        ..Attr::new(What::Bytes)
    };
    let named = |id: &str, attr: Attr| Attr {
        id: Some(id.into()),
        ..attr
    };
    let first = Type {
        id: "null".into(),
        seq: vec![
            named("f0", sized(Size::Bytes(Expr::Int(1)))),
            named("f1", sized(Size::ToEnd)),
        ],
        ..Type::default()
    };
    Library::alone(first)
}

/// Files of one byte made of fields of bits, the first highest, and of
/// bytes of any value: each field has so many bits and takes its values
/// among these.
fn of_bits(files: usize, fields: &[(u32, &[u8])]) -> Vec<Vec<u8>> {
    let mut random = Random::new(33);
    let file = |random: &mut Random| {
        let mut byte = 0u16;
        for (width, values) in fields {
            byte = byte << width | u16::from(values[random.below(values.len())]);
        }
        [&[byte as u8][..], &random.bytes(12)].concat()
    };
    (0..files).map(|_| file(&mut random)).collect()
}

const FIRST_ONE: &str = "null/f0: its first 1 bytes apart";

/// Four bits of four values, then four bits of four others: what one is
/// says nothing of the other, so the two cost least cut where they meet.
const TWO_FIELDS: [(u32, &[u8]); 2] = [(4, &[1, 2, 6, 9]), (4, &[3, 5, 10, 12])];

#[test]
fn a_byte_of_two_fields_is_cut_where_they_cost_least() {
    let seen = of_bits(300, &TWO_FIELDS);
    let words = "null/f0: 4 bits and 4 bits";
    let bits = the_moves(&seen, &[FIRST_ONE, words]);
    let lines = "f0: 4 bits, when there is room\nf1: 4 bits\nf2: bytes [to the end]\n";
    assert_eq!(outline(&bits.library), lines);
    // The byte was there when there was room for it. The second field of
    // bits cannot say so: the two claim that the byte is there.
    assert_eq!(
        (bits.kind, bits.claims(), bits.claim.as_ref().unwrap().files),
        (Kind::Bits, Some(Kind::Bits), 300)
    );
    let held = [&b"\x23abc"[..], b"\x23", b""].map(<[u8]>::to_vec);
    assert_eq!(read(&bits.library, &seen, &held), 2);
    // On a byte that is there whatever the file, they claim nothing.
    let plain = the_move_on(&one_byte(), &seen, words).expect("bits");
    holds(&one_byte(), &plain, &seen);
    assert_eq!((plain.kind, plain.claims()), (Kind::Bits, None));
    let lines = "f0: 4 bits\nf1: 4 bits\nf2: bytes [to the end]\n";
    assert_eq!(outline(&plain.library), lines);
    // On the number that the byte was made, they are the same.
    let number = the_moves(&seen, &[FIRST_ONE, "null/f0: a number, u1", words]);
    assert_eq!(number.library, bits.library);
    // A number is changed by the moves that take one, and by no other.
    let number = the_moves(&seen, &[FIRST_ONE, "null/f0: a number, u1"]);
    let moves = proposed(&number.library, &seen).moves;
    let of_number = |one: &&Proposal| one.words.starts_with("null/f0: ");
    let kinds: Vec<Kind> = moves.iter().filter(of_number).map(|one| one.kind).collect();
    assert_eq!(kinds, [Kind::Bits, Kind::Within, Kind::OneOf]);
    // One cut is proposed, and no other.
    let cut = the_moves(&seen, &[FIRST_ONE]);
    assert_eq!(of_kind(&cut.library, &seen, Kind::Bits), [words]);
}

#[test]
fn a_field_of_bits_is_cut_again() {
    // Three bits of three values, two bits of two, three bits of four:
    // what one is says nothing of the others.
    let fields: [(u32, &[u8]); 3] = [(3, &[1, 2, 6]), (2, &[0, 3]), (3, &[1, 2, 5, 7])];
    let seen = of_bits(300, &fields);
    let first = the_moves(&seen, &[FIRST_ONE]);
    let mut library = first.library.clone();
    for _ in 0..2 {
        let moves = proposed(&library, &seen).moves;
        let cuts: Vec<&Proposal> = moves.iter().filter(|one| one.kind == Kind::Bits).collect();
        let [cut] = cuts[..] else {
            panic!("{} cuts of bits", cuts.len());
        };
        holds(&library, cut, &seen);
        // The second cut is of bits that claimed already that their byte
        // is there, or that have no condition: it claims nothing.
        let again = library != first.library;
        assert_eq!(cut.claims().is_none(), again, "{}", cut.words);
        library = cut.library.clone();
    }
    let lines = "f0: 3 bits, when there is room\nf1: 2 bits\nf2: 3 bits\nf3: bytes [to the end]\n";
    assert_eq!(outline(&library), lines);
    // Each is one leaf, in a row of three, which the bytes are next to.
    let fields = trame_search::views::fields(&library, &slices(&seen), ONE).unwrap();
    let rows: Vec<(&str, usize, usize)> = fields
        .iter()
        .map(|leaf| (leaf.path.as_str(), leaf.context.row, leaf.views.len()))
        .collect();
    let leaves = [
        ("null/f0", 3, 300),
        ("null/f1", 3, 300),
        ("null/f2", 3, 300),
        ("null/f3", 3, 300),
    ];
    assert_eq!(rows, leaves);
    // No field of these costs less in two.
    assert_eq!(of_kind(&library, &seen, Kind::Bits), [""; 0]);
}

#[test]
fn a_byte_that_costs_no_less_in_two_is_not_cut() {
    // A number that is always the same, and one of two values whose bits
    // all change together: each half would say what the other says.
    for values in [&[0x45][..], &[0x00, 0xff]] {
        let seen = of_bits(200, &[(8, values)]);
        let number = the_moves(&seen, &[FIRST_ONE, "null/f0: a number, u1"]);
        assert_eq!(of_kind(&number.library, &seen, Kind::Bits), [""; 0]);
    }
    // The same as plain bytes, in files enough for the coder of bytes to
    // have learnt the two values.
    let seen = of_bits(1500, &[(8, &[0x00, 0xff])]);
    let cut = the_moves(&seen, &[FIRST_ONE]);
    assert_eq!(of_kind(&cut.library, &seen, Kind::Bits), [""; 0]);
    // One byte in every file, of a leaf whose size nothing fixes: no bits.
    let ones: Vec<Vec<u8>> = of_bits(300, &TWO_FIELDS)
        .into_iter()
        .map(|file| file[..1].to_vec())
        .collect();
    assert_eq!(of_kind(&start(), &ones, Kind::Bits), [""; 0]);
    assert_eq!(of_kind(&start(), &ones, Kind::Number).len(), 1);
    // Bytes of more than two: no bits, even where one byte or two that
    // are always the same would cost less so.
    let mut random = Random::new(46);
    let same: Vec<Vec<u8>> = (0..200)
        .map(|_| [&[7, 7, 7][..], &random.bytes(12)].concat())
        .collect();
    let cut = the_moves(&same, &["null/f0: its first 3 bytes apart"]);
    assert_eq!(of_kind(&cut.library, &same, Kind::Bits), [""; 0]);
    let cut = the_moves(&same, &[FIRST_TWO]);
    assert_eq!(of_kind(&cut.library, &same, Kind::Bits).len(), 1);
    // Bytes of more than two: no bits, whatever they are.
    let seen = of_bits(300, &TWO_FIELDS);
    let cut = the_moves(&seen, &["null/f0: its first 3 bytes apart"]);
    assert_eq!(of_kind(&cut.library, &seen, Kind::Bits), [""; 0]);
}

/// Files of `before` bytes of two values, a number of one byte, a part of
/// `times` times the number less `less` bytes, of two values, and bytes of
/// any value. The number is one of `numbers`.
fn parted(files: usize, before: usize, numbers: &[u8], times: usize, less: usize) -> Vec<Vec<u8>> {
    let mut random = Random::new(34);
    let file = |random: &mut Random| {
        let number = numbers[random.below(numbers.len())];
        let part = (times * usize::from(number)).saturating_sub(less);
        let len = 10 + random.below(20);
        [
            &random.among(&[0xe0, 0xe1], before)[..],
            &[number],
            &random.among(&[0, 1], part),
            &random.bytes(len),
        ]
        .concat()
    };
    (0..files).map(|_| file(&mut random)).collect()
}

#[test]
fn the_first_bytes_of_a_leaf_are_as_many_as_a_number_before_it_says() {
    // Four times the number.
    let seen = parted(60, 0, &[1, 2, 3, 5], 4, 0);
    let words = "null/f1: its first 4 * f0 bytes apart, f0 being a number, u1";
    let sized = the_moves(&seen, &[FIRST_ONE, words]);
    assert_eq!(
        (
            sized.kind,
            sized.claims(),
            sized.claim.as_ref().unwrap().files
        ),
        (Kind::Sized, Some(Kind::Sized), 60)
    );
    let lines = "f0: u1, when there is room\nf1: bytes [4 * f0]\nf2: bytes [to the end]\n";
    assert_eq!(outline(&sized.library), lines);
    // A file that has fewer bytes than its number says is refused.
    let held = [&b"\x01abcd"[..], b"\x01abcdef", b"\x02abcdef"].map(<[u8]>::to_vec);
    assert_eq!(read(&sized.library, &seen, &held), 2);
    // On the number that the byte was made already, the same.
    let number = "null/f0: a number, u1";
    let same = the_moves(
        &seen,
        &[FIRST_ONE, number, "null/f1: its first 4 * f0 bytes apart"],
    );
    assert_eq!(same.library, sized.library);
    // The part is a leaf, and what is left is one: moves change them.
    let moves = proposed(&sized.library, &seen).moves;
    assert!(moves.iter().any(|one| one.words.starts_with("null/f1: ")));
    assert!(moves.iter().any(|one| one.words.starts_with("null/f2: ")));
    // The number counts itself: twice the number, less the bytes from its
    // start to the leaf.
    let seen = parted(60, 1, &[2, 3, 4, 6], 2, 1);
    let second = "null/f1: its first 1 bytes apart";
    let words = "null/f2: its first 2 * f1 - 1 bytes apart, f1 being a number, u1";
    let sized = the_moves(&seen, &[FIRST_ONE, second, words]);
    assert!(outline(&sized.library).contains("f2: bytes [2 * f1 - 1]\n"));
    // The number counts from the start of its sequence: less the bytes
    // from there to the leaf.
    let seen = parted(60, 1, &[2, 3, 4, 6], 2, 2);
    let words = "null/f2: its first 2 * f1 - 2 bytes apart, f1 being a number, u1";
    let sized = the_moves(&seen, &[FIRST_ONE, second, words]);
    assert!(outline(&sized.library).contains("f2: bytes [2 * f1 - 2]\n"));
    // The number itself, and eight times.
    let seen = parted(60, 0, &[3, 4, 9], 1, 0);
    let words = "null/f1: its first f0 bytes apart, f0 being a number, u1";
    let sized = the_moves(&seen, &[FIRST_ONE, words]);
    assert!(outline(&sized.library).contains("f1: bytes [f0]\n"));
    let seen = parted(60, 0, &[1, 2, 3], 8, 0);
    let words = "null/f1: its first 8 * f0 bytes apart, f0 being a number, u1";
    the_moves(&seen, &[FIRST_ONE, words]);
}

#[test]
fn a_number_that_sizes_nothing_gives_no_part() {
    let none = |seen: &[Vec<u8>]| {
        let cut = the_moves(seen, &[FIRST_ONE]);
        assert_eq!(of_kind(&cut.library, seen, Kind::Sized), [""; 0]);
    };
    // A number that says more bytes than the leaf has, in one file.
    let mut seen = parted(60, 0, &[1, 2, 3, 5], 4, 0);
    seen[7][0] = 200;
    none(&seen);
    // A number that takes one value.
    none(&parted(60, 0, &[3], 4, 0));
    // One file.
    let seen = parted(60, 0, &[1, 2, 3, 5], 4, 0);
    let cut = the_moves(&seen, &[FIRST_ONE]);
    assert_eq!(of_kind(&cut.library, &seen[..1], Kind::Sized), [""; 0]);
    // A part that is the whole leaf in every file tells nothing more: the
    // number says how many bytes follow it, and there are no others.
    let mut random = Random::new(40);
    let file = |random: &mut Random| {
        let number = 3 + random.below(20);
        [&[number as u8][..], &random.among(&[0, 1], number)].concat()
    };
    let seen: Vec<Vec<u8>> = (0..600).map(|_| file(&mut random)).collect();
    let cut = the_moves(&seen, &[FIRST_ONE]);
    let all_but_one = "null/f1: its first f0 - 1 bytes apart, f0 being a number, u1";
    assert_eq!(of_kind(&cut.library, &seen, Kind::Sized), [all_but_one]);
}

#[test]
fn a_small_number_before_bytes_that_change_elsewhere_is_no_size() {
    // A byte of 20 to 27, then `bytes` of two values, as many as it says or
    // as many as are drawn apart from it, then bytes of any value.
    let files = |bytes: &dyn Fn(usize, &mut Random) -> usize| {
        let mut random = Random::new(51);
        let file = |random: &mut Random| {
            let number = 20 + random.below(8);
            let bytes = bytes(number, random);
            [
                &[number as u8][..],
                &random.among(&[0, 1], bytes),
                &random.bytes(300),
            ]
            .concat()
        };
        let files: Vec<Vec<u8>> = (0..48).map(|_| file(&mut random)).collect();
        files
    };
    let sizes = |seen: &[Vec<u8>]| {
        let cut = the_moves(seen, &[FIRST_ONE]);
        let withheld = &proposed(&cut.library, seen).withheld;
        let sizes = of_kind(&cut.library, seen, Kind::Sized);
        (sizes, withheld.contains_key(&Kind::Sized))
    };
    let as_said = "null/f1: its first f0 bytes apart, f0 being a number, u1";
    // As many as it says: the bytes show it.
    let (told, _) = sizes(&files(&|number, _| number));
    assert_eq!(told[0], as_said);
    // Sixty to ninety-nine: a cut after 20 bytes in every file tells as
    // much of them, and it is counted that the sizes are not told.
    let none = (Vec::<String>::new(), true);
    let far = files(&|_, random| 60 + random.below(40));
    assert_eq!(sizes(&far), none);
    // Always 24: the number is near it in every file, and a cut at one
    // place is what holds.
    assert_eq!(sizes(&files(&|_, _| 24)), none);
    // Nothing changes: the bytes are alike on both sides.
    assert_eq!(sizes(&files(&|_, _| 0)), none);
    // No candidate of a search tells one.
    let limits = Limits {
        budget: 60,
        threads: ONE,
        ..Limits::default()
    };
    let found = search(&slices(&far), &[], &limits).unwrap();
    let claims: Vec<Kind> = found
        .kept
        .iter()
        .flat_map(|one| one.claims.iter().map(|claim| claim.kind))
        .collect();
    assert!(!claims.contains(&Kind::Sized));
}

#[test]
fn the_sizes_that_cost_least_are_proposed_and_it_is_told_when_there_are_more() {
    // Four times the number: so are twice, once, and each less the byte
    // of the number.
    let seen = parted(60, 0, &[1, 2, 3, 5], 4, 0);
    let cut = the_moves(&seen, &[FIRST_ONE]);
    let all = proposed(&cut.library, &seen);
    let sized: Vec<&Proposal> = all
        .moves
        .iter()
        .filter(|one| one.kind == Kind::Sized)
        .collect();
    // Four are looked at, and two of them are shown by the files.
    assert_eq!((sized.len(), all.withheld[&Kind::Sized]), (2, 2));
    assert_eq!(all.reached.of("sized"), 1);
    let best = "null/f1: its first 4 * f0 bytes apart, f0 being a number, u1";
    assert_eq!(sized[0].words, best);
    // A number that is far from the leaf by more bytes in a file than in
    // another counts no bytes before the leaf: the sizes are so many
    // times the number, four of them and no others.
    let mut random = Random::new(41);
    let half: Vec<u8> = (0..128).collect();
    let file = |random: &mut Random| {
        let number = 2 + random.below(5);
        [
            &[number as u8][..],
            &random.among(&[0, 1], number),
            &random.among(&half, number),
            &random.bytes(50),
        ]
        .concat()
    };
    let seen: Vec<Vec<u8>> = (0..200).map(|_| file(&mut random)).collect();
    let part = "null/f1: its first f0 bytes apart, f0 being a number, u1";
    let parted = the_moves(&seen, &[FIRST_ONE, part]);
    let all = proposed(&parted.library, &seen);
    let of_rest = |one: &&Proposal| one.kind == Kind::Sized && one.words.starts_with("null/f2: ");
    let sized = all.moves.iter().filter(of_rest);
    let sized: Vec<&str> = sized.map(|one| one.words.as_str()).collect();
    assert_eq!(sized, ["null/f2: its first f0 bytes apart"]);
    // The three others are withheld, with those of the first part.
    assert!(all.withheld[&Kind::Sized] >= 3);
    assert_eq!(all.reached.of("sized"), 0);
}

#[test]
fn a_size_is_looked_for_in_the_fields_before_a_leaf_as_far_as_the_bound() {
    // A number, so many bytes of two values, each cut out as a field of
    // its own, then as many bytes as the number says.
    let far = |between: usize| {
        let mut random = Random::new(48);
        let file = |random: &mut Random| {
            let number = [1u8, 2, 3][random.below(3)];
            let len = 10 + random.below(20);
            [
                &[number][..],
                &random.among(&[0xe0, 0xe1], between),
                &random.among(&[0, 1], usize::from(number)),
                &random.bytes(len),
            ]
            .concat()
        };
        let seen: Vec<Vec<u8>> = (0..60).map(|_| file(&mut random)).collect();
        let mut library = start();
        for field in 0..=between {
            let words = format!("null/f{field}: its first 1 bytes apart");
            let cut = the_move_on(&library, &seen, &words).expect("a cut");
            library = cut.library;
        }
        let all = proposed(&library, &seen);
        let by_first =
            |one: &Proposal| one.kind == Kind::Sized && one.words.contains(" f0 bytes apart");
        (all.moves.iter().any(by_first), all.reached.of("before"))
    };
    // Sixteen fields before the leaf: the first is one of them.
    assert_eq!(far(15), (true, 0));
    // Seventeen: the nearest sixteen are looked at, and it is told.
    assert_eq!(far(16), (false, 1));
}

#[test]
fn a_part_is_sized_by_a_number_of_two_bytes_of_either_order() {
    // A number of two bytes, the lowest first, and as many bytes of two
    // values: read the highest first it says more bytes than there are.
    let mut random = Random::new(42);
    let file = |random: &mut Random| {
        let number = [3u16, 260][random.below(2)];
        let len = 10 + random.below(20);
        [
            &number.to_le_bytes()[..],
            &random.among(&[0, 1], usize::from(number)),
            &random.bytes(len),
        ]
        .concat()
    };
    let seen: Vec<Vec<u8>> = (0..40).map(|_| file(&mut random)).collect();
    let words = "null/f1: its first f0 bytes apart, f0 being a number, u2le";
    let sized = the_moves(&seen, &[FIRST_TWO, words]);
    let lines = "f0: u2le, when there is room\nf1: bytes [f0]\nf2: bytes [to the end]\n";
    assert_eq!(outline(&sized.library), lines);
    let cut = the_moves(&seen, &[FIRST_TWO]);
    let all = of_kind(&cut.library, &seen, Kind::Sized);
    assert!(all.iter().all(|words| words.ends_with("u2le")), "{all:?}");
}

#[test]
fn a_size_follows_the_field_that_it_names_and_the_field_keeps_its_place() {
    // Two bytes of two values, the number, and the part.
    let seen = parted(60, 2, &[2, 3, 4, 6], 2, 1);
    let words = [
        "null/f0: its first 2 bytes apart",
        "null/f1: its first 1 bytes apart",
        "null/f2: its first 2 * f1 - 1 bytes apart, f1 being a number, u1",
    ];
    let sized = the_moves(&seen, &words);
    // The number is named by the size: it is not cut in bits.
    let bits = of_kind(&sized.library, &seen, Kind::Bits);
    let of_number = |words: &String| words.starts_with("null/f1: ");
    assert!(!bits.iter().any(of_number), "{bits:?}");
    // A move that puts a field before the number: the size names the
    // number where it is now.
    let cut = the_move_on(&sized.library, &seen, FIRST_ONE).expect("a cut");
    holds(&sized.library, &cut, &seen);
    let lines = [
        "f0: bytes [1], when there is room",
        "f1: bytes [1], when there is room",
        "f2: u1, when there is room",
        "f3: bytes [2 * f2 - 1]",
        "f4: bytes [to the end]",
        "",
    ];
    assert_eq!(outline(&cut.library), lines.join("\n"));
    // The same for the field that bytes are read by.
    let words = [
        "null/f0: its first 2 bytes apart",
        "null/f1: its first 1 bytes apart",
    ];
    let before = the_moves(&seen, &words);
    let by = of_kind(&before.library, &seen, Kind::Switch);
    let by_number = by.iter().find(|words| words.contains("read by f1"));
    let switch = the_move_on(&before.library, &seen, by_number.expect("by the number"));
    let switch = switch.expect("the move");
    holds(&before.library, &switch, &seen);
    // Seven bytes are left out of the cases here: the leaf is the fourth
    // field.
    let said = outline(&switch.library);
    assert!(said.contains("f3: by f1 [to the end]\n"), "{said}");
    let cut = the_move_on(&switch.library, &seen, FIRST_ONE).expect("a cut");
    holds(&switch.library, &cut, &seen);
    let said = outline(&cut.library);
    assert!(said.contains("f4: by f2 [to the end]\n"), "{said}");
    // Its cases are still values of the number.
    let cases = of_kind(&cut.library, &seen, Kind::Case);
    let of_number = |words: &String| words.starts_with("null/f4: the bytes of f2 0x");
    assert!(
        !cases.is_empty() && cases.iter().all(of_number),
        "{cases:?}"
    );
}

#[test]
fn a_number_that_is_given_sizes_a_part_still() {
    // A number that is the size of the file less four, then as many bytes
    // as the number less one, of two values, and four bytes of any value.
    let mut random = Random::new(38);
    let file = |random: &mut Random| {
        let number = 3 + random.below(30);
        [
            &[number as u8][..],
            &random.among(&[0, 1], number - 1),
            &random.bytes(4),
        ]
        .concat()
    };
    let seen: Vec<Vec<u8>> = (0..60).map(|_| file(&mut random)).collect();
    let words = [
        FIRST_ONE,
        "null/f0: the size of its stream less 4, u1",
        "null/f1: its first f0 - 1 bytes apart",
    ];
    let sized = the_moves(&seen, &words);
    let lines = [
        "f0: u1, when there is room, the size of its stream less 4",
        "f1: bytes [f0 - 1]",
        "f2: bytes [to the end]",
        "",
    ];
    assert_eq!(outline(&sized.library), lines.join("\n"));
    // The number that is given is changed by no move.
    let moves = proposed(&sized.library, &seen).moves;
    let of_number = |one: &Proposal| one.words.starts_with("null/f0: ");
    assert!(!moves.iter().any(of_number));
}

#[test]
fn a_part_of_the_body_of_a_record_is_sized_by_its_tag() {
    // Records whose bodies start with twice as many bytes of two values
    // as their tag says, then bytes of any value.
    let mut random = Random::new(39);
    let file = |random: &mut Random| {
        let one = |random: &mut Random| {
            let tag = [2u8, 3, 5][random.below(3)];
            let part = random.among(&[0, 1], 2 * usize::from(tag));
            let len = 4 + random.below(12);
            record(tag, &[part, random.bytes(len)].concat())
        };
        (0..4).map(|_| one(random)).collect::<Vec<_>>().concat()
    };
    let seen: Vec<Vec<u8>> = (0..40).map(|_| file(&mut random)).collect();
    let words = [
        "null/f0: records of a tag of one byte, a length u2be and length - 2 bytes, to the end",
        "null::t0/f2: its first 2 * tag bytes apart",
    ];
    let sized = the_moves(&seen, &words);
    assert_eq!(
        (sized.claims(), sized.claim.as_ref().unwrap().files),
        (Some(Kind::Sized), 40)
    );
    // What is left is the size of the body less the part.
    let lines = [
        "f0: structure, repeated to the end",
        "  tag: u1",
        "  length: u2be",
        "  f2: bytes [2 * tag]",
        "  f3: bytes [length - 2 - (2 * tag)]",
        "",
    ];
    assert_eq!(outline(&sized.library), lines.join("\n"));
    // Records whose bodies are bytes of two values and one byte more: the
    // length counts from the start of the record, three bytes before the
    // body, and the part is the length less those.
    let mut random = Random::new(43);
    let file = |random: &mut Random| {
        let one = |random: &mut Random| {
            let len = 5 + random.below(20);
            let body = [random.among(&[0, 1], len), random.bytes(1)].concat();
            record([0xa0, 0xa1][random.below(2)], &body)
        };
        (0..4).map(|_| one(random)).collect::<Vec<_>>().concat()
    };
    let seen: Vec<Vec<u8>> = (0..40).map(|_| file(&mut random)).collect();
    let chain = the_moves(&seen, &words[..1]);
    let all_but_one = "null::t0/f2: its first length - 3 bytes apart";
    assert_eq!(of_kind(&chain.library, &seen, Kind::Sized), [all_but_one]);
    let sized = the_move_on(&chain.library, &seen, all_but_one).expect("the move");
    holds(&chain.library, &sized, &seen);
    let said = outline(&sized.library);
    assert!(said.contains("  f2: bytes [length - 3]\n"), "{said}");
    assert!(
        said.contains("  f3: bytes [length - 2 - (length - 3)]\n"),
        "{said}"
    );
}

#[test]
fn a_part_is_sized_by_a_field_of_bits() {
    // A byte of four bits of two values and of four bits that are a
    // number, three bytes, and a part of four times the number less the
    // four bytes before it.
    let mut random = Random::new(35);
    let file = |random: &mut Random| {
        let number = 1 + random.below(5);
        let first = [0x40, 0x60][random.below(2)] | number as u8;
        let len = 10 + random.below(20);
        [
            &[first][..],
            &random.among(&[0xe0, 0xe1], 3),
            &random.among(&[0, 1], 4 * number - 4),
            &random.bytes(len),
        ]
        .concat()
    };
    let seen: Vec<Vec<u8>> = (0..200).map(|_| file(&mut random)).collect();
    // The number is less than eight: the coder of numbers gives its three
    // bits for less than four.
    let words = [
        FIRST_ONE,
        "null/f0: 5 bits and 3 bits",
        "null/f2: its first 3 bytes apart",
        "null/f3: its first 4 * f1 - 4 bytes apart",
    ];
    let sized = the_moves(&seen, &words);
    let lines = [
        "f0: 5 bits, when there is room",
        "f1: 3 bits",
        "f2: bytes [3], when there is room",
        "f3: bytes [4 * f1 - 4]",
        "f4: bytes [to the end]",
        "",
    ];
    assert_eq!(outline(&sized.library), lines.join("\n"));
}

/// Files of a byte that is one of `kinds`, of `between` bytes of any
/// value, of `skipped` bytes of any value, and of thirty bytes that the
/// first byte says: of two values when it is 1, of three others when it is
/// 2, of any value otherwise.
fn by_kind(files: usize, kinds: &[u8], between: usize, skipped: usize) -> Vec<Vec<u8>> {
    let mut random = Random::new(36);
    let file = |random: &mut Random| {
        let kind = kinds[random.below(kinds.len())];
        let body = match kind {
            1 => random.among(&[0, 1], 30),
            2 => random.among(&[7, 8, 9], 30),
            _ => random.bytes(30),
        };
        [
            &[kind][..],
            &random.bytes(between),
            &random.bytes(skipped),
            &body,
        ]
        .concat()
    };
    (0..files).map(|_| file(&mut random)).collect()
}

#[test]
fn a_leaf_is_read_by_a_field_that_is_not_next_to_it() {
    let seen = by_kind(90, &[1, 2, 3], 2, 0);
    let words = [
        FIRST_ONE,
        "null/f1: its first 2 bytes apart",
        "null/f2: read by f0, the bytes of 0x2 apart, f0 being a number, u1",
    ];
    let switch = the_moves(&seen, &words);
    // The field was there when there was room for it, and the leaf cannot
    // be read by a field that is absent: it claims that the field is
    // there.
    assert_eq!(
        (
            switch.kind,
            switch.claims(),
            switch.claim.as_ref().unwrap().files
        ),
        (Kind::Switch, Some(Kind::Switch), 90)
    );
    let lines = [
        "f0: u1, when there is room",
        "f1: bytes [2], when there is room",
        "f2: by f0 [to the end]",
        "  2:",
        "    f0: bytes [to the end]",
        "  else: bytes",
        "",
    ];
    assert_eq!(outline(&switch.library), lines.join("\n"));
    let held = [&b"\x01ab"[..], b"\x09abcdef", b"\x02", b""].map(<[u8]>::to_vec);
    assert_eq!(read(&switch.library, &seen, &held), 3);
    assert_eq!(read(&switch.library, &seen, &held[..3]), 3);
    // A case is added for another value of the field.
    let case = "null/f2: the bytes of f0 0x1 apart";
    let case = the_move_on(&switch.library, &seen, case).expect("a case");
    holds(&switch.library, &case, &seen);
    assert_eq!((case.kind, case.claims()), (Kind::Case, None));
    let lines = [
        "f0: u1, when there is room",
        "f1: bytes [2], when there is room",
        "f2: by f0 [to the end]",
        "  1:",
        "    f0: bytes [to the end]",
        "  2:",
        "    f0: bytes [to the end]",
        "  else: bytes",
        "",
    ];
    assert_eq!(outline(&case.library), lines.join("\n"));
    // The bytes of a case are a leaf: moves change it.
    let moves = proposed(&case.library, &seen).moves;
    assert!(
        moves
            .iter()
            .any(|one| one.words.starts_with("null::t2_1/f0: "))
    );
}

#[test]
fn the_first_bytes_of_a_leaf_are_left_out_of_its_cases_when_that_costs_less() {
    // Two bytes of any value before the bytes that the first byte says.
    let seen = by_kind(90, &[1, 2, 3], 0, 2);
    let words = "null/f1: read by f0, the bytes of 0x2 apart, but its first 2 bytes, \
                 f0 being a number, u1";
    let switch = the_moves(&seen, &[FIRST_ONE, words]);
    assert_eq!(switch.claims(), Some(Kind::Switch));
    // The claim is told of the leaf that the byte reads, and not of the two
    // that are left out before it.
    let claim = switch.claim.as_ref().expect("a claim");
    assert_eq!(claim.field, "null/f2");
    let claims = std::slice::from_ref(claim);
    let said = outline_with(&switch.library, claims, &[], Signed::default());
    let left_out =
        "f1: bytes [2], when there is room\nf2: by f0 [to the end] (90 files, 90 views)\n";
    assert!(said.contains(left_out), "{said}");
    let lines = [
        "f0: u1, when there is room",
        "f1: bytes [2], when there is room",
        "f2: by f0 [to the end]",
        "  2:",
        "    f0: bytes [to the end]",
        "  else: bytes",
        "",
    ];
    assert_eq!(outline(&switch.library), lines.join("\n"));
}

#[test]
fn a_leaf_read_by_a_field_that_is_there_whatever_the_file_claims_nothing() {
    let seen = by_kind(90, &[1, 2, 3], 0, 0);
    let words = "null/f1: read by f0, the bytes of 0x3 apart, f0 being a number, u1";
    assert_eq!(of_kind(&one_byte(), &seen, Kind::Switch), [words]);
    let switch = the_move_on(&one_byte(), &seen, words).expect("a switch");
    holds(&one_byte(), &switch, &seen);
    assert_eq!((switch.kind, switch.claims()), (Kind::Switch, None));
    // The files that were read are read, and no others.
    let held = [&b"\x01ab"[..], b"\x09abcdef", b"\x02", b""].map(<[u8]>::to_vec);
    assert_eq!(read(&one_byte(), &seen, &held), 3);
    assert_eq!(read(&switch.library, &seen, &held), 3);
}

#[test]
fn the_bytes_left_out_of_the_cases_are_as_many_as_a_cut_at_most() {
    // Ten bytes of any value before the bytes that the first byte says:
    // eight are left out, the most that a cut takes.
    let seen = by_kind(90, &[1, 2, 3], 0, 10);
    let cut = the_moves(&seen, &[FIRST_ONE]);
    let by = of_kind(&cut.library, &seen, Kind::Switch);
    let words = "null/f1: read by f0, the bytes of 0x2 apart, but its first 8 bytes, \
                 f0 being a number, u1";
    assert_eq!(by, [words]);
}

#[test]
fn one_bit_sizes_nothing_and_tells_no_bytes_apart() {
    // A byte of one bit and of seven bits of four values, then bytes of
    // two values when the bit is set, of any value when it is not.
    let mut random = Random::new(44);
    let file = |random: &mut Random| {
        let flag = random.below(2) as u8;
        let low = [3u8, 20, 77, 101][random.below(4)];
        let body = match flag {
            1 => random.among(&[0, 1], 30),
            _ => random.bytes(30),
        };
        [&[flag << 7 | low][..], &body].concat()
    };
    let seen: Vec<Vec<u8>> = (0..200).map(|_| file(&mut random)).collect();
    let bits = the_moves(&seen, &[FIRST_ONE, "null/f0: 1 bits and 7 bits"]);
    let moves = proposed(&bits.library, &seen).moves;
    let by_field = |one: &&Proposal| matches!(one.kind, Kind::Switch | Kind::Sized);
    let by: Vec<&str> = moves
        .iter()
        .filter(by_field)
        .map(|one| one.words.as_str())
        .collect();
    // The seven bits are a number, and the bit is none.
    assert!(
        by.iter().any(|words| words.contains("read by f1")),
        "{by:?}"
    );
    assert!(by.iter().all(|words| !words.contains("f0")), "{by:?}");
}

#[test]
fn the_fields_before_a_leaf_are_looked_at_as_far_as_the_bound() {
    // The byte that says what the last bytes are, then so many bytes of
    // any value, each cut out as a field of its own.
    let far = |between: usize| {
        let seen = by_kind(90, &[1, 2, 3], between, 0);
        let mut library = start();
        for field in 0..=between {
            let words = format!("null/f{field}: its first 1 bytes apart");
            let cut = the_move_on(&library, &seen, &words).expect("a cut");
            library = cut.library;
        }
        let all = proposed(&library, &seen);
        let by_first = |one: &Proposal| one.words.contains(": read by f0, ");
        (all.moves.iter().any(by_first), all.reached.of("before"))
    };
    // Sixteen fields before the leaf: the first is one of them.
    assert_eq!(far(15), (true, 0));
    // Seventeen: the nearest sixteen are looked at, and it is told.
    assert_eq!(far(16), (false, 1));
}

#[test]
fn a_field_that_takes_one_value_tells_no_bytes_apart() {
    let seen = by_kind(90, &[1], 0, 0);
    let cut = the_moves(&seen, &[FIRST_ONE]);
    assert_eq!(of_kind(&cut.library, &seen, Kind::Switch), [""; 0]);
    // With two values it does, and one file shows nothing.
    let seen = by_kind(90, &[1, 2], 0, 0);
    let cut = the_moves(&seen, &[FIRST_ONE]);
    assert_eq!(of_kind(&cut.library, &seen, Kind::Switch).len(), 1);
    assert_eq!(of_kind(&cut.library, &seen[..1], Kind::Switch), [""; 0]);
    // The fields that gain most are proposed, three at most, and it is
    // told when there were more.
    let seen = by_kind(90, &[1, 2, 3], 4, 0);
    let words = [
        FIRST_ONE,
        "null/f1: its first 1 bytes apart",
        "null/f2: its first 1 bytes apart",
        "null/f3: its first 1 bytes apart",
        "null/f4: its first 1 bytes apart",
    ];
    let cut = the_moves(&seen, &words);
    let all = proposed(&cut.library, &seen);
    let switches: Vec<&Proposal> = all
        .moves
        .iter()
        .filter(|one| one.kind == Kind::Switch)
        .collect();
    assert_eq!(switches.len(), 3);
    assert!(
        switches[0]
            .words
            .starts_with("null/f5: read by f0, the bytes of 0x2 apart")
    );
    assert_eq!(all.reached.of("switched"), 1);
}

#[test]
fn a_search_finds_what_is_around_its_leaves() {
    // Files of their size in two bytes, of a byte that says what follows,
    // and of bytes that it says.
    let mut random = Random::new(37);
    let file = |random: &mut Random| {
        let kind = 0xc1 + random.below(2) as u8;
        let len = 20 + random.below(500);
        let body = match kind {
            0xc1 => random.among(&[0, 1], len),
            _ => random.among(&[7, 8, 9], len),
        };
        [&(len as u16 + 3).to_be_bytes()[..], &[kind], &body].concat()
    };
    let seen: Vec<Vec<u8>> = (0..48).map(|_| file(&mut random)).collect();
    let held: Vec<Vec<u8>> = (0..5).map(|_| file(&mut random)).collect();
    let limits = Limits {
        budget: 60,
        threads: ONE,
        ..Limits::default()
    };
    let found = search(&slices(&seen), &slices(&held), &limits).unwrap();
    let best = &found.kept[0];
    let said = &best.outline;
    assert!(
        said.contains(", the size of its stream (48 files, 48 views)\n"),
        "{said}"
    );
    assert!(said.contains(": by f"), "{said}");
    assert_eq!(best.score.held.possible, 5);
    // The size is a claim that is counted, with its files, and so is the
    // field that the bytes are read by, which has to be there.
    let kinds: Vec<(Kind, usize)> = best
        .claims
        .iter()
        .map(|claim| (claim.kind, claim.files))
        .collect();
    assert!(kinds.contains(&(Kind::Whole, 48)), "{kinds:?}");
    assert!(kinds.contains(&(Kind::Switch, 48)), "{kinds:?}");
    assert!(kinds.iter().all(|(kind, _)| *kind != Kind::Case));
    // The bounds of the moves are told with the others.
    let bounds = serde_json::json!(found.bounds);
    let told = [
        "max_bits_row",
        "sized_at_once",
        "switches_at_once",
        "max_before",
    ];
    assert_eq!(
        told.map(|name| bounds[name].as_u64()),
        [8, 4, 3, 16].map(Some)
    );
    let reached = ["bits", "sized", "switched", "before"];
    assert!(reached.iter().all(|name| bounds["reached"][name].is_u64()));
    for kind in ["whole", "switch"] {
        let by_move = &found.ledger.by_move[kind];
        assert!(by_move.proposed > 0 && by_move.possible > 0, "{kind}");
        assert_eq!(
            by_move.verified, by_move.possible,
            "{kind} {:?}",
            found.ledger.why_impossible
        );
    }
}

#[test]
fn bits_that_are_read_at_two_places_of_their_byte_are_no_leaf() {
    // Three bits that are there when two bytes are left, five bits, and
    // bytes to the end: in a file of one byte the five bits are the first
    // of the byte, and in the others they come after the three.
    let room = trame_core::expr::parse("_io.size - _io.pos >= 2").unwrap();
    let bits = |id: &str, width: u8| Attr {
        id: Some(id.into()),
        ..Attr::new(What::Bits { width, order: None })
    };
    let first = Attr {
        cond: Some(room),
        ..bits("f0", 3)
    };
    let mut library = one_byte();
    let rest = library.roots[0].seq.pop().expect("the rest");
    library.roots[0].seq = vec![
        first,
        bits("f1", 5),
        Attr {
            id: Some("f2".into()),
            ..rest
        },
    ];
    let files = [&b"\xa5"[..], b"\xa5\x01\x02", b"\x5a\x03"].map(<[u8]>::to_vec);
    let fields = trame_search::views::fields(&library, &slices(&files), ONE).unwrap();
    let views: Vec<(&str, usize)> = fields
        .iter()
        .map(|leaf| (leaf.path.as_str(), leaf.views.len()))
        .collect();
    assert_eq!(views, [("null/f0", 2), ("null/f1", 0), ("null/f2", 3)]);
    // They are told, and no move changes them.
    let at_two = fields.iter().filter(|leaf| leaf.two_places);
    let at_two: Vec<&str> = at_two.map(|leaf| leaf.path.as_str()).collect();
    assert_eq!(at_two, ["null/f1"]);
    let moves = proposed(&library, &files).moves;
    assert!(!moves.iter().any(|one| one.words.starts_with("null/f1: ")));
    // In files that all have two bytes, they are a leaf.
    let fields = trame_search::views::fields(&library, &slices(&files[1..]), ONE).unwrap();
    let views: Vec<(&str, usize)> = fields
        .iter()
        .map(|leaf| (leaf.path.as_str(), leaf.views.len()))
        .collect();
    assert_eq!(views, [("null/f0", 2), ("null/f1", 2), ("null/f2", 2)]);
    assert!(!fields.iter().any(|leaf| leaf.two_places));
}

#[test]
fn a_search_changes_the_bits_that_its_moves_made() {
    // Two bytes of three fields of bits: five bits of three values, five of
    // any value, and six that are always the same. A field of bits that a
    // cut made is cut again. Were the first five of any value too, the ten
    // bits before the last six would be, and nothing would tell a cut among
    // them from none.
    let mut random = Random::new(47);
    let file = |random: &mut Random| {
        let first = [3, 12, 25][random.below(3)];
        let word = (first << 11 | random.below(32) << 6 | 0x2a) as u16;
        [&word.to_be_bytes()[..], &random.bytes(12)].concat()
    };
    let seen: Vec<Vec<u8>> = (0..300).map(|_| file(&mut random)).collect();
    let limits = Limits {
        budget: 40,
        threads: ONE,
        ..Limits::default()
    };
    let found = search(&slices(&seen), &[], &limits).unwrap();
    // The bits that a cut of bytes makes are eight or sixteen in all: a
    // cut of fewer is of a field of bits.
    let bits_cut = |node: &trame_search::Node| {
        let (_, said) = node.words.split_once(": ")?;
        let mut words = said.split(' ');
        let (first, bits, and, second) =
            (words.next()?, words.next()?, words.next()?, words.next()?);
        let all = first.parse::<u32>().ok()? + second.parse::<u32>().ok()?;
        (bits == "bits" && and == "and").then_some(all)
    };
    let cuts: Vec<u32> = found.nodes.iter().filter_map(bits_cut).collect();
    assert!(cuts.contains(&16), "{cuts:?}");
    assert!(cuts.iter().any(|all| *all < 16 && *all != 8), "{cuts:?}");
}
