//! What a function is handed of an element that is not the last one read, and
//! what is asked of an element that hands its own structures: the array is
//! written down as it is read, and nothing of it is read again. The data in
//! the tables is what the reader that Kaitai's compiler writes gives.

use trame_testing::tables::{bytes, table};

use super::handed_trees::{agreed, functions, parsers};

/// Holds what every engine reads: `part => bytes => data`, the part being
/// what stands for `$` in the description. `said` is what a function was
/// handed, in place of the bytes that it decodes.
#[track_caller]
fn hands(source: &str, lines: &str) {
    table(lines, |cells| match cells {
        [part, input] => {
            let parsers = parsers(&source.replace('$', part), &functions());
            let data = agreed(&parsers, &bytes(input));
            data.map_or("no match".into(), |data| data.replace("\\\"", "'"))
        }
        _ => panic!("so many cells: {cells:?}"),
    });
}

#[test]
fn a_structure_inside_any_element_is_handed() {
    hands(
        "
meta: {id: t, encoding: ASCII}
seq: [{id: n, type: u1}, {id: all, $}]
types:
  words: {seq: [{id: s, type: str, size-eos: true}]}
  sub: {seq: [{id: a, type: u1}]}
  el: {seq: [{id: h, type: sub}, {id: l, type: sub, repeat: expr, repeat-expr: h.a % 3}]}
  par: {params: [{id: of, type: struct}], seq: [{id: x, size: 1, type: words, process: 'said(of)'}]}
  two: {params: [{id: of, type: 'struct[]'}, {id: one, type: struct}], seq: [{id: x, size: 1, type: words, process: 'said(of, one)'}]}
",
        r#"
        # By a field, whichever element it is, with the lists inside them.
        type: el, repeat: expr, repeat-expr: 2}, {id: x, size: 1, type: words, process: 'said(all[0].h, all[n].h, all[0].l, all.first.l[1])'
            => 0102030405060708 =>
                {"n":1,"all":[{"h":{"a":2},"l":[{"a":3},{"a":4}]},{"h":{"a":5},"l":[{"a":6},{"a":7}]}],"x":{"s":"{'a':2} {'a':5} [{'a':3},{'a':4}] {'a':4}"}}
        # One that the first element has not, and one past the last.
        => 0101030405060708 => no match
        => 0202030405060708 => no match
        # In a type that is handed one.
        type: el, repeat: until, repeat-until: _.h.a == 1}, {id: x, type: 'par(all[n].h)'}, {id: y, type: 'two(all.first.l, all[1].l[0])'
            => 000203040405010908070605 =>
                {"n":0,"all":[{"h":{"a":2},"l":[{"a":3},{"a":4}]},{"h":{"a":4},"l":[{"a":5}]},{"h":{"a":1},"l":[{"a":9}]}],"x":{"x":{"s":"{'a':2}"}},"y":{"x":{"s":"[{'a':3},{'a':4}] {'a':5}"}}}
        # Of one type of a choice.
        type: {switch-on: _index % 2, cases: {0: el, 1: sub}}, repeat: expr, repeat-expr: 3}, {id: x, size: 1, type: words, process: 'said(all[0].as<el>.h, all[2].as<el>.l)'
            => 000105060708090a =>
                {"n":0,"all":[{"h":{"a":1},"l":[{"a":5}]},{"a":6},{"h":{"a":7},"l":[{"a":8}]}],"x":{"s":"{'a':1} [{'a':8}]"}}
        # Of an array that a condition may leave out.
        type: el, repeat: expr, repeat-expr: 2, if: n == 1}, {id: x, size: 1, type: words, process: 'said(all[0].h)', if: n < 2
            => 010303050607 =>
                {"n":1,"all":[{"h":{"a":3},"l":[]},{"h":{"a":3},"l":[]}],"x":{"s":"{'a':3}"}}
        => 020303050607 => {"n":2}
        => 000303050607 => no match
        "#,
    );
}

/// What it hands is what was read by then.
#[test]
fn an_element_hands_what_is_in_the_others_while_the_array_is_read() {
    hands(
        "
meta: {id: t, encoding: ASCII}
seq: [{id: all, type: el, repeat: eos}]
types:
  words: {seq: [{id: s, type: str, size-eos: true}]}
  sub: {seq: [{id: a, type: u1}]}
  el: {seq: [{id: h, type: sub}, {id: x, size: 1, type: words, if: _root.all.size > 0, process: 'said($)'}]}
",
        r#"
        _root.all[0].h, _root.all.last.h, h
            => 0708090405 =>
                {"all":[{"h":{"a":7}},{"h":{"a":8},"x":{"s":"{'a':7} {'a':7} {'a':8}"}},{"h":{"a":4},"x":{"s":"{'a':7} {'a':8} {'a':4}"}}]}
        # One that comes later is not there yet.
        _root.all[1].h => 0708090405 => no match
        "#,
    );
}

/// What an element that hands its own structures gives back is what it was
/// when it was read.
#[test]
fn what_hands_a_structure_is_asked_for_a_value() {
    hands(
        "
meta: {id: t, encoding: ASCII}
seq: [{id: all, type: el, repeat: expr, repeat-expr: 3}, {id: z, $}]
types:
  words: {seq: [{id: s, type: str, size-eos: true}]}
  sub: {seq: [{id: a, type: u1}]}
  el: {seq: [{id: h, type: sub}, {id: x, size: 1, type: words, process: said(h)}, {id: q, type: u1}]}
",
        r#"
        # A number beside it, and what the function gave.
        size: 'all[0].q'
            => 0102020405010708030a0b =>
                {"all":[{"h":{"a":1},"x":{"s":"{'a':1}"},"q":2},{"h":{"a":4},"x":{"s":"{'a':4}"},"q":1},{"h":{"a":7},"x":{"s":"{'a':7}"},"q":3}],"z":"0a0b"}
        size: 1, if: 'all[1].x.s.length > all[0].x.s.length and all[1].x.s.substring(5, 6).to_i == 4'
            => 0102022805010708030a0b =>
                {"all":[{"h":{"a":1},"x":{"s":"{'a':1}"},"q":2},{"h":{"a":40},"x":{"s":"{'a':40}"},"q":1},{"h":{"a":7},"x":{"s":"{'a':7}"},"q":3}],"z":"0a"}
        => 0102023205010708030a0b =>
            {"all":[{"h":{"a":1},"x":{"s":"{'a':1}"},"q":2},{"h":{"a":50},"x":{"s":"{'a':50}"},"q":1},{"h":{"a":7},"x":{"s":"{'a':7}"},"q":3}]}
        => 0102020405010708030a0b =>
            {"all":[{"h":{"a":1},"x":{"s":"{'a':1}"},"q":2},{"h":{"a":4},"x":{"s":"{'a':4}"},"q":1},{"h":{"a":7},"x":{"s":"{'a':7}"},"q":3}]}
        "#,
    );
}
