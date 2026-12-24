//! Strings and bytes that a description makes, hands and chooses, as values
//! of a plan: descriptions lowered, and the plans run on bytes by the
//! reference engine.
//!
//! What an expression is is seen in the data as a field `same`, of no byte,
//! that is read only when a condition holds.

use trame_core::json::json;
use trame_core::lower::{Lowered, MAX_PIECES, lower};
use trame_core::model::{Library, Repeat};
use trame_core::plan::{self, Op};
use trame_ksy::check::check_alone;
use trame_ksy::import::import;

/// A description that means something. What is refused is not held to it:
/// a library that says more than Kaitai takes may be lowered.
fn library(source: &str) -> Library {
    let checked = check_alone(source);
    Library::alone(checked.unwrap_or_else(|wrong| panic!("{wrong}\n{source}")))
}

/// What is refused of a description, or `lowered`.
fn refused(source: &str) -> String {
    match lower(&Library::alone(import(source).unwrap())) {
        Ok(_) => "lowered".into(),
        Err(refused) => {
            let refused: Vec<String> = refused.iter().map(ToString::to_string).collect();
            refused.join(", ")
        }
    }
}

fn lowered(source: &str) -> Lowered {
    lower(&library(source)).unwrap_or_else(|refused| panic!("refused: {refused:?}\n{source}"))
}

/// The data a plan finds in these bytes, or `no match`.
fn data_of(lowered: &Lowered, input: &[u8]) -> String {
    match plan::run(&lowered.plan, input).unwrap() {
        Some(parsed) => json(lowered, &parsed, input).unwrap(),
        None => "no match".into(),
    }
}

/// How many times the rules of a plan write what makes bytes.
fn makes(lowered: &Lowered) -> usize {
    fn of(op: &Op) -> usize {
        match op {
            Op::Make { .. } => 1,
            Op::Seq(items) | Op::Choice(items) => items.iter().map(of).sum(),
            Op::Many { body, .. }
            | Op::Ahead(body)
            | Op::Not(body)
            | Op::Also(body)
            | Op::At { body, .. }
            | Op::Field { body, .. }
            | Op::Sub { body, .. } => of(body),
            Op::Switch { cases, default, .. } => {
                let cases = cases.iter().map(|case| of(&case.body));
                cases.sum::<usize>() + default.as_deref().map_or(0, of)
            }
            _ => 0,
        }
    }
    lowered.plan.rules.iter().map(|rule| of(&rule.body)).sum()
}

/// A description of a string `s` in an encoding, ended by a zero, a number
/// `n` of one byte, a string `d` of ASCII and bytes `b`, both ended by a
/// zero, whose field `same` is read when a condition holds.
fn asked_in(encoding: &str, cond: &str) -> String {
    let cond = cond.replace('\'', "''");
    format!(
        "meta:\n  id: t\n  endian: le\n  encoding: ASCII\n\
         seq:\n  - id: s\n    type: strz\n    encoding: {encoding}\n  - id: n\n    type: s1\n  \
         - id: d\n    type: strz\n  - id: b\n    terminator: 0\n  \
         - id: same\n    size: 0\n    if: '{cond}'\n"
    )
}

/// Whether a condition holds of these: nothing where they do not match.
fn holds(cond: &str, s: &str, n: i8, d: &str) -> Option<bool> {
    let input = [s.as_bytes(), &[0, n as u8], d.as_bytes(), b"\0\x41\x42\0"].concat();
    let data = data_of(&lowered(&asked_in("UTF-8", cond)), &input);
    (data != "no match").then(|| data.contains("\"same\""))
}

#[test]
fn a_string_that_is_made_is_measured() {
    assert_eq!(holds("(s + d).length == 5", "abc", 0, "12"), Some(true));
    assert_eq!(holds("(s + d).length == 5", "abc", 0, "123"), Some(false));
    assert_eq!(holds("(s + d).length == 0", "", 0, ""), Some(true));
    // In characters, not in bytes.
    assert_eq!(holds("(s + d).length == 5", "aéω", 0, "12"), Some(true));
    assert_eq!(
        holds("(s + '--' + d).length == 6", "ab", 0, "12"),
        Some(true)
    );
    assert_eq!(holds("s.reverse.length == 3", "aéω", 0, ""), Some(true));
    assert_eq!(
        holds("s.substring(1, 3).length == 2", "aéω", 0, ""),
        Some(true)
    );
    assert_eq!(
        holds("f\"{s}={n}\".length == 7", "abc", -12, ""),
        Some(true)
    );
}

#[test]
fn a_number_is_written_in_decimal() {
    let length = |n: i8, length: usize| holds(&format!("n.to_s.length == {length}"), "", n, "");
    assert_eq!(length(0, 1), Some(true));
    assert_eq!(length(7, 1), Some(true));
    assert_eq!(length(10, 2), Some(true));
    assert_eq!(length(127, 3), Some(true));
    assert_eq!(length(-1, 2), Some(true));
    assert_eq!(length(-128, 4), Some(true));
    assert_eq!(length(-128, 3), Some(false));
    for n in [-128, -1, 0, 1, 99, 127] {
        assert_eq!(holds("n.to_s.to_i == n", "", n, ""), Some(true), "{n}");
        assert_eq!(
            holds("(n * 1000).to_s.to_i == n * 1000", "", n, ""),
            Some(true)
        );
    }
}

/// Whether a condition holds of eight bytes: a number without a sign, then
/// the same with one.
fn wide(cond: &str, value: u64) -> Option<bool> {
    let source = format!(
        "meta:\n  id: t\n  endian: le\nseq:\n  - id: u\n    type: u8\n  - id: i\n    type: s8\n  \
         - id: same\n    size: 0\n    if: '{cond}'\n"
    );
    let input = [value.to_le_bytes(), value.to_le_bytes()].concat();
    let data = data_of(&lowered(&source), &input);
    (data != "no match").then(|| data.contains("\"same\""))
}

#[test]
fn a_number_of_64_bits_is_written_as_it_is_read() {
    assert_eq!(wide("u.to_s.length == 20", u64::MAX), Some(true));
    assert_eq!(wide("i.to_s.length == 2", u64::MAX), Some(true));
    assert_eq!(wide("u.to_s.length == 19", 1 << 63), Some(true));
    assert_eq!(wide("i.to_s.length == 20", 1 << 63), Some(true));
    // One that may be either is written as what it is.
    let either = "(i < 0 ? i : u).to_s.length";
    assert_eq!(wide(&format!("{either} == 2"), u64::MAX), Some(true));
    assert_eq!(wide(&format!("{either} == 1"), 5), Some(true));
    let other = "(i < 0 ? u : i).to_s.length";
    assert_eq!(wide(&format!("{other} == 20"), u64::MAX), Some(true));
    assert_eq!(wide(&format!("{other} == 1"), 5), Some(true));
}

#[test]
fn a_string_that_is_made_writes_a_number() {
    assert_eq!(holds("(d + '5').to_i == 1235", "", 0, "123"), Some(true));
    assert_eq!(holds("d.reverse.to_i == 321", "", 0, "123"), Some(true));
    assert_eq!(
        holds("d.substring(1, 3).to_i == 23", "", 0, "1234"),
        Some(true)
    );
    assert_eq!(
        holds("(s + d).to_i(16) == 0xab12", "ab", 0, "12"),
        Some(true)
    );
    assert_eq!(holds("('-' + d).to_i == -12", "", 0, "12"), Some(true));
    // One that writes none has no answer.
    assert_eq!(holds("(s + d).to_i == 0", "x", 0, "12"), None);
    assert_eq!(holds("d.reverse.to_i == 0", "", 0, ""), None);
    // It is asked only where it is used.
    let guarded = "s == '1' and (s + d).to_i == 112";
    assert_eq!(holds(guarded, "x", 0, "12"), Some(false));
    assert_eq!(holds(guarded, "1", 0, "12"), Some(true));
}

#[test]
fn a_part_is_between_places_that_are_worked_out() {
    let part = "s.substring(n, s.length).length";
    assert_eq!(holds(&format!("{part} == 2"), "aéω", 1, ""), Some(true));
    assert_eq!(holds(&format!("{part} == 0"), "aéω", 3, ""), Some(true));
    // A part that the string does not have whole.
    assert_eq!(holds(&format!("{part} == 0"), "aéω", 4, ""), None);
    assert_eq!(holds(&format!("{part} == 4"), "aéω", -1, ""), None);
    assert_eq!(holds("s.substring(2, n).length == 0", "abcd", 1, ""), None);
    let nested = "(s + d).substring(1, 4).reverse.substring(0, 2).length == 2";
    assert_eq!(holds(nested, "ab", 0, "12"), Some(true));
}

#[test]
fn bytes_are_read_as_text_and_text_is_written_as_bytes() {
    // `b` is two bytes, 0x41 and 0x42.
    assert_eq!(holds("b.to_s('ASCII').length == 2", "", 0, ""), Some(true));
    assert_eq!(
        holds("b.to_s('UTF-16LE').length == 1", "", 0, ""),
        Some(true)
    );
    assert_eq!(holds("b.to_s('UTF-32LE').length == 1", "", 0, ""), None);
    assert_eq!(
        holds("s.to_b('UTF-8').length == 5", "aéω", 0, ""),
        Some(true)
    );
    assert_eq!(
        holds("s.to_b('UTF-16BE').length == 6", "aéω", 0, ""),
        Some(true)
    );
    assert_eq!(
        holds("s.to_b('UTF-16BE')[3] == 0xe9", "aéω", 0, ""),
        Some(true)
    );
    assert_eq!(
        holds("s.to_b('UTF-16BE')[n] == 0xe9", "aéω", 3, ""),
        Some(true)
    );
    assert_eq!(holds("s.to_b('UTF-16BE')[n] == 0xe9", "aéω", 6, ""), None);
    assert_eq!(
        holds("s.to_b('UTF-16LE').first == 0x61", "aéω", 0, ""),
        Some(true)
    );
    assert_eq!(
        holds("s.to_b('UTF-16LE').last == 3", "aéω", 0, ""),
        Some(true)
    );
    assert_eq!(
        holds("s.to_b('UTF-16LE').max == 0xe9", "aéω", 0, ""),
        Some(true)
    );
    assert_eq!(
        holds("s.to_b('UTF-16LE').min == 0", "aéω", 0, ""),
        Some(true)
    );
    // What an encoding cannot write.
    assert_eq!(holds("s.to_b('ASCII').length == 5", "aéω", 0, ""), None);
    assert_eq!(
        holds("s.to_b('ASCII').length == 3", "abc", 0, ""),
        Some(true)
    );
    // Numbers that are worked out, each of which is a byte.
    let list = "[65, n + 64].to_s('ASCII').length == 2";
    assert_eq!(holds(list, "", 2, ""), Some(true));
    assert_eq!(holds(list, "", 64, ""), None);
    assert_eq!(holds(list, "", -65, ""), None);
}

#[test]
fn a_string_in_another_encoding_is_made_of_its_text() {
    let of = |cond: &str, s: &[u8]| {
        let input = [s, &[0, 0, 0, 0x31, 0, 0]].concat();
        let data = data_of(&lowered(&asked_in("UTF-16LE", cond)), &input);
        (data != "no match").then(|| data.contains("\"same\""))
    };
    let text = [0x61, 0, 0xe9, 0, 0x3d, 0xd8, 0, 0xde];
    assert_eq!(of("(s + d).length == 4", &text), Some(true));
    assert_eq!(of("(s + d).to_b('UTF-8').length == 8", &text), Some(true));
    // Half of a pair is no text.
    assert_eq!(of("(s + d).length == 4", &text[..6]), None);
}

#[test]
fn a_computed_instance_that_is_made_is_asked_as_what_it_makes() {
    let source = |cond: &str| {
        let instances = "instances:\n  full:\n    value: s + d\n  twice:\n    value: full + full\n";
        asked_in("UTF-8", cond) + instances
    };
    let holds = |cond: &str, s: &str, d: &str| {
        let input = [s.as_bytes(), &[0, 0], d.as_bytes(), &[0, 0]].concat();
        data_of(&lowered(&source(cond)), &input).contains("\"same\"")
    };
    assert!(holds("full.length == 3", "ab", "1"));
    assert!(holds("twice.length == 6", "ab", "1"));
    assert!(holds("full.to_i == 121", "12", "1"));
    assert!(holds("full.to_i(16) == 0xab1", "ab", "1"));
    assert!(holds("full.reverse.to_i == 21", "1", "2"));
    assert!(holds("full.to_b(\"UTF-8\")[1] == 0x62", "ab", "1"));
}

#[test]
fn what_is_made_of_itself_is_refused() {
    let source =
        asked_in("UTF-8", "full.length == 1") + "instances:\n  full:\n    value: s + full\n";
    assert_eq!(refused(&source), "t/same: instance/defined by itself");
}

#[test]
fn what_is_read_is_measured_without_being_made() {
    for cond in [
        "s.length == 1",
        "d.to_i == 1",
        "b.length == 1",
        "s == s",
        "s < s + 'a'",
    ] {
        assert_eq!(makes(&lowered(&asked_in("UTF-8", cond))), 0, "{cond}");
    }
    assert_eq!(
        makes(&lowered(&asked_in("UTF-8", "(s + d).length == 1"))),
        1
    );
    // As many changes as are made at once.
    let chain = |times| format!("(s{}).length == 1", ".reverse".repeat(times));
    assert_eq!(makes(&lowered(&asked_in("UTF-8", &chain(16)))), 1);
    assert_eq!(makes(&lowered(&asked_in("UTF-8", &chain(17)))), 2);
}

#[test]
fn a_string_is_joined_from_so_many_pieces() {
    let joined = |pieces: usize| {
        let parts = "{n}".repeat(pieces);
        asked_in("UTF-8", &format!("f\"{parts}\".length == {pieces}"))
    };
    let most = lowered(&joined(MAX_PIECES));
    assert!(data_of(&most, b"\0\x05\0\0").contains("\"same\""));
    assert_eq!(
        refused(&joined(MAX_PIECES + 1)),
        format!("t/same: expr/a string joined from more than {MAX_PIECES} pieces")
    );
}

/// Whether the field `same` is read of these bytes, and how many times the
/// plan writes what makes a value.
fn same(source: &str, input: &[u8]) -> (Option<bool>, usize) {
    let lowered = lowered(source);
    let data = data_of(&lowered, input);
    let same = (data != "no match").then(|| data.contains("\"same\""));
    (same, makes(&lowered))
}

const HEAD: &str = "meta:\n  id: t\n  endian: le\n  encoding: UTF-8\n";

#[test]
fn what_another_structure_makes_is_asked_of_it() {
    // By the structure that holds it, and by one that it holds.
    let below = format!(
        "{HEAD}seq:\n  - id: h\n    type: head\n  - id: same\n    size: 0\n    \
         if: h.full.length == 3 and h.full.to_i(16) == 0xab1\n\
         types:\n  head:\n    seq:\n      - id: a\n        type: strz\n      - id: b\n        \
         type: strz\n    instances:\n      full:\n        value: a + b\n"
    );
    assert_eq!(same(&below, b"ab\x001\0").0, Some(true));
    assert_eq!(same(&below, b"ab\x002\0").0, Some(false));
    let above = format!(
        "{HEAD}seq:\n  - id: a\n    type: strz\n  - id: b\n    type: strz\n  - id: body\n    \
         type: body\ninstances:\n  full:\n    value: a + b\n\
         types:\n  body:\n    seq:\n      - id: same\n        size: 0\n        \
         if: _parent.full.length == 3 and _root.full.reverse.to_i == 21\n"
    );
    assert_eq!(same(&above, b"1\x002\0").0, Some(false));
    assert_eq!(same(&above, b"12\0\0").0, Some(false));
    assert_eq!(same(&above, b"01\x002\0").0, Some(false));
    assert_eq!(same(&above, b"1\x0020\0").0, Some(true));
    assert_eq!(same(&above, b"12\x000\0").0, Some(true));
}

#[test]
fn what_cannot_be_made_is_no_match_only_where_it_is_used() {
    let below = |cond: &str| {
        format!(
            "{HEAD}seq:\n  - id: n\n    type: u1\n  - id: s\n    type: strz\n  - id: body\n    \
             type: body\ninstances:\n  part:\n    value: s.substring(0, 2)\n\
             types:\n  body:\n    seq:\n      - id: same\n        size: 0\n        if: {cond}\n"
        )
    };
    // Made in the structure that asks for it, and in the one above, which
    // hands it whether it is used or not.
    for part in ["_parent.s.substring(0, 2)", "_parent.part"] {
        let source = below(&format!("_parent.n == 2 and {part}.length == 2"));
        assert_eq!(same(&source, b"\x02ab\0").0, Some(true), "{part}");
        assert_eq!(same(&source, b"\x02a\0").0, None, "{part}");
        assert_eq!(same(&source, b"\x01a\0").0, Some(false), "{part}");
    }
    // Where it starts and how many bytes it is are handed together.
    let source = below("_parent.part.reverse.to_i == 21");
    assert_eq!(same(&source, b"\x02123\0"), (Some(true), 2));
}

/// The description of a number, a string and a field read under a
/// condition, with these instances.
fn choosing(cond: &str, instances: &str) -> String {
    format!(
        "{HEAD}seq:\n  - id: n\n    type: u1\n  - id: s\n    type: strz\n  - id: same\n    \
         size: 0\n    if: '{cond}'\ninstances:\n  part:\n    value: s.substring(0, 2)\n{instances}"
    )
}

#[test]
fn a_value_is_made_only_where_its_condition_holds() {
    // Whether what is chosen is a number or a string.
    for cond in [
        "n == 2 ? part.length == 2 : s.reverse.length == 1",
        "(n == 2 ? part : s.reverse).reverse.length == n",
        r#"(s + (n == 2 ? part : s.reverse)).length == n + n"#,
        r#"(s + (n != 2 ? s.reverse : part)).length == n + n"#,
    ] {
        let source = choosing(cond, "");
        assert_eq!(same(&source, b"\x02ab\0").0, Some(true), "{cond}");
        assert_eq!(same(&source, b"\x02a\0").0, None, "{cond}");
        assert_eq!(same(&source, b"\x01a\0").0, Some(true), "{cond}");
        assert_eq!(same(&source, b"\x01ab\0").0, Some(false), "{cond}");
    }
    // One that was made under a condition is made again outside it.
    let source = choosing("(n == 2 and part.length == 1) or part.length == 2", "");
    assert_eq!(same(&source, b"\x02ab\0"), (Some(true), 2));
    assert_eq!(same(&source, b"\x01ab\0"), (Some(true), 2));
    // An instance whose `if` does not hold has no value, and nothing is
    // made of it.
    let source = choosing(
        "n == 3 or some.reverse.length == 2",
        "  some:\n    value: part\n    if: n == 2\n",
    );
    assert_eq!(same(&source, b"\x02ab\0").0, Some(true));
    assert_eq!(same(&source, b"\x01ab\0").0, None);
    assert_eq!(same(&source, b"\x03a\0").0, Some(true));
}

#[test]
fn a_string_is_made_in_each_round_of_a_loop() {
    let source = format!(
        "{HEAD}seq:\n  - id: items\n    type: item\n    repeat: eos\n\
         types:\n  item:\n    seq:\n      - id: s\n        type: strz\n      - id: body\n        \
         size: f\"{{s}}{{s.reverse}}\".length\n"
    );
    let data = data_of(&lowered(&source), b"ab\0wxyza\0vw\0c\x0045");
    let items: Vec<&str> = data.matches("body").collect();
    assert_eq!(items.len(), 4, "{data}");
    // What all the rounds make is bounded as what a run decodes is.
    let doubled = |levels: usize| {
        let mut source = format!("{HEAD}seq:\n  - id: s\n    size-eos: true\n    type: str\n");
        source += "  - id: same\n    size: 0\n";
        source += &format!("    if: p{levels}.length > 0\ninstances:\n  p0:\n    value: s + s\n");
        for level in 1..=levels {
            source += &format!("  p{level}:\n    value: p{0} + p{0}\n", level - 1);
        }
        source
    };
    let input = vec![b'a'; 1 << 16];
    assert_eq!(same(&doubled(3), &input).0, Some(true));
    let most = (4 << 20) + 16 * (1 << 16);
    assert_eq!(
        plan::run(&lowered(&doubled(6)).plan, &input),
        Err(plan::Error::TooMuchDecoded { most })
    );
}

#[test]
fn a_made_value_that_is_not_there_is_like_no_other() {
    let is = |cond: &str, input: &[u8]| {
        let source = choosing(cond, "  some:\n    value: s.reverse\n    if: n == 2\n");
        same(&source, input).0
    };
    for (cond, there) in [
        ("some == s", true),
        ("some <= s", true),
        ("some < s", false),
        ("s == some", true),
        ("some + s == s + s", true),
        (r#"some == "aba""#, true),
        (r#"some > "ab""#, true),
    ] {
        assert_eq!(is(cond, b"\x02aba\0"), Some(there), "{cond}");
        // As one that is read: only `!=` holds of it. Nothing is made of
        // it, which is no match.
        let without = (cond != "some + s == s + s").then_some(false);
        assert_eq!(is(cond, b"\x01aba\0"), without, "{cond}");
    }
    // So is one that names what is read.
    let named = "  kept:\n    value: s\n    if: n == 2\n";
    for cond in ["kept == s", r#"kept == "aba""#, r#"kept > "ab""#] {
        let source = choosing(cond, named);
        assert_eq!(same(&source, b"\x02aba\0"), (Some(true), 0), "{cond}");
        assert_eq!(same(&source, b"\x01aba\0"), (Some(false), 0), "{cond}");
    }
    // And one that names what is written.
    let named = "  kept:\n    value: '\"aba\"'\n    if: n == 2\n";
    for cond in ["kept == s", "kept < s"] {
        let source = choosing(cond, named);
        assert_eq!(same(&source, b"\x02abb\0").0, Some(cond == "kept < s"));
        assert_eq!(same(&source, b"\x02aba\0").0, Some(cond == "kept == s"));
        assert_eq!(same(&source, b"\x01aba\0").0, Some(false), "{cond}");
        assert_eq!(same(&source, b"\x01abb\0").0, Some(false), "{cond}");
    }
    assert_eq!(is("some != s", b"\x02aba\0"), Some(false));
    assert_eq!(is("some != s", b"\x01aba\0"), Some(true));
    // One that is made of itself is refused.
    let source = choosing("some == s", "  some:\n    value: (s + some).reverse\n");
    assert_eq!(refused(&source), "t/same: instance/defined by itself");
}

/// A description of a string `s`, a number `n` and bytes `b`, whose last
/// field is read as a type that is handed this, with these types.
fn handing(field: &str, types: &str) -> String {
    format!(
        "{HEAD}seq:\n  - id: s\n    type: strz\n  - id: n\n    type: u1\n  - id: b\n    \
         size: 2\n  - id: x\n    type: '{field}'\n{types}"
    )
}

#[test]
fn a_parameter_is_handed_on_and_asked_from_outside() {
    // From one type to another.
    let on = |arg: &str| {
        handing(
            &format!("one({arg})"),
            "types:\n  one:\n    params:\n      - id: p\n        type: str\n    seq:\n      \
             - id: y\n        type: two(p)\n  two:\n    params:\n      - id: q\n        type: str\n    \
             seq:\n      - id: same\n        size: 0\n        if: q.length == 2 and q == _root.b.to_s(\"ASCII\")\n",
        )
    };
    let cases = [("s", 0), ("s.reverse", 1), ("s + \"\"", 1)];
    for (arg, makes) in cases {
        let found = |input: &[u8]| same(&on(arg), input);
        let palindrome = found(b"aa\0\x01aa");
        assert_eq!(palindrome.0, Some(true), "{arg}");
        assert!(palindrome.1 > makes, "{arg}");
        let straight = !arg.contains("reverse");
        assert_eq!(found(b"ab\0\x01ab").0, Some(straight), "{arg}");
        assert_eq!(found(b"ab\0\x01ba").0, Some(!straight), "{arg}");
        assert_eq!(found(b"aba\0\x01ab").0, Some(false), "{arg}");
    }

    // Of a structure that was handed it.
    let source = format!(
        "{HEAD}seq:\n  - id: s\n    type: strz\n  - id: x\n    type: one(s.reverse)\n  \
         - id: same\n    size: 0\n    if: 'x.p.length == 2 and x.p == \"ab\" and x.q.length == 3'\n\
         types:\n  one:\n    params:\n      - id: p\n        type: str\n    seq:\n      \
         - id: c\n        type: u1\n    instances:\n      q:\n        value: p + \"c\"\n"
    );
    assert_eq!(same(&source, b"ba\0\0").0, Some(true));
    assert_eq!(same(&source, b"ab\0\0").0, Some(false));
    assert_eq!(same(&source, b"baa\0\0").0, Some(false));
    // And of the structure above.
    let source = handing(
        "one(s + s)",
        "types:\n  one:\n    params:\n      - id: p\n        type: str\n    seq:\n      \
         - id: y\n        type: two\n  two:\n    seq:\n      - id: same\n        size: 0\n        \
         if: _parent.p.length == 4 and _parent.p == \"abab\"\n",
    );
    assert_eq!(same(&source, b"ab\0\x01..").0, Some(true));
    assert_eq!(same(&source, b"ba\0\x01..").0, Some(false));
}

#[test]
fn one_value_is_handed_for_two_parameters() {
    let source = |first: &str, second: &str| {
        handing(
            "one(s.reverse, s.reverse)",
            &format!(
                "types:\n  one:\n    params:\n      - id: p\n        type: str\n      - id: q\n        \
                 type: str\n    seq:\n      - id: first\n        size: 0\n        if: '{first}'\n      \
                 - id: same\n        size: 0\n        if: '{second}'\n"
            ),
        )
    };
    // Each is compared with constants of its own.
    let source = source(
        r#"p == "ab" or p == "x""#,
        r#"q == "ba" or q == "ab" or q.length == 3"#,
    );
    let lowered = lowered(&source);
    // It is made once.
    assert_eq!(makes(&lowered), 1);
    for (s, first, second) in [
        ("ba", true, true),
        ("ab", false, true),
        ("x", true, false),
        ("xyz", false, true),
        ("xy", false, false),
    ] {
        let data = data_of(&lowered, &[s.as_bytes(), b"\0\x01.."].concat());
        assert_eq!(data.contains("first"), first, "{s}: {data}");
        assert_eq!(data.contains("same"), second, "{s}: {data}");
    }
}

#[test]
fn what_is_handed_is_worked_out_past_the_bytes_that_it_is_handed_with() {
    let source = |field: &str, ty: &str, arg: &str, same: &str| {
        format!(
            "{HEAD}seq:\n  - {{id: n, type: u1}}\n  - {{id: x, {field} type: 'one({arg})'}}\n\
             types:\n  one:\n    params: [{{id: p, type: {ty}}}]\n    \
             seq: [{{id: same, size: 0, if: 'p == {same}'}}]\n"
        )
    };
    // Where the stream is then: past the bytes that are found first, and
    // past what ends them.
    for (field, there) in [
        ("", 1),
        ("size: 2,", 3),
        ("size: 2, process: xor(1),", 3),
        ("terminator: 0,", 4),
        ("terminator: 0, consume: false,", 3),
    ] {
        for (ty, arg, wanted) in [
            ("str", "_io.pos.to_s", format!("\"{there}\"")),
            ("str", "\"<\" + _io.pos.to_s", format!("\"<{there}\"")),
            (
                "str",
                "n == 7 ? _io.pos.to_s : \"?\"",
                format!("\"{there}\""),
            ),
            (
                "bytes",
                "_io.pos.to_s.to_b(\"ASCII\")",
                format!("[{}]", 48 + there),
            ),
        ] {
            let read = |wanted: &str| same(&source(field, ty, arg, wanted), b"\x07ab\0cd").0;
            assert_eq!(read(&wanted), Some(true), "{field} {arg}");
            let other = wanted.replace(&there.to_string(), &(there + 1).to_string());
            let other = other.replace(&(48 + there).to_string(), "48");
            assert_eq!(read(&other), Some(false), "{field} {arg}");
        }
    }
}

#[test]
fn an_argument_that_cannot_be_made_is_no_match_where_it_is_used() {
    let source = |cond: &str| {
        handing(
            "one(n == 0 ? s : s.substring(0, 2), n)",
            &format!(
                "types:\n  one:\n    params:\n      - id: p\n        type: str\n      - id: n\n        \
                 type: u1\n    seq:\n      - id: same\n        size: 0\n        if: '{cond}'\n"
            ),
        )
    };
    let cond = "n == 2 and p.length == 2";
    assert_eq!(same(&source(cond), b"ab\0\x02..").0, Some(true));
    assert_eq!(same(&source(cond), b"ab\0\x01..").0, Some(false));
    assert_eq!(same(&source(cond), b"a\0\x02..").0, None);
    // It is not used, and it is only said that it is not there.
    assert_eq!(same(&source(cond), b"a\0\x01..").0, Some(false));
    // Nothing is made of what the type does not ask.
    assert_eq!(same(&source("n == 1"), b"a\0\x01.."), (Some(true), 0));
    // Handed twice and made once, it is not there for either.
    let twice = source("n == 1 and p.length == 2 or n == 2 and q.length == 2")
        .replace(
            "one(n == 0 ? s : s.substring(0, 2), n)",
            "one(part, n, part)",
        )
        .replace(
            "    seq:\n      - id: same",
            "      - id: q\n        type: str\n    seq:\n      - id: same",
        )
        + "instances:\n  part:\n    value: s.substring(0, 2)\n";
    for n in 0..3 {
        let there = [b"ab\0", &[n][..], b".."].concat();
        assert_eq!(same(&twice, &there), (Some(n != 0), 1), "{n}");
        let expected = (n == 0).then_some(false);
        let not_there = [b"a\0", &[n][..], b".."].concat();
        assert_eq!(same(&twice, &not_there).0, expected, "{n}");
    }
}

#[test]
fn what_is_handed_that_is_no_text_is_refused_where_text_is_asked() {
    // One field hands bytes, and another a number, to a parameter that
    // does not say what it is: it is never taken for 0.
    let source = handing(
        "one(b)",
        "  - id: z\n    type: one(n)\n\
         types:\n  one:\n    params:\n      - id: p\n    seq:\n      - id: same\n        size: 0\n        \
         if: p.length == 2\n",
    );
    assert_eq!(refused(&source), "t/z: expr/method: length");
    let compared = source.replace("p.length == 2", "p == [0x61, 0x62]");
    let found = refused(&compared);
    assert_eq!(found, "t/z: expr/a number compared with bytes");
    // A string where bytes are asked, and a parameter that is itself.
    let mixed = handing(
        "one(s)",
        "types:\n  one:\n    params:\n      - id: p\n        type: str\n    seq:\n      \
         - id: same\n        size: 0\n        if: p == [0x61, 0x62]\n",
    );
    assert_eq!(
        refused(&mixed),
        "t::one/same: expr/a string compared with bytes"
    );
    let itself = handing(
        "one(s)",
        "types:\n  one:\n    params:\n      - id: p\n        type: str\n    seq:\n      \
         - id: more\n        type: u1\n      - id: next\n        type: one(p)\n        if: more != 0\n      - id: same\n        \
         size: 0\n        if: p.length == 2\n",
    );
    assert_eq!(same(&itself, b"ab\0\x01..\x01\0").0, Some(true));
    // One that is longer each time is made each time.
    let longer = itself.replace("one(p)", "one(p + \"a\")");
    assert_eq!(same(&longer, b"\0\x01..\x01\x01\0").0, Some(true));
    assert_eq!(same(&longer, b"aaa\0\x01..\x01\x01\0").0, Some(false));
}

#[test]
fn a_parameter_that_says_nothing_is_what_it_is_handed_through_so_many_types() {
    // The first type hands `b` on, and the last asks for its first byte.
    let through = |types: usize| {
        let mut source = handing("t1(b)", "types:\n");
        for at in 1..=types {
            source += &format!("  t{at}:\n    params:\n      - id: p\n    seq:\n");
            source += &match at == types {
                true => "      - id: same\n        size: 0\n        if: p[0] == 0x2e\n".into(),
                false => format!("      - id: y\n        type: t{}(p)\n", at + 1),
            };
        }
        source
    };
    for types in [1, 2, 60] {
        assert_eq!(same(&through(types), b"\0\x01..").0, Some(true));
        assert_eq!(same(&through(types), b"\0\x01a.").0, Some(false));
    }
    // Through more, it is no longer known to be bytes: an error, and no
    // wrong value.
    let found = refused(&through(80));
    let expected = [
        "t::t64/y: expr/parameter that is not an integer",
        "t::t80/same: expr/element of a parameter",
    ];
    assert_eq!(found, expected.join(", "));
}

#[test]
fn a_type_is_handed_each_element_of_an_array() {
    let source = format!(
        "{HEAD}seq:\n  - id: n\n    type: u1\n  - id: names\n    type: strz\n    repeat: expr\n    \
         repeat-expr: n\n  - id: x\n    type: 'one(names[_index], names[_index] + \"!\")'\n    \
         repeat: expr\n    repeat-expr: n\n\
         types:\n  one:\n    params:\n      - id: p\n        type: str\n      - id: q\n        \
         type: str\n    seq:\n      - id: same\n        size: 'p == \"ab\" and q > \"ab\" ? 1 : 0'\n      \
         - id: len\n        size: p.length + q.length\n"
    );
    let data = data_of(&lowered(&source), b"\x03a\0ab\0\x00123\x07450678");
    let expected = concat!(
        r#"{"n":3,"names":["a","ab",""],"#,
        r#""x":[{"same":"","len":"313233"},{"same":"07","len":"3435303637"},"#,
        r#"{"same":"","len":"38"}]}"#
    );
    assert_eq!(data, expected);
}

#[test]
fn while_an_array_is_read_its_elements_are_those_read_so_far() {
    let array = |keys: &str| {
        let source = format!(
            "{HEAD}seq:\n  - id: a\n    type: strz\n{keys}  - id: x\n    size: a.size\n  \
             - id: rest\n    size-eos: true\n"
        );
        lowered(&source)
    };
    let sizes = |lowered: &Lowered, input: &[u8]| {
        let data = data_of(lowered, input);
        let x = data.split("\"x\":\"").nth(1)?;
        Some(x.find('"').unwrap() / 2)
    };
    // The one that was just read counts, and each of those before it.
    let until = |cond: &str| {
        let found = array(&format!("    repeat: until\n    repeat-until: '{cond}'\n"));
        [&b"b\0bb\0a\0aa\0......"[..], b"bb\0aa\0b\0bb\0......"].map(|input| sizes(&found, input))
    };
    assert_eq!(until("a.min == \"a\""), [Some(3), None]);
    assert_eq!(until("a.max.length == 2"), [Some(2), Some(1)]);
    assert_eq!(until("_ < a.first"), [Some(3), Some(2)]);
    assert_eq!(
        until("_index > 0 and a[_index - 1].length == 1"),
        [Some(2), Some(4)]
    );
    assert_eq!(until("a[_index].length == 1"), [Some(1), Some(3)]);
    // What says how one is read knows those before it.
    let source = |size: &str| {
        format!(
            "{HEAD}seq:\n  - id: a\n    size: '_index == 0 ? 1 : {size}'\n    repeat: expr\n    \
             repeat-expr: 3\n"
        )
    };
    let sized = |size: &str| data_of(&lowered(&source(size)), b"\x02\x01\x03456789");
    for (size, expected) in [
        ("a[_index - 1].last + 0", ["02", "0103", "343536"]),
        ("a[_index - 1].length + 1", ["02", "0103", "343536"]),
        ("a.last.length + 1", ["02", "0103", "343536"]),
        ("a.max.first + 0", ["02", "0103", "3435"]),
        ("a.min.first + 0", ["02", "0103", "34"]),
    ] {
        let quoted = expected.map(|bytes| format!("\"{bytes}\"")).join(",");
        assert_eq!(sized(size), format!("{{\"a\":[{quoted}]}}"), "{size}");
    }
    // The first has none before it.
    for size in ["a[_index - 1].length", "a.last.length", "a.min.length"] {
        let alone = source(size).replace("_index == 0 ? 1 : ", "");
        assert_eq!(
            data_of(&lowered(&alone), b"\x01\x01\x01"),
            "no match",
            "{size}"
        );
    }
    // Any other would be read again, and would have to be to say its own
    // size: it is written down.
    assert_eq!(sized("a[0].length"), r#"{"a":["02","01","03"]}"#);
}

#[test]
fn the_least_of_strings_is_kept_as_they_are_read() {
    let asked = |encoding: &str, cond: &str| {
        format!(
            "{HEAD}seq:\n  - id: n\n    type: u1\n  - id: a\n    type: str\n    size: 2\n    \
             encoding: {encoding}\n    repeat: eos\n  - id: same\n    size: 0\n    if: '{cond}'\n"
        )
    };
    // Two slots for it, and nothing made: the bytes say the order.
    let found = lowered(&asked("UTF-8", "a.min == \"ab\""));
    assert_eq!(makes(&found), 0);
    // Written again in UTF-8 where they do not.
    let found = lowered(&asked("UTF-16LE", "a.min == \"b\""));
    assert_eq!(makes(&found), 1);
    // One that is no text leaves the array with none, whatever follows,
    // and only for who asks for it.
    let source = asked("UTF-16LE", "n == 0 or a.min == \"b\"");
    for (input, asking) in [
        (&b"b\0c\0"[..], Some(true)),
        (b"c\0b\0", Some(true)),
        (b"c\0a\0b\0", Some(false)),
        (b"\x00\xd8b\0c\0", None),
        (b"b\0\x00\xd8c\0", None),
        (b"c\0b\0\x00\xd8", None),
        (b"", None),
    ] {
        let found = [0, 1].map(|n| same(&source, &[&[n][..], input].concat()).0);
        assert_eq!(found, [Some(true), asking], "{input:02x?}");
    }
    // Of as many as can be read, the one that fails would have moved it.
    let mut many = library(&asked("UTF-8", "a.min == \"ab\""));
    many.roots[0].seq[1].repeat = Some(Repeat::Many { min: 0 });
    let refused = lower(&many).expect_err("a refusal");
    let why: Vec<_> = refused.iter().map(|one| one.to_string()).collect();
    assert_eq!(why, ["t/same: expr/array: min of as many as read"]);
}

#[test]
fn contents_that_are_repeated_are_found_as_what_is_read() {
    let source = |cond: &str| {
        format!(
            "{HEAD}seq:\n  - id: n\n    type: s1\n  - id: a\n    contents: [1, 2]\n    \
             repeat: eos\n  - id: same\n    size: 0\n    if: '{cond}'\n"
        )
    };
    let two = |n: i8| [n as u8, 1, 2, 1, 2];
    for (cond, expected) in [
        ("a[n].length == 2", [None, Some(true), Some(true), None]),
        ("a[n][1] == 2", [None, Some(true), Some(true), None]),
        ("a[1][n] == 1", [None, Some(true), Some(false), None]),
        ("a[n] == [1, 2]", [None, Some(true), Some(true), None]),
        ("a[n] > [1, 3]", [None, Some(false), Some(false), None]),
        ("a.min == a.max", [Some(true); 4]),
        ("a.min[n + 1] == 1", [Some(true), Some(false), None, None]),
        (
            "a.last.to_s(\"ASCII\") == \"\\u0001\\u0002\"",
            [Some(true); 4],
        ),
    ] {
        let found = [-1, 0, 1, 2].map(|n| same(&source(cond), &two(n)).0);
        assert_eq!(found, expected, "{cond}");
    }
    // An array of none has no least.
    assert_eq!(same(&source("a.min == [1, 2]"), &[0]).0, None);
    assert_eq!(
        same(&source("a.size == 0 or a.min == [1, 2]"), &[0]).0,
        Some(true)
    );
}

#[test]
fn an_element_of_an_array_that_is_read_later_is_found_in_the_end() {
    // The size of what the first structure reads at the start is asked of
    // an array that follows it.
    let source = |size: &str| {
        format!(
            "{HEAD}seq:\n  - id: child\n    type: child\n  - id: a\n    type: strz\n    \
             repeat: expr\n    repeat-expr: 3\ntypes:\n  child:\n    seq:\n      - id: n\n        \
             type: u1\n    instances:\n      body:\n        pos: 0\n        size: '{size}'\n"
        )
    };
    let body = |lowered: &Lowered, n: u8| {
        let data = data_of(lowered, &[&[n][..], b"bbb\0a\0cc\0"].concat());
        let body = data.split("\"body\":\"").nth(1)?;
        Some(body.find('"').unwrap() / 2)
    };
    for (size, expected) in [
        ("_parent.a[n].length", [Some(3), Some(1), Some(2), None]),
        ("_parent.a[n - 1].length", [None, Some(3), Some(1), Some(2)]),
        ("_parent.a.min.length", [Some(1); 4]),
        ("_parent.a.max.length", [Some(2); 4]),
        (
            "_parent.a[n] < \"b\" ? 4 : 5",
            [Some(5), Some(4), Some(5), None],
        ),
        ("_parent.a.last.length", [Some(2); 4]),
        ("_parent.a.first.length", [Some(3); 4]),
    ] {
        let found = lowered(&source(size));
        assert_eq!(found.unread, [""; 0], "{size}");
        assert_eq!([0, 1, 2, 3].map(|n| body(&found, n)), expected, "{size}");
    }
}

#[test]
fn an_array_that_is_not_read_has_no_element() {
    let source = |cond: &str| {
        format!(
            "{HEAD}seq:\n  - id: n\n    type: s1\n  - id: a\n    type: strz\n    \
             repeat: expr\n    repeat-expr: 2\n    if: n > 0\n  - id: same\n    size: 0\n    \
             if: '{cond}'\n"
        )
    };
    for cond in [
        "a[n - 1] == \"x\"",
        "a.min == \"x\"",
        "a[0].length == 1",
        "a.last < \"y\"",
    ] {
        let found = [0, 1].map(|n| same(&source(cond), &[n, b'x', 0, b'y', 0]).0);
        assert_eq!(found[0], None, "{cond}");
        assert!(found[1].is_some(), "{cond}");
        let guarded = source(&format!("n > 0 and {cond}"));
        assert_eq!(same(&guarded, &[0]).0, Some(false), "{cond}");
    }
}

#[test]
fn what_an_element_that_is_a_value_cannot_be_asked_is_refused_by_name() {
    let source = |keys: &str, cond: &str| {
        format!(
            "{HEAD}seq:\n  - id: n\n    type: u1\n  - id: s\n    type: strz\n  - id: a\n{keys}    \
             repeat: expr\n    repeat-expr: 3\n  - id: same\n    size: 0\n    if: '{cond}'\n"
        )
    };
    let strings = |cond: &str| refused(&source("    type: strz\n", cond));
    // The elements of a list are all bytes or all strings.
    assert_eq!(
        strings("[s, a[0].to_b(\"UTF-8\")][n].length == 1"),
        "t/same: expr/element of a list at a place that is not a constant, \
         asked for more than its number"
    );
    // An encoding that is not known, only where it is needed.
    let unknown = "    type: strz\n    encoding: EBCDIC\n";
    assert_eq!(
        refused(&source(unknown, "a[n].length == 1")),
        "t/same: encoding/EBCDIC"
    );
}

#[test]
fn an_element_that_the_least_before_it_sizes_is_asked_for_by_its_place() {
    let source = format!(
        "{HEAD}seq:\n  - id: n\n    type: u1\n  - id: a\n    \
         size: '_index > 0 and a.min == [1] ? 2 : 1'\n    repeat: expr\n    repeat-expr: 3\n  \
         - id: same\n    size: 0\n    if: 'a[n].length == 1'\n"
    );
    // The least is 1 from the first on, or from the second.
    for (from, alone) in [
        ([1, 2], [true, false, false]),
        ([2, 1], [true, true, false]),
    ] {
        let is = |n: usize| same(&source, &[&[n as u8][..], &from, &[3, 4, 5]].concat()).0;
        assert_eq!([0, 1, 2].map(is), alone.map(Some), "{from:?}");
    }
}

#[test]
fn one_of_two_arrays_gives_an_element_of_that_one() {
    let source = |cond: &str| {
        format!(
            "{HEAD}seq:\n  - id: n\n    type: u1\n  - id: a\n    type: strz\n    \
             repeat: expr\n    repeat-expr: 3\n  - id: b\n    type: strz\n    \
             encoding: UTF-16LE\n    repeat: expr\n    repeat-expr: 2\n  - id: same\n    \
             size: 0\n    if: '{cond}'\n"
        )
    };
    let read = |n: u8| [&[n][..], b"q\0ab\0z\0a\0\0\0c\0d\0\0\0"].concat();
    for (cond, expected) in [
        (
            "(n < 2 ? a : b)[n] == \"ab\"",
            [Some(false), Some(true), None],
        ),
        (
            "(n > 1 ? a : b)[n] == \"z\"",
            [Some(false), Some(false), Some(true)],
        ),
        ("(n > 1 ? a : b)[1].length == 2", [Some(true); 3]),
        (
            "(n > 1 ? a : b).first > \"b\"",
            [Some(false), Some(false), Some(true)],
        ),
        (
            "(n > 1 ? a : b).last == \"z\"",
            [Some(false), Some(false), Some(true)],
        ),
        (
            "(n > 1 ? a : b).max == \"cd\"",
            [Some(true), Some(true), Some(false)],
        ),
        (
            "(n > 1 ? a : b).min == \"a\"",
            [Some(true), Some(true), Some(false)],
        ),
    ] {
        let found = [0, 1, 2].map(|n| same(&source(cond), &read(n)).0);
        assert_eq!(found, expected, "{cond}");
    }
}

#[test]
fn an_element_of_an_array_in_an_element_is_a_value() {
    // What says how an element is read may be any value of its structure.
    let source = |cond: &str| {
        format!(
            "{HEAD}seq:\n  - id: n\n    type: u1\n  - id: h\n    type: one\n  - id: hs\n    \
             type: one\n    repeat: expr\n    repeat-expr: 2\n  - id: same\n    size: 0\n    \
             if: '{cond}'\ntypes:\n  one:\n    seq:\n      - id: w\n        type: strz\n      \
             - id: a\n        size: 'f\"0{{w.substring(0, 1)}}\".to_i'\n        repeat: expr\n        \
             repeat-expr: 'f\"0{{w}}\".length'\n      - id: b\n        type: strz\n        \
             repeat: expr\n        repeat-expr: 2\n"
        )
    };
    let read = b"\x012\0abcdx\0y\x003\0abcdefr\0s\x001\0qvu\0st\0";
    for (cond, expected) in [
        ("h.a[n].length == 2 and h.a[n] == [0x63, 0x64]", true),
        ("h.a[n - 1] < h.a[n] and h.a[n].last == 0x64", true),
        ("h.b[n] == \"y\" and h.b[0] == \"x\"", true),
        ("hs[n].a[n] == [0x76]", true),
        ("hs[0].a[1] == [0x64, 0x65, 0x66]", true),
        ("hs[n].b[0] == \"u\"", true),
        ("hs[n].b[1] == \"s\"", false),
        ("hs[1].b[1] == \"st\" and hs[0].b[1] == \"s\"", true),
        ("hs[n].b.last == \"st\"", true),
        ("hs[n].b.first == \"r\"", false),
        ("hs.last.b.last.length == 2", true),
        ("hs[n - 1].b.max == \"s\"", true),
        ("hs[n].b[n].substring(1, 2) == \"t\"", true),
    ] {
        assert_eq!(same(&source(cond), read).0, Some(expected), "{cond}");
    }
}

#[test]
fn a_byte_of_the_last_element_of_another_array_is_handed() {
    let source = |cond: &str| {
        format!(
            "{HEAD}seq:\n  - id: a\n    size: 2\n    repeat: expr\n    repeat-expr: 2\n  \
             - id: x\n    type: one\ntypes:\n  one:\n    seq:\n      - id: same\n        \
             size: 0\n        if: '{cond}'\n"
        )
    };
    // The rule is handed the byte and whether there is one, and not where
    // the element is.
    for cond in ["_parent.a.last[1] == 0x64", "_root.a.last[0] == 0x63"] {
        assert_eq!(same(&source(cond), b"abcd").0, Some(true), "{cond}");
        let rules = lowered(&source(cond)).plan.rules;
        let handed = rules.iter().map(|rule| rule.params).max();
        assert_eq!(handed, Some(2), "{cond}");
    }
}

#[test]
fn a_list_may_have_a_value_that_is_not_there() {
    let source = |cond: &str| {
        format!(
            "{HEAD}seq:\n  - id: n\n    type: s1\n  - id: s\n    type: strz\n  - id: x\n    \
             type: strz\n    if: n < 0\n  - id: same\n    size: 0\n    if: '{cond}'\n"
        )
    };
    for (cond, expected) in [
        // It is like no other, and nothing more can be asked of it.
        ("[x, s][n] == s", [Some(false), Some(true), None]),
        ("[x, s][n] != s", [Some(true), Some(false), None]),
        ("[x, s][n] == \"ab\"", [Some(false), Some(true), None]),
        ("[x, s][n].length == 2", [None, Some(true), None]),
        ("[x, s + s][n].length == 4", [None, Some(true), None]),
        ("[x, s].last == s", [Some(true); 3]),
        ("[x, s].first == s", [Some(false); 3]),
        // It has no place among the others.
        ("[x, s].min == s", [None; 3]),
        ("[s, x].max == s", [None; 3]),
        ("[s, s + s].max == s + s", [Some(true); 3]),
    ] {
        let found = [0, 1, 2].map(|n| same(&source(cond), &[n, b'a', b'b', 0]).0);
        assert_eq!(found, expected, "{cond}");
    }
    // Which it is once it is there.
    let read = [255, b'a', b'b', 0, b'c', 0];
    assert_eq!(same(&source("[x, s].max == x"), &read).0, Some(true));
}

#[test]
fn a_choice_has_cases_that_are_worked_out() {
    // In each element of an array, on what is handed, and seen again as
    // the type that was read.
    let source = format!(
        "{HEAD}seq:\n  - id: a\n    type: strz\n  - id: b\n    type: strz\n  - id: x\n    \
         type: 'one(both, b)'\n    repeat: expr\n    repeat-expr: 3\n  \
         - id: last\n    size: x[2].y.as<two>.v\ninstances:\n  both:\n    value: a + b\n\
         types:\n  one:\n    params:\n      - id: p\n        type: str\n      - id: q\n        \
         type: str\n    seq:\n      - id: name\n        type: strz\n      - id: y\n        \
         type:\n          switch-on: name\n          cases:\n            p: two\n            \
         _: u1\n            q: u2\n            '\"z\"': u4\n  two:\n    seq:\n      \
         - id: v\n        type: u1\n"
    );
    let found = lowered(&source);
    let start = b"a\0b\0b\0\x01\x02c\0\x03ab\0\x02!?";
    assert_eq!(
        data_of(&found, start),
        concat!(
            r#"{"a":"a","b":"b","x":[{"name":"b","y":513},{"name":"c","y":3},"#,
            r#"{"name":"ab","y":{"v":2}}],"last":"213f"}"#
        )
    );
    // The last is not of the type that it is seen as.
    assert_eq!(
        data_of(&found, b"a\0b\0b\0\x01\x02c\0\x03z\0\x02\0\0\0!?"),
        "no match"
    );
}

#[test]
fn a_choice_on_what_is_not_there_is_the_default() {
    let source = |on: &str, case: &str| {
        format!(
            "{HEAD}seq:\n  - id: n\n    type: u1\n  - id: s\n    type: strz\n  - id: x\n    \
             type: strz\n    if: n != 0\n  - id: y\n    type:\n      switch-on: {on}\n      \
             cases:\n        {case}: u1\n        _: u2\n"
        )
    };
    let y = |source: &str, input: &[u8]| {
        let data = data_of(&lowered(source), input);
        let y = data.split("\"y\":").nth(1)?;
        y.trim_end_matches('}').parse().ok()
    };
    for (on, case) in [("x", "s"), ("s", "x")] {
        let source = source(on, case);
        assert_eq!(y(&source, b"\x00a\0\x01\x02"), Some(513), "{on}");
        assert_eq!(y(&source, b"\x01a\0a\0\x01"), Some(1), "{on}");
        assert_eq!(y(&source, b"\x01a\0b\0\x01\x02"), Some(513), "{on}");
        assert_eq!(y(&source, b"\x00\0\x01\x02"), Some(513), "{on}");
    }
}

#[test]
fn the_order_of_bytes_is_chosen_by_a_string_that_is_read() {
    let source = "meta:\n  id: t\n  encoding: ASCII\nseq:\n  - id: s\n    size: 2\n  - id: x\n    \
                  type: one(s)\ntypes:\n  one:\n    params:\n      - id: p\n        type: bytes\n    \
                  meta:\n      endian:\n        switch-on: p\n        cases:\n          \
                  _root.s: be\n          _: le\n    seq:\n      - id: v\n        type: u2\n";
    let found = lowered(source);
    assert_eq!(
        data_of(&found, b"MM\x01\x02"),
        r#"{"s":"4d4d","x":{"v":258}}"#
    );
}

#[test]
fn a_choice_has_as_many_cases_as_it_has() {
    // The slots of one case are free for the next.
    let source = |cases: usize| {
        let cases: String = (0..cases)
            .map(|case| format!("        's + \"{case}\"': one({case})\n"))
            .collect();
        format!(
            "{HEAD}seq:\n  - id: s\n    type: strz\n  - id: x\n    type: strz\n  - id: y\n    \
             type:\n      switch-on: x\n      cases:\n{cases}types:\n  one:\n    params:\n      \
             - id: p\n        type: u1\n    seq:\n      - id: v\n        size: p\n"
        )
    };
    let found = lowered(&source(60));
    let slots = found.plan.rules[0].slots;
    assert_eq!(slots, lowered(&source(2)).plan.rules[0].slots);
    // A value that is made is made once, whatever the cases are.
    let on = |on: &str| makes(&lowered(&source(3).replace("on: x", &format!("on: {on}"))));
    assert_eq!([on("x"), on("x + s"), on("x.reverse")], [0, 1, 1]);
    for case in [0, 1, 7, 59] {
        let input = [format!("ab\0ab{case}\0").as_bytes(), &[b'!'; 60][..case]].concat();
        let data = data_of(&found, &input);
        let expected = format!("\"y\":{{\"v\":\"{}\"}}}}", "21".repeat(case));
        assert!(data.ends_with(&expected), "{case} {data}");
    }
}

#[test]
fn an_element_that_is_read_again_does_not_change_what_the_last_is() {
    for (keys, key) in [
        ("    size: 2\n", 0),
        ("    size: 2\n    process: xor(3)\n", 3),
    ] {
        let source = |cond: &str| {
            format!(
                "{HEAD}seq:\n  - id: n\n    type: u1\n  - id: a\n{keys}    repeat: expr\n    \
                 repeat-expr: 3\n  - id: same\n    size: 0\n    if: '{cond}'\n"
            )
        };
        let read = |n: u8| {
            let bytes = b"abcdef".iter().map(|byte| byte ^ key);
            [n].into_iter().chain(bytes).collect::<Vec<u8>>()
        };
        for (cond, expected) in [
            ("a[n].length == 2 and a.last == [0x65, 0x66]", true),
            ("a[n] > a[n - 1] and a.last == [0x61, 0x62]", false),
            ("a[n].first == 0x63 and a.last.first == 0x65", true),
        ] {
            let found = same(&source(cond), &read(1)).0;
            assert_eq!(found, Some(expected), "{cond} {keys}");
        }
    }
}

#[test]
fn an_instance_is_made_once_whatever_it_is_asked() {
    let source = |cond: &str| {
        format!(
            "{HEAD}seq:\n  - id: n\n    type: u1\n  - id: s\n    type: strz\n  - id: same\n    \
             size: 0\n    if: '{cond}'\ninstances:\n  v:\n    \
             value: s.substring(0, n) + \"y\"\n"
        )
    };
    // The part of the string, and the string that is made with it.
    for (cond, expected) in [
        ("v == s", true),
        ("v == v", true),
        ("v != s or v.length == 2", false),
        ("v == s and v.length == 3", true),
        ("v < s or v.substring(n, 3) == \"y\"", true),
    ] {
        assert_eq!(
            same(&source(cond), b"\x02aby\0").0,
            Some(expected),
            "{cond}"
        );
        let made = makes(&lowered(&source(cond)));
        let part = usize::from(cond.contains("substring"));
        assert_eq!(made, 2 + part, "{cond}");
    }
}

#[test]
fn a_cast_to_what_a_value_is_changes_nothing() {
    let source = |ty: &str, cond: &str| {
        format!(
            "{HEAD}seq:\n  - id: s\n    type: strz\n  - id: b\n    size: 2\n  - id: x\n    \
             type: one(s, b, s + \"!\")\ntypes:\n  one:\n    params:\n      - id: p\n        \
             type: {ty}\n      - id: q\n      - id: r\n        type: str\n    seq:\n      \
             - id: same\n        size: 0\n        if: '{cond}'\n"
        )
    };
    let plan = |ty: &str, cond: &str| lowered(&source(ty, cond)).plan;
    let cast = |cond: &str| {
        let plain = cond.replace(".as<str>", "").replace(".as<bytes>", "");
        assert_eq!(plan("str", cond), plan("str", &plain), "{cond}");
        refused(&source(
            "str",
            &cond
                .replace("as<str>", "as<bytes!>")
                .replace("as<bytes>", "as<str>")
                .replace("as<bytes!>", "as<bytes>"),
        ))
    };
    for cond in [
        "p.as<str> == \"ab\"",
        "(p + r).as<str>.length == 5",
        "q.as<bytes>.length == 2",
        "q.as<bytes>.to_s(\"ASCII\").as<str> == r",
        "(p.length == 1 ? p : r).as<str>.reverse == p",
    ] {
        // Any other is refused.
        assert!(cast(cond).contains("expr/cast to "), "{cond}");
    }
    // A parameter that may be anything is asked nothing but by a cast to
    // what it is handed.
    let any = plan("any", "p.as<str> == \"ab\" and p.as<str>.length == 2");
    assert_eq!(any, plan("str", "p == \"ab\" and p.length == 2"));
    // So through as many types as it is handed on.
    let on = |[p, q]: [&str; 2], [text, bytes]: [&str; 2]| {
        lowered(&format!(
            "{HEAD}seq:\n  - {{id: s, type: strz}}\n  - {{id: b, size: 2}}\n  \
             - {{id: x, type: 'one(s, b)'}}\ntypes:\n  \
             one:\n    params: [{{id: p, type: {p}}}, {{id: q, type: {q}}}]\n    \
             seq: [{{id: y, type: 'two(p{text}, q{bytes})'}}]\n  \
             two:\n    params: [{{id: p, type: {p}}}, {{id: q, type: {q}}}]\n    \
             seq: [{{id: same, size: 0, if: 'p{text} == \"ab\" and q{bytes}[0] == 1'}}]\n"
        ))
        .plan
    };
    let any = on(["any", "any"], [".as<str>", ".as<bytes>"]);
    assert_eq!(any, on(["str", "bytes"], ["", ""]));
}

#[test]
fn any_bytes_are_asked_where_a_byte_is() {
    let source = |of: &str, wanted: &str| {
        format!(
            "{HEAD}seq:\n  - {{id: n, type: u1}}\n  - {{id: s, type: strz}}\n  \
             - {{id: b, size: 3}}\n  - {{id: run, size: 2, repeat: expr, repeat-expr: 2}}\n  \
             - {{id: x, type: 'one({of})'}}\n  \
             - {{id: same, size: 0, if: '({of}).index_of(98) == {wanted}'}}\n\
             instances:\n  v: {{value: 's.substring(1, n).to_b(\"ASCII\")'}}\n  \
             w: {{value: b, if: n < 9}}\n\
             types:\n  one:\n    params: [{{id: p, type: bytes}}]\n    \
             seq: [{{id: there, size: 0, if: 'p.index_of(98) == {wanted}'}}]\n"
        )
    };
    let found = |of: &str, wanted: &str, n: u8| {
        let source = source(of, wanted);
        let input = [&[n][..], b"xab\0cdbabbb"].concat();
        let data = data_of(&lowered(&source), &input);
        let (here, there) = (data.contains("\"same\""), data.contains("\"there\""));
        assert_eq!(here, there, "{of}");
        (data != "no match").then_some(here)
    };
    for (of, n, place) in [
        ("s.to_b(\"ASCII\")", 0, 2),
        ("s.reverse.to_b(\"UTF-8\")", 0, 0),
        ("v", 3, 1),
        ("v", 2, -1),
        ("w", 3, 2),
        ("n == 1 ? b : v", 1, 2),
        ("n == 1 ? b : v", 3, 1),
        ("run[n]", 0, 1),
        ("run[n]", 1, 0),
        ("run.last", 0, 0),
        ("[b, s.to_b(\"ASCII\")][n]", 0, 2),
    ] {
        assert_eq!(found(of, &place.to_string(), n), Some(true), "{of} {n}");
        assert_eq!(found(of, "7", n), Some(false), "{of} {n}");
    }
    // Of what is not there, nothing is asked.
    assert_eq!(found("w", "2", 9), None);
    assert_eq!(found("run[n]", "2", 2), None);
    assert_eq!(found("v", "1", 4), None);
    // The bytes of any bytes are those of a list that is bytes.
    let source = source("s.to_b(\"ASCII\")", "2").replace(
        "'(s.to_b(\"ASCII\")).index_of(98)",
        "'[v[0], v.last, v.max].index_of(98)",
    );
    assert_eq!(same(&source, b"\x03xab\0cdbabbb").0, Some(false));
    assert_eq!(
        same(&source.replace("== 2'", "== 1'"), b"\x03xab\0cdbabbb").0,
        Some(true)
    );
}

#[test]
fn a_function_is_handed_what_a_plan_makes() {
    let source = |field: &str, arg: &str| {
        let field = field.replace("()", &format!("({arg})"));
        let head = HEAD.replace("  id: t\n", "  id: t\n  ks-opaque-types: true\n");
        format!(
            "{head}seq:\n  - {{id: n, type: u1}}\n  - {{id: s, type: strz}}\n  \
             - {{id: x, {field}}}\n"
        )
    };
    for (field, group) in [
        ("size: 2, process: 'mine()'", "process"),
        ("type: 'other()'", "type"),
    ] {
        for (arg, held) in [
            ("s", 1),
            ("s + \"a\"", 1),
            ("n.to_s", 1),
            ("s.to_b(\"ASCII\")", 1),
            ("n == 1 ? \"a\" : s.reverse", 1),
            ("n == 1 ? \"a\" : \"b\"", 0),
        ] {
            let plan = lowered(&source(field, arg)).plan;
            let of_it = format!("{:?}", plan.rules).matches("Held {").count();
            // The word is in the name of the form and in what it holds.
            assert_eq!(of_it, 2 * held, "{arg}");
        }
        let either = refused(&source(field, "n == 1 ? s : s.to_b(\"ASCII\")"));
        let wanted = format!("t/x: {group}/argument that is bytes or a string");
        assert_eq!(either, wanted);
    }
}

/// Kaitai reads an instance when it is asked for: a string that is made of
/// one needs it only where the string is reached.
#[test]
fn what_is_made_of_an_instance_needs_it_only_where_it_is_reached() {
    let found = |field: &str, s: &str, rest: &str| {
        let source = format!(
            "{HEAD}seq:\n  - {{id: s, type: str, size: 2}}\n  - {{id: x, {field}}}\n\
             instances:\n  far: {{pos: 12, type: str, size: 2}}\n  \
             made: {{value: 'far.reverse + \"\"', if: s == \"ba\"}}\n\
             types:\n  one:\n    params: [{{id: p, type: str}}]\n    \
             seq: [{{id: a, size: 'p.length'}}]\n"
        );
        data_of(&lowered(&source), format!("{s}{s}{rest}").as_bytes()) != "no match"
    };
    for field in [
        // By a condition, a choice or an instance that has an `if`.
        "size: 1, if: 's == \"ba\" and far + \"!\" == \"ab!\"'",
        "size: 1, if: 's == \"cd\" or (far + \"!\").length == 3'",
        "size: 's == \"ba\" ? far.reverse.length : 1'",
        "size: '(s == \"ba\" ? far + \"!\" : s).length'",
        "size: 1, if: 'made == \"ba\"'",
        "size: 1, if: 'made == s'",
        // In what a field asks only where it is read.
        "size: 'far.reverse.length', if: 's == \"ba\"'",
        "size: 2, process: 'xor(s == \"ba\" ? far.reverse.to_b(\"ASCII\") : [1])'",
        "type: 'one(s == \"ba\" ? far.reverse : s)'",
        // In what is compared after another.
        "type: str, size: 2, valid: {any-of: ['\"cd\"', far.reverse]}",
        "type: {switch-on: s, cases: {'\"cd\"': u1, 'far.reverse': u2, _: strz}}",
    ] {
        assert!(found(field, "cd", ".."), "{field}");
        assert!(!found(field, "ba", ".."), "{field}");
        assert!(found(field, "ba", "........ab"), "{field}");
    }
}

/// A description of a number `n` and what these fields read, with these
/// instances, then `same` where `k` is this.
fn first_asked(fields: &str, k: &str, instances: &str, is: &str) -> String {
    let under = "  under: {seq: [{id: a, size: '_parent.k.length'}]}\n";
    let under = if fields.contains("under") { under } else { "" };
    format!(
        "{HEAD}seq:\n  - {{id: n, type: u1}}\n{fields}  - {{id: rest, size: 2}}\n  \
         - {{id: same, size: 0, if: 'k == {is}'}}\n\
         instances:\n  k: {{{k}}}\n{instances}\
         types:\n  one:\n    params: [{{id: p, type: str}}]\n    \
         seq: [{{id: a, size: 'p.length'}}]\n{under}"
    )
}

/// An instance that depends on where the stream is keeps the value it had
/// where something first asked for it, whatever asks and wherever.
#[test]
fn an_instance_keeps_what_it_was_where_it_was_first_asked() {
    let input = b"\x01abcdefghijkl";
    let far = "  far: {pos: 5, size: k.length}\n";
    for (fields, instances, there) in [
        ("", "", 3),
        ("  - {id: x, size: k.length}\n", "", 1),
        (
            "  - {id: x, size: k.length}\n  - {id: y, size: k.length + 1}\n",
            "",
            1,
        ),
        (
            "  - {id: x, size: 2, valid: {expr: 'k.length > 0'}}\n",
            "",
            3,
        ),
        (
            "  - {id: x, size: 1, repeat: until, repeat-until: 'k == \"2\"'}\n",
            "",
            2,
        ),
        (
            "  - {id: x, size: k.length, repeat: expr, repeat-expr: 3}\n",
            "",
            1,
        ),
        // Only where it is reached.
        ("  - {id: x, size: 1, if: 'n == 1 and k == \"1\"'}\n", "", 1),
        ("  - {id: x, size: 1, if: 'n == 2 and k == \"1\"'}\n", "", 3),
        ("  - {id: x, size: 'n == 1 ? 3 : k.length'}\n", "", 6),
        ("  - {id: x, size: 'n == 1 ? k.length : 3'}\n", "", 1),
        // Past the bytes that are found first, but for how many they are.
        ("  - {id: x, size: 2, type: one(k)}\n", "", 3),
        ("  - {id: x, size: k.length, type: one(k)}\n", "", 1),
        ("  - {id: x, type: one(k)}\n", "", 1),
        ("  - {id: x, size: 3, type: under}\n", "", 4),
        (
            "  - {id: x, size: 2, process: 'xor(k.to_b(\"ASCII\"))'}\n",
            "",
            3,
        ),
        // Where what is read elsewhere is.
        ("  - {id: x, size: far.length}\n", far, 5),
        // Through another one.
        (
            "  - {id: x, size: other.length}\n",
            "  other: {value: k + \"!\"}\n",
            1,
        ),
    ] {
        for (k, is) in [
            ("value: _io.pos.to_s", format!("\"{there}\"")),
            ("value: _io.pos.to_s, if: n > 0", format!("\"{there}\"")),
            (
                "value: '_io.pos < 9 ? _io.pos.to_s : \"?\"'",
                format!("\"{there}\""),
            ),
        ] {
            let read = |is: &str| same(&first_asked(fields, k, instances, is), input).0;
            assert_eq!(read(&is), Some(true), "{fields} {k}");
            assert_eq!(read("\"0\""), Some(false), "{fields} {k}");
        }
    }
    // It has no value yet where its `if` does not hold: it is asked again.
    let late = "value: _io.pos.to_s, if: _io.pos > 1";
    let asks = "  - {id: x, size: 1, if: 'k == \"1\" or n == 1'}\n  \
                - {id: y, size: k.length}\n";
    assert_eq!(
        same(&first_asked(asks, late, "", "\"2\""), input).0,
        Some(true)
    );
    // And keeps the one it had where its `if` held.
    let first = "value: 'n.to_s + \"!\"', if: _io.pos == 1";
    let asks = "  - {id: x, size: k.length}\n";
    assert_eq!(
        same(&first_asked(asks, first, "", "\"1!\""), input).0,
        Some(true)
    );
    // The key of two fields, one of two others: past the first of them.
    let key = format!(
        "{HEAD}seq:\n  - {{id: a, size: 1}}\n  - {{id: b, size: 1}}\n  \
         - {{id: x, size: 1, process: xor(k)}}\n  - {{id: y, size: 1, process: xor(k)}}\n\
         instances: {{k: {{value: '_io.pos == 3 ? a : b'}}}}\n"
    );
    let data = data_of(&lowered(&key), &[1, 2, 0x10, 0x20]);
    assert!(data.contains(r#""x":"11","y":"21""#), "{data}");
    // A number that asks something of such a value is kept in the same way.
    let number = first_asked(
        "  - {id: x, size: m}\n  - {id: y, size: 8}\n  - {id: z, size: m}\n",
        "value: _io.pos.to_s",
        "  m: {value: '(_io.pos.to_s + \"\").length'}\n",
        "\"0\"",
    );
    let data = data_of(&lowered(&number.replace("size: 2}", "size: 0}")), input);
    assert!(data.contains(r#""z":"6a""#), "{data}");
}

#[test]
fn an_instance_that_is_read_asks_for_one_that_moves_in_any_case() {
    // Whether `far` is reached or not, what it needs is read: where `k` is
    // then asked first is not known.
    let far = "  far: {pos: 5, size: k.length}\n";
    let field = "  - {id: x, size: 1, if: 'n == 1 and far == [101]'}\n";
    let source = first_asked(field, "value: _io.pos.to_s", far, "\"1\"");
    let unsettled = "t/same: instance/that depends on where the stream is, asked for before by a \
                     field that may not ask";
    assert_eq!(refused(&source), unsettled);
    let alone = source.replace("  - {id: same, size: 0, if: 'k == \"1\"'}\n", "");
    let data = |n: u8| data_of(&lowered(&alone), &[&[n][..], b"abcdefghijkl"].concat());
    assert!(data(1).contains("\"x\":\"61\""), "{}", data(1));
    assert!(!data(2).contains("\"x\""), "{}", data(2));
}

/// What a plan keeps is a number, or where a value is: not a list, nor
/// which of two arrays or structures an instance is.
#[test]
fn a_list_or_a_choice_that_moves_is_kept_from_where_it_is_first_asked_for() {
    let source = |value: &str, asked: &str| {
        format!(
            "{HEAD}seq:\n  - {{id: n, type: u1}}\n  \
             - {{id: these, type: str, size: 1, repeat: expr, repeat-expr: 2}}\n  \
             - {{id: those, type: str, size: 2, repeat: expr, repeat-expr: 2}}\n  \
             - {{id: some, type: u1, repeat: expr, repeat-expr: 2}}\n  \
             - {{id: more, type: u1, repeat: expr, repeat-expr: 2}}\n  \
             - {{id: one, type: held}}\n  - {{id: two, type: held}}\n  \
             - {{id: x, size: '{asked}'}}\ninstances:\n  k: {{value: '{value}'}}\n\
             types: {{held: {{seq: [{{id: a, type: u1}}]}}}}\n"
        )
    };
    // `x` starts 13 bytes in.
    let input = b"\x01aabbbb\x02\x03\x05\x04\x06\x07ABCDEFGHIJKLMNOPQRSTUVW";
    for (moves, stands, asked) in [
        ("[_io.pos.to_s, \"a\"]", "[n.to_s, \"a\"]", "k[0].length"),
        ("[_io.pos.to_s, \"a\"]", "[n.to_s, \"a\"]", "k.min.length"),
        (
            "[_io.pos.to_s, \"a\"]",
            "[n.to_s, \"a\"]",
            "k.first == \"a\" ? 1 : 2",
        ),
        ("[_io.pos, 5]", "[n, 5]", "k[0]"),
        ("[_io.pos, 5]", "[n, 5]", "k.max"),
        (
            "_io.pos == 9 ? these : those",
            "n == 9 ? these : those",
            "k[1].length",
        ),
        ("_io.pos == 9 ? some : more", "n == 9 ? some : more", "k[1]"),
        (
            "_io.pos == 9 ? some : more",
            "n == 9 ? some : more",
            "k.size",
        ),
        ("_io.pos == 9 ? one : two", "n == 9 ? one : two", "k.a"),
    ] {
        let moves = moves
            .replace("9", "13")
            .replace("_io.pos,", "_io.pos - 12,");
        let moves = moves.replace("_io.pos.to_s", "(_io.pos - 12).to_s");
        let stands = stands.replace("9", "1");
        let data = |value: &str| data_of(&lowered(&source(value, asked)), input);
        let read = |data: String| data.split("\"x\":").nth(1).map(str::to_string);
        assert!(read(data(&moves)).is_some(), "{moves} {asked}");
        let kept = |data: String| data.split("\"k\":").next().map(str::to_string);
        assert_eq!(kept(data(&moves)), kept(data(&stands)), "{moves} {asked}");
    }
}

#[test]
fn a_field_sees_what_it_reads_as_what_it_is() {
    let source = |field: &str| format!("{HEAD}seq:\n  - {{id: x, size: 1, {field}}}\n");
    let plan = |field: &str| lowered(&source(field)).plan;
    for field in [
        "type: str, repeat: until, repeat-until: '_.as<str> == \"c\"'",
        "type: str, repeat: until, repeat-until: '(_.as<str> + \"!\").length == 2'",
        "repeat: until, repeat-until: '_.as<bytes> == [99]'",
        "type: str, valid: {expr: '_.as<str> != \"c\"'}",
        "valid: {expr: 'not (_.as<bytes>[0] == 99)'}",
    ] {
        let plain = field.replace(".as<str>", "").replace(".as<bytes>", "");
        assert_eq!(plan(field), plan(&plain), "{field}");
    }
    // One that is read at a position says it as well.
    let away = |cast: &str| {
        let until = format!("repeat: until, repeat-until: '_{cast} == \"c\"'");
        lowered(&format!(
            "{HEAD}instances:\n  x: {{pos: 1, size: 1, type: str, {until}}}\n"
        ))
    };
    assert_eq!(away(".as<str>").plan, away("").plan);
    assert_eq!(
        data_of(&away(".as<str>"), b"cabc"),
        r#"{"x":["a","b","c"]}"#
    );
    // Any other cast is refused.
    let bytes = source("repeat: until, repeat-until: '_.as<str> == \"c\"'");
    assert_eq!(refused(&bytes), "t/x: expr/cast to a string");
}
