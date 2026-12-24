//! How the values that structures ask of one another are carried, and the
//! numbers that a rule keeps for it. The plans are run on bytes by the
//! reference engine.

use trame_core::json::json;
use trame_core::lower::{Lowered, MAX_AGAIN, Unsupported, lower};
use trame_core::model::Library;
use trame_core::plan::{self, Rule, most_steps, run_bounded};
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

fn refused(source: &str) -> Vec<String> {
    match lower(&library(source)) {
        Ok(_) => vec!["lowered".into()],
        Err(refused) => refused.iter().map(Unsupported::to_string).collect(),
    }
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

/// How many steps reading these bytes takes.
fn steps(lowered: &Lowered, input: &[u8]) -> u64 {
    let (answer, _, steps) = run_bounded(&lowered.plan, input, most_steps(input.len()));
    assert!(answer.unwrap().is_some());
    steps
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

/// Items that hold a table of words or a table of names, and names whose
/// text is in the table of words that their item is linked to: as the
/// sections of an executable are.
const LINKED: &str = "
meta:
  id: t
seq:
  - id: head
    type: head
types:
  head:
    seq:
      - id: len_item
        type: u1
      - id: num_items
        type: u1
    instances:
      items:
        pos: 2
        size: len_item
        type: item
        repeat: expr
        repeat-expr: num_items
  item:
    seq:
      - id: kind
        type: u1
      - id: ofs
        type: u1
      - id: len
        type: u1
      - id: link
        type: u1
    instances:
      linked:
        value: _root.head.items[link]
      body:
        io: _root._io
        pos: ofs
        size: len
        type:
          switch-on: kind
          cases:
            1: words
            2: names
  words:
    seq:
      - id: words
        type: strz
        encoding: ASCII
        repeat: eos
  names:
    seq:
      - id: names
        type: name
        repeat: eos
  name:
    seq:
      - id: at
        type: u1
    instances:
      text:
        io: _parent._parent.linked.body.as<words>._io
        pos: at
        type: strz
        encoding: ASCII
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
    let input = linked(&[
        (2, 1, &[0, 3, 1]),
        (1, 0, b"ab\0cde\0"),
        (2, 3, &[0, 1]),
        (1, 2, b"f\0"),
        (2, 1, &[4]),
    ]);
    let data = found(&plan, &input);
    assert_eq!(all(&data, "text"), ["ab", "cde", "b", "f", "", "de"]);
    assert!(!data.contains("; "), "{data}");
}

#[test]
fn an_item_linked_to_nothing_of_use_has_names_without_text() {
    let plan = lowered(LINKED);
    let words = b"ab\0";
    for (link, why) in [
        (0, "itself, a table of names"),
        (3, "past the last item"),
        // The last word does not end: Kaitai does not read the table.
        (2, "a table that cannot be read"),
    ] {
        let input = linked(&[(2, link, &[0]), (1, 0, words), (1, 0, b"cd")]);
        let data = found(&plan, &input);
        assert_eq!(all(&data, "text"), [""; 0], "{why}: {data}");
        assert_eq!(all(&data, "at"), ["0"], "{why}: {data}");
        assert_eq!(data.matches("::name/text").count(), 1, "{why}: {data}");
    }
}

#[test]
fn an_item_read_for_what_another_asks_reads_none_that_it_is_linked_to() {
    // Each table of names is linked to the next, and the last to itself:
    // were each to read again the one it is linked to, reading the first
    // would read them all, and the last would never end.
    let plan = lowered(LINKED);
    let of = |count: u8| {
        let next = |at: u8| (at + 1).min(count - 1);
        let items: Vec<_> = (0..count).map(|at| (2, next(at), &[0][..])).collect();
        steps(&plan, &linked(&items))
    };
    let (ten, twenty, thirty) = (of(10), of(20), of(30));
    assert_eq!(thirty - twenty, twenty - ten);
}

#[test]
fn a_table_is_read_once_for_good_and_again_for_who_asks() {
    // Not in the run ahead that finds where the items are: nothing asks
    // for the table there.
    let plan = lowered(LINKED);
    let of = |words: usize, asked: &[(u8, u8, &[u8])]| {
        let table = b"a\0".repeat(words);
        let mut items = vec![(1, 0, &table[..])];
        items.extend(asked);
        steps(&plan, &linked(&items))
    };
    let words = |asked: &[(u8, u8, &[u8])]| (of(60, asked) - of(20, asked)) / 40;
    let alone = words(&[]);
    assert_eq!(alone, 1);
    let more = words(&[(2, 0, &[0])]) - alone;
    // Once for each of the two numbers that say where its stream is.
    assert_eq!(more, 2);
    assert_eq!(words(&[(2, 0, &[0, 2]), (2, 0, &[0])]), alone + 2 * more);
}

/// Records whose body is in what is read after them, as those of a package
/// are: `x` is as long as the body of the record that `which` counts says.
const LATER: &str = "
meta:
  id: t
seq:
  - id: head
    type: head
  - id: which
    type: u1
  - id: x
    size: head.records[which].body.v
types:
  head:
    seq:
      - id: records
        type: record
        repeat: expr
        repeat-expr: 3
      - id: store
        size: 4
        type: store
  store: {}
  record:
    seq:
      - id: ofs
        type: u1
    instances:
      body:
        io: _parent.store._io
        pos: ofs
        type: body
  body:
    seq:
      - id: v
        type: u1
";

#[test]
fn what_only_an_element_read_again_gives_may_need_what_is_read_after_it() {
    let plan = lowered(LATER);
    let of = |which: u8| {
        let input = [&[0, 3, 9, 3, 2, 1, 1, which][..], b"abcdefgh"].concat();
        found(&plan, &input)
    };
    let (first, second) = (of(0), of(1));
    assert_eq!(all(&first, "x"), ["616263"]);
    assert_eq!(all(&second, "x"), ["61"]);
    // Read for good, each record has its body too, but the last, whose
    // place is not in the store.
    assert_eq!(all(&second, "v"), ["3", "1"]);
    assert_eq!(second.matches("::record/body").count(), 1, "{second}");
    // Which is no match where it is needed.
    assert_eq!(of(2), "no match");
    // Asked for where the records are read, it is not there yet.
    let now = LATER.replace(
        "    instances:\n      body:",
        "      - id: y\n        size: body.v\n    instances:\n      body:",
    );
    assert_eq!(
        refused(&now),
        ["t::head/records: expr/field that is not read yet"]
    );
}

#[test]
fn an_element_read_again_reads_only_what_the_value_asked_of_it_needs() {
    // The body of a record is as long as the store: each value asked of a
    // record that is in none of its body reads no more for a longer store.
    let long = LATER.replace("        size: 4\n", "        size: long\n");
    let long = long.replace(
        "    seq:\n      - id: records",
        "    seq:\n      - id: long\n        type: u1\n      - id: records",
    );
    let long = format!("{long}      - id: rest\n        type: u1\n        repeat: eos\n");
    let of = |fields: &str, long_store: u8| {
        let source = long.replace("types:\n", &format!("{fields}types:\n"));
        let store = vec![1; usize::from(long_store)];
        let input = [&[long_store, 0, 1, 2][..], &store, &[1], &[b'x'; 40]].concat();
        let plan = lowered(&source);
        let data = found(&plan, &input);
        assert_eq!(all(&data, "x"), ["78"]);
        steps(&plan, &input)
    };
    let grows = |fields: &str| of(fields, 90) - of(fields, 50);
    let places =
        "  - id: y\n    size: head.records[which].ofs\n  - id: z\n    size: head.records[0].ofs\n";
    let bodies = "  - id: y\n    size: head.records[0].body.v\n";
    assert_eq!(grows(places), grows(""));
    assert!(grows(bodies) > grows(""));
}

#[test]
fn an_element_that_asks_the_one_before_it_is_handed_what_that_one_needs() {
    // `y` asks for `m` of the item before, and `m` for the bias: read again
    // for `y`, each item gives its `m` too.
    let plan = lowered(
        "
meta:
  id: t
seq:
  - id: bias
    type: u1
  - id: items
    type: item
    repeat: expr
    repeat-expr: 4
  - id: which
    type: u1
  - id: w
    size: items[0].m
  - id: x
    size: items[which].y
types:
  item:
    seq:
      - id: a
        type: u1
    instances:
      m:
        value: a + _parent.bias
      y:
        value: _parent.items.last.m + a
",
    );
    let of = |which: u8| {
        let input = [&[1, 1, 2, 0, 3, which][..], &[b'x'; 20]].concat();
        let data = found(&plan, &input);
        assert_eq!(all(&data, "w"), ["7878"]);
        all(&data, "x").concat().len() / 2
    };
    assert_eq!([of(1), of(2), of(3)], [2 + 2, 3, 1 + 3]);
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

#[test]
fn so_many_elements_at_most_are_read_again_for_one() {
    // Each says which one the next is, through values that are worked out,
    // each of so many: an expression is only so deep.
    const EACH: usize = 8;
    let of = |deep: usize| {
        let inside =
            |deep: usize, one: &str| format!("'{}{one}{}'", "a[".repeat(deep), "]".repeat(deep));
        let (whole, left) = (deep / EACH, deep % EACH);
        let values: String = (0..whole)
            .map(|at| {
                let one = match at {
                    0 => "0".to_string(),
                    _ => format!("v{}", at - 1),
                };
                format!("  v{at}:\n    value: {}\n", inside(EACH, &one))
            })
            .collect();
        let size = inside(left, &format!("v{}", whole - 1));
        let fields = "seq:\n  - id: a\n    type: u1\n    repeat: expr\n    repeat-expr: 3\n";
        format!("meta:\n  id: t\n{fields}  - id: x\n    size: {size}\ninstances:\n{values}")
    };
    // 0 leads to 1, 1 to 2 and 2 to 0.
    let x = |source: &str| {
        let data = found(&lowered(source), b"\x01\x02\x00abcd");
        all(&data, "x").concat()
    };
    let words = ["", "61", "6162", "616263", "61626364"];
    assert_eq!(x(&of(MAX_AGAIN)), words[MAX_AGAIN % 3]);
    let construct = format!("t/x: expr/more than {MAX_AGAIN} elements read again for one");
    assert_eq!(refused(&of(MAX_AGAIN + 1)), [construct]);
    // What is read again for one is not counted for the next.
    let half = MAX_AGAIN / EACH / 2 - 1;
    let sides = of(MAX_AGAIN).replace(
        &format!("size: 'v{}'", MAX_AGAIN / EACH - 1),
        &format!("size: v{half} + v{half} + v{half} + v{half}"),
    );
    assert_eq!(x(&sides), words[4 * (MAX_AGAIN / 2 % 3)]);
}

#[test]
fn a_number_handed_only_for_good_does_not_stand_for_one_always_needed() {
    // `p.v` is asked for where `sub` is read, and once `far` is known to ask
    // for `_parent.a[1].v`: the same number, which is of no use to `far` in
    // the run ahead that finds `z`.
    let plan = lowered(
        "
meta:
  id: t
seq:
  - id: a
    type: one
    repeat: expr
    repeat-expr: 2
  - id: sub
    type: sub(a[1])
  - id: z
    type: u1
types:
  one:
    seq:
      - id: v
        type: u1
  sub:
    params:
      - id: p
        type: one
    seq:
      - id: deep
        type: deep
    instances:
      far:
        pos: 0
        size: _parent.a[1].v
      late:
        pos: 1
        size: _parent.z
  deep:
    seq:
      - id: q
        size: _parent.p.v
",
    );
    let data = found(&plan, &[9, 2, 1, 4, 3, 6]);
    assert_eq!(all(&data, "q"), ["0104"]);
    assert_eq!(all(&data, "far"), ["0902"]);
    assert_eq!(all(&data, "late"), ["020104"]);
}

#[test]
fn a_number_of_use_only_for_good_does_not_stand_for_one_an_element_needs() {
    // `far` and `deep` ask an item for the same number, which is read again
    // for them: `deep` wherever a `sub` is read, and `far` where it is read
    // for good, or again for `long`. An item read again for its `sub` has
    // no use for what `far` asks.
    let plan = lowered(
        "
meta:
  id: t
seq:
  - id: a
    type: one
    repeat: expr
    repeat-expr: 2
  - id: items
    type: item
    repeat: expr
    repeat-expr: 2
  - id: which
    type: u1
  - id: x
    size: items[which].sub.r
types:
  one:
    seq:
      - id: v
        type: u1
  item:
    seq:
      - id: k
        type: u1
      - id: ofs
        type: u1
      - id: inner
        type: inner
      - id: tail
        type: u1
      - id: subs
        type: sub(it)
        repeat: expr
        repeat-expr: 2
      - id: y
        size: subs[1].long
    instances:
      it:
        value: _root.a[k]
      sub:
        pos: ofs
        type: sub(it)
  inner:
    instances:
      late:
        pos: 0
        size: _parent.tail
  sub:
    params:
      - id: p
        type: one
    seq:
      - id: deep
        type: deep
      - id: r
        type: u1
    instances:
      far:
        pos: 0
        size: long
      long:
        value: _parent.it.v
  deep:
    seq:
      - id: q
        size: _parent.p.v
",
    );
    let item = |ofs: u8, tail: u8| [1, ofs, tail, 5, 5, 0, 5, 5, 0, 7, 7];
    for (which, size) in [(0, 3), (1, 4)] {
        let input = [&[9, 2], &item(2, 3)[..], &item(13, 4), &[which], &[8; 5]].concat();
        let data = found(&plan, &input);
        assert_eq!(all(&data, "y"), ["0707"; 2], "{data}");
        assert_eq!(all(&data, "far"), ["0902"; 6], "{data}");
        assert_eq!(all(&data, "x"), ["08".repeat(size)], "{data}");
    }
}

/// Pairs, then these fields.
fn pairs(fields: &str) -> String {
    format!(
        "
meta:
  id: t
seq:
  - id: p
    type: pair
    repeat: expr
    repeat-expr: 4
{fields}
types:
  pair:
    seq:
      - id: a
        type: u1
      - id: b
        type: u1
  part:
    params:
      - id: one
        type: u1
      - id: two
        type: u1
    seq:
      - id: first
        size: one
      - id: second
        size: two
"
    )
}

#[test]
fn what_a_structure_is_handed_is_there_until_it_is_read() {
    // Its size, and where it ends, are worked out once its arguments are.
    let sized = "  - id: x\n    type: part(p[1].a, p[2].b)\n    size: p[0].a + p[3].b\n";
    let ended = "  - id: y\n    type: part(p[2].a, p[0].b)\n    terminator: 0x2e\n";
    let padded = "  - id: z\n    type: part(p[3].a, p[1].b)\n    size: p[0].a + p[2].b\n    pad-right: 0x2e\n";
    let plan = lowered(&pairs(&format!("{sized}{ended}{padded}")));
    let input = [
        &[4, 1, 2, 1, 3, 4, 0, 3][..],
        b"abcdefg",
        b"hijk.",
        b"lm......n",
    ]
    .concat();
    let data = found(&plan, &input);
    assert_eq!(all(&data, "first"), ["6162", "68696a", ""], "{data}");
    assert_eq!(all(&data, "second"), ["63646566", "6b", "6c"], "{data}");
}

#[test]
fn a_slot_is_used_again_once_its_number_is_of_no_use() {
    // Each argument takes a slot and is read again from the array: the
    // next structure is handed its own in the same ones.
    let fields: String = (0..40)
        .map(|at| {
            let (one, two) = (at % 4, (at + 1) % 4);
            format!("  - id: x{at}\n    type: part(p[{one}].a, p[{two}].b)\n")
        })
        .collect();
    let cases: String = (0..40)
        .map(|at| {
            format!(
                "        {at}: part(p[{}].a, p[{}].b)\n",
                at % 4,
                (at + 1) % 4
            )
        })
        .collect();
    let choice = format!(
        "  - id: k\n    type: u1\n  - id: x\n    type:\n      switch-on: k\n      cases:\n{cases}"
    );
    let of = |fields: &str| rule(&lowered(&pairs(fields)), "t").slots;
    assert!(of(&fields) <= 8, "{}", of(&fields));
    assert!(of(&choice) <= 8, "{}", of(&choice));
    // Where an element is, and which one it is, are of no use either once
    // it is read: here in lists that are elements themselves.
    let lists = "
meta:
  id: t
seq:
  - id: lists
    type: list
    repeat: expr
    repeat-expr: 3
  - id: x
    size: SUM
types:
  list:
    seq:
      - id: count
        type: u1
      - id: v
        type: u1
        repeat: expr
        repeat-expr: count
";
    let sum: Vec<String> = (0..12)
        .map(|at| format!("lists[{}].v[{}]", at % 3, at % 2))
        .collect();
    let plan = lowered(&lists.replace("SUM", &sum.join(" + ")));
    let input = [&[2, 1, 0, 3, 0, 1, 9, 2, 2, 1][..], &[b'x'; 30]].concat();
    // Twice what the first two of each list make.
    assert_eq!(
        all(&found(&plan, &input), "x"),
        ["78".repeat(2 * (1 + 1 + 3))]
    );
}

#[test]
fn strings_that_are_elements_are_handed_in_slots_that_are_used_again() {
    // Where a string is and how many bytes it is are two numbers: both are
    // there until the structure is read, and of no use to the other cases.
    let of = |count: usize| {
        let cases: String = (0..count)
            .map(|at| format!("        {at}: same(names[(k + {at}) % 4], names[{at} % 3])\n"))
            .collect();
        lowered(&format!(
            "
meta:
  id: t
  encoding: ASCII
seq:
  - id: names
    type: strz
    repeat: expr
    repeat-expr: 4
  - id: k
    type: u1
  - id: x
    type:
      switch-on: k
      cases:
{cases}
types:
  same:
    params:
      - id: one
        type: str
      - id: two
        type: str
    seq:
      - id: is
        type: u1
        if: one == two
"
        ))
    };
    let plan = of(12);
    let names = ["a", "bcd", "ef", "a"];
    for k in 0..12 {
        let input = [b"a\0bcd\0ef\0a\0", &[k as u8, 7][..]].concat();
        let same = names[2 * k % 4] == names[k % 3];
        let is = all(&found(&plan, &input), "is");
        assert_eq!(is, vec!["7"; usize::from(same)], "{k}");
    }
    assert_eq!(rule(&plan, "t").slots, rule(&of(2), "t").slots);
}

/// So many choices, each a number that is there or not, and a structure that
/// is handed what they make together, and one more.
fn choices(count: usize) -> String {
    let fields: String = (0..count)
        .map(|at| {
            format!(
                "  - id: k{at}\n    type: u1\n  - id: c{at}\n    type:\n      switch-on: k{at}\n      cases:\n        1: one\n        2: other\n"
            )
        })
        .collect();
    let sum: Vec<String> = (0..count).map(|at| format!("c{at}.as<one>.v")).collect();
    let sum = sum.join(" + ");
    format!(
        "
meta:
  id: t
seq:
{fields}  - id: sub
    type: sub
instances:
  total:
    value: {sum}
  more:
    value: 1 + {sum}
types:
  one:
    seq:
      - id: v
        type: u1
  other:
    seq:
      - id: w
        type: u1
  sub:
    seq:
      - id: asks
        type: u1
      - id: x
        if: asks == 1
        size: _parent.total
      - id: y
        if: asks == 1
        size: _parent.more
"
    )
}

#[test]
fn whether_a_number_is_there_is_said_by_all_that_it_needs() {
    for count in 1..=6 {
        let plan = lowered(&choices(count));
        let of = |other: Option<usize>, asks: u8| {
            let kinds = (0..count).flat_map(|at| [if Some(at) == other { 2 } else { 1 }, 1]);
            let input: Vec<u8> = kinds.chain([asks]).chain([b'x'; 13]).collect();
            found(&plan, &input)
        };
        assert_eq!(all(&of(None, 1), "x"), ["78".repeat(count)]);
        assert_eq!(all(&of(None, 1), "y"), ["78".repeat(count + 1)]);
        for other in 0..count {
            // One that is not there matters only to who asks for it.
            assert_eq!(of(Some(other), 1), "no match", "{other} of {count}");
            assert_ne!(of(Some(other), 0), "no match", "{other} of {count}");
        }
    }
    // A slot of its own says it only for more than four: one is asked for
    // before that is known, and is used again.
    let slots = |count: usize| rule(&lowered(&choices(count)), "t").slots;
    let one = slots(2) - slots(1);
    assert_eq!(slots(4), slots(1) + 3 * one);
    assert_eq!(slots(5), slots(4) + one + 1);
}

/// Elements of `size` bytes each, then the one that `which` counts is asked
/// for how long `x` is.
fn sized(size: &str) -> String {
    format!(
        "
meta:
  id: t
seq:
  - id: n
    type: u1
  - id: len
    type: u1
  - id: sizes
    type: u1
    repeat: expr
    repeat-expr: 3
  - id: items
    size: '{size}'
    type: item
    repeat: expr
    repeat-expr: n
  - id: which
    type: u1
  - id: x
    size: items[which].v
types:
  item:
    seq:
      - id: v
        type: u1
"
    )
}

#[test]
fn an_element_of_one_size_is_found_by_its_place() {
    let plan = lowered(&sized("len + 1"));
    let of = |which: u8| {
        let mut input = vec![100, 2, 9, 9, 9];
        (0..100).for_each(|at| input.extend([at % 7, 0xee, 0xee]));
        input.push(which);
        input.extend([b'x'; 7]);
        let data = found(&plan, &input);
        assert_eq!(all(&data, "x"), ["78".repeat(usize::from(which % 7))]);
        steps(&plan, &input)
    };
    // Whichever it is, none before it is read again.
    assert_eq!(of(0), of(7));
    assert_eq!(of(1), of(99));
    // Who asks for one from elsewhere is handed where they are, how many
    // there are and their size, and not where the stream ends.
    let inside = sized("len + 1").replace("    size: items[which].v\n", "    type: asks\n");
    let asks = "  asks:
    seq:
      - id: long
        size: _parent.items[_parent.which].v
";
    let plan = lowered(&format!("{inside}{asks}"));
    let data = found(&plan, b"\x02\x01\x09\x09\x09\x03\xee\x02\xee\x01abc");
    assert_eq!(all(&data, "long"), ["6162"]);
    assert_eq!(rule(&plan, "t::asks").params, 4);
}

#[test]
fn bytes_and_strings_of_one_size_are_found_by_their_place() {
    for sort in ["", "    type: str\n    encoding: ASCII\n"] {
        let source = format!(
            "
meta:
  id: t
seq:
  - id: n
    type: u1
  - id: len
    type: u1
  - id: items
    size: len + 1
    repeat: expr
    repeat-expr: n
{sort}  - id: which
    type: u1
  - id: key
    size: len + 1
{sort}  - id: same
    type: u1
    if: items[which] == key
"
        );
        let plan = lowered(&source);
        let of = |which: u8, key: [u8; 3]| {
            let mut input = vec![100, 2];
            (0..100).for_each(|at| input.extend([b'a' + at % 7, b'-', b'-']));
            input.push(which);
            input.extend(key);
            input.push(5);
            let there = !all(&found(&plan, &input), "same").is_empty();
            (there, steps(&plan, &input))
        };
        // Whichever it is, none before it is read again.
        assert_eq!(of(0, *b"a--"), of(98, *b"a--"), "{sort}");
        assert_eq!(of(1, *b"a--"), of(99, *b"a--"), "{sort}");
        assert!(of(98, *b"a--").0 && !of(99, *b"a--").0, "{sort}");
    }
}

#[test]
fn an_element_of_one_size_that_asks_the_one_before_it_is_read_after_it() {
    let source = sized("3")
        .replace(
            "type: item\n",
            "type: 'item(_index > 0 ? items[_index - 1].sum : 0)'\n",
        )
        .replace("items[which].v", "items[which].sum");
    let types = "types:
  item:
    params:
      - id: before
        type: u1
    instances:
      sum:
        value: before + v
";
    let plan = lowered(&source.replace("types:\n  item:\n", types));
    for (which, sum) in [(0, 1), (1, 3), (2, 6), (3, 10)] {
        let mut input = vec![4, 9, 9, 9, 9];
        (1..5).for_each(|v| input.extend([v, 0xee, 0xee]));
        input.push(which);
        input.extend([b'x'; 12]);
        assert_eq!(all(&found(&plan, &input), "x"), ["78".repeat(sum)]);
    }
}

#[test]
fn an_element_whose_size_changes_is_read_after_those_before_it() {
    // By the round, by another array, by where the stream is.
    for (size, sizes) in [
        ("_index + 1", [1, 2, 3]),
        ("sizes[_index]", [2, 1, 4]),
        ("4 - _io.pos % 2", [3, 4, 4]),
        ("4 - (_io.pos + _index) % 2", [3, 3, 3]),
    ] {
        let plan = lowered(&sized(size));
        for which in 0..3u8 {
            let mut input = vec![3, 9, 2, 1, 4];
            for (at, size) in (1..).zip(sizes) {
                input.push(at);
                input.extend(vec![0xee; size - 1]);
            }
            input.push(which);
            input.extend([b'x'; 7]);
            let data = found(&plan, &input);
            let long = usize::from(which) + 1;
            assert_eq!(all(&data, "x"), ["78".repeat(long)], "{size}: {data}");
        }
    }
}

#[test]
fn a_string_of_use_only_for_good_is_made_only_there() {
    // `sub` is handed the name for `far` alone: in the run ahead that finds
    // `z`, which reads no `far`, the name is not made.
    let source = "
meta:
  id: t
  encoding: ASCII
seq:
  - id: pre
    type: strz
  - id: sub
    type: sub
  - id: z
    type: u1
instances:
  name:
    value: pre + pre
types:
  sub:
    seq:
      - id: key
        type: strz
    instances:
      far:
        pos: 0
        size: 1
        if: _parent.name == key
      late:
        pos: 1
        size: _parent.z
";
    // How many steps more the run ahead takes for a longer string.
    let ahead = |source: &str| {
        let once = source.replace("        size: _parent.z\n", "        size: 2\n");
        let of = |source: &str, long: usize| {
            let input = [&vec![b'a'; long][..], b"\0b\0\x02"].concat();
            steps(&lowered(source), &input)
        };
        let grows = |source: &str| of(source, 5000) - of(source, 1000);
        grows(source) - grows(&once)
    };
    let without = source.replace("        if: _parent.name == key\n", "");
    assert_eq!(ahead(source), ahead(&without));
}

#[test]
fn an_element_read_again_for_a_string_is_handed_what_both_its_numbers_need() {
    // Where the name is and how many bytes it has are asked for apart, each
    // of an item that is read again for it, and are worked out together.
    let plan = lowered(
        "
meta:
  id: t
  encoding: ASCII
seq:
  - id: pre
    type: strz
  - id: items
    type: item
    repeat: expr
    repeat-expr: 3
  - id: which
    type: u1
  - id: key
    type: strz
  - id: x
    type: u1
    if: items[which].name == key
types:
  item:
    seq:
      - id: v
        type: u1
    instances:
      name:
        value: _root.pre + v.to_s
",
    );
    for which in 0..3 {
        let input = [b"ab\0\x06\x07\x4d", &[which][..], b"ab7\0\x09"].concat();
        let data = found(&plan, &input);
        let there = usize::from(which == 1);
        assert_eq!(all(&data, "x"), vec!["9"; there], "{data}");
    }
}

#[test]
fn a_value_that_a_rule_works_out_once_is_worked_out_for_all_that_name_it() {
    // The sum is made of so many numbers that it is kept: `at` names it
    // first, and is of no use to who asks an item for the sum, whether or
    // not something else asks an item for `at`.
    let twice = |of: String, _| format!("({of} + {of})");
    let sum = (0..7).fold("(v + _root.k)".to_string(), twice);
    let source = format!(
        "
meta:
  id: t
seq:
  - id: k
    type: u1
  - id: items
    type: item
    repeat: expr
    repeat-expr: 3
  - id: which
    type: u1
  - id: x
    size: items[which].sum / 128
types:
  item:
    seq:
      - id: v
        type: u1
    instances:
      sum:
        value: '{sum}'
      at:
        pos: sum / 1000
        type: u1
"
    );
    let both = source.replace(
        "  - id: x\n",
        "  - id: y\n    size: items[0].at\n  - id: x\n",
    );
    for source in [source, both] {
        let plan = lowered(&source);
        for (which, size) in [(0, 2), (1, 4), (2, 3)] {
            let data = found(&plan, &[1, 1, 3, 2, which, 9, 9, 9, 9, 9]);
            assert_eq!(all(&data, "x"), ["09".repeat(size)], "{data}");
        }
    }
}

#[test]
fn a_number_asked_for_later_does_not_stand_for_one_needed_at_once() {
    // `far` asks for `_root.s.v` once everything is read, and `p.v` is the
    // same number, which `deep` needs where the item is read, and read
    // again.
    let plan = lowered(
        "
meta:
  id: t
seq:
  - id: s
    type: one
  - id: items
    type: item
    repeat: expr
    repeat-expr: 2
  - id: which
    type: u1
  - id: x
    size: items[which].w
types:
  one:
    seq:
      - id: v
        type: u1
  item:
    seq:
      - id: sub
        type: sub(_root.s)
      - id: w
        type: u1
  sub:
    params:
      - id: p
        type: one
    seq:
      - id: deep
        type: deep
    instances:
      far:
        pos: 0
        size: _root.s.v
  deep:
    seq:
      - id: q
        size: _parent.p.v
",
    );
    for (which, size) in [(0, 2), (1, 3)] {
        let data = found(&plan, &[1, 5, 2, 6, 3, which, 9, 9, 9]);
        assert_eq!(all(&data, "q"), ["05", "06"]);
        assert_eq!(all(&data, "x"), ["09".repeat(size)], "{data}");
    }
}
