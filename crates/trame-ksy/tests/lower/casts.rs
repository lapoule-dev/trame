//! Casts in the expressions of descriptions, `x.as<type>`, lowered to plans,
//! and the plans run on bytes by the reference engine. A number is shown as
//! how many bytes a field `x` takes.

use trame_core::expr::{Expr, MAX_DEPTH};
use trame_core::model::{InstanceBody, What};
use trame_testing::drawn::drawn;
use trame_testing::lowering::{library, lowered, made, numbered, places, refuses, shown, shows};
use trame_testing::tag;

#[tag(drawn)]
#[test]
fn a_number_keeps_its_value_or_does_not_fit() {
    // The order is that of the bytes, which are not read again. Eight bytes
    // hold every number of a plan: seen without a sign, a negative one is
    // another number.
    let types: [(&str, i64, i64); 10] = [
        ("u1", 0, 0xff),
        ("s1", -0x80, 0x7f),
        ("u2", 0, 0xffff),
        ("s2", -0x8000, 0x7fff),
        ("u4", 0, 0xffff_ffff),
        ("s4", -0x8000_0000, 0x7fff_ffff),
        ("u2le", 0, 0xffff),
        ("s4be", -0x8000_0000, 0x7fff_ffff),
        ("u8", i64::MIN, i64::MAX),
        ("s8", i64::MIN, i64::MAX),
    ];
    let plans = types.map(|(ty, ..)| {
        let value = format!("v.as<{ty}> == v ? 1 : 2");
        lowered(&format!("{{meta: {{id: t, endian: le}}, seq: [{{id: v, type: s8}}, {{id: x, size: '{value}'}}]}}"))
    });
    drawn(1000, 8, |c| {
        let at = c.below(types.len());
        let (ty, min, max) = types[at];
        let value = c
            .pick(&[0, min, max, i64::MIN, i64::MAX])
            .wrapping_add(c.pick(&[0, 1, -1]));
        let expected = match (min..=max).contains(&value) {
            true if ty == "u8" && value < 0 => "2",
            true => "1",
            false => "no match",
        };
        assert_eq!(
            shown(&plans[at], &value.to_le_bytes()),
            expected,
            "{value}.as<{ty}>"
        );
    });
    // -1 as `u8` is 2^64 - 1, and the other way round.
    for (from, to) in [
        ("s8le", "u8"),
        ("u8le", "s8"),
        ("s8be", "u8"),
        ("u8be", "s8"),
    ] {
        let source =
            format!("{{meta: {{id: t}}, seq: [{{id: v, type: {from}}}, {{id: x, size: '$'}}]}}");
        shows(&source, "ff*8", &format!("v.as<{to}> + 6 => 5"));
        // Nothing is added to the plan for them.
        let plan = |value: &str| lowered(&source.replace('$', value)).plan;
        assert_eq!(plan("v.as<u8>.as<s8> + 1"), plan("v.as<s8> + 1"));
    }
}

#[test]
fn a_cast_handed_to_another_structure_fails_only_where_it_is_used() {
    // Above, below, and in an instance under an `if`. `n - 4` is only used
    // when `big` is 0, and so is `n - 1`; the instance is worked out when
    // its `if` holds.
    shows(
        "
meta: {id: t}
seq: [{id: big, type: u1}, {id: head, type: head}, {id: body, type: body}, {id: x, size: '$'}]
instances: {low: {value: (head.n - 1).as<u1>}, sometimes: {value: (head.n + 254).as<u1>, if: big == 2}}
types:
  head: {seq: [{id: n, type: u1}], instances: {low: {value: (n - 4).as<u1>}}}
  body: {seq: [{id: x, size: '_root.big == 0 ? _parent.low : _parent.sometimes > 255 ? 1 : 2'}]}
",
        "0005 | 0002 | 0102 | 0000 | 0100 | 0202 | 0200",
        "big == 0 ? head.low : 3 => 4,1 - 1,3 - 2,3 - 2,3",
    );
}

/// A field with a choice of types, by the byte before it.
const CHOICE: &str = "
meta: {id: t, endian: le, encoding: ASCII}
seq: [{id: kind, type: u1}, {id: body, type: {switch-on: kind, cases: {1: one, 2: two, 3: one}}}, {id: x, size: '$'}]
instances: {as_two: {value: body.as<two>}}
types:
  one: {seq: [{id: a, type: u1}, {id: b, type: u2}]}
  two:
    seq:
      - {id: name, type: str, size: 2}
      - {id: raw, size: 2}
      - {id: n, type: u1}
      - {id: list, type: u1, repeat: expr, repeat-expr: n}
      - {id: items, type: one, repeat: expr, repeat-expr: n}
    instances: {twice: {value: n * 2}, at: {pos: 0, type: u1}}
";

#[test]
fn a_member_is_that_of_the_type_that_was_read() {
    // A `one` two times, a `two`, no case at all, and a `one` whose `b`
    // takes its two bytes.
    shows(
        CHOICE,
        "01 05 0200 | 03 06 0200 | 02 'abcd' 02 0708 01 0200 03 0400 | 09 | 01 05 0101",
        r#"
        body.as<one>.a => 5 6 - - 5
        body.as<one>.a + (body.as<one>.b >> 6) => 5 6 - - 9
        body.as<two>.n => - - 2 - -
        body.as<two>.twice => - - 4 - -
        body.as<two>.at => - - 2 - -
        # Either, where the one that was read is asked, and only there.
        kind == 2 ? body.as<two>.n : body.as<one>.a => 5 6 2 - 5
        kind != 1 ? 9 : body.as<one>.a => 5 9 9 9 5
        kind == 1 and body.as<one>.a == 5 ? 5 : 9 => 5 9 9 9 5
        kind != 1 or body.as<one>.a != 5 ? 9 : 5 => 5 9 9 9 5
        # Strings and bytes compared with constants.
        body.as<two>.name == "ab" ? 1 : 3 => - - 1 - -
        body.as<two>.name != "zz" ? 1 : 3 => - - 1 - -
        body.as<two>.raw == [0x63, 0x64] ? 1 : 3 => - - 1 - -
        # Arrays and their elements, by the cast and by an instance that is one.
        body.as<two>.list.size => - - 2 - -
        body.as<two>.list[0] => - - 7 - -
        body.as<two>.list.first => - - 7 - -
        body.as<two>.list.last => - - 8 - -
        body.as<two>.list[kind - 1] => - - 8 - -
        body.as<two>.list[2] => - - - - -
        body.as<two>.items[1].a => - - 3 - -
        body.as<two>.items[kind - 1].b => - - 4 - -
        body.as<two>.items.last.b => - - 4 - -
        as_two.list[0] => - - 7 - -
        as_two.list[kind - 1] => - - 8 - -
        as_two.items[1].a => - - 3 - -
        as_two.items[kind - 1].b => - - 4 - -
        # The stream, and a size that is known before anything is read.
        body.as<one>._io.size - 300 => 24 24 - - 24
        body.as<one>.b._sizeof => 2 2 2 2 2
        # A cast on a cast, and on what has only one type.
        body.as<one>.as<one>.a => 5 6 - - 5
        body.as<one>.as<two>.n => - - - - -
        body.as<two>.items[1].as<one>.a => - - 3 - -
        # What it holds is a number like another, seen as one in its turn.
        body.as<one>.b.as<u1> => 2 2 - - -
        body.as<one>.b.as<s1> + body.as<one>.a.as<u8> => 7 8 - - -
        body.as<two>.list[1].as<u1> => - - 8 - -
        body.as<two>.list.size.as<u1> => - - 2 - -
        body.as<two>.list.as<u1[]>[0] => - - 7 - -
        body.as<two>.items[0].as<one>.b.as<u1> => - - 2 - -
        "#,
    );
    // An instance is written out where it is used.
    let plan = |value: &str| lowered(&CHOICE.replace('$', value)).plan;
    assert_eq!(
        plan("as_two.items[kind - 1].b"),
        plan("body.as<two>.items[kind - 1].b")
    );
}

#[test]
fn a_choice_that_was_not_read_or_was_left_as_bytes_has_no_type() {
    let source = "
meta: {id: t}
seq: [{id: kind, type: u1}, {id: body, size: 2, if: kind != 0, type: {switch-on: kind, cases: {CASES}}}, {id: x, size: '$'}]
types:
  one: {seq: [{id: a, type: u1}]}
  sub: {params: [{id: p, type: u1}], seq: [{id: a, type: u1}]}
";
    let inputs = "01 0500 | 00 | 02 0500";
    // Its stream is the bytes it was given.
    shows(
        &source.replace("CASES", "1: one"),
        inputs,
        "body.as<one>.a => 5 - -\nbody.as<one>._io.size => 2 - -",
    );
    // A default is a case like another, and a type may have parameters.
    shows(
        &source.replace("CASES", "1: u2le, _: one"),
        inputs,
        "body.as<one>.a => - - 5",
    );
    shows(
        &source.replace("CASES", "1: sub(kind + 2)"),
        inputs,
        "body.as<sub>.p + body.as<sub>.a => 8 - -",
    );
    // An array of a choice: an element left as bytes is of no type.
    shows(
        "
meta: {id: t}
seq:
  - {id: kinds, type: u1, repeat: expr, repeat-expr: 2}
  - {id: bodies, size: 1, type: {switch-on: 'kinds[_index]', cases: {1: one}}, repeat: expr, repeat-expr: 2}
  - {id: x, size: '$'}
types: {one: {seq: [{id: a, type: u1}]}}
",
        "0101 0405 | 0109 0405",
        "bodies.last.as<one>.a => 5 -\nbodies[kinds.size - 1].as<one>.a => 5 -",
    );
}

#[test]
fn a_cast_goes_through_an_element_of_an_array() {
    let entries = "01 05 02 'ab' 00 06 0708 01 09";
    let inputs = |rest: &str| {
        ["00", "01", "02", "03"]
            .map(|which| format!("{which} {rest}"))
            .join("|")
    };
    shows(
        "
meta: {id: t, encoding: ASCII}
seq: [{id: which, type: u1}, {id: entries, type: entry, repeat: expr, repeat-expr: 3}, {id: x, size: '$'}]
types:
  entry: {seq: [{id: kind, type: u1}, {id: body, type: {switch-on: kind, cases: {1: one, 2: two}}}]}
  one: {seq: [{id: a, type: u1}]}
  two: {seq: [{id: name, type: strz}, {id: b, type: u1}, {id: list, type: u1, repeat: expr, repeat-expr: 2}]}
",
        &inputs(entries),
        r#"
        entries[which].body.as<one>.a => 5 - 9 -
        entries[which].body.as<two>.b => - 6 - -
        entries[which].body.as<two>.name == "ab" ? 1 : 2 => - 1 - -
        entries[which].body.as<two>.list[1] => - 8 - -
        entries[which].body.as<two>.list[which] => - 8 - -
        entries[which].body.as<two>.list.size => - 2 - -
        entries.first.body.as<one>.a => 5 5 5 5
        entries.last.body.as<one>.a => 9 9 9 9
        entries.last.body.as<two>.b => - - - -
        which == 1 ? entries[which].body.as<two>.b : 3 => 3 6 3 3
        "#,
    );
    // The elements may be of several types. In the last input the last one
    // is a number: the type of the one before it is forgotten.
    let bodies = "
meta: {id: t, endian: le}
seq:
  - {id: which, type: u1}
  - {id: kinds, type: u1, repeat: expr, repeat-expr: 3}
  - {id: bodies, type: {switch-on: 'kinds[_index]', cases: {1: one, 2: two, 3: u4}}, repeat: expr, repeat-expr: 3}
  - {id: x, size: $}
instances: {here: {value: '_io.pos + bodies[which].as<one>.a - 7'}, itself: {value: _io.pos + _root.as<t>.which - 7}, never: {value: _io.pos + _root.as<one>.a}}
types: {one: {seq: [{id: a, type: u1}]}, two: {seq: [{id: b, type: u2}]}}
";
    shows(
        bodies,
        &format!("{} | 00 010103 05 06 00000000", inputs("010201 05 0600 07")),
        "
        'bodies[which].as<one>.a' => 5 - 7 - 5
        'bodies[which].as<two>.b' => - 6 - - -
        bodies.last.as<one>.a => 7 7 7 7 -
        bodies.last.as<two>.b => - - - - -
        bodies.first.as<one>.a => 5 5 5 5 5
        # A cast that may fail is worked out where the stream stands, one that always holds too, and one that never does not.
        here => 6 - 8 - 8
        itself => 1 2 3 4 3
        never => - - - - -
        ",
    );
}

#[test]
fn an_element_knows_what_the_one_before_it_was_read_as() {
    // The size of each element is what the one before it says, when it is
    // of the other type. Reading one again asks that of each before it.
    let source = "
meta: {id: t}
seq:
  - {id: which, type: u1}
  - {id: items, type: {switch-on: '_index == 1 ? 2 : 1', cases: {1: 'one(_index == 0 ? 1 : items[_index - 1].BEFORE)', 2: 'two(items[_index - 1].as<one>.a)'}}, repeat: expr, repeat-expr: 3}
  - {id: x, size: $}
instances: {here: {value: '_io.pos + items[which].as<one>.a - 10'}}
types:
  one: {params: [{id: p, type: u1}], seq: [{id: a, type: u1}, {id: pad, size: p}]}
  two: {params: [{id: p, type: u1}], seq: [{id: b, type: u1}, {id: pad, size: p}]}
";
    let inputs = "00 0200 030000 04000000 | 01 0200 030000 04000000 | 02 0200 030000 04000000";
    shows(
        &source.replace("BEFORE", "as<two>.b"),
        inputs,
        "'items[which].as<one>.a' => 2 - 4\nhere => 2 - 4",
    );
    // The one before it is never of that type.
    shows(
        &source.replace("BEFORE", "as<one>.a"),
        inputs,
        "'items[which].as<one>.a' => - - -",
    );
    // `v` is only used by `x`: reading the elements does not need it. What
    // `y` leaves in the slots is what says that a `two` was read: no
    // element is before the first.
    shows(
        "
meta: {id: t}
seq:
  - {id: which, type: u1}
  - {id: kinds, type: u1, repeat: expr, repeat-expr: 4}
  - {id: items, type: {switch-on: 'kinds[_index]', cases: {1: two, _: one}}, repeat: expr, repeat-expr: 4}
  - {id: y, size: 'which == 9 ? 0 : items[1].as<two>.c'}
  - {id: x, size: 'items[which].as<one>.v'}
instances: {prev: {value: 'items[_index - 1].as<two>.b'}}
types:
  one: {seq: [{id: a, type: u1}], instances: {v: {value: _parent.prev}}}
  two: {seq: [{id: b, type: u1}], instances: {c: {value: b.as<s1>}}}
",
        &["00", "01", "02", "03", "04"].map(|which| format!("{which} 02010202 09020909")).join("|"),
        " => - - 2 - -",
    );
    // A repetition ends on a cast of the element just read: the first is a
    // `two`, which has no `a`, where six bytes are left.
    places(
        "
meta: {id: t}
seq:
  - {id: items, type: {switch-on: _io.size - _io.pos == 6, cases: {true: two, false: one}}, repeat: until, repeat-until: _.as<one>.a == 0}
  - {id: x, size: 1}
types: {one: {seq: [{id: a, type: u1}]}, two: {seq: [{id: b, type: u1}]}}
",
        "
        01 00 00 => 3: t/items 0..2, t/items 0..1, t::one/a 0..1, t/items 1..2, t::one/a 1..2, t/x 2..3
        01 02 00*6 => no match
        00*8 => 2: t/items 0..1, t/items 0..1, t::one/a 0..1, t/x 1..2
        ",
    );
}

#[test]
fn a_cast_is_written_again_for_who_names_it_from_elsewhere() {
    // An array that an instance names through a cast, and elements whose
    // arguments are casts, read again from outside the structure that has
    // them.
    let rest = "01 0000 0302 00000000 07 00000000 08";
    shows(
        "
meta: {id: t}
seq: [{id: which, type: u1}, {id: holder, type: holder}, {id: x, size: '$'}]
types:
  holder:
    seq:
      - {id: kind, type: u1}
      - {id: body, type: {switch-on: kind, cases: {1: one, 2: two}}}
      - {id: items, type: 'item(kind.as<u1>, body.as<one>.b._sizeof + 0, body.as<one>.a)', repeat: expr, repeat-expr: 2}
    instances: {table: {value: body.as<one>.list}}
    types:
      one: {seq: [{id: a, type: u1}, {id: b, type: u2le}, {id: list, type: u1, repeat: expr, repeat-expr: 2}]}
      two: {seq: [{id: a, type: u1}]}
      item: {params: [{id: p, type: u1}, {id: q, type: u1}, {id: r, type: u1}], seq: [{id: pad, size: p + q + r}, {id: a, type: u1}]}
",
        &["00 01", "01 01", "02 01", "00 02"].map(|head| format!("{head} {rest}")).join("|"),
        "holder.items[which].a => 7 8 - -\nholder.table[which] => 3 2 - -",
    );
    // Handed down through `_root` and `_parent`, by name and as an argument,
    // and through an instance of the structure that holds the choice.
    shows(
        r#"
meta: {id: t, endian: be, encoding: ASCII}
seq: [{id: kind, type: u1}, {id: body, type: {switch-on: kind, cases: {1: one, 2: two}}}, {id: holder, type: 'holder(kind == 2 ? body.as<two>.n : 6)'}]
instances: {seen: {value: body.as<one>}, n: {value: seen.a}}
types:
  one: {seq: [{id: a, type: u2}, {id: s, type: str, size: 1}]}
  two: {seq: [{id: n, type: u1}]}
  holder:
    params: [{id: p, type: u1}]
    seq: [{id: inner, type: inner}]
    types: {inner: {seq: [{id: x, size: '$'}]}}
"#,
        "01 0005 'z' | 02 07",
        r#"
        _root.body.as<one>.a => 5 -
        _parent._parent.body.as<two>.n => - 7
        _root.n => 5 -
        _root.seen.s == "z" ? 1 : 2 => 1 -
        _parent.p => 6 7
        "#,
    );
}

#[test]
fn an_instance_is_read_in_the_stream_of_a_cast() {
    // Read as nothing, the body has no stream: nothing asks for the
    // instance, and the file is without it.
    trame_testing::lowering::reads(
        "
meta: {id: t}
seq: [{id: kind, type: u1}, {id: body, size: 3, type: {switch-on: kind, cases: {1: strings}}}]
instances: {x: {io: body.as<strings>._io, pos: 1, size: 2}}
types: {strings: {seq: [{id: all, size-eos: true}]}}
",
        r#"
        01 'abcd' => {"kind":1,"body":{"all":"616263"},"x":"6263"}
        02 'abcd' => {"kind":2,"body":"616263"}; x (t/x): its position cannot be worked out
        "#,
    );
    // The instance itself may be the choice.
    shows(
        "
meta: {id: t}
seq: [{id: kind, type: u1}, {id: x, size: far.as<one>.a}]
instances: {far: {pos: 1, type: {switch-on: kind, cases: {1: one}}}}
types: {one: {seq: [{id: a, type: u1}]}}
",
        "01 05 | 02 05",
        " => 5 -",
    );
}

#[test]
fn the_structure_above_is_seen_as_the_one_that_reads() {
    // `leaf` is read by two types: only `one` has an `a`.
    let source = "
meta: {id: t}
seq: [{id: kind, type: u1}, {id: body, type: {switch-on: kind, cases: {1: one, 2: two}}}]
types:
  one: {seq: [{id: a, type: u1}, {id: list, type: u1, repeat: expr, repeat-expr: 2}, {id: leaf, type: leaf}]}
  two: {seq: [{id: leaf, type: leaf}]}
  leaf: {seq: [{id: x, size: '$'}]}
";
    shows(
        source,
        "01 03 0506 | 02",
        "
        _parent.as<one>.a => 3 -
        _root.kind == 1 ? _parent.as<one>.a : 4 => 3 4
        _parent.as<one>.list[1] => 6 -
        _parent.as<one>.list[_root.kind] => 6 -
        _parent.as<one>.list.size => 2 -
        _root.as<t>.kind => 1 2
        ",
    );
    // By itself it is a structure, whatever it is seen as: the type that is
    // asked for it says so.
    refuses(
        source,
        "
        _parent.as<one> => t::one/leaf: expr/a structure as a value; t::two/leaf: expr/a structure as a value
        _root.as<t> => t/body: expr/a structure as a value
        ",
    );
    // A parameter is seen as the structure that was handed.
    let source = "
meta: {id: t}
seq: [{id: pair, type: pair}, {id: sub, type: sub(pair)}]
types:
  pair: {seq: [{id: a, type: u1}]}
  sub: {params: [{id: p, type: pair}], seq: [{id: x, size: $}]}
";
    shows(
        source,
        "03",
        "p.as<pair>.a => 3\np.as<sub>.x => refused: t/sub: expr/cast to a type that is never read there",
    );
    // More fields than an expression may be deep, each as long as the first
    // type, seen as itself, says: asked by that type, then by one it reads.
    let count = MAX_DEPTH + 2;
    for field in ["size: _root.as<t>.n", "type: leaf"] {
        let fields = numbered(0..count, "", &format!(", {{id: f#, {field}}}"));
        let source = format!(
            "{{meta: {{id: t}}, seq: [{{id: n, type: u1}}{fields}], types: {{leaf: {{seq: [{{id: y, size: _parent.as<t>.n}}]}}}}}}"
        );
        let input = [vec![2], vec![7; 2 * count]].concat();
        let found = trame_core::plan::run(&lowered(&source).plan, &input)
            .unwrap()
            .unwrap();
        assert_eq!(found.end, input.len(), "{field}");
    }
}

#[test]
fn a_type_is_looked_up_from_where_the_cast_is_written() {
    // Both types have an `own` of theirs.
    shows(
        "
meta: {id: t}
seq: [{id: holder, type: holder}, {id: x, size: holder.seen.a}]
types:
  own: {seq: [{id: a, type: u2le}]}
  holder:
    seq: [{id: kind, type: u1}, {id: body, type: {switch-on: kind, cases: {1: own, 2: t::own}}}]
    instances: {seen: {value: body.as<$>}}
    types: {own: {seq: [{id: a, type: u1}]}}
",
        "01 05 01 | 02 0500",
        "own => 5 -\nt::own => - 5",
    );
    // `own` is a type of `user`: `holder` does not know it by that name, and
    // what `user` knows does not count for a cast that `holder` writes.
    shows(
        "
meta: {id: t}
seq: [{id: user, type: user}]
types:
  holder:
    seq: [{id: kind, type: u1}, {id: body, type: {switch-on: kind, cases: {1: user::own}}}]
    instances: {seen: {value: body.as<$>}}
  user:
    seq: [{id: holder, type: holder}, {id: x, size: holder.seen.list.last}]
    types: {own: {seq: [{id: list, type: u1, repeat: expr, repeat-expr: 2}]}}
",
        "01 0304 | 02",
        "own => refused: t::holder: expr/cast to a type that is not found\nuser::own => 4 -",
    );
    // In an order of the bytes that a value chooses.
    shows(
        "
meta: {id: t}
seq: [{id: order, type: u1}, {id: main, type: main}]
types:
  main:
    meta: {endian: {switch-on: _root.order, cases: {1: le, _: be}}}
    seq: [{id: kind, type: u1}, {id: body, type: {switch-on: kind, cases: {1: one}}}, {id: x, size: body.as<one>.a}]
    types: {one: {seq: [{id: a, type: u2}]}}
",
        "01 01 0500 | 00 01 0005 | 00 02 0005",
        " => 5 5 -",
    );
}

#[test]
fn a_cast_that_is_not_lowered_is_refused_by_what_it_is_to() {
    let source = CHOICE.replace(
        "{id: x, size: '$'}]",
        "{id: pair, type: one}, {id: raw, size: 2}, {id: items, type: one, repeat: expr, repeat-expr: 2}, \
         {id: numbers, type: {switch-on: kind, cases: {1: u1, 2: u2}}}, {id: x, size: '$'}, {id: later, type: one}]",
    );
    let lines = r#"
        kind.as<f4> => a float where an integer is wanted
        kind.as<f8be> => a float where an integer is wanted
        raw.as<str> => cast to a string
        body.as<one>.b.as<str> => cast to a string
        pair.as<bytes> => cast to bytes
        items.as<bytes> == [1, 2] ? 1 : 2 => cast to bytes
        items.as<bytes>[0] => cast to bytes
        body.as<struct>.a => cast to struct
        body.as<one>.as<struct>.a => cast to struct
        body.as<any>.a => cast to any
        body.as<struct>[0] => cast to struct
        _io.as<io>.a => cast to io
        items.as<u1[]>.max => cast to an array
        body.as<two>.list.as<s1[]>.max => cast to an array
        body.as<nope>.a => cast to a type that is not found
        body.as<one::nope>.a => cast to a type that is not found
        body.as<one>.as<nope>.a => cast to a type that is not found
        # A type that is never read there.
        body.as<t>.kind => NEVER
        pair.as<two>.n => NEVER
        raw.as<one>.a => NEVER
        kind.as<one>.a => NEVER
        items.as<one>.a => NEVER
        items[0].as<two>.n => NEVER
        items.last.as<two>.n => NEVER
        items.as<two[]>[0].n => NEVER
        numbers.as<one>.a => NEVER
        raw.as<two>.list[0] => NEVER
        pair.as<two>.list[kind] => NEVER
        body.as<t>.items[kind] => NEVER
        _io.as<one>.a => NEVER
        _io.as<one> => NEVER
        # What a cast is of is refused as without one.
        body.as<one> => a structure as a value
        pair.as<one> => a structure as a value
        items[0].as<one> => a structure as a value
        body.as<u1> => a structure as a value
        body.as<one>.as<u1> => a structure as a value
        _root.as<t> => a structure as a value
        _root.as<one> => a structure as a value
        raw.as<u1> => bytes as a value
        items.as<u1> => an array as a value
        body.as<two>.raw => IN two: bytes as a value
        body.as<two>.name.first => IN two: string: first
        body.as<two>.list => IN two: an array as a value
        body.as<two>.nope => IN two: name not found
        nope.as<one>.a => name not found
        body.as<one>._io.pos => stream of one type of a choice, with no bytes of its own
        kind.as<u1>.foo => method: foo
        kind.as<u1>[0] => element of a number
        kind.as<u1> == "a" ? 1 : 2 => a number compared with a string
        items[0].as<one> == "a" ? 1 : 2 => a structure compared with a string
        body.as<two>.name == kind ? 1 : 2 => a string compared with no constant
        body.a => field of a choice of types
        later.as<one>.a => field that is not read yet
        # A number has no element, whatever that is seen as and is asked.
        kind[0] => element of an array
        kind[0].as<two>.n => element of an array
        kind[0].as<two>.list.size => element of an array
        kind[0].as<two>.list[kind] => element of an array
        kind[0].as<two>.items[kind].a => element of an array
        "#;
    let lines = lines.replace("NEVER", "cast to a type that is never read there");
    let whole = lines.lines().map(|line| {
        line.replace(" => ", " => t/x: expr/")
            .replace("t/x: expr/IN two: ", "t::two: expr/")
    });
    refuses(&source, &whole.collect::<Vec<_>>().join("\n"));
    // A name of the language is no type of the description. What is seen as
    // a condition is one, whatever types there are.
    for (name, refused) in [
        ("bytes", "expr/cast to bytes"),
        ("str", "expr/cast to a string"),
        ("bool", "expr/method: a"),
        ("struct", "expr/cast to struct"),
        ("io", "expr/cast to io"),
        ("any", "expr/cast to any"),
    ] {
        let mut library = library(&format!(
            "{{meta: {{id: t}}, seq: [{{id: b, type: {name}_}}, {{id: x, size: 'b.as<{name}>.a'}}], types: {{{name}_: \
             {{seq: [{{id: a, type: u1}}]}}}}}}"
        ));
        library.roots[0].types[0].id = name.into();
        let What::User { path, .. } = &mut library.roots[0].seq[0].what else {
            unreachable!("a type of the description");
        };
        *path = vec![name.into()];
        assert_eq!(made(&library).unwrap_err(), [format!("t/x: {refused}")]);
    }
}

#[test]
fn casts_nested_too_deep_are_refused_and_do_not_crash() {
    let deep = |of: &str, ty: &str, count: usize| {
        let mut library = library(
            "
meta: {id: t}
seq: [{id: n, type: u1}, {id: pair, type: pair}, {id: x, size: deep}]
instances: {deep: {value: n}}
types: {pair: {seq: [{id: a, type: u1}]}}
",
        );
        let InstanceBody::Value { value, .. } = &mut library.roots[0].instances[0].body else {
            unreachable!("a computed instance");
        };
        let casts = (0..count).fold(Expr::Name(of.into()), |of, _| {
            Expr::Cast(Box::new(of), ty.into())
        });
        *value = if of == "pair" {
            Expr::Member(Box::new(casts), "a".into())
        } else {
            casts
        };
        made(&library).map(|_| ())
    };
    for (of, ty, place) in [("n", "u8", "t/x"), ("pair", "pair", "t::pair")] {
        assert_eq!(deep(of, ty, MAX_DEPTH - 2), Ok(()));
        let refused = deep(of, ty, 2 * MAX_DEPTH).unwrap_err();
        assert_eq!(
            refused,
            [format!("{place}: expr/nested more than {MAX_DEPTH} deep")]
        );
    }
}
