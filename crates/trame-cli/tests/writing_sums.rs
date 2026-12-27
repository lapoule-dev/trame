//! What a description says that its fields have to be, in a file that is
//! written: what follows a change, what is told and what is refused.

use trame_cli::{Engine, Parser};
use trame_testing::command::{self, directory};
use trame_testing::drawn::drawn;
use trame_testing::engines::{parser, parsers};
use trame_testing::tables::{bytes, table};

/// What a file becomes: its bytes and the fields that changed too, then the
/// relations that did not hold before, or why it is not written.
fn written(parser: &Parser, input: &[u8], changes: &str) -> String {
    let changes: Vec<(&str, &str)> = changes
        .split_terminator("; ")
        .map(|change| change.split_once(": ").expect(change))
        .collect();
    let written = match parser.write(input, &changes) {
        Ok(written) => written,
        Err(why) => return why.to_string(),
    };
    let mut told: String = (written.bytes.iter())
        .map(|byte| format!("{byte:02x}"))
        .collect();
    for field in &written.followed {
        told += &format!(" {}", parser.path_of(&written.fields, *field));
    }
    for one in &written.unheld {
        told += &format!(" | as before: {one}");
    }
    for one in &written.repaired {
        told += &format!(" | before: {one}");
    }
    for one in &written.not_so {
        told += &format!(" | {one}");
    }
    told
}

/// Holds what is written: each line is a description without its `meta`, as
/// the inside of one map, the bytes, the changes, and what [`written`] says
/// with every engine.
#[track_caller]
fn writes(lines: &str) {
    table(lines, |cells| {
        let [part, input, changes] = cells else {
            panic!("so many cells: {cells:?}");
        };
        let source = format!("{{meta: {{id: t, endian: be, encoding: ASCII}}, {part}}}");
        let input = bytes(input);
        let of_all = parsers(&source).map(|parser| {
            // With no change a file is what it was, whatever does not hold.
            let same = parser.write(&input, &[]).unwrap();
            assert_eq!(
                (&same.bytes, &same.repaired[..]),
                (&input, &[][..]),
                "{part}"
            );
            written(&parser, &input, changes)
        });
        let [first, others @ ..] = of_all;
        assert!(
            others.iter().all(|other| *other == first),
            "{part}: {others:?}"
        );
        first
    });
}

/// The size of a number, which no engine looks at.
#[test]
fn a_size_that_is_not_so_is_told() {
    writes(
        "
        seq: [{id: n, type: u1}, {id: a, size: n, type: {switch-on: n, cases: {_: u2}}}, {id: b, type: u1}] => 05 0001 02 => b: 3 => 05000103 | a: its size is said to be 5, and is 2
        => 02 0001 02 => n: 5 => 05000102 | a: its size is said to be 5, and is 2
        => 02 0001 02 => b: 5 => 02000105
        ",
    );
}

#[test]
fn a_relation_follows_a_change() {
    writes(
        "
        ## A checksum, and what is computed with one.
        seq: [{id: a, size: 2}, {id: c, type: u1, -relation: {checksum: sum, field: a}}] => 0102 03 => a: 0204 => 020406 c
        => 0102 03 => a: 0201 => 020103
        seq: [{id: a, size: 9}, {id: c, type: u4le, -relation: {checksum: crc32, field: a}}] => '123456780' 82 81 28 b2 => a: 313233343536373839 => 3132333435363738392639f4cb c
        seq: [{id: a, size: 2}, {id: c, type: u1, -relation: {checksum: sum, field: a, value: '-_[0] & 0xff'}}] => 0102 fd => a: 0204 => 0204fa c
        ## As bytes, and in digits, with what is around them.
        seq: [{id: a, type: str, size: 3}, {id: c, size: 16, -relation: {checksum: md5, field: a}}] => 'abd' 4911e516e5aa21d327512e0c8b197616 => a: abc => 616263900150983cd24fb0d6963f7d28e17f72 c
        seq: [{id: a, size: 1}, {id: c, type: str, size: 5, -relation: {checksum: sum, field: a, base: 8}}] => 01 '0001 ' => a: ff => ff3033373720 c
        => 01 '  1' 00 20 => a: ff => ff3337370020 c
        ## Over itself.
        seq: [{id: a, type: u1}, {id: c, type: u1, -relation: {checksum: sum, first: a, last: b, self: 0x20}}, {id: b, type: u1}] => 01 23 02 => b: 5 => 012605 c
        ## A length, a place, and what a value is.
        seq: [{id: n, type: u1, -relation: {len: a, value: '_[0] + 1'}}, {id: a, size-eos: true}] => 03 'ab' => a: 010203 => 04010203 n
        seq: [{id: n, type: u1, -relation: {offset: b}}, {id: a, type: strz}, {id: b, type: u1}] => 04 'ab' 00 07 => a: abc => 056162630007 n
        seq: [{id: n, type: u1, -relation: {value: a * 2}}, {id: a, type: u1}] => 04 02 => a: 3 => 0603 n
        ## One of a list, and those of a list that is one field.
        seq: [{id: a, type: a, repeat: eos}], types: {a: {seq: [{id: b, type: u1}, {id: c, type: u1, -relation: {checksum: sum, field: b}}]}} => 0101 0202 => a[1].b: 5 => 01010505 a[1].c
        seq: [{id: n, type: u2, repeat: expr, repeat-expr: 2, -relation: {value: 'b[_index] + 1'}}, {id: b, type: u2, repeat: expr, repeat-expr: 2}]
          => 0002 0003 0001 0002 => b[1]: 7 => 0002000800010007 n
        ## Only where it is stated.
        seq: [{id: a, type: u1}, {id: c, type: u1, -relation: {checksum: sum, field: a, if: c != 0}}] => 01 00 => a: 2 => 0200
        => 01 01 => a: 2 => 0202 c
        ",
    );
}

/// Sizes and lengths first, then the checksums, those that others are over
/// before these.
#[test]
fn what_is_over_a_checksum_follows_it() {
    writes(
        "
        seq: [{id: d, type: u1, -relation: {checksum: sum, first: n, last: c, value: '_[0] & 0xff'}}, {id: n, type: u1}, {id: a, size: n},
              {id: c, type: u1, -relation: {checksum: sum, first: n, last: a}}] => 0a 02 0102 05 => a: 010203 => 120301020309 d n c
        ## In what is decoded, then over what that is encoded as.
        seq: [{id: c, type: u1, -relation: {checksum: sum, field: a, value: '_[0] & 0xff'}}, {id: a, size: 2, process: xor(0xff), type: a}],
          types: {a: {seq: [{id: b, type: u1}, {id: c, type: u1, -relation: {checksum: sum, field: b}}]}} => fc fefe => a.b: 2 => fafdfd c a.c
        ## Over what bytes decode to.
        seq: [{id: n, type: u1, -relation: {len: {field: a, decoded: hex}}}, {id: c, type: u1, -relation: {checksum: sum, field: a, decoded: hex}}, {id: a, type: str, size-eos: true}]
          => 01 02 '02' => a: 0304 => 020730333034 n c
        ",
    );
}

/// What is given and does not agree with the rest is refused, with both.
#[test]
fn what_is_given_has_to_be_what_follows() {
    writes(
        "
        seq: [{id: a, size: 2}, {id: c, type: u1, -relation: {checksum: sum, field: a}}] => 0102 03 => c: 4 => c is given 4, and 0x03 follows from the rest
        => 0102 03 => a: 0204; c: 3 => c is given 3, and 0x06 follows from the rest
        => 0102 03 => a: 0204; c: 6 => 020406
        ## Even where it was wrong before, and is given what it was.
        => 0102 07 => c: 7 => c is given 7, and 0x03 follows from the rest
        => 0102 07 => c: 3 => 010203 | before: c is 0x07, and should be 0x03
        ## A length, digits, one of a list.
        seq: [{id: n, type: u1, -relation: {len: a}}, {id: a, size-eos: true}] => 02 'ab' => n: 3 => n is given 3, and 2 follows from the rest
        => 02 'ab' => n: 3; a: 010203 => 03010203
        seq: [{id: a, type: u1}, {id: c, type: str, size: 4, -relation: {checksum: sum, field: a, base: 8}}] => 01 '001 ' => c: 0002 => c is given 0002, and \"0001\" follows from the rest
        seq: [{id: n, type: u2, repeat: expr, repeat-expr: 2, -relation: {value: 'b + _index'}}, {id: b, type: u1}] => 0001 0002 01 => n[1]: 9 => n[1] is given 9, and 2 follows from the rest
        ## Two that say it: the size of a field, and a relation.
        seq: [{id: n, type: u1, -relation: {len: b}}, {id: a, size: n}, {id: b, size-eos: true}] => 02 0102 0304 => a: 010203 => n is asked to be 3 by what uses it, and 2 by its relation
        ## Where the relation is not stated, any value goes.
        seq: [{id: a, type: u1}, {id: c, type: u1, -relation: {checksum: sum, field: a, if: c != 0}}] => 01 01 => c: 0 => 0100
        ",
    );
}

/// A relation that did not hold before the change is told, whether it is
/// left as it is or is worked out again.
#[test]
fn what_did_not_hold_before_is_told() {
    writes(
        "
        seq: [{id: a, size: 2}, {id: c, type: u1, -relation: {checksum: sum, field: a}}, {id: b, type: u1}] => 0102 07 00 => b: 1 => 01020701 | as before: c is 0x07, and should be 0x03
        => 0102 07 00 => a: 0203 => 02030500 c | before: c is 0x07, and should be 0x03
        ## It comes to be right with what is changed.
        => 0102 07 00 => a: 0403 => 04030700 | before: c is 0x07, and should be 0x03
        ## A length that was not that, and still is not where it changes nothing.
        seq: [{id: n, type: u1, -relation: {len: a}}, {id: a, size-eos: true}] => 07 'ab' => a: 0102 => 070102 | as before: n is 7, and should be 2
        => 07 'ab' => a: 010203 => 03010203 n | before: n is 7, and should be 2
        ## Nor where it changes something on the way: the padding makes up for it.
        seq: [{id: n, type: u1, -relation: {len: {first: t, last: p}}}, {id: t, type: strz}, {id: p, size: (4 - _io.pos) % 4}, {id: b, type: u1}] => 07 'ab' 00 05 => t: a =>
            0761000005 p | as before: n is 7, and should be 3
        ## Digits that say no number.
        seq: [{id: a, type: u1}, {id: c, type: str, size: 3, -relation: {checksum: sum, field: a, base: 8}}, {id: b, type: u1}] => 01 '   ' 00 => b: 1 =>
            0120202001 | as before: c is \"   \", and should be \"1  \"
        => 01 'zzz' 00 => a: 2 => 0230303200 c | before: c is \"zzz\", and should be \"001\"
        ## One that cannot be worked out, over bytes that are the same.
        seq: [{id: a, type: str, size: 2}, {id: n, type: u1, -relation: {len: {field: a, decoded: hex}}}, {id: b, type: u1}] => 'zz' 01 00 => b: 1 =>
            7a7a0101 | as before: n: what it should be cannot be worked out: invalid bytes that do not decode: a byte that is not a digit, at byte 0
        ",
    );
}

/// What a field has to be, and is not known or cannot be put there.
#[test]
fn what_cannot_be_worked_out_again_is_refused() {
    writes(
        "
        ## The bytes do not decode.
        seq: [{id: a, type: str, size: 2}, {id: n, type: u1, -relation: {len: {field: a, decoded: hex}}}] => '00' 01 => a: zz =>
            n: what it has to be cannot be worked out: invalid bytes that do not decode: a byte that is not a digit, at byte 0
        ## Nor did they, and they are others now.
        => 'yy' 01 => a: zz => n: what it has to be cannot be worked out: invalid bytes that do not decode: a byte that is not a digit, at byte 0
        ## It is said that nothing here works it out: while it is of the same bytes, that is told.
        seq: [{id: a, type: u1}, {id: c, type: u1, -relation: {checksum: unknown, field: a}}, {id: b, type: u1}] => 01 02 03 => a: 2 =>
            c: what it has to be cannot be worked out: unsupported checksum: nothing here says how to work it out
        => 01 02 03 => b: 4 => 010204 | as before: c: what it should be cannot be worked out: unsupported checksum: nothing here says how to work it out
        ## What it is of is not there.
        seq: [{id: n, type: u1, -relation: {len: 'a[1]'}}, {id: a, type: strz, repeat: eos}] => 01 'abc' 00 => a[0]: ab => n: what it has to be cannot be worked out: index 1 out of range for length 1
        seq: [{id: k, type: u1}, {id: a, type: u1, if: k == 1}, {id: c, type: u1, -relation: {checksum: sum, field: a}}, {id: b, type: u1}] => 00 00 00 => b: 1 =>
            c: what it has to be cannot be worked out: invalid `a`, which was not read
        ## Nor is one of the two that it is of, and the other is the same.
        seq: [{id: k, type: u1}, {id: a, type: u1, if: k == 1}, {id: c, type: u1, -relation: {of: [{checksum: sum, field: k}, {checksum: sum, field: a}], value: '_[0] + _[1]'}}, {id: b, type: u1}] => 00 00 00 => b: 1 =>
            c: what it has to be cannot be worked out: invalid `a`, which was not read
        ## A field that does not hold it.
        seq: [{id: a, size: 2}, {id: c, type: u1, -relation: {checksum: sum, field: a}}] => 0102 03 => a: ffff => c: 510 does not fit in u1
        seq: [{id: a, size: 2}, {id: c, type: str, size: 2, -relation: {checksum: sum, field: a, base: 8}}] => 0102 '03' => a: ffff => c would take 3 bytes, and its size is 2: no field of the file says it
        seq: [{id: a, type: u1}, {id: c, type: str, size: 2, -relation: {value: 'a - 5', base: 10}}] => 07 '02' => a: 6 => 063031 c
        => 07 '02' => a: 3 => c: what it has to be cannot be worked out: invalid -2, which no digits say
        ## Two over each other: each change asks for another.
        seq: [{id: a, type: u1}, {id: c, type: u1, -relation: {checksum: sum, first: a, last: d, self: 0, value: '(_[0] + 1) & 0xff'}}, {id: d, type: u1, -relation: {checksum: sum, first: a, last: c, value: '_[0] & 0xff'}}]
          => 00 01 01 => a: 1 => d: what it has to be never settles
        ",
    );
}

/// Each round of a change has the steps of one file, and a file that needs
/// more is refused.
#[test]
fn a_file_that_asks_for_too_much_is_refused() {
    let source = "meta: {id: t}
seq: [{id: a, type: s, repeat: eos}]
types: {s: {seq: [{id: b, type: u1}, {id: c, type: u1, -relation: {checksum: sum, first: _root._io, last: _root._io, self: 0, value: '_[0] & 0'}}]}}";
    for engine in Engine::ALL {
        let parser = parser(source, engine);
        let change = |long: usize| {
            let written = parser.write(&vec![0; long], &[("a[0].b", "1")]);
            written
                .map(|written| written.bytes[0])
                .map_err(|why| why.to_string())
        };
        assert_eq!(change(1000), Ok(1), "{engine:?}");
        // The first one whose sum there was no step left for: each takes one
        // for each byte of the file, which has some 8 million.
        let why = "a[1335].c: what is said of it cannot be worked out: \
            more work than there is for this file";
        assert_eq!(change(6000), Err(why.into()), "{engine:?}");
    }
}

/// The polynomial of CRC-32, a bit at a time.
fn crc32(bytes: &[u8]) -> u32 {
    !bytes.iter().fold(!0, |crc: u32, byte| {
        (0..8).fold(crc ^ u32::from(*byte), |crc, _| {
            (crc >> 1) ^ (0xedb8_8320 & (crc & 1).wrapping_neg())
        })
    })
}

#[derive(Clone, Debug, PartialEq)]
struct Chunk {
    kind: u16,
    body: Vec<u8>,
    /// What its checksum is, less what it should be.
    off: u32,
}

/// The file of these chunks, whose length and whose sum are so far from what
/// they should be, and that sum without what it is off.
fn file(chunks: &[Chunk], (long, sum): (u8, u8)) -> Vec<u8> {
    let mut bytes = vec![0, chunks.len() as u8, 0];
    for Chunk { kind, body, off } in chunks {
        bytes.push(body.len() as u8);
        let over = bytes.len();
        bytes.extend(kind.to_be_bytes());
        bytes.extend(body);
        let crc = crc32(&bytes[over..]).wrapping_add(*off);
        bytes.extend(crc.to_be_bytes());
    }
    bytes[2] = (bytes.len() as u8).wrapping_add(long);
    let total = bytes.iter().fold(0u8, |sum, byte| sum.wrapping_add(*byte));
    bytes[0] = total.wrapping_add(sum);
    bytes
}

/// The body or the kind of a chunk becomes another: every checksum and every
/// length is then what this file works out by itself, but for those that were
/// wrong and are over the same bytes.
#[test]
fn a_change_gives_sums_that_hold() {
    let source = "meta: {id: t, endian: be}
seq:
 - {id: sum, type: u1, -relation: {checksum: sum, first: _io, last: _io, self: 0, value: '_[0] & 0xff'}}
 - {id: count, type: u1, -relation: {count: chunks}}
 - {id: long, type: u1, -relation: {len: _io, value: '_[0] & 0xff'}}
 - {id: chunks, type: chunk, repeat: expr, repeat-expr: count}
types:
  chunk:
    seq:
     - {id: long, type: u1}
     - {id: kind, type: u2}
     - {id: body, size: long}
     - {id: crc, type: u4, -relation: {checksum: crc32, first: kind, last: body}}";
    let parser = parser(source, Engine::Compiled);
    drawn(300, 40, |choices| {
        let mut chunks = Vec::new();
        for _ in 0..1 + choices.below(4) {
            let kind = choices.below(1 << 16) as u16;
            let off = if choices.one_in(3) {
                1 + choices.below(1 << 20) as u32
            } else {
                0
            };
            let body = choices.bytes(6);
            chunks.push(Chunk { kind, body, off });
        }
        let mut off = || {
            if choices.one_in(3) {
                1 + choices.below(255) as u8
            } else {
                0
            }
        };
        let off = (off(), off());
        let input = file(&chunks, off);

        let nth = choices.below(chunks.len());
        let mut changed = chunks.clone();
        let (path, value) = match choices.one_in(3) {
            true => {
                changed[nth].kind = choices.below(1 << 16) as u16;
                ("kind", changed[nth].kind.to_string())
            }
            false => {
                changed[nth].body = choices.bytes(6);
                let hex = changed[nth].body.iter().map(|byte| format!("{byte:02x}"));
                ("body", hex.collect())
            }
        };
        let is_same = changed == chunks;
        if !is_same {
            changed[nth].off = 0;
        }
        let is_as_long = changed[nth].body.len() == chunks[nth].body.len();
        let expected = file(
            &changed,
            (
                if is_as_long { off.0 } else { 0 },
                if is_same { off.1 } else { 0 },
            ),
        );

        let path = format!("chunks[{nth}].{path}");
        let written = parser.write(&input, &[(&path, &value)]).unwrap();
        assert_eq!(
            written.bytes, expected,
            "{path}: {value} in {chunks:?}, {off:?}"
        );
        let wrong = chunks.iter().filter(|chunk| chunk.off != 0).count()
            + usize::from(off.0 != 0)
            + usize::from(off.1 != 0);
        assert_eq!(
            written.unheld.len() + written.repaired.len(),
            wrong,
            "{path}: {value} in {chunks:?}, {off:?}"
        );
    });
}

/// The command says each on standard error, and prints nothing where it
/// refuses.
#[test]
fn the_command_tells_what_did_not_hold() {
    let source = "{meta: {id: t}, seq: [{id: a, type: u1}, {id: b, type: u1, -relation: {checksum: sum, field: a}}, {id: c, type: u1}, {id: d, type: u1, -relation: {checksum: sum, field: c}}]}";
    let dir = directory(
        "writing_sums",
        &[("t.ksy", source.as_bytes()), ("in", b"\x01\x07\x02\x08")],
    );
    let write = |set: &str| {
        let args = ["write", "--set", set, "t.ksy", "in"];
        command::run(env!("CARGO_BIN_EXE_trame"), &dir, &args)
    };
    let told = "trame: in: does not hold, as before: d is 0x08, and should be 0x02
trame: in: did not hold before: b is 0x07, and should be 0x01
trame: in: changed too: b
";
    assert_eq!(
        write("a=5"),
        (Some(0), "\u{5}\u{5}\u{2}\u{8}".into(), told.into())
    );
    let why = "trame: in: b is given 2, and 0x01 follows from the rest\n";
    assert_eq!(write("b=2"), (Some(1), String::new(), why.into()));
}
