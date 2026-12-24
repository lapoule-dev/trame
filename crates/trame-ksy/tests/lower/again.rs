//! Instances that read what is being read: each is found, and is the way to
//! that structure. The plans are run on bytes by the reference engine.

use trame_core::json::{Unwritten, json};
use trame_core::lower::{Field, Given, Lowered, MAX_KEPT, Reading, Value, lower_given};
use trame_core::plan::{self, Op, Parsed, Rule};
use trame_ksy::coverage::lowering;
use trame_testing::lowering::{
    data_of, described, libraries, library, lowered, made, numbered, reads, rule,
};

fn parsed(lowered: &Lowered, input: &[u8]) -> Parsed {
    plan::run(&lowered.plan, input).unwrap().expect("no match")
}

/// The rules of a plan that say what they read, and those that ask whether
/// something is being read.
fn say_and_ask(lowered: &Lowered) -> [Vec<&str>; 2] {
    let named = |is: fn(&Rule) -> bool| {
        let rules = lowered.plan.rules.iter().filter(|rule| is(rule));
        rules.map(|rule| rule.name.as_str()).collect()
    };
    [
        named(|rule| matches!(rule.body, Op::Open { .. })),
        named(|rule| format!("{:?}", rule.body).contains("Again {")),
    ]
}

/// Nodes that say where the next one is: 9 ends the list.
const NODES: &str = "seq: [{id: node, type: node}]\ntypes: {node: {seq: [{id: next, type: u1}], instances: {then: {pos: next, type: node, if: next != 9}}}}\n";

#[test]
fn a_list_that_comes_back_ends_where_it_does() {
    let source = described(NODES);
    reads(
        &source,
        r#"
        # A node that is its own next, two that are each other's, and one that
        # leads to a round it is not in.
        00 => {"node":{"next":0,"then":{"path":"node"}}}
        0100 => {"node":{"next":1,"then":{"next":0,"then":{"path":"node"}}}}
        010201 => {"node":{"next":1,"then":{"next":2,"then":{"next":1,"then":{"path":"node/then"}}}}}
        # One that ends is read to its end.
        020901 => {"node":{"next":2,"then":{"next":1,"then":{"next":9}}}}
        "#,
    );
    // Only what may come back asks: not what reads the first node, be it a
    // field or an instance. Where the types do not come back, nothing does.
    assert_eq!(say_and_ask(&lowered(&source)), [["t::node"], ["t::node"]]);
    let far = source.replace(
        "seq: [{id: node, type: node}]\n",
        "seq: []\ninstances: {node: {pos: 0, type: node}}\n",
    );
    reads(&far, r#"00 => {"node":{"next":0,"then":{"path":"node"}}}"#);
    assert_eq!(say_and_ask(&lowered(&far))[1], ["t::node"]);
    let once = lowered(
        &source
            .replace("type: node, if", "type: last, if")
            .replace("}}}}\n", "}}}, last: {seq: []}}\n"),
    );
    assert_eq!(say_and_ask(&once), [[""; 0]; 2]);
    assert!(
        !once
            .fields
            .iter()
            .any(|field| field.reading == Reading::Same)
    );
}

#[test]
fn a_file_may_be_inside_itself() {
    // The first type at the start of the file: the outermost structure,
    // which is at no name.
    reads(
        &described("seq: [{id: a, type: u1}]\ninstances: {again: {$}}\n"),
        r#"
        pos: 0, type: t => 07 => {"a":7,"again":{"path":""}}
        # Elsewhere it is another, which is then itself.
        pos: 1, type: t => 0708 => {"a":7,"again":{"a":8,"again":{"path":"again"}}}
        # What it asks of the first structure is not known where that one
        # starts: the same is read once more, and found in there. Whatever it
        # is: that it is the number of another thing that is known says
        # nothing.
        pos: 0, type: t}, far: {pos: _root.a, type: u1 => 0108 => {"a":1,"again":{"a":1,"again":{"path":"again"},"far":8},"far":8}
        => 0008 => {"a":0,"again":{"a":0,"again":{"path":"again"},"far":0},"far":0}
        # Where its stream starts is known, by whatever name.
        io: _root._io, pos: 0, type: t => 07 => {"a":7,"again":{"path":""}}
        pos: 0, type: t}, body: {pos: 0, size: again.a => 01 => {"a":1,"again":{"path":""},"body":"01"}
        "#,
    );
    // The values that the first structure is given are written in its rule: no
    // call hands them to it.
    let source = "params: [{id: p, type: u1}]\nseq: [{id: a, type: u1}]\ninstances: {again: {pos: 0, type: t(3)}}\n";
    let library = library(&described(source));
    let lowered =
        lower_given(&Given::of(&library, &[("p".to_string(), Value::from("3"))]).unwrap()).unwrap();
    assert_eq!(lowered.unread, [""; 0]);
    assert_eq!(
        data_of(&lowered, &[7]),
        r#"{"a":7,"again":{"a":7,"again":{"path":"again"}}}"#
    );
    assert_eq!(say_and_ask(&lowered).map(|rules| rules.len()), [1, 1]);
    // So may a type of another description.
    let first = "meta: {id: t, imports: [other]}\nseq: [{id: a, type: u1}, {id: b, type: other}]\n";
    let other =
        "meta: {id: other}\nseq: [{id: v, type: u1}]\ninstances: {again: {pos: 1, type: other}}\n";
    let both = made(&libraries(&[first, other], &[&[1], &[]])).unwrap();
    assert_eq!(
        data_of(&both, &[1, 2]),
        r#"{"a":1,"b":{"v":2,"again":{"path":"b"}}}"#
    );
}

#[test]
fn a_structure_is_the_same_through_others() {
    // A directory whose first entry is itself, and one whose second entry
    // is the one it is in.
    let source = described(
        "
seq: [{id: root, type: directory}]
types:
  directory: {seq: [{id: count, type: u1}, {id: entries, type: entry, repeat: expr, repeat-expr: count}]}
  entry: {seq: [{id: name, type: str, size: 2}, {id: at, type: u1}], instances: {inside: {pos: at, type: directory, if: at != 9}}}
",
    );
    reads(
        &source,
        r#"
        02 '. ' 00 'b ' 07 02 '. ' 07 '..' 00
          => {"root":{"count":2,"entries":[{"name":". ","at":0,"inside":{"path":"root"}},{"name":"b ","at":7,"inside":{"count":2,"entries":[{"name":". ","at":7,"inside":{"path":"root/entries/1/inside"}},{"name":"..","at":0,"inside":{"path":"root"}}]}}]}}
        "#,
    );
    assert_eq!(say_and_ask(&lowered(&source))[0], ["t::directory"]);
}

#[test]
fn what_is_handed_and_the_view_tell_structures_apart() {
    reads(
        "{meta: {id: t, endian: le}, $}\n",
        r#"
        # The same place with another argument is another structure, until the
        # argument comes back.
        seq: [{id: a, type: node(0)}], types: {node: {params: [{id: p, type: u1}], seq: [{id: v, type: u1}], instances: {again: {pos: 0, type: node((p + 1) % 3)}}}}
          => 05 => {"a":{"v":5,"again":{"v":5,"again":{"v":5,"again":{"path":"a"}}}}}
        # So is one that asks another value of what holds it.
        seq: [{id: k, type: u1}, {id: a, type: holder}], types: {
            holder: {seq: [{id: k, type: u1}], instances: {in: {pos: 0, type: node}}},
            node: {seq: [{id: v, type: u1}, {id: w, size: _parent.k}], instances: {held: {pos: v, type: holder}}}}
          => 02000109 => {"k":2,"a":{"k":0,"in":{"v":2,"w":"","held":{"k":1,"in":{"v":2,"w":"00","held":{"path":"a/in/held"}}}}}}
        # The same type at the same place, in a view of another size.
        seq: [{id: a, type: node, size: 2}], types: {node: {seq: [{id: v, type: u1}], instances: {
            whole: {pos: 0, type: node, io: _root._io}, here: {pos: 0, type: node}, all: {pos: 0, size-eos: true}}}}
          => 010203 => {"a":{"v":1,"whole":{"v":1,"whole":{"path":"a/whole"},"here":{"path":"a/whole"},"all":"010203"},"here":{"path":"a"},"all":"0102"}}
        # Chosen among types, in bytes counted for it: the case that is taken
        # asks for its own type.
        seq: [{id: a, type: one}], types: {
            one: {seq: [{id: kind, type: u1}], instances: {next: {pos: 0, size: 2, type: {switch-on: kind, cases: {1: one, 2: two}}}}},
            two: {seq: [{id: v, type: u1}], instances: {back: {pos: 0, size: 2, type: two}}}}
          => 010700 => {"a":{"kind":1,"next":{"kind":1,"next":{"path":"a/next"}}}}
        => 0107 => {"a":{"kind":1,"next":{"path":"a"}}}
        => 0207 => {"a":{"kind":2,"next":{"v":2,"back":{"path":"a/next"}}}}
        => 0307 => {"a":{"kind":3,"next":"0307"}}
        # The place is from a list, which is read ahead of it.
        seq: [{id: places, type: u1, repeat: expr, repeat-expr: 3}, {id: node, type: node}],
          types: {node: {seq: [{id: next, type: u1}], instances: {then: {pos: '_root.places[next]', type: node, if: next < 3}}}}
          => 030405010201 => {"places":[3,4,5],"node":{"next":1,"then":{"next":2,"then":{"next":1,"then":{"path":"node/then"}}}}}
        # From where the last one ended: that is not worked out for one that
        # was found, so what comes after it is not read.
        seq: [{id: n, type: u1}, {id: node, size: n, type: node}], types: {node: {seq: [], instances: {me: {size: _root.n, type: node}, next: {type: u1}}}}
          => 020707 => {"n":2,"node":{"me":{"path":"node"}}}; node/next (t::node/next): its position cannot be worked out
        "#,
    );
    // Being read for its values alone does not: `p`, where its stream
    // starts, and what tells how it is read, are handed to the rule, and two
    // of the three tell.
    let source = "seq: [{id: node, type: node(4)}]\ntypes: {node: {params: [{id: p, type: u1}], seq: [{id: size, type: u1}], instances: {me: {pos: 0, type: node(p)}, body: {pos: 0, size: me.size}}}}\n";
    let lowered = lowered(&described(source));
    let node = rule(&lowered, "t::node");
    let Op::Open { numbers, .. } = &node.body else {
        panic!("it says nothing");
    };
    assert_eq!((node.params, numbers.len()), (3, 2));
    assert_eq!(
        data_of(&lowered, &[1]),
        r#"{"node":{"size":1,"me":{"path":"node"},"body":"01"}}"#
    );
}

#[test]
fn a_value_asked_of_what_is_being_read_is_that_of_the_structure() {
    reads(
        &described("seq: [{id: node, type: node}]\ntypes: {node: {$}}\n"),
        r#"
        # `body` is where the next node says, which may be this one.
        seq: [{id: next, type: u1}, {id: size, type: u1}], instances: {then: {pos: next, type: node, if: next != 9}, body: {pos: 0, size: then.size}}
          => 0001 => {"node":{"next":0,"size":1,"then":{"path":"node"},"body":"00"}}
        => 02010003 => {"node":{"next":2,"size":1,"then":{"next":0,"size":3,"then":{"path":"node"},"body":"02"},"body":"020100"}}
        # What it must be is checked of it too. Where it is not, it is no
        # match, and is not read again either: it would be without end.
        seq: [{id: size, type: u1}, {id: most, type: u1}], instances: {a: {pos: 0, type: node, valid: {expr: _.size <= most}}, b: {pos: 0, type: node, valid: {expr: _.size <= most}}}
          => 0101 => {"node":{"size":1,"most":1,"a":{"path":"node"},"b":{"path":"node"}}}
        => 0201 => {"node":{"size":2,"most":1}}; node/a (t::node/a): the bytes at its position do not match; node/b (t::node/b): the bytes at its position do not match
        "#,
    );
    // One that the sequence needs has no end: Kaitai reads it where the field
    // asks for it, and never ends either.
    let endless = lowered(&described(
        "seq: [{id: a, type: u1}, {id: b, size: again.a}]\ninstances: {again: {pos: 0, type: t}}\n",
    ));
    assert_eq!(plan::run(&endless.plan, &[0]), Err(plan::Error::TooDeep));
    assert_eq!(say_and_ask(&endless)[0], [""; 0]);
}

#[test]
fn a_rule_that_keeps_all_it_may_still_asks() {
    // So many fields whose numbers are kept, all asked for at the end. The
    // rule is also told where its stream starts.
    let fields = numbered(1..MAX_KEPT, "", "{id: f#, type: u1}, ");
    let source = described(&format!(
        "seq: [{{id: node, type: node}}]\ntypes: {{node: {{seq: [{fields}{{id: end, size: 0, if: '{} == 1'}}], instances: {{me: {{pos: 0, type: node}}}}}}}}\n",
        numbered(1..MAX_KEPT, " + ", "f#"),
    ));
    let lowered = lowered(&source);
    assert_eq!(rule(&lowered, "t::node").slots, MAX_KEPT + 2);
    let data = data_of(&lowered, &[0; MAX_KEPT - 1]);
    assert!(data.ends_with(r#""me":{"path":"node"}}}"#), "{data}");
}

#[test]
fn a_way_to_what_is_not_around_is_an_error_and_not_a_crash() {
    let list = lowered(&described(NODES));
    let input = [1, 0];
    let whole = parsed(&list, &input);
    let [stream] = &whole.streams[..] else {
        panic!("one way: {whole:?}");
    };
    assert_eq!(stream.bytes, [1, 0, 0, 0]);
    let with = |bytes: &[u8]| {
        let mut whole = whole.clone();
        whole.streams[0].bytes = bytes.to_vec();
        json(&list, &whole, &input)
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
    // Nor does a way hold something.
    let itself = lowered(&described(
        "seq: [{id: a, type: u1}]\ninstances: {me: {pos: 0, type: t}, b: {pos: 0, type: u1}}\n",
    ));
    let mut whole = parsed(&itself, &[7]);
    assert_eq!(
        json(&itself, &whole, &[7]).unwrap(),
        r#"{"a":7,"me":{"path":""},"b":7}"#
    );
    assert_eq!(whole.spans.len(), 3);
    whole.spans[1].inside = 1;
    let wrong = json(&itself, &whole, &[7]);
    assert!(matches!(wrong, Err(Unwritten::Malformed(_))), "{wrong:?}");
}

#[test]
fn ways_that_would_fill_the_memory_are_an_error() {
    // Nodes inside one another under a long name, the last of which holds
    // itself many times.
    let source = "
seq: [{id: node, type: node}]
types:
  node:
    seq: [{id: next, type: u1}, {id: count, type: u2}, {id: all, type: entry, repeat: expr, repeat-expr: count}]
    instances: {NAME: {pos: 3 * next, type: node, if: next != 0}}
  entry: {seq: [], instances: {node: {pos: 3 * 100, type: node}}}
";
    let lowered = lowered(&described(&source.replace("NAME", &"n".repeat(250))));
    let with = |count: u8| {
        let mut input = (1..=100).flat_map(|next| [next, 0, 0]).collect::<Vec<u8>>();
        input.extend([0, count, 0]);
        json(&lowered, &parsed(&lowered, &input), &input)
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
    let data = |field: &&Field| field.reading != Reading::Same;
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
