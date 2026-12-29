//! The evidence that files give for a description and for each thing that
//! it says: what is determined, less what saying it costs.

use trame_cli::{Engine, Parser};
use trame_core::expr::Expr;
use trame_core::model::{Attr, Library, Repeat, Type, Valid, What};
use trame_score::evidence::without;
use trame_score::{
    Construction, Files, NoScore, Score, description_bits, null, score, score_parser,
    score_where_read,
};
use trame_testing::drawn::{Choices, drawn};
use trame_testing::lowering::library;
use trame_testing::model::{named, number, user};

const REST: &str = "{id: rest, size-eos: true}";

/// A description written as Kaitai writes one, named `t`: each line is a
/// field.
fn described(fields: &[&str]) -> Library {
    let fields: Vec<String> = fields
        .iter()
        .map(|field| format!("  - {field}\n"))
        .collect();
    library(&format!("meta: {{id: t}}\nseq:\n{}", fields.concat()))
}

fn slices(files: &[Vec<u8>]) -> Vec<&[u8]> {
    files.iter().map(|file| &file[..]).collect()
}

/// The score of a description on files that are all seen.
fn scored(library: &Library, files: &[Vec<u8>]) -> Score {
    let files = Files {
        seen: &slices(files),
        held: &[],
    };
    score(library, &files).expect("a score")
}

/// The construction of a field in a score.
#[track_caller]
fn said<'a>(score: &'a Score, path: &str, what: &str) -> &'a Construction {
    let is = |one: &&Construction| one.path == path && one.what == what;
    let found = score.constructions.iter().find(is);
    found.unwrap_or_else(|| panic!("no {what} of {path} in {:?}", score.constructions))
}

#[track_caller]
fn close(one: f64, other: f64) {
    assert!((one - other).abs() < 1e-9, "{one} and {other}");
}

/// So many files that start with these bytes and go on with a few that
/// differ.
fn starting(with: &[u8], files: usize) -> Vec<Vec<u8>> {
    let file = |number: usize| {
        let rest = (number as u32).to_le_bytes();
        [with, &rest[..number % 4]].concat()
    };
    (0..files).map(file).collect()
}

#[test]
fn the_evidence_of_a_constant_grows_by_what_it_determines_in_each_file() {
    let constant = described(&["{id: magic, contents: ABCD}", REST]);
    // Four bytes are 32 bits in each file, and saying them is 32 bits
    // once: one file shows nothing, and each file after it 32 bits.
    for (files, evidence) in [(1, 0.0), (2, 32.0), (20, 608.0), (2000, 63968.0)] {
        let score = scored(&constant, &starting(b"ABCD", files));
        let [one] = &score.constructions[..] else {
            panic!("{:?}", score.constructions);
        };
        assert_eq!((one.path.as_str(), one.what), ("t/magic", "contents"));
        assert_eq!((one.files, one.views), (files as u64, files as u64));
        assert_eq!(one.determined_bits, 32.0 * files as f64);
        assert_eq!((one.view_bits, one.stated_bits), (32.0, 32.0));
        assert_eq!(one.evidence_bits, evidence);
        // The whole description: what it determines, less all its bits.
        assert_eq!(score.structure.determined_bits, 32.0 * files as f64);
        let whole = 32.0 * files as f64 - description_bits(&constant);
        assert_eq!(score.structure.evidence_bits, whole);
    }
    // The null says nothing and pays to say so.
    let nothing = scored(&null(), &starting(b"ABCD", 20));
    assert!(nothing.constructions.is_empty());
    assert_eq!(nothing.structure.evidence_bits, -description_bits(&null()));
}

#[test]
fn the_evidence_of_a_valid_is_what_it_determines_less_the_bits_that_say_it() {
    let number = "{id: n, type: u2le, valid: {eq: 300}}";
    let checked = described(&[number, REST]);
    let plain = described(&["{id: n, type: u2le}", REST]);
    // What the description is longer by: the value, and six bits that say
    // that the `valid` has an equality, no `min`, no `max`, no list, no
    // expression, and is not `in-enum`. 300 is 17 bits and its sign, after
    // the four bits that say it is a whole number.
    let stated = description_bits(&checked) - description_bits(&plain);
    close(stated, 4.0 + 17.0 + 1.0 + 6.0);
    for files in [1, 2, 20, 2000] {
        let score = scored(&checked, &starting(&300u16.to_le_bytes(), files));
        let one = said(&score, "t/n", "valid");
        assert_eq!((one.files, one.views), (files as u64, files as u64));
        assert_eq!(one.determined_bits, 16.0 * files as f64);
        assert_eq!(one.view_bits, 16.0);
        close(one.stated_bits, stated);
        close(one.evidence_bits, 16.0 * files as f64 - stated);
    }
    // One file is below what saying it costs, and two are above.
    let one = scored(&checked, &starting(&300u16.to_le_bytes(), 1));
    let two = scored(&checked, &starting(&300u16.to_le_bytes(), 2));
    assert!(said(&one, "t/n", "valid").evidence_bits < 0.0);
    assert!(said(&two, "t/n", "valid").evidence_bits > 0.0);
}

#[test]
fn every_view_counts_in_one_file_as_from_file_to_file() {
    // Records of a constant byte, a number below 16 and a number of which
    // nothing is said, to the end of the file.
    let source = "meta: {id: t}\nseq:\n  - {id: items, type: item, repeat: eos}\ntypes:\n  item:\n    seq:\n      - {id: mark, contents: [0x7e]}\n      - {id: low, type: u1, valid: {max: 15}}\n      - {id: v, type: u1}\n";
    let records = library(source);
    let file = |records: usize| -> Vec<u8> {
        let record = |at: usize| [0x7e, (at % 16) as u8, (at * 37) as u8];
        (0..records).flat_map(record).collect()
    };
    // One file of k records gives k times what one record gives.
    let once = scored(&records, &[file(1)]);
    for records_in in [1, 2, 20, 200] {
        let score = scored(&records, &[file(records_in)]);
        let mark = said(&score, "t::item/mark", "contents");
        let low = said(&score, "t::item/low", "valid");
        assert_eq!((mark.files, mark.views), (1, records_in as u64));
        assert_eq!((low.files, low.views), (1, records_in as u64));
        assert_eq!(mark.determined_bits, 8.0 * records_in as f64);
        assert_eq!(low.determined_bits, 4.0 * records_in as f64);
        assert_eq!((mark.view_bits, low.view_bits), (8.0, 4.0));
        // The statement is paid once.
        assert_eq!(
            mark.stated_bits,
            said(&once, "t::item/mark", "contents").stated_bits
        );
        assert_eq!(
            low.stated_bits,
            said(&once, "t::item/low", "valid").stated_bits
        );
        assert_eq!(score.structure.determined_bits, 12.0 * records_in as f64);
    }
    // Twenty records in one file, in four files of five and in twenty of
    // one are the same evidence: only the support says how they lie.
    let together = scored(&records, &[file(20)]);
    let apart = scored(&records, &vec![file(1); 20]);
    let by_five = scored(&records, &vec![file(5); 4]);
    for (path, what) in [("t::item/mark", "contents"), ("t::item/low", "valid")] {
        let evidence = said(&together, path, what).evidence_bits;
        assert_eq!(said(&apart, path, what).evidence_bits, evidence);
        assert_eq!(said(&by_five, path, what).evidence_bits, evidence);
        assert_eq!(said(&apart, path, what).files, 20);
        assert_eq!(said(&by_five, path, what).files, 4);
        assert_eq!(said(&by_five, path, what).views, 20);
    }
}

#[test]
fn a_file_that_disobeys_leaves_no_score_and_no_evidence() {
    let constant = described(&["{id: magic, contents: ABCD}", REST]);
    let mut files = starting(b"ABCD", 20);
    files.push(b"ABCE".to_vec());
    let files = Files {
        seen: &slices(&files),
        held: &[],
    };
    let Err(NoScore::Impossible(why)) = score(&constant, &files) else {
        panic!("a score");
    };
    assert_eq!(why.file, Some(20));
}

/// A constant, a number that is a constant, one in a range, one that the
/// number before it gives, one whose `valid` allows every value of its
/// type, a number of which nothing is said, and the rest.
const SEVERAL: &[&str] = &[
    "{id: magic, contents: AB}",
    "{id: kind, type: u2be, valid: {eq: 7}}",
    "{id: level, type: u1, valid: {min: 1, max: 4}}",
    "{id: again, type: u1, valid: {eq: level}}",
    "{id: any, type: u1, valid: {max: 255}}",
    "{id: free, type: u1}",
    REST,
];

/// Files that [`SEVERAL`] reads.
fn several(files: usize) -> Vec<Vec<u8>> {
    let file = |number: usize| {
        let level = 1 + (number % 4) as u8;
        let mut file = b"AB\x00\x07".to_vec();
        file.extend([level, level, (number * 7) as u8, (number * 13) as u8]);
        file.extend(vec![b'x'; number % 3]);
        file
    };
    (0..files).map(file).collect()
}

#[test]
fn the_evidence_is_against_the_description_that_does_not_say_it() {
    let library = described(SEVERAL);
    let files = several(12);
    let score = scored(&library, &files);
    let told: Vec<(&str, &str, f64)> = score
        .constructions
        .iter()
        .map(|one| (one.path.as_str(), one.what, one.view_bits))
        .collect();
    // The most evidence first.
    let expected = [
        ("t/magic", "contents", 16.0),
        ("t/kind", "valid", 16.0),
        ("t/again", "valid", 8.0),
        ("t/level", "valid", 6.0),
        ("t/any", "valid", 0.0),
    ];
    assert_eq!(told, expected);
    let ordered = score.constructions.windows(2);
    assert!(
        ordered
            .clone()
            .all(|two| two[0].evidence_bits >= two[1].evidence_bits)
    );
    for one in &score.constructions {
        // The description that says all the rest reads the same files,
        // and determines less of them by what this one determines: one
        // that allows more never determines more (the axiom A2 of Tax et
        // al. for a measure of precision).
        let weaker = without(&library, &one.path, one.what).expect("a weaker description");
        let less = scored(&weaker, &files);
        let gone = score.structure.determined_bits - less.structure.determined_bits;
        assert_eq!(gone, one.determined_bits, "{}", one.path);
        assert!(gone >= 0.0);
        assert_eq!(less.constructions.len(), score.constructions.len() - 1);
        // What a `valid` states is what the description is longer by.
        if one.what == "valid" {
            close(
                one.stated_bits,
                description_bits(&library) - description_bits(&weaker),
            );
        }
    }
    // A `valid` that allows every value of the type determines nothing:
    // its evidence is the opposite of what saying it costs.
    let any = said(&score, "t/any", "valid");
    assert_eq!(any.determined_bits, 0.0);
    assert!(any.stated_bits > 0.0);
    assert_eq!(any.evidence_bits, -any.stated_bits);
    // Nothing is said of this field, or of that one.
    assert!(without(&library, "t/free", "valid").is_none());
    assert!(without(&library, "t/kind", "contents").is_none());
    assert!(without(&library, "t/nowhere", "valid").is_none());
}

/// The same four fields, in a type of the description and in a composite,
/// which is used by the hash of what it holds, one in another: what is said
/// of a field states as much, wherever the field is.
#[test]
fn what_is_said_in_a_composite_states_what_it_does_elsewhere() {
    let row = |id: &str, fields: Vec<Attr>| Type {
        id: id.into(),
        seq: fields,
        ..Type::default()
    };
    let below = |most: i128| Attr {
        valid: Some(Valid {
            max: Some(Expr::Int(most)),
            ..Valid::default()
        }),
        ..named("level", number("u1"))
    };
    let fields = || {
        vec![
            below(7),
            named("a", number("u1")),
            named("b", number("u2le")),
        ]
    };
    let rows = |what: What| Attr {
        repeat: Some(Repeat::ToEnd),
        ..named("rows", what)
    };
    let mut nested = Library::alone(row("t", vec![rows(user("outer"))]));
    nested.roots[0].types = vec![
        row("outer", vec![named("in", user("inner"))]),
        row("inner", fields()),
    ];
    let mut apart = Library::alone(row("t", Vec::new()));
    let composite = |hash| What::Composite {
        hash,
        args: Vec::new(),
        types: Vec::new(),
    };
    let inner = apart.define(row("inner", fields()));
    let outer = apart.define(row("outer", vec![named("in", composite(inner))]));
    apart.roots[0].seq = vec![rows(composite(outer))];
    let files: Vec<Vec<u8>> = (0..5u8)
        .map(|at| [[at, 9, 8, 7], [7 - at, 1, 2, 3]].concat())
        .collect();
    let [nested, apart] =
        [(nested, "t::inner/level"), (apart, "inner/level")].map(|(library, path)| {
            let score = scored(&library, &files);
            let weaker = without(&library, path, "valid").expect("a weaker description");
            // It is a description, which reads the same files and determines
            // less.
            let less = scored(&weaker, &files);
            assert_eq!(less.structure.determined_bits, 0.0);
            let level = said(&score, path, "valid").clone();
            close(
                level.stated_bits,
                score.description_bits - less.description_bits,
            );
            level
        });
    assert_eq!((nested.views, apart.views), (10, 10));
    assert_eq!(nested.determined_bits, apart.determined_bits);
    close(nested.stated_bits, apart.stated_bits);
    close(nested.evidence_bits, apart.evidence_bits);
    assert!(apart.evidence_bits > 0.0);
}

#[test]
fn the_constructions_add_up_to_what_is_determined_and_not_to_the_description() {
    let library = described(SEVERAL);
    let score = scored(&library, &several(12));
    let all = |bits: fn(&Construction) -> f64| score.constructions.iter().map(bits).sum::<f64>();
    // What they determine is what the description determines.
    assert_eq!(
        all(|one| one.determined_bits),
        score.structure.determined_bits
    );
    // What they state is less than the description: it also pays to cut
    // the bytes into fields, which determines nothing.
    let cut = score.description_bits - all(|one| one.stated_bits);
    assert!(cut > description_bits(&null()), "{cut}");
    close(
        score.structure.evidence_bits,
        all(|one| one.evidence_bits) - cut,
    );
    // Without any `valid`, the statements of the `valid` are gone from the
    // description, and nothing else.
    let mut bare = library.clone();
    for field in &mut bare.roots[0].seq {
        field.valid = None;
    }
    let valid = score.constructions.iter().filter(|one| one.what == "valid");
    let stated: f64 = valid.map(|one| one.stated_bits).sum();
    close(description_bits(&library) - description_bits(&bare), stated);
}

#[test]
fn what_two_statements_share_is_in_each() {
    // Two numbers that have to be values of one enum: the description pays
    // the values of the enum once, as soon as one `valid` is `in-enum`.
    let source = |first: &str, second: &str| {
        format!(
            "meta: {{id: t}}\nseq:\n  - {{id: a, type: u1, enum: kind{first}}}\n  - {{id: b, type: u1, enum: kind{second}}}\nenums:\n  kind:\n    1: one\n    2: two\n    3: three\n    4: four\n"
        )
    };
    const IN: &str = ", valid: {in-enum: true}";
    let both = library(&source(IN, IN));
    let one = library(&source(IN, ""));
    let neither = library(&source("", ""));
    let files = vec![vec![1, 2], vec![3, 4], vec![2, 2]];
    let score = scored(&both, &files);
    let (a, b) = (said(&score, "t/a", "valid"), said(&score, "t/b", "valid"));
    // Each says that its number is one of four: six bits a view.
    assert_eq!((a.view_bits, b.view_bits), (6.0, 6.0));
    // The values are in the description of both, and in that of one alone.
    let values = description_bits(&one) - description_bits(&neither) - 6.0;
    assert!(values > 10.0, "{values}");
    close(
        description_bits(&both) - description_bits(&neither),
        13.0 + values,
    );
    // Each states the six things of its `valid` and the values, as it does
    // alone: neither is ahead because the other one pays.
    let alone = scored(&one, &files);
    for one in [a, b, said(&alone, "t/a", "valid")] {
        close(one.stated_bits, 6.0 + values);
    }
}

/// An enum made of the values that a field has in the files is no evidence
/// for the field, though another one names the enum too, that may never be
/// read.
#[test]
fn an_enum_made_from_the_files_is_paid_by_each_that_names_it() {
    let mut state = 7u64;
    let mut byte = || {
        state = state.wrapping_mul(0x5851_f42d_4c95_7f2d).wrapping_add(1);
        (state >> 56) as u8
    };
    let files: Vec<Vec<u8>> = (0..100).map(|_| (0..4).map(|_| byte()).collect()).collect();
    let mut values: Vec<u16> = files
        .iter()
        .map(|file| u16::from_le_bytes([file[0], file[1]]))
        .collect();
    values.sort_unstable();
    values.dedup();
    let values: Vec<String> = values
        .iter()
        .map(|value| format!("{value}: v{value}"))
        .collect();
    let values = values.join(", ");
    for other in [
        "",
        "  - {id: c, type: u2le, enum: e, valid: {in-enum: true}, if: _io.size == 0}\n",
    ] {
        let described = library(&format!(
            "meta: {{id: t}}\nseq:\n  - {{id: a, type: u2le, enum: e, valid: {{in-enum: true}}}}\n  - {{id: b, type: u2le}}\n{other}enums:\n  e: {{{values}}}\n"
        ));
        let score = scored(&described, &files);
        let a = said(&score, "t/a", "valid");
        assert!(a.determined_bits > 900.0, "{a:?}");
        assert!(a.evidence_bits < -1000.0, "{a:?}");
    }
}

#[test]
fn the_things_that_can_be_said_at_one_place_share_one() {
    // Every form of `valid` that has a rule, on a number of one byte, with
    // every value that it may have there. Six things that it may say, and
    // for each value the node of a constant, the number and its sign; how
    // many a list has takes two bits more for two than for none, and the
    // values of an enum are three bits and no node.
    let whole = |value: u8| f64::from(2 * (u32::from(value) + 1).ilog2() + 1);
    let mut shares = 0.0;
    for value in 0..=254u8 {
        let one = whole(value) + 1.0;
        let next = whole(value + 1) + 1.0;
        let above = f64::from(256 - u32::from(value));
        let forms = [
            (format!("eq: {value}"), 4.0 + one, 1.0),
            (format!("min: {value}"), 4.0 + one, above),
            (format!("max: {value}"), 4.0 + one, f64::from(value) + 1.0),
            (
                format!("min: {value}, max: {}", value + 1),
                8.0 + one + next,
                2.0,
            ),
            (
                format!("any-of: [{value}, {}]", value + 1),
                10.0 + one + next,
                2.0,
            ),
            ("in-enum: true".to_string(), 3.0 + one, 1.0),
        ];
        for (form, states, allows) in forms {
            let names = match form.starts_with("in-enum") {
                true => "enum: one, ",
                false => "",
            };
            let library = library(&format!(
                "meta: {{id: t}}\nseq:\n  - {{id: n, type: u1, {names}valid: {{{form}}}}}\nenums: {{one: {{{value}: x}}}}\n"
            ));
            let score = scored(&library, &[vec![value]]);
            let said = said(&score, "t/n", "valid");
            close(said.determined_bits, 8.0 - allows.log2());
            close(said.stated_bits, 6.0 + states);
            shares += (-said.stated_bits).exp2();
        }
    }
    assert!(shares <= 1.0, "{shares}");
    // A constant states 8 bits a byte: the constants of one length share
    // one exactly.
    for size in 1..=8usize {
        let bytes: Vec<String> = (0..size).map(|at| (at * 31 + 5).to_string()).collect();
        let field = format!("{{id: magic, contents: [{}]}}", bytes.join(", "));
        let constant = described(&[&field, REST]);
        let file: Vec<u8> = (0..size).map(|at| (at * 31 + 5) as u8).collect();
        let score = scored(&constant, &[file]);
        let one = said(&score, "t/magic", "contents");
        assert_eq!(one.stated_bits, 8.0 * size as f64);
        // One file never shows a constant.
        assert_eq!(one.evidence_bits, 0.0);
        // It is not what the description is longer by than the one that
        // reads bytes of that size: the count gives a size more bits than
        // the length of a constant, which the constant does not say.
        let weaker = without(&constant, "t/magic", "contents").expect("bytes of that size");
        let longer = description_bits(&constant) - description_bits(&weaker);
        assert!(longer < one.stated_bits, "{size}: {longer}");
    }
}

#[test]
fn one_file_shows_what_is_said_in_fewer_bits_than_it_determines() {
    // A number of four bytes that has to be the size of the file: the
    // statement names the size, and determines 32 bits in each file.
    let sized = described(&["{id: size, type: u4le, valid: {eq: _io.size}}", REST]);
    let file = |rest: usize| [&(4 + rest as u32).to_le_bytes()[..], &vec![b'x'; rest]].concat();
    let one = scored(&sized, &[file(9)]);
    let size = said(&one, "t/size", "valid");
    assert_eq!(size.determined_bits, 32.0);
    assert!(size.stated_bits < 32.0, "{}", size.stated_bits);
    assert!(size.evidence_bits > 0.0);
    // The next file that obeys adds what it determines there, and no more.
    let two = scored(&sized, &[file(9), file(200)]);
    close(
        said(&two, "t/size", "valid").evidence_bits,
        size.evidence_bits + 32.0,
    );
}

#[test]
fn the_files_kept_out_pay_which_are_read_and_no_description() {
    let constant = described(&["{id: magic, contents: ABCD}", REST]);
    let seen = starting(b"ABCD", 3);
    // Two that the description reads, and one that it does not.
    let held = [b"ABCDxy".to_vec(), b"other".to_vec(), b"ABCD".to_vec()];
    let files = Files {
        seen: &slices(&seen),
        held: &slices(&held),
    };
    let score = score(&constant, &files).unwrap();
    assert_eq!((score.held.files, score.held.possible), (3, 2));
    assert_eq!(score.held.structure.determined_bits, 64.0);
    // Two of three: how many of four numbers, and which of three sets.
    close(score.held.structure.which_bits, 12f64.log2());
    close(score.held.structure.evidence_bits, 64.0 - 12f64.log2());
    // The constructions are those of the files seen.
    assert_eq!(said(&score, "t/magic", "contents").views, 3);
}

#[test]
fn every_engine_gives_the_same_evidence() {
    let library = described(SEVERAL);
    let files = several(9);
    let held = several(4);
    let files = Files {
        seen: &slices(&files),
        held: &slices(&held),
    };
    let expected = score(&library, &files).unwrap();
    assert_eq!(expected.constructions.len(), 5);
    for engine in Engine::ALL {
        let parser = Parser::new(&library, engine).expect("a parser");
        let partial = score_parser(&parser, &files).expect("a rule for everything");
        // Every file is read, which is said where one may be left out.
        let which = f64::from(files.seen.len() as u32 + 1).log2();
        let mut found = partial.score.structure;
        close(found.which_bits, which);
        close(
            found.evidence_bits,
            expected.structure.evidence_bits - which,
        );
        close(
            found.background.evidence_bits,
            expected.structure.background.evidence_bits - which,
        );
        (found.which_bits, found.evidence_bits) = (0.0, expected.structure.evidence_bits);
        found.background.evidence_bits = expected.structure.background.evidence_bits;
        assert_eq!(found, expected.structure, "{engine:?}");
        let mut found = partial.score.constructions;
        assert_eq!(found.len(), expected.constructions.len());
        for (one, expected) in found.iter_mut().zip(&expected.constructions) {
            close(one.evidence_bits, expected.evidence_bits - which);
            one.evidence_bits = expected.evidence_bits;
        }
        assert_eq!(found, expected.constructions, "{engine:?}");
        assert_eq!(
            partial.score.held.structure, expected.held.structure,
            "{engine:?}"
        );
    }
}

/// Files of so many bytes, all as likely.
fn random(files: usize, bytes: usize) -> Vec<Vec<u8>> {
    let mut state = 1u64;
    let mut byte = || {
        state = state.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut word = state;
        word = (word ^ (word >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        word = (word ^ (word >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        (word ^ (word >> 31)) as u8
    };
    let mut file = |_| (0..bytes).map(|_| byte()).collect();
    (0..files).map(&mut file).collect()
}

/// What the bound does not say, by the figures that the documentation
/// gives: files that are copies, and bytes that are not all as likely, have
/// a large evidence and no field.
#[test]
fn copies_and_letters_have_evidence_that_shows_no_field() {
    let evidence = |field: &str, files: &[Vec<u8>]| {
        let score = scored(&described(&[field]), files);
        score.structure.evidence_bits
    };
    let file = random(1, 100).remove(0);
    let bytes: Vec<String> = file.iter().map(u8::to_string).collect();
    let copied = format!("{{id: all, contents: [{}]}}", bytes.join(", "));
    let copies = |count: usize| evidence(&copied, &vec![file.clone(); count]).round();
    assert_eq!([copies(1), copies(2), copies(10)], [-33.0, 767.0, 7167.0]);
    let letters = random(1, 1000).remove(0);
    let letters = letters.iter().map(|byte| b'a' + byte % 26).collect();
    let said = "{id: all, type: u1, repeat: eos, valid: {min: 97, max: 122}}";
    assert_eq!(evidence(said, &[letters]).round(), 3230.0);
}

/// A description of a few files among many: it reads those that begin with
/// what it says, which is no evidence when any of them may.
#[test]
fn files_that_are_left_out_are_paid_for() {
    let library = described(&["{id: magic, contents: [0]}", REST]);
    let drawn = random(5000, 64);
    let of = |files: &[Vec<u8>]| {
        let files = Files {
            seen: &slices(files),
            held: &slices(files),
        };
        score_where_read(&library, &files)
            .expect("a rule for everything")
            .score
    };
    let score = of(&drawn);
    let read = drawn.iter().filter(|file| file[0] == 0).count();
    assert_eq!((score.files, score.held.possible), (read, read));
    let structure = score.structure;
    assert_eq!(structure.determined_bits, 8.0 * read as f64);
    // Without what says which files they are, there would be some.
    assert!(
        structure.determined_bits > score.description_bits,
        "{structure:?}"
    );
    assert!(structure.evidence_bits < 0.0, "{structure:?}");
    assert!(score.held.structure.evidence_bits < 0.0);
    let magic = said(&score, "t/magic", "contents");
    assert!(magic.determined_bits > magic.stated_bits);
    assert!(magic.evidence_bits < 0.0, "{magic:?}");
    // Where one file in three does begin so, there is evidence still.
    let mut some = drawn;
    some.iter_mut().step_by(3).for_each(|file| file[0] = 0);
    assert!(of(&some).structure.evidence_bits > 5000.0);
    // No file read: the bits of the description, and of none in 5000.
    let none = random(5000, 0);
    let score = of(&none);
    let evidence = score.structure.evidence_bits;
    close(evidence, -score.description_bits - 5001f64.log2());
}

/// A field that is drawn, with the bytes of a value that it allows.
fn field(choices: &mut Choices, at: usize) -> (String, Vec<u8>) {
    let value = choices.byte();
    match choices.below(7) {
        0 => (format!("{{id: f{at}, type: u1}}"), vec![value]),
        1 => {
            let bytes = [value, choices.byte()];
            let said = format!("{{id: f{at}, contents: [{}, {}]}}", bytes[0], bytes[1]);
            (said, bytes.to_vec())
        }
        2 => (
            format!("{{id: f{at}, type: u1, valid: {{eq: {value}}}}}"),
            vec![value],
        ),
        3 => (
            format!("{{id: f{at}, type: u1, valid: {{min: {value}}}}}"),
            vec![value.saturating_add(choices.below(3) as u8)],
        ),
        4 => (
            format!("{{id: f{at}, type: u1, valid: {{max: {value}}}}}"),
            vec![value / (1 + choices.below(3) as u8)],
        ),
        5 => {
            let other = choices.byte();
            let said = format!("{{id: f{at}, type: u1, valid: {{any-of: [{value}, {other}]}}}}");
            (said, vec![choices.pick(&[value, other])])
        }
        _ => {
            let wide = u16::from_be_bytes([value, choices.byte()]);
            let said = format!("{{id: f{at}, type: u2be, valid: {{eq: {wide}}}}}");
            (said, wide.to_be_bytes().to_vec())
        }
    }
}

#[test]
fn drawn_descriptions_determine_more_with_each_file_and_less_when_they_say_less() {
    drawn(40, 60, |choices| {
        let fields: Vec<(String, Vec<u8>)> = (0..1 + choices.below(5))
            .map(|at| field(choices, at))
            .collect();
        let mut lines: Vec<&str> = fields.iter().map(|(said, _)| &said[..]).collect();
        lines.push(REST);
        let library = described(&lines);
        // Files that obey: the bytes of each field, then a few more. What
        // a field allows beside the value drawn is not tried here.
        let start: Vec<u8> = fields.iter().flat_map(|(_, bytes)| bytes.clone()).collect();
        let files = starting(&start, 2 + choices.below(4));
        let score = scored(&library, &files);
        let all = &score.constructions;
        // What the constructions determine is what the description does.
        let determined: f64 = all.iter().map(|one| one.determined_bits).sum();
        close(determined, score.structure.determined_bits);
        // One more file that the description reads never lowers what is
        // determined (the axiom A5 of Tax et al.), and each adds what
        // every view adds.
        for count in 1..files.len() {
            let fewer = scored(&library, &files[..count]);
            let ratio = count as f64 / files.len() as f64;
            assert!(
                fewer.structure.determined_bits <= score.structure.determined_bits,
                "{lines:?}"
            );
            for one in all {
                let less = said(&fewer, &one.path, one.what);
                assert_eq!(less.stated_bits, one.stated_bits, "{lines:?}");
                assert_eq!(less.views, count as u64, "{lines:?}");
                close(less.determined_bits, one.determined_bits * ratio);
            }
        }
        // A description that says less never determines more (A2), and
        // determines less by what was said.
        for one in all {
            let weaker = without(&library, &one.path, one.what).expect("a weaker description");
            let less = scored(&weaker, &files);
            let gone = score.structure.determined_bits - less.structure.determined_bits;
            assert!(gone >= -1e-9, "{lines:?}");
            close(gone, one.determined_bits);
        }
    });
}

#[test]
fn what_is_said_twice_has_no_evidence_of_its_own() {
    use trame_core::model::{Attr, Extent, Size, Valid, What};
    use trame_testing::model::{expr, literal, named, ty};
    // A constant, and a `valid` that gives the same bytes again: a
    // description is not written so, and the model can hold it.
    let again = Valid {
        eq: Some(expr("[0x41, 0x42]")),
        ..Valid::default()
    };
    let magic = Attr {
        valid: Some(again),
        ..named("magic", literal("AB"))
    };
    let rest = Attr {
        extent: Some(Extent::Sized {
            size: Size::ToEnd,
            terminator: None,
            pad_right: None,
        }),
        ..named("rest", What::Bytes)
    };
    let twice = Library::alone(ty("t", vec![magic, rest]));
    let files = starting(b"AB", 20);
    let score = scored(&twice, &files);
    // The description determines the two bytes of each file.
    assert_eq!(score.structure.determined_bits, 320.0);
    // Without either, the other still says it: neither determines
    // anything of its own, and each has cost its statement.
    for what in ["contents", "valid"] {
        let one = said(&score, "t/magic", what);
        assert_eq!((one.files, one.views), (20, 20));
        assert_eq!(one.determined_bits, 0.0, "{what}");
        assert!(one.stated_bits > 0.0, "{what}");
        assert_eq!(one.evidence_bits, -one.stated_bits, "{what}");
        let weaker = without(&twice, "t/magic", what).expect("a weaker description");
        let less = scored(&weaker, &files);
        assert_eq!(less.structure.determined_bits, 320.0, "{what}");
    }
    // Said once, it has all of it.
    let once = described(&["{id: magic, contents: AB}", REST]);
    let score = scored(&once, &files);
    assert_eq!(said(&score, "t/magic", "contents").determined_bits, 320.0);
}
