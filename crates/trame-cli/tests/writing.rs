//! A file written back with other values: what changes with them, what is
//! refused, and why.

use trame_cli::Parser;
use trame_testing::engines::parsers;
use trame_testing::tables::{bytes, table};

/// What a file becomes: its bytes, then the fields that changed too, or why
/// it is not written.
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
            // With no change a file is what it was.
            assert_eq!(bytes(&written(&parser, &input, "")), input, "{part}");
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

#[test]
fn a_field_takes_a_value_of_its_kind() {
    writes(
        "
        seq: [{id: a, type: u1}, {id: b, type: s2le}, {id: c, type: f4}] => 01 0200 00000000 => a: 255 => ff020000000000
        => 01 0200 00000000 => a: 0x1f; b: -2 => 1ffeff00000000
        => 01 0200 00000000 => c: 1.5 => 0102003fc00000
        => 01 0200 00000000 => a: 256 => a: 256 does not fit in u1
        => 01 0200 00000000 => a: -1 => a: -1 does not fit in u1
        => 01 0200 00000000 => a: 1.5 => a: a whole number is asked for
        => 01 0200 00000000 => d: 1 => d: the file has no d
        => 01 0200 00000000 => a: 1; a: 2 => a: changed twice
        seq: [{id: a, type: b3}, {id: b, type: b1}, {id: c, type: b12}] => 2001 => b: true => 3001
        => 2001 => a: 7; c: 0xfff => efff
        => 2001 => a: 8 => a: 8 does not fit in 3 bits
        seq: [{id: a, type: b3, repeat: expr, repeat-expr: 2}, {id: c, type: b2}] => 21 => a[1]: 7 => 3d
        seq: [{id: a, type: b3}, {id: b, type: b5}], meta: {id: t, bit-endian: le, encoding: ASCII} => 21 => a: 7 => 27
        seq: [{id: k, type: u1, enum: k}], enums: {k: {1: one, 2: two}} => 01 => k: two => 02
        => 01 => k: 7 => 07
        => 01 => k: three => k: no value of it is named three
        seq: [{id: a, type: u2, repeat: eos}] => 0001 0002 0003 => a[1]: 9 => 000100090003
        => 0001 0002 0003 => a[-1]: 9 => 000100020009
        => 0001 0002 0003 => a[3]: 9 => a[3]: a has no [3]
        seq: [{id: a, size: 2}, {id: t, type: str, size: 2}] => 0102 'ab' => a: beef; t: cd => beef6364
        => 0102 'ab' => a: xy => a: bytes are written in hexadecimal
        seq: [{id: a, type: a}], types: {a: {seq: [{id: b, type: u1}]}} => 01 => a: 2 => a: it holds others: change one of them
        seq: [{id: a, type: u1}], instances: {b: {value: a + 1}} => 01 => b: 2 => b: no bytes of the file say it
        ",
    );
}

#[test]
fn what_says_a_size_a_count_or_a_position_follows() {
    writes(
        "
        ## A size, as it is and computed.
        seq: [{id: n, type: u1}, {id: t, type: str, size: n}] => 02 'ab' => t: abcd => 0461626364 n
        seq: [{id: n, type: u1}, {id: t, type: str, size: n * 2 - 4}] => 03 'ab' => t: abcd => 0461626364 n
        => 03 'ab' => t: abc => t would take 3 bytes, and its size is 2: what says it cannot say that
        seq: [{id: n, type: u1}, {id: t, type: str, size: 10 - n}] => 08 'ab' => t: abcd => 0661626364 n
        seq: [{id: n, type: u1}, {id: t, type: str, size: n << 1}] => 01 'ab' => t: abcd => 0261626364 n
        seq: [{id: n, type: u1}, {id: t, type: str, size: 'n > 0 ? n : 1'}] => 02 'ab' => t: abcd => 0461626364 n
        ## Two fields side by side in one number.
        seq: [{id: h, type: u1}, {id: l, type: u1}, {id: a, size: h << 8 | l}] => 0002 0102 => a: 010203 => 0003010203 l
        ## A number in digits.
        seq: [{id: n, type: str, size: 4}, {id: t, type: str, size: n.to_i}] => '0002' 'ab' => t: abcdefghij => 303031306162636465666768696a n
        seq: [{id: n, type: str, size: 4}, {id: t, type: str, size: n.to_i(16)}] => '000A' 00*10 => t: abcdefghijk => 303030426162636465666768696a6b n
        ## By an instance and by a parameter.
        seq: [{id: n, type: u1}, {id: t, type: str, size: m}], instances: {m: {value: n - 1}} => 03 'ab' => t: abcd => 0561626364 n
        seq: [{id: n, type: u1}, {id: t, type: 'p(n)'}], types: {p: {params: [{id: m, type: u4}], seq: [{id: b, size: m}]}} => 02 0102 => t.b: 010203 => 03010203 n
        ## Of an element, by the array that says all of them.
        seq: [{id: n, type: u1, repeat: expr, repeat-expr: 2}, {id: t, type: str, size: 'n[_index]', repeat: expr, repeat-expr: 2}]
          => 0102 'abc' => t[0]: xyz => 030278797a6263 n
        => 0102 'abc' => t[0]: xyz; t[1]: x => 030178797a78 n
        ## Several that move each other.
        seq: [{id: all, type: u1}, {id: a, size: all, type: a}, {id: end, type: u1}], types: {a: {seq: [{id: n, type: u1}, {id: t, type: str, size: n}]}}
          => 03 02 'ab' ff => a.t: abcd => 050461626364ff all a.n
        ## Positions.
        seq: [{id: at, type: u1}, {id: t, type: strz}], instances: {b: {pos: at, size: 1}} => 05 'abc' 00 aa => t: abcd => 066162636400aa at
        ## What has the size already stays.
        seq: [{id: n, type: u1}, {id: t, type: str, size: n}] => 02 'ab' => t: cd => 026364
        ",
    );
}

#[test]
fn an_end_and_a_room_are_kept() {
    writes(
        "
        seq: [{id: t, type: strz}, {id: a, type: u1}] => 'ab' 00 07 => t: abcd => 616263640007
        => 'ab' 00 07 => t: a => 610007
        seq: [{id: t, type: str, size: 5, pad-right: 0x20}] => 'ab   ' => t: abcd => 6162636420
        => 'ab   ' => t: abcdef => t would take 6 bytes, and its size is 5: no field of the file says it
        seq: [{id: t, type: strz, size: 5}] => 'ab' 00 'xx' => t: abc => 6162630000
        => 'ab' 00 'xx' => t: abcde => 6162636465
        ## Padding takes the size that it is to have.
        seq: [{id: n, type: u1}, {id: t, type: str, size: n}, {id: p, size: (4 - _io.pos) % 4}, {id: a, type: u1}] => 02 'ab' 00 07 => t: abcd => 046162636400000007 n p
        ",
    );
}

#[test]
fn what_is_encoded_is_encoded_again() {
    writes(
        "
        seq: [{id: n, type: u1}, {id: a, size: n, process: xor(0x0f), type: a}], types: {a: {seq: [{id: t, type: str, size-eos: true}]}}
          => 02 6e6d => a.t: abc => 036e6d6c n
        seq: [{id: k, type: u1}, {id: a, size: 2, process: xor(k), type: a}], types: {a: {seq: [{id: b, type: u2}]}} => 0f 0f0f => a.b: 1 => 0f0f0e
        => 0f 0f0f => k: 1 => 010101
        seq: [{id: a, size: 2, process: rol(3), type: a}], types: {a: {seq: [{id: b, type: u2}]}} => 2020 => a.b: 0x0102 => 2040
        seq: [{id: n, type: u1}, {id: a, size: n, process: zlib, type: a}], types: {a: {seq: [{id: t, type: strz}]}}
          => 0c 789c4b4c4a66000003740127 => a.t: b => 0a789c4b62000000c60063 n
        ",
    );
}

#[test]
fn what_nothing_can_say_is_refused() {
    writes(
        "
        seq: [{id: a, size: 2}] => 0102 => a: 010203 => a would take 3 bytes, and its size is 2: no field of the file says it
        seq: [{id: n, type: u1}, {id: t, type: str, size: n * 2}] => 01 'ab' => t: abc => t would take 3 bytes, and its size is 2: what says it cannot say that
        seq: [{id: n, type: u1}, {id: t, type: str, size: n}] => 02 'ab' => n: 3 => n is asked to be 2 by the size of t, and to be something else
        => 02 'ab' => n: 3; t: abcd => n is asked to be 4 by the size of t, and to be something else
        seq: [{id: n, type: u1}, {id: t, type: str, size: n}] => ff 00*255 => t: abc; n: 3 => 03616263
        seq: [{id: m, type: u1}, {id: n, type: u1}, {id: t, type: str, size: n + m}] => 0101 'ab' => t: abc => t would take 3 bytes, and its size is 2: several fields say it together
        ## Another field reads the same bytes.
        seq: [{id: a, type: u2}], instances: {b: {pos: 0, size: 1}} => 0102 => a: 0x0202 => 0202
        => 0102 => b: 010203 => b would take 3 bytes, and its size is 1: no field of the file says it
        ## It would be another file.
        seq: [{id: a, type: u1}, {id: b, type: u1, if: a == 1}] => 01 02 => a: 0 => with these values the file would be read otherwise, from b on
        seq: [{id: a, contents: [1]}, {id: b, type: u1}] => 01 02 => a: 02 => with these values the file would not be what the description says
        ",
    );
}

/// What stands with no byte at the end of others is in what holds it, not in
/// what comes before it.
#[test]
fn bytes_where_there_were_none_go_to_what_holds_them() {
    writes(
        "
        ## The bytes of `a` are read again, up to their end, by an instance of the file.
        seq: [{id: n, type: u1}, {id: a, size: n, type: slot}, {id: e, type: u1}], types: {slot: {}, s: {seq: [{id: m, type: u1}, {id: t, size: m}, {id: p, size: m % 2}]}},
          instances: {b: {io: a._io, pos: 0, type: s}} => 03 02 'ab' ff => b.t: 010203 => 050301020300ff n b.m b.p
        ## And those of `t`, which ends before the padding.
        seq: [{id: n, type: u1}, {id: t, size: n, type: slot}, {id: p, size: n % 2}, {id: e, type: u1}], types: {slot: {}, s: {seq: [{id: b, size-eos: true}]}},
          instances: {again: {io: t._io, pos: 0, type: s}} => 02 'ab' ff => again.b: 010203 => 0301020300ff n p
        ## The one before ends where it ended.
        seq: [{id: n, type: u1}, {id: t, size: n}, {id: p, size: n % 2}, {id: e, type: u1}] => 02 'ab' ff => t: 010203 => 0301020300ff n p
        seq: [{id: s, type: s}, {id: e, type: u1}], types: {s: {seq: [{id: n, type: u1}, {id: t, size: n}, {id: p, size: n % 2}]}} => 02 'ab' ff => s.t: 010203 => 0301020300ff s.n s.p
        ",
    );
}
