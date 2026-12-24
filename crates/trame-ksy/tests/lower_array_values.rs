//! What is asked of an array as a whole, lowered to plans, and the plans
//! run on bytes by the reference engine.
//!
//! A number that an expression works out is seen in the data as the size
//! of a field that follows, or as a field that is read only when a
//! condition holds.

use trame_core::json::json;
use trame_core::lower::{Lowered, MAX_KEPT, lower};
use trame_core::model::{Library, Repeat};
use trame_core::plan;
use trame_ksy::import::import;

fn library(source: &str) -> Library {
    Library {
        roots: vec![import(source).unwrap()],
        imports: vec![Vec::new()],
    }
}

/// What is refused of a library, or `lowered`.
fn refused_of(library: &Library) -> Vec<String> {
    match lower(library) {
        Ok(_) => vec!["lowered".into()],
        Err(refused) => refused.iter().map(ToString::to_string).collect(),
    }
}

fn refused(source: &str) -> Vec<String> {
    refused_of(&library(source))
}

fn lowered(source: &str) -> Lowered {
    lower(&library(source)).unwrap_or_else(|refused| panic!("refused: {refused:?}"))
}

/// The data a plan finds in these bytes, or `no match`.
fn data_of(lowered: &Lowered, input: &[u8]) -> String {
    match plan::run(&lowered.plan, input).unwrap() {
        Some(parsed) => json(lowered, &parsed, input).unwrap(),
        None => "no match".into(),
    }
}

/// A description whose first type is `t`, little-endian: these fields, a
/// field `x` of as many bytes as an expression says, and these types.
fn showing(fields: &str, value: &str, types: &str) -> String {
    format!("meta:\n  id: t\n  endian: le\nseq:\n{fields}  - id: x\n    size: '{value}'\n{types}")
}

/// How many bytes the field `x` of the first type holds in these bytes,
/// which filler follows: nothing where they do not match.
fn shown(lowered: &Lowered, input: &[u8]) -> Option<u64> {
    let input = [input, &[0xee; 300]].concat();
    let parsed = plan::run(&lowered.plan, &input).unwrap()?;
    let is_x = |span: &&plan::Span| lowered.plan.fields[span.field as usize] == "t/x";
    let x = parsed.spans.iter().find(is_x).expect("a field x");
    Some(x.end - x.start)
}

/// What an expression gives after these fields, in these bytes: nothing
/// where they do not match.
fn asked(fields: &str, value: &str, input: &[u8]) -> Option<u64> {
    shown(&lowered(&showing(fields, value, "")), input)
}

/// Whether a condition holds after these fields, in these bytes: nothing
/// where they do not match.
fn holds(fields: &str, cond: &str, input: &[u8]) -> Option<bool> {
    let rest = format!("seq:\n{fields}  - id: same\n    size: 0\n    if: '{cond}'\n");
    let source = format!("meta:\n  id: t\n  endian: le\n{rest}");
    let data = data_of(&lowered(&source), input);
    (data != "no match").then(|| data.contains("\"same\""))
}

/// Every word over these letters, up to a length, the short ones first.
fn words(letters: &[u8], longest: usize) -> Vec<Vec<u8>> {
    let mut all = vec![Vec::new()];
    let mut from = 0;
    for _ in 0..longest {
        let until = all.len();
        for at in from..until {
            for letter in letters {
                all.push([&all[at][..], &[*letter]].concat());
            }
        }
        from = until;
    }
    all
}

/// A count, and as many elements of a type.
fn counted(ty: &str) -> String {
    format!(
        "  - id: n\n    type: u1\n  - id: a\n    type: {ty}\n    repeat: expr\n    repeat-expr: n\n"
    )
}

/// These bytes after how many they are.
fn with_count(elements: &[u8]) -> Vec<u8> {
    [&[elements.len() as u8], elements].concat()
}

#[test]
fn an_array_of_integers_gives_its_least_and_its_greatest() {
    let least = lowered(&showing(&counted("u1"), "a.min", ""));
    let greatest = lowered(&showing(&counted("u1"), "a.max", ""));
    let both = lowered(&showing(&counted("u1"), "a.max - a.min", ""));
    for elements in words(&[1, 2, 5, 9], 4) {
        let input = with_count(&elements);
        let min = elements.iter().min().map(|min| u64::from(*min));
        let max = elements.iter().max().map(|max| u64::from(*max));
        assert_eq!(shown(&least, &input), min, "{elements:?}");
        assert_eq!(shown(&greatest, &input), max, "{elements:?}");
        let spread = max.zip(min).map(|(max, min)| max - min);
        assert_eq!(shown(&both, &input), spread, "{elements:?}");
    }
    // The data is that of the array, and of what follows it.
    let input = [&with_count(&[3, 1, 2])[..], b"abc"].concat();
    assert_eq!(
        data_of(&greatest, &input),
        r#"{"n":3,"a":[3,1,2],"x":"616263"}"#
    );
    assert_eq!(data_of(&greatest, &input[..6]), "no match");
}

#[test]
fn the_least_and_the_greatest_are_of_numbers_as_they_are_read() {
    // Of a sign, and of more bytes than one in either order.
    let signed = counted("s1");
    let input = with_count(&[0xfd, 5, 0x80, 0x7f]);
    assert_eq!(holds(&signed, "a.min == -128", &input), Some(true));
    assert_eq!(holds(&signed, "a.max == 127", &input), Some(true));
    assert_eq!(holds(&signed, "a.min == -3", &input), Some(false));
    // The first element is both, whatever its sign.
    let below = with_count(&[0xfd, 0xfb]);
    assert_eq!(holds(&signed, "a.max == -3", &below), Some(true));
    assert_eq!(holds(&signed, "a.min == -5", &below), Some(true));
    assert_eq!(
        holds(&signed, "a.min == 3", &with_count(&[3, 5])),
        Some(true)
    );
    let input = [&[2][..], &[0x00, 0x01, 0xff, 0x00]].concat();
    assert_eq!(holds(&counted("u2"), "a.min == 0xff", &input), Some(true));
    assert_eq!(holds(&counted("u2"), "a.max == 0x100", &input), Some(true));
    assert_eq!(
        holds(&counted("u2be"), "a.min == 1", &input),
        Some(true),
        "the other order"
    );
    assert_eq!(
        holds(&counted("u2be"), "a.max == 0xff00", &input),
        Some(true)
    );
    // Eight bytes without a sign are compared as the numbers they are,
    // 2^64 - 1 and 1 here.
    let wide = [&[2][..], &[0xff; 8], &[1, 0, 0, 0, 0, 0, 0, 0]].concat();
    assert_eq!(holds(&counted("u8"), "a.min == 1", &wide), Some(true));
    let all = "a.max == 0xffff_ffff_ffff_ffff";
    assert_eq!(holds(&counted("u8"), all, &wide), Some(true));
    // With a sign, the same bytes are -1.
    assert_eq!(holds(&counted("s8"), "a.max == 1", &wide), Some(true));
    assert_eq!(holds(&counted("s8"), "a.min == -1", &wide), Some(true));
}

#[test]
fn an_array_with_no_element_has_neither() {
    // No match where it is looked for.
    assert_eq!(asked(&counted("u1"), "a.min", &[0]), None);
    assert_eq!(asked(&counted("u1"), "a.max", &[0]), None);
    assert_eq!(asked(&counted("u1"), "a.max", &[1, 4]), Some(4));
    // And only there.
    let guarded = "n == 0 ? 2 : a.max";
    assert_eq!(asked(&counted("u1"), guarded, &[0]), Some(2));
    assert_eq!(asked(&counted("u1"), guarded, &[2, 3, 7]), Some(7));
    assert_eq!(
        holds(&counted("u1"), "n > 0 and a.min == 3", &[0]),
        Some(false)
    );
    assert_eq!(
        holds(&counted("u1"), "n > 0 and a.min == 3", &[2, 3, 7]),
        Some(true)
    );
    // An array that is passed over has no element.
    let passed = "  - id: n\n    type: u1\n  - id: a\n    type: u1\n    repeat: expr\n    \
                  repeat-expr: 2\n    if: n != 0\n";
    assert_eq!(asked(passed, "a.max", &[1, 4, 6]), Some(6));
    assert_eq!(asked(passed, "a.max", &[0, 4, 6]), None);
    assert_eq!(asked(passed, "n == 0 ? 1 : a.max", &[0, 4, 6]), Some(1));
}

#[test]
fn every_way_to_repeat_keeps_the_least_and_the_greatest() {
    // To the end of a stream: asked of the structure that has the array.
    let to_end = "  - id: len\n    type: u1\n  - id: body\n    size: len\n    type: list\n";
    let list = "types:\n  list:\n    seq:\n      - id: a\n        type: u1\n        repeat: eos\n";
    let greatest = lowered(&showing(to_end, "body.a.max", list));
    let least = lowered(&showing(to_end, "body.a.min", list));
    for elements in words(&[2, 4, 6], 3) {
        let input = with_count(&elements);
        let max = elements.iter().max().map(|max| u64::from(*max));
        let min = elements.iter().min().map(|min| u64::from(*min));
        assert_eq!(shown(&greatest, &input), max, "{elements:?}");
        assert_eq!(shown(&least, &input), min, "{elements:?}");
    }
    // Until an element says so: that element counts.
    let until = "  - id: a\n    type: u1\n    repeat: until\n    repeat-until: _ == 0\n";
    assert_eq!(asked(until, "a.max", &[3, 8, 5, 0]), Some(8));
    assert_eq!(asked(until, "a.min", &[3, 8, 5, 0]), Some(0));
    assert_eq!(asked(until, "a.min", &[0]), Some(0));
    // A count that is written in the description.
    let fixed = "  - id: a\n    type: u1\n    repeat: expr\n    repeat-expr: 3\n";
    assert_eq!(asked(fixed, "a.min", &[7, 3, 5]), Some(3));
    assert_eq!(asked(fixed, "a.max", &[7, 3, 5]), Some(7));
    // An array that an instance reads, where it is.
    let far = "  - id: n\n    type: u1\n";
    let instance = "instances:\n  far:\n    pos: 1\n    type: u1\n    repeat: expr\n    \
                    repeat-expr: n\n";
    let greatest = lowered(&showing(far, "far.max", instance));
    assert_eq!(shown(&greatest, &[3, 2, 9, 4]), Some(9));
    assert_eq!(shown(&greatest, &[1, 2, 9, 4]), Some(2));
    assert_eq!(shown(&greatest, &[0, 2, 9, 4]), None);
}

#[test]
fn an_array_of_bits_gives_its_least_and_its_greatest() {
    // Two to a byte, and as many as it takes to fill bytes.
    let halves = [&[4][..], &[0x3a, 0x51]].concat();
    assert_eq!(asked(&counted("b4"), "a.min", &halves), Some(1));
    assert_eq!(asked(&counted("b4"), "a.max", &halves), Some(10));
    let odd = [&[3][..], &[0x3a, 0x51]].concat();
    assert_eq!(asked(&counted("b4"), "a.min", &odd), Some(3));
    assert_eq!(asked(&counted("b4"), "a.max", &odd), Some(10));
    assert_eq!(asked(&counted("b4"), "a.max", &[0]), None);
    // Three bits each: 0b101_001_11, 0b0_100_010_0, 0b00_000000.
    let threes = [&[6][..], &[0b1010_0111, 0b0100_0100, 0]].concat();
    for (count, min, max) in [
        (1, 5, 5),
        (2, 1, 5),
        (3, 1, 6),
        (4, 1, 6),
        (5, 1, 6),
        (6, 0, 6),
    ] {
        let input = [&[count][..], &threes[1..]].concat();
        assert_eq!(asked(&counted("b3"), "a.min", &input), Some(min), "{count}");
        assert_eq!(asked(&counted("b3"), "a.max", &input), Some(max), "{count}");
    }
    // Until one says so.
    let until = "  - id: a\n    type: b4\n    repeat: until\n    repeat-until: _ == 0\n";
    assert_eq!(asked(until, "a.max", &[0x3a, 0x50]), Some(10));
    assert_eq!(asked(until, "a.max", &[0x3a, 0x05]), Some(10));
    assert_eq!(asked(until, "a.max", &[0x30, 0x9a]), Some(3));
}

#[test]
fn while_an_array_is_read_they_are_those_of_the_elements_read_so_far() {
    // The element just read counts where the end is looked for.
    let spread =
        "  - id: a\n    type: u1\n    repeat: until\n    repeat-until: a.max - a.min >= 3\n";
    let found = lowered(&showing(spread, "a.size", ""));
    assert_eq!(shown(&found, &[5, 6, 4, 7, 9]), Some(4));
    assert_eq!(shown(&found, &[5, 8, 4, 7, 9]), Some(2));
    assert_eq!(shown(&found, &[5, 5, 5, 6, 7, 8]), Some(6));
    // And in what is checked of it: no element is less than one before.
    let rising = "  - id: n\n    type: u1\n  - id: a\n    type: u1\n    repeat: expr\n    \
                  repeat-expr: n\n    valid:\n      min: a.max\n";
    assert_eq!(asked(rising, "a.max", &[4, 1, 2, 2, 5]), Some(5));
    assert_eq!(asked(rising, "a.max", &[3, 1, 3, 2]), None);
    // It does not count in how it is read itself: a byte, or two once a
    // byte above 9 was read.
    let wider = "  - id: n\n    type: u1\n  - id: a\n    repeat: expr\n    repeat-expr: n\n    \
                 type:\n      switch-on: '_index == 0 ? 0 : a.max > 9 ? 1 : 0'\n      cases:\n        \
                 0: u1\n        1: u2\n";
    let found = lowered(&showing(wider, "a.max", ""));
    assert_eq!(shown(&found, &[3, 1, 2, 3]), Some(3));
    assert_eq!(shown(&found, &[3, 1, 12, 3, 0]), Some(12));
    assert_eq!(shown(&found, &[3, 12, 3, 0, 20, 0]), Some(20));
    assert_eq!(
        data_of(&found, &[&[3, 12, 3, 0, 20, 0][..], &[0; 20]].concat()),
        format!(r#"{{"n":3,"a":[12,3,20],"x":"{}"}}"#, "00".repeat(20))
    );
    // Before the first element there is neither.
    let first = wider.replace("_index == 0 ? 0 : ", "");
    assert_eq!(asked(&first, "n", &[0]), Some(0));
    assert_eq!(asked(&first, "n", &[1, 1]), None);
}

#[test]
fn the_array_of_another_structure_is_asked_of_that_structure() {
    let fields = "  - id: n\n    type: u1\n  - id: a\n    type: u1\n    repeat: expr\n    \
                  repeat-expr: n\n  - id: child\n    type: child\n";
    let child =
        |value: &str| format!("types:\n  child:\n    seq:\n      - id: y\n        size: {value}\n");
    // Of the structure above, and of the first.
    for (value, expected) in [("_parent.a.min", 2), ("_root.a.max", 6)] {
        let found = lowered(&showing(fields, "0", &child(value)));
        let input = [&[3, 4, 2, 6][..], &[0xee; 8]].concat();
        let filler = "ee".repeat(expected);
        assert_eq!(
            data_of(&found, &input[..4 + expected]),
            format!(r#"{{"n":3,"a":[4,2,6],"child":{{"y":"{filler}"}},"x":""}}"#)
        );
        assert_eq!(data_of(&found, &[0]), "no match", "{value}");
    }
    // Of a structure that a field holds.
    let fields = "  - id: pair\n    type: pair\n";
    let pair = "types:\n  pair:\n    seq:\n      - id: a\n        type: u1\n        repeat: expr\n        \
                repeat-expr: 2\n";
    let found = lowered(&showing(fields, "pair.a.max - pair.a.min", pair));
    assert_eq!(shown(&found, &[3, 7]), Some(4));
    assert_eq!(shown(&found, &[9, 4]), Some(5));
    // Of an element of an array of structures, and under another name.
    let fields = "  - id: pairs\n    type: pair\n    repeat: expr\n    repeat-expr: 2\n";
    let alias = format!("instances:\n  second:\n    value: pairs[1].a\n{pair}");
    for value in ["pairs[1].a.max", "pairs.last.a.max", "second.max"] {
        let found = lowered(&showing(fields, value, &alias));
        assert_eq!(shown(&found, &[9, 8, 3, 7]), Some(7), "{value}");
        assert_eq!(shown(&found, &[9, 8, 6, 2]), Some(6), "{value}");
    }
    // A structure that asks later than it is read, for an array that is
    // read after it: what the array is once it is read.
    let later = "meta:\n  id: t\nseq:\n  - id: child\n    type: child\n  - id: n\n    type: u1\n  \
                 - id: a\n    type: u1\n    repeat: expr\n    repeat-expr: n\ntypes:\n  child:\n    \
                 seq:\n      - id: v\n        type: u1\n    instances:\n      body:\n        \
                 pos: 0\n        size: _parent.a.max\n";
    let found = lowered(later);
    assert_eq!(
        data_of(&found, &[9, 2, 1, 3, 0xee]),
        r#"{"child":{"v":9,"body":"090201"},"n":2,"a":[1,3]}"#
    );
    assert_eq!(
        data_of(&found, &[9, 2, 4, 3, 0xee]),
        r#"{"child":{"v":9,"body":"09020403"},"n":2,"a":[4,3]}"#
    );
}

#[test]
fn what_an_array_as_a_whole_cannot_be_asked_yet_is_refused_by_name() {
    let of = |ty: &str, value: &str| {
        let fields = format!("  - id: a\n    {ty}\n    repeat: expr\n    repeat-expr: 2\n");
        let piece = "types:\n  piece:\n    seq:\n      - id: v\n        type: u1\n";
        refused(&showing(&fields, value, piece))
    };
    for (ty, value, construct) in [
        // The least of strings and of bytes is no number.
        (
            "type: strz\n    encoding: ASCII",
            "a.min",
            "expr/array: min of strings",
        ),
        (
            "type: strz\n    encoding: ASCII",
            "a.max",
            "expr/array: max of strings",
        ),
        ("size: 2", "a.min", "expr/array: min of bytes"),
        (
            "type: f4",
            "a.max",
            "expr/a float where an integer is wanted",
        ),
        ("type: piece", "a.min", "expr/array: min of structures"),
        // What an array has no method for.
        ("type: u1", "a.sum", "expr/array: sum"),
        ("type: u1", "a.min.foo", "expr/method: foo"),
        // Nor is the least of numbers a string.
        (
            "type: u1",
            "a.max == \"b\" ? 1 : 0",
            "expr/a number compared with a string",
        ),
    ] {
        assert_eq!(of(ty, value), [format!("t/x: {construct}")], "{ty} {value}");
    }
    // An array that is read later has neither yet.
    let early = "meta:\n  id: t\nseq:\n  - id: x\n    size: a.max\n  - id: a\n    type: u1\n    \
                 repeat: expr\n    repeat-expr: 2\n";
    assert_eq!(refused(early), ["t/x: expr/field that is not read yet"]);
    // As many as read: a round that fails may have read an element.
    let mut library = library(&showing(&counted("u1"), "a.max", ""));
    library.roots[0].seq[1].repeat = Some(Repeat::Many { min: 0 });
    assert_eq!(
        refused_of(&library),
        ["t/x: expr/array: max of as many as read"]
    );
}

#[test]
fn an_element_that_the_greatest_before_it_sizes_is_asked_for_by_its_place() {
    // It is written down: read again, it would not know what the greatest
    // was when it was first read.
    let wider = "  - id: n\n    type: u1\n  - id: a\n    repeat: expr\n    repeat-expr: n\n    \
                 type:\n      switch-on: '_index == 0 ? 0 : a.max > 9 ? 1 : 0'\n      cases:\n        \
                 0: u1\n        1: u2\n";
    let greatest = lowered(&showing(wider, "a[2]", ""));
    for (input, expected) in [
        // Two bytes from the second on, as the first is 10.
        (&[3, 10, 2, 0, 5, 0][..], 5),
        // One, and the third alone after a second of 10.
        (&[3, 9, 2, 5], 5),
        (&[3, 9, 10, 4, 0], 4),
    ] {
        let input = [input, &[7; 9]].concat();
        assert_eq!(shown(&greatest, &input), Some(expected), "{input:?}");
    }
}

#[test]
fn the_least_and_the_greatest_cost_slots_and_no_reading() {
    let plain = lowered(&showing(&counted("u1"), "n", "")).plan;
    let last = lowered(&showing(&counted("u1"), "a.last", "")).plan;
    let greatest = lowered(&showing(&counted("u1"), "a.max", "")).plan;
    let both = lowered(&showing(&counted("u1"), "a.max - a.min", "")).plan;
    let slots = |plan: &plan::Plan| plan.rules[0].slots;
    // The number of an element, which the last element asks for too, then
    // one for each, and one that counts the rounds.
    assert_eq!(slots(&last), slots(&plain) + 1);
    assert_eq!(slots(&greatest), slots(&last) + 2);
    assert_eq!(slots(&both), slots(&greatest) + 1);
    // An operation for each element and each of them, one that counts
    // the round, and one where it is asked for.
    let count = 200u8;
    let input = [vec![count], vec![7; usize::from(count)], vec![0; 7]].concat();
    let ops = |plan: &plan::Plan| {
        let (answer, work) = plan::run_counted(plan, &input);
        assert!(answer.unwrap().is_some());
        work.ops
    };
    let each = u64::from(count);
    assert_eq!(ops(&greatest), ops(&last) + 2 * each + 1);
    assert_eq!(ops(&both), ops(&greatest) + each + 1);
}

#[test]
fn a_rule_keeps_so_many_of_them_at_most() {
    let arrays = |count: usize| {
        let mut fields = String::new();
        let mut terms = Vec::new();
        for at in 0..count {
            fields.push_str(&format!(
                "  - id: a{at}\n    type: u1\n    repeat: expr\n    repeat-expr: 2\n"
            ));
            terms.push(format!("(a{at}.max - a{at}.min)"));
        }
        showing(&fields, &terms.join(" + "), "")
    };
    // Three for each array: the number of an element, and both.
    let most = MAX_KEPT / 3;
    let plan = lowered(&arrays(most)).plan;
    assert!(
        plan.rules[0].slots <= MAX_KEPT + 1,
        "{}",
        plan.rules[0].slots
    );
    let input: Vec<u8> = (0..most).flat_map(|at| [at as u8, 2 * at as u8]).collect();
    let spread = (0..most as u64).sum::<u64>();
    assert_eq!(shown(&lowered(&arrays(most)), &input), Some(spread));
    assert_eq!(
        refused(&arrays(most + 1)),
        ["t: type/more than 32 values kept"]
    );
}

/// A number, two structures of one byte each, and instances that are
/// lists: of numbers, of strings, of structures, of floats, of nothing,
/// and lists seen as arrays of a type and as bytes.
const LISTS: &str = "instances:
  list:
    value: '[n, 7, 250]'
  words:
    value: '[\"aB\", \"Cd\"]'
  both:
    value: '[one, two]'
  reals:
    value: '[1.5, 2.5, 0.5]'
  none:
    value: '[]'
  seen:
    value: '[n + 250, 7].as<u1[]>'
  raw:
    value: '[one.v, two.v].as<bytes>'
types:
  piece:
    seq:
      - id: v
        type: u1
";

const PIECES: &str = "  - id: n\n    type: u1\n  - id: one\n    type: piece\n  - id: two\n    \
                      type: piece\n";

/// What an expression gives of the lists, in three bytes: nothing where
/// they do not match.
fn of_lists(value: &str, input: &[u8; 3]) -> Option<u64> {
    shown(&lowered(&showing(PIECES, value, LISTS)), input)
}

/// What is refused of an expression on the lists, or `lowered`.
fn refused_of_lists(value: &str) -> Vec<String> {
    refused(&showing(PIECES, value, LISTS))
}

#[test]
fn a_list_that_an_expression_makes_says_how_many_elements_it_has() {
    for (value, size) in [
        ("[n, 2, 1000].size", 3),
        ("list.size", 3),
        ("[].size", 0),
        ("none.size", 0),
        // Whatever its elements are.
        ("words.size", 2),
        ("reals.size", 3),
        ("both.size", 2),
        ("[[1, 2], [3]].size", 2),
        // And whatever it is seen as.
        ("seen.size", 2),
        ("raw.size", 2),
        ("words.as<str[]>.size", 2),
        ("both.as<piece[]>.size", 2),
        ("[n, 3].as<s8[]>.size", 2),
        // A number, of which more may be asked.
        ("list.size.to_i + 1", 4),
    ] {
        assert_eq!(of_lists(value, &[2, 4, 9]), Some(size), "{value}");
    }
}

#[test]
fn a_list_gives_its_elements_by_their_place() {
    for (value, expected) in [
        ("list.first", Some(2)),
        ("list[0]", Some(2)),
        ("list[1]", Some(7)),
        ("list[2]", Some(250)),
        ("list.last", Some(250)),
        ("[n, 7, 250].last", Some(250)),
        // At a place that is read, as a list written where it is used.
        ("list[n - 1]", Some(7)),
        ("list[n - 2] + list[n]", Some(252)),
        // A place that the list does not have is no match.
        ("list[3]", None),
        ("list[-1]", None),
        ("list[n + 1]", None),
        ("none.first", None),
        ("none.last", None),
        ("[].first", None),
        ("none[0]", None),
        // What is asked of an element is asked of what is written there.
        ("list.first.to_i", Some(2)),
        ("[[1, 2], [3, 300]][1].last", Some(300)),
        ("[[1, 2], [3, 300]].first.last", Some(2)),
        ("words[0].length + words.last.length", Some(4)),
        // An element that is a structure gives what that structure does.
        ("both[1].v", Some(9)),
        ("both.first.v", Some(4)),
        ("both.last.v", Some(9)),
        ("[one, two][0].v", Some(4)),
        ("both[0].as<piece>.v", Some(4)),
        ("both.as<piece[]>[1].v", Some(9)),
        ("both.as<struct[]>.last.as<piece>.v", Some(9)),
    ] {
        assert_eq!(of_lists(value, &[2, 4, 9]), expected, "{value}");
    }
    // An element that is a string is the string written there.
    for (cond, expected) in [
        ("words[1] == \"Cd\"", 4),
        ("words[0] == \"Cd\"", 5),
        ("words.first == \"aB\"", 4),
        ("words.last == \"aB\"", 5),
        ("words.last != \"aB\"", 4),
        ("words.as<str[]>[1] == \"Cd\"", 4),
        ("[\"aB\", \"Cd\"][0] == \"aB\"", 4),
        ("words[n - 1] == \"Cd\"", 4),
        ("words[n - 1] == \"aB\"", 5),
        ("words.min == \"Cd\"", 4),
        ("words.max == \"aB\"", 4),
    ] {
        let value = format!("{cond} ? 4 : 5");
        assert_eq!(of_lists(&value, &[2, 4, 9]), Some(expected), "{cond}");
    }
}

#[test]
fn an_element_of_a_list_seen_as_numbers_is_seen_as_one() {
    // A number that the type holds is itself.
    assert_eq!(of_lists("seen.first", &[2, 4, 9]), Some(252));
    assert_eq!(of_lists("seen[0]", &[5, 4, 9]), Some(255));
    assert_eq!(of_lists("seen.last", &[5, 4, 9]), Some(7));
    assert_eq!(of_lists("seen[n - 5]", &[5, 4, 9]), Some(255));
    assert_eq!(of_lists("[n, 3].as<s8[]>[0]", &[5, 4, 9]), Some(5));
    // One that it does not hold is no match, whichever element is asked
    // for: as a number that is seen as the type.
    assert_eq!(of_lists("(n + 250).as<u1>", &[5, 4, 9]), Some(255));
    assert_eq!(of_lists("(n + 250).as<u1>", &[6, 4, 9]), None);
    assert_eq!(of_lists("seen.first", &[6, 4, 9]), None);
    assert_eq!(of_lists("seen.last", &[6, 4, 9]), None);
    assert_eq!(of_lists("seen.size", &[6, 4, 9]), None);
    assert_eq!(of_lists("[n - 1, 3].as<u2[]>.last", &[0, 4, 9]), None);
    assert_eq!(of_lists("[n - 1, 3].as<s2[]>.last", &[0, 4, 9]), Some(3));
    // Seen as bytes, each is a byte.
    assert_eq!(of_lists("raw[0]", &[2, 4, 9]), Some(4));
    assert_eq!(of_lists("raw[1]", &[2, 4, 9]), Some(9));
    assert_eq!(of_lists("raw.first + raw.last", &[2, 4, 9]), Some(13));
    assert_eq!(of_lists("raw[n - 1]", &[2, 4, 9]), Some(9));
    assert_eq!(of_lists("raw[n]", &[2, 4, 9]), None);
    assert_eq!(of_lists("[n + 250, 1].as<bytes>.last", &[5, 4, 9]), Some(1));
    assert_eq!(of_lists("[n + 250, 1].as<bytes>.last", &[6, 4, 9]), None);
    assert_eq!(of_lists("[n + 250, 1].as<bytes>.size", &[6, 4, 9]), None);
}

#[test]
fn a_list_gives_its_least_and_its_greatest() {
    // Numbers that are all written, and are not all bytes: a list of
    // bytes is bytes.
    assert_eq!(of_lists("[10, 1000, 5].min", &[2, 4, 9]), Some(5));
    assert_eq!(of_lists("[10, 1000, 5].max - 990", &[2, 4, 9]), Some(10));
    assert_eq!(of_lists("[10, -25, 5].min + 30", &[2, 4, 9]), Some(5));
    assert_eq!(of_lists("[10, -25, 5].max", &[2, 4, 9]), Some(10));
    assert_eq!(of_lists("[1000].max.to_i - 993", &[2, 4, 9]), Some(7));
    assert_eq!(of_lists("[10, 25, 5].max", &[2, 4, 9]), Some(25));
    // Numbers that are read: every order of three.
    let least = lowered(&showing(PIECES, "[n, one.v, two.v].min", LISTS));
    let greatest = lowered(&showing(PIECES, "[n, one.v, two.v].max", LISTS));
    let spread = lowered(&showing(PIECES, "raw.max - raw.min", LISTS));
    for word in words(&[1, 4, 6], 3) {
        let Ok(input) = <[u8; 3]>::try_from(word) else {
            continue;
        };
        let min = u64::from(*input.iter().min().unwrap());
        let max = u64::from(*input.iter().max().unwrap());
        assert_eq!(shown(&least, &input), Some(min), "{input:?}");
        assert_eq!(shown(&greatest, &input), Some(max), "{input:?}");
        let of_two = u64::from(input[1].abs_diff(input[2]));
        assert_eq!(shown(&spread, &input), Some(of_two), "{input:?}");
    }
    assert_eq!(of_lists("list.min", &[2, 4, 9]), Some(2));
    assert_eq!(of_lists("list.max", &[2, 4, 9]), Some(250));
    assert_eq!(of_lists("[n - 3, 1].max", &[2, 4, 9]), Some(1));
    assert_eq!(of_lists("[n - 3, 1].min + 3", &[2, 4, 9]), Some(2));
    assert_eq!(of_lists("seen.max", &[2, 4, 9]), Some(252));
    // A list of nothing has neither.
    assert_eq!(of_lists("none.min", &[2, 4, 9]), None);
    assert_eq!(of_lists("[].max", &[2, 4, 9]), None);
    assert_eq!(of_lists("n == 2 ? 3 : none.min", &[2, 4, 9]), Some(3));
}

#[test]
fn every_number_of_a_list_is_worked_out_whatever_is_asked() {
    // Kaitai builds the list first: a number that cannot be worked out is
    // no match, whichever element is asked for.
    for value in [
        "[1, 6 / n].size",
        "[n, 6 / n].first",
        "[n, 6 / n][0]",
        "[6 / n, 3].last",
        "[6 / n, 3].max",
        "[1, 6 / n, 2][n]",
    ] {
        assert!(of_lists(value, &[1, 4, 9]).is_some(), "{value}");
        assert_eq!(of_lists(value, &[0, 4, 9]), None, "{value}");
    }
    // Only where the list is asked anything.
    let guarded = "n == 0 ? 3 : [1, 6 / n].size";
    assert_eq!(of_lists(guarded, &[0, 4, 9]), Some(3));
    assert_eq!(of_lists(guarded, &[1, 4, 9]), Some(2));
}

#[test]
fn what_a_list_cannot_be_asked_yet_is_refused_by_name() {
    for (value, construct) in [
        // A list is no number, whatever it is seen as.
        ("list", "expr/array"),
        ("[1, 1000]", "expr/array"),
        ("[1, 1000].as<u2[]>", "expr/cast to an array"),
        ("raw", "expr/cast to bytes"),
        ("n.as<bytes>.size", "expr/cast to bytes"),
        ("n.as<u1[]>.size", "expr/cast to an array"),
        // Nor is an element that is no number.
        ("words[0]", "expr/string"),
        ("reals.first", "expr/a float where an integer is wanted"),
        ("both.last", "expr/a structure as a value"),
        // Nor is the greatest of strings.
        ("words.max", "expr/array: max of strings"),
        ("reals.min", "expr/a float where an integer is wanted"),
        ("both.min", "expr/array: min of structures"),
        ("[[1], [2000]].max", "expr/array: max of arrays"),
        ("[n, \"a\"].min", "expr/array: min of strings"),
        // What is asked of the least or the greatest of numbers.
        ("list.max.foo", "expr/method: foo"),
        ("[1, 2000].min.foo", "expr/method: foo"),
        (
            "list.max == \"a\" ? 1 : 2",
            "expr/a number compared with a string",
        ),
        // What a list has no method for.
        ("[1, 1000].length", "expr/method: length"),
        ("seen.length", "expr/cast to an array"),
        ("[1, 1000].foo", "expr/method: foo"),
        ("list.size.foo", "expr/method: foo"),
    ] {
        let found = refused_of_lists(value);
        assert_eq!(found, [format!("t/x: {construct}")], "{value}");
    }
}

#[test]
fn a_list_costs_what_is_asked_of_it() {
    let slots = |value: &str| lowered(&showing(PIECES, value, LISTS)).plan.rules[0].slots;
    // Nothing for what is written: no slot, and no number that is read.
    assert_eq!(slots("[10, 1000, 5].min"), 0);
    assert_eq!(slots("words.size + [n, 7].size"), slots("n"));
    assert_eq!(slots("list.first"), slots("n"));
    // The least and the greatest of numbers that are read: two slots,
    // which the next field may take, and two operations for each element
    // after the first, which takes one.
    let plain = lowered(&showing(PIECES, "n + one.v + two.v", LISTS)).plan;
    let greatest = lowered(&showing(PIECES, "[n, one.v, two.v].max", LISTS)).plan;
    assert_eq!(greatest.rules[0].slots, plain.rules[0].slots + 2);
    let ops = |plan: &plan::Plan| {
        let (answer, work) = plan::run_counted(plan, &[&[1, 2, 3][..], &[0; 9]].concat());
        assert!(answer.unwrap().is_some());
        work.ops
    };
    assert_eq!(ops(&greatest), ops(&plain) + 5);
    // An element is worked out once: where it is asked for, or for the
    // list alone, in one operation and one slot for all of them.
    let of = |value: &str| lowered(&showing(PIECES, value, LISTS)).plan;
    let (alone, first) = (of("n + 1"), of("[n + 1, 7].first"));
    assert_eq!(ops(&first), ops(&alone));
    assert_eq!(first.rules[0].slots, alone.rules[0].slots);
    let unused = of("[n + 1, 7, n + 2, n + 3].first");
    assert_eq!(ops(&unused), ops(&alone) + 2);
    assert_eq!(unused.rules[0].slots, alone.rules[0].slots + 1);
}

#[test]
fn a_field_or_a_parameter_is_found_before_an_instance_that_is_a_list() {
    // The instance has the name of a field: the field is what is named.
    let fields = "  - id: list\n    type: u1\n";
    let instance = "instances:\n  list:\n    value: '[1, 1000]'\n";
    let hidden = |value: &str| refused(&showing(fields, value, instance));
    assert_eq!(hidden("list.size"), ["t/x: expr/method: size"]);
    assert_eq!(hidden("list[0]"), ["t/x: expr/element of an array"]);
    assert_eq!(
        shown(&lowered(&showing(fields, "list", instance)), &[3]),
        Some(3)
    );
    // Or that of a parameter.
    let inner = "types:\n  inner:\n    params:\n      - id: list\n        type: u1\n    seq:\n      \
                 - id: y\n        size: list[0]\n    instances:\n      list:\n        value: '[1, 1000]'\n";
    let fields = "  - id: inner\n    type: inner(2)\n";
    assert_eq!(
        refused(&showing(fields, "0", inner)),
        ["t::inner/y: expr/element of a parameter"]
    );
}

#[test]
fn a_list_is_looked_for_through_so_many_instances_at_most() {
    // So many instances, each the one before it, and the first a list.
    let through = |count: usize| {
        let mut source = showing("", &format!("list{count}[1]"), "instances:\n");
        source.push_str("  list1:\n    value: '[1000, 200]'\n");
        for at in 2..=count {
            source.push_str(&format!("  list{at}:\n    value: list{}\n", at - 1));
        }
        source
    };
    assert_eq!(shown(&lowered(&through(8)), &[]), Some(200));
    assert_eq!(refused(&through(9)), ["t/x: expr/element of an array"]);
    // One that is itself is none.
    let itself = |value: &str| {
        let instances = "instances:\n  a:\n    value: b\n  b:\n    value: a\n";
        refused(&showing("", value, instances))
    };
    assert_eq!(itself("a[1]"), ["t/x: expr/element of an array"]);
    assert_eq!(itself("a.size"), ["t/x: instance/defined by itself"]);
}

/// A number, an array of two bytes and two structures of one byte, then
/// structures that are handed arrays, one that holds others, and what
/// they make of them.
const HELD: &str = "  - id: n
    type: u1
  - id: ints
    type: u1
    repeat: expr
    repeat-expr: 2
  - id: one
    type: piece
  - id: two
    type: piece
  - id: of_read
    type: wanna(ints)
  - id: of_made
    type: wanna(made)
  - id: of_both
    type: pieces(both, both)
  - id: outer
    type: outer
";

const HOLDERS: &str = "instances:
  made:
    value: '[n + 1, 7, 250].as<u1[]>'
  both:
    value: '[one, two]'
  placed:
    pos: 0
    type: outer
types:
  piece:
    seq:
      - id: v
        type: u1
    instances:
      twice:
        value: '[v, v * 2, 300]'
      raw:
        value: '[v, 3].as<bytes>'
  wanna:
    params:
      - id: nums
        type: u1[]
  pieces:
    params:
      - id: all
        type: piece[]
      - id: any
        type: struct[]
  outer:
    seq:
      - id: inner
        type: piece
      - id: many
        type: piece
        repeat: expr
        repeat-expr: 2
    instances:
      words:
        value: '[\"aB\", \"Cd\"]'
";

/// What an expression gives of the structures that fields hold, in eight
/// bytes: nothing where they do not match.
fn of_held(value: &str, input: &[u8; 8]) -> Option<u64> {
    shown(&lowered(&showing(HELD, value, HOLDERS)), input)
}

#[test]
fn the_structure_that_a_field_holds_gives_an_element_at_a_written_place() {
    for (value, expected) in [
        // Of an array that it is handed: one that is read, one that an
        // expression makes.
        ("of_read.nums[0]", Some(4)),
        ("of_read.nums[1]", Some(9)),
        ("of_made.nums[0]", Some(3)),
        ("of_made.nums[2] - 240", Some(10)),
        ("of_read.nums[0].as<u1>", Some(4)),
        // Of a list that it makes of what it reads.
        ("one.twice[1]", Some(10)),
        ("two.twice[0]", Some(6)),
        ("one.twice[2] - 290", Some(10)),
        ("one.raw[0] + one.raw[1]", Some(8)),
        ("one.as<piece>.raw[n - 1]", Some(3)),
        ("outer.many.last.raw[0]", Some(1)),
        ("outer.many[n - 2].raw[0]", Some(3)),
        ("one.as<piece>.twice[1]", Some(10)),
        // At a place that is worked out here.
        ("one.twice[n - 1]", Some(10)),
        ("one.twice[n + 1]", None),
        ("one.as<piece>.twice[n - 1]", Some(10)),
        ("outer.inner.twice[n - 1]", Some(16)),
        ("of_both.all[n - 1].v", Some(6)),
        // Of a structure that is an element of an array.
        ("outer.many[1].twice[1]", Some(2)),
        ("outer.many.last.twice[0]", Some(1)),
        ("outer.many[n - 2].twice[1]", Some(6)),
        ("outer.many[1].twice[n - 1]", Some(2)),
        ("outer.many[2].twice[1]", None),
        // An element that is a structure, a string.
        ("of_both.all[0].v", Some(5)),
        ("of_both.all[1].v", Some(6)),
        ("of_both.any[1].as<piece>.v", Some(6)),
        ("outer.words[1] == \"Cd\" ? 3 : 4", Some(3)),
        ("outer.words[0] == \"Cd\" ? 3 : 4", Some(4)),
        // Through a structure that it holds itself.
        ("outer.inner.twice[1]", Some(16)),
        ("outer.inner.raw[0]", Some(8)),
        ("outer.as<outer>.inner.twice[1]", Some(16)),
        // One read at a position is read for that.
        ("placed.inner.twice[0]", Some(2)),
        // A place that the array does not have is no match.
        ("of_read.nums[2]", None),
        ("of_made.nums[3]", None),
        ("one.twice[3]", None),
        ("one.raw[2]", None),
        ("of_both.all[2].v", None),
    ] {
        let found = of_held(value, &[2, 4, 9, 5, 6, 8, 3, 1]);
        assert_eq!(found, expected, "{value}");
    }
    // A list is built whole where it is handed: an element that is asked
    // of the structure is no match when another cannot be worked out.
    let input = [255, 4, 9, 5, 6, 8, 3, 1];
    assert_eq!(of_held("of_read.nums[1]", &input), Some(9));
    assert_eq!(of_held("of_made.nums[1]", &input), None);
    assert_eq!(of_held("1", &input), Some(1));
}

#[test]
fn the_element_that_a_repetition_just_read_gives_an_element_too() {
    // Structures of one byte, until the list of one says three.
    let fields = "  - id: a\n    type: piece\n    repeat: until\n    repeat-until: \
                  _.twice[1] == 6\n";
    let found = shown(&lowered(&showing(fields, "a.size", HOLDERS)), &[1, 2, 3, 4]);
    assert_eq!(found, Some(3));
}

#[test]
fn what_the_structure_of_a_field_cannot_give_is_refused_by_name() {
    const PLACE: &str = "expr/element of an array that another structure does not read, \
                         at a place that is not a constant";
    for (value, at, construct) in [
        // Two fields hand lists of two lengths: how many elements this one
        // has is not known here, where the place is.
        ("of_read.nums[n - 1]", "t/x", PLACE),
        // What is no array has no element, here or there.
        ("one.twice[n][0]", "t/x", PLACE),
        ("one[0]", "t/x", "expr/element of an array"),
        ("one[0].v", "t/x", "expr/element of an array"),
        ("nope.twice[0]", "t/x", "expr/element of an array"),
        ("ints[0].twice[1]", "t/x", "expr/element of an array"),
        ("one.v[0]", "t::piece", "expr/element of an array"),
        ("one.nope[0]", "t::piece", "expr/element of an array"),
        ("outer.inner[0].v", "t::outer", "expr/element of an array"),
        // What is asked of an element is asked there.
        ("one.twice[0].foo", "t::piece", "expr/method: foo"),
    ] {
        let found = refused(&showing(HELD, value, HOLDERS));
        assert_eq!(found, [format!("{at}: {construct}")], "{value}");
    }
    // A structure that is read after gives nothing yet.
    let fields = "  - id: early\n    size: late.twice[0]\n  - id: late\n    type: piece\n";
    assert_eq!(
        refused(&showing(fields, "1", HOLDERS)),
        ["t/early: expr/field that is not read yet"]
    );
}

#[test]
fn an_element_asked_of_a_structure_costs_what_it_costs_there() {
    // The slots of every rule, and the operations of a run.
    let cost = |value: &str| {
        let plan = lowered(&showing(HELD, value, HOLDERS)).plan;
        let input = [&[2, 4, 9, 5, 6, 8, 3, 1][..], &[0; 300]].concat();
        let (answer, work) = plan::run_counted(&plan, &input);
        assert!(answer.unwrap().is_some());
        let slots: usize = plan.rules.iter().map(|rule| rule.slots).sum();
        (slots, work.ops)
    };
    // It is handed as any value of the structure is: nothing is read
    // again, and the field keeps it in one slot.
    assert_eq!(cost("one.twice[1]"), cost("one.v * 2"));
    // The other numbers of the list are worked out there, each time the
    // structure is read, which is eight times here: one slot, and one
    // operation in a sequence.
    let ((slots, ops), (plain_slots, plain_ops)) = (cost("one.twice[0]"), cost("one.v"));
    assert_eq!(slots, plain_slots + 1);
    assert_eq!(ops, plain_ops + 8 * 2);
}

/// Why a value that is compared with a constant is not handed later.
/// A structure that is read first, and whose instance `body` is two or
/// three bytes long by a condition on the structure above: Kaitai reads
/// it once everything is read. After it, an array of two bytes, a byte, a
/// structure that reads the same and a number, and these fields. Each
/// makes lists.
fn asking_later(asked: &str, more: &str) -> Lowered {
    lowered(&format!(
        "meta:
  id: t
seq:
  - id: child
    type: child
  - id: a
    size: 1
    repeat: expr
    repeat-expr: 2
  - id: name
    size: 1
  - id: holder
    type: holder
{more}instances:
  pair:
    value: '[holder.name, holder.name]'
types:
  holder:
    seq:
      - id: names
        size: 1
        repeat: expr
        repeat-expr: 2
      - id: name
        size: 1
      - id: ints
        type: u1
        repeat: expr
        repeat-expr: 1
    instances:
      words:
        value: '[[1], [2]]'
      pairs:
        value: '[name, name]'
      sizes:
        value: '[name.size, 2]'
      nums:
        value: '[ints[0], 7]'
      top:
        value: ints.max
  child:
    seq:
      - id: v
        type: u1
    instances:
      body:
        pos: 0
        size: '_parent.{asked} ? 3 : 2'
"
    ))
}

/// The instances that a plan leaves unread, and the constructs that keep
/// them so.
fn unread_of(lowered: &Lowered) -> (Vec<String>, Vec<String>) {
    let why = lowered.why_unread.iter().flatten();
    let constructs = why.map(|refused| refused.construct.clone()).collect();
    (lowered.unread.clone(), constructs)
}

/// Three inputs for what [`asking_later`] describes: the structure read
/// last holds the bytes `01 01` then `01` in the first, `01 02` then `02`
/// in the second, `02 01` then `03` in the third, and one more byte ends
/// each.
const LATE: [[u8; 9]; 3] = [
    [9, 1, 1, 1, 1, 1, 1, 5, 7],
    [9, 1, 1, 1, 1, 2, 2, 5, 7],
    [9, 1, 1, 1, 2, 1, 3, 5, 7],
];

/// Whether the condition that `asking_later` was given holds on each of
/// those inputs: `body` is three bytes where it does, two where it does
/// not.
fn holds_later(found: &Lowered) -> [bool; 3] {
    LATE.map(|input| {
        let data = data_of(found, &input);
        let yes = data.starts_with(r#"{"child":{"v":9,"body":"090101"},"#);
        let no = data.starts_with(r#"{"child":{"v":9,"body":"0901"},"#);
        assert!(yes != no, "{data}");
        yes
    })
}

#[test]
fn what_is_handed_later_is_compared_with_the_constants_said_where_it_is_asked() {
    // The run ahead that hands it is told which constants are looked for:
    // an element of a list of a structure that is read after, and one of
    // a list that names what that structure reads.
    for (asked, expected) in [
        ("holder.words[0] == [1]", [true, true, true]),
        ("holder.words[1] == [1]", [false, false, false]),
        ("holder.words.first == [1]", [true, true, true]),
        ("holder.words.last == [1]", [false, false, false]),
        ("holder.words.last == [2]", [true, true, true]),
        ("holder.pairs[1] == [1]", [true, false, false]),
        ("holder.pairs[0] == [2]", [false, true, false]),
        ("holder.pairs.last != [3]", [true, true, false]),
        ("pair[0] == [1]", [true, false, false]),
        ("pair.last == [3]", [false, false, true]),
    ] {
        let found = asking_later(asked, "");
        assert_eq!(unread_of(&found).0, [""; 0], "{asked}");
        assert_eq!(holds_later(&found), expected, "{asked}");
    }
    // Whoever else compares the element, and with whatever constant: the
    // field that is there in the second input takes its last byte.
    let other = "  - id: other\n    size: 1\n    if: holder.pairs[0] == [2]\n";
    let found = asking_later("holder.pairs[0] == [1]", other);
    assert_eq!(unread_of(&found).0, [""; 0]);
    assert_eq!(holds_later(&found), [true, false, false]);
    let there = LATE.map(|input| data_of(&found, &input).ends_with(r#","other":"07"}"#));
    assert_eq!(there, [false, true, false]);
    // What a list and an array have that is a number is compared with no
    // constant: refused as it is where it is asked once it is read.
    let number = "expr/a number compared with bytes";
    for (asked, construct) in [
        (
            "holder.nums.size == [1]",
            "expr/a computed value compared with bytes",
        ),
        ("holder.nums[0] == [1]", number),
        ("holder.nums.max == [1]", number),
        ("holder.sizes.min == [1]", number),
        ("holder.ints.max == [1]", number),
        ("holder.ints.min == [1]", number),
        ("holder.top == [1]", number),
    ] {
        let (unread, why) = unread_of(&asking_later(asked, ""));
        assert_eq!(unread, ["t::child/body"], "{asked}");
        assert_eq!(why, [construct], "{asked}");
    }
    // A number is handed later, as it is once everything is read.
    for (asked, body) in [
        ("holder.sizes[0] == 1", "090101"),
        ("holder.sizes[1] == 1", "0901"),
        ("holder.sizes.max == 2", "090101"),
        ("holder.nums.min == 5", "090101"),
        ("holder.ints.max == 5", "090101"),
        ("holder.ints.min == 6", "0901"),
    ] {
        let found = asking_later(asked, "");
        assert_eq!(unread_of(&found).0, [""; 0], "{asked}");
        let data = data_of(&found, &[9, 1, 1, 1, 1, 1, 1, 5]);
        let start = format!(r#"{{"child":{{"v":9,"body":"{body}"}},"a":["01","01"],"#);
        assert!(data.starts_with(&start), "{asked} {data}");
    }
}

/// A count and as many strings of two bytes, two fields of one byte, and a
/// structure that reads two strings of one byte.
const TEXTS: &str = "  - id: n
    type: u1
  - id: words
    type: str
    size: 2
    encoding: ASCII
    repeat: expr
    repeat-expr: n
  - id: raws
    size: 1
    repeat: expr
    repeat-expr: 2
  - id: inner
    type: inner
";

const NAMED: &str = "instances:
  first_word:
    value: words.first
types:
  inner:
    seq:
      - id: names
        type: str
        size: 1
        encoding: ASCII
        repeat: expr
        repeat-expr: 2
      - id: pieces
        type: tagged
        repeat: expr
        repeat-expr: 2
    instances:
      second:
        value: names[1]
  tagged:
    seq:
      - id: tag
        type: str
        size: 1
        encoding: ASCII
        repeat: expr
        repeat-expr: 1
";

/// Whether a condition on the texts holds in these bytes: nothing where
/// they do not match.
fn of_texts(cond: &str, input: &[u8]) -> Option<bool> {
    let value = format!("({cond}) ? 1 : 0");
    shown(&lowered(&showing(TEXTS, &value, NAMED)), input).map(|size| size == 1)
}

#[test]
fn an_element_that_is_a_string_is_compared_with_constants() {
    // Three words, two bytes, and what the structure reads.
    let input = b"\x03abcdef\x01\x02pqrs";
    for (cond, expected) in [
        ("words.first == \"ab\"", Some(true)),
        ("words.first == \"cd\"", Some(false)),
        ("words[0] == \"ab\"", Some(true)),
        ("words[1] == \"cd\"", Some(true)),
        ("words[2] == \"ef\"", Some(true)),
        ("words[2] == \"ab\"", Some(false)),
        ("words.last == \"ef\"", Some(true)),
        ("words.last == \"ab\"", Some(false)),
        ("words[1] != \"ab\"", Some(true)),
        ("words[1] != \"cd\"", Some(false)),
        ("\"cd\" == words[1]", Some(true)),
        // With several constants, and several places at once.
        ("words[1] == \"ab\" or words[1] == \"cd\"", Some(true)),
        (
            "words[0] == \"ab\" and words[1] == \"cd\" and words[2] == \"ef\"",
            Some(true),
        ),
        ("words[0] == \"ab\" and words[1] == \"ab\"", Some(false)),
        // Through a computed instance.
        ("first_word == \"ab\"", Some(true)),
        ("first_word == \"zz\"", Some(false)),
        // Bytes, as strings.
        ("raws[0] == [1]", Some(true)),
        ("raws[1] == [2]", Some(true)),
        ("raws.first == [2]", Some(false)),
        ("raws.last == [2]", Some(true)),
        // A place that the array does not have is no match.
        ("words[3] == \"ab\"", None),
        ("words[-1] == \"ab\"", None),
        ("raws[2] == [1]", None),
    ] {
        assert_eq!(of_texts(cond, input), expected, "{cond}");
    }
    // An array with no element has no first and no last.
    let none = b"\x00\x01\x02pqrs";
    assert_eq!(of_texts("n == 0", none), Some(true));
    assert_eq!(of_texts("words.first == \"ab\"", none), None);
    assert_eq!(of_texts("words.last == \"ab\"", none), None);
    assert_eq!(of_texts("words.first != \"ab\"", none), None);
    // The element at a place is the one read there, whatever follows it.
    for word in words(b"ab", 3) {
        // Each word is a letter twice.
        let doubled: Vec<u8> = word.iter().flat_map(|letter| [*letter; 2]).collect();
        let input = [&[word.len() as u8][..], &doubled, b"\x01\x02pqrs"].concat();
        for (place, letter) in word.iter().enumerate() {
            let cond = format!("words[{place}] == \"aa\"");
            let found = of_texts(&cond, &input);
            assert_eq!(found, Some(*letter == b'a'), "{cond} {word:?}");
        }
        let last = of_texts("words.last == \"aa\"", &input);
        assert_eq!(last, word.last().map(|letter| *letter == b'a'), "{word:?}");
    }
}

#[test]
fn an_element_that_is_a_string_of_another_structure_is_asked_of_that_structure() {
    let input = b"\x03abcdef\x01\x02pqrs";
    for (cond, expected) in [
        ("inner.names[0] == \"p\"", Some(true)),
        ("inner.names[1] == \"q\"", Some(true)),
        ("inner.names.first == \"q\"", Some(false)),
        ("inner.names.last == \"q\"", Some(true)),
        ("inner.second == \"q\"", Some(true)),
        ("inner.second == \"p\"", Some(false)),
        ("inner.names[2] == \"q\"", None),
        // In the array of an element of an array.
        ("inner.pieces[1].tag[0] == \"s\"", Some(true)),
        ("inner.pieces[0].tag[0] == \"s\"", Some(false)),
        ("inner.pieces[1].tag[1] == \"s\"", None),
    ] {
        assert_eq!(of_texts(cond, input), expected, "{cond}");
    }
    // A structure that is read after an array of the one above it asks
    // that one, as it asks it for any value.
    let above = |asked: &str| {
        let source = format!(
            "meta:\n  id: t\nseq:\n  - id: a\n    size: 1\n    repeat: expr\n    \
             repeat-expr: 2\n  - id: child\n    type: child\ntypes:\n  child:\n    seq:\n      \
             - id: x\n        size: '{asked} ? 2 : 1'\n"
        );
        data_of(&lowered(&source), &[1, 2, 9, 8])
    };
    for (asked, x) in [
        ("_parent.a[1] == [2]", "0908"),
        ("_parent.a[0] == [2]", "09"),
        ("_root.a.first == [1]", "0908"),
        ("_parent.a.last == [2]", "0908"),
        ("_root.a.last == [1]", "09"),
    ] {
        let expected = format!(r#"{{"a":["01","02"],"child":{{"x":"{x}"}}}}"#);
        assert_eq!(above(asked), expected, "{asked}");
    }
    assert_eq!(above("_parent.a[2] == [2]"), "no match");
    // A structure that asks later than it is read is not told which
    // constant an element is. One of an array that is read after it is not
    // read yet where the structure is, as a field that is not repeated.
    for asked in ["a[1] == [1]", "a.first == [1]", "a.last == [1]"] {
        let (unread, why) = unread_of(&asking_later(asked, ""));
        assert_eq!(unread, ["t::child/body"], "{asked}");
        assert_eq!(why, ["expr/field that is not read yet"], "{asked}");
    }
    // One of an array of a structure that is read after it is told by a
    // run ahead, which is told which constants are looked for: whoever
    // else compares the element.
    let other = "  - id: other\n    size: 1\n    if: holder.names[1] == [2]\n";
    for (asked, more, expected) in [
        ("holder.names[1] == [1]", "", [true, false, true]),
        ("holder.names[0] == [2]", "", [false, false, true]),
        ("holder.names.first == [1]", "", [true, true, false]),
        ("holder.names.last == [1]", "", [true, false, true]),
        ("holder.names.last != [1]", "", [false, true, false]),
        ("holder.names[1] == [1]", other, [true, false, true]),
    ] {
        let found = asking_later(asked, more);
        assert_eq!(unread_of(&found).0, [""; 0], "{asked}");
        assert_eq!(holds_later(&found), expected, "{asked}");
    }
}

#[test]
fn while_an_array_of_strings_is_read_its_elements_are_those_read_so_far() {
    // Strings that a zero ends, until one is empty, or the same as the
    // first after the first.
    let until = |cond: &str| {
        let fields = format!(
            "  - id: a\n    type: strz\n    encoding: ASCII\n    repeat: until\n    \
             repeat-until: {cond}\n"
        );
        lowered(&showing(&fields, "a.size", ""))
    };
    let twice = until("_ == \"\" or (_index > 0 and a.first == \"x\" and a.last == \"x\")");
    assert_eq!(shown(&twice, b"x\0y\0x\0\0"), Some(3));
    assert_eq!(shown(&twice, b"y\0x\0x\0\0"), Some(4));
    assert_eq!(shown(&twice, b"x\0\0"), Some(2));
    // The second element is looked for once it is read, and not before.
    let second = until("a[1] == \"y\"");
    assert_eq!(shown(&second, b"x\0y\0"), None);
    let second = until("_index > 0 and a[1] == \"y\"");
    assert_eq!(shown(&second, b"x\0y\0"), Some(2));
    assert_eq!(shown(&second, b"y\0x\0y\0z\0"), None);
    // What says how an element is read knows the elements before it.
    let fields = "  - id: a\n    size: '_index > 0 and a[0] == [1] ? 2 : 1'\n    repeat: expr\n    \
                  repeat-expr: 3\n";
    let sized = lowered(&showing(fields, "1", ""));
    assert_eq!(
        data_of(&sized, b"\x01aabbc"),
        r#"{"a":["01","6161","6262"],"x":"63"}"#
    );
    assert_eq!(
        data_of(&sized, b"\x02abcd"),
        r#"{"a":["02","61","62"],"x":"63"}"#
    );
}

#[test]
fn what_an_element_that_is_a_string_cannot_be_asked_yet_is_refused_by_name() {
    for (cond, at, construct) in [
        // It is no number.
        ("words[0] + 1 == 2", "t/x", "expr/element that is a string"),
        ("words[n]", "t/x", "expr/element that is a string"),
        // A constant of another sort.
        (
            "words[0] == [97, 98]",
            "t/x",
            "expr/a string compared with bytes",
        ),
        (
            "raws[0] == \"a\"",
            "t/x",
            "expr/bytes compared with a string",
        ),
        (
            "inner.names[0] == [97]",
            "t::inner",
            "expr/a string compared with bytes",
        ),
        (
            "words[n] == [97, 98]",
            "t/x",
            "expr/a string compared with bytes",
        ),
        // What a string is not asked.
        ("words[0].foo == 2", "t/x", "expr/element that is a string"),
    ] {
        let found = refused(&showing(TEXTS, &format!("({cond}) ? 1 : 0"), NAMED));
        assert_eq!(found, [format!("{at}: {construct}")], "{cond}");
    }
    // The last element, where the next one is read, is the one before.
    let fields = "  - id: a\n    size: '_index > 0 and a.last == [1] ? 2 : 1'\n    \
                  repeat: expr\n    repeat-expr: 3\n";
    let one = lowered(&showing(fields, "1", ""));
    assert_eq!(
        data_of(&one, b"\x01ab\x01c"),
        r#"{"a":["01","6162","01"],"x":"63"}"#
    );
    // Read again, an element would not know the one before it: they are
    // written down.
    let size = lowered(&showing(fields, "a[1].size", ""));
    assert_eq!(
        data_of(&size, b"\x01ab\x01cde"),
        r#"{"a":["01","6162","01"],"x":"6364"}"#
    );
    assert_eq!(
        data_of(&size, b"\x02\x01abcde"),
        r#"{"a":["02","01","6162"],"x":"63"}"#
    );
    // An array that is read after.
    let fields = "  - id: early\n    size: 'late[0] == [1] ? 2 : 1'\n  - id: late\n    size: 1\n    \
                  repeat: expr\n    repeat-expr: 2\n";
    assert_eq!(
        refused(&showing(fields, "1", "")),
        ["t/early: expr/field that is not read yet"]
    );
    // As many as can be read: a round that fails is no element.
    let fields = "  - id: a\n    size: 1\n    repeat: expr\n    repeat-expr: 2\n";
    let mut library = library(&showing(fields, "a[0] == [1] ? 2 : 1", ""));
    library.roots[0].seq[0].repeat = Some(Repeat::Many { min: 0 });
    assert_eq!(
        refused_of(&library),
        ["t/x: expr/element that is bytes of as many as read"]
    );
}

#[test]
fn an_element_that_is_a_string_costs_a_slot_for_each_place() {
    // The slots of every rule, and the operations of a run over so many
    // words.
    let cost = |cond: &str, count: u8| {
        let plan = lowered(&showing(TEXTS, &format!("({cond}) ? 1 : 0"), NAMED)).plan;
        let input = [&[count][..], &b"ab".repeat(count.into()), &[0; 300]].concat();
        let (answer, work) = plan::run_counted(&plan, &input);
        assert!(answer.unwrap().is_some());
        let slots: usize = plan.rules.iter().map(|rule| rule.slots).sum();
        (slots, work.ops)
    };
    for count in [1, 3, 5] {
        // The last element is the one that the field knows: no slot of its
        // own. An element at a place has one, and the array counts its
        // rounds in another: an operation for each, for each element, and
        // one before the first.
        let (last_slots, last_ops) = cost("words.last == \"ab\"", count);
        let (slots, ops) = cost("words[0] == \"ab\"", count);
        assert_eq!(slots, last_slots + 2);
        assert_eq!(ops, last_ops + 2 * u64::from(count) + 1);
        // The same place asked twice is kept once.
        let twice = cost("words[0] == \"ab\" and words.first != \"cd\"", count);
        let with_last = cost("words[0] == \"ab\" and words.last != \"cd\"", count);
        assert_eq!(twice, with_last);
        // Another place is one slot more, and one operation for each
        // element.
        let (more_slots, more_ops) = cost("words[0] == \"ab\" and words[4] != \"cd\"", 5);
        let (same_slots, same_ops) = cost("words[0] == \"ab\" and words[0] != \"cd\"", 5);
        assert_eq!(more_slots, same_slots + 1);
        assert_eq!(more_ops, same_ops + 5);
    }
}

#[test]
fn a_type_keeps_the_places_that_are_asked_of_its_own_arrays() {
    // Two types, each with an array of strings for first field: a place
    // asked of one is not kept by the other.
    let fields = "  - id: a\n    size: 1\n    repeat: expr\n    repeat-expr: 2\n  - id: inner\n    \
                  type: inner\n";
    let types = "types:\n  inner:\n    seq:\n      - id: a\n        size: 1\n        repeat: expr\n        \
                 repeat-expr: 2\n";
    let slots = |cond: &str| {
        let plan = lowered(&showing(fields, &format!("({cond}) ? 1 : 0"), types)).plan;
        let of = |name: &str| {
            plan.rules
                .iter()
                .find(|rule| rule.name == name)
                .unwrap()
                .slots
        };
        (of("t"), of("t::inner"))
    };
    let (first, inner) = slots("a.last == [1]");
    let asked = slots("a.last == [1] and inner.a[1] == [2]");
    // Two slots here for what the structure gives back, and whether it
    // has it; there, one for which constant an element is, one for the
    // place and one for the rounds.
    assert_eq!(asked, (first + 2, inner + 3));
    let found = shown(
        &lowered(&showing(
            fields,
            "(a.last == [1] and inner.a[1] == [2]) ? 1 : 0",
            types,
        )),
        &[7, 1, 5, 2],
    );
    assert_eq!(found, Some(1));
}

#[test]
fn a_rule_keeps_so_many_places_of_strings_at_most() {
    // As many places as a rule keeps values, less the slot that says which
    // constant an element is and the one that counts the rounds.
    let places = |count: usize| {
        let conds: Vec<String> = (0..count)
            .map(|place| format!("words[{place}] == \"ab\""))
            .collect();
        let fields = "  - id: words\n    type: str\n    size: 2\n    encoding: ASCII\n    \
                      repeat: eos\n";
        let rest = format!("instances:\n  all:\n    value: {}\n", conds.join(" and "));
        showing(fields, "all ? 0 : 0", &rest)
    };
    assert_eq!(refused(&places(MAX_KEPT - 2)), ["lowered"]);
    assert_eq!(
        refused(&places(MAX_KEPT - 1)),
        [format!("t: type/more than {MAX_KEPT} values kept")]
    );
}
