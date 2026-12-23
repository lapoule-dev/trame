//! What the model says that Kaitai's grammar cannot: stored, hashed, and,
//! but for text, refused by name by the lowering, which does not read it
//! yet.

use trame_core::expr::{Expr, parse as e};
use trame_core::hash::Hash;
use trame_core::lower::lower;
use trame_core::model::enrich::{align, measured};
use trame_core::model::hash::Hashes;
use trame_core::model::store::{Error, ErrorKind, MAX_TEXT_DEPTH, Nesting, parse, to_bytes};
use trame_core::model::tree::Tree;
use trame_core::model::{
    Algorithm, Alphabet, Attr, Codec, Evidence, Extent, Instance, InstanceBody, Knob, Layer, Level,
    Library, Number, Process, Quantity, Region, Relation, Repeat, Setting, Size, Switch, Text,
    Type, What,
};
use trame_core::plan::ByteSet;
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

fn following(of: Vec<Quantity>, value: Expr) -> Relation {
    Relation {
        of,
        value,
        evidence: None,
    }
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
    let of = |of: Vec<Quantity>, value| with_relation(following(of, value));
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
    let checksum = with_relation(following(of, value));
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
        // No layers.
        word(0),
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

fn text(text: Text) -> Attr {
    Attr::new(What::Text(text))
}

fn run(set: ByteSet, min: u64, max: Option<u64>) -> Text {
    Text::Run { set, min, max }
}

fn many(min: u64, attr: Attr) -> Attr {
    Attr {
        repeat: Some(Repeat::Many { min }),
        ..attr
    }
}

#[test]
fn text_is_kept_and_counts_in_the_hash() {
    let one = |of| holding(vec![text(of)]);
    let a = ByteSet::of(b"a");
    let (x, y) = (
        || Attr::new(What::Magic(b"x".to_vec())),
        || Attr::new(What::Magic(b"y".to_vec())),
    );
    let named = Attr {
        id: Some("x".into()),
        ..x()
    };
    let ahead = |what| one(Text::Ahead(Box::new(what)));
    let not = |what| one(Text::Not(Box::new(what)));
    let class = |set, min, max| one(run(set, min, max));
    told_apart(&[
        class(a, 0, None),
        class(ByteSet::of(b"b"), 0, None),
        class(a, 1, None),
        class(a, 0, Some(0)),
        class(a, 0, Some(1)),
        one(Text::Choice(vec![])),
        one(Text::Choice(vec![x(), y()])),
        one(Text::Choice(vec![y(), x()])),
        one(Text::Choice(vec![named, y()])),
        ahead(x().what),
        ahead(y().what),
        not(x().what),
        not(y().what),
        ahead(What::Text(Text::Not(Box::new(x().what)))),
        holding(vec![x()]),
        holding(vec![many(0, x())]),
        holding(vec![many(1, x())]),
        holding(vec![many(u64::MAX, x())]),
    ]);
}

#[test]
fn an_unknown_text_or_repetition_is_refused() {
    let one = |of| holding(vec![text(of)]);
    let bytes = || Box::new(What::Bytes);
    unknown_tag(
        "a text",
        &one(Text::Ahead(bytes())),
        &one(Text::Not(bytes())),
    );
    let repeat = |repeat| {
        holding(vec![Attr {
            repeat: Some(repeat),
            ..number()
        }])
    };
    let many = repeat(Repeat::Many { min: 0 });
    unknown_tag("a repetition", &many, &repeat(Repeat::ToEnd));
}

/// `depth` texts inside one another, in every way they can be, around this.
fn deep(depth: usize, last: &[u8]) -> Library {
    let mut what = What::Magic(last.to_vec());
    for level in 0..depth {
        what = What::Text(match level % 4 {
            0 => Text::Ahead(Box::new(what)),
            1 => Text::Not(Box::new(what)),
            2 => Text::Choice(vec![number(), Attr::new(what), number()]),
            _ => Text::Choice(vec![Attr::new(What::Switch(Switch {
                on: expr("n"),
                cases: vec![(None, what)],
            }))]),
        });
    }
    holding(vec![Attr::new(what)])
}

#[test]
fn text_is_nested_no_deeper_than_its_bound() {
    let deepest = deep(MAX_TEXT_DEPTH, b"x");
    kept(&deepest);
    // The bound is on one field: the next one starts again.
    let mut twice = deepest;
    twice.roots[0]
        .seq
        .extend(deep(MAX_TEXT_DEPTH, b"y").roots[0].seq.clone());
    kept(&twice);
    for depth in [MAX_TEXT_DEPTH + 1, 2_000] {
        let error = parse(&to_bytes(&deep(depth, b"x"))).unwrap_err();
        assert_eq!(error.kind, ErrorKind::Nesting(Nesting::Texts), "{depth}");
    }
    // What is beyond the bound is not written: these two are alike above it.
    assert_eq!(to_bytes(&deep(100, b"x")), to_bytes(&deep(2_000, b"y")));
    let said = parse(&to_bytes(&deep(100, b"x"))).unwrap_err().to_string();
    let expected = "text nested more than 32 deep in one field, at byte ";
    assert!(said.starts_with(expected), "{said}");
}

/// Text too deep to be stored still has a hash that covers all of it.
#[test]
fn text_beyond_the_bound_is_hashed_whole_without_recursion() {
    for depth in [MAX_TEXT_DEPTH + 1, 100, 2_000] {
        assert_eq!(deep(depth, b"x").hash(), deep(depth, b"x").hash());
        assert_ne!(
            deep(depth, b"x").hash(),
            deep(depth, b"y").hash(),
            "{depth}"
        );
        assert_ne!(deep(depth, b"x").hash(), deep(depth + 1, b"x").hash());
    }
}

#[test]
fn the_lowering_reads_text_and_refuses_it_too_deep_by_name() {
    let run = run(ByteSet::of(b"a"), 0, None);
    assert!(lower(&holding(vec![text(run)])).is_ok());
    assert!(lower(&holding(vec![many(0, number())])).is_ok());
    let deep = refused(&deep(2_000, b"x"));
    let bound = "t/_unnamed0: text/nested more than 32 deep".to_string();
    assert!(deep.contains(&bound), "{deep:?}");
}

fn under(layers: Vec<Layer>) -> Library {
    holding(vec![Attr {
        layers,
        ..sized(What::Bytes)
    }])
}

fn frozen(codec: Codec) -> Layer {
    let level = Level::Frozen;
    Layer::new(codec, level)
}

fn exact(knob: Knob, value: Option<&str>) -> Library {
    let value = value.map(expr);
    under(vec![Layer::new(
        Codec::Zlib,
        Level::Exact(vec![Setting { knob, value }]),
    )])
}

#[test]
fn layers_are_kept_and_count_in_the_hash() {
    let codecs = [
        Codec::Base64(Alphabet::Standard),
        Codec::Base64(Alphabet::Url),
        Codec::Hex,
        Codec::Zlib,
        Codec::Gzip,
        Codec::Deflate,
        Codec::Lz4,
        Codec::Zstd,
        Codec::Json,
        Codec::Yaml,
    ];
    let knobs = [
        Knob::Padding,
        Knob::LineWidth,
        Knob::LineEnd,
        Knob::Upper,
        Knob::Effort,
        Knob::Window,
        Knob::Memory,
        Knob::Strategy,
    ];
    let mut all = vec![under(vec![])];
    all.extend(codecs.map(|codec| under(vec![frozen(codec)])));
    all.extend(knobs.map(|knob| exact(knob, None)));
    all.push(exact(Knob::Effort, Some("6")));
    all.push(exact(Knob::Effort, Some("n")));
    for level in [Level::Tree, Level::Exact(vec![])] {
        let codec = Codec::Json;
        all.push(under(vec![Layer::new(codec, level)]));
    }
    // Which one is outside counts, and so does how many there are.
    let (hex, zlib) = (|| frozen(Codec::Hex), || frozen(Codec::Zlib));
    all.push(under(vec![hex(), zlib()]));
    all.push(under(vec![zlib(), hex()]));
    all.push(under(vec![hex(), hex()]));
    // The `process` of a description is another way to say zlib.
    let mut process = under(vec![]);
    process.roots[0].seq[0].process = Some(Process::Zlib);
    all.push(process);
    told_apart(&all);
}

#[test]
fn an_unknown_codec_level_or_setting_is_refused() {
    let one = |codec| under(vec![frozen(codec)]);
    let of = |level| {
        let codec = Codec::Json;
        under(vec![Layer::new(codec, level)])
    };
    let base64 = |alphabet| one(Codec::Base64(alphabet));
    unknown_tag("a codec", &one(Codec::Hex), &one(Codec::Zlib));
    unknown_tag(
        "an alphabet",
        &base64(Alphabet::Standard),
        &base64(Alphabet::Url),
    );
    unknown_tag(
        "a level of round trip",
        &of(Level::Tree),
        &of(Level::Frozen),
    );
    let knob = |knob| exact(knob, None);
    unknown_tag("a setting", &knob(Knob::Upper), &knob(Knob::Effort));
}

#[test]
fn the_lowering_refuses_a_layer_by_name() {
    let json = under(vec![frozen(Codec::Json)]);
    assert_eq!(refused(&json), ["t/_unnamed0: enrich/layer"]);
}

fn composite(hash: Hash, args: &[&str]) -> Attr {
    let args = args.iter().map(|arg| expr(arg)).collect();
    let types = Vec::new();
    Attr::new(What::Composite { hash, args, types })
}

/// A structure of one field, `width` bytes wide.
fn piece(id: &str, width: &str) -> Type {
    let prim = Prim::from_name(width).unwrap();
    let number = What::Number(Number::Exact(prim));
    Type {
        id: id.into(),
        seq: vec![Attr::new(number)],
        ..Type::default()
    }
}

#[test]
fn a_composite_is_kept_once_and_found_by_its_hash() {
    let mut library = holding(vec![]);
    let one = library.define(piece("one", "u1"));
    let two = library.define(piece("two", "u2le"));
    assert_ne!(one, two);
    // The name is no part of what it is.
    assert_eq!(library.define(piece("again", "u1")), one);
    assert_eq!(library.roots.len(), 3);
    assert_eq!(library.imports, [vec![], vec![], Vec::<usize>::new()]);
    library.roots[0].seq = vec![composite(two, &[]), composite(one, &[])];
    kept(&library);
    let tree = Tree::new(&library);
    let hashes = Hashes::of(&tree);
    let name = |hash| Some(tree.path(hashes.root(&tree, hash)?));
    assert_eq!(name(one).as_deref(), Some("one"));
    assert_eq!(name(two).as_deref(), Some("two"));
    assert_eq!(name(Hash::of(b"nothing")), None);
}

/// Only a description stands alone: a type inside another does not.
#[test]
fn a_type_inside_another_is_no_composite() {
    let mut library = holding(vec![]);
    library.roots[0].types = vec![piece("one", "u1")];
    let hash = library.define(piece("one", "u1"));
    assert_eq!(library.roots.len(), 2);
    let tree = Tree::new(&library);
    let root = Hashes::of(&tree).root(&tree, hash);
    assert_eq!(root, Some(2));
}

/// A use is written as what it refers to: where a piece is declared changes
/// nothing.
#[test]
fn a_composite_hashes_as_the_same_type_written_inside() {
    let path = vec!["piece".to_string()];
    let args = vec![expr("1")];
    let mut inside = holding(vec![Attr::new(What::User { path, args })]);
    inside.roots[0].types = vec![piece("piece", "u1")];
    let mut library = Library::default();
    let hash = library.define(piece("other", "u1"));
    let used = holding(vec![composite(hash, &["1"])]);
    assert_eq!(used.hash(), inside.hash());
}

#[test]
fn composites_and_their_arguments_count_in_the_hash() {
    let (a, b) = (Hash::of(b"a"), Hash::of(b"b"));
    told_apart(&[
        holding(vec![composite(a, &[])]),
        holding(vec![composite(b, &[])]),
        holding(vec![composite(a, &["1"])]),
        holding(vec![composite(a, &["1", "2"])]),
    ]);
}

#[test]
fn the_lowering_refuses_a_composite_that_is_not_there_by_name() {
    let one = holding(vec![composite(Hash::of(b"a"), &[])]);
    assert_eq!(refused(&one), ["t/_unnamed0: composite/not found"]);
}

/// Every node that may have evidence, each with it or not.
fn supported(on: [bool; 5], evidence: Evidence) -> Library {
    let on = on.map(|on| on.then_some(evidence));
    let relation = Relation {
        evidence: on[0],
        ..Relation::is(Quantity::Len(Region::field("n")))
    };
    let layer = Layer {
        evidence: on[1],
        ..frozen(Codec::Hex)
    };
    Library::alone(Type {
        id: "t".into(),
        seq: vec![Attr {
            relation: Some(relation),
            layers: vec![layer],
            evidence: on[2],
            ..number()
        }],
        instances: vec![Instance {
            id: "i".into(),
            body: InstanceBody::Value {
                value: expr("n + 1"),
                enum_name: None,
                cond: None,
                evidence: on[3],
            },
        }],
        evidence: on[4],
        ..Type::default()
    })
}

const EVIDENCE: Evidence = Evidence {
    support: 1,
    cost: 2 * Evidence::BIT,
    trials: 3,
    confidence: Some(Evidence::CERTAIN),
};

#[test]
fn evidence_is_kept_and_counts_in_no_hash() {
    let bare = supported([false; 5], EVIDENCE);
    let mut writings = vec![kept(&bare)];
    let mut differs = |library: Library| {
        assert_eq!(library.hash(), bare.hash());
        let bytes = kept(&library);
        assert!(!writings.contains(&bytes));
        writings.push(bytes);
    };
    for node in 0..5 {
        let mut on = [false; 5];
        on[node] = true;
        differs(supported(on, EVIDENCE));
    }
    let change = |change: fn(&mut Evidence)| {
        let mut evidence = EVIDENCE;
        change(&mut evidence);
        supported([true; 5], evidence)
    };
    differs(change(|_| {}));
    differs(change(|of| of.support = u64::MAX));
    differs(change(|of| of.cost = 0));
    differs(change(|of| of.trials = 0));
    differs(change(|of| of.confidence = None));
    differs(change(|of| of.confidence = Some(0)));
}

#[test]
fn a_confidence_above_certainty_is_refused() {
    let above = Evidence {
        confidence: Some(Evidence::CERTAIN + 1),
        ..EVIDENCE
    };
    let library = supported([false, false, true, false, false], above);
    let error = parse(&to_bytes(&library)).unwrap_err();
    assert_eq!(error.kind, ErrorKind::Confidence(10_001));
    let said = error.to_string();
    assert!(said.starts_with("a confidence of 10001, above 10000, at byte "));
}

/// Evidence is about a structure and changes nothing of what it reads.
#[test]
fn the_lowering_leaves_evidence_aside() {
    let mut library = holding(vec![number()]);
    let bare = lower(&library).unwrap();
    library.roots[0].evidence = Some(EVIDENCE);
    library.roots[0].seq[0].evidence = Some(EVIDENCE);
    assert_eq!(lower(&library).unwrap(), bare);
}

#[test]
fn what_is_cut_or_changed_is_refused_or_read_as_what_it_is() {
    let sum = checksum(Algorithm::Adler32, Region::span("a", "b"));
    let fields = vec![Attr {
        relation: Some(sum),
        ..number()
    }];
    cut_and_changed(&holding(fields));
    let choice = Text::Choice(vec![
        text(run(ByteSet::of(b"ab"), 1, Some(2))),
        many(3, number()),
        text(Text::Not(Box::new(What::Opaque))),
    ]);
    cut_and_changed(&holding(vec![text(choice)]));
    cut_and_changed(&exact(Knob::Window, Some("15")));
    cut_and_changed(&holding(vec![composite(Hash::of(b"a"), &["1"])]));
    cut_and_changed(&supported([true; 5], EVIDENCE));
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
