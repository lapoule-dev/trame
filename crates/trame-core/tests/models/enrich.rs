//! What the model says that Kaitai's grammar cannot: stored, hashed, and
//! read, or refused by name by the lowering.

use trame_core::expr::Expr;
use trame_core::hash::Hash;
use trame_core::lower::lower;
use trame_core::model::enrich::{align, measured};
use trame_core::model::hash::Hashes;
use trame_core::model::store::{ErrorKind, parse, to_bytes};
use trame_core::model::tree::Tree;
use trame_core::model::{
    Algorithm, Alphabet, Attr, Codec, Evidence, Extent, Instance, InstanceBody, Joined, Knob,
    Layer, Level, Library, Number, Own, Process, Quantity, Region, Relation, Repeat, Setting, Size,
    Switch, Text, Type, What,
};
use trame_core::plan::ByteSet;
use trame_core::prim::Prim;
use trame_testing::model::{expr, lowered, refused};

use crate::written::{holding, many};
use crate::{kept, told_apart, unknown_tag};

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

fn checksum(algorithm: Algorithm, region: Region) -> Relation {
    Relation::is(Quantity::checksum(algorithm, region))
}

/// The checksum of `a`, where the bytes of the field count for this.
fn own(own: Own) -> Library {
    with_relation(Relation::is(Quantity::Checksum {
        algorithm: Algorithm::Crc32,
        region: Region::field("a"),
        own: Some(own),
    }))
}

fn decoded(codec: Codec) -> Region {
    Region {
        decoded: Some(codec),
        ..Region::field("a")
    }
}

#[test]
fn a_relation_is_kept_and_counts_in_the_hash() {
    let is = |quantity| with_relation(Relation::is(quantity));
    let (a, b) = (Expr::Name("a".into()), Expr::Name("b".into()));
    let of = |of: Vec<Quantity>, value| with_relation(Relation::worth(of, value));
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
        with_relation(checksum(Algorithm::Crc32, decoded(Codec::Deflate))),
        with_relation(checksum(Algorithm::Crc32, decoded(Codec::Zstd))),
        own(Own::LeftOut),
        own(Own::Byte(0)),
        own(Own::Byte(1)),
        // Where it holds, and how it is written.
        with_relation(Relation {
            cond: Some(a.clone()),
            ..Relation::is(len.clone())
        }),
        with_relation(Relation {
            cond: Some(expr("b")),
            ..Relation::is(len.clone())
        }),
        with_relation(Relation {
            base: Some(8),
            ..Relation::is(len.clone())
        }),
        with_relation(Relation {
            base: Some(10),
            ..Relation::is(len.clone())
        }),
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
    let (last, _) = Algorithm::ALL[Algorithm::ALL.len() - 1];
    unknown_tag("a checksum", &sum(Algorithm::Crc32), &sum(last));
    let what = "what a checksum takes for its field";
    unknown_tag(what, &own(Own::Byte(0)), &own(Own::LeftOut));
}

/// What a relation says is looked at once a file is read.
#[test]
fn a_relation_changes_nothing_of_the_plan() {
    let plain = lower(&holding(vec![number()])).unwrap();
    let len = Quantity::Len(Region::field("n"));
    let sum = Quantity::checksum(Algorithm::Sum, Region::field("n"));
    for relation in [
        Relation::is(len.clone()),
        Relation::is(sum.clone()),
        Relation::worth(vec![len, sum], expr("_[1] - _[0]")),
    ] {
        assert_eq!(lower(&with_relation(relation)).unwrap(), plain);
    }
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
        // One quantity: a length, from `a` to `b`, not decoded. The value:
        // `_[0]`. No condition, no base.
        word(1),
        vec![0],
        name("a"),
        name("b"),
        vec![0],
        vec![12],
        name("_"),
        vec![0],
        vec![0; 16],
        vec![0; 2],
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

/// One layer, of the codec that a value chooses.
fn chosen(on: &str, cases: &[(Option<&str>, Option<Codec>)]) -> Library {
    let cases = cases.iter().map(|(key, codec)| (key.map(expr), *codec));
    let choice = Switch {
        on: expr(on),
        cases: cases.collect(),
    };
    under(vec![Layer::new(choice, Level::Frozen)])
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
        Codec::Lz4Block,
        Codec::Zstd,
        Codec::Snappy,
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
    // One that a value chooses, of which each part counts.
    all.extend([
        chosen("n", &[]),
        chosen("m", &[]),
        chosen("n", &[(None, None)]),
        chosen("n", &[(None, Some(Codec::Hex))]),
        chosen("n", &[(Some("1"), None)]),
        chosen("n", &[(Some("2"), None)]),
        chosen("n", &[(Some("1"), Some(Codec::Hex))]),
        chosen("n", &[(Some("1"), Some(Codec::Base64(Alphabet::Url)))]),
        chosen("n", &[(Some("1"), Some(Codec::Hex)), (None, None)]),
    ]);
    // The `process` of a description is another way to say zlib.
    let mut process = under(vec![]);
    process.roots[0].seq[0].process = Some(Process::Zlib);
    all.push(process);
    told_apart(&all);
}

/// An instance that reads four of the bytes that these elements hold.
fn joining(of: &str, each: &str, cond: Option<&str>) -> Library {
    let attr = Attr {
        joined: Some(Joined {
            of: expr(of),
            each: expr(each),
            cond: cond.map(expr),
        }),
        ..sized(What::Bytes)
    };
    let list = Attr {
        id: Some("list".into()),
        repeat: Some(Repeat::Times(expr("2"))),
        ..sized(What::Bytes)
    };
    let mut library = holding(vec![list]);
    library.roots[0].instances = vec![Instance {
        id: "all".into(),
        body: InstanceBody::Read {
            pos: Some(expr("0")),
            io: None,
            attr: Box::new(attr),
        },
    }];
    library
}

#[test]
fn what_is_joined_is_kept_and_counts_in_the_hash() {
    let mut none = joining("list", "_", None);
    let InstanceBody::Read { attr, .. } = &mut none.roots[0].instances[0].body else {
        unreachable!("it is read");
    };
    attr.joined = None;
    told_apart(&[
        none,
        joining("list", "_", None),
        joining("other", "_", None),
        joining("list", "_.data", None),
        joining("list", "_", Some("true")),
        joining("list", "_", Some("false")),
        joining("list", "_.data", Some("true")),
    ]);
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
    let case = |codec| chosen("n", &[(None, Some(codec))]);
    unknown_tag("a codec", &case(Codec::Hex), &case(Codec::Zlib));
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
fn the_lowering_refuses_by_name_the_layers_that_a_plan_cannot_say() {
    let says = |library: Library, said: &str| {
        assert_eq!(refused(&library), [format!("t/_unnamed0: {said}")]);
    };
    let is = |library: Library, said: &str| says(library, &format!("enrich/{said}"));
    // A syntax gives a tree, wherever it is among the layers: bytes are not
    // read there, and no value chooses it.
    let bytes = "tree/bytes read where a syntax gives a tree";
    says(under(vec![frozen(Codec::Json)]), bytes);
    says(under(vec![frozen(Codec::Yaml)]), bytes);
    let both = vec![frozen(Codec::Gzip), frozen(Codec::Json)];
    says(under(both), bytes);
    let cases = [(Some("1"), Some(Codec::Hex)), (None, Some(Codec::Json))];
    says(chosen("1", &cases), "tree/syntax that a value chooses");
    // Nothing says where its bytes end, and bits are no bytes.
    let over = |attr| {
        holding(vec![Attr {
            layers: vec![frozen(Codec::Hex)],
            ..attr
        }])
    };
    is(over(Attr::new(What::Bytes)), "layer with no size");
    let bits = What::Bits {
        width: 3,
        order: None,
    };
    let library = over(sized(bits));
    let said = ["bits/with a size", "enrich/layer over bits"];
    assert_eq!(
        refused(&library),
        said.map(|said| format!("t/_unnamed0: {said}"))
    );
}

/// What a plan joins is what an instance reads, and it reads the bytes of an
/// array of the same structure.
#[test]
fn the_lowering_refuses_by_name_what_a_plan_cannot_join() {
    assert_eq!(lowered(&joining("list", "_", None)).unread, [""; 0]);
    let why = |library: Library| {
        let why = lowered(&library).why_unread.concat();
        why.iter().map(ToString::to_string).collect::<Vec<_>>()
    };
    let is = |library: Library, said: &str| {
        assert_eq!(why(library), [format!("t/all: enrich/join {said}")]);
    };
    is(
        joining("_io", "_", None),
        "of what is no array of the same type",
    );
    is(joining("list", "_.size", None), "of what is not bytes");
    is(joining("list", "list[0]", None), "by more than the element");
    let by_the_first = joining("list", "_", Some("list[0].size == 1"));
    is(by_the_first, "by more than the element");
    let mut as_many = joining("list", "_", None);
    as_many.roots[0].seq[0].repeat = Some(Repeat::Many { min: 0 });
    is(as_many, "of as many as there are");
    // Nothing in a sequence has a place among them.
    let mut library = joining("list", "_", None);
    let InstanceBody::Read { attr, .. } = library.roots[0].instances.remove(0).body else {
        unreachable!("it is read");
    };
    library.roots[0].seq.push(*attr);
    assert_eq!(
        refused(&library),
        ["t/_unnamed1: enrich/join in what is no instance"]
    );
    // Nor has an instance with no position, or one that names a stream:
    // the bytes that are joined are its stream.
    let mut nowhere = joining("list", "_", None);
    let InstanceBody::Read { pos, .. } = &mut nowhere.roots[0].instances[0].body else {
        unreachable!("it is read");
    };
    *pos = None;
    is(nowhere, "by what has no position");
    let mut elsewhere = joining("list", "_", None);
    let InstanceBody::Read { io, .. } = &mut elsewhere.roots[0].instances[0].body else {
        unreachable!("it is read");
    };
    *io = Some(expr("_root._io"));
    is(elsewhere, "by what names a stream");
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
fn an_opaque_region_is_not_bytes() {
    told_apart(&[
        holding(vec![sized(What::Bytes)]),
        holding(vec![sized(What::Opaque)]),
        holding(vec![Attr::new(What::Opaque)]),
    ]);
}

/// An opaque region is a field of bytes that says so, and nothing else does:
/// not its array, nor bytes that another case of a choice reads.
#[test]
fn the_lowering_says_which_fields_nothing_explains() {
    let choice = What::Switch(Switch {
        on: expr("n"),
        cases: vec![(Some(expr("1")), What::Opaque), (None, What::Bytes)],
    });
    let many = Attr {
        repeat: Some(Repeat::ToEnd),
        ..sized(What::Opaque)
    };
    for (attr, expected) in [
        (sized(What::Opaque), &[false, true][..]),
        (sized(What::Bytes), &[false, false]),
        (sized(choice), &[false, true, false]),
        (many, &[false, false, true]),
    ] {
        let lowered = lowered(&holding(vec![number(), attr]));
        let unexplained = lowered.fields.iter().map(|field| field.unexplained);
        let unexplained: Vec<bool> = unexplained.collect();
        assert_eq!(unexplained, expected, "{:?}", lowered.fields);
        assert_eq!(lowered.leaves_unexplained(), expected.contains(&true));
    }
    let endless = holding(vec![number(), Attr::new(What::Opaque)]);
    assert_eq!(refused(&endless), ["t/_unnamed1: attr/bytes with no size"]);
}
