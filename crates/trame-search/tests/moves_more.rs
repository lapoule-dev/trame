//! What is around a leaf, and the move that depends on it: the size of its
//! stream as a number. Files where the thing is there, and files where it
//! is not.

mod common;

use common::{ONE, Random, holds, proposed, record, slices};
use trame_core::model::Library;
use trame_core::prim::Prim;
use trame_score::{Files, score};
use trame_search::moves::{Kind, Proposal};
use trame_search::views::{Is, Leaf, fields, leaves};
use trame_search::{outline, start};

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
    assert!(tag.context.named && leaf("null::t0/length").context.named);
    assert!(!rest.context.named && !body.context.named);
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
        (whole.kind, whole.claims, whole.files),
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
    assert!(kinds.iter().all(|kind| *kind == Kind::Whole), "{kinds:?}");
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
    // number, whatever its first bytes say.
    let mut longer = counted(12, false, |size| size);
    longer[0] = vec![0, 2];
    assert_eq!(of_kind(&start(), &longer, Kind::Whole), [""; 0]);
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
    assert_eq!((whole.claims, whole.files), (Some(Kind::Whole), 40));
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
}
