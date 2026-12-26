//! A file written back with other values: what changes with them, what is
//! refused, and why.

use trame_cli::Parser;
use trame_testing::engines::parsers;
use trame_testing::tables::{bytes, table};

/// What a file becomes: its bytes, then the fields that changed too, and
/// those that could be other numbers as well, or why it is not written.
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
    let chosen = written.chosen.iter().map(|one| format!("({one})"));
    let all = [hex.collect()].into_iter().chain(paths).chain(chosen);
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

/// One number of several: the one that is there when it does, and else the
/// least, which is told.
#[test]
fn what_says_a_size_that_is_divided_follows() {
    writes(
        "
        seq: [{id: n, type: u1}, {id: t, type: str, size: n / 2}] => 05 'ab' => t: abc => 06616263 n (n is 6, and any number up to 7 would do)
        ## What does already stays.
        => 05 'ab' => t: cd => 056364
        => 05 'ab' => n: 4 => 046162
        => 05 'ab' => n: 6 => n is asked to be 4 by the size of t, and to be something else
        => 05 'ab' => t: abc; n: 7 => 07616263
        ## One alone does, at the end of what the field holds.
        seq: [{id: n, type: u1}, {id: t, type: str, size: (n + 1) / 256 + 1}] => 00 'a' => t: ab => ff6162 n
        => 00 'a' => t: abc => t would take 3 bytes, and its size is 1: what says it cannot say that
        seq: [{id: n, type: u1}, {id: t, type: str, size: n >> 3}] => 17 'ab' => t: abc => 18616263 n (n is 24, and any number up to 31 would do)
        ## Of bits, the least that take as many bytes.
        seq: [{id: n, type: u1}, {id: a, size: (n + 7) / 8}] => 09 0102 => a: 010203 => 11010203 n (n is 17, and any number up to 24 would do)
        => 09 0102 => a: 01 => 0101 n (n is 1, and any number up to 8 would do)
        seq: [{id: w, type: u1}, {id: h, type: u1}, {id: b, type: u1}, {id: a, size: (w * b + 7) / 8 * h}] => 0a0208 00*20 => w: 11; a: 0102030405060708090a0b0c0d0e0f10111213141516 => 0b02080102030405060708090a0b0c0d0e0f10111213141516
        => 0a0201 00*4 => h: 2; w: 1; a: 01020304 => 01020901020304 b (b is 9, and any number up to 16 would do)
        ## In two fields side by side, and in digits.
        seq: [{id: h, type: u1}, {id: l, type: u1}, {id: a, size: (h << 8 | l) / 2}] => 0005 0102 => a: 010203 => 0006010203 l (l is 6, and any number up to 7 would do)
        seq: [{id: n, type: str, size: 2}, {id: t, type: str, size: n.to_i / 2}] => '05' 'ab' => t: abc => 3036616263 n (n is 6, and any number up to 7 would do)
        ## Of those that one size leaves, those that another does.
        seq: [{id: n, type: u1}, {id: t, type: str, size: n / 2}, {id: r, type: str, size: n / 3}] => 06 'abcde' => t: abcd; r: xyz => 096162636478797a n
        => 06 'abcde' => t: abcd => 08616263646465 n
        => 06 'abcde' => r: x => n is asked to be 6 by the size of t, and to be something else
        => 06 'abcde' => t: abcd; r: x => n is asked to be 3 by the size of r, and to be something else
        ## By how much, and in which order.
        seq: [{id: n, type: u1}, {id: t, type: str, size: 12 / n}] => 06 'ab' => t: abc => 04616263 n
        seq: [{id: n, type: u1}, {id: t, type: str, size: 1 << n}] => 00 'a' => t: abcd => 0261626364 n
        => 00 'a' => t: abc => t would take 3 bytes, and its size is 1: what says it cannot say that
        ## A count, a position, and one under zero.
        seq: [{id: n, type: u1}, {id: a, type: a, repeat: expr, repeat-expr: n / 2}], types: {a: {seq: [{id: b, type: u1}]}} => 05 0102 => n: 4 => 040102
        seq: [{id: at, type: u1}, {id: t, type: strz}], instances: {b: {pos: at * 2 / 3, size: 1}} => 08 'abc' 00 aa => t: abcd => 096162636400aa at (at is 9, and any number up to 10 would do)
        seq: [{id: n, type: s1}, {id: t, type: str, size: 4 - n / 2}] => 04 'ab' => t: abcde => fe6162636465 n (n is -2, and any number up to -1 would do)
        ## Padding whose size is divided takes the size that is said.
        seq: [{id: n, type: u1}, {id: a, size: n}, {id: p, size: n / 2}] => 02 0102 00 => a: 01020304 => 04010203040000 n p
        ",
    );
}

/// What a number was rounded to does not say which it was: it is changed when
/// one alone does.
#[test]
fn what_says_a_size_that_is_rounded_follows_when_one_number_does() {
    writes(
        "
        ## The bits that are not asked for stay.
        seq: [{id: n, type: u1}, {id: t, type: str, size: n & 0x0f}] => a2 'ab' => t: abc => a3616263 n
        => a2 'ab' => t: cd => a26364
        => a2 'ab' => t: abcdefghijklmnop => t would take 16 bytes, and its size is 2: what says it cannot say that
        seq: [{id: n, type: u1}, {id: t, type: str, size: (n & 0x0f) * 4}] => a1 'abcd' => t: abcdefgh => a26162636465666768 n
        => a1 'abcd' => t: abcde => t would take 5 bytes, and its size is 4: what says it cannot say that
        seq: [{id: n, type: u1}, {id: t, type: str, size: n & ~3}] => 05 'abcd' => t: abcdefgh => 096162636465666768 n
        seq: [{id: n, type: u1}, {id: t, type: str, size: n | 3}] => 40 00*67 => t: abc => 00616263 n
        => 40 00*67 => t: ab => t would take 2 bytes, and its size is 67: what says it cannot say that
        ## Up to so many bytes: nothing says which.
        seq: [{id: n, type: u1}, {id: a, size: (n + 3) & ~3}] => 03 01020304 => a: 05060708 => 0305060708
        => 03 01020304 => a: 0102030405060708 => a would take 8 bytes, and its size is 4: several numbers would say it
        => 03 01020304 => a: 0102030405060708; n: 5 => 050102030405060708
        => 03 01020304 => n: 5 => a would take 4 bytes, and its size is 8: several numbers would say it
        => 03 00*4 => n: 5 => 050000000000000000 a
        seq: [{id: n, type: u1}, {id: a, size: (n + 3) & ~3, type: a}], types: {a: {seq: [{id: t, type: strz}]}} => 03 'abc' 00 => a.t: abcdefg => a would take 8 bytes, and its size is 4: several numbers would say it
        ## One alone does at the end of what the field holds.
        seq: [{id: n, type: b3}, {id: m, type: b5}, {id: t, type: str, size: (n + 6) & ~7}] => 0f '' => t: abcdefgh => t would take 8 bytes, and its size is 0: several numbers would say it
        ## What is left.
        seq: [{id: n, type: b2}, {id: m, type: b6}, {id: t, type: str, size: n % 4}] => 40 'a' => t: abc => c0616263 n
        seq: [{id: n, type: u1}, {id: t, type: str, size: n % 4}] => 05 'a' => t: abc => t would take 3 bytes, and its size is 1: several numbers would say it
        => 05 'a' => t: abc; n: 7 => 07616263
        => 05 'a' => t: abcd => t would take 4 bytes, and its size is 1: what says it cannot say that
        ## With what is left of it, up to so many bytes.
        seq: [{id: n, type: u1}, {id: t, type: str, size: n + (4 - n % 4) % 4}] => 04 'abcd' => t: abcdefgh => 086162636465666768 n
        => 04 'abcd' => t: abcdefg => sizes and positions that never settle
        ## What follows from a size that is known is padding.
        seq: [{id: n, type: u1}, {id: t, type: str, size: n}, {id: p, size: (4 - n % 4) % 4}, {id: a, type: u1}] => 03 'abc' 20 07 => t: abcde => 05616263646520202007 n p
        => 03 'abc' 20 07 => t: abcd => 046162636407 n p
        => 03 'abc' 21 07 => t: ab => 026162212107 n p
        seq: [{id: n, type: u1}, {id: t, type: str, size: n}, {id: p, size: -n % 4}, {id: a, type: u1}] => 03 'abc' 20 07 => t: ab => 026162202007 n p
        => 03 'abc' 20 07 => p: 0102 => p would take 2 bytes, and its size is 1: several numbers would say it
        ",
    );
}

/// A field that is there, or not, says what its condition is, and so do the
/// elements of a list of what ends it.
#[test]
fn a_condition_is_what_its_field_says() {
    writes(
        "
        seq: [{id: a, type: u1}, {id: b, type: u1, if: a == 1}] => 00 => a: 1 => b is not there, and its condition holds: (a == 1), where a is 1
        => 00 => a: 2 => 02
        seq: [{id: v, type: u1}, {id: b, type: u1, if: v >= 2}] => 02 07 => v: 3; b: 8 => 0308
        => 02 07 => v: 1 => b is there, and its condition does not hold: (v >= 2), where v is 1
        seq: [{id: f, type: u1}, {id: a, type: u1, if: f & 1 == 1}, {id: b, type: u1, if: f & 2 != 0}] => 05 07 => f: 0x81 => 8107
        => 05 07 => f: 7 => b is not there, and its condition holds: ((f & 2) != 0), where f is 7
        ## What it names follows from another, and that is not what is there.
        seq: [{id: n, type: u1}, {id: t, type: str, size: n}, {id: b, type: u1, if: n > 2}] => 02 'ab' => t: abc => b is not there, and its condition holds: (n > 2), where n is 3
        => 02 'ab' => t: a => 0161 n
        ## Another field makes it so again.
        seq: [{id: a, type: b1}, {id: b, type: b1}, {id: c, type: b6}, {id: d, type: u1, if: a or b}] => 80 07 => a: 0 => 4007 b
        => 80 07 => a: 0; b: 0 => d is there, and its condition does not hold: (a or b), where a is false and b is false
        seq: [{id: a, type: u1}, {id: b, type: u1}, {id: c, type: u1, if: a + b == 3}] => 0102 07 => a: 2 => 020107 b
        ## Of a structure that holds others, and of an instance.
        seq: [{id: l, type: e, repeat: eos}], types: {e: {seq: [{id: k, type: u1}, {id: v, type: u1, if: k != 0}]}} => 0102 00 => l[1].k: 3 => l[1].v is not there, and its condition holds: (k != 0), where k is 3
        => 0102 00 => l[0].k: 0 => l[0].v is there, and its condition does not hold: (k != 0), where k is 0
        seq: [{id: a, type: u1}, {id: b, type: u1}], instances: {c: {pos: 1, type: u1, if: a == 1}} => 01 02 => a: 0 => c is there, and its condition does not hold: (a == 1), where a is 0
        => 00 02 => a: 1 => with these values the file would be read otherwise, from its end on
        ## The element that ends a list, and those before it.
        seq: [{id: l, type: u1, repeat: until, repeat-until: _ == 0}] => 010200 => l[0]: 3 => 030200
        => 010200 => l[0]: 0 => l[0] is not the last, and what ends its list holds: (_ == 0), where _ is 0
        => 010200 => l[2]: 5 => l[2] is the last, and what ends its list does not hold: (_ == 0), where _ is 5
        seq: [{id: l, type: e, repeat: until, repeat-until: _.k & 0x80 == 0}], types: {e: {seq: [{id: k, type: u1}, {id: v, type: strz}]}} => 81 'a' 00 01 00 => l[1].k: 2; l[0].v: bcd => 81626364000200
        => 81 'a' 00 01 00 => l[0].k: 1 => l[0] is not the last, and what ends its list holds: ((_.k & 128) == 0), where _.k is 1
        seq: [{id: n, type: u1}, {id: l, type: u1, repeat: until, repeat-until: _index == n}] => 01 0708 => n: 2 => l[1] is the last, and what ends its list does not hold: (_index == n), where _index is 1 and n is 2
        => 01 0708 => l[0]: 1 => 010108
        ",
    );
}

/// A number in as many bytes as it takes, seven bits in each: the lowest
/// first, or the highest.
const LOW: &str = "low: {seq: [{id: g, type: g, repeat: until, repeat-until: not _.more}], \
  instances: {v: {value: '(g[0].v + (g.size > 1 ? g[1].v << 7 : 0) + (g.size > 2 ? g[2].v << 14 : 0) + (g.size > 3 ? g[3].v << 21 : 0))'}}, \
  types: {g: {seq: [{id: more, type: b1}, {id: v, type: b7}]}}}";
const HIGH: &str = "high: {seq: [{id: g, type: 'g(_index, _index != 0 ? g[_index - 1].all : 0)', repeat: until, repeat-until: not _.more}], \
  instances: {v: {value: g.last.all}}, \
  types: {g: {params: [{id: nth, type: s4}, {id: before, type: u8}], seq: [{id: more, type: b1}, {id: v, type: b7}], \
    instances: {all: {value: before * 128 + v}}}}}";

#[test]
fn a_number_takes_the_bytes_that_it_needs() {
    let mut rows = "
        seq: [{id: n, type: low}, {id: t, size: n.v}, {id: e, type: u1}], types: {LOW} => 01 aa ee => t: aabb => 02aabbee n.g[0].v
        => 01 aa ee => t: X127 => 7fX127ee n.g[0].v
        => 01 aa ee => t: X128 => 8001X128ee n.g[0].more n.g[0].v n.g[1]
        => 01 aa ee => t: X300 => ac02X300ee n.g[0].more n.g[0].v n.g[1] n.g[1].v
        => 01 aa ee => t: X20000 => a09c01X20000ee n.g[0].more n.g[0].v n.g[1] n.g[1].more n.g[1].v n.g[2]
        ## The longer form is still one of them.
        => 8200 aaaa ee => t: bb => 8100bbee n.g[0].v
        => ff808000 00*127 ee => t: bb => 81808000bbee n.g[0].v
        ## What is given is not what follows.
        => 01 aa ee => t: X300; n.g[0].v: 0x2c => t would take 300 bytes, and its size is 44: no field of the file says it
        => 01 aa ee => n.g[0].more: 1 => n.g[0] is the last, and what ends its list does not hold: (not _.more), where _.more is true
        seq: [{id: n, type: high}, {id: t, size: n.v}, {id: e, type: u1}], types: {HIGH} => 01 aa ee => t: X300 => 822cX300ee n.g[0].more n.g[0].v n.g[1] n.g[1].v
        => 8001 aa ee => t: aabb => 8002aabbee n.g[1].v
        ## The size of what holds it, and a position after it.
        seq: [{id: l, type: u1}, {id: b, size: l, type: b}, {id: at, type: u2}, {id: c, type: strz}], instances: {d: {pos: at, type: u1}}, types: {LOW, b: {seq: [{id: n, type: low}, {id: t, size: n.v}]}}
          => 02 01aa 0006 00 07 => b.t: X128 => 828001X12800860007 l b.n.g[0].more b.n.g[0].v b.n.g[1] at
        ## One of another list goes on as it was.
        seq: [{id: n, type: low, repeat: expr, repeat-expr: 2}, {id: t, size: 'n[0].v'}, {id: r, size: 'n[1].v'}], types: {LOW} => 0102 aa bbcc => t: X128 => 800102X128bbcc n[0].g[0].more n[0].g[0].v n[0].g[1]
        => 0102 aa bbcc => r: X128; t: X300 => ac028001X300X128 n[0].g[0].more n[0].g[0].v n[0].g[1] n[0].g[1].v n[1].g[0].more n[1].g[0].v n[1].g[1] n[1].g[1].v
        ## What did not hold stays so, wherever it is once a list grew.
        seq: [{id: n, type: low}, {id: t, size: n.v}, {id: a, type: u1}, {id: c, type: u1, -relation: {checksum: sum, field: a}}], types: {LOW} => 01 aa 05 09 => t: X128 => 8001X1280509 n.g[0].more n.g[0].v n.g[1]
        "
    .replace("LOW", LOW)
    .replace("HIGH", HIGH);
    for many in [20_000, 300, 128, 127] {
        rows = rows.replace(&format!("X{many}"), &"bb".repeat(many));
    }
    writes(&rows);
}

/// A number takes 18 elements more, and all of them 64.
#[test]
fn how_much_the_numbers_of_a_file_grow_is_bounded() {
    // Of numbers of one bit each.
    let all = (0..20).map(|nth| format!("(g.size > {nth} ? g[{nth}].v.to_i << {nth} : 0)"));
    let all = all.collect::<Vec<_>>().join(" + ");
    let source = format!(
        "{{meta: {{id: t}}, seq: [{{id: n, type: n}}, {{id: t, size: n.v}}], types: {{ \
         n: {{seq: [{{id: g, type: g, repeat: until, repeat-until: not _.more}}], instances: {{v: {{value: '{all}'}}}}}}, \
         g: {{seq: [{{id: more, type: b1}}, {{id: r, type: b6}}, {{id: v, type: b1}}]}}}}}}"
    );
    let of_all = |lists: usize| {
        format!(
            "{{meta: {{id: t}}, seq: [{{id: n, type: low, repeat: expr, repeat-expr: {lists}}}, \
             {{id: t, size: 'n[_index].v', repeat: expr, repeat-expr: {lists}}}], types: {{{LOW}}}}}"
        )
    };
    // What writes is the same with every engine.
    let [parser, ..] = parsers(&source);
    let long = |count: usize| {
        let text = "00".repeat(count);
        let written = parser.write(&[1, 0], &[("t", &text)]);
        written.map(|written| written.bytes.len() - count)
    };
    assert_eq!(long((1 << 19) - 1).unwrap(), 19);
    let why = long(1 << 19).unwrap_err().to_string();
    assert_eq!(
        why,
        "t would take 524288 bytes, and its size is 524287: what says it cannot say that"
    );
    for (lists, is_written) in [(64, true), (65, false)] {
        let [parser, ..] = parsers(&of_all(lists));
        let input = [vec![1; lists], vec![0; lists]].concat();
        let paths: Vec<String> = (0..lists).map(|nth| format!("t[{nth}]")).collect();
        let long = "00".repeat(128);
        let changes: Vec<_> = paths.iter().map(|path| (&path[..], &long[..])).collect();
        let written = parser.write(&input, &changes);
        match is_written {
            true => assert_eq!(written.unwrap().bytes.len(), lists * 130),
            false => assert_eq!(
                written.unwrap_err().to_string(),
                "t[64] would take 128 bytes, and its size is 1: what says it cannot say that"
            ),
        }
    }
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
        seq: [{id: a, type: u2}], instances: {b: {pos: 0, size: 1}} => 0102 => b: 010203 => b would take 3 bytes, and its size is 1: no field of the file says it
        ## It would be another file.
        seq: [{id: a, type: u1}, {id: b, type: u1, if: a == 1}] => 01 02 => a: 0 => b is there, and its condition does not hold: (a == 1), where a is 0
        seq: [{id: a, contents: [1]}, {id: b, type: u1}] => 01 02 => a: 02 => with these values the file would not be what the description says
        ",
    );
}

/// A field that is read from bytes of another one changes with it, and is
/// told with what follows.
#[test]
fn what_reads_the_same_bytes_is_told() {
    writes(
        "
        seq: [{id: a, type: u2}], instances: {b: {pos: 0, size: 1}} => 0102 => a: 0x0202 => 0202 b
        => 0102 => a: 0x0103 => 0103
        seq: [{id: a, type: b4}, {id: b, type: b4}], instances: {c: {pos: 0, type: b2}, d: {pos: 0, type: b4le}} => 12 => a: 5 => 52 c
        => 12 => a: 3 => 32
        => 12 => b: 3 => 13 d
        seq: [{id: n, type: u1}, {id: t, type: str, size: n}], instances: {h: {pos: 0, type: u1}} => 02 'ab' => t: abc => 03616263 n h
        seq: [{id: n, type: u1}, {id: a, type: u1, repeat: expr, repeat-expr: 3}], instances: {b: {pos: 1, type: u2, repeat: expr, repeat-expr: 1}} => 02 010203 => a[1]: 7 => 02010703 b
        => 02 010203 => a[2]: 7 => 02010207
        ## In bytes that are decoded, and in those that they are decoded from.
        seq: [{id: a, size: 2, process: xor(1), type: a}], instances: {r: {pos: 0, type: u1}, s: {pos: 1, type: u1}}, types: {a: {seq: [{id: x, type: u2}], instances: {y: {pos: 1, type: u1}}}} => 0102 => a.x: 5 => 0104 a.y s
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
