//! How the `suite` command asks the engines for a value that the data does
//! not hold: from around the description, which stays what it was, and at
//! the end of its first type only for what cannot be asked from around.

use trame_bench::suite::{Engines, Judged, Outcome, Verdict};

use crate::{Suite, all_hold, asserts, judged, kaitai, refused};

/// Checks that every assert holds, and that the engines say so.
fn confirmed(judged: &[Judged]) {
    all_hold(judged, &Engines::Hold);
}

/// Checks that no assert holds, and that the engines say so.
fn denied(judged: &[Judged]) {
    for one in judged {
        assert!(matches!(one.verdict, Verdict::Fails(_)), "{one:?}");
        assert_eq!(one.engines, Engines::Deny, "{one:?}");
    }
}

/// A first type that reads itself, as the node of a list: 9 says that one
/// more follows.
const LIST: &str = "
seq:
  - {id: n, type: u1}
  - {id: next, type: t, if: n == 9}
instances:
  first: {value: _root.n}
  own: {value: n}
  up: {value: '_parent.as<t>.n', if: n != 9}
";

#[test]
fn a_first_type_that_reads_itself_is_asked_once_and_keeps_its_root() {
    let said = [
        // `_root` is the outermost structure, wherever it is said.
        ("next.first", "9"),
        ("first", "9"),
        // The first structure alone is asked: its type is read twice, and
        // the second one would say no.
        ("own", "9"),
        ("next.own", "1"),
    ];
    confirmed(&judged(LIST, &[9, 1], &said));
    let said = [("next.first", "1"), ("own", "1"), ("next.own", "9")];
    denied(&judged(LIST, &[9, 1], &said));
    // Three deep: each is asked of the root it was read under.
    let said = [("next.next.first", "9"), ("next.next.own", "1")];
    confirmed(&judged(LIST, &[9, 9, 1], &said));
}

#[test]
fn the_parent_of_a_first_type_read_again_is_of_the_type_it_is_seen_as() {
    let said = [("next.up", "9"), ("next.next.up", "8")];
    let description = LIST.replace("n == 9", "n >= 8");
    confirmed(&judged(&description, &[9, 8, 1], &said)[..1]);
    let description = description.replace("n != 9", "n < 8");
    confirmed(&judged(&description, &[9, 8, 1], &said)[1..]);
}

#[test]
fn the_first_structure_has_no_parent_whichever_way_it_is_asked() {
    // The evaluator has no stream, so the engines are asked: around the
    // description there is one more structure, which is not the parent.
    let said = [("_parent._io.size", "2")];
    let alone = "seq:\n  - {id: n, type: u1}\n  - {id: m, type: u1}\n";
    let judged_alone = judged(alone, &[9, 1], &said);
    assert!(
        matches!(judged_alone[0].verdict, Verdict::NotJudged(_)),
        "{judged_alone:?}"
    );
    assert_eq!(refused(&judged_alone[0]), ["expr/_parent of a root"]);
    // Of a type that has a parent where it is read inside itself, the first
    // structure says that it has none.
    denied(&judged(LIST, &[9, 1], &said));
}

/// A first type that reads itself, with types and an enum of its own.
const NAMES: &str = "
seq:
  - {id: n, type: u1}
  - id: body
    type:
      switch-on: n
      cases: {9: pair, _: lone}
  - {id: next, type: t, if: n == 9}
types:
  pair:
    seq: [{id: a, type: u1}, {id: b, type: u1}]
    instances:
      sum: {value: a + b}
  lone:
    seq: [{id: a, type: u1}]
    instances:
      twice: {value: a * 2}
enums:
  kind: {9: nine, 1: one}
instances:
  named: {value: n, enum: kind}
";

#[test]
fn a_question_names_what_the_first_type_names() {
    let bytes = [9, 3, 4, 1, 5];
    let said = [
        // An enum and types by the names they have in the first type.
        ("named", "kind::nine"),
        ("named", "t::kind::nine"),
        ("next.named", "kind::one"),
        ("body.as<pair>.sum", "7"),
        ("body.as<t::pair>.sum", "7"),
        ("next.body.as<lone>.twice", "10"),
        ("sizeof<pair>", "2"),
        ("sizeof<pair> + sizeof<t::lone>", "3"),
        // The first structure by its own name.
        ("_root.named", "kind::nine"),
        ("_root.next.body.as<lone>.twice", "10"),
        // Its stream is the one that is read, left where its sequence ends.
        ("_io.size", "5"),
        ("_io.pos", "5"),
        ("_io.eof", "true"),
        ("_io.size - next.body.as<lone>.twice", "-5"),
    ];
    confirmed(&judged(NAMES, &bytes, &said));
    let said = [
        ("named", "kind::one"),
        ("body.as<pair>.sum", "8"),
        ("sizeof<pair>", "1"),
        ("_io.size", "4"),
        ("_io.pos", "4"),
    ];
    denied(&judged(NAMES, &bytes, &said));
}

#[test]
fn the_size_of_the_first_type_is_what_it_was_when_the_engines_are_asked() {
    let description = "
seq:
  - {id: n, type: u1}
  - {id: m, type: u2le}
instances:
  size: {value: _sizeof}
  double: {value: 'sizeof<t> * 2'}
";
    // The evaluator has no size of a type: the engines alone say.
    let said = [("size", "3"), ("double", "6"), ("_sizeof", "3")];
    confirmed(&judged(description, &[1, 2, 3], &said));
    denied(&judged(description, &[1, 2, 3], &[("size", "4")]));
}

#[test]
fn a_name_of_the_language_is_no_type_of_the_description() {
    // A type may have the name of a number of the language: a cast to that
    // name is to the number, from around as in the description.
    let description = "
seq:
  - {id: n, type: u1}
  - {id: next, type: t, if: n == 9}
types:
  u1:
    seq: [{id: x, type: u2le}]
  bytes:
    seq: [{id: x, type: u2le}]
instances:
  own: {value: n}
";
    let said = [("own.as<u1>", "9"), ("next.own.as<u1> + 1", "2")];
    confirmed(&judged(description, &[9, 1], &said));
}

#[test]
fn a_division_is_asked_from_around_and_what_cannot_be_said_is_refused() {
    // A division is handed from one structure to another, so it is asked
    // from around as anything else.
    let fields = "seq:\n  - {id: n, type: u1}\n  - {id: d, type: u1}\n";
    let ratio = "instances:\n  ratio: {value: n / d}\n";
    let description = format!("{fields}{ratio}");
    let said = [("ratio", "3")];
    confirmed(&judged(&description, &[7, 2], &said));
    denied(&judged(&description, &[7, 2], &[("ratio", "2")]));
    // What the lowering cannot say is told by the construct that stands
    // in the way, in the first type.
    let digits = "{d}".repeat(65);
    let text = format!("  text: {{value: 'f\"{digits}\"'}}\n");
    let neither = [("ratio + text.length", "68")];
    let neither = judged(&format!("{description}{text}"), &[7, 2], &neither);
    assert_eq!(neither[0].verdict, Verdict::Holds, "{neither:?}");
    let joined = "expr/a string joined from more than 64 pieces";
    assert_eq!(refused(&neither[0]), [joined]);

    // A first type that is read again: from around, the first structure
    // alone is asked, and the second has another ratio.
    let again = format!("{fields}  - {{id: next, type: t, if: n == 9}}\n{ratio}");
    confirmed(&judged(&again, &[9, 3, 8, 2], &said));
    denied(&judged(&again, &[9, 3, 8, 2], &[("ratio", "4")]));
}

#[test]
fn a_first_type_read_again_through_an_import_is_asked_once() {
    let other = "meta: {id: other, imports: [t]}
seq: [{id: back, type: t}]
enums:
  kind: {9: nine}
";
    let description = "  imports: [other]
seq:
  - {id: n, type: u1}
  - {id: o, type: other, if: n == 9}
instances:
  own: {value: n}
  first: {value: _root.n}
  named: {value: n, enum: 'other::kind'}
";
    let said = [
        ("own", "9"),
        ("o.back.own", "1"),
        // Read from another description, a first type is a root again.
        ("o.back.first", "1"),
        // What the first description imports is named from around it too.
        ("named", "other::kind::nine"),
    ];
    let suite = Suite::new();
    suite.write("formats/other.ksy", other);
    let row = suite.add("t", description, &[9, 1], &asserts(&said)).row();
    assert_eq!(row.outcome, Outcome::Passes(None), "{row:?}");
    confirmed(&row.asserts);
}

#[test]
fn the_two_specifications_of_a_first_type_read_again_pass_with_the_engines() {
    let Some(rows) = kaitai() else {
        return;
    };
    for (name, value) in [
        ("nav_root_recursive", "next.root_value"),
        ("nav_parent_recursive", "next.parent_value"),
    ] {
        let row = rows.iter().find(|row| row.name == name).expect(name);
        assert_eq!(row.outcome, Outcome::Passes(None), "{row:?}");
        let asked = row.asserts.iter().find(|one| one.actual == value);
        let asked = asked.unwrap_or_else(|| panic!("{name}: no assert on {value}"));
        confirmed(std::slice::from_ref(asked));
    }
    // Nowhere do the engines deny what the evaluator finds.
    for row in rows {
        for one in &row.asserts {
            let both = (&one.verdict, &one.engines);
            assert!(
                !matches!(both, (Verdict::Fails(_), Engines::Deny)),
                "{}: {one:?}",
                row.name
            );
        }
    }
}
