//! What trame refuses by name, where it once gave another value than
//! Kaitai, and what it reads that it once refused.

use std::fs;
use std::path::PathBuf;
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
use trame_testing::lowering::{data_of, lowered};

/// What a description says that no plan holds, by name: nothing when a
/// plan holds it all.
fn refused(source: &str) -> Vec<String> {
    let first = import(source).unwrap_or_else(|error| panic!("{error}\n{source}"));
    match lower(&Library::alone(first)) {
        Ok(_) => Vec::new(),
        Err(all) => all.iter().map(|one| one.to_string()).collect(),
    }
}

/// A description of these fields, one to a line, and of these other keys.
fn with(fields: &[&str], keys: &str) -> String {
    let fields = fields.iter().map(|field| format!("  - {{{field}}}\n"));
    let fields: String = fields.collect();
    format!("meta: {{id: t, endian: le}}\nseq:\n{fields}{keys}")
}

/// Holds descriptions of these keys to what is refused of them.
#[track_caller]
fn all_refused(keys: &str, cases: &[(&[&str], &[&str])]) {
    for (fields, wanted) in cases {
        let description = with(fields, keys);
        assert_eq!(refused(&description), *wanted, "{description}");
    }
}

const ELSEWHERE: &str =
    "instance/that depends on where the stream is, asked for from another structure once it moved";
const BEGUN: &str =
    "instance/that depends on where the stream is, asked for by a field that is begun";
const UNSETTLED: &str =
    "instance/that depends on where the stream is, asked for before by a field that may not ask";

/// Where `l` ended is not where the stream stands once more was read:
/// Kaitai says where it stands then, and a plan does not know it.
#[test]
fn a_structure_asked_where_its_stream_stands_once_it_moved() {
    let keys = "instances: {far: {value: l.w + 1}}\ntypes:
  l:
    seq: [{id: b, size: 2}]
    instances: {w: {value: _io.pos}, twice: {value: w + w}, over: {value: _io.eof}}
";
    let at_z = &[&*format!("t/z: {ELSEWHERE}")];
    let array = "id: l, type: l, repeat: expr, repeat-expr: 2";
    all_refused(
        keys,
        &[
            (&["id: l, type: l", "id: z, size: l.w"], &[]),
            (
                &["id: l, type: l", "id: a, type: u1", "id: z, size: l.w"],
                at_z,
            ),
            (
                &["id: l, type: l", "id: a, type: u1", "id: z, size: far"],
                at_z,
            ),
            (
                &["id: l, type: l", "id: a, type: u1", "id: z, size: l.twice"],
                at_z,
            ),
            (
                &[
                    "id: l, type: l",
                    "id: a, type: u1",
                    "id: z, type: u1, if: not l.over",
                ],
                at_z,
            ),
            // Known from there on, when what comes first asks in any case:
            // it may not under a condition.
            (
                &[
                    "id: l, type: l",
                    "id: a, type: u1, if: l.w == 2",
                    "id: z, size: l.w",
                ],
                &[],
            ),
            (
                &[
                    "id: l, type: l",
                    "id: a, type: u1, if: 'l.b[0] == 9 and l.w == 2'",
                    "id: z, size: l.w",
                ],
                at_z,
            ),
            // The last element alone was just read.
            (&[array, "id: z, size: l.last.w"], &[]),
            (&[array, "id: z, size: l.first.w"], at_z),
            (&[array, "id: z, size: 'l[0].w'"], at_z),
            (&[array, "id: a, type: u1", "id: z, size: l.last.w"], at_z),
        ],
    );
}

/// So is an instance that is read there, for each value it is asked for.
#[test]
fn what_a_structure_reads_where_its_stream_stands() {
    let keys = "types:
  l:
    seq: [{id: b, type: u1}]
    instances: {r: {pos: _io.pos, type: u1}, more: {value: r + 1}}
";
    let asked = ["id: z, size: l.r", "id: y, size: l.more"];
    let at = |field: &str| format!("t/{field}: {ELSEWHERE}");
    let [z, y] = asked;
    let fields = ["id: l, type: l", "id: a, type: u1", z, y];
    assert_eq!(refused(&with(&fields, keys)), [at("y"), at("z")]);
    assert_eq!(refused(&with(&["id: l, type: l", z, y], keys)), [at("y")]);
}

/// The same from one structure to another, and from one that is held to
/// the one above.
#[test]
fn a_structure_above_or_beside_asked_where_its_stream_stands() {
    let keys = |body: &str| {
        format!(
            "instances: {{w: {{value: _io.pos}}, more: {{value: w + 1}}, over: {{value: _io.eof}}}}\ntypes:
  l: {{seq: [{{id: b, size: 2}}], instances: {{w: {{value: _io.pos}}}}}}
  m: {{seq: [{body}]}}
  n: {{seq: [{{id: b, type: u1}}, {{id: m, type: m}}]}}
  p: {{params: [{{id: p, type: l}}], seq: [{{id: b, type: u1}}, {{id: z, size: p.w}}]}}
"
        )
    };
    let m = ["id: a, type: u1", "id: m, type: m"];
    let first = keys("{id: z, size: _parent.w}, {id: y, size: _parent.w}");
    assert_eq!(refused(&with(&m, &first)), [""; 0]);
    let after = keys("{id: b, type: u1}, {id: z, size: _parent.w}");
    let at_m = [format!("t/m: {ELSEWHERE}")];
    assert_eq!(refused(&with(&m, &after)), at_m);
    // So is what is worked out from it, and whether it is at its end.
    for asked in ["size: _parent.more", "type: u1, if: not _parent.over"] {
        let body = |first: &str| keys(&format!("{first}{{id: z, {asked}}}"));
        assert_eq!(refused(&with(&m, &body(""))), [""; 0]);
        let after = body("{id: b, type: u1}, ");
        assert_eq!(refused(&with(&m, &after)), at_m, "{asked}");
    }
    // The one that asks starts where the other does not.
    let two = keys("{id: z, size: _root.w}");
    let n = ["id: a, type: u1", "id: m, type: n"];
    assert_eq!(refused(&with(&n, &two)), at_m);
    // Under two names it is one value, that the first may not ask for.
    let both = keys("").replace(
        "seq: [{id: b, type: u1}, {id: z, size: p.w}]",
        "seq: [{id: b, type: u1, if: 'p.b[0] == 9 and p.w == 2'}, {id: y, size: _parent.l.w}]",
    );
    let fields = ["id: l, type: l", "id: m, type: p(l)"];
    assert_eq!(refused(&with(&fields, &both)), at_m);
    // A structure that is handed is asked where it is named.
    let handed = ["id: l, type: l", "id: m, type: p(l)"];
    assert_eq!(refused(&with(&handed, &two)), at_m);
    // What is held may not ask: the field that follows does not know.
    let maybe = keys("{id: b, type: u1, if: _parent.a == 1 and _parent.w == 1}");
    let then = [m[0], m[1], "id: z, size: w"];
    assert_eq!(refused(&with(&then, &maybe)), [format!("t/z: {UNSETTLED}")]);
}

/// An instance of the structure above that `m` asks for once it has read
/// something, on the stream they share: Kaitai has the place reached by
/// then, whatever holds `m`.
#[test]
fn what_is_worked_out_below_is_refused_whatever_holds_it() {
    let below = |value: &str, asked: &str| {
        format!(
            "instances: {{k: {{value: {value}}}}}
types:
  m: {{seq: [{{id: f, size: 2}}, {{id: a, size: _parent.{asked}}}]}}
  o: {{seq: [{{id: a, size: _parent.{asked}}}]}}
  n: {{seq: [{{id: f, type: u1}}, {{id: m, type: deep}}]}}
  deep: {{seq: [{{id: a, size: _root.{asked}}}]}}
"
        )
    };
    let h = "id: h, type: u1";
    let held = [
        "id: x, type: m",
        "id: x, type: m, if: h == 0",
        "id: x, type: m, repeat: expr, repeat-expr: 2",
        "id: x, type: m, repeat: until, repeat-until: '_.f[0] == 1'",
        "id: x, type: {switch-on: h, cases: {0: m, _: o}}",
        "id: x, type: {switch-on: h, cases: {0: o, _: m}}",
        "id: x, type: n",
    ];
    for (value, asked) in [("_io.pos", "k"), ("_io.pos.to_s", "k.length")] {
        let keys = below(value, asked);
        for x in held {
            let description = with(&[h, x, "id: z, type: u1"], &keys);
            let at_x = [format!("t/x: {ELSEWHERE}")];
            assert_eq!(refused(&description), at_x, "{description}");
        }
        // Once it was asked for above, it is the same everywhere.
        let first = format!("id: g, size: {asked}");
        for x in held {
            let description = with(&[h, &first, x], &keys);
            assert_eq!(refused(&description), [""; 0], "{description}");
        }
    }
}

/// A string that says where the stream stands is made where it is first
/// asked for, and only what asks for it in any case settles it.
#[test]
fn a_string_that_may_not_be_made_yet_is_refused_from_below() {
    let types = "types:
  m: {seq: [{id: q, type: u1}, {id: r, size: _parent.k.length}]}
  o: {seq: [{id: r, type: u1, if: '_parent.a == 9 and _parent.k == \"1\"'}]}
";
    let plain = format!("instances: {{k: {{value: _io.pos.to_s}}}}\n{types}");
    let late = plain.replace("to_s}", "to_s, if: _io.pos > 1}");
    let [a, m] = ["id: a, type: u1", "id: m, type: m"];
    let asks = "id: g, size: 1, if: k == '1'";
    let perhaps = "id: g, size: 1, if: a == 9 and k == '1'";
    let at_m = [format!("t/m: {ELSEWHERE}")];
    let round = "id: g, type: u1, repeat: expr, repeat-expr: 2, valid: {expr: k == '2'}";
    for asks in [asks, round] {
        assert_eq!(refused(&with(&[a, asks, m], &plain)), [""; 0]);
        assert_eq!(refused(&with(&[a, asks, m], &late)), at_m);
    }
    assert_eq!(refused(&with(&[a, perhaps, m], &plain)), at_m);
    // What is handed may not be used: whether it was made is not known.
    let then = [a, "id: o, type: o", "id: z, size: k.length"];
    assert_eq!(refused(&with(&then, &plain)), [format!("t/z: {UNSETTLED}")]);
    // Every value that is given back is refused, and not the first alone.
    let given = "types: {l: {seq: [{id: b, size: 2}], instances: {k: {value: _io.pos.to_s}}}}\n";
    let [z, y] = ["id: z, size: l.k.length", "id: y, size: l.k.to_i"];
    let fields = ["id: l, type: l", a, z, y];
    let at = |field: &str| format!("t/{field}: {ELSEWHERE}");
    assert_eq!(refused(&with(&fields, given)), [at("y"), at("z")]);
}

/// An argument that is a structure of one type among others gives nothing
/// that says where it was read: whoever asks for it next is refused.
#[test]
fn a_choice_that_is_an_argument_is_not_known_to_be_read() {
    let keys = |argument: &str| {
        format!(
            "instances: {{r: {{pos: _io.pos, type: {{switch-on: a, cases: {{0: g, _: h}}}}}}}}
types:
  g: {{seq: [{{id: v, type: u1}}]}}
  h: {{seq: [{{id: v, type: u1}}]}}
  d: {{params: [{{id: p, type: struct}}], seq: [{{id: b, type: u1}}]}}
  e: {{seq: [{{id: x, type: d({argument})}}]}}
"
        )
    };
    let [a, z] = ["id: a, type: u1", "id: z, size: r.as<g>.v"];
    let own = [a, "id: x, type: d(r)", z];
    let unsettled = [format!("t/z: {UNSETTLED}")];
    assert_eq!(refused(&with(&own, &keys("_parent.r"))), unsettled);
    assert_eq!(refused(&with(&own[..2], &keys("_parent.r"))), [""; 0]);
    // Asked for before, it is where it was.
    let before = [a, "id: y, size: r.as<g>.v", own[1], z];
    assert_eq!(refused(&with(&before, &keys("_parent.r"))), [""; 0]);
    let below = [a, "id: x, type: e", z];
    let elsewhere = [format!("t::e/x: {ELSEWHERE}")];
    assert_eq!(refused(&with(&below, &keys("_parent.r"))), elsewhere);
    // Another of that name may depend on where the stream is, and not it.
    let keys = keys("_parent.r").replace("r: {pos: _io.pos", "r: {pos: 3");
    let other = "    instances: {r: {pos: _io.pos, type: u1}}\n";
    let keys = keys.replace(
        "  g: {",
        &format!("  o:\n    seq: [{{id: b, size: r}}]\n{other}  g: {{"),
    );
    let below = [a, "id: x, type: e", z, "id: o, type: o"];
    assert_eq!(refused(&with(&below, &keys)), [""; 0]);
}

/// Of two types that a field chooses from, one asks at once and the other
/// once it read something.
#[test]
fn each_type_of_a_choice_asks_where_the_stream_stands() {
    let keys = |second: &str| {
        format!(
            "types:
  l: {{seq: [{{id: b, size: 2}}], instances: {{w: {{value: _io.pos}}}}}}
  one: {{seq: [{{id: z, size: _parent.l.w}}]}}
  two: {{seq: [{second}{{id: z, size: _parent.l.w}}]}}
"
        )
    };
    let m = "id: m, type: {switch-on: 'l.b[0]', cases: {0: one, 1: two}}";
    let fields = ["id: l, type: l", m];
    assert_eq!(refused(&with(&fields, &keys(""))), [""; 0]);
    let moved = keys("{id: b, type: u1}, ");
    assert_eq!(
        refused(&with(&fields, &moved)),
        [format!("t/m: {ELSEWHERE}")]
    );
}

/// What stands for a structure where that structure says so is nothing that
/// can be worked out.
#[test]
fn an_if_that_asks_for_its_own_instance() {
    let keys = "instances: {w: {value: l, if: w.b == 1}, s: {value: x, if: s == 'a'}}
types: {l: {seq: [{id: b, type: u1}]}}
";
    let itself = "t/z: instance/defined by itself";
    let l = "id: l, type: l";
    assert_eq!(refused(&with(&[l, "id: z, size: w.b"], keys)), [itself]);
    let x = "id: x, type: str, encoding: ASCII, size: 1";
    for cond in ["s == 'b'", "'b' < s"] {
        let z = format!("id: z, type: u1, if: \"{cond}\"");
        assert_eq!(refused(&with(&[l, x, &z], keys)), [itself], "{cond}");
    }
}

/// Where an array and its index are both read there, a plan has the index
/// first, and Kaitai the array.
#[test]
fn instances_with_no_position_are_read_in_the_order_they_are_asked_for() {
    let keys = "instances: {i: {type: u1}, j: {type: u1}}
types: {p: {params: [{id: p, type: u1}, {id: q, type: u1}], seq: [{id: x, size: p}]}}
";
    let elsewhere = "instance/with no position, asked for where its stream may be elsewhere";
    let i = format!("t/i: {elsewhere}");
    all_refused(
        keys,
        &[
            (
                &["id: a, type: u1", "id: z, size: \"[j, 5][i - 3]\""],
                &[&i],
            ),
            (&["id: a, type: u1", "id: z, size: \"[i, 5][1]\""], &[]),
            // One that is asked for again is where it was.
            (&["id: a, type: u1", "id: z, type: \"p(j, i + j)\""], &[]),
            (&["id: a, type: u1", "id: z, type: \"p(i, j + i)\""], &[]),
        ],
    );
}

/// A round of three bits, through other structures, may start inside a byte.
#[test]
fn structures_in_others_that_take_less_than_a_byte_are_repeated() {
    let types = "types:
  one: {seq: [{id: b, type: b3}]}
  two: {seq: [{id: o, type: one}]}
  three: {seq: [{id: o, type: two}]}
";
    for (ty, [left, right]) in [
        ("one", ["{\"b\":", "}"]),
        ("two", ["{\"o\":{\"b\":", "}}"]),
        ("three", ["{\"o\":{\"o\":{\"b\":", "}}}"]),
    ] {
        let field = format!("id: z, type: {ty}, repeat: until, repeat-until: _io.pos > 2");
        let rounds = [0, 4, 2, 2, 1, 0].map(|bits| format!("{left}{bits}{right}"));
        let source = with(&[&field, "id: r, type: u1"], types);
        assert_eq!(
            data_of(&lowered(&source), &[0x11, 0x22, 0x33, 0x44]),
            format!("{{\"z\":[{}],\"r\":68}}", rounds.join(","))
        );
    }
}

/// An instance that is read where the stream stands, once its field is
/// begun: in a round it is one number, that is asked for in any case.
#[test]
fn an_instance_read_by_a_field_that_is_begun() {
    let keys = "instances:
  r: {pos: _io.pos, type: u1}
  s: {pos: _io.pos, size: 1}
  o: {pos: _io.pos, type: u1, if: a == 0}
";
    let until = |cond: &str| {
        let x = format!("id: x, type: u1, repeat: until, repeat-until: {cond}");
        refused(&with(&["id: a, type: u1", &x], keys))
    };
    let begun = [format!("t/x: {BEGUN}")];
    assert_eq!(until("_ == r"), [""; 0]);
    assert_eq!(until("_ == 3 or _ == r"), begun);
    assert_eq!(until("'_ == s[0]'"), begun);
    assert_eq!(until("_ == o"), begun);
    let valid = |keys: &str| format!("id: x, type: u1, valid: {{expr: {keys}}}");
    for (cond, wanted) in [("x == r", &[][..]), ("x == 3 or x == r", &begun)] {
        let fields = ["id: a, type: u1", &valid(cond)];
        assert_eq!(refused(&with(&fields, keys)), *wanted, "{cond}");
    }
    // One whose place is known by then is as any other.
    let known = "instances: {w: {value: _io.pos}, r: {pos: w, type: u1}}\n";
    let x = "id: x, type: u1, repeat: until, repeat-until: _ == 3 or _ == r";
    assert_eq!(refused(&with(&["id: a, type: u1", x], known)), begun);
    let asked = ["id: a, type: u1", "size: 0, if: w < 0", x];
    assert_eq!(refused(&with(&asked, known)), [""; 0]);
    // A key is worked out once the bytes are passed over.
    let key = ["id: a, type: u1", "id: x, size: 2, process: xor(r)"];
    assert_eq!(refused(&with(&key, keys)), begun);
}

/// The elements of an array are handed what the first of them that asks for
/// it finds: which one that is, when an element may not ask, no rule says.
#[test]
fn what_an_element_may_not_ask_for_is_not_known_by_the_next() {
    let refused_of = |x: &str, i: &str, b: &str| {
        let keys =
            format!("instances: {{x: {x}}}\ntypes: {{i: {{seq: [{i}, {{id: c, type: u1}}]}}}}\n");
        refused(&with(&["id: a, type: u1", &format!("id: b, {b}")], &keys))
    };
    let unsettled = [format!("t/b: {UNSETTLED}")];
    let (value, read) = ("{value: _io.pos}", "{pos: _io.pos, type: u1}");
    let perhaps = "{id: d, size: _parent.x, if: _io.pos == 2}";
    let each = "type: i, repeat: expr, repeat-expr: 3";
    assert_eq!(refused_of(value, perhaps, each), unsettled);
    assert_eq!(refused_of(read, perhaps, each), unsettled);
    let string = "{id: d, size: _parent.x.to_i, if: _io.pos == 2}";
    assert_eq!(refused_of("{value: _io.pos.to_s}", string, each), unsettled);
    // By what ends the repetition, once the first element is read.
    let until = "type: i, repeat: until, repeat-until: x > 1";
    assert_eq!(refused_of(value, perhaps, until), unsettled);
    // One structure alone may not ask for it, and each element of an array
    // may: all find what the first did. So do those that come after another
    // field asked.
    assert_eq!(refused_of(value, perhaps, "type: i"), [""; 0]);
    let always = "{id: d, size: _parent.x}";
    assert_eq!(refused_of(value, always, each), [""; 0]);
    let before = "type: i, if: x > 0, repeat: expr, repeat-expr: 3";
    assert_eq!(refused_of(value, perhaps, before), [""; 0]);
}

/// `on` and `yes` are one name, which is a name whatever its letters are,
/// and what is wrong with it is said where it is written.
#[test]
fn two_words_of_yaml_for_one_boolean_are_one_name() {
    let wrong = |rest: &str| match check_alone(&format!("meta: {{id: t}}\n{rest}")) {
        Ok(_) => String::new(),
        Err(error) => format!("line {}: {}", error.line, error.msg),
    };
    let field = |id: &str| format!("  - {{id: {id}, type: u1}}\n");
    assert_eq!(wrong(&format!("seq:\n{}", field("ON"))), "");
    assert_eq!(
        wrong(&format!("seq:\n{}{}", field("on"), field("yes"))),
        "line 4: /seq/1/id: `true` is already the name of /seq/0/id"
    );
    assert_eq!(
        wrong("types:\n  on: {}\n  yes: {}\n"),
        "line 4: the key `yes` is already on line 3"
    );
    assert_eq!(wrong("types:\n  on: {}\n  'yes': {}\n"), "");
    assert_eq!(
        wrong("types:\n  Yes: {seq: [{id: a, type: x}]}\n"),
        "line 3: /types/true/seq/0/type: no type has the name `x`"
    );
}

/// A directory of its own for a test, with these descriptions by their
/// names.
fn directory(test: &str, files: &[(&str, &str)]) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("trame-leftovers-{}-{test}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    for (name, source) in files {
        fs::write(dir.join(format!("{name}.ksy")), source).unwrap();
    }
    dir
}

/// So is the name of a description, and that of one it imports.
#[test]
fn a_description_may_be_named_by_a_word_of_yaml() {
    let files = [
        (
            "a",
            "meta: {id: On, imports: [off]}\nseq: [{id: b, type: no}]\n",
        ),
        ("false", "meta: {id: No}\n"),
        ("alone", "meta: {id: t, imports: yes}\n"),
        ("listed", "meta: {id: t, imports: [a, yes]}\n"),
    ];
    let dir = directory("words", &files);
    let library = load(&dir.join("a.ksy"), &dir).unwrap();
    let ids: Vec<&str> = library.roots.iter().map(|ty| ty.id.as_str()).collect();
    assert_eq!(ids, ["true", "false"]);
    // What is not there is told where it is imported.
    for (name, place) in [("alone", "/meta/imports"), ("listed", "/meta/imports/1")] {
        match check_from(&dir.join(format!("{name}.ksy")), &[&dir]) {
            Err(Refused::Load { at, .. }) => assert_eq!(at.as_deref(), Some(place)),
            other => panic!("{name}: {other:?}"),
        }
    }
    fs::remove_dir_all(dir).unwrap();
}

/// A name is looked for among those a description imports, then among all
/// that were read with it, whichever imports them: types, enums, and the
/// description that is read first.
#[test]
fn a_name_is_looked_for_among_all_that_is_loaded() {
    let files = [
        (
            "main",
            "meta: {id: main, imports: [dir, near]}
seq: [{id: d, type: dir}, {id: f, type: far}, {id: e, type: u1, enum: 'far::kind'}]
",
        ),
        (
            "dir",
            "meta: {id: dir, imports: [far, one]}
seq: [{id: n, type: near}, {id: t, type: twin}]
types: {part: {seq: [{id: b, type: main, if: false}]}}
",
        ),
        ("near", "meta: {id: near}\nseq: [{id: t, type: twin}]\n"),
        (
            "far",
            "meta: {id: far, imports: [two]}
seq: [{id: p, type: 'dir::part'}, {id: t, type: twin}]
enums: {kind: {1: known}}
",
        ),
        // Two descriptions of one name: the one that is imported, or the
        // first that was read.
        ("one", "meta: {id: twin}\nseq: [{id: first, size: 0}]\n"),
        ("two", "meta: {id: twin}\nseq: [{id: second, size: 0}]\n"),
        (
            "lost",
            "meta: {id: lost, imports: [near]}\nseq: [{id: a, type: far}]\n",
        ),
        (
            "same",
            "meta: {id: same, imports: [near, one], ks-opaque-types: true}
seq: [{id: n, type: near}, {id: o, type: out}]
",
        ),
    ];
    let dir = directory("loaded", &files);
    let from = |name: &str| dir.join(format!("{name}.ksy"));
    let library = load(&from("main"), &dir).unwrap();
    // What each imports is what it says.
    let imports = [vec![1, 2], vec![3, 4], vec![], vec![5], vec![], vec![]];
    assert_eq!(library.imports, imports);
    check_from(&from("main"), &[&dir]).unwrap();
    let lowered = lower(&library).unwrap();
    let fields = lowered.plan.fields;
    let read = |at: &str| fields.iter().any(|field| field == at);
    assert!(
        read("dir/t") && read("near/t") && read("far/t"),
        "{fields:?}"
    );
    assert!(read("twin/first") && read("twin/second"), "{fields:?}");
    assert!(read("far/p") && read("main/e"), "{fields:?}");
    // One that nothing brings in is not known.
    match check_from(&from("lost"), &[&dir]) {
        Err(refused) => {
            let said = refused.to_string();
            assert!(said.contains("no type has the name `far`"), "{said}");
        }
        Ok(_) => panic!("`far` is not read"),
    }
    // Nor is what nothing defines taken for one of them.
    let library = load(&from("same"), &dir).unwrap();
    assert_eq!(Tree::new(&library).not_defined(), [["out"]]);
    fs::remove_dir_all(dir).unwrap();
}

/// A library may say what fewer descriptions import than it holds.
#[test]
fn a_description_with_no_list_of_imports_knows_the_others() {
    let sources = [
        "meta: {id: main}\nseq: [{id: a, type: other}]\n",
        "meta: {id: other}\nseq: [{id: b, type: third}]\n",
        "meta: {id: third}\nseq: [{id: c, type: other, if: false}]\n",
    ];
    let roots = sources.map(|source| import(source).unwrap()).to_vec();
    let imports = vec![vec![1, 2]];
    let library = Library { roots, imports };
    let fields = lower(&library).unwrap().plan.fields;
    assert_eq!(fields[..3], ["main/a", "other/b", "third/c"]);
}

/// A composite stands alone, and names nothing of what is read with it.
#[test]
fn a_composite_does_not_know_what_is_loaded() {
    let sources = [
        "meta: {id: main}\nseq: [{id: a, type: other}]\n",
        "meta: {id: other}\nseq: [{id: b, type: u1}]\n",
        "meta: {id: held}\nseq: [{id: c, type: other}]\n",
    ];
    let [main, other, held] = sources.map(|source| import(source).unwrap());
    let roots = vec![main, other];
    let imports = vec![vec![1], vec![]];
    let mut library = Library { roots, imports };
    let hash = library.define(held);
    let of_it = What::Composite {
        hash,
        args: Vec::new(),
        types: Vec::new(),
    };
    library.roots[0].seq.push(Attr::new(of_it));
    let refused = lower(&library).unwrap_err();
    let refused: Vec<String> = refused.iter().map(|one| one.to_string()).collect();
    assert_eq!(refused, ["held/c: type/not found"]);
}

/// A structure that cannot ask for what is looked for is not gone through:
/// where a stream stands after a thousand takes the work that it takes
/// after ten, but for the digits.
#[test]
fn structures_that_cannot_ask_are_not_gone_through() {
    let work = |count: usize, x: &str| {
        let array = format!("id: i, type: i, repeat: expr, repeat-expr: {count}");
        let keys = format!(
            "instances: {{x: {{value: {x}}}}}
types: {{i: {{seq: [{{id: d, type: u1}}, {{id: e, type: u1}}]}}}}
"
        );
        let library =
            Library::alone(import(&with(&[&array, "id: z, size: x - x"], &keys)).unwrap());
        let lowered = lower(&library).unwrap();
        let input = vec![0; 2 * count];
        let parsed = run(&lowered.plan, &input).unwrap().expect("no match");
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

/// Kaitai has no string that is decoded. A choice takes one as its bytes
/// stand; alone, no description writes it, and a model that holds it is
/// refused.
#[test]
fn a_string_alone_is_not_decoded() {
    let source = with(&["id: a, type: str, encoding: ASCII, size: 1"], "");
    let mut library = Library::alone(import(&source).unwrap());
    let mut of = |what: What| {
        let field = &mut library.roots[0].seq[0];
        (field.what, field.process) = (what, Some(Process::Zlib));
        let found = lower(&library).err().unwrap_or_default();
        found.iter().map(|one| one.to_string()).collect::<Vec<_>>()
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

/// What a field may ask for before it is read is not what it asks for once
/// its bytes are: Kaitai keeps it from where the stream stands at the first
/// of the two that asks.
#[test]
fn a_field_that_may_have_asked_does_not_ask_again_once_it_is_begun() {
    let read = "r: {pos: _io.pos, type: u1}";
    let inner = "types: {i: {seq: [{id: d, type: u1}, {id: e, size: _parent.r}]}}\n";
    let far = "r: {value: _io.pos}, f: {pos: 5, type: u1, valid: {expr: r > 0}}, \
               g: {pos: 7, type: u1, valid: {expr: r > 0}}";
    for (at, field, instances) in [
        ("b", "size: 'a == 1 ? r : 2', process: xor(r)", read),
        (
            "b",
            "type: u1, if: a == 0 or r == 1, valid: {expr: r == 2}",
            read,
        ),
        (
            "b",
            "size: 1, repeat: expr, repeat-expr: 'a == 1 ? r : 2', process: xor(r)",
            read,
        ),
        ("b", "type: i, if: a == 0 or r == 1", read),
        ("b", "type: i, size: 4, if: a == 0 or r == 1", read),
        // An instance that is read asks from its own place.
        (
            "g",
            "type: u1, if: (a == 1 and f == 5) or (a == 0 and g == 7)",
            far,
        ),
        ("b", "type: u1, if: (a == 1 and f == 5) or r == 1", far),
        (
            "f",
            "type: u1, if: a == 0 or g == 1, valid: {expr: f == 2}",
            "r: {value: _io.pos}, g: {pos: r, type: u1}, f: {pos: r, type: u1}",
        ),
        // And what follows one is asked for as it would be without it.
        (
            "c",
            "type: u1, valid: {expr: f == 5}}\n  - {id: c, type: u1, if: a == 0 or r == 1, \
             valid: {expr: r == 1}",
            "r: {pos: _io.pos, type: u1}, f: {pos: 5, type: u1}",
        ),
    ] {
        let field = format!("id: b, {field}");
        let fields = ["id: a, type: u1", field.as_str(), "id: d, type: u1"];
        let source = with(&fields, &format!("instances: {{{instances}}}\n{inner}"));
        assert_eq!(
            refused(&source),
            [format!("t/{at}: {UNSETTLED}")],
            "{field}"
        );
    }
}
