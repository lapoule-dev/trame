//! Arrays in the expressions of descriptions, lowered to plans, and the
//! plans run on bytes by the reference engine. A number is shown as how
//! many bytes the field `x` takes.

use trame_core::lower::MAX_KEPT;
use trame_core::plan::build::{
    ahead, at, check, field, keep, num, prim as number, set, skip, slot, times,
};
use trame_core::plan::{self, Num, Op};
use trame_core::prim::Prim;
use trame_testing::lowering::{
    held, lowered, numbered, places, refused, refuses, shown, shows, spans,
};

/// So many numbers of two bytes: here 5, 6 and 7.
const NUMBERS: &str = "
meta: {id: t, endian: le}
seq: [{id: n, type: u1}, {id: a, type: u2, repeat: expr, repeat-expr: n}, {id: x, size: '$'}, {id: rest, size-eos: true}]
instances: {maybe: {value: 'a[2]', if: n > 2}, here: {value: 'a[_io.pos - 7]'}}
";
const THREE: &str = "03 0500 0600 0700";

/// [`NUMBERS`] with nothing that a plan works out where the type ends.
fn only_read() -> &'static str {
    NUMBERS.split_once("instances:").unwrap().0
}

/// Elements of several sizes: a length, that many bytes, and a number.
const PIECES: &str = "
meta: {id: t}
seq: [{id: n, type: u1}, {id: a, type: piece, repeat: expr, repeat-expr: n}, {id: x, size: '$'}, {id: rest, size-eos: true}]
types: {piece: {seq: [{id: len, type: u1}, {id: data, size: len}, {id: v, type: u1}]}}
";

#[test]
fn an_element_of_one_size_is_read_again_where_it_is() {
    shows(
        NUMBERS,
        THREE,
        "
        a[0] => 5
        a[1] => 6
        a[2] => 7
        a.first => 5
        a.last => 7
        a.size => 3
        a[n - 2] => 6
        a[a[0] - 4] => 6
        a[a.size - 1] + a[0] * a[1] => 37
        a[0].to_i => 5
        a[2] > 6 ? a[1] : a[0] => 6
        # Outside, on both sides.
        a[3] => -
        a[n] => -
        a[-1] => -
        a[0 - n] => -
        a[0x7fff_ffff_ffff_ffff] => -
        ",
    );
    // The place is computed: nothing else is read again, and an element is
    // recorded once, where the array is read.
    let plan = lowered(&only_read().replace('$', "a[n - 2]")).plan;
    let place = slot(1) + (slot(0) - 2) * 2;
    let numbers = times(slot(0), Op::Seq(vec![field(2, number(Prim::U16Le))]));
    let again = Op::Seq(vec![keep(Prim::U16Le, 2)]);
    let expected = Op::Seq(vec![
        field(0, keep(Prim::U8, 0)),
        set(1, Num::Pos),
        field(1, numbers),
        check(num(0).at_most(slot(0) - 2) & (slot(0) - 2).below(slot(0))),
        ahead(at(place.clone(), place + 2, again)),
        field(3, skip(slot(2))),
        field(4, skip(Num::Left)),
    ]);
    assert_eq!(plan.rules[0].body, expected);
    places(
        NUMBERS,
        "a[n - 2] => 03 0500 0200 0700 'abc' => 10: t/n 0..1, t/a 1..7, t/a 1..3, t/a 3..5, t/a 5..7, t/x 7..9, t/rest 9..10",
    );
}

#[test]
fn an_element_of_any_size_is_read_again_after_those_before_it() {
    shows(
        PIECES,
        "03 01'a'05 0006 03'abc'07",
        "
        a[0].v => 5
        a[1].v => 6
        a[2].v => 7
        a[2].len => 3
        a.first.v * 4 + a.last.v => 27
        a.last.len => 3
        a.size => 3
        a[a[0].len].v + a[2].v => 13
        a[3].v => -
        a[-1].v => -
        ",
    );
    places(
        PIECES,
        "
        a[1].v - 4 => 02 0001 01'a'06 'bcd'
            => 9: t/n 0..1, t/a 1..6, t/a 1..3, t::piece/len 1..2, t::piece/data 2..2, t::piece/v 2..3, t/a 3..6,
               t::piece/len 3..4, t::piece/data 4..5, t::piece/v 5..6, t/x 6..8, t/rest 8..9
        ",
    );
    // An index may depend on where it is worked out.
    shows(PIECES, "03 01'a'05 0006 01'b'07", "a[_io.pos - 8].v => 6");
    shows(
        NUMBERS,
        "03 0500 0600 0700 | 02 0500 0600 | 09",
        "here => 5 - -",
    );
}

#[test]
fn elements_are_counted_in_each_kind_of_repetition() {
    // Three pieces, the second ends with 9.
    for (repeat, size, last) in [
        ("eos", 3, 7),
        ("until, repeat-until: _.v == 9", 2, 9),
        ("expr, repeat-expr: 1 + 1", 2, 9),
    ] {
        let source = format!(
            "
meta: {{id: t}}
seq: [{{id: box, type: box, size: 6}}, {{id: x, size: '$'}}]
types:
  piece: {{seq: [{{id: len, type: u1}}, {{id: data, size: len}}, {{id: v, type: u1}}]}}
  box:
    seq: [{{id: a, type: piece, repeat: {repeat}}}, {{id: left, size-eos: true}}]
    instances: {{size: {{value: a.size}}, last: {{value: a.last.v}}, second: {{value: 'a[1].v'}}}}
"
        );
        let lines = format!("box.size => {size}\nbox.last => {last}\nbox.second => 9");
        shows(&source, "0004 0009 0007", &lines);
    }
    // Each element may be empty: the round tried at the end reads nothing,
    // and is not an element.
    shows(
        "
meta: {id: t}
seq: [{id: box, type: box, size: 3}, {id: x, size: $}]
types:
  box: {seq: [{id: a, type: maybe, repeat: eos}]}
  maybe: {seq: [{id: v, type: u1, if: not _io.eof}], instances: {twice: {value: v * 2}}}
",
        "010203",
        "box.a.size => 3\nbox.a.last.twice => 6",
    );
}

#[test]
fn an_element_that_is_not_there_is_no_match_where_it_is_looked_for() {
    // An array that is empty or not read has no element.
    shows(
        NUMBERS,
        "00 | 01 0500 | 03 0500 0600 0700",
        "
        a.size + 2 => 2 3 5
        a[0] => - 5 5
        a.first => - 5 5
        a.last => - 5 7
        a[a.size - 1] => - 5 7
        # One that Kaitai does not look for stops nothing.
        n > 2 ? a[2] : 4 => 4 4 7
        n < 3 ? 4 : a[2] => 4 4 7
        (n > 2 and a[2] == 7) ? 1 : 2 => 2 2 1
        (n < 3 or a[2] == 6) ? 1 : 2 => 1 1 2
        n > 1 ? (n > 2 ? a[2] : a[1]) : a[0] => - 5 7
        (n > 2 ? a[2] : 1) + (n < 3 ? 1 : a[1]) => 2 2 13
        n > 2 ? a[a[1] - 5] : 4 => 4 4 6
        maybe + 1 => 1 1 8
        # It does look for these.
        n > 0 ? a[2] : 4 => 4 - 7
        (n > 0 and a[2] == 7) ? 1 : 2 => 2 - 1
        (n > 2 or a[2] == 6) ? 1 : 2 => - - 1
        ",
    );
    shows(
        PIECES,
        "00",
        "a.last.v => -\na.size == 0 ? 3 : a.last.v => 3",
    );
    shows(
        &NUMBERS.replace("repeat-expr: n", "repeat-expr: 2, if: n == 1"),
        "01 0400 0500 | 02",
        "a.size => 2 0\na[1] => 5 -",
    );
    // A division in an index is guarded only where it is worked out.
    shows(
        NUMBERS,
        "02 0500 0600 | 01 0000",
        "
        a[1 / n] => 5 -
        a[1 / a[0]] => 5 -
        a[0] == 0 ? 3 : a[1 / a[0]] => 5 3
        a[0] == 0 ? 3 : a[5 / a[0]] => 6 3
        ",
    );
}

#[test]
fn an_element_is_used_wherever_a_number_is() {
    let source = "
meta: {id: t, endian: le}
seq: [{id: n, type: u1}, {id: a, type: u2, repeat: expr, repeat-expr: n}, {id: x, $}]
types:
  byte: {seq: [{id: b, type: u1}]}
  sized: {params: [{id: len, type: u2}], seq: [{id: b, size: len}]}
";
    shows(
        source,
        "03 0100 0200 0300 'abcd'",
        "
        type: u1, if: 'a[0] == 1' => 1
        type: u1, if: 'a[1] == 1' =>
        # Numbers that nothing names are found as one field.
        type: u1, repeat: expr, repeat-expr: 'a[1]' => 2,2
        type: u1, repeat: until, repeat-until: '_ == 96 + a[1]' => 2,1,1
        size: 'a[_index]', repeat: expr, repeat-expr: 2 => 3,1,2
        type: {switch-on: 'a[2]', cases: {3: u2, 4: u1}} => 2
        type: byte, size: 'a[2]' => 3
        type: 'sized(a[2])' => 3
        # What a number must be, one way and the other.
        type: u1, valid: '96 + a[0]' => 1
        type: u1, valid: '96 + a[1]' => -
        type: u1, valid: {min: '96 + a[0]'} => 1
        type: u1, valid: {min: '96 + a[1]'} => -
        type: u1, valid: {max: '96 + a[0]'} => 1
        type: u1, valid: {max: '95 + a[0]'} => -
        type: u1, valid: {any-of: [1, '96 + a[0]']} => 1
        type: u1, valid: {any-of: [97, 'a[7]']} => 1
        type: u1, valid: {any-of: ['96 + a[1]', '96 + a[2]']} => -
        type: u1, valid: {expr: '_ == 96 + a[0]'} => 1
        type: u1, valid: {expr: '_ == 96 + a[1]'} => -
        size: 1, valid: {expr: 'a[0] == 1'} => 1
        size: 1, valid: {expr: 'a[0] == 2'} => -
        # A size that is looked at before the field is read.
        size: 'a[1]', if: a.size == 3}, {id: z, size: 'x == [97, 98] ? 1 : 9' => 2
        ",
    );
    // A string of an element is compared with constants.
    shows(
        "
meta: {id: t}
seq: [{id: a, type: entry, repeat: expr, repeat-expr: 2}, {id: x, size: '$'}]
types: {entry: {seq: [{id: name, type: strz, encoding: ASCII}, {id: v, type: u1}]}}
",
        "'ab' 00 01 'c' 00 02",
        r#"
        a[0].name == "ab" ? 1 : 2 => 1
        a[1].name == "ab" ? 1 : 2 => 2
        a[a[0].v].name == "c" and a.last.name == "c" ? 1 : 2 => 1
        a[a.first.name == "ab" ? 1 : 0].name == "c" ? 3 : 4 => 3
        "#,
    );
}

/// Pieces that each say what they add up to with those before them.
const CHAIN: &str = "
meta: {id: t}
seq: [{id: n, type: u1}, {id: a, type: 'link(ARG)', repeat: expr, repeat-expr: n}, {id: x, size: '$'}]
types: {link: {params: [{id: before, type: u4}], seq: [{id: v, type: u1}], instances: {total: {value: before + v}, double: {value: total * 2}}}}
";

#[test]
fn the_element_before_is_known_while_an_array_is_read() {
    let of = |arg: &str, lines: &str| shows(&CHAIN.replace("ARG", arg), "04 01020304", lines);
    let before = "_index != 0 ? a[_index - 1].total : 0";
    of(
        before,
        "
        a.last.total => 10
        a.last.v => 4
        a[0].total => 1
        # Each depends on the one before: all are read again.
        a[2].total => 6
        a[n - 1].total + a[1].total => 13
        a[2].v => 3
        ",
    );
    // Nothing is read again to go from one to the next.
    let plan = lowered(&CHAIN.replace("ARG", before).replace('$', "a.last.total")).plan;
    assert!(!format!("{plan:?}").contains("At {"));
    // The first has none before it. `last` is the same one there, and the
    // size how many are before it.
    of("a[_index - 1].total", "1 => -");
    of(
        "_index != 0 ? a.last.total : 0",
        "a.last.total + a[1].total => 13",
    );
    of("a.size * 10", "a.last.total + a[1].total - 20 => 26");
    // The one before is kept from one round to the next whichever way each
    // round looks at it. The totals are 2, 4, 11 and 15.
    of(
        "(_index == 2 ? a[_index - 1].total : 0) + (_index > 0 ? a[_index - 1].total : 1)",
        "a[1].double => 8\na[2].double => 22\na[2].total => 11\na[3].total => 15",
    );
    // In rounds 0, 1 and 3 nothing is looked for in `b`, and what is known
    // of the element before and of the round stays: 2, 4, 16 and 20.
    let other = CHAIN.replace(
        "{id: n, type: u1}",
        "{id: b, type: u1, repeat: expr, repeat-expr: 3}",
    );
    let both = "(_index == 2 ? a[_index - 1].total + b[_index] : 0) + (_index > 0 ? a[_index - 1].total : 1)";
    shows(
        &other
            .replace("ARG", both)
            .replace("repeat-expr: n", "repeat-expr: 4"),
        "090905 01020304",
        "a[1].double => 8\na[2].double => 32\na[3].double => 40",
    );
    // The round is named only from the third element on.
    let late = other
        .replace("ARG", "_io.pos > 4 ? b[_index] : 0")
        .replace("repeat-expr: n", "repeat-expr: 3");
    shows(&late, "010203 000000", "a.last.total => 3\na[2].total => 3");
    // Numbers know the one before them too: each says how long the next is.
    shows(
        "
meta: {id: t, endian: le}
seq: [{id: a, type: {switch-on: '_index == 0 ? 1 : a[_index - 1]', cases: {1: u1, 2: u2}}, repeat: expr, repeat-expr: 4}, {id: x, size: '$'}]
",
        "02 0100 02 0700",
        "a[0] => 2\na[1] => 1\na[2] => 2\na[3] => 7\na.last => 7",
);
}

#[test]
fn an_array_may_be_named_while_it_is_read() {
    // The one just read is an element by then, and the next one is not.
    held(
        "{meta: {id: t}, seq: [{id: a, type: u1, repeat: until, repeat-until: '$'}, {id: x, size: a.size}]}",
        "
        _index > 0 and a[_index - 1] == _ => 01020203 => 3
        a.size == a[0] => 03010101 => 3
        a.last == 7 => 030701 => 2
        a[_index] == 7 => 0307 => 2
        a[_index + 1] == 7 => 0307 => no match
        ",
        shown,
    );
    // It may have an array itself.
    held(
        "
meta: {id: t}
seq: [{id: a, type: row, repeat: until, repeat-until: '_.cells[_.n - 1] == 8 or _.cells.last == 9'}, {id: x, size: a.size}]
types: {row: {seq: [{id: n, type: u1}, {id: cells, type: u1, repeat: expr, repeat-expr: n}]}}
",
        "02 0801 01 08 01 01 => 2\n02 0801 01 02 01 09 => 3",
 shown);
}

#[test]
fn an_element_takes_what_its_structure_gives_when_it_is_read_again() {
    // What an element is given depends on a field, on its place and on
    // another array: 20 + b + v + 2 + size.
    shows(
        "
meta: {id: t}
seq:
  - {id: n, type: u1}
  - {id: b, type: u1, repeat: expr, repeat-expr: 3}
  - {id: a, type: 'part(n, b[_index])', size: 'b[_index] + _index', repeat: expr, repeat-expr: 3}
  - {id: x, size: '$'}
types:
  part:
    params: [{id: p, type: u1}, {id: q, type: u1}]
    seq: [{id: v, type: u1}]
    instances: {sum: {value: p * 10 + q + v + _parent.n + _io.size}}
",
        "02 010201 05 060000 070000",
        "a[0].sum => 29\na[1].sum => 33\na[2].sum => 33",
    );
    // It knows its own stream.
    shows(
        "
meta: {id: t}
seq: [{id: first, size: 2}, {id: header, type: header, size: 4}, {id: x, size: '$'}]
types:
  header: {seq: [{id: k, type: u1}, {id: a, type: piece, repeat: eos}]}
  piece: {seq: [{id: v, type: u1}], instances: {whole: {value: _io.size * 10 + v}}}
",
        "'ab' 01 050607",
        "header.a[header.k].whole => 46\nheader.a[1].whole => 46",
    );
}

#[test]
fn an_array_is_reached_from_another_structure() {
    let source = "
meta: {id: t, endian: le}
seq: [{id: header, type: header}, {id: body, type: body(1)}]
types:
  header: {enums: {kinds: {3: three}}, seq: [{id: k, type: u1}, {id: a, type: ELEMENT, repeat: expr, repeat-expr: 2}], types: {unit: {seq: [{id: u, type: u2}]}}}
  body: {params: [{id: at, type: u1}], seq: [{id: x, size: '$', repeat: expr, repeat-expr: 2}]}
  piece: {seq: [{id: len, type: u1}, {id: data, size: len}, {id: v, type: u1}]}
  given:
    params: [{id: p, type: u1}, {id: i, type: u1}]
    seq: [{id: len, type: u1}, {id: data, size: len}]
    instances: {v: {value: p + i * _parent.k + len}}
";
    let lines = "
        _parent.header.a[_index] => 5,2,3
        _root.header.a[_index] => 5,2,3
        _root.header.a[at] => 6,3,3
        _root.header.a[0] => 4,2,2
        _root.header.a.first => 4,2,2
        _root.header.a.last => 6,3,3
        _root.header.a[at - _index] => 5,3,2
        _root.header.a[_index + 1] => -
        _root.header.a[2] => -
        ";
    shows(&source.replace("ELEMENT", "u2"), "05 0200 0300", lines);
    let pieces = source.replace("ELEMENT", "piece");
    let input = "05 01'a'02 02'ab'03";
    shows(&pieces, input, &lines.replace(" =>", ".v =>"));
    shows(&pieces, input, "_root.header.a.size => 4,2,2");
    // An element that takes something from the structure that holds it. An
    // enum, a size and a type have the names they have there.
    let value = "_root.header.a[_index].v";
    let given = source.replace("ELEMENT", "'given(k, _index)'");
    shows(&given, "05 01'a' 00", &format!("{value} => 16,6,10"));
    let own = source.replace("ELEMENT", "'given(kinds::three, k._sizeof + sizeof<unit>)'");
    shows(&own, "01 01'a' 00", &format!("{value} => 13,7,6"));
}

#[test]
fn an_array_is_reached_from_the_structure_around_the_one_that_has_it() {
    shows(
        "
meta: {id: t}
seq: [{id: header, type: header, size: 8}, {id: x, size: '$'}]
types:
  header:
    seq: [{id: k, type: u1}, {id: a, type: piece, repeat: eos}]
    instances: {two: {value: a}, second: {value: 'a[1]'}}
  piece: {seq: [{id: len, type: u1}, {id: data, size: len}, {id: v, type: u1}, {id: left, size: 0, if: _io.size == 0}]}
",
        "02 01'a'05 02'bc'07",
        "
        header.a[0].v => 5
        header.a[header.k - 1].v => 7
        header.a.last.v => 7
        header.a.size => 2
        header.two[1].v => 7
        header.two[header.k - 1].v => 7
        header.second.v => 7
        header.a[2].v => -
        header.a[header.k].v => -
        ",
);
    // A value that needs an element that is not there fails only when it
    // is used, and so when it is handed down.
    let source = "
meta: {id: t}
seq: [{id: header, type: header}, {id: x, $}]
types:
  header:
    seq: [{id: n, type: u1}, {id: a, type: u1, repeat: expr, repeat-expr: n}]
    instances: {third: {value: 'a[2] + 1'}, next: {value: third + 1}, last: {value: a.last}, safe: {value: 'n > 2 ? a[2] : 9'}}
  below: {params: [{id: which, type: u1}], seq: [{id: y, size: 'which == 1 ? _parent.header.third : 1'}]}
";
    shows(
        source,
        "00 | 01 05 | 03 050607",
        "
        size: header.third => - - 8
        size: header.next => - - 9
        size: header.last => - 5 7
        size: header.safe => 9 9 7
        size: 'header.n > 2 ? header.third : 4' => 4 4 8
        size: 'header.n > 2 ? header.a[2] : 4' => 4 4 7
        size: 'header.n > 2 and header.next == 9 ? 4 : 5' => 5 5 4
        type: below(0) => 1 1 1
        type: below(1) => - - 8
        ",
    );
    // Each type of a choice is handed a value.
    shows(
        "
meta: {id: t, endian: le}
seq: [{id: n, type: u1}, {id: a, type: u2, repeat: expr, repeat-expr: n}, {id: which, type: u1}, {id: x, type: {switch-on: which, cases: {1: one, 2: two}}}]
instances: {third: {value: 'a[$]'}}
types: {one: {seq: [{id: y, size: _parent.third}]}, two: {seq: [{id: y, size: _parent.third + 1}]}}
",
        "03 050006000700 01 | 03 050006000700 02",
        "2 => 7 8",
);
}

#[test]
fn an_array_may_be_in_an_element_of_another() {
    shows(
        "
meta: {id: t}
seq: [{id: n, type: u1}, {id: m, type: u1}, {id: rows, type: row, repeat: expr, repeat-expr: 3}, {id: x, size: '$'}]
types:
  row:
    seq: [{id: n, type: u1}, {id: cells, type: u1, repeat: expr, repeat-expr: n}]
    instances: {third: {value: 'cells[2]'}}
",
        "0000 0104 03050607 020809 | 0001 0104 03050607 020809 | 0102 0104 03050607 020809 | 0201 0104 03050607 020809 | 0300 0104 03050607 020809",
        "
        rows[n].cells[m] => 4 - 7 9 -
        rows[1].cells[2] => 7 7 7 7 7
        rows[rows[0].n].cells[1] => 6 6 6 6 6
        rows[2].cells.last => 9 9 9 9 9
        rows.last.cells[0] => 8 8 8 8 8
        rows[n].cells.size => 1 1 3 2 -
        rows[n].third => - - 7 - -
        rows[2].n > 2 ? rows[2].third : 1 => 1 1 1 1 1
        ",
);
}

#[test]
fn a_number_that_is_not_looked_for_is_0() {
    // The slot of an element held 7 for the field before.
    let pieces = PIECES.replace("{id: x,", "{id: y, size: 'a[0].v'}, {id: x,");
    let pieces = pieces.replace(
        "{id: v, type: u1}]}",
        "{id: v, type: u1}], instances: {big: {value: v > 5}}}",
    );
    shows(&pieces, "01 0007", "(n < 3 or a[2].big).to_i => 1");
    // The same for a value that a structure gives back.
    shows(
        "
meta: {id: t}
seq: [{id: header, type: header}, {id: x, size: $}]
types:
  header:
    seq: [{id: n, type: u1}, {id: a, type: piece, repeat: expr, repeat-expr: n}, {id: y, size: 'a[n - 1].v'}]
    instances: {big: {value: 'a[2].big'}}
  piece: {seq: [{id: v, type: u1}], instances: {big: {value: v > 5}}}
",
        "01 07",
        "(header.n < 3 or header.big).to_i => 1",
);
}

#[test]
fn slots_are_used_again_from_one_field_to_the_next() {
    let more = numbered(0..20, "", "{id: 'f#', size: 'a[# % n]'}, ");
    let source = only_read()
        .replace("{id: x,", &format!("{more}{{id: x,"))
        .replace('$', "a[1]");
    let found = lowered(&source);
    assert_eq!(found.plan.rules[0].slots, 3);
    assert_eq!(shown(&found, b"\x02\x01\0\x02\0"), "2");
    // And from one instance to the next.
    let more = numbered(0..20, "", "i#: {pos: 'a[n] + a[n + 1]', size: 1}, ");
    let source = NUMBERS
        .replace("{maybe:", &format!("{{{more}maybe:"))
        .replace('$', "1");
    assert_eq!(lowered(&source).unread, [""; 0]);
    // But not the slot of a number that lasts: here how many `a` has.
    shows(
        "
meta: {id: t}
seq: [{id: b, type: u1, repeat: expr, repeat-expr: 2}, {id: a, type: u1, repeat: expr, repeat-expr: 'b[0]'}, {id: x, size: '$'}]
",
        "0301 000000",
        "b[1] * 10 + a.size => 13",
);
}

#[test]
fn an_element_handed_from_above_is_refused_where_it_cannot_be_said() {
    // An index that divides, in a value that may not be used, is lowered:
    // what a zero divisor does there is in `handed.rs`. The order in which
    // a structure was read is not known after it.
    refuses(
        "
meta: {id: t}
seq: [{id: header, type: header, size: 4}, {id: other, type: other, size: 4}, {id: x, size: $}]
types:
  header: {seq: [{id: n, type: u1}, {id: a, type: u1, repeat: eos}], instances: {third: {value: 'a[6 / n]'}}}
  other:
    meta: {endian: {switch-on: n, cases: {1: le, _: be}}}
    seq: [{id: a, type: u2, repeat: expr, repeat-expr: 2}, {id: b, size: 'a[0]'}]
    instances: {n: {value: 1}, first: {value: 'a[0]'}}
",
        "
        header.third => lowered
        other.first => t::other/a: type/number with no byte order
        ",
    );
    // Two types above: which one it is depends on the caller. One that is
    // always the same is handed by each.
    let source = "
meta: {id: t, endian: le}
seq: [{id: one, type: one}, {id: two, type: two}]
types:
  one: {seq: [{id: a, type: u1, repeat: expr, repeat-expr: 2}, {id: y, type: shared}]}
  two: {seq: [{id: a, type: u2, repeat: expr, repeat-expr: 2}, {id: y, type: shared}]}
  shared: {seq: [{id: x, size: '_parent.a[$]', repeat: expr, repeat-expr: 2}]}
";
    refuses(source, "_index => t::shared/x: expr/element of an array");
    shows(source, "0102 'abcd' 0300 0100 'ab'", "1 => 4,2,2,2,1,1");
}

#[test]
fn a_repetition_of_many_elements_ends() {
    // Each of 400 sizes is found by reading again those before it, which
    // have several sizes: some 80 000 elements, and no more.
    let source = PIECES.replace(
        "{id: x, size: '$'}",
        "{id: b, size: 'a[_index].v', repeat: expr, repeat-expr: n}",
    );
    let source = source.replace("{id: n, type: u1}", "{id: n, type: u2le}");
    let mut input = 400u16.to_le_bytes().to_vec();
    input.extend(b"\x00\x01\x01a\x02".repeat(200));
    input.extend([0; 601]);
    let (answer, work) = plan::run_counted(&lowered(&source).plan, &input);
    assert_eq!(answer.unwrap().expect("a match").end, input.len());
    assert!(work.ops < 80_200 * 12, "{work:?}");
}

#[test]
fn what_an_array_cannot_be_asked_yet_is_refused_by_name() {
    let source = "
meta: {id: t, endian: le}
seq:
  - {id: n, type: u1}
  - {id: raw, size: 4}
  - {id: text, type: str, size: 4, encoding: ASCII}
  - {id: a, type: u1, repeat: expr, repeat-expr: 2}
  - {id: pieces, type: piece, repeat: expr, repeat-expr: 2}
  - {id: either, type: {switch-on: n, cases: {1: piece, 2: u1}}, repeat: expr, repeat-expr: 2}
  - {id: strings, type: strz, encoding: ASCII, repeat: expr, repeat-expr: 2}
  - {id: reals, type: f4, repeat: expr, repeat-expr: 2}
  - {id: x, size: '$'}
  - {id: rest, type: u1, repeat: eos}
instances: {far: {pos: 0, type: u1, repeat: expr, repeat-expr: 2}}
types:
  piece: {seq: [{id: v, type: u1}]}
  given: {params: [{id: p, type: 'piece[]'}], seq: [{id: y, size: 'p[0].v'}]}
";
    refuses(
        source,
        r#"
        strings.min => t/x: expr/array: min of strings
        reals.max => t/x: expr/a float where an integer is wanted
        a.length => t/x: expr/array: length
        a => t/x: expr/an array as a value
        a[0].foo => t/x: expr/method: foo
        a[raw] => t/x: expr/bytes as a value
        pieces[0] => t/x: expr/a structure as a value
        pieces.last => t/x: expr/a structure as a value
        pieces[0].nope => t::piece: expr/name not found
        either[0].v => t/x: expr/field of a choice of types
        strings[0] => t/x: expr/element that is a string
        strings[n] => t/x: expr/element that is a string
        reals.last => t/x: expr/a float where an integer is wanted
        text[0] => t/x: expr/element of a string
        n[0] => t/x: expr/element of an array
        far.sum => t/x: expr/array: sum
        pieces[0].as<t>.n => t/x: expr/cast to a type that is never read there
        raw.as<piece>[0].v => t/x: expr/cast to a type that is never read there
        a[0] == "a" ? 1 : 2 => t/x: expr/a number compared with a string
        pieces[0] == "a" ? 1 : 2 => t/x: expr/a structure compared with a string
        rest[0] => t/x: expr/field that is not read yet
        rest.size => t/x: expr/field that is not read yet
        x.size => t/x: expr/field that is not read yet
        "#,
    );
    // So many numbers kept at most, those read again included.
    let kept = refused(&source.replace('$', &numbered(0..MAX_KEPT, " + ", "a[#]")));
    assert_eq!(kept, ["t: type/more than 32 values kept"]);
    refuses(
        "{meta: {id: t}, seq: [{id: n, type: given(1)}], types: {given: {params: [{id: p, type: u1}], seq: [{id: y, size: '$'}]}}}",
        "p[0] => t::given/y: expr/element of a parameter",
    );
}

#[test]
fn arrays_that_take_from_one_another_do_not_grow_without_end() {
    // Each element takes two of the array before: read again all the way,
    // the last would read two to the power of forty.
    let link = "{id: a#, type: 'link(a#-[0].total + a#-[1].total)', repeat: eos}";
    let first = "{id: n, type: u1}, {id: a, type: 'link(ARG)', repeat: expr, repeat-expr: n}";
    let source = CHAIN.replace(
        first,
        &format!(
            "{{id: a0, type: link(0), repeat: eos}}, {}",
            numbered(1..40, ", ", link)
        ),
    );
    let found = refused(&source.replace('$', "a39[0].total"));
    // Each array that would read too many is told, and the numbers that
    // they are found with are too many as well.
    let again = "expr/more than 32 elements read again for one";
    let kept = "type/more than 32 values kept";
    assert!(found.iter().any(|one| one.ends_with(again)), "{found:?}");
    let told = |one: &String| one.ends_with(again) || one.ends_with(kept);
    assert!(found.iter().all(told), "{found:?}");
}

#[test]
fn an_array_may_be_an_instance_read_at_a_position() {
    let source = "
meta: {id: t}
seq: [{id: at, type: u1}, {id: below, type: below}, {id: x, $}]
instances:
  a: {pos: at, type: u1, repeat: expr, repeat-expr: 3}
  p: {pos: 'a[0]', type: 'link(_index != 0 ? p[_index - 1].total : 0)', repeat: until, repeat-until: _.v == 9}
  s: {pos: a.last, size: 8, type: piece, repeat: expr, repeat-expr: 1}
  w: {pos: a.last, type: piece, repeat: expr, repeat-expr: 'a[1]'}
  over: {value: '_io.pos > 0 ? 2 : 1'}
types:
  link: {params: [{id: before, type: u4}], seq: [{id: v, type: u1}], instances: {total: {value: before + v}}}
  piece: {seq: [{id: len, type: u1}, {id: data, size: len}, {id: v, type: u1}], instances: {whole: {value: _io.size}}}
  below: {seq: [{id: y, size: 0}], instances: {some: {value: '_parent.w[_parent.at - 39].v + _root.a.size'}}}
  other: {seq: [{id: one, size: '_root.w[_root.at - 39].v'}, {id: two, size: '_parent.p[_parent.at - 39].total'}, {id: three, size: '_root.p[0].total'}]}
";
    let input = "28 00*39 2b022e 010409 02'ab'07 000b";
    shows(
        source,
        input,
        "
        size: 'a[1]' => 2
        size: 'a[at - 38] - 40' => 6
        size: a.size + p.size * 4 => 15
        size: p.last.total => 14
        size: 'p[at - 39].total' => 5
        size: 'p[1].total' => 5
        size: 'w[0].v' => 7
        size: 'w[at - 39].v' => 11
        size: w.last.v => 11
        size: 's[0].v + s[0].whole' => 15
        size: 'w[1].whole - 360' => 12
        size: 'a[3]' => -
        size: 'w[at - 38].v' => -
        size: 'at == 40 ? 3 : a[3]' => 3
        size: 'a[over - 1]' => 2
        # From another structure, above and before: 11, 5 and 1.
        type: other => 17
        ",
    );
    // The array is read once, where it is, and an element is recorded once.
    let plan = lowered(&source.replace('$', "size: 'a[at - 39]'")).plan;
    let found = spans(&plan, &trame_testing::tables::bytes(input));
    for once in ["t/a 40..43,", "t/a 41..42,", "t/w 46..52,"] {
        assert_eq!(found.matches(once).count(), 1, "{once} {found}");
    }
    // One that is in an instance that nothing else names.
    shows(
        "
meta: {id: t}
seq: [{id: n, type: u1}, {id: x, size: '$'}]
instances: {far: {pos: 4, type: list}}
types: {list: {seq: [{id: a, type: u1, repeat: expr, repeat-expr: 3}]}}
",
        "02 000000 050607",
        "far.a[n] => 7\nfar.a[1] => 6\nfar.a.size => 3",
    );
}

#[test]
fn an_array_may_be_read_in_the_stream_of_another_structure() {
    // The two streams do not start at the same place. The box holds two
    // pieces, (1, a, 2) and (0, 3), and the user says 1: v is 3, the box is
    // 6 long, and the second piece ends it.
    shows(
        "
meta: {id: t}
seq: [{id: first, type: u1}, {id: box, type: box, size: 6}, {id: user, type: user}, {id: x, size: '$'}]
types:
  box: {seq: [{id: k, type: u1}, {id: data, size-eos: true}]}
  user:
    seq: [{id: len, type: u1}]
    instances:
      a: {io: _parent.box._io, pos: 1, type: piece, repeat: expr, repeat-expr: 2}
      n: {io: _parent.box._io, pos: 1, type: u1, repeat: eos}
      second: {value: 'a[len].v * 10 + a[len].whole'}
  piece:
    seq: [{id: len, type: u1}, {id: data, size: len}, {id: v, type: u1}, {size: 0, if: whole < 0}]
    # Asked for by the piece itself: `a` leaves its stream where it was.
    instances: {whole: {value: _io.size + _io.pos}}
",
        "ff 02 01'a'02 0003 01",
        "
        user.a[user.len].v => 3
        user.a[user.len].whole => 12
        user.a[0].whole => 10
        user.second => 42
        user.a.last.v => 3
        user.n[user.len + 1] => 2
        user.n.size => 5
        user.a.size => 2
        ",
);
}

#[test]
fn an_element_of_an_instance_is_the_same_field_when_it_is_read_again() {
    // What it takes is worked out where it is, not where it is asked for.
    let source = "
meta: {id: t}
seq: [{id: n, type: u1}, {id: x, size: 'a[n].sum'}]
instances: {other: {pos: 1, type: u1}, here: {value: _io.pos}, a: {pos: 4, type: with(here), repeat: expr, repeat-expr: 1}}
types: {with: {params: [{id: p, type: u4}], seq: [{id: v, type: u1}], instances: {sum: {value: p * 10 + v}}}}
";
    let found = lowered(source);
    assert_eq!(shown(&found, b"\0\0\0\0\x05"), "45");
    let of_a = found.fields.iter().filter(|field| field.name == "a");
    let instances: Vec<_> = of_a.map(|field| field.instance).collect();
    assert!(
        !instances.is_empty() && instances.iter().all(|one| *one == Some(2)),
        "{instances:?}"
    );
}

#[test]
fn an_element_that_would_be_read_again_inside_itself_is_written_down() {
    // Read again, each element would read again all those before it, which
    // would each read again those before them.
    let endless = "
meta: {id: t}
seq: [{id: a, type: part(_index), repeat: eos}]
types:
  part: {params: [{id: i, type: s4}], seq: [{id: v, type: u1}, {id: w, size: 'i > 1 ? _parent.a[i - 2].v : 0'}]}
";
    let found = spans(&lowered(endless).plan, b"\x01\x02\0a\x01bc");
    let sizes: Vec<&str> = found
        .split(", ")
        .filter(|one| one.starts_with("t::part/w"))
        .collect();
    assert_eq!(
        sizes,
        [
            "t::part/w 1..1",
            "t::part/w 2..2",
            "t::part/w 3..4",
            "t::part/w 5..7"
        ]
    );
    // The same said where the array is.
    let direct = CHAIN.replace("ARG", "_index > 1 ? a[_index - 2].total : 0");
    shows(&direct, "04 01020304", "a.last.total => 6");
    // An element that takes from what holds it, when that is itself in an
    // element that the rounds choose. One that takes nothing is read again.
    let source = "
meta: {id: t}
seq: [{id: rows, type: row, repeat: expr, repeat-expr: 2}, {id: x, size: 'rows[_index].cells[_index].v', repeat: expr, repeat-expr: 2}]
types:
  row: {seq: [{id: k, type: u1}, {id: cells, type: $, repeat: expr, repeat-expr: 2}]}
  taking: {params: [{id: p, type: u1}], seq: [{id: v, type: u1}]}
  nothing: {seq: [{id: v, type: u1}]}
";
    shows(
        source,
        "09 0102 09 0304",
        "taking(k) => 5,1,4\nnothing => 5,1,4",
    );
}
