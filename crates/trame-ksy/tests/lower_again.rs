//! Instances that read what is being read: each is found, and is the way to
//! that structure. The plans are run on bytes by the reference engine.

use trame_core::json::{Unwritten, json};
use trame_core::lower::{Given, Lowered, MAX_KEPT, Reading, Value, lower, lower_given};
use trame_core::model::Library;
use trame_core::plan::{self, Op, Parsed};
use trame_ksy::coverage::lowering;
use trame_ksy::import::import;

fn library(sources: &[&str], imports: &[&[usize]]) -> Library {
    Library {
        roots: sources
            .iter()
            .map(|source| import(source).unwrap())
            .collect(),
        imports: imports.iter().map(|of| of.to_vec()).collect(),
    }
}

fn lowered_with(sources: &[&str], imports: &[&[usize]]) -> Lowered {
    let lowered =
        lower(&library(sources, imports)).unwrap_or_else(|refused| panic!("refused: {refused:?}"));
    assert_eq!(lowered.unread, Vec::<String>::new());
    lowered
}

fn lowered(source: &str) -> Lowered {
    lowered_with(&[source], &[&[]])
}

fn fields(lowered: &Lowered, input: &[u8]) -> Parsed {
    let parsed = plan::run(&lowered.plan, input).unwrap();
    parsed.expect("no match")
}

/// The data, then each instance left out.
fn found(lowered: &Lowered, input: &[u8]) -> String {
    let parsed = fields(lowered, input);
    let mut out = json(lowered, &parsed, input).unwrap();
    for left in lowered.left_out(&parsed) {
        out.push_str(&format!("; {left}"));
    }
    out
}

/// A description whose first type is `t`, little-endian.
fn described(rest: &str) -> String {
    format!("meta: {{id: t, endian: le, encoding: ASCII}}\n{rest}")
}

fn read(rest: &str, input: &[u8]) -> String {
    found(&lowered(&described(rest)), input)
}

/// The rules of a plan that say what they read.
fn say(lowered: &Lowered) -> Vec<&str> {
    let rules = lowered.plan.rules.iter();
    let say = rules.filter(|rule| matches!(rule.body, Op::Open { .. }));
    say.map(|rule| rule.name.as_str()).collect()
}

/// The rules of a plan that ask whether something is being read.
fn ask(lowered: &Lowered) -> Vec<&str> {
    let rules = lowered.plan.rules.iter();
    let ask = rules.filter(|rule| format!("{:?}", rule.body).contains("Again {"));
    ask.map(|rule| rule.name.as_str()).collect()
}

/// Nodes that say where the next one is: 9 ends the list.
const NODES: &str = "
seq: [{id: node, type: node}]
types:
  node:
    seq: [{id: next, type: u1}]
    instances: {then: {pos: next, type: node, if: next != 9}}
";

#[test]
fn a_list_that_comes_back_ends_where_it_does() {
    let list = lowered(&described(NODES));
    let node = |next: u8, then: &str| format!(r#"{{"next":{next},"then":{then}}}"#);
    let whole = |node: String| format!(r#"{{"node":{node}}}"#);
    // A node that is its own next, two that are each other's, and one that
    // leads to a round it is not in.
    let itself = node(0, r#"{"path":"node"}"#);
    assert_eq!(found(&list, &[0]), whole(itself));
    let two = node(1, &node(0, r#"{"path":"node"}"#));
    assert_eq!(found(&list, &[1, 0]), whole(two));
    let after = node(1, &node(2, &node(1, r#"{"path":"node/then"}"#)));
    assert_eq!(found(&list, &[1, 2, 1]), whole(after));
    // One that ends is read to its end.
    let ends = node(2, r#"{"next":1,"then":{"next":9}}"#);
    assert_eq!(found(&list, &[2, 9, 1]), whole(ends));
    // Only what may come back asks: not what reads the first node.
    assert_eq!(say(&list), ["t::node"]);
    assert_eq!(ask(&list), ["t::node"]);
    let far = "seq: []\ninstances: {node: {pos: 0, type: node}}\n";
    let nodes = NODES.replace("\nseq: [{id: node, type: node}]\n", far);
    let far = lowered(&described(&nodes));
    assert_eq!(found(&far, &[0]), whole(node(0, r#"{"path":"node"}"#)));
    assert_eq!(ask(&far), ["t::node"]);
}

#[test]
fn a_file_may_be_inside_itself() {
    // The first type at the start of the file: the outermost structure,
    // which is at no name.
    let itself = "
seq: [{id: a, type: u1}]
instances: {again: {pos: 0, type: t}}
";
    assert_eq!(read(itself, &[7]), r#"{"a":7,"again":{"path":""}}"#);
    // Elsewhere it is another, which is then itself.
    let further = itself.replace("pos: 0", "pos: 1");
    assert_eq!(
        read(&further, &[7, 8]),
        r#"{"a":7,"again":{"a":8,"again":{"path":"again"}}}"#
    );
    // What it asks of the first structure is not known where that one
    // starts: the same is read once more, and found in there.
    let asks = "
seq: [{id: a, type: u1}]
instances:
  again: {pos: 0, type: t}
  far: {pos: _root.a, type: u1}
";
    assert_eq!(
        read(asks, &[1, 8]),
        r#"{"a":1,"again":{"a":1,"again":{"path":"again"},"far":8},"far":8}"#
    );
    // Whatever it is: that it is the number of another thing that is known
    // says nothing.
    assert_eq!(
        read(asks, &[0, 8]),
        r#"{"a":0,"again":{"a":0,"again":{"path":"again"},"far":0},"far":0}"#
    );
    // Where its stream starts is known, by whatever name.
    let by_name = itself.replace("pos: 0", "io: _root._io, pos: 0");
    assert_eq!(read(&by_name, &[7]), r#"{"a":7,"again":{"path":""}}"#);
    let value = itself.replace("t}}", "t}, body: {pos: 0, size: again.a}}");
    assert_eq!(
        read(&value, &[1]),
        r#"{"a":1,"again":{"path":""},"body":"01"}"#
    );
}

#[test]
fn the_first_structure_given_values_is_not_that_of_a_call() {
    // Its values are written in its rule: no call hands them to it.
    let source = "
params: [{id: p, type: u1}]
seq: [{id: a, type: u1}]
instances: {again: {pos: 0, type: t(3)}}
";
    let library = library(&[&described(source)], &[&[]]);
    let given = Given::of(&library, &[("p".to_string(), Value::from("3"))]).unwrap();
    let lowered = lower_given(&given).unwrap();
    assert_eq!(lowered.unread, Vec::<String>::new());
    assert_eq!(
        found(&lowered, &[7]),
        r#"{"a":7,"again":{"a":7,"again":{"path":"again"}}}"#
    );
    assert_eq!((say(&lowered).len(), ask(&lowered).len()), (1, 1));
}

#[test]
fn a_structure_is_the_same_through_others() {
    // A directory whose first entry is itself, and one whose second entry
    // is the one it is in.
    let source = "
seq: [{id: root, type: directory}]
types:
  directory:
    seq:
      - {id: count, type: u1}
      - {id: entries, type: entry, repeat: expr, repeat-expr: count}
  entry:
    seq: [{id: name, type: str, size: 2}, {id: at, type: u1}]
    instances: {inside: {pos: at, type: directory, if: at != 9}}
";
    let input = b"\x02. \x00b \x07\x02. \x07..\x00";
    let entry = |name: &str, at: u8, inside: &str| {
        format!(r#"{{"name":"{name}","at":{at},"inside":{inside}}}"#)
    };
    let directory =
        |one: String, other: String| format!(r#"{{"count":2,"entries":[{one},{other}]}}"#);
    let inside = directory(
        entry(". ", 7, r#"{"path":"root/entries/1/inside"}"#),
        entry("..", 0, r#"{"path":"root"}"#),
    );
    let root = directory(
        entry(". ", 0, r#"{"path":"root"}"#),
        entry("b ", 7, &inside),
    );
    let lowered = lowered(&described(source));
    assert_eq!(found(&lowered, input), format!(r#"{{"root":{root}}}"#));
    assert_eq!(say(&lowered), ["t::directory"]);
}

#[test]
fn what_is_handed_and_the_size_of_the_view_tell_structures_apart() {
    // The same place with another argument is another structure, until the
    // argument comes back.
    let argument = "
seq: [{id: a, type: 'node(0)'}]
types:
  node:
    params: [{id: p, type: u1}]
    seq: [{id: v, type: u1}]
    instances: {again: {pos: 0, type: 'node((p + 1) % 3)'}}
";
    assert_eq!(
        read(argument, &[5]),
        r#"{"a":{"v":5,"again":{"v":5,"again":{"v":5,"again":{"path":"a"}}}}}"#
    );
    // So is one that asks another value of what holds it.
    let parent = "
seq: [{id: k, type: u1}, {id: a, type: holder}]
types:
  holder:
    seq: [{id: k, type: u1}]
    instances: {in: {pos: 0, type: node}}
  node:
    seq: [{id: v, type: u1}, {id: w, size: _parent.k}]
    instances: {held: {pos: v, type: holder}}
";
    assert_eq!(
        read(parent, &[2, 0, 1, 9]),
        concat!(
            r#"{"k":2,"a":{"k":0,"in":{"v":2,"w":"","#,
            r#""held":{"k":1,"in":{"v":2,"w":"00","held":{"path":"a/in/held"}}}}}}"#
        )
    );
    // The same type at the same place, in a view of another size.
    let sized = "
seq: [{id: a, type: node, size: 2}]
types:
  node:
    seq: [{id: v, type: u1}]
    instances:
      whole: {pos: 0, type: node, io: _root._io}
      here: {pos: 0, type: node}
      all: {pos: 0, size-eos: true}
";
    assert_eq!(
        read(sized, &[1, 2, 3]),
        concat!(
            r#"{"a":{"v":1,"whole":{"v":1,"whole":{"path":"a/whole"},"#,
            r#""here":{"path":"a/whole"},"all":"010203"},"here":{"path":"a"},"all":"0102"}}"#
        )
    );
}

#[test]
fn a_structure_is_the_same_in_whatever_field_reads_it() {
    // Chosen among types, in bytes counted for it: the case that is taken
    // asks for its own type.
    let chosen = "
seq: [{id: a, type: one}]
types:
  one:
    seq: [{id: kind, type: u1}]
    instances:
      next:
        pos: 0
        size: 2
        type: {switch-on: kind, cases: {1: one, 2: two}}
  two:
    seq: [{id: v, type: u1}]
    instances: {back: {pos: 0, size: 2, type: two}}
";
    assert_eq!(
        read(chosen, &[1, 7, 0]),
        r#"{"a":{"kind":1,"next":{"kind":1,"next":{"path":"a/next"}}}}"#
    );
    assert_eq!(
        read(chosen, &[1, 7]),
        r#"{"a":{"kind":1,"next":{"path":"a"}}}"#
    );
    assert_eq!(
        read(chosen, &[2, 7]),
        r#"{"a":{"kind":2,"next":{"v":2,"back":{"path":"a/next"}}}}"#
    );
    assert_eq!(read(chosen, &[3, 7]), r#"{"a":{"kind":3,"next":"0307"}}"#);
}

#[test]
fn a_type_of_another_description_may_be_inside_itself() {
    let first = "
meta: {id: t, imports: [other]}
seq: [{id: a, type: u1}, {id: b, type: other}]
";
    let other = "
meta: {id: other}
seq: [{id: v, type: u1}]
instances: {again: {pos: 1, type: other}}
";
    let lowered = lowered_with(&[first, other], &[&[1], &[]]);
    assert_eq!(
        found(&lowered, &[1, 2]),
        r#"{"a":1,"b":{"v":2,"again":{"path":"b"}}}"#
    );
}

#[test]
fn a_value_asked_of_what_is_being_read_is_that_of_the_structure() {
    // `body` is where the next node says, which may be this one.
    let source = "
seq: [{id: node, type: node}]
types:
  node:
    seq: [{id: next, type: u1}, {id: size, type: u1}]
    instances:
      then: {pos: next, type: node, if: next != 9}
      body: {pos: 0, size: then.size}
";
    assert_eq!(
        read(source, &[0, 1]),
        r#"{"node":{"next":0,"size":1,"then":{"path":"node"},"body":"00"}}"#
    );
    assert_eq!(
        read(source, &[2, 1, 0, 3]),
        concat!(
            r#"{"node":{"next":2,"size":1,"then":{"next":0,"size":3,"#,
            r#""then":{"path":"node"},"body":"02"},"body":"020100"}}"#
        )
    );
    // What it must be is checked of it too. Where it is not, it is no
    // match, and is not read again either: it would be without end.
    let valid = "
seq: [{id: node, type: node}]
types:
  node:
    seq: [{id: size, type: u1}, {id: most, type: u1}]
    instances:
      a: {pos: 0, type: node, valid: {expr: _.size <= most}}
      b: {pos: 0, type: node, valid: {expr: _.size <= most}}
";
    assert_eq!(
        read(valid, &[1, 1]),
        r#"{"node":{"size":1,"most":1,"a":{"path":"node"},"b":{"path":"node"}}}"#
    );
    assert_eq!(
        read(valid, &[2, 1]),
        concat!(
            r#"{"node":{"size":2,"most":1}}"#,
            "; node/a (t::node/a): the bytes at its position do not match",
            "; node/b (t::node/b): the bytes at its position do not match",
        )
    );
}

#[test]
fn being_read_for_values_alone_does_not_tell_structures_apart() {
    let source = "
seq: [{id: node, type: 'node(4)'}]
types:
  node:
    params: [{id: p, type: u1}]
    seq: [{id: size, type: u1}]
    instances:
      me: {pos: 0, type: node(p)}
      body: {pos: 0, size: me.size}
";
    let lowered = lowered(&described(source));
    let node = (lowered.plan.rules.iter()).find(|rule| rule.name == "t::node");
    let node = node.unwrap();
    let Op::Open { numbers, .. } = &node.body else {
        panic!("it says nothing");
    };
    // `p`, where its stream starts, and what tells how it is read.
    assert_eq!((node.params, numbers.len()), (3, 2));
    let node = r#"{"size":1,"me":{"path":"node"},"body":"01"}"#;
    assert_eq!(found(&lowered, &[1]), format!(r#"{{"node":{node}}}"#));
}

#[test]
fn an_instance_that_takes_its_place_from_others_is_found() {
    // From a list, which is read ahead of it.
    let listed = "
seq:
  - {id: places, type: u1, repeat: expr, repeat-expr: 3}
  - {id: node, type: node}
types:
  node:
    seq: [{id: next, type: u1}]
    instances: {then: {pos: '_root.places[next]', type: node, if: next < 3}}
";
    assert_eq!(
        read(listed, &[3, 4, 5, 1, 2, 1]),
        concat!(
            r#"{"places":[3,4,5],"node":{"next":1,"then":{"next":2,"then":{"next":1,"#,
            r#""then":{"path":"node/then"}}}}}"#
        )
    );
    // From where the last one ended: that is not worked out for one that was
    // found, so what comes after it is not read.
    let after = "
seq: [{id: n, type: u1}, {id: node, size: n, type: node}]
types:
  node:
    seq: []
    instances: {me: {size: _root.n, type: node}, next: {type: u1}}
";
    assert_eq!(
        read(after, &[2, 7, 7]),
        concat!(
            r#"{"n":2,"node":{"me":{"path":"node"}}}"#,
            "; node/next (t::node/next): its position cannot be worked out"
        )
    );
}

#[test]
fn an_instance_that_the_sequence_needs_has_no_end() {
    // Kaitai reads it where the field asks for it, and never ends either.
    let source = "
seq: [{id: a, type: u1}, {id: b, size: again.a}]
instances: {again: {pos: 0, type: t}}
";
    let lowered = lowered(&described(source));
    assert_eq!(plan::run(&lowered.plan, &[0]), Err(plan::Error::TooDeep));
    assert_eq!(say(&lowered), Vec::<&str>::new());
}

#[test]
fn a_plan_whose_types_do_not_come_back_asks_nothing() {
    let once = NODES.replace("type: node, if", "type: last, if") + "  last: {seq: []}\n";
    let lowered = lowered(&described(&once));
    assert_eq!(say(&lowered), Vec::<&str>::new());
    let same = |field: &trame_core::lower::Field| field.reading == Reading::Same;
    assert!(!lowered.fields.iter().any(same));
}

#[test]
fn a_rule_that_keeps_all_it_may_still_asks() {
    // So many fields whose numbers are kept, all asked for at the end. The
    // rule is also told where its stream starts.
    let names: Vec<String> = (1..MAX_KEPT).map(|at| format!("f{at}")).collect();
    let fields: Vec<String> = (names.iter())
        .map(|name| format!("    - {{id: {name}, type: u1}}\n"))
        .collect();
    let source = described(&format!(
        "seq: [{{id: node, type: node}}]\ntypes:\n  node:\n    seq:\n{}    - \
         {{id: end, size: 0, if: '{} == 1'}}\n    instances: {{me: {{pos: 0, type: node}}}}\n",
        fields.concat(),
        names.join(" + "),
    ));
    let lowered = lowered(&source);
    let node = |rule: &&plan::Rule| rule.name == "t::node";
    let rule = lowered.plan.rules.iter().find(node).unwrap();
    assert_eq!(rule.slots, MAX_KEPT + 2);
    let data = found(&lowered, &[0; MAX_KEPT - 1]);
    assert!(data.ends_with(r#""me":{"path":"node"}}}"#), "{data}");
}

#[test]
fn a_way_to_what_is_not_around_is_an_error_and_not_a_crash() {
    let list = lowered(&described(NODES));
    let input = [1, 0];
    let parsed = fields(&list, &input);
    let [stream] = &parsed.streams[..] else {
        panic!("one way: {parsed:?}");
    };
    assert_eq!(stream.bytes, [1, 0, 0, 0]);
    let with = |bytes: &[u8]| {
        let mut parsed = parsed.clone();
        parsed.streams[0].bytes = bytes.to_vec();
        json(&list, &parsed, &input)
    };
    assert!(with(&[1, 0, 0, 0]).is_ok());
    assert_eq!(
        with(&[0, 0, 0, 0]).unwrap(),
        r#"{"node":{"next":1,"then":{"next":0,"then":{"path":""}}}}"#
    );
    // A field that is no structure, one that is not there, and no number.
    for bytes in [&[2, 0, 0, 0][..], &[9, 0, 0, 0], &[255; 4], &[1, 0], &[]] {
        assert!(
            matches!(with(bytes), Err(Unwritten::Malformed(_))),
            "{bytes:?}"
        );
    }
}

#[test]
fn a_way_that_holds_something_is_an_error() {
    let source = "
seq: [{id: a, type: u1}]
instances: {me: {pos: 0, type: t}, b: {pos: 0, type: u1}}
";
    let lowered = lowered(&described(source));
    let mut parsed = fields(&lowered, &[7]);
    assert_eq!(
        json(&lowered, &parsed, &[7]).unwrap(),
        r#"{"a":7,"me":{"path":""},"b":7}"#
    );
    assert_eq!(parsed.spans.len(), 3);
    parsed.spans[1].inside = 1;
    let wrong = json(&lowered, &parsed, &[7]);
    assert!(matches!(wrong, Err(Unwritten::Malformed(_))), "{wrong:?}");
}

#[test]
fn ways_that_would_fill_the_memory_are_an_error() {
    // Nodes inside one another under a long name, the last of which holds
    // itself many times.
    let name = "n".repeat(250);
    let source = format!(
        "
seq: [{{id: node, type: node}}]
types:
  node:
    seq:
      - {{id: next, type: u1}}
      - {{id: count, type: u2}}
      - {{id: all, type: entry, repeat: expr, repeat-expr: count}}
    instances: {{{name}: {{pos: 3 * next, type: node, if: next != 0}}}}
  entry:
    seq: []
    instances: {{node: {{pos: 3 * 100, type: node}}}}
"
    );
    let lowered = lowered(&described(&source));
    let with = |count: u16| {
        let nodes = (1..=100).map(|next| [next, 0, 0]);
        let mut input = nodes.collect::<Vec<_>>().concat();
        input.push(0);
        input.extend_from_slice(&count.to_le_bytes());
        let parsed = fields(&lowered, &input);
        json(&lowered, &parsed, &input)
    };
    // Each way is 25 thousand bytes long.
    let some = with(20).unwrap();
    assert_eq!(some.matches(r#""path""#).count(), 20);
    assert!(some.len() > 500_000);
    assert!(matches!(with(200), Err(Unwritten::TooMuch(_))));
}

#[test]
fn the_way_to_a_structure_is_not_counted_as_one_more_field() {
    let list = lowered(&described(NODES));
    let data = |field: &&trame_core::lower::Field| field.reading != Reading::Same;
    assert_eq!(
        list.fields.iter().filter(data).count() + 1,
        list.fields.len()
    );
    let once = lowered(&described(&NODES.replace("type: node, if", "type: u1, if")));
    let row = |name: &str, lowered: Lowered| {
        let report = lowering(&[(name.to_string(), Ok(Ok(lowered)))], &[]);
        let row = report.lines().find(|line| line.contains(name));
        row.unwrap().replace(name, "").replace("| 2 |", "|")
    };
    // `node`, `next` and `then`, whatever `then` may be.
    assert_eq!(row("list.ksy", list), row("once.ksy", once));
}
