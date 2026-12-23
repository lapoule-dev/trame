//! The grammar of expressions, form by form: what the compiler of Kaitai
//! Struct reads is read here as the same tree, and what it refuses is
//! refused.
//!
//! The user guide (section 6.1) says what each kind of literal is. Where it
//! is silent, what the compiler does with a form settles it: each was
//! looked up in its grammar. The expressions are written for this file.

use trame_core::expr::{Expr, parse, parse_stored};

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
        ("[1, 2, ]", "[1, 2]"),
        ("x.f()", "x.f()"),
        ("x.f( )", "x.f()"),
        // Parentheses around a member change nothing.
        ("(x.f)(1)", "x.f(1)"),
        ("((x.f))(1)[0]", "x.f(1)[0]"),
        ("(x).f(1)", "x.f(1)"),
        ("[1].f(1).g(2)", "[1].f(1).g(2)"),
        ("(a + b).c[1]", "(a + b).c[1]"),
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
