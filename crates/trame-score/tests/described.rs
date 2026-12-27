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

/// The bits of a whole number.
fn whole(number: u128) -> f64 {
    f64::from(2 * (number + 1).ilog2() + 1)
}

/// The bits of a constant of an expression: the node, the number and its
/// sign.
fn constant(value: i128) -> f64 {
    4.0 + whole(value.unsigned_abs()) + 1.0
}

/// What the whole numbers of `m` bits share, of either sign: those from
/// `2^j - 1` to `2^(j+1) - 2` share `2^-(j+1)`, and the zero has no sign.
fn numbers(m: i32) -> (std::ops::RangeInclusive<i128>, f64) {
    let most = (1i128 << m) - 2;
    (-most..=most, 0.75 - 0.5f64.powi(m))
}

/// The ways of saying one thing share what the count leaves to them, and
/// not a bit more: a sum that is twice as much is a bit that is not paid.
#[test]
fn each_way_of_saying_one_thing_pays_for_the_others() {
    let plain = of(vec![named("n", number("u2le"))]);
    let (values, share) = numbers(14);
    // The value of an equality, of a bound, of a list. A `valid` is six
    // things that it may say, the node of a constant is one of sixteen, and
    // a list of one value pays its length.
    type Form = fn(Expr) -> Valid;
    let forms: [(Form, f64); 4] = [
        (
            |eq| Valid {
                eq: Some(eq),
                ..Valid::default()
            },
            10.0,
        ),
        (
            |min| Valid {
                min: Some(min),
                ..Valid::default()
            },
            10.0,
        ),
        (
            |max| Valid {
                max: Some(max),
                ..Valid::default()
            },
            10.0,
        ),
        (
            |one| Valid {
                any_of: vec![one],
                ..Valid::default()
            },
            12.0,
        ),
    ];
    for (form, before) in forms {
        let said = values
            .clone()
            .map(|value| of(vec![checked(form(Expr::Int(value)))]));
        close(ways(&plain, said) * f64::exp2(before), share);
    }
    // The bytes of a constant: every constant of one byte and of two, whose
    // lengths take three bits, beside the same field as bytes of which
    // nothing is said, whose length takes none.
    let constants = (0..=u16::MAX).map(|bytes| What::Magic(bytes.to_be_bytes().to_vec()));
    let shorter = (0..=u8::MAX).map(|byte| What::Magic(vec![byte]));
    let bytes = of(vec![named("n", What::Bytes)]);
    let said = constants.chain(shorter);
    close(
        ways(&bytes, said.map(|what| of(vec![named("n", what)]))),
        0.25,
    );
    // Every number of the language, for one field: half, the other half
    // being the numbers that take the order of their type.
    let prims = Prim::ALL.iter();
    let said = prims.map(|prim| of(vec![named("n", number(prim.name()))]));
    close(ways(&bytes, said), 0.5);
}

/// What each thing that a field says costs, beside the same field without
/// it.
#[test]
fn each_thing_that_is_said_costs_what_the_table_gives() {
    let bits = |field: &str| {
        let text = format!(
            "meta: {{id: t}}\nseq:\n  - {{id: a, type: u1}}\n  - {{id: b, {field}}}\nenums: {{none: {{}}, one: {{3: x}}, two: {{3: x, -9: y}}}}\n"
        );
        description_bits(&library(&text))
    };
    let prim = 1.0 + (Prim::ALL.len() as f64).log2();
    // One of the names of the type, or of the five that every type has.
    let name = 4.0 + 7f64.log2();
    // A name of the language after a dot, the first time.
    let given = 4.0 + 2.0 + 4.0;
    let valid = 6.0;
    let cases = |cases: &str| format!("type: {{switch-on: a, cases: {{{cases}}}}}");
    let plain = "type: u1".to_string();
    let with = |said: &str| format!("type: u1, {said}");
    let compared: &[(String, String, f64)] = &[
        // A kind of repeat among four, and what it has.
        (with("repeat: eos"), plain.clone(), 2.0),
        (
            with("repeat: expr, repeat-expr: 3"),
            plain.clone(),
            2.0 + constant(3),
        ),
        (
            with("repeat: until, repeat-until: _io.eof"),
            plain.clone(),
            2.0 + name + given,
        ),
        // A name costs which one it is, whatever its letters.
        (with("if: a"), plain.clone(), name),
        (with("if: a"), with("if: 3"), name - constant(3)),
        (
            with("if: a == 3"),
            with("if: a"),
            4.0 + 18f64.log2() + constant(3),
        ),
        (with("if: -a"), with("if: a"), 4.0 + 3f64.log2()),
        // How many cases there are, then each: a key that may be absent
        // and what is read.
        (
            cases("3: u1"),
            plain.clone(),
            3.0 + name + 1.0 + constant(3) + 11f64.log2() + prim - prim,
        ),
        (
            cases("3: u1, 4: u1"),
            cases("3: u1"),
            1.0 + constant(4) + 11f64.log2() + prim,
        ),
        (
            cases("3: u1, 4: u1, _: u1"),
            cases("3: u1, 4: u1"),
            2.0 + 1.0 + 11f64.log2() + prim,
        ),
        // Each form of `valid`.
        (with("valid: {eq: 3}"), plain.clone(), valid + constant(3)),
        (with("valid: {min: 3}"), plain.clone(), valid + constant(3)),
        (
            with("valid: {max: -3}"),
            plain.clone(),
            valid + constant(-3),
        ),
        (
            with("valid: {min: 3, max: 9}"),
            plain.clone(),
            valid + constant(3) + constant(9),
        ),
        (
            with("valid: {any-of: [3, 9]}"),
            plain.clone(),
            valid + 2.0 + constant(3) + constant(9),
        ),
        (
            with("valid: {expr: _ > 3}"),
            plain.clone(),
            valid + 4.0 + 18f64.log2() + name + constant(3),
        ),
        (with("enum: one"), plain.clone(), 0.0),
        // The values of an enum: how many, and each with its sign.
        (
            with("enum: none, valid: {in-enum: true}"),
            plain.clone(),
            valid + whole(0),
        ),
        (
            with("enum: one, valid: {in-enum: true}"),
            plain.clone(),
            valid + whole(1) + whole(3) + 1.0,
        ),
        (
            with("enum: two, valid: {in-enum: true}"),
            plain.clone(),
            valid + whole(2) + whole(3) + 1.0 + whole(9) + 1.0,
        ),
        // A size: what it is, how it is given, and neither a terminator nor
        // padding.
        ("size: 3".into(), "size-eos: true".into(), constant(3)),
        ("size: 3, terminator: 0".into(), "size: 3".into(), 8.0 + 3.0),
        ("size: 3, pad-right: 0".into(), "size: 3".into(), 8.0),
        (
            "terminator: 0".into(),
            "size-eos: true".into(),
            8.0 + 3.0 - 1.0 - 2.0,
        ),
        (
            "contents: [1, 2, 3]".into(),
            "contents: [1]".into(),
            2.0 + 16.0,
        ),
        ("type: b9".into(), "type: b1".into(), whole(9) - whole(1)),
    ];
    for (one, other, costs) in compared {
        let found = bits(one) - bits(other);
        assert!(
            (found - costs).abs() < 1e-9,
            "{one}, {other}: {found} and {costs}"
        );
    }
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

/// Every description of one type and one field that is a constant of one
/// byte or of two, a number with an equality of 14 bits, or bits of a
/// width: 98 000 descriptions that all read differently, and share what is
/// left to them.
#[test]
fn the_descriptions_of_one_field_share_one() {
    let constants = (0..=u16::MAX).map(|bytes| What::Magic(bytes.to_be_bytes().to_vec()));
    let shorter = (0..=u8::MAX).map(|byte| What::Magic(vec![byte]));
    let bits = (1..=64).map(|width| What::Bits { width, order: None });
    let fields = constants
        .chain(shorter)
        .chain(bits)
        .map(|what| named("f", what));
    let (values, share) = numbers(14);
    let equal = values.map(|value| {
        checked(Valid {
            eq: Some(Expr::Int(value)),
            ..Valid::default()
        })
    });
    let all: f64 = fields
        .chain(equal)
        .map(|field| (-description_bits(&of(vec![field]))).exp2())
        .sum();
    // One type, its four lists, of which one has one thing, and the field:
    // what it is, among eleven, and ten things that it has not.
    let before = whole(0) + 3.0 * whole(0) + whole(1) + 11f64.log2() + 10.0;
    // A width, that no order is given, and the one that is taken.
    let widths: f64 = (1..=64)
        .map(|width| (-(whole(width) + 1.0 + 1.0)).exp2())
        .sum();
    let equalities = share * f64::exp2(-10.0 - 1.0) / Prim::ALL.len() as f64;
    close(all * before.exp2(), 0.25 + widths + equalities);
    // The null is one of the shortest.
    assert!(description_bits(&null()) < description_bits(&of(vec![named("m", literal("A"))])));
}
