//! The two limits of a plan as a description meets them: the values a type
//! keeps and gives back, and how deep its numbers nest.
//!
//! Descriptions that need more than sixteen values in one type, or numbers
//! nested more than thirty-two deep, are lowered and read on bytes. The
//! bounds there are remain refusals, by name.

use trame_core::lower::{Lowered, MAX_KEPT, Unsupported, lower};
use trame_core::model::Library;
use trame_core::plan::{self, LEVEL_SLOTS, MAX_NESTING, Plan, SHALLOW};
use trame_ksy::import::import;

fn library(source: &str) -> Library {
    Library {
        roots: vec![import(source).unwrap()],
        imports: vec![vec![]],
    }
}

fn lowered(source: &str) -> Lowered {
    lower(&library(source)).unwrap_or_else(|refused| panic!("refused: {refused:?}"))
}

fn refused(source: &str) -> Vec<String> {
    match lower(&library(source)) {
        Ok(_) => vec!["lowered".into()],
        Err(refused) => refused.iter().map(Unsupported::to_string).collect(),
    }
}

/// Where a plan stops in these bytes and the fields it finds, as
/// `end: field start..end, ...`; `no match` when it does not match.
fn read(plan: &Plan, input: &[u8]) -> String {
    let Some(parsed) = plan::run(plan, input).unwrap() else {
        return "no match".into();
    };
    let spans = parsed.spans.iter().map(|span| {
        let name = &plan.fields[span.field as usize];
        format!("{name} {}..{}", span.start, span.end)
    });
    let spans: Vec<String> = spans.collect();
    format!("{}: {}", parsed.end, spans.join(", "))
}

/// The numbers of slots tried: on both sides of what a plan once allowed
/// and of each level that slots count for, up to the bound.
const COUNTS: [usize; 6] = [16, 17, 18, 24, 31, MAX_KEPT];

/// `count` lengths of one byte each, then a body of each length: the type
/// keeps every length until its body is read.
fn keeping(count: usize) -> String {
    let mut source = String::from("meta:\n  id: t\nseq:\n");
    for at in 0..count {
        source += &format!("  - id: len{at}\n    type: u1\n");
    }
    for at in 0..count {
        source += &format!("  - id: body{at}\n    size: len{at}\n");
    }
    source
}

/// Lengths for the bodies of [`keeping`], and what is read of them.
fn kept(count: usize) -> (Vec<u8>, String) {
    let lens: Vec<u8> = (0..count).map(|at| (at % 3) as u8).collect();
    let mut spans: Vec<String> = (0..count)
        .map(|at| format!("t/len{at} {at}..{}", at + 1))
        .collect();
    let mut end = count;
    for (at, len) in lens.iter().enumerate() {
        spans.push(format!("t/body{at} {end}..{}", end + *len as usize));
        end += *len as usize;
    }
    let input = [lens, vec![b'x'; end - count]].concat();
    (input, format!("{end}: {}", spans.join(", ")))
}

#[test]
fn a_type_keeps_as_many_values_as_its_fields_ask_for() {
    for count in COUNTS {
        let plan = lowered(&keeping(count)).plan;
        assert_eq!(plan.rules.len(), 1);
        assert_eq!(plan.rules[0].slots, count);
        // Past sixteen, the rule counts for deeper: one level for each
        // sixteen values more.
        assert_eq!(plan.rules[0].levels(), (count - 1) / LEVEL_SLOTS);
        let (input, expected) = kept(count);
        assert_eq!(read(&plan, &input), expected, "{count}");
        // Each length is its own: one that is longer moves what follows,
        // and the bytes run out.
        for at in [0, count / 2, count - 1] {
            let mut longer = input.clone();
            longer[at] += 1;
            assert_eq!(read(&plan, &longer), "no match", "{count}: {at}");
            longer.push(b'x');
            assert_ne!(read(&plan, &longer), "no match", "{count}: {at}");
            assert_ne!(read(&plan, &longer), expected, "{count}: {at}");
        }
    }
    // One more than a rule may keep is refused, by name.
    assert_eq!(
        refused(&keeping(MAX_KEPT + 1)),
        ["t: type/more than 32 values kept"]
    );
}

/// Two types that each read a `header` and ask it for half of `count`
/// values, one for the size of each of their bodies. The header reads one
/// byte and gives `count` values to its callers together.
fn giving(count: usize) -> String {
    let asking = |name: &str, values: std::ops::Range<usize>| {
        let mut source = format!("  {name}:\n    seq:\n      - id: header\n        type: header\n");
        for at in values {
            source += &format!("      - id: body{at}\n        size: header.v{at}\n");
        }
        source
    };
    let mut source = String::from(
        "meta:\n  id: t\nseq:\n  - id: one\n    type: one\n  - id: two\n    type: two\ntypes:\n",
    );
    source += &asking("one", 0..count / 2);
    source += &asking("two", count / 2..count);
    source += "  header:\n    seq:\n      - id: n\n        type: u1\n    instances:\n";
    for at in 0..count {
        source += &format!("      v{at}:\n        value: (n + {at}) % 3\n");
    }
    source
}

/// What is read by [`giving`] when its two headers hold these bytes, with
/// the bytes.
fn given(count: usize, first: u8, second: u8) -> (Vec<u8>, String) {
    let mut input = Vec::new();
    let mut spans = Vec::new();
    let halves = [
        ("one", first, 0..count / 2),
        ("two", second, count / 2..count),
    ];
    for (name, n, values) in halves {
        let start = input.len();
        input.push(n);
        let mut inside = vec![
            format!("t::{name}/header {start}..{}", start + 1),
            format!("t::header/n {start}..{}", start + 1),
        ];
        for at in values {
            let len = (n as usize + at) % 3;
            let from = input.len();
            input.extend(std::iter::repeat_n(b'x', len));
            inside.push(format!("t::{name}/body{at} {from}..{}", from + len));
        }
        spans.push(format!("t/{name} {start}..{}", input.len()));
        spans.append(&mut inside);
    }
    let expected = format!("{}: {}", input.len(), spans.join(", "));
    (input, expected)
}

#[test]
fn a_type_gives_back_as_many_values_as_its_callers_ask_for() {
    for count in COUNTS {
        let plan = lowered(&giving(count)).plan;
        let gives: Vec<usize> = plan.rules.iter().map(|rule| rule.gives.len()).collect();
        assert_eq!(gives, [0, 0, 0, count], "{count}");
        // The header keeps its one byte, and each caller its half.
        let slots: Vec<usize> = plan.rules.iter().map(|rule| rule.slots).collect();
        assert_eq!(slots, [0, count / 2, count - count / 2, 1], "{count}");
        for (first, second) in [(0, 0), (1, 2), (2, 0), (200, 100)] {
            let (input, expected) = given(count, first, second);
            assert_eq!(read(&plan, &input), expected, "{count}: {first} {second}");
            // The values are those of the header just read: with those of
            // the other one, the bodies end elsewhere.
            let (other, _) = given(count, second, first);
            if other.len() != input.len() {
                assert_ne!(read(&plan, &other), expected, "{count}");
            }
        }
    }
    // One more than a rule may give is refused, by name: no caller keeps
    // more than it may, and the header keeps one value.
    assert_eq!(
        refused(&giving(MAX_KEPT + 1)),
        ["t::header: type/more than 32 values given back"]
    );
}

/// A number written seven bits a byte, lowest first, as long as the high
/// bit of a byte is set and over `count` bytes at most, then as many bytes
/// as the number says. Each value is that of its byte and of the value
/// after it, so the first one holds them all, one inside the other.
fn groups(count: usize) -> String {
    let mut source = String::from("meta:\n  id: t\nseq:\n  - id: b0\n    type: u1\n");
    for at in 1..count {
        let before = at - 1;
        source += &format!("  - id: b{at}\n    type: u1\n    if: b{before} & 128 != 0\n");
    }
    source += "  - id: x\n    size: v0\ninstances:\n";
    for at in 0..count - 1 {
        let next = at + 1;
        source += &format!(
            "  v{at}:\n    value: '(b{at} & 127) + ((b{at} & 128) == 0 ? 0 : (v{next} << 7))'\n"
        );
    }
    let last = count - 1;
    source + &format!("  v{last}:\n    value: b{last} & 127\n")
}

/// What [`groups`] reads when the number is written in these bytes and is
/// followed by `rest` bytes.
fn grouped(number: &[u8], rest: usize) -> (Vec<u8>, String) {
    let value = (number.iter().rev()).fold(0, |value, byte| (value << 7) + (*byte as usize & 127));
    let mut spans: Vec<String> = (0..number.len())
        .map(|at| format!("t/b{at} {at}..{}", at + 1))
        .collect();
    let end = number.len() + value;
    spans.push(format!("t/x {}..{end}", number.len()));
    let input = [number, &vec![b'x'; rest]].concat();
    (input, format!("{end}: {}", spans.join(", ")))
}

#[test]
fn numbers_nest_as_deep_as_values_defined_by_one_another_ask_for() {
    let plan = lowered(&groups(10)).plan;
    assert_eq!(plan.rules.len(), 1);
    let rule = &plan.rules[0];
    // Its numbers nest deeper than a plan once allowed: deep enough to
    // count in the depth of the rule, which its operations alone do not
    // explain.
    assert_eq!((rule.slots, rule.levels()), (10, 0));
    assert!(rule.depth() > rule.body.nesting());
    let deepest = rule.depth() + SHALLOW - 1;
    assert!((33..=MAX_NESTING).contains(&deepest), "{deepest}");
    let numbers: [&[u8]; 9] = [
        &[0x00],
        &[0x03],
        &[0x7f],
        &[0x83, 0x00],
        &[0x82, 0x01],
        &[0xff, 0x01],
        &[0x80, 0x80, 0x01],
        &[0x81, 0x80, 0x80, 0x80, 0x00],
        &[0x85, 0x80, 0x80, 0x80, 0x80, 0x80, 0x80, 0x80, 0x80, 0x00],
    ];
    for number in numbers {
        let (input, expected) = grouped(number, 1 << 14);
        assert_eq!(read(&plan, &input), expected, "{number:02x?}");
        // With one byte fewer than the number says, nothing matches.
        let (short, expected) = grouped(number, 0);
        let end: usize = expected.split(':').next().unwrap().parse().unwrap();
        if end > number.len() {
            let mut short = [short, vec![b'x'; end - number.len() - 1]].concat();
            assert_eq!(read(&plan, &short), "no match", "{number:02x?}");
            short.push(b'x');
            assert_eq!(read(&plan, &short), expected, "{number:02x?}");
        }
    }
    // The tenth byte is the last, whatever its high bit says.
    let (input, _) = grouped(&[0x80; 10], 4);
    assert!(read(&plan, &input).starts_with("10: "));
}

#[test]
fn what_stops_a_value_that_nests_deep_is_the_bound_on_expressions() {
    // An expression is followed sixty-four deep through the values it
    // names, and a plan nests deeper than what that writes: a description
    // is stopped for its expressions, not for what its plan nests.
    type Shape = fn(usize) -> String;
    let shapes: [(&str, Shape); 3] = [
        ("sum", |next| format!("v{next} + 1")),
        ("five", |next| {
            format!("((((v{next} + 1) * 2) - 3) | 4) ^ 5")
        }),
        ("choice", |next| {
            format!("(n & 127) + ((n & 128) == 0 ? 0 : (v{next} << 7))")
        }),
    ];
    for (name, shape) in shapes {
        let chain = |length: usize| {
            let mut source = String::from(
                "meta:\n  id: t\nseq:\n  - id: n\n    type: u1\n  - id: x\n    size: v0\ninstances:\n",
            );
            for at in 0..length {
                source += &format!("  v{at}:\n    value: '{}'\n", shape(at + 1));
            }
            source + &format!("  v{length}:\n    value: n\n")
        };
        let lowers = |length: &usize| refused(&chain(*length)) == ["lowered"];
        let most = (1..40).take_while(lowers).count();
        assert!((8..40).contains(&most), "{name}: {most}");
        assert_eq!(
            refused(&chain(most + 1)),
            ["t/x: expr/nested more than 64 deep"],
            "{name}"
        );
        // The longest chain that is lowered is a plan that passes its
        // check, and reads.
        let plan = lowered(&chain(most)).plan;
        assert_eq!(plan.check(), Ok(()), "{name}");
        assert!(plan.rules[0].depth() + SHALLOW - 1 <= MAX_NESTING, "{name}");
        assert!(plan::run(&plan, &[0]).is_ok(), "{name}");
    }
}
