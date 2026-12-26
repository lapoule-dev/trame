//! A file made from its values: what is worked out, what is refused, and
//! why.

use trame_cli::{Engine, Making, Parser, Put, Unsaid, given};
use trame_testing::engines::parsers;
use trame_testing::tables::{bytes, table};

mod holding;

/// The file that values make: its bytes, then how many of them no value
/// says and the values that are not what was given, or why it is not made.
fn made(parser: &Parser, values: &str, adjust: bool) -> String {
    let values = match given::values(values) {
        Ok(given) => given.values,
        Err(why) => return why,
    };
    let how = Making { adjust, rest: None };
    let made = match parser.make_with(&values, &how) {
        Ok(made) => made,
        Err(why) => return why.to_string(),
    };
    // Its own values make it again, and with what they do not say, to the
    // last byte.
    let read = parser.values(&made.bytes, &made.fields).unwrap();
    let again = parser.make(&Put::from(read.contents.root())).unwrap();
    assert_eq!((&again.bytes, again.others), (&made.bytes, vec![]));
    // What does not hold is that, however it was found.
    let unheld = parser.unheld(&made.bytes, &made.fields).unwrap();
    assert_eq!(made.unheld, unheld);
    // Code makes all that the reference makes.
    let gave_up = parser.wrote().gave_up;
    assert!(gave_up.is_empty(), "{gave_up:?}");
    let hex = made.bytes.iter().map(|byte| format!("{byte:02x}"));
    let unsaid = made.unsaid;
    let unsaid = unsaid.map(|Unsaid { count, path, at }| {
        let and = if path.is_empty() { "" } else { " of " };
        format!("({count} unsaid from {at}{and}{path})")
    });
    let others = made.others.iter();
    let others = others.map(|other| format!("{}: {}, not {}", other.path, other.is, other.given));
    let unheld = made.unheld.iter().map(|one| format!("({one})"));
    let not_so = made.not_so.iter().map(|one| format!("({one})"));
    let chosen = made.chosen.iter().map(|one| format!("({one})"));
    let unheld = unheld.chain(not_so).chain(chosen);
    let all = [hex.collect()].into_iter().chain(unsaid).chain(others);
    let all = all.chain(unheld);
    all.collect::<Vec<String>>().join(" ")
}

/// Holds what is made: each line is a description without its `meta`, as
/// the inside of one map, the values, and what [`made`] says with every
/// engine, then what it says when values may be worked out again.
#[track_caller]
fn makes(lines: &str) {
    table(lines, |cells| {
        let [part, values] = cells else {
            panic!("so many cells: {cells:?}");
        };
        let source = format!("{{meta: {{id: t, endian: be, encoding: ASCII}}, {part}}}");
        made_by_each(&parsers(&source), values)
    });
}

fn made_by_each(parsers: &[Parser; 3], values: &str) -> String {
    let [first, others @ ..] = parsers.each_ref().map(|parser| {
        let strict = made(parser, values, false);
        match made(parser, values, true) {
            same if same == strict => strict,
            adjusted => format!("{strict} / {adjusted}"),
        }
    });
    let is_same = others.iter().all(|other| *other == first);
    assert!(is_same, "{first}, and {others:?}");
    first
}

#[test]
fn composites_and_the_texts_in_a_file_are_written_from_their_values() {
    let lines = r#"
        names => {first: {text: ab}, second: {text: cde}} => 020061620500636465
        => {first: {text: ab}, second: {length: 5, text: cde}} => 020061620500636465
        => {first: {text: ab}, second: {length: 3, text: cde}} => second.length: 3 is given, and 5 follows from the rest / 020061620500636465 second.length: 5, not 3
        => {first: {text: ab}, second: {txt: cde}} => second.txt: the description has no such field
        lists => {numbers: {items: [1, 2]}, strings: {items: [{text: abc}, {text: ''}]}} => 02000000000100000002020003006162630000
        => {numbers: {items: []}, strings: {count: 2, items: [{text: abc}]}} => strings.count: 2 is given, and 1 follows from the rest / 000001000300616263 strings.count: 1, not 2
        => {numbers: {items: [1, -2]}, strings: {items: []}} => numbers.items[1]: -2 does not fit in u4be
        records => {point: {tag: 1, value: {x: 1, y: 2}}, bytes: {tag: 2, value: {items: [7, 8, 9]}}} => 01080001000000020000000205000300070809
        => {point: {tag: 1, value: {x: 1}}, bytes: {tag: 2, value: {items: []}}} => point.value.y: it is not given
        pairs => {small: {first: 1, second: 2}, great: {first: {is: {long: 3}}, second: {long: 4}}} => 0100020000000300000004
        => {small: {first: 256, second: 2}, great: {first: {is: {long: 3}}, second: {long: 4}}} => small.first: 256 does not fit in u1
        => {small: {first: 1, second: 2}, great: {first: {is: {long: a}}, second: {long: 4}}} => great.first.is.long: a whole number is asked for
        json => {body: {a: [1, true, null, 1.5, "x\n"], b: {}}, count: "73", after: 7} => 00247b2261223a5b312c747275652c6e756c6c2c312e352c22785c6e225d2c2262223a7b7d7d37333b07
        => {long: 4, body: [], count: "73", after: 7} => with these values the file would not be what the description says: at byte 4, in body, after body/list: found what must not be there
        => {long: 1, body: [], count: "73", after: 7} => long: 1 is given, and 2 follows from the rest / 00025b5d37333b07 long: 2, not 1
        => {body: 5, count: 73, after: 7} => count: the description has no way to write it
        => {body: 5, count: "7x", after: 7} => count: the description has no way to write it
        => {body: 5, count: "", after: 7} => count: the description has no way to write it
        => {body: {a: [.nan]}, count: "1", after: 7} => body.a[0]: the description has no way to write it
        => {count: "1", after: 7} => body: it is not given
        json of composites => {body: {a: [1, {b: c}], d: []}, count: "0", after: 0} => 001a7b2261223a5b312c7b2262223a2263227d5d2c2264223a5b5d7d303b00
        yaml => {body: {a: [1, {b: c}], d: e}, count: "0", after: 0} => 0013613a0a2d20310a2d20623a20630a643a20650a303b00
        lines => {body: {lines: [{line: ab}, {line: ""}], line: c}, count: "0", after: 0} => 000561620a0a63303b00
        => {body: {lines: [{line: "a\nb"}], line: c}, count: "0", after: 0} => body: the description has no way to write it
        "#;
    table(lines, |cells| {
        let [name, values] = cells else {
            panic!("so many cells: {cells:?}");
        };
        let library = holding::library(name);
        let parsers = Engine::ALL.map(|engine| Parser::new(&library, engine).unwrap());
        made_by_each(&parsers, values)
    });
}

/// The values of a file with what they do not say of it, which make it again.
fn made_whole(parser: &Parser, input: &[u8]) -> String {
    let Some(fields) = parser.fields(input).unwrap() else {
        return "it is not read".to_string();
    };
    let values = parser.data(input).unwrap().unwrap().json;
    let rest = parser.rest(input, &fields).unwrap();
    let text = given::whole(&values, &rest).unwrap();
    let given = given::values(&text).unwrap();
    let how = Making {
        rest: given.rest.as_ref(),
        adjust: false,
    };
    let made = parser.make_with(&given.values, &how).unwrap();
    assert_eq!(made.bytes, input, "{text}");
    text
}

/// The values of a file and what they do not say of it make it again, however
/// its texts are spelled.
#[test]
fn a_text_in_a_file_is_spelled_as_it_was() {
    let lines = r#"
        json => 000a '{"a": [1]}' '7;' 07 => {"long":10,"body":{"a":[1]},"count":"7","_unnamed3":"3b","after":7,"_rest":{"size":15,"written":{"body":["7b2261223a205b315d7d","7b2261223a5b315d7d"]}}}
        => 0005 '[1,2]' '7;' 07 => {"long":5,"body":[1,2],"count":"7","_unnamed3":"3b","after":7,"_rest":{"size":10}}
        => 000c '[ "'5c'u0061" ]' '7;' 07 => {"long":12,"body":["a"],"count":"7","_unnamed3":"3b","after":7,"_rest":{"size":17,"written":{"body":["5b20225c753030363122205d","5b2261225d"]}}}
        json of composites => 000e '{"a" :{"b":1}}' '7;' 07 => {"long":14,"body":{"a":{"b":1}},"count":"7","_unnamed3":"3b","after":7,"_rest":{"size":19,"written":{"body":["7b226122203a7b2262223a317d7d","7b2261223a7b2262223a317d7d"]}}}
        lines => 0003 'a' 0a 'b' '7;' 07 => {"long":3,"body":{"lines":[{"line":"a"}],"line":"b"},"count":"7","_unnamed3":"3b","after":7,"_rest":{"size":8}}
        yaml => 0007 'a:  1 ' 0a '7;' 07 => {"long":7,"body":{"a":1},"count":"7","_unnamed3":"3b","after":7,"_rest":{"size":12,"written":{"body":["613a202031200a","613a20310a"]}}}
        "#;
    table(lines, |cells| {
        let [name, input] = cells else {
            panic!("so many cells: {cells:?}");
        };
        let (library, input) = (holding::library(name), bytes(input));
        let [first, others @ ..] =
            Engine::ALL.map(|engine| made_whole(&Parser::new(&library, engine).unwrap(), &input));
        assert!(others.iter().all(|other| *other == first), "{others:?}");
        first
    });
}

#[test]
fn a_value_gives_the_bytes_of_its_field() {
    makes(
        "
        seq: [{id: n, type: s1}, {id: a, type: u1, repeat: expr, repeat-expr: n}] => {n: -3, a: []} => fd
        => {n: -3, a: [1]} => n: -3 is given, and 1 follows from the rest / 0101 n: 1, not -3
        seq: [{id: a, type: f4}] => {a: NaN} => 7fc00000
        seq: [{id: a, type: u1}, {id: b, type: s2le}, {id: c, type: f4}] => {a: 1, b: -2, c: 1.5} => 01feff3fc00000
        => {c: 1.5, b: 0x10, a: 255} => ff10003fc00000
        => {a: 256, b: 0, c: 0} => a: 256 does not fit in u1
        => {a: x, b: 0, c: 0} => a: a whole number is asked for
        => {a: 1, b: 2} => c: it is not given
        => {a: 1, b: 2, c: null} => c: it is not given
        => {a: 1, b: 2, c: 1e300} => c: 1e300 does not fit in f4be
        => {a: 1, b: 2, c: 1e-60} => c: 1e-60 does not fit in f4be
        => {a: 1, b: 2, c: 0.1} => 0102003dcccccd
        => {a: true, b: 2, c: 0} => a: a whole number is asked for
        => {a: 1, a: 2, b: 2, c: 0} => a: it is given twice
        => {a: 1, b: [2], c: 0} => b: a whole number is asked for
        => {a: 1, b: 2, c: 0, d: 1} => d: the description has no such field
        => [1, 2] => the values of a file are given by the names of its fields
        seq: [{id: a, type: b3}, {id: b, type: b1}, {id: c, type: b12}] => {a: 1, b: true, c: 1} => 3001
        seq: [{id: a, type: b3}, {id: b, type: u1}] => {a: 7, b: 1} => e001 (1 unsaid from 0)
        seq: [{id: a, type: b3}, {id: b, type: b13}], meta: {id: t, bit-endian: le, encoding: ASCII} => {a: 5, b: 1} => 0d00
        seq: [{id: a, type: b2, repeat: expr, repeat-expr: 3}, {id: b, type: b10}] => {a: [1, 2, 3], b: 1} => 6c01
        seq: [{id: k, type: u1, enum: k}, {id: a, type: u1, if: k == k::one}], enums: {k: {1: one, 2: two}} => {k: one, a: 5} => 0105
        => {k: {name: two, value: 2}} => 02
        => {k: {name: two, value: 1}, a: 5} => k: two is 2, and its value is said to be 1
        => {k: {name: six, value: 2}} => k: no value of it is named six
        => {k: 7} => 07
        => {k: 1, a: 5} => 0105
        => {k: two, a: 5} => a: it is given, and its condition does not hold: (k == k::one), where k is t::k::two
        => {k: three} => k: no value of it is named three
        seq: [{id: a, size: 2}, {id: t, type: str, size: 2}] => {a: beef, t: ab} => beef6162
        => {a: be, t: ab} => a would take 1 byte, and its size is 2: no field of the file says it
        => {a: xy, t: ab} => a: bytes are written in hexadecimal
        seq: [{id: a, type: a}], types: {a: {seq: [{id: b, type: u1}]}} => {a: {b: 7}} => 07
        => {a: 7} => a: it holds others: they are asked for
        seq: [{size: 1}, {id: a, type: u1}] => {_unnamed0: ff, a: 1} => ff01
        ## Numbers that follow one another, each told in its own way.
        seq: [{id: a, type: u2, repeat: expr, repeat-expr: 3}] => {a: [1, -2, 3]} => a[1]: -2 does not fit in u2be
        => {a: [1, 2, 65535]} => 00010002ffff
        => {a: [1, 0x10, 3]} => 000100100003
        => {a: [1, 65536, 3]} => a[1]: 65536 does not fit in u2be
        => {a: [1, two, 3]} => a[1]: a whole number is asked for
        seq: [{id: a, type: f4le, repeat: eos}] => {a: [1, -0.5, 1e2]} => 0000803f000000bf0000c842
        => {a: [1, 1e99]} => a[1]: 1e99 does not fit in f4le
        ",
    );
}

#[test]
fn what_is_not_given_and_follows_is_worked_out() {
    makes(
        r#"
        seq: [{id: n, type: u1}, {id: t, type: str, size: n}] => {t: abc} => 03616263
        => {n: null, t: abc} => 03616263
        => {n: 3, t: abc} => 03616263
        => {n: 7, t: abc} => n: 7 is given, and 3 follows from the rest / 03616263 n: 3, not 7
        => {n: 3} => t: it is not given
        => {n: 0} => 00
        seq: [{id: n, type: u1}, {id: b, size: n * 2 + 1}] => {b: 010203} => 01010203
        => {b: 0102} => b would take 2 bytes, and its size is 1: what says it cannot say that
        seq: [{id: n, type: u1}, {id: a, type: u2, repeat: expr, repeat-expr: n}] => {a: [1, 2, 3]} => 03000100020003
        => {a: []} => 00
        => {n: 1} => a: it is not given
        seq: [{id: m, contents: MZ}, {id: v, type: u1, valid: 5}, {id: w, type: u1, valid: {any-of: [1, 2]}}] => {w: 2} => 4d5a0502
        => {w: 3} => with these values the file would not be what the description says: at byte 4, after w: a check does not hold
        => {m: 4d5a, v: 5, w: 2} => 4d5a0502
        => {m: 4d5b, w: 2} => with these values the file would not be what the description says: at byte 0, in m: expected the bytes 4d 5a ("MZ"), found 4d 5b ("M[")
        => {v: 4, w: 2} => with these values the file would not be what the description says: at byte 3, after v: a check does not hold
        seq: [{id: p, type: u1}, {id: n, type: u1}], instances: {b: {pos: p, size: n}} => {b: abcd} => 0202abcd
        => {p: 4, b: abcd} => 04020000abcd (2 unsaid from 2)
        => {p: 1, b: 02cd} => b: another value says 0x00 where it says 0x02, at 1
        => {p: 1, b: 03cd} => b: another value says 0x00 where it says 0x03, at 1
        seq: [{id: a, type: r, repeat: eos}], types: {r: {seq: [{id: n, type: u1}, {id: b, type: b, size: n}]}, b: {seq: [{id: t, type: strz}, {id: r, size-eos: true}]}} => {a: [{b: {t: a, r: 01}}, {b: {t: bc, r: ''}}]} => 0361000103626300
        => {a: [{n: 5, b: {t: a, r: 01}}]} => a[0].b.r: 01 is given, and 010000 follows from the rest
        seq: [{id: n, type: u1}, {id: a, size: n, type: a}], types: {a: {seq: [{id: b, type: u1}]}} => {n: 3, a: {b: 7}} => 03070000 (2 unsaid from 1 of a)
        => {a: {b: 7}} => 0107
        seq: [{id: a, type: u1}], instances: {b: {value: a + 1}} => {a: 1, b: 2} => 01
        => {a: 1, b: 3} => b: 3 is given, and 2 follows from the rest / 01 b: 2, not 3
        "#,
    );
}

/// One that is not given is the least of those that do, and it is told: one
/// that is given stays when it does.
#[test]
fn what_is_divided_is_chosen_and_told() {
    makes(
        "
        seq: [{id: n, type: u1}, {id: t, type: str, size: n / 2}] => {t: abc} => 06616263 (n is 6, and any number up to 7 would do)
        => {n: 7, t: abc} => 07616263
        => {n: 8, t: abc} => n: 8 is given, and 6 follows from the rest / 06616263 n: 6, not 8 (n is 6, and any number up to 7 would do)
        => {t: ''} => 00 (n is 0, and any number up to 1 would do)
        ## Another says which.
        seq: [{id: n, type: u1}, {id: t, type: str, size: n / 2}, {id: r, size: n}] => {t: abc, r: '01020304050607'} => 0761626301020304050607
        seq: [{id: n, type: u1}, {id: t, type: str, size: n / 2}, {id: r, size: n / 3}] => {t: abcd, r: '010203'} => 0961626364010203
        => {t: abc, r: '0102'} => 066162630102 (n is 6, and any number up to 7 would do)
        seq: [{id: w, type: u1}, {id: h, type: u1}, {id: a, size: (w + 7) / 8 * h}] => {w: 9, a: '01020304'} => 090201020304
        => {h: 2, a: '01020304'} => 090201020304 (w is 9, and any number up to 16 would do)
        => {h: 3, a: '01020304'} => a would take 4 bytes, and its size is 0: what says it cannot say that
        => {a: '01020304'} => a would take 4 bytes, and its size is 0: what says it cannot say that
        ",
    );
}

/// One that was rounded is chosen by nobody.
#[test]
fn what_is_rounded_is_told_or_asked_for() {
    makes(
        "
        seq: [{id: n, type: u1}, {id: t, type: str, size: n & 0x0f}] => {t: abc} => 03616263 (n is 3, and only its bits 0xf follow from the rest)
        => {n: 0xa3, t: abc} => a3616263
        => {n: 0xa2, t: abc} => n: 0xa2 is given, and 163 follows from the rest / a3616263 n: 163, not 0xa2
        seq: [{id: n, type: u1}, {id: t, type: str, size: n & 0x0f}, {id: r, type: str, size: n >> 4}] => {t: abc, r: d} => 1361626364
        seq: [{id: n, type: b4}, {id: m, type: b4}, {id: t, type: str, size: n & 0x0f}] => {t: abc, m: 1} => 31616263
        seq: [{id: n, type: u1}, {id: a, size: (n + 3) & ~3}] => {a: '01020304'} => a would take 4 bytes, and its size is 0: several numbers would say it
        => {a: ''} => 00
        => {n: 2, a: '01020304'} => 0201020304
        => {n: 5, a: '01020304'} => a would take 4 bytes, and its size is 8: several numbers would say it
        seq: [{id: n, type: u1}, {id: a, size: n % 4}] => {a: ''} => n: it is not given
        => {n: 4, a: ''} => 04
        seq: [{id: n, type: u1}, {id: a, size: n}, {id: p, size: (4 - n % 4) % 4}] => {a: '01', p: '000000'} => 0101000000
        => {a: '01', p: '0000'} => p would take 2 bytes, and its size is 3: several numbers would say it
        ",
    );
}

/// A number that is not given is what its use as a truth says, when one alone
/// does: a flag above all.
#[test]
fn what_a_field_depends_on_follows_from_it() {
    makes(
        "
        seq: [{id: has, type: b1}, {id: r, type: b7}, {id: s, type: u1, if: has}] => {r: 0, s: 5} => 8005
        => {r: 0} => 00
        => {has: true, r: 0} => s: it is not given
        => {has: false, r: 0, s: 5} => s: it is given, and its condition does not hold: has, where has is false
        seq: [{id: v, type: u1}, {id: s, type: u1, if: v != 0}] => {} => 00
        => {s: 5} => s is there, and its condition does not hold: (v != 0), where v is 0: several numbers would say it
        => {v: 9, s: 5} => 0905
        seq: [{id: v, type: u1}, {id: s, type: u1, if: v == 3}] => {s: 5} => 0305
        => {} => v: it is not given
        seq: [{id: v, type: u1}, {id: s, type: u1, if: 255 <= v}] => {s: 5} => ff05
        => {v: 7} => 07
        ## One bit of others, which are told.
        seq: [{id: f, type: u1}, {id: a, type: u1, if: f & 1 == 1}, {id: b, type: u1, if: f & 0x10 != 0}] => {a: 7, b: 8} => 110708 (f is 17, and only its bits 0x11 follow from the rest)
        => {b: 8} => 1008 (f is 16, and only its bits 0x11 follow from the rest)
        => {f: 0x81, a: 7} => 8107
        seq: [{id: v, type: u1}, {id: f, type: b1}, {id: g, type: b7}, {id: s, type: u1, if: v >= 2 and f}] => {v: 3, g: 0, s: 5} => 038005
        => {v: 3, g: 0} => 0300
        => {v: 1, g: 0, s: 5} => s: it is given, and its condition does not hold: ((v >= 2) and f), where v is 1
        => {v: 1, g: 0} => f: it is not given
        seq: [{id: a, type: b1}, {id: b, type: b1}, {id: c, type: b6}, {id: s, type: u1, if: a or b}] => {c: 0} => 00
        => {c: 0, s: 5} => s is there, and its condition does not hold: (a or b), where a is false and b is false: several fields say it together
        => {a: false, c: 0, s: 5} => 4005
        seq: [{id: k, type: u1, enum: k}, {id: s, type: u1, if: k == k::two}], enums: {k: {1: one, 2: two}} => {s: 5} => 0205
        ## The size of another says it too.
        seq: [{id: n, type: u1}, {id: t, type: str, size: n}, {id: s, type: u1, if: n > 2}] => {t: abc, s: 5} => 0361626305
        => {t: ab, s: 5} => s is there, and its condition does not hold: (n > 2), where n is 2
        => {t: abc} => s is not there, and its condition holds: (n > 2), where n is 3
        ## What ends a list.
        seq: [{id: l, type: e, repeat: until, repeat-until: _.last}], types: {e: {seq: [{id: last, type: b1}, {id: v, type: b7}]}} => {l: [{v: 1}, {v: 2}]} => 0182
        => {l: [{v: 1}]} => 81
        => {l: []} => l: it has one element at least, for which _.last holds
        => {} => l: it is not given
        => {l: [{last: false, v: 1}]} => l[0] is the last, and what ends its list does not hold: _.last, where _.last is false
        seq: [{id: l, type: u1, repeat: until, repeat-until: _ == 0}] => {l: [1, 2, 0]} => 010200
        => {l: [1, 2]} => l[1] is the last, and what ends its list does not hold: (_ == 0), where _ is 2
        => {l: [0, 2, 0]} => l[0] is not the last, and what ends its list holds: (_ == 0), where _ is 0
        seq: [{id: l, type: u1, repeat: until, repeat-until: _io.eof}] => {l: [1, 2]} => 0102
        seq: [{id: l, type: u1, repeat: until, repeat-until: _io.eof}, {id: a, type: u1}] => {l: [1, 2], a: 3} => l[1] is the last, and what ends its list does not hold: _io.eof, where _io.eof is false
        ",
    );
}

/// A number in as many bytes as it takes is in the fewest that say it, when
/// it is not given.
#[test]
fn a_number_that_is_not_given_takes_the_fewest_bytes() {
    let rows = "
        seq: [{id: n, type: n}, {id: t, size: n.v}], types: {n: {seq: [{id: g, type: g, repeat: until, repeat-until: not _.more}],
          instances: {v: {value: 'g[0].v + (g.size > 1 ? g[1].v << 7 : 0) + (g.size > 2 ? g[2].v << 14 : 0)'}},
          types: {g: {seq: [{id: more, type: b1}, {id: v, type: b7}]}}}} => {t: bb} => 01bb
        => {t: ''} => 00
        => {t: X300} => ac02X300
        => {n: {g: [{v: 1}]}, t: bb} => 01bb
        => {n: {g: [{v: 1}, {v: 0}]}, t: bb} => 8100bb
        => {n: {g: [{v: 1}]}, t: X300} => t would take 300 bytes, and its size is 1: what says it cannot say that
        => {n: {g: []}, t: bb} => n.g: it has one element at least, for which (not _.more) holds
        ## What is not given after it is still what it was, once it is longer.
        seq: [{id: n, type: n}, {id: m, type: u1}, {id: k, type: u1}, {id: t, size: n.v}, {id: u, size: m}], types: {n: {seq: [{id: g, type: g, repeat: until, repeat-until: not _.more}],
          instances: {v: {value: 'g[0].v + (g.size > 1 ? g[1].v << 7 : 0)'}},
          types: {g: {seq: [{id: more, type: b1}, {id: v, type: b7}]}}}} => {k: 9, t: X300, u: cccc} => ac020209X300cccc
        => {t: X300, u: cccc} => k: it is not given
        ## Nothing says what it is.
        seq: [{id: l, type: e, repeat: until, repeat-until: _.last}], types: {e: {seq: [{id: last, type: b1}, {id: v, type: b7}]}} => {} => l: it is not given
        ";
    makes(&rows.replace("X300", &"bb".repeat(300)));
}

#[test]
fn an_instance_stands_where_its_position_says() {
    makes(
        "
        seq: [{id: a, type: u1}], instances: {b: {pos: _io.size - 2, type: u2}} => {a: 1, b: 2} => 010002
        seq: [{id: a, type: u1}], instances: {b: {pos: _io.size - 4, type: u2}, c: {pos: 3, type: u1}} => {a: 1, b: 2, c: 3} => 0100020300 (1 unsaid from 4)
        seq: [{id: a, type: s, size: 4}, {id: b, type: u1}], types: {s: {}}, instances: {c: {io: a._io, pos: 1, type: u2}} => {a: {}, b: 9, c: 258} => 0001020009 (2 unsaid from 0 of a)
        # What stands around it may say its bytes as well as what is in it.
        seq: [{id: a, type: s, size: 4}, {id: b, type: u1}], types: {s: {}}, instances: {c: {pos: 1, type: u2}} => {a: {}, b: 9, c: 258} => 0001020009 (2 unsaid from 0 of a)
        seq: [{id: a, type: s, size: 4}, {id: b, type: u1}], types: {s: {}}, instances: {c: {pos: 0, type: u4}} => {a: {}, b: 9, c: 16909060} => 0102030409
        seq: [{id: n, type: u1}, {id: a, type: s, size: n}, {id: b, type: u1}], types: {s: {}}, instances: {c: {io: a._io, pos: 1, type: u2}} => {a: {}, b: 9, c: 258} => 0300010209 (1 unsaid from 0 of a)
        => {n: 2, a: {}, b: 9, c: 258} => n: 2 is given, and 3 follows from the rest / 0300010209 (1 unsaid from 0 of a) n: 3, not 2
        => {n: 4, a: {}, b: 9, c: 258} => 040001020009 (2 unsaid from 0 of a)
        seq: [{id: a, type: s, size: 4}], types: {s: {seq: [{id: x, type: u1}]}}, instances: {c: {io: a._io, type: u2}} => {a: {x: 1}, c: 258} => c: no file that is read gives it
        seq: [{id: a, type: a}], types: {a: {instances: {b: {io: _root._io, pos: 1, type: u1}}}, r: {seq: [{id: x, type: u1}]}}, instances: {c: {pos: 0, type: r}} => {a: {b: 2}, c: {x: 1}} => 0102
        seq: [{id: n, type: u1}], instances: {b: {pos: 1, size: n, type: b}}, types: {b: {seq: [{id: r, size-eos: true}]}} => {b: {r: 0102}} => 020102
        ## So does a structure with a size of its own.
        seq: [{id: n, type: u1}, {id: a, type: s, size: n}], types: {s: {}, t: {seq: [{id: b, type: u1}]}}, instances: {c: {io: a._io, pos: 1, size: 2, type: t}} => {a: {}, c: {b: 7}} => 03000700 (2 unsaid from 0 of a)
        seq: [{id: a, type: a, size: 6}], types: {a: {seq: [{id: s, size-eos: true, type: s}], instances: {l: {io: s._io, pos: 0, type: r, repeat: eos}}}, s: {}, r: {seq: [{id: d, size: 2, type: s}], instances: {x: {io: d._io, pos: 1, type: u1}}}} => {a: {s: {}, l: [{d: {}, x: 1}, {d: {}, x: 2}, {d: {}, x: 3}]}} => 000100020003 (3 unsaid from 0 of a.l[0].d)
        ",
    );
}

/// One with no position stands where its stream does when it is first asked
/// for: before the field that asks, or once the sequence is written.
#[test]
fn an_instance_with_no_position_stands_where_it_is_asked_for() {
    makes(
        r#"
        ## Nothing asks while the sequence is written.
        seq: [{id: a, type: u1}], instances: {w: {type: u1}, x: {type: u2}} => {a: 1, w: 5, x: 1543} => 01050607
        => {a: 1, w: 5} => 0105
        => {a: 1, x: 1543} => w: it is not given
        seq: [{id: a, type: u1}], instances: {w: {type: u1, if: a == 1}, x: {type: u2}} => {a: 1, w: 5, x: 1543} => 01050607
        => {a: 2, x: 1543} => 020607
        => {a: 2, w: 5, x: 1543} => w: it is given, and its condition does not hold: (a == 1), where a is 2
        seq: [{id: a, type: u1}], instances: {w: {type: u1, repeat: expr, repeat-expr: a}, x: {type: u2}} => {a: 2, w: [5, 6], x: 1543} => 0205060607
        => {w: [5, 6], x: 1543} => 0205060607
        seq: [{id: a, type: u1}], instances: {w: {size: a}, x: {size-eos: true}} => {w: "0506", x: "07"} => 02050607
        seq: [{id: a, type: u1}], instances: {w: {type: p}, x: {type: p}}, types: {p: {seq: [{id: q, type: u1}]}} => {a: 1, w: {q: 5}, x: {q: 6}} => 010506
        seq: [{id: a, type: u1}, {id: b, type: p}], instances: {x: {type: u1}}, types: {p: {seq: [{id: q, type: u1}], instances: {y: {type: u1}}}} => {a: 1, b: {q: 5, y: 6}, x: 7} => 01050607
        ## A computed one asks in its turn.
        seq: [{id: a, type: u1}], instances: {v: {value: x + 1}, w: {type: u1}, x: {type: u1}} => {a: 1, w: 5, x: 6} => 010605
        => {a: 1, v: 7, w: 5, x: 6} => 010605
        ## What one at a position asks for: its condition leaves the stream after that, its position does not.
        seq: [{id: a, type: u1}], instances: {p: {pos: 3, if: w == 5, type: u1}, w: {type: u1}, x: {type: u1}} => {a: 1, p: 7, w: 5, x: 6} => 01050607
        seq: [{id: a, type: u1}], instances: {p: {pos: w, type: u1}, w: {type: u1}, x: {type: u1}} => {a: 1, p: 7, w: 2, x: 2} => 010207
        => {a: 1, p: 7, x: 2} => x: another value says 0x00 where it says 0x02, at 1
        => {a: 1, p: 7, w: 2, x: 3} => x: another value says 0x02 where it says 0x03, at 1
        ## A field of the sequence asks.
        seq: [{id: a, type: u1}, {id: b, type: u1, if: w == 5}], instances: {w: {type: u1}} => {a: 1, b: 6, w: 5} => 010506
        => {a: 1, w: 4} => 0104
        => {a: 1, b: 6} => 010506
        => {a: 1, b: 6, w: 4} => b: it is given, and its condition does not hold: (w == 5), where w is 4
        seq: [{id: a, type: u1}, {id: b, type: u1, if: w == 5 and _io.pos == 2}], instances: {w: {type: u1}} => {a: 1, b: 6, w: 5} => 010506
        seq: [{id: a, type: u1}, {id: b, type: u1, if: x == 5}], instances: {w: {type: u1}, x: {type: u1}} => {a: 1, b: 6, w: 7, x: 5} => 01050607
        seq: [{id: a, type: u1}, {id: b, type: u1, if: x + w == 11}], instances: {w: {type: u1}, x: {type: u1}} => {a: 1, b: 7, w: 6, x: 5} => 01050607
        seq: [{id: a, type: u1}, {id: b, type: u1, if: v == 6}], instances: {v: {value: x + 1}, w: {type: u1}, x: {type: u1}} => {a: 1, b: 6, w: 7, x: 5} => 01050607
        seq: [{id: a, type: u1}, {id: b, type: u1, if: w == 5}, {id: c, type: u1, if: x == 6}], instances: {w: {type: u1}, x: {type: u1}} => {a: 1, b: 7, c: 8, w: 5, x: 6} => 0105070608
        seq: [{id: a, type: u1}, {id: b, type: b4, if: w == 5}, {id: c, type: b4}], instances: {w: {type: u1}} => {a: 1, b: 6, c: 7, w: 5} => 010567
        seq: [{id: a, type: u1}, {id: b, type: u1, repeat: expr, repeat-expr: w}], instances: {w: {type: u1}} => {a: 1, b: [6, 7], w: 2} => 01020607
        => {a: 1, b: [6, 7]} => 01020607
        seq: [{id: a, type: u1}, {id: b, size: w}], instances: {w: {type: u1}} => {a: 1, b: "060708"} => 0103060708
        => {a: 1, b: "060708", w: 2} => w: 2 is given, and 3 follows from the rest / 0103060708 w: 3, not 2
        seq: [{id: a, type: u1}, {id: b, type: {switch-on: w, cases: {5: u2, _: u1}}}], instances: {w: {type: u1}} => {a: 1, b: 1543, w: 5} => 01050607
        seq: [{id: a, type: u1}, {id: b, type: p(w)}], instances: {w: {type: u1}}, types: {p: {params: [{id: n, type: u1}], seq: [{id: c, type: u1, if: n == 5}]}} => {a: 1, b: {c: 6}, w: 5} => 010506
        ## One that may ask.
        seq: [{id: a, type: u1}, {id: b, type: u1, if: a == 1 and w == 5}, {id: c, type: u1}], instances: {w: {type: u1}, x: {type: u1}} => {a: 1, b: 6, c: 8, w: 5, x: 7} => 0105060807
        => {a: 2, c: 8, w: 5, x: 7} => 02080507
        ## Those of elements, and what stands around asks.
        seq: [{id: a, type: p, repeat: expr, repeat-expr: 2}], types: {p: {seq: [{id: q, type: u1}, {id: c, type: u1, if: w == 5}], instances: {w: {type: u1}}}} => {a: [{q: 1, c: 6, w: 5}, {q: 2, w: 7}]} => 0105060207
        seq: [{id: a, type: p, size: 3, repeat: expr, repeat-expr: 2}], types: {p: {seq: [{id: q, type: u1}], instances: {w: {type: u1}, x: {type: u1}}}} => {a: [{q: 1, w: 5, x: 6}, {q: 2, w: 5, x: 7}]} => 010506020507
        seq: [{id: a, type: p}, {id: c, type: u1, if: a.w == 5}], types: {p: {seq: [{id: q, type: u1}], instances: {w: {type: u1}}}} => {a: {q: 1, w: 5}, c: 6} => 010506
        seq: [{id: a, type: p, size: 2}, {id: c, type: u1, if: a.w == 5}], types: {p: {seq: [{id: q, type: u1}], instances: {w: {type: u1}}}} => {a: {q: 1, w: 5}, c: 6} => 010506
        ## The order of the bytes.
        seq: [{id: a, type: p}], types: {p: {meta: {endian: {switch-on: w, cases: {1: le, _: be}}}, seq: [{id: q, type: u2}], instances: {w: {type: u1}}}} => {a: {q: 1543, w: 1}} => 010706
        "#,
    );
}

/// The same of the values of a file, with what they do not say of it.
#[test]
fn what_has_no_position_is_where_it_was() {
    let lines = r#"
        seq: [{id: a, type: u1}], instances: {w: {type: u1}, x: {type: u2}} => 01 05 0607 08 => {"a":1,"w":5,"x":1543,"_rest":{"size":5,"after":"08"}}
        seq: [{id: a, type: u1}, {id: b, type: u1, if: x == 5}], instances: {w: {type: u1}, x: {type: u1}} => 01 05 06 07 0809 => {"a":1,"b":6,"w":7,"x":5,"_rest":{"size":6,"after":"0809"}}
        seq: [{id: a, type: p}, {id: c, type: u1, if: a.w == 5}], types: {p: {seq: [{id: q, type: u1}], instances: {w: {type: u1}}}} => 01 05 06 07 => {"a":{"q":1,"w":5},"c":6,"_rest":{"size":4,"after":"07"}}
        seq: [{id: a, type: p, size: 4}, {id: c, type: u1}], types: {p: {seq: [{id: q, type: u1}, {id: r, type: u1, if: w == 5}], instances: {w: {type: u1}}}} => 01 05 06 07 08 => {"a":{"q":1,"r":6,"w":5,"_rest":{"after":"07"}},"c":8,"_rest":{"size":5}}
        "#;
    table(lines, |cells| {
        let [part, input] = cells else {
            panic!("so many cells: {cells:?}");
        };
        let source = format!("{{meta: {{id: t, endian: be, encoding: ASCII}}, {part}}}");
        let input = bytes(input);
        let [first, others @ ..] = parsers(&source).map(|parser| made_whole(&parser, &input));
        assert!(others.iter().all(|other| *other == first), "{others:?}");
        first
    });
}

#[test]
fn an_end_and_a_room_are_filled() {
    makes(
        "
        seq: [{id: a, type: strz}, {id: b, type: u1}] => {a: ab, b: 1} => 61620001
        seq: [{id: a, type: strz, encoding: UTF-16LE}, {id: b, type: u1}] => {a: ab, b: 1} => 61006200000001
        seq: [{id: a, type: str, terminator: 0x3b, include: true}, {id: b, type: u1}] => {a: ab;, b: 1} => 61623b01
        seq: [{id: a, type: str, terminator: 0x3b, consume: false}, {id: b, type: u1}] => {a: ab, b: 0x3b} => 61623b
        => {a: ab, b: 1} => with these values the file would not be what the description says: at byte 3, after a: the end comes too soon: 1 byte wanted, 0 left
        seq: [{id: a, type: a, size: 4}], types: {a: {seq: [{id: b, type: strz, eos-error: false}]}} => {a: {b: abcd}} => 61626364
        => {a: {b: abc}} => 61626300
        => {a: {b: ab}} => 61620000 (1 unsaid from 3 of a)
        seq: [{id: a, type: str, size: 4, terminator: 0}] => {a: ab} => 61620000
        => {a: abcd} => 61626364
        => {a: abcde} => a would take 5 bytes, and its size is 4: no field of the file says it
        seq: [{id: a, type: str, size: 4, pad-right: 0x20}] => {a: ab} => 61622020
        => {a: 'ab '} => a: it would end before its end, at a terminator or as padding
        seq: [{id: a, type: a, size: 4, pad-right: 0x2e}], types: {a: {seq: [{id: b, type: u1}]}} => {a: {b: 1}} => 012e2e2e
        seq: [{id: a, type: str, encoding: UTF-8, size-eos: true}] => {a: é} => c3a9
        seq: [{id: a, type: str, size-eos: true}] => {a: é} => a: ASCII does not write this text in one way
        ",
    );
}

#[test]
fn what_is_chosen_is_written_as_its_case_says() {
    makes(
        "
        seq: [{id: k, type: u1}, {id: n, type: u1}, {id: v, size: n, type: {switch-on: k, cases: {1: a, 2: u2}}}], types: {a: {seq: [{id: b, type: u1}]}} => {k: 1, v: {b: 7}} => 010107
        => {k: 2, v: 258} => 02020102
        => {k: 2, n: 5, v: 258} => 02050102 (v: its size is said to be 5, and is 2)
        => {k: 3, v: 0102} => 03020102
        => {v: 0102} => v: its type is not known: unknown name `k`
        => {k: 1, v: 0102} => v: it holds others: they are asked for
        seq: [{id: v, type: a(3)}], types: {a: {params: [{id: n, type: u1}], seq: [{id: b, size: n}]}} => {v: {b: 010203}} => 010203
        => {v: {b: 0102}} => v.b would take 2 bytes, and its size is 3: no field of the file says it
        seq: [{id: o, type: str, size: 2}, {id: a, type: a}], meta: {id: t, encoding: ASCII}, types: {a: {meta: {endian: {switch-on: _root.o, cases: {'\"II\"': le, _: be}}}, seq: [{id: b, type: u2}]}} => {o: II, a: {b: 1}} => 49490100
        => {o: MM, a: {b: 1}} => 4d4d0001
        ",
    );
}

#[test]
fn what_is_decoded_is_encoded() {
    makes(
        "
        seq: [{id: n, type: u1}, {id: b, size: n, process: xor(0x0f)}] => {b: '0102'} => 020e0d
        seq: [{id: k, size: 2}, {id: b, size: 3, type: b, process: xor(k)}], types: {b: {seq: [{id: t, type: str, size-eos: true}]}} => {k: ff00, b: {t: abc}} => ff009e629c
        seq: [{id: b, size-eos: true, process: rol(3)}] => {b: '0102'} => 2040
        seq: [{id: n, type: u2}, {id: b, size: n, process: zlib}] => {b: '00000000000000000000'} => 000b789c6360800100000a0001
        ",
    );
}

/// The values of a file and what they do not say of it, as text, make the
/// file to the last byte: with every engine, and only with these values.
#[test]
fn what_no_value_says_makes_the_file_the_same() {
    let source = "{meta: {id: t, endian: be, encoding: ASCII}, seq: [{id: n, type: u1}, \
                  {id: z, size: n, process: zlib}, {id: s, size: 4, type: s}], \
                  types: {s: {seq: [{id: b, type: u1}]}}, \
                  instances: {e: {pos: _io.size - 1, type: u1}}}";
    // Compressed in a way that no encoder of ours has: stored.
    let input = bytes("0d 7801 01 0200fdff 6162 012600c4 05 060708 '...' 09");
    for parser in parsers(source) {
        let parsed = parser
            .fields(&input)
            .unwrap()
            .expect("a file as it is said");
        let data = parser.data(&input).unwrap().unwrap().json;
        let whole = given::whole(&data, &parser.rest(&input, &parsed).unwrap()).unwrap();
        let with = |data: &str| {
            let given = given::values(data).unwrap();
            let how = Making {
                rest: given.rest.as_ref(),
                adjust: false,
            };
            let made = parser.make_with(&given.values, &how);
            made.map(|made| made.bytes).map_err(|why| why.to_string())
        };
        assert_eq!(with(&whole).as_deref(), Ok(&input[..]), "{whole}");
        // It stays when a value is another one.
        let other = with(&whole.replace("\"b\":5", "\"b\":6"));
        let mut changed = input.clone();
        let at = input.iter().position(|byte| *byte == 5).unwrap();
        changed[at] = 6;
        assert_eq!(other, Ok(changed), "{whole}");
        // Alone, they say less than the file has.
        let alone = parser.make(&given::values(&data).unwrap().values);
        let why = "n: 13 is given, and 10 follows from the rest";
        assert_eq!(alone.unwrap_err().to_string(), why);
    }
}

/// Checksums, lengths and what else a description says that a field is.
#[test]
fn what_a_relation_says_is_worked_out() {
    makes(
        "
        seq: [{id: a, size: 2}, {id: c, type: u1, -relation: {checksum: sum, field: a}}] => {a: '0102'} => 010203
        => {a: '0102', c: 3} => 010203
        => {a: '0102', c: 4} => c: 4 is given, and 3 follows from the rest / 010203 c: 3, not 4
        ## Bytes and digits have the place that their size says.
        seq: [{id: a, type: u1}, {id: c, size: 16, -relation: {checksum: md5, field: a}}] => {a: 1} => 0155a54008ad1ba589aa210d2629c1df41
        => {a: 1, c: 00000000000000000000000000000000} => c: 00000000000000000000000000000000 is given, and 55a54008ad1ba589aa210d2629c1df41 follows from the rest / 0155a54008ad1ba589aa210d2629c1df41 c: 55a54008ad1ba589aa210d2629c1df41, not 00000000000000000000000000000000
        seq: [{id: a, type: u1}, {id: c, type: str, size: 4, -relation: {checksum: sum, field: a, base: 8}}] => {a: 255} => ff30333737
        => {a: 255, c: '377 '} => ff33373720
        => {a: 255, c: '0376'} => c: 0376 is given, and 0377 follows from the rest / ff30333737 c: 0377, not 0376
        seq: [{id: a, type: u1}, {id: c, type: strz, -relation: {checksum: sum, field: a, base: 8}}] => {a: 255} => c: it is not given
        seq: [{id: a, type: u1}, {id: c, type: b4, -relation: {value: a & 15}}, {id: d, type: b4}] => {a: 0x35, d: 1} => 3551
        ## With the sizes that it is over, whichever is missing.
        seq: [{id: n, type: u1}, {id: a, size: n}, {id: c, type: u1, -relation: {checksum: sum, first: n, last: a}}] => {a: '0102'} => 02010205
        => {a: '0102', c: 5} => 02010205
        => {a: '0102', n: 3} => n: 3 is given, and 2 follows from the rest / 02010205 n: 2, not 3
        seq: [{id: n, type: u1, -relation: {len: a}}, {id: a, size-eos: true}] => {a: '010203'} => 03010203
        => {a: '010203', n: 2} => n: 2 is given, and 3 follows from the rest / 03010203 n: 3, not 2
        ## One over another, and over what is decoded.
        seq: [{id: d, type: u1, -relation: {checksum: sum, field: c}}, {id: a, size: 2, process: xor(0xff), type: a}, {id: c, type: u1, -relation: {checksum: sum, field: a, value: '_[0] & 0xff'}}],
          types: {a: {seq: [{id: b, type: u1}, {id: e, type: u1, -relation: {checksum: sum, field: b}}]}} => {a: {b: 1}} => fcfefefc
        ## Those of a list, and one that is a list.
        seq: [{id: l, type: l, repeat: eos}], types: {l: {seq: [{id: b, type: u1}, {id: c, type: u1, -relation: {checksum: sum, field: b}}]}} => {l: [{b: 1}, {b: 2, c: 2}, {b: 3}]} => 010102020303
        => {l: [{b: 1}, {b: 2, c: 3}]} => l[1].c: 3 is given, and 2 follows from the rest / 01010202 l[1].c: 2, not 3
        seq: [{id: n, type: u2, repeat: expr, repeat-expr: 2, -relation: {value: 'b[_index]'}}, {id: b, type: u1, repeat: expr, repeat-expr: 2}] => {n: [1, 2], b: [1, 2]} => 000100020102
        => {n: [1, 3], b: [1, 2]} => n[1]: 3 is given, and 2 follows from the rest / 000100020102 n[1]: 2, not 3
        ## Where it is not stated, or not known, nothing says it.
        seq: [{id: a, type: u1}, {id: c, type: u1, -relation: {checksum: sum, field: a, if: a != 0}}] => {a: 0} => c: it is not given
        => {a: 0, c: 7} => 0007
        seq: [{id: a, type: u1}, {id: c, type: u1, -relation: {checksum: unknown, field: a}}] => {a: 1} => c: what it has to be cannot be worked out: unsupported checksum: nothing here says how to work it out
        => {a: 1, c: 7} => 0107 (c: what it should be cannot be worked out: unsupported checksum: nothing here says how to work it out)
        ## Whatever the order in which an engine finds the fields.
        seq: [{id: a, type: u1, if: b != 0}, {id: c, type: u1, -relation: {checksum: unknown, field: a}}], instances: {b: {pos: 2, type: u1}} => {a: 1, c: 2, b: 3} => 010203 (c: what it should be cannot be worked out: unsupported checksum: nothing here says how to work it out)
        ## What says it cannot.
        seq: [{id: a, size: 2}, {id: c, type: u1, -relation: {checksum: sum, field: a}}] => {a: ffff} => c: 510 does not fit in u1
        ## Another says it too.
        seq: [{id: n, type: u1, -relation: {len: b}}, {id: a, size: n}, {id: b, size: 2}] => {a: '010203', b: '0405'} => n is asked to be 3 by what uses it, and 2 by its relation
        ",
    );
}

#[test]
fn what_no_value_says_is_as_it_is_printed_or_refused() {
    let hash = "00".repeat(32);
    let one = |rest: &str| given::values(&format!("{{a: 1, l: [1, 2], c: 9, _rest: {rest}}}"));
    let good = format!(
        "{{size: 3, gaps: [10, '10', []], after: [4, '05'], written: {{a: ['01', '02'], 'l[1]': ['03', '04']}}, unheld: {{c: ['9', '\"8']}}, \
         of: '{hash}', bytes: [{{at: 1, bytes: 'ff'}}, {{at: 2, over: 0, bytes: 'fe'}}]}}"
    );
    let given = one(&good).unwrap();
    let whole = r#"{"a":1,"l":[1,2],"c":9,"_rest":{"size":3,"gaps":[10,"10",[]],"after":[4,"05"],"written":{"a":["01","02"],"l[1]":["03","04"]},"unheld":{"c":["9","\"8"]},"of":"HASH","bytes":[{"at":1,"bytes":"ff"},{"at":2,"over":0,"bytes":"fe"}]}}"#;
    let again = given::whole(r#"{"a":1,"l":[1,2],"c":9}"#, &given.rest.unwrap());
    assert_eq!(again, Some(whole.replace("HASH", &hash)));
    for (from, to) in [
        ("size: 3", "size: x"),
        ("'10'", "'1'"),
        ("'10'", "'+1'"),
        ("10,", "x,"),
        ("after: [4", "after: [[4]"),
        ("after: [4, '05']", "after: {a: 4}"),
        ("{a:", "{b:"),
        ("'01', ", ""),
        ("l[1]", "l[x]"),
        ("at: 1", "at: x"),
        ("00", ""),
        ("size", "sizes"),
        ("'9', ", ""),
        ("unheld", "unhold"),
    ] {
        assert!(good.contains(from));
        let why = one(&good.replacen(from, to, 1)).unwrap_err();
        assert_eq!(why, "_rest: not as parse prints it", "{from}");
    }
    let why = given::values("{[1]: 2}").unwrap_err();
    assert_eq!(why, "a name is asked for, and not what holds others");
}
