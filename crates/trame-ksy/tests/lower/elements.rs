//! Elements of an array that are written down as they are read: which are,
//! what is refused of them by name, and what it costs. The plans are run on
//! bytes by the reference engine. What Kaitai gives is said where a
//! description is refused.

use trame_core::json::json;
use trame_core::lower::{MAX_KEPT, Unsupported, lower};
use trame_core::model::{Library, Repeat};
use trame_core::plan::{self, Error, Plan};
use trame_ksy::import::import;

fn library(source: &str) -> Library {
    let source = format!("meta: {{id: t, endian: le, encoding: UTF-8}}\n{source}");
    Library::alone(import(&source).unwrap_or_else(|error| panic!("{error}\n{source}")))
}

/// The plan of a description, or why it is refused.
fn plan_of(library: &Library) -> Result<Plan, String> {
    let lowered = lower(library).map_err(|refused| {
        let refused = refused.iter().map(Unsupported::to_string);
        refused.collect::<Vec<_>>().join("; ")
    })?;
    Ok(lowered.plan)
}

/// The data that a description gives of these bytes, but for the computed
/// instances, or `no match`, or why it is refused.
fn read(source: &str, input: &[u8]) -> String {
    let library = library(source);
    let lowered = match lower(&library) {
        Ok(lowered) => lowered,
        Err(_) => return plan_of(&library).expect_err("a refusal"),
    };
    assert_eq!(lowered.unread, Vec::<String>::new(), "{source}");
    match plan::run(&lowered.plan, input).unwrap() {
        Some(parsed) => json(&lowered, &parsed, input).unwrap(),
        None => "no match".into(),
    }
}

const INPUT: &[u8] = b"zyxwvuts";

const SO_FAR: &str =
    "expr/array that is still being read, for a value worked out when it is asked for";

/// Three structures `x` that are written down, for the third asks for the
/// first: `a` and, where it asks, `c`. `first` is what it asks of it. Then
/// `z`, a byte that is there when `asked` holds.
fn three(first: &str, asked: &str, a: &str, rest: &str) -> String {
    format!(
        "seq:
  - {{id: x, type: p(_index), repeat: expr, repeat-expr: 3}}
  - {{id: z, type: u1, if: '{asked}'}}
types:
  p:
    params: [{{id: i, type: u1}}]
    seq: [{{id: a, type: {a}}}, {{id: c, type: u1, if: 'i == 2 and {first}'}}]
{rest}"
    )
}

/// The same where `a` is a byte, with these instances.
fn bytes(first: &str, asked: &str, instances: &str) -> String {
    let instances = format!("    instances: {{{instances}}}");
    three(&format!("_parent.x[0].{first}"), asked, "u1", &instances)
}

/// How many streams a plan makes: one for each array that is written down.
fn written_down(source: &str) -> usize {
    let plan = plan_of(&library(source)).unwrap_or_else(|refused| panic!("{refused}\n{source}"));
    format!("{:?}", plan.rules).matches("Make { make").count()
}

#[test]
fn an_array_is_written_down_only_where_its_elements_cannot_be_read_again() {
    // Whoever asks from outside, or for the one before, has it read again,
    // or kept.
    let plain = "seq:
  - {id: x, type: p(_index), repeat: expr, repeat-expr: 3}
  - {id: z, type: u1, if: 'x[0].a == 122 and x.last.c == 119'}
types:
  p: {params: [{id: i, type: u1}], seq: [{id: a, type: u1}, {id: c, type: u1, if: i == 2}]}";
    assert_eq!(written_down(plain), 0);
    let given = r#"{"x":[{"a":122},{"a":121},{"a":120,"c":119}],"z":118}"#;
    assert_eq!(read(plain, INPUT), given);
    let before = "seq:
  - {id: x, type: 'p(_index == 0 ? 0 : x[_index - 1].a)', repeat: expr, repeat-expr: 3}
types:
  p: {params: [{id: i, type: u1}], seq: [{id: a, type: u1}, {id: c, type: u1, if: i == 121}]}";
    assert_eq!(written_down(before), 0);
    // An array that an element asks for another of is, once, and another
    // array beside it is not.
    let asked = bytes("a == 122", "x[0].a == 122 and x.last.c == 119", "");
    assert_eq!(written_down(&asked), 1);
    assert_eq!(read(&asked, INPUT), given);
    let beside = asked.replace(
        "seq:\n  - {id: x",
        "seq:\n  - {id: y, type: u1, repeat: expr, repeat-expr: 2}\n  - {id: w, size: 0, if: 'y[0] == 122'}\n  - {id: x",
    );
    assert_eq!(written_down(&beside), 1);
}

#[test]
fn two_arrays_that_would_read_each_other_again_without_end_are_both_written_down() {
    // To read `x[0].l[0]` again takes what its structure is handed, which is
    // `x[0].l[0].v`: nothing but too many of them says that `l` is to be
    // written down too.
    let source = "seq:
  - {id: x, type: p(_index), repeat: expr, repeat-expr: 2}
  - {id: z, type: u1, if: 'x[1].l[0].w == 118'}
types:
  p:
    params: [{id: i, type: u1}]
    seq: [{id: a, type: u1}, {id: l, type: r(i), repeat: expr, repeat-expr: i + 1}]
  r:
    params: [{id: k, type: u1}]
    seq: [{id: v, type: u1}, {id: w, type: u1, if: 'k == 1 and _parent._parent.x[0].l[0].v == 121'}]";
    assert_eq!(written_down(source), 2);
    assert_eq!(
        read(source, INPUT),
        r#"{"x":[{"a":122,"l":[{"v":121}]},{"a":120,"l":[{"v":119,"w":118},{"v":117,"w":116}]}],"z":115}"#
    );
}

#[test]
fn an_element_that_is_not_there_is_no_match_and_only_where_it_is_asked_for() {
    let given = r#"{"x":[{"a":122},{"a":121},{"a":120,"c":119}],"z":118}"#;
    // Itself, and the one after, which are not read yet, and one that no
    // array has.
    for asked in ["i", "i + 1", "i - 3", "0 - 1", "7"] {
        let source = three(&format!("_parent.x[{asked}].a > 0"), "true", "u1", "");
        assert_eq!(read(&source, INPUT), "no match", "{asked}");
        let source = source.replace("i == 2 and", "i == 7 and");
        let given = r#"{"x":[{"a":122},{"a":121},{"a":120}],"z":119}"#;
        assert_eq!(read(&source, INPUT), given, "{asked}");
    }
    // A value that cannot be worked out, and one of another type than was
    // read.
    let divided = |at: usize| {
        let source = bytes("a > 0", "true", "n: {value: 6 / (a - 122)}");
        source.replace("_parent.x[0].a > 0", &format!("_parent.x[{at}].n < 9"))
    };
    assert_eq!(read(&divided(0), INPUT), "no match");
    assert_eq!(read(&divided(1), INPUT), given);
    let other = |at: usize| {
        format!(
            "seq:
  - {{id: x, type: {{switch-on: _index, cases: {{0: q, _: p(_index)}}}}, repeat: expr, repeat-expr: 3}}
types:
  p: {{params: [{{id: i, type: u1}}], seq: [{{id: a, type: u1}}, {{id: c, type: u1, if: 'i == 2 and _parent.x[{at}].as<q>.a > 0'}}]}}
  q: {{seq: [{{id: a, type: u1}}]}}"
        )
    };
    assert_eq!(
        read(&other(0), INPUT),
        r#"{"x":[{"a":122},{"a":121},{"a":120,"c":119}]}"#
    );
    assert_eq!(read(&other(1), INPUT), "no match");
    // One more than there are, where the last one is empty.
    let empty = |at: usize| {
        format!(
            "seq:
  - {{id: x, size: '_index < 2 ? 1 : x[0][0] - 122', repeat: until, repeat-until: _.length == 0}}
  - {{id: z, size: 'x[{at}].length'}}"
        )
    };
    assert_eq!(read(&empty(2), INPUT), r#"{"x":["7a","79",""],"z":""}"#);
    assert_eq!(read(&empty(3), INPUT), "no match");
    // Asked for in the end, by an instance that data alone asks for, it
    // leaves that instance out and no more.
    let later = |at: &str| {
        format!(
            "{}\ninstances:\n  j: {{pos: 'x[{at}].a - 119', type: u1}}",
            bytes("a == 122", "true", "")
        )
    };
    let with =
        |j: &str| format!(r#"{{"x":[{{"a":122}},{{"a":121}},{{"a":120,"c":119}}],"z":118{j}}}"#);
    assert_eq!(read(&later("0"), INPUT), with(r#","j":119"#));
    assert_eq!(read(&later("2"), INPUT), with(r#","j":121"#));
    assert_eq!(read(&later("3"), INPUT), with(""));
}

#[test]
fn what_an_element_says_of_its_array_is_not_written_down() {
    // Kaitai works it out when it is first asked for, by the third element
    // or by `z`, and writes `c` or `z` there: as each element ends, the
    // array has fewer, and another last one.
    let size = "n: {value: _parent.x.size}";
    let last = "n: {value: _parent.x.last.a}";
    let read_at = "n: {pos: _parent.x.size, type: u1}";
    let through = "m: {value: _parent.x.size}, n: {value: m + 1}";
    for (instance, n) in [(size, 2), (last, 121), (read_at, 120), (through, 3)] {
        let source = bytes(&format!("n == {n}"), "true", instance);
        assert_eq!(read(&source, INPUT), format!("t/x: {SO_FAR}"), "{instance}");
    }
    // The same through a structure between.
    let between = |instances: &str, asked: &str| {
        three(
            &format!("_parent.x[0].{asked}"),
            "true",
            "q",
            &format!(
                "    instances: {{{instances}}}\n  q: {{seq: [{{id: b, type: u1}}], instances: \
                 {{n: {{value: _parent._parent.x.size}}}}}}"
            ),
        )
    };
    for (instances, asked) in [("", "a.n == 2"), ("m: {value: a.n + 1}", "m == 3")] {
        let refused = read(&between(instances, asked), INPUT);
        assert_eq!(refused, format!("t/x: {SO_FAR}"), "{asked}");
    }
    // Or through what an instance holds.
    let held = three(
        "_parent.x[0].h.b == 120",
        "true",
        "u1",
        "    instances: {h: {pos: _parent.x.size, type: q}}\n  q: {seq: [{id: b, type: u1}]}",
    );
    assert_eq!(read(&held, INPUT), format!("t/x: {SO_FAR}"));
}

#[test]
fn what_an_element_asks_of_its_array_as_it_is_read_is_written_down() {
    // What its sequence asks for is worked out there, and what is read there
    // is what it is from then on: the first element has none before it, and
    // the second has one.
    let size = "n: {value: _parent.x.size}";
    let source = bytes("k.size == 0 and _parent.x[1].k == [120]", "true", size)
        .replace("[{id: a, type: u1}", "[{id: a, type: u1}, {id: k, size: n}");
    assert_eq!(
        read(&source, INPUT),
        r#"{"x":[{"a":122,"k":""},{"a":121,"k":"78"},{"a":119,"k":"7675","c":116}],"z":115}"#
    );
    // Through a structure between.
    let source = three(
        "_parent.x[0].k.size == 0",
        "true",
        "q",
        "  q: {seq: [{id: b, type: u1}], instances: {n: {value: _parent._parent.x.size}}}",
    )
    .replace("}, {id: c", "}, {id: k, size: a.n}, {id: c");
    assert_eq!(
        read(&source, INPUT),
        r#"{"x":[{"a":{"b":122},"k":""},{"a":{"b":121},"k":"78"},{"a":{"b":119},"k":"7675","c":116}],"z":115}"#
    );
    // Of another array, which is read whole, whenever it is asked for.
    let source = bytes(
        "n == 2 and _parent.x[1].m == 121",
        "true",
        "n: {value: _parent.y.size}, m: {value: _parent.y.last}",
    );
    let source = source.replacen(
        "seq:\n",
        "seq:\n  - {id: y, type: u1, repeat: expr, repeat-expr: 2}\n",
        1,
    );
    assert_eq!(
        read(&source, INPUT),
        r#"{"y":[122,121],"x":[{"a":120},{"a":119},{"a":118,"c":117}],"z":116}"#
    );
}

#[test]
fn a_value_used_at_once_and_later_is_refused_for_the_later_use() {
    // The two names say the same, and only one is asked for later.
    let source = "seq:
  - {id: x, type: p(_index), parent: _root, repeat: expr, repeat-expr: 3}
types:
  p:
    params: [{id: i, type: u1}]
    seq: [{id: a, type: u1}, {id: k, type: u1, if: _parent.x.size > 5}, {id: c, type: u1, if: 'i == 2 and _root.x[0].n == 2'}]
    instances: {n: {value: _root.x.size}}";
    assert_eq!(read(source, INPUT), format!("t/x: {SO_FAR}"));
    // Asked by one structure alone, once the array is read, it is no matter
    // for the array.
    let source = "seq:
  - {id: x, type: p(_index), repeat: expr, repeat-expr: 3}
  - {id: y, type: w}
types:
  p:
    params: [{id: i, type: u1}]
    seq: [{id: a, type: u1}, {id: c, type: u1, if: 'i == 2 and _root.x[0].a == 122'}]
    instances: {n: {value: _root.x.size}}
  w: {seq: [{id: k, type: p(0)}, {id: c, type: u1, if: k.n == 3}]}";
    assert_eq!(
        read(source, INPUT),
        r#"{"x":[{"a":122},{"a":121},{"a":120,"c":119}],"y":{"k":{"a":118},"c":117}}"#
    );
}

#[test]
fn two_types_of_one_array_are_handed_its_size_for_uses_of_their_own() {
    // One uses it in its sequence, and the other once something asks: then
    // it is 3 for Kaitai, as `z` asks, and was 1 as the second was read.
    let source = |asked: &str| {
        format!(
            "seq:
  - {{id: x, type: {{switch-on: _index % 2, cases: {{0: p(_index), 1: q}}}}, repeat: expr, repeat-expr: 3}}
  - {{id: z, type: u1, if: '{asked}'}}
types:
  p:
    params: [{{id: i, type: u1}}]
    seq: [{{id: a, type: u1}}, {{id: c, type: u1, if: 'i == 2 and _parent.x[0].as<p>.a == 122 and _parent.x.size == 2'}}]
  q: {{seq: [{{id: a, type: u1}}], instances: {{n: {{value: _parent.x.size}}}}}}"
        )
    };
    let refused = format!("t/x: {SO_FAR}");
    assert_eq!(read(&source("x[1].as<q>.n == 3"), INPUT), refused);
    assert_eq!(
        read(&source("true"), INPUT),
        r#"{"x":[{"a":122},{"a":121},{"a":120,"c":119}],"z":118}"#
    );
}

#[test]
fn an_element_before_whoever_asks_is_the_same_whenever_it_is_asked_for() {
    let asking = |place: &str, handed: &str| {
        format!(
            "seq:
  - {{id: x, type: p({handed}), repeat: expr, repeat-expr: 3}}
  - {{id: z, type: u1, if: 'x[1].n == 122 and x.last.n == 121'}}
types:
  p: {{params: [{{id: i, type: s1}}], seq: [{{id: a, type: u1}}], instances: {{n: {{value: '{place}', if: i > 0}}}}}}"
        )
    };
    let given = r#"{"x":[{"a":122},{"a":121},{"a":120}],"z":119}"#;
    assert_eq!(read(&asking("_parent.x[i - 1].a", "_index"), INPUT), given);
    // Where nothing says that it is before, it may be one that is not there
    // yet. Kaitai reads all of these, and `z` for the first three.
    for (place, handed) in [
        ("_root.x[i - 1].a", "_index"),
        ("_parent.x[i - 1].a", "_index + 0"),
        ("_parent.x[i - 0].a + 1", "_index"),
        ("_parent.x[i + 1].a", "_index"),
        ("_parent.x[1 - 1].a", "_index"),
        ("_parent.x[0].a", "_index"),
    ] {
        let refused = read(&asking(place, handed), INPUT);
        assert_eq!(refused, format!("t/x: {SO_FAR}"), "{place} {handed}");
    }
    // One type of two is not handed it.
    let two = |second: &str| {
        let ty = format!("{{switch-on: _index, cases: {{1: p({second}), _: p(_index)}}}}");
        let source = asking("_parent.x[i - 1].as<p>.a", "_index");
        let source = source.replace("p(_index),", &format!("{ty},"));
        source
            .replace("].n", "].as<p>.n")
            .replace("last.n", "last.as<p>.n")
    };
    assert_eq!(read(&two("_index"), INPUT), given);
    assert_eq!(read(&two("1"), INPUT), format!("t/x: {SO_FAR}"));
}

#[test]
fn an_element_of_an_array_around_another_is_one_that_may_come_later() {
    // `h` is handed 2 where `y` has one element: what is before the third is
    // the second, which is read next. Kaitai asks for it as the third is
    // read, and gives it `c`.
    let source = "seq:
  - {id: y, type: r(_index), repeat: expr, repeat-expr: 3}
types:
  r:
    params: [{id: i, type: u1}]
    seq:
      - {id: b, type: u1}
      - {id: h, type: p(i + 2), parent: _parent}
      - {id: c, type: u1, if: 'i == 2 and _parent.y[0].h.n == 120'}
  p: {params: [{id: i, type: u1}], seq: [{id: a, type: u1}], instances: {n: {value: '_parent.y[i - 1].b'}}}";
    assert_eq!(read(source, INPUT), format!("t/y: {SO_FAR}"));
}

#[test]
fn what_data_alone_asks_an_element_for_is_what_it_is_in_the_end() {
    // Each element, the first too, is read elsewhere where the last says.
    let source = bytes(
        "a == 122",
        "true",
        "j: {pos: '_parent.x[2].a - 120 + i', type: u1}",
    );
    assert_eq!(
        read(&source, INPUT),
        r#"{"x":[{"a":122,"j":122},{"a":121,"j":121},{"a":120,"c":119,"j":120}],"z":118}"#
    );
}

#[test]
fn what_depends_on_where_the_stream_stands_is_not_written_down() {
    // Kaitai asks for it when the third element does, after its first byte,
    // or for `z`, and gives `c`.
    let io = |value: &str| format!("n: {{value: {value}}}");
    for (instance, asked) in [
        (io("_io.pos"), "n == 3"),
        (io("'_io.eof ? 1 : 0'"), "n == 0"),
        (
            io("_io.pos + 1").replace("}", "}, m: {value: n + 1}"),
            "m == 5",
        ),
    ] {
        let source = bytes(asked, "true", &instance);
        assert_eq!(
            read(&source, INPUT),
            "t/x: instance/that depends on where the stream is, asked for from another \
             structure once it moved",
            "{instance}"
        );
    }
    // Asked for by the sequence of the element, it is where the stream
    // stands there.
    let source = bytes("n == 1", "true", &io("_io.pos")).replace(
        "[{id: a, type: u1}",
        "[{id: a, type: u1}, {id: k, size: 0, if: n > 9}",
    );
    assert_eq!(
        read(&source, INPUT),
        r#"{"x":[{"a":122},{"a":121},{"a":120,"c":119}],"z":118}"#
    );
    // And so is what is read at a place that is said, whatever moves.
    let source = bytes("n == 121", "true", "n: {pos: a - 121, type: u1}");
    assert_eq!(
        read(&source, INPUT),
        r#"{"x":[{"a":122,"n":121},{"a":121,"n":122},{"a":120,"c":119}],"z":118}"#
    );
}

#[test]
fn as_many_elements_as_can_be_read_are_not_written_down() {
    // The one that fails would have been.
    let source = bytes("a == 122", "true", "");
    let mut many = library(&source);
    many.roots[0].seq[0].repeat = Some(Repeat::Many { min: 0 });
    assert_eq!(
        plan_of(&many).unwrap_err(),
        "t/x: expr/element of the array it is in, other than the one before it"
    );
}

/// `count` structures of two bytes, each of which asks for the first and for
/// the one that is half as far, then a byte.
fn asking_far(count: usize) -> (String, Vec<u8>) {
    let source = format!(
        "seq:
  - {{id: x, type: p(_index), repeat: expr, repeat-expr: {count}}}
  - {{id: z, type: u1, if: x.last.b == 1}}
types:
  p:
    params: [{{id: i, type: u4}}]
    seq:
      - {{id: a, type: u1}}
      - {{id: b, type: u1, if: 'i == 0 or _parent.x[0].a == 7 and _parent.x[i / 2].b == 1'}}"
    );
    let input = [7, 1].repeat(count);
    (source, [input, vec![9]].concat())
}

#[test]
fn a_file_twice_as_long_takes_little_more_than_twice_the_steps() {
    let steps = |count: usize| {
        let (source, input) = asking_far(count);
        let plan = plan_of(&library(&source)).unwrap();
        let (answer, _, steps) = plan::run_bounded(&plan, &input, u64::MAX);
        assert_eq!(answer.unwrap().unwrap().end, input.len(), "{count}");
        steps
    };
    let found = [1000, 2000, 4000, 8000, 16000].map(steps);
    for (few, many) in found.iter().zip(&found[1..]) {
        assert!(*many < few * 5 / 2, "{found:?}");
    }
    // Far from the 128 million that going back one by one would take.
    assert!(found[4] < 16000 * 40, "{found:?}");
}

#[test]
fn every_element_is_found_from_every_other() {
    // The last asks for each in turn: `x[k].a` is `k`, for as many as there
    // are.
    let source = "seq:
  - {id: n, type: u1}
  - {id: x, type: p(_index), repeat: expr, repeat-expr: n + 1}
types:
  p:
    params: [{id: i, type: u1}]
    seq:
      - {id: a, type: u1}
      - {id: y, type: q(_index), repeat: expr, repeat-expr: 'i == _root.n ? i : 0'}
  q:
    params: [{id: k, type: u1}]
    seq: [{id: c, size: 0, if: '_parent._parent.x[k].a != k'}]";
    let library = library(source);
    let lowered = lower(&library).unwrap();
    for n in [0, 1, 2, 3, 4, 7, 8, 9, 40, 200] {
        let input: Vec<u8> = [n].into_iter().chain(0..=n).collect();
        let parsed = plan::run(&lowered.plan, &input).unwrap().expect("a match");
        let data = json(&lowered, &parsed, &input).unwrap();
        assert_eq!(data.matches("{}").count(), usize::from(n), "{n}: {data}");
        assert!(!data.contains("\"c\""), "{n}: {data}");
    }
}

#[test]
fn elements_of_a_byte_are_written_down_until_a_run_holds_too_many_bytes() {
    // 40 bytes for each: the bytes that a run may hold are 4 MiB and 16 for
    // each byte of the input. The first asks, so that no step is taken to
    // go back.
    let source = "seq:
  - {id: x, type: p(_index), repeat: eos}
types:
  p: {params: [{id: i, type: u4}], seq: [{id: a, type: u1}, {id: c, size: 0, if: 'i == 1 and _parent.x[0].a == 1'}]}";
    let plan = plan_of(&library(source)).unwrap();
    let run = |count: usize| {
        let input = vec![1; count];
        let answer = plan::run(&plan, &input);
        answer.map(|parsed| parsed.expect("a match").end)
    };
    assert_eq!(run(100_000), Ok(100_000));
    assert_eq!(
        run(300_000),
        Err(Error::TooMuchDecoded {
            most: plan::most_decoded(300_000)
        })
    );
}

#[test]
fn a_rule_keeps_a_slot_for_each_value_that_is_written_down() {
    // Of two types: neither gives back as many as a rule may keep.
    let source = |each: usize| {
        let all = |of: &str| {
            let one = |nth: usize| of.replace("NTH", &nth.to_string());
            (0..each).map(one).collect::<String>()
        };
        format!(
            "seq:
  - {{id: x, type: {{switch-on: _index, cases: {{0: a, 1: b, 2: c}}}}, repeat: expr, repeat-expr: 3}}
{}{}types:
  a:
    seq:
{}
  b:
    seq:
{}
  c: {{seq: [{{id: s, type: u1}}, {{id: k, size: 0, if: '_parent.x[0].as<a>.v0 == 1'}}]}}",
            all("  - {id: yNTH, size: 'x[0].as<a>.vNTH'}\n"),
            all("  - {id: zNTH, size: 'x[1].as<b>.vNTH'}\n"),
            all("      - {id: vNTH, type: u1}\n"),
            all("      - {id: vNTH, type: u1}\n"),
        )
    };
    let most = (1..MAX_KEPT / 2)
        .take_while(|each| plan_of(&library(&source(*each))).is_ok())
        .last()
        .expect("one value of each");
    assert!((10..MAX_KEPT / 2).contains(&most), "{most}");
    let input = [vec![1; 2 * most], vec![1], vec![1; 2 * most]].concat();
    let plan = plan_of(&library(&source(most))).unwrap();
    assert_eq!(plan::run(&plan, &input).unwrap().unwrap().end, input.len());
    assert_eq!(
        plan_of(&library(&source(most + 1))).unwrap_err(),
        format!("t: type/more than {MAX_KEPT} values kept")
    );
}

/// What computes a value from a field read after it, in the way that a plan
/// does not write where the value is asked for.
#[test]
fn what_a_value_made_of_a_field_read_later_cannot_be_made_of_is_refused() {
    let sources = [
        // An array: 122 in Kaitai, once it is read whole.
        "seq:
  - {id: x, type: p}
  - {id: l, type: u1, repeat: expr, repeat-expr: 3}
  - {id: z, type: u1, if: 'x.v == 123'}
types:
  p: {seq: [{id: a, type: u1}], instances: {v: {value: _root.l.size + _root.l.last + a - a}}}",
        // Its size as it is read: Kaitai keeps the first, 0.
        "seq:
  - {id: x, type: p}
  - {id: l, type: e, repeat: expr, repeat-expr: 3}
  - {id: z, type: u1, if: x.v == 3}
types:
  p: {seq: [{id: a, type: u1}], instances: {v: {value: _root.l.size}}}
  e: {seq: [{id: b, type: u1}, {id: c, type: u1, if: _root.x.v == 1}]}",
        // Asked for before the field is read: Kaitai has nothing there.
        "seq:
  - {id: x, type: p}
  - {id: z, type: u1, if: 'x.v == 121'}
  - {id: m, type: u1}
types:
  p: {seq: [{id: a, type: u1}], instances: {v: {value: _root.m}}}",
        // By the sequence of the structure itself: the same.
        "seq:
  - {id: x, type: p}
  - {id: m, type: u1}
  - {id: z, type: u1, if: x.v == 121}
types:
  p: {seq: [{id: a, type: u1}, {id: b, type: u1, if: v == 0}], instances: {v: {value: _root.m}}}",
        // Before the structure is read: the same, whatever the value.
        "seq:
  - {id: m, type: u1}
  - {id: z, type: u1, if: x.v == 122}
  - {id: x, type: p}
types:
  p: {seq: [{id: a, type: u1}], instances: {v: {value: _root.m}}}",
        "seq:
  - {id: m, type: u1}
  - {id: z, type: u1, if: x.v == 5}
  - {id: x, type: p}
  - {id: q, type: u1}
types:
  p: {seq: [{id: a, type: u1}], instances: {v: {value: '1 == 2 ? _root.q : 5'}}}",
        // Under a condition: 121 in Kaitai, or nothing where it says no.
        "seq:
  - {id: x, type: p}
  - {id: m, type: u1}
  - {id: z, type: u1, if: 'x.v == 121'}
types:
  p: {seq: [{id: a, type: u1}], instances: {v: {value: _root.m, if: a == 122}}}",
        // Where the structure may not be read, itself or one around it.
        "seq:
  - {id: n, type: u1}
  - {id: x, type: p, if: n == 1}
  - {id: m, type: u1}
  - {id: z, type: u1, if: x.v == 121}
types:
  p: {seq: [{id: a, type: u1}], instances: {v: {value: _root.m}}}",
        "seq:
  - {id: x, type: o}
  - {id: m, type: u1}
  - {id: z, type: u1, if: x.p.v == 121}
types:
  o: {seq: [{id: n, type: u1}, {id: p, type: p, if: n == 1}]}
  p: {seq: [{id: a, type: u1}], instances: {v: {value: _root.m}}}",
        // Where the stream stands, or what is read at a place.
        "seq:
  - {id: x, type: p}
  - {id: m, type: u1}
  - {id: z, type: u1, if: x.v == 2}
types:
  p: {seq: [{id: a, type: u1}], instances: {v: {value: _io.pos + _root.m - _root.m}}}",
        "seq:
  - {id: x, type: p}
  - {id: m, type: u1}
  - {id: z, type: u1, if: x.v == 122}
types:
  p: {seq: [{id: a, type: u1}], instances: {v: {pos: _root.m - 121, type: u1}}}",
        // The last of an array: 241 in Kaitai.
        "seq:
  - {id: x, type: p, repeat: expr, repeat-expr: 2}
  - {id: m, type: u1}
  - {id: z, type: u1, if: 'x[1].v == 241 and x.last.v == 241'}
types:
  p: {seq: [{id: a, type: u1}], instances: {v: {value: _root.m + a}}}",
        // A structure whose parent is said: 122 in Kaitai.
        "seq:
  - {id: k, type: h}
  - {id: x, type: p, parent: k}
  - {id: m, type: u1}
  - {id: z, type: u1, if: x.v == 122}
types:
  h: {seq: [{id: m, type: u1}]}
  p: {seq: [{id: a, type: u1}], instances: {v: {value: _parent.m + _root.m - _root.m}}}",
        // The same one structure further up: 242 in Kaitai.
        "seq:
  - {id: k, type: t2}
  - {id: x, type: o, parent: k}
  - {id: m, type: u1}
  - {id: z, type: u1, if: x.p.v == 242}
types:
  t2: {seq: [{id: m, type: u1}]}
  o: {seq: [{id: p, type: p}]}
  p: {seq: [{id: a, type: u1}], instances: {v: {value: _parent._parent.m + _root.m}}}",
        // One that the first type reads outside and inside itself.
        "seq:
  - {id: n, type: u1}
  - {id: x, type: p}
  - {id: m, type: u1}
  - {id: t, type: t, if: n == 122}
  - {id: z, type: u1, if: x.v == 120}
types:
  p: {seq: [{id: a, type: u1}], instances: {v: {value: _root.m}}}",
        "seq:
  - {id: n, type: u1}
  - {id: x, type: p}
  - {id: m, type: u1}
  - {id: t, type: t, if: n == 122}
  - {id: z, type: u1, if: x.v == 120}
types:
  p: {seq: [{id: a, type: u1}], instances: {v: {value: _parent.m}}}",
        // A structure as the value: 121 in Kaitai.
        "seq:
  - {id: x, type: p}
  - {id: s, type: h}
  - {id: z, type: u1, if: x.v.m == 121}
types:
  h: {seq: [{id: m, type: u1}]}
  p: {seq: [{id: a, type: u1}], instances: {v: {value: _root.s}}}",
        // One that is read twice, before the field and after it.
        "seq:
  - {id: x, type: p}
  - {id: m, type: u1}
  - {id: y, type: p}
  - {id: z, type: u1, if: 'x.v == 121 and y.v == 121'}
types:
  p: {seq: [{id: a, type: u1}], instances: {v: {value: _root.m}}}",
    ];
    for source in sources {
        let refused = read(source, INPUT);
        assert!(
            refused.contains("expr/field that is not read yet"),
            "{refused}\n{source}"
        );
    }
    // Beside one that is, both are named: nothing is lifted in part.
    let source = "seq:
  - {id: x, type: p}
  - {id: y, type: q}
  - {id: m, type: u1}
  - {id: z, type: u1, if: x.v == y.v}
types:
  p: {seq: [{id: a, type: u1}], instances: {v: {value: _root.m}}}
  q: {seq: [{id: a, type: u1}], instances: {v: {value: _root.m, if: a == 1}}}";
    let refused = "expr/field that is not read yet";
    assert_eq!(
        read(source, INPUT),
        format!("t/x: {refused}; t/y: {refused}")
    );
}

/// Values that ask for each other are followed as deep as an expression may
/// be, and within a number of steps.
#[test]
fn values_made_of_a_field_read_later_are_followed_within_bounds() {
    let source = |values: usize, each: &dyn Fn(usize) -> String| {
        let mut source = String::from(
            "seq:\n  - {id: x, type: p}\n  - {id: m, type: u1}\n  - {id: z, type: u1, if: x.v0 == 121}\ntypes:\n  p:\n    seq: [{id: a, type: u1}]\n    instances:\n",
        );
        for value in 0..values {
            source += &format!("      v{value}: {{value: '{}'}}\n", each(value));
        }
        source + &format!("      v{values}: {{value: _root.m}}\n")
    };
    let next = |value| format!("v{}", value + 1);
    let straight = r#"{"x":{"a":122},"m":121,"z":120}"#;
    assert_eq!(read(&source(20, &next), INPUT), straight);
    let refused = "expr/field that is not read yet";
    assert!(read(&source(62, &next), INPUT).contains(refused));
    assert!(read(&source(80, &next), INPUT).contains("nested more than 64 deep"));
    // Each asks twice for the next: fourteen of them ask 2^14 times.
    let twice = |value| format!("v{0} | v{0}", value + 1);
    assert_eq!(read(&source(5, &twice), INPUT), straight);
    assert!(read(&source(14, &twice), INPUT).contains(refused));
    assert!(read(&source(30, &twice), INPUT).contains("steps in one try"));
}
