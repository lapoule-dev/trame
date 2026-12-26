//! What a file that is written is held to, where that is easy to get wrong:
//! by every engine.

use trame_cli::{Making, Parser, given};
use trame_testing::engines::parsers;
use trame_testing::tables::{bytes, table};

fn source(part: &str) -> String {
    format!("{{meta: {{id: t, endian: be, encoding: ASCII}}, {part}}}")
}

/// The same answer from every engine.
#[track_caller]
fn by_each(part: &str, answer: impl Fn(&Parser) -> String) -> String {
    let [first, others @ ..] = parsers(&source(part)).each_ref().map(answer);
    let is_same = others.iter().all(|other| *other == first);
    assert!(is_same, "{part}: {first}, and {others:?}");
    first
}

/// What a file becomes with changes, as `path: value; path: value`: its
/// bytes, then the fields that changed too, or why it is not written.
fn written(parser: &Parser, input: &[u8], changes: &str) -> String {
    let changes: Vec<(&str, &str)> = changes
        .split_terminator("; ")
        .map(|change| change.split_once(": ").expect(change))
        .collect();
    let written = match parser.write(input, &changes) {
        Ok(written) => written,
        Err(why) => return why.to_string(),
    };
    let hex = written.bytes.iter().map(|byte| format!("{byte:02x}"));
    let followed = written.followed.iter();
    let paths = followed.map(|field| parser.path_of(&written.fields, *field));
    let all = [hex.collect()].into_iter().chain(paths);
    all.collect::<Vec<String>>().join(" ")
}

/// The file that values make, or why it is not made.
fn made(parser: &Parser, values: &str) -> String {
    let values = given::values(values).unwrap().values;
    match parser.make_with(&values, &Making::default()) {
        Ok(made) => made
            .bytes
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect(),
        Err(why) => why.to_string(),
    }
}

/// Holds what is written and what is made: each line is a description
/// without its `meta`, then a file and its changes, or values alone.
#[track_caller]
fn holds(lines: &str) {
    table(lines, |cells| match cells {
        [part, input, changes] => {
            let input = bytes(input);
            by_each(part, |parser| written(parser, &input, changes))
        }
        [part, values] => by_each(part, |parser| made(parser, values)),
        _ => panic!("so many cells: {cells:?}"),
    });
}

/// Where a list ends, it has the element that was just read: Kaitai adds it
/// before it asks. So `x.size == 3` holds at the third, and nowhere else.
#[test]
fn a_list_has_its_last_element_where_it_is_asked_whether_it_ends() {
    holds(
        "
        seq: [{id: x, type: u1, repeat: until, repeat-until: x.size == 3}, {id: r, size-eos: true}] => {x: [5, 6, 7], r: '08'} => 05060708
        => {x: [5, 6], r: '08'} => x[1] is the last, and what ends its list does not hold: (x.size == 3), where x.size is 2
        => {x: [5, 6, 7, 8], r: ''} => x[2] is not the last, and what ends its list holds: (x.size == 3), where x.size is 3
        seq: [{id: x, type: e, repeat: until, repeat-until: x.size == 2}], types: {e: {seq: [{id: v, type: u1}]}} => {x: [{v: 5}, {v: 6}]} => 0506
        ## A number that is not given is the one that ends the list at its last element.
        seq: [{id: n, type: u1}, {id: x, type: u1, repeat: until, repeat-until: x.size == n}] => {x: [5, 6, 7]} => 03050607
        => {n: 2, x: [5, 6, 7]} => x[1] is not the last, and what ends its list holds: (x.size == n), where x.size is 2 and n is 2
        ## A change is held to the same.
        => 03 05 06 07 => x[0]: 9 => 03090607
        => 03 05 06 07 => n: 2 => x[2] is the last, and what ends its list does not hold: (x.size == n), where x.size is 3 and n is 2
        ## Its last element is the one that was just read, and so it is
        ## counted beside its first.
        seq: [{id: x, type: u1, repeat: until, repeat-until: x.last == 7}, {id: r, size-eos: true}] => {x: [5, 6, 7], r: '08'} => 05060708
        => {x: [5, 7, 6], r: ''} => x[1] is not the last, and what ends its list holds: (x.last == 7), where x.last is 7
        => {x: [5, 6], r: '08'} => x[1] is the last, and what ends its list does not hold: (x.last == 7), where x.last is 6
        => 05 06 07 08 => x[1]: 7 => x[1] is not the last, and what ends its list holds: (x.last == 7), where x.last is 7
        seq: [{id: x, type: u1, repeat: until, repeat-until: x.first + x.size == 8}, {id: r, size-eos: true}] => {x: [5, 6, 7], r: '08'} => 05060708
        => {x: [5, 6], r: '08'} => x[1] is the last, and what ends its list does not hold: ((x.first + x.size) == 8), where x.first is 5 and x.size is 2
        ",
    );
}
