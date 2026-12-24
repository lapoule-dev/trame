//! Items of lists that an expression makes, values compared, and what is
//! decoded: descriptions lowered, and what each costs a plan.

use trame_core::lower::{Lowered, lower};
use trame_core::model::Library;
use trame_ksy::check::check_alone;

/// The fields that the expressions name.
const HEAD: &str = "
meta: {id: t, endian: le, encoding: UTF-8}
seq:
  - {id: n, type: u1}
  - {id: one, type: pair}
  - {id: two, type: pair}
  - {id: s, type: str, size: 2}
  - {id: b, size: 2}
  - {id: many, type: pair, repeat: expr, repeat-expr: 2}
";
const TYPES: &str = "types: {pair: {seq: [{id: x, type: u1}, {id: f, type: f4}]}}\n";

fn library(source: &str) -> Library {
    let checked = check_alone(source);
    Library::alone(checked.unwrap_or_else(|wrong| panic!("{wrong}\n{source}")))
}

/// The plan of a field that is read under a condition, or what is refused
/// of it.
fn under(cond: &str, instances: &str) -> Result<Lowered, String> {
    let cond = cond.replace('\'', "''");
    let source = format!(
        "{HEAD}  - {{id: z, size: 0, if: '{cond}'}}\n{TYPES}instances:\n  w: {{value: n}}\n{instances}"
    );
    lower(&library(&source)).map_err(|refused| {
        let refused: Vec<String> = refused.iter().map(ToString::to_string).collect();
        refused.join(", ")
    })
}

/// How many times the rules of a plan write what makes bytes.
fn makes(lowered: &Lowered) -> usize {
    let written = lowered
        .plan
        .rules
        .iter()
        .map(|rule| format!("{:?}", rule.body));
    written
        .map(|body| body.matches("Make { make:").count())
        .sum()
}

/// An item at a place that is written costs what its value alone does: the
/// other items here have nothing to be worked out.
#[test]
fn an_item_at_a_written_place_is_its_value() {
    for (item, value) in [
        ("[[n, 300], [n, 400]][0][1] == n", "300 == n"),
        ("[[n, 300], [n, 400]].last.last == n", "400 == n"),
        ("[one, two][1].x == 3", "two.x == 3"),
        ("[one, two][0].f > 1.5", "one.f > 1.5"),
        ("[[one], [two]][1][0].f.to_i == 3", "two.f.to_i == 3"),
        ("[many, many].last[1].x == 3", "many[1].x == 3"),
        ("[s, 'a'][0].to_i(16) == 3", "s.to_i(16) == 3"),
        (
            "[s, 'a'].first.substring(0, 1) == 'b'",
            "s.substring(0, 1) == 'b'",
        ),
        ("[[s], ['a']][0][0] == 'b'", "s == 'b'"),
        ("[[b], [b]][1][0][1] == 3", "b[1] == 3"),
    ] {
        let of_item = under(item, "").unwrap_or_else(|why| panic!("{item}: {why}"));
        assert_eq!(of_item.plan, under(value, "").unwrap().plan, "{item}");
    }
}

/// Lists inside one another through what names them, asked for one of the
/// innermost: each level asks twice as much, and what that costs has a
/// bound.
#[test]
fn lists_inside_one_another_are_asked_within_a_bound() {
    let asked = |levels: usize, at: &str| {
        let above = |level: usize| format!("  l{level}: {{value: \"[l{0}, l{0}]\"}}\n", level + 1);
        let above: String = (1..levels).map(above).collect();
        let cond = format!("l1{} == 300", format!("[{at}]").repeat(levels));
        under(
            &cond,
            &format!("{above}  l{levels}: {{value: \"[n, 300]\"}}\n"),
        )
    };
    for at in ["n", "1"] {
        asked(3, at).unwrap_or_else(|why| panic!("{at}: {why}"));
        let refused = asked(24, at).unwrap_err();
        assert!(refused.contains("work/more than"), "{refused}");
    }
}

/// A list that is seen as bytes is made where bytes are taken, and nowhere
/// else: what is asked of its numbers is asked of them.
#[test]
fn a_list_seen_as_bytes_is_made_where_bytes_are_taken() {
    let list = |items: usize| format!("[{}].as<bytes>", vec!["n"; items].join(", "));
    for (asked, made) in [
        ("L.size == 3", 0),
        ("L[0] == 3", 0),
        ("L[n] == 3", 0),
        ("L.first + L.last == 3", 0),
        ("L.max == 3", 0),
        ("L == [3, 3]", 0),
        ("L == b", 1),
        ("L < b", 1),
        ("[b, L].min == b", 1),
        ("L.to_s('ASCII') == 'a'", 1),
    ] {
        let short = under(&asked.replace('L', &list(2)), "");
        assert_eq!(makes(&short.unwrap()), made, "{asked}");
        // A plan makes nothing of more than 64 pieces.
        let long = under(&asked.replace('L', &list(65)), "").map(|_| ());
        match made {
            0 => assert_eq!(long, Ok(()), "{asked}"),
            _ => {
                let refused = "t/z: expr/bytes made of a list of more than 64 pieces";
                assert_eq!(long, Err(refused.into()), "{asked}");
            }
        }
    }
}
