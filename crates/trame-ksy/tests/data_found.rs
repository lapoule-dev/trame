//! The data of a file as a value, for what reads a type of another
//! description: it is the data that is written as JSON, whatever is in it,
//! and it is bounded, for a file may say much more than it holds.

use std::fs;
use std::sync::Arc;

use trame_core::computed::{Known, TooMuch};
use trame_core::found::Found;
use trame_core::json::{Unwritten, found, json, with_computed};
use trame_core::lower::{Lowered, lower};
use trame_core::model::Library;
use trame_core::plan::{Functions, Parsed, most_steps, run, run_with};
use trame_ksy::kst::{self, Expects};
use trame_ksy::load::load_from;
use trame_testing::files::kaitai;
use trame_testing::lowering::{described, library, lowered, numbered, worked_out};
use trame_testing::tables::bytes;

/// As many steps as any of these files needs.
const MANY: u64 = 1 << 24;

/// The value of what was read with a library, what is computed included when
/// something is, and the steps that are left of these.
fn value(
    library: &Library,
    lowered: &Lowered,
    parsed: &Parsed,
    input: &[u8],
    steps: u64,
) -> (Result<Found, Unwritten>, u64) {
    let known = Known::of(library, lowered).map(Arc::new);
    let mut left = steps;
    let found = found(
        known.as_ref().map(|known| (library, known)),
        lowered,
        parsed,
        input,
        &mut left,
    );
    (found, left)
}

/// A file read with a description.
struct Read(Library, Lowered, Parsed, Vec<u8>);

impl Read {
    fn of(rest: &str, input: Vec<u8>) -> Self {
        let source = described(rest);
        let lowered = lowered(&source);
        let parsed = run(&lowered.plan, &input).unwrap().expect("a match");
        Self(library(&source), lowered, parsed, input)
    }

    fn value(&self, steps: u64) -> (Result<Found, Unwritten>, u64) {
        value(&self.0, &self.1, &self.2, &self.3, steps)
    }

    /// The value, and the steps that it takes: with one less, and with some
    /// fewer, there is none and no step is left.
    fn whole(&self) -> (Found, u64) {
        let (found, left) = self.value(MANY);
        let (found, needed) = (found.unwrap(), MANY - left);
        assert_eq!(self.value(needed), (Ok(found.clone()), 0));
        // It is at least what holding it takes.
        assert!(needed >= found.size() as u64);
        for few in [0, 1, 40, needed / 4, needed / 2, needed - 1] {
            assert_eq!(
                self.value(few),
                (Err(Unwritten::TooMuch(TooMuch { steps: few })), 0),
                "{few} of {needed}"
            );
        }
        (found, needed)
    }
}

/// Every sort of value, read and computed, some out of their order.
const SORTS: &str = "
seq: [
  {id: big, type: u8}, {id: less, type: s8}, {id: singles, type: f4, repeat: expr, repeat-expr: 3}, {id: double, type: f8},
  {id: flag, type: b1}, {id: bits, type: b7}, {id: text, type: strz}, {id: raw, size: 4, pad-right: 0},
  {id: odd, type: str, size: 2, encoding: EBCDIC-NONE}, {id: wrong, type: str, size: 2, encoding: UTF-8},
  {id: kinds, type: u1, enum: kind, repeat: expr, repeat-expr: 2}, {id: gone, type: u1, if: false},
  {id: none, type: u1, repeat: expr, repeat-expr: 0}, {id: pairs, type: pair, repeat: expr, repeat-expr: 2}, {id: hollow, type: hollow}]
types:
  hollow: {}
  pair: {seq: [{id: a, type: u1}], instances: {twice: {value: a * 2}, late: {pos: 1, type: u1}, in: {pos: 0, type: inner}, last: {value: '\"é\"'}}}
  inner: {seq: [{id: b, type: u1}, {id: c, type: u1}], instances: {sum: {value: b + c}, up: {value: _parent}}}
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
enums: {kind: {1: one}}
";

#[test]
fn the_value_is_the_data_that_is_written_and_takes_so_many_steps() {
    let input = bytes(
        "ff*8 0000000000000080 f4:0.1 f4:NaN f4:-inf f8:0.1 85 'a\"b' 00 cafe0000 0102 fffe 0102 0506",
    );
    let read = Read::of(SORTS, input);
    let Read(_, lowered, parsed, input) = &read;
    let written = worked_out(&described(SORTS), &Functions::new(), input);
    assert_eq!(read.whole().0.to_string(), written);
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
        assert!(written.contains(part), "{part}: {written}");
    }
    // Without what is computed.
    let mut steps = MANY;
    let alone = found(None, lowered, parsed, input, &mut steps).unwrap();
    assert_eq!(alone.to_string(), json(lowered, parsed, input).unwrap());
    assert!(MANY - steps >= alone.size() as u64);
}

#[test]
fn a_file_that_says_more_than_it_holds_is_stopped() {
    // The same bytes read many times: it is the size that it has, and not a
    // fault of the file.
    let source = "
seq: [{id: count, type: u2}, {id: rows, type: row, repeat: expr, repeat-expr: count}]
types: {row: {instances: {all: {io: _root._io, pos: 0, size: _root._io.size}}}}
";
    let (whole, _) = Read::of(source, bytes("e803 5a*1022")).whole();
    assert!(whole.size() > 1000 << 10, "{}", whole.size());
    // Numbers that stay in the file are counted as those that are held.
    let source = "
seq: [{id: count, type: u2}, {id: rows, type: row, repeat: expr, repeat-expr: count}]
types: {row: {instances: {all: {io: _root._io, pos: 0, type: u1, repeat: eos}}}}
";
    let (_, needed) = Read::of(source, bytes("6400 5a*1022")).whole();
    assert!(needed > 100 << 10, "{needed}");
    // What takes much to work out and is small once it is.
    let source = "
seq: [{id: text, type: strz}, {id: rows, type: row, repeat: eos}]
types: {row: {seq: [{id: a, type: u1}], instances: {long: {value: (_root.text + _root.text).length}}}}
";
    let (whole, needed) = Read::of(source, bytes("'x'*4096 00*101")).whole();
    assert!(
        needed > 4096 * 100 && needed > 4 * whole.size() as u64,
        "{needed}"
    );
    // However many steps are left, what is computed takes no more than where
    // the file is read by itself.
    let lists = numbered(1..65, "", ", x#: {value: '[x#-, x#-]'}");
    let read = Read::of(
        &format!("seq: [{{id: a, type: u1}}]\ninstances: {{x0: {{value: '[a, a]'}}{lists}}}\n"),
        vec![1],
    );
    let known = Arc::new(Known::of(&read.0, &read.1).unwrap());
    let alone = with_computed((&read.0, &known), &read.1, &read.2, &read.3);
    assert!(matches!(alone, Err(Unwritten::TooMuch(_))));
    let (stopped, left) = read.value(u64::MAX);
    assert!(matches!(stopped, Err(Unwritten::TooMuch(_))));
    assert_eq!(left, 0);
}

#[test]
fn a_way_in_what_another_function_found_starts_at_this_root() {
    // What a function found in this one keeps the way from its own root.
    let inner = "seq: [{id: p, type: pair}]\ninstances: {same: {value: p}}\ntypes: {pair: {seq: [{id: a, type: u1}]}}\n";
    let functions = Functions::new().with_type("other", move |_| {
        Ok(Box::new(move |bytes: &[u8]| {
            if bytes.is_empty() {
                return Err("there is no byte".into());
            }
            let read = Read::of(inner, bytes.to_vec());
            Ok((read.2.end, read.value(MANY).0.map_err(|_| "too much")?))
        }))
    });
    let source = "{meta: {id: t, ks-opaque-types: true}, seq: [{id: all, type: line, repeat: eos}], types: {line: {seq: [{id: x, type: other}]}}}\n";
    let expected = r#"{"all":[{"x":{"p":{"a":7},"same":{"path":"all/0/x/p"}}},{"x":{"p":{"a":8},"same":{"path":"all/1/x/p"}}}]}"#;
    assert_eq!(worked_out(source, &functions, &[7, 8]), expected);
    let (library, lowered) = (library(source), lowered(source));
    let parsed = run_with(&lowered.plan, &[7, 8], most_steps(2), &functions)
        .0
        .unwrap()
        .unwrap();
    assert_eq!(
        value(&library, &lowered, &parsed, &[7, 8], MANY)
            .0
            .unwrap()
            .to_string(),
        expected
    );
}

#[test]
fn the_value_is_the_data_of_the_files_of_the_suite() {
    let Some(suite) = kaitai() else { return };
    let mut specs: Vec<_> = fs::read_dir(suite.join("spec/ks"))
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .collect();
    specs.sort();
    // What the file of a specification says, when it is read and lowered.
    let compared = |path: &std::path::PathBuf| -> Option<()> {
        let spec = kst::load(path)
            .ok()
            .filter(|spec| matches!(spec.expects, Expects::Data(_)))?;
        let library = load_from(
            &suite.join(format!("formats/{}.ksy", spec.id)),
            &[suite.join("formats")],
        )
        .ok()?;
        let lowered = lower(&library).ok()?;
        let input = fs::read(suite.join("src").join(&spec.data)).unwrap();
        let parsed = run_with(
            &lowered.plan,
            &input,
            most_steps(input.len()),
            &Functions::new(),
        )
        .0
        .ok()??;
        let written = match Known::of(&library, &lowered).map(Arc::new) {
            Some(known) => {
                with_computed((&library, &known), &lowered, &parsed, &input)
                    .unwrap()
                    .json
            }
            None => json(&lowered, &parsed, &input).unwrap(),
        };
        let found = value(&library, &lowered, &parsed, &input, MANY).0.unwrap();
        assert_eq!(found.to_string(), written, "{}", spec.id);
        Some(())
    };
    let compared = trame_testing::inputs::together(&specs, compared)
        .into_iter()
        .flatten()
        .count();
    assert!(compared > 200, "{compared}");
}
