//! What a file that is written is held to, where that is easy to get wrong:
//! by every engine.

use trame_cli::{Edit, Engine, Making, Parser, given};
use trame_core::hash::Hash;
use trame_core::write::{Rest, Writer};
use trame_testing::engines::parsers;
use trame_testing::lowering::{libraries, library};
use trame_testing::tables::{bytes, table};
use trame_testing::tag;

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
/// bytes, then the fields that changed too and what is told of it, or why it
/// is not written.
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
    let mut told = all.collect::<Vec<String>>().join(" ");
    for one in &written.not_so {
        told += &format!(" | {one}");
    }
    told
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

/// What a file becomes with an element that goes, `-a[1]`, or one that
/// comes, `+a[1] 7`: its bytes, or why it is not written.
fn swapped(parser: &Parser, input: &[u8], edit: &str) -> String {
    let (path, value) = edit[1..].split_once(' ').unwrap_or((&edit[1..], ""));
    let value = given::comes(value).unwrap_or_default();
    let edit = match edit.starts_with('+') {
        true => Edit::Add(path, &value),
        false => Edit::Remove(path),
    };
    match parser.edit(input, &[edit]) {
        Ok(written) => written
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
        ## No value says two of the three: they are of the same count as what
        ## is added.
        268435458 => _rest.size: 268435458 is given, and the values make 3 bytes: it is 268435457 at most
        1152921504606846976 => _rest.size: 1152921504606846976 is given, and the values make 3 bytes: it is 268435457 at most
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
        1152921504606846976 => 010203 | _rest: its bytes, with its size: 1152921504606846976 is given, and the values make 3 bytes: it is 268435457 at most
        1, bytes: [{at: 1, over: 2, bytes: ''}] => 01
        2, bytes: [{at: 1, over: 2, bytes: ''}] => 010203 | _rest: its bytes, with its size: 2 is given, and the values make 1 byte with _rest.bytes
        ## Without them the file is not as long as is said either: that goes too.
        1, bytes: [{at: 4, over: 2, bytes: ''}] => 010203 | _rest: its bytes go with other values, by where they are in the file | _rest: its size: 1 is given, and the values make 3 bytes: which of them go is not said
        3, bytes: [{at: 4, over: 2, bytes: ''}] => 010203 | _rest: its bytes go with other values, by where they are in the file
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

/// The length that is given for a file with no bytes that go by their place
/// is the length of what its values make: nothing is added to them, and
/// nothing goes. Another one is refused with both, and never left out
/// without a word: where what does not follow from the rest is to be worked
/// out again, the file is what its values make, and what was asked is told.
/// Each line has what is made as it is given, then with that.
#[test]
fn a_length_given_alone_is_the_length_of_what_the_values_make() {
    let lines = "
        seq: [{id: a, type: u1}] => {a: 1, _rest: {size: 1}} => 01 / 01
        => {a: 1, _rest: {size: 5}} => _rest.size: 5 is given, and the values make 1 byte: what follows them is not said / 01 | _rest: its size: 5 is given, and the values make 1 byte: what follows them is not said
        => {a: 1, _rest: {size: 2}} => _rest.size: 2 is given, and the values make 1 byte: what follows them is not said / 01 | _rest: its size: 2 is given, and the values make 1 byte: what follows them is not said
        => {a: 1, _rest: {size: 0}} => _rest.size: 0 is given, and the values make 1 byte: which of them go is not said / 01 | _rest: its size: 0 is given, and the values make 1 byte: which of them go is not said
        => {a: 1, _rest: {size: 18446744073709551615}} => _rest.size: 18446744073709551615 is given, and the values make 1 byte: what follows them is not said / 01 | _rest: its size: 18446744073709551615 is given, and the values make 1 byte: what follows them is not said
        ## What follows them is said: that is the file, and it is that long.
        => {a: 1, _rest: {size: 3, after: '0203'}} => 010203 / 010203
        => {a: 1, _rest: {size: 4, after: '0203'}} => _rest.size: 4 is given, and the values make 3 bytes: what follows them is not said / 010203 | _rest: its size: 4 is given, and the values make 3 bytes: what follows them is not said
        => {a: 1, _rest: {size: 2, after: '0203'}} => _rest.size: 2 is given, and the values make 3 bytes: which of them go is not said / 010203 | _rest: its size: 2 is given, and the values make 3 bytes: which of them go is not said
        ## No length is given: none is asked for.
        => {a: 1, _rest: {after: '0203'}} => 010203 / 010203
        => {a: 1, _rest: {}} => 01 / 01
        seq: [{id: a, type: u1}, {id: b, type: u1}] => {a: 1, b: 2, _rest: {size: 2}} => 0102 / 0102
        => {a: 1, b: 2, _rest: {size: 1}} => _rest.size: 1 is given, and the values make 2 bytes: which of them go is not said / 0102 | _rest: its size: 1 is given, and the values make 2 bytes: which of them go is not said
        ## A list that is one element shorter than the file was.
        seq: [{id: x, type: u1, repeat: eos}] => {x: [1, 2, 3], _rest: {size: 3}} => 010203 / 010203
        => {x: [1, 3], _rest: {size: 3}} => _rest.size: 3 is given, and the values make 2 bytes: what follows them is not said / 0103 | _rest: its size: 3 is given, and the values make 2 bytes: what follows them is not said
        ## A field that fills the file fills the one that is asked for.
        seq: [{id: s, size-eos: true, pad-right: 0}] => {s: '01', _rest: {size: 3}} => 010000 / 010000
        => {s: '0102', _rest: {size: 1}} => _rest.size: 1 is given, and the values make 2 bytes: which of them go is not said / 0102 | _rest: its size: 1 is given, and the values make 2 bytes: which of them go is not said
        ";
    table(lines, |cells| {
        let [part, text] = cells else {
            panic!("so many cells: {cells:?}");
        };
        let strict = by_each(part, |parser| given_back(parser, text));
        let adjusted = by_each(part, |parser| given_with(parser, text, true));
        format!("{strict} / {adjusted}")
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

/// What fills the room that a size leaves is said by no value: it is counted
/// before one byte of it is made, whether the size is the length that is
/// given for the file or one that a value gives. A size of these that is
/// refused is more than a machine holds, which is asked first, or one byte
/// past what a file is made with: a byte made for it would end the test, or
/// give a file.
#[test]
fn what_fills_a_size_is_counted_before_it_is_made() {
    let lines = "
        ## A structure, with zeros and with padding.
        seq: [{id: n, type: u8}, {id: a, type: e, size: n}], E => {n: 3, a: {v: 1}} => 0000000000000003010000
        => {n: FAR, a: {v: 1}} => a: 1152921504606846975 bytes that no value says: MOST
        => {n: 268435458, a: {v: 1}} => a: 268435457 bytes that no value says: MOST
        seq: [{id: n, type: u8}, {id: a, type: e, size: n, pad-right: 0x20}], E => {n: 3, a: {v: 1}} => 0000000000000003012020
        => {n: FAR, a: {v: 1}} => a: 1152921504606846975 bytes that no value says: MOST
        => {n: 268435458, a: {v: 1}} => a: 268435457 bytes that no value says: MOST
        seq: [{id: n, type: u8}, {id: a, type: e, size: n, terminator: 7}], E => {n: 3, a: {v: 1}} => 0000000000000003010700
        => {n: FAR, a: {v: 1}} => a: 1152921504606846975 bytes that no value says: MOST
        ## Bytes and a text.
        seq: [{id: n, type: u8}, {id: s, size: n, pad-right: 0}] => {n: 3, s: '01'} => 0000000000000003010000
        => {n: FAR, s: '01'} => s: 1152921504606846975 bytes that no value says: MOST
        => {n: 268435458, s: '01'} => s: 268435457 bytes that no value says: MOST
        seq: [{id: n, type: u8}, {id: s, type: strz, size: n}] => {n: 3, s: a} => 0000000000000003610000
        => {n: FAR, s: a} => s: 1152921504606846975 bytes that no value says: MOST
        ## What is left of a file whose length is given: that is how long it was,
        ## and it is refused when it cannot be that long any more.
        seq: [{id: a, type: e, size-eos: true}], E => {a: {v: 1}, _rest: {size: FAR}} => _rest.size: FAR is given, and the values make 1 byte: what follows them is not said
        => {a: {v: 1}, _rest: {size: FAR, of: 'OF', bytes: []}} => _rest.size: FAR is given, and the values make 1 byte: it is 268435457 at most
        seq: [{id: a, type: e, size-eos: true, pad-right: 0x20}], E => {a: {v: 1}, _rest: {size: 3}} => 012020
        => {a: {v: 1}, _rest: {size: FAR}} => _rest.size: FAR is given, and the values make 1 byte: what follows them is not said
        => {a: {v: 1}, _rest: {size: FAR, of: 'OF', bytes: []}} => _rest.size: FAR is given, and the values make 1 byte: it is 268435457 at most
        seq: [{id: s, size-eos: true, pad-right: 0}] => {s: '01', _rest: {size: 3}} => 010000
        => {s: '01', _rest: {size: FAR}} => _rest.size: FAR is given, and the values make 1 byte: what follows them is not said
        => {s: '01', _rest: {size: FAR, of: 'OF', bytes: []}} => _rest.size: FAR is given, and the values make 1 byte: it is 268435457 at most
        ## So is what a position leaves before it.
        seq: [{id: n, type: u8}], instances: {x: {pos: n, type: u1}} => {n: 9, x: 7} => 00000000000000090007
        => {n: FAR, x: 7} => x: 1152921504606846968 bytes that no value says: MOST
        => {n: 268435465, x: 7} => x: 268435457 bytes that no value says: MOST
        ";
    let lines = lines
        .replace("E =>", "types: {e: {seq: [{id: v, type: u1}]}} =>")
        .replace("MOST", "a file is made with 268435456 of them at most")
        .replace("FAR", &(1u64 << 60).to_string())
        .replace("OF", &hex_of(Hash::of(&[1])));
    gives(&lines);
}

/// The bytes that no value says are one count for a file: those that a size
/// and a position leave, the padding, those that are given beside the values,
/// in the file and in what is decoded, are of the same one as those that are
/// added up to the length that is given for it. A byte is in it once, whatever
/// it stands in, and is not when a value says it, before or after. Each line
/// has the file, then how many there are, which are told by what is refused:
/// as many more are not made to see it.
#[test]
fn the_bytes_that_no_value_says_are_counted_once() {
    let lines = "
        seq: [{id: a, size: 2}], instances: {FAR} => {a: '0102'} => 0102 0
        ## What a position leaves, and what is said there later.
        seq: [{id: a, type: u1}], instances: {x: {pos: 4, type: u1}, y: {pos: 2, type: u1}, z: {pos: 1, size: 4}, FAR} => {a: 1, x: 2} => 0100000002 3
        => {a: 1, x: 2, y: 3} => 0100030002 2
        => {a: 1, x: 2, z: '00000002'} => 0100000002 0
        ## A byte that two values say is not in it, nor one that has a bit that a
        ## value says.
        seq: [{id: a, size: 4}], instances: {x: {pos: 0, size: 4}, y: {pos: 2, size: 4}, FAR} => {a: '01020304', x: '01020304'} => 01020304 0
        => {a: '01020304', y: '03040506'} => 010203040506 0
        seq: [{id: a, type: b3}], instances: {x: {pos: 3, type: b3}, y: {pos: 3, type: u1}, FAR} => {a: 1, x: 1} => 20000020 2
        => {a: 1, x: 1, y: 32} => 20000020 2
        ## What a size leaves, alone and in another, and what is said there once
        ## that is over.
        seq: [{id: a, type: e, size: 4}], instances: {x: {io: a._io, pos: 2, type: u1}, FAR}, E => {a: {v: 1}} => 01000000 3
        => {a: {v: 1}, x: 2} => 01000200 2
        seq: [{id: a, type: o, size: 4}], instances: {x: {io: a.b._io, pos: 1, type: u1}, FAR}, types: {o: {seq: [{id: b, type: i, size: 3}]}, i: {seq: [{id: v, type: u1}]}} => {a: {b: {v: 1}}} => 01000000 3
        => {a: {b: {v: 1}}, x: 2} => 01020000 2
        ## One that stands where others say its bytes, and two in one place.
        seq: [{id: a, size: 4}], instances: {x: {pos: 0, size: 4, type: e}, FAR}, E => {a: '01020304', x: {v: 1}} => 01020304 0
        seq: [{id: a, type: u1}], instances: {x: {pos: 1, size: 4, type: e}, y: {pos: 1, size: 4, type: e}, z: {io: x._io, pos: 2, type: u1}, w: {io: y._io, pos: 2, type: u1}, FAR}, E => {a: 1, x: {v: 2}, y: {v: 2}} => 0102000000 3
        => {a: 1, x: {v: 2}, y: {v: 2}, z: 3, w: 3} => 0102000300 2
        ## Padding.
        seq: [{id: a, size: 4, pad-right: 0}], instances: {FAR} => {a: '01'} => 01000000 3
        seq: [{id: a, type: e, size: 4, pad-right: 0x20}], instances: {FAR}, E => {a: {v: 1}} => 01202020 3
        ## In what is decoded.
        seq: [{id: a, type: o, size: 4, process: xor(1)}], instances: {FAR}, types: {o: {seq: [{id: v, type: u1}], instances: {x: {pos: 3, type: u1}}}} => {a: {v: 1, x: 2}} => 00010103 2
        ## Under a layer, two, and a process with one: as many as what they
        ## decode to has, and none for the bytes that are encoded.
        seq: [{id: a, type: o, size: 8, -layers: [hex]}], instances: {FAR}, types: {o: {seq: [{id: v, type: u1}], instances: {x: {pos: 3, type: u1}}}} => {a: {v: 1, x: 2}} => 3031303030303032 2
        seq: [{id: a, type: o, size: 8, -layers: [hex, hex]}], instances: {FAR}, types: {o: {seq: [{id: v, type: u1}], instances: {x: {pos: 1, type: u1}}}} => {a: {v: 1, x: 2}} => 3330333133303332 0
        seq: [{id: a, type: o, size: 6, process: xor(1), -layers: [hex]}], instances: {FAR}, types: {o: {seq: [{id: v, type: u1}], instances: {x: {pos: 2, type: u1}}}} => {a: {v: 1, x: 2}} => 313031313133 1
        ## What is given beside the values.
        seq: [{id: a, type: e, size: 4}], instances: {FAR}, E => {a: {v: 1, _rest: {after: '020304'}}} => 01020304 3
        ";
    let lines = lines
        .replace("E =>", "types: {e: {seq: [{id: v, type: u1}]}} =>")
        .replace("FAR", &format!("far: {{pos: {FAR}, type: u1}}"));
    table(&lines, |cells| {
        let [part, text] = cells else {
            panic!("so many cells: {cells:?}");
        };
        by_each(part, |parser| unsaid(parser, text))
    });
}

/// Further than any machine has bytes for.
const FAR: usize = 1 << 60;

/// The file that values make, and how many of its bytes no value says: what
/// is refused tells it twice, of a length given for the file and of a value
/// that would stand far after it.
fn unsaid(parser: &Parser, text: &str) -> String {
    let given = given::values(text).unwrap();
    let make = |rest: Option<&Rest>| {
        let how = Making {
            rest,
            adjust: false,
        };
        parser.make_with(&given.values, &how)
    };
    let file = make(given.rest.as_ref()).unwrap().bytes;
    let left = given.rest.as_ref().map(|rest| rest.left.clone());
    let longer = Rest {
        long: Some(FAR),
        encoded: Vec::new(),
        left: left.unwrap_or_default(),
        other: Some((Hash::of(&file), Vec::new())),
    };
    let why = make(Some(&longer)).unwrap_err().to_string();
    let most = why
        .split("it is ")
        .last()
        .and_then(|most| most.split(' ').next());
    let most: usize = most.unwrap().parse().expect(&why);
    let by_length = file.len() + (1 << 28) - most;

    let why = given_back(parser, &text.replacen('{', "{far: 1, ", 1));
    let all = why
        .strip_prefix("far: ")
        .and_then(|all| all.split(' ').next());
    let all: usize = all.expect(&why).parse().expect(&why);
    assert_eq!(all - (FAR - file.len()), by_length, "{text}: {why}");
    let hex = file.iter().map(|byte| format!("{byte:02x}"));
    format!("{} {by_length}", hex.collect::<String>())
}

/// A position and a size are numbers that a value gives, up to the greatest
/// that there is: where they would have a file end past the last place that
/// one has, or have more in it that no value says than it is made with, that
/// is refused in words, and by every engine. FAR is the greatest number of 64
/// bits, HALF the greatest that is signed.
#[test]
fn what_stands_or_ends_past_the_last_place_of_a_file_is_refused() {
    let lines = "
        ## A number, bits, a structure that has a size, bytes that are decoded.
        P {pos: n, type: u1}} => {n: 9, x: 7} => 00000000000000090007
        => {n: HALF, x: 7} => x: 9223372036854775799 bytes that no value says: MOST
        => {n: 9223372036854775808, x: 7} => x: 9223372036854775800 bytes that no value says: MOST
        => {n: 18446744073709551614, x: 7} => x: 18446744073709551606 bytes that no value says: MOST
        => {n: FAR, x: 7} => x: 18446744073709551607 bytes that no value says: MOST
        => {n: 18446744073709551616, x: 7} => n: 18446744073709551616 does not fit in u8be
        P {pos: n, type: b3}} => {n: 18446744073709551614, x: 7} => x: 18446744073709551606 bytes that no value says: MOST
        => {n: FAR, x: 7} => x: 18446744073709551607 bytes that no value says: MOST
        P {pos: n, size: 1, type: e}}, E => {n: 18446744073709551614, x: {v: 1}} => x: 18446744073709551606 bytes that no value says: MOST
        => {n: FAR, x: {v: 1}} => x: 18446744073709551607 bytes that no value says: MOST
        P {pos: n, size: 1, process: xor(1)}} => {n: 18446744073709551614, x: '07'} => x: 18446744073709551606 bytes that no value says: MOST
        => {n: FAR, x: '07'} => x: 18446744073709551607 bytes that no value says: MOST
        P {pos: n, size: 2, -layers: [hex]}} => {n: 18446744073709551614, x: '07'} => x: 18446744073709551606 bytes that no value says: MOST
        => {n: FAR, x: '07'} => x: 18446744073709551607 bytes that no value says: MOST
        P {pos: n, type: u1, repeat: expr, repeat-expr: 2}} => {n: FAR, x: [1, 2]} => x: 18446744073709551607 bytes that no value says: MOST
        P {pos: n, type: strz}} => {n: FAR, x: ab} => x: 18446744073709551607 bytes that no value says: MOST
        ## What holds nothing: bytes, and a structure that has a size.
        P {pos: n, size: 0}} => {n: FAR, x: ''} => x: 18446744073709551607 bytes that no value says: MOST
        P {pos: n, size: 0, type: g}}, G => {n: FAR, x: {}} => x: 18446744073709551607 bytes that no value says: MOST
        ## A structure that holds nothing and has no size takes no byte where
        ## it stands: it is there as far as a file is read.
        P {pos: n, type: g}}, G => {n: HALF, x: {}} => 7fffffffffffffff
        => {n: 9223372036854775808, x: {}} => x: a structure is given, and nothing follows from the rest
        => {n: FAR, x: {}} => x: a structure is given, and nothing follows from the rest
        ## In what stands further in the file, it would be past the last place
        ## that there is.
        seq: [{id: n, type: u8}, {id: a, type: f, size: 4}], types: {f: {seq: [], instances: {x: {pos: _root.n, type: g}}}, g: {seq: []}} => {n: 1152921504606846976, a: {x: {}}} => 100000000000000000000000
        => {n: 18446744073709551607, a: {x: {}}} => a.x: a structure is given, and nothing follows from the rest
        => {n: 18446744073709551608, a: {x: {}}} => a.x: it stands past the last place that a file has
        => {n: FAR, a: {x: {}}} => a.x: it stands past the last place that a file has
        ## A size: of a structure, of bytes that are padded, of a text.
        seq: [{id: n, type: u8}, {id: a, type: e, size: n}], E => {n: HALF, a: {v: 1}} => a: 9223372036854775806 bytes that no value says: MOST
        => {n: 9223372036854775808, a: {v: 1}} => a: 9223372036854775807 bytes that no value says: MOST
        => {n: FAR, a: {v: 1}} => a: 18446744073709551614 bytes that no value says: MOST
        => {n: 18446744073709551616, a: {v: 1}} => n: 18446744073709551616 does not fit in u8be
        seq: [{id: n, type: u8}, {id: s, size: n, pad-right: 0}] => {n: HALF, s: '01'} => s: 9223372036854775806 bytes that no value says: MOST
        => {n: 9223372036854775808, s: '01'} => s: 9223372036854775807 bytes that no value says: MOST
        => {n: FAR, s: '01'} => s: 18446744073709551614 bytes that no value says: MOST
        seq: [{id: n, type: u8}, {id: s, type: strz, size: n}] => {n: HALF, s: a} => s: 9223372036854775806 bytes that no value says: MOST
        => {n: 9223372036854775808, s: a} => s: 9223372036854775807 bytes that no value says: MOST
        => {n: FAR, s: a} => s: 18446744073709551614 bytes that no value says: MOST
        ## One that nothing fills is the length of what is given.
        seq: [{id: n, type: u8}, {id: s, size: n}] => {n: HALF, s: '01'} => n: 9223372036854775807 is given, and 1 follows from the rest
        => {n: 9223372036854775808, s: '01'} => n: 9223372036854775808 is given, and 1 follows from the rest
        => {n: FAR, s: '01'} => n: 18446744073709551615 is given, and 1 follows from the rest
        ## A count.
        seq: [{id: n, type: u8}, {id: s, type: u1, repeat: expr, repeat-expr: n}] => {n: FAR, s: [1]} => n: 18446744073709551615 is given, and 1 follows from the rest
        ## Both at once.
        seq: [{id: n, type: u8}, {id: m, type: u8}], instances: {x: {pos: n, size: m, type: e}}, E => {n: FAR, m: FAR, x: {v: 1}} => x: 18446744073709551614 bytes that no value says: MOST
        ## A sum that is past the greatest number is no position.
        seq: [{id: n, type: u8}, {id: m, type: u8}], instances: {x: {pos: n + m, type: u1}} => {n: FAR, m: 1, x: 1} => x: its position is not one
        ";
    holds(&far(lines));
}

/// A structure that stands so far is written by the reference, whichever
/// engine writes the others: code counts places in a signed word, where the
/// end of what stands at the last ones would be before their start.
#[test]
fn a_structure_that_stands_past_the_last_place_of_a_file_is_refused_by_every_engine() {
    let lines = "
        P {pos: n, type: e}}, E => {n: 9, x: {v: 1}} => 00000000000000090001
        => {n: HALF, x: {v: 1}} => x.v: 9223372036854775799 bytes that no value says: MOST
        => {n: 9223372036854775808, x: {v: 1}} => x.v: 9223372036854775800 bytes that no value says: MOST
        => {n: 18446744073709551614, x: {v: 1}} => x.v: 18446744073709551606 bytes that no value says: MOST
        => {n: FAR, x: {v: 1}} => x.v: 18446744073709551607 bytes that no value says: MOST
        P {pos: n, type: g}}, types: {g: {seq: [{id: v, type: b3}]}} => {n: FAR, x: {v: 1}} => x.v: 18446744073709551607 bytes that no value says: MOST
        P {pos: n, type: g}}, types: {g: {seq: [{id: w, type: u2, repeat: expr, repeat-expr: 2}]}} => {n: FAR, x: {w: [1, 2]}} => x.w: 18446744073709551607 bytes that no value says: MOST
        P {pos: n, type: g}}, types: {g: {seq: [{id: w, type: e}]}, e: {seq: [{id: v, type: u1}]}} => {n: FAR, x: {w: {v: 1}}} => x.w.v: 18446744073709551607 bytes that no value says: MOST
        ## With the byte that nothing says in what has a size there.
        P {pos: n, type: g}}, types: {g: {seq: [{id: w, size: 2, type: e}]}, e: {seq: [{id: v, type: u1}]}} => {n: FAR, x: {w: {v: 1}}} => x.w: 18446744073709551608 bytes that no value says: MOST
        ";
    holds(&far(lines));
}

/// Lines about what stands far, as they are written short: P is a number
/// with what stands at the position that it says, E and G are a type of one
/// byte and one of none.
fn far(lines: &str) -> String {
    lines
        .replace("P {", "seq: [{id: n, type: u8}], instances: {x: {")
        .replace("E =>", "types: {e: {seq: [{id: v, type: u1}]}} =>")
        .replace("G =>", "types: {g: {seq: []}} =>")
        .replace("MOST", "a file is made with 268435456 of them at most")
        .replace("FAR", &u64::MAX.to_string())
        .replace("HALF", &i64::MAX.to_string())
}

/// Why a file is not written when the steps that it has ran out.
const NOT: &str = "what is said of it cannot be worked out: more work than there is for this file";

/// What is told of a file whose list `a` has so many elements, which are all
/// the same: without them, and without which of them is named where the
/// steps ran out, which is after the first and before the last.
fn of_some(told: &str, count: usize) -> String {
    let told = told.strip_prefix(&"07".repeat(count)).unwrap_or(told);
    let named = told
        .strip_prefix("a[")
        .and_then(|rest| rest.split_once(']'));
    match named {
        Some((nth, rest)) if rest.ends_with(NOT) && count > 8 => {
            let nth: usize = nth.parse().unwrap();
            assert!(0 < nth && nth < count - 1, "{told}");
            format!("a[_]{rest}")
        }
        _ => told.to_string(),
    }
}

/// A description of which each element of `a` takes as many steps as `long`,
/// and a file of it with `count` of them. `said` is what says the size of
/// each, with the text or the numbers that are that long, and the same in
/// `beside`, which is the other fields of an element.
fn costly(count: usize, long: usize, said: &str, beside: &str) -> (String, Vec<u8>) {
    let fields = format!("{{id: v, size: '{said}'}}{beside}");
    costly_of(count, long, &fields, "", "")
}

/// The same, of elements that have these fields, in a type that has `more`
/// besides its sequence, and in a file that has `first` before them.
fn costly_of(
    count: usize,
    long: usize,
    fields: &str,
    more: &str,
    first: &str,
) -> (String, Vec<u8>) {
    let filled = |with: &str| {
        let with = with.replace("{text}", &"a".repeat(long));
        with.replace("{ones}", &vec!["1"; long].join(", "))
            .replace("{long}", &long.to_string())
    };
    let part = format!(
        "seq: [{}{{id: a, type: e, repeat: expr, repeat-expr: {count}}}, {{id: n, type: u1}}, \
         {{id: t, size: n}}, {{id: k, type: u1}}, \
         {{id: w, size: k, type: {{switch-on: k, cases: {{_: u2}}}}}}, \
         {{id: c, type: u1, -relation: {{value: n}}}}, {{id: r, size-eos: true}}], \
         types: {{e: {{seq: [{}]{}}}}}",
        filled(first),
        filled(fields),
        filled(more)
    );
    let mut input = vec![7; count];
    input.extend([2, 0x61, 0x62, 5, 0, 1, 2, 0xff]);
    (part, input)
}

/// What a description says of each field is worked out in the steps that a
/// file has, and a file is held to all of it: when they run out, it is not
/// written, and the field at which they did is named. Nothing is then left
/// out of what follows from a change, nor of what is told.
#[tag(slow)]
#[test]
fn a_file_is_not_written_when_the_steps_run_out_before_all_that_is_said_of_it() {
    // A text that is written in an expression takes a step for each of its
    // bytes, and a list one for each of its numbers. What is made ready of a
    // description says in few steps that the sizes of the second are so, and
    // nothing of the first: the evaluator is asked.
    const TEXT: &str = "\"{text}\".length - {long} + 1";
    const LIST: &str = "[{ones}][0]";
    let kinds = |which: &str| match which {
        "few" => costly(4, 8, TEXT, ""),
        "texts" => costly(1200, 5000, TEXT, ""),
        "lists" => costly(1200, 5000, LIST, ""),
        // A condition, and what a field that is not there would be.
        "conditions" => costly(
            1200,
            5000,
            "1",
            ", {id: x, size: 0, if: '\"{text}\".length > 0'}",
        ),
        "absent" => costly(
            1200,
            5000,
            "1",
            ", {id: x, if: '\"a\" == \"b\"', type: {switch-on: '\"{text}\".length', cases: {{long}: u1}}}",
        ),
        // A count, a position, and what ends a list.
        "counts" => costly(
            1200,
            5000,
            "1",
            ", {id: l, type: u1, repeat: expr, repeat-expr: '\"{text}\".length - {long}'}",
        ),
        "positions" => costly_of(
            1200,
            5000,
            "{id: v, size: 1}",
            ", instances: {p: {pos: '\"{text}\".length - {long}', type: u1}}",
            "",
        ),
        "ends" => costly_of(
            1200,
            5000,
            "{id: v, type: u1, repeat: until, repeat-until: '_ == \"{text}\".length - {long} + 7'}",
            "",
            "",
        ),
        // A field of the file itself that is not there.
        "first" => costly_of(
            4,
            4_300_000,
            "{id: v, size: 1}",
            "",
            "{id: x, type: u1, if: '\"{text}\".length == 0'}, ",
        ),
        _ => panic!("{which}"),
    };
    let lines = format!(
        "
        ## What follows from a change, and what is told of the file.
        few => t: 616263 => 0361626305000103ff n c | w: its size is said to be 5, and is 2
        few => r: 01 => 0261620500010201 | w: its size is said to be 5, and is 2
        few => a[0].v: 0809 => a[0].v would take 2 bytes, and its size is 1: no field of the file says it
        few => {{n: 2, t: '6162', k: 5, w: 1, c: 2, r: 'ff'}} => 02616205000102ff
        few => {{t: '6162', k: 5, w: 1, r: 'ff'}} => 02616205000102ff
        ## Not when what is said of the file as it is cannot all be worked out,
        ## were it of another, which is longer and has more steps.
        texts => r: 01 => a[_].v: {NOT}
        texts => t: 616263 => a[_].v: {NOT}
        texts => r: LONG => a[_].v: {NOT}
        texts => {{n: 2, t: '6162', k: 5, w: 1, c: 2, r: 'ff'}} => a[_].v: {NOT}
        texts => {{n: 2, t: '6162', k: 5, w: 1, r: 'ff'}} => a[_].v: {NOT}
        conditions => r: 01 => a[_].x: {NOT}
        absent => r: 01 => a[_].x: {NOT}
        ## What is found to be so in few steps is so.
        lists => r: 01 => 0261620500010201 | w: its size is said to be 5, and is 2
        lists => {{n: 2, t: '6162', k: 5, w: 1, c: 2, r: 'ff'}} => 02616205000102ff
        ## What follows from a change, and what says a number that is not
        ## given, go by all that is said.
        lists => t: 616263 => a[_].v: {NOT}
        lists => {{t: '6162', k: 5, w: 1, c: 2, r: 'ff'}} => a[_].v: {NOT}
        lists => {{n: 2, t: '6162', k: 5, w: 1, r: 'ff'}} => a[_].v: {NOT}
        ## A count, a position, the end of a list, and a field of the file
        ## itself that is not there.
        counts => r: 01 => a[_].l: {NOT}
        positions => r: 01 => a[_].p: {NOT}
        ends => r: 01 => a[_].v[0]: {NOT}
        first => r: 01 => x: {NOT}
        ## An element that goes, and one that comes.
        few => -a[0] => a would have 3 elements, and its number of elements is 4: no field of the file says it
        texts => -a[0] => a[_].v: {NOT}
        texts => +a[0] {{v: '07'}} => a[_].v: {NOT}
        "
    );
    table(&lines, |cells| {
        let [which, given] = cells else {
            panic!("so many cells: {cells:?}");
        };
        let (part, input) = kinds(which);
        let count = input.len() - 8;
        let told = by_each(&part, |parser| match given.strip_prefix('{') {
            Some(others) => {
                let all = vec!["{v: '07'}"; count].join(", ");
                made(parser, &format!("{{a: [{all}], {others}"))
            }
            None if given.starts_with(['-', '+']) => swapped(parser, &input, given),
            None => written(parser, &input, &given.replace("LONG", &"00".repeat(6000))),
        });
        of_some(&told, count)
    });
}

/// A description in which what says the size of `z` is worked out in as many
/// steps as `long`, and is turned round in so many times as many: each of
/// its `levels` works out again what the one below is.
fn deep(long: usize, levels: usize) -> (String, Vec<u8>) {
    let part = format!(
        "seq: [{{id: n, type: u1}}, {{id: z, size: '\"{}\".length - {long} + n{}'}}, \
         {{id: r, size-eos: true}}]",
        "a".repeat(long),
        " + 0".repeat(levels)
    );
    (part, vec![2, 0x61, 0x62, 0xff])
}

/// The steps that a file has are also those of what follows from a change,
/// of what is told of it, of its relations and of the keys of what is
/// encoded in it: when they run out there, the file is not written either,
/// and not for another reason.
#[tag(slow)]
#[test]
fn a_file_is_not_written_when_the_steps_run_out_after_its_rules() {
    const TEXT: &str = "\"{text}\".length - {long}";
    let kinds = |which: &str| match which {
        "shallow" => deep(8, 40),
        "turned" => deep(150_000, 40),
        "related" => costly_of(
            1200,
            5000,
            &format!("{{id: v, type: u1, -relation: {{value: '{TEXT} + 7'}}}}"),
            "",
            "",
        ),
        "keys" => costly_of(
            1200,
            5000,
            &format!("{{id: v, size: 1, process: xor({TEXT} + 1)}}"),
            "",
            "",
        ),
        "few keys" => costly_of(
            4,
            8,
            &format!("{{id: v, size: 1, process: xor({TEXT} + 1)}}"),
            "",
            "",
        ),
        // What chooses the codec of a layer: with none, the bytes are read as
        // they are.
        "codecs" | "few codecs" => {
            let (count, long) = if which == "codecs" {
                (1200, 5000)
            } else {
                (4, 8)
            };
            let chosen = format!("{{switch-on: '{TEXT}', cases: {{0: none, _: hex}}}}");
            let field = format!("{{id: v, size: 1, -layers: [{chosen}]}}");
            costly_of(count, long, &field, "", "")
        }
        // Whether an instance joins the bytes of each element.
        "joins" | "few joins" => {
            let (count, long) = if which == "joins" {
                (1200, 5000)
            } else {
                (4, 8)
            };
            let (part, input) = costly_of(count, long, "{id: v, size: 1}", "", "");
            let is_one = TEXT
                .replace("{text}", &"a".repeat(long))
                .replace("{long}", &long.to_string());
            let all = format!("all: {{-join: {{of: a, each: _.v, if: '{is_one} == 0'}}}}");
            (format!("{part}, instances: {{{all}}}"), input)
        }
        // Structures that hold nothing and of which nothing is said: what
        // they are takes steps, which who writes a field does not ask for.
        "bare" | "few bare" => {
            let (count, long) = if which == "bare" {
                (1200, 5000)
            } else {
                (4, 8)
            };
            costly_of(
                count,
                long,
                "{id: u, type: u1}, {id: v, type: {switch-on: '\"{text}\".length', cases: {0: g, _: h}}}",
                ", types: {g: {seq: []}, h: {seq: []}}",
                "",
            )
        }
        // One that lacks a field, by itself more than a file has steps.
        "alone" | "few alone" => {
            let long = if which == "alone" { 4_300_000 } else { 8 };
            let part = format!(
                "seq: [{{id: n, type: u1}}, \
                 {{id: x, type: {{switch-on: '\"{}\".length', cases: {{0: g, _: h}}}}}}, \
                 {{id: r, size-eos: true}}], \
                 types: {{g: {{seq: []}}, h: {{seq: [{{id: y, type: u1, if: _root.n == 77}}]}}}}",
                "a".repeat(long)
            );
            (part, vec![2, 0xff])
        }
        // Structures that hold nothing and whose type is chosen: two are
        // within the steps of a file, and no more are.
        "two bare" | "four bare" => {
            let count = if which == "two bare" { 2 } else { 4 };
            let part = format!(
                "seq: [{{id: n, type: u1}}, {{id: a, type: e, repeat: expr, repeat-expr: n}}], \
                 types: {{e: {{seq: [{{id: u, type: u1}}, \
                 {{id: v, type: {{switch-on: '\"{}\".length', cases: {{0: g, _: h}}}}}}], \
                 types: {{g: {{seq: []}}, h: {{seq: []}}}}}}}}",
                "a".repeat(1_500_000)
            );
            (part, [count].into_iter().chain(1..=count).collect())
        }
        // Two relations are within the steps of a file, and three are not.
        // The last one does not hold.
        "two" | "three" => {
            let long = 1_500_000;
            let part = format!(
                "seq: [{{id: n, type: u1}}, {{id: a, type: e, repeat: expr, repeat-expr: n}}], \
                 types: {{e: {{seq: [{{id: v, type: u1, \
                 -relation: {{value: '\"{}\".length - {long} + 1'}}}}]}}}}",
                "a".repeat(long)
            );
            let input = if which == "two" {
                vec![2, 1, 9]
            } else {
                vec![3, 1, 1, 9]
            };
            (part, input)
        }
        // A list in what a key encodes.
        "within" | "few within" => {
            let (count, long) = if which == "within" {
                (1200, 5000)
            } else {
                (4, 8)
            };
            costly_of(
                count,
                long,
                &format!("{{id: v, size: 1, type: g, process: xor({TEXT} + 1)}}"),
                ", types: {g: {seq: [{id: q, type: u1, repeat: eos}]}}",
                "",
            )
        }
        _ => panic!("{which}"),
    };
    let lines = "
        shallow => z: 616263 => 03616263ff n
        shallow => r: 01 => 02616201
        shallow => {z: '616263', r: 'ff'} => 03616263ff
        shallow => {z: '', r: 'ff'} => 00ff
        ## What follows from a change goes by how what is said is turned round,
        ## and so does what says a number that is not given.
        turned => z: 616263 => z: NOT
        turned => {z: '616263', r: 'ff'} => z: NOT
        turned => {z: '', r: 'ff'} => z: NOT
        ## Nothing is turned round where what is said is so and all is given.
        turned => r: 01 => 02616201
        turned => {n: 2, z: '6162', r: 'ff'} => 026162ff
        ## What a relation asks for.
        related => r: 01 => a[_].v: NOT
        related => a[0].v: 8 => a[_].v: NOT
        ## The key of what is encoded, whatever changes: the file is laid
        ## out again with all of them.
        few keys => a[3].v: 09 => 0707070802616205000102ff | w: its size is said to be 5, and is 2
        keys => r: 01 => a[_].v: NOT
        keys => a[0].v: 09 => a[_].v: NOT
        keys => a[1199].v: 09 => a[_].v: NOT
        keys => -a[0] => a[_].v: NOT
        keys => -a[1199] => a[_].v: NOT
        ## So is the codec of a layer, and what an instance joins.
        few codecs => a[3].v: 09 => 0707070902616205000102ff | w: its size is said to be 5, and is 2
        codecs => r: 01 => a[_].v: NOT
        codecs => a[0].v: 09 => a[_].v: NOT
        codecs => a[1199].v: 09 => a[_].v: NOT
        codecs => -a[1199] => a[_].v: NOT
        few joins => all: 07070708 => 0707070802616205000102ff a[3].v | w: its size is said to be 5, and is 2
        joins => r: 01 => all: NOT
        joins => a[0].v: 09 => all: NOT
        joins => -a[1199] => all: NOT
        ## And where an element goes from what a key encodes.
        few within => a[3].v.q[0]: 9 => 0707070802616205000102ff | w: its size is said to be 5, and is 2
        few within => -a[3].v.q[0] => a[3].v would take 0 bytes, and its size is 1: no field of the file says it
        within => -a[0].v.q[0] => a[_].v: NOT
        within => -a[1199].v.q[0] => a[_].v: NOT
        ## A structure whose type is not worked out lacks what it lacks all
        ## the same.
        few alone => r: 01 => 0201
        few alone => n: 77 => x.y is not there, and its condition holds: (_root.n == 77), where _root.n is 77
        few alone => +x.y 9 => 4d09ff
        alone => r: 01 => x: NOT
        alone => n: 77 => x: NOT
        alone => +x.y 9 => x: NOT
        ## A field that comes or goes is looked for among all the structures
        ## of the file, each known for what it is.
        few bare => +a[3].v.x 9 => a[3].v.x: the description has no such field
        few bare => -a[3] => a would have 3 elements, and its number of elements is 4: no field of the file says it
        bare => r: 01 => 0261620500010201 | w: its size is said to be 5, and is 2
        bare => +a[1199].v.x 9 => a[_].v: NOT
        bare => -a[1199] => a[_].v: NOT
        ## The one that is named is the first that no step was left for, and
        ## not the one that goes, whether that is before it or after.
        two bare => -a[0] => 0102
        four bare => -a[0] => a[2].v: NOT
        four bare => -a[3] => a[2].v: NOT
        four bare => +a[1].v.x 9 => a[2].v: NOT
        ## A relation that did not hold is left as it is, where it is known
        ## that it did not.
        two => -a[0] => 0109
        two => a[0].v: 2 => a[0].v is given 2, and 1 follows from the rest
        three => -a[0] => a[2].v: NOT
        three => a[0].v: 2 => a[2].v: NOT
        ";
    table(&lines.replace("NOT", NOT), |cells| {
        let [which, given] = cells else {
            panic!("so many cells: {cells:?}");
        };
        let (part, input) = kinds(which);
        let told = by_each(&part, |parser| match &given[..1] {
            "{" => made(parser, given),
            "-" | "+" => swapped(parser, &input, given),
            _ => written(parser, &input, given),
        });
        of_some(&told, input.len().saturating_sub(8))
    });
}

/// Steps may run out before anything that is said of a field is asked for:
/// which structure of another description stands there is asked when a
/// relation is found in it. The file is then refused with no field named: it
/// is told of the file. A file has steps for each of its bytes: this one has
/// enough, and none when it is shorter.
#[tag(slow)]
#[test]
fn a_file_is_not_written_when_the_steps_run_out_for_none_of_its_fields() {
    let made_of = |long: usize| {
        let source = format!(
            "{{meta: {{id: t, imports: [o]}}, seq: [{{id: x, \
             type: {{switch-on: '\"{}\".length', cases: {{0: o, _: 'o::h'}}}}}}, \
             {{id: r, size-eos: true}}]}}",
            "a".repeat(long)
        );
        let other = "{meta: {id: o}, seq: [{id: v, type: u1}], types: {h: {seq: [\
             {id: v, type: u1}, {id: c, type: u1, -relation: {checksum: sum, field: v}}]}}}";
        libraries(&[&source, other], &[&[1], &[]])
    };
    let of_file = NOT.replace("of it cannot be", "of the file cannot all be");
    let of_field = format!("x.c: {NOT}");
    let short = [7, 7, 0xff];
    let mut long = short.to_vec();
    long.resize(1000, 0xff);
    for (steps, expected) in [
        (8, ["070701"; 3]),
        (4_300_000, ["070701", &of_file, &of_field]),
    ] {
        let library = made_of(steps);
        for engine in Engine::ALL {
            let parser = Parser::new(&library, engine).unwrap();
            let same = written(&parser, &long, &format!("r: 01{}", "ff".repeat(997)));
            let told = [
                same.replace(&"ff".repeat(997), ""),
                written(&parser, &long, "r: 01"),
                written(&parser, &short, "r: 01"),
            ];
            assert_eq!(told, expected, "{engine:?}");
        }
    }
}

/// The size of a field under layers is that of its bytes in the file, whatever
/// they decode to and whatever is read there: what is made ready of a
/// description finds what is not so as the evaluator does, in a file with
/// each of its bytes another. Each line is a description, a file, and in how
/// many of those something more is not so than in the file as it is read,
/// then how much is not so in that one.
#[test]
fn what_is_said_of_a_field_under_layers_is_of_its_bytes_in_the_file() {
    let around = |a: &str, types: &str| {
        format!("seq: [{{id: n, type: u1}}, {{id: a, {a}}}, {{id: z, size-eos: true}}]{types}")
    };
    let inside =
        ", types: {e: {seq: [{id: v, size: _io.size - _root.n}, {id: w, size-eos: true}]}}";
    let joined = |all: &str, types: &str| {
        format!(
            "seq: [{{id: n, type: u1}}, {{id: parts, type: part, repeat: expr, repeat-expr: 2}}], \
             instances: {{all: {{-join: {{of: parts, each: _.data}}, {all}}}}}, \
             types: {{part: {{seq: [{{id: len, type: u1}}, {{id: data, size: len}}]}}{types}}}"
        )
    };
    let lines = format!(
        "
        ## Two bytes that four digits say: `n: 2` is not so.
        {} => 04 '6162' 'zz' => 9 of 69
        {} => 08 '36313632' 'zz' => 9 of 109
        ## So it is of a string, of a number and of a structure.
        {} => 04 '6162' 'zz' => 9 of 69
        {} => 04 '6162' 'zz' => 9 of 69
        {} => 04 '6162' 'zz' => 9 of 69
        ## What is read in what comes out has all of it: no padding is cut.
        ## The size that is said is not that of the bytes without it.
        {} => 01 '6120' '  ' 'zz' => 9 of 89, and 1 in the file as it is read
        ## What a `process` decodes is so already.
        {} => 02 6061 'zz' => 9 of 49
        ## With one before the layers, the size is of the bytes in the file,
        ## which are not as many as what they decode to.
        {} => 0f 7801 01 0400 fbff '6162' 020d00d0 'zz' => 10 of 174
        ## Each element of a list, an instance that stands at a position, and
        ## a structure whose bytes a terminator ends.
        {} => 04 '6162' '6364' 'zz' => 9 of 109
        {} => 04 '6162' 'zz' => 9 of 69
        {} => 01 '616263' '.' 'zz' => 9 of 99
        ## What is joined is a stream too, with no size of its own: of the
        ## number and of the size of each part.
        {} => 01 01 'a' 02 'bc' => 27 of 57
        ",
        around("size: n, -layers: [hex]", ""),
        around("size: n, -layers: [hex, hex]", ""),
        around("size: n, type: str, -layers: [hex]", ""),
        around("size: n, type: u2, -layers: [hex]", ""),
        around(
            "size: n, type: e, -layers: [hex]",
            ", types: {e: {seq: [{id: v, size: _io.size}]}}"
        ),
        around("size: 6, pad-right: 0x20, type: e, -layers: [hex]", inside),
        around("size: n, process: xor(1)", ""),
        around("size: n, process: zlib, -layers: [hex]", ""),
        around("size: n, -layers: [hex], repeat: expr, repeat-expr: 2", ""),
        "seq: [{id: n, type: u1}, {id: z, size-eos: true}], \
         instances: {a: {pos: 1, size: n, -layers: [hex]}}",
        around("terminator: 0x2e, type: e, -layers: [hex]", inside),
        joined(
            "type: e",
            ", e: {seq: [{id: v, size: _io.size - _root.n}, {id: w, size-eos: true}]}"
        ),
    );
    table(&lines, |cells| {
        let [part, input] = cells else {
            panic!("so many cells: {cells:?}");
        };
        let input = bytes(input);
        let library = library(&source(part));
        let parser = Parser::new(&library, Engine::Reference).unwrap();
        let parsed = parser.fields(&input).unwrap().expect("a file of these");
        let writer = Writer::new(&library, parser.lowered(), Vec::new());
        let other = writer.clone().by_evaluator();
        let as_read = writer.not_so(&input, &parsed);
        assert_eq!(as_read, other.not_so(&input, &parsed), "{part}");
        let (mut files, mut wrong) = (0, 0);
        for at in 0..input.len() {
            for byte in (0..=9).filter(|byte| *byte != input[at]) {
                let mut bytes = input.clone();
                bytes[at] = byte;
                let found = writer.not_so(&bytes, &parsed);
                assert_eq!(found, other.not_so(&bytes, &parsed), "{part}: {bytes:02x?}");
                files += 1;
                wrong += usize::from(found != as_read);
            }
        }
        match as_read.len() {
            0 => format!("{wrong} of {files}"),
            already => format!("{wrong} of {files}, and {already} in the file as it is read"),
        }
    });
}

/// So a number that says such a size is held to it when it changes, were it
/// to become the size of what the bytes decode to.
#[test]
fn a_size_under_layers_is_held_when_the_number_that_says_it_changes() {
    holds(
        "
        seq: [{id: n, type: u1}, {id: a, size: n, -layers: [hex]}, {id: z, size-eos: true}] => 04 '6162' 'zz' => n: 2 => n is asked to be 4 by the size of a, and to be something else
        => 04 '6162' 'zz' => n: 3 => n is asked to be 4 by the size of a, and to be something else
        => 04 '6162' 'zz' => z: 79 => 043631363279
        seq: [{id: n, type: u1}, {id: a, size: n, type: str, -layers: [hex]}, {id: z, size-eos: true}] => 04 '6162' 'zz' => n: 2 => n is asked to be 4 by the size of a, and to be something else
        seq: [{id: n, type: u1}, {id: a, size: n, -layers: [hex, hex]}, {id: z, size-eos: true}] => 08 '36313632' 'zz' => n: 2 => n is asked to be 8 by the size of a, and to be something else
        => 08 '36313632' 'zz' => n: 4 => n is asked to be 8 by the size of a, and to be something else
        ## So it is of an instance that stands at a position, and of each
        ## element of a list.
        seq: [{id: n, type: u1}, {id: z, size-eos: true}], instances: {a: {pos: 1, size: n, -layers: [hex]}} => 04 '6162' 'zz' => n: 2 => n is asked to be 4 by the size of a, and to be something else
        seq: [{id: n, type: u1}, {id: a, size: n, -layers: [hex], repeat: expr, repeat-expr: 2}, {id: z, size-eos: true}] => 04 '6162' '6364' 'zz' => n: 2 => n is asked to be 4 by the size of a[0], and to be something else
        => 04 '6162' '6364' 'zz' => z: 79 => 04363136323633363479
        ",
    );
}
