//! What a review of the moves found, each held here: a constant at the
//! last byte of every file is a signature whichever move finds it; what a
//! search has no rule for is an error, in the views and in the moves.

mod common;

use common::{ONE, Random, holds, proposed, record, slices};
use trame_core::expr::Expr;
use trame_core::model::{Attr, Extent, Instance, InstanceBody, Library, Size, Type, What};
use trame_search::moves::{Kind, Proposal, proposals};
use trame_search::views::{Sums, fields, leaves};
use trame_search::{Limits, NoLeaves, NoRule, Signed, outline_with, search, start};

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
        (trailer.kind, trailer.claims, trailer.files),
        (Kind::Prefix, Some(Kind::Signature), 48)
    );
    let end = Signed {
        start: false,
        end: true,
    };
    assert_eq!(trailer.signed, end);
    let said = outline_with(&trailer.library, &[], trailer.signed);
    assert!(said.ends_with("\nf1: signature 45 4e 44 2e\n"), "{said}");
    // The same bytes found from the end of the first leaf are one too.
    let suffix = "null/f0: ends with the 4 bytes 45 4e 44 2e";
    let suffix = the_move_on(&start(), &seen, suffix).expect("a suffix");
    assert_eq!((suffix.claims, suffix.signed), (trailer.claims, end));
    // Files that are four bytes and no more, the same in each: what they
    // start with is at both ends.
    let same = vec![b"END.".to_vec(); 3];
    let whole = "null/f0: starts with the 4 bytes 45 4e 44 2e";
    let whole = the_move_on(&start(), &same, whole).expect("a prefix");
    let both = Signed {
        start: true,
        end: true,
    };
    assert_eq!((whole.claims, whole.signed), (Some(Kind::Signature), both));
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
        (inside.claims, inside.signed),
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
    let said = outline_with(&trailer.library, &[], trailer.signed);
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
        (cuts.count(), proposed.reached.bits)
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
