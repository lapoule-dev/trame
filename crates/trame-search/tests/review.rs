//! What a review of the moves found, each held here: a constant at the
//! last byte of every file is a signature whichever move finds it; what a
//! search has no rule for is an error, in the views and in the moves.

mod common;

use common::{ONE, Random, holds, proposed, record, slices};
use trame_core::expr::Expr;
use trame_core::model::{
    Attr, Extent, Instance, InstanceBody, Library, Number, Size, Switch, Type, What,
};
use trame_core::prim::Prim;
use trame_search::moves::{Kind, Proposal, proposals};
use trame_search::views::{Sums, fields, leaves};
use trame_search::{Limits, NoLeaves, NoRule, Proposed, Signed, outline_with, search, start};

/// The move of these words on a description, when it is proposed.
fn the_move_on(library: &Library, files: &[Vec<u8>], words: &str) -> Option<Proposal> {
    let moves = proposed(library, files).moves.into_iter();
    moves.into_iter().find(|one| one.words == words)
}

/// Files of records, the last of the tag `0xee`, then four bytes that are
/// the same in every file.
fn trailed(seed: u64, files: usize) -> Vec<Vec<u8>> {
    let mut random = Random::new(seed);
    let file = |random: &mut Random| {
        let mut file = Vec::new();
        for _ in 0..2 + random.below(3) {
            let tag = [0xa0, 0xa1][random.below(2)];
            let len = 4 + random.below(30);
            file.extend(record(tag, &random.bytes(len)));
        }
        file.extend(record(0xee, &random.bytes(6)));
        file.extend(b"END.");
        file
    };
    (0..files).map(|_| file(&mut random)).collect()
}

const UNTIL: &str = "null/f0: records of a tag of one byte, a length u2be and length - 2 bytes, \
                     until the tag 0xee";
const TRAILER: &str = "null/f1: starts with the 4 bytes 45 4e 44 2e";

#[test]
fn a_constant_that_is_the_whole_of_the_last_leaf_is_a_signature() {
    let seen = trailed(1, 48);
    // The records first: what follows them is a leaf to the end, whose
    // views are all the same four bytes.
    let chain = the_move_on(&start(), &seen, UNTIL).expect("the records");
    holds(&start(), &chain, &seen);
    let trailer = the_move_on(&chain.library, &seen, TRAILER).expect("a prefix");
    holds(&chain.library, &trailer, &seen);
    // It is found as what the leaf starts with, and it ends at the last
    // byte of every file: a signature, at the end.
    assert_eq!(
        (
            trailer.kind,
            trailer.claims(),
            trailer.claim.as_ref().unwrap().files
        ),
        (Kind::Prefix, Some(Kind::Signature), 48)
    );
    let end = Signed {
        start: false,
        end: true,
    };
    assert_eq!(trailer.signed, end);
    let said = outline_with(&trailer.library, &[], &[], trailer.signed);
    assert!(said.ends_with("\nf1: signature 45 4e 44 2e\n"), "{said}");
    // The same bytes found from the end of the first leaf are one too.
    let suffix = "null/f0: ends with the 4 bytes 45 4e 44 2e";
    let suffix = the_move_on(&start(), &seen, suffix).expect("a suffix");
    assert_eq!((suffix.claims(), suffix.signed), (trailer.claims(), end));
    // Files that are four bytes and no more, the same in each: what they
    // start with is at both ends.
    let same = vec![b"END.".to_vec(); 3];
    let whole = "null/f0: starts with the 4 bytes 45 4e 44 2e";
    let whole = the_move_on(&start(), &same, whole).expect("a prefix");
    let both = Signed {
        start: true,
        end: true,
    };
    assert_eq!(
        (whole.claims(), whole.signed),
        (Some(Kind::Signature), both)
    );
    // A constant that the leaf starts with, and does not end with, is at
    // no end of the file: a plain claim.
    let longer: Vec<Vec<u8>> = seen
        .iter()
        .enumerate()
        .map(|(at, file)| [&file[..], &vec![7; at % 3]].concat())
        .collect();
    let chain = the_move_on(&start(), &longer, UNTIL).expect("the records");
    let inside = the_move_on(&chain.library, &longer, TRAILER).expect("a prefix");
    assert_eq!(
        (inside.claims(), inside.signed),
        (Some(Kind::Prefix), Signed::default())
    );
    // A move that claims no constant is at no end.
    assert_eq!(chain.signed, Signed::default());
}

#[test]
fn a_search_does_not_count_the_risk_of_a_signature_found_after_the_records() {
    let seen = trailed(2, 48);
    let limits = Limits {
        budget: 40,
        threads: ONE,
        ..Limits::default()
    };
    let found = search(&slices(&seen), &[], &limits).unwrap();
    // The candidate that says the records, then the four bytes after them.
    let after_records = |node: &&trame_search::Node| {
        let parent = node.parent.map(|parent| found.nodes[parent].words.as_str());
        node.words == TRAILER && parent == Some(UNTIL)
    };
    let trailer = found.nodes.iter().find(after_records).expect("the trailer");
    let records = &found.nodes[trailer.parent.unwrap()];
    let kinds: Vec<Kind> = trailer.claims.iter().map(|claim| claim.kind).collect();
    assert_eq!(kinds, [Kind::Chain, Kind::Signature]);
    // It is expected to read the new files that the records read.
    assert_eq!(trailer.predicted_read, records.predicted_read);
    assert!(trailer.signed.end && !trailer.signed.start);
    let said = outline_with(&trailer.library, &[], &[], trailer.signed);
    assert!(said.ends_with("\nf1: signature 45 4e 44 2e\n"), "{said}");
}

#[test]
fn a_description_that_says_what_a_search_has_no_rule_for_has_no_views_and_no_moves() {
    let seen = trailed(1, 48);
    let files = slices(&seen);
    let chain = the_move_on(&start(), &seen, UNTIL).expect("the records");
    let found = fields(&chain.library, &files, ONE).unwrap();
    let sums = Sums::of(&files);
    let moves = proposals(&chain.library, &found, &sums, ONE).unwrap();
    assert!(!moves.moves.is_empty());
    // The same description, with a value that is worked out in the type
    // of the records: an expression that no rule follows the names in.
    let instance = Instance {
        id: "twice".into(),
        body: InstanceBody::Value {
            value: Expr::Name("length".into()),
            enum_name: None,
            cond: None,
            evidence: None,
        },
    };
    let mut odd = chain.library.clone();
    odd.roots[0].types[0].instances.push(instance);
    let no_rule = NoRule {
        what: "an instance",
        at: "null::t0".into(),
    };
    // No view of it: a field that the value names could be taken for one
    // that nothing names.
    let no_leaves = Err(NoLeaves::NoRule(no_rule.clone()));
    assert_eq!(fields(&odd, &files, ONE), no_leaves);
    assert_eq!(leaves(&odd, &files, ONE), no_leaves);
    // And no move, even with the views of the description without it:
    // each change names the fields again, and would leave the value.
    assert_eq!(proposals(&odd, &found, &sums, ONE).err(), Some(no_rule));
}

/// A description of fields of bits of these widths, one byte, fields of
/// bits of these other widths, then bytes to the end. The widths on each
/// side make whole bytes.
fn a_byte_among_bits(before: &[u8], after: &[u8]) -> Library {
    let sized = |size: Size| Attr {
        extent: Some(Extent::Sized {
            size,
            terminator: None,
            pad_right: None,
        }),
        ..Attr::new(What::Bytes)
    };
    let bits = |width: &u8| {
        Attr::new(What::Bits {
            width: *width,
            order: None,
        })
    };
    let mut seq: Vec<Attr> = before.iter().map(bits).collect();
    seq.push(sized(Size::Bytes(Expr::Int(1))));
    seq.extend(after.iter().map(bits));
    seq.push(sized(Size::ToEnd));
    for (place, attr) in seq.iter_mut().enumerate() {
        attr.id = Some(format!("f{place}"));
    }
    let first = Type {
        id: "null".into(),
        seq,
        ..Type::default()
    };
    Library::alone(first)
}

#[test]
fn a_byte_next_to_a_row_of_bits_is_cut_while_the_row_is_within_its_bound() {
    // Bytes of any value, and between them one byte of two fields of four
    // bits, each of four values: it costs less cut where they meet.
    let mut random = Random::new(71);
    let highs = [1u8, 2, 6, 9];
    let lows = [3u8, 5, 10, 12];
    let file = |random: &mut Random| {
        let byte = highs[random.below(4)] << 4 | lows[random.below(4)];
        [random.bytes(1), vec![byte], random.bytes(13)].concat()
    };
    let seen: Vec<Vec<u8>> = (0..300).map(|_| file(&mut random)).collect();
    let cut = |before: &[u8], after: &[u8]| {
        let library = a_byte_among_bits(before, after);
        let proposed = proposed(&library, &seen);
        let byte = format!("null/f{}: 4 bits and 4 bits", before.len());
        let cuts = proposed.moves.iter().filter(|one| one.words == byte);
        (cuts.count(), proposed.reached.of("bits"))
    };
    // Six fields of bits before it: with its two, a row of eight.
    assert_eq!(cut(&[2, 2, 1, 1, 1, 1], &[]), (1, 0));
    // Seven: a row of nine. It is not cut, and that is told.
    assert_eq!(cut(&[2, 1, 1, 1, 1, 1, 1], &[]), (0, 1));
    assert_eq!(cut(&[1; 8], &[]), (0, 1));
    // The fields of bits after it are of the row as well.
    assert_eq!(cut(&[4, 2, 2], &[4, 2, 2]), (1, 0));
    assert_eq!(cut(&[4, 2, 2], &[2, 2, 2, 2]), (0, 1));
}

const TO_END: &str =
    "null/f0: records of a tag of one byte, a length u2be and length - 2 bytes, to the end";

#[test]
fn the_body_of_a_record_is_read_by_its_tag_as_a_case_and_not_as_a_switch() {
    // Records of three tags: the bodies of one are bytes of two values,
    // those of the others bytes of any value.
    let mut random = Random::new(83);
    let file = |random: &mut Random| {
        let one = |random: &mut Random| {
            let tag = [0xa0u8, 0xa1, 0xa2][random.below(3)];
            let len = 6 + random.below(20);
            let body = match tag {
                0xa0 => random.among(&[0, 1], len),
                _ => random.bytes(len),
            };
            record(tag, &body)
        };
        (0..5).map(|_| one(random)).collect::<Vec<_>>().concat()
    };
    let seen: Vec<Vec<u8>> = (0..40).map(|_| file(&mut random)).collect();
    let chain = the_move_on(&start(), &seen, TO_END).expect("the records");
    holds(&start(), &chain, &seen);
    let on_body = proposed(&chain.library, &seen);
    let of_body = |kind: Kind| {
        let moves = on_body.moves.iter();
        let of_kind =
            moves.filter(|one| one.kind == kind && one.words.starts_with("null::t0/f2: "));
        of_kind.map(|one| one.words.as_str()).collect::<Vec<&str>>()
    };
    // The bodies of each tag apart: `case` says it.
    let cases = [
        "null::t0/f2: the bodies of the tag 0xa0 apart",
        "null::t0/f2: the bodies of the tag 0xa1 apart",
        "null::t0/f2: the bodies of the tag 0xa2 apart",
    ];
    let mut found = of_body(Kind::Case);
    found.sort_unstable();
    assert_eq!(found, cases);
    // `switch` does not say it again by the tag: the description would be
    // the same. The length is the only other field before the body.
    let switches = of_body(Kind::Switch);
    assert_eq!(
        switches,
        ["null::t0/f2: read by length, the bytes of 0xc apart"]
    );
    // It is not counted as proposed either, and takes the place of no
    // other field.
    assert_eq!(on_body.drafted.get(&Kind::Switch), Some(&1));
    assert_eq!(on_body.reached.of("switched"), 0);
    // Bytes of a fixed size after a tag are the body of no record: no
    // case reads them by the tag, and `switch` does.
    let number = Attr::new(What::Number(Number::Exact(Prim::from_name("u1").unwrap())));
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
            named("tag", number),
            named("f1", sized(Size::Bytes(Expr::Int(6)))),
            named("f2", sized(Size::ToEnd)),
        ],
        ..Type::default()
    };
    let fixed = Library::alone(first);
    let file = |random: &mut Random| {
        let tag = [0xa0u8, 0xa1, 0xa2][random.below(3)];
        let part = match tag {
            0xa0 => random.among(&[0, 1], 6),
            _ => random.bytes(6),
        };
        [vec![tag], part, random.bytes(9)].concat()
    };
    let seen: Vec<Vec<u8>> = (0..40).map(|_| file(&mut random)).collect();
    let by_tag = "null/f1: read by tag, the bytes of 0xa0 apart";
    let switch = the_move_on(&fixed, &seen, by_tag).expect("a switch");
    holds(&fixed, &switch, &seen);
    let moves = proposed(&fixed, &seen).moves;
    assert!(moves.iter().all(|one| one.kind != Kind::Case));
}

#[test]
fn it_is_told_when_more_values_hold_bytes_than_are_tried() {
    // Records of so many tags, whose bodies have one of three sizes.
    let records = |tags: u8| {
        let mut random = Random::new(89);
        let file = |random: &mut Random| {
            let one = |random: &mut Random| {
                let tag = 0x40 + random.below(usize::from(tags)) as u8;
                let len = [8, 12, 20][random.below(3)];
                record(tag, &random.bytes(len))
            };
            (0..6).map(|_| one(random)).collect::<Vec<_>>().concat()
        };
        (0..60).map(|_| file(&mut random)).collect::<Vec<Vec<u8>>>()
    };
    let cases = |tags: u8| {
        let seen = records(tags);
        let chain = the_move_on(&start(), &seen, TO_END).expect("the records");
        let proposed = proposed(&chain.library, &seen);
        let cases = proposed.moves.iter().filter(|one| one.kind == Kind::Case);
        (cases.count(), proposed.reached.of("values"))
    };
    // Sixteen tags: a case for each. Twenty: sixteen cases, those that
    // hold the most bytes, and it is told once, for the body.
    assert_eq!(cases(16), (16, 0));
    assert_eq!(cases(20), (16, 1));
    // A leaf after one byte of so many values: the byte is tried with
    // sixteen of them.
    let by_first = |values: u8| {
        let mut random = Random::new(97);
        let file = |random: &mut Random| {
            let first = 0x40 + random.below(usize::from(values)) as u8;
            [vec![first], random.bytes(10)].concat()
        };
        let seen: Vec<Vec<u8>> = (0..200).map(|_| file(&mut random)).collect();
        let library = a_byte_among_bits(&[], &[]);
        let proposed = proposed(&library, &seen);
        let switches = proposed.moves.iter().filter(|one| one.kind == Kind::Switch);
        (switches.count(), proposed.reached.of("values"))
    };
    assert_eq!(by_first(16), (1, 0));
    assert_eq!(by_first(20), (1, 1));
    // The bound is told with the others.
    let seen = records(20);
    let limits = Limits {
        budget: 14,
        threads: ONE,
        ..Limits::default()
    };
    let found = search(&slices(&seen), &[], &limits).unwrap();
    let bounds = serde_json::json!(found.bounds);
    assert_eq!(bounds["cases_at_once"].as_u64(), Some(16));
    assert!(bounds["reached"]["values"].as_u64() >= Some(1), "{bounds}");
}

#[test]
fn a_chain_that_is_not_worth_saying_is_counted_as_withheld() {
    // Two files show too little for the records up to a last tag to be
    // worth saying: the shape is withheld, and that is counted.
    let few = trailed(2, 2);
    let on_few = proposed(&start(), &few);
    assert!(on_few.moves.iter().all(|one| one.words != UNTIL));
    let withheld = on_few.withheld.get(&Kind::Chain).copied().unwrap_or(0);
    assert!(withheld >= 1, "{:?}", on_few.withheld);
    // It is not counted as proposed: what is proposed is a move.
    let chains = on_few.moves.iter().filter(|one| one.kind == Kind::Chain);
    let drafted = on_few.drafted.get(&Kind::Chain).copied().unwrap_or(0);
    assert_eq!(chains.count() as u64, drafted);
    // Forty-eight files show enough: the same shape is proposed, and the
    // other moves that claim something.
    let many = trailed(1, 48);
    let on_many = proposed(&start(), &many);
    assert!(on_many.moves.iter().any(|one| one.words == UNTIL));
    // The gate is the same for every move: the four bytes that two files
    // end with are not worth saying either.
    let kinds = |of: &Proposed| of.withheld.keys().copied().collect::<Vec<Kind>>();
    assert_eq!(kinds(&on_few), [Kind::Suffix, Kind::Chain]);
    assert_eq!(kinds(&on_many), [Kind::Chain]);
    // A search tells it in its ledger, by move and in all.
    let limits = Limits {
        budget: 8,
        threads: ONE,
        ..Limits::default()
    };
    let found = search(&slices(&few), &[], &limits).unwrap();
    let of_chain = found.ledger.by_move["chain"].withheld;
    assert!(of_chain >= withheld, "{:?}", found.ledger);
    let by_move: u64 = found.ledger.by_move.values().map(|one| one.withheld).sum();
    let of_suffix = found.ledger.by_move["suffix"].withheld;
    assert!(of_suffix >= 1);
    assert_eq!(found.ledger.withheld, by_move);
    assert_eq!(by_move, of_chain + of_suffix);
    let ledger = serde_json::json!(found.ledger);
    assert_eq!(ledger["withheld"].as_u64(), Some(by_move));
    assert_eq!(
        ledger["by_move"]["chain"]["withheld"].as_u64(),
        Some(of_chain)
    );
}

#[test]
fn a_change_that_the_shapes_refuse_is_counted_apart_and_is_no_move() {
    let seen = trailed(2, 12);
    let files = slices(&seen);
    let found = fields(&start(), &files, ONE).unwrap();
    let sums = Sums::of(&files);
    // The moves of the start: the shapes take every change.
    let moves = proposals(&start(), &found, &sums, ONE).unwrap();
    assert!(moves.refused.is_empty());
    assert!(!moves.drafted.is_empty() && !moves.withheld.is_empty());
    for (kind, count) in &moves.drafted {
        let of_kind = moves.moves.iter().filter(|one| one.kind == *kind);
        assert_eq!(of_kind.count() as u64, *count, "{kind:?}");
    }
    // The same views, on a description whose first field is a constant:
    // the place is that of no leaf, and the shapes refuse every change.
    // Each is counted apart, by its move, and none is proposed.
    let mut other = start();
    other.roots[0].seq[0] = Attr {
        id: Some("f0".into()),
        ..Attr::new(What::Magic(b"none".to_vec()))
    };
    let refused = proposals(&other, &found, &sums, ONE).unwrap();
    assert!(refused.moves.is_empty() && refused.drafted.is_empty());
    assert!(refused.withheld.is_empty());
    let mut drafts = moves.drafted.clone();
    for (kind, count) in &moves.withheld {
        *drafts.entry(*kind).or_default() += count;
    }
    assert_eq!(refused.refused, drafts);
}

/// A description of a number of one byte, one byte, then bytes to the end.
/// The byte is read by the number when `read_by` says so: a structure of
/// its own when the number is 7, plain bytes otherwise.
fn a_byte_after_a_number(read_by: bool) -> Library {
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
    let number = Attr::new(What::Number(Number::Exact(Prim::from_name("u1").unwrap())));
    let mut byte = sized(Size::Bytes(Expr::Int(1)));
    let mut types = Vec::new();
    if read_by {
        let of_seven = What::User {
            path: vec!["t1_7".into()],
            args: Vec::new(),
        };
        byte.what = What::Switch(Switch {
            on: Expr::Name("f0".into()),
            cases: vec![(Some(Expr::Int(7)), of_seven), (None, What::Bytes)],
        });
        types.push(Type {
            id: "t1_7".into(),
            seq: vec![named("f0", sized(Size::ToEnd))],
            ..Type::default()
        });
    }
    let first = Type {
        id: "null".into(),
        seq: vec![
            named("f0", number),
            named("f1", byte),
            named("f2", sized(Size::ToEnd)),
        ],
        types,
        ..Type::default()
    };
    Library::alone(first)
}

#[test]
fn a_leaf_that_a_field_reads_is_not_made_a_number_or_bits() {
    let mut random = Random::new(103);
    // A number of three values, a byte of two fields of four bits, each
    // of four values, then bytes of any value.
    let highs = [1u8, 2, 6, 9];
    let lows = [3u8, 5, 10, 12];
    let two_fields = |random: &mut Random| {
        let byte = highs[random.below(4)] << 4 | lows[random.below(4)];
        [vec![[7u8, 3, 5][random.below(3)], byte], random.bytes(12)].concat()
    };
    let of_bits: Vec<Vec<u8>> = (0..300).map(|_| two_fields(&mut random)).collect();
    // The same number, a byte that says how many bytes the file has, then
    // bytes of any value.
    let sized = |random: &mut Random| {
        let more = 4 + random.below(40);
        let first = [7u8, 3, 5][random.below(3)];
        [vec![first, more as u8 + 2], random.bytes(more)].concat()
    };
    let of_size: Vec<Vec<u8>> = (0..60).map(|_| sized(&mut random)).collect();
    let on_byte = |library: &Library, seen: &[Vec<u8>], kind: Kind| {
        let proposed = proposed(library, seen);
        let of_byte = |one: &&Proposal| one.kind == kind && one.words.starts_with("null/f1: ");
        let moves = proposed.moves.iter().filter(of_byte);
        let words: Vec<String> = moves.map(|one| one.words.clone()).collect();
        (words, proposed.refused)
    };
    // A plain byte: two fields of bits, and the size of its stream.
    let plain = a_byte_after_a_number(false);
    let (bits, refused) = on_byte(&plain, &of_bits, Kind::Bits);
    assert_eq!(bits, ["null/f1: 4 bits and 4 bits"]);
    assert!(refused.is_empty());
    let (whole, refused) = on_byte(&plain, &of_size, Kind::Whole);
    assert_eq!(whole, ["null/f1: the size of its stream, u1"]);
    assert!(refused.is_empty());
    // The same byte, read by the number before it: what no case takes is
    // not one field that a number or bits can take the place of. Nothing
    // is drafted there, so that the shapes refuse nothing but to cut the
    // number, which the byte is read by.
    let read_by = a_byte_after_a_number(true);
    let (bits, refused) = on_byte(&read_by, &of_bits, Kind::Bits);
    assert_eq!((bits.len(), refused), (0, [(Kind::Bits, 1)].into()));
    let (whole, refused) = on_byte(&read_by, &of_size, Kind::Whole);
    assert!(whole.is_empty() && !refused.contains_key(&Kind::Whole));
    // It has its leaf all the same, which a case more may be put on.
    let cases = proposed(&read_by, &of_bits).moves;
    assert!(cases.iter().any(|one| one.kind == Kind::Case));
}

#[test]
fn one_record_in_every_file_is_no_repetition() {
    // Files of a byte and as many bytes as it says: a record, and no
    // second one in any of them.
    let mut random = Random::new(71);
    let mut one = || {
        let len = 10 + random.below(200);
        [&[len as u8][..], &random.bytes(len)].concat()
    };
    let mut seen: Vec<Vec<u8>> = (0..48).map(|_| one()).collect();
    let chains = |seen: &[Vec<u8>]| -> (Vec<String>, u64) {
        let all = proposed(&start(), seen);
        let chains = all.moves.iter().filter(|one| one.kind == Kind::Chain);
        let withheld = all.withheld.get(&Kind::Chain).copied().unwrap_or(0);
        (chains.map(|one| one.words.clone()).collect(), withheld)
    };
    // The shape of the record and the same with a length that counts
    // itself are not read by the files: one shape walks, and is withheld.
    assert_eq!(chains(&seen), (Vec::new(), 1));
    let limits = Limits {
        budget: 40,
        threads: ONE,
        ..Limits::default()
    };
    let found = search(&slices(&seen), &[], &limits).unwrap();
    let best = &found.kept[0].outline;
    assert!(best.contains("the size of its stream less 1"), "{best}");
    assert!(
        found
            .kept
            .iter()
            .all(|one| !one.outline.contains("repeated"))
    );
    // A file of two records: they come again, and the chain says so.
    let two = [one(), one()].concat();
    seen.push(two);
    let words = "null/f0: records of a length u1 and length bytes, to the end";
    assert_eq!(chains(&seen).0, [words]);
}

#[test]
fn a_candidate_tells_what_its_numbers_are_always_worth() {
    // Fourteen bits that are always the same, two of any value, then any
    // bytes.
    let mut random = Random::new(72);
    let file = |random: &mut Random| [&[7, random.below(4) as u8][..], &random.bytes(30)].concat();
    let seen: Vec<Vec<u8>> = (0..40).map(|_| file(&mut random)).collect();
    let limits = Limits {
        budget: 40,
        threads: ONE,
        ..Limits::default()
    };
    let found = search(&slices(&seen), &[], &limits).unwrap();
    let told = found.kept.iter().flat_map(|one| &one.always);
    assert!(told.filter(|one| one.worth.is_some()).count() > 0);
}
