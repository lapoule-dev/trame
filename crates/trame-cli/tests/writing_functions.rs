//! What a function given in Rust decodes, written with other values: by the
//! way back that the function says.

use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use trame_cli::{Arg, BothWays, Engine, Function, Functions, Making, Parser, given};
use trame_core::model::Library;
use trame_ksy::import::import;
use trame_testing::tables::{bytes, table};

/// Adds a number to every byte that is decoded.
struct Shift(u8);

impl Function for Shift {
    fn decode(&self, bytes: &[u8]) -> Result<Vec<u8>, String> {
        Ok(bytes.iter().map(|byte| byte.wrapping_add(self.0)).collect())
    }

    fn encode(&self, bytes: &[u8]) -> Option<Result<Vec<u8>, String>> {
        if self.0 == 99 {
            panic!("no such shift");
        }
        Some(Ok(bytes
            .iter()
            .map(|byte| byte.wrapping_sub(self.0))
            .collect()))
    }
}

fn functions() -> Functions {
    let twice = |bytes: &[u8]| Ok([bytes, bytes].concat());
    let half = |bytes: &[u8]| match bytes.len() % 2 {
        0 if bytes[..bytes.len() / 2] == bytes[bytes.len() / 2..] => {
            Ok(bytes[..bytes.len() / 2].to_vec())
        }
        _ => Err("its halves are not the same".into()),
    };
    let same = |bytes: &[u8]| Ok(bytes.to_vec());
    let wrong = |bytes: &[u8]| Ok(bytes.iter().rev().copied().collect());
    Functions::new()
        .with("shift", |args| match args {
            [Arg::Int(by)] => Ok(Box::new(Shift(*by as u8))),
            [Arg::List(all)] => match all[..] {
                [Arg::Int(by), ..] => Ok(Box::new(Shift(by as u8))),
                _ => Err("no number".into()),
            },
            _ => Err("it takes one number".into()),
        })
        .with("twice", move |_| Ok(Box::new(BothWays(twice, half))))
        .with("any", move |_| Ok(Box::new(BothWays(same, same))))
        .with("one_way", move |_| Ok(Box::new(same)))
        .with("wrong", move |_| Ok(Box::new(BothWays(same, wrong))))
}

/// Holds what is written: each line is a description without its `meta`, a
/// file, a change of it as `path: value`, and the file with that change, or
/// why there is none. What is made of the values of that file is the same.
#[track_caller]
fn writes(lines: &str) {
    table(lines, |cells| {
        let [description, file, change] = cells else {
            panic!("a line has a description, a file, a change and the new file");
        };
        let source = format!("{{meta: {{id: t, endian: be, encoding: ASCII}}, {description}}}");
        let library = Library::alone(import(&source).unwrap());
        let input = bytes(file);
        let (path, to) = change.split_once(": ").expect("path: value");
        let all = [Engine::Reference, Engine::Compiled, Engine::Tiered].map(|engine| {
            let parser = Parser::new_with(&library, &[], engine, &functions()).unwrap();
            let written = match parser.write(&input, &[(path, to)]) {
                Ok(written) => written.bytes,
                Err(why) => return why.to_string(),
            };
            let data = parser.data(&written).unwrap().unwrap().json;
            let fields = parser.fields(&written).unwrap().unwrap();
            let rest = parser.rest(&written, &fields).unwrap();
            for rest in [None, Some(&rest)] {
                let how = Making {
                    rest,
                    adjust: false,
                };
                let made = parser.make_with(&given::values(&data).unwrap().values, &how);
                assert_eq!(made.unwrap().bytes, written, "{data}");
            }
            // Code makes all that the reference makes.
            let gave_up = parser.wrote().gave_up;
            assert!(gave_up.is_empty(), "{gave_up:?} for {data}");
            let hex = written.iter().map(|byte| format!("{byte:02x}"));
            hex.collect::<Vec<_>>().join(" ")
        });
        assert!(all.iter().all(|one| *one == all[0]), "{all:?}");
        let [one, ..] = all;
        one
    });
}

#[test]
fn what_a_function_decodes_is_written_by_its_way_back() {
    writes(
        r#"
        seq: [{id: a, size: 2, process: shift(3)}] => 01 02 => a: 0a0b => 07 08
        ## In a structure, whose size follows.
        seq: [{id: n, type: u1}, {id: a, size: n, process: shift(1), type: a}], types: {a: {seq: [{id: t, type: strz}]}} => 03 60 61 ff => a.t: abc => 04 60 61 62 ff
        ## With what fields say it is handed, and lists.
        seq: [{id: k, type: u1}, {id: a, size: 1, process: shift(k + 1)}] => 01 05 => a: 10 => 01 0e
        => 01 05 => k: 2 => 02 04
        seq: [{id: k, type: u1, repeat: expr, repeat-expr: 2}, {id: a, size: 1, process: shift(k)}] => 01 09 05 => a: 10 => 01 09 0f
        ## What decodes to more bytes.
        seq: [{id: n, type: u1}, {id: a, size: n, process: twice}] => 02 01 02 => a: 010203010203 => 03 01 02 03
        "#,
    );
}

#[test]
fn what_has_no_way_back_is_refused() {
    writes(
        r#"
        seq: [{id: n, type: u1}, {id: a, size: n, process: twice}] => 02 01 02 => a: 0102 => a: its halves are not the same
        seq: [{id: a, size: 2, process: one_way}] => 01 02 => a: 0a0b => a: its bytes are made by what cannot be undone
        seq: [{id: a, size: 2, process: shift(99)}] => 01 02 => a: 0a0b => a: the function `shift` panicked: no such shift
        ## What encodes to bytes that decode to others.
        seq: [{id: a, size: 2, process: wrong}] => 01 02 => a: 0a0b => with these values the file would be read otherwise, from its end on
        ## What is handed is not known when a file is written.
        seq: [{id: a, size: 2, process: any(_io)}] => 01 02 => a: 0a0b => a: its bytes are made by what cannot be undone
        "#,
    );
}

/// Bytes that a change does not touch are kept, though the function would
/// write others, or none.
#[test]
fn what_does_not_change_keeps_its_bytes() {
    for name in ["wrong", "one_way", "any(_io)", "shift(0)"] {
        let source = format!(
            "{{meta: {{id: t}}, seq: [{{id: k, type: u1}}, {{id: a, size: 2, process: {name}}}]}}"
        );
        let library = Library::alone(import(&source).unwrap());
        let parser = Parser::new_with(&library, &[], Engine::Tiered, &functions()).unwrap();
        let written = parser.write(&[1, 5, 6], &[("k", "2")]);
        assert_eq!(written.unwrap().bytes, [2, 5, 6], "{name}");
    }
}

/// A function that is handed nothing gives of the same bytes what it gave:
/// the file that is made is read again, and that is all.
#[test]
fn what_is_handed_nothing_decodes_once_for_each_file() {
    let source = "{meta: {id: t}, seq: [{id: n, type: u1}, {id: a, size: n, process: counted}]}";
    let library = Library::alone(import(source).unwrap());
    for engine in [Engine::Reference, Engine::Compiled] {
        let calls = Arc::new(AtomicU64::new(0));
        let counted = {
            let calls = Arc::clone(&calls);
            move |bytes: &[u8]| {
                calls.fetch_add(1, Ordering::Relaxed);
                Ok(bytes.to_vec())
            }
        };
        let same = |bytes: &[u8]| Ok(bytes.to_vec());
        let functions = Functions::new().with("counted", move |_| {
            Ok(Box::new(BothWays(counted.clone(), same)))
        });
        let parser = Parser::new_with(&library, &[], engine, &functions).unwrap();
        let values = given::values("{a: '0102'}").unwrap().values;
        assert_eq!(parser.make(&values).unwrap().bytes, [2, 1, 2]);
        assert_eq!(calls.load(Ordering::Relaxed), 1);
    }
}

/// A function that fails the first time it encodes. Nothing that a description
/// says has the two writers differ: this does.
#[test]
fn what_code_gives_up_on_is_made_by_the_reference_and_counted() {
    let source = "{meta: {id: t}, seq: [{id: n, type: u1}, {id: a, size: n, process: late}]}";
    let library = Library::alone(import(source).unwrap());
    let calls = Arc::new(AtomicU64::new(0));
    let late = {
        let calls = Arc::clone(&calls);
        move |bytes: &[u8]| match calls.fetch_add(1, Ordering::Relaxed) {
            0 => Err("not now".into()),
            _ => Ok(bytes.to_vec()),
        }
    };
    let same = |bytes: &[u8]| Ok(bytes.to_vec());
    let functions =
        Functions::new().with("late", move |_| Ok(Box::new(BothWays(same, late.clone()))));
    let parser = Parser::new_with(&library, &[], Engine::Compiled, &functions).unwrap();
    let values = given::values("{n: 2, a: '0102'}").unwrap().values;
    for (by_code, gave_up) in [(0, 1), (1, 1)] {
        assert_eq!(parser.make(&values).unwrap().bytes, [2, 1, 2]);
        let wrote = parser.wrote();
        assert_eq!((wrote.by_code, wrote.by_reference), (by_code, 0));
        let why = wrote.gave_up.into_iter().collect::<Vec<_>>();
        assert_eq!(why, [("a: not now".to_string(), gave_up)]);
    }
}
