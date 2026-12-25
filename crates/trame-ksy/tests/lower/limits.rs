//! The two limits of a plan as a description meets them: the values a type
//! keeps and gives back, and how deep its numbers nest.
//!
//! Descriptions that need more than sixteen values in one type, or numbers
//! nested more than thirty-two deep, are lowered and read on bytes. The
//! bounds there are remain refusals, by name.

use trame_core::lower::MAX_KEPT;
use trame_core::plan::{self, LEVEL_SLOTS, MAX_NESTING, SHALLOW};
use trame_testing::drawn::drawn;
use trame_testing::lowering::{data_of, lowered, numbered, refused, shown};
use trame_testing::tag;

/// The numbers of slots tried: on both sides of what a plan once allowed and
/// of each level that slots count for, up to the bound.
const COUNTS: [usize; 6] = [16, 17, 18, 24, 31, MAX_KEPT];

/// Fields `x`, each of a size that `name` and its number name.
fn bodies(sizes: std::ops::Range<usize>, name: &str) -> String {
    numbered(sizes, "", &format!(", {{id: x, size: {name}#}}"))
}

/// These numbers, as [`shown`] says them.
fn said(sizes: impl Iterator<Item = usize>) -> String {
    sizes
        .map(|size| size.to_string())
        .collect::<Vec<_>>()
        .join(",")
}

#[test]
fn a_type_keeps_as_many_values_as_its_fields_ask_for() {
    // As many lengths of one byte each, then a body of each length: the type
    // keeps every length until its body is read.
    let keeping = |count: usize| {
        format!(
            "{{meta: {{id: t}}, seq: [{}{}]}}",
            numbered(0..count, ", ", "{id: len#, type: u1}"),
            bodies(0..count, "len")
        )
    };
    for count in COUNTS {
        let lowered = lowered(&keeping(count));
        let [rule] = &lowered.plan.rules[..] else {
            panic!("{count}")
        };
        // Past sixteen, the rule counts for deeper: one level for each
        // sixteen values more.
        assert_eq!(
            (rule.slots, rule.levels()),
            (count, (count - 1) / LEVEL_SLOTS)
        );
        let lens: Vec<u8> = (0..count).map(|at| (at * 7 % 10) as u8).collect();
        assert_eq!(
            shown(&lowered, &lens),
            said((0..count).map(|at| at * 7 % 10)),
            "{count}"
        );
        assert_eq!(data_of(&lowered, &lens), "no match");
    }
    assert_eq!(
        refused(&keeping(MAX_KEPT + 1)),
        ["t: type/more than 32 values kept"]
    );
}

#[test]
fn a_type_gives_back_as_many_values_as_its_callers_ask_for() {
    // Two types that each read a `header` and ask it for half of the values,
    // one for the size of each of their bodies. The header reads one byte and
    // gives them all.
    let giving = |count: usize| {
        let asking = |values| {
            format!(
                "{{seq: [{{id: header, type: header}}{}]}}",
                bodies(values, "header.v")
            )
        };
        format!(
            "{{meta: {{id: t}}, seq: [{{id: one, type: one}}, {{id: two, type: two}}], types: {{one: {}, two: {}, header: {{seq: [{{id: n, type: u1}}], instances: {{{}}}}}}}}}",
            asking(0..count / 2),
            asking(count / 2..count),
            numbered(0..count, ", ", "v#: {value: (n + #) % 3}")
        )
    };
    for count in COUNTS {
        let lowered = lowered(&giving(count));
        // The header keeps its one byte, and each caller its half.
        let rules = lowered
            .plan
            .rules
            .iter()
            .map(|rule| (rule.gives.len(), rule.slots));
        assert_eq!(
            rules.collect::<Vec<_>>(),
            [(0, 0), (0, count / 2), (0, count - count / 2), (count, 1)]
        );
        let sizes = |n: usize, values: std::ops::Range<usize>| values.map(move |at| (n + at) % 3);
        for (first, second) in [(0, 0), (1, 2), (2, 1), (200, 7)] {
            let one: Vec<usize> = sizes(first, 0..count / 2).collect();
            let input = [
                &[first as u8][..],
                &vec![b'x'; one.iter().sum()],
                &[second as u8],
            ]
            .concat();
            let expected = said(one.into_iter().chain(sizes(second, count / 2..count)));
            assert_eq!(
                shown(&lowered, &input),
                expected,
                "{count}: {first} {second}"
            );
        }
    }
    // One more than a rule may give is refused, by name: no caller keeps more
    // than it may, and the header keeps one value.
    assert_eq!(
        refused(&giving(MAX_KEPT + 1)),
        ["t::header: type/more than 32 values given back"]
    );
}

#[tag(drawn)]
#[test]
fn numbers_nest_as_deep_as_values_defined_by_one_another_ask_for() {
    // A number written seven bits a byte, lowest first, as long as the high
    // bit of a byte is set and over ten bytes at most. Each value is that of
    // its byte and of the value after it, so the first one holds them all,
    // one inside the other.
    let count = 10;
    let mut source = "{meta: {id: t}, seq: [{id: b0, type: u1}".to_string();
    for at in 1..count {
        source += &format!(", {{id: b{at}, type: u1, if: b{} & 128 != 0}}", at - 1);
    }
    source += ", {id: x, size: '(v0 & 9223372036854775807) % 251'}], instances: {";
    for at in 0..count - 1 {
        source += &format!(
            "v{at}: {{value: '(b{at} & 127) + ((b{at} & 128) == 0 ? 0 : (v{} << 7))'}}, ",
            at + 1
        );
    }
    let lowered = lowered(&format!(
        "{source}v{}: {{value: b{} & 127}}}}}}",
        count - 1,
        count - 1
    ));
    let [rule] = &lowered.plan.rules[..] else {
        panic!("{}", lowered.plan.rules.len())
    };
    // Its numbers nest deeper than a plan once allowed: deep enough to count
    // in the depth of the rule, which its operations alone do not explain.
    assert_eq!((rule.slots, rule.levels()), (count, 0));
    assert!(rule.depth() > rule.body.nesting());
    let deepest = rule.depth() + SHALLOW - 1;
    assert!((33..=MAX_NESTING).contains(&deepest), "{deepest}");
    // Nine bytes are 63 bits.
    drawn(300, 12, |c| {
        let more = c.below(9);
        let mut number: Vec<u8> = (0..more).map(|_| c.byte() | 0x80).collect();
        number.push(c.byte() & 0x7f);
        let value = number
            .iter()
            .rev()
            .fold(0, |value, byte| (value << 7) + (u64::from(*byte) & 127));
        assert_eq!(
            shown(&lowered, &number),
            (value % 251).to_string(),
            "{number:02x?}"
        );
    });
    // The tenth byte is the last, whatever its high bit says.
    assert_eq!(shown(&lowered, &[0x80; 10]), "0");
}

#[test]
fn what_stops_a_value_that_nests_deep_is_the_bound_on_expressions() {
    // An expression is followed sixty-four deep through the values it names,
    // and a plan nests deeper than what that writes: a description is stopped
    // for its expressions, not for what its plan nests.
    for shape in [
        "NEXT + 1",
        "((((NEXT + 1) * 2) - 3) | 4) ^ 5",
        "(n & 127) + ((n & 128) == 0 ? 0 : (NEXT << 7))",
    ] {
        let chain = |length: usize| {
            let one = format!("v#: {{value: '{}'}}, ", shape.replace("NEXT", "v#+"));
            let values = numbered(0..length, "", &one);
            format!(
                "{{meta: {{id: t}}, seq: [{{id: n, type: u1}}, {{id: x, size: v0}}], instances: {{{values}v{length}: {{value: n}}}}}}"
            )
        };
        let most = (1..40)
            .take_while(|length| refused(&chain(*length)) == ["lowered"])
            .count();
        assert!((8..40).contains(&most), "{shape}: {most}");
        assert_eq!(
            refused(&chain(most + 1)),
            ["t/x: expr/nested more than 64 deep"],
            "{shape}"
        );
        // The longest chain that is lowered is a plan that passes its check,
        // and reads.
        let plan = lowered(&chain(most)).plan;
        assert_eq!(plan.check(), Ok(()), "{shape}");
        assert!(
            plan.rules[0].depth() + SHALLOW - 1 <= MAX_NESTING,
            "{shape}"
        );
        assert!(plan::run(&plan, &[0]).is_ok(), "{shape}");
    }
}
