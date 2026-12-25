//! An array asked while its elements are read, what an element is asked for
//! once it is read, and the elements that are written down for it: which
//! are, what is refused of them by name, and what it costs. What Kaitai
//! gives is said where a description is refused.

use trame_core::lower::MAX_KEPT;
use trame_core::model::Repeat;
use trame_core::plan::{self, Error};
use trame_testing::lowering::{found, library, lowered, made, read, refused};
use trame_testing::tables::table;
use trame_testing::tag;

/// Holds the data that a description gives of the eight bytes `zyxwvuts`,
/// 122 to 115, for each part that stands for `$`; or why it is refused:
/// `STILL` where the array is still being read.
#[track_caller]
fn letters(source: &str, lines: &str) {
    let still = "expr/array that is still being read, for a value worked out when it is asked for";
    table(&lines.replace("STILL", still), |cells| {
        let source = format!(
            "meta: {{id: t, endian: le, encoding: UTF-8}}{}",
            source.replace('$', cells[0])
        );
        match made(&library(&source)) {
            Ok(lowered) if lowered.unread.is_empty() => found(&lowered, b"zyxwvuts"),
            Ok(lowered) => {
                let why = lowered.why_unread[0]
                    .iter()
                    .map(ToString::to_string)
                    .collect::<Vec<_>>();
                format!(
                    "{} without {}: {}",
                    found(&lowered, b"zyxwvuts"),
                    lowered.unread[0],
                    why.join("; ")
                )
            }
            Err(refused) => refused.join("; "),
        }
    });
}

#[test]
fn what_an_element_says_of_its_array_is_worked_out_when_it_is_asked_for() {
    // Kaitai finds three elements, the last of which is 120, once all are
    // read. As each is read, there are fewer.
    letters(
        "
seq: [{id: x, type: p, repeat: expr, repeat-expr: 3}, {id: z, type: u1, if: '$'}]
types:
  p:
    seq: [{id: a, type: u1}]
    instances: {size: {value: _parent.x.size}, more: {value: size + 1}, last: {value: _parent.x.last.a}, at: {pos: _parent.x.size, type: q}}
  q: {seq: [{id: b, type: u1}]}
",
        r#"
        x.last.size == 3 => t/x: STILL
        x[0].size == 3 => t/z: STILL
        x.last.last == 120 => t/x: STILL
        x[1].last == 120 => t/z: STILL
        x.last.more == 4 => t/x: STILL
        # Through what an instance holds.
        x.last.at.b == 119 => t/x: STILL
        x[0].at.b == 119 => t/z: STILL
        # Asked for by nothing but the data, it is what it is in the end.
        true => {"x":[{"a":122,"at":{"b":119}},{"a":121,"at":{"b":119}},{"a":120,"at":{"b":119}}],"z":119}
        "#,
    );
    // An instance of the array itself, where the data alone asks for what
    // needs it: that one is left out, and what `x` holds is read as it is in
    // the end. The same through a structure between.
    let source = "
seq: [{id: x, type: p, repeat: expr, repeat-expr: 3}]
instances: {j: {pos: x.last.$ - 119, type: u1}}
types:
  p: {seq: [{id: a, type: r}], instances: {i: {pos: _parent.x.size, type: q}}}
  q: {seq: [{id: b, type: u1}]}
  r: {seq: [{id: b, type: u1}], instances: {h: {pos: _parent._parent.x.size, type: u1}}}
";
    letters(
        source,
        r#"
        i.b => {"x":[{"a":{"b":122,"h":119},"i":{"b":119}},{"a":{"b":121,"h":119},"i":{"b":119}},{"a":{"b":120,"h":119},"i":{"b":119}}]} without t/j: t/x: STILL
        a.h => {"x":[{"a":{"b":122,"h":119},"i":{"b":119}},{"a":{"b":121,"h":119},"i":{"b":119}},{"a":{"b":120,"h":119},"i":{"b":119}}]} without t/j: t/x: STILL
        "#,
    );
    // As the next one is read, by what ends the array, which has the element
    // by then, or by what the next one is handed.
    letters(
        "
seq: [{id: x, $}]
types: {p: {params: [{id: i, type: u1}], seq: [{id: a, type: u1}], instances: {n: {value: _parent.x.size}}}}
",
        "
        type: p(0), repeat: until, repeat-until: _.n == 3 => t/x: STILL
        type: 'p(_index == 0 ? 0 : x[_index - 1].n)', repeat: expr, repeat-expr: 3 => t/x: STILL
        ",
    );
    // In the array of another structure. `n` of `k` is asked for once `x` is
    // read, and `n` of its elements by nothing.
    letters(
        "
seq: [{id: y, type: w}, {id: z, type: u1, if: 'y.x[0].n == $'}]
types:
  p: {seq: [{id: a, type: u1}], instances: {n: {value: _parent.x.size}}}
  w: {seq: [{id: x, type: p, repeat: expr, repeat-expr: 3}]}
",
        "3 => t::w: STILL",
    );
    letters(
        "
seq: [{id: x, type: p, repeat: expr, repeat-expr: 3}, {id: y, type: w}]
types:
  p: {seq: [{id: a, type: u1}], instances: {n: {value: _root.x.size}}}
  w: {seq: [{id: k, type: p}, {id: c, type: u1, if: k.n == $}]}
",
        r#"3 => {"x":[{"a":122},{"a":121},{"a":120}],"y":{"k":{"a":119},"c":118}}"#,
    );
}

#[test]
fn what_an_element_says_of_its_array_goes_through_the_structures_between() {
    // Asked for where the element is read, it is what the array is then: the
    // first element has none before it.
    letters(
        "
seq: [{id: x, type: p, repeat: expr, repeat-expr: 2}, {id: z, type: u1, $}]
types:
  p: {seq: [{id: a, type: q}, {id: c, type: u1, if: a.n == 0}], instances: {m: {value: a.n + 1}}}
  q: {seq: [{id: b, type: u1}], instances: {n: {value: _parent._parent.x.size}}}
",
        r#"
        if: x.last.a.n == 2 => t/x: STILL
        if: x.last.m == 3 => t/x: STILL
        if: true => {"x":[{"a":{"b":122},"c":121},{"a":{"b":120}}],"z":119}
        "#,
    );
}

#[test]
fn what_is_the_same_once_an_element_is_read_is_still_given_back() {
    // What the sequence of an element asks for is asked for there, and so is
    // an instance that it names. Another array is read whole.
    letters(
        "
seq: [{id: y, type: u1, repeat: expr, repeat-expr: 2}, {id: x, type: p, repeat: expr, repeat-expr: 2}, {id: z, type: u1, if: '$'}]
types:
  p:
    seq: [{id: a, type: u1}, {id: c, type: u1, if: n == 121 and _parent.x.size > 0}]
    instances: {n: {pos: _parent.x.size, type: u1}, m: {value: _parent.y.size}, k: {value: _parent.y.last}}
",
        r#"
        x.last.c == 118 => {"y":[122,121],"x":[{"a":120,"n":122},{"a":119,"c":118,"n":121}],"z":117}
        x[0].m + x.last.m == 4 and x[1].k == 121 => {"y":[122,121],"x":[{"a":120,"n":122},{"a":119,"c":118,"n":121}],"z":117}
        "#,
    );
    // An element asked for by its place is the same once more are read.
    letters(
        "
seq: [{id: x, type: p(_index), repeat: expr, repeat-expr: 3}, {id: z, type: u1, if: x.last.n == $}]
types: {p: {params: [{id: i, type: u1}], seq: [{id: a, type: u1}], instances: {n: {value: 'i == 0 ? 0 : _parent.x[i - 1].a'}}}}
",
        r#"121 => {"x":[{"a":122},{"a":121},{"a":120}],"z":119}"#,
    );
}

/// Three structures, of a type of one byte or of `q`, the third of which
/// asks for what `$` says of another: `c` is there when it holds.
const ASKING: &str = "
seq: [{id: x, type: p(_index), repeat: expr, repeat-expr: 3}, {id: z, type: u1}]
types:
  p:
    params: [{id: i, type: u1}]
    seq: [{id: a, type: q}, {id: c, type: u1, if: 'i == 2 and _parent.$'}]
    instances:
      size: {value: _parent.x.size}
      last: {value: _parent.x.last.a.b}
      more: {value: size + 1}
      through: {value: a.n + 1}
      divided: {value: 6 / (a.b - 122)}
      pos: {value: _io.pos}
      eof: {value: '_io.eof ? 1 : 0'}
      after: {value: pos + 1}
  q: {seq: [{id: b, type: u1}], instances: {n: {value: _parent._parent.x.size}}}
";

#[test]
fn an_element_that_another_asks_for_is_one_that_is_read() {
    letters(
        ASKING,
        r#"
        x[0].a.b == 122 => {"x":[{"a":{"b":122}},{"a":{"b":121}},{"a":{"b":120},"c":119}],"z":118}
        x[0].a.b == 121 => {"x":[{"a":{"b":122}},{"a":{"b":121}},{"a":{"b":120}}],"z":119}
        # Itself, and the one after, which are not read yet, and one that no array has.
        x[i].a.b > 0 => no match
        x[i + 1].a.b > 0 => no match
        x[i - 3].a.b > 0 => no match
        x[0 - 1].a.b > 0 => no match
        x[7].a.b > 0 => no match
        # A value that cannot be worked out.
        x[0].divided < 9 => no match
        x[1].divided < 9 => {"x":[{"a":{"b":122}},{"a":{"b":121}},{"a":{"b":120},"c":119}],"z":118}
        # Kaitai works these out when the third element first asks, and writes `c`: as each element ends, the array has fewer, and another last one.
        x[0].size == 2 => t/x: STILL
        x[0].last == 121 => t/x: STILL
        x[0].more == 3 => t/x: STILL
        x[0].a.n == 2 => t/x: STILL
        x[0].through == 3 => t/x: STILL
        # And these, after its first byte.
        x[0].pos == 3 => t/x: instance/that depends on where the stream is, asked for from another structure once it moved
        x[0].eof == 0 => t/x: instance/that depends on where the stream is, asked for from another structure once it moved
        x[0].after == 4 => t/x: instance/that depends on where the stream is, asked for from another structure once it moved
        "#,
    );
    // One of another type than was read.
    letters(
        "
seq: [{id: x, type: {switch-on: _index, cases: {0: q, _: p(_index)}}, repeat: expr, repeat-expr: 3}]
types:
  p: {params: [{id: i, type: u1}], seq: [{id: a, type: u1}, {id: c, type: u1, if: 'i == 2 and _parent.x[$].as<q>.a > 0'}]}
  q: {seq: [{id: a, type: u1}]}
",
        r#"
        0 => {"x":[{"a":122},{"a":121},{"a":120,"c":119}]}
        1 => no match
        "#,
    );
    // One more than there are, where the last one is empty.
    letters(
        "
seq: [{id: x, size: '_index < 2 ? 1 : x[0][0] - 122', repeat: until, repeat-until: _.length == 0}, {id: z, size: 'x[$].length'}]
",
        r#"
        2 => {"x":["7a","79",""],"z":""}
        3 => no match
        "#,
    );
    // Asked for in the end, by an instance that data alone asks for, it
    // leaves that instance out and no more.
    letters(
        &(ASKING.replace('$', "x[0].a.b == 122")
            + "instances: {j: {pos: 'x[$].a.b - 119', type: u1}}\n"),
        r#"
        0 => {"x":[{"a":{"b":122}},{"a":{"b":121}},{"a":{"b":120},"c":119}],"z":118,"j":119}
        2 => {"x":[{"a":{"b":122}},{"a":{"b":121}},{"a":{"b":120},"c":119}],"z":118,"j":121}
        "#,
    );
    let missing = ASKING.replace('$', "x[0].a.b == 122")
        + "instances: {j: {pos: 'x[3].a.b - 119', type: u1}}\n";
    let data = read(&format!("meta: {{id: t}}{missing}"), b"zyxwvuts");
    assert!(
        data.starts_with(
            r#"{"x":[{"a":{"b":122}},{"a":{"b":121}},{"a":{"b":120},"c":119}],"z":118}"#
        ),
        "{data}"
    );
}

#[test]
fn what_an_element_asks_of_its_array_as_it_is_read_is_written_down() {
    // What its sequence asks for is worked out there, and what is read there
    // is what it is from then on: the first element has none before it, and
    // the second has one. The same through a structure between, for where
    // the stream stands, and for what is read at a place that is said.
    letters(
        &ASKING
            .replace(
                "{id: a, type: q}, {id: c",
                "{id: a, type: q}, {id: k, SAID}, {id: c",
            )
            .replace("SAID}", "size: $")
            .replace(
                "'i == 2 and _parent.$'",
                "'i == 2 and _parent.x[0].k.size == 0 and _parent.x[1].k == [120]'",
            ),
        r#"
        size} => {"x":[{"a":{"b":122},"k":""},{"a":{"b":121},"k":"78"},{"a":{"b":119},"k":"7675","c":116}],"z":115}
        a.n} => {"x":[{"a":{"b":122},"k":""},{"a":{"b":121},"k":"78"},{"a":{"b":119},"k":"7675","c":116}],"z":115}
        "#,
    );
    letters(
        "
seq: [{id: y, type: u1, repeat: expr, repeat-expr: 2}, {id: x, type: p(_index), repeat: expr, repeat-expr: 3}]
types:
  p:
    params: [{id: i, type: u1}]
    seq: [{id: a, type: u1}, {id: k, size: 0, if: pos > 9}, {id: c, type: u1, if: 'i == 2 and _parent.x[0].$'}]
    instances: {pos: {value: _io.pos}, at: {pos: a - 118, type: u1}, n: {value: _parent.y.size}, m: {value: _parent.y.last}}
",
        r#"
        pos == 3 => {"y":[122,121],"x":[{"a":120,"at":120},{"a":119,"at":121},{"a":118,"c":117,"at":122}]}
        at == 120 => {"y":[122,121],"x":[{"a":120,"at":120},{"a":119,"at":121},{"a":118,"c":117,"at":122}]}
        # Of another array, which is read whole, whenever it is asked for.
        n == 2 => {"y":[122,121],"x":[{"a":120,"at":120},{"a":119,"at":121},{"a":118,"c":117,"at":122}]}
        m == 121 => {"y":[122,121],"x":[{"a":120,"at":120},{"a":119,"at":121},{"a":118,"c":117,"at":122}]}
        "#,
    );
    // What data alone asks an element for is what it is in the end: each
    // element, the first too, is read elsewhere where the last says.
    letters(
        "
seq: [{id: x, type: p(_index), repeat: expr, repeat-expr: 3}]
types:
  p:
    params: [{id: i, type: u1}]
    seq: [{id: a, type: u1}, {id: c, type: u1, if: 'i == 2 and _parent.x[0].a == $'}]
    instances: {j: {pos: '_parent.x[2].a - 120 + i', type: u1}}
",
        r#"122 => {"x":[{"a":122,"j":122},{"a":121,"j":121},{"a":120,"c":119,"j":120}]}"#,
    );
}

#[test]
fn an_array_is_written_down_only_where_its_elements_cannot_be_read_again() {
    // Whoever asks from outside, or for the one before, has it read again,
    // or kept. An array that an element asks for another of is, once, and
    // another array beside it is not.
    let source = "
meta: {id: t}
seq: [{id: y, type: u1, repeat: expr, repeat-expr: 2}, {id: x, type: 'p(HANDED)', repeat: expr, repeat-expr: 3}, {id: z, type: u1, if: 'x[0].a == 120 and x.last.c == 117 and y[0] == 122'}]
types: {p: {params: [{id: i, type: u1}], seq: [{id: a, type: u1}, {id: c, type: u1, if: 'IF'}]}}
";
    for (handed, cond, count) in [
        ("_index", "i == 2", 0),
        ("_index == 0 ? 0 : x[_index - 1].a", "i == 119", 0),
        ("_index", "i == 2 and _parent.x[0].a == 120", 1),
    ] {
        let source = source.replace("HANDED", handed).replace("IF", cond);
        assert_eq!(written_down(&source), count, "{cond}");
        let given = r#"{"y":[122,121],"x":[{"a":120},{"a":119},{"a":118,"c":117}],"z":116}"#;
        assert_eq!(read(&source, b"zyxwvuts"), given, "{cond}");
    }
    // Two arrays that would read each other again without end are both
    // written down. To read `x[0].l[0]` again takes what its structure is
    // handed, which is `x[0].l[0].v`: nothing but too many of them says that
    // `l` is to be written down too.
    let source = "
meta: {id: t}
seq: [{id: x, type: p(_index), repeat: expr, repeat-expr: 2}, {id: z, type: u1, if: 'x[1].l[0].w == 118'}]
types:
  p: {params: [{id: i, type: u1}], seq: [{id: a, type: u1}, {id: l, type: r(i), repeat: expr, repeat-expr: i + 1}]}
  r: {params: [{id: k, type: u1}], seq: [{id: v, type: u1}, {id: w, type: u1, if: 'k == 1 and _parent._parent.x[0].l[0].v == 121'}]}
";
    assert_eq!(written_down(source), 2);
    assert_eq!(
        read(source, b"zyxwvuts"),
        r#"{"x":[{"a":122,"l":[{"v":121}]},{"a":120,"l":[{"v":119,"w":118},{"v":117,"w":116}]}],"z":115}"#
    );
    // As many elements as can be read are not: the one that fails would have
    // been.
    let mut many = library(&format!(
        "meta: {{id: t}}{}",
        ASKING.replace('$', "x[0].a.b == 122")
    ));
    many.roots[0].seq[0].repeat = Some(Repeat::Many { min: 0 });
    let refused = ["t/x: expr/element of the array it is in, other than the one before it"];
    assert_eq!(made(&many).unwrap_err(), refused);
}

/// How many streams a plan makes: one for each array that is written down.
fn written_down(source: &str) -> usize {
    format!("{:?}", lowered(source).plan.rules)
        .matches("Make { make")
        .count()
}

#[test]
fn a_value_used_at_once_and_later_is_refused_for_the_later_use() {
    // The two names say the same, and only one is asked for later: once the
    // array is read, or by another element.
    letters(
        "
seq: [{id: x, type: p(_index), parent: _root, repeat: expr, repeat-expr: 3}, {id: z, type: u1, $}]
types:
  p:
    params: [{id: i, type: u1}]
    seq: [{id: a, type: u1}, {id: k, type: u1, if: _parent.x.size > 5}, {id: c, type: u1, if: 'ASKED'}]
    instances: {n: {value: _root.x.size}}
"
        .replace("ASKED", "i == 2")
        .as_str(),
        "if: x.last.n == 3 => t/x: STILL",
    );
    letters(
        "
seq: [{id: x, type: p(_index), parent: _root, repeat: expr, repeat-expr: 3}]
types:
  p:
    params: [{id: i, type: u1}]
    seq: [{id: a, type: u1}, {id: k, type: u1, if: _parent.x.size > 5}, {id: c, type: u1, if: 'i == 2 and _root.x[0].n == $'}]
    instances: {n: {value: _root.x.size}}
",
        "2 => t/x: STILL",
    );
    // One type uses it in its sequence, and the other once something asks:
    // then it is 3 for Kaitai, as `z` asks, and was 1 as the second was read.
    letters(
        "
seq: [{id: x, type: {switch-on: _index % 2, cases: {0: p(_index), 1: q}}, repeat: expr, repeat-expr: 3}, {id: z, type: u1, if: '$'}]
types:
  p:
    params: [{id: i, type: u1}]
    seq: [{id: a, type: u1}, {id: c, type: u1, if: 'i == 2 and _parent.x[0].as<p>.a == 122 and _parent.x.size == 2'}]
  q: {seq: [{id: a, type: u1}], instances: {n: {value: _parent.x.size}}}
",
        r#"
        x[1].as<q>.n == 3 => t/x: STILL
        true => {"x":[{"a":122},{"a":121},{"a":120,"c":119}],"z":118}
        "#,
    );
}

#[test]
fn an_element_before_whoever_asks_is_the_same_whenever_it_is_asked_for() {
    // Where nothing says that it is before, it may be one that is not there
    // yet. Kaitai reads all of these, and `z` for the first three. One type
    // of two may not be handed it.
    let given = r#"{"x":[{"a":122},{"a":121},{"a":120}],"z":119}"#;
    let source = "
seq: [{id: x, type: HANDED, repeat: expr, repeat-expr: 3}, {id: z, type: u1, if: 'x[1].as<p>.n == 122 and x.last.as<p>.n == 121'}]
types: {p: {params: [{id: i, type: s1}], seq: [{id: a, type: u1}], instances: {n: {value: '$', if: i > 0}}}}
";
    letters(
        &source.replace("HANDED", "p(_index)"),
        &format!(
            "
            _parent.x[i - 1].a => {given}
            _root.x[i - 1].a => t/x: STILL
            _parent.x[i - 0].a + 1 => t/x: STILL
            _parent.x[i + 1].a => t/x: STILL
            _parent.x[1 - 1].a => t/x: STILL
            _parent.x[0].a => t/x: STILL
            "
        ),
    );
    letters(
        &source
            .replace('$', "_parent.x[i - 1].as<p>.a")
            .replace("HANDED", "$"),
        &format!(
            "
            p(_index + 0) => t/x: STILL
            {{switch-on: _index, cases: {{1: p(_index), _: p(_index)}}}} => {given}
            {{switch-on: _index, cases: {{1: p(1), _: p(_index)}}}} => t/x: STILL
            "
        ),
    );
    // One of an array around another may come later: `h` is handed 2 where
    // `y` has one element, and what is before the third is the second, which
    // is read next. Kaitai asks for it as the third is read, and gives it
    // `c`.
    letters(
        "
seq: [{id: y, type: r(_index), repeat: expr, repeat-expr: 3}]
types:
  r: {params: [{id: i, type: u1}], seq: [{id: b, type: u1}, {id: h, type: p(i + 2), parent: _parent}, {id: c, type: u1, if: 'i == 2 and _parent.y[0].h.n == $'}]}
  p: {params: [{id: i, type: u1}], seq: [{id: a, type: u1}], instances: {n: {value: '_parent.y[i - 1].b'}}}
",
        "120 => t/y: STILL",
    );
}

#[test]
fn a_file_twice_as_long_takes_little_more_than_twice_the_steps() {
    // Structures of two bytes, each of which asks for the first and for the
    // one that is half as far.
    let source = "
meta: {id: t}
seq: [{id: x, type: p(_index), repeat: expr, repeat-expr: COUNT}, {id: z, type: u1, if: x.last.b == 1}]
types:
  p:
    params: [{id: i, type: u4be}]
    seq: [{id: a, type: u1}, {id: b, type: u1, if: 'i == 0 or _parent.x[0].a == 7 and _parent.x[i / 2].b == 1'}]
";
    let found = [500, 1000, 2000, 4000].map(|count| {
        let input = [[7, 1].repeat(count), vec![9]].concat();
        let plan = lowered(&source.replace("COUNT", &count.to_string())).plan;
        let (answer, _, steps) = plan::run_bounded(&plan, &input, u64::MAX);
        assert_eq!(answer.unwrap().unwrap().end, input.len(), "{count}");
        steps
    });
    for (few, many) in found.iter().zip(&found[1..]) {
        assert!(*many < few * 5 / 2, "{found:?}");
    }
    // Far from the 8 million that going back one by one would take.
    assert!(found[3] < 4000 * 40, "{found:?}");
}

#[test]
fn every_element_is_found_from_every_other() {
    // The last asks for each in turn: `x[k].a` is `k`, for as many as there
    // are.
    let lowered = lowered(
        "
meta: {id: t}
seq: [{id: n, type: u1}, {id: x, type: p(_index), repeat: expr, repeat-expr: n + 1}]
types:
  p: {params: [{id: i, type: u1}], seq: [{id: a, type: u1}, {id: y, type: q(_index), repeat: expr, repeat-expr: 'i == _root.n ? i : 0'}]}
  q: {params: [{id: k, type: u1}], seq: [{id: c, size: 0, if: '_parent._parent.x[k].a != k'}]}
",
    );
    for n in [0, 1, 2, 3, 4, 7, 8, 9, 40, 200] {
        let data = found(&lowered, &[n].into_iter().chain(0..=n).collect::<Vec<u8>>());
        assert_eq!(data.matches("{}").count(), usize::from(n), "{n}: {data}");
        assert!(!data.contains("\"c\""), "{n}: {data}");
    }
}

#[tag(slow)]
#[test]
fn elements_of_a_byte_are_written_down_until_a_run_holds_too_many_bytes() {
    // An element that is written down is as long as what it reads and 40
    // bytes: of these, more than the 4 MiB, and 16 for each byte of the
    // input, that a run may hold. The first asks, so that no step is taken
    // to go back.
    let plan = lowered(
        "
meta: {id: t}
seq: [{id: x, type: p(_index), repeat: eos}]
types: {p: {params: [{id: i, type: u4be}], seq: [{id: a, type: u1}, {id: c, size: 0, if: 'i == 1 and _parent.x[0].a == 1'}]}}
",
    )
    .plan;
    let run =
        |count: usize| plan::run(&plan, &vec![1; count]).map(|parsed| parsed.expect("a match").end);
    assert_eq!(run(20_000), Ok(20_000));
    let most = plan::most_decoded(190_000);
    assert_eq!(run(190_000), Err(Error::TooMuchDecoded { most }));
}

#[test]
fn a_rule_keeps_a_slot_for_each_value_that_is_written_down() {
    // Of two types: neither gives back as many as a rule may keep.
    let source = |each: usize| {
        let all = |of: &str| {
            (0..each)
                .map(|nth| of.replace("NTH", &nth.to_string()))
                .collect::<String>()
        };
        let (first, second) = (
            all(", {id: yNTH, size: 'x[0].as<a>.vNTH'}"),
            all(", {id: zNTH, size: 'x[1].as<b>.vNTH'}"),
        );
        let values = all("{id: vNTH, type: u1}, ");
        format!(
            "{{meta: {{id: t}}, seq: [{{id: x, type: {{switch-on: _index, cases: {{0: a, 1: b, 2: c}}}}, repeat: expr, \
             repeat-expr: 3}}{first}{second}], types: {{a: {{seq: [{values}]}}, b: {{seq: [{values}]}}, c: {{seq: [{{id: s, \
             type: u1}}, {{id: k, size: 0, if: '_parent.x[0].as<a>.v0 == 1'}}]}}}}}}"
        )
    };
    let most = (1..MAX_KEPT / 2)
        .take_while(|each| refused(&source(*each)) == ["lowered"])
        .last()
        .unwrap();
    assert!((10..MAX_KEPT / 2).contains(&most), "{most}");
    let input = vec![1; 2 * most + 1 + 2 * most];
    assert_eq!(
        plan::run(&lowered(&source(most)).plan, &input)
            .unwrap()
            .unwrap()
            .end,
        input.len()
    );
    assert_eq!(
        refused(&source(most + 1)),
        [format!("t: type/more than {MAX_KEPT} values kept")]
    );
}

#[test]
fn what_a_value_made_of_a_field_read_later_cannot_be_made_of_is_refused() {
    // What computes `v` of `p` from a field read after it, in the way that a
    // plan does not write where the value is asked for: the fields, `v`, and
    // the field that is refused.
    let lines = "
        # An array: 122 in Kaitai, once it is read whole. Of its size as it is read, Kaitai keeps the first.
        {id: x, type: p}, {id: l, type: u1, repeat: expr, repeat-expr: 3}, {id: z, type: u1, if: x.v == 122}
            => value: _root.l.size + _root.l.last - 1 => t/x
        {id: x, type: p}, {id: l, type: e, repeat: expr, repeat-expr: 3}, {id: z, type: u1, if: x.v == 3}
            => value: _root.l.size => t/x
        # Asked for before the field is read, or before the structure is: Kaitai has nothing there, whatever the value.
        {id: x, type: p}, {id: z, type: u1, if: x.v == 121}, {id: m, type: u1} => value: _root.m => t/x
        {id: m, type: u1}, {id: z, type: u1, if: x.v == 122}, {id: x, type: p} => value: _root.m => t/z
        {id: z, type: u1, if: x.v == 5}, {id: x, type: p}, {id: m, type: u1} => value: '1 == 2 ? _root.m : 5' => t/z
        # Or by the sequence of the structure itself.
        {id: x, type: b}, {id: m, type: u1} => value: _root.m => t/x
        # Under a condition: 121 in Kaitai, or nothing where it says no.
        {id: x, type: p}, {id: m, type: u1}, {id: z, type: u1, if: x.v == 121} => value: _root.m, if: a == 122 => t/x
        # Where the structure may not be read, itself or one around it.
        {id: x, type: p, if: _io.size == 8}, {id: m, type: u1}, {id: z, type: u1, if: x.v == 121} => value: _root.m => t/x
        {id: x, type: o}, {id: m, type: u1}, {id: z, type: u1, if: x.p.v == 121} => value: _root.m => t/x
        # Where the stream stands, or what is read at a place.
        {id: x, type: p}, {id: m, type: u1}, {id: z, type: u1, if: x.v == 2} => value: _io.pos + _root.m - _root.m
            => t/x t/z: instance/that depends on where the stream is, asked for from another structure once it moved
        {id: x, type: p}, {id: m, type: u1}, {id: z, type: u1, if: x.v == 122} => pos: _root.m - 121, type: u1 => t/x
        # The last of an array: 241 in Kaitai.
        {id: x, type: p, repeat: expr, repeat-expr: 2}, {id: m, type: u1}, {id: z, type: u1, if: x.last.v == 241}
            => value: _root.m + a => t/x
        # A structure whose parent is said, one structure further up too.
        {id: k, type: h}, {id: x, type: p, parent: k}, {id: m, type: u1}, {id: z, type: u1, if: x.v == 122}
            => value: _parent.m + _root.m - _root.m => t/x
        {id: k, type: h}, {id: x, type: o, parent: k}, {id: m, type: u1}, {id: z, type: u1, if: x.p.v == 242}
            => value: _parent._parent.m + _root.m => t/x
        # One that the first type reads outside and inside itself.
        {id: x, type: p}, {id: m, type: u1}, {id: t, type: t, if: _io.size == 9}, {id: z, type: u1, if: x.v == 121}
            => value: _root.m => t/x
        {id: x, type: p}, {id: m, type: u1}, {id: t, type: t, if: _io.size == 9}, {id: z, type: u1, if: x.v == 121}
            => value: _parent.m => t/x
        # A structure as the value: 121 in Kaitai.
        {id: x, type: p}, {id: s, type: h}, {id: z, type: u1, if: x.v.m == 121} => value: _root.s => t/x
        # One that is read twice, before the field and after it.
        {id: x, type: p}, {id: m, type: u1}, {id: y, type: p}, {id: z, type: u1, if: 'x.v == 121 and y.v == 121'}
            => value: _root.m => t/x
        # Beside one that is, both are named: nothing is lifted in part.
        {id: x, type: g}, {id: y, type: p}, {id: m, type: u1}, {id: z, type: u1, if: x.v == y.v} => value: _root.m, if: a == 1 => t/x t/y
        ";
    table(lines, |cells| {
        let source = format!(
            "
meta: {{id: t}}
seq: [{}]
types:
  h: {{seq: [{{id: m, type: u1}}]}}
  p: {{seq: [{{id: a, type: u1}}], instances: {{v: {{{}}}}}}}
  b: {{seq: [{{id: a, type: u1}}, {{id: b, type: u1, if: v == 0}}], instances: {{v: {{value: _root.m}}}}}}
  g: {{seq: [{{id: a, type: u1}}], instances: {{v: {{value: _root.m}}}}}}
  o: {{seq: [{{id: n, type: u1, if: _io.size == 9}}, {{id: p, type: p, if: _io.size == 8}}]}}
  e: {{seq: [{{id: b, type: u1}}, {{id: c, type: u1, if: _root.x.as<p>.v == 1}}]}}
",
            cells[0], cells[1]
        );
        // What else reads `p` is there only where a field reads it: the
        // structure above is then one.
        let reads = |line: &&str| {
            line.starts_with("  p:")
                || !line.starts_with("  ")
                || cells[0].contains(&format!("type: {}", &line[2..3]))
        };
        let source = source.lines().filter(reads).collect::<Vec<_>>().join("\n");
        let refused = refused(&source)
            .into_iter()
            .map(|refused| refused.replace(": expr/field that is not read yet", ""));
        refused.collect::<Vec<_>>().join(" ")
    });
}

#[test]
fn values_made_of_a_field_read_later_are_followed_within_bounds() {
    // As deep as an expression may be, and within a number of steps. Each
    // may ask twice for the next: twelve of them ask 2^12 times.
    let values = |count: usize, each: &str| {
        let value = |at: usize| {
            format!(
                "v{at}: {{value: '{}'}}, ",
                each.replace("NEXT", &format!("v{}", at + 1))
            )
        };
        let values: String = (0..count).map(value).collect();
        let source = format!(
            "{{meta: {{id: t}}, seq: [{{id: x, type: p}}, {{id: m, type: u1}}, {{id: z, type: u1, if: x.v0 == 121}}], types: \
             {{p: {{seq: [{{id: a, type: u1}}], instances: {{{values}v{count}: {{value: _root.m}}}}}}}}}}"
        );
        made(&library(&source))
            .map(|lowered| found(&lowered, b"zyx"))
            .unwrap_or_else(|refused| refused.join("; "))
    };
    let given = r#"{"x":{"a":122},"m":121,"z":120}"#;
    for (count, each, expected) in [
        (20, "NEXT", given),
        (62, "NEXT", "expr/field that is not read yet"),
        (80, "NEXT", "nested more than 64 deep"),
        (5, "NEXT | NEXT", given),
        (12, "NEXT | NEXT", "expr/field that is not read yet"),
        (30, "NEXT | NEXT", "steps in one try"),
    ] {
        let found = values(count, each);
        assert!(found.contains(expected), "{count} {each}: {found}");
    }
}
