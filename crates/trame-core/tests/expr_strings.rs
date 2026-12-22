//! Strings in expressions: the escapes of a string in double quotes.
//!
//! The escapes and their values are those the user guide of Kaitai Struct
//! gives (section 6.1, on literal strings). Every string here is written
//! for this file.

use trame_core::expr::{Env, EvalError, Expr, Value, eval, parse, parse_stored};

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
