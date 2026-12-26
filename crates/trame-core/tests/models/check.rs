//! What cannot mean anything in the enrichments of a library: for each kind
//! of fault the smallest structure that has it, and the nearest that is
//! right.

use trame_core::expr::{BinOp, Expr, MAX_DEPTH, UnOp};
use trame_core::hash::Hash;
use trame_core::model::check::{Fault, Step, Taken, Wrong, faults};
use trame_core::model::deps::Place;
use trame_core::model::store::MAX_TEXT_DEPTH;
use trame_core::model::tree::Tree;
use trame_core::model::{
    Algorithm, Alphabet, Attr, Codec, Endian, Evidence, Extent, Instance, InstanceBody, Joined,
    Knob, Layer, Level, Library, Number, Own, Param, Process, Quantity, Region, Relation, Repeat,
    Setting, Size, Switch, Terminator, Text, Type, Valid, What, known,
};
use trame_core::plan::ByteSet;
use trame_core::prim::{Kind, Order};
use trame_testing::model::{expr, literal, named, number, ty, user};
use trame_testing::threads::{in_time, on_a_stack_of};

use crate::written::{attr, many, value, when, with};

// Structures.

fn u4() -> Attr {
    attr(number("u4le"))
}

fn extent(size: Size) -> Option<Extent> {
    Some(Extent::Sized {
        size,
        terminator: None,
        pad_right: None,
    })
}

fn sized(size: &str, what: What) -> Attr {
    Attr {
        extent: extent(Size::Bytes(expr(size))),
        ..attr(what)
    }
}

fn to_end(what: What) -> Attr {
    Attr {
        extent: extent(Size::ToEnd),
        ..attr(what)
    }
}

fn bytes(id: &str) -> Attr {
    named(id, sized("4", What::Bytes))
}

fn repeated(repeat: Repeat, attr: Attr) -> Attr {
    Attr {
        repeat: Some(repeat),
        ..attr
    }
}

fn twice(attr: Attr) -> Attr {
    repeated(Repeat::Times(expr("2")), attr)
}

fn read(id: &str, io: Option<&str>, attr: Attr) -> Instance {
    let body = InstanceBody::Read {
        pos: None,
        io: io.map(expr),
        attr: Box::new(attr),
    };
    Instance {
        id: id.into(),
        body,
    }
}

fn param(id: &str) -> Param {
    Param {
        id: id.into(),
        ty: None,
        enum_name: None,
    }
}

fn span(first: &str, last: &str) -> Region {
    Region::between(expr(first), expr(last))
}

fn len(first: &str, last: &str) -> Quantity {
    Quantity::Len(span(first, last))
}

fn checksum(first: &str, last: &str) -> Quantity {
    Quantity::checksum(Algorithm::Crc32, span(first, last))
}

/// The field `n`, a number that is this quantity.
fn n(quantity: Quantity) -> Attr {
    named("n", related(u4(), Relation::is(quantity)))
}

fn related(attr: Attr, relation: Relation) -> Attr {
    Attr {
        relation: Some(relation),
        ..attr
    }
}

/// The field `n`, a number of this value, from the length of `data`.
fn n_worth(value: &str) -> Attr {
    let relation = Relation {
        value: expr(value),
        ..Relation::is(len("data", "data"))
    };
    named("n", related(u4(), relation))
}

fn text(text: Text) -> Attr {
    attr(What::Text(text))
}

fn run(set: ByteSet, min: u64, max: Option<u64>) -> Attr {
    text(Text::Run { set, min, max })
}

const A: ByteSet = ByteSet::of(b"a");

fn choice(alternatives: Vec<Attr>) -> Attr {
    text(Text::Choice(alternatives))
}

fn ahead(what: Attr) -> Attr {
    text(Text::Ahead(Box::new(what.what)))
}

fn not(what: Attr) -> Attr {
    text(Text::Not(Box::new(what.what)))
}

fn layered(attr: Attr, layers: &[(Codec, Level)]) -> Attr {
    let layers = layers.iter().cloned();
    Attr {
        layers: layers
            .map(|(codec, level)| Layer::new(codec, level))
            .collect(),
        ..attr
    }
}

fn exact(settings: &[(Knob, Option<&str>)]) -> Level {
    let setting = |&(knob, value): &(Knob, Option<&str>)| Setting {
        knob,
        value: value.map(expr),
    };
    Level::Exact(settings.iter().map(setting).collect())
}

const BASE64: Codec = Codec::Base64(Alphabet::Standard);

fn sure(confidence: u16) -> Option<Evidence> {
    Some(Evidence {
        confidence: Some(confidence),
        ..Evidence::default()
    })
}

// What is found.

fn all(root: Type) -> Vec<Fault> {
    let library = Library::alone(root);
    faults(&Tree::new(&library))
}

#[track_caller]
fn right(root: Type) {
    assert_eq!(all(root), []);
}

/// The only fault, in the type at this index.
#[track_caller]
fn wrong_in(ty: usize, root: Type, place: Place, inside: &[Step], wrong: Wrong) {
    let fault = Fault {
        ty,
        place: Some(place),
        inside: inside.to_vec(),
        wrong,
    };
    assert_eq!(all(root), [fault]);
}

/// The only fault, in the first field of the first type.
#[track_caller]
fn wrong(seq: Vec<Attr>, inside: &[Step], one: Wrong) {
    wrong_in(0, ty("t", seq), Place::Seq(0), inside, one);
}

#[track_caller]
fn fine(seq: Vec<Attr>) {
    right(ty("t", seq));
}

const VALUE: &[Step] = &[Step::Relation];
const MEASURED: &[Step] = &[Step::Relation, Step::Measured(0)];

fn no_field(name: &str) -> Wrong {
    Wrong::NoField(name.into())
}

/// One fault and no other, in the first field of this type.
fn only(ty: usize, inside: &[Step], wrong: Wrong) -> Vec<Fault> {
    vec![Fault {
        ty,
        place: Some(Place::Seq(0)),
        inside: inside.to_vec(),
        wrong,
    }]
}

// Relations.

#[test]
fn what_is_measured_names_a_field_that_is_there() {
    fine(vec![n(len("data", "data")), bytes("data")]);
    wrong(
        vec![n(len("date", "data")), bytes("data")],
        MEASURED,
        no_field("date"),
    );
    wrong(
        vec![n(len("data", "date")), bytes("data")],
        MEASURED,
        no_field("date"),
    );
    // Each kind of quantity is looked at.
    for quantity in [
        checksum("nil", "nil"),
        Quantity::Count(expr("nil")),
        Quantity::Offset(expr("nil")),
    ] {
        wrong(vec![n(quantity)], MEASURED, no_field("nil"));
    }
    // The place among what is measured is said.
    let mut two = Relation::is(len("data", "data"));
    two.of.push(len("nil", "nil"));
    let seq = vec![related(u4(), two), bytes("data")];
    wrong(seq, &[Step::Relation, Step::Measured(1)], no_field("nil"));
}

#[test]
fn a_field_is_followed_through_the_types_that_are_read() {
    let part = || ty("part", vec![bytes("a"), named("b", attr(user("leaf")))]);
    let leaf = || ty("leaf", vec![bytes("c")]);
    let of = |quantity| {
        let part_field = named("part", attr(user("part")));
        let parts = named("parts", twice(attr(user("part"))));
        with(
            vec![part(), leaf()],
            ty("t", vec![n(quantity), part_field, parts]),
        )
    };
    right(of(len("part.b.c", "part.b.c")));
    right(of(len("parts[1].b.c", "parts[1].b.c")));
    right(of(len("parts", "parts")));
    right(of(len("_root.part.a", "_root.part.b")));
    let is = |name: &str, one| wrong_in(0, of(len(name, name)), Place::Seq(0), MEASURED, one);
    is("part.c", no_field("c"));
    is("part.b.nil", no_field("nil"));
    is("_root.nil", no_field("nil"));
    is("part[0].a", Wrong::NotRepeated("part".into()));
    is("parts[-1].a", no_field("parts"));
    // A list has no field of its own, and neither has a number.
    is("parts.a", Wrong::NotFollowed);
    is("n.a", Wrong::NotFollowed);
}

#[test]
fn a_form_that_is_not_followed_is_said() {
    let of = |field: &str| {
        let quantity = Quantity::Offset(expr(field));
        let seq = vec![n(quantity), named("part", attr(user("part")))];
        with(vec![ty("part", vec![bytes("a")])], ty("t", seq))
    };
    right(of("part.a"));
    right(of("part.as<part>.a"));
    for form in [
        "part.a.as<part>",
        "part.as<nil>.a",
        "part.a.to_s(\"ASCII\")",
        "_root",
        "_io",
        "_root._io.a",
        "part._parent",
        "4",
    ] {
        let place = Place::Seq(0);
        wrong_in(0, of(form), place, MEASURED, Wrong::NotFollowed);
    }
    // What a switch or a text holds has no one type.
    let switch = What::Switch(Switch {
        on: expr("1"),
        cases: vec![(None, user("part"))],
    });
    let seen = |field: &str, held: &Attr| {
        let seq = vec![n(len(field, field)), named("held", held.clone())];
        with(vec![ty("part", vec![bytes("a")])], ty("t", seq))
    };
    let switch = attr(switch);
    for held in [&switch, &choice(vec![named("a", bytes("a"))])] {
        wrong_in(
            0,
            seen("held.a", held),
            Place::Seq(0),
            MEASURED,
            Wrong::NotFollowed,
        );
    }
    // Unless the type is written.
    right(seen("held.as<part>.a", &switch));
    right(seen("held.as<t::part>.a", &switch));
    wrong_in(
        0,
        seen("held.as<part>.b", &switch),
        Place::Seq(0),
        MEASURED,
        no_field("b"),
    );
}

/// A stream is an end of a region, and nothing else that is measured.
#[test]
fn a_region_may_start_or_end_with_a_stream() {
    let inner = |first: &str, last: &str| {
        let sum = Quantity::Checksum {
            algorithm: Algorithm::Crc32,
            region: span(first, last),
            own: None,
        };
        let inner = ty("inner", vec![n(sum), bytes("a")]);
        with(vec![inner], ty("t", vec![attr(user("inner"))]))
    };
    for (first, last) in [
        ("_io", "_io"),
        ("a", "_io"),
        ("_root._io", "a"),
        ("_parent._io", "_parent._io"),
    ] {
        right(inner(first, last));
    }
    let is = |(first, last), one| {
        wrong_in(1, inner(first, last), Place::Seq(0), MEASURED, one);
    };
    is(("_io", "nil"), no_field("nil"));
    is(("nil", "_io"), no_field("nil"));
    is(("_parent._parent._io", "a"), Wrong::NoParent);
    is(("a._io", "a"), Wrong::NotFollowed);
    wrong(
        vec![n(Quantity::Count(expr("_io")))],
        MEASURED,
        Wrong::NotFollowed,
    );
}

/// What decodes the bytes of a region gives bytes.
#[test]
fn a_region_is_decoded_to_bytes() {
    let of = |codec| {
        let region = Region {
            decoded: Some(codec),
            ..span("data", "data")
        };
        vec![n(Quantity::Len(region)), bytes("data")]
    };
    fine(of(Codec::Deflate));
    wrong(of(Codec::Json), MEASURED, Wrong::BytesOfTree);
}

#[test]
fn the_types_around_are_all_looked_at() {
    // `head` is read by `a`, and by `b` when it is asked for.
    let of = |quantity, b_has: &str, b_reads: bool, set: Option<&str>| {
        let head = || named("head", attr(user("head")));
        let first = Attr {
            parent: set.map(expr),
            ..head()
        };
        let a = ty("a", vec![first, bytes("data")]);
        let b_seq = match b_reads {
            true => vec![head(), bytes(b_has)],
            false => vec![],
        };
        let types = vec![ty("head", vec![n(quantity)]), a, ty("b", b_seq)];
        with(types, ty("t", vec![attr(user("a")), attr(user("b"))]))
    };
    let data = || len("_parent.data", "_parent.data");
    let is = |root, one| wrong_in(1, root, Place::Seq(0), MEASURED, one);
    right(of(data(), "data", true, None));
    right(of(data(), "date", false, None));
    is(of(data(), "date", true, None), no_field("data"));
    // A use that sets `_parent` is not followed.
    is(of(data(), "data", true, Some("_root")), Wrong::NotFollowed);
    // Nor is one in a field that sets it.
    let set = |parent| {
        let seq = vec![Attr {
            parent,
            ..choice(vec![attr(user("head"))])
        }];
        with(
            vec![ty("head", vec![n(data())])],
            Type {
                instances: vec![read("data", None, bytes("x"))],
                ..ty("t", seq)
            },
        )
    };
    right(set(None));
    is(set(Some(expr("_root"))), Wrong::NotFollowed);
    // Two types outwards, and one too many.
    let root_field = |id: &str, name: &str| {
        let head = ty("head", vec![n(len(name, name))]);
        let a = ty("a", vec![attr(user("head"))]);
        let seq = vec![attr(user("a")), bytes(id)];
        with(vec![head, a], ty("t", seq))
    };
    right(root_field("data", "_parent._parent.data"));
    right(root_field("data", "_root.data"));
    is(root_field("date", "_parent._parent.data"), no_field("data"));
    is(root_field("data", "_parent.data"), no_field("data"));
    let past = "_parent._parent._parent.data";
    is(root_field("data", past), Wrong::NoParent);
}

#[test]
fn the_root_is_that_of_the_description() {
    let other = |id| {
        let inner = ty("inner", vec![n(len("_root.data", "_root.data"))]);
        with(
            vec![inner],
            ty("other", vec![attr(user("inner")), bytes(id)]),
        )
    };
    let of = |id| Library {
        roots: vec![ty("t", vec![attr(user("other"))]), other(id)],
        imports: vec![vec![1], vec![]],
    };
    assert_eq!(faults(&Tree::new(&of("data"))), []);
    assert_eq!(faults(&Tree::new(&of("date"))).len(), 1);
}

#[test]
fn a_type_read_with_nothing_around_it_has_no_parent() {
    let seq = || vec![n(len("_parent.data", "_parent.data"))];
    wrong(seq(), MEASURED, Wrong::NoParent);
    // One that nothing reads.
    let root = with(vec![ty("alone", seq())], ty("t", vec![bytes("data")]));
    wrong_in(1, root, Place::Seq(0), MEASURED, Wrong::NoParent);
    // The first type is read alone, even when another reads it too.
    let mut first = seq();
    first.push(when("false", attr(user("inner"))));
    let inner = ty("inner", vec![bytes("data"), attr(user("t"))]);
    let root = with(vec![inner], ty("t", first));
    wrong_in(0, root, Place::Seq(0), MEASURED, Wrong::NoParent);
}

#[test]
fn what_is_measured_stands_in_the_file() {
    let of = |name: &str| Type {
        params: vec![param("given")],
        instances: vec![value("computed", "1"), read("read", None, bytes("x"))],
        ..ty("t", vec![n(len(name, name))])
    };
    right(of("read"));
    let not_read = |name: &str| Wrong::NotRead(name.into());
    let place = Place::Seq(0);
    wrong_in(0, of("computed"), place, MEASURED, not_read("computed"));
    wrong_in(0, of("given"), place, MEASURED, not_read("given"));
    wrong_in(0, of("given.x"), place, MEASURED, Wrong::NotFollowed);
    // An instance that is read may have a relation too.
    let root = Type {
        instances: vec![read("n", None, n(len("nil", "nil")))],
        ..ty("t", vec![])
    };
    wrong_in(0, root, Place::Instance(0), MEASURED, no_field("nil"));
}

#[test]
fn only_a_repeated_field_is_counted() {
    let count = |name: &str| n(Quantity::Count(expr(name)));
    let one = || Wrong::NotRepeated("data".into());
    fine(vec![count("data"), twice(bytes("data"))]);
    wrong(vec![count("data"), bytes("data")], MEASURED, one());
    // An element of it is one field.
    let seq = vec![count("data[0]"), twice(bytes("data"))];
    wrong(seq, MEASURED, one());
}

#[test]
fn the_index_is_that_of_a_repeated_field() {
    let offset = || n(Quantity::Offset(expr("data[_index]")));
    fine(vec![twice(offset()), twice(bytes("data"))]);
    let seq = vec![offset(), twice(bytes("data"))];
    wrong(seq, MEASURED, Wrong::NoIndex);
    fine(vec![twice(n_worth("_[0] + _index")), bytes("data")]);
    let seq = vec![n_worth("_[0] + _index"), bytes("data")];
    wrong(seq, VALUE, Wrong::NoIndex);
    // What a repeated field holds has its index.
    let held = |repeat| Attr {
        repeat,
        ..ahead(choice(vec![offset()]))
    };
    let data = || twice(bytes("data"));
    fine(vec![held(Some(Repeat::Times(expr("2")))), data()]);
    let inside = [Step::Held, Step::Alternative(0), Step::Relation];
    let inside = [&inside[..], &[Step::Measured(0)]].concat();
    wrong(vec![held(None), data()], &inside, Wrong::NoIndex);
    // The names in an index are looked up.
    let seq = |name| vec![n(len(name, name)), twice(bytes("data"))];
    fine(seq("data[n]"));
    wrong(seq("data[nil]"), MEASURED, no_field("nil"));
    wrong(seq("data[_]"), MEASURED, Wrong::Underscore);
    wrong(seq("data[_[0]]"), MEASURED, Wrong::Underscore);
}

#[test]
fn a_value_uses_what_is_measured() {
    let is = |value: &str| vec![n_worth(value), bytes("data")];
    for value in ["_[0]", "4", "(_[0] + 3) / 4 * 4", "data[0] + _[0]"] {
        fine(is(value));
    }
    for value in ["_[1]", "_[-1]", "_[data[0]]", "1 + _[0 + 0]"] {
        wrong(is(value), VALUE, Wrong::NotMeasured);
    }
    for value in ["_", "_ + _[0]", "_.size", "[1][_]"] {
        wrong(is(value), VALUE, Wrong::Underscore);
    }
    let mut two = Relation::is(len("data", "data"));
    two.of.push(Quantity::Offset(expr("data")));
    two.value = expr("_[0] + _[1]");
    fine(vec![related(u4(), two), bytes("data")]);
}

#[test]
fn a_value_names_what_is_there() {
    let of = |value: &str| {
        let root = ty("t", vec![n_worth(value), bytes("data"), attr(user("x"))]);
        with(vec![ty("x", vec![])], root)
    };
    for value in ["_[0] + data.size", "_root.data.size", "_io.size", "_sizeof"] {
        right(of(value));
    }
    let is = |value: &str, one| wrong_in(0, of(value), Place::Seq(0), VALUE, one);
    is("_[0] + nil", no_field("nil"));
    is("(true ? 1 : nil.size)", no_field("nil"));
    is("_root.nil + _[0]", no_field("nil"));
    is("_parent.data + _[0]", Wrong::NoParent);
    is("_parent + _[0]", Wrong::NoParent);
    // The first fault as it is written.
    is("nil + _ + nul", no_field("nil"));
    is("_ + nil", Wrong::Underscore);
    // Itself, but for another element of it.
    is("_[0] + n", Wrong::OwnValue);
    fine(vec![twice(n_worth("n[_index - 1] + _[0]")), bytes("data")]);
}

#[test]
fn a_relation_gives_a_whole_number() {
    let on = |what: What| {
        vec![
            related(attr(what), Relation::is(len("data", "data"))),
            bytes("data"),
        ]
    };
    let default = |kind| What::Number(Number::Default { kind, bytes: 4 });
    let cases = |cases: Vec<What>| {
        What::Switch(Switch {
            on: expr("1"),
            cases: cases.into_iter().map(|case| (None, case)).collect(),
        })
    };
    let bits = What::Bits {
        width: 4,
        order: None,
    };
    for what in [
        number("u1"),
        number("s8be"),
        default(Kind::Unsigned),
        default(Kind::Signed),
        bits,
        cases(vec![number("u1"), number("u2le")]),
    ] {
        fine(on(what));
    }
    for what in [
        number("f4le"),
        default(Kind::Float),
        What::Bytes,
        cases(vec![]),
        cases(vec![number("u1"), number("f4le")]),
    ] {
        wrong(on(what), VALUE, Wrong::NotWhole);
    }
}

/// Bytes are worth a digest, and a text the digits of a number.
#[test]
fn a_relation_gives_bytes_or_digits_to_what_holds_them() {
    let string = What::Str {
        encoding: Some("ASCII".into()),
        zero_ended: false,
    };
    let of = |what: What, of: Vec<Quantity>, base| {
        let relation = Relation {
            base,
            ..Relation::worth(of, expr("nil"))
        };
        let seq = vec![related(sized("4", what), relation), bytes("nil")];
        all(ty("t", seq))
    };
    let sum = |algorithm| vec![Quantity::checksum(algorithm, span("nil", "nil"))];
    let not_whole = only(0, VALUE, Wrong::NotWhole);
    assert_eq!(of(What::Bytes, sum(Algorithm::Sha1), None), []);
    assert_eq!(of(What::Bytes, vec![], None), []);
    assert_eq!(of(What::Bytes, sum(Algorithm::Sum), None), not_whole);
    assert_eq!(of(string.clone(), sum(Algorithm::Sha1), None), not_whole);
    assert_eq!(of(string.clone(), sum(Algorithm::Sum), Some(8)), []);
    assert_eq!(of(string.clone(), sum(Algorithm::Sum), None), not_whole);
    assert_eq!(of(What::Bytes, sum(Algorithm::Sum), Some(8)), not_whole);
    assert_eq!(of(string.clone(), vec![], Some(36)), []);
    for base in [0, 1, 37] {
        let no_digits = only(0, VALUE, Wrong::NoDigits);
        assert_eq!(of(string.clone(), vec![], Some(base)), no_digits);
    }
}

/// The condition of a relation names what is there, the field too.
#[test]
fn the_condition_of_a_relation_is_an_expression_of_the_type() {
    let of = |cond: &str| {
        let relation = Relation {
            cond: Some(expr(cond)),
            ..Relation::is(len("data", "data"))
        };
        vec![named("n", related(u4(), relation)), bytes("data")]
    };
    fine(of("n != 0 and data.size > 1"));
    wrong(of("nil == 1"), VALUE, no_field("nil"));
    wrong(of("_[0] == 1"), VALUE, Wrong::Underscore);
}

#[test]
fn a_region_ends_after_it_starts() {
    let seq = |first, last| vec![n(len(first, last)), twice(bytes("a")), bytes("b")];
    fine(seq("a", "b"));
    wrong(seq("b", "a"), MEASURED, Wrong::Backwards);
    fine(seq("a[0]", "a[1]"));
    fine(seq("a", "a[1]"));
    wrong(seq("a[1]", "a[0]"), MEASURED, Wrong::Backwards);
    // What depends on the file is not said to be wrong.
    fine(seq("a[n]", "a[0]"));
}

#[test]
fn the_ends_of_a_region_may_stand_in_other_types() {
    let of = |first, last, over: Vec<Layer>, process| {
        let part = |id: &str| named(id, sized("9", user("part")));
        let body = Attr {
            layers: over,
            process,
            ..part("body")
        };
        let seq = vec![n(len(first, last)), part("head"), body];
        let types = vec![ty("part", vec![bytes("a"), bytes("b")])];
        with(types, ty("t", seq))
    };
    let plain = |first, last| of(first, last, vec![], None);
    let is = |root, one| wrong_in(0, root, Place::Seq(0), MEASURED, one);
    right(plain("head.a", "body.b"));
    right(plain("head.b", "body.a"));
    right(plain("head", "head.a"));
    right(plain("head.a", "head"));
    is(plain("body.a", "head.b"), Wrong::Backwards);
    is(plain("body.b", "body.a"), Wrong::Backwards);
    // What is decoded is no longer the bytes around it.
    let zlib = || vec![Layer::new(Codec::Zlib, Level::Frozen)];
    for (over, process) in [(zlib(), None), (vec![], Some(Process::Zlib))] {
        let of = |first, last| of(first, last, over.clone(), process.clone());
        right(of("head", "body"));
        right(of("body.a", "body.b"));
        is(of("head", "body.a"), Wrong::Apart);
        is(of("body", "body.a"), Wrong::Apart);
        is(of("body.a", "body"), Wrong::Apart);
        is(of("body.b", "body.a"), Wrong::Backwards);
    }
}

#[test]
fn the_ends_of_a_region_are_in_one_run_of_bytes() {
    let of = |first, last| {
        let away = |id: &str| read(id, None, attr(user("part")));
        Type {
            instances: vec![away("far"), away("near")],
            types: vec![ty("part", vec![bytes("a"), bytes("b")])],
            ..ty("t", vec![n(len(first, last)), bytes("data")])
        }
    };
    let apart = |root| wrong_in(0, root, Place::Seq(0), MEASURED, Wrong::Apart);
    right(of("far", "far"));
    right(of("far.a", "far.b"));
    apart(of("far", "near"));
    apart(of("data", "far"));
    apart(of("far.a", "data"));
    // Two names of one field are not taken for one.
    right(of("_root.data", "_root.data"));
    apart(of("data", "_root.data"));
}

#[test]
fn a_region_is_whole_bytes() {
    let bits = |id: &str, width| {
        let order = None;
        named(id, attr(What::Bits { width, order }))
    };
    let seq = |quantity| {
        vec![
            n(quantity),
            bits("a", 4),
            bits("b", 12),
            bits("c", 8),
            bits("d", 3),
            bytes("e"),
        ]
    };
    fine(seq(len("a", "b")));
    fine(seq(len("c", "c")));
    // What is left of a byte goes with the bits before it.
    fine(seq(len("d", "e")));
    fine(seq(len("d", "d")));
    wrong(seq(len("a", "a")), MEASURED, Wrong::MidByte);
    wrong(seq(len("b", "b")), MEASURED, Wrong::MidByte);
    fine(seq(Quantity::Offset(expr("c"))));
    wrong(seq(Quantity::Offset(expr("b"))), MEASURED, Wrong::MidByte);
    // How many bits come before is not known.
    for unknown in [when("n > 1", bits("a", 4)), twice(bits("a", 4))] {
        fine(vec![n(Quantity::Offset(expr("b"))), unknown, bits("b", 4)]);
    }
}

#[test]
fn a_checksum_is_not_over_itself() {
    let seq = |quantity| vec![bytes("a"), n(quantity), bytes("b")];
    let place = Place::Seq(1);
    let itself = |quantity| {
        wrong_in(
            0,
            ty("t", seq(quantity)),
            place,
            MEASURED,
            Wrong::HoldsItself,
        )
    };
    fine(seq(checksum("a", "a")));
    fine(seq(checksum("b", "b")));
    itself(checksum("a", "b"));
    itself(checksum("a", "n"));
    itself(checksum("n", "b"));
    itself(checksum("_root.a", "_root.b"));
    // A length may count itself, and so may what says how.
    fine(seq(len("a", "b")));
    for own in [Own::Byte(0), Own::LeftOut] {
        fine(seq(Quantity::Checksum {
            algorithm: Algorithm::Crc32,
            region: span("a", "b"),
            own: Some(own),
        }));
    }
}

#[test]
fn a_checksum_is_not_over_itself_through_the_types_around() {
    // t: a, mid { x, low { n, y }, z }, b
    let of = |quantity, wide: &str| {
        let low = ty("low", vec![n(quantity), bytes("y")]);
        let mid = vec![bytes("x"), named("low", attr(user("low"))), bytes("z")];
        let seq = vec![bytes("a"), named(wide, attr(user("mid"))), bytes("b")];
        with(vec![ty("mid", mid), low], ty("t", seq))
    };
    let is = |first: &str, last: &str| {
        let root = of(checksum(first, last), "mid");
        wrong_in(2, root, Place::Seq(0), MEASURED, Wrong::HoldsItself);
    };
    let fine = |first: &str, last: &str| right(of(checksum(first, last), "mid"));
    fine("_parent.x", "_parent.x");
    fine("_parent.z", "_parent.z");
    is("_parent.x", "_parent.z");
    is("_parent.x", "_parent.low");
    fine("_parent.x", "_parent.x");
    fine("_parent.low.y", "_parent.z");
    is("_parent.low.n", "_parent.z");
    for base in ["_parent._parent", "_root"] {
        let at = |name: &str| format!("{base}.{name}");
        fine(&at("a"), &at("mid.x"));
        fine(&at("mid.low.y"), &at("b"));
        fine(&at("mid.z"), &at("b"));
        is(&at("a"), &at("b"));
        is(&at("a"), &at("mid.low"));
        is(&at("mid"), &at("mid"));
        is(&at("mid.x"), &at("mid.z"));
        is(&at("mid.low.n"), &at("mid.low.n"));
    }
    // Read at a position of its own, it is not between two fields.
    let away = |quantity| Type {
        types: vec![ty("low", vec![n(quantity)])],
        instances: vec![read("away", None, attr(user("low")))],
        ..ty("t", vec![bytes("a"), bytes("b")])
    };
    right(away(checksum("_parent.a", "_parent.b")));
    let quantity = checksum("_parent.away", "_parent.away");
    wrong_in(
        1,
        away(quantity),
        Place::Seq(0),
        MEASURED,
        Wrong::HoldsItself,
    );
}

#[test]
fn a_checksum_in_types_that_read_each_other_is_looked_at_once() {
    // `a` reads `b`, which reads `a`: the ways to `b` never end.
    let of = |last| {
        let a = ty("a", vec![attr(user("b"))]);
        let b_seq = vec![n(checksum("_root.x", last)), when("n > 0", attr(user("a")))];
        let seq = vec![bytes("x"), named("in_a", attr(user("a"))), bytes("z")];
        with(vec![a, ty("b", b_seq)], ty("t", seq))
    };
    right(of("_root.x"));
    wrong_in(
        2,
        of("_root.z"),
        Place::Seq(0),
        MEASURED,
        Wrong::HoldsItself,
    );
}

#[test]
fn the_checksum_of_the_same_type_around_is_another_one() {
    // `node` reads another at its end: the region is in the one around, and
    // holds the checksum of that one only.
    let of = |last| {
        let next = when("n > 0", named("next", attr(user("node"))));
        let seq = vec![bytes("a"), n(checksum("_parent.a", last)), bytes("b"), next];
        let first = named("next", attr(user("node")));
        with(
            vec![ty("node", seq)],
            ty("t", vec![bytes("a"), bytes("b"), first]),
        )
    };
    right(of("_parent.b"));
    wrong_in(
        1,
        of("_parent.next"),
        Place::Seq(1),
        MEASURED,
        Wrong::HoldsItself,
    );
}

// Opaque.

#[test]
fn an_opaque_region_has_an_end() {
    let opaque = || attr(What::Opaque);
    fine(vec![sized("4", What::Opaque)]);
    fine(vec![to_end(What::Opaque)]);
    let ended = Some(Extent::Terminated(Terminator::new(0)));
    fine(vec![Attr {
        extent: ended,
        ..opaque()
    }]);
    wrong(vec![opaque()], &[], Wrong::NoExtent);
    // In a case it goes as far as the field.
    let switch = What::Switch(Switch {
        on: expr("1"),
        cases: vec![(Some(expr("1")), number("u1")), (None, What::Opaque)],
    });
    fine(vec![sized("4", switch.clone())]);
    wrong(vec![attr(switch)], &[Step::Case(1)], Wrong::NoExtent);
    // An alternative says its own.
    fine(vec![choice(vec![sized("4", What::Opaque)])]);
    let held = Attr {
        extent: extent(Size::ToEnd),
        ..choice(vec![opaque()])
    };
    wrong(vec![held], &[Step::Alternative(0)], Wrong::NoExtent);
    // What is read ahead, or must not be there, has nowhere to say it.
    for held in [ahead(opaque()), not(opaque())] {
        let held = Attr {
            extent: extent(Size::ToEnd),
            ..held
        };
        wrong(vec![held], &[Step::Held], Wrong::NoExtent);
    }
}

#[test]
fn bytes_in_a_text_have_an_end() {
    let string = |zero_ended| What::Str {
        encoding: Some("ASCII".into()),
        zero_ended,
    };
    let inside = &[Step::Alternative(0)];
    for what in [What::Bytes, string(false)] {
        fine(vec![choice(vec![sized("4", what.clone())])]);
        wrong(vec![choice(vec![attr(what)])], inside, Wrong::NoExtent);
    }
    fine(vec![choice(vec![attr(string(true))])]);
}

// Text.

#[test]
fn a_run_can_be_as_long_as_it_must() {
    fine(vec![run(A, 2, Some(2))]);
    fine(vec![run(A, 2, None)]);
    wrong(vec![run(A, 3, Some(2))], &[], Wrong::RunBounds);
    fine(vec![run(ByteSet::EMPTY, 0, None)]);
    wrong(vec![run(ByteSet::EMPTY, 1, None)], &[], Wrong::NeverReads);
    wrong(vec![not(literal(""))], &[], Wrong::NeverReads);
    fine(vec![not(literal("a"))]);
}

#[test]
fn a_choice_has_an_alternative() {
    fine(vec![choice(vec![literal("a")])]);
    wrong(vec![choice(vec![])], &[], Wrong::NoAlternative);
}

#[test]
fn an_alternative_after_one_that_always_reads_is_never_reached() {
    let types = || {
        vec![
            ty("empty", vec![]),
            ty(
                "spaces",
                vec![run(A, 0, None), choice(vec![literal("#"), literal("")])],
            ),
            ty("some", vec![run(A, 0, None), literal("#")]),
            // Each reads the other or nothing.
            ty("odd", vec![attr(user("even"))]),
            ty(
                "even",
                vec![choice(vec![when("true", attr(user("odd"))), literal("")])],
            ),
            // Neither is known to end.
            ty("round", vec![attr(user("about"))]),
            ty("about", vec![attr(user("round"))]),
        ]
    };
    let before = |one: Attr| {
        let seq = vec![choice(vec![one, literal("z")])];
        with(types(), ty("t", seq))
    };
    let end = |terminator| {
        Some(Extent::Sized {
            size: Size::ToEnd,
            terminator,
            pad_right: None,
        })
    };
    for one in [
        literal(""),
        run(A, 0, None),
        ahead(run(A, 0, None)),
        choice(vec![literal("b"), literal("")]),
        many(0, literal("a")),
        repeated(Repeat::Times(expr("0")), literal("a")),
        to_end(What::Bytes),
        to_end(What::Opaque),
        attr(user("empty")),
        attr(user("spaces")),
        attr(user("odd")),
        attr(user("even")),
    ] {
        let inside = &[Step::Alternative(1)];
        wrong_in(0, before(one), Place::Seq(0), inside, Wrong::NeverReached);
    }
    let valid = Some(Valid::default());
    for one in [
        literal("a"),
        run(A, 1, None),
        ahead(literal("a")),
        not(literal("a")),
        choice(vec![literal("b"), when("true", literal(""))]),
        when("true", literal("")),
        repeated(Repeat::Many { min: 1 }, literal("a")),
        repeated(Repeat::ToEnd, literal("a")),
        repeated(Repeat::Until(expr("true")), literal("a")),
        twice(literal("")),
        sized("0", What::Bytes),
        Attr {
            extent: end(Some(Terminator::new(0))),
            ..attr(What::Bytes)
        },
        to_end(number("u1")),
        layered(to_end(What::Bytes), &[(BASE64, Level::Frozen)]),
        Attr {
            process: Some(Process::Zlib),
            ..to_end(What::Bytes)
        },
        Attr {
            valid,
            ..literal("")
        },
        attr(user("some")),
        attr(user("round")),
        attr(user("nil")),
        u4(),
    ] {
        right(before(one));
    }
}

#[test]
fn an_alternative_one_before_it_reads_for_is_never_reached() {
    let never = |before: Attr, one: Attr| {
        let seq = vec![choice(vec![before, literal("z"), one])];
        wrong(seq, &[Step::Alternative(2)], Wrong::NeverReached);
    };
    never(literal("t"), literal("true"));
    never(literal("t"), when("true", literal("true")));
    never(run(A, 1, None), run(A, 1, None));
    never(named("a", u4()), named("b", u4()));
    for (before, one) in [
        (literal("true"), literal("t")),
        (when("true", literal("t")), literal("true")),
        (when("true", u4()), u4()),
        (run(A, 1, None), run(A, 2, None)),
        (attr(number("u1")), u4()),
        (
            repeated(Repeat::Many { min: 1 }, literal("t")),
            literal("true"),
        ),
        (literal("t"), to_end(What::Bytes)),
        (sized("1", What::Bytes), sized("2", What::Bytes)),
        (n(Quantity::Offset(expr("_root"))), u4()),
    ] {
        let found = all(ty("t", vec![choice(vec![before, one])]));
        let never = |one: &Fault| one.wrong == Wrong::NeverReached;
        assert!(!found.iter().any(never), "{found:?}");
    }
}

#[test]
fn what_is_repeated_moves_forward() {
    let of = |one: Attr| {
        let types = vec![
            ty("empty", vec![literal(""), ahead(literal("a"))]),
            ty("some", vec![literal(""), literal("a")]),
        ];
        with(types, ty("t", vec![one]))
    };
    let still = What::Switch(Switch {
        on: expr("1"),
        cases: vec![(None, user("empty"))],
    });
    let moving = What::Switch(Switch {
        on: expr("1"),
        cases: vec![(Some(expr("1")), user("empty")), (None, user("some"))],
    });
    for one in [
        literal(""),
        ahead(literal("a")),
        not(literal("a")),
        run(ByteSet::EMPTY, 0, None),
        run(A, 0, Some(0)),
        choice(vec![not(literal("a")), literal("")]),
        attr(user("empty")),
        attr(still),
        sized("0", What::Bytes),
    ] {
        for repeat in [Repeat::Many { min: 0 }, Repeat::ToEnd] {
            let root = of(repeated(repeat, one.clone()));
            wrong_in(0, root, Place::Seq(0), &[], Wrong::NeverMoves);
        }
        // So many times is so many times.
        right(of(twice(one)));
    }
    for one in [
        literal("a"),
        run(A, 0, None),
        choice(vec![literal("a"), literal("")]),
        attr(user("some")),
        attr(user("nil")),
        attr(moving),
        sized("1", What::Magic(vec![])),
        to_end(What::Bytes),
        u4(),
    ] {
        right(of(many(0, one)));
    }
}

// Layers.

const LAYER: &[Step] = &[Step::Layer(0)];
const SETTING: &[Step] = &[Step::Layer(0), Step::Setting(0)];

fn over(codec: Codec, level: Level) -> Vec<Attr> {
    vec![layered(to_end(What::Bytes), &[(codec, level)])]
}

#[test]
fn a_codec_is_told_what_it_can_be_told() {
    use Knob::*;
    let deflate = [Effort, Window, Memory, Strategy];
    let table: [(Codec, &[Knob]); 12] = [
        (BASE64, &[Padding, LineWidth, LineEnd]),
        (Codec::Base64(Alphabet::Url), &[Padding, LineWidth, LineEnd]),
        (Codec::Hex, &[LineWidth, LineEnd, Upper]),
        (Codec::Zlib, &deflate),
        (Codec::Gzip, &deflate),
        (Codec::Deflate, &deflate),
        (Codec::Lz4, &[Effort]),
        (Codec::Lz4Block, &[]),
        (Codec::Zstd, &[Effort, Window]),
        (Codec::Snappy, &[]),
        (Codec::Json, &[]),
        (Codec::Yaml, &[]),
    ];
    let knobs = [
        Padding, LineWidth, LineEnd, Upper, Effort, Window, Memory, Strategy,
    ];
    let types = || vec![ty("empty", vec![])];
    for (codec, known) in table {
        for knob in knobs {
            let one = layered(to_end(user("empty")), &[(codec, exact(&[(knob, None)]))]);
            let root = with(types(), ty("t", vec![one]));
            match known.contains(&knob) {
                true => right(root),
                false => {
                    let wrong = Wrong::ForeignSetting(knob);
                    wrong_in(0, root, Place::Seq(0), SETTING, wrong);
                }
            }
        }
    }
}

#[test]
fn a_setting_is_given_once() {
    let twice = [
        (Knob::Effort, None),
        (Knob::Window, None),
        (Knob::Effort, None),
    ];
    fine(over(Codec::Zlib, exact(&twice[..2])));
    let inside = &[Step::Layer(0), Step::Setting(2)];
    let wrong_one = Wrong::SettingTwice(Knob::Effort);
    wrong(over(Codec::Zlib, exact(&twice)), inside, wrong_one);
}

#[test]
fn a_setting_has_a_value_its_codec_takes() {
    let of = |codec, knob, value| over(codec, exact(&[(knob, Some(value))]));
    for (codec, knob, good, bad) in [
        (BASE64, Knob::Padding, "false", "1"),
        (BASE64, Knob::LineWidth, "0", "-1"),
        (Codec::Hex, Knob::LineEnd, r#""\n""#, r#""""#),
        (Codec::Hex, Knob::LineEnd, "[13, 10]", "[]"),
        (Codec::Hex, Knob::LineEnd, r#""\r\n""#, "10"),
        (Codec::Hex, Knob::Upper, "1 == 1", r#""yes""#),
        (Codec::Zlib, Knob::Effort, "9", "10"),
        (Codec::Gzip, Knob::Effort, "0", "-1"),
        (Codec::Zlib, Knob::Window, "8", "7"),
        (Codec::Zlib, Knob::Window, "15", "16"),
        (Codec::Gzip, Knob::Window, "9", "8"),
        (Codec::Deflate, Knob::Window, "15", "8"),
        (Codec::Deflate, Knob::Memory, "1", "0"),
        (Codec::Zlib, Knob::Memory, "9", "10"),
        (Codec::Zlib, Knob::Strategy, "4", "5"),
        (Codec::Zlib, Knob::Strategy, "0", "true"),
        (Codec::Lz4, Knob::Effort, "12", "13"),
        (Codec::Zstd, Knob::Effort, "22", "23"),
        (Codec::Zstd, Knob::Effort, "-131072", "-131073"),
        (Codec::Zstd, Knob::Window, "10", "9"),
        (Codec::Zstd, Knob::Window, "31", "32"),
    ] {
        fine(of(codec, knob, good));
        wrong(of(codec, knob, bad), SETTING, Wrong::SettingValue(knob));
    }
    // A value from the file is looked at when it is read, but its names are
    // looked up.
    let of = |value| {
        let mut seq = of(Codec::Zlib, Knob::Effort, value);
        seq.push(bytes("n"));
        seq
    };
    fine(of("n[0]"));
    wrong(of("nil"), SETTING, no_field("nil"));
    wrong(of("_[0]"), SETTING, Wrong::Underscore);
    wrong(of("_index"), SETTING, Wrong::NoIndex);
}

/// One layer whose codec is one of these.
fn chosen(codecs: &[Option<Codec>], level: Level) -> Attr {
    let keys = (0..).map(|key| Some(Expr::Int(key)));
    let choice = Switch {
        on: expr("0"),
        cases: keys.zip(codecs.iter().copied()).collect(),
    };
    Attr {
        layers: vec![Layer::new(choice, level)],
        ..to_end(What::Bytes)
    }
}

#[test]
fn a_codec_that_is_chosen_gives_bytes() {
    let (zlib, hex) = (Some(Codec::Zlib), Some(Codec::Hex));
    fine(vec![chosen(&[None, zlib, hex], Level::Frozen)]);
    for syntax in [Codec::Json, Codec::Yaml] {
        let seq = vec![chosen(&[zlib, Some(syntax)], Level::Frozen)];
        wrong(seq, LAYER, Wrong::ChosenTree);
    }
    wrong(vec![chosen(&[None], Level::Tree)], LAYER, Wrong::NoTree);
    // A setting is for those that take it, and right for each of them.
    let effort = |value| exact(&[(Knob::Effort, Some(value))]);
    let zstd = Some(Codec::Zstd);
    fine(vec![chosen(&[None, zlib, hex, zstd], effort("9"))]);
    let is = |codecs: &[Option<Codec>], value, is| {
        wrong(vec![chosen(codecs, effort(value))], SETTING, is);
    };
    is(&[None, hex], "9", Wrong::ForeignSetting(Knob::Effort));
    is(&[zstd, zlib], "19", Wrong::SettingValue(Knob::Effort));
}

#[test]
fn a_tree_is_kept_of_a_syntax_only() {
    let types = || vec![ty("empty", vec![])];
    let of = |codec, level| {
        let one = layered(to_end(user("empty")), &[(codec, level)]);
        with(types(), ty("t", vec![one]))
    };
    for codec in [Codec::Json, Codec::Yaml] {
        right(of(codec, Level::Tree));
        right(of(codec, Level::Frozen));
        right(of(codec, exact(&[])));
    }
    for codec in [
        BASE64,
        Codec::Hex,
        Codec::Zlib,
        Codec::Gzip,
        Codec::Deflate,
        Codec::Lz4,
        Codec::Lz4Block,
        Codec::Zstd,
        Codec::Snappy,
    ] {
        right(of(codec, Level::Frozen));
        let root = of(codec, Level::Tree);
        wrong_in(0, root, Place::Seq(0), LAYER, Wrong::NoTree);
    }
}

#[test]
fn a_layer_is_over_bytes_that_end() {
    for what in [What::Bytes, What::Opaque, number("u4le")] {
        let layers = [(BASE64, Level::Frozen), (Codec::Zlib, Level::Frozen)];
        fine(vec![layered(to_end(what.clone()), &layers)]);
        // Said once.
        let seq = vec![layered(attr(what), &layers)];
        wrong(seq, LAYER, Wrong::NoExtent);
    }
}

/// Only what an instance reads from a position, and in no other stream, has
/// a place among bytes that are joined.
#[test]
fn an_instance_with_a_position_reads_what_is_joined() {
    let joined = |attr: Attr| Attr {
        joined: Some(Joined {
            of: expr("list"),
            each: expr("_"),
            cond: None,
        }),
        ..attr
    };
    let reading = |pos: Option<&str>, io, attr| {
        let mut one = read("all", io, attr);
        if let InstanceBody::Read { pos: at, .. } = &mut one.body {
            *at = pos.map(expr);
        }
        Type {
            instances: vec![one],
            ..ty("t", vec![named("list", twice(sized("4", What::Bytes)))])
        }
    };
    let all = || joined(to_end(What::Bytes));
    right(reading(Some("0"), None, all()));
    let nowhere = |root, place| wrong_in(0, root, place, &[], Wrong::JoinedNowhere);
    nowhere(reading(None, None, all()), Place::Instance(0));
    nowhere(reading(Some("0"), Some("_io"), all()), Place::Instance(0));
    nowhere(ty("t", vec![all()]), Place::Seq(0));
    // Nothing is around it that ends it.
    let endless = reading(Some("0"), None, joined(u4()));
    wrong_in(0, endless, Place::Instance(0), &[], Wrong::NoExtent);
}

#[test]
fn a_syntax_gives_a_tree_where_no_bytes_are_read() {
    let types = || {
        let leaf = read("leaf", Some("_io[\"k\"]"), to_end(What::Bytes));
        let bare = read("bare", None, to_end(What::Bytes));
        let holding = |id: &str, one| Type {
            instances: vec![value("v", "1"), one],
            ..ty(id, vec![])
        };
        vec![
            holding("tree", leaf),
            holding("bare", bare),
            ty("bytes", vec![bytes("a")]),
        ]
    };
    let of = |what, layers: &[(Codec, Level)]| {
        with(types(), ty("t", vec![layered(to_end(what), layers)]))
    };
    let json = [(Codec::Json, Level::Tree)];
    let switch = |name| {
        What::Switch(Switch {
            on: expr("1"),
            cases: vec![(Some(expr("1")), user("tree")), (None, user(name))],
        })
    };
    right(of(user("tree"), &json));
    right(of(user("nil"), &json));
    right(of(switch("tree"), &json));
    let is = |root, inside: &[Step]| {
        wrong_in(0, root, Place::Seq(0), inside, Wrong::BytesOfTree);
    };
    is(of(user("bytes"), &json), &[]);
    is(of(user("bare"), &json), &[]);
    is(of(What::Bytes, &json), &[]);
    is(of(What::Opaque, &json), &[]);
    is(of(switch("bytes"), &json), &[Step::Case(1)]);
    // A syntax under a codec, and not over one.
    let (gzip, yaml) = ((Codec::Gzip, Level::Frozen), (Codec::Yaml, Level::Tree));
    right(of(user("tree"), &[gzip.clone(), yaml.clone()]));
    is(of(user("bytes"), &[yaml, gzip]), &[Step::Layer(1)]);
}

// Composites.

/// A structure that uses a composite, with so many arguments.
fn using(composite: Type, args: usize) -> Library {
    let mut library = Library::alone(Type {
        endian: Some(Endian::Fixed(Order::Big)),
        encoding: Some("ASCII".into()),
        ..ty("t", vec![u4()])
    });
    let hash = library.define(composite);
    let args = vec![expr("1"); args];
    let types = Vec::new();
    library.roots[0].seq = vec![attr(What::Composite { hash, args, types })];
    library
}

#[track_caller]
fn used(composite: Type, args: usize, expected: &[Wrong]) {
    let library = using(composite, args);
    let found = faults(&Tree::new(&library));
    let fault = |one: &Fault| (one.ty, one.place, one.inside.len());
    assert!(
        found
            .iter()
            .all(|one| fault(one) == (0, Some(Place::Seq(0)), 0))
    );
    let found: Vec<Wrong> = found.into_iter().map(|one| one.wrong).collect();
    assert_eq!(found, expected);
}

#[test]
fn a_composite_is_in_the_library() {
    let of = |hash| What::Composite {
        hash,
        args: Vec::new(),
        types: Vec::new(),
    };
    let (none, other) = (Hash::of(b"none"), Hash::of(b"other"));
    wrong(vec![attr(of(none))], &[], Wrong::UnknownComposite(none));
    // Each use is told from the others, those that are there and those that
    // are not.
    let mut library = Library::alone(ty("t", vec![]));
    let one = library.define(ty("one", vec![bytes("a")]));
    let two = Type {
        params: vec![param("p")],
        ..ty("two", vec![])
    };
    let two = library.define(two);
    library.roots[0].seq = vec![
        choice([none, one, two].map(|hash| attr(of(hash))).into()),
        attr(of(other)),
        attr(of(two)),
    ];
    let found = faults(&Tree::new(&library));
    let found: Vec<_> = found
        .iter()
        .map(|one| (one.place, &one.inside[..], &one.wrong))
        .collect();
    let arguments = Wrong::Arguments {
        given: 0,
        wanted: 1,
    };
    let at = |index| Some(Place::Seq(index));
    let expected: [(_, &[Step], _); 4] = [
        (
            at(0),
            &[Step::Alternative(0)],
            &Wrong::UnknownComposite(none),
        ),
        (at(0), &[Step::Alternative(2)], &arguments),
        (at(1), &[], &Wrong::UnknownComposite(other)),
        (at(2), &[], &arguments),
    ];
    assert_eq!(found, expected);
}

#[test]
fn a_composite_is_given_the_arguments_it_takes() {
    let takes = |count| Type {
        params: vec![param("p"); count],
        ..ty("c", vec![bytes("a")])
    };
    used(takes(1), 1, &[]);
    for (given, wanted) in [(0, 1), (2, 1), (1, 0)] {
        used(takes(wanted), given, &[Wrong::Arguments { given, wanted }]);
    }
}

#[test]
fn a_composite_takes_nothing_else_from_around() {
    let parent = [Wrong::Takes(Taken::Parent)];
    let size = |size: &str| named("data", sized(size, What::Bytes));
    used(ty("c", vec![size("_root._sizeof")]), 0, &[]);
    used(ty("c", vec![size("_parent.n")]), 0, &parent);
    let computed = |text| Type {
        instances: vec![value("v", text)],
        ..ty("c", vec![])
    };
    used(computed("1"), 0, &[]);
    used(computed("_parent.n"), 0, &parent);
    // A type inside it has the composite around it, and no more.
    let holding = |text: &str| {
        let inner = ty("inner", vec![size(text)]);
        with(vec![inner], ty("c", vec![bytes("n"), attr(user("inner"))]))
    };
    used(holding("_parent.n[0]"), 0, &[]);
    used(holding("_parent._parent.n"), 0, &parent);
    // One nothing reads takes nothing.
    let idle = ty("idle", vec![size("_parent._parent.n")]);
    used(with(vec![idle], ty("c", vec![])), 0, &[]);
}

#[test]
fn a_composite_says_its_byte_order_and_its_encoding() {
    let kind = Kind::Unsigned;
    let number = |bytes| attr(What::Number(Number::Default { kind, bytes }));
    let string = |encoding: Option<&str>| {
        sized(
            "1",
            What::Str {
                encoding: encoding.map(str::to_string),
                zero_ended: false,
            },
        )
    };
    let order = Wrong::Takes(Taken::ByteOrder);
    let encoding = Wrong::Takes(Taken::Encoding);
    let little = Some(Endian::Fixed(Order::Little));
    let said = |seq| Type {
        endian: little.clone(),
        encoding: Some("UTF-8".into()),
        ..ty("c", seq)
    };
    used(said(vec![number(4), string(None)]), 0, &[]);
    used(ty("c", vec![number(1), string(Some("ASCII"))]), 0, &[]);
    used(ty("c", vec![number(4)]), 0, std::slice::from_ref(&order));
    used(
        ty("c", vec![string(None)]),
        0,
        std::slice::from_ref(&encoding),
    );
    // So does what it reads, wherever it stands.
    let inner = ty("inner", vec![choice(vec![number(4), string(None)])]);
    let holding = with(vec![inner], ty("c", vec![attr(user("inner"))]));
    used(holding, 0, &[order, encoding]);
}

#[test]
fn a_field_is_followed_through_a_composite() {
    let mut library = using(ty("c", vec![bytes("a")]), 0);
    let held = named("held", library.roots[0].seq[0].clone());
    let found = |library: &Library| faults(&Tree::new(library)).len();
    library.roots[0].seq = vec![n(len("held.a", "held.a")), held.clone()];
    assert_eq!(found(&library), 0);
    library.roots[0].seq = vec![n(len("held.b", "held.b")), held];
    assert_eq!(found(&library), 1);
}

// Evidence.

#[test]
fn a_confidence_is_no_more_than_certain() {
    const MORE: u16 = Evidence::CERTAIN + 1;
    let of = |on: usize, confidence| {
        let at = |index| match index == on {
            true => sure(confidence),
            false => sure(Evidence::CERTAIN),
        };
        let relation = Relation {
            evidence: at(3),
            ..Relation::is(len("data", "data"))
        };
        let field = Attr {
            evidence: at(2),
            relation: Some(relation),
            ..named("n", u4())
        };
        let mut data = layered(bytes("data"), &[(BASE64, Level::Frozen)]);
        data.layers[0].evidence = at(4);
        let alternative = Attr {
            evidence: at(5),
            ..literal("a")
        };
        let InstanceBody::Value { value, .. } = value("v", "1").body else {
            unreachable!()
        };
        let body = InstanceBody::Value {
            value,
            enum_name: None,
            cond: None,
            evidence: at(1),
        };
        Type {
            evidence: at(0),
            instances: vec![Instance {
                id: "v".into(),
                body,
            }],
            ..ty("t", vec![field, data, choice(vec![alternative])])
        }
    };
    let places: [(Option<Place>, &[Step]); 6] = [
        (None, &[]),
        (Some(Place::Instance(0)), &[]),
        (Some(Place::Seq(0)), &[]),
        (Some(Place::Seq(0)), VALUE),
        (Some(Place::Seq(1)), LAYER),
        (Some(Place::Seq(2)), &[Step::Alternative(0)]),
    ];
    for (on, (place, inside)) in places.into_iter().enumerate() {
        right(of(on, Evidence::CERTAIN));
        let fault = Fault {
            ty: 0,
            place,
            inside: inside.to_vec(),
            wrong: Wrong::Confidence,
        };
        assert_eq!(all(of(on, MORE)), [fault]);
    }
}

// All together.

#[test]
fn the_known_structures_have_no_fault() {
    for (name, library) in known::all() {
        assert_eq!(faults(&Tree::new(&library)), [], "{name}");
    }
}

#[test]
fn an_empty_library_has_no_fault() {
    assert_eq!(faults(&Tree::new(&Library::default())), []);
}

#[test]
fn faults_come_in_the_order_of_the_model() {
    let certain = sure(Evidence::CERTAIN + 1);
    let mut inner = ty("inner", vec![attr(What::Opaque)]);
    inner.evidence = certain;
    let field = Attr {
        repeat: Some(Repeat::ToEnd),
        evidence: certain,
        relation: Some(Relation {
            evidence: certain,
            ..Relation::worth(
                vec![len("nil", "nil"), Quantity::Count(expr("nul"))],
                expr("_"),
            )
        }),
        ..layered(
            choice(vec![literal(""), run(A, 2, Some(1)), choice(vec![])]),
            &[
                (Codec::Hex, Level::Tree),
                (BASE64, exact(&[(Knob::Upper, Some("nil"))])),
            ],
        )
    };
    let field = Attr {
        repeat: Some(Repeat::Many { min: 0 }),
        ..field
    };
    let root = Type {
        instances: vec![read("late", None, attr(What::Opaque))],
        types: vec![inner],
        ..ty("t", vec![u4(), field, choice(vec![])])
    };
    let mut library = Library::alone(root);
    library.roots.push(ty("next", vec![attr(What::Opaque)]));
    library.imports.push(Vec::new());
    let tree = Tree::new(&library);
    let found = faults(&tree);
    let shown: Vec<String> = found
        .iter()
        .map(|one| {
            let place = one.place.map_or("-".into(), |place| format!("{place:?}"));
            let inside: Vec<String> = one.inside.iter().map(|step| format!("{step:?}")).collect();
            format!("{} {place} {} {:?}", one.ty, inside.join("/"), one.wrong)
        })
        .collect();
    let expected = [
        "0 Seq(1) Relation NotWhole",
        "0 Seq(1) Relation/Measured(0) NoField(\"nil\")",
        "0 Seq(1) Relation/Measured(1) NoField(\"nul\")",
        "0 Seq(1) Relation Underscore",
        "0 Seq(1) Relation Confidence",
        "0 Seq(1) Layer(0) NoExtent",
        "0 Seq(1) Layer(0) NoTree",
        "0 Seq(1) Layer(1)/Setting(0) ForeignSetting(Upper)",
        "0 Seq(1) Layer(1)/Setting(0) NoField(\"nil\")",
        "0 Seq(1)  Confidence",
        "0 Seq(1) Alternative(1) NeverReached",
        "0 Seq(1) Alternative(1) RunBounds",
        "0 Seq(1) Alternative(2) NeverReached",
        "0 Seq(1) Alternative(2) NoAlternative",
        "0 Seq(2)  NoAlternative",
        "0 Instance(0)  NoExtent",
        "1 -  Confidence",
        "1 Seq(0)  NoExtent",
        "2 Seq(0)  NoExtent",
    ];
    assert_eq!(shown, expected);
    assert_eq!(faults(&tree), found);
}

// What nests.

/// Works on far less stack than a call for each level would take.
fn on_a_small_stack(root: Type) -> Vec<Fault> {
    let library = Library::alone(root);
    let tree = Tree::new(&library);
    on_a_stack_of(128 << 10, || faults(&tree))
}

#[test]
fn text_too_deep_is_a_fault_and_not_a_crash() {
    // Each way text holds text, alone and then one in the other.
    for kinds in [[0, 0, 0], [1, 1, 1], [2, 2, 2], [0, 1, 2]] {
        let held = |deep: usize| {
            let mut one = attr(What::Opaque);
            for at in 0..deep {
                one = match kinds[at % 3] {
                    0 => ahead(one),
                    1 => not(one),
                    _ => choice(vec![one]),
                };
            }
            on_a_small_stack(ty("t", vec![one]))
        };
        // As deep as is kept: looked at to its end.
        let found = held(MAX_TEXT_DEPTH);
        assert_eq!((found.len(), &found[0].wrong), (1, &Wrong::NoExtent));
        assert_eq!(found[0].inside.len(), MAX_TEXT_DEPTH);
        for deep in [MAX_TEXT_DEPTH + 1, 2_000] {
            let found = held(deep);
            assert_eq!((found.len(), &found[0].wrong), (1, &Wrong::TooDeep));
            assert_eq!(found[0].inside.len(), MAX_TEXT_DEPTH);
        }
    }
}

#[test]
fn a_switch_in_a_case_of_a_switch_is_too_deep() {
    let switch = |case| {
        What::Switch(Switch {
            on: expr("1"),
            cases: vec![(None, case)],
        })
    };
    let one = |case| vec![sized("4", switch(case))];
    fine(one(number("u1")));
    let mut deep = switch(What::Opaque);
    for _ in 0..2_000 {
        deep = switch(deep);
    }
    let found = on_a_small_stack(ty("t", one(deep)));
    let fault = |one: &Fault| (one.inside.clone(), one.wrong.clone());
    assert_eq!(found.len(), 1);
    assert_eq!(fault(&found[0]), (vec![Step::Case(0)], Wrong::TooDeep));
}

#[test]
fn an_expression_too_deep_is_a_fault_wherever_it_stands() {
    let nested = |deep: usize| {
        let down = |expr, _| Expr::Unary(UnOp::Neg, Box::new(expr));
        (1..deep).fold(Expr::Int(1), down)
    };
    let most = || nested(MAX_DEPTH);
    let past = || nested(MAX_DEPTH + 1);
    fine(vec![Attr {
        cond: Some(most()),
        ..u4()
    }]);
    let setting = |value| {
        let mut one = over(Codec::Zlib, exact(&[(Knob::Effort, Some("1"))])).remove(0);
        let Level::Exact(settings) = &mut one.layers[0].level else {
            unreachable!()
        };
        settings[0].value = Some(value);
        one
    };
    let valid = |valid| Attr {
        valid: Some(valid),
        ..u4()
    };
    let process = |process| Attr {
        process: Some(process),
        ..bytes("a")
    };
    let measured = |quantity| n(quantity);
    let custom = Process::Custom {
        name: "p".into(),
        args: vec![past()],
    };
    let field = || expr("data");
    let args = vec![past()];
    let path = vec!["t".to_string()];
    let hash = Hash::of(b"none");
    let deep = Expr::Binary(BinOp::Add, Box::new(expr("1")), Box::new(nested(20_000)));
    let ends = Region::between;
    for one in [
        Attr {
            cond: Some(past()),
            ..u4()
        },
        Attr {
            cond: Some(deep),
            ..u4()
        },
        Attr {
            parent: Some(past()),
            ..u4()
        },
        Attr {
            extent: extent(Size::Bytes(past())),
            ..attr(What::Bytes)
        },
        repeated(Repeat::Times(past()), u4()),
        repeated(Repeat::Until(past()), u4()),
        process(Process::Xor(past())),
        process(Process::Rol(past())),
        process(Process::Ror(past())),
        process(custom),
        valid(Valid {
            eq: Some(past()),
            ..Valid::default()
        }),
        valid(Valid {
            min: Some(past()),
            ..Valid::default()
        }),
        valid(Valid {
            max: Some(past()),
            ..Valid::default()
        }),
        valid(Valid {
            expr: Some(past()),
            ..Valid::default()
        }),
        valid(Valid {
            any_of: vec![past()],
            ..Valid::default()
        }),
        measured(Quantity::Len(ends(past(), field()))),
        measured(Quantity::Len(ends(field(), past()))),
        measured(Quantity::Count(past())),
        measured(Quantity::Offset(past())),
        related(
            u4(),
            Relation {
                value: past(),
                ..Relation::is(len("data", "data"))
            },
        ),
        related(
            u4(),
            Relation {
                cond: Some(past()),
                ..Relation::is(len("data", "data"))
            },
        ),
        setting(past()),
        attr(What::User {
            path,
            args: args.clone(),
        }),
        attr(What::Composite {
            hash,
            args,
            types: vec![],
        }),
        attr(What::Switch(Switch {
            on: past(),
            cases: vec![],
        })),
        attr(What::Switch(Switch {
            on: expr("1"),
            cases: vec![(Some(past()), number("u1"))],
        })),
    ] {
        // Nothing else is said of the library.
        wrong(vec![one, attr(What::Opaque)], &[], Wrong::TooDeep);
    }
    // Beside the fields.
    let endian = |on, key| {
        let cases = vec![(Some(key), Order::Big)];
        Some(Endian::Switch(Switch { on, cases }))
    };
    for endian in [endian(past(), expr("1")), endian(expr("1"), past())] {
        let root = Type {
            endian,
            ..ty("t", vec![])
        };
        wrong_in(0, root, Place::Endian, &[], Wrong::TooDeep);
    }
    let bodies = [
        InstanceBody::Value {
            value: past(),
            enum_name: None,
            cond: None,
            evidence: None,
        },
        InstanceBody::Value {
            value: expr("1"),
            enum_name: None,
            cond: Some(past()),
            evidence: None,
        },
        InstanceBody::Read {
            pos: Some(past()),
            io: None,
            attr: Box::new(u4()),
        },
        InstanceBody::Read {
            pos: None,
            io: Some(past()),
            attr: Box::new(u4()),
        },
    ];
    for body in bodies {
        let id = "i".into();
        let root = Type {
            instances: vec![Instance { id, body }],
            ..ty("t", vec![])
        };
        wrong_in(0, root, Place::Instance(0), &[], Wrong::TooDeep);
    }
}

#[test]
fn a_long_chain_of_types_is_checked_without_recursion() {
    const LONG: usize = 3_000;
    let types = (0..LONG).map(|at| {
        let next = match at + 1 < LONG {
            true => attr(user(&format!("t{}", at + 1))),
            false => literal(""),
        };
        ty(&format!("t{at}"), vec![next])
    });
    // It is known from one end to the other that they take no byte.
    let root = with(types.collect(), ty("t", vec![many(0, attr(user("t0")))]));
    let found = on_a_small_stack(root);
    assert_eq!((found.len(), &found[0].wrong), (1, &Wrong::NeverMoves));
}

#[test]
fn an_element_of_an_element_is_not_followed() {
    let of = |quantity| all(ty("t", vec![n(quantity), twice(bytes("data"))]));
    assert_eq!(of(Quantity::Offset(expr("data[0]"))), []);
    assert_eq!(of(len("data[0]", "data[1]")), []);
    // A second index picks nothing a type names: it is not taken for the
    // first, nor dropped.
    let not_followed = only(0, MEASURED, Wrong::NotFollowed);
    assert_eq!(of(Quantity::Offset(expr("data[0][1]"))), not_followed);
    assert_eq!(of(Quantity::Count(expr("data[0][1]"))), not_followed);
    assert_eq!(of(len("data[0][1]", "data[1]")), not_followed);
    assert_eq!(of(len("data[0]", "data[1][0]")), not_followed);
}

#[test]
fn one_element_written_in_two_ways_is_not_a_region_backwards() {
    let of = |first, last| {
        let seq = vec![n(len(first, last)), twice(bytes("a")), bytes("b")];
        all(ty("t", seq))
    };
    // An index that needs nothing of the file is worked out: the two name
    // one element, which does not come after itself.
    assert_eq!(of("a[1]", "a[2 - 1]"), []);
    assert_eq!(of("a[0 + 1]", "a[1]"), []);
    assert_eq!(of("a[0]", "a[2 - 1]"), []);
    let backwards = only(0, MEASURED, Wrong::Backwards);
    assert_eq!(of("a[2 - 1]", "a[0]"), backwards);
}

#[test]
fn a_name_of_the_language_after_the_root_or_the_parent_is_no_field() {
    // `inner` is read by the first type, which is the root too.
    let of = |value: &str| {
        let inner = ty("inner", vec![n_worth(value), bytes("data")]);
        with(
            vec![inner],
            ty("t", vec![bytes("head"), attr(user("inner"))]),
        )
    };
    for value in [
        "_[0] + _root._io.size",
        "_[0] + _parent._io.size",
        "_root._io.size - _parent._io.pos",
        "_parent.head.size + _[0]",
    ] {
        assert_eq!(all(of(value)), [], "{value}");
    }
    // A name that could be a field is looked up there.
    for (value, name) in [
        ("_[0] + _root.io.size", "io"),
        ("_[0] + _parent.io.size", "io"),
        ("_parent.data.size + _[0]", "data"),
    ] {
        let expected = only(1, VALUE, no_field(name));
        assert_eq!(all(of(value)), expected, "{value}");
    }
}

#[test]
fn types_that_read_each_other_are_read_until_nothing_more_is_found() {
    // `a` reads `b` or nothing, and `b` looks at an `a` ahead: each always
    // reads, and neither moves forward. Whichever comes first, one of the
    // two is known of it only once the other is read: it is read again.
    let a = || {
        let maybe = when("true", attr(user("b")));
        ty("a", vec![choice(vec![maybe, literal("")])])
    };
    let b = || ty("b", vec![ahead(attr(user("a")))]);
    for types in [vec![a(), b()], vec![b(), a()]] {
        let of = |first: Attr| {
            let root = with(types.clone(), ty("t", vec![first]));
            in_time(move || all(root))
        };
        for name in ["a", "b"] {
            let to_end = repeated(Repeat::ToEnd, attr(user(name)));
            assert_eq!(of(to_end), only(0, &[], Wrong::NeverMoves), "{name}");
            let never_reached = only(0, &[Step::Alternative(1)], Wrong::NeverReached);
            let before = choice(vec![attr(user(name)), literal("z")]);
            assert_eq!(of(before), never_reached, "{name}");
            // So many times is so many times, and an alternative after one
            // that requires a byte is reached.
            assert_eq!(of(twice(attr(user(name)))), [], "{name}");
            assert_eq!(
                of(choice(vec![literal("z"), attr(user(name))])),
                [],
                "{name}"
            );
        }
    }
}
