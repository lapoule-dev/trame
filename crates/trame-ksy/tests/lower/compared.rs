//! Items of lists that an expression makes, values compared, and what is
//! decoded: descriptions lowered, and what each costs a plan.

use trame_core::lower::{Lowered, lower};
use trame_core::model::Library;
use trame_ksy::check::check_alone;
use trame_ksy::import::import;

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

/// A size is a number of the description, whatever is named: nothing is
/// read for it, not even the place of an element.
#[test]
fn a_size_costs_a_plan_nothing() {
    for (size, value) in [
        ("many[n]._sizeof == n", "5 == n"),
        ("many[n].f._sizeof == n", "4 == n"),
        ("many.last._sizeof == n", "5 == n"),
        ("[one, two][n]._sizeof == n", "5 == n"),
        ("[one.x, two.x][n]._sizeof == n", "1 == n"),
        ("(n == 2 ? one : two)._sizeof == n", "5 == n"),
        ("s.as<pair>._sizeof == n", "5 == n"),
    ] {
        let size = under(size, "").unwrap_or_else(|refused| panic!("{size}: {refused}"));
        let value = under(value, "").unwrap();
        assert_eq!(
            format!("{:?}", size.plan.rules),
            format!("{:?}", value.plan.rules)
        );
    }
}

/// What the description does not say the size of: what is worked out, what
/// has a size of its own each time, and things that differ.
#[test]
fn a_size_that_no_type_says_is_wrong_in_the_description() {
    let more = "  wide: {pos: 0, size: n}
  text: {pos: 0, type: strz}
  double: {pos: 0, type: u2}
  signed: {pos: 0, type: s2}
  four: {pos: 0, type: b4}
  five: {pos: 0, type: b5}
  long: {pos: 0, type: f8}
  either: {pos: 0, type: {switch-on: n, cases: {2: pair, 3: u1}}}
  drawn: {pos: 0, type: {switch-on: n, cases: {2: str, 3: pair}}}
";
    for what in [
        "wide",
        "text",
        "either",
        "drawn",
        "(n + 1)",
        "300",
        "(-1)",
        "1.5",
        "'a'",
        "(n == 2)",
        "s.length",
        "[n, 1]",
        "[double, signed][0]",
        "[four, five][0]",
        "[many[0].f, long][0]",
        "[s, 'ab'][0]",
        "b.as<bytes>",
        "s.reverse",
        "s._sizeof",
    ] {
        let source = format!(
            "{HEAD}{TYPES}instances:\n{more}  w: {{value: '{}._sizeof'}}\n",
            what.replace('\'', "''")
        );
        let checked = check_alone(&source).map(|_| ());
        let wrong = checked.expect_err(what).to_string();
        assert!(wrong.contains("no size is known for"), "{what}: {wrong}");
    }
}

/// Values that name each other double at each step the things that have to
/// be of one size: it is no longer looked for past a bound.
#[test]
fn a_size_is_looked_for_within_a_bound() {
    let sizes = |steps: usize| {
        let mut instances = format!("  a{steps}: {{value: 'n'}}\n");
        for step in 0..steps {
            let next = step + 1;
            instances += &format!("  a{step}: {{value: '[a{next}, a{next}][0]'}}\n");
        }
        let source = format!("{HEAD}{TYPES}instances:\n{instances}  w: {{value: a0._sizeof}}\n");
        check_alone(&source)
            .map(|_| ())
            .map_err(|wrong| wrong.to_string())
    };
    assert_eq!(sizes(3), Ok(()));
    assert!(sizes(60).unwrap_err().contains("no size is known for"));
}

/// A list that another structure computes is asked for each of its
/// elements where the place is worked out, and for no more than a rule
/// keeps. What the description writes out is handed by nobody.
#[test]
fn a_list_of_another_structure_is_asked_for_a_bounded_number_of_elements() {
    let asked = |item: &str, items: usize, at: &str| {
        let list = vec![item; items].join(", ");
        let source = format!(
            "{HEAD}  - {{id: h, type: holds}}\n  - {{id: z, size: 0, if: 'h.l[{at}] == 3'}}\n\
             types:\n  pair: {{seq: [{{id: x, type: u1}}, {{id: f, type: f4}}]}}\n  \
             holds: {{seq: [{{id: a, type: u1}}], instances: {{l: {{value: '[{list}]'}}}}}}\n"
        );
        lower(&library(&source)).map_err(|refused| refused[0].to_string())
    };
    // How many numbers the rules give back.
    let handed = |lowered: Lowered| -> usize {
        let rules = lowered.plan.rules.iter();
        rules.map(|rule| rule.gives.len()).sum()
    };
    assert_eq!(asked("700", 200, "n").map(handed), Ok(0));
    assert_eq!(asked("a + 1", 24, "n").map(handed), Ok(24));
    // They are numbers that this rule keeps, beside its own.
    let kept = "t: type/more than 32 values kept";
    assert_eq!(asked("a + 1", 32, "n").map(|_| ()), Err(kept.into()));
    // At a written place, one element is one number.
    assert_eq!(asked("a + 1", 33, "30").map(handed), Ok(1));
    let refused = "t/z: expr/element of an array that another structure does not read, \
                   at a place that is not a constant";
    assert_eq!(asked("a + 1", 33, "n").map(|_| ()), Err(refused.into()));
}

/// `_root` is another structure in another description: a place that is
/// one of it is not taken for one of whoever hands the list.
#[test]
fn a_place_of_a_list_that_is_handed_is_taken_through_no_other_root() {
    let main = "
meta: {id: main, imports: [other]}
seq:
  - {id: n, type: u1}
  - {id: ends, type: u1, repeat: expr, repeat-expr: 2}
  - {id: a, type: 'other::part(ends, n)'}
";
    let other = "
meta: {id: other}
seq:
  - {id: n, type: u1}
  - {id: ends, type: u1, repeat: expr, repeat-expr: 2}
  - {id: a, type: 'part(ends, n)'}
types:
  part:
    params: [{id: ends, type: 'u1[]'}, {id: i, type: u1}]
    seq: [{id: m, size: 'ends[AT]'}]
";
    let lowered = |first: &str, at: &str| {
        let library = Library {
            roots: [first, other]
                .map(|source| import(&source.replace("AT", at)).unwrap())
                .into(),
            imports: vec![vec![1], vec![]],
        };
        let refused = lower(&library).map(|_| ());
        refused.map_err(|refused| refused[0].to_string())
    };
    assert_eq!(lowered(main, "i"), Ok(()));
    assert_eq!(
        lowered(main, "_root.n"),
        Err("main/a: expr/_root of another description".into())
    );
    // Inside its own description it is the same root.
    assert_eq!(
        lowered(&main.replace("other::part(ends, n)", "other"), "_root.n"),
        Ok(())
    );
}

/// What another structure or an element cannot give of a list, by name.
#[test]
fn what_is_not_known_of_a_list_elsewhere_is_refused_by_name() {
    const PLACE: &str = "expr/element of an array that another structure does not read, \
                         at a place that is not a constant";
    const IN_ITSELF: &str = "expr/element of the array it is in, other than the one before it";
    for (asked, construct) in [
        // Of two lengths, by a condition.
        ("one.either[n] == 3", PLACE),
        (
            "one.as<holds>.either[n] == 3",
            "expr/cast to a type that is never read there",
        ),
        (
            "h[1].as<pair>.l[0] == 3",
            "expr/cast to a type that is never read there",
        ),
        ("h[1].before == 3", IN_ITSELF),
    ] {
        let source = format!(
            "{HEAD}  - {{id: h, type: holds(_index), repeat: expr, repeat-expr: 2}}
  - {{id: z, size: 0, if: '{asked}'}}
types:
  pair:
    seq: [{{id: x, type: u1}}, {{id: f, type: f4}}]
    instances:
      l: {{value: '[x, 300]'}}
      either: {{value: 'x == 1 ? [x, 300] : [x, 300, 400]'}}
  holds:
    params: [{{id: i, type: u1}}]
    seq: [{{id: a, type: u1}}]
    instances:
      l: {{value: '[a, 300]'}}
      either: {{value: 'a == 1 ? [a, 300] : [a, 300, 400]'}}
      before: {{value: 'i == 0 ? 7 : _parent.h[0].l[0]'}}
"
        );
        let refused = lower(&library(&source)).map(|_| ()).unwrap_err();
        let refused: Vec<String> = refused.iter().map(ToString::to_string).collect();
        assert_eq!(refused, [format!("t/z: {construct}")], "{asked}");
    }
}
