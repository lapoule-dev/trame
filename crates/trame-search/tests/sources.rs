//! One source left out: the share of a claim is worked out from what its
//! move gathers, and here each claim is made again from the files of the
//! other sources, as many times as there are sources, and tried on the
//! files of the one left out.

mod common;

use std::collections::{BTreeMap, BTreeSet};

use common::{Is, ONE, Random, layout, proposed_of, record, slices};
use trame_core::model::Library;
use trame_score::{Files, NoScore, score};
use trame_search::claim::Support;
use trame_search::moves::{Kind, Proposal};
use trame_search::sources::Sources;
use trame_search::{Limits, search_of, start};

/// Files, each with the name of its source.
type Named = Vec<(Vec<u8>, String)>;

fn split(files: &Named) -> (Vec<Vec<u8>>, Vec<Option<&str>>) {
    let bytes = files.iter().map(|(bytes, _)| bytes.clone()).collect();
    let names = files.iter().map(|(_, name)| Some(name.as_str())).collect();
    (bytes, names)
}

fn moves(library: &Library, files: &Named) -> Vec<Proposal> {
    let (bytes, names) = split(files);
    proposed_of(library, &bytes, &names).moves
}

/// Whether a description reads every one of these files.
fn reads(library: &Library, files: &Named) -> bool {
    let (bytes, _) = split(files);
    let bytes = slices(&bytes);
    let on = Files {
        seen: &bytes,
        held: &[],
    };
    match score(library, &on) {
        Ok(_) => true,
        Err(NoScore::Impossible(_)) => false,
        Err(why @ NoScore::Unscored(_)) => panic!("{why}"),
    }
}

/// What a claim says whatever the files are: a move says one thing of these
/// kinds about a leaf, as far as its views go, and for the others the words
/// are the claim.
fn same(one: &Proposal, other: &Proposal) -> bool {
    let as_far_as_seen = matches!(
        one.kind,
        Kind::Prefix | Kind::Suffix | Kind::OneOf | Kind::Within
    );
    one.kind == other.kind
        && one.place == other.place
        && (as_far_as_seen || one.words == other.words)
}

/// How many claims of each kind were made again without each source, and
/// how many of them had no source, one or more refused.
#[derive(Default)]
struct Counted(BTreeMap<Kind, [usize; 3]>);

impl Counted {
    /// Makes each claim of a description again, from the files of all the
    /// sources but one, for each of those that have its place, and holds
    /// that as many are refused as the claim says.
    fn count(&mut self, library: &Library, files: &Named) {
        // As the search groups them: the copies of a file are of one source.
        let (bytes, names) = split(files);
        let sources = Sources::of(&slices(&bytes), &names);
        if sources.count() < 2 {
            return;
        }
        let without = |out: usize| -> (Named, Named) {
            let of = files.iter().enumerate();
            let (left, others): (Vec<_>, Vec<_>) =
                of.partition(|(at, _)| sources.of_file(*at) == out);
            let files =
                |of: Vec<(usize, &(Vec<u8>, String))>| of.iter().map(|one| one.1.clone()).collect();
            (files(others), files(left))
        };
        let parts: Vec<(Named, Named)> = (0..sources.count()).map(without).collect();
        let again: Vec<Vec<Proposal>> = parts
            .iter()
            .map(|(others, _)| moves(library, others))
            .collect();
        for one in moves(library, files) {
            let Some(claim) = &one.claim else { continue };
            // A source that has not the place obeys.
            assert_eq!(claim.sources, sources.count(), "{}", one.words);
            // From fewer files there may be too little evidence for the
            // move to propose it, or values that are all one.
            let made = again
                .iter()
                .map(|all| all.iter().find(|other| same(&one, other)));
            let Some(made) = made.collect::<Option<Vec<_>>>() else {
                continue;
            };
            let refused = made.iter().zip(&parts);
            let refused = refused.filter(|(made, (_, out))| !reads(&made.library, out));
            let refused = refused.count();
            assert_eq!(claim.refused, refused, "{} of {:?}", one.words, one.kind);
            let support = Support {
                all: sources.count(),
                sources: sources.count(),
                refused,
            };
            assert_eq!(claim.share, support.share());
            let kind = self.0.entry(one.kind).or_default();
            kind[refused.min(2)] += 1;
        }
    }
}

/// So many files of each of some sources: what is of the source is drawn
/// once for each, then its files are made from it.
fn of_sources<T>(
    random: &mut Random,
    sources: usize,
    files: usize,
    of: impl Fn(&mut Random) -> T,
    file: impl Fn(&T, &mut Random) -> Vec<u8>,
) -> Named {
    let mut all = Named::new();
    for source in 0..sources {
        let own = of(random);
        for _ in 0..1 + random.below(files) {
            all.push((file(&own, random), format!("source {source}")));
        }
    }
    all
}

#[test]
fn a_source_is_refused_by_what_the_others_say_as_often_as_the_claim_says() {
    let mut counted = Counted::default();
    let step = |library: &Library, files: &Named, words: &str| {
        let mut all = moves(library, files).into_iter();
        all.find(|one| one.words == words).map(|one| one.library)
    };
    let mut random = Random::new(61);
    for _ in 0..40 {
        let sources = 2 + random.below(5);
        // Files that start and end with bytes that are always the same, and
        // then with a few that are those of their source.
        let ends = of_sources(
            &mut random,
            sources,
            6,
            |random| (random.among(&[0, 1], 5), random.among(&[0, 1], 5)),
            |(start, end), random| {
                let len = 8 + random.below(8);
                [b"HDR!!", &start[..], &random.bytes(len), end, b"!!END"].concat()
            },
        );
        counted.count(&start(), &ends);
        // Two numbers of few values that are of the source, a number and
        // two bytes that are always the same, and a tag of the source.
        let values = of_sources(
            &mut random,
            sources,
            60,
            |random| {
                let few = (0..3).map(|_| random.below(9) as u8).collect::<Vec<u8>>();
                (few, 100 + random.below(6) as u8)
            },
            |(few, from), random| {
                let one = few[random.below(3)];
                let other = from + random.below(12) as u8;
                [&[one, other, 7, 0xca, 0xfe][..], &random.bytes(9)].concat()
            },
        );
        let u1 = Is::Number("u1");
        counted.count(&layout(&[u1, u1, u1, Is::Bytes(2)]), &values);
        // The size of the file, then bytes; and records.
        let sized = of_sources(
            &mut random,
            sources,
            12,
            |random| random.below(9),
            |from, random| {
                let len = from + random.below(30);
                [&(len as u16 + 2).to_be_bytes()[..], &random.bytes(len)].concat()
            },
        );
        counted.count(&layout(&[Is::Number("u2be")]), &sized);
        let records = of_sources(
            &mut random,
            sources,
            6,
            |random| random.below(9) as u8,
            |tag, random| {
                let one = |random: &mut Random| {
                    let len = random.below(30);
                    record(0xa0 + tag, &random.bytes(len))
                };
                (0..4).map(|_| one(random)).collect::<Vec<_>>().concat()
            },
        );
        counted.count(&start(), &records);
        // Files of one byte, and nothing in the description says so.
        let one = |low: usize| move |_: &(), random: &mut Random| vec![random.below(low) as u8];
        let short = of_sources(&mut random, sources, 40, |_| (), one(4));
        counted.count(&start(), &short);
        // As many bytes of two values as the first says; and bytes of two
        // kinds, told apart by the first, which may not be there.
        let part = |number: &usize, random: &mut Random| {
            let number = number + random.below(6);
            let part = random.among(&[0, 1], 2 * number);
            [&[number as u8][..], &part, &random.bytes(12)].concat()
        };
        let parts = of_sources(&mut random, sources, 40, |random| 1 + random.below(3), part);
        counted.count(&layout(&[u1]), &parts);
        let kinds = |_: &(), random: &mut Random| {
            let kind = random.below(2) as u8;
            let body = match kind {
                0 => random.among(&[0x20, 0x21], 24),
                _ => random.bytes(24),
            };
            [vec![kind], body].concat()
        };
        let kinds = of_sources(&mut random, sources, 40, |_| (), kinds);
        if let Some(cut) = step(&start(), &kinds, "null/f0: its first 1 bytes apart") {
            counted.count(&cut, &kinds);
        }
    }
    let mut claiming: Vec<Kind> = counted.0.keys().copied().collect();
    claiming.sort_unstable();
    let expected = [
        Kind::Prefix,
        Kind::Suffix,
        Kind::Chain,
        Kind::Number,
        Kind::Whole,
        Kind::Bits,
        Kind::Sized,
        Kind::Switch,
        Kind::Constant,
        Kind::OneOf,
        Kind::Within,
    ];
    assert_eq!(claiming, expected);
    // The kinds whose claims go as far as the files do are refused by none,
    // by one source and by more; the others never are.
    for (kind, [none, one, more]) in counted.0 {
        let may = match kind {
            Kind::Prefix | Kind::Suffix => (true, true, true),
            Kind::OneOf | Kind::Within => (true, true, true),
            _ => (true, false, false),
        };
        assert_eq!((none > 0, one > 0, more > 0), may, "{kind:?}");
    }
}

#[test]
fn numbers_that_are_each_of_one_source_are_no_closed_set() {
    // Files of records that each repeat a number of the file: many views
    // show each number, and one file.
    let mut random = Random::new(62);
    let mut own = |files: usize| -> Vec<Vec<u8>> {
        let file = |_| {
            let own = random.bytes(2);
            let one = |random: &mut Random| {
                let len = 4 + random.below(20);
                [&own[..], &[len as u8], &random.bytes(len)].concat()
            };
            (0..30)
                .map(|_| one(&mut random))
                .collect::<Vec<_>>()
                .concat()
        };
        (0..files).map(file).collect()
    };
    let (seen, held) = (own(4), own(40));
    let words = "null/f0: records of a tag of two bytes, a length u1 and length bytes, to the end";
    let chain = the_move(&start(), &seen, words);
    let few = moves_of(&chain.library, &seen).into_iter();
    let mut few =
        few.filter(|one| one.kind == Kind::OneOf && one.words.starts_with("null::t0/tag"));
    let few = few.next().expect("the numbers");
    let claim = few.claim.as_ref().expect("a claim");
    assert_eq!((claim.views, claim.sources, claim.refused), (120, 4, 4));
    assert!((claim.share - 1.0 / 6.0).abs() < 1e-12);
    let named = |files: Vec<Vec<u8>>| files.into_iter().map(|file| (file, String::new()));
    let read = named(held).filter(|file| reads(&few.library, &vec![file.clone()]));
    assert_eq!(read.count(), 0);
}

fn moves_of(library: &Library, files: &[Vec<u8>]) -> Vec<Proposal> {
    proposed_of(library, files, &[]).moves
}

#[track_caller]
fn the_move(library: &Library, files: &[Vec<u8>], words: &str) -> Proposal {
    let mut all = moves_of(library, files).into_iter();
    all.find(|one| one.words == words).expect(words)
}

#[test]
fn a_run_is_as_sure_as_its_length_is_shown() {
    // Three files that end with 100 zeros at least: the one that has the
    // fewest alone says how many, and a file never seen has fewer one time
    // in four.
    let mut random = Random::new(63);
    let mut ended = |zeros: usize| [random.bytes(40), vec![0; zeros]].concat();
    let suffix = |files: &[Vec<u8>]| {
        let all = moves_of(&start(), files).into_iter();
        let suffix = all.filter(|one| one.kind == Kind::Suffix).next();
        let claim = suffix.expect("the zeros").claim.expect("a claim");
        (claim.kind, claim.sources, claim.refused, claim.share)
    };
    let files = [ended(130), ended(107), ended(160)];
    assert_eq!(suffix(&files), (Kind::Signature, 3, 1, 1.0 - 2.0 / 5.0));
    // Two have the fewest: neither alone says it.
    let files = [ended(107), ended(107), ended(160)];
    assert_eq!(suffix(&files), (Kind::Signature, 3, 0, 1.0 - 1.0 / 25.0));
    // Two files: each alone says that the other is no longer.
    let files = [ended(130), ended(107)];
    let (_, sources, refused, share) = suffix(&files);
    assert_eq!((sources, refused, share), (2, 2, 1.0 - 3.0 / 4.0));
}

#[test]
fn one_source_shows_nothing_of_another_and_it_is_told() {
    // Files that all start with the same eight bytes.
    let mut random = Random::new(64);
    let files: Vec<Vec<u8>> = (0..12)
        .map(|_| [&b"ONESTART"[..], &random.bytes(40)].concat())
        .collect();
    let limits = Limits {
        budget: 6,
        threads: ONE,
        ..Limits::default()
    };
    let searched = |files: &[Vec<u8>], names: &[Option<&str>]| {
        search_of(&slices(files), names, &[], &limits).unwrap()
    };
    let of = |files: &[Vec<u8>], names: &[Option<&str>]| {
        let found = searched(files, names);
        let words = "null/f0: starts with the 8 bytes 4f 4e 45 53 54 41 52 54";
        let start = found.nodes.iter().find(|node| node.words == words);
        let claim = start.expect("the start").claims[0].clone();
        let told = (claim.files, claim.sources, claim.refused);
        (told, claim.share, found.witnesses)
    };
    // Each is a source of its own.
    let (told, share, witnesses) = of(&files, &[]);
    assert_eq!((told, share), ((12, 12, 0), 1.0 - 1.0 / 196.0));
    let told = (witnesses.files, witnesses.sources, witnesses.copies);
    assert_eq!(told, (12, 12, 0));
    // All of one, by its name.
    let one = vec![Some("a capture"); 12];
    let (told, share, witnesses) = of(&files, &one);
    assert_eq!((told, share), ((12, 1, 1), 1.0 - 2.0 / 3.0));
    assert_eq!((witnesses.files, witnesses.sources), (12, 1));
    // All of one, being the same bytes.
    let copies = vec![files[0].clone(); 12];
    let found = searched(&copies, &[]);
    let witnesses = found.witnesses;
    let told = (witnesses.files, witnesses.sources, witnesses.copies);
    assert_eq!(told, (12, 1, 11));
    let claims = found.nodes.iter().flat_map(|node| &node.claims);
    let shares: BTreeSet<String> = claims.map(|claim| format!("{:.3}", claim.share)).collect();
    assert_eq!(shares, BTreeSet::from(["0.333".to_string()]));
    // Of three sources, the outline says it.
    let three: Vec<Option<&str>> = (0..12).map(|at| Some(["a", "b", "c"][at % 3])).collect();
    let found = searched(&files, &three);
    let said = &found.kept[0].outline;
    let start = "f0: signature 4f 4e 45 53 54 41 52 54 (12 files of 3 sources, 12 views)\n";
    assert!(said.starts_with(start), "{said}");
}
