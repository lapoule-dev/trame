//! Values that a structure computes from what is read after it, or that it
//! is not there to give, written where they are asked for: by every engine.
//! The data in the tables is what the reader that Kaitai's compiler writes
//! gives.

use trame_testing::drawn::{Choices, drawn};
use trame_testing::engines::{agreed, parsers, read};
use trame_testing::lowering::{refused, refuses};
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
fn an_array_read_after_the_structure_is_known_once_it_is_whole() {
    reads(
        "
meta: {id: t}
seq: [{id: x, type: p}, {id: l, type: u1, repeat: expr, repeat-expr: 2}, {id: z, $}]
types:
  p: {seq: [{id: a, type: u1}], instances: {v: {value: _root.l.last}, w: {value: '_parent.l[a & 1] + _root.l.size'}}}
  q: {seq: [{id: b, type: u1, if: _root.x.v == 121}]}
",
        r#"
        # Both ends, a place that is worked out, and how many there are.
        size: x.v - 119 => 7a78797776 => {"x":{"a":122,"v":121,"w":122},"l":[120,121],"z":"7776"}
        type: u1, if: x.w == 122
            => 7a78797776 => {"x":{"a":122,"v":121,"w":122},"l":[120,121],"z":119}
        => 7b78797776 => {"x":{"a":123,"v":121,"w":123},"l":[120,121]}
        # From a structure read after it.
        type: q => 7a78797776 => {"x":{"a":122,"v":121,"w":122},"l":[120,121],"z":{"b":119}}
        => 7a78787776 => {"x":{"a":122,"v":120,"w":122},"l":[120,120],"z":{}}
        "#,
    );
}

#[test]
fn a_structure_or_what_it_keeps_may_be_the_value() {
    reads(
        "
meta: {id: t}
seq: [{id: x, type: p}, {id: s, type: h}, {id: z, type: u1, if: $}]
instances: {w: {value: s.b + 1}}
types:
  h: {seq: [{id: b, type: u1}, {id: c, type: u1}], instances: {far: {pos: 0, type: u1}, d: {value: b * 2}}}
  p: {seq: [{id: a, type: u1}], instances: {v: {value: _root.s}, i: {value: _root.w + a}, j: {value: _parent.s.far + _parent.s.d}}}
",
        r#"
        x.v.b == 121
            => 7a797877 =>
                {"x":{"a":122,"v":{"path":"s"},"i":244,"j":364},"s":{"b":121,"c":120,"far":122,"d":242},"z":119,"w":122}
        x.v.d == x.v.far + 120
            => 7a797877 =>
                {"x":{"a":122,"v":{"path":"s"},"i":244,"j":364},"s":{"b":121,"c":120,"far":122,"d":242},"z":119,"w":122}
        x.i == 244
            => 7a797877 =>
                {"x":{"a":122,"v":{"path":"s"},"i":244,"j":364},"s":{"b":121,"c":120,"far":122,"d":242},"z":119,"w":122}
        x.j == 364
            => 7a797877 =>
                {"x":{"a":122,"v":{"path":"s"},"i":244,"j":364},"s":{"b":121,"c":120,"far":122,"d":242},"z":119,"w":122}
        x.j == 365
            => 7a797877 =>
                {"x":{"a":122,"v":{"path":"s"},"i":244,"j":364},"s":{"b":121,"c":120,"far":122,"d":242},"w":122}
        "#,
    );
}

/// The condition of the instance is that of whoever asks: where it does not
/// hold, bytes are equal to nothing.
#[test]
fn an_instance_under_a_condition_is_written_out_with_it() {
    reads(
        "
meta: {id: t}
seq: [{id: x, type: p}, {id: m, size: 1}, {id: z, type: u1, if: $}]
types:
  p: {seq: [{id: a, type: u1}], instances: {v: {value: _root.m, if: 'a & 1 == 1 and _root.m[0] > 100'}}}
",
        r#"
        "x.v == [121]" => 7b7977 => {"x":{"a":123,"v":"79"},"m":"79","z":119}
        => 7a7977 => {"x":{"a":122},"m":"79"}
        => 7b0077 => {"x":{"a":123},"m":"00"}
        "x.v != [0] and x.v != [1]" => 7b0077 => {"x":{"a":123},"m":"00","z":119}
        "#,
    );
}

#[test]
fn an_element_of_an_array_is_asked_for_what_is_read_after_it() {
    reads(
        "
meta: {id: t}
seq: [{id: n, type: u1}, {id: x, type: o, repeat: expr, repeat-expr: n & 3}, {id: m, type: u1}, {id: z, type: u1, if: '$'}]
types:
  o: {seq: [{id: b, type: u1}, {id: p, type: p}]}
  p: {seq: [{id: a, type: u1}], instances: {v: {value: '_root.m + a * 2 + _parent.b * 4'}, w: {value: _root.m}}}
",
        r#"
        x.last.p.v == 21
            => 0201020303050607 =>
                {"n":2,"x":[{"b":1,"p":{"a":2,"v":13,"w":5}},{"b":3,"p":{"a":3,"v":23,"w":5}}],"m":5}
        x[0].p.v == 13
            => 0201020303050607 =>
                {"n":2,"x":[{"b":1,"p":{"a":2,"v":13,"w":5}},{"b":3,"p":{"a":3,"v":23,"w":5}}],"m":5,"z":6}
        x[n - 1].p.v == 23 and x.first.p.v == 13
            => 0201020303050607 =>
                {"n":2,"x":[{"b":1,"p":{"a":2,"v":13,"w":5}},{"b":3,"p":{"a":3,"v":23,"w":5}}],"m":5,"z":6}
        # One that the array has not is no match whatever its value is made of:
        # past its end, before it (Python counts from the last there), or none
        # at all.
        x[n - 1].p.w == 5
            => 0201020303050607 =>
                {"n":2,"x":[{"b":1,"p":{"a":2,"v":13,"w":5}},{"b":3,"p":{"a":3,"v":23,"w":5}}],"m":5,"z":6}
        x[n].p.w == 5 => 0201020303050607 => no match
        x[n - 3].p.w == 5 => 0201020303050607 => no match
        x.last.p.w == 5 => 0403050607 => no match
        x.first.p.v == 5 => 0403050607 => no match
        # It is not asked for where that is settled before.
        n == 4 or x.last.p.w == 5 => 0403050607 => {"n":4,"x":[],"m":3,"z":5}
        "#,
    );
}

/// A structure that is there is asked, and one that is not is no match.
#[test]
fn a_structure_under_a_condition_is_asked_for_what_is_read_after_it() {
    reads(
        "
meta: {id: t}
seq: [{id: n, type: u1}, {id: x, type: o, if: n > 1}, {id: m, type: u1}, {id: z, type: u1, if: $}]
types:
  o: {seq: [{id: b, type: u1}, {id: p, type: p, if: _parent.n > b}]}
  p: {seq: [{id: a, type: u1}], instances: {v: {value: _root.m}}}
",
        r#"
        x.p.v == 5 => 020104050607 => {"n":2,"x":{"b":1,"p":{"a":4,"v":5}},"m":5,"z":6}
        => 020104060607 => {"n":2,"x":{"b":1,"p":{"a":4,"v":6}},"m":6}
        => 0203050607 => no match
        => 01050607 => no match
        n > 1 and x.p.v == 5 => 01050607 => {"n":1,"m":5}
        "#,
    );
}

/// One that is read after what the value needs could be handed it, and
/// another of its type could not: both are asked in the same way.
#[test]
fn one_type_read_before_and_after_what_it_needs_is_asked_for_it() {
    reads(
        "
meta: {id: t}
seq: [{id: x, type: p}, {id: m, type: u1}, {id: y, type: p}, {id: ys, type: p, repeat: expr, repeat-expr: 2}, {id: z, $}]
types:
  p: {seq: [{id: a, type: u1}], instances: {w: {value: _root.m * 2}, v: {value: w + a}}}
  q: {seq: [{id: b, type: u1, if: _root.y.v == _root.ys.last.w + 3}]}
",
        r#"
        type: u1, if: 'x.v < y.v and y.v == ys[0].v - 1'
            => 010203040506 =>
                {"x":{"a":1,"w":4,"v":5},"m":2,"y":{"a":3,"w":4,"v":7},"ys":[{"a":4,"w":4,"v":8},{"a":5,"w":4,"v":9}],"z":6}
        type: q
            => 010203040506 =>
                {"x":{"a":1,"w":4,"v":5},"m":2,"y":{"a":3,"w":4,"v":7},"ys":[{"a":4,"w":4,"v":8},{"a":5,"w":4,"v":9}],"z":{"b":6}}
        => 010204040506 =>
            {"x":{"a":1,"w":4,"v":5},"m":2,"y":{"a":4,"w":4,"v":8},"ys":[{"a":4,"w":4,"v":8},{"a":5,"w":4,"v":9}],"z":{}}
        size: 'ys[1].v - 8'
            => 010203040506 =>
                {"x":{"a":1,"w":4,"v":5},"m":2,"y":{"a":3,"w":4,"v":7},"ys":[{"a":4,"w":4,"v":8},{"a":5,"w":4,"v":9}],"z":"06"}
        "#,
    );
}

/// `_root` is the outermost structure, and `_parent` the one that holds it.
#[test]
fn a_first_type_inside_itself_asks_for_what_is_read_after_a_structure() {
    reads(
        "
meta: {id: t}
seq: [{id: x, type: p}, {id: m, type: u1}, {id: t, type: t, if: _io.pos < 4}, {id: z, type: u1, if: x.v == 121}]
types: {p: {seq: [{id: a, type: u1}], instances: {v: {value: $}}}}
",
        r#"
        _root.m
            => 7a797877767574 =>
                {"x":{"a":122,"v":121},"m":121,"t":{"x":{"a":120,"v":121},"m":119,"z":118},"z":117}
        _parent.m
            => 7a797877767574 =>
                {"x":{"a":122,"v":121},"m":121,"t":{"x":{"a":120,"v":119},"m":119},"z":118}
        "#,
    );
}

/// What was read, as the fields say it: the values are worked out from it
/// here, whatever the order of the fields.
struct Known {
    x: [[usize; 2]; 2],
    m: usize,
    l: [usize; 2],
    s: usize,
}

type Term = (&'static str, fn(&Known, usize) -> usize);

const TERMS: [Term; 9] = [
    ("a", |known, at| known.x[at][1]),
    ("_parent.b", |known, at| known.x[at][0]),
    ("_root.m", |known, _| known.m),
    ("_parent._parent.m", |known, _| known.m),
    ("_root.l.size", |_, _| 2),
    ("_root.l.last", |known, _| known.l[1]),
    ("_root.l[a % 2]", |known, at| known.l[known.x[at][1] % 2]),
    ("_root.s.c", |known, _| known.s),
    ("_root.s.d", |known, _| known.s + 1),
];

/// A structure is asked for a sum of what is around it and in it, read
/// before it or after it: what is asked is what the fields that were read
/// say.
#[test]
fn a_value_is_the_same_wherever_what_it_is_made_of_is_read() {
    drawn(150, 40, |choices: &mut Choices| {
        let mut left = vec!["x", "m", "l", "s"];
        let mut order = Vec::new();
        while !left.is_empty() {
            order.push(left.remove(choices.below(left.len())));
        }
        let terms: Vec<_> = (0..1 + choices.below(3))
            .map(|_| TERMS[choices.below(TERMS.len())])
            .collect();
        let value = terms.iter().map(|term| term.0).collect::<Vec<_>>();
        let (asked, at) = [("first", 0), ("last", 1)][choices.below(2)];
        let fields = order.iter().map(|name| match *name {
            "x" => "{id: x, type: o, repeat: expr, repeat-expr: 2}",
            "m" => "{id: m, type: u1}",
            "l" => "{id: l, type: u1, repeat: expr, repeat-expr: 2}",
            _ => "{id: s, type: h}",
        });
        let source = format!(
            "
meta: {{id: t}}
seq: [{}, {{id: z, size: x.{asked}.p.v}}]
types:
  o: {{seq: [{{id: b, type: u1}}, {{id: p, type: p}}]}}
  p: {{seq: [{{id: a, type: u1}}], instances: {{v: {{value: '{}'}}}}}}
  h: {{seq: [{{id: c, type: u1}}], instances: {{d: {{value: c + 1}}}}}}
",
            fields.collect::<Vec<_>>().join(", "),
            value.join(" + "),
        );
        let mut few = || choices.below(4);
        let known = Known {
            x: [[few(), few()], [few(), few()]],
            m: few(),
            l: [few(), few()],
            s: few(),
        };
        let worth = |at| terms.iter().map(|term| term.1(&known, at)).sum::<usize>();
        let mut input = Vec::new();
        let mut data = Vec::new();
        for name in &order {
            let (read, said) = match *name {
                "x" => {
                    let element = |at: usize| {
                        let ([b, a], v) = (known.x[at], worth(at));
                        format!("{{\"b\":{b},\"p\":{{\"a\":{a},\"v\":{v}}}}}")
                    };
                    let said = format!("[{},{}]", element(0), element(1));
                    (known.x.concat(), said)
                }
                "m" => (vec![known.m], known.m.to_string()),
                "l" => (known.l.to_vec(), format!("{:?}", known.l).replace(' ', "")),
                _ => {
                    let c = known.s;
                    (vec![c], format!("{{\"c\":{c},\"d\":{}}}", c + 1))
                }
            };
            input.extend(read.iter().map(|byte| *byte as u8));
            data.push(format!("\"{name}\":{said}"));
        }
        input.extend(vec![0xaa; worth(at)]);
        data.push(format!("\"z\":\"{}\"", "aa".repeat(worth(at))));
        let given = agreed(&parsers(&source), &input);
        assert_eq!(
            given.unwrap(),
            format!("{{{}}}", data.join(",")),
            "{source}"
        );
    });
}

/// A value made of others that are made of others grows with each: past a
/// bound none is written out, and the description is refused.
#[test]
fn values_that_double_are_written_out_as_long_as_they_are_few() {
    let doubled = |times: usize| {
        let more = (1..=times).map(|at| format!("v{at}: {{value: v{0} + v{0}}}", at - 1));
        format!(
            "
meta: {{id: t}}
seq: [{{id: x, type: p}}, {{id: m, type: u1}}, {{id: z, type: u1, if: x.v{times} == 256}}]
types: {{p: {{seq: [{{id: a, type: u1}}], instances: {{v0: {{value: _root.m}}, {}}}}}}}
",
            more.collect::<Vec<_>>().join(", ")
        )
    };
    let data = agreed(&parsers(&doubled(8)), &[7, 1, 9]).unwrap();
    assert!(data.ends_with("\"m\":1,\"z\":9}"), "{data}");
    let kept = ["t/x: expr/field that is not read yet"];
    assert_eq!(refused(&doubled(12)), kept);
}

#[test]
fn a_value_that_is_asked_for_too_early_is_refused() {
    refuses(
        "
meta: {id: t}
seq: [{id: x, type: p}, $]
instances: {j: {value: x.v}, k: {value: y.u}}
types:
  p: {seq: [{id: a, type: u1}], instances: {v: {value: _root.l.size}, w: {value: _root.m}, u: {value: '1 == 2 ? _root.m : 5'}}}
  q: {seq: [{id: b, type: u1, if: _root.x.v == 1}]}
",
        "
        # Of an array while it is read: Kaitai keeps what it is then.
        {id: l, type: u1, repeat: until, repeat-until: x.v == 1} => t/x: expr/field that is not read yet
        {id: l, type: q, repeat: expr, repeat-expr: 2} => t/x: expr/field that is not read yet
        # By an instance, which may be asked for at any time.
        {id: l, type: u1, repeat: expr, repeat-expr: 2}, {id: z, type: u1, if: j == 2} => t/x: expr/field that is not read yet
        # One that is read before what it needs, where the other is not.
        {id: m, type: u1}, {id: z, type: u1, if: 'y.w == 1'}, {id: y, type: p} => t/z: expr/field that is not read yet
        # What the value is does not say whether there is one to ask.
        {id: z, type: u1, if: k == 5}, {id: y, type: p}, {id: m, type: u1} => t/z: expr/field that is not read yet
        ",
    );
}
