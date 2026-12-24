//! The data of a file as a value, for what reads a type of another
//! description: it is the data that is written as JSON, whatever is in it,
//! and it is bounded, for a file may say much more than it holds.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use trame_core::computed::{Known, TooMuch};
use trame_core::found::Found;
use trame_core::json::{Unwritten, found, json, with_computed};
use trame_core::lower::{Lowered, lower};
use trame_core::model::Library;
use trame_core::plan::{Functions, Parsed, most_steps, run, run_with};
use trame_ksy::import::import;
use trame_ksy::kst::{self, Expects};
use trame_ksy::load::load_from;

/// As many steps as any of these files needs.
const MANY: u64 = 1 << 24;

fn library(rest: &str) -> Library {
    let source = format!("meta:\n  id: t\n  endian: le\n  encoding: ASCII\n{rest}");
    Library::alone(import(&source).unwrap_or_else(|error| panic!("{error}\n{source}")))
}

/// The data both ways, when what is computed can be: the value, and JSON.
fn both(
    library: &Library,
    lowered: &Lowered,
    parsed: &Parsed,
    input: &[u8],
    steps: &mut u64,
) -> (Result<Found, Unwritten>, String) {
    let known = Known::of(library, lowered).map(Arc::new);
    let computed = known.as_ref().map(|known| (library, known));
    let expected = match computed {
        Some(computed) => {
            with_computed(computed, lowered, parsed, input)
                .unwrap()
                .json
        }
        None => json(lowered, parsed, input).unwrap(),
    };
    (found(computed, lowered, parsed, input, steps), expected)
}

/// Every sort of value, read and computed, some out of their order.
const SORTS: &str = "
seq:
  - {id: big, type: u8}
  - {id: less, type: s8}
  - {id: singles, type: f4, repeat: expr, repeat-expr: 3}
  - {id: double, type: f8}
  - {id: flag, type: b1}
  - {id: bits, type: b7}
  - {id: text, type: strz}
  - {id: raw, size: 4, pad-right: 0}
  - {id: odd, type: str, size: 2, encoding: EBCDIC-NONE}
  - {id: wrong, type: str, size: 2, encoding: UTF-8}
  - {id: kinds, type: u1, enum: kind, repeat: expr, repeat-expr: 2}
  - {id: gone, type: u1, if: false}
  - {id: none, type: u1, repeat: expr, repeat-expr: 0}
  - {id: pairs, type: pair, repeat: expr, repeat-expr: 2}
  - {id: hollow, type: hollow}
types:
  hollow: {}
  pair:
    seq: [{id: a, type: u1}]
    instances:
      twice: {value: a * 2}
      late: {pos: 1, type: u1}
      in: {pos: 0, type: inner}
      last: {value: '\"é\"'}
  inner:
    seq: [{id: b, type: u1}, {id: c, type: u1}]
    instances: {sum: {value: b + c}, up: {value: _parent}}
instances:
  number: {value: big - 1}
  half: {value: 0.5}
  single: {value: 'singles[0]'}
  'yes': {value: 'true'}
  named: {value: 1, enum: kind}
  list: {value: '[1000, 2]'}
  lists: {value: '[[1000], [2000, 3]]'}
  bytes: {value: '[1, 2]'}
  first: {pos: 0, size: 2}
  same: {value: pairs}
  one: {value: 'pairs[1]'}
  numbers: {value: kinds}
enums:
  kind: {1: one}
";

fn sorts() -> Vec<u8> {
    let parts: [&[u8]; 12] = [
        &u64::MAX.to_le_bytes(),
        &i64::MIN.to_le_bytes(),
        &0.1f32.to_le_bytes(),
        &f32::NAN.to_le_bytes(),
        &f32::NEG_INFINITY.to_le_bytes(),
        &0.1f64.to_le_bytes(),
        &[0x85],
        b"a\"b\0",
        &[0xca, 0xfe, 0, 0],
        &[1, 2, 0xff, 0xfe],
        &[1, 2],
        &[5, 6],
    ];
    parts.concat()
}

#[test]
fn the_value_is_the_data_that_is_written() {
    let library = library(SORTS);
    let lowered = lower(&library).unwrap_or_else(|refused| panic!("{refused:?}"));
    let input = sorts();
    let parsed = run(&lowered.plan, &input).unwrap().expect("no match");
    let mut steps = MANY;
    let (found, expected) = both(&library, &lowered, &parsed, &input, &mut steps);
    let found = found.unwrap();
    assert_eq!(found.to_string(), expected);
    // Something of each is in it.
    for part in [
        "18446744073709551615",
        "-9223372036854775808",
        "\"NaN\"",
        "\"-Infinity\"",
        "{\"encoding\":\"UTF-8\",\"bytes\":\"fffe\"}",
        "{\"name\":\"one\",\"value\":1}",
        "\"none\":[]",
        "\"hollow\":{}",
        "{\"path\":\"pairs/1\"}",
        "\"cafe\"",
    ] {
        assert!(expected.contains(part), "{part}: {expected}");
    }
    // What it took is at least what holding it takes.
    assert!(MANY - steps >= found.size() as u64);
    // Without what is computed.
    let mut steps = MANY;
    let read = trame_core::json::found(None, &lowered, &parsed, &input, &mut steps).unwrap();
    assert_eq!(read.to_string(), json(&lowered, &parsed, &input).unwrap());
    assert!(MANY - steps >= read.size() as u64);
}

#[test]
fn it_takes_no_more_than_the_steps_that_are_left() {
    let library = library(SORTS);
    let lowered = lower(&library).unwrap();
    let input = sorts();
    let parsed = run(&lowered.plan, &input).unwrap().unwrap();
    let mut left = MANY;
    let whole = both(&library, &lowered, &parsed, &input, &mut left)
        .0
        .unwrap();
    let needed = MANY - left;
    // As many as it took are enough.
    let mut steps = needed;
    let again = both(&library, &lowered, &parsed, &input, &mut steps).0;
    assert_eq!((again.unwrap(), steps), (whole, 0));
    // With none, and with those of only a part of it, it is an error and
    // no step is left.
    for few in [0, 1, 40, needed / 4] {
        let mut steps = few;
        let some = both(&library, &lowered, &parsed, &input, &mut steps).0;
        assert!(
            matches!(some, Err(Unwritten::TooMuch(_))),
            "{few}: {some:?}"
        );
        assert_eq!(steps, 0, "{few}");
    }
}

/// A small file that says that the same bytes are read many times.
#[test]
fn a_file_that_says_more_than_it_holds_is_stopped() {
    let library = library(
        "
seq:
  - {id: count, type: u2}
  - {id: rows, type: row, repeat: expr, repeat-expr: count}
types:
  row: {instances: {all: {io: _root._io, pos: 0, size: _root._io.size}}}
",
    );
    let lowered = lower(&library).unwrap_or_else(|refused| panic!("{refused:?}"));
    let mut input = vec![0x5a; 1 << 12];
    input[..2].copy_from_slice(&2000u16.to_le_bytes());
    let parsed = run(&lowered.plan, &input).unwrap().unwrap();
    let mut steps = 1 << 20;
    let stopped = found(None, &lowered, &parsed, &input, &mut steps);
    assert!(matches!(stopped, Err(Unwritten::TooMuch(_))), "{stopped:?}");
    assert_eq!(steps, 0);
    // It is the size that it has, and not a fault of the file.
    let mut steps = MANY;
    let whole = found(None, &lowered, &parsed, &input, &mut steps).unwrap();
    assert!(whole.size() > 2000 << 12, "{}", whole.size());
}

/// What takes much to work out and is small once it is.
#[test]
fn what_is_computed_takes_its_steps_too() {
    let library = library(
        "
seq:
  - {id: text, type: strz}
  - {id: rows, type: row, repeat: eos}
types:
  row:
    seq: [{id: a, type: u1}]
    instances: {long: {value: (_root.text + _root.text).length}}
",
    );
    let lowered = lower(&library).unwrap_or_else(|refused| panic!("{refused:?}"));
    let (length, rows) = (4096, 100);
    let input = [vec![b'x'; length], vec![0; 1 + rows]].concat();
    let parsed = run(&lowered.plan, &input).unwrap().unwrap();
    let mut left = MANY;
    let whole = both(&library, &lowered, &parsed, &input, &mut left)
        .0
        .unwrap();
    let needed = MANY - left;
    assert!(needed > (length * rows) as u64, "{needed}");
    // More than its bytes, and still not enough.
    let mut steps = needed - 1;
    assert!(steps > 4 * whole.size() as u64);
    let some = both(&library, &lowered, &parsed, &input, &mut steps).0;
    assert!(matches!(some, Err(Unwritten::TooMuch(_))), "{some:?}");
    let mut steps = needed / 2;
    let some = both(&library, &lowered, &parsed, &input, &mut steps).0;
    assert_eq!(some, Err(Unwritten::TooMuch(TooMuch { steps: needed / 2 })));
    assert_eq!(steps, 0);
}

/// However many steps are left, what is computed from a file takes no more
/// than where the file is read by itself.
#[test]
fn what_is_too_much_for_a_file_is_too_much_for_its_value() {
    let mut source = "seq: [{id: a, type: u1}]\ninstances:\n  x0: {value: '[a, a]'}\n".to_string();
    for next in 1..=64 {
        let last = next - 1;
        source += &format!("  x{next}: {{value: '[x{last}, x{last}]'}}\n");
    }
    let library = library(&source);
    let lowered = lower(&library).unwrap();
    let parsed = run(&lowered.plan, &[1]).unwrap().unwrap();
    let known = Arc::new(Known::of(&library, &lowered).unwrap());
    let computed = (&library, &known);
    let alone = with_computed(computed, &lowered, &parsed, &[1]);
    assert!(matches!(alone, Err(Unwritten::TooMuch(_))));
    let mut steps = u64::MAX;
    let stopped = found(Some(computed), &lowered, &parsed, &[1], &mut steps);
    assert!(matches!(stopped, Err(Unwritten::TooMuch(_))));
    assert_eq!(steps, 0);
}

/// What a function found in this one keeps the way from its own root.
#[test]
fn a_way_in_what_another_function_found_starts_at_this_root() {
    let inner = library(
        "seq: [{id: p, type: pair}]\ninstances: {same: {value: p}}\ntypes: {pair: {seq: [{id: a, type: u1}]}}\n",
    );
    let functions = Functions::new().with_type("other", move |_| {
        let inner = inner.clone();
        Ok(Box::new(move |bytes: &[u8]| {
            let lowered = lower(&inner).unwrap();
            let parsed = run(&lowered.plan, bytes).unwrap().ok_or("no match")?;
            let mut steps = MANY;
            let found = both(&inner, &lowered, &parsed, bytes, &mut steps).0;
            Ok((parsed.end, found.map_err(|_| "too much")?))
        }))
    });
    let source = "
meta: {id: t, ks-opaque-types: true}
seq: [{id: all, type: line, repeat: eos}]
types: {line: {seq: [{id: x, type: other}]}}
";
    let library = Library::alone(import(source).unwrap());
    let lowered = lower(&library).unwrap_or_else(|refused| panic!("{refused:?}"));
    let input = [7, 8];
    let read = run_with(&lowered.plan, &input, most_steps(2), &functions).0;
    let parsed = read.unwrap().expect("no match");
    let mut steps = MANY;
    let (found, expected) = both(&library, &lowered, &parsed, &input, &mut steps);
    assert_eq!(found.unwrap().to_string(), expected);
    let line = |at: usize, a: u8| {
        format!(r#"{{"x":{{"p":{{"a":{a}}},"same":{{"path":"all/{at}/x/p"}}}}}}"#)
    };
    assert_eq!(
        expected,
        format!(r#"{{"all":[{},{}]}}"#, line(0, 7), line(1, 8))
    );
}

/// Every description of the suite of Kaitai Struct over its own file.
#[test]
fn the_value_is_the_data_of_the_files_of_the_suite() {
    let suite = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../kaitai/tests");
    if !suite.join("spec/ks").is_dir() {
        eprintln!("skipped: no suite of Kaitai Struct (git submodule update --init kaitai/tests)");
        return;
    }
    let mut specs: Vec<PathBuf> = std::fs::read_dir(suite.join("spec/ks"))
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .collect();
    specs.sort();
    let mut compared = 0;
    for path in specs {
        let Ok(spec) = kst::load(&path) else {
            continue;
        };
        if !matches!(spec.expects, Expects::Data(_)) {
            continue;
        }
        let file = suite.join(format!("formats/{}.ksy", spec.id));
        let Ok(library) = load_from(&file, &[suite.join("formats")]) else {
            continue;
        };
        let Ok(lowered) = lower(&library) else {
            continue;
        };
        let input = std::fs::read(suite.join("src").join(&spec.data)).unwrap();
        let read = run_with(
            &lowered.plan,
            &input,
            most_steps(input.len()),
            &Functions::new(),
        );
        let Ok(Some(parsed)) = read.0 else { continue };
        let mut steps = MANY;
        let (found, expected) = both(&library, &lowered, &parsed, &input, &mut steps);
        assert_eq!(found.unwrap().to_string(), expected, "{}", spec.id);
        compared += 1;
    }
    assert!(compared > 200, "{compared}");
}
