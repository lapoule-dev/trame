//! The grammar of expressions, form by form: what the compiler of Kaitai
//! Struct reads is read here as the same tree, and what it refuses is
//! refused.
//!
//! The user guide (section 6.1) says what each kind of literal is. Where it
//! is silent, what the compiler does with a form settles it: each was
//! looked up in its grammar. The expressions are written for this file.

use trame_core::expr::{Env, EvalError, Expr, MAX_DEPTH, Value, eval, parse, parse_stored};
use trame_core::lower::lower;
use trame_core::model::store::{MAX_TEXT_DEPTH, MAX_TYPE_DEPTH};
use trame_core::model::{Attr, Extent, Library, Number, Size, Text, Type, What};
use trame_core::prim::Prim;

/// Parses, prints in the storage form, and checks that both readers read
/// that form back as the same tree.
#[track_caller]
fn show(src: &str) -> String {
    let tree = parse(src).unwrap_or_else(|error| panic!("{src}: {error}"));
    let stored = tree.to_string();
    assert_eq!(parse_stored(&stored).as_ref(), Ok(&tree), "{src}: {stored}");
    assert_eq!(parse(&stored).as_ref(), Ok(&tree), "{src}: {stored}");
    stored
}

#[track_caller]
fn all(cases: &[(&str, &str)]) {
    for (src, stored) in cases {
        assert_eq!(show(src), *stored, "{src}");
    }
}

/// Each is refused, at this place.
#[track_caller]
fn refused(cases: &[(&str, usize)]) {
    for (src, pos) in cases {
        match parse(src) {
            Err(error) => assert_eq!(error.pos, *pos, "{src}: {error}"),
            Ok(tree) => panic!("{src} is read as {tree}"),
        }
    }
}

/// The largest integer.
const MOST: &str = "170141183460469231731687303715884105727";

#[test]
fn integers() {
    all(&[
        ("0", "0"),
        ("1_000_", "1000"),
        ("1__2", "12"),
        ("0XcAfE", "51966"),
        ("0x_1_F_", "31"),
        ("0B1_01", "5"),
        ("0O1_7", "15"),
        // An `e` that is a digit is no exponent.
        ("0xe", "14"),
        (MOST, MOST),
    ]);
    refused(&[
        // No zero stands before a number in base 10.
        ("007", 0),
        ("00", 0),
        ("0_1", 0),
        ("x + 08", 4),
        // A mark is followed by a digit of its base at least.
        ("0x", 0),
        ("0x_", 0),
        ("0b2", 0),
        ("0b12", 0),
        ("0o8", 0),
        ("0o_", 0),
        ("0xfg", 0),
        ("_1 2", 3),
        ("12ab", 0),
        // One more than the most.
        ("170141183460469231731687303715884105728", 0),
    ]);
}

#[test]
fn floats() {
    all(&[
        (".5", "0.5"),
        (".5e3", "500.0"),
        ("-.5", "-0.5"),
        ("n + .5 * .25", "(n + (0.5 * 0.25))"),
        ("[.5, 1.]", "[0.5, 1.0]"),
        ("5.", "5.0"),
        ("1. + 2", "(1.0 + 2)"),
        ("1. ? 2. : 3.", "(1.0 ? 2.0 : 3.0)"),
        ("1E2", "100.0"),
        ("1e+2", "100.0"),
        ("1.5E-2", "0.015"),
        // The zeros that no integer has.
        ("00.5", "0.5"),
        ("007e2", "700.0"),
        // The dot of a member, though an exponent could follow it.
        ("4.E2", "4.E2"),
        ("1._5", "1._5"),
        ("42.to_s", "42.to_s"),
        ("42. to_s", "42.to_s"),
        ("42 .to_s", "42.to_s"),
        ("1.5.to_i", "1.5.to_i"),
        (".5.to_i", "0.5.to_i"),
    ]);
    refused(&[
        // No underscore in a float.
        ("1_0.5", 4),
        ("1.5_0", 0),
        ("1_0e3", 0),
        ("1e", 0),
        ("1.5e+", 0),
        ("1e999", 0),
        (".", 0),
        (". 5", 0),
        // `or` is a member here, and nothing is left between it and `x`.
        ("1. or x", 6),
        // After a value a dot is that of a member.
        ("a .5", 3),
        ("a.5", 2),
        ("1..5", 3),
        ("(1).5", 4),
    ]);
}

#[test]
fn a_number_and_a_word_may_touch() {
    all(&[
        ("1or 2", "(1 or 2)"),
        ("1and 2", "(1 and 2)"),
        ("1e5or x", "(100000.0 or x)"),
        ("0xffor 1", "(255 or 1)"),
        ("(a)or(b)", "(a or b)"),
        ("a[0]and'b'", "(a[0] and \"b\")"),
        ("not(a)", "(not a)"),
        ("not-1", "(not -1)"),
        ("not.5", "(not 0.5)"),
    ]);
    refused(&[
        // The `a` is a digit of the number.
        ("0xFFand 1", 0),
        ("1order", 0),
        ("1 order", 2),
        ("1not", 0),
    ]);
}

#[test]
fn strings_side_by_side_are_one() {
    all(&[
        (r#""a" "b""#, r#""ab""#),
        (r#""a""b""#, r#""ab""#),
        (r#"'a'"b"'c'"#, r#""abc""#),
        ("'a'\n  'b'", r#""ab""#),
        (r#""" ''"#, r#""""#),
        (r#""a" "b".length"#, r#""ab".length"#),
        (r#"["a" "b", "c"]"#, r#"["ab", "c"]"#),
        (r#"s == "a" 'b' + "c""#, r#"(s == ("ab" + "c"))"#),
        // An escape ends with its string.
        (r#""\1" "2""#, r#""\u00012""#),
    ]);
    refused(&[
        (r#""a" b"#, 4),
        (r#""a" 1"#, 4),
        (r#"a "b""#, 2),
        // A string with values inside it stands alone.
        (r#"f"a" "b""#, 5),
        (r#""a" f"b""#, 4),
        (r#"f"a" f"b""#, 5),
        ("'a' 'b", 4),
    ]);
}

#[test]
fn a_character_that_takes_two_escapes_is_one() {
    assert_eq!(
        parse(r#""\ud83d\ude00!""#),
        Ok(Expr::Str("\u{1f600}!".into()))
    );
    assert_eq!(
        parse(r#""\uD800\uDC00""#),
        Ok(Expr::Str("\u{10000}".into()))
    );
    assert_eq!(
        parse(r#""\udbff\udfff""#),
        Ok(Expr::Str("\u{10ffff}".into()))
    );
    refused(&[
        (r#""\ud83d""#, 1),
        (r#""\ud83d!\ude00""#, 1),
        (r#""\ud83d\ud83d""#, 1),
        (r#""\ud83d\n""#, 1),
        (r#""a\ude00\ud83d""#, 2),
        (r#""\ud83d\ue000""#, 1),
        (r#""\ud83d\ude0""#, 1),
    ]);
}

#[test]
fn a_closing_brace_is_text_outside_a_value() {
    all(&[
        (r#"f"a}b""#, r#"f"a\u007db""#),
        (r#"f"}{x}}""#, r#"f"\u007d{x}\u007d""#),
        (r#"f"{ x }}""#, r#"f"{x}\u007d""#),
        (r#"f"{f"}"}""#, r#"f"{f"\u007d"}""#),
        // The spaces of the text are kept, those of a value are not.
        (r#"f"  { x }  ""#, r#"f"  {x}  ""#),
    ]);
    refused(&[
        (r#"f"{x""#, 4),
        (r#"f"{x"#, 0),
        (r#"f"{x}"#, 0),
        (r#"f"{}""#, 3),
        (r#"f"{x y}""#, 5),
        ("}", 0),
        ("{x}", 0),
    ]);
}

#[test]
fn words_of_operators_are_names_where_no_operator_may_stand() {
    all(&[
        ("or", "or"),
        ("and", "and"),
        ("not", "(not)"),
        ("a and or", "(a and or)"),
        ("or or or", "(or or or)"),
        ("not not", "(not (not))"),
        ("not or", "(not or)"),
        ("not == 1", "((not) == 1)"),
        ("[not, and]", "[(not), and]"),
        ("not ? or : and", "((not) ? or : and)"),
        ("x.not.or", "x.not.or"),
        ("x.true", "x.true"),
        ("nota", "nota"),
        ("not_", "not_"),
        ("notnot", "notnot"),
        ("truer or falsey", "(truer or falsey)"),
        // What may start a value makes it the operator.
        ("not + 1", "(not 1)"),
        ("not - x", "(not (-x))"),
        ("not [1]", "(not [1])"),
        ("not ::e::l", "(not e::l)"),
        ("not::e", "not::e"),
        ("not f\"a\"", "(not f\"a\")"),
    ]);
    refused(&[
        ("a or", 4),
        ("not a b", 6),
        ("not or x", 7),
        ("a not b", 2),
        ("not 1 2", 6),
    ]);
}

#[test]
fn what_stands_between_two_words() {
    all(&[
        ("a\n+\nb", "(a + b)"),
        ("a \\\n + b", "(a + b)"),
        ("a . b [ 0 ] . c ( 1 , 2 )", "a.b[0].c(1, 2)"),
        ("a :: b", "a::b"),
        ("x . as < a :: b [ ] >", "x.as<a::b[]>"),
        ("sizeof < t >", "sizeof<t>"),
        // Around the whole, any character up to the space.
        ("\t\r\n a + b \u{c}\0", "(a + b)"),
    ]);
    refused(&[
        // A tab is no space inside an expression, nor is a return.
        ("a\t+ b", 1),
        ("a +\r\nb", 3),
        ("a \\ + b", 2),
        ("a\u{a0}+ b", 1),
    ]);
}

#[test]
fn a_sign_goes_with_what_stands_before_it() {
    all(&[
        // The `>` that ends a cast, then an operator.
        ("x.as<u1>>2", "(x.as<u1> > 2)"),
        ("x.as<u1>>=2", "(x.as<u1> >= 2)"),
        ("x.as<u1>==2", "(x.as<u1> == 2)"),
        ("x.as<u1>>>2", "(x.as<u1> >> 2)"),
        ("x.as<u1>.y", "x.as<u1>.y"),
        // The `:` of a choice, then a name from the top.
        ("a ? b :::c::d", "(a ? b : c::d)"),
        ("a ? e::l:::c::d", "(a ? e::l : c::d)"),
        // No type is written whole: a comparison of a name.
        ("x.as<y", "(x.as < y)"),
        ("x.as < y + 1", "(x.as < (y + 1))"),
        ("sizeof<foo", "(sizeof < foo)"),
        ("sizeof", "sizeof"),
        ("sizeof::a", "sizeof::a"),
        ("x.as", "x.as"),
        ("x.as(1)", "x.as(1)"),
        ("x.asd<y", "(x.asd < y)"),
        ("a<<b", "(a << b)"),
        ("a<-b", "(a < (-b))"),
    ]);
    refused(&[
        ("a > > b", 4),
        ("a >>= b", 4),
        ("a = b", 2),
        ("a <> b", 3),
        ("a && b", 3),
        ("a || b", 3),
        ("a ** b", 3),
        ("a // b", 3),
        ("!a", 0),
        ("a ! b", 2),
        ("a ? b ::c::d", 12),
        ("x.as<u1> 2", 9),
        ("x.as<u1 y>", 8),
        ("x.as<>", 5),
        ("a == b == c", 7),
        ("a ; b", 2),
        ("a, b", 1),
    ]);
}

#[test]
fn names_from_the_top() {
    all(&[
        // With no type to look for, the leading `::` says nothing.
        ("::e::l", "e::l"),
        ("::t::e::l", "::t::e::l"),
        (":: t :: e :: l == x", "(::t::e::l == x)"),
        ("t::u::e::l", "t::u::e::l"),
        ("true::x", "true::x"),
        ("x.as<::t::u>", "x.as<::t::u>"),
        ("x.as<::t[]>", "x.as<::t[]>"),
        ("bitsizeof<::t>", "bitsizeof<::t>"),
    ]);
    assert_eq!(
        parse("::t::e::l"),
        Ok(Expr::EnumLit {
            path: vec!["".into(), "t".into(), "e".into()],
            label: "l".into()
        })
    );
    refused(&[
        ("::e", 3),
        ("::", 2),
        ("a::", 1),
        ("a::::b", 1),
        (":a::b", 0),
        ("::true", 6),
        ("a::1", 1),
    ]);
}

#[test]
fn arrays_and_calls() {
    all(&[
        ("[]", "[]"),
        ("[ ]", "[]"),
        ("[1, [2, 3, ], true, ]", "[1, [2, 3], true]"),
        ("x.f()", "x.f()"),
        ("x.f( )", "x.f()"),
        // Parentheses around a member change nothing.
        ("(x.f)(1)", "x.f(1)"),
        ("((x.f))(1)[0]", "x.f(1)[0]"),
        ("(x).f(1)", "x.f(1)"),
        ("[1].f(1).g(2)", "[1].f(1).g(2)"),
        ("(a + b).c[1]", "(a + b).c[1]"),
        ("_root.hdr.len", "_root.hdr.len"),
        ("s.substring(1, n - 1)", "s.substring(1, (n - 1))"),
        ("x.as<u1[]>.len", "x.as<u1[]>.len"),
        ("_.kind != a::kind::end", "(_.kind != a::kind::end)"),
    ]);
    refused(&[
        ("[,]", 1),
        ("[1,,]", 3),
        ("x.f(1,)", 6),
        ("x.f(,)", 4),
        ("()", 1),
        // Only a member is called.
        ("f(1)", 1),
        ("x.f(1)(2)", 6),
        ("x[0](1)", 4),
        ("x.as<u1>(1)", 8),
        ("(a + b)(1)", 7),
        ("x[]", 2),
        ("x[1, 2]", 3),
    ]);
}

#[test]
fn what_is_not_whole_is_refused_where_it_ends() {
    refused(&[
        ("", 0),
        ("1 +", 3),
        ("1 2", 2),
        ("(1", 2),
        ("a.", 2),
        ("'abc", 0),
        ("\"a\\q\"", 2),
        ("1 $ 2", 2),
        ("a ? b", 5),
        ("a and", 5),
        ("x.as<", 5),
        ("[1,", 3),
        ("1 + )", 4),
    ]);
}

#[test]
fn a_call_is_as_deep_as_the_deepest_of_what_it_is_made_on_and_of() {
    // A name with so many members is one deeper than their number.
    let deep = |members: usize| format!("x{}", ".a".repeat(members));
    let refused = |source: &str| parse(source).is_err_and(|error| error.msg.contains("too deep"));
    let most = MAX_DEPTH - 2;
    for (call, fits) in [
        (format!("x.f({})", deep(most)), true),
        (format!("x.f({})", deep(most + 1)), false),
        (format!("x.f(1, {}, 2)", deep(most + 1)), false),
        (format!("{}.f(1)", deep(most)), true),
        (format!("{}.f(1)", deep(most + 1)), false),
    ] {
        assert_eq!(refused(&call), !fits, "{}", call.len());
        assert_eq!(parse(&call).is_ok(), fits, "{}", call.len());
    }
}

/// A field `n` of 2, bytes `b` and lists that are no bytes until their
/// numbers are looked at.
struct Few;

impl Env for Few {
    fn name(&self, name: &str) -> Result<Value, EvalError> {
        Ok(match name {
            "n" => Value::Int(2),
            "b" => Value::Bytes(vec![5, 3, 1, 9, 3]),
            "s" => Value::Str("Abé".into()),
            "none" => Value::Bytes(Vec::new()),
            _ => return Err(EvalError::UnknownName(name.into())),
        })
    }

    fn member(&self, _: u64, name: &str) -> Result<Value, EvalError> {
        Err(EvalError::UnknownName(name.into()))
    }
}

fn of(source: &str) -> Result<Value, EvalError> {
    eval(&parse(source).unwrap(), &Few)
}

fn holds(source: &str) -> bool {
    match of(source) {
        Ok(Value::Bool(holds)) => holds,
        other => panic!("{source}: {other:?}"),
    }
}

#[test]
fn a_text_gives_its_bytes_in_an_encoding() {
    let bytes = |source: &str| match of(source) {
        Ok(Value::Bytes(bytes)) => bytes,
        other => panic!("{source}: {other:?}"),
    };
    assert_eq!(bytes(r#"s.to_b("UTF-8")"#), [0x41, 0x62, 0xc3, 0xa9]);
    assert_eq!(bytes(r#"s.to_b("utf-16le")"#), [0x41, 0, 0x62, 0, 0xe9, 0]);
    assert_eq!(bytes(r#"s.to_b("UTF-16BE")"#), [0, 0x41, 0, 0x62, 0, 0xe9]);
    assert_eq!(bytes(r#"s.to_b("ISO-8859-1")"#), [0x41, 0x62, 0xe9]);
    assert_eq!(bytes(r#""".to_b("ASCII")"#), [0u8; 0]);
    // The name of the encoding may be worked out too.
    assert_eq!(bytes(r#""a".to_b("UTF" + "-8")"#), [0x61]);
    assert_eq!(
        of(r#"s.to_b("UTF-8").to_s("UTF-8") == s"#),
        Ok(Value::Bool(true))
    );
    // A character that the encoding has not, or has twice.
    let none = |name: &str| {
        Err(EvalError::Invalid(format!(
            "text with no one form in {name}"
        )))
    };
    assert_eq!(of(r#"s.to_b("ascii")"#), none("ASCII"));
    assert_eq!(of(r#""\u20ac".to_b("ISO-8859-1")"#), none("ISO-8859-1"));
    assert_eq!(
        of(r#"s.to_b("EBCDIC-9")"#),
        Err(EvalError::Unsupported("encoding \"EBCDIC-9\"".into()))
    );
    for source in [
        "s.to_b",
        "s.to_b()",
        "s.to_b(8)",
        r#"n.to_b("ASCII")"#,
        r#"b.to_b("ASCII")"#,
    ] {
        let refused = matches!(of(source), Err(EvalError::UnknownMember { .. }));
        assert!(refused, "{source}: {:?}", of(source));
    }
}

#[test]
fn the_place_of_a_byte_is_that_of_the_first_one_or_minus_one() {
    for (source, place) in [
        ("b.index_of(5)", 0),
        ("b.index_of(3)", 1),
        ("b.index_of(9)", 3),
        ("b.index_of(77)", -1),
        ("b.index_of(n - 1)", 2),
        // No byte holds it: it is not there.
        ("b.index_of(256 + 5)", -1),
        ("b.index_of(-1)", -1),
        ("none.index_of(0)", -1),
        ("[7, 8, 9].index_of(8)", 1),
        ("[n, n + 1].index_of(3)", 1),
    ] {
        assert_eq!(of(source), Ok(Value::Int(place)), "{source}");
    }
    for source in [
        "b.index_of",
        "b.index_of()",
        "b.index_of(1, 2)",
        "b.index_of(b)",
        r#"b.index_of("a")"#,
        r#"s.index_of("A")"#,
        // No list of bytes.
        "[n, 300].index_of(300)",
        "[].index_of(1)",
    ] {
        let refused = matches!(of(source), Err(EvalError::UnknownMember { .. }));
        assert!(refused, "{source}: {:?}", of(source));
    }
}

#[test]
fn a_list_of_numbers_that_bytes_hold_is_bytes() {
    let text = |text: &str| Ok(Value::Str(text.into()));
    assert_eq!(of(r#"[65, n + 64].to_s("ASCII")"#), text("AB"));
    assert_eq!(of(r#"[0xc3, n * 0 + 0xa9].to_s("UTF-8")"#), text("é"));
    assert_eq!(
        of(r#"[n + 200].to_s("ASCII")"#),
        Err(EvalError::Invalid("ASCII text".into()))
    );
    for source in [
        r#"[n, 300].to_s("ASCII")"#,
        r#"[n, -1].to_s("ASCII")"#,
        r#"[n, 1.5].to_s("ASCII")"#,
        r#"[].to_s("ASCII")"#,
        r#"["a"].to_s("ASCII")"#,
        "[n].to_s",
    ] {
        let refused = matches!(of(source), Err(EvalError::UnknownMember { .. }));
        assert!(refused, "{source}: {:?}", of(source));
    }
}

#[test]
fn a_list_beside_bytes_is_compared_byte_by_byte() {
    for (source, expected) in [
        ("[n + 3] < b", true),
        ("[n + 3, 3, 1, 9, 3] < b", false),
        ("[n + 3, 3, 1, 9, 3] <= b", true),
        ("[n + 3, 3, 1, 9, 3, 0] > b", true),
        ("[n + 4] > b", true),
        ("b < [n + 4]", true),
        ("b >= [n + 3, 4]", false),
        // A number, not what a byte keeps of it.
        ("[n + 254] > b", true),
        ("[n - 3] < none", false),
        ("none < [n]", true),
        // A kind says before that bytes are not compared with floats.
        ("b > [n, 1.5]", true),
        ("[n, 3.0] == (n == 2 ? [2, 3] : [n])", true),
    ] {
        assert_eq!(holds(source), expected, "{source}");
    }
    for source in [r#"["a", n] < b"#, "b < [[n]]"] {
        let refused = matches!(of(source), Err(EvalError::Type { .. }));
        assert!(refused, "{source}: {:?}", of(source));
    }
}

#[test]
fn a_list_beside_a_list_is_compared_item_by_item_then_by_its_size() {
    for (source, expected) in [
        ("[n, 300] < [n, 301]", true),
        ("[n, 300] < [n, 300]", false),
        ("[n + 1] > [n, 300]", true),
        // All that both have is the same: the shorter comes first.
        ("[n] < [n, 300]", true),
        ("[n, 300] > [n]", true),
        ("[n, 300] <= [n]", false),
    ] {
        assert_eq!(holds(source), expected, "{source}");
    }
}

/// A cast that says what its base is, beside a field that holds something.
fn with_a_cast(what: What) -> Type {
    let named = |id: &str, what: What| Attr {
        id: Some(id.into()),
        ..Attr::new(what)
    };
    let one = Some(Extent::Sized {
        size: Size::Bytes(Expr::Int(1)),
        terminator: None,
        pad_right: None,
    });
    let raw = Attr {
        extent: one,
        ..named("raw", What::Bytes)
    };
    let cond = parse("raw.as<bytes>[0] == 1").unwrap();
    let number = What::Number(Number::Exact(Prim::from_name("u1").unwrap()));
    let when = Attr {
        cond: Some(cond),
        ..named("when", number)
    };
    Type {
        id: "t".into(),
        seq: vec![raw, when, named("x", what)],
        ..Type::default()
    }
}

/// A cast is taken out of a copy of the library: one that nests too deep is
/// not copied, and is refused by what nests.
#[test]
fn a_cast_beside_what_nests_too_deep_is_refused_and_does_not_crash() {
    let deep = |depth: usize| {
        let held = |what, _| What::Text(Text::Ahead(Box::new(what)));
        Library::alone(with_a_cast((0..depth).fold(What::Magic(b"x".into()), held)))
    };
    assert!(lower(&deep(MAX_TEXT_DEPTH)).is_ok());
    for depth in [MAX_TEXT_DEPTH + 1, 100_000] {
        let library = deep(depth);
        let refused = lower(&library).unwrap_err();
        let refused: Vec<String> = refused.iter().map(|one| one.to_string()).collect();
        // The cast is refused by its name too: it is left as it is written.
        assert!(
            refused.contains(&"t/x: text/nested more than 32 deep".to_string()),
            "{depth}: {refused:?}"
        );
        // Letting go of it is what would run out of stack.
        std::mem::forget(library);
    }
}

#[test]
fn a_cast_beside_types_that_nest_too_deep_does_not_crash() {
    for depth in [MAX_TYPE_DEPTH - 1, MAX_TYPE_DEPTH, 3_000] {
        let mut root = with_a_cast(What::Magic(b"x".into()));
        let mut inside = Type::default();
        for _ in 1..depth {
            inside = Type {
                id: "s".into(),
                types: vec![std::mem::take(&mut inside)],
                ..Type::default()
            };
        }
        root.types.push(inside);
        let library = Library::alone(root);
        assert_eq!(lower(&library).is_ok(), depth < MAX_TYPE_DEPTH, "{depth}");
        std::mem::forget(library);
    }
}
