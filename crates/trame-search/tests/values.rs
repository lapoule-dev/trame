//! What the values of a field show: that it is always the same, that it is
//! one of some, that it stays between two others. For each, files that obey
//! and files that do not, and what the claim adds, to the bit.

mod common;

use std::collections::BTreeSet;
use std::num::NonZero;

use common::{ONE, Random, gains, holds, proposed, record, slices};
use trame_core::expr::Expr;
use trame_core::model::{Attr, Extent, Library, Number, Size, Type, What};
use trame_core::prim::Prim;
use trame_score::{Files, description_bits, score};
use trame_search::claim::{Shown, Support};
use trame_search::moves::{Kind, Proposal};
use trame_search::{Limits, outline, search, start, value};

/// A field of a layout: bytes, a number or bits.
#[derive(Clone, Copy)]
enum Is {
    Bytes(i128),
    Number(&'static str),
    Bits(u8),
}
use Is::{Bits, Bytes};

/// A description of these fields, one after the other, then bytes to the
/// end: they are there whatever the file.
fn layout(fields: &[Is]) -> Library {
    let sized = |size: Size| Attr {
        extent: Some(Extent::Sized {
            size,
            terminator: None,
            pad_right: None,
        }),
        ..Attr::new(What::Bytes)
    };
    let field = |is: &Is| match is {
        Bytes(count) => sized(Size::Bytes(Expr::Int(*count))),
        Is::Number(name) => {
            let prim = Prim::from_name(name).unwrap();
            Attr::new(What::Number(Number::Exact(prim)))
        }
        Bits(width) => Attr::new(What::Bits {
            width: *width,
            order: None,
        }),
    };
    let fields = fields.iter().map(field).chain([sized(Size::ToEnd)]);
    let named = |(at, attr): (usize, Attr)| Attr {
        id: Some(format!("f{at}")),
        ..attr
    };
    Library::alone(Type {
        id: "null".into(),
        seq: fields.enumerate().map(named).collect(),
        ..Type::default()
    })
}

/// So many files that each start with these bytes, and go on with any.
fn files(count: usize, mut head: impl FnMut(usize, &mut Random) -> Vec<u8>) -> Vec<Vec<u8>> {
    let mut random = Random::new(41);
    let file = |at| [head(at, &mut random), random.bytes(16)].concat();
    (0..count).map(file).collect()
}

/// The move of one kind on one field of a description, when it is proposed.
fn of_field(library: &Library, seen: &[Vec<u8>], field: &str, kind: Kind) -> Option<Proposal> {
    let moves = proposed(library, seen).moves.into_iter();
    let mut of = moves.filter(|one| one.kind == kind && one.words.starts_with(field));
    let one = of.next();
    assert!(of.next().is_none(), "two {kind:?} of {field}");
    one
}

/// How many moves of a kind were withheld on a description.
fn withheld(library: &Library, seen: &[Vec<u8>], kind: Kind) -> u64 {
    let withheld = proposed(library, seen).withheld;
    withheld.get(&kind).copied().unwrap_or(0)
}

/// How many of these files a description reads.
fn read(library: &Library, seen: &[Vec<u8>], held: &[Vec<u8>]) -> usize {
    let (seen, held) = (slices(seen), slices(held));
    let files = Files {
        seen: &seen,
        held: &held,
    };
    score(library, &files).expect("possible").held.possible
}

/// Holds that a claim adds so many bits of evidence for each view, less
/// what the description grows by, and that the scorer finds the same.
#[track_caller]
fn adds(from: &Library, one: &Proposal, seen: &[Vec<u8>], a_view: f64) {
    holds(from, one, seen);
    let grown = description_bits(&one.library) - description_bits(from);
    let added = gains(&one.library, seen).structure - gains(from, seen).structure;
    let claim = one.claim.as_ref().expect("a claim");
    let expected = a_view * claim.views as f64 - grown;
    assert!(
        (added - expected).abs() < 1e-6,
        "{}: {added}, and {expected} expected",
        one.words
    );
    let a_file = a_view * claim.views as f64 / claim.files as f64;
    assert!((claim.determined_bits_a_file - a_file).abs() < 1e-9);
}

/// The share of a claim that every file has the place of.
fn share(shown: Shown, files: usize, views: usize) -> f64 {
    let seen = files;
    shown.share(Support { seen, files, views })
}

#[test]
fn a_field_that_is_always_worth_the_same_is_a_constant() {
    // Four bytes, a number of two, and four bits before four others: each
    // is always the same but the last.
    let head = |_, random: &mut Random| {
        let last = 0x40 | random.below(16) as u8;
        [&[0xca, 0xfe, 0xba, 0xbe, 0x34, 0x12], &[last][..]].concat()
    };
    let fields = [Bytes(4), Is::Number("u2le"), Bits(4), Bits(4)];
    let library = layout(&fields);
    for count in [2, 20, 2000] {
        let seen = files(count, head);
        let of = |field: &str| of_field(&library, &seen, field, Kind::Constant);
        // The four bytes are at the start of every file: a signature.
        let bytes = of("null/f0").expect("the bytes");
        assert_eq!(bytes.words, "null/f0: always the 4 bytes ca fe ba be");
        assert_eq!(bytes.claims(), Some(Kind::Signature));
        assert_eq!(bytes.share(), 1.0);
        adds(&library, &bytes, &seen, 32.0);
        assert!(of("null/f3").is_none());
        if count == 2 {
            // Two files determine 32 bits of the number, and eight of the
            // four bits: less than it takes to say them.
            assert!(of("null/f1").is_none() && of("null/f2").is_none());
            assert_eq!(withheld(&library, &seen, Kind::Constant), 2);
            continue;
        }
        let number = of("null/f1").expect("the number");
        assert_eq!(number.words, "null/f1: always 4660");
        assert_eq!(number.claims(), Some(Kind::Constant));
        assert_eq!(number.share(), share(Shown::Always, count, count));
        adds(&library, &number, &seen, 16.0);
        let bits = of("null/f2").expect("the bits");
        assert_eq!(bits.words, "null/f2: always 4");
        adds(&library, &bits, &seen, 4.0);
        // It costs nothing any more, and a file where it is not so is
        // refused.
        let mut held = files(3, head);
        held[1][6] = 0x5f;
        assert_eq!(read(&library, &seen, &held), 3);
        assert_eq!(read(&bits.library, &seen, &held), 2);
    }
}

#[test]
fn one_bit_that_is_always_the_same_is_true_or_false() {
    // A byte under 128, then a byte of 128 at least: one bit is always 0,
    // and one always 1, before seven of any value.
    let head = |_, random: &mut Random| {
        let mut any = || random.below(128) as u8;
        vec![any(), 0x80 | any()]
    };
    let library = layout(&[Bits(1), Bits(7), Bits(1), Bits(7)]);
    let seen = files(1200, head);
    for (field, worth, other) in [("null/f0", "false", 0x80), ("null/f2", "true", 0x00)] {
        let bit = of_field(&library, &seen, field, Kind::Constant).expect("the bit");
        assert_eq!(bit.words, format!("{field}: always {worth}"));
        // The scorer finds it possible, and that it adds one bit a file.
        adds(&library, &bit, &seen, 1.0);
        let said = format!("{}: 1 bits, always {worth}\n", &field["null/".len()..]);
        assert!(outline(&bit.library).contains(&said), "{said}");
        // A file where the bit is the other is refused.
        let mut held = files(3, head);
        let place = usize::from(other == 0);
        held[1][place] = held[1][place] & 0x7f | other;
        assert_eq!(read(&library, &seen, &held), 3);
        assert_eq!(read(&bit.library, &seen, &held), 2);
    }
    // One bit that takes the two values has no set and no range to say.
    let any = files(200, |_, random| random.bytes(2));
    for kind in [Kind::Constant, Kind::OneOf, Kind::Within] {
        assert!(of_field(&library, &any, "null/f0", kind).is_none());
    }
}

#[test]
fn one_view_shows_no_constant_no_set_and_no_range() {
    let library = layout(&[Bytes(4), Is::Number("u4be"), Bits(8)]);
    let one = files(1, |_, random| random.bytes(9));
    let proposed = proposed(&library, &one);
    for kind in [Kind::Constant, Kind::OneOf, Kind::Within] {
        assert!(!proposed.drafted.contains_key(&kind), "{kind:?}");
        assert!(!proposed.withheld.contains_key(&kind), "{kind:?}");
    }
}

#[test]
fn the_prefix_the_suffix_and_the_constant_never_say_the_same_twice() {
    let head = |_, random: &mut Random| [&b"ABCDEF"[..], &random.bytes(3)].concat();
    let seen = files(30, head);
    let ended: Vec<Vec<u8>> = seen
        .iter()
        .map(|file| [file, &b"END"[..]].concat())
        .collect();
    let same = vec![b"always the same".to_vec(); 30];
    // The kinds of the constants that are proposed on one leaf. No two of
    // all the moves of the description give the same one.
    let of = |library: &Library, seen: &[Vec<u8>], field: &str| {
        let moves = proposed(library, seen).moves;
        let made: BTreeSet<String> = moves.iter().map(|one| outline(&one.library)).collect();
        assert_eq!(made.len(), moves.len());
        let constants = [Kind::Prefix, Kind::Suffix, Kind::Constant];
        let of = moves.iter().filter(|one| one.words.starts_with(field));
        let of = of
            .map(|one| one.kind)
            .filter(|kind| constants.contains(kind));
        of.collect::<BTreeSet<Kind>>()
            .into_iter()
            .collect::<Vec<Kind>>()
    };
    // Bytes to the end: what they start with, what they end with.
    assert_eq!(of(&start(), &seen, "null/f0"), [Kind::Prefix]);
    assert_eq!(
        of(&start(), &ended, "null/f0"),
        [Kind::Prefix, Kind::Suffix]
    );
    // All of them, where nothing says how many they are: a prefix.
    assert_eq!(of(&start(), &same, "null/f0"), [Kind::Prefix]);
    // Bytes of a fixed size: all of them, or what they start with.
    assert_eq!(of(&layout(&[Bytes(6)]), &seen, "null/f0"), [Kind::Constant]);
    assert_eq!(of(&layout(&[Bytes(9)]), &seen, "null/f0"), [Kind::Prefix]);
    // More bytes than a constant may have: the prefix takes the first, and
    // says that the bound was reached.
    let long = vec![vec![7u8; 1100]; 3];
    let library = layout(&[Bytes(1100)]);
    assert_eq!(of(&library, &long, "null/f0"), [Kind::Prefix]);
    assert_eq!(proposed(&library, &long).reached.of("constant"), 1);
    let library = layout(&[Bytes(1024)]);
    let long = vec![vec![7u8; 1024]; 3];
    assert_eq!(of(&library, &long, "null/f0"), [Kind::Constant]);
}

#[test]
fn a_field_that_takes_few_values_is_one_of_them() {
    // A number of one byte that is one of three, a number of two bytes, the
    // lowest first, that is one of four, and three bits that are one of two.
    // Each value is there in every four files at least.
    let head = |at: usize, random: &mut Random| {
        let kind = [1, 6, 17, 6][at % 4];
        let port = [80u16, 443, 8080, 53][at % 4].to_le_bytes();
        let bits = [0x20, 0xc0][at % 2] | random.below(32) as u8;
        vec![kind, port[0], port[1], bits]
    };
    let fields = [Is::Number("u1"), Is::Number("u2le"), Bits(3), Bits(5)];
    let library = layout(&fields);
    for count in [20, 2000] {
        let seen = files(count, head);
        let of = |field: &str| of_field(&library, &seen, field, Kind::OneOf);
        let kind = of("null/f0").expect("the kinds");
        assert_eq!(kind.words, "null/f0: one of 1, 6, 17");
        assert_eq!(kind.claims(), Some(Kind::OneOf));
        adds(&library, &kind, &seen, 8.0 - 3f64.log2());
        // Every value comes twice at least: no more sure than a constant.
        assert_eq!(kind.share(), share(Shown::Always, count, count));
        let port = of("null/f1").expect("the ports");
        assert_eq!(port.words, "null/f1: one of 53, 80, 443, 8080");
        adds(&library, &port, &seen, 14.0);
        let bits = of("null/f2").expect("the bits");
        assert_eq!(bits.words, "null/f2: one of 1, 6");
        adds(&library, &bits, &seen, 2.0);
        // A file where the field is worth another value is refused.
        let mut held = files(4, head);
        held[2][0] = 18;
        assert_eq!(read(&library, &seen, &held), 4);
        assert_eq!(read(&kind.library, &seen, &held), 3);
    }
    // Two files determine less than it takes to list the values: the claim
    // is withheld, and so are the ranges.
    let seen = files(2, head);
    for field in ["null/f0", "null/f1", "null/f2"] {
        assert!(of_field(&library, &seen, field, Kind::OneOf).is_none());
    }
    assert!(withheld(&library, &seen, Kind::OneOf) >= 3);
    // Where one value of the twenty comes once, the next file is expected
    // to have a value never seen once in twenty.
    let mut seen = files(20, head);
    seen[7][0] = 200;
    let kind = of_field(&library, &seen, "null/f0", Kind::OneOf).expect("the kinds");
    assert_eq!(kind.words, "null/f0: one of 1, 6, 17, 200");
    assert!((kind.share() - 0.95).abs() < 1e-12);
}

#[test]
fn a_set_lists_as_many_values_as_the_bound_and_no_more() {
    // A number of two bytes that takes so many values, forty times each.
    let of = |values: usize| {
        let head =
            |at: usize, _: &mut Random| (((at % values) * 977) as u16).to_be_bytes().to_vec();
        let seen = files(40 * values, head);
        let library = layout(&[Is::Number("u2be")]);
        let proposed = proposed(&library, &seen);
        let drafted = proposed.drafted.get(&Kind::OneOf).copied();
        (drafted, proposed.reached.of("listed"))
    };
    assert_eq!(of(64), (Some(1), 0));
    assert_eq!(of(65), (None, 1));
    // As many values as files: there is nothing to list, and nothing was
    // left out for the bound.
    let seen = files(300, |_, random| random.bytes(2));
    let proposed = proposed(&layout(&[Is::Number("u2be")]), &seen);
    assert!(!proposed.drafted.contains_key(&Kind::OneOf));
    assert_eq!(proposed.reached.of("listed"), 0);
}

#[test]
fn a_field_that_stays_between_two_values_is_within_them() {
    // A number of four bytes from 1000 to 2023, and five bits from 3 to 6.
    // The first files have the least and the greatest.
    let head = |at: usize, random: &mut Random| {
        let number = match at {
            0 => 1000,
            1 => 2023,
            _ => 1000 + random.below(1024) as u32,
        };
        let bits = [3, 6, 4, 5][at % 4] << 3 | random.below(8) as u8;
        [&number.to_be_bytes()[..], &[bits]].concat()
    };
    let library = layout(&[Is::Number("u4be"), Bits(5), Bits(3)]);
    for count in [20, 2000] {
        let seen = files(count, head);
        let of = |field: &str| of_field(&library, &seen, field, Kind::Within);
        let number = of("null/f0").expect("the range");
        assert_eq!(number.words, "null/f0: within 1000 to 2023");
        assert_eq!(number.claims(), Some(Kind::Within));
        adds(&library, &number, &seen, 22.0);
        let once = 1.0 - 2.0 / (count as f64 + 1.0);
        assert!((number.share() - once).abs() < 1e-12);
        let bits = of("null/f1").expect("the bits");
        assert_eq!(bits.words, "null/f1: within 3 to 6");
        adds(&library, &bits, &seen, 3.0);
        // The least and the greatest are read, and what is out is refused.
        let of = |number: u32| [&number.to_be_bytes()[..], &[0x18], &[0; 9]].concat();
        let held: Vec<Vec<u8>> = [999, 1000, 2023, 2024].map(of).to_vec();
        assert_eq!(read(&library, &seen, &held), 4);
        assert_eq!(read(&number.library, &seen, &held), 2);
    }
    // Three bits that take every value have no set and no range to say.
    let seen = files(200, head);
    for kind in [Kind::OneOf, Kind::Within] {
        assert!(of_field(&library, &seen, "null/f2", kind).is_none());
    }
}

#[test]
fn a_range_that_few_files_show_is_worth_less_than_the_plain_number() {
    // Files of a signature of thirty-two bytes and of a number from 0 to
    // 1023 in four bytes.
    let mut signature = Random::new(43).bytes(32);
    signature[0] = 0xd5;
    let head = |_: usize, random: &mut Random| {
        let number = random.below(1024) as u32;
        [&signature[..], &number.to_be_bytes()].concat()
    };
    let worth = |count: usize| {
        let seen = files(count, head);
        let plain = layout(&[Bytes(32), Is::Number("u4be")]);
        let signed = of_field(&plain, &seen, "null/f0", Kind::Constant);
        let signed = signed.expect("the signature").library;
        let range = of_field(&signed, &seen, "null/f1", Kind::Within).expect("the range");
        let without = value(1.0, gains(&signed, &seen));
        (value(range.share(), gains(&range.library, &seen)), without)
    };
    // The range adds bits under both codes on six files as on six hundred.
    // Two in seven of the new files are out of it by what six show, and two
    // in six hundred and one by what six hundred do.
    let (range, without) = worth(6);
    assert!(range < without, "{range} and {without} without");
    let (range, without) = worth(600);
    assert!(range > without, "{range} and {without} without");
}

#[test]
fn a_field_that_is_there_when_there_is_room_keeps_its_condition() {
    // Two bytes cut out of a leaf that goes to the end, then made a number:
    // one value, one of two, or a range.
    let sized = |of: &dyn Fn(usize) -> u16| files(40, |at, _| of(at).to_be_bytes().to_vec());
    let cases: [(Kind, &str, Vec<Vec<u8>>); 3] = [
        (Kind::Constant, "always 258", sized(&|_| 258)),
        (Kind::OneOf, "one of 3, 258", sized(&|at| [3, 258][at % 2])),
        (Kind::Within, "within 7 to 46", sized(&|at| 7 + at as u16)),
    ];
    for (kind, words, seen) in cases {
        let mut library = start();
        for words in [
            "null/f0: its first 2 bytes apart",
            "null/f0: a number, u2be",
        ] {
            let moves = proposed(&library, &seen).moves;
            let one = moves.into_iter().find(|one| one.words == words);
            library = one.expect(words).library;
        }
        let one = of_field(&library, &seen, "null/f0", kind).expect(words);
        assert_eq!(one.words, format!("null/f0: {words}"));
        holds(&library, &one, &seen);
        // A file too short for the number is read, by the one and by the
        // other.
        let held = [&b"\x01\x02ab"[..], b"\x01", b"", b"\xff\xff"].map(<[u8]>::to_vec);
        assert_eq!(read(&library, &seen, &held), 4);
        let expected = if kind == Kind::Within { 2 } else { 3 };
        assert_eq!(read(&one.library, &seen, &held), expected, "{words}");
    }
}

/// Files of a number of one byte that is one of three, and of two parts of
/// as many bytes each as the number says.
fn sized_by_few(count: usize) -> Vec<Vec<u8>> {
    let mut random = Random::new(44);
    let file = |at: usize| {
        let number = [4u8, 9, 30][at % 3];
        let len = usize::from(number);
        let parts = [random.among(&[0, 1], len), random.among(&[8, 9], len)].concat();
        [&[number][..], &parts, &random.bytes(3 + at % 20)].concat()
    };
    (0..count).map(file).collect()
}

#[test]
fn a_number_that_is_one_of_some_sizes_a_part_still() {
    // The number is said to be one of three, or in a range, and then to
    // size the two parts: what it determines more is that they fit, by the
    // values that are allowed. Then the parts are cut in two, and the
    // number sizes the first alone: more of its values fit. What the values
    // themselves determine is not lost.
    let library = layout(&[Is::Number("u1")]);
    let seen = sized_by_few(60);
    let words = [
        "null/f1: its first 2 * f0 bytes apart",
        "null/f1: its first f0 bytes apart",
    ];
    let of_words = |library: &Library, words: &str| {
        let mut moves = proposed(library, &seen).moves.into_iter();
        moves.find(|one| one.words == words).expect("a part")
    };
    let determined = |one: &Proposal| one.claim.as_ref().unwrap().determined_bits_a_file;
    for kind in [Kind::OneOf, Kind::Within] {
        let few = of_field(&library, &seen, "null/f0", kind).expect("the values");
        let both = of_words(&few.library, words[0]);
        holds(&few.library, &both, &seen);
        assert!(determined(&both) > 0.0);
        let cut = of_words(&both.library, words[1]);
        holds(&both.library, &cut, &seen);
        assert!(determined(&cut) < 0.0);
        // With one part first and the other after it, the second determines
        // nothing more of the number.
        let first = of_words(&few.library, words[1]);
        let second = "null/f2: its first f0 bytes apart";
        let second = of_words(&first.library, second);
        holds(&first.library, &second, &seen);
        assert_eq!(determined(&second), 0.0);
    }
    // The other way round, the values of a number that sizes a part are
    // left to the scorer: neither claim is proposed.
    let sized = of_words(&library, words[0]);
    for kind in [Kind::OneOf, Kind::Within] {
        assert!(of_field(&sized.library, &seen, "null/f0", kind).is_none());
        assert_eq!(withheld(&sized.library, &seen, kind), 0);
    }
}

#[test]
fn what_follows_a_part_is_not_for_the_part() {
    // A number, the part that it sizes, bytes, and four bytes that every
    // file ends with. Once these are claimed, no value of the number takes
    // them for the part: it determines more, whether it is any number or
    // one of six.
    let mut random = Random::new(43);
    let mut file = |number: usize| {
        let body = random.among(&[0, 1], number);
        [&[number as u8][..], &body, &random.bytes(12), b"END."].concat()
    };
    let seen: Vec<Vec<u8>> = (0..60).map(|at| file(at % 6)).collect();
    let any = layout(&[Is::Number("u1")]);
    let one_of_six = of_field(&any, &seen, "null/f0", Kind::OneOf).expect("the values");
    for library in [any, one_of_six.library] {
        let sized = |library: &Library| {
            let mut moves = proposed(library, &seen).moves.into_iter();
            let words = "null/f1: its first f0 bytes apart";
            let sized = moves.find(|one| one.words == words).expect("the part");
            holds(library, &sized, &seen);
            sized.claim.expect("a claim").determined_bits_a_file
        };
        let end = of_field(&library, &seen, "null/f1", Kind::Suffix).expect("the end");
        let (with, without) = (sized(&end.library), sized(&library));
        assert!(with > without || without == 0.0, "{with} and {without}");
    }
}

#[test]
fn a_claim_of_a_number_that_sizes_a_part_counts_what_it_adds() {
    // A number that says how many bytes follow it. Four files show it.
    // Where the number sizes a part already, it had to fit: the claim adds
    // less, not enough of it in four files, and enough in many.
    let files = |count: usize| {
        let mut random = Random::new(47);
        let file = |at: usize| {
            let number = 40 + 3 * (at % 9);
            [&(number as u16).to_be_bytes()[..], &random.bytes(number)].concat()
        };
        (0..count).map(file).collect::<Vec<_>>()
    };
    let whole = |library: &Library, seen: &[Vec<u8>]| {
        let whole = of_field(library, seen, "null/f0", Kind::Whole);
        whole.inspect(|one| holds(library, one, seen))
    };
    let library = layout(&[Is::Number("u2be")]);
    let sizes = |seen: &[Vec<u8>]| {
        let mut moves = proposed(&library, seen).moves.into_iter();
        let words = "null/f1: its first f0 - 2 bytes apart";
        moves.find(|one| one.words == words).expect("a part")
    };
    let few = files(4);
    let determined = |one: Option<Proposal>| {
        let claim = one.and_then(|one| one.claim);
        claim.map(|claim| claim.determined_bits_a_file)
    };
    assert_eq!(determined(whole(&library, &few)), Some(16.0));
    let part = sizes(&few).library;
    assert_eq!(determined(whole(&part, &few)), None);
    assert_eq!(withheld(&part, &few, Kind::Whole), 1);
    let many = files(60);
    let added = determined(whole(&sizes(&many).library, &many)).expect("the size");
    assert!(added > 5.0 && added < 6.5, "{added}");
}

#[test]
fn a_size_is_never_less_than_nothing() {
    // A number of one byte that counts itself and two bytes more, and a
    // part of as many bytes as it says without them. It is worth 3 at least
    // where the part is sized by all three.
    let part = |least: usize| {
        let file = |at: usize, random: &mut Random| {
            let number = least + at % 6;
            let body = random.among(&[0, 1], number.saturating_sub(3));
            [&[number as u8, 0xe0 + (at % 2) as u8, 0xe2][..], &body].concat()
        };
        let seen = files(60, file);
        let library = layout(&[Is::Number("u1"), Bytes(2)]);
        let moves = proposed(&library, &seen).moves;
        let words = "null/f2: its first f0 - 3 bytes apart";
        let sized = moves.into_iter().find(|one| one.words == words);
        sized.map(|one| (library, one, seen))
    };
    let (library, sized, seen) = part(3).expect("the part");
    holds(&library, &sized, &seen);
    // A file never seen where the number says less than nothing.
    let held = [&b"\x03\xe0\xe2abc"[..], b"\x02\xe0\xe2abc"].map(<[u8]>::to_vec);
    assert_eq!(read(&library, &seen, &held), 2);
    assert_eq!(read(&sized.library, &seen, &held), 1);
    // Were it so in a file seen, it is no size.
    assert!(part(2).is_none());
}

#[test]
fn a_search_says_what_the_values_of_the_fields_show() {
    // Records of a tag that is one of three, in files that start with a
    // number that is always the same: the search makes the claims, and
    // counts each with its files and its views.
    let mut random = Random::new(45);
    let file = |random: &mut Random| {
        let mut file = vec![0x01, 0x00];
        for _ in 0..4 {
            let len = 6 + random.below(30);
            file.extend(record(
                [0x21, 0x5a, 0xf0][random.below(3)],
                &random.bytes(len),
            ));
        }
        file
    };
    let seen: Vec<Vec<u8>> = (0..40).map(|_| file(&mut random)).collect();
    let limits = Limits {
        budget: 40,
        threads: NonZero::new(2).unwrap_or(ONE),
        ..Limits::default()
    };
    let found = search(&slices(&seen), &[], &limits).unwrap();
    let best = &found.kept[0];
    let tags = best.claims.iter().find(|one| one.kind == Kind::OneOf);
    let tags = tags.expect("the tags");
    assert_eq!(tags.words, "null::t1/tag: one of 33, 90, 240");
    assert_eq!(
        (tags.field.as_str(), tags.files, tags.views),
        ("null::t1/tag", 40, 160)
    );
    assert_eq!(tags.share, share(Shown::Always, 40, 160));
    let a_file = 4.0 * (8.0 - 3f64.log2());
    assert!((tags.determined_bits_a_file - a_file).abs() < 1e-9);
    let first = best.claims.iter().find(|one| one.field == "null/f0");
    assert_eq!(first.expect("the start").kind, Kind::Signature);
}
