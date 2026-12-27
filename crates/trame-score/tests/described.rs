//! The count of a description is the lengths of a prefix code: each thing
//! that changes what a description reads pays for its alternatives.

use trame_core::expr::Expr;
use trame_core::model::{Attr, Endian, Enum, Library, Number, Type, Valid, What};
use trame_core::prim::{Kind, Order, Prim};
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

#[track_caller]
fn close(one: f64, other: f64) {
    assert!((one - other).abs() < 1e-9, "{one} and {other}");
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

/// The byte order, the bit order and the encoding of a type change how the
/// fields that give none are read, and are paid then: what nothing takes
/// changes nothing.
#[test]
fn what_a_type_says_of_all_its_fields_is_paid_when_a_field_takes_it() {
    let text = |encoding: Option<&str>| What::Str {
        encoding: encoding.map(String::from),
        zero_ended: false,
    };
    let bits = |order| What::Bits { width: 12, order };
    let short = What::Number(Number::Default {
        kind: Kind::Unsigned,
        bytes: 2,
    });
    let with = |what: What, change: &dyn Fn(&mut Type)| {
        let mut library = of(vec![named("n", what)]);
        change(&mut library.roots[0]);
        description_bits(&library)
    };
    let orders = [Order::Little, Order::Big];
    for order in orders {
        let said = |ty: &mut Type| {
            ty.endian = Some(Endian::Fixed(order));
            ty.bit_endian = Some(order);
            ty.encoding = Some("UTF-8".into());
        };
        // Fields that say it themselves: nothing more is told of the type.
        for what in [
            number("u2le"),
            number("u1"),
            bits(Some(order)),
            text(Some("UTF-8")),
        ] {
            assert_eq!(with(what.clone(), &said), with(what, &|_| {}));
        }
        // One of three, the other order and one that a value chooses with
        // it: a number of a kind among three and of two bytes, where one
        // of the language is one among all.
        let of_two = with(number("u2le"), &said) - (Prim::ALL.len() as f64).log2();
        close(
            with(short.clone(), &said),
            of_two + 3f64.log2() + 3.0 + 3f64.log2(),
        );
        // One of two, which a field that gives none takes: big, when no
        // type says one.
        close(with(bits(None), &said), with(bits(Some(order)), &said));
        close(with(bits(None), &|_| {}), with(bits(None), &said));
    }
    // An encoding: that there is one, its length and its letters.
    let encoded = with(text(None), &|ty| ty.encoding = Some("UTF-8".into()));
    close(encoded, with(text(None), &|_| {}) + 5.0 + 40.0);
    // How many types count is paid. Two types, less one: three bits. The
    // first: its four lists, and a field that is a type among two, with no
    // argument and ten things that it has not. The second: four empty
    // lists.
    let source = "meta: {id: t}\nseq:\n  - {id: a, type: sub}\ntypes:\n  sub:\n    seq: []\n";
    let first = 6.0 + (11f64.log2() + 1.0 + 1.0 + 10.0);
    close(description_bits(&library(source)), 3.0 + first + 4.0);
}

/// Descriptions that read other files, and that a count that leaves out what
/// a use finds gives the same bits: which enum a `valid` names, what a type
/// takes from the types around it, and what a name after a dot is of.
#[test]
fn what_a_use_finds_is_told() {
    let enums = |values: [i128; 2], name: &str| {
        library(&format!(
            "meta: {{id: t}}\nseq:\n  - {{id: a, type: u1, enum: one, valid: {{in-enum: true}}}}\n  - {{id: b, type: u1, enum: {name}, valid: {{in-enum: true}}}}\nenums: {{one: {{{}: x}}, two: {{{}: x}}}}\n",
            values[0], values[1]
        ))
    };
    // The enum of the second is that of the first, or a new one: a bit, and
    // then its values.
    let same = description_bits(&enums([1, 2], "one"));
    close(description_bits(&enums([1, 2], "two")), same + 3.0 + 4.0);
    // Another value of one digit more: two bits.
    close(
        description_bits(&enums([1, 5], "two")),
        description_bits(&enums([1, 2], "two")) + 2.0,
    );
    // Whatever takes a byte order says which one it ends up with: the same
    // type in one that says an order, and in another.
    let nested = |order: &str, inside: &str| {
        let ty = "sub: {seq: [{id: n, type: u2}]}";
        let (above, around) = match inside {
            "" => (format!("  {ty}"), String::new()),
            _ => (String::new(), format!(", types: {{{ty}}}")),
        };
        library(&format!(
            "meta: {{id: t, endian: le}}\nseq:\n  - {{id: a, type: {inside}sub}}\n  - {{id: b, type: u2}}\ntypes:\n  out: {{meta: {{endian: {order}}}{around}}}\n{above}\n"
        ))
    };
    let [below, le, be] = [("be", ""), ("le", "out::"), ("be", "out::")]
        .map(|(order, inside)| description_bits(&nested(order, inside)));
    // Each of the three pays it: where the type stands costs nothing.
    assert!(below == le && le == be, "{below} {le} {be}");
    // A field that has the name of something that every stream has is told
    // apart from it: the language gives the name, and which field has it
    // too.
    let sized = |field: &str, name: &str| {
        library(&format!(
            "meta: {{id: t}}\nseq:\n  - {{id: {field}, type: u1}}\n  - {{id: n, type: u1, valid: {{eq: _io.{name}}}}}\n"
        ))
    };
    let plain = description_bits(&sized("a", "size"));
    // How many fields have it, less one, and which one of two.
    close(description_bits(&sized("size", "size")), plain + 1.0 + 1.0);
    close(description_bits(&sized("pos", "size")), plain);
}

/// Every enum of many that a `valid` may name: they share one, beside the
/// field that names none.
#[test]
fn the_enums_that_a_field_may_name_share_one() {
    let count = 200;
    let named_by = |last: &str| {
        let mut source = String::from("meta: {id: t}\nseq:\n");
        for at in 0..count {
            source.push_str(&format!(
                "  - {{id: f{at}, type: u1, enum: e{at}, valid: {{in-enum: true}}}}\n"
            ));
        }
        source.push_str(&format!("  - {{id: last, type: u1{last}}}\nenums:\n"));
        for at in 0..count {
            source.push_str(&format!("  e{at}: {{{at}: x}}\n"));
        }
        library(&source)
    };
    let without = named_by("");
    let each = (0..count).map(|at| named_by(&format!(", enum: e{at}, valid: {{in-enum: true}}")));
    let all = ways(&without, each);
    assert!(all <= 1.0 && all > 0.01, "{all}");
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
