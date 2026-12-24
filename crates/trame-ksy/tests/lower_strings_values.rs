//! Strings and bytes that a description makes, hands and chooses, as values
//! of a plan: descriptions lowered, and the plans run on bytes by the
//! reference engine.
//!
//! What an expression is is seen in the data as a field `same`, of no byte,
//! that is read only when a condition holds.

use trame_core::json::json;
use trame_core::lower::{Lowered, MAX_PIECES, lower};
use trame_core::model::Library;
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
