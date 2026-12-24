//! The `suite` command, on descriptions, specifications and bytes written
//! for these tests, laid out as Kaitai Struct's test suite is.

use std::fs;
use std::path::PathBuf;
use std::process::Command;

use trame_bench::suite::data::Data;
use trame_bench::suite::{Engines, Judged, Outcome, Row, Verdict, read, read_from, render};
use trame_core::expr;
use trame_core::model::Library;
use trame_ksy::import::import;
use trame_ksy::yaml;

/// A suite in a directory of its own, removed at the end.
struct Suite(PathBuf);

impl Suite {
    fn new(test: &str) -> Suite {
        let dir = std::env::temp_dir().join(format!("trame-suite-{}-{test}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let suite = Suite(dir);
        for dir in ["formats", "spec/ks", "src"] {
            fs::create_dir_all(suite.0.join(dir)).unwrap();
        }
        suite
    }

    fn write(&self, path: &str, content: impl AsRef<[u8]>) -> &Suite {
        let path = self.0.join(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, content).unwrap();
        self
    }

    /// A description, bytes, and what is said of them after `data`.
    fn add(&self, name: &str, description: &str, bytes: &[u8], said: &str) -> &Suite {
        let ksy = format!("meta:\n  id: {name}\n{description}");
        self.write(&format!("formats/{name}.ksy"), ksy)
            .write(&format!("src/{name}.bin"), bytes)
            .write(
                &format!("spec/ks/{name}.kst"),
                format!("id: {name}\ndata: {name}.bin\n{said}"),
            )
    }

    fn rows(&self) -> Vec<Row> {
        read(&self.0).unwrap()
    }

    /// The only row.
    fn row(&self) -> Row {
        let [row] = <[Row; 1]>::try_from(self.rows()).unwrap();
        row
    }
}

impl Drop for Suite {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn asserts(asserts: &[(&str, &str)]) -> String {
    let quoted = |text: &str| format!("'{}'", text.replace('\'', "''"));
    let one = |(actual, expected): &(&str, &str)| {
        let (actual, expected) = (quoted(actual), quoted(expected));
        format!("  - actual: {actual}\n    expected: {expected}\n")
    };
    format!("asserts:\n{}", asserts.iter().map(one).collect::<String>())
}

/// What judging these asserts gives, on a description named `t`.
fn judged(test: &str, description: &str, bytes: &[u8], said: &[(&str, &str)]) -> Vec<Judged> {
    let suite = Suite::new(test);
    suite.add("t", description, bytes, &asserts(said));
    let row = suite.row();
    assert_eq!(row.asserts.len(), said.len(), "{row:?}");
    row.asserts
}

/// Checks that every assert holds, and by whom.
fn all_hold(judged: &[Judged], engines: &Engines) {
    for one in judged {
        assert_eq!(one.verdict, Verdict::Holds, "{one:?}");
        assert_eq!(one.engines, *engines, "{one:?}");
    }
}

fn found(one: &Judged) -> &str {
    match &one.verdict {
        Verdict::Fails(found) => found,
        other => panic!("{other:?} for {} == {}", one.actual, one.expected),
    }
}

fn form(one: &Judged) -> &str {
    match &one.verdict {
        Verdict::NotJudged(form) => form,
        other => panic!("{other:?} for {} == {}", one.actual, one.expected),
    }
}

/// One field of each kind.
const KINDS: &str = "
  endian: le
  encoding: UTF-8
seq:
  - {id: byte, type: u1}
  - {id: less, type: s2}
  - {id: big, type: u8}
  - {id: flag, type: b1}
  - {id: rest, type: b7}
  - {id: single, type: f4}
  - {id: double, type: f8}
  - {id: text, type: str, size: 3}
  - {id: raw, size: 2}
  - {id: none, size: 0}
  - {id: kind, type: u1, enum: kind}
  - {id: odd, type: u1, enum: kind}
  - {id: pairs, type: pair, repeat: expr, repeat-expr: 2}
  - {id: names, type: str, size: 1, repeat: expr, repeat-expr: 2}
  - {id: away, type: u1, if: byte == 0}
types:
  pair:
    seq:
      - {id: len, type: u1}
      - {id: body, size: len}
enums:
  kind:
    1: one
    2: two
";

fn kinds() -> Vec<u8> {
    let mut bytes = vec![16, 0xfe, 0xff];
    bytes.extend([0xff; 8]);
    bytes.push(0b1000_0011);
    bytes.extend(0.3f32.to_le_bytes());
    bytes.extend(0.3f64.to_le_bytes());
    bytes.extend("é!".as_bytes());
    bytes.extend([0, 255]);
    bytes.extend([2, 9]);
    bytes.extend([1, 7, 2, 8, 9]);
    bytes.extend(b"ab");
    bytes
}

#[test]
fn a_value_of_each_kind_in_the_data_is_compared_with_the_one_expected() {
    let holds = [
        ("byte", "0x10"),
        ("less", "-2"),
        ("big", "0xffff_ffff_ffff_ffff"),
        ("flag", "true"),
        ("rest", "0b11"),
        ("single", "0.3"),
        ("double", "0.3"),
        ("text", "\"é!\""),
        ("text.length", "2"),
        ("raw", "[0, 0xff]"),
        ("raw", "[0, 0xff].as<bytes>"),
        ("none", "[].as<bytes>"),
        ("none.size", "0"),
        ("kind", "t::kind::two"),
        ("odd", "9"),
        ("pairs.size", "2"),
        ("pairs[1].len", "1 + 1"),
        ("pairs[1].body", "[8, 9]"),
        ("names", "[\"a\", \"b\"]"),
        ("away", "null"),
        ("null", "null"),
    ];
    let holds = judged("kinds", KINDS, &kinds(), &holds);
    all_hold(&holds, &Engines::NotAsked);
}

#[test]
fn a_value_that_is_not_the_one_expected_is_told() {
    let cases = [
        ("byte", "17", "16"),
        ("flag", "1", "true"),
        ("single", "0.31", "0.30000001192092896"),
        // Eight bytes keep more digits than four.
        ("double", "0.30000000001", "0.3"),
        ("text", "\"e\"", "\"é!\""),
        ("text", "[1]", "\"é!\""),
        ("raw", "[0]", "bytes [0x00, 0xff]"),
        ("kind", "t::kind::one", "t::kind::two"),
        ("kind", "2", "t::kind::two"),
        ("odd", "8", "9, which t::kind does not name"),
        (
            "pairs",
            "[]",
            "[a structure of type t::pair, a structure of type t::pair]",
        ),
        ("names", "[\"a\", \"c\"]", "[\"a\", \"b\"]"),
        ("names", "[\"a\"]", "[\"a\", \"b\"]"),
        ("away", "0", "null"),
        ("byte", "null", "16"),
        ("pairs[0]", "null", "a structure of type t::pair"),
        (
            "pairs[2].len",
            "1",
            "an error: index 2 out of range for length 2",
        ),
        (
            "away.len",
            "1",
            "an error: invalid `len` of what was not read",
        ),
    ];
    let said: Vec<(&str, &str)> = cases.iter().map(|case| (case.0, case.1)).collect();
    let judged = judged("told", KINDS, &kinds(), &said);
    for (one, (.., told)) in judged.iter().zip(cases) {
        assert_eq!(found(one), told, "{one:?}");
        assert_eq!(one.engines, Engines::NotAsked, "{one:?}");
    }
}

#[test]
fn text_that_is_not_text_in_its_encoding_is_bytes_and_in_another_is_not_judged() {
    let description = "
seq:
  - {id: a, type: str, size: 1, encoding: ascii}
  - {id: b, type: str, size: 1, encoding: KOI8-U}
  - {id: c, type: str, size: 1, encoding: UTF-16LE}
";
    let said = [("a", "\"x\""), ("b", "\"x\""), ("c", "\"x\"")];
    let judged = judged("encodings", description, &[0xff, b'x', b'x'], &said);
    assert_eq!(found(&judged[0]), "bytes [0xff]");
    assert_eq!(
        form(&judged[1]),
        "text in KOI8-U, which trame gives as bytes"
    );
    assert_eq!(found(&judged[2]), "bytes [0x78]");
}

#[test]
fn a_computed_value_is_worked_out_and_confirmed_by_the_engines() {
    let description = "
seq:
  - {id: n, type: u1}
  - {id: items, type: 'item(n + 1, _index, true)', repeat: expr, repeat-expr: 2}
types:
  item:
    params:
      - {id: base, type: u1}
      - {id: place, type: u1}
      - {id: 'on', type: b1}
    seq:
      - {id: x, type: u1}
    instances:
      sum: {value: x + base * place}
      up: {value: '_parent.n + _root.n + x'}
enums:
  kind: {5: five}
instances:
  twice: {value: n * 2}
  below: {value: (0 - n) / 2}
  named: {value: n, enum: kind}
  gone: {value: n, if: n == 0}
  same: {value: 'items[1]'}
";
    let said = [
        ("twice", "10"),
        ("below", "-3"),
        ("named", "t::kind::five"),
        ("items[1].sum", "9"),
        ("items[1].place", "1"),
        ("items[1].up", "13"),
    ];
    let one = judged("computed", description, &[5, 2, 3], &said);
    all_hold(&one, &Engines::Hold);
    let said = [
        ("gone", "null"),
        ("items[1]._parent.n", "5"),
        ("n + 1", "6"),
    ];
    all_hold(
        &judged("values", description, &[5, 2, 3], &said),
        &Engines::NotAsked,
    );
    let said = [
        ("items[1].sum", "10"),
        ("same.x", "3"),
        ("items[1].on", "true"),
    ];
    let judged = judged("others", description, &[5, 2, 3], &said);
    assert_eq!(found(&judged[0]), "9");
    assert_eq!(judged[0].engines, Engines::Deny);
    // A computed value stays one when it is looked at again.
    assert_ne!(judged[1].engines, Engines::NotAsked);
    assert_ne!(judged[2].engines, Engines::NotAsked);
    assert_eq!(judged[2].verdict, Verdict::Holds);
}

#[test]
fn a_computed_value_is_known_as_one_each_time_it_is_named() {
    // One piece more than a plan joins.
    let digits = "{n}".repeat(65);
    let description = format!(
        "seq:\n  - {{id: n, type: u1}}\ninstances:\n  many: {{value: 'f\"{digits}\".length'}}\n"
    );
    let said = [("many", "65"), ("many", "65")];
    let judged = judged("again", &description, &[5], &said);
    for one in &judged {
        assert_eq!(one.verdict, Verdict::Holds);
        assert!(
            matches!(&one.engines, Engines::Refuse(names) if !names.is_empty()),
            "{one:?}"
        );
    }
}

#[test]
fn a_choice_of_types_is_followed_to_the_case_that_was_read() {
    let description = "
seq:
  - {id: items, type: item, repeat: eos}
types:
  item:
    seq:
      - {id: tag, type: u1}
      - id: body
        size: 2
        type:
          switch-on: which
          cases:
            1: one
            2: two
    instances:
      which: {value: tag}
  one:
    seq:
      - {id: a, type: u1}
  two:
    seq:
      - {id: b, type: s1}
";
    let said = [
        ("items[0].body.as<t::one>.a", "7"),
        ("items[1].body.as<t::two>.b", "-1"),
        ("items[2].body.as<bytes>", "[5, 6]"),
    ];
    let bytes = [1, 7, 0, 2, 255, 0, 3, 5, 6];
    all_hold(
        &judged("choice", description, &bytes, &said),
        &Engines::NotAsked,
    );
    let said = [
        ("items[0].body.as<t::two>.b", "7"),
        ("items[2].body.as<t::one>.a", "5"),
        ("items[0].body.as<bytes>", "[7, 0]"),
        ("items[0].body.as<t::three>.c", "7"),
    ];
    let judged = judged("miscast", description, &bytes, &said);
    let wrong = "an error: invalid a structure of type t::one as t::two";
    assert_eq!(found(&judged[0]), wrong);
    assert_eq!(
        found(&judged[1]),
        "an error: invalid bytes [0x05, 0x06] as t::one"
    );
    assert_eq!(found(&judged[2]), "an error: invalid object as bytes");
    assert_eq!(form(&judged[3]), "cast to t::three");
}

#[test]
fn a_number_seen_as_another_keeps_its_value_or_is_an_error() {
    let description = "
seq:
  - {id: n, type: u1, enum: kind}
  - {id: list, type: u1, repeat: expr, repeat-expr: 1}
enums:
  kind: {200: big}
";
    let said = [
        ("200.as<u1>", "200"),
        ("255.as<u1>", "255"),
        ("127.as<s1>", "127"),
        ("(-128).as<s1>", "-128"),
        ("n.as<u1>", "200"),
        ("true.as<u1>", "1"),
        ("0.1.as<f4> == 0.1", "false"),
        ("0.1.as<f8>", "0.1"),
        ("3.as<f8>", "3.0"),
        ("\"a\".as<str>", "\"a\""),
        ("list.as<u1[]>", "[1]"),
    ];
    all_hold(
        &judged("casts", description, &[200, 1], &said),
        &Engines::NotAsked,
    );
    let said = [
        ("256.as<u1>", "0"),
        ("(-1).as<u4>", "0"),
        ("128.as<s1>", "0"),
        ("(-129).as<s1>", "0"),
        ("\"a\".as<u1>", "0"),
        ("[256].as<bytes>", "[0]"),
        ("1.as<u1[]>", "[1]"),
    ];
    let judged = judged("uncast", description, &[200, 1], &said);
    let told: Vec<&str> = judged.iter().map(found).collect();
    let expected = [
        "an error: invalid 256 as u1",
        "an error: invalid -1 as u4",
        "an error: invalid 128 as s1",
        "an error: invalid -129 as s1",
        "an error: invalid \"a\" as u1",
        "an error: invalid list as bytes",
        "an error: invalid 1 as u1[]",
    ];
    assert_eq!(told, expected);
}

#[test]
fn what_cannot_be_evaluated_is_said_and_does_not_fail() {
    let description = "
seq:
  - {id: n, type: u1}
instances:
  itself: {value: itself}
  zipped: {pos: 0, size: 1, process: 'mine([])'}
";
    let said = [
        ("n +", "1"),
        ("n", "1 +"),
        ("n", "t::kind::one"),
        ("zipped", "[1]"),
        ("itself", "1"),
        ("missing", "1"),
        ("n.to_x", "1"),
        ("n + \"a\"", "1"),
        ("_io", "1"),
    ];
    let judged = judged("left", description, &[1], &said);
    let forms: Vec<&str> = judged.iter().map(form).collect();
    assert!(
        forms[0].starts_with("expression that is not parsed: "),
        "{}",
        forms[0]
    );
    assert!(
        forms[1].starts_with("expression that is not parsed: "),
        "{}",
        forms[1]
    );
    let expected = [
        "enum that is not found: t::kind",
        "instance that the parser leaves unread",
        "evaluator: expression too deep",
        "name that the description does not say: missing",
        "evaluator: no `to_x` on int",
        "evaluator: `+` does not apply to int and str",
        "stream (`_io`)",
    ];
    assert_eq!(forms[2..], expected);
    assert!(
        judged[2..]
            .iter()
            .all(|one| matches!(one.engines, Engines::Refuse(_)))
    );
}

#[test]
fn what_the_evaluator_cannot_say_is_judged_by_the_engines_when_they_can() {
    let description = "
seq:
  - {id: n, type: u1}
instances:
  size: {value: _io.size}
";
    let judged = judged(
        "engines",
        description,
        &[1, 2],
        &[("size", "2"), ("size", "3")],
    );
    assert_eq!(
        (&judged[0].verdict, &judged[0].engines),
        (&Verdict::Holds, &Engines::Hold)
    );
    assert_eq!(
        (found(&judged[1]), &judged[1].engines),
        ("another value", &Engines::Deny)
    );
}

#[test]
fn an_error_may_be_what_working_a_value_out_gives() {
    let suite = Suite::new("raised");
    let description = "
seq:
  - {id: s, type: str, size: 1, encoding: ASCII}
instances:
  number: {value: s.to_i}
  far: {value: _io.size}
";
    let said = "asserts:
  - {actual: number, exception: NotANumber}
  - {actual: s, exception: NotANumber}
  - {actual: far, exception: NotANumber}
";
    let row = suite.add("t", description, b"x", said).row();
    let expected = "the error NotANumber";
    assert!(
        row.asserts.iter().all(|one| one.expected == expected),
        "{row:?}"
    );
    assert_eq!(row.asserts[0].verdict, Verdict::Holds);
    assert_eq!(found(&row.asserts[1]), "\"x\"");
    assert_eq!(form(&row.asserts[2]), "stream (`_io`)");
}

#[test]
fn a_value_on_which_the_evaluator_and_the_engines_differ_is_a_failure() {
    // A plan works numbers out in 64 bits: the product of two of four
    // bytes above 2^63 is below zero there, and the evaluator keeps it as
    // it is written.
    let description = "
seq:
  - {id: big, type: u4le}
  - {id: other, type: u4le}
instances:
  above: {value: big * other > 1}
  low: {value: big & 255}
";
    let said = [("above", "true"), ("above", "false"), ("low", "255")];
    let judged = judged("differ", description, &[0xff; 8], &said);
    let told = "the value expected by the evaluator, another by the engines";
    assert_eq!(
        (found(&judged[0]), &judged[0].engines),
        (told, &Engines::Deny)
    );
    // What the evaluator finds is what is told, whatever the engines say.
    assert_eq!(
        (found(&judged[1]), &judged[1].engines),
        ("true", &Engines::Hold)
    );
    all_hold(&judged[2..], &Engines::Hold);
}

/// Says of `a` and `b`, read with another description, and of `c`, read
/// with this one, what is around them.
const AROUND: &str = "
seq:
  - {id: a, type: other}
  - {id: b, type: 'other::part'}
  - {id: c, type: own}
types:
  own:
    seq: [{id: x, type: u1}]
";
const OTHER: &str = "
seq: [{id: x, type: u1}]
types:
  part:
    seq: [{id: x, type: u1}]
enums:
  k: {1: one}
";

#[test]
fn the_engines_are_asked_of_descriptions_that_import_each_other() {
    let suite = Suite::new("circle");
    let other = "meta: {id: other, imports: [t]}\nseq: [{id: back, type: t}]\n";
    let description = "  imports: [other]
seq:
  - {id: n, type: u1}
  - {id: o, type: other, if: n == 9}
instances:
  more: {value: n + 1}
";
    let said = asserts(&[("o.back.more", "2"), ("more", "10")]);
    suite.write("formats/other.ksy", other);
    let row = suite.add("t", description, &[9, 1], &said).row();
    assert_eq!(row.asserts.len(), 2, "{row:?}");
    all_hold(&row.asserts, &Engines::Hold);
}

#[test]
fn a_structure_of_another_description_knows_nothing_of_this_one() {
    let said = asserts(&[
        ("a.x", "1"),
        ("a._parent", "null"),
        ("a._root.x", "1"),
        ("b.x", "2"),
        ("b._parent", "null"),
        ("b._root", "null"),
        ("c._parent.c.x", "3"),
        ("c._root.a.x", "1"),
        ("other::k::one", "k::one"),
    ]);
    let other = format!("meta:\n  id: other{OTHER}");
    // Imported from beside, then from the directory kept for the imports
    // that start with `/`.
    for (test, import, file) in [
        ("beside", "other", "formats/other.ksy"),
        ("kept", "/far/other", "formats/ks_path/far/other.ksy"),
    ] {
        let suite = Suite::new(test);
        suite.write(file, &other);
        suite.add(
            "t",
            &format!("  imports: [{import}]{AROUND}"),
            &[1, 2, 3],
            &said,
        );
        let row = suite.row();
        assert_eq!(row.asserts.len(), 9, "{row:?}");
        let (last, asserts) = row.asserts.split_last().unwrap();
        all_hold(asserts, &Engines::NotAsked);
        // A specification names what any description holds.
        assert_eq!(last.verdict, Verdict::Holds, "{last:?}");
    }
    let suite = Suite::new("nowhere");
    suite.add(
        "t",
        &format!("  imports: [other]{AROUND}"),
        &[1, 2, 3],
        &said,
    );
    let refused = Outcome::Refused(vec!["import/not found".into()]);
    assert_eq!(suite.row().outcome, refused);
}

/// An import that starts with `/` is looked for in the directories given
/// before those of the suite, the first given first.
#[test]
fn an_import_from_the_root_is_looked_for_in_the_directories_given_first() {
    let suite = Suite::new("given");
    let far = |name: &str, size: &str| {
        let path = format!("{name}/far/other.ksy");
        let other = format!("meta: {{id: other}}\nseq: [{{id: x, type: {size}}}]\n");
        suite.write(&path, other);
        suite.0.join(name)
    };
    let (first, second) = (far("first", "u1"), far("second", "u2le"));
    let description = "  imports: [/far/other]\nseq:\n  - {id: o, type: other}\n";
    suite.add("t", description, &[1, 2], &asserts(&[("o.x", "1")]));
    let outcome = |dirs: &[&PathBuf]| {
        let dirs: Vec<PathBuf> = dirs.iter().map(|dir| (*dir).clone()).collect();
        let [row] = <[Row; 1]>::try_from(read_from(&suite.0, &dirs).unwrap()).unwrap();
        row.outcome
    };
    // Nowhere in the suite: only a directory that is given has it.
    assert_eq!(
        outcome(&[]),
        Outcome::Refused(vec!["import/not found".into()])
    );
    assert_eq!(outcome(&[&first]), Outcome::Passes(None));
    assert_eq!(outcome(&[&first, &second]), Outcome::Passes(None));
    // One byte is 1, two are 513.
    assert_eq!(outcome(&[&second, &first]), Outcome::Fails);
    // What is given comes before what the suite keeps.
    far("formats", "u2le");
    far("formats/ks_path", "u2le");
    assert_eq!(outcome(&[]), Outcome::Fails);
    assert_eq!(outcome(&[&first]), Outcome::Passes(None));
    // A directory that is not there is said, and nothing is read.
    let nowhere = suite.0.join("nowhere");
    assert!(read_from(&suite.0, &[first, nowhere]).is_err());
}

/// The data of a file with this JSON, asked for one value.
fn over(description: &str, json: &str, asked: &str) -> String {
    let library = Library::alone(import(&format!("meta:\n  id: t\n{description}")).unwrap());
    let read = yaml::load(json).unwrap();
    let data = Data::new(&library, &read, &[]);
    match data.eval(&expr::parse(asked).unwrap()) {
        Ok(value) => data.show(&value),
        Err(error) => error.to_string(),
    }
}

#[test]
fn data_that_is_not_what_the_description_says_is_no_value() {
    let description = "
seq:
  - {id: n, type: u1, enum: k}
  - {id: b, size: 1}
  - {id: f, type: f4}
enums:
  k: {1: one, 2: two}
";
    let of = |json: &str, asked: &str| over(description, json, asked);
    assert_eq!(of(r#"{"n":{"name":"one","value":1}}"#, "n"), "t::k::one");
    let wrong = "invalid name in the data: Some(\"two\") for 1";
    assert_eq!(of(r#"{"n":{"name":"two","value":1}}"#, "n"), wrong);
    assert_eq!(
        of(r#"{"n":1}"#, "n"),
        "invalid name in the data: None for 1"
    );
    let not = "unsupported data that is not what the description says";
    assert_eq!(of(r#"{"n":"x"}"#, "n"), not);
    assert_eq!(of(r#"{"b":"abc"}"#, "b"), not);
    assert_eq!(of(r#"{"b":"zz"}"#, "b"), not);
    assert_eq!(of(r#"{"b":"0aF0"}"#, "b"), "bytes [0x0a, 0xf0]");
    assert_eq!(of(r#"{"f":[]}"#, "f"), not);
    assert_eq!(of(r#"{"f":"-Infinity"}"#, "f"), "-inf");
}

#[test]
fn what_no_plan_can_say_yet_is_worked_out_all_the_same() {
    let description = "
seq:
  - {id: n, type: u1}
  - {id: a, type: 'part([1, 2], 1, 3)'}
  - {id: b, type: 'part([1], 0, 4)', parent: a}
  - {id: c, type: 'part([1], 0, 4)', parent: false}
  - id: many
    repeat: eos
    type:
      switch-on: _index
      cases:
        0: u2
        _: s1
types:
  part:
    params:
      - {id: list, type: bytes}
      - {id: 'on', type: b1}
      - {id: kind, type: u1, enum: k}
    seq:
      - {id: x, type: u1}
enums:
  k: {3: three}
";
    // More elements than one value may be worked out through.
    let many = format!("[7{}]", ",1".repeat(40));
    let description = description.replace("seq:\n  - {id: n", "  endian: le\nseq:\n  - {id: n");
    let json = format!(r#"{{"n":9,"a":{{"x":1}},"b":{{"x":2}},"c":{{"x":3}},"many":{many}}}"#);
    let of = |asked: &str| over(&description, &json, asked);
    assert_eq!(of("a._parent.n"), "9");
    assert_eq!(of("b._parent.x"), "1");
    assert_eq!(of("c._parent"), "null");
    assert_eq!(of("a.list"), "bytes [0x01, 0x02]");
    assert_eq!(of("a.on"), "true");
    assert_eq!(of("b.on"), "false");
    assert_eq!(of("a.kind"), "t::k::three");
    assert_eq!(of("b.kind"), "4, which t::k does not name");
    assert_eq!(of("many.last"), "1");
}

#[test]
fn a_specification_names_what_an_import_imports() {
    let suite = Suite::new("deep");
    suite
        .write(
            "formats/middle.ksy",
            "meta: {id: middle, imports: [deep]}\nseq: [{id: d, type: deep}]\n",
        )
        .write(
            "formats/deep.ksy",
            "meta: {id: deep}\nseq: [{id: x, type: u1, enum: k}]\nenums: {k: {1: one}}\n",
        );
    let description = "  imports: [middle]\nseq:\n  - {id: m, type: middle}\n";
    let said = asserts(&[("m.d.as<deep>.x", "deep::k::one")]);
    let row = suite.add("t", description, &[1], &said).row();
    assert_eq!(row.outcome, Outcome::Passes(None), "{row:?}");
}

const BYTE: &str = "seq:\n  - {id: x, type: u1}\n";

/// One specification of each outcome, but two engines that disagree, which
/// takes a fault in one of them.
fn one_of_each(test: &str) -> Suite {
    let suite = Suite::new(test);
    let valid = "seq:\n  - {id: x, type: u1, valid: 1}\n";
    suite
        .add("a_pass", BYTE, &[1], &asserts(&[("x", "1")]))
        .add("b_fail", BYTE, &[1], &asserts(&[("x", "1"), ("x", "2")]))
        .add(
            "c_refused",
            "  ks-opaque-types: true\nseq:\n  - {id: x, size: 1, process: 'mine([])'}\n  \
             - {id: y, type: gone}\n  - {id: w, size: y._io.size}\n  \
             - {id: z, size: 1, process: 'mine([])'}\n",
            &[1],
            &asserts(&[("x", "1")]),
        )
        .add("d_no_match", valid, &[2], &asserts(&[("x", "2")]))
        .add(
            "e_left",
            BYTE,
            &[1],
            &asserts(&[("x", "1"), ("x.to_x", "1")]),
        )
        .add("f_error", valid, &[2], "exception: NotOne\n")
        .add(
            "g_no_error",
            &format!("{BYTE}instances:\n  z: {{pos: 0, size: 1, process: 'mine([])'}}\n"),
            &[2],
            "exception:\n  type: NotOne\n  message: it is two\n",
        )
        .add(
            "h_gives_up",
            &format!(
                "{BYTE}  - {{id: y, size: me.x}}\ninstances:\n  me: {{pos: 0, type: h_gives_up}}\n"
            ),
            &[1],
            &asserts(&[("x", "1")]),
        )
        .add("i_wrong", BYTE, &[1], "skip: true\n")
        .add("j_nothing_said", BYTE, &[1], "");
    fs::remove_file(suite.0.join("src/j_nothing_said.bin")).unwrap();
    suite.write("spec/ks/notes.txt", "not a specification");
    suite
}

#[test]
fn each_specification_has_one_outcome() {
    let suite = one_of_each("outcomes");
    let rows = suite.rows();
    let outcomes: Vec<(&str, String, bool)> = rows
        .iter()
        .map(|row| (row.name.as_str(), row.outcome.to_string(), row.stands()))
        .collect();
    let expected = [
        ("a_pass", "passes", true),
        ("b_fail", "fails", false),
        ("c_refused", "refused", true),
        ("d_no_match", "does not match", false),
        ("e_left", "not judged", true),
        ("f_error", "passes", true),
        ("g_no_error", "error expected, none given", false),
        ("h_gives_up", "the engines give up", false),
        ("i_wrong", "specification not read", false),
        ("j_nothing_said", "specification not read", false),
    ];
    assert_eq!(outcomes, expected.map(|(a, b, c)| (a, b.to_string(), c)));

    let refused = Outcome::Refused(vec![
        "expr/more than members of a type that is not defined".into(),
        "process/argument that is an empty list".into(),
    ]);
    assert_eq!(rows[2].outcome, refused);
    let why = "at byte 1, after x: a check does not hold".to_string();
    assert_eq!(rows[3].outcome, Outcome::NoMatch(why.clone()));
    assert_eq!(rows[5].outcome, Outcome::Passes(Some(why)));
    assert_eq!(rows[5].error.as_deref(), Some("NotOne"));
    assert_eq!(rows[6].unread, ["g_no_error/z"]);
    let wrong = "line 3: `skip`: unknown key".to_string();
    assert_eq!(rows[8].outcome, Outcome::Unreadable(wrong));
    let missing = matches!(&rows[9].outcome, Outcome::Unreadable(why) if why.starts_with("j_nothing_said.bin: "));
    assert!(missing, "{:?}", rows[9]);

    // The bytes are read and nothing is said of them.
    suite.write("src/j_nothing_said.bin", [1]);
    assert_eq!(suite.rows()[9].outcome, Outcome::Passes(None));
    // A description that is not there is not one that is refused.
    fs::remove_file(suite.0.join("formats/j_nothing_said.ksy")).unwrap();
    let missing = &suite.rows()[9].outcome;
    assert!(
        matches!(missing, Outcome::Unreadable(why) if why.starts_with("j_nothing_said.ksy: ")),
        "{missing:?}"
    );
}

#[test]
fn the_report_has_every_part_and_no_place_of_the_machine() {
    let suite = one_of_each("report");
    let rows = suite.rows();
    let report = render(&rows, &["Source: a test".to_string()]);
    for line in [
        "- Source: a test",
        "- Specifications: 10",
        "- Asserts judged on bytes that were read: 5, of which 3 hold",
        "- Asserts that the data alone does not settle: 1, of which the engines confirm 0",
        "| fails | 1 |",
        "| passes | 2 |",
        "| the engines disagree | 0 |",
        "| `process/argument that is an empty list` | 1 | 0 |",
        "| `expr/more than members of a type that is not defined` | 1 | 0 |",
        "| `b_fail` | `x` | `1` | `2` | - |",
        "- `d_no_match`: does not match: at byte 1, after x: a check does not hold",
        "- `i_wrong`: specification not read: line 3: `skip`: unknown key",
        "- `g_no_error`: `NotOne: it is two`; left unread: `g_no_error/z`",
        "| `f_error` | `NotOne` | at byte 1, after x: a check does not hold |",
        "| `` evaluator: no `to_x` on int `` | 1 | 1 |",
        "| `a_pass` | passes | 1 of 1 | 0 |  |",
        "| `b_fail` | fails | 1 of 2 | 0 |  |",
        "| `c_refused` | refused | - | 0 | `expr/more than members of a type that is not defined`, \
         `process/argument that is an empty list` |",
        "| `e_left` | not judged | 1 of 2 | 0 | evaluator: no `to_x` on int |",
    ] {
        assert!(
            report.lines().any(|one| one == line),
            "missing {line:?} in:\n{report}"
        );
    }
    let gives_up = "- `h_gives_up`: the engines give up: ";
    assert!(report.contains(gives_up), "{report}");
    assert!(!report.contains(suite.0.to_str().unwrap()), "{report}");
    assert_eq!(
        report,
        render(&suite.rows(), &["Source: a test".to_string()])
    );

    // A value that only the evaluator works out is counted, with why.
    let suite = Suite::new("alone");
    let digits = "{x}".repeat(65);
    let description = format!("{BYTE}instances:\n  many: {{value: 'f\"{digits}\".length'}}\n");
    suite.add("joined", &description, &[1], &asserts(&[("many", "65")]));
    let report = render(&suite.rows(), &[]);
    let start = "| `joined` | passes | 1 of 1 | 1 | `expr/";
    assert!(report.lines().any(|one| one.starts_with(start)), "{report}");

    let empty = render(&[], &[]);
    assert_eq!(empty.matches("None.").count(), 7, "{empty}");
}

#[test]
fn the_command_reports_and_ends_as_it_says() {
    let run = |args: &[&str]| {
        let out = Command::new(env!("CARGO_BIN_EXE_suite"))
            .args(args)
            .output();
        let out = out.unwrap();
        let text = |bytes| String::from_utf8(bytes).unwrap();
        (out.status.code(), text(out.stdout), text(out.stderr))
    };
    let suite = one_of_each("command");
    let root = suite.0.to_str().unwrap();
    let (code, report, _) = run(&[root, "here"]);
    assert_eq!(code, Some(1));
    assert_eq!(report, render(&suite.rows(), &["Source: here".to_string()]));

    // What is refused and what is not judged is work left, not a failure.
    for name in [
        "b_fail",
        "d_no_match",
        "g_no_error",
        "h_gives_up",
        "i_wrong",
        "j_nothing_said",
    ] {
        fs::remove_file(suite.0.join(format!("spec/ks/{name}.kst"))).unwrap();
    }
    let (code, report, _) = run(&[root]);
    assert_eq!(code, Some(0), "{report}");
    assert!(report.contains("\n- Specifications: 4\n"), "{report}");

    // A directory for imports is given anywhere, and changes nothing here.
    for args in [&["-I", root, root][..], &[root, "-I", root]] {
        let (code, again, _) = run(args);
        assert_eq!((code, &again), (Some(0), &report), "{args:?}");
    }

    let nowhere = "/nowhere/at/all";
    for args in [
        &[][..],
        &[root, "here", "more"],
        &[nowhere],
        &[root, "-I"],
        &["-I", root],
        &["-I", nowhere, root],
    ] {
        let (code, report, error) = run(args);
        assert_eq!((code, report.as_str()), (Some(2), ""), "{args:?}");
        assert!(!error.is_empty(), "{args:?}");
        // The directory that is not there is the one named.
        assert_eq!(error.contains(nowhere), args.contains(&nowhere), "{error}");
    }
}
