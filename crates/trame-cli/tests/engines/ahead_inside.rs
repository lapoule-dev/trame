//! Structures inside themselves whose instances ask the structure around
//! them for what it has not read yet, by every engine: each level reads
//! itself ahead, and nothing does while it is read ahead. The data in the
//! table is what the reader that Kaitai's compiler writes gives.

use trame_cli::Failed;
use trame_core::plan::{Error, most_steps, run_bounded};
use trame_testing::drawn::{Choices, drawn};
use trame_testing::engines::{agreed, parsers, read};
use trame_testing::lowering::lowered;
use trame_testing::tables::{bytes, table};

/// Holds what every engine reads: `part => bytes => data`, the part being
/// what stands for `$` in the description.
#[track_caller]
fn reads(source: &str, lines: &str) {
    table(lines, |cells| match cells {
        [part, input] => read(&source.replace('$', part), &bytes(input)),
        _ => panic!("so many cells: {cells:?}"),
    });
}

#[test]
fn a_structure_inside_itself_asks_the_one_around_it_for_what_comes_later() {
    reads(
        "
meta: {id: t}
seq: [{id: x, type: p(0)}, {id: z, type: u1}]
types: {$}
",
        r#"
        # One inside the other, and one after the other.
        p: {params: [{id: d, type: u1}], seq: [{id: a, type: u1}, {id: i, type: p(d + 1), repeat: expr, repeat-expr: a}, {id: m, type: u1}], instances: {far: {pos: _parent.as<p>.m, type: u1, if: d > 0}}}
            => 0201000300010002040506 =>
                {"x":{"a":2,"i":[{"a":1,"i":[{"a":0,"i":[],"m":3,"far":2}],"m":0,"far":1},{"a":1,"i":[{"a":0,"i":[],"m":2,"far":0}],"m":4,"far":1}],"m":5},"z":6}
        # What is there once the array is whole, and what the structure that
        # is two levels above has later.
        p: {params: [{id: d, type: u1}], seq: [{id: a, type: u1}, {id: i, type: p(d + 1), repeat: expr, repeat-expr: a}, {id: m, type: u1}], instances: {far: {pos: '_parent.as<p>.i[1].m', type: u1, if: d == 1}, up: {pos: _parent.as<p>._parent.as<p>.m, type: u1, if: d == 2}}}
            => 0201000300010002040506 =>
                {"x":{"a":2,"i":[{"a":1,"i":[{"a":0,"i":[],"m":3,"up":1}],"m":0,"far":0},{"a":1,"i":[{"a":0,"i":[],"m":2,"up":1}],"m":4,"far":0}],"m":5},"z":6}
        # Another type between, which asks for nothing itself.
        p: {params: [{id: d, type: u1}], seq: [{id: a, type: u1}, {id: i, type: q(d), if: a > 0}, {id: m, type: u1}], instances: {far: {pos: _parent.as<q>._parent.as<p>.m, type: u1, if: d > 0}}}, q: {params: [{id: d, type: u1}], seq: [{id: b, type: u1}, {id: i, type: p(d + 1)}]}
            => 01070108000304050607 =>
                {"x":{"a":1,"i":{"b":7,"i":{"a":1,"i":{"b":8,"i":{"a":0,"m":3,"far":0}},"m":4,"far":3}},"m":5},"z":6}
        # Two types that both ask.
        p: {params: [{id: d, type: u1}], seq: [{id: a, type: u1}, {id: i, type: q(d + 1), if: a > 0}, {id: m, type: u1}], instances: {far: {pos: _parent.as<q>.m, type: u1, if: d > 0}}}, q: {params: [{id: d, type: u1}], seq: [{id: b, type: u1}, {id: i, type: p(d + 1)}, {id: m, type: u1}], instances: {far: {pos: _parent.as<p>.m, type: u1}}}
            => 0107010800030405060708 =>
                {"x":{"a":1,"i":{"b":7,"i":{"a":1,"i":{"b":8,"i":{"a":0,"m":3,"far":0},"m":4,"far":3},"m":5,"far":4},"m":6,"far":5},"m":7},"z":8}
        "#,
    );
}

/// Parts that hold others, with another type between or not: each asks the
/// one around it for how many it holds and for what it ends with.
const PARTS: &str = "
meta: {id: t}
seq: [{id: top, type: part(0)}]
types:
  part:
    params: [{id: d, type: u1}]
    seq:
      - {id: n, type: u1}
      - {id: in, type: 'INSIDE', repeat: expr, repeat-expr: n}
      - {id: m, type: u1}
    instances: {far: {pos: 'UP.m + UP.in.size', type: u1, if: d > 0}}
  between: {params: [{id: d, type: u1}], seq: [{id: part, type: part(d)}]}
";

/// A part and all it holds, drawn: its bytes are added to `input`.
struct Part {
    inside: Vec<Part>,
    ends: u8,
}

impl Part {
    fn drawn(choices: &mut Choices, levels: usize, input: &mut Vec<u8>) -> Part {
        let count = if levels == 0 { 0 } else { choices.below(4) };
        input.push(count as u8);
        let inside = (0..count).map(|_| Part::drawn(choices, levels - 1, input));
        let inside = inside.collect();
        let ends = choices.below(8) as u8;
        input.push(ends);
        Part { inside, ends }
    }

    /// The data of the part, inside this one.
    fn data(&self, around: Option<&Part>, between: bool, input: &[u8]) -> String {
        let inside = self.inside.iter().map(|part| {
            let data = part.data(Some(self), between, input);
            match between {
                true => format!("{{\"part\":{data}}}"),
                false => data,
            }
        });
        let inside = inside.collect::<Vec<_>>().join(",");
        let far = around.and_then(|around| {
            let at = usize::from(around.ends) + around.inside.len();
            Some(format!(",\"far\":{}", input.get(at)?))
        });
        let (count, ends) = (self.inside.len(), self.ends);
        let far = far.unwrap_or_default();
        format!("{{\"n\":{count},\"in\":[{inside}],\"m\":{ends}{far}}}")
    }
}

#[test]
fn each_of_the_structures_inside_one_another_has_what_is_read_after_it() {
    let written = [
        ("part(d + 1)", "_parent.as<part>"),
        ("between(d + 1)", "_parent.as<between>._parent.as<part>"),
    ];
    let known =
        written.map(|(inside, up)| parsers(&PARTS.replace("INSIDE", inside).replace("UP", up)));
    drawn(200, 60, |choices: &mut Choices| {
        let between = choices.below(2) == 1;
        let mut input = Vec::new();
        let top = Part::drawn(choices, 4, &mut input);
        let data = agreed(&known[usize::from(between)], &input).unwrap();
        assert_eq!(
            data,
            format!("{{\"top\":{}}}", top.data(None, between, &input))
        );
    });
}

/// What is at some level is read once for each level around it and once more,
/// and not twice as many times for each.
#[test]
fn a_structure_twice_as_deep_takes_no_more_than_four_times_the_steps() {
    let plan = lowered(
        &PARTS
            .replace("INSIDE", "part(d + 1)")
            .replace("UP", "_parent.as<part>"),
    )
    .plan;
    // One inside the other, so deep, around 100 that hold nothing.
    let nested = |deep: usize| {
        let inside = [vec![100], vec![0; 200]].concat();
        [vec![1; deep], inside, vec![0; deep + 1]].concat()
    };
    let steps = [10, 20, 40, 80].map(|deep| {
        let input = nested(deep);
        let (answer, _, steps) = run_bounded(&plan, &input, u64::MAX);
        assert_eq!(answer.unwrap().unwrap().end, input.len(), "{deep}");
        steps
    });
    for (one, two) in steps.iter().zip(&steps[1..]) {
        assert!(*two < one * 4, "{steps:?}");
    }
}

#[test]
fn one_too_deep_or_too_long_for_a_run_is_an_error() {
    let parsers = parsers(
        &PARTS
            .replace("INSIDE", "part(d + 1)")
            .replace("UP", "_parent.as<part>"),
    );
    let deep = [vec![1; 5000], vec![0; 5001]].concat();
    // At a level that a run does reach, enough to read as many times.
    let part = [vec![100], vec![0; 201]].concat();
    let long = [vec![1; 100], vec![200], part.repeat(200), vec![0; 101]].concat();
    for parser in &parsers {
        assert_eq!(parser.parse(&deep), Err(Failed::Run(Error::TooDeep)));
        let most = most_steps(long.len());
        assert_eq!(
            parser.parse(&long),
            Err(Failed::Run(Error::TooManySteps { most }))
        );
    }
}
