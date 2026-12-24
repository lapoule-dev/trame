//! How the values that structures ask of one another are carried, and the
//! numbers that a rule keeps for it. The plans are run on bytes by the
//! reference engine.

use trame_core::json::json;
use trame_core::lower::{Lowered, lower};
use trame_core::model::Library;
use trame_core::plan::{self, Rule};
use trame_ksy::import::import;

fn library(source: &str) -> Library {
    Library::alone(import(source).unwrap())
}

/// The plan of a description, once nothing is left unread.
fn lowered(source: &str) -> Lowered {
    let lowered = lower(&library(source)).unwrap_or_else(|refused| panic!("{refused:?}"));
    assert_eq!(lowered.unread, [""; 0], "{:?}", lowered.why_unread);
    lowered
}

/// The data of these bytes, then each instance left out; `no match` when
/// they do not match.
fn found(lowered: &Lowered, input: &[u8]) -> String {
    let Some(parsed) = plan::run(&lowered.plan, input).unwrap() else {
        return "no match".into();
    };
    let mut out = json(lowered, &parsed, input).unwrap();
    for left in lowered.left_out(&parsed) {
        out.push_str(&format!("; {left}"));
    }
    out
}

fn rule<'a>(lowered: &'a Lowered, name: &str) -> &'a Rule {
    let rule = lowered.plan.rules.iter().find(|rule| rule.name == name);
    rule.unwrap_or_else(|| panic!("no rule {name}"))
}

/// The values of the fields of this name, in the order of the data.
fn all(data: &str, name: &str) -> Vec<String> {
    let key = format!("\"{name}\":");
    let after = data.split(&key).skip(1);
    after
        .map(|after| {
            let end = after.find([',', '}']).unwrap();
            after[..end].trim_matches('"').to_string()
        })
        .collect()
}

/// Items that ask the structure around them for one another: `after` is as
/// long as the item that `next` counts says, which asks the first structure
/// for a number again.
const ROOT: &str = "
meta:
  id: t
seq:
  - id: head
    type: head
types:
  head:
    seq:
      - id: bias
        type: u1
      - id: items
        type: item
        repeat: expr
        repeat-expr: 3
  item:
    seq:
      - id: next
        type: u1
      - id: v
        type: u1
    instances:
      biased:
        value: v + _root.head.bias
      after:
        pos: 0
        size: _root.head.items[next].biased
";

#[test]
fn a_value_of_the_first_structure_has_one_name_wherever_it_is_asked_from() {
    let plan = lowered(ROOT);
    let data = found(&plan, &[1, 1, 1, 2, 1, 0, 2]);
    assert_eq!(all(&data, "after"), ["0101", "010101", "0101"]);
    // What an item is handed: where the items start, how many there are
    // and where the stream ends, each with whether it is there; the bias;
    // where its stream starts; and what it is read for.
    let item = rule(&plan, "t::item");
    assert!(item.params <= 8, "{} values", item.params);
}

#[test]
fn the_first_structure_of_another_description_keeps_its_name() {
    let other = "
meta:
  id: other
seq:
  - id: bias
    type: u1
  - id: items
    type: item
    repeat: expr
    repeat-expr: 2
types:
  item:
    seq:
      - id: v
        type: u1
    instances:
      biased:
        value: v + _root.bias
";
    let first = "
meta:
  id: t
  imports:
    - other
seq:
  - id: bias
    type: u1
  - id: which
    type: u1
  - id: o
    type: other
  - id: x
    size: o.items[which].biased
";
    let library = Library {
        roots: vec![import(first).unwrap(), import(other).unwrap()],
        imports: vec![vec![1], Vec::new()],
    };
    let plan = lower(&library).unwrap();
    // The bias of `other` is 1, and that of the first structure 7.
    let data = found(&plan, b"\x07\x01\x01\x05\x02abcdefghijkl");
    assert_eq!(all(&data, "x"), ["616263"]);
}

#[test]
fn a_type_of_a_choice_gives_what_one_written_after_it_asks_of_the_element_before() {
    // `few` is written first, and only `many` says that its `v` is wanted.
    let plan = lowered(
        "
meta:
  id: t
seq:
  - id: which
    type: u1
  - id: items
    type:
      switch-on: _index % 2
      cases:
        0: few
        1: many(items[_index - 1].as<few>.v)
    repeat: expr
    repeat-expr: 4
  - id: x
    size: items[which].as<many>.sum
types:
  few:
    seq:
      - id: v
        type: u1
  many:
    params:
      - id: before
        type: u1
    seq:
      - id: w
        type: u1
    instances:
      sum:
        value: before + w
",
    );
    for (which, sum) in [(1, 3 + 1), (3, 5 + 2)] {
        let input = [&[which, 3, 1, 5, 2][..], &[b'x'; 20]].concat();
        assert_eq!(all(&found(&plan, &input), "x"), ["78".repeat(sum)]);
    }
}
