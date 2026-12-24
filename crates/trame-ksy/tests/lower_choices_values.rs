//! What a choice of types is as a value, where its types are of one sort:
//! one structure, floats, or strings. What a value is once it is cast to a
//! float, to bits, to a condition, or to what says less of it. What a
//! parameter of any type is in each use of its type. The plans are run on
//! bytes by the reference engine.

use trame_core::json::json;
use trame_core::lower::{Lowered, MAX_COPIES, MAX_PASSES, Unsupported, lower};
use trame_core::model::Library;
use trame_core::plan;
use trame_core::typing;
use trame_ksy::import::import;

/// A byte that chooses, and the types that are chosen.
const HEAD: &str = "
meta: {id: t, endian: le, encoding: UTF-8, bit-endian: be}
seq:
  - {id: n, type: u1}
";

const TYPES: &str = "
types:
  one: {seq: [{id: a, type: u1}], instances: {b: {value: a + 1}}}
  two: {seq: [{id: a, type: u1}, {id: c, type: u1}]}
  by:
    params: [{id: k, type: u1}]
    seq: [{id: a, type: u1}]
    instances: {b: {value: a * k}}
";

fn library(source: &str) -> Library {
    Library {
        roots: vec![import(source).unwrap_or_else(|error| panic!("{error}\n{source}"))],
        imports: vec![Vec::new()],
    }
}

fn lowered(source: &str) -> Lowered {
    lower(&library(source)).unwrap_or_else(|refused| panic!("{source}\nrefused: {refused:?}"))
}

/// What reads `seq` after the byte that chooses.
fn description(seq: &str, types: &str) -> String {
    format!("{HEAD}{seq}{TYPES}{types}")
}

fn refused(seq: &str) -> Vec<String> {
    match lower(&library(&description(seq, ""))) {
        Ok(_) => vec!["lowered".into()],
        Err(refused) => refused.iter().map(Unsupported::to_string).collect(),
    }
}

/// The data of these bytes, or `no match`.
fn read(source: &str, input: &[u8]) -> String {
    let lowered = lowered(source);
    assert_eq!(lowered.unread, Vec::<String>::new(), "{source}");
    match plan::run(&lowered.plan, input).unwrap() {
        Some(parsed) => json(&lowered, &parsed, input).unwrap(),
        None => "no match".into(),
    }
}

/// Asks these conditions after `seq`, each as that of a field: those of
/// `hold` must hold on these bytes, and the others must not.
fn holds(seq: &str, input: &[u8], hold: &[&str], others: &[&str]) {
    let mut source = seq.to_string();
    let all = || hold.iter().chain(others).enumerate();
    for (place, condition) in all() {
        let quoted = condition.replace('\'', "''");
        source += &format!("  - {{id: q{place}, size: 0, if: '{quoted}'}}\n");
    }
    let data = read(&description(&source, ""), input);
    assert_ne!(data, "no match", "{source}");
    for (place, condition) in all() {
        let there = data.contains(&format!("\"q{place}\":"));
        assert_eq!(there, place < hold.len(), "{condition} in {data}");
    }
}

// One structure.

const ONE: &str = "  - {id: x, type: {switch-on: n, cases: {1: one, 2: one}}}\n";

#[test]
fn a_choice_of_one_structure_has_the_members_of_that_structure() {
    let members = ["x.a == 7", "x.b == 8", "x.as<one>.b == 8"];
    holds(ONE, b"\x01\x07", &members, &["x.a == 0"]);
    holds(ONE, b"\x02\x07", &members, &[]);
    // It is handed what each case says.
    let by = "  - {id: x, type: {switch-on: n, cases: {1: by(2), _: by(3)}}}\n";
    holds(by, b"\x01\x07", &["x.b == 14", "x.k == 2"], &[]);
    holds(by, b"\x09\x07", &["x.b == 21", "x.k == 3"], &[]);
    // In bytes of its own, whose stream it has.
    let sized = "  - {id: x, size: 3, type: {switch-on: n, cases: {1: one, 2: one}}}\n";
    holds(sized, b"\x02\x07..", &["x.a == 7", "x._io.size == 3"], &[]);
}

#[test]
fn a_choice_that_reads_nothing_has_members_that_are_not_read() {
    // They are 0 where they are named, as those of a field that is not
    // read, but for one that a cast looks for.
    holds(ONE, b"\x03", &["x.a == 0", "x.b == 0"], &["x.a == 7"]);
    let cast = format!("{ONE}  - {{id: z, size: x.as<one>.a}}\n");
    assert_eq!(read(&description(&cast, ""), b"\x03"), "no match");
}

#[test]
fn an_element_that_is_a_choice_of_one_structure_has_its_members() {
    let many = "  - {id: x, type: {switch-on: _index, cases: {0: one, _: one}}, REPEAT}\n";
    let times = many.replace("REPEAT", "repeat: expr, repeat-expr: 3");
    let input = b"\x01\x07\x05\x03";
    let hold = [
        "x[0].a == 7",
        "x[1].b == 6",
        "x[n].a == 5",
        "x[n + 1].b == 4",
        "x.first.a == 7",
        "x.last.a == 3",
        "x[1].as<one>.a == 5",
    ];
    holds(&times, input, &hold, &["x.last.a == 5"]);
    // The one that was just read, and the one before it.
    let until = many.replace("REPEAT", "repeat: until, repeat-until: _.a == 5");
    holds(&until, input, &["x.size == 2"], &[]);
    let grows = many.replace(
        "REPEAT",
        "size: '_index == 0 ? 1 : x[_index - 1].a', repeat: expr, repeat-expr: 2",
    );
    let data = read(&description(&grows, ""), b"\x01\x02\x05\x03");
    assert_eq!(data, r#"{"n":1,"x":[{"a":2},{"a":5}]}"#);
}

#[test]
fn a_choice_of_one_structure_is_asked_from_other_types() {
    let types = "
  outer:
    seq:
      - {id: x, type: {switch-on: _root.n, cases: {1: inner, 2: inner}}}
      - {id: y, type: asks}
      - {id: z, type: takes(x)}
  inner: {seq: [{id: a, type: u1}]}
  asks: {seq: [{id: q, size: 0, if: _parent.x.a == 7}]}
  takes: {params: [{id: p, type: inner}], seq: [{id: q, size: 0, if: p.a == 7}]}
";
    let seq = "  - {id: o, type: outer}\n  - {id: q, size: 0, if: o.x.a == 7}\n";
    assert_eq!(
        read(&description(seq, types), b"\x02\x07"),
        r#"{"n":2,"o":{"x":{"a":7},"y":{"q":""},"z":{"q":""}},"q":""}"#
    );
    assert_eq!(
        read(&description(seq, types), b"\x02\x08"),
        r#"{"n":2,"o":{"x":{"a":8},"y":{},"z":{}}}"#
    );
}

#[test]
fn a_choice_of_one_structure_is_an_instance_too() {
    let types = "instances:
  w: {pos: 1, type: {switch-on: n, cases: {1: one, 2: one}}}
  v: {io: x._io, pos: 1, type: u1}
";
    let seq = "  - {id: x, size: 2, type: {switch-on: n, cases: {1: one}}}
  - {id: q, size: 0, if: w.b == 8}
";
    assert_eq!(
        read(&description(seq, types), b"\x01\x07\x05"),
        r#"{"n":1,"x":{"a":7},"q":"","w":{"a":7},"v":5}"#
    );
}

#[test]
fn a_choice_of_several_structures_has_no_members_of_its_own() {
    let several = "  - {id: x, type: {switch-on: n, cases: {1: one, 2: two}}}\n";
    for value in ["x.a", "x.b", "x.nope"] {
        let seq = format!("{several}  - {{id: z, size: {value}}}\n");
        let wanted = ["t/z: expr/field of a choice of types"];
        assert_eq!(refused(&seq), wanted, "{value}");
    }
    // Nor one that reads a structure and something else.
    let other = "  - {id: x, type: {switch-on: n, cases: {1: one, 2: u1}}}
  - {id: z, size: x.a}
";
    assert_eq!(refused(other), ["t/z: expr/field of a choice of types"]);
}

/// What is wrong in a description, by its kinds.
fn wrong(seq: &str) -> Vec<String> {
    let library = library(&description(seq, ""));
    let faults = typing::faults(&library).into_iter();
    faults.map(|fault| fault.wrong.to_string()).collect()
}

#[test]
fn a_choice_is_as_long_as_its_types_are() {
    let sizes = [
        // One structure, and one that is handed something.
        ("type: {switch-on: n, cases: {1: two, _: two}}", 2),
        ("type: {switch-on: n, cases: {1: by(1), 2: by(2)}}", 1),
        // Numbers of one type.
        ("type: {switch-on: n, cases: {1: u4, 2: u4}}", 4),
        ("type: {switch-on: n, cases: {1: b9, 2: b9}}", 2),
        // In bytes that are counted. A number does not take them all.
        ("size: 3, type: {switch-on: n, cases: {1: two, 2: two}}", 3),
        ("size: 3, type: {switch-on: n, cases: {1: str, 2: strz}}", 3),
        ("size: 3, type: {switch-on: n, cases: {1: u2, 2: u2}}", 2),
        // All of them.
        (
            "type: {switch-on: n, cases: {1: two, 2: two}}, repeat: expr, repeat-expr: 3",
            6,
        ),
    ];
    for (what, size) in sizes {
        let seq = format!("  - {{id: x, {what}}}\n");
        let asked = format!("x._sizeof == {size}");
        holds(&seq, &[1; 16], &[&asked], &[]);
        let seq = format!("{seq}  - {{id: z, size: x._sizeof}}\n");
        assert_eq!(wrong(&seq), Vec::<String>::new(), "{what}");
    }
    // Two types that are not as long.
    let apart = "  - {id: x, type: {switch-on: n, cases: {1: one, 2: two}}}
  - {id: z, size: x._sizeof}
";
    assert_eq!(
        refused(apart),
        ["t/z: expr/_sizeof of what has no fixed size"]
    );
    assert_eq!(wrong(apart).len(), 1);
    // Nor has a string one when nothing says it.
    let open = "  - {id: x, type: {switch-on: n, cases: {1: strz, 2: strz}}}
  - {id: z, size: x._sizeof}
";
    assert_eq!(
        refused(open),
        ["t/z: expr/_sizeof of what has no fixed size"]
    );
    assert_eq!(wrong(open).len(), 1);
}

// Floats.

/// 1.5 in four bytes, then in eight.
const F4: &[u8] = b"\x00\x00\xc0\x3f";
const F8: &[u8] = b"\x00\x00\x00\x00\x00\x00\xf8\x3f";

fn after(first: u8, rest: &[u8]) -> Vec<u8> {
    [&[first], rest].concat()
}

#[test]
fn a_choice_of_floats_is_a_float() {
    let floats = "  - {id: x, type: {switch-on: n, cases: {1: f4, 2: f8}}}\n";
    let hold = ["x == 1.5", "x * 2 == 3", "x > 1", "(x * 2).to_i == 3"];
    holds(floats, &after(1, F4), &hold, &["x < 1.5"]);
    holds(floats, &after(2, F8), &hold, &["x < 1.5"]);
    // One that is not read is 0, as a number is.
    holds(floats, b"\x03", &["x == 0"], &["x > 1"]);
}

#[test]
fn a_choice_of_integers_and_floats_is_a_float() {
    let mixed = "  - {id: x, type: {switch-on: n, cases: {1: f4, 2: u8, 3: s2, 4: u1}}}\n";
    holds(mixed, &after(1, F4), &["x == 1.5", "x / 3 == 0.5"], &[]);
    // Whole numbers of eight bytes with no sign, and one below zero.
    let most = [0xff; 8];
    holds(mixed, &after(2, &most), &["x > 1.8e19"], &["x < 0"]);
    holds(mixed, b"\x03\xfe\xff", &["x == -2", "x / 4 == -0.5"], &[]);
    holds(mixed, b"\x04\x07", &["x == 7", "x / 2 == 3.5"], &[]);
}

#[test]
fn an_element_that_is_a_choice_of_floats_is_a_float() {
    let many = "  - {id: x, type: {switch-on: _index, cases: {0: u1, 1: f4, _: s1}}, REPEAT}\n";
    let input = [b"\x01\x02", F4, b"\xff"].concat();
    let times = many.replace("REPEAT", "repeat: expr, repeat-expr: 3");
    let hold = [
        "x[0] == 2.0",
        "x[1] == 1.5",
        "x[n] == 1.5",
        "x[n - 1] == 2.0",
        "x[n + 1] == -1.0",
        "x.last == -1.0",
        "x.max == 2.0",
        "x.min == -1.0",
        "x.size == 3",
    ];
    holds(&times, &input, &hold, &["x[n] == 2.0"]);
    let until = many.replace("REPEAT", "repeat: until, repeat-until: _ < 1.75");
    holds(&until, &input, &["x.size == 2"], &[]);
}

#[test]
fn an_element_that_reads_no_type_is_not_the_one_before() {
    // Of these, the bytes of the third are read, and as no type.
    let many = |cases: &str, keys: &str| {
        let choice = format!("type: {{switch-on: _index, cases: {{{cases}}}}}, {keys}");
        format!("  - {{id: x, {choice}, repeat: expr, repeat-expr: 3}}\n")
    };
    let structures = [
        "x[1].a == 5",
        "x[n - 1].a == 5",
        "x[2].a == 0",
        "x[n].a == 0",
    ];
    let strings = [r#"x[1] == "c""#, r#"x[n - 1] == "c""#];
    let no_string = [r#"x[2] == "c""#, r#"x[n] == "c""#, r#"x.last == "c""#];
    // Each takes one byte, or one more than the one before it, where those
    // before it are read again to find it.
    for (size, input) in [
        ("1", *b"\x02\x07\x05\x05..."),
        ("_index + 1", *b"\x02\x07\x05.\x05.."),
    ] {
        let seq = many("0: one, 1: one", &format!("size: {size}"));
        holds(&seq, &input, &structures, &["x.last.a == 5"]);
    }
    for (size, input) in [("1", *b"\x02bcc..."), ("_index + 1", *b"\x02bc,c,,")] {
        let seq = many("0: str, 1: str", &format!("size: {size}, terminator: 0x2c"));
        holds(&seq, &input, &strings, &no_string);
    }
    // A number takes its own bytes, whatever the choice counts.
    for (types, input, second) in [
        ("0: u1, 1: s1", [b"\x02\x07\x05", F4].concat(), "5"),
        ("0: u1, 1: f4", [b"\x02\x07", F4, F4].concat(), "1.5"),
    ] {
        let seq = many(types, "size: 4");
        let hold = [format!("x[1] == {second}"), format!("x[n - 1] == {second}")];
        let hold = hold.each_ref().map(String::as_str);
        let others = [format!("x[n] == {second}"), format!("x.last == {second}")];
        let others = others.each_ref().map(String::as_str);
        holds(&seq, &input, &hold, &others);
        holds(
            &seq,
            &input,
            &["x[2] == 0", "x[n] == 0", "x.last == 0"],
            &[],
        );
    }
}

#[test]
fn what_a_choice_of_floats_must_be_is_checked() {
    let seq = "  - {id: x, type: {switch-on: n, cases: {1: f4, 2: f8, 3: u1}}, valid: VALID}\n";
    let input = [after(1, F4), after(2, F8), b"\x03\x01".to_vec()];
    for (valid, expected) in [
        ("1.5", [true, true, false]),
        ("1", [false, false, true]),
        ("{min: 1.25}", [true, true, false]),
        ("{max: 1.25}", [false, false, true]),
        ("{any-of: [1.5, 2]}", [true, true, false]),
        ("{expr: _ * 2 == 3}", [true, true, false]),
    ] {
        let source = description(&seq.replace("VALID", valid), "");
        let found = input
            .each_ref()
            .map(|input| read(&source, input) != "no match");
        assert_eq!(found, expected, "{valid}");
        // One that reads nothing is none of what it must be.
        assert_eq!(read(&source, b"\x04"), "no match", "{valid}");
    }
    // Nor is it the one before it, which only its own check looked at.
    let two = "  - {id: x, type: {switch-on: n, cases: {1: f4, 2: f4}}, valid: {expr: _ == 1.5}}
  - {id: y, type: {switch-on: n, cases: {1: f4}}, valid: {expr: _ == 1.5}}
";
    let input = [after(1, F4), F4.to_vec()].concat();
    assert_eq!(
        read(&description(two, ""), &input),
        r#"{"n":1,"x":1.5,"y":1.5}"#
    );
    assert_eq!(read(&description(two, ""), &after(2, F4)), "no match");
    // What is asked of it once it was checked is asked of the float.
    let source = seq.replace("VALID", "{min: 1.25}");
    holds(&source, &after(1, F4), &["x == 1.5"], &["x > 1.5"]);
}

#[test]
fn bits_beside_a_float_are_a_float_but_for_one_bit_alone() {
    let seq = "  - {id: x, type: {switch-on: n, cases: {1: b3, 2: f4}}}
  - {id: z, type: u1, if: x > 1.5}
";
    let of = |input: &[u8]| read(&description(seq, ""), input);
    assert_eq!(of(b"\x01\x40z"), r#"{"n":1,"x":2,"z":122}"#);
    assert_eq!(of(b"\x01\x20z"), r#"{"n":1,"x":1}"#);
    // One bit is a condition.
    let one = seq.replace("b3", "b1");
    assert_eq!(refused(&one), ["t/z: expr/a structure as a value"]);
}

// Strings.

const TEXT: &str = "  - {id: x, size: 3, type: {switch-on: n, cases: {1: str, 2: strz}}}\n";

#[test]
fn a_choice_of_strings_is_a_string() {
    let s = "  - {id: s, type: str, size: 2}\n";
    let seq = format!("{s}{TEXT}");
    // A zero ends one of them, and not the other.
    let hold = [
        r#"x == "ab""#,
        r#"x != "ab\0""#,
        "x != s",
        "x < s",
        "x.length == 2",
        r#"x.substring(1, 2) == "b""#,
        r#"x.reverse == "ba""#,
        r#"x + s == "abac""#,
        r#"x.as<str> == "ab""#,
        r#"[x, "aa"].min == "aa""#,
        r#"[x, "aa"].max == "ab""#,
    ];
    holds(&seq, b"\x02acab\0", &hold, &["x == s", "x > s"]);
    let hold = [
        r#"x == "ab\0""#,
        r#"x != "ab""#,
        "x < s",
        "x.length == 3",
        r#"x.substring(0, 2) == "ab""#,
    ];
    holds(&seq, b"\x01acab\0", &hold, &["x == s"]);
    // The number that it writes, and what is chosen on it.
    holds(
        TEXT,
        b"\x0212\0",
        &["x.to_i == 12", "x.to_i(16) == 18"],
        &[],
    );
    let on =
        format!("{TEXT}  - {{id: z, type: {{switch-on: x, cases: {{'\"ab\"': u2, _: u1}}}}}}\n");
    assert_eq!(
        read(&description(&on, ""), b"\x02ab\0\x01\x02"),
        r#"{"n":2,"x":"ab","z":513}"#
    );
}

#[test]
fn a_choice_that_reads_no_string_is_none() {
    // Nothing is read, or bytes that are none of what the types read.
    let open = "  - {id: x, type: {switch-on: n, cases: {1: strz, 2: strz}}}\n";
    for seq in [open, TEXT] {
        let hold = [r#"x != "abc""#, r#"x != """#, "x.length == 0"];
        holds(seq, b"\x03abc\0", &hold, &[r#"x == "abc""#, r#"x == """#]);
    }
    holds(open, b"\x02abc\0", &[r#"x == "abc""#], &[r#"x == """#]);
}

#[test]
fn a_choice_of_strings_is_read_in_the_encoding_of_its_type() {
    let types = "
  wide:
    meta: {encoding: UTF-16LE}
    seq:
      - {id: x, size: 6, type: {switch-on: _root.n, cases: {1: str, 2: strz}}}
      - {id: q, size: 0, if: 'x == \"ab\"'}
      - {id: r, size: 0, if: x.length == 2}
";
    let source = description("  - {id: w, type: wide}\n", types);
    assert_eq!(
        read(&source, b"\x02a\0b\0\0\0"),
        r#"{"n":2,"w":{"x":"ab","q":"","r":""}}"#
    );
    assert_eq!(
        read(&source, b"\x01a\0b\0\0\0"),
        r#"{"n":1,"w":{"x":"ab\u0000"}}"#
    );
}

#[test]
fn an_element_that_is_a_choice_of_strings_is_a_string() {
    let many = "  - {id: x, size: 2, type: {switch-on: _index, cases: {0: str, 1: strz, 3: str}}, REPEAT}\n";
    let times = many.replace("REPEAT", "repeat: expr, repeat-expr: 4");
    let input = b"\x01bcb\0zzab";
    let hold = [
        r#"x[0] == "bc""#,
        r#"x[1] == "b""#,
        r#"x[n] == "b""#,
        "x[n] < x[n - 1]",
        r#"x[3] == "ab""#,
        r#"x.last == "ab""#,
        r#"x.min == "ab""#,
        r#"x.max == "bc""#,
        r#"x[0] + x[1] == "bcb""#,
        r#"x[0].substring(1, 2) == "c""#,
        // The bytes that no case reads are no string.
        r#"x[2] != "zz""#,
    ];
    holds(&times, input, &hold, &[r#"x[2] == "zz""#, r#"x[2] == "b""#]);
    let until = many.replace("REPEAT", "repeat: until, repeat-until: _.length == 1");
    holds(&until, input, &["x.size == 2"], &[]);
    let until = many.replace("REPEAT", "repeat: until, repeat-until: '_ == \"ab\"'");
    holds(&until, input, &["x.size == 4"], &[]);
    // As long as the one before it is, and one more.
    let grows = many.replace(
        "size: 2",
        "size: '_index == 0 ? 1 : x[_index - 1].length + 1'",
    );
    let grows = grows.replace("REPEAT", "repeat: expr, repeat-expr: 2");
    assert_eq!(
        read(&description(&grows, ""), b"\x01abc"),
        r#"{"n":1,"x":["a","bc"]}"#
    );
}

#[test]
fn what_a_choice_of_strings_must_be_is_checked() {
    let seq = format!(
        "  - {{id: s, type: str, size: 2}}\n{}",
        TEXT.replace("}\n", ", valid: VALID}\n")
    );
    for (valid, expected) in [
        (r#"'"ab"'"#, [true, false]),
        (r#"'"ab\0"'"#, [false, true]),
        ("s", [true, false]),
        (r#"{any-of: ['"ac"', '"ab"']}"#, [true, false]),
        (r#"{any-of: ['"ac"', s]}"#, [true, false]),
        (r#"{min: '"ab\0"'}"#, [false, true]),
        (r#"{max: '"ab"'}"#, [true, false]),
        ("{min: s}", [true, true]),
        ("{max: s}", [true, false]),
        ("{expr: _.length == 2}", [true, false]),
        (r#"{expr: '_ == "ab"'}"#, [true, false]),
    ] {
        let source = description(&seq.replace("VALID", valid), "");
        let read = |chosen| read(&source, &after(chosen, b"abab\0")) != "no match";
        assert_eq!([2, 1].map(read), expected, "{valid}");
        if !valid.contains("expr") {
            assert!(!read(3), "{valid}: nothing is read");
        }
    }
}

#[test]
fn strings_in_two_encodings_or_beside_a_number_have_no_sort_in_common() {
    let seq = "  - {id: x, size: 2, type: {switch-on: n, cases: {1: str, 2: u1}}}
  - {id: z, size: 0, if: 'x == \"ab\"'}
";
    assert_eq!(
        refused(seq),
        ["t/z: expr/a structure compared with a string"]
    );
    // A description gives its strings one encoding: only a model says two.
    let mut library = library(&description(
        &format!("{TEXT}  - {{id: z, size: 0, if: 'x == \"ab\"'}}\n"),
        "",
    ));
    let trame_core::model::What::Switch(choice) = &mut library.roots[0].seq[1].what else {
        panic!("a choice of types");
    };
    let trame_core::model::What::Str { encoding, .. } = &mut choice.cases[1].1 else {
        panic!("a string");
    };
    *encoding = Some("UTF-16LE".into());
    let refused = lower(&library).expect_err("two encodings");
    let refused: Vec<String> = refused.iter().map(Unsupported::to_string).collect();
    assert_eq!(refused, ["t/z: expr/a structure compared with a string"]);
}

// Casts.

/// Whether a condition holds once these fields are read, on each input.
/// Nothing for one that does not match.
fn asked(fields: &str, condition: &str) -> impl Fn(&[u8]) -> Option<bool> + use<> {
    let head = "meta: {id: t, endian: le, encoding: UTF-8, bit-endian: be}\nseq:\n";
    let source = format!("{head}{fields}  - {{id: q, size: 0, if: '{condition}'}}\n");
    let lowered = lowered(&source);
    move |input| {
        let parsed = plan::run(&lowered.plan, input).unwrap()?;
        let data = json(&lowered, &parsed, input).unwrap();
        Some(data.contains("\"q\":"))
    }
}

/// Numbers of 64 bits that no one chose, always the same.
fn drawn(count: usize) -> impl Iterator<Item = u64> {
    let mut state = 0x9e37_79b9_7f4a_7c15_u64;
    std::iter::repeat_with(move || {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        state
    })
    .take(count)
}

/// Floats at the ends of what a type holds, halfway between two of four
/// bytes, on each side of that, and what is no number.
fn floats() -> Vec<f64> {
    let two = |power: i32| 2f64.powi(power);
    let edges = [
        0.0,
        0.1,
        0.9,
        1.5,
        1.0 + two(-24),
        1.0 + 3.0 * two(-24),
        1.0 + two(-24) + two(-52),
        127.9,
        128.0,
        255.9,
        256.0,
        32_768.0,
        65_535.5,
        two(31),
        two(32),
        two(63) - 1024.0,
        two(63),
        two(64) - 2048.0,
        two(64),
        f64::from(f32::MAX),
        f64::from(f32::MAX) + two(102),
        f64::from(f32::MAX) + two(103) - two(76),
        f64::from(f32::MAX) + two(103),
        two(128),
        1e300,
        two(-126),
        two(-126) - two(-150),
        two(-126) - two(-151),
        two(-149),
        two(-150),
        two(-150) + two(-202),
        3.0 * two(-150),
        5e-324,
        f64::INFINITY,
        f64::NAN,
    ];
    edges.into_iter().flat_map(|one| [one, -one]).collect()
}

#[test]
fn a_float_seen_as_one_of_four_bytes_is_the_nearest_of_them() {
    let fields = "  - {id: a, type: f8}\n  - {id: b, type: f4}\n";
    let same = asked(
        fields,
        "a.as<f4> == b and 1 / a.as<f4> == 1 / b or b != b and a.as<f4> != a.as<f4>",
    );
    // Numbers of every size that four bytes have, and some they do not.
    let size = |bits: u64| (bits >> 52 & 0x1ff) + 0x300;
    let any = drawn(4000).map(|bits| f64::from_bits(bits << 9 >> 12 | size(bits) << 52));
    for value in floats().into_iter().chain(any) {
        let near = value as f32;
        let input = [&value.to_le_bytes()[..], &near.to_le_bytes()].concat();
        assert_eq!(same(&input), Some(true), "{value:e} as {near:e}");
    }
    // One of four bytes, and one of eight, are what they are.
    let hold = ["x.as<f8> == x", "x.as<f4> == x", "(x * 1).as<f8> == x"];
    holds("  - {id: x, type: f4}\n", &after(1, F4), &hold, &[]);
    let hold = [
        "[0.1 + y, 1].as<f4[]>.first > 0.1",
        "[0.1 + y, 1].as<f4[]>[n - 1] > 0.1",
        "0.1.as<f4> > 0.1",
        "(0.1 + y).as<f4> > 0.1",
        "(0.1 + y).as<f8> == 0.1",
    ];
    let other = ["(0.1 + y).as<f4>.as<f8> == 0.1"];
    holds("  - {id: y, type: f8}\n", &after(1, &[0; 8]), &hold, &other);
}

#[test]
fn an_integer_seen_as_a_float_is_brought_near_once() {
    // Halfway between two floats of four bytes and one more: a float of
    // eight bytes does not have the one.
    let long = |power: u32| (1u64 << power) + (1 << (power - 24));
    let edges = [0, 1, 16_777_217, 16_777_219, 1 << 53, long(53), long(60)];
    let edges = edges
        .into_iter()
        .flat_map(|one| [one, one + 1, one - one.min(1)]);
    let past = [long(63), long(63) + 1, long(63) - 1, u64::MAX, 1 << 63];
    let all: Vec<u64> = edges.chain(past).chain(drawn(500)).collect();
    let sized = |ty: &str| format!("  - {{id: a, type: {ty}}}\n  - {{id: b, type: f4}}\n");
    let signed = asked(&sized("s8"), "a.as<f4> == b");
    let unsigned = asked(&sized("u8"), "a.as<f4> == b");
    let wide = asked(&sized("u8").replace("f4", "f8"), "a.as<f8> == b");
    let either = "  - {id: n, type: u1}
  - {id: a, type: {switch-on: n, cases: {1: s8, _: u8}}}
  - {id: b, type: f4}
";
    let either = asked(either, "a.as<f4> == b and [a][0].as<f4> == b");
    for value in all.iter().flat_map(|one| [*one, one.wrapping_neg()]) {
        let (below, above) = (value as i64, value);
        let of = |near: f32| [value.to_le_bytes().to_vec(), near.to_le_bytes().to_vec()].concat();
        let both = [of(below as f32), of(above as f32)];
        assert_eq!(signed(&both[0]), Some(true), "{below}");
        assert_eq!(unsigned(&both[1]), Some(true), "{above}");
        assert_eq!(either(&after(1, &both[0])), Some(true), "{below}");
        assert_eq!(either(&after(2, &both[1])), Some(true), "{above}");
        let near = [value.to_le_bytes(), (above as f64).to_le_bytes()].concat();
        assert_eq!(wide(&near), Some(true), "{above}");
    }
    let hold = [
        "n.as<f4> / 2 == 1.5",
        "n / 2 == 1",
        "n.as<f8> == 3",
        "16777217.as<f4> == 16777216",
        "[n, 1].as<f4[]>[n - 3] / 2 == 1.5",
        "[n, 1].as<f4[]>.first / 2 == 1.5",
        "[n, 1].as<f8[]>.max / 2 == 1.5",
    ];
    holds("", b"\x03", &hold, &["n.as<f4> != 3.0"]);
}

#[test]
fn a_float_seen_as_an_integer_is_cut() {
    let whole = |from: i128, to: i128| {
        move |value: f64| {
            // Eight bytes hold a number with a sign or without.
            let most = if to == 1 << 64 { to } else { 1 << 63 };
            let cut = value.trunc();
            let held = value.is_finite() && -(2f64.powi(63)) <= value && value < most as f64;
            let cut = held.then_some(cut as i128)?;
            match to - from == 1 << 64 {
                true => Some(cut as u64),
                false => (from..to).contains(&cut).then_some(cut as u64),
            }
        }
    };
    let two = |bits: u32| 1i128 << bits;
    for (ty, (from, to)) in [
        ("u1", (0, two(8))),
        ("s1", (-two(7), two(7))),
        ("u2", (0, two(16))),
        ("s2be", (-two(15), two(15))),
        ("u4", (0, two(32))),
        ("s4", (-two(31), two(31))),
        ("u8", (0, two(64))),
        ("s8le", (-two(63), two(63))),
        // Eight bytes hold the bits, however many they are.
        ("b3", (0, two(64))),
        ("b12le", (0, two(64))),
    ] {
        let kept = if ty.starts_with('s') { "s8" } else { "u8" };
        let fields = format!("  - {{id: a, type: f8}}\n  - {{id: b, type: {kept}}}\n");
        let same = asked(&fields, &format!("a.as<{ty}> == b"));
        for value in floats() {
            let cut = whole(from, to)(value);
            let input = [value.to_le_bytes(), cut.unwrap_or(0).to_le_bytes()].concat();
            assert_eq!(same(&input), cut.map(|_| true), "{value:e} as {ty}");
        }
    }
    let seq = "  - {id: f, type: f4}\n";
    let hold = ["f.as<u1> == 1", "(f * 2).as<u1> == 3", "(-f).as<s1> == -1"];
    let others = ["f.as<u1> == 1.5", "f.as<u1> == 2"];
    holds(seq, &after(1, F4), &hold, &others);
}

#[test]
fn a_number_seen_as_a_condition_is_true_unless_it_is_zero() {
    let seq = "  - {id: f, type: f8}
  - {id: u, type: u8}
  - {id: s, type: s1}
  - {id: x, type: b1}
  - {id: k, type: b7}
";
    let input = |f: f64, u: u64, s: i8, bits: u8| {
        let bytes = [
            &[3],
            &f.to_le_bytes()[..],
            &u.to_le_bytes(),
            &[s as u8, bits],
        ];
        bytes.concat()
    };
    let conditions = [
        "f.as<bool>",
        "u.as<bool>",
        "s.as<bool>",
        "x.as<bool>",
        "x.as<b1>",
        "k.as<b1le>",
        "k.as<b1le> == true",
        "[s, 0].as<bool[]>.first == true",
        "(u + n - 3).as<bool>",
        "[s, 0].as<bool[]>[n - 3]",
        "s.as<bool> == true",
        "not (s.as<bool> == false)",
    ];
    holds(seq, &input(0.5, 1 << 63, -1, 0x82), &conditions, &[]);
    holds(seq, &input(f64::NAN, 1, 2, 0xff), &conditions, &[]);
    holds(seq, &input(-0.0, 0, 0, 0), &[], &conditions);
    // What 64 bits do not hold is not zero, whatever they are.
    let more = ["(u + s).as<bool>", "(u + 1).as<bool>"];
    holds(seq, &input(0.0, u64::MAX, 1, 0), &more, &[]);
    // It is a condition for what chooses on it, and is counted as one.
    let choice = "  - {id: c, type: {switch-on: n.as<bool>, cases: {true: u1, false: u2}}}
  - {id: l, size: 1, repeat: until, repeat-until: _index.as<bool>}
  - {id: r, size: n.as<bool>.to_i + 1}
";
    let source = description(choice, "");
    assert_eq!(
        read(&source, b"\x02\x07abcd"),
        r#"{"n":2,"c":7,"l":["61","62"],"r":"6364"}"#
    );
    assert_eq!(
        read(&source, b"\0\x07\x01abcd"),
        r#"{"n":0,"c":263,"l":["61","62"],"r":"63"}"#
    );
}

#[test]
fn a_number_seen_as_bits_is_what_eight_bytes_hold() {
    let hold = [
        "n.as<b3> == 9",
        "(n + 1).as<b2> == 10",
        "n.as<b12le> + 1 == 10",
        "(n - 10).as<b3> == 18446744073709551615",
        "(n - 10).as<b3> > 5",
        "[n, 1].as<b3[]>.max == 9",
        "f\"{n.as<b3>}\" == \"9\"",
    ];
    holds("", b"\x09", &hold, &["n.as<b3> == 1"]);
}

#[test]
fn a_cast_to_what_says_less_changes_nothing() {
    let types = "  sub: {seq: [{id: q, type: u1}, {id: r, type: u1, if: _io.size > 2}]}
  of: {params: [{id: s, type: struct}, {id: i, type: io}], seq: [{id: v, size: s._io.size - i.pos}]}
";
    let seq = "  - {id: s, type: sub, size: 3}
  - {id: x, size: 2, type: {switch-on: n, cases: {1: one, _: one}}}
  - {id: l, type: sub, size: 1, repeat: expr, repeat-expr: 2}
  - {id: h, type: 'of(s.as<struct>, x.as<struct>._io.as<io>)'}
  - {id: q, size: 0, if: 'CONDITION'}
";
    for condition in [
        "s.as<struct>._io.size == 3",
        "s._io.as<io>.size == 3",
        "s._io.as<io>.as<any>.as<io>.pos == 2",
        "s.as<any>.as<sub>.q == 5",
        "s.as<struct>.as<sub>.q == 5",
        "x.as<struct>._io.size == 2",
        "x.as<any>.as<one>.a == 7",
        "l.as<struct[]>.size == 2",
        "l.as<struct[]>[1]._io.size == 1",
        "[s, l[0]].as<struct[]>[0]._io.size == 3",
        "n.as<any>.as<u1> == 1",
        "_io.as<io>.size == 10",
    ] {
        let source = description(&seq.replace("CONDITION", condition), types);
        assert_eq!(
            read(&source, b"\x01\x05\x06.\x07.\x08\x09.."),
            r#"{"n":1,"s":{"q":5,"r":6},"x":{"a":7},"l":[{"q":8},{"q":9}],"h":{"v":"2e2e"},"q":""}"#,
            "{condition}"
        );
    }
    // An instance is read in a stream that is seen as one.
    let types = "  sub: {seq: [{id: q, type: u1}]}
instances:
  w: {io: s._io.as<io>, pos: 1, type: u1}
  v: {io: 's.as<struct>._io', pos: 2, type: u1}
";
    let source = description("  - {id: s, type: sub, size: 3}\n", types);
    assert_eq!(
        read(&source, b"\x01\x05\x06\x07"),
        r#"{"n":1,"s":{"q":5},"w":6,"v":7}"#
    );
}

// Parameters of any type.

/// A field of each sort after the byte `n`, then a type that is handed each
/// of these arguments, and shows whether what it says of it holds.
fn handed(all: &[(&str, &str)]) -> String {
    let mut seq = String::from(
        "  - {id: f, type: f4}
  - {id: s, type: str, size: 2}
  - {id: l, type: u1, repeat: expr, repeat-expr: 2}
  - {id: bit, type: b1}
  - {id: bits, type: b7}
  - {id: o, type: one, size: 3}
  - {id: ls, type: one, size: 1, repeat: expr, repeat-expr: 2}
  - {id: x, size: 2, type: {switch-on: n, cases: {3: one, _: two}}}
  - {id: m, size: 1, type: {switch-on: n, cases: {3: one, _: u1}}}
  - {id: u, type: u8}
",
    );
    let mut types = String::new();
    for (place, (arg, condition)) in all.iter().enumerate() {
        let (arg, condition) = (arg.replace('\'', "''"), condition.replace('\'', "''"));
        seq += &format!("  - {{id: q{place}, type: 'taker{place}({arg})'}}\n");
        types += &format!(
            "  taker{place}: {{params: [{{id: p, type: any}}], \
             seq: [{{id: v, size: 0, if: '{condition}'}}]}}\n"
        );
    }
    description(&seq, &types)
}

const EACH: &[u8] = b"\x03\x00\x00\xc0?ab\x05\x06\x82\x07\x08\x09\x0a\x0b\x0c\x0d\x0e\
\xff\xff\xff\xff\xff\xff\xff\xff";

#[test]
fn a_parameter_of_any_type_is_what_it_is_handed() {
    let all = [
        ("n", "p.as<u1> == 3"),
        ("n", "p.as<f4> / 2 == 1.5"),
        ("n", "p.as<bool>"),
        ("n + 1", "p.as<u2> == 4"),
        ("u", "p.as<u8> > 1"),
        ("-1", "p.as<s1> == -1"),
        ("f", "p.as<f4> == 1.5"),
        ("n + 0.5", "p.as<f8> == 3.5"),
        ("s", "p.as<str> == \"ab\""),
        ("s", "p.as<str>.length == 2"),
        ("s + \"c\"", "p.as<str> == \"abc\""),
        ("\"c\"", "p.as<str> < \"d\""),
        ("[1, 2]", "p.as<bytes>.length == 2"),
        ("bit", "p.as<bool>"),
        ("n == 3", "p.as<bool>"),
        ("bits", "p.as<b7> == 2"),
        ("l", "p.as<u1[]>[1] == 6"),
        ("l", "p.as<u1[]>.size == 2 and p.as<u1[]>.last == 6"),
        ("l[n - 2]", "p.as<u1> == 6"),
        ("[n, 4]", "p.as<u1[]>.first == 3"),
        ("o", "p.as<one>.a == 7"),
        ("o", "p.as<one>.b == 8"),
        ("o", "p.as<struct>._io.size == 3"),
        ("o", "p.as<any>.as<one>.a == 7"),
        ("o._io", "p.as<io>.size == 3"),
        ("ls", "p.as<one[]>[1].a == 11"),
        ("ls", "p.as<one[]>.first.b == 11"),
        ("ls[1]", "p.as<one>.a == 11"),
        ("_root", "p.as<t>.n == 3"),
        ("x", "p.as<one>.a == 12"),
        // One type of a choice between a structure and a number.
        ("m", "p.as<one>.a == 14"),
    ];
    let data = read(&handed(&all), EACH);
    for (place, (arg, condition)) in all.iter().enumerate() {
        let one = format!("\"q{place}\":{{\"v\":\"\"}}");
        assert!(data.contains(&one), "{arg}: {condition}\n{data}");
    }
    let none = [
        ("n", "p.as<u1> == 4"),
        ("n - 3", "p.as<bool>"),
        ("f", "p.as<f4> == 1"),
        ("s", "p.as<str> == \"ac\""),
        ("n != 3", "p.as<bool>"),
        ("l", "p.as<u1[]>[0] == 6"),
        ("o", "p.as<one>.a == 8"),
        ("o._io", "p.as<io>.size == 4"),
    ];
    let data = read(&handed(&none), EACH);
    assert_eq!(data.matches("\":{}").count(), none.len(), "{data}");
}

/// The names of the rules of a plan, sorted, without the first type.
fn rules(source: &str) -> Vec<String> {
    let plan = lowered(source).plan;
    let names = plan.rules.iter().map(|rule| rule.name.clone());
    let mut names: Vec<String> = names.filter(|name| name.contains("::")).collect();
    names.sort();
    names
}

/// A type that is handed a value of any type and reads a byte, and what
/// reads it.
fn taken(seq: &str) -> String {
    let types = "  taker: {params: [{id: p, type: any}], seq: [{id: v, type: u1}]}\n";
    description(seq, types)
}

#[test]
fn a_type_is_written_for_each_list_of_sorts_that_it_is_handed() {
    // Handed one sort everywhere, it is one type.
    let same = "  - {id: x, type: taker(n)}
  - {id: y, type: taker(n + 1)}
  - {id: z, type: 'taker(x.v)', repeat: expr, repeat-expr: 2}
";
    assert_eq!(rules(&taken(same)), ["t::taker"]);
    let data = r#"{"n":1,"x":{"v":2},"y":{"v":3},"z":[{"v":4},{"v":5}]}"#;
    assert_eq!(read(&taken(same), b"\x01\x02\x03\x04\x05"), data);
    // The first case of a choice comes before the others.
    let cases = "  - {id: x, type: {switch-on: n, cases: {1: taker(n), _: 'taker(\"a\")'}}}\n";
    assert_eq!(rules(&taken(cases)), ["t::taker", "t::taker<str>"]);
    // Structures of two types are of one sort.
    let others = "  - {id: a, type: one}
  - {id: b, type: two}
  - {id: x, type: taker(a)}
  - {id: y, type: taker(b)}
  - {id: z, type: 'taker(\"a\")'}
  - {id: w, type: taker(n)}
  - {id: v, type: 'taker(\"b\" + \"c\")'}
";
    let expected = [
        "t::one",
        "t::taker",
        "t::taker<s8le>",
        "t::taker<str>",
        "t::two",
    ];
    assert_eq!(rules(&taken(others)), expected);
    let data = concat!(
        r#"{"n":1,"a":{"a":2},"b":{"a":3,"c":4},"x":{"v":5},"y":{"v":6},"#,
        r#""z":{"v":7},"w":{"v":8},"v":{"v":9}}"#,
    );
    assert_eq!(
        read(&taken(others), b"\x01\x02\x03\x04\x05\x06\x07\x08\x09"),
        data
    );
}

#[test]
fn what_hands_on_what_it_is_handed_hands_what_that_is() {
    let types = "  outer: {params: [{id: p, type: any}], seq: [{id: i, type: inner(p)}]}
  inner: {params: [{id: p, type: any}], seq: [{id: v, type: leaf(p)}, {id: w, type: leaf(n)}],
    instances: {n: {value: 1}}}
  leaf: {params: [{id: p, type: any}], seq: [{id: v, type: u1}]}
";
    let seq = "  - {id: a, type: one}\n  - {id: x, type: outer(n)}\n  - {id: y, type: outer(a)}\n";
    let source = description(seq, types);
    let expected = [
        "t::inner",
        "t::inner<struct>",
        "t::leaf",
        "t::leaf<struct>",
        "t::one",
        "t::outer",
        "t::outer<struct>",
    ];
    assert_eq!(rules(&source), expected);
    assert_eq!(
        read(&source, b"\x01\x02\x03\x04\x05\x06"),
        r#"{"n":1,"a":{"a":2},"x":{"i":{"v":{"v":3},"w":{"v":4}}},"y":{"i":{"v":{"v":5},"w":{"v":6}}}}"#
    );
    // Itself, and through the types that are read inside it.
    let types = "  again:
    params: [{id: p, type: any}, {id: k, type: u1}]
    seq:
      - {id: v, size: 0, if: p.as<one>.a == 2}
      - {id: inside, type: held}
      - {id: next, type: 'again(p, k - 1)', if: k > 0}
    types: {held: {seq: [{id: v, type: u1, if: _parent.p.as<one>.a == 2}]}}
";
    let seq = "  - {id: a, type: one}\n  - {id: x, type: 'again(a, n)'}\n";
    assert_eq!(
        read(&description(seq, types), b"\x01\x02\x03\x04"),
        r#"{"n":1,"a":{"a":2},"x":{"v":"","inside":{"v":3},"next":{"v":"","inside":{"v":4}}}}"#
    );
}

#[test]
fn a_type_is_written_for_no_more_lists_than_a_bound() {
    // As many as there are ways to hand three values, each of five sorts.
    let sorts = ["n", "0.5", "\"a\"", "n == 1", "_io"];
    let ways = |count: usize| {
        let mut seq = String::new();
        for way in 0..count {
            let [a, b, c] = [way % 5, way / 5 % 5, way / 25].map(|sort| sorts[sort]);
            seq += &format!("  - {{id: x{way}, type: 'taker({a}, {b}, {c})'}}\n");
        }
        let any = "{id: a, type: any}, {id: b, type: any}, {id: c, type: any}";
        let types = format!("  taker: {{params: [{any}], seq: [{{id: v, type: u1}}]}}\n");
        description(&seq, &types)
    };
    // One of them is that of the type itself.
    let most = lowered(&ways(MAX_COPIES + 1));
    let input: Vec<u8> = (0..MAX_COPIES as u8 + 2).collect();
    let parsed = plan::run(&most.plan, &input).unwrap().expect("a match");
    assert_eq!(parsed.end, input.len());
    let refused = |source: &str| lower(&library(source)).expect_err("more than the bound");
    let past = "type/more than 64 copies of types that are handed values of any type";
    let found = refused(&ways(MAX_COPIES + 2));
    assert_eq!(found.len(), 1);
    assert_eq!((&found[0].at[..], &found[0].construct[..]), ("t/x65", past));
    // A type that hands itself more each time ends there too.
    let types = "  grows:
    params: [{id: p, type: any}]
    seq: [{id: v, type: u1}, {id: next, type: 'grows([p])', if: v > 0}]
";
    let found = refused(&description("  - {id: x, type: grows(n)}\n", types));
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0].construct, past);
}

#[test]
fn a_value_is_handed_on_through_no_more_types_than_a_bound() {
    let chain = |count: usize| {
        let mut types = String::new();
        for place in 1..count {
            types += &format!(
                "  c{place}: {{params: [{{id: p, type: any}}], \
                 seq: [{{id: v, type: c{}(p)}}]}}\n",
                place + 1
            );
        }
        types += &format!(
            "  c{count}: {{params: [{{id: p, type: any}}], \
             seq: [{{id: v, type: u1, if: p.as<u1> == 1}}]}}\n"
        );
        description("  - {id: x, type: c1(n)}\n", &types)
    };
    let most = lowered(&chain(MAX_PASSES));
    let end = plan::run(&most.plan, b"\x01\x02")
        .unwrap()
        .map(|parsed| parsed.end);
    assert_eq!(end, Some(2));
    let refused = lower(&library(&chain(MAX_PASSES + 1))).expect_err("more than the bound");
    let refused: Vec<String> = refused.iter().map(Unsupported::to_string).collect();
    // Said where it is asked for.
    let past = format!(
        "t::c{}/v: expr/parameter that is not an integer",
        MAX_PASSES + 1
    );
    assert_eq!(refused, [past]);
}

#[test]
fn a_copy_is_the_structure_around_and_the_one_that_is_handed() {
    let types =
        "  taker: {params: [{id: p, type: any}], seq: [{id: v, type: u1}, {id: b, type: body}]}
  body: {seq: [{id: c, type: u1, if: _parent.v == 3}]}
  told: {params: [{id: of, type: taker}], seq: [{id: v, type: u1, if: of.v == 5}]}
";
    let seq = "  - {id: a, type: one}
  - {id: x, type: taker(n)}
  - {id: y, type: taker(a)}
  - {id: z, type: told(x)}
  - {id: w, type: told(y)}
";
    assert_eq!(
        read(&description(seq, types), b"\x01\x02\x03\x04\x05\x06"),
        r#"{"n":1,"a":{"a":2},"x":{"v":3,"b":{"c":4}},"y":{"v":5,"b":{}},"z":{},"w":{"v":6}}"#
    );
}

#[test]
fn a_type_that_is_not_read_hands_nothing() {
    let seq = "  - {id: x, type: {switch-on: n, cases: {1: taker(n), 2: one}}}
  - {id: z, size: x.as<taker>.v}
";
    let not_read = "  loose: {params: [{id: p, type: any}], seq: [{id: v, type: taker(p)}]}\n";
    let source = taken(seq) + not_read;
    assert_eq!(
        read(&source, b"\x01\x02ab"),
        r#"{"n":1,"x":{"v":2},"z":"6162"}"#
    );
}

#[test]
fn an_array_of_a_type_with_copies_is_handed_as_what_it_is() {
    let seq = "  - {id: x, type: taker(\"a\")}
  - {id: y, type: taker(n), repeat: expr, repeat-expr: 2}
  - {id: z, type: 'told(y.as<taker[]>)'}
";
    let told = "  told: {params: [{id: of, type: 'taker[]'}], seq: [{id: v, size: 'of[1].v'}]}\n";
    let source = taken(seq) + told;
    let data = r#"{"n":1,"x":{"v":2},"y":[{"v":3},{"v":1}],"z":{"v":"61"}}"#;
    assert_eq!(read(&source, b"\x01\x02\x03\x01a"), data);
}

#[test]
fn a_cast_to_a_type_with_copies_is_to_the_one_that_is_read() {
    let both = "  - {id: a, type: one}
  - {id: x, type: taker(n)}
  - {id: y, type: taker(a), repeat: expr, repeat-expr: 2}
";
    let hold = "x.as<taker>.v == 3 and y[1].as<taker>.v == 5 and y.as<taker[]>[0].v == 4 \
                and y[0].as<struct>.as<taker>.p.as<one>.a == 2 and x.p.as<u1> == 1";
    let source = taken(&format!("{both}  - {{id: z, size: 0, if: '{hold}'}}\n"));
    let data = r#"{"n":1,"a":{"a":2},"x":{"v":3},"y":[{"v":4},{"v":5}],"z":""}"#;
    assert_eq!(read(&source, b"\x01\x02\x03\x04\x05"), data);
    // Which one is read is said by the file here.
    let either = "  - {id: a, type: one}
  - {id: x, type: {switch-on: n, cases: {1: taker(n), 2: taker(a), 3: one}}}
  - {id: z, size: x.as<taker>.v}
";
    let refused = lower(&library(&taken(either))).expect_err("of two sorts");
    let refused: Vec<String> = refused.iter().map(Unsupported::to_string).collect();
    let several = "t/z: expr/cast to a type that is handed values of several sorts";
    assert_eq!(refused, [several]);
    // Handed one sort in both, it is one type.
    let source = taken(&either.replace("taker(n)", "taker(a)"));
    assert_eq!(
        read(&source, b"\x02\x02\x01."),
        r#"{"n":2,"a":{"a":2},"x":{"v":1},"z":"2e"}"#
    );
    assert_eq!(read(&source, b"\x03\x02\x01"), "no match");
}

#[test]
fn a_description_that_is_imported_is_handed_values_of_any_type() {
    let first = "
meta: {id: t, imports: [other]}
seq:
  - {id: n, type: u1}
  - {id: x, type: other(n)}
  - {id: y, type: other(x)}
  - {id: z, size: 0, if: x.as<other>.v == 2 and y.as<other>.v == 3}
types:
  nested: {seq: [{id: v, type: u1}]}
";
    let other = "
meta: {id: other}
params: [{id: p, type: any}]
seq:
  - {id: v, type: u1}
  - {id: w, type: nested}
  - {id: k, type: 'other::nested'}
types:
  nested: {seq: [{id: v, size: 1}]}
";
    let library = Library {
        roots: vec![import(first).unwrap(), import(other).unwrap()],
        imports: vec![vec![1], vec![]],
    };
    let lowered = lower(&library).unwrap_or_else(|refused| panic!("{refused:?}"));
    let input = b"\x01\x02ab\x03cd";
    let parsed = plan::run(&lowered.plan, input).unwrap().expect("a match");
    assert_eq!(
        json(&lowered, &parsed, input).unwrap(),
        concat!(
            r#"{"n":1,"x":{"v":2,"w":{"v":"61"},"k":{"v":"62"}},"#,
            r#""y":{"v":3,"w":{"v":"63"},"k":{"v":"64"}},"z":""}"#,
        )
    );
}

#[test]
fn an_element_of_an_array_seen_as_another_is_the_element_seen_so() {
    let seq = "  - {id: l, type: u1, repeat: expr, repeat-expr: 3}
  - {id: o, type: one, size: 2, repeat: expr, repeat-expr: 2}
";
    let input = b"\x01\x05\x00\x07\x08\x09\x0a\x0b";
    let hold = [
        "l.as<u2[]>[0] == 5",
        "l.as<f4[]>[0] / 2 == 2.5",
        "l.as<bool[]>[n - 1]",
        "l.as<bool[]>.first == true",
        "l.as<s8[]>.last == 7",
        "l.as<u2[]>.size == 3",
        "o.as<struct[]>[1]._io.size == 2",
        "o.as<one[]>[n].a == 10",
        "o.as<one[]>.last.a == 10",
    ];
    let others = ["l.as<bool[]>[1]", "l.as<u2[]>[1] == 5"];
    holds(seq, input, &hold, &others);
    // Of all the elements together a cast is refused, unless it is to what
    // they are.
    holds(seq, input, &["l.as<u1[]>.max == 7"], &[]);
    let max = format!("{seq}  - {{id: z, size: 'l.as<u2[]>.max'}}\n");
    assert_eq!(refused(&max), ["t/z: expr/cast to an array"]);
}
