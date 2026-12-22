//! What the model says that Kaitai's grammar cannot: stored, hashed, and
//! refused by name by the lowering, which does not read it yet.

use trame_core::expr::{Expr, parse as e};
use trame_core::hash::Hash;
use trame_core::lower::lower;
use trame_core::model::enrich::{align, measured};
use trame_core::model::store::{Error, ErrorKind, parse, to_bytes};
use trame_core::model::{
    Algorithm, Attr, Extent, Instance, InstanceBody, Library, Number, Quantity, Region, Relation,
    Size, Type, What,
};
use trame_core::prim::Prim;

fn expr(text: &str) -> Expr {
    e(text).unwrap_or_else(|error| panic!("{text}: {error}"))
}

fn holding(seq: Vec<Attr>) -> Library {
    Library::alone(Type {
        id: "t".into(),
        seq,
        ..Type::default()
    })
}

fn number() -> Attr {
    let prim = Prim::from_name("u4le").unwrap();
    Attr {
        id: Some("n".into()),
        ..Attr::new(What::Number(Number::Exact(prim)))
    }
}

fn sized(what: What) -> Attr {
    let size = Size::Bytes(expr("4"));
    Attr {
        extent: Some(Extent::Sized {
            size,
            terminator: None,
            pad_right: None,
        }),
        ..Attr::new(what)
    }
}

fn with_relation(relation: Relation) -> Library {
    holding(vec![Attr {
        relation: Some(relation),
        ..number()
    }])
}

/// The stored form, which is read back as it was, with the same hash.
#[track_caller]
fn kept(library: &Library) -> Vec<u8> {
    let bytes = to_bytes(library);
    let back = parse(&bytes).unwrap_or_else(|error| panic!("{error}"));
    assert_eq!(&back, library);
    assert_eq!(back.hash(), library.hash());
    assert_eq!(to_bytes(&back), bytes);
    bytes
}

/// Libraries that differ by one thing each: all are kept, and no two have
/// one hash or one writing.
#[track_caller]
fn told_apart(libraries: &[Library]) {
    let all: Vec<(Hash, Vec<u8>)> = libraries
        .iter()
        .map(|one| (one.hash(), kept(one)))
        .collect();
    for (i, (hash, bytes)) in all.iter().enumerate() {
        for (j, (other_hash, other_bytes)) in all.iter().enumerate().skip(i + 1) {
            assert_ne!(hash, other_hash, "hashes of {i} and {j}");
            assert_ne!(bytes, other_bytes, "writings of {i} and {j}");
        }
    }
}

/// Two libraries written alike up to a tag: another tag there is refused.
#[track_caller]
fn unknown_tag(what: &'static str, one: &Library, other: &Library) {
    let (mut bytes, others) = (kept(one), kept(other));
    let at = bytes.iter().zip(&others).position(|(a, b)| a != b);
    let at = at.expect("two writings");
    bytes[at] = 99;
    let kind = ErrorKind::Tag { what, tag: 99 };
    assert_eq!(parse(&bytes), Err(Error { at, kind }));
}

/// What the lowering refuses, `type/field: construct`.
fn refused(library: &Library) -> Vec<String> {
    let all = lower(library).expect_err("refused");
    all.iter().map(|one| one.to_string()).collect()
}

/// The checks that hold of every library, on these.
fn cut_and_changed(library: &Library) {
    let bytes = kept(library);
    assert!(bytes.len() < 10_000, "the loops are bounded by the input");
    for length in 0..bytes.len() {
        assert!(parse(&bytes[..length]).is_err(), "cut at {length}");
    }
    for at in 0..bytes.len() {
        for bit in 0..8 {
            let mut changed = bytes.clone();
            changed[at] ^= 1 << bit;
            if let Ok(read) = parse(&changed) {
                assert_eq!(to_bytes(&read), changed, "byte {at}, bit {bit}");
                read.hash();
            }
        }
    }
}

fn checksum(algorithm: Algorithm, region: Region) -> Relation {
    Relation::is(Quantity::Checksum { algorithm, region })
}

#[test]
fn a_relation_is_kept_and_counts_in_the_hash() {
    let is = |quantity| with_relation(Relation::is(quantity));
    let (a, b) = (Expr::Name("a".into()), Expr::Name("b".into()));
    let of = |of: Vec<Quantity>, value| with_relation(Relation { of, value });
    let len = Quantity::Len(Region::field("a"));
    told_apart(&[
        holding(vec![number()]),
        is(len.clone()),
        is(Quantity::Len(Region::span("a", "b"))),
        is(Quantity::Len(Region::span("b", "a"))),
        is(Quantity::Count(a.clone())),
        is(Quantity::Count(b.clone())),
        is(Quantity::Offset(a.clone())),
        is(Quantity::Offset(b)),
        with_relation(checksum(Algorithm::Crc32, Region::field("a"))),
        with_relation(checksum(Algorithm::Adler32, Region::field("a"))),
        with_relation(checksum(Algorithm::Sum, Region::field("a"))),
        with_relation(checksum(Algorithm::Crc32, Region::span("a", "b"))),
        // Arithmetic, with nothing measured, one quantity or two.
        of(vec![], expr("a + 1")),
        of(vec![len.clone()], expr("_[0] + 1")),
        of(vec![len.clone()], align(measured(0), 4)),
        of(vec![len, Quantity::Offset(a)], expr("_[1] - _[0]")),
    ]);
}

#[test]
fn an_unknown_quantity_or_checksum_is_refused() {
    let is = |quantity| with_relation(Relation::is(quantity));
    let a = || expr("a");
    unknown_tag(
        "a quantity",
        &is(Quantity::Count(a())),
        &is(Quantity::Offset(a())),
    );
    let sum = |algorithm| with_relation(checksum(algorithm, Region::field("a")));
    unknown_tag("a checksum", &sum(Algorithm::Crc32), &sum(Algorithm::Sum));
}

#[test]
fn the_lowering_refuses_a_relation_by_name() {
    let relation = with_relation(Relation::is(Quantity::Len(Region::field("n"))));
    assert_eq!(refused(&relation), ["t/n: enrich/relation"]);
}

#[test]
fn the_lowering_refuses_a_checksum_by_name() {
    let of = vec![
        Quantity::Len(Region::field("n")),
        Quantity::Checksum {
            algorithm: Algorithm::Sum,
            region: Region::field("n"),
        },
    ];
    let value = expr("_[1] - _[0]");
    let checksum = with_relation(Relation { of, value });
    assert_eq!(refused(&checksum), ["t/n: enrich/checksum"]);
}

/// The writing of what is hashed: it changes only on purpose.
#[test]
fn a_field_with_a_relation_is_hashed_under_a_tag_of_its_own() {
    let word = |n: u64| n.to_le_bytes().to_vec();
    let text = |s: &str| [word(s.len() as u64), s.as_bytes().to_vec()].concat();
    let name = |s: &str| [vec![4], text(s)].concat();
    let writing = [
        b"trame node 1\n".to_vec(),
        // No choice of order, no parameters, one field.
        vec![0],
        word(0),
        word(1),
        // What Kaitai cannot say: a relation.
        vec![2, 1],
        // One quantity: a length, from `a` to `b`. The value: `_[0]`.
        word(1),
        vec![0],
        name("a"),
        name("b"),
        vec![12],
        name("_"),
        vec![0],
        vec![0; 16],
        // The field: its id, a number, and nothing else said.
        vec![1],
        text("n"),
        vec![3, 0],
        text("u4le"),
        vec![0; 7],
        // No instances.
        word(0),
    ]
    .concat();
    let relation = Relation::is(Quantity::Len(Region::span("a", "b")));
    assert_eq!(with_relation(relation).hash(), Hash::of(&writing));
}

#[test]
fn a_field_read_elsewhere_keeps_its_enrichments() {
    let relation = Relation::is(Quantity::Offset(expr("_root.x")));
    let instance = |relation| {
        let attr = Box::new(Attr {
            relation,
            ..number()
        });
        Library::alone(Type {
            instances: vec![Instance {
                id: "i".into(),
                body: InstanceBody::Read {
                    pos: None,
                    io: None,
                    attr,
                },
            }],
            ..Type::default()
        })
    };
    told_apart(&[instance(None), instance(Some(relation))]);
}

#[test]
fn what_is_cut_or_changed_is_refused_or_read_as_what_it_is() {
    let sum = checksum(Algorithm::Adler32, Region::span("a", "b"));
    let fields = vec![Attr {
        relation: Some(sum),
        ..number()
    }];
    cut_and_changed(&holding(fields));
}

#[test]
fn an_opaque_region_is_not_bytes() {
    told_apart(&[
        holding(vec![sized(What::Bytes)]),
        holding(vec![sized(What::Opaque)]),
        holding(vec![Attr::new(What::Opaque)]),
    ]);
}

#[test]
fn the_lowering_refuses_an_opaque_region_by_name() {
    let opaque = holding(vec![number(), sized(What::Opaque)]);
    assert_eq!(refused(&opaque), ["t/_unnamed1: enrich/opaque"]);
}
