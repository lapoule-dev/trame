//! What a description says that its fields have to be: what is told of a
//! file where they are not.

use trame_cli::{Engine, Parser};
use trame_codec::{Codec, Settings, encode};
use trame_testing::command::{self, directory};
use trame_testing::engines::{parser, parsers};
use trame_testing::lowering::library;
use trame_testing::tables::{bytes, table};

/// The relations that do not hold in a file, the same by every engine.
fn unheld(part: &str, input: &[u8]) -> String {
    let source = format!("{{meta: {{id: t, endian: be, encoding: ASCII}}, {part}}}");
    let [first, others @ ..] = parsers(&source).map(|parser| {
        let parsed = parser.fields(input).unwrap().expect("a match");
        let unheld = parser.unheld(input, &parsed).unwrap();
        let unheld: Vec<String> = unheld.iter().map(ToString::to_string).collect();
        unheld.join(" | ")
    });
    assert!(others.iter().all(|other| *other == first), "{others:?}");
    match first.is_empty() {
        true => "holds".into(),
        false => first,
    }
}

/// Holds what is told: each line is a description without its `meta`, as
/// the inside of one map, the bytes, and what [`unheld`] says.
#[track_caller]
fn tells(lines: &str) {
    table(lines, |cells| match cells {
        [part, input] => unheld(part, &bytes(input)),
        _ => panic!("so many cells: {cells:?}"),
    });
}

#[test]
fn what_is_measured_is_what_a_reader_would_measure() {
    tells(
        "
        ## A length: of a field, of several, to the end, without what ends a text or fills it.
        seq: [{id: n, type: u1, -relation: {len: a}}, {id: a, size: 2}] => 02 0102 => holds
        => 03 0102 => n is 3, and should be 2
        seq: [{id: n, type: u1, -relation: {len: {first: n, last: b}}}, {id: a, type: u2}, {id: b, size-eos: true}] => 05 0102 'ab' => holds
        => 05 0102 'a' => n is 5, and should be 4
        seq: [{id: n, type: u1, -relation: {len: a}}, {id: a, type: strz}, {id: b, type: u1}] => 03 'ab' 00 07 => holds
        seq: [{id: n, type: u1, -relation: {len: a}}, {id: a, size: 4, type: a}], types: {a: {seq: [{id: b, type: u1}]}} => 04 01000000 => holds
        seq: [{id: n, type: u1, -relation: {len: _io}}, {id: a, size-eos: true}] => 03 0102 => holds
        seq: [{id: n, type: u1, -relation: {len: {first: a, last: _io}}}, {id: a, type: u1}] => 03 010203 => holds
        ## Of a list, and of one of its elements.
        seq: [{id: n, type: u1, -relation: {len: a}}, {id: a, type: u2, repeat: eos}] => 04 00010002 => holds
        seq: [{id: n, type: u1, -relation: {len: 'a[1]'}}, {id: a, type: strz, repeat: eos}] => 02 'abc' 00 'a' 00 => holds
        => 02 'abc' 00 => n: what it should be cannot be worked out: index 1 out of range for length 1
        ## A count, and a place in the stream of what stands there.
        seq: [{id: n, type: u1, -relation: {count: a}}, {id: a, type: u2, repeat: eos}] => 02 0001 0002 => holds
        => 02 0001 => n is 2, and should be 1
        seq: [{id: n, type: u1, -relation: {offset: b}}, {id: a, type: strz}, {id: b, type: u1}] => 04 'ab' 00 07 => holds
        seq: [{id: a, type: strz}, {id: s, size-eos: true, type: s}], types: {s: {seq: [{id: n, type: u1, -relation: {offset: b}}, {id: b, type: u1}]}}
          => 'ab' 00 01 07 => holds
        seq: [{id: n, type: u1, -relation: {offset: a}}], instances: {a: {pos: 2, type: u1}} => 02 00 07 => holds
        ",
    );
}

#[test]
fn a_checksum_goes_over_the_bytes_of_its_region() {
    tells(
        "
        seq: [{id: a, size: 9}, {id: c, type: u4, -relation: {checksum: crc32, field: a}}] => '123456789' cbf43926 => holds
        => '123456780' cbf43926 => c is 0xcbf43926, and should be 0xb2288182
        => '123456780' 0bf43926 => c is 0x0bf43926, and should be 0xb2288182
        ## Of the bytes as they stand, of a number of one byte, with arithmetic, as bytes.
        seq: [{id: a, type: u2}, {id: b, type: u1}, {id: c, type: u1, -relation: {checksum: sum, first: a, last: b, value: '_[0] & 0xff'}}]
          => 01ff 02 02 => holds
        seq: [{id: a, size: 3}, {id: c, size: 16, -relation: {checksum: md5, field: a}}] => 'abc' 900150983cd24fb0d6963f7d28e17f72 => holds
        => 'abd' 900150983cd24fb0d6963f7d28e17f72 =>
            c is 900150983cd24fb0d6963f7d28e17f72, and should be 4911e516e5aa21d327512e0c8b197616
        ## Over itself, as if it were other bytes, or not there.
        seq: [{id: a, type: u1}, {id: c, type: u2, -relation: {checksum: internet, first: a, last: b, self: 0}}, {id: b, type: u1}] => 01 fdfb 02 =>
            c is 0xfdfb, and should be 0xfefd
        => 01 fefd 02 => holds
        seq: [{id: a, type: u1}, {id: c, type: u1, -relation: {checksum: sum, first: a, last: b, self: 0x20}}, {id: b, type: u1}] => 01 23 02 => holds
        seq: [{id: a, type: u1}, {id: c, type: u1, -relation: {checksum: sum, first: a, last: b, self: skipped}}, {id: b, type: u1}] => 01 03 02 => holds
        ## In digits, whatever is around them.
        seq: [{id: a, type: u1}, {id: c, type: str, size: 5, -relation: {checksum: sum, field: a, base: 8}}] => ff '0377 ' => holds
        => ff ' 377' 00 => holds
        => ff '0376 ' => c is \"0376 \", and should be \"0377 \"
        => ff '0389 ' => c is \"0389 \", and should be \"0377 \"
        => ff '     ' => c is \"     \", and should be \"377  \"
        ## Over what is decoded: the length, and a checksum.
        seq: [{id: c, type: u4, -relation: {checksum: crc32, field: a, decoded: hex}}, {id: n, type: u1, -relation: {len: {field: a, decoded: hex}}}, {id: a, size-eos: true}]
          => cbf43926 09 '313233343536373839' => holds
        => cbf43926 09 '3132' => c is 0xcbf43926, and should be 0x4f5344cd | n is 9, and should be 2
        => cbf43926 09 '31zz' =>
            c: what it should be cannot be worked out: invalid bytes that do not decode: a byte that is not a digit, at byte 2
            | n: what it should be cannot be worked out: invalid bytes that do not decode: a byte that is not a digit, at byte 2
        ## A block of Snappy, and one of LZ4.
        seq: [{id: n, type: u1, -relation: {len: {field: a, decoded: snappy}}}, {id: a, size-eos: true}] => 04 040c 'warp' => holds
        => 05 040c 'warp' => n is 5, and should be 4
        seq: [{id: n, type: u1, -relation: {len: {field: a, decoded: lz4-block}}}, {id: a, size-eos: true}] => 04 40 'warp' => holds
        => 05 40 'warp' => n is 5, and should be 4
        ## Over bytes that were decoded.
        seq: [{id: a, size: 2, process: xor(0xff), type: a}], types: {a: {seq: [{id: b, type: u1}, {id: c, type: u1, -relation: {checksum: sum, field: b}}]}}
          => fefe => holds
        => fefd => a.c is 0x02, and should be 0x01
        ",
    );
}

#[test]
fn a_relation_is_told_of_each_field_that_it_is_stated_of() {
    tells(
        "
        ## Of each element, by its place, and by that of what holds it.
        seq: [{id: a, type: u1, repeat: expr, repeat-expr: 2, -relation: {value: 'b[_index]'}}, {id: b, type: u1, repeat: expr, repeat-expr: 2}]
          => 0102 0102 => holds
        => 0102 0103 => a[1] is 2, and should be 3
        seq: [{id: a, type: a, repeat: eos}], types: {a: {seq: [{id: b, type: u1, -relation: {len: c}}, {id: c, type: strz}]}}
          => 02 'a' 00 02 'ab' 00 => a[1].b is 2, and should be 3
        seq: [{id: b, size: 2, repeat: expr, repeat-expr: 2}, {id: a, type: a, repeat: eos}], types: {a: {seq: [{id: c, type: u1, -relation: {checksum: sum, field: '_root.b[_index]'}}]}}
          => 0102 0304 03 07 => holds
        => 0102 0304 04 08 => a[0].c is 0x04, and should be 0x03 | a[1].c is 0x08, and should be 0x07
        ## Of all the elements of a list, from inside one of them.
        seq: [{id: a, type: a, repeat: eos}], types: {a: {seq: [{id: b, type: u1, -relation: {value: _parent.a.size}}, {id: c, type: u1, -relation: {count: _parent.a}}]}}
          => 0202 0202 => holds
        ## Where its condition holds, which may name the field.
        seq: [{id: n, type: u1, -relation: {len: a, if: n != 0}}, {id: a, size-eos: true}] => 00 0102 => holds
        => 01 0102 => n is 1, and should be 2
        ## Where the field is there, and what it is of.
        seq: [{id: n, type: u1}, {id: c, type: u1, if: n != 0, -relation: {len: a}}, {id: a, type: strz, if: n != 1}] => 00 'ab' 00 => holds
        => 01 03 => c: what it should be cannot be worked out: invalid `a`, which was not read
        ## Only what the value asks for is measured.
        seq: [{id: n, type: u1}, {id: c, type: u1, -relation: {of: [{len: a}, {len: b}], value: 'n == 0 ? _[0] : _[1]'}}, {id: a, type: u1, if: n == 0}, {id: b, type: u2, if: n != 0}]
          => 00 01 07 => holds
        => 01 02 0007 => holds
        => 01 01 0007 => c is 1, and should be 2
        ## Of an instance, of bits, of a number that a choice takes, of what a parameter says.
        seq: [{id: a, type: u1}], instances: {n: {pos: 1, type: u1, -relation: {value: a + k}}, k: {value: a * 2}} => 01 03 => holds
        => 01 04 => n is 4, and should be 3
        seq: [{id: n, type: b4, -relation: {count: a}}, {id: m, type: b4}, {id: a, type: u1, repeat: expr, repeat-expr: 2}] => 20 0102 => holds
        => 10 0102 => n is 1, and should be 2
        seq: [{id: k, type: u1}, {id: n, type: {switch-on: k, cases: {1: u1, 2: u2}}, -relation: {len: _io}}] => 01 02 => holds
        => 02 0002 => n is 2, and should be 3
        seq: [{id: a, size: 2}, {id: b, type: p(3)}], types: {p: {params: [{id: k, type: u1}], seq: [{id: n, type: u1, -relation: {value: k}}]}} => 0000 03 => holds
        ",
    );
}

/// Each byte that is measured is a step of what a file may take, and what is
/// decoded has the bound of a run: past either, that is told.
#[test]
fn what_is_measured_has_a_bound() {
    // Each byte says the sum of the whole file, or almost: `n * n` steps.
    let sums = "meta: {id: t}
seq: [{id: a, type: u1, repeat: eos, -relation: {checksum: sum, first: _io, last: _io, self: 0, value: '_[0] & 0xff'}}]";
    let told = |source: &str, input: &[u8]| {
        let parser = parser(source, Engine::Compiled);
        let parsed = parser.fields(input).unwrap().unwrap();
        let unheld = parser.unheld(input, &parsed).unwrap();
        unheld.last().map(ToString::to_string)
    };
    assert_eq!(told(sums, &[0; 1000]), None);
    let last = told(sums, &[0; 4000]).unwrap();
    assert!(
        last.ends_with("more work than there is for this file"),
        "{last}"
    );

    let long = "{meta: {id: t}, seq: [{id: n, type: u4le, -relation: {len: {field: a, decoded: deflate}}}, {id: a, size-eos: true}]}";
    let packed = |long: usize| {
        let mut packed = Vec::new();
        encode(
            Codec::Deflate,
            &vec![0; long],
            &Settings::default(),
            &mut packed,
        )
        .unwrap();
        [&(long as u32).to_le_bytes()[..], &packed].concat()
    };
    assert_eq!(told(long, &packed(4_000_000)), None);
    let told = told(long, &packed(5_000_000)).unwrap();
    assert!(
        told.starts_with(
            "n: what it should be cannot be worked out: invalid bytes that do not decode"
        ),
        "{told}"
    );
}

/// One that is written in Rust, and so in no file, is looked at as another.
#[test]
fn a_relation_that_means_nothing_gives_no_parser() {
    let source = "{meta: {id: t}, seq: [{id: n, type: u1, -relation: {len: b}}]}";
    let refused = Parser::new(&library(source), Engine::Reference).err();
    let refused = refused.unwrap().to_string();
    assert!(
        refused.ends_with("t: /seq/0/-relation: `b` is no field here"),
        "{refused}"
    );
}

/// What does not hold is told beside the line of the file, which is what the
/// description says all the same. `parse` says nothing of it.
#[test]
fn check_tells_what_does_not_hold() {
    let source =
        "{meta: {id: t}, seq: [{id: n, type: u1, -relation: {len: a}}, {id: a, size-eos: true}]}";
    let files = [("t.ksy", source), ("good", "\u{2}ab"), ("bad", "\u{2}abc")];
    let dir = directory("relations", &files);
    let run = |command: &str| {
        command::run(
            env!("CARGO_BIN_EXE_trame"),
            &dir,
            &[command, "t.ksy", "good", "bad"],
        )
    };
    let lines = "good: ok, 3 of 3 bytes\nbad: ok, 4 of 4 bytes\n";
    let told = "trame: bad: does not hold: n is 2, and should be 3\n";
    assert_eq!(run("check"), (Some(0), lines.into(), told.into()));
    let (code, _, told) = run("parse");
    assert_eq!((code, &told[..]), (Some(0), ""));
}
