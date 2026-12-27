//! Each engine of proposal: it finds what a sample was made with, and on
//! random bytes it proposes nothing that would gain bits.

mod common;

use common::{ONE, Random, gaining, holds, proposed, record, recorded, slices};
use trame_core::model::Library;
use trame_score::{Files, score};
use trame_search::moves::{Kind, MAX_CONSTANT, Proposal};
use trame_search::views::leaves;
use trame_search::{NoLeaves, outline, start};

/// So many files of random bytes, of lengths that differ.
fn random_files(seed: u64, files: usize, len: usize) -> Vec<Vec<u8>> {
    let mut random = Random::new(seed);
    (0..files).map(|file| random.bytes(len + file)).collect()
}

#[test]
fn a_prefix_is_the_longest_run_that_every_file_starts_with() {
    let mut files = random_files(1, 4, 60);
    for file in &mut files {
        file.splice(0..0, *b"MAGIC");
    }
    let found = gaining(&start(), &files, Kind::Prefix);
    let [prefix] = &found[..] else {
        panic!("{found:?}");
    };
    assert_eq!(
        prefix.words,
        "null/f0: starts with the 5 bytes 4d 41 47 49 43"
    );
    assert_eq!(
        outline(&prefix.library),
        "f0: constant 4d 41 47 49 43\nf1: bytes [to the end]\n"
    );
    holds(&start(), prefix, &files);
}

#[test]
fn random_bytes_start_with_nothing() {
    assert_eq!(gaining(&start(), &random_files(2, 4, 64), Kind::Prefix), []);
}

#[test]
fn a_suffix_is_the_longest_run_that_every_file_ends_with() {
    let mut files = random_files(3, 4, 40);
    for file in &mut files {
        file.extend(b"TRAILER");
    }
    let found = gaining(&start(), &files, Kind::Suffix);
    let [suffix] = &found[..] else {
        panic!("{found:?}");
    };
    assert_eq!(
        suffix.words,
        "null/f0: ends with the 7 bytes 54 52 41 49 4c 45 52"
    );
    assert_eq!(
        outline(&suffix.library),
        "f0: bytes [_io.size - _io.pos - 7]\nf1: constant 54 52 41 49 4c 45 52\n"
    );
    holds(&start(), suffix, &files);
}

#[test]
fn files_that_are_one_run_and_no_more_start_with_it() {
    let files = vec![b"TRAILER".to_vec(); 3];
    assert_eq!(gaining(&start(), &files, Kind::Suffix), []);
    let found = gaining(&start(), &files, Kind::Prefix);
    assert_eq!(found.len(), 1);
    // Nothing is left after it: the description ends there.
    assert_eq!(
        outline(&found[0].library),
        "f0: constant 54 52 41 49 4c 45 52\n"
    );
    holds(&start(), &found[0], &files);
}

#[test]
fn random_bytes_end_with_nothing() {
    assert_eq!(gaining(&start(), &random_files(4, 4, 64), Kind::Suffix), []);
}

/// The chain that gains the most on files of records.
fn chain(files: &[Vec<u8>]) -> Proposal {
    let found = gaining(&start(), files, Kind::Chain);
    found.into_iter().next().expect("a chain")
}

#[test]
fn a_chain_is_found_with_its_offset_its_shape_and_its_last_tag() {
    let files = recorded(&mut Random::new(5), 48, false);
    let chain = chain(&files);
    assert_eq!(
        chain.words,
        "null/f0: after 2 bytes, records of a tag of one byte, a length u2be and \
         length - 2 bytes, until the tag 0xee"
    );
    let lines = [
        "f0: bytes [2]",
        "f1: structure, repeated until _.tag == 0xee",
        "  tag: u1",
        "  length: u2be",
        "  f2: bytes [length - 2]",
        "f2: bytes [to the end]",
        "",
    ];
    assert_eq!(outline(&chain.library), lines.join("\n"));
    holds(&start(), &chain, &files);
}

#[test]
fn records_that_fill_every_file_go_to_the_end() {
    // A length of one byte and as many letters, ten times in each file.
    let mut random = Random::new(6);
    let record = |random: &mut Random| {
        let len = 3 + random.below(18);
        let letters: Vec<u8> = (0..len).map(|_| b'a' + random.below(26) as u8).collect();
        [&[len as u8][..], &letters].concat()
    };
    let file = |random: &mut Random| (0..10).flat_map(|_| record(random)).collect();
    let files: Vec<Vec<u8>> = (0..24).map(|_| file(&mut random)).collect();
    let chain = chain(&files);
    assert_eq!(
        chain.words,
        "null/f0: records of a length u1 and length bytes, to the end"
    );
    let lines = [
        "f0: structure, repeated to the end",
        "  length: u1",
        "  f1: bytes [length]",
        "",
    ];
    assert_eq!(outline(&chain.library), lines.join("\n"));
    holds(&start(), &chain, &files);
}

#[test]
fn every_chain_that_is_proposed_is_read_and_gains_what_it_says() {
    // The files are read as they were walked, and show the records that
    // they hold and no other: of the shapes that walk by chance, none
    // determines as much as it takes to say.
    let mut all = 0;
    for files in [40, 80, 160] {
        let files = recorded(&mut Random::new(17), files, true);
        let moves = proposed(&start(), &files).moves;
        for chain in moves.iter().filter(|one| one.kind == Kind::Chain) {
            holds(&start(), chain, &files);
            all += 1;
        }
    }
    assert_eq!(all, 3);
}

#[test]
fn a_chain_stops_at_the_first_record_of_its_last_tag() {
    // Records to the end of each file, with the tag 0xee twice among them.
    let mut random = Random::new(18);
    let file = |random: &mut Random| {
        let tags = [0xa0, 0xa1, 0xee, 0xa0, 0xa1, 0xee, 0xa1];
        let body = |random: &mut Random| {
            let len = 10 + random.below(5);
            random.among(b"abc", len)
        };
        let records = tags.map(|tag| record(tag, &body(random)));
        records.concat()
    };
    let files: Vec<Vec<u8>> = (0..48).map(|_| file(&mut random)).collect();
    let moves = proposed(&start(), &files).moves;
    let of = |end: &str| {
        let words = format!(
            "null/f0: records of a tag of one byte, a length u2be and length - 2 bytes, {end}"
        );
        let found = moves.iter().find(|one| one.words == words);
        found.unwrap_or_else(|| panic!("no chain {end}"))
    };
    holds(&start(), of("to the end"), &files);
    // What follows the first is bytes: three records are read, not six.
    let stopped = of("until the tag 0xee");
    holds(&start(), stopped, &files);
    assert!(of("to the end").adds.compression > stopped.adds.compression);
}

#[test]
fn random_bytes_are_no_chain() {
    assert_eq!(gaining(&start(), &random_files(7, 4, 300), Kind::Chain), []);
}

#[test]
fn a_case_is_the_bodies_of_one_tag_that_are_not_as_the_others() {
    let files = recorded(&mut Random::new(8), 48, true);
    let chain = chain(&files);
    let found = gaining(&chain.library, &files, Kind::Case);
    let case = found.first().expect("a case");
    assert_eq!(case.words, "null::t1/f2: the bodies of the tag 0xa0 apart");
    let lines = [
        "f0: bytes [2]",
        "f1: structure, repeated until _.tag == 0xee",
        "  tag: u1",
        "  length: u2be",
        "  f2: by tag [length - 2]",
        "    0xa0:",
        "      f0: bytes [to the end]",
        "    else: bytes",
        "f2: bytes [to the end]",
        "",
    ];
    assert_eq!(outline(&case.library), lines.join("\n"));
    holds(&chain.library, case, &files);
}

#[test]
fn the_tag_of_a_body_is_that_of_the_record_around_it() {
    // Records whose bodies are bytes, or records themselves.
    let mut random = Random::new(20);
    let inner = |random: &mut Random| {
        let body = |random: &mut Random| {
            let len = 8 + random.below(5);
            random.among(b"xyz", len)
        };
        let records = [1, 2, 3, 2].map(|tag| record(tag, &body(random)));
        records.concat()
    };
    let file = |random: &mut Random| {
        let mut file = Vec::new();
        for tag in [0xb0, 0xa0, 0xb0, 0xa1] {
            let body = match tag {
                0xb0 => inner(random),
                _ => random.bytes(20),
            };
            file.extend(record(tag, &body));
        }
        file
    };
    let files: Vec<Vec<u8>> = (0..24).map(|_| file(&mut random)).collect();
    let the_move = |library: &trame_core::model::Library, words: &str| {
        let moves = proposed(library, &files).moves;
        let found = moves.into_iter().find(|one| one.words == words);
        found.unwrap_or_else(|| panic!("no move {words}"))
    };
    let shape = "records of a tag of one byte, a length u2be and length - 2 bytes, to the end";
    let outer = the_move(&start(), &format!("null/f0: {shape}"));
    let case = the_move(
        &outer.library,
        "null::t0/f2: the bodies of the tag 0xb0 apart",
    );
    let nested = the_move(&case.library, &format!("null::t0::t2_176/f0: {shape}"));
    holds(&case.library, &nested, &files);
    let found = leaves(&nested.library, &slices(&files), ONE).unwrap();
    let paths: Vec<&str> = found.iter().map(|leaf| leaf.path.as_str()).collect();
    assert_eq!(paths, ["null::t0/f2", "null::t0::t2_176::t0/f2"]);
    for leaf in &found {
        assert!(leaf.tag.is_some(), "{}", leaf.path);
        // The tag is the byte before the length, which is before the body.
        for view in &leaf.views {
            let tag = files[view.file][view.start - 3];
            assert_eq!(view.tag, Some(u64::from(tag)), "{}", leaf.path);
        }
    }
    assert_eq!(
        (found[0].views.len(), found[1].views.len()),
        (2 * 24, 2 * 4 * 24)
    );
}

#[test]
fn bodies_of_random_bytes_are_no_case() {
    let files = recorded(&mut Random::new(9), 48, false);
    let chain = chain(&files);
    assert_eq!(gaining(&chain.library, &files, Kind::Case), []);
}

/// Files that start with so many bytes of few values, then random bytes.
fn headed(seed: u64, files: usize, head: &[&[u8]]) -> Vec<Vec<u8>> {
    let mut random = Random::new(seed);
    let file = |random: &mut Random| {
        let head = head[random.below(head.len())];
        [head, &random.bytes(30)[..]].concat()
    };
    (0..files).map(|_| file(&mut random)).collect()
}

#[test]
fn a_cut_takes_apart_the_first_bytes_that_are_not_as_the_rest() {
    let heads: [&[u8]; 4] = [
        b"\x00\x01\x00",
        b"\x01\x00\x00",
        b"\x01\x01\x01",
        b"\x00\x00\x01",
    ];
    let files = headed(10, 40, &heads);
    let found = gaining(&start(), &files, Kind::Cut);
    let cut = found.first().expect("a cut");
    assert_eq!(cut.words, "null/f0: its first 3 bytes apart");
    assert_eq!(
        outline(&cut.library),
        "f0: bytes [3], when there is room\nf1: bytes [to the end]\n"
    );
    holds(&start(), cut, &files);
    // A cut leaves something: files of three bytes are cut after one and
    // after two.
    let short: Vec<Vec<u8>> = files.iter().map(|file| file[..3].to_vec()).collect();
    assert_eq!(proposed(&start(), &short).drafted.get(&Kind::Cut), Some(&2));
}

#[test]
fn a_cut_of_bytes_of_a_size_leaves_the_bytes_that_are_left() {
    let heads: [&[u8]; 3] = [b"\x07\x01\x00", b"\x07\x00\x00", b"\x07\x01\x01"];
    let files = headed(21, 30, &heads);
    let the_move = |library: &trame_core::model::Library, words: &str| {
        let moves = proposed(library, &files).moves;
        let found = moves.into_iter().find(|one| one.words == words);
        found.unwrap_or_else(|| panic!("no move {words}"))
    };
    let three = the_move(&start(), "null/f0: its first 3 bytes apart");
    let one = the_move(&three.library, "null/f0: its first 1 bytes apart");
    let lines = [
        "f0: bytes [1], when there is room",
        "f1: bytes [2], when there is room",
        "f2: bytes [to the end]",
        "",
    ];
    assert_eq!(outline(&one.library), lines.join("\n"));
    holds(&three.library, &one, &files);
    // The three bytes start with one that is always the same.
    let prefix = the_move(&three.library, "null/f0: starts with the 1 bytes 07");
    let lines = [
        "f0: constant 07",
        "f1: bytes [2], when there is room",
        "f2: bytes [to the end]",
        "",
    ];
    assert_eq!(outline(&prefix.library), lines.join("\n"));
    holds(&three.library, &prefix, &files);
}

#[test]
fn a_leaf_whose_size_is_worked_out_keeps_its_place() {
    // The bodies of the records all start with two bytes that are the same.
    let mut random = Random::new(22);
    let file = |random: &mut Random| {
        let tags = [0xa0, 0xa1, 0xa0, 0xa2];
        let body = |random: &mut Random| {
            let len = 12 + random.below(4);
            [&b"ID"[..], &random.bytes(len)].concat()
        };
        let records = tags.map(|tag| record(tag, &body(random)));
        records.concat()
    };
    let files: Vec<Vec<u8>> = (0..32).map(|_| file(&mut random)).collect();
    let chain = chain(&files);
    let moves = proposed(&chain.library, &files).moves;
    let words = "null::t0/f2: starts with the 2 bytes 49 44";
    let prefix = moves
        .iter()
        .find(|one| one.words == words)
        .expect("a prefix");
    let lines = [
        "f0: structure, repeated to the end",
        "  tag: u1",
        "  length: u2be",
        "  f2: structure [length - 2]",
        "    f0: constant 49 44",
        "    f1: bytes [to the end]",
        "",
    ];
    assert_eq!(outline(&prefix.library), lines.join("\n"));
    holds(&chain.library, prefix, &files);
}

#[test]
fn random_bytes_are_cut_nowhere() {
    assert_eq!(gaining(&start(), &random_files(11, 6, 64), Kind::Cut), []);
}

/// The cut of the first two bytes of every file, whatever it gains.
fn first_two(files: &[Vec<u8>]) -> Proposal {
    let mut moves = proposed(&start(), files).moves.into_iter();
    let cut = moves.find(|one| one.words == "null/f0: its first 2 bytes apart");
    cut.expect("a cut")
}

#[test]
fn a_number_is_bytes_of_its_width_that_come_again_whole() {
    let heads: [&[u8]; 3] = [b"\x01\x02", b"\x02\x01", b"\x12\x34"];
    let files = headed(12, 40, &heads);
    let cut = first_two(&files);
    let found = gaining(&cut.library, &files, Kind::Number);
    let [number] = &found[..] else {
        panic!("{found:?}");
    };
    // Either order costs as much: the first byte is the highest then.
    assert_eq!(number.words, "null/f0: a number, u2be");
    assert_eq!(
        outline(&number.library),
        "f0: u2be, when there is room\nf1: bytes [to the end]\n"
    );
    holds(&cut.library, number, &files);
}

#[test]
fn random_bytes_are_no_number() {
    // Bytes drawn at random, in files of lengths that differ: they are of
    // no one width, and no number is drafted.
    let files = random_files(13, 40, 2);
    assert_eq!(proposed(&start(), &files).drafted.get(&Kind::Number), None);
    // Bytes that are not of one width in every file are no number.
    let files = vec![b"ab".to_vec(), b"abc".to_vec(), b"ab".to_vec()];
    assert_eq!(proposed(&start(), &files).drafted.get(&Kind::Number), None);
}

/// `data_bits` and `description_bits` of a description on files.
fn bits_of(library: &Library, files: &[Vec<u8>]) -> (f64, f64) {
    let files = slices(files);
    let files = Files {
        seen: &files,
        held: &[],
    };
    let score = score(library, &files).unwrap();
    (score.data_bits, score.description_bits)
}

/// Bytes drawn at random that are of one width in every file cost a number
/// what they cost bytes, to what the mean of the codes of each coder
/// allows: a value never costs more than its plain bits. The number is
/// then drafted when it is the shorter description of the same bytes, or
/// when its coder found a few bits in the values, as chance allows: a gain
/// of `k` bits on bytes drawn at random comes less than once in `2^k`.
#[test]
fn a_number_on_random_bytes_gains_its_description_and_what_chance_allows() {
    // Two bytes apart at the start of files of lengths that differ: the
    // number is the shorter description of the two bytes.
    let files = random_files(14, 40, 32);
    let cut = first_two(&files);
    let found = gaining(&cut.library, &files, Kind::Number);
    let [number] = &found[..] else {
        panic!("{found:?}");
    };
    assert_eq!(number.words, "null/f0: a number, u2be");
    let ((bytes, described), (values, shorter)) = (
        bits_of(&cut.library, &files),
        bits_of(&number.library, &files),
    );
    // The 40 values cost what the 80 bytes cost, to the bits of the two
    // means: one for the bytes, `log2 3` for the number.
    assert!(
        (bytes - values).abs() <= 1.0 + 3f64.log2(),
        "{bytes} and {values}"
    );
    // The gain is that of the description, and the little of the data.
    assert!((described - shorter - 6.830_074_998_557_69).abs() < 1e-9);
    assert!((number.adds.compression - 7.506_525_834_717_948).abs() < 1e-6);
    holds(&cut.library, number, &files);
    // Files that are all two bytes long: the description of the number is
    // the longer one, and its coder found three bits in these 40 values.
    let files = random_files(13, 40, 2);
    let files: Vec<Vec<u8>> = files.into_iter().map(|file| file[..2].to_vec()).collect();
    let found = gaining(&start(), &files, Kind::Number);
    let [number] = &found[..] else {
        panic!("{found:?}");
    };
    assert_eq!(number.words, "null/f0: a number, u2be");
    let ((bytes, described), (values, longer)) =
        (bits_of(&start(), &files), bits_of(&number.library, &files));
    assert!((longer - described - 1.169_925_001_442_312).abs() < 1e-9);
    // No value costs more than its 16 bits, and the lengths of the files
    // are paid the same.
    let lengths = 40.0 * trame_score::code::length_bits(2);
    assert!(
        values <= lengths + 16.0 * 40.0 + 3f64.log2() + 1e-9,
        "{values}"
    );
    assert!(bytes <= lengths + 16.0 * 40.0 + 1.0 && bytes >= lengths + 16.0 * 40.0);
    assert!((number.adds.compression - 2.076_355_463_398_453).abs() < 1e-6);
    assert!(number.adds.compression < bytes - values && bytes - values < 4.0);
    holds(&start(), number, &files);
}

#[test]
fn a_description_that_does_not_read_a_file_has_no_leaves() {
    let mut files = random_files(19, 3, 20);
    for file in &mut files {
        file.splice(0..0, *b"MAGIC");
    }
    let prefix = &gaining(&start(), &files, Kind::Prefix)[0];
    let found = leaves(&prefix.library, &slices(&files), ONE).unwrap();
    let [rest] = &found[..] else {
        panic!("{found:?}");
    };
    assert_eq!((rest.path.as_str(), rest.views.len()), ("null/f1", 3));
    assert_eq!((rest.views[1].file, rest.views[1].start), (1, 5));
    assert_eq!(rest.views[1].bytes, &files[1][5..]);
    files[1][0] = b'm';
    let unread = leaves(&prefix.library, &slices(&files), ONE);
    assert_eq!(unread, Err(NoLeaves::NotRead(1)));
    assert_eq!(unread.unwrap_err().to_string(), "file 1 is not read");
}

#[test]
fn a_constant_is_no_longer_than_its_bound() {
    let shared = Random::new(15).bytes(MAX_CONSTANT + 500);
    let mut files = random_files(16, 3, 20);
    for file in &mut files {
        file.splice(0..0, shared.iter().copied());
    }
    let proposed = proposed(&start(), &files);
    assert_eq!(proposed.reached.of("constant"), 1);
    let prefix = proposed.moves.iter().find(|one| one.kind == Kind::Prefix);
    let words = &prefix.expect("a prefix").words;
    assert!(
        words.starts_with("null/f0: starts with the 1024 bytes "),
        "{words}"
    );
}

#[test]
fn a_view_of_more_records_than_the_bound_is_of_no_chain() {
    // Each byte is a record: a length of nothing, and nothing.
    let files = vec![vec![0; 70_000], vec![0; 70_001]];
    let proposed = proposed(&start(), &files);
    assert!(
        proposed.reached.of("records") >= 1,
        "{:?}",
        proposed.reached
    );
    let endless = "null/f0: records of a length u1 and length bytes, to the end";
    assert!(proposed.moves.iter().all(|one| one.words != endless));
}
