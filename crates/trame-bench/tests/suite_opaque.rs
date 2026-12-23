//! What the judge of the suite says of types that a description names and
//! does not define: their values are what the data of trame says of them.

use trame_bench::suite::data::Data;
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
