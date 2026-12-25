//! What trame refuses by name, where it once gave another value than
//! Kaitai, and what it reads that it once refused.

use std::sync::Arc;

use trame_core::computed::Known;
use trame_core::expr::Expr;
use trame_core::json::found;
use trame_core::lower::lower;
use trame_core::model::tree::Tree;
use trame_core::model::{Attr, Library, Process, Switch, What};
use trame_core::plan::run;
use trame_ksy::check::{Refused, check_alone, check_from};
use trame_ksy::import::import;
use trame_ksy::load::load;
use trame_testing::directory::Directory;
use trame_testing::lowering::{data_of, library, lowered, made, refuses};
use trame_testing::tables::table;

const ELSEWHERE: &str =
    "instance/that depends on where the stream is, asked for from another structure once it moved";
const BEGUN: &str =
    "instance/that depends on where the stream is, asked for by a field that is begun";
const UNSETTLED: &str =
    "instance/that depends on where the stream is, asked for before by a field that may not ask";

/// Holds what is refused of descriptions with these fields, one field to an
/// item, and these other keys: `lowered` when nothing is. The refusals above
/// are said by their names.
#[track_caller]
fn asks(keys: &str, lines: &str) {
    let lines = lines
        .replace("ELSEWHERE", ELSEWHERE)
        .replace("BEGUN", BEGUN)
        .replace("UNSETTLED", UNSETTLED);
    refuses(
        &format!("{{meta: {{id: t, endian: le}}, seq: [$], {keys}}}\n"),
        &lines,
    );
}

#[test]
fn a_structure_is_asked_where_its_stream_stands_once_it_moved() {
    // Where `l` ended is not where the stream stands once more was read:
    // Kaitai says where it stands then, and a plan does not know it.
    asks(
        "instances: {far: {value: l.w + 1}}, types: {l: {seq: [{id: b, size: 2}], instances: {w: {value: _io.pos}, twice: {value: w + w}, over: {value: _io.eof}}}}",
        "
        {id: l, type: l}, {id: z, size: l.w} => lowered
        {id: l, type: l}, {id: a, type: u1}, {id: z, size: l.w} => t/z: ELSEWHERE
        {id: l, type: l}, {id: a, type: u1}, {id: z, size: far} => t/z: ELSEWHERE
        {id: l, type: l}, {id: a, type: u1}, {id: z, size: l.twice} => t/z: ELSEWHERE
        {id: l, type: l}, {id: a, type: u1}, {id: z, type: u1, if: not l.over} => t/z: ELSEWHERE
        # Known from there on, when what comes first asks in any case: it may
        # not under a condition.
        {id: l, type: l}, {id: a, type: u1, if: l.w == 2}, {id: z, size: l.w} => lowered
        {id: l, type: l}, {id: a, type: u1, if: 'l.b[0] == 9 and l.w == 2'}, {id: z, size: l.w} => t/z: ELSEWHERE
        # The last element alone was just read.
        {id: l, type: l, repeat: expr, repeat-expr: 2}, {id: z, size: l.last.w} => lowered
        {id: l, type: l, repeat: expr, repeat-expr: 2}, {id: z, size: l.first.w} => t/z: ELSEWHERE
        {id: l, type: l, repeat: expr, repeat-expr: 2}, {id: z, size: 'l[0].w'} => t/z: ELSEWHERE
        {id: l, type: l, repeat: expr, repeat-expr: 2}, {id: a, type: u1}, {id: z, size: l.last.w} => t/z: ELSEWHERE
        ",
    );
    // So is an instance that is read there, for each value it is asked for.
    asks(
        "types: {l: {seq: [{id: b, type: u1}], instances: {r: {pos: _io.pos, type: u1}, more: {value: r + 1}}}}",
        "
        {id: l, type: l}, {id: a, type: u1}, {id: z, size: l.r}, {id: y, size: l.more} => t/y: ELSEWHERE; t/z: ELSEWHERE
        {id: l, type: l}, {id: z, size: l.r}, {id: y, size: l.more} => t/y: ELSEWHERE
        ",
    );
    // Every value that is given back is refused, and not the first alone.
    asks(
        "types: {l: {seq: [{id: b, size: 2}], instances: {k: {value: _io.pos.to_s}}}}",
        "{id: l, type: l}, {id: a, type: u1}, {id: z, size: l.k.length}, {id: y, size: l.k.to_i} => t/y: ELSEWHERE; t/z: ELSEWHERE",
    );
}

#[test]
fn a_structure_above_or_beside_is_asked_where_its_stream_stands() {
    let keys = |m: &str| {
        format!(
            "instances: {{w: {{value: _io.pos}}, more: {{value: w + 1}}, over: {{value: _io.eof}}}}, types: {{
              l: {{seq: [{{id: b, size: 2}}], instances: {{w: {{value: _io.pos}}}}}}, m: {{seq: [{m}]}}, n: {{seq: [{{id: b, type: u1}}, {{id: m, type: m}}]}},
              p: {{params: [{{id: p, type: l}}], seq: [{{id: b, type: u1}}, {{id: z, size: p.w}}]}},
              q: {{params: [{{id: p, type: l}}], seq: [{{id: b, type: u1, if: 'p.b[0] == 9 and p.w == 2'}}, {{id: y, size: _parent.l.w}}]}}}}"
        )
    };
    // Below, once `m` has read something or not: what is there, what is
    // worked out from it, and whether it is at its end.
    let lines = |of: &str| format!("{{id: a, type: u1}}, {{id: m, type: m}} => {of}");
    for asked in [
        "size: _parent.w",
        "size: _parent.more",
        "type: u1, if: not _parent.over",
    ] {
        asks(&keys(&format!("{{id: z, {asked}}}")), &lines("lowered"));
        asks(
            &keys(&format!("{{id: b, type: u1}}, {{id: z, {asked}}}")),
            &lines("t/m: ELSEWHERE"),
        );
    }
    asks(
        &keys("{id: z, size: _parent.w}, {id: y, size: _parent.w}"),
        &lines("lowered"),
    );
    asks(
        &keys("{id: z, size: _root.w}"),
        "
        # The one that asks starts where the other does not.
        {id: a, type: u1}, {id: m, type: n} => t/m: ELSEWHERE
        # A structure that is handed is asked where it is named.
        {id: l, type: l}, {id: m, type: p(l)} => t/m: ELSEWHERE
        # Under two names it is one value, that the first may not ask for.
        {id: l, type: l}, {id: m, type: q(l)} => t/m: ELSEWHERE
        ",
    );
    // What is held may not ask: the field that follows does not know.
    asks(
        &keys("{id: b, type: u1, if: _parent.a == 1 and _parent.w == 1}"),
        "{id: a, type: u1}, {id: m, type: m}, {id: z, size: w} => t/z: UNSETTLED",
    );
}

#[test]
fn what_is_worked_out_below_is_refused_whatever_holds_it() {
    // An instance of the structure above that `m` asks for once it has read
    // something, on the stream they share: Kaitai has the place reached by
    // then, whatever holds `m`. Once it was asked for above, it is the same
    // everywhere.
    for (value, asked) in [("_io.pos", "k"), ("_io.pos.to_s", "k.length")] {
        let keys = format!(
            "instances: {{k: {{value: {value}}}}}, types: {{m: {{seq: [{{id: f, size: 2}}, {{id: a, size: _parent.{asked}}}]}}, o: {{seq: [{{id: a, size: _parent.{asked}}}]}},
              n: {{seq: [{{id: f, type: u1}}, {{id: m, type: deep}}]}}, deep: {{seq: [{{id: a, size: _root.{asked}}}]}}}}"
        );
        for held in [
            "type: m",
            "type: m, if: h == 0",
            "type: m, repeat: expr, repeat-expr: 2",
            "type: m, repeat: until, repeat-until: '_.f[0] == 1'",
            "type: {switch-on: h, cases: {0: m, _: o}}",
            "type: {switch-on: h, cases: {0: o, _: m}}",
            "type: n",
        ] {
            asks(
                &keys,
                &format!(
                    "{{id: h, type: u1}}, {{id: x, {held}}}, {{id: z, type: u1}} => t/x: ELSEWHERE\n{{id: h, type: u1}}, {{id: g, size: {asked}}}, {{id: x, {held}}} => lowered"
                ),
            );
        }
    }
    // A string that says where the stream stands is made where it is first
    // asked for, and only what asks for it in any case settles it. Whether
    // one that is handed was made is not known.
    let types = "types: {m: {seq: [{id: q, type: u1}, {id: r, size: _parent.k.length}]}, o: {seq: [{id: r, type: u1, if: _parent.a == 9 and _parent.k == '1'}]}}";
    asks(
        &format!("instances: {{k: {{value: _io.pos.to_s}}}}, {types}"),
        "
        {id: a, type: u1}, {id: g, size: 1, if: k == '1'}, {id: m, type: m} => lowered
        {id: a, type: u1}, {id: g, type: u1, repeat: expr, repeat-expr: 2, valid: {expr: k == '2'}}, {id: m, type: m} => lowered
        {id: a, type: u1}, {id: g, size: 1, if: a == 9 and k == '1'}, {id: m, type: m} => t/m: ELSEWHERE
        {id: a, type: u1}, {id: o, type: o}, {id: z, size: k.length} => t/z: UNSETTLED
        ",
    );
    asks(
        &format!("instances: {{k: {{value: _io.pos.to_s, if: _io.pos > 1}}}}, {types}"),
        "
        {id: a, type: u1}, {id: g, size: 1, if: k == '1'}, {id: m, type: m} => t/m: ELSEWHERE
        {id: a, type: u1}, {id: g, type: u1, repeat: expr, repeat-expr: 2, valid: {expr: k == '2'}}, {id: m, type: m} => t/m: ELSEWHERE
        ",
    );
}

#[test]
fn a_choice_does_not_always_ask_where_the_stream_stands() {
    // An argument that is a structure of one type among others gives nothing
    // that says where it was read: whoever asks for it next is refused.
    // Asked for before, it is where it was.
    let types = "g: {seq: [{id: v, type: u1}]}, h: {seq: [{id: v, type: u1}]}, d: {params: [{id: p, type: struct}], seq: [{id: b, type: u1}]}, e: {seq: [{id: x, type: d(_parent.r)}]}";
    let r = "instances: {r: {pos: PLACE, type: {switch-on: a, cases: {0: g, _: h}}}}";
    asks(
        &format!("{}, types: {{{types}}}", r.replace("PLACE", "_io.pos")),
        "
        {id: a, type: u1}, {id: x, type: d(r)}, {id: z, size: r.as<g>.v} => t/z: UNSETTLED
        {id: a, type: u1}, {id: x, type: d(r)} => lowered
        {id: a, type: u1}, {id: y, size: r.as<g>.v}, {id: x, type: d(r)}, {id: z, size: r.as<g>.v} => lowered
        {id: a, type: u1}, {id: x, type: e}, {id: z, size: r.as<g>.v} => t::e/x: ELSEWHERE
        ",
    );
    // Another of that name may depend on where the stream is, and not it.
    asks(
        &format!(
            "{}, types: {{o: {{seq: [{{id: b, size: r}}], instances: {{r: {{pos: _io.pos, type: u1}}}}}}, {types}}}",
            r.replace("PLACE", "3")
        ),
        "{id: a, type: u1}, {id: x, type: e}, {id: z, size: r.as<g>.v}, {id: o, type: o} => lowered",
    );
    // Of two types that a field chooses from, one asks at once and the other
    // once it read something.
    for (first, refused) in [("", "lowered"), ("{id: b, type: u1}, ", "t/m: ELSEWHERE")] {
        asks(
            &format!(
                "types: {{l: {{seq: [{{id: b, size: 2}}], instances: {{w: {{value: _io.pos}}}}}}, one: {{seq: [{{id: z, size: _parent.l.w}}]}}, two: {{seq: [{first}{{id: z, size: _parent.l.w}}]}}}}"
            ),
            &format!(
                "{{id: l, type: l}}, {{id: m, type: {{switch-on: 'l.b[0]', cases: {{0: one, 1: two}}}}}} => {refused}"
            ),
        );
    }
}

#[test]
fn an_instance_is_asked_for_by_itself_or_by_a_field_that_is_begun() {
    // What stands for a structure where that structure says so is nothing
    // that can be worked out.
    asks(
        "instances: {w: {value: l, if: w.b == 1}, s: {value: x, if: s == 'a'}}, types: {l: {seq: [{id: b, type: u1}]}}",
        "
        {id: l, type: l}, {id: z, size: w.b} => t/z: instance/defined by itself
        {id: x, type: str, encoding: ASCII, size: 1}, {id: z, type: u1, if: s == 'b'} => t/z: instance/defined by itself
        {id: x, type: str, encoding: ASCII, size: 1}, {id: z, type: u1, if: \"'b' < s\"} => t/z: instance/defined by itself
        ",
    );
    // Where an array and its index are both read there, a plan has the index
    // first, and Kaitai the array. One that is asked for again is where it
    // was.
    asks(
        "instances: {i: {type: u1}, j: {type: u1}}, types: {p: {params: [{id: p, type: u1}, {id: q, type: u1}], seq: [{id: x, size: p}]}}",
        "
        {id: a, type: u1}, {id: z, size: '[j, 5][i - 3]'} => t/i: instance/with no position, asked for where its stream may be elsewhere
        {id: a, type: u1}, {id: z, size: '[i, 5][1]'} => lowered
        {id: a, type: u1}, {id: z, type: 'p(j, i + j)'} => lowered
        {id: a, type: u1}, {id: z, type: 'p(i, j + i)'} => lowered
        ",
    );
    // An instance that is read where the stream stands, once its field is
    // begun: in a round it is one number, that is asked for in any case. Out
    // of one, the run says whether it is asked for. A key is worked out once
    // the bytes are passed over.
    asks(
        "instances: {r: {pos: _io.pos, type: u1}, s: {pos: _io.pos, size: 1}, o: {pos: _io.pos, type: u1, if: a == 0}}",
        "
        {id: a, type: u1}, {id: x, type: u1, repeat: until, repeat-until: _ == r} => lowered
        {id: a, type: u1}, {id: x, type: u1, repeat: until, repeat-until: _ == 3 or _ == r} => t/x: BEGUN
        {id: a, type: u1}, {id: x, type: u1, repeat: until, repeat-until: '_ == s[0]'} => t/x: BEGUN
        {id: a, type: u1}, {id: x, type: u1, repeat: until, repeat-until: _ == o} => t/x: BEGUN
        {id: a, type: u1}, {id: x, type: u1, valid: {expr: x == r}} => lowered
        {id: a, type: u1}, {id: x, type: u1, valid: {expr: x == 3 or x == r}} => lowered
        {id: a, type: u1}, {id: x, size: 2, process: xor(r)} => t/x: BEGUN
        ",
    );
    // One whose place is known by then is as any other.
    asks(
        "instances: {w: {value: _io.pos}, r: {pos: w, type: u1}}",
        "
        {id: a, type: u1}, {id: x, type: u1, repeat: until, repeat-until: _ == 3 or _ == r} => t/x: BEGUN
        {id: a, type: u1}, {size: 0, if: w < 0}, {id: x, type: u1, repeat: until, repeat-until: _ == 3 or _ == r} => lowered
        ",
    );
}

#[test]
fn what_an_element_may_not_ask_for_is_not_known_by_the_next() {
    // The elements of an array are handed what the first of them that asks
    // for it finds: which one that is, when an element may not ask, no rule
    // says. One structure alone may not ask for it, and each element of an
    // array may: all find what the first did. So do those that come after
    // another field asked.
    table(
        "
        {value: _io.pos} => size: _parent.x, if: _io.pos == 2 => repeat: expr, repeat-expr: 3 => UNSETTLED
        {pos: _io.pos, type: u1} => size: _parent.x, if: _io.pos == 2 => repeat: expr, repeat-expr: 3 => UNSETTLED
        {value: _io.pos.to_s} => size: _parent.x.to_i, if: _io.pos == 2 => repeat: expr, repeat-expr: 3 => UNSETTLED
        # By what ends the repetition, once the first element is read.
        {value: _io.pos} => size: _parent.x, if: _io.pos == 2 => repeat: until, repeat-until: x > 1 => UNSETTLED
        => size: _parent.x, if: _io.pos == 2 => if: true => lowered
        => size: _parent.x => repeat: expr, repeat-expr: 3 => lowered
        => size: _parent.x, if: _io.pos == 2 => if: x > 0, repeat: expr, repeat-expr: 3 => lowered
        ",
        |cells| {
            let source = format!(
                "{{meta: {{id: t}}, seq: [{{id: a, type: u1}}, {{id: b, type: i, {}}}], instances: {{x: {}}}, types: {{i: {{seq: [{{id: d, {}}}, {{id: c, type: u1}}]}}}}}}",
                cells[2], cells[0], cells[1]
            );
            made(&library(&source)).err().map_or("lowered".into(), |refused| refused.join("; ").replace(&format!("t/b: {UNSETTLED}"), "UNSETTLED"))
        },
    );
    // What a field may ask for before it is read is not what it asks for once
    // its bytes are: Kaitai keeps it from where the stream stands at the first
    // of the two that asks. The run says which, but where the bytes are passed
    // over, and in another structure.
    let types = "types: {i: {seq: [{id: d, type: u1}, {id: e, size: _parent.r}]}}";
    asks(
        &format!("instances: {{r: {{pos: _io.pos, type: u1}}, f: {{pos: 5, type: u1}}}}, {types}"),
        "
        {id: a, type: u1}, {id: b, size: 'a == 1 ? r : 2', process: xor(r)}, {id: d, type: u1} => t/b: BEGUN
        {id: a, type: u1}, {id: b, type: u1, if: a == 0 or r == 1, valid: {expr: r == 2}}, {id: d, type: u1} => lowered
        {id: a, type: u1}, {id: b, size: 1, repeat: expr, repeat-expr: 'a == 1 ? r : 2', process: xor(r)}, {id: d, type: u1} => t/b: BEGUN
        {id: a, type: u1}, {id: b, type: i, if: a == 0 or r == 1}, {id: d, type: u1} => t/b: ELSEWHERE
        {id: a, type: u1}, {id: b, type: i, size: 4, if: a == 0 or r == 1}, {id: d, type: u1} => t/b: BEGUN
        # What follows one is asked for as it would be without it.
        {id: a, type: u1}, {id: b, type: u1, valid: {expr: f == 5}}, {id: c, type: u1, if: a == 0 or r == 1, valid: {expr: r == 1}}, {id: d, type: u1} => lowered
        ",
    );
    // An instance that is read asks from its own place, where it is read.
    asks(
        "instances: {r: {value: _io.pos}, f: {pos: 5, type: u1, valid: {expr: r > 0}}, g: {pos: 7, type: u1, valid: {expr: r > 0}}}",
        "
        {id: a, type: u1}, {id: b, type: u1, if: (a == 1 and f == 5) or (a == 0 and g == 7)}, {id: d, type: u1} => lowered
        {id: a, type: u1}, {id: b, type: u1, if: (a == 1 and f == 5) or r == 1}, {id: d, type: u1} => lowered
        ",
    );
    asks(
        "instances: {r: {value: _io.pos}, g: {pos: r, type: u1}, f: {pos: r, type: u1}}",
        "{id: a, type: u1}, {id: b, type: u1, if: a == 0 or g == 1, valid: {expr: f == 2}}, {id: d, type: u1} => lowered",
    );
}

/// A round of three bits, through other structures, may start inside a byte.
#[test]
fn structures_that_take_less_than_a_byte_are_repeated() {
    let types = "one: {seq: [{id: b, type: b3}]}, two: {seq: [{id: o, type: one}]}, three: {seq: [{id: o, type: two}]}";
    for (ty, [left, right]) in [
        ("one", ["{\"b\":", "}"]),
        ("two", ["{\"o\":{\"b\":", "}}"]),
        ("three", ["{\"o\":{\"o\":{\"b\":", "}}}"]),
    ] {
        let source = format!(
            "{{meta: {{id: t}}, seq: [{{id: z, type: {ty}, repeat: until, repeat-until: _io.pos > 2}}, {{id: r, type: u1}}], types: {{{types}}}}}"
        );
        let rounds = [0, 4, 2, 2, 1, 0].map(|bits| format!("{left}{bits}{right}"));
        assert_eq!(
            data_of(&lowered(&source), &[0x11, 0x22, 0x33, 0x44]),
            format!("{{\"z\":[{}],\"r\":68}}", rounds.join(","))
        );
    }
}

#[test]
fn a_word_of_yaml_may_be_a_name() {
    // `on` and `yes` are one name, which is a name whatever its letters are,
    // and what is wrong with it is said where it is written.
    table(
        "
        seq: [{id: ON, type: u1}] => fine
        seq: [{id: on, type: u1}, {id: yes, type: u1}] => /seq/1/id: `true` is already the name of /seq/0/id
        types: {on: {}, yes: {}} => the key `yes` is already on line 2
        types: {on: {}, 'yes': {}} => fine
        types: {Yes: {seq: [{id: a, type: x}]}} => /types/true/seq/0/type: no type has the name `x`
        ",
        |cells| match check_alone(&format!("meta: {{id: t}}\n{}\n", cells[0])) {
            Ok(_) => "fine".into(),
            Err(error) => {
                assert_eq!(error.line, 2);
                error.msg
            }
        },
    );
    // So is the name of a description, and that of one it imports.
    let dir = Directory::of(
        "\
== a.ksy
meta: {id: On, imports: [off]}
seq: [{id: b, type: no}]
== false.ksy
meta: {id: No}
== alone.ksy
meta: {id: t, imports: yes}
== listed.ksy
meta: {id: t, imports: [a, yes]}
",
    );
    let library = load(&dir.join("a.ksy"), &dir).unwrap();
    assert_eq!(
        library
            .roots
            .iter()
            .map(|ty| ty.id.as_str())
            .collect::<Vec<_>>(),
        ["true", "false"]
    );
    // What is not there is told where it is imported.
    for (name, place) in [
        ("alone.ksy", "/meta/imports"),
        ("listed.ksy", "/meta/imports/1"),
    ] {
        let Err(Refused::Load { at, .. }) = check_from(&dir.join(name), &[&dir]) else {
            panic!("{name}")
        };
        assert_eq!(at.as_deref(), Some(place));
    }
}

#[test]
fn a_name_is_looked_for_among_all_that_is_loaded() {
    // Among those a description imports, then among all that were read with
    // it, whichever imports them: types, enums, and the description that is
    // read first. Of two descriptions of one name, it is the one that is
    // imported, or the first that was read.
    let dir = Directory::of(
        "\
== main.ksy
meta: {id: main, imports: [dir, near]}
seq: [{id: d, type: dir}, {id: f, type: far}, {id: e, type: u1, enum: 'far::kind'}]
== dir.ksy
meta: {id: dir, imports: [far, one]}
seq: [{id: n, type: near}, {id: t, type: twin}]
types: {part: {seq: [{id: b, type: main, if: false}]}}
== near.ksy
meta: {id: near}
seq: [{id: t, type: twin}]
== far.ksy
meta: {id: far, imports: [two]}
seq: [{id: p, type: 'dir::part'}, {id: t, type: twin}]
enums: {kind: {1: known}}
== one.ksy
meta: {id: twin}
seq: [{id: first, size: 0}]
== two.ksy
meta: {id: twin}
seq: [{id: second, size: 0}]
== lost.ksy
meta: {id: lost, imports: [near]}
seq: [{id: a, type: far}]
== same.ksy
meta: {id: same, imports: [near, one], ks-opaque-types: true}
seq: [{id: n, type: near}, {id: o, type: out}]
",
    );
    let main = dir.join("main.ksy");
    let library = load(&main, &dir).unwrap();
    // What each imports is what it says.
    assert_eq!(
        library.imports,
        [vec![1, 2], vec![3, 4], vec![], vec![5], vec![], vec![]]
    );
    check_from(&main, &[&dir]).unwrap();
    let fields = lower(&library).unwrap().plan.fields;
    for field in [
        "dir/t",
        "near/t",
        "far/t",
        "twin/first",
        "twin/second",
        "far/p",
        "main/e",
    ] {
        assert!(fields.iter().any(|one| one == field), "{field}: {fields:?}");
    }
    // One that nothing brings in is not known. Nor is what nothing defines
    // taken for one of them.
    let said = check_from(&dir.join("lost.ksy"), &[&dir])
        .unwrap_err()
        .to_string();
    assert!(said.contains("no type has the name `far`"), "{said}");
    let library = load(&dir.join("same.ksy"), &dir).unwrap();
    assert_eq!(Tree::new(&library).not_defined(), [["out"]]);
}

#[test]
fn a_library_may_know_less_of_its_descriptions_than_it_holds() {
    let imported = |sources: [&str; 3]| sources.map(|source| import(source).unwrap());
    // One with no list of imports knows the others.
    let roots = imported([
        "meta: {id: main}\nseq: [{id: a, type: other}]\n",
        "meta: {id: other}\nseq: [{id: b, type: third}]\n",
        "meta: {id: third}\nseq: [{id: c, type: other, if: false}]\n",
    ]);
    let library = Library {
        roots: roots.into(),
        imports: vec![vec![1, 2]],
    };
    assert_eq!(
        lower(&library).unwrap().plan.fields[..3],
        ["main/a", "other/b", "third/c"]
    );
    // A composite stands alone, and names nothing of what is read with it.
    let [main, other, held] = imported([
        "meta: {id: main}\nseq: [{id: a, type: other}]\n",
        "meta: {id: other}\nseq: [{id: b, type: u1}]\n",
        "meta: {id: held}\nseq: [{id: c, type: other}]\n",
    ]);
    let mut library = Library {
        roots: vec![main, other],
        imports: vec![vec![1], vec![]],
    };
    let hash = library.define(held);
    library.roots[0].seq.push(Attr::new(What::Composite {
        hash,
        args: Vec::new(),
        types: Vec::new(),
    }));
    assert_eq!(made(&library).unwrap_err(), ["held/c: type/not found"]);
}

#[test]
fn structures_that_cannot_ask_are_not_gone_through() {
    // Where a stream stands after a thousand takes the work that it takes
    // after ten, but for the digits.
    let work = |count: usize, x: &str| {
        let source = format!(
            "{{meta: {{id: t}}, seq: [{{id: i, type: i, repeat: expr, repeat-expr: {count}}}, {{id: z, size: x - x}}], instances: {{x: {{value: {x}}}}}, types: {{i: {{seq: [{{id: d, type: u1}}, {{id: e, type: u1}}]}}}}}}"
        );
        let (library, lowered) = (library(&source), lowered(&source));
        let input = vec![0; 2 * count];
        let parsed = run(&lowered.plan, &input).unwrap().expect("a match");
        let known = Arc::new(Known::of(&library, &lowered).unwrap());
        let mut steps = 1 << 20;
        found(
            Some((&library, &known)),
            &lowered,
            &parsed,
            &input,
            &mut steps,
        )
        .unwrap();
        (1 << 20) - steps
    };
    let more = |count: usize| work(count, "_io.pos") - work(count, "5");
    assert!(more(1000) < more(10) + 5);
}

#[test]
fn a_string_alone_is_not_decoded() {
    // Kaitai has no string that is decoded. A choice takes one as its bytes
    // stand; alone, no description writes it, and a model that holds it is
    // refused.
    let mut library =
        library("{meta: {id: t}, seq: [{id: a, type: str, encoding: ASCII, size: 1}]}");
    let mut of = |what: What| {
        let field = &mut library.roots[0].seq[0];
        (field.what, field.process) = (what, Some(Process::Zlib));
        made(&library).err().unwrap_or_default()
    };
    let text = What::Str {
        zero_ended: false,
        encoding: Some("ASCII".to_string()),
    };
    assert_eq!(of(text.clone()), ["t/a: process/on a string"]);
    let choice = Switch {
        on: Expr::Int(1),
        cases: vec![(None, text), (Some(Expr::Int(2)), What::Bytes)],
    };
    assert_eq!(of(What::Switch(choice)), [""; 0]);
}
