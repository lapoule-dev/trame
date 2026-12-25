//! What holds of every expression that is read, whatever is written.

use std::cell::Cell;

use trame_core::expr::{Expr, parse, parse_stored};
use trame_testing::drawn::{Choices, drawn};

/// What stands alone, the simplest first.
const ALONE: [&str; 32] = [
    "x",
    "0",
    "1",
    "42",
    "0x1F",
    "1.5",
    "2.",
    ".5e-7",
    "1e300",
    "170141183460469231731687303715884105727",
    "true",
    "false",
    "''",
    "'q\"\\ {'",
    r#""\n\u0001\"\\ \u00e9""#,
    r#"'a' "b""#,
    r#"f"""#,
    r#"f"a}b""#,
    "[]",
    "not",
    "and",
    "or",
    "as",
    "sizeof",
    "_io",
    "e::l",
    "::t::e::l",
    "true::x",
    "sizeof<u1>",
    "bitsizeof<::t::u[]>",
    "x.as",
    "0b1_01",
];
const BETWEEN: [&str; 19] = [
    "+", "-", "*", "/", "%", "<<", ">>", "&", "|", "^", "==", "!=", "<", "<=", ">", ">=", "and",
    "or", "?",
];
const BEFORE: [&str; 5] = ["-", "~", "+", "not ", "- "];
/// Words with nothing said of where they stand.
const LOOSE: [&str; 14] = [
    "(", ")", "[", "]", ",", ".", ":", "::", "<", "f\"", "{", "}", "\"", "=",
];

/// An expression as someone may write it. Now and then a word stands where
/// it should not, or two are not kept apart by the parentheses they need.
fn written(c: &mut Choices, depth: usize) -> String {
    if depth == 0 {
        return c.pick(&ALONE).to_string();
    }
    let what = c.below(16);
    let mut part = |c: &mut Choices| written(c, depth - 1);
    match what {
        0..=2 => c.pick(&ALONE).to_string(),
        3..=5 => {
            let (a, between, b) = (part(c), c.pick(&BETWEEN), part(c));
            match between {
                "?" => format!("{a} ? {b} : {}", part(c)),
                _ => format!("{a} {between} {b}"),
            }
        }
        6 | 7 => format!("({})", part(c)),
        8 | 9 => format!("{}{}", c.pick(&BEFORE), part(c)),
        10 => format!(
            "{}.{}",
            part(c),
            c.pick(&["a", "to_s", "not", "true", "as"])
        ),
        11 => format!("{}.f({})", part(c), list(c, &mut part)),
        12 => format!("{}[{}]", part(c), part(c)),
        13 => format!("[{}]", list(c, &mut part)),
        14 => format!("{}.as<{}>", part(c), c.pick(&["u1", "::t", "a::b[]"])),
        _ => {
            let (a, b) = (part(c), part(c));
            match c.pick(&[0, 1, 2, 3]) {
                0 => format!("f\"{{{a}}}\""),
                1 => format!("f\"a{{{a}}}\\n\""),
                2 => format!("f\"{{{a}}}{{{b}}} \""),
                _ => format!("{a}{}{b}", c.pick(&LOOSE)),
            }
        }
    }
}

fn list(c: &mut Choices, part: &mut dyn FnMut(&mut Choices) -> String) -> String {
    let parts: Vec<String> = (0..c.below(3)).map(|_| part(c)).collect();
    parts.join(", ")
}

/// Whether the value of an enum is looked for from a type named `not`: after
/// a `(` its text is read as the operator, before a name from the top.
fn starts_at_not(expr: &Expr) -> bool {
    matches!(expr, Expr::EnumLit { path, .. } if path[0] == "not")
        || expr.parts().into_iter().any(starts_at_not)
}

/// How much of an expression there is.
fn size(expr: &Expr) -> usize {
    1 + expr.parts().into_iter().map(size).sum::<usize>()
}

#[test]
fn what_is_read_is_stored_and_read_again_the_same() {
    let (read, long) = (Cell::new(0), Cell::new(0));
    drawn(4000, 60, |c| {
        let text = written(c, 4);
        let Ok(tree) = parse(&text) else { return };
        if starts_at_not(&tree) {
            return;
        }
        let stored = tree.to_string();
        assert_eq!(
            parse_stored(&stored).as_ref(),
            Ok(&tree),
            "{text}: {stored}"
        );
        assert_eq!(parse(&stored).as_ref(), Ok(&tree), "{text}: {stored}");
        read.set(read.get() + 1);
        long.set(long.get() + usize::from(size(&tree) > 6));
    });
    assert!(read.get() > 2000 && long.get() > 700, "{read:?} {long:?}");
}

/// Words one after the other, which mean nothing most of the time: they are
/// refused or read, and what the reader of the stored form makes of them has
/// one writing.
#[test]
fn whatever_is_written_is_read_or_refused_at_a_place_in_it() {
    let words: Vec<&str> = [&ALONE[..], &BETWEEN, &BEFORE, &LOOSE, &LOOSE].concat();
    let stored = Cell::new(0);
    drawn(4000, 24, |c| {
        let mut text = String::new();
        while c.left() {
            text += c.pick(&words);
            text += c.pick(&["", " "]);
        }
        for read in [parse, parse_stored] {
            match read(&text) {
                Ok(tree) if starts_at_not(&tree) => {}
                Ok(tree) => {
                    let one = tree.to_string();
                    assert_eq!(parse_stored(&one), Ok(tree), "{text}: {one}");
                    stored.set(stored.get() + 1);
                }
                Err(error) => {
                    assert!(error.pos <= text.len(), "{text}: {error}");
                    assert!(text.is_char_boundary(error.pos), "{text}: {error}");
                }
            }
        }
    });
    assert!(stored.get() > 200, "{stored:?}");
}
