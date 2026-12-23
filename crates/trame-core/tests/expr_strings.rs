//! Strings in expressions: the escapes of a string in double quotes, and
//! the strings with values inside them, `f"..."`.
//!
//! The escapes and their values are those the user guide of Kaitai Struct
//! gives (section 6.1, on literal strings). The guide says nothing of a
//! string with values inside it: what one must give is taken from the
//! values Kaitai's test suite states, and where that is silent too, from a
//! choice that this file tests. Every string here is written for this
//! file.

use trame_core::expr::{Env, EvalError, Expr, MAX_DEPTH, Value, eval, parse, parse_stored};

/// Nothing is named: the strings here are literals.
struct Nothing;

impl Env for Nothing {
    fn name(&self, name: &str) -> Result<Value, EvalError> {
        Err(EvalError::UnknownName(name.to_string()))
    }
}

/// The string an expression is, as a parser gives it.
fn string(src: &str) -> String {
    match parse(src) {
        Ok(Expr::Str(text)) => text,
        other => panic!("{src}: {other:?}"),
    }
}

/// The message and the place of what a parser refuses.
fn refused(src: &str) -> (String, usize) {
    let error = parse(src).expect_err(src);
    (error.msg, error.pos)
}

#[test]
fn each_escape_of_a_letter_has_its_value() {
    // The table of the guide: the escape and the code it stands for.
    let table = [
        (r"\a", 7),
        (r"\b", 8),
        (r"\t", 9),
        (r"\n", 10),
        (r"\v", 11),
        (r"\f", 12),
        (r"\r", 13),
        (r"\e", 27),
        (r#"\""#, 34),
        (r"\'", 39),
        (r"\\", 92),
    ];
    for (escape, code) in table {
        let text = string(&format!("\"{escape}\""));
        let codes: Vec<u32> = text.chars().map(u32::from).collect();
        assert_eq!(codes, [code], "{escape}");
        // Between other characters it takes two characters and no more.
        assert_eq!(
            string(&format!("\"x{escape}y\"")),
            format!("x{text}y"),
            "{escape}"
        );
    }
}

#[test]
fn an_octal_escape_takes_one_to_three_digits() {
    let cases = [
        (r"\0", "\0"),
        (r"\1", "\u{1}"),
        (r"\7", "\u{7}"),
        (r"\42", "\""),
        (r"\75", "="),
        (r"\134", "\\"),
        (r"\012", "\n"),
        (r"\000", "\0"),
        (r"\177", "\u{7f}"),
        // The fourth digit is a character of its own.
        (r"\1234", "S4"),
        (r"\0000", "\u{0}0"),
        // 8 and 9 are no octal digits.
        (r"\18", "\u{1}8"),
        (r"\09", "\u{0}9"),
        (r"\08", "\u{0}8"),
        // As many digits as there are, up to three: what the guide warns of.
        (r"a\0b", "a\0b"),
        (r"1\02", "1\u{2}"),
        (r"\0\63\63", "\u{0}33"),
        (r"\3\63", "\u{3}3"),
        (r"\6\u000d", "\u{6}\r"),
    ];
    for (written, text) in cases {
        assert_eq!(string(&format!("\"{written}\"")), text, "{written}");
    }
}

#[test]
fn an_octal_escape_above_ascii_is_refused() {
    // The guide gives the octal escape for a character of ASCII.
    for written in [r"\200", r"\377", r"\400", r"\777"] {
        let src = format!("\"ab{written}\"");
        assert_eq!(
            refused(&src),
            (r"octal escape above \177".to_string(), 3),
            "{written}"
        );
    }
}

#[test]
fn a_unicode_escape_takes_exactly_four_hexadecimal_digits() {
    let cases = [
        (r"\u000a", "\n"),
        (r"\u0024", "$"),
        (r"\u263b", "\u{263b}"),
        (r"\u263B", "\u{263b}"),
        (r"\u00a3", "\u{a3}"),
        (r"\uffff", "\u{ffff}"),
        // The fifth digit is a character of its own.
        (r"\u00411", "A1"),
        (r"\u0022\u005c", "\"\\"),
    ];
    for (written, text) in cases {
        assert_eq!(string(&format!("\"{written}\"")), text, "{written}");
    }
    for written in [
        r"\u",
        r"\u1",
        r"\u12",
        r"\u123",
        r"\u12g4",
        // A sign is no digit.
        r"\u+123",
        r"\u-123",
        r"\u 123",
        // Half of a surrogate pair names no character.
        r"\ud800",
        r"\udfff",
        // Four bytes that are not four characters.
        "\\u12\u{e9}",
        "\\u\u{20ac}4",
    ] {
        let src = format!("\"a{written}\"");
        assert_eq!(
            refused(&src),
            (r"bad \u escape".to_string(), 2),
            "{written}"
        );
    }
}

#[test]
fn what_is_no_escape_is_refused_where_its_backslash_is() {
    for written in [
        r"\q", r"\x41", r"\8", r"\9", r"\N", r"\U0001", r"\ ", r"\{", "\\\u{e9}",
    ] {
        let src = format!("\"abc{written}\"");
        assert_eq!(
            refused(&src),
            ("unknown escape".to_string(), 4),
            "{written}"
        );
    }
    // A string that ends in a backslash, or in an escaped quote, never ends.
    for src in ["\"abc\\", "\"abc\\\"", "\"", "\"\\"] {
        assert_eq!(
            refused(src),
            ("unterminated string".to_string(), 0),
            "{src}"
        );
    }
    assert_eq!(refused("1 + \"a\\"), ("unterminated string".to_string(), 4));
}

#[test]
fn a_string_in_single_quotes_has_no_escape() {
    assert_eq!(string(r"'a\n\0\u0041\'"), r"a\n\0\u0041\");
    assert_eq!(string(r#"'"'"#), "\"");
}

#[test]
fn every_escape_is_stored_and_read_back_as_the_same_string() {
    let written = r#""\e\f\v\t\r\n\b\a\'\"\\\0\5\61\101\177\u0041\u20ac\u001f""#;
    let tree = parse(written).unwrap();
    let text = "\u{1b}\u{c}\u{b}\t\r\n\u{8}\u{7}'\"\\\0\u{5}1A\u{7f}A\u{20ac}\u{1f}";
    assert_eq!(tree, Expr::Str(text.into()));
    // The storage form writes a control character one way only.
    let stored = tree.to_string();
    let expected = concat!(
        r#""\u001b\u000c\u000b\t\r\n\u0008\u0007'\"\\\u0000\u00051A"#,
        "\u{7f}A\u{20ac}",
        r#"\u001f""#
    );
    assert_eq!(stored, expected);
    assert_eq!(parse_stored(&stored), Ok(tree.clone()));
    assert_eq!(parse(&stored), Ok(tree.clone()));
    assert_eq!(eval(&tree, &Nothing), Ok(Value::Str(text.into())));
}

#[test]
fn escapes_count_as_one_character_each() {
    let value = |src: &str| eval(&parse(src).unwrap(), &Nothing);
    assert_eq!(value(r#""\0\63\63".length"#), Ok(Value::Int(3)));
    assert_eq!(value(r#""\3\63".length"#), Ok(Value::Int(2)));
    assert_eq!(value(r#""\42\"\u0022".length"#), Ok(Value::Int(3)));
    assert_eq!(value(r#""\42\"\u0022" == '"""'"#), Ok(Value::Bool(true)));
    assert_eq!(value(r#""\134\\\u005c" == '\\\'"#), Ok(Value::Bool(true)));
}

// Strings with values inside them.

/// A few fields of each kind of value.
struct Fields;

impl Env for Fields {
    fn name(&self, name: &str) -> Result<Value, EvalError> {
        Ok(match name {
            "count" => Value::Int(97),
            "debt" => Value::Int(-12),
            "name" => Value::Str("h\u{e9}llo".into()),
            "ratio" => Value::Float(2.5),
            "set" => Value::Bool(true),
            "magic" => Value::Bytes(vec![1, 2]),
            "sizes" => Value::Array(vec![Value::Int(4)]),
            "kind" => Value::Enum {
                ty: "kind".into(),
                value: 3,
            },
            "_root" => Value::Obj(0),
            _ => return Err(EvalError::UnknownName(name.to_string())),
        })
    }
}

fn text(text: &str) -> Expr {
    Expr::Str(text.into())
}

fn name(name: &str) -> Expr {
    Expr::Name(name.into())
}

/// The parts of a string with values inside it, as a parser gives them.
fn parts(src: &str) -> Vec<Expr> {
    match parse(src) {
        Ok(Expr::Interp(parts)) => parts,
        other => panic!("{src}: {other:?}"),
    }
}

/// What an expression gives with the fields of [`Fields`].
fn given(src: &str) -> Result<Value, EvalError> {
    eval(
        &parse(src).unwrap_or_else(|e| panic!("{src}: {e}")),
        &Fields,
    )
}

fn string_of(src: &str) -> String {
    match given(src) {
        Ok(Value::Str(text)) => text,
        other => panic!("{src}: {other:?}"),
    }
}

#[test]
fn a_string_with_values_inside_is_its_text_and_its_values_in_order() {
    assert_eq!(parts(r#"f"""#), []);
    assert_eq!(parts(r#"f"abc""#), [text("abc")]);
    assert_eq!(parts(r#"f"n={count}""#), [text("n="), name("count")]);
    assert_eq!(parts(r#"f"{count}""#), [name("count")]);
    assert_eq!(
        parts(r#"f"{a}{b} and {c}.""#),
        [name("a"), name("b"), text(" and "), name("c"), text(".")]
    );
    // A value is any expression, and spaces around it are not text.
    assert_eq!(
        parts(r#"f"<{ a + 1 }>""#),
        [text("<"), parse("a + 1").unwrap(), text(">")]
    );
    assert_eq!(
        parts(r#"f"{x ? [1, 2].size : y.as<u1>}""#),
        [parse("x ? [1, 2].size : y.as<u1>").unwrap()]
    );
    // The text has the escapes of a string in double quotes.
    assert_eq!(
        parts(r#"f"a\n\t\101\u00e9\"\\{x}\e""#),
        [text("a\n\tA\u{e9}\"\\"), name("x"), text("\u{1b}")]
    );
    // It is a value like another: something can be done to it.
    assert_eq!(
        parse(r#"f"a{x}".length + 1"#),
        Ok(parse("q.length + 1")
            .map(|tree| match tree {
                Expr::Binary(op, left, right) => {
                    let Expr::Member(_, member) = *left else {
                        panic!()
                    };
                    let string = Expr::Interp(vec![text("a"), name("x")]);
                    Expr::Binary(op, Box::new(Expr::Member(Box::new(string), member)), right)
                }
                other => other,
            })
            .unwrap())
    );
    assert_eq!(
        parse(r#"[f"a", f"{b}"]"#),
        Ok(Expr::Array(vec![
            Expr::Interp(vec![text("a")]),
            Expr::Interp(vec![name("b")]),
        ]))
    );
}

#[test]
fn a_value_written_as_a_string_is_text() {
    // The same tree whichever way the text is written, for both readers.
    let whole = [text("abc=foo")];
    assert_eq!(parts(r#"f"abc=foo""#), whole);
    for written in [
        r#"f"abc={'foo'}""#,
        r#"f"abc={"foo"}""#,
        r#"f"{'abc'}={'f'}{"oo"}""#,
        r#"f"{"abc=foo"}""#,
    ] {
        assert_eq!(parts(written), whole, "{written}");
        let stored = parse_stored(written);
        assert_eq!(stored, Ok(Expr::Interp(whole.to_vec())), "{written}");
    }
    for (written, expected) in [
        (r#"f"{''}""#, vec![]),
        (r#"f"{''}{x}{""}""#, vec![name("x")]),
        (r#"f"a{''}b{x}""#, vec![text("ab"), name("x")]),
    ] {
        assert_eq!(parts(written), expected, "{written}");
        let stored = parse_stored(written);
        assert_eq!(stored, Ok(Expr::Interp(expected)), "{written}");
    }
    // A string that is worked out is a value.
    assert_eq!(parts(r#"f"{'a' + 'b'}""#), [parse("'a' + 'b'").unwrap()]);
    // A brace of the text is written as an escape, or in a value.
    let braces = [text("{"), name("x"), text("}")];
    assert_eq!(parts(r#"f"\u007b{x}\u007d""#), braces);
    assert_eq!(parts(r#"f"{'{'}{x}{"}"}""#), braces);
    assert_eq!(parts(r#"f"\173\175""#), [text("{}")]);
}

#[test]
fn only_an_f_against_a_double_quote_starts_such_a_string() {
    // `f` is a name like another.
    assert_eq!(parse("f"), Ok(name("f")));
    assert_eq!(
        parse("f + 1"),
        parse("g + 1").map(|_| parse("f + 1").unwrap())
    );
    assert_eq!(
        parse("f.g"),
        Ok(Expr::Member(Box::new(name("f")), "g".into()))
    );
    assert_eq!(
        parse(r#"f == "x""#),
        Ok(Expr::Binary(
            trame_core::expr::BinOp::Eq,
            Box::new(name("f")),
            Box::new(text("x"))
        ))
    );
    // A name that ends in `f`, a space, a single quote: no such string.
    for (src, pos) in [
        (r#"ff"a""#, 2),
        (r#"_f"a""#, 2),
        (r#"f "a""#, 2),
        ("f'a'", 1),
        (r#"F"a""#, 1),
        (r#"1f"a""#, 0),
    ] {
        let error = parse(src).expect_err(src);
        assert_eq!(error.pos, pos, "{src}: {error}");
    }
}

#[test]
fn a_string_with_values_inside_is_stored_and_read_back_the_same() {
    // What is written, and its storage form: every operation of a value in
    // parentheses, every string in double quotes, a brace of the text as
    // an escape.
    let cases = [
        (r#"f"""#, r#"f"""#),
        (r#"f"abc""#, r#"f"abc""#),
        (r#"f"n={count}""#, r#"f"n={count}""#),
        (r#"f"n={count + 1}!""#, r#"f"n={(count + 1)}!""#),
        (r#"f"{a}{b}""#, r#"f"{a}{b}""#),
        (r#"f"{ a }  { b }""#, r#"f"{a}  {b}""#),
        (r#"f"abc={'foo'}""#, r#"f"abc=foo""#),
        (r#"f"{x ? 'a' : 'b'}""#, r#"f"{(x ? "a" : "b")}""#),
        (r#"f"{s + "}"}""#, r#"f"{(s + "}")}""#),
        (r#"f"\173{x}\175""#, r#"f"\u007b{x}\u007d""#),
        (r#"f"{'{'}""#, r#"f"\u007b""#),
        (r#"f"q\"{s}\\\n\0""#, r#"f"q\"{s}\\\n\u0000""#),
        (r#"f"{-1}{-x}{-1.5}""#, r#"f"{-1}{(-x)}{-1.5}""#),
        (
            r#"f"{[1, 2]}{a::b}{x.as<u1>}""#,
            r#"f"{[1, 2]}{a::b}{x.as<u1>}""#,
        ),
        (r#"f"{x.f(1)[0].y}""#, r#"f"{x.f(1)[0].y}""#),
        (r#"f"{sizeof<t>}""#, r#"f"{sizeof<t>}""#),
        (r#"f"a{f"b{c}"}d""#, r#"f"a{f"b{c}"}d""#),
        (r#"f"{f"{f"{x}"}"}""#, r#"f"{f"{f"{x}"}"}""#),
        (r#"f"a{x}".length"#, r#"f"a{x}".length"#),
        (r#"f"a" + f"{b}" == "ab""#, r#"((f"a" + f"{b}") == "ab")"#),
        (r#"[f"{a}", "b"]"#, r#"[f"{a}", "b"]"#),
        (r#"x.f(f"{a}")[f"b".length]"#, r#"x.f(f"{a}")[f"b".length]"#),
        (r#"f"{a}" ? f"{b}" : f"c""#, r#"(f"{a}" ? f"{b}" : f"c")"#),
    ];
    for (written, stored) in cases {
        let tree = parse(written).unwrap_or_else(|e| panic!("{written}: {e}"));
        assert_eq!(tree.to_string(), stored, "{written}");
        assert_eq!(parse_stored(stored), Ok(tree.clone()), "{written}");
        assert_eq!(parse(stored), Ok(tree), "{written}");
    }
}

#[test]
fn a_tree_built_by_hand_is_not_always_what_its_text_reads_as() {
    // Two texts in a row, an empty text: one text when read back, or none.
    let split = Expr::Interp(vec![text("a"), text("b")]);
    assert_eq!(split.to_string(), r#"f"ab""#);
    assert_eq!(parse_stored(r#"f"ab""#), Ok(Expr::Interp(vec![text("ab")])));
    let empty = Expr::Interp(vec![text("")]);
    assert_eq!(empty.to_string(), r#"f"""#);
    assert_eq!(parse_stored(r#"f"""#), Ok(Expr::Interp(vec![])));
}

#[test]
fn a_string_with_values_inside_gives_its_text_with_the_values_put_in() {
    assert_eq!(string_of(r#"f"""#), "");
    assert_eq!(string_of(r#"f"abc""#), "abc");
    assert_eq!(string_of(r#"f"abc\n\tt""#), "abc\n\tt");
    // An integer is put in decimal, a string as it is.
    assert_eq!(string_of(r#"f"n={456}""#), "n=456");
    assert_eq!(string_of(r#"f"s={'bar'}""#), "s=bar");
    assert_eq!(string_of(r#"f"n={count}""#), "n=97");
    assert_eq!(string_of(r#"f"s={name}""#), "s=h\u{e9}llo");
    assert_eq!(
        string_of(r#"f"{count + 1}|{name}|{debt}|{-count}|{0}""#),
        "98|h\u{e9}llo|-12|-97|0"
    );
    assert_eq!(string_of(r#"f"{count}{count}""#), "9797");
    assert_eq!(
        string_of(r#"f"{name.reverse}{name.length}""#),
        "oll\u{e9}h5"
    );
    assert_eq!(string_of(r#"f"a{f"b{count}"}c""#), "ab97c");
    assert_eq!(string_of(r#"f"\u007b{count}\u007d""#), "{97}");
    assert_eq!(string_of(r#"f"{set ? "yes" : "no"}""#), "yes");
    // It is a string like another.
    assert_eq!(given(r#"f"{count}".length"#), Ok(Value::Int(2)));
    assert_eq!(given(r#"f"{count}" == "97""#), Ok(Value::Bool(true)));
    assert_eq!(given(r#"f"{count}".to_i + 1"#), Ok(Value::Int(98)));
    assert_eq!(
        given(r#"f"a{count}" + f"{name}""#),
        Ok(Value::Str("a97h\u{e9}llo".into()))
    );
    // The tree read back from its storage form gives the same.
    let tree = parse(r#"f"{count + 1}|{name}""#).unwrap();
    let back = parse_stored(&tree.to_string()).unwrap();
    assert_eq!(eval(&back, &Fields), Ok(Value::Str("98|h\u{e9}llo".into())));
}

#[test]
fn a_value_that_is_no_integer_and_no_string_is_not_put_in() {
    // How Kaitai writes them is said nowhere.
    for (src, kind) in [
        (r#"f"{ratio}""#, "float"),
        (r#"f"{1.5}""#, "float"),
        (r#"f"{set}""#, "bool"),
        (r#"f"{true}""#, "bool"),
        (r#"f"{magic}""#, "bytes"),
        (r#"f"{sizes}""#, "array"),
        (r#"f"{[1, 2]}""#, "array"),
        (r#"f"{kind}""#, "enum"),
        (r#"f"{_root}""#, "object"),
        (r#"f"ok {count} then {ratio}""#, "float"),
    ] {
        let expected = EvalError::Type {
            op: "f\"\"",
            got: kind.to_string(),
        };
        assert_eq!(given(src), Err(expected), "{src}");
    }
    let shown = given(r#"f"{ratio}""#).unwrap_err().to_string();
    assert_eq!(shown, "`f\"\"` does not apply to float");
    // What a value cannot give, the string cannot either.
    assert_eq!(
        given(r#"f"{missing}""#),
        Err(EvalError::UnknownName("missing".into()))
    );
    assert_eq!(given(r#"f"a{1 / 0}""#), Err(EvalError::DivisionByZero));
}

#[test]
fn a_malformed_string_with_values_inside_is_refused_with_a_message() {
    let unterminated = "unterminated string";
    let brace = "`}` that ends no value";
    let cases = [
        // Never ended: the place is where the string starts.
        (r#"f""#, unterminated, 0),
        (r#"f"abc"#, unterminated, 0),
        (r#"f"abc\"#, unterminated, 0),
        (r#"f"abc\""#, unterminated, 0),
        (r#"1 + f"abc"#, unterminated, 4),
        // A value that is never ended.
        (r#"f"{"#, unterminated, 0),
        (r#"f"{x"#, unterminated, 0),
        (r#"f"a{x + 1"#, unterminated, 0),
        (r#"1 + f"a{x"#, unterminated, 4),
        (r#"f"{x}"#, unterminated, 0),
        (r#"f"{f"{x}""#, unterminated, 0),
        (r#"f"{f"{x}"#, unterminated, 3),
        // A quote inside a value starts a string there: one that is never
        // ended, or one that takes the brace.
        (r#"f"a{x""#, unterminated, 5),
        (r#"f"{'a'""#, unterminated, 6),
        (r#"f"{"}""#, unterminated, 0),
        (r#"f"{'}""#, unterminated, 3),
        (r#"f"{"a}""#, unterminated, 0),
        // A brace that ends no value. Two braces are not one brace.
        (r#"f"}""#, brace, 2),
        (r#"f"a{x}}""#, brace, 6),
        (r#"f"{{x}}""#, brace, 6),
        (r#"f"{f"}"}""#, brace, 5),
        (r#"f"{{""#, unterminated, 4),
        // What is between the braces is one expression, and no more.
        (r#"f"{}""#, "unexpected token", 3),
        (r#"f"a{ }b""#, "unexpected token", 5),
        (r#"f"{x y}""#, "expected `}`", 5),
        (r#"f"{x {y}""#, "expected `}`", 5),
        (r#"f"{x:5}""#, "expected `}`", 4),
        (r#"f"{x!r}""#, "expected `}`", 4),
        (r#"f"{x=}""#, "unexpected character", 4),
        (r#"f"{x,}""#, "expected `}`", 4),
        (r#"f"{x +}""#, "unexpected token", 6),
        (r#"f"{(x}""#, "expected `)`", 5),
        (r#"f"{x)}""#, "expected `}`", 4),
        (r#"f"{x:02d}""#, "malformed number", 5),
        // The text has the escapes of a string and no other.
        (r#"f"a\qb""#, "unknown escape", 3),
        (r#"f"\{x\}""#, "unknown escape", 2),
        (r#"f"{x}\u12""#, r"bad \u escape", 5),
        (r#"f"\400""#, r"octal escape above \177", 2),
        // Nothing stands against the end of such a string.
        (r#"f"a" b"#, "unexpected token", 5),
        (r#"f"a"f"b""#, "unexpected token", 4),
        (r#"f"a""b""#, "unexpected token", 4),
        // Braces outside such a string are no expression.
        ("}", "unexpected token", 0),
        ("{1}", "unexpected token", 0),
        (r#""a{x}" }"#, "unexpected token", 7),
        (r#"f"{x}" }"#, "unexpected token", 7),
    ];
    for (src, msg, pos) in cases {
        assert_eq!(refused(src), (msg.to_string(), pos), "{src}");
        // The reader of the storage form refuses it too.
        assert!(parse_stored(src).is_err(), "{src}");
    }
}

#[test]
fn strings_inside_one_another_have_a_bound_which_is_an_error() {
    // A string in the value of a string, and so on, around a name.
    let nested = |depth: usize| format!("{}x{}", "f\"{".repeat(depth), "}\"".repeat(depth));
    assert!(parse(&nested(8)).is_ok());
    assert!(parse_stored(&nested(8)).is_ok());
    for depth in [MAX_DEPTH, 1_000, 100_000] {
        let error = parse(&nested(depth)).unwrap_err();
        assert_eq!(error.msg, "expression nested too deeply", "{depth}");
        // The storage form goes as deep as a tree may be, and no deeper.
        let error = parse_stored(&nested(depth)).unwrap_err();
        assert_eq!(error.msg, "expression too deep", "{depth}");
    }
    assert!(parse_stored(&nested(MAX_DEPTH - 1)).is_ok());
    // Never ended, however deep: an error and no crash.
    for src in [
        "f\"{".repeat(100_000),
        "f\"{(".repeat(100_000),
        "f\"{[".repeat(100_000),
        format!("{}x", "f\"a{".repeat(100_000)),
    ] {
        assert_eq!(parse(&src).unwrap_err().msg, "unterminated string");
        assert_eq!(parse_stored(&src).unwrap_err().msg, "unterminated string");
    }
    // Such strings and parentheses count together.
    let mixed = |depth: usize| format!("{}x{}", "f\"{(".repeat(depth), ")}\"".repeat(depth));
    assert!(parse(&mixed(4)).is_ok());
    assert_eq!(
        parse(&mixed(MAX_DEPTH)).unwrap_err().msg,
        "expression nested too deeply"
    );
}

#[test]
fn a_tree_of_such_strings_built_too_deep_by_hand_is_an_error() {
    let wrap = |depth: usize| {
        (0..depth).fold(name("count"), |inner, _| {
            Expr::Interp(vec![text("<"), inner, text(">")])
        })
    };
    let deepest = eval(&wrap(MAX_DEPTH - 1), &Fields).unwrap();
    let Value::Str(deepest) = deepest else {
        panic!("{deepest:?}")
    };
    let (before, after) = ("<".repeat(MAX_DEPTH - 1), ">".repeat(MAX_DEPTH - 1));
    assert_eq!(deepest, format!("{before}97{after}"));
    assert_eq!(eval(&wrap(MAX_DEPTH), &Fields), Err(EvalError::TooDeep));
    // What is too deep to be read back is not what its text reads as.
    let printed = wrap(MAX_DEPTH).to_string();
    assert_eq!(
        parse_stored(&printed).unwrap_err().msg,
        "expression too deep"
    );
    assert_eq!(
        parse_stored(&wrap(MAX_DEPTH - 1).to_string()),
        Ok(wrap(MAX_DEPTH - 1))
    );
}

#[test]
fn such_a_string_is_one_level_of_the_tree_above_its_parts() {
    let deep = |src: String| assert_eq!(parse(&src).unwrap_err().msg, "expression too deep");
    // A sum of so many names is a tree that deep.
    let sum = |names: usize| format!("x{}", " + x".repeat(names - 1));
    // Around a value: one level more than the value, text beside it or not.
    for (before, after) in [("f\"{", "}\""), ("f\"a{", "}b\""), ("f\"{y}{", "}\"")] {
        let around = |names: usize| format!("{before}{}{after}", sum(names));
        let deepest = parse(&around(MAX_DEPTH - 1)).unwrap();
        // What the parser gives at its bound, the storage form holds.
        assert_eq!(parse_stored(&deepest.to_string()), Ok(deepest), "{before}");
        deep(around(MAX_DEPTH));
    }
    // A sum that starts with something as deep as `first` is, one level
    // more for each name added.
    let after = |first: &str, names: usize| format!("{first}{}", " + x".repeat(names));
    // With nothing inside it is one level, as a name is.
    assert!(parse(&after("f\"\"", MAX_DEPTH - 1)).is_ok());
    deep(after("f\"\"", MAX_DEPTH));
    // Its text is a part of it, and so is a value: two levels.
    for first in ["f\"a\"", "f\"{x}\"", "f\"a{x}\""] {
        let deepest = parse(&after(first, MAX_DEPTH - 2)).unwrap();
        assert_eq!(parse_stored(&deepest.to_string()), Ok(deepest), "{first}");
        deep(after(first, MAX_DEPTH - 1));
    }

    // The reader of the storage form counts the same.
    let around = |inner: &str, strings: usize| {
        let (before, after) = ("f\"{".repeat(strings), "}\"".repeat(strings));
        parse_stored(&format!("{before}{inner}{after}"))
    };
    for (inner, levels) in [("x", 1), ("f\"\"", 1), ("f\"a\"", 2), ("f\"{x}\"", 2)] {
        assert!(around(inner, MAX_DEPTH - levels).is_ok(), "{inner}");
        let error = around(inner, MAX_DEPTH - levels + 1).unwrap_err();
        assert_eq!(error.msg, "expression too deep", "{inner}");
    }
}
