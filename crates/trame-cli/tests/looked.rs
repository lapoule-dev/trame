//! What is not so in a file, found by what is made ready of its description
//! and by the evaluator: the same, whatever the file is. The descriptions of
//! `constructs` are held to it too.

use std::cell::Cell;

use trame_cli::{Engine, Parser};
use trame_core::model::Library;
use trame_core::plan::{Functions, Parsed};
use trame_core::write::Writer;
use trame_ksy::import::import;
use trame_testing::descriptions::{description, file};
use trame_testing::drawn::drawn;
use trame_testing::looked::{Looked, alike};
use trame_testing::lowering::{libraries, library};
use trame_testing::tables::{bytes, table};
use trame_testing::tag;
use trame_testing::threads::on_an_ordinary_stack;

#[tag(drawn)]
#[test]
fn what_is_not_so_is_found_as_the_evaluator_finds_it() {
    let all = Cell::new(Looked::default());
    drawn(1000, 900, |choices| {
        let input = file(choices, 40);
        let source = description(choices);
        let Ok(library) = import(&source).map(Library::alone) else {
            return;
        };
        let Ok(parser) = Parser::new(&library, Engine::Reference) else {
            return;
        };
        let mut looked = all.get();
        alike(&parser, &library, &Functions::new(), &input, &mut looked);
        all.set(looked);
    });
    let all = all.get();
    // Enough of them are read, and enough is not so.
    assert!(all.files > 4000 && all.wrong > 300, "{all:?}");
    // The evaluator is asked of few.
    assert!(all.asked * 4 < all.fields, "{all:?}");
}

/// Of how many fields of a file the evaluator is asked, and how many there
/// are of which something may be said.
fn asked_of(rest: &str, input: &[u8], look: impl Fn(&Writer, &Writer, &Parsed)) -> (usize, usize) {
    let library = library(&format!(
        "{{meta: {{id: t, endian: be, encoding: ASCII}}, {rest}}}"
    ));
    let parser = Parser::new(&library, Engine::Reference).unwrap();
    let parsed = parser.fields(input).unwrap().expect("a file of these");
    let writer = Writer::new(&library, parser.lowered(), Vec::new());
    let other = writer.clone().by_evaluator();
    look(&writer, &other, &parsed);
    let of = |writer: &Writer| writer.asked_again(input, &parsed);
    (of(&writer), of(&other))
}

/// The same. What is not so is the same without what is made ready of the
/// description.
fn asked(rest: &str, input: &[u8]) -> (usize, usize) {
    asked_of(rest, input, |writer, other, parsed| {
        let of = |writer: &Writer| writer.not_so(input, parsed);
        assert_eq!(of(writer), of(other));
    })
}

/// The root and the parent of a structure are of its own description, whatever
/// names the one that reads it has.
#[test]
fn what_is_not_so_is_the_same_in_a_structure_of_another_description() {
    let source = "{meta: {id: t}, seq: [{id: k, type: u1}, {id: h, type: o}, {id: b, size: h.k}]}";
    let other = "{meta: {id: o}, seq: [{id: k, type: u1}, {id: a, size: _root.k}, {id: c, type: c}], \
        types: {c: {seq: [{id: d, size: _parent.k + _root.k}]}}}";
    let library = libraries(&[source, other], &[&[1], &[]]);
    let parser = Parser::new(&library, Engine::Reference).unwrap();
    let mut looked = Looked::default();
    let input = b"\x01\x02abcdefgh";
    let none = &Functions::default();
    alike(&parser, &library, none, input, &mut looked);
    assert!(looked.wrong > 0 && looked.asked == 0, "{looked:?}");
}

#[test]
fn the_evaluator_is_asked_of_what_is_not_worked_out_without_it() {
    let lines = "
        # What is said in whole numbers, truths, enums and places.
        seq: [{id: n, type: u1}, {id: a, size: n * 2 + 1}, {id: b, size: a.size - n}] => 01 '01234' => 0 of 3
        seq: [{id: n, type: u1}, {id: a, type: u1, repeat: expr, repeat-expr: n}] => 02 0304 => 0 of 2
        seq: [{id: a, type: u1, repeat: until, repeat-until: _ == 0}] => 02 03 00 => 0 of 1
        seq: [{id: n, type: u1}, {id: a, type: u1, if: n > 3}, {id: b, type: u1, if: n < 3}] => 02 03 => 0 of 2
        seq: [{id: k, type: u1, enum: e}, {id: a, size: 'k == e::one ? 2 : 0'}], enums: {e: {1: one}} => 01 'ab' => 0 of 2
        seq: [{id: n, type: u1}], instances: {m: {value: n + 1}, a: {pos: m, size: _io.size - m}} => 01 00 'xy' => 0 of 2
        seq: [{id: b, type: b1}, {id: c, type: b7}, {id: a, size: c, if: b}] => 82 'ab' => 0 of 3
        seq: [{id: a, type: t(2), repeat: expr, repeat-expr: 2}], types: {t: {params: [{id: n, type: u1}], seq: [{id: x, size: n}]}} => 'ab' 'cd' => 0 of 5
        # Where the stream of the structure stands: before a field, after an element.
        seq: [{id: n, type: u1}, {id: a, size: _io.pos}, {id: b, size: _io.size - _io.pos}] => 01 'a' 'bcd' => 0 of 3
        seq: [{id: n, type: u1}, {id: a, type: u2, repeat: until, repeat-until: _io.eof}] => 01 0203 0405 => 0 of 2
        seq: [{id: a, type: t, repeat: until, repeat-until: _io.pos >= 4}, {id: b, size: 1}], types: {t: {seq: [{id: n, type: u1}, {id: x, size: n}]}} => 01 'a' 01 'b' 'c' => 0 of 8
        seq: [{id: a, type: t(_io.pos), repeat: eos}], types: {t: {params: [{id: n, type: u1}], seq: [{id: x, size: n + 1}]}} => 'a' 'bc' 'defg' => 0 of 7
        seq: [{id: n, type: b8}, {id: a, size: _io.pos}] => 01 'a' => 0 of 2
        # What is not: where another stream stands, or one after bits, a text, a float.
        seq: [{id: n, type: u1}, {id: a, type: t, size: 2}], types: {t: {seq: [{id: x, size: _parent._io.pos - 1}]}} => 01 'ab' => 1 of 3
        seq: [{id: n, type: u1}, {id: a, type: t, size: 2}], types: {t: {seq: [{id: x, size: '_parent._io.pos > 0 ? 2 : 1'}]}} => 01 'ab' => 1 of 3
        seq: [{id: a, type: b4}, {id: b, type: b4, if: _io.pos < 9}] => 12 => 1 of 2
        seq: [{id: a, type: b4}, {id: b, type: t, if: _io.pos < 9}], types: {t: {seq: [{id: n, type: b4}]}} => 12 => 1 of 3
        seq: [{id: a, type: t, repeat: until, repeat-until: _io.eof}], types: {t: {seq: [{id: n, type: b8}]}} => 01 02 => 1 of 5
        seq: [{id: a, type: t, repeat: until, repeat-until: _io.pos > 0}], types: {t: {seq: [{id: x, size: i}], instances: {i: {type: u1}}}} => 01 'a' => 1 of 4
        # A list that is being read.
        seq: [{id: a, type: t, repeat: expr, repeat-expr: 2}], types: {t: {seq: [{id: x, size: '_parent.a.size < 9 ? 1 : 2'}]}} => 'ab' => 2 of 5
        seq: [{id: a, type: strz, repeat: until, repeat-until: _io.eof}] => 'a' 00 'b' 00 => 1 of 3
        seq: [{id: n, type: str, size: 1}, {id: a, size: n.to_i}, {id: b, size: 1}] => '2' 'ab' 'c' => 1 of 3
        seq: [{id: n, type: f4}, {id: a, size: n.to_i}] => 40000000 'ab' => 1 of 2
    ";
    table(lines, |cells| {
        let [rest, input] = cells else {
            panic!("so many cells: {cells:?}");
        };
        let (asked, all) = asked(rest, &bytes(input));
        format!("{asked} of {all}")
    });
}

/// What a structure is given may be what the one around it was given, and so
/// on, as deep as the file has them.
#[test]
fn what_nests_too_deep_is_left_to_the_evaluator() {
    let rest = "seq: [{id: a, type: t(2)}], types: {t: {params: [{id: n, type: u1}], \
        seq: [{id: k, type: u1}, {id: next, type: t(n + 1 - 1), if: k != 0}, \
        {id: x, size: n, if: k == 0}]}}";
    // The size of the last is one part of an expression, as what the first is
    // given, and what each other is given is three.
    let asked = |deep: usize| {
        let input = [&vec![1; deep - 1][..], b"\0ab"].concat();
        on_an_ordinary_stack(|| asked(rest, &input).0)
    };
    assert_eq!([asked(43), asked(44), asked(60)], [0, 1, 1]);
}

#[test]
fn an_expression_that_nests_too_deep_is_left_to_the_evaluator() {
    let asked = |deep: usize| {
        let more = " + 1".repeat(deep - 1);
        let rest = format!(
            "seq: [{{id: n, type: u1}}, {{id: a, size: n{more} - {}}}]",
            deep - 1
        );
        on_an_ordinary_stack(|| asked(&rest, b"\x02ab").0)
    };
    assert_eq!([asked(31), asked(32), asked(60)], [0, 1, 1]);
}

/// What an element is worth is kept while there is room, and then again.
#[test]
fn as_many_elements_as_there_are_are_looked_at() {
    let rest = "seq: [{id: h, type: t}, {id: a, type: t, repeat: until, \
        repeat-until: _.n + p.n + h.n == 6}], types: {t: {seq: [{id: n, type: u1}]}}, \
        instances: {p: {value: h}}";
    let input = [&vec![1; 5000][..], b"\x04"].concat();
    assert_eq!(asked(rest, &input), (0, 10_003));
}

/// Going along a file has the steps that working out what it computes has.
/// None are left for what comes after the list.
#[test]
fn all_is_left_to_the_evaluator_when_it_takes_too_long() {
    // An element is named so many times, and each time is a step.
    let times = (0..13).fold("_".to_string(), |all, _| format!("({all} + {all})"));
    let all = 1 << 13;
    let rest = format!(
        "seq: [{{id: n, type: u1}}, {{id: a, type: u1, repeat: until, \
         repeat-until: {times} == {all}}}, {{id: b, size: n}}]"
    );
    let asked = |count: usize| {
        let input = [&vec![0; count][..], b"\x01"].concat();
        asked_of(&rest, &input, |_, _, _| ())
    };
    assert_eq!([asked(20), asked(400)], [(0, 3), (3, 3)]);
}
