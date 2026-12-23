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
    // Numbers are compared as a plan keeps them: signed, 64 bits wide.
    let wide = [&[2][..], &[0xff; 8], &[1, 0, 0, 0, 0, 0, 0, 0]].concat();
    assert_eq!(holds(&counted("u8"), "a.max == 1", &wide), Some(true));
    assert_eq!(holds(&counted("u8"), "a.min == -1", &wide), Some(true));
    let all = "a.min == 0xffff_ffff_ffff_ffff";
    assert_eq!(holds(&counted("u8"), all, &wide), Some(true));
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
        // The order of strings and of bytes, and floats, are not kept.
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
        ("type: f4", "a.max", "expr/array: max of floats"),
        ("type: piece", "a.min", "expr/array: min of structures"),
        // What an array has no method for.
        ("type: u1", "a.sum", "expr/array: sum"),
        ("type: u1", "a.min.foo", "expr/method: foo"),
        // The least of strings is no number to ask anything of, nor is
        // that of numbers a string.
        (
            "type: strz\n    encoding: ASCII",
            "a.min == \"b\" ? 1 : 0",
            "expr/array: min of strings",
        ),
        (
            "type: u1",
            "a.max == \"b\" ? 1 : 0",
            "expr/a number compared with a string",
        ),
    ] {
        assert_eq!(of(ty, value), [format!("t/x: {construct}")], "{ty} {value}");
    }
    // An element that is read again does not know what was kept when it
    // was first read.
    let wider = "  - id: n\n    type: u1\n  - id: a\n    repeat: expr\n    repeat-expr: n\n    \
                 type:\n      switch-on: '_index == 0 ? 0 : a.max > 9 ? 1 : 0'\n      cases:\n        \
                 0: u1\n        1: u2\n";
    assert_eq!(
        refused(&showing(wider, "a[1]", "")),
        ["t/x: expr/array: max of the array it is in, while an element is read again"]
    );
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
