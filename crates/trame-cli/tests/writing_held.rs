//! What a file that is written is held to, where that is easy to get wrong:
//! by every engine.

use trame_cli::{Making, Parser, given};
use trame_core::hash::Hash;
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

/// The file that a text makes with what is beside its values, or why it is
/// not made.
fn given_back(parser: &Parser, text: &str) -> String {
    given_with(parser, text, false)
}

/// The same, with what is left out of it when what does not follow from the
/// rest is to be worked out again.
fn given_with(parser: &Parser, text: &str, adjust: bool) -> String {
    let given = given::values(text).unwrap();
    let how = Making {
        rest: given.rest.as_ref(),
        adjust,
    };
    match parser.make_with(&given.values, &how) {
        Ok(made) => {
            let hex = made.bytes.iter().map(|byte| format!("{byte:02x}"));
            let mut told: String = hex.collect();
            for one in &made.dropped {
                told += &format!(" | {}", one.told(given::REST));
            }
            told
        }
        Err(why) => why.to_string(),
    }
}

/// Holds what is made with what is beside the values: each line is a
/// description without its `meta`, then the values.
#[track_caller]
fn gives(lines: &str) {
    table(lines, |cells| {
        let [part, text] = cells else {
            panic!("so many cells: {cells:?}");
        };
        by_each(part, |parser| given_back(parser, text))
    });
}

fn hex_of(hash: Hash) -> String {
    hash.bytes()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

/// The length that is given for a file is one that it can have with what
/// its values make: no shorter, where nothing says which bytes go, and
/// longer by no more zeros than there may be that no value says.
#[test]
fn the_length_given_for_a_file_neither_cuts_it_nor_goes_past_the_bound() {
    let lines = "
        3 => 010203
        5 => 0102030000
        ## So was a file that is shorter than what its values make written once:
        ## its length, and no piece for what goes.
        2 => _rest.size: 2 is given, and the values make 3 bytes: which of them go is not said
        0 => _rest.size: 0 is given, and the values make 3 bytes: which of them go is not said
        268435460 => _rest.size: 268435460 is given, and the values make 3 bytes: it is 268435459 at most
        1152921504606846976 => _rest.size: 1152921504606846976 is given, and the values make 3 bytes: it is 268435459 at most
        ## A piece says which bytes go, and the file is as long as that makes it.
        2, bytes: [{at: 2, over: 1, bytes: ''}] => 0102
        1, bytes: [{at: 1, over: 2, bytes: ''}] => 01
        2, bytes: [{at: 1, over: 2, bytes: ''}] => _rest.size: 2 is given, and the values make 1 byte with _rest.bytes
        4, bytes: [{at: 1, over: 1, bytes: '0908'}] => 01090803
        3, bytes: [{at: 1, over: 1, bytes: '0908'}] => _rest.size: 3 is given, and the values make 4 bytes with _rest.bytes
        ## One that is where nothing was made is of other values.
        1, bytes: [{at: 4, over: 2, bytes: ''}] => _rest: its bytes go with other values, by where they are in the file
        ";
    table(lines, |cells| {
        let [size] = cells else {
            panic!("so many cells: {cells:?}");
        };
        by_each("seq: [{id: a, type: u1}]", |parser| {
            given_back(parser, &sized(size))
        })
    });
}

/// Values that make three bytes, with a length for the file and the pieces
/// that go with it, or none.
fn sized(size: &str) -> String {
    let of = hex_of(Hash::of(&[1, 2, 3]));
    let bytes = if size.contains("bytes") {
        ""
    } else {
        ", bytes: []"
    };
    format!("{{a: 1, _rest: {{size: {size}{bytes}, after: '0203', of: '{of}'}}}}")
}

/// Where what is given and does not follow from the rest is to be worked out
/// again, a length that the file cannot have goes with the bytes that are
/// given by their place in it, and that is told: the file is what its values
/// make.
#[test]
fn a_length_that_a_file_cannot_have_is_left_out_when_that_is_asked() {
    let lines = "
        3 => 010203
        5 => 0102030000
        2 => 010203 | _rest: its bytes, with its size: 2 is given, and the values make 3 bytes: which of them go is not said
        1152921504606846976 => 010203 | _rest: its bytes, with its size: 1152921504606846976 is given, and the values make 3 bytes: it is 268435459 at most
        1, bytes: [{at: 1, over: 2, bytes: ''}] => 01
        2, bytes: [{at: 1, over: 2, bytes: ''}] => 010203 | _rest: its bytes, with its size: 2 is given, and the values make 1 byte with _rest.bytes
        1, bytes: [{at: 4, over: 2, bytes: ''}] => 010203 | _rest: its bytes go with other values, by where they are in the file
        ";
    table(lines, |cells| {
        let [size] = cells else {
            panic!("so many cells: {cells:?}");
        };
        by_each("seq: [{id: a, type: u1}]", |parser| {
            given_with(parser, &sized(size), true)
        })
    });
}

/// The zeros that are given beside the values are counted before one is
/// made: more than a file is made with are refused, and so are more than a
/// length says, which would be none if they were added as they are.
#[test]
fn the_zeros_given_beside_values_are_counted_before_they_are_made() {
    gives(
        "
        seq: [{id: a, type: u1}] => {a: 1, _rest: {after: 2}} => 010000
        => {a: 1, _rest: {after: 268435457}} => 268435457 bytes that no value says: a file is made with 268435456 of them at most
        => {a: 1, _rest: {after: 18446744073709551615}} => 18446744073709551615 bytes that no value says: a file is made with 268435456 of them at most
        => {a: 1, _rest: {after: [18446744073709551615, 2]}} => 18446744073709551615 bytes that no value says: a file is made with 268435456 of them at most
        => {a: 1, _rest: {after: [9223372036854775808, '07', 9223372036854775807]}} => 18446744073709551615 bytes that no value says: a file is made with 268435456 of them at most
        ## Those of a place that is not as long are not put there.
        seq: [{id: a, type: e, size: 2}, {id: b, type: u1}], types: {e: {seq: [{id: v, type: u1}]}} => {a: {v: 1, _rest: {after: '07'}}, b: 2} => 010702
        => {a: {v: 1, _rest: {after: [18446744073709551615, 2]}}, b: 2} => a._rest: 18446744073709551615 bytes that no value says are given, and there is room for 1 byte
        ",
    );
}
