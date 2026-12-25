//! What is asked of an array as a whole, lowered to plans, and the plans
//! run on bytes by the reference engine. A number is shown as how many
//! bytes the field `x` takes.

use std::cell::Cell;

use trame_core::lower::Lowered;
use trame_core::model::Repeat;
use trame_core::plan;
use trame_testing::drawn::drawn;
use trame_testing::lowering::{
    data_of, held, holds, library, lowered, made, numbered, reads, refuses, rule, shows,
};
use trame_testing::tag;

/// A count, as many elements of a type, and a number.
const COUNTED: &str = "
meta: {id: t, endian: le}
seq: [{id: n, type: u1}, {id: a, type: TYPE, repeat: expr, repeat-expr: n}, {id: x, size: '$'}]
";

/// Whether a condition holds of such an array, which has these bytes.
#[track_caller]
fn of_array(ty: &str, lines: &str) {
    holds(
        &COUNTED
            .replace("TYPE", ty)
            .replace("{id: x, size: '$'}", "{id: same, size: 0, if: '$'}"),
        lines,
    );
}

#[tag(drawn)]
#[test]
fn an_array_of_integers_gives_its_least_and_its_greatest() {
    // However it is repeated: to a count that is read or written, to the
    // end of its stream, until an element that counts as well, and where an
    // instance reads it. Bits as well as bytes.
    let ways = [
        "{seq: [{id: a, type: u1, repeat: expr, repeat-expr: _parent.n}]}",
        "{seq: [{id: a, type: u1, repeat: eos}]}",
        "{seq: [{id: a, type: u1, repeat: until, repeat-until: _ == 0}]}",
        "{instances: {a: {pos: 0, type: u1, repeat: expr, repeat-expr: _parent.n}}}",
        "{seq: [{id: a, type: b4, repeat: eos}]}",
    ];
    let source = "
meta: {id: t, bit-endian: be}
seq: [{id: n, type: u1}, {id: box, size: n, type: box}, {id: least, size: box.a.min}, {id: most, size: box.a.max}]
types: {box: $}
";
    let plans = ways.map(|way| lowered(&source.replace('$', way)));
    let empty = Cell::new(0);
    drawn(400, 12, |c| {
        let way = c.below(ways.len());
        let mut elements: Vec<u8> = (0..c.below(6)).map(|_| 1 + c.below(9) as u8).collect();
        if way == 2 {
            elements.push(0);
        }
        let input = [&[elements.len() as u8][..], &elements].concat();
        let found = plan::run(&plans[way].plan, &[&input[..], &[7; 20]].concat()).unwrap();
        // Half a byte is 0 here, but where there is no byte.
        let least = elements
            .iter()
            .min()
            .map(|least| if way == 4 { 0 } else { *least });
        let expected = least
            .zip(elements.iter().max())
            .map(|(least, most)| input.len() + usize::from(least + *most));
        assert_eq!(found.map(|found| found.end), expected, "{way} {elements:?}");
        empty.set(empty.get() + usize::from(expected.is_none()));
    });
    assert!(empty.get() > 20, "{empty:?}");
}

#[test]
fn the_least_and_the_greatest_are_of_numbers_as_they_are_read() {
    // Of a sign, and of more bytes than one in either order.
    of_array(
        "s1",
        "
        a.min == -128 and a.max == 127 => 04 fd05807f => true
        a.min == -3 => 04 fd05807f => false
        # The first element is both, whatever its sign.
        a.max == -3 and a.min == -5 => 02 fdfb => true
        a.min == 3 => 02 0305 => true
        ",
    );
    of_array(
        "u2",
        "a.min == 0xff and a.max == 0x100 => 02 0001 ff00 => true",
    );
    of_array(
        "u2be",
        "a.min == 1 and a.max == 0xff00 => 02 0001 ff00 => true",
    );
    // Eight bytes without a sign are compared as the numbers they are. With
    // a sign, the same bytes are -1.
    of_array(
        "u8",
        "a.min == 1 and a.max == 0xffff_ffff_ffff_ffff => 02 ff*8 01 00*7 => true",
    );
    of_array(
        "s8",
        "a.max == 1 and a.min == -1 => 02 ff*8 01 00*7 => true",
    );
    // Three bits each: 0b101_001_11, 0b0_100_010_0, 0b00_000000.
    shows(
        &COUNTED.replace("TYPE", "b3be"),
        "01 a74400 | 02 a74400 | 03 a74400 | 05 a74400 | 06 a74400 | 00",
        "a.min => 5 1 1 1 0 -\na.max => 5 5 6 6 6 -",
    );
    let until = "{meta: {id: t, bit-endian: be}, seq: [{id: a, type: b4, repeat: until, repeat-until: _ == 0}, {id: x, size: '$'}]}";
    shows(until, "3a50 | 3a05 | 309a", "a.max => 10 10 3");
}

#[test]
fn an_array_with_no_element_has_neither() {
    // No match where it is looked for, and only there. An array that is
    // passed over has no element.
    let lines = "
        a.max => - 4 7
        a.min => - 4 3
        n == 0 ? 2 : a.max => 2 4 7
        n > 0 and a.min == 3 ? 1 : 0 => 0 0 1
        ";
    let source = COUNTED.replace("TYPE", "u1");
    shows(&source, "00 | 01 04 | 02 0307", lines);
    let passed = source.replace("repeat-expr: n", "repeat-expr: 2, if: n != 0");
    shows(&passed, "00 | 01 0404 | 02 0307", lines);
}

/// Bytes, or two bytes once a byte above 9 was read.
const WIDER: &str = "
meta: {id: t, endian: le}
seq: [{id: n, type: u1}, {id: a, repeat: expr, repeat-expr: n, type: {switch-on: 'FIRST a.max > 9 ? 1 : 0', cases: {0: u1, 1: u2}}}, {id: x, size: '$'}]
";

#[test]
fn while_an_array_is_read_they_are_those_of_the_elements_read_so_far() {
    // The element just read counts where the end is looked for, and in what
    // is checked of it: no element is less than one before.
    shows(
        "{meta: {id: t}, seq: [{id: a, type: u1, repeat: until, repeat-until: '$'}, {id: x, size: a.size}]}",
        "0506040709 | 0508040709 | 050505060708",
        "a.max - a.min >= 3 => 4 2 6",
    );
    let rising = COUNTED.replace("type: TYPE", "type: u1, valid: {min: a.max}");
    shows(&rising, "04 01020205 | 03 010302", "a.max => 5 -");
    // It does not count in how it is read itself. It is asked for by its
    // place: read again, it would not know what the greatest was then.
    shows(
        &WIDER.replace("FIRST", "_index == 0 ? 0 :"),
        "03 010203 | 03 010c0300 | 03 0c03001400 | 03 0902 05 | 03 0a0200 0500",
        "a.max => 3 12 20 9 10\na[2] => 3 3 20 5 5",
    );
    // Before the first element there is neither.
    shows(&WIDER.replace("FIRST", ""), "00 | 01 01", "n => 0 -");
}

#[test]
fn the_array_of_another_structure_is_asked_of_that_structure() {
    // Of the structure above, and of the first.
    shows(
        "
meta: {id: t}
seq: [{id: n, type: u1}, {id: a, type: u1, repeat: expr, repeat-expr: n}, {id: child, type: child}]
types: {child: {seq: [{id: x, size: '$'}]}}
",
        "03 040206 | 00",
        "_parent.a.min => 2 -\n_root.a.max => 6 -",
    );
    // Of a structure that a field holds, of an element of an array of
    // structures, and under another name.
    shows(
        "
meta: {id: t}
seq: [{id: pair, type: pair}, {id: pairs, type: pair, repeat: expr, repeat-expr: 2}, {id: x, size: '$'}]
instances: {second: {value: 'pairs[1].a'}}
types: {pair: {seq: [{id: a, type: u1, repeat: expr, repeat-expr: 2}]}}
",
        "0307 0908 0307 | 0904 0908 0602",
        "
        pair.a.max - pair.a.min => 4 5
        pairs[1].a.max => 7 6
        pairs.last.a.max => 7 6
        second.max => 7 6
        ",
    );
    // A structure that asks later than it is read, for an array that is
    // read after it: what the array is once it is read.
    reads(
        "
meta: {id: t}
seq: [{id: child, type: child}, {id: n, type: u1}, {id: a, type: u1, repeat: expr, repeat-expr: n}]
types: {child: {seq: [{id: v, type: u1}], instances: {body: {pos: 0, size: _parent.a.max}}}}
",
        r#"
        09 02 0103 ee => {"child":{"v":9,"body":"090201"},"n":2,"a":[1,3]}
        09 02 0403 ee => {"child":{"v":9,"body":"09020403"},"n":2,"a":[4,3]}
        "#,
    );
}

#[test]
fn what_an_array_as_a_whole_cannot_be_asked_yet_is_refused_by_name() {
    refuses(
        "
meta: {id: t, endian: le, encoding: ASCII}
seq: [{id: a, repeat: expr, repeat-expr: 2, $}, {id: later, type: u1, repeat: expr, repeat-expr: 2}]
types: {piece: {seq: [{id: v, type: u1}]}}
",
        r#"
        # The least of strings and of bytes is no number.
        type: strz}, {id: x, size: a.min => t/x: expr/array: min of strings
        type: strz}, {id: x, size: a.max => t/x: expr/array: max of strings
        size: 2}, {id: x, size: a.min => t/x: expr/array: min of bytes
        type: f4}, {id: x, size: a.max => t/x: expr/a float where an integer is wanted
        type: piece}, {id: x, size: a.min => t/x: expr/array: min of structures
        # What an array has no method for, nor its least.
        type: u1}, {id: x, size: a.sum => t/x: expr/array: sum
        type: u1}, {id: x, size: a.min.foo => t/x: expr/method: foo
        type: u1}, {id: x, size: 'a.max == "b" ? 1 : 0' => t/x: expr/a number compared with a string
        # An array that is read later has neither yet.
        type: u1}, {id: x, size: later.max => t/x: expr/field that is not read yet
        "#,
    );
    // As many as read: a round that fails may have read an element.
    let many = |ty: &str, value: &str| {
        let mut library = library(&COUNTED.replace("type: TYPE", ty).replace('$', value));
        library.roots[0].seq[1].repeat = Some(Repeat::Many { min: 0 });
        made(&library).expect_err("a refusal")
    };
    assert_eq!(
        many("type: u1", "a.max"),
        ["t/x: expr/array: max of as many as read"]
    );
    let element = ["t/x: expr/element that is bytes of as many as read"];
    assert_eq!(many("size: 1", "a[0] == [1] ? 2 : 1"), element);
}

/// The slots of every rule of a plan, and the operations of a run.
fn cost(source: &str, input: &[u8]) -> (usize, u64) {
    let plan = lowered(source).plan;
    let (answer, work) = plan::run_counted(&plan, &[input, &[0; 300]].concat());
    assert!(answer.unwrap().is_some());
    (plan.rules.iter().map(|rule| rule.slots).sum(), work.ops)
}

#[test]
fn the_least_and_the_greatest_cost_slots_and_no_reading() {
    let input = [vec![200], vec![7; 200]].concat();
    let source = COUNTED.replace("TYPE", "u1");
    let of = ["n", "a.last", "a.max", "a.max - a.min"]
        .map(|value| cost(&source.replace('$', value), &input));
    let [plain, last, greatest, both] = of;
    // The number of an element, which the last element asks for too, then
    // one for each, and one that counts the rounds. An operation for each
    // element and each of them, one that counts the round, and one where it
    // is asked for.
    assert_eq!(last.0, plain.0 + 1);
    assert_eq!(greatest, (last.0 + 2, last.1 + 2 * 200 + 1));
    assert_eq!(both, (greatest.0 + 1, greatest.1 + 200 + 1));
}

/// A number, two structures of one byte each, and instances that are
/// lists: of numbers, of strings, of structures, of floats, of nothing,
/// and lists seen as arrays of a type and as bytes.
const LISTS: &str = "
meta: {id: t, endian: le}
seq: [{id: n, type: u1}, {id: one, type: piece}, {id: two, type: piece}, {id: x, size: '$'}]
instances:
  list: {value: '[n, 7, 250]'}
  words: {value: '[\"aB\", \"Cd\"]'}
  both: {value: '[one, two]'}
  reals: {value: '[1.5, 2.5, 0.5]'}
  none: {value: '[]'}
  seen: {value: '[n + 250, 7].as<u1[]>'}
  raw: {value: '[one.v, two.v].as<bytes>'}
types: {piece: {seq: [{id: v, type: u1}]}}
";

#[test]
fn a_list_that_an_expression_makes_is_asked_as_an_array() {
    shows(
        LISTS,
        "02 04 09",
        r#"
        # How many elements it has, whatever they are and whatever it is seen as.
        [n, 2, 1000].size => 3
        list.size => 3
        [].size => 0
        none.size => 0
        words.size => 2
        reals.size => 3
        both.size => 2
        [[1, 2], [3]].size => 2
        seen.size => 2
        raw.size => 2
        words.as<str[]>.size => 2
        both.as<piece[]>.size => 2
        [n, 3].as<s8[]>.size => 2
        list.size.to_i + 1 => 4
        # Its elements by their place, which may be read.
        list.first => 2
        list[0] => 2
        list[1] => 7
        list[2] => 250
        list.last => 250
        [n, 7, 250].last => 250
        list[n - 1] => 7
        list[n - 2] + list[n] => 252
        list.first.to_i => 2
        # A place that the list does not have is no match.
        list[3] => -
        list[-1] => -
        list[n + 1] => -
        none.first => -
        none.last => -
        [].first => -
        none[0] => -
        # What is asked of an element is asked of what is written there.
        [[1, 2], [3, 300]][1].last => 300
        [[1, 2], [3, 300]].first.last => 2
        words[0].length + words.last.length => 4
        both[1].v => 9
        both.first.v => 4
        both.last.v => 9
        [one, two][0].v => 4
        both[0].as<piece>.v => 4
        both.as<piece[]>[1].v => 9
        both.as<struct[]>.last.as<piece>.v => 9
        words[1] == "Cd" ? 4 : 5 => 4
        words[0] == "Cd" ? 4 : 5 => 5
        words.first == "aB" ? 4 : 5 => 4
        words.last == "aB" ? 4 : 5 => 5
        words.last != "aB" ? 4 : 5 => 4
        words.as<str[]>[1] == "Cd" ? 4 : 5 => 4
        ["aB", "Cd"][0] == "aB" ? 4 : 5 => 4
        words[n - 1] == "Cd" ? 4 : 5 => 4
        words[n - 1] == "aB" ? 4 : 5 => 5
        # Its least and its greatest, of what is written and of what is read.
        words.min == "Cd" and words.max == "aB" ? 4 : 5 => 4
        [10, 1000, 5].min => 5
        [10, 1000, 5].max - 990 => 10
        [10, -25, 5].min + 30 => 5
        [10, -25, 5].max => 10
        [1000].max.to_i - 993 => 7
        [10, 25, 5].max => 25
        list.min => 2
        list.max => 250
        [n - 3, 1].max => 1
        [n - 3, 1].min + 3 => 2
        seen.max => 252
        none.min => -
        [].max => -
        n == 2 ? 3 : none.min => 3
        "#,
    );
    shows(
        LISTS,
        "01 04 06 | 01 06 04 | 04 01 06 | 04 06 01 | 06 01 04 | 06 04 01",
        "
        [n, one.v, two.v].min => 1 1 1 1 1 1
        [n, one.v, two.v].max => 6 6 6 6 6 6
        raw.max - raw.min => 2 2 5 5 3 3
        ",
    );
}

#[test]
fn an_element_of_a_list_seen_as_numbers_is_seen_as_one() {
    // A number that the type holds is itself. One that it does not hold is
    // no match, whichever element is asked for: as a number that is seen as
    // the type. Seen as bytes, each is a byte.
    shows(
        LISTS,
        "00 04 09 | 05 04 09 | 06 04 09",
        "
        (n + 250).as<u1> => 250 255 -
        seen.first => 250 255 -
        seen[0] => 250 255 -
        seen.last => 7 7 -
        seen[n - 5] => - 255 -
        seen.size => 2 2 -
        [n, 3].as<s8[]>[0] => 0 5 6
        [n - 1, 3].as<u2[]>.last => - 3 3
        [n - 1, 3].as<s2[]>.last => 3 3 3
        raw[0] => 4 4 4
        raw.first + raw.last => 13 13 13
        raw[n] => 4 - -
        [n + 250, 1].as<bytes>.last => 1 1 -
        [n + 250, 1].as<bytes>.size => 2 2 -
        ",
    );
    // Kaitai builds the list first: a number that cannot be worked out is
    // no match, whichever element is asked for, and only where the list is
    // asked anything.
    shows(
        LISTS,
        "01 04 09 | 00 04 09",
        "
        [1, 6 / n].size => 2 -
        [n, 6 / n].first => 1 -
        [n, 6 / n][0] => 1 -
        [6 / n, 3].last => 3 -
        [6 / n, 3].max => 6 -
        [1, 6 / n, 2][n] => 6 -
        n == 0 ? 3 : [1, 6 / n].size => 2 3
        ",
    );
}

#[test]
fn what_a_list_cannot_be_asked_yet_is_refused_by_name() {
    refuses(
        LISTS,
        r#"
        # A list is no number, whatever it is seen as.
        list => t/x: expr/array
        [1, 1000] => t/x: expr/array
        [1, 1000].as<u2[]> => t/x: expr/cast to an array
        raw => t/x: expr/cast to bytes
        n.as<bytes>.size => t/x: expr/cast to bytes
        n.as<u1[]>.size => t/x: expr/cast to an array
        # Nor is an element that is no number, nor the greatest of strings.
        words[0] => t/x: expr/string
        reals.first => t/x: expr/a float where an integer is wanted
        both.last => t/x: expr/a structure as a value
        words.max => t/x: expr/array: max of strings
        reals.min => t/x: expr/a float where an integer is wanted
        both.min => t/x: expr/array: min of structures
        [[1], [2000]].max => t/x: expr/array: max of arrays
        [n, "a"].min => t/x: expr/array: min of strings
        # What is asked of the least or the greatest of numbers.
        list.max.foo => t/x: expr/method: foo
        [1, 2000].min.foo => t/x: expr/method: foo
        list.max == "a" ? 1 : 2 => t/x: expr/a number compared with a string
        # What a list has no method for.
        [1, 1000].length => t/x: expr/method: length
        seen.length => t/x: expr/cast to an array
        [1, 1000].foo => t/x: expr/method: foo
        list.size.foo => t/x: expr/method: foo
        "#,
    );
    // The name of a field is found before that of an instance that is a
    // list, and so is the name of a parameter.
    let hidden = "{meta: {id: t}, seq: [{id: list, type: u1}, {id: x, size: '$'}], instances: {list: {value: '[1, 1000]'}}}";
    refuses(
        hidden,
        "list.size => t/x: expr/method: size\nlist[0] => t/x: expr/element of an array",
    );
    shows(hidden, "03", "list => 3");
    refuses(
        "
meta: {id: t}
seq: [{id: inner, type: inner(2)}]
types: {inner: {params: [{id: list, type: u1}], seq: [{id: y, size: '$'}], instances: {list: {value: '[1, 1000]'}}}}
",
        "list[0] => t::inner/y: expr/element of a parameter",
    );
    // So many instances, each the one before it, and the first a list. One
    // that is itself is none.
    let through = |count: usize| {
        let more = numbered(2..=count, "", ", list#: {value: list#-}");
        format!(
            "{{meta: {{id: t}}, seq: [{{id: x, size: '$'}}], instances: {{a: {{value: b}}, b: {{value: a}}, list1: {{value: \
             '[1000, 200]'}}{more}}}}}"
        )
    };
    shows(&through(8), "", "list8[1] => 200");
    refuses(
        &through(9),
        "
        list9[1] => t/x: expr/element of an array
        a[1] => t/x: expr/element of an array
        a.size => t/x: instance/defined by itself
        ",
    );
}

#[test]
fn a_list_costs_what_is_asked_of_it() {
    let of = |value: &str| cost(&LISTS.replace('$', value), &[1, 2, 3]);
    // Nothing for what is written: no slot, and no number that is read.
    assert_eq!(of("[10, 1000, 5].min").0, 0);
    assert_eq!(of("words.size + [n, 7].size").0, of("n").0);
    assert_eq!(of("list.first").0, of("n").0);
    // The least and the greatest of numbers that are read: two slots, which
    // the next field may take, and two operations for each element after
    // the first, which takes one.
    let (slots, ops) = of("n + one.v + two.v");
    assert_eq!(of("[n, one.v, two.v].max"), (slots + 2, ops + 5));
    // An element is worked out once: where it is asked for, or for the list
    // alone, in one operation and one slot for all of them.
    let (slots, ops) = of("n + 1");
    assert_eq!(of("[n + 1, 7].first"), (slots, ops));
    assert_eq!(of("[n + 1, 7, n + 2, n + 3].first"), (slots + 1, ops + 2));
}

/// A number, an array of two bytes and two structures of one byte, then
/// structures that are handed arrays, one that holds others, and what
/// they make of them.
const HELD: &str = "
meta: {id: t, endian: le}
seq:
  - {id: early, size: 0, if: EARLY}
  - {id: n, type: u1}
  - {id: ints, type: u1, repeat: expr, repeat-expr: 2}
  - {id: one, type: piece}
  - {id: two, type: piece}
  - {id: of_read, type: wanna(ints)}
  - {id: of_made, type: wanna(made)}
  - {id: of_both, type: 'pieces(both, both)'}
  - {id: outer, type: outer}
  - {id: x, size: '$'}
instances: {made: {value: '[n + 1, 7, 250].as<u1[]>'}, both: {value: '[one, two]'}, placed: {pos: 0, type: outer}}
types:
  piece:
    seq: [{id: v, type: u1}]
    instances: {twice: {value: '[v, v * 2, 300]'}, raw: {value: '[v, 3].as<bytes>'}}
  wanna: {params: [{id: nums, type: 'u1[]'}]}
  pieces: {params: [{id: all, type: 'piece[]'}, {id: any, type: 'struct[]'}]}
  outer:
    seq: [{id: inner, type: piece}, {id: many, type: piece, repeat: expr, repeat-expr: 2}]
    instances: {words: {value: '[\"aB\", \"Cd\"]'}}
";

#[test]
fn the_structure_that_a_field_holds_gives_an_element() {
    let source = HELD.replace("EARLY", "false");
    shows(
        &source,
        "02 0409 05 06 08 0301",
        r#"
        # Of an array that it is handed: one that is read, one that an expression makes.
        of_read.nums[0] => 4
        of_read.nums[1] => 9
        of_made.nums[0] => 3
        of_made.nums[2] - 240 => 10
        of_read.nums[0].as<u1> => 4
        # Of a list that it makes of what it reads.
        one.twice[1] => 10
        two.twice[0] => 6
        one.twice[2] - 290 => 10
        one.raw[0] + one.raw[1] => 8
        one.as<piece>.raw[n - 1] => 3
        outer.many.last.raw[0] => 1
        outer.many[n - 2].raw[0] => 3
        one.as<piece>.twice[1] => 10
        # At a place that is worked out here.
        one.twice[n - 1] => 10
        one.twice[n + 1] => -
        one.as<piece>.twice[n - 1] => 10
        outer.inner.twice[n - 1] => 16
        of_both.all[n - 1].v => 6
        # Of a structure that is an element of an array.
        outer.many[1].twice[1] => 2
        outer.many.last.twice[0] => 1
        outer.many[n - 2].twice[1] => 6
        outer.many[1].twice[n - 1] => 2
        outer.many[2].twice[1] => -
        # An element that is a structure, a string.
        of_both.all[0].v => 5
        of_both.all[1].v => 6
        of_both.any[1].as<piece>.v => 6
        outer.words[1] == "Cd" ? 3 : 4 => 3
        outer.words[0] == "Cd" ? 3 : 4 => 4
        # Through a structure that it holds itself.
        outer.inner.twice[1] => 16
        outer.inner.raw[0] => 8
        outer.as<outer>.inner.twice[1] => 16
        # One read at a position is read for that.
        placed.inner.twice[0] => 2
        # A place that the array does not have is no match.
        of_read.nums[2] => -
        of_made.nums[3] => -
        one.twice[3] => -
        one.raw[2] => -
        of_both.all[2].v => -
        "#,
    );
    // A list is built whole where it is handed: an element that is asked
    // of the structure is no match when another cannot be worked out.
    shows(
        &source,
        "ff 0409 05 06 08 0301",
        "of_read.nums[1] => 9\nof_made.nums[1] => -\n1 => 1",
    );
    // The element that a repetition just read gives an element too:
    // structures of one byte, until the list of one says three.
    shows(
        "
meta: {id: t}
seq: [{id: a, type: piece, repeat: until, repeat-until: '$'}, {id: x, size: a.size}]
types: {piece: {seq: [{id: v, type: u1}], instances: {twice: {value: '[v, v * 2, 300]'}}}}
",
        "01020304",
        "_.twice[1] == 6 => 3",
    );
    // It is handed as any value of the structure is: nothing is read again,
    // and the field keeps it in one slot. The other numbers of the list are
    // worked out there, each time the structure is read, which is eight
    // times here: one slot, and one operation in a sequence.
    let of = |value: &str| cost(&source.replace('$', value), &[2, 4, 9, 5, 6, 8, 3, 1]);
    assert_eq!(of("one.twice[1]"), of("one.v * 2"));
    let (slots, ops) = of("one.v");
    assert_eq!(of("one.twice[0]"), (slots + 1, ops + 8 * 2));
}

#[test]
fn what_the_structure_of_a_field_cannot_give_is_refused_by_name() {
    refuses(
        &HELD.replace("EARLY", "false"),
        "
        # Two fields hand lists of two lengths: how many elements this one has is not known here, where the place is.
        of_read.nums[n - 1]
            => t/x: expr/element of an array that another structure does not read, at a place that is not a constant
        # What is no array has no element, here or there.
        one.twice[n][0]
            => t/x: expr/element of an array that another structure does not read, at a place that is not a constant
        one[0] => t/x: expr/element of an array
        one[0].v => t/x: expr/element of an array
        nope.twice[0] => t/x: expr/element of an array
        ints[0].twice[1] => t/x: expr/element of an array
        one.v[0] => t::piece: expr/element of an array
        one.nope[0] => t::piece: expr/element of an array
        outer.inner[0].v => t::outer: expr/element of an array
        # What is asked of an element is asked there.
        one.twice[0].foo => t::piece: expr/method: foo
        ",
    );
    // A structure that is read after gives nothing yet.
    let early = HELD.replace("EARLY", "'one.twice[0] == 1'");
    refuses(&early, "1 => t/early: expr/field that is not read yet");
}

/// A structure that is read first, and whose instance `body` is two or
/// three bytes long by a condition on the structure above: Kaitai reads
/// it once everything is read. After it, an array of two bytes, a byte, and
/// a structure that reads the same and a number. Each makes lists.
const LATER: &str = "
meta: {id: t, encoding: ASCII}
seq:
  - {id: child, type: child}
  - {id: a, size: 1, repeat: expr, repeat-expr: 2}
  - {id: name, size: 1}
  - {id: holder, type: holder}
  - {id: other, size: 1, if: 'OTHER'}
instances: {pair: {value: '[holder.name, holder.name]'}}
types:
  holder:
    seq: [{id: names, size: 1, repeat: expr, repeat-expr: 2}, {id: name, size: 1}, {id: ints, type: u1, repeat: expr, repeat-expr: 1}]
    instances:
      words: {value: '[[1], [2]]'}
      pairs: {value: '[name, name]'}
      sizes: {value: '[name.size, 2]'}
      nums: {value: '[ints[0], 7]'}
      top: {value: ints.max}
  child:
    seq: [{id: v, type: u1}]
    instances: {body: {pos: 0, size: '$ ? 3 : 2'}}
";

/// Whether such a condition holds, of a structure `holder` that has these
/// bytes; or why `body` is left unread.
#[track_caller]
fn later(other: &str, lines: &str) {
    let said = |lowered: &Lowered, input: &[u8]| {
        let why = lowered.why_unread.iter().flatten();
        let why: Vec<&str> = why.map(|refused| &refused.construct[..]).collect();
        if !why.is_empty() {
            assert_eq!(lowered.unread, ["t::child/body"]);
            return why.join("; ");
        }
        let data = data_of(lowered, &[&[9, 1, 1, 1], input, &[7]].concat());
        let there = if data.contains("\"other\"") {
            " other"
        } else {
            ""
        };
        let holds = data.starts_with(r#"{"child":{"v":9,"body":"090101"}"#);
        assert!(
            holds || data.starts_with(r#"{"child":{"v":9,"body":"0901"}"#),
            "{data}"
        );
        format!("{holds}{there}")
    };
    held(&LATER.replace("OTHER", other), lines, said);
}

#[test]
fn what_is_handed_later_is_compared_with_the_constants_said_where_it_is_asked() {
    // The run ahead that hands it is told which constants are looked for:
    // an element of a list of a structure that is read after, and one of
    // a list that names what that structure reads.
    later(
        "false",
        "
        _parent.holder.words[0] == [1] => 0101 01 05 => true
        _parent.holder.words[1] == [1] => 0101 01 05 => false
        _parent.holder.words.first == [1] => 0101 01 05 => true
        _parent.holder.words.last == [1] => 0101 01 05 => false
        _parent.holder.words.last == [2] => 0101 01 05 => true
        _parent.holder.pairs[1] == [1] => 0101 01 05 => true
        => 0102 02 05 => false
        _parent.holder.pairs[0] == [2] => 0101 01 05 => false
        => 0102 02 05 => true
        _parent.holder.pairs.last != [3] => 0101 01 05 => true
        => 0201 03 05 => false
        _parent.pair[0] == [1] => 0101 01 05 => true
        => 0102 02 05 => false
        _parent.pair.last == [3] => 0101 01 05 => false
        => 0201 03 05 => true
        # An element of an array of a structure that is read after.
        _parent.holder.names[1] == [1] => 0101 01 05 => true
        => 0102 02 05 => false
        _parent.holder.names[0] == [2] => 0102 02 05 => false
        => 0201 03 05 => true
        _parent.holder.names.first == [1] => 0102 02 05 => true
        => 0201 03 05 => false
        _parent.holder.names.last != [1] => 0102 02 05 => true
        => 0201 03 05 => false
        # A number is handed later, as it is once everything is read.
        _parent.holder.sizes[0] == 1 => 0101 01 05 => true
        _parent.holder.sizes[1] == 1 => 0101 01 05 => false
        _parent.holder.sizes.max == 2 => 0101 01 05 => true
        _parent.holder.nums.min == 5 => 0101 01 05 => true
        _parent.holder.ints.max == 5 => 0101 01 05 => true
        _parent.holder.ints.min == 6 => 0101 01 05 => false
        # What a list and an array have that is a number is compared with no constant.
        _parent.holder.nums.size == [1] => 0101 01 05 => expr/a computed value compared with bytes
        _parent.holder.nums[0] == [1] => 0101 01 05 => expr/a number compared with bytes
        _parent.holder.nums.max == [1] => 0101 01 05 => expr/a number compared with bytes
        _parent.holder.sizes.min == [1] => 0101 01 05 => expr/a number compared with bytes
        _parent.holder.ints.max == [1] => 0101 01 05 => expr/a number compared with bytes
        _parent.holder.ints.min == [1] => 0101 01 05 => expr/a number compared with bytes
        _parent.holder.top == [1] => 0101 01 05 => expr/a number compared with bytes
        # An array that is read after the structure is not read yet, as a field that is not repeated.
        _parent.a[1] == [1] => 0101 01 05 => expr/field that is not read yet
        _parent.a.first == [1] => 0101 01 05 => expr/field that is not read yet
        _parent.a.last == [1] => 0101 01 05 => expr/field that is not read yet
        ",
    );
    // Whoever else compares the element, and with whatever constant.
    let lines = "0101 01 05 => true\n=> 0102 02 05 => false other\n=> 0201 03 05 => false";
    later(
        "holder.pairs[0] == [2]",
        &format!("_parent.holder.pairs[0] == [1] => {lines}"),
    );
    let lines = "0101 01 05 => true\n=> 0102 02 05 => false other\n=> 0201 03 05 => true";
    later(
        "holder.names[1] == [2]",
        &format!("_parent.holder.names[1] == [1] => {lines}"),
    );
}

/// A count and as many strings of two bytes, two fields of one byte, and a
/// structure that reads two strings of one byte.
const TEXTS: &str = "
meta: {id: t, encoding: ASCII}
seq:
  - {id: n, type: u1}
  - {id: words, type: str, size: 2, repeat: expr, repeat-expr: n}
  - {id: raws, size: 1, repeat: expr, repeat-expr: 2}
  - {id: inner, type: inner}
  - {id: same, size: 0, if: '$'}
instances: {first_word: {value: words.first}}
types:
  inner:
    seq: [{id: names, type: str, size: 1, repeat: expr, repeat-expr: 2}, {id: pieces, type: tagged, repeat: expr, repeat-expr: 2}]
    instances: {second: {value: 'names[1]'}}
  tagged: {seq: [{id: tag, type: str, size: 1, repeat: expr, repeat-expr: 1}]}
";

#[test]
fn what_an_element_that_is_a_string_cannot_be_asked_yet_is_refused_by_name() {
    refuses(
        TEXTS,
        r#"
        # It is no number.
        words[0] + 1 == 2 => t/same: expr/element that is a string
        words[n] => t/same: expr/element that is a string
        words[0].foo == 2 => t/same: expr/element that is a string
        # A constant of another sort.
        words[0] == [97, 98] => t/same: expr/a string compared with bytes
        raws[0] == "a" => t/same: expr/bytes compared with a string
        inner.names[0] == [97] => t::inner: expr/a string compared with bytes
        words[n] == [97, 98] => t/same: expr/a string compared with bytes
        # An array that is read after, and one that is still read.
        same.names[0] == [1] => t/same: expr/element of an array
        "#,
    );
    refuses(
        "{meta: {id: t}, seq: [{id: early, size: '$'}, {id: late, size: 1, repeat: expr, repeat-expr: 2}]}",
        "late[0] == [1] ? 2 : 1 => t/early: expr/field that is not read yet",
    );
}

#[test]
fn an_element_that_is_a_string_costs_a_slot_for_each_place() {
    for count in [1, 3, 5] {
        let input = [&[count][..], &b"ab".repeat(count.into())].concat();
        let of = |cond: &str| cost(&TEXTS.replace('$', cond), &input);
        let each = u64::from(count);
        // The last element is the one that the field knows: no slot of its
        // own. An element at a place has one, and the array counts its
        // rounds in another: an operation for each, for each element, and
        // one before the first.
        let (slots, ops) = of(r#"words.last == "ab""#);
        assert_eq!(of(r#"words[0] == "ab""#), (slots + 2, ops + 2 * each + 1));
        // The same place asked twice is kept once. Another place is one
        // slot more, and one operation for each element.
        let twice = of(r#"words[0] == "ab" and words.first != "cd""#);
        assert_eq!(twice, of(r#"words[0] == "ab" and words.last != "cd""#));
        let (slots, ops) = of(r#"words[0] == "ab" and words[0] != "cd""#);
        let last = format!(r#"words[0] == "ab" and words[{}] != "cd""#, count - 1);
        let more = if count == 1 {
            (slots, ops)
        } else {
            (slots + 1, ops + each)
        };
        assert_eq!(of(&last), more);
    }
    // Two types, each with an array of strings for first field: a place
    // asked of one is not kept by the other.
    let source = "
meta: {id: t}
seq: [{id: a, size: 1, repeat: expr, repeat-expr: 2}, {id: inner, type: inner}, {id: same, size: 0, if: '$'}]
types: {inner: {seq: [{id: a, size: 1, repeat: expr, repeat-expr: 2}]}}
";
    let [alone, asked] = ["a.last == [1]", "a.last == [1] and inner.a[1] == [2]"].map(|cond| {
        let lowered = lowered(&source.replace('$', cond));
        ["t", "t::inner"].map(|name| rule(&lowered, name).slots)
    });
    // Two slots here for what the structure gives back, and whether it has
    // it; there, one for which constant an element is, one for the place
    // and one for the rounds.
    assert_eq!(asked, [alone[0] + 2, alone[1] + 3]);
    holds(
        source,
        "a.last == [1] and inner.a[1] == [2] => 0701 0502 => true",
    );
}
