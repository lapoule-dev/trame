//! Rules of the lowering of arrays that no other test held: each of these
//! descriptions is read wrongly, or refused, or no longer refused, when one
//! rule is broken. A number is shown as how many bytes a field `x` takes.

use trame_core::lower::{MAX_KEPT, lower};
use trame_core::plan;
use trame_testing::lowering::{
    libraries, lowered, numbered, places, reads, refused, refuses, shown, shows, spans,
};

#[test]
fn a_byte_order_that_is_computed_is_one_operation_deeper_and_no_more() {
    // The size of `x` adds so many numbers, each sum inside the one before:
    // deep enough to count in how deep the rule goes.
    let of = |order: &str| {
        let sum = (1..50).fold("n".to_string(), |sum, _| format!("{sum} + n"));
        format!(
            "{{meta: {{id: t}}, seq: [{{id: order, type: u1}}, {{id: body, type: body}}], types: {{body: {{meta: \
             {{endian: {order}}}, seq: [{{id: n, type: u2}}, {{id: x, size: '{sum}'}}]}}}}}}"
        )
    };
    let computed = of("{switch-on: _root.order, cases: {1: le, _: be}}");
    // How deep the operations of `body` nest, and how deep its rule goes
    // with the numbers of that size. The choice of the order is the rule
    // itself: one operation around the sequence, which a fixed order does
    // not have.
    let [fixed, chosen] = [&of("le"), &computed].map(|source| {
        let rule = &lowered(source).plan.rules[1];
        assert_eq!(rule.name, "t::body");
        [rule.body.nesting(), rule.depth()]
    });
    assert_eq!(chosen, fixed.map(|deep| deep + 1));
    assert!(fixed[1] > fixed[0], "{fixed:?}");
    places(
        &computed,
        "
        01 0100 'x'*50 => 53: t/order 0..1, t/body 1..53, t::body/n 1..3, t::body/x 3..53
        00 0001 'x'*50 => 53: t/order 0..1, t/body 1..53, t::body/n 1..3, t::body/x 3..53
        01 0001 'x'*50 => no match
        ",
    );
}

#[test]
fn an_instance_that_names_its_own_stream_is_read_as_one_that_names_none() {
    // What is read there says how long it is by the stream it is read in.
    // The stream of the first type is that of `_root` too.
    let of = |seq: &str, keys: &str| {
        format!(
            "{{meta: {{id: t}}, seq: [{{id: n, type: u1}}{seq}], instances: {{far: {{{keys}pos: n, size: _io.size - n - \
             1}}}}, types: {{byte: {{seq: [{{id: v, type: u1}}]}}}}}}"
        )
    };
    places(&of("", ""), "02 'abcdef' => 1: t/n 0..1, t/far 2..6");
    for io in ["io: _io, ", "io: _root._io, "] {
        assert_eq!(lowered(&of("", io)), lowered(&of("", "")), "{io}");
        // An expression that names the instance needs it.
        let asked = of(", {id: x, size: far.v}", &format!("type: byte, {io}"));
        places(
            &asked,
            "02 'a' 03 00*4 => 4: t/n 0..1, t/far 2..6, t::byte/v 2..3, t/x 1..4",
        );
    }
}

#[test]
fn an_array_of_a_number_of_elements_that_is_written_out_keeps_no_count() {
    // Seventeen arrays, and the size of each: a rule keeps sixteen numbers
    // at most.
    let arrays = "{id: 'a#', type: u1, repeat: expr, repeat-expr: 2}, ";
    let sizes = "{id: 's#', size: 'a#.size'}, ";
    let fields = numbered(0..17, "", arrays) + &numbered(0..17, "", sizes);
    let found = lowered(&format!(
        "{{meta: {{id: t}}, seq: [{fields}{{id: x, size: a16.size + 1}}]}}"
    ));
    assert_eq!(found.plan.rules[0].slots, 0);
    // 34 bytes of arrays, 17 sizes of two bytes each, and then three.
    let read = spans(&found.plan, &[7; 34 + 34 + 3 + 5]);
    for span in [
        "71: t/a0 0..2, t/a1 2..4, ",
        "t/s0 34..36",
        "t/s16 66..68",
        "t/x 68..71",
    ] {
        assert!(read.contains(span), "{span} {read}");
    }
}

#[test]
fn elements_are_counted_in_one_place_whichever_byte_order_is_read() {
    // The sequence is written once for each order: what a caller asks is
    // answered once, after it.
    shows(
        "
meta: {id: t}
seq: [{id: order, type: u1}, {id: header, type: header, size: 6}, {id: x, size: '$'}]
types: {header: {meta: {endian: {switch-on: _root.order, cases: {1: le, _: be}}}, seq: [{id: a, type: u2, repeat: eos}], instances: {size: {value: a.size}}}}
",
        "01 010203040506 | 00 010203040506",
        "header.a.size => 3 3\nheader.size => 3 3",
    );
}

#[test]
fn the_type_above_one_that_a_choice_reads_is_the_type_that_chooses() {
    let source = "
meta: {id: t}
seq: [{id: a, type: u1, repeat: expr, repeat-expr: 2}, {id: which, type: u1}, {id: y, type: {switch-on: which, cases: {1: one, 2: two}}}]
types:
  one: {seq: [{id: x, size: '_parent.a[_index]', repeat: expr, repeat-expr: 2}]}
  two: {seq: [{id: x, size: '_parent.a[1 - _index]', repeat: expr, repeat-expr: 2}]}
";
    shows(
        &source.replace("size: '_parent.a[_index]'", "size: '_parent.a[$]'"),
        "010201 | 010202",
        "_index => 3,1,2 3,2,1",
    );
    // A type that two types read has no one type above it, whether each
    // reads it as the only type of a field or as one of a choice.
    refuses(
        "
meta: {id: t, endian: le}
seq: [{id: which, type: u1}, {id: y, type: {switch-on: which, cases: {1: one, 2: two}}}]
types:
  one: {seq: [{id: a, type: u2, repeat: expr, repeat-expr: 2}, {id: below, type: shared}]}
  two: {seq: [{id: a, type: u1, repeat: expr, repeat-expr: 2}, {id: below, type: {switch-on: 'a[0]', cases: {1: shared, 2: u1}}}]}
  shared: {seq: [{id: x, size: '_parent.a[$]', repeat: expr, repeat-expr: 2}]}
",
        "_index => t::shared/x: expr/element of an array",
    );
    // An array is reached two structures above.
    shows(
        "
meta: {id: t}
seq: [{id: a, type: u1, repeat: expr, repeat-expr: 2}, {id: mid, type: mid}]
types:
  mid: {seq: [{id: k, type: u1}, {id: low, type: low}]}
  low: {seq: [{id: x, size: '$', repeat: expr, repeat-expr: 2}]}
",
        "010201",
        "_parent._parent.a[_index] + _parent.k => 5,2,3",
    );
}

#[test]
fn the_root_of_a_structure_is_the_first_type_of_its_description() {
    // Of the same description: it is the first structure of this one, and
    // an array of it is one that is read here, after `header` is.
    shows(
        "
meta: {id: t}
seq: [{id: header, type: header}, {id: a, type: u1, repeat: expr, repeat-expr: 3}, {id: x, size: '$'}]
types: {header: {seq: [{id: k, type: u1}]}}
",
        "02 050607",
        "
        a[header.k] => 7
        header._root.a[header.k] => 7
        _root.header._root.a[header.k] => 7
        ",
    );
    // Of another description: it is the first structure of that one, which
    // has an array of the same name as this one. The items of `t` are 9 and
    // 8, those of `other` 3 and 2.
    let main = "
meta: {id: t, endian: le, imports: [other]}
seq:
  - {id: n, type: u1}
  - {id: items, type: u2, repeat: expr, repeat-expr: 2}
  - {id: o, type: other}
  - {id: x, size: 'o._root.items[n]'}
  - {id: x2, size: 0}
  - {id: w, type: w}
types: {w: {seq: [{id: x, size: '_parent.o.part._root.items[_parent.n] + 1'}]}}
";
    let other = "
meta: {id: other}
seq: [{id: items, type: u1, repeat: expr, repeat-expr: 2}, {id: part, type: part}]
types: {part: {seq: [{id: x, size: '_root.items[_index]', repeat: expr, repeat-expr: 2}]}}
";
    let both = lower(&libraries(&[main, other], &[&[1], &[]])).unwrap();
    assert_eq!(shown(&both, b"\x01\x09\0\x08\0\x03\x02"), "5,3,2,2,3");
}

#[test]
fn an_element_read_again_from_elsewhere_names_what_its_own_structure_has() {
    // An array of a type that takes parameters is an array like another:
    // 6 + 7 + 3 + 1 bytes, and 6 + 3.
    shows(
        "
meta: {id: t}
seq: [{id: n, type: u1}, {id: g, type: 'given(n, 1)'}, {id: x, size: '$'}]
types:
  given:
    params: [{id: p, type: u1}, {id: q, type: u1}]
    seq: [{id: a, type: u1, repeat: expr, repeat-expr: 3}, {id: x, size: 'a[p] + a.last + a.size + q'}]
",
        "01 050607",
        "g.a[n] + g.a.size => 17,9",
    );
    // What an element takes is said with a field of the structure that has
    // the array, by a difference, and with the stream it is read in: how
    // long that stream is, what is left of it, and whether it is at its
    // end. A field `k` of the structure that asks is another one. In six
    // bytes: `k`, two elements of two bytes, one of the byte that is left,
    // and one of none. Each is given 2 and 3: 23 and its byte. The bytes of
    // the last two are read when they are told whether the stream is at its
    // end, and it is.
    let source = "
meta: {id: t}
seq: [{id: n, type: u1}, {id: k, type: u1}, {id: header, type: header, size: 6}, {id: below, type: below}, {id: x, size: '$'}]
types:
  header:
    seq:
      - {id: k, type: u1}
      - id: a
        type: piece(k - 1, _io.size - k, _io.eof)
        size: '_io.size - _io.pos > 2 ? 2 : _io.size - _io.pos'
        repeat: expr
        repeat-expr: 4
  piece:
    params: [{id: p, type: u1}, {id: q, type: u1}, {id: done, type: bool}]
    seq: [{id: v, type: u1, if: not done}]
    instances: {sum: {value: 'done ? 0 : p * 10 + q + v'}}
  below: {seq: [{id: x, size: '_parent.header.a[_parent.n].sum'}]}
";
    let inputs = [0, 1, 2, 3, 4].map(|n| format!("0{n} 09 03 01'-' 02'-' 00"));
    shows(
        source,
        &inputs.join("|"),
        "header.a[n].sum => 24,24 25,25 0,0 0,0 -",
    );
    places(
        source,
        "0 => 01 09 03 01'-' 02'-' 00 '.'*25
            => 33: t/n 0..1, t/k 1..2, t/header 2..8, t::header/k 2..3, t::header/a 3..8, t::header/a 3..5, t::piece/v 3..4,
               t::header/a 5..7, t::piece/v 5..6, t::header/a 7..8, t::header/a 8..8, t/below 8..33, t::below/x 8..33, t/x 33..33",
    );
    // The size of an array read again from elsewhere is how many are before
    // the element. Read from here, the array has its three elements.
    shows(
        "
meta: {id: t}
seq: [{id: n, type: u1}, {id: header, type: header}, {id: below, type: below}, {id: x, size: '$'}]
types:
  header: {seq: [{id: a, type: link(a.size * 10), repeat: expr, repeat-expr: 3}]}
  link: {params: [{id: before, type: u4}], seq: [{id: v, type: u1}], instances: {total: {value: before + v}}}
  below: {seq: [{id: x, size: '_parent.header.a[_parent.n].total'}]}
",
        "00 010203 | 01 010203 | 02 010203",
        "header.a[n].total + header.a.size => 1,4 12,15 23,26",
    );
}

#[test]
fn a_size_an_element_takes_is_the_one_known_where_its_array_is() {
    // The field `k` takes two bytes and the type `header` four: the field
    // `header` is given eight, which is another thing. 20 + 4 + v.
    shows(
        "
meta: {id: t, endian: le}
seq: [{id: n, type: u1}, {id: header, type: header, size: 8}, {id: body, type: body}, {id: x, size: '$'}]
types:
  header: {seq: [{id: k, type: u2}, {id: a, type: 'piece(k._sizeof, _sizeof)', repeat: expr, repeat-expr: 2}]}
  piece:
    params: [{id: p, type: u4}, {id: q, type: u4}]
    seq: [{id: v, type: u1}]
    instances: {sum: {value: p * 10 + q + v}}
  body: {seq: [{id: x, size: '_parent.header.a[_index].sum', repeat: expr, repeat-expr: 2}]}
",
        "01 'kk' 0102 '....' 00*20 | 00 'kk' 0102 '....' 00*20",
        "header.a[n].sum => 51,25,26,26 51,25,26,25",
    );
}

#[test]
fn an_element_of_one_size_under_a_condition_is_found_where_it_is() {
    // The array is read when there is one. Its last element is read again
    // in as many steps as its first: none before it is.
    let source = "
meta: {id: t, endian: le}
seq: [{id: n, type: u2}, {id: a, type: u2, repeat: expr, repeat-expr: n, if: n != 0}, {id: i, type: u2}, {id: x, size: '$'}]
";
    let found = lowered(&source.replace('$', "a[i]"));
    let steps = [0, 150, 299].map(|at: u16| {
        let values = (0..300).map(|value: u16| value % 7 + 1);
        let numbers = [300]
            .into_iter()
            .chain(values)
            .chain([at, 0, 0, 0, 0, 0, 0, 0, 0]);
        let input: Vec<u8> = numbers.flat_map(u16::to_le_bytes).collect();
        assert_eq!(shown(&found, &input), (at % 7 + 1).to_string());
        plan::run_bounded(&found.plan, &input, plan::most_steps(input.len())).2
    });
    assert_eq!(steps, [steps[0]; 3]);
    // With no array there is no element.
    shows(source, "0000 0000", "a[i] => -");
}

#[test]
fn an_element_is_read_again_in_the_order_its_own_type_says() {
    // The structure that asks reads the other way.
    let source = "
meta: {id: t, endian: le}
seq: [{id: n, type: u2}, {id: header, type: header}, {id: x, size: '$'}]
types: {header: {meta: {endian: be}, seq: [{id: a, type: u2, repeat: expr, repeat-expr: 2}], instances: {size: {value: a.size}}}}
";
    shows(
        source,
        "0100 0005 0006 | 0000 0005 0006",
        "header.a[n] => 6 5",
    );
    // An order that the type of the array computes is not known to another
    // type, which has an order of its own. The sequence is written once for
    // each order: what a caller asks is answered once, after it.
    let computed = source.replace(
        "endian: be",
        "endian: {switch-on: _root.n, cases: {1: le, _: be}}",
    );
    shows(
        &computed,
        "0100 0102 0304 | 0000 0102 0304",
        "
        header.a[n] => refused: t::header/a: type/number with no byte order
        header.a.size + 1 => 3 3
        header.size + 1 => 3 3
        ",
    );
}

#[test]
fn the_condition_of_a_value_is_asked_where_the_value_is() {
    // One that is nothing is no size: there is no match. So is there none
    // where the `if` itself looks for what is not there. One that takes an
    // element takes it when its `if` holds.
    shows(
        "
meta: {id: t}
seq: [{id: n, type: u1}, {id: a, type: u1, repeat: expr, repeat-expr: n}, {id: x, size: '$'}]
instances: {plain: {value: n + 1, if: 'a[5] == 1'}, taken: {value: 'a[1] + 1', if: n > 1}}
",
        "01 05 | 02 0506",
        "plain => - -\ntaken => - 7\nn < 2 ? n : taken => 1 7",
    );
}

#[test]
fn an_element_whose_place_is_worked_out_by_who_asks_is_not_handed_whole() {
    // Both structures have a field `n`: the index is that of who asks.
    shows(
        "
meta: {id: t}
seq: [{id: n, type: u1}, {id: header, type: header}, {id: x, size: '$'}]
types:
  header: {seq: [{id: n, type: u1}, {id: rows, type: row, repeat: expr, repeat-expr: 2}]}
  row: {seq: [{id: cells, type: u1, repeat: expr, repeat-expr: 2}]}
",
        "00 01 04050607 | 01 00 04050607",
        "
        header.rows[n].cells[1] => 5 7
        header.rows[n].cells.last => 5 7
        header.rows[n].cells[0] => 4 6
        header.rows[n].cells.first => 4 6
        header.rows[1].cells[n] => 6 7
        # Written out, an element is the same from wherever it is asked.
        header.rows[1].cells[0] => 6 6
        ",
    );
    // Two types above: which one it is depends on the caller. An index that
    // is worked out is not handed.
    shows(
        "
meta: {id: t, endian: le}
seq: [{id: one, type: one}, {id: two, type: two}]
types:
  one: {seq: [{id: rows, type: row, repeat: expr, repeat-expr: 2}, {id: y, type: shared}]}
  two: {seq: [{id: rows, type: wide, repeat: expr, repeat-expr: 2}, {id: y, type: shared}]}
  row: {seq: [{id: cells, type: u1, repeat: expr, repeat-expr: 2}]}
  wide: {seq: [{id: cells, type: u2, repeat: expr, repeat-expr: 2}]}
  shared: {seq: [{id: x, size: '$'}]}
",
        "0909 0209 'ab' 09000900 03000900 'abc'",
        "
        _parent.rows[1].cells[0] => 2,3
        _parent.rows[1].cells[1 - 1] => refused: t::shared/x: expr/element of an array
        ",
    );
}

#[test]
fn an_element_that_takes_what_a_round_chooses_is_read_however_the_round_is_said() {
    // A cell takes `k` from the row that holds it. The row is one that the
    // round of `x` chooses, and the cell would be read again in rounds of
    // its own, where the row cannot be named: the cells are written down.
    let source = "
meta: {id: t}
seq: [{id: n, type: u1}, {id: rows, type: row, repeat: expr, repeat-expr: 2}, {id: x, size: '$', repeat: expr, repeat-expr: 2}]
types:
  row: {seq: [{id: k, type: u1}, {id: cells, type: cell(k), repeat: expr, repeat-expr: 2}]}
  cell: {params: [{id: p, type: u1}], seq: [{id: v, type: u1}]}
";
    // The cells of the first row are 1 and 2, those of the second 3 and 4.
    shows(
        &source.replace('$', "rows[$].cells[_index].v"),
        "01 09 0102 09 0304",
        "
        _index => 5,1,4
        1 - _index => 5,3,2
        -_index + 1 => 5,3,2
        _index.as<u1> => 5,1,4
        _index > 0 ? 1 : 0 => 5,1,4
        n > 0 ? 1 : _index => 7,3,4
        n > 0 ? _index : 0 => 5,1,4
        # A list written out is worked out, and the round is said through it.
        [_index, n][0] => 5,1,4
        # A row that the round does not choose is named, and its cells are read again.
        n => 7,3,4
        1 - n => 3,1,2
        n > 0 ? 1 : 0 => 7,3,4
        # Where something else is refused, that alone is.
        n.foo(_index) => refused: t/x: expr/method: foo
        _index.foo(1) => refused: t/x: expr/method: foo
        _index.foo(_index) => refused: t/x: expr/method: foo
        ",
    );
    // The same when the cells are in a structure of the row.
    let inside = source.replace(
        "row: {seq",
        "row: {seq: [{id: sub, type: sub}]}\n  sub: {seq",
    );
    shows(
        &inside.replace('$', "rows[$].sub.cells[_index].v"),
        "01 09 0102 09 0304",
        "_index => 5,1,4\nn => 7,3,4",
    );
}

#[test]
fn an_instance_that_takes_an_element_may_depend_on_the_stream_in_any_part_of_it() {
    shows(
        "
meta: {id: t, endian: le}
seq: [{id: n, type: u1}, {id: a, type: u2, repeat: expr, repeat-expr: n}, {id: x, size: here}]
instances: {here: {value: $}}
",
        "03 0500 0600 0700",
        "
        # An index that is worked out only when there are elements enough.
        'n > 2 ? a[_io.pos - 7] : 0' => 5
        'n < 3 ? 0 : a[_io.pos - 7]' => 5
        '(n > 2 and a[_io.pos - 7] == 7) ? 1 : 2' => 2
        'n > 3 ? a[_io.pos] : 4' => 4
        # What says whether the element is looked for at all.
        'a[1]', if: _io.pos > 4 => 6
        'a[1]', if: not _io.eof => 6
        # The same that depend on a field.
        'n > 2 ? a[n - 1] : 0' => 7
        'a[1]', if: n > 1 => 6
        ",
    );
}

#[test]
fn an_element_that_a_structure_inside_it_would_read_again_is_written_down() {
    // Each element holds a structure that asks for one before the element.
    // Read again, that one would hold one that reads again those before it.
    // The same two structures down.
    reads(
        "
meta: {id: t}
seq: [{id: a, type: part(_index), repeat: eos}]
types:
  part: {params: [{id: i, type: s4}], seq: [{id: v, type: u1}, {id: inner, type: inner(i)}]}
  inner: {params: [{id: i, type: s4}], seq: [{id: w, size: 'i > 1 ? $_parent.a[i - 2].v : 0'}]}
",
        r#"
        _parent. => 01 02 00'a' 01'bc'
            => {"a":[{"v":1,"inner":{"w":""}},{"v":2,"inner":{"w":""}},{"v":0,"inner":{"w":"61"}},{"v":1,"inner":{"w":"6263"}}]}
        "#,
    );
    reads(
        "
meta: {id: t}
seq: [{id: a, type: part(_index), repeat: eos}]
types:
  part: {params: [{id: i, type: s4}], seq: [{id: v, type: u1}, {id: mid, type: mid(i)}]}
  mid: {params: [{id: i, type: s4}], seq: [{id: inner, type: inner(i)}]}
  inner: {params: [{id: i, type: s4}], seq: [{id: w, size: 'i > 1 ? _parent._parent._parent.a[i - 2].v : 0'}]}
",
        r#"01 02 01'a' => {"a":[{"v":1,"mid":{"inner":{"w":""}}},{"v":2,"mid":{"inner":{"w":""}}},{"v":1,"mid":{"inner":{"w":"61"}}}]}"#,
    );
    // A structure after the array reads its elements again.
    places(
        "
meta: {id: t}
seq: [{id: a, type: part(_index), repeat: expr, repeat-expr: 3}, {id: last, type: inner(3)}]
types:
  part: {params: [{id: i, type: s4}], seq: [{id: v, type: u1}]}
  inner: {params: [{id: i, type: s4}], seq: [{id: w, size: 'i > 1 ? _parent.a[i - 2].v : 0'}]}
",
        "09 02 09 'ab'
            => 5: t/a 0..3, t/a 0..1, t::part/v 0..1, t/a 1..2, t::part/v 1..2, t/a 2..3, t::part/v 2..3, t/last 3..5, t::inner/w 3..5",
    );
}

#[test]
fn what_is_asked_of_a_structure_that_is_not_read_keeps_no_number() {
    // As many values of `header` as a rule may keep are asked for, and the
    // rule keeps `n`. Read, each value is kept: that is one number too
    // many. Given an argument that it does not take, `header` is not read.
    // That is all that stands in the way: nothing is kept of it.
    let values = numbered(0..MAX_KEPT, ", ", "{id: 'v#', type: u1}");
    let asked = numbered(0..MAX_KEPT, ", ", "{id: y#, size: header.v# + nREPEAT}");
    let given = "t/header: type/arguments that do not match its parameters";
    for (header, expected) in [
        ("header", "t: type/more than 32 values kept"),
        ("header(n)", given),
    ] {
        for repeat in ["", ", repeat: expr, repeat-expr: 2"] {
            let asked = asked.replace("REPEAT", repeat);
            let source = format!(
                "{{meta: {{id: t}}, seq: [{{id: n, type: u1}}, {{id: header, type: {header}}}, {asked}], types: {{header: \
                 {{seq: [{values}]}}}}}}"
            );
            assert_eq!(refused(&source), [expected], "{repeat}");
        }
    }
}
