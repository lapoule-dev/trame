//! What the judge of the suite says of the computed instances that the data
//! of trame holds: they are what the evaluator gives, written as they
//! should be.

use trame_bench::suite::data::Data;
use trame_core::expr;
use trame_core::model::Library;
use trame_ksy::import::import;
use trame_ksy::yaml;

const DESCRIPTION: &str = "
meta: {id: t, encoding: ASCII}
seq:
  - {id: a, type: u1}
  - {id: s, type: part}
instances:
  int: {value: a + 1}
  bool: {value: a == 1}
  text: {value: '\"a\"'}
  bytes: {value: '[1, 2]'}
  float: {value: a / 4.0}
  named: {value: a, enum: k}
  not_named: {value: a + 1, enum: k}
  list: {value: '[a, 256]'}
  held: {value: s}
types:
  part:
    seq:
      - {id: path, type: u1}
enums:
  k: {1: one}
";

/// Whether the member of this name says what the evaluator gives, in data
/// where it is this.
fn written(name: &str, json: &str) -> Option<bool> {
    let library = Library::alone(import(DESCRIPTION).unwrap());
    let read = yaml::load(&format!(r#"{{"a":1,"s":{{"path":7}},"{name}":{json}}}"#)).unwrap();
    let data = Data::new(&library, &read, &[]);
    let way = expr::parse(name).unwrap();
    let value = data.eval(&way).unwrap();
    data.written(&way, &value)
}

#[test]
fn a_value_is_written_as_one_of_its_sort_is() {
    for (name, right, wrong) in [
        ("int", "2", &["3", "\"b\"", "[2]", "{}"][..]),
        ("bool", "true", &["false", "1"]),
        ("text", "\"a\"", &["\"b\"", "[]"]),
        ("bytes", "\"0102\"", &["\"0103\"", "\"01\"", "[1,2]"]),
        ("float", "0.25", &["0.26", "0", "\"a\""]),
        (
            "named",
            r#"{"name":"one","value":1}"#,
            &[
                r#"{"name":"two","value":1}"#,
                r#"{"name":"one","value":2}"#,
                "1",
            ],
        ),
        ("not_named", "2", &["1", r#"{"name":"one","value":2}"#]),
        ("list", "[1,256]", &["[1]", "[1,257]", "[1,256,1]", "1"]),
        ("held", r#"{"path":"s"}"#, &["7", "\"s\""]),
    ] {
        assert_eq!(written(name, right), Some(true), "{name} {right}");
        for wrong in wrong {
            assert_eq!(written(name, wrong), Some(false), "{name} {wrong}");
        }
    }
}

#[test]
fn what_the_data_does_not_hold_is_not_compared() {
    let library = Library::alone(import(DESCRIPTION).unwrap());
    let read = yaml::load(r#"{"a":1,"s":{"path":7},"held":{"path":"s"}}"#).unwrap();
    let data = Data::new(&library, &read, &[]);
    let written = |way: &str| {
        let way = expr::parse(way).unwrap();
        let value = data.eval(&way).unwrap();
        data.written(&way, &value)
    };
    assert_eq!(written("a"), Some(true));
    assert_eq!(written("s.path"), Some(true));
    // It is not there, it is no way, or it leads through a structure that
    // is a value: `path` there is where it is.
    assert_eq!(written("int"), None);
    assert_eq!(written("a + 1"), None);
    assert_eq!(written("held.path"), None);
}
