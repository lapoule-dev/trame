//! What the judge of the suite says of types that a description names and
//! does not define: their values are what the data of trame says of them.

use std::fs;
use std::path::{Path, PathBuf};

use trame_bench::read::{NotRun, Parsers};
use trame_bench::suite::data::Data;
use trame_bench::suite::{Engines, Outcome, Row, read, read_from};
use trame_core::expr;
use trame_core::model::Library;
use trame_ksy::import::import;
use trame_ksy::yaml;

/// The data of a file with this JSON, asked for one value.
fn over(json: &str, asked: &str) -> String {
    let description = "
meta: {id: t, ks-opaque-types: true}
seq:
  - {id: a, type: found}
  - {id: b, type: u1}
instances:
  c: {value: a.n + b}
";
    let library = Library::alone(import(description).unwrap());
    let read = yaml::load(json).unwrap();
    let data = Data::new(&library, &read, &[]);
    match data.eval(&expr::parse(asked).unwrap()) {
        Ok(value) => data.show(&value),
        Err(error) => error.to_string(),
    }
}

#[test]
fn a_type_that_is_not_defined_holds_what_the_data_says() {
    let json = r#"{"b":2,"a":{"n":3,"f":0.5,"t":"3","yes":true,"no":false,"none":null,
        "list":[1,[2]],"in":{"n":-4},"named":{"name":"x","value":7},
        "lost":{"encoding":"KOI8-U","bytes":"0a"},"two":{"name":"x","value":"y"}}}"#;
    for (asked, expected) in [
        ("a.n", "3"),
        ("a.n.as<u1>", "3"),
        ("a.f", "0.5"),
        ("a.t", "\"3\""),
        ("a.yes", "true"),
        ("a.no", "false"),
        ("a.none", "null"),
        ("a.list[0]", "1"),
        ("a.list[1].as<u1[]>[0]", "2"),
        ("a.list.size", "2"),
        ("a.in.n", "-4"),
        ("a.named + 1", "8"),
        ("a.two.value", "\"y\""),
        ("c", "5"),
        ("a", "a structure"),
        ("a.as<found>.n", "3"),
    ] {
        assert_eq!(over(json, asked), expected, "{asked}");
    }
    for (asked, why) in [
        ("a.more", "`more`, which was not found"),
        ("a.list[2]", "2"),
        ("a.lost + \"\"", "KOI8-U"),
        ("a._io.pos", "`_io` of a type that is not defined"),
    ] {
        let said = over(json, asked);
        assert!(said.contains(why), "{asked}: {said}");
    }
}

/// A suite of one specification, on `t`, among these descriptions, in a
/// directory of its own, removed at the end.
struct Suite(PathBuf);

impl Suite {
    fn new(test: &str, formats: &[(&str, &str)], bytes: &[u8], said: &[(&str, &str)]) -> Suite {
        let name = format!("trame-suite-opaque-{}-{test}", std::process::id());
        let suite = Suite(std::env::temp_dir().join(name));
        let _ = fs::remove_dir_all(&suite.0);
        for dir in ["formats", "src", "spec/ks"] {
            fs::create_dir_all(suite.0.join(dir)).unwrap();
        }
        for (id, rest) in formats {
            let source = format!("meta: {{id: {id}, ks-opaque-types: true}}\n{rest}");
            fs::write(suite.0.join(format!("formats/{id}.ksy")), source).unwrap();
        }
        fs::write(suite.0.join("src/t.bin"), bytes).unwrap();
        let one = |(actual, expected): &(&str, &str)| {
            format!("  - actual: '{actual}'\n    expected: '{expected}'\n")
        };
        let asserts: String = said.iter().map(one).collect();
        let spec = format!("id: t\ndata: t.bin\nasserts:\n{asserts}");
        fs::write(suite.0.join("spec/ks/t.kst"), spec).unwrap();
        suite
    }

    fn row(&self) -> Row {
        let [row] = <[Row; 1]>::try_from(read(&self.0).unwrap()).unwrap();
        row
    }
}

impl Drop for Suite {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn a_type_is_read_with_the_description_of_the_suite_that_has_its_name() {
    let formats = [
        (
            "t",
            "
seq:
  - {id: n, type: u1}
  - {id: a, type: 'other(n)'}
instances:
  sum: {value: a.x.z + a.in.y + n}
",
        ),
        (
            "other",
            "
params: [{id: by, type: u1}]
seq: [{id: x, size: by, process: 'my_custom_fx(1, true, [0])', type: small}, {id: in, type: inner}]
types: {small: {seq: [{id: z, type: u1}]}}
instances: {twice: {value: by * 2}}
",
        ),
        ("inner", "seq: [{id: y, type: u1}]\n"),
    ];
    let said = [
        ("a.x.z", "9"),
        ("a.in.y", "7"),
        ("a.twice", "4"),
        ("sum", "18"),
    ];
    let row = Suite::new("given", &formats, &[2, 8, 0, 7], &said).row();
    assert_eq!(row.outcome, Outcome::Passes(None), "{row:?}");
    // The engines are asked for what is computed, and read the type too.
    assert_eq!(row.asserts[3].engines, Engines::Hold, "{row:?}");
    let row = Suite::new("denied", &formats, &[2, 8, 0, 7], &[("sum", "19")]).row();
    assert_eq!(row.outcome, Outcome::Fails, "{row:?}");
    assert_eq!(row.asserts[0].engines, Engines::Deny, "{row:?}");
}

#[test]
fn a_type_without_a_description_is_what_stands_in_the_way() {
    // One that is nowhere, one that is asked for to read itself, and one
    // whose own description is refused.
    let formats = [
        (
            "t",
            "seq: [{id: a, type: gone}, {id: b, type: loops}, {id: c, type: 'far::gone'}]\n",
        ),
        ("loops", "seq: [{id: a, type: round}]\n"),
        ("round", "seq: [{id: a, type: loops}]\n"),
    ];
    let refused = |names: &[&str]| {
        let name = |name: &&str| format!("type/not defined, nor given: {name}");
        names.iter().map(name).collect::<Vec<_>>()
    };
    let suite = Suite::new("gone", &formats, &[1, 2, 3], &[("a", "1")]);
    let names = refused(&["far::gone", "gone", "loops"]);
    assert_eq!(suite.row().outcome, Outcome::Refused(names.clone()));
    // Reading the corpus gives none.
    let parsers = Parsers::new(&suite.0.join("formats"), "t.ksy");
    for parser in [parsers.reference, parsers.compiled] {
        assert_eq!(parser.err(), Some(NotRun::Refused(names.clone())));
    }
}

#[test]
fn the_specifications_of_the_suite_on_types_that_are_not_defined_are_judged() {
    let suite = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../kaitai/tests");
    if !suite.join("spec/ks").is_dir() {
        eprintln!("skipped: no suite of Kaitai Struct (git submodule update --init kaitai/tests)");
        return;
    }
    let rows = read_from(&suite, &[]).unwrap();
    for name in ["opaque_external_type", "type_ternary_opaque"] {
        let row = rows.iter().find(|row| row.name == name).expect(name);
        assert_eq!(row.outcome, Outcome::Passes(None), "{row:?}");
        assert_eq!(row.asserts.len(), 1, "{row:?}");
    }
}
