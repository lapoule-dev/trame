//! Descriptions that only the model can say: composites, and texts within
//! files that are none.

use trame_core::model::{Endian, Library, Text, Type, What, known};
use trame_core::plan::ByteSet;
use trame_core::prim::Order;
use trame_testing::model::{literal, named, number, sized, ty};

#[path = "../../../trame-core/tests/composite_json/mod.rs"]
mod composite_json;

/// A composite that is given two types, one of them a composite that is given
/// one of the user of both.
fn pairs() -> Library {
    let given = |hash, types| What::Composite {
        hash,
        args: Vec::new(),
        types,
    };
    let param = |id, name: &str| named(id, What::TypeParam(name.into()));
    let of = |id, params: &[&str], seq| Type {
        type_params: params.iter().map(|name| name.to_string()).collect(),
        endian: Some(Endian::Fixed(Order::Big)),
        ..ty(id, seq)
    };
    let mut all = Library::alone(Type::default());
    let one = all.define(of("one", &["of"], vec![param("is", "of")]));
    let both = vec![param("first", "a"), param("second", "b")];
    let both = all.define(of("both", &["a", "b"], both));
    let mine = What::User {
        path: vec!["mine".into()],
        args: Vec::new(),
    };
    let small = given(both, vec![number("u1"), number("u2be")]);
    let great = given(both, vec![given(one, vec![mine.clone()]), mine]);
    all.roots[0] = Type {
        types: vec![ty("mine", vec![named("long", number("u4be"))])],
        ..of(
            "pairs",
            &[],
            vec![named("small", small), named("great", great)],
        )
    };
    all
}

/// A composite that is given one type or another by a text, which may be in no
/// encoding: what is read in it is there then, and of which type is not known.
fn chosen() -> Library {
    let mut all = trame_testing::lowering::library(
        "{meta: {id: t, encoding: ASCII}, seq: [{id: n, type: u1}, {id: s, type: str, size: 1}, \
         {id: x, type: {switch-on: s, cases: {'\"a\"': g, _: h}}}], \
         types: {g: {seq: [{id: v, type: u1}]}, \
         h: {seq: [{id: v, type: u1}, {id: y, type: u1, if: v == 77}, {id: o, type: i}]}, \
         i: {seq: [{id: w, type: u1}, {id: z, type: u1, if: w == 77}]}}}",
    );
    let one = all.define(Type {
        type_params: vec!["of".into()],
        ..ty("one", vec![named("is", What::TypeParam("of".into()))])
    });
    let What::Switch(choice) = &mut all.roots[0].seq[2].what else {
        panic!("a choice");
    };
    for (_, what) in &mut choice.cases {
        let types = vec![what.clone()];
        *what = What::Composite {
            hash: one,
            args: Vec::new(),
            types,
        };
    }
    all
}

/// A description that only the model can say.
pub fn library(name: &str) -> Library {
    // A text after its length, then digits with no length before others.
    let holding = |mut all: Library| {
        let text = std::mem::take(&mut all.roots[0]);
        let text = What::Composite {
            hash: all.define(text),
            args: Vec::new(),
            types: Vec::new(),
        };
        let digits = What::Text(Text::Run {
            set: ByteSet::of(b"0123456789"),
            min: 1,
            max: None,
        });
        let seq = vec![
            named("long", number("u2be")),
            sized(named("body", text), "long"),
            named("count", digits),
            literal(";"),
            named("after", number("u1")),
        ];
        all.roots[0] = Type {
            endian: Some(Endian::Fixed(Order::Big)),
            ..ty("holder", seq)
        };
        all
    };
    match name {
        "names" => known::names(),
        "lists" => known::lists(),
        "records" => known::records(),
        "pairs" => pairs(),
        "chosen" => chosen(),
        "only json" => known::json(),
        "json" => holding(known::json()),
        "json of composites" => holding(composite_json::json_with_a_composite()),
        "yaml" => holding(known::yaml()),
        "lines" => holding(known::lines()),
        _ => panic!("{name}"),
    }
}
