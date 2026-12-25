//! Lists that an expression makes: an element at a place, what is asked
//! of them by another structure, what each costs a plan, and the sizes that
//! a description says.

use trame_core::lower::Lowered;
use trame_ksy::check::check_alone;
use trame_testing::lowering::{
    libraries, lowered, made, numbered, reads, refused, refuses, shown, shows,
};
use trame_testing::tables::table;

#[test]
fn an_element_of_a_list_written_out_is_the_one_at_the_place_asked_for() {
    // A place that the list does not have is no match, below the first one
    // too. An element that cannot be worked out is an error at any place.
    shows(
        "{meta: {id: t}, seq: [{id: kind, type: s1}, {id: n, type: u1}, {id: x, size: '$'}]}",
        "00 09 | 01 09 | 03 09 | 04 01 | 04 00 | 05 03 | ff 09 | 80 09 | 01 02 | 00 00",
        "
        [3, 1, 0, 2, n][kind] => 3 1 2 1 0 - - - 1 3
        [n, n + 1, n * 2][kind] => 9 10 - - - - - - 3 0
        [3, 1, 0, 2, n][kind + n] => - - - - 0 - - - 2 3
        [2, 9 / n][kind] => 2 1 - - - - - - 4 -
        ",
    );
    // An element is a value like another: in a condition, and handed to a
    // structure that compares it.
    reads(
        "
meta: {id: t}
seq: [{id: kind, type: u1}, {id: sub, type: 'sub([10, 20, 30, 1000][kind])', if: wide == 1}]
instances: {wide: {value: '[0, 1, 1, 1000][kind]'}}
types: {sub: {params: [{id: want, type: u1}], seq: [{id: got, type: u1, valid: want}]}}
",
        r#"
        00 => {"kind":0}
        02 1e => {"kind":2,"sub":{"got":30}}
        02 14 => no match
        "#,
    );
    // A list is written out no deeper than a plan nests.
    let mut items: Vec<String> = (0..100).map(|place| (place % 7).to_string()).collect();
    items[0] = "n".into();
    let items = items.join(", ");
    let long = lowered(&format!(
        "{{meta: {{id: t}}, seq: [{{id: n, type: u1}}, {{id: x, size: '[{items}][n]'}}]}}"
    ));
    for place in 0..=100 {
        let expected = if place < 100 {
            (place % 7).to_string()
        } else {
            "no match".into()
        };
        assert_eq!(shown(&long, &[place]), expected, "{place}");
    }
}

/// The fields that the expressions name, and a field under a condition.
const HEAD: &str = r#"
meta: {id: t, endian: le, encoding: UTF-8}
seq:
  - {id: n, type: u1}
  - {id: one, type: pair}
  - {id: two, type: pair}
  - {id: s, type: str, size: 2}
  - {id: b, size: 2}
  - {id: many, type: pair, repeat: expr, repeat-expr: 2}
  - {id: z, size: 0, if: '$'}
types: {pair: {seq: [{id: x, type: u1}, {id: f, type: f4}]}}
"#;

#[test]
fn an_item_at_a_written_place_and_a_size_cost_what_a_number_does() {
    // The other items here have nothing to be worked out. A size is a
    // number of the description, whatever is named: nothing is read for it,
    // not even the place of an element.
    let rules = |cond: &str| format!("{:?}", lowered(&HEAD.replace('$', cond)).plan.rules);
    table(
        r#"
        [[n, 300], [n, 400]][0][1] == n => 300 == n => the same
        [[n, 300], [n, 400]].last.last == n => 400 == n => the same
        [one, two][1].x == 3 => two.x == 3 => the same
        [one, two][0].f > 1.5 => one.f > 1.5 => the same
        [[one], [two]][1][0].f.to_i == 3 => two.f.to_i == 3 => the same
        [many, many].last[1].x == 3 => many[1].x == 3 => the same
        [s, "a"][0].to_i(16) == 3 => s.to_i(16) == 3 => the same
        [s, "a"].first.substring(0, 1) == "b" => s.substring(0, 1) == "b" => the same
        [[s], ["a"]][0][0] == "b" => s == "b" => the same
        [[b], [b]][1][0][1] == 3 => b[1] == 3 => the same
        many[n]._sizeof == n => 5 == n => the same
        many[n].f._sizeof == n => 4 == n => the same
        many.last._sizeof == n => 5 == n => the same
        [one, two][n]._sizeof == n => 5 == n => the same
        [one.x, two.x][n]._sizeof == n => 1 == n => the same
        (n == 2 ? one : two)._sizeof == n => 5 == n => the same
        s.as<pair>._sizeof == n => 5 == n => the same
        "#,
        |cells| {
            if rules(cells[0]) == rules(cells[1]) {
                "the same".into()
            } else {
                "another".into()
            }
        },
    );
}

#[test]
fn a_list_seen_as_bytes_is_made_where_bytes_are_taken() {
    // How many times the rules of a plan write what makes bytes, of a list
    // of two and of one of 65: a plan makes nothing of more than 64 pieces.
    // What is asked of its numbers is asked of them.
    let refusal = "t/z: expr/bytes made of a list of more than 64 pieces";
    for (made, asked) in [
        (
            0,
            &[
                "L.size == 3",
                "L[0] == 3",
                "L[n] == 3",
                "L.first + L.last == 3",
                "L.max == 3",
                "L == [3, 3]",
            ][..],
        ),
        (
            1,
            &[
                "L == b",
                "L < b",
                "[b, L].min == b",
                "L.to_s(\"ASCII\") == \"a\"",
            ],
        ),
    ] {
        for asked in asked {
            let of = |items: usize| {
                let list = format!("[{}].as<bytes>", vec!["n"; items].join(", "));
                HEAD.replace('$', &asked.replace('L', &list))
            };
            let written = format!("{:?}", lowered(&of(2)).plan.rules)
                .matches("Make { make:")
                .count();
            assert_eq!(written, made, "{asked}");
            assert_eq!(refused(&of(65)), [["lowered", refusal][made]], "{asked}");
        }
    }
}

#[test]
fn lists_inside_one_another_are_asked_within_a_bound() {
    // Through what names them, and for one of the innermost: each level
    // asks twice as much.
    let asked = |levels: usize, at: &str| {
        let above = numbered(1..levels, "", "l#: {value: '[l#+, l#+]'}, ");
        let cond = format!("l1{} == 300", format!("[{at}]").repeat(levels));
        let instances = format!("instances: {{{above}l{levels}: {{value: '[n, 300]'}}}}\n");
        refused(&(HEAD.replace('$', &cond) + &instances)).join("; ")
    };
    for at in ["n", "1"] {
        assert_eq!(asked(3, at), "lowered", "{at}");
        assert!(asked(24, at).contains("work/more than"), "{at}");
    }
}

#[test]
fn a_size_that_no_type_says_is_wrong_in_the_description() {
    // What is worked out, what has a size of its own each time, and things
    // that differ.
    let more = "
instances:
  wide: {pos: 0, size: n}
  text: {pos: 0, type: strz}
  double: {pos: 0, type: u2}
  signed: {pos: 0, type: s2}
  four: {pos: 0, type: b4}
  five: {pos: 0, type: b5}
  long: {pos: 0, type: f8}
  either: {pos: 0, type: {switch-on: n, cases: {2: pair, 3: u1}}}
  drawn: {pos: 0, type: {switch-on: n, cases: {2: str, 3: pair}}}
";
    let wrong = |source: &str| {
        check_alone(source)
            .err()
            .map(|wrong| wrong.to_string())
            .unwrap_or_default()
    };
    for what in "wide|text|either|drawn|(n + 1)|300|(-1)|1.5|\"a\"|(n == 2)|s.length|[n, 1]|[double, signed][0]|\
                 [four, five][0]|[many[0].f, long][0]|[s, \"ab\"][0]|b.as<bytes>|s.reverse|s._sizeof"
        .split('|')
    {
        let said = wrong(&(HEAD.replace('$', &format!("{what}._sizeof == 1")) + more));
        assert!(said.contains("no size is known for"), "{what}: {said}");
    }
    // Values that name each other double at each step the things that have
    // to be of one size: it is no longer looked for past a bound.
    let sizes = |steps: usize| {
        let instances = numbered(0..steps, "", ", a#: {value: '[a#+, a#+][0]'}");
        wrong(&format!(
            "{}instances: {{a{steps}: {{value: n}}{instances}}}\n",
            HEAD.replace('$', "a0._sizeof == 1")
        ))
    };
    assert_eq!(sizes(3), "");
    assert!(sizes(60).contains("no size is known for"));
}

/// What a place that is worked out may not be.
const PLACE: &str = "expr/element of an array that another structure does not read, at a place that is not a constant";

#[test]
fn a_list_of_another_structure_is_asked_for_a_bounded_number_of_elements() {
    // For each of its elements where the place is worked out, and for no
    // more than a rule keeps. What the description writes out is handed by
    // nobody. How many numbers the rules give back.
    let asked = |item: &str, items: usize, at: &str| {
        let list = vec![item; items].join(", ");
        let source = format!(
            "{{meta: {{id: t}}, seq: [{{id: n, type: u1}}, {{id: h, type: holds}}, {{id: z, size: 0, if: 'h.l[{at}] == 3'}}], \
             types: {{holds: {{seq: [{{id: a, type: u1}}], instances: {{l: {{value: '[{list}]'}}}}}}}}}}"
        );
        match made(&trame_testing::lowering::library(&source)) {
            Ok(Lowered { plan, .. }) => plan
                .rules
                .iter()
                .map(|rule| rule.gives.len())
                .sum::<usize>()
                .to_string(),
            Err(refused) => refused.join("; "),
        }
    };
    assert_eq!(asked("700", 200, "n"), "0");
    assert_eq!(asked("a + 1", 24, "n"), "24");
    // They are numbers that this rule keeps, beside its own.
    assert!(asked("a + 1", 32, "n").starts_with("t: type/more than 32 values kept"));
    // At a written place, one element is one number.
    assert_eq!(asked("a + 1", 33, "30"), "1");
    assert_eq!(asked("a + 1", 33, "n"), format!("t/z: {PLACE}"));
}

#[test]
fn a_place_of_a_list_that_is_handed_is_taken_through_no_other_root() {
    // `_root` is another structure in another description: a place that is
    // one of it is not taken for one of whoever hands the list.
    let main = "
meta: {id: main, imports: [other]}
seq: [{id: n, type: u1}, {id: ends, type: u1, repeat: expr, repeat-expr: 2}, {id: a, type: 'other::part(ends, n)'}]
";
    let other = "
meta: {id: other}
seq: [{id: n, type: u1}, {id: ends, type: u1, repeat: expr, repeat-expr: 2}, {id: a, type: 'part(ends, n)'}]
types: {part: {params: [{id: ends, type: 'u1[]'}, {id: i, type: u1}], seq: [{id: m, size: 'ends[AT]'}]}}
";
    let refusal = |main: &str, at: &str| {
        let refused = made(&libraries(&[main, &other.replace("AT", at)], &[&[1], &[]])).err();
        refused
            .map(|refused| refused[0].clone())
            .unwrap_or_default()
    };
    assert_eq!(refusal(main, "i"), "");
    assert_eq!(
        refusal(main, "_root.n"),
        "main/a: expr/_root of another description"
    );
    // Inside its own description it is the same root.
    assert_eq!(
        refusal(&main.replace("'other::part(ends, n)'", "other"), "_root.n"),
        ""
    );
}

#[test]
fn what_is_not_known_of_a_list_elsewhere_is_refused_by_name() {
    refuses(
        "
meta: {id: t}
seq: [{id: n, type: u1}, {id: one, type: pair}, {id: h, type: holds(_index), repeat: expr, repeat-expr: 2}, {id: z, size: 0, if: '$'}]
types:
  pair:
    seq: [{id: x, type: u1}, {id: f, type: u4be}]
    instances: {l: {value: '[x, 300]'}, either: {value: 'x == 1 ? [x, 300] : [x, 300, 400]'}}
  holds:
    params: [{id: i, type: u1}]
    seq: [{id: a, type: u1}]
    instances:
      l: {value: '[a, 300]'}
      either: {value: 'a == 1 ? [a, 300] : [a, 300, 400]'}
      before: {value: 'i == 0 ? 7 : _parent.h[0].l[0]'}
",
        "
        # Of two lengths, by a condition.
        one.either[n] == 3
            => t/z: expr/element of an array that another structure does not read, at a place that is not a constant
        one.as<holds>.either[n] == 3 => t/z: expr/cast to a type that is never read there
        h[1].as<pair>.l[0] == 3 => t/z: expr/cast to a type that is never read there
        h[1].before == 3 => t/z: expr/element of the array it is in, other than the one before it
        ",
    );
}
