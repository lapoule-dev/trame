//! What of a file follows from the rest of it: the values that can be left
//! out, since the writer works them out again and makes the same file.
//!
//! A value is left out with all those of its class: the same field of the
//! same type, whatever element of a list it is in (`chunks[].len`). The
//! classes are tried one after the other, in the order of their paths, and
//! a class stays out when the file that is made without it, and without
//! those that are out already, is the file that was read, byte for byte.
//! What is found is one set of classes that can all be left out at once. It
//! is not the largest there is: another order may find another.
//!
//! A value that the description works out, an instance with no byte of its
//! own, follows too, and is a class like another: who counts what is sent
//! has to see that no class that is kept is of that sort.
//!
//! A class that follows and whose values are all nothing, a zero, an empty
//! text, is told apart, under `nothing`: an empty text follows from its
//! size, and says little.
//!
//! The file is made with what no value says of it, as `trame parse --whole`
//! prints it, so that nothing but the values tried is missing.

use std::collections::BTreeSet;

use serde_json::{Map, Value, json};
use trame_cli::{Making, Parser, Put, given};

/// Whether a value holds no other. A number told with its name and its
/// value is one value.
fn is_leaf(data: &Put) -> bool {
    match data {
        Put::List(_) => false,
        Put::Map(items) => {
            let mut names: Vec<_> = items.iter().map(|(name, _)| name.as_str()).collect();
            names.sort_unstable();
            names == ["name", "value"]
        }
        _ => true,
    }
}

fn below(at: &str, name: &str) -> String {
    if at.is_empty() {
        name.to_string()
    } else {
        format!("{at}.{name}")
    }
}

/// Whether a value is what is made where none is given.
fn is_nothing(data: &Put) -> bool {
    match data {
        Put::Int(number) => *number == 0,
        Put::Float(number) => *number == 0.0,
        Put::Bool(truth) => !truth,
        Put::Str(text) => text.is_empty(),
        Put::Said(text) | Put::Word(text) => ["", "0", "false"].contains(&text.as_str()),
        Put::Bytes(bytes) => bytes.iter().all(|byte| *byte == 0),
        Put::Map(items) => items
            .iter()
            .all(|(name, one)| name == "name" || is_nothing(one)),
        Put::List(items) => items.is_empty(),
        _ => true,
    }
}

/// The classes of the values that hold no other, with how many there are
/// of each. `some` gets those that have a value that is not nothing.
fn classes(data: &Put, at: &str, all: &mut Map<String, Value>, some: &mut BTreeSet<String>) {
    match data {
        one if is_leaf(one) => {
            let count = all.get(at).and_then(Value::as_u64).unwrap_or(0);
            all.insert(at.to_string(), json!(count + 1));
            if !is_nothing(one) {
                some.insert(at.to_string());
            }
        }
        Put::List(items) => {
            let at = format!("{at}[]");
            items.iter().for_each(|one| classes(one, &at, all, some));
        }
        Put::Map(items) => {
            for (name, one) in items {
                classes(one, &below(at, name), all, some);
            }
        }
        _ => {}
    }
}

/// The values without those of these classes: nothing, when it is one of
/// them itself. A list whose elements are all left out is left out with
/// them.
fn without(data: &Put, at: &str, out: &BTreeSet<String>) -> Option<Put> {
    match data {
        one if is_leaf(one) => (!out.contains(at)).then(|| one.clone()),
        Put::List(items) => {
            let at = format!("{at}[]");
            let kept: Vec<Put> = items
                .iter()
                .filter_map(|one| without(one, &at, out))
                .collect();
            (items.is_empty() || !kept.is_empty()).then_some(Put::List(kept.into()))
        }
        Put::Map(items) => {
            let kept = items.iter().filter_map(|(name, one)| {
                let one = without(one, &below(at, name), out)?;
                Some((name.clone(), one))
            });
            Some(Put::Map(kept.collect()))
        }
        one => Some(one.clone()),
    }
}

/// What of a file follows from the rest of it, as one line of JSON:
///
/// - `file`, `len`: the name that was given for it, and its bytes;
/// - `made`: whether its values and what no value says make it again;
/// - `why`: what stood in the way, when it is not made;
/// - `classes`: for each class of values, how many values it has;
/// - `follow`: the classes that can all be left out at once;
/// - `nothing`: those of them whose values are all nothing;
/// - `tried`: how many classes were tried, `most` at most.
pub fn follows(parser: &Parser, file: &str, input: &[u8], most: usize) -> Value {
    let mut line = Map::new();
    line.insert("file".into(), json!(file));
    line.insert("len".into(), json!(input.len()));
    let not = |mut line: Map<String, Value>, why: String| {
        line.insert("made".into(), json!(false));
        line.insert("why".into(), json!(why));
        Value::Object(line)
    };
    let parsed = match parser.fields(input) {
        Ok(Some(parsed)) => parsed,
        Ok(None) => return not(line, "it is not what the description says".into()),
        Err(error) => return not(line, error.to_string()),
    };
    let data = match parser.data(input) {
        Ok(Some(data)) => data,
        Ok(None) => return not(line, "it is not what the description says".into()),
        Err(error) => return not(line, error.to_string()),
    };
    let values = match given::values(&data.json) {
        Ok(given) => given.values,
        Err(why) => return not(line, format!("its values: {why}")),
    };
    let rest = match parser.rest(input, &parsed) {
        Ok(rest) => rest,
        Err(why) => return not(line, why.to_string()),
    };
    let how = Making {
        rest: Some(&rest),
        adjust: false,
    };
    match parser.make_with(&values, &how) {
        Ok(made) if made.bytes == input => {}
        Ok(_) => return not(line, "what is made is another file".into()),
        Err(why) => return not(line, why.to_string()),
    }
    let (mut all, mut some) = (Map::new(), BTreeSet::new());
    classes(&values, "", &mut all, &mut some);
    let mut follow = BTreeSet::new();
    let mut tried = 0;
    for class in all.keys().take(most) {
        tried += 1;
        follow.insert(class.clone());
        let fewer = without(&values, "", &follow).unwrap_or_default();
        let is_same = parser
            .make_with(&fewer, &how)
            .is_ok_and(|made| made.bytes == input);
        if !is_same {
            follow.remove(class);
        }
    }
    let nothing: Vec<_> = follow
        .iter()
        .filter(|class| !some.contains(*class))
        .collect();
    line.insert("made".into(), json!(true));
    line.insert("nothing".into(), json!(nothing));
    line.insert("classes".into(), Value::Object(all));
    line.insert("follow".into(), json!(follow));
    line.insert("tried".into(), json!(tried));
    Value::Object(line)
}

#[cfg(test)]
mod tests {
    use trame_cli::Engine;
    use trame_core::model::Library;

    use super::*;

    fn parser(source: &str) -> Parser {
        let library = Library::alone(trame_ksy::import::import(source).unwrap());
        Parser::new(&library, Engine::Reference).unwrap()
    }

    fn follow(line: &Value) -> Vec<&str> {
        let all = line["follow"].as_array().unwrap();
        all.iter().map(|one| one.as_str().unwrap()).collect()
    }

    const NAMED: &str = "
meta: {id: t, encoding: ASCII}
seq: [{id: size, type: u1}, {id: name, type: str, size: size}]
";

    #[test]
    fn a_size_follows_from_what_it_is_the_size_of() {
        let line = follows(&parser(NAMED), "one", b"\x05trame", 100);
        assert_eq!(line["made"], json!(true));
        assert_eq!(line["classes"], json!({"name": 1, "size": 1}));
        assert_eq!(follow(&line), ["size"]);
        assert_eq!(line["tried"], json!(2));
    }

    fn told<'a>(line: &'a Value, what: &str) -> Vec<&'a str> {
        let all = line[what].as_array().unwrap();
        all.iter().map(|one| one.as_str().unwrap()).collect()
    }

    const FREE: &str = "
meta: {id: t}
seq: [{id: kind, type: u1}, {id: level, type: u1}]
";

    #[test]
    fn a_number_that_nothing_gives_does_not_follow() {
        let line = follows(&parser(FREE), "one", b"\x01\x02", 100);
        assert_eq!(line["made"], json!(true));
        assert_eq!(follow(&line), [""; 0]);
    }

    const ROWS: &str = "
meta: {id: t, encoding: ASCII}
seq:
  - {id: count, type: u1}
  - {id: rows, type: row, repeat: expr, repeat-expr: count}
types:
  row:
    seq: [{id: size, type: u1}, {id: name, type: str, size: size}]
";

    #[test]
    fn the_values_of_a_class_are_left_out_together() {
        let line = follows(&parser(ROWS), "one", b"\x02\x01a\x02bc", 100);
        assert_eq!(
            line["classes"],
            json!({"count": 1, "rows[].name": 2, "rows[].size": 2})
        );
        assert_eq!(follow(&line), ["count", "rows[].size"]);
    }

    #[test]
    fn a_zero_that_nothing_gives_does_not_follow() {
        let line = follows(&parser(FREE), "one", b"\x00\x02", 100);
        assert_eq!(follow(&line), [""; 0]);
    }

    #[test]
    fn what_follows_and_is_nothing_is_told_apart() {
        // A size of five follows from the text, and is something.
        let line = follows(&parser(NAMED), "one", b"\x05trame", 100);
        assert_eq!(told(&line, "nothing"), [""; 0]);
        // An instance that is zero follows, and is nothing.
        let line = follows(&parser(TWICE), "one", b"\xff", 100);
        assert_eq!(follow(&line), ["also"]);
        assert_eq!(told(&line, "nothing"), ["also"]);
    }

    const TWICE: &str = "
meta: {id: t}
seq: [{id: kind, type: u1}]
instances:
  also: {value: (kind + 1) % 256}
";

    #[test]
    fn a_value_that_is_worked_out_follows_and_what_it_is_worked_from_stays() {
        let line = follows(&parser(TWICE), "one", b"\x07", 100);
        assert_eq!(line["classes"], json!({"also": 1, "kind": 1}));
        assert_eq!(follow(&line), ["also"]);
    }

    const LIST: &str = "
meta: {id: t}
seq:
  - {id: count, type: u1}
  - {id: levels, type: u1, repeat: expr, repeat-expr: count}
";

    #[test]
    fn the_elements_of_a_list_that_nothing_gives_do_not_follow() {
        let line = follows(&parser(LIST), "one", b"\x03\x07\x08\x09", 100);
        assert_eq!(line["made"], json!(true));
        assert_eq!(line["classes"], json!({"count": 1, "levels[]": 3}));
        // The count follows from the list, and the list from nothing.
        assert_eq!(follow(&line), ["count"]);
    }

    #[test]
    fn no_more_classes_are_tried_than_asked() {
        let line = follows(&parser(ROWS), "one", b"\x02\x01a\x02bc", 1);
        assert_eq!(line["tried"], json!(1));
        assert_eq!(follow(&line), ["count"]);
    }

    #[test]
    fn a_file_that_is_not_of_the_format_says_why() {
        let line = follows(&parser(NAMED), "one", b"\x05tr", 100);
        assert_eq!(line["made"], json!(false));
        assert!(line["why"].as_str().is_some_and(|why| !why.is_empty()));
        assert!(line.get("follow").is_none());
    }
}
