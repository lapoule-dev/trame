//! What is around a leaf: the stream that holds it, where its sequence
//! starts, and what the fields read before it are worth.

mod common;

use common::{ONE, Random, holds, proposed, record, slices};
use trame_core::model::Library;
use trame_core::prim::Prim;
use trame_search::moves::Proposal;
use trame_search::start;
use trame_search::views::{Is, Leaf, fields, leaves};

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
