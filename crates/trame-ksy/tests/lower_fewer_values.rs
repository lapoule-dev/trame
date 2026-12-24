//! How the values that structures ask of one another are carried, and the
//! numbers that a rule keeps for it. The plans are run on bytes by the
//! reference engine.

use trame_core::json::json;
use trame_core::lower::{Lowered, lower};
use trame_core::model::Library;
use trame_core::plan;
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
