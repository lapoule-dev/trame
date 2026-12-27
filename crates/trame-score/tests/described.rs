//! The count of a description is the lengths of a prefix code: each thing
//! that changes what a description reads pays for its alternatives.

use trame_core::expr::Expr;
use trame_core::model::{Attr, Enum, Library, Valid, What};
use trame_core::prim::Order;
use trame_score::{description_bits, null};
use trame_testing::lowering::library;
use trame_testing::model::{literal, named, number, ty};

/// A description of one type with these fields.
fn of(fields: Vec<Attr>) -> Library {
    Library::alone(ty("t", fields))
}

/// The sum of `2^-(bits - bits of the description that does not say it)`
/// over the ways of saying one thing.
fn ways(without: &Library, with: impl Iterator<Item = Library>) -> f64 {
    let base = description_bits(without);
    with.map(|one| (base - description_bits(&one)).exp2()).sum()
}

/// A number with a `valid`.
fn checked(valid: Valid) -> Attr {
    Attr {
        valid: Some(valid),
        ..named("n", number("u2le"))
    }
}

#[test]
fn each_way_of_saying_one_thing_pays_for_the_others() {
    let plain = of(vec![named("n", number("u2le"))]);
    // The value of an equality, of a bound, of a list: every whole number
    // of 14 bits, of either sign.
    let numbers = || (-16384..=16384i128).map(Expr::Int);
    let forms: [fn(Expr) -> Valid; 4] = [
        |eq| Valid {
            eq: Some(eq),
            ..Valid::default()
        },
        |min| Valid {
            min: Some(min),
            ..Valid::default()
        },
        |max| Valid {
            max: Some(max),
            ..Valid::default()
        },
        |one| Valid {
            any_of: vec![one],
            ..Valid::default()
        },
    ];
    for form in forms {
        let all = ways(
            &plain,
            numbers().map(|value| of(vec![checked(form(value))])),
        );
        assert!(all <= 1.0, "{all}");
    }
    // The four forms at once, for the same value: they share one too.
    let all: f64 = forms
        .iter()
        .map(|form| {
            ways(
                &plain,
                numbers().map(|value| of(vec![checked(form(value))])),
            )
        })
        .sum();
    assert!(all <= 1.0, "{all}");
    // The bytes of a constant: every constant of one byte and of two,
    // beside the same field as bytes of which nothing is said.
    let constants = (0..=u16::MAX).map(|bytes| What::Magic(bytes.to_be_bytes().to_vec()));
    let shorter = (0..=u8::MAX).map(|byte| What::Magic(vec![byte]));
    let all = ways(
        &of(vec![named("magic", What::Bytes)]),
        constants
            .chain(shorter)
            .map(|what| of(vec![named("magic", what)])),
    );
    assert!(all <= 1.0, "{all}");
    // Every number of the language, for one field.
    let prims = trame_core::prim::Prim::ALL.iter();
    let all = ways(
        &of(vec![named("n", What::Bytes)]),
        prims.map(|prim| of(vec![named("n", number(prim.name()))])),
    );
    assert!(all <= 1.0, "{all}");
}

#[test]
fn what_a_type_says_of_all_its_fields_is_paid() {
    // The byte order, the bit order and the encoding of a type change how
    // its fields are read, and whether a type that is not found is bytes
    // changes what is read.
    let plain = of(vec![checked(Valid {
        eq: Some(Expr::Int(0x1234)),
        ..Valid::default()
    })]);
    let with = |change: fn(&mut Library)| {
        let mut changed = plain.clone();
        change(&mut changed);
        changed
    };
    let orders = [Order::Little, Order::Big].map(|order| {
        let mut changed = plain.clone();
        changed.roots[0].endian = Some(trame_core::model::Endian::Fixed(order));
        changed
    });
    assert!(ways(&plain, orders.into_iter()) <= 1.0);
    let bit_orders = [Order::Little, Order::Big].map(|order| {
        let mut changed = plain.clone();
        changed.roots[0].bit_endian = Some(order);
        changed
    });
    assert!(ways(&plain, bit_orders.into_iter()) <= 1.0);
    let encoded = with(|library| library.roots[0].encoding = Some("UTF-8".into()));
    assert_eq!(
        description_bits(&encoded),
        description_bits(&plain) + 5.0 + 40.0
    );
    // How many types count is paid. Two types, less one: three bits. The
    // first: what it says of its fields, its four lists, and a field that
    // is a type among two, with no argument and ten things that it has
    // not. The second: what it says of its fields and four empty lists.
    let source = "meta: {id: t}\nseq:\n  - {id: a, type: sub}\ntypes:\n  sub:\n    seq: []\n";
    let first = 4.0 + 6.0 + (11f64.log2() + 1.0 + 1.0 + 10.0);
    let by_the_table = 3.0 + first + (4.0 + 4.0);
    assert!((description_bits(&library(source)) - by_the_table).abs() < 1e-9);
}

#[test]
fn the_values_of_an_enum_are_paid_once_something_names_them() {
    let kinds = |values: Vec<i128>| Enum {
        id: "kind".into(),
        values: values
            .into_iter()
            .map(|value| (value, format!("v{value}")))
            .collect(),
    };
    let described = |values: Vec<i128>, in_enum: bool| {
        let field = Attr {
            enum_name: Some(vec!["kind".into()]),
            valid: in_enum.then(|| Valid {
                in_enum: true,
                ..Valid::default()
            }),
            ..named("n", number("u2le"))
        };
        let mut library = of(vec![field]);
        library.roots[0].enums.push(kinds(values));
        library
    };
    // An enum that only names values says nothing of the bytes.
    assert_eq!(
        description_bits(&described(vec![1, 2], false)),
        description_bits(&described(vec![7], false))
    );
    // Once a `valid` is `in-enum`, its values are what is allowed: every
    // enum of one value shares one, beside the enum that has none.
    let none = described(Vec::new(), true);
    let all = ways(&none, (0..=65535).map(|value| described(vec![value], true)));
    assert!(all <= 1.0, "{all}");
    // And so does a label in an expression.
    let labelled = |value: i128| {
        let label = Expr::EnumLit {
            path: vec!["kind".into()],
            label: format!("v{value}"),
        };
        let mut library = of(vec![checked(Valid {
            eq: Some(label),
            ..Valid::default()
        })]);
        library.roots[0].enums.push(kinds(vec![value]));
        library
    };
    let bits: Vec<f64> = [1, 300, 70000]
        .map(|value| description_bits(&labelled(value)))
        .to_vec();
    assert!(bits[0] < bits[1] && bits[1] < bits[2], "{bits:?}");
}

#[test]
fn a_name_that_is_no_field_pays_its_letters() {
    let close = |one: f64, other: f64| assert!((one - other).abs() < 1e-9, "{one} and {other}");
    let named_by = |member: &str| {
        let source = format!(
            "meta: {{id: t}}\nseq:\n  - {{id: a, size: 2}}\n  - {{id: n, type: u1, valid: {{eq: a.{member}}}}}\n"
        );
        description_bits(&library(&source))
    };
    // The names that the language gives are one of sixteen, whatever
    // their letters.
    close(named_by("length"), named_by("size"));
    // A name that is neither a field nor one of them: its length and its
    // letters.
    close(named_by("abcdefgh"), named_by("abcd") + 32.0 + 2.0);
    assert!(named_by("abcd") > named_by("size") + 30.0);
    // The type of a cast: a number of the language is one of them, and
    // another name pays its letters.
    let cast = |ty: &str| {
        let source = format!(
            "meta: {{id: t}}\nseq:\n  - {{id: a, type: u1}}\n  - {{id: n, type: u1, valid: {{eq: 'a.as<{ty}>'}}}}\n"
        );
        description_bits(&library(&source))
    };
    close(cast("u2le"), cast("u1"));
    close(cast("abcdefgh"), cast("abcd") + 32.0 + 2.0);
}

#[test]
fn the_descriptions_of_one_field_share_one() {
    // Every description of one type and one field that is a constant of
    // one byte or of two, a number with an equality of 14 bits, or bits of
    // a width: 98 000 descriptions that all read differently.
    let constants = (0..=u16::MAX).map(|bytes| What::Magic(bytes.to_be_bytes().to_vec()));
    let shorter = (0..=u8::MAX).map(|byte| What::Magic(vec![byte]));
    let bits = (1..=64).map(|width| What::Bits { width, order: None });
    let fields = constants
        .chain(shorter)
        .chain(bits)
        .map(|what| named("f", what));
    let equal = (-16384..=16384i128).map(|value| {
        checked(Valid {
            eq: Some(Expr::Int(value)),
            ..Valid::default()
        })
    });
    let all: f64 = fields
        .chain(equal)
        .map(|field| (-description_bits(&of(vec![field]))).exp2())
        .sum();
    assert!(all <= 1.0 && all > 0.0, "{all}");
    // The null is one of the shortest.
    assert!(description_bits(&null()) < description_bits(&of(vec![named("m", literal("A"))])));
}
