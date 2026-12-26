//! How the values that structures ask of one another are carried, and the
//! numbers that a rule keeps for it. The plans are run on bytes by the
//! reference engine. A number is shown as how many bytes a field `x` takes.

use trame_core::lower::{Lowered, MAX_AGAIN};
use trame_core::plan::{most_steps, run_bounded};
use trame_testing::lowering::{
    each, found, libraries, lowered, made, numbered, reads, refused, refuses, rule, shown, shows,
};

/// How many steps reading these bytes takes, for the value it gives.
fn steps(lowered: &Lowered, input: &[u8]) -> u64 {
    let (answer, _, steps) = run_bounded(&lowered.plan, input, most_steps(input.len()));
    assert!(answer.unwrap().is_some());
    steps
}

/// The values of the fields of this name, in the order of the data.
fn all(data: &str, name: &str) -> String {
    let key = format!("\"{name}\":");
    let after = data.split(&key).skip(1);
    let values = after.map(|after| after.split([',', '}']).next().unwrap().trim_matches('"'));
    values.collect::<Vec<_>>().join(" ")
}

#[test]
fn a_value_of_the_first_structure_has_one_name_wherever_it_is_asked_from() {
    // Items that ask the structure around them for one another: `x` is as
    // long as the item that `next` counts says, which asks the first
    // structure for a number again.
    let source = "
meta: {id: t}
seq: [{id: head, type: head}]
types:
  head: {seq: [{id: bias, type: u1}, {id: items, type: item, repeat: expr, repeat-expr: 3}]}
  item:
    seq: [{id: next, type: u1}, {id: v, type: u1}]
    instances: {biased: {value: v + _root.head.bias}, x: {pos: 0, size: '_root.head.items[next].biased'}}
";
    shows(source, "01 0101 0201 0002", " => 2,3,2");
    // What an item is handed: where the items start, how many there are
    // and where the stream ends, each with whether it is there; the bias;
    // where its stream starts; and what it is read for.
    let params = rule(&lowered(source), "t::item").params;
    assert!(params <= 8, "{params} values");
    // The first structure of another description keeps its name: the bias of
    // `other` is 1, and that of the first structure 7.
    let first = "
meta: {id: t, imports: [other]}
seq: [{id: bias, type: u1}, {id: which, type: u1}, {id: o, type: other}, {id: x, size: 'o.items[which].biased'}]
";
    let other = "
meta: {id: other}
seq: [{id: bias, type: u1}, {id: items, type: item, repeat: expr, repeat-expr: 2}]
types: {item: {seq: [{id: v, type: u1}], instances: {biased: {value: v + _root.bias}}}}
";
    let both = made(&libraries(&[first, other], &[&[1], &[]])).unwrap();
    assert_eq!(shown(&both, b"\x07\x01\x01\x05\x02"), "3");
}

/// Items that hold a table of words or a table of names, and names whose
/// text is in the table of words that their item is linked to: as the
/// sections of an executable are.
const LINKED: &str = "
meta: {id: t, encoding: ASCII}
seq: [{id: head, type: head}]
types:
  head:
    seq: [{id: len_item, type: u1}, {id: num_items, type: u1}]
    instances: {items: {pos: 2, size: len_item, type: item, repeat: expr, repeat-expr: num_items}}
  item:
    seq: [{id: kind, type: u1}, {id: ofs, type: u1}, {id: len, type: u1}, {id: link, type: u1}]
    instances:
      linked: {value: '_root.head.items[link]'}
      body: {io: _root._io, pos: ofs, size: len, type: {switch-on: kind, cases: {1: words, 2: names}}}
  words: {seq: [{id: words, type: strz, repeat: eos}]}
  names: {seq: [{id: names, type: name, repeat: eos}]}
  name: {seq: [{id: at, type: u1}], instances: {text: {io: _parent._parent.linked.body.as<words>._io, pos: at, type: strz}}}
";

/// A file of [`LINKED`]: each item with its kind, what it is linked to and
/// its bytes. Each takes one byte more than its fields do.
fn linked(items: &[(u8, u8, &[u8])]) -> Vec<u8> {
    let mut input = vec![5, items.len() as u8];
    let mut at = 2 + 5 * items.len();
    for (kind, link, body) in items {
        input.extend([*kind, at as u8, body.len() as u8, *link, 0xee]);
        at += body.len();
    }
    items
        .iter()
        .for_each(|(.., body)| input.extend_from_slice(body));
    input
}

#[test]
fn an_item_asks_another_of_the_table_that_has_them_both() {
    let plan = lowered(LINKED);
    // Linked to a table that is read after, and to one read before.
    let names: &[(u8, u8, &[u8])] = &[
        (2, 1, &[0, 3, 1]),
        (1, 0, b"ab\0cde\0"),
        (2, 3, &[0, 1]),
        (1, 2, b"f\0"),
        (2, 1, &[4]),
    ];
    let data = found(&plan, &linked(names));
    assert_eq!(all(&data, "text"), "ab cde b f  de");
    assert!(!data.contains("; "), "{data}");
    // An item linked to nothing of use has names without text: to itself, a
    // table of names, past the last item, and to a table that cannot be
    // read, whose last word does not end.
    for link in [0, 3, 2] {
        let data = found(
            &plan,
            &linked(&[(2, link, &[0]), (1, 0, b"ab\0"), (1, 0, b"cd")]),
        );
        assert_eq!(
            [all(&data, "text"), all(&data, "at")],
            ["", "0"],
            "{link}: {data}"
        );
        assert_eq!(data.matches("::name/text").count(), 1, "{link}: {data}");
    }
}

#[test]
fn a_table_is_read_once_for_good_and_again_for_who_asks() {
    let plan = lowered(LINKED);
    // Each table of names is linked to the next, and the last to itself:
    // were each to read again the one it is linked to, reading the first
    // would read them all, and the last would never end.
    let [ten, twenty, thirty] = [10, 20, 30].map(|count: u8| {
        let items: Vec<_> = (0..count)
            .map(|at| (2, (at + 1).min(count - 1), &[0][..]))
            .collect();
        steps(&plan, &linked(&items))
    });
    assert_eq!(thirty - twenty, twenty - ten);
    // A table of words is not read in the run ahead that finds where the
    // items are: nothing asks for it there.
    let words = |asked: &[(u8, u8, &[u8])]| {
        let of = |words: usize| {
            steps(
                &plan,
                &linked(&[&[(1, 0, &b"a\0".repeat(words)[..])], asked].concat()),
            )
        };
        (of(60) - of(20)) / 40
    };
    // Once more for each of the two numbers that say where its stream is, and
    // to know that it is a table of names.
    assert_eq!(
        [
            words(&[]),
            words(&[(2, 0, &[0])]),
            words(&[(2, 0, &[0, 2]), (2, 0, &[0])])
        ],
        [1, 4, 7]
    );
}

/// Records whose body is in what is read after them, as those of a package
/// are: `x` is as long as the body of the record that `which` counts says.
const LATER: &str = "
meta: {id: t}
seq: [{id: head, type: head}, {id: which, type: u1}, {id: x, size: 'head.records[which].body.v'}]
types:
  head: {seq: [{id: long, type: u1}, {id: records, type: record, repeat: expr, repeat-expr: 3}, {id: store, size: long, type: store}]}
  store: {}
  record:
    seq: [{id: ofs, type: u1}]
    instances: {body: {io: _parent.store._io, pos: ofs, type: body}}
  body: {seq: [{id: v, type: u1}]}
";

#[test]
fn what_only_an_element_read_again_gives_may_need_what_is_read_after_it() {
    // Read for good, each record has its body too, but the last, whose
    // place is not in the store: that is no match where it is needed.
    let head = r#""head":{"long":4,"records":[{"ofs":0,"body":{"v":3}},{"ofs":3,"body":{"v":1}},{"ofs":9}],"store":{}}"#;
    let left = "; head/records/2/body (t::record/body): its position is not in its stream";
    reads(
        LATER,
        &format!(
            r#"
            04 000309 03020101 00 'abcdefgh' => {{{head},"which":0,"x":"616263"}}{left}
            04 000309 03020101 01 'abcdefgh' => {{{head},"which":1,"x":"61"}}{left}
            04 000309 03020101 02 'abcdefgh' => no match
            "#
        ),
    );
    // Asked for where the records are read, it is not there yet.
    let now = LATER.replace(
        "seq: [{id: ofs, type: u1}]",
        "seq: [{id: ofs, type: u1}, {id: y, size: $}]",
    );
    refuses(
        &now,
        "body.v => t::head/records: expr/field that is not read yet",
    );
    // The body of a record is as long as the store: a value asked of a
    // record that is in none of its body reads no more for a longer store.
    let grows = |more: &str| {
        let source = LATER.replace(
            "{id: v, type: u1}]",
            "{id: v, type: u1}, {id: rest, size: 1, repeat: eos}]",
        );
        let plan = lowered(&source.replace("body.v'}]", &format!("body.v'}}{more}]")));
        let of = |long: u8| {
            let input = [
                &[long, 0, 1, 2][..],
                &vec![1; long.into()],
                &[1],
                &[b'x'; 40],
            ]
            .concat();
            assert_eq!(all(&found(&plan, &input), "x"), "78");
            steps(&plan, &input)
        };
        of(90) - of(50)
    };
    assert_eq!(
        grows(", {id: y, size: 'head.records[which].ofs'}, {id: z, size: 'head.records[0].ofs'}"),
        grows("")
    );
    assert!(grows(", {id: y, size: 'head.records[0].body.v'}") > grows(""));
}

#[test]
fn what_an_element_asks_of_its_array_is_the_same_for_who_asks_it() {
    // Kaitai works `y` out when `x` asks for it: the last item is then the
    // fourth, whichever item `y` is of. A plan would hand each the last of
    // those that were read before it.
    refuses(
        "
meta: {id: t}
seq: [{id: bias, type: u1}, {id: items, type: item, repeat: expr, repeat-expr: 4}, {id: which, type: u1}, {id: w, size: 'items[0].m'}, {id: x, size: 'items[which].$'}]
types: {item: {seq: [{id: a, type: u1}], instances: {m: {value: a + _parent.bias}, y: {value: _parent.items.last.m + a}}}}
",
        "y => t/x: expr/array that is still being read, for a value worked out when it is asked for\nm => lowered",
    );
    // `few` is written first, and only `many` says that its `v` is wanted.
    shows(
        "
meta: {id: t}
seq:
  - {id: which, type: u1}
  - {id: items, type: {switch-on: _index % 2, cases: {0: few, 1: 'many(items[_index - 1].as<few>.v)'}}, repeat: expr, repeat-expr: 4}
  - {id: x, size: 'items[which].as<many>.sum'}
types:
  few: {seq: [{id: v, type: u1}]}
  many: {params: [{id: before, type: u1}], seq: [{id: w, type: u1}], instances: {sum: {value: before + w}}}
",
        "01 03010502 | 03 03010502",
        " => 4 7",
    );
}

#[test]
fn so_many_elements_at_most_are_read_again_for_one() {
    // Each says which one the next is, through values that are worked out,
    // each of so many: an expression is only so deep. 0 leads to 1, 1 to 2
    // and 2 to 0.
    const EACH: usize = 8;
    let inside =
        |deep: usize, one: &str| format!("'{}{one}{}'", "a[".repeat(deep), "]".repeat(deep));
    let of = |deep: usize| {
        let one = |at: usize| {
            if at == 0 {
                "0".to_string()
            } else {
                format!("v{}", at - 1)
            }
        };
        let values: Vec<_> = (0..deep / EACH)
            .map(|at| format!("v{at}: {{value: {}}}", inside(EACH, &one(at))))
            .collect();
        let size = inside(deep % EACH, &one(deep / EACH));
        format!(
            "{{meta: {{id: t}}, seq: [{{id: a, type: u1, repeat: expr, repeat-expr: 3}}, {{id: x, size: {size}}}], \
             instances: {{{}}}}}",
            values.join(", ")
        )
    };
    shows(&of(MAX_AGAIN), "010200", &format!(" => {}", MAX_AGAIN % 3));
    let refusal = format!("t/x: expr/more than {MAX_AGAIN} elements read again for one");
    assert_eq!(refused(&of(MAX_AGAIN + 1)), [refusal]);
    // What is read again for one is not counted for the next.
    let half = MAX_AGAIN / EACH / 2 - 1;
    let sides = of(MAX_AGAIN).replace(
        &format!("'v{}'", MAX_AGAIN / EACH - 1),
        &format!("v{half} + v{half} + v{half} + v{half}"),
    );
    shows(
        &sides,
        "010200",
        &format!(" => {}", 4 * (MAX_AGAIN / 2 % 3)),
    );
}

#[test]
fn a_number_of_use_only_for_good_does_not_stand_for_one_always_needed() {
    // `p.v` is asked for where `sub` is read, and once `far` is known to ask
    // for `_parent.a[1].v`: the same number, which is of no use to `far` in
    // the run ahead that finds `z`.
    reads(
        "
meta: {id: t}
seq: [{id: a, type: one, repeat: expr, repeat-expr: 2}, {id: sub, type: 'sub(a[1])'}, {id: z, type: u1}]
types:
  one: {seq: [{id: v, type: u1}]}
  sub:
    params: [{id: p, type: one}]
    seq: [{id: deep, type: deep}]
    instances: {far: {pos: 0, size: '_parent.a[1].v'}, late: {pos: 1, size: _parent.z}}
  deep: {seq: [{id: q, size: _parent.p.v}]}
",
        r#"0902 0104 03 06 => {"a":[{"v":9},{"v":2}],"sub":{"deep":{"q":"0104"},"far":"0902","late":"020104"},"z":3}"#,
    );
    // `far` asks for `_root.s.v` once everything is read, and `p.v` is the
    // same number, which `deep` needs where the item is read, and read
    // again.
    shows(
        "
meta: {id: t}
seq: [{id: s, type: one}, {id: items, type: item, repeat: expr, repeat-expr: 2}, {id: which, type: u1}, {id: x, size: 'items[which].w'}]
types:
  one: {seq: [{id: v, type: u1}]}
  item: {seq: [{id: sub, type: sub(_root.s)}, {id: w, type: u1}]}
  sub: {params: [{id: p, type: one}], seq: [{id: deep, type: deep}], instances: {far: {pos: 0, size: _root.s.v}}}
  deep: {seq: [{id: q, size: _parent.p.v}]}
",
        "01 0502 0603 00 | 01 0502 0603 01",
        " => 2 3",
    );
    // `far` and `deep` ask an item for the same number, which is read again
    // for them: `deep` wherever a `sub` is read, and `far` where it is read
    // for good, or again for `long`. An item read again for its `sub` has
    // no use for what `far` asks.
    let item = |ofs: &str, tail: &str| format!("01 {ofs} {tail} 050500 050500 0707");
    let input = |which: u8| {
        format!(
            "0902 {} {} 0{which} 08*5",
            item("02", "03"),
            item("0d", "04")
        )
    };
    each(
        "
meta: {id: t}
seq: [{id: a, type: one, repeat: expr, repeat-expr: 2}, {id: items, type: item, repeat: expr, repeat-expr: 2}, {id: which, type: u1}, {id: x, size: 'items[which].sub.r'}]
types:
  one: {seq: [{id: v, type: u1}]}
  item:
    seq: [{id: k, type: u1}, {id: ofs, type: u1}, {id: inner, type: inner}, {id: tail, type: u1}, {id: subs, type: sub(it), repeat: expr, repeat-expr: 2}, {id: y, size: 'subs[1].long'}]
    instances: {it: {value: '_root.a[k]'}, sub: {pos: ofs, type: sub(it)}}
  inner: {instances: {late: {pos: 0, size: _parent.tail}}}
  sub:
    params: [{id: p, type: one}]
    seq: [{id: deep, type: deep}, {id: r, type: u1}]
    instances: {far: {pos: 0, size: long}, long: {value: _parent.it.v}}
  deep: {seq: [{id: q, size: _parent.p.v}]}
",
        &format!("{} | {}", input(0), input(1)),
        " => 080808,0707,6 08080808,0707,6",
        |lowered, input| {
            let data = found(lowered, input);
            assert_eq!(all(&data, "y"), "0707 0707", "{data}");
            let far = all(&data, "far").matches("0902").count();
            format!("{},0707,{far}", all(&data, "x"))
        },
    );
}

/// Pairs, then these fields.
const PAIRS: &str = "
meta: {id: t}
seq: [{id: p, type: pair, repeat: expr, repeat-expr: 4}, $]
types:
  pair: {seq: [{id: a, type: u1}, {id: b, type: u1}]}
  part: {params: [{id: one, type: u1}, {id: two, type: u1}], seq: [{id: first, size: one}, {id: second, size: two}]}
";

#[test]
fn what_a_structure_is_handed_is_there_until_it_is_read() {
    // Its size, and where it ends, are worked out once its arguments are.
    let fields = "{id: x, type: 'part(p[1].a, p[2].b)', size: 'p[0].a + p[3].b'}, \
                  {id: y, type: 'part(p[2].a, p[0].b)', terminator: 0x2e}, \
                  {id: z, type: 'part(p[3].a, p[1].b)', size: 'p[0].a + p[2].b', pad-right: 0x2e}";
    let data = found(
        &lowered(&PAIRS.replace('$', fields)),
        b"\x04\x01\x02\x01\x03\x04\0\x03abcdefghijk.lm......n",
    );
    assert_eq!(all(&data, "first"), "6162 68696a ", "{data}");
    assert_eq!(all(&data, "second"), "63646566 6b 6c", "{data}");
}

#[test]
fn a_slot_is_used_again_once_its_number_is_of_no_use() {
    // Each argument takes a slot and is read again from the array: the
    // next structure is handed its own in the same ones, and so is each
    // case of a choice.
    let handed = |at: usize| format!("part(p[{}].a, p[{}].b)", at % 4, (at + 1) % 4);
    let fields: Vec<_> = (0..40)
        .map(|at| format!("{{id: 'x{at}', type: '{}'}}", handed(at)))
        .collect();
    let cases: Vec<_> = (0..40)
        .map(|at| format!("{at}: '{}'", handed(at)))
        .collect();
    let choice = format!(
        "{{id: k, type: u1}}, {{id: x, type: {{switch-on: k, cases: {{{}}}}}}}",
        cases.join(", ")
    );
    for fields in [fields.join(", "), choice] {
        let slots = rule(&lowered(&PAIRS.replace('$', &fields)), "t").slots;
        assert!(slots <= 8, "{slots}");
    }
    // Where an element is, and which one it is, are of no use either once
    // it is read: here in lists that are elements themselves. Twice what the
    // first two of each list make.
    let sum = (0..12).map(|at| format!("lists[{}].v[{}]", at % 3, at % 2));
    let sum = sum.collect::<Vec<_>>().join(" + ");
    shows(
        "
meta: {id: t}
seq: [{id: lists, type: list, repeat: expr, repeat-expr: 3}, {id: x, size: '$'}]
types: {list: {seq: [{id: count, type: u1}, {id: v, type: u1, repeat: expr, repeat-expr: count}]}}
",
        "020100 03000109 020201",
        &format!("{sum} => 10"),
    );
    // Where a string is and how many bytes it is are two numbers: both are
    // there until the structure is read, and of no use to the other cases.
    let of = |count: usize| {
        let cases = "#: 'same(names[(k + #) % 4], names[# % 3])'";
        lowered(&format!(
            "
meta: {{id: t, encoding: ASCII}}
seq: [{{id: names, type: strz, repeat: expr, repeat-expr: 4}}, {{id: k, type: u1}}, {{id: x, type: {{switch-on: k, cases: {{{}}}}}}}]
types: {{same: {{params: [{{id: one, type: str}}, {{id: two, type: str}}], seq: [{{id: is, type: u1, if: one == two}}]}}}}
",
            numbered(0..count, ", ", cases)
        ))
    };
    let (two, twelve) = (of(2), of(12));
    let names = ["a", "bcd", "ef", "a"];
    for k in 0..12 {
        let data = found(&twelve, &[b"a\0bcd\0ef\0a\0", &[k as u8, 7][..]].concat());
        assert_eq!(
            all(&data, "is") == "7",
            names[2 * k % 4] == names[k % 3],
            "{k}"
        );
    }
    assert_eq!(rule(&twelve, "t").slots, rule(&two, "t").slots);
}

#[test]
fn whether_a_number_is_there_is_said_by_all_that_it_needs() {
    // So many choices, each a number that is there or not, and a structure
    // that is handed what they make together, and one more.
    let of = |count: usize| {
        let field =
            "{id: k#, type: u1}, {id: c#, type: {switch-on: k#, cases: {1: one, _: other}}}, ";
        let fields = numbered(0..count, "", field);
        let sum = numbered(0..count, " + ", "c#.as<one>.v");
        lowered(&format!(
            "
meta: {{id: t}}
seq: [{fields}{{id: sub, type: sub}}]
instances: {{total: {{value: '{sum}'}}, more: {{value: '1 + {sum}'}}}}
types:
  one: {{seq: [{{id: v, type: u1}}]}}
  other: {{seq: [{{id: w, type: u1}}]}}
  sub: {{seq: [{{id: asks, type: u1}}, {{id: x, if: asks == 1, size: _parent.total}}, {{id: x2, if: asks == 1, size: _parent.more}}]}}
"
        ))
    };
    let slots = [1, 2, 3, 4, 5, 6].map(|count| {
        let plan = of(count);
        let of = |other: usize, asks: u8| {
            let kinds = (0..count).flat_map(|at| [if at == other { 2 } else { 1 }, 1]);
            found(
                &plan,
                &kinds.chain([asks]).chain([b'x'; 13]).collect::<Vec<u8>>(),
            )
        };
        let read = of(count, 1);
        assert_eq!(
            [all(&read, "x"), all(&read, "x2")],
            ["78".repeat(count), "78".repeat(count + 1)]
        );
        for other in 0..count {
            // One that is not there matters only to who asks for it.
            assert_eq!(
                [1, 0].map(|asks| of(other, asks) == "no match"),
                [true, false],
                "{other} of {count}"
            );
        }
        rule(&plan, "t").slots
    });
    // A slot of its own says it only for more than four: one is asked for
    // before that is known, and is used again.
    let one = slots[1] - slots[0];
    assert_eq!(
        [slots[3], slots[4]],
        [slots[0] + 3 * one, slots[0] + 4 * one + 1]
    );
}

/// Elements of a size, then the one that `which` counts is asked for how
/// long `x` is.
const SIZED: &str = "
meta: {id: t}
seq:
  - {id: n, type: u1}
  - {id: len, type: u1}
  - {id: sizes, type: u1, repeat: expr, repeat-expr: 3}
  - {id: items, size: '$', type: item, repeat: expr, repeat-expr: n}
  - {id: which, type: u1}
  - {id: x, size: 'items[which].v'}
types: {item: {seq: [{id: v, type: u1}]}, asks: {seq: [{id: x, size: '_parent.items[_parent.which].v'}]}}
";

#[test]
fn an_element_of_one_size_is_found_by_its_place() {
    // Whichever it is, none before it is read again.
    let plan = lowered(&SIZED.replace('$', "len + 1"));
    let steps_for = |which: u8| {
        let elements = (0..100).flat_map(|at| [at % 7, 0xee, 0xee]);
        let input: Vec<u8> = [100, 2, 9, 9, 9]
            .into_iter()
            .chain(elements)
            .chain([which])
            .chain([b'x'; 7])
            .collect();
        assert_eq!(shown(&plan, &input), (which % 7).to_string());
        steps(&plan, &input)
    };
    assert_eq!([steps_for(0), steps_for(1)], [steps_for(7), steps_for(99)]);
    // Who asks for one from elsewhere is handed where they are, how many
    // there are and their size, and not where the stream ends.
    let inside = SIZED.replace("size: 'items[which].v'", "type: asks");
    shows(&inside, "02 01 090909 03ee 02ee 01", "len + 1 => 2,2");
    assert_eq!(
        rule(&lowered(&inside.replace('$', "len + 1")), "t::asks").params,
        4
    );
    // Bytes and strings of one size are found the same way.
    for sort in ["", ", type: str"] {
        let plan = lowered(
            &"
meta: {id: t, encoding: ASCII}
seq: [{id: n, type: u1}, {id: len, type: u1}, {id: items, size: len + 1, repeat: expr, repeat-expr: nSORT}, {id: which, type: u1}, {id: key, size: len + 1SORT}, {id: same, type: u1, if: 'items[which] == key'}]
"
            .replace("SORT", sort),
        );
        let of = |which: u8| {
            let elements = (0..100).flat_map(|at| [b'a' + at % 7, b'-', b'-']);
            let input: Vec<u8> = [100, 2]
                .into_iter()
                .chain(elements)
                .chain([which])
                .chain(*b"a--\x05")
                .collect();
            (all(&found(&plan, &input), "same"), steps(&plan, &input))
        };
        assert_eq!([of(0), of(1)], [of(98), of(99)], "{sort}");
        assert_eq!([of(98).0, of(99).0], ["5", ""], "{sort}");
    }
}

#[test]
fn an_element_whose_size_changes_or_that_asks_another_is_read_after_it() {
    // By the round, by another array, by where the stream is.
    for (size, items) in [
        ("_index + 1", "01 02ee 03eeee"),
        ("sizes[_index]", "01ee 02 03eeeeee"),
        ("4 - _io.pos % 2", "01eeee 02eeeeee 03eeeeee"),
        ("4 - (_io.pos + _index) % 2", "01eeee 02eeee 03eeee"),
    ] {
        let inputs = ["00", "01", "02"].map(|which| format!("03 09 020104 {items} {which}"));
        shows(SIZED, &inputs.join("|"), &format!("{size} => 1 2 3"));
    }
    // One that asks the one before it for what it adds to its own.
    let asking = SIZED
        .replace(
            "type: item,",
            "type: 'item(_index > 0 ? items[_index - 1].sum : 0)',",
        )
        .replace("items[which].v", "items[which].sum")
        .replace(
            "{item: {",
            "{item: {params: [{id: before, type: u1}], instances: {sum: {value: before + v}}, ",
        );
    let inputs = ["00", "01", "02", "03"]
        .map(|which| format!("04 09 090909 01eeee 02eeee 03eeee 04eeee {which}"));
    shows(&asking, &inputs.join("|"), "3 => 1 3 6 10");
}

#[test]
fn a_string_of_use_only_for_good_is_made_only_there() {
    // `sub` is handed the name for `far` alone: in the run ahead that finds
    // `z`, which reads no `far`, the name is not made. How many steps more
    // the run ahead takes for a longer string.
    let source = "
meta: {id: t, encoding: ASCII}
seq: [{id: pre, type: strz}, {id: sub, type: sub}, {id: z, type: u1}]
instances: {name: {value: pre + pre}}
types: {sub: {seq: [{id: key, type: strz}], instances: {far: {pos: 0, size: 1, if: _parent.name == key}, late: {pos: 1, size: _parent.z}}}}
";
    let ahead = |source: &str| {
        let grows = |source: &str| {
            let of = |long: usize| {
                steps(
                    &lowered(source),
                    &[&vec![b'a'; long][..], b"\0b\0\x02"].concat(),
                )
            };
            of(5000) - of(1000)
        };
        grows(source) - grows(&source.replace("size: _parent.z", "size: 2"))
    };
    assert!(ahead(source) > 0);
    assert_eq!(
        ahead(source),
        ahead(&source.replace(", if: _parent.name == key", ""))
    );
    // Where the name of an item is and how many bytes it has are asked for
    // apart, each of an item that is read again for it, and are worked out
    // together.
    shows(
        "
meta: {id: t, encoding: ASCII}
seq: [{id: pre, type: strz}, {id: items, type: item, repeat: expr, repeat-expr: 3}, {id: which, type: u1}, {id: key, type: strz}, {id: x, type: u1, if: '$'}]
types: {item: {seq: [{id: v, type: u1}], instances: {name: {value: _root.pre + v.to_s}}}}
",
        "'ab' 00 06074d 01 'ab7' 00",
        "
        items[which].name == key => 1
        items[which - 1].name != key => 1
        ",
    );
}

#[test]
fn a_value_that_a_rule_works_out_once_is_worked_out_for_all_that_name_it() {
    // The sum is made of so many numbers that it is kept: `at` names it
    // first, and is of no use to who asks an item for the sum, whether or
    // not something else asks an item for `at`.
    let sum = (0..7).fold("(v + _root.k)".to_string(), |of, _| {
        format!("({of} + {of})")
    });
    let source = format!(
        "
meta: {{id: t}}
seq: [{{id: k, type: u1}}, {{id: items, type: item, repeat: expr, repeat-expr: 3}}, {{id: which, type: u1}}, {{id: y, size: '$'}}, {{id: x, size: 'items[which].sum / 128'}}]
types: {{item: {{seq: [{{id: v, type: u1}}], instances: {{sum: {{value: '{sum}'}}, at: {{pos: sum / 1000, type: u1}}}}}}}}
"
    );
    shows(
        &source,
        "01 010302 00 | 01 010302 01 | 01 010302 02",
        "0 => 2 4 3\nitems[0].at => 2 4 3",
    );
}
