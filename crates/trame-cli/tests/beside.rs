//! What no value says of a file stands with the structure that it is of: it
//! goes where the structure goes when the values are changed.

use trame_cli::{Engine, Making, Parser, given};
use trame_core::hash::Hash;
use trame_core::model::known;
use trame_testing::drawn::{Choices, drawn};
use trame_testing::engines::parsers;
use trame_testing::tables::{bytes, table};

/// The values of a file with what they do not say, as they are printed.
fn whole(parser: &Parser, input: &[u8]) -> String {
    let fields = parser.fields(input).unwrap().expect("a file as it is said");
    let values = parser.data(input).unwrap().unwrap().json;
    let rest = parser.rest(input, &fields).unwrap();
    given::whole(&values, &rest).expect("a structure")
}

/// The file that a text makes, and what is told: what is left out, then what
/// is another value than what is given.
fn made(parser: &Parser, text: &str, adjust: bool) -> Result<(Vec<u8>, Vec<String>), String> {
    let given = given::values(text)?;
    let how = Making {
        rest: given.rest.as_ref(),
        adjust,
    };
    let made = parser.make_with(&given.values, &how);
    let made = made.map_err(|why| why.to_string())?;
    // Its own values make it again.
    let again = given::values(&whole(parser, &made.bytes)).unwrap();
    let how = Making {
        rest: again.rest.as_ref(),
        adjust: false,
    };
    let again = parser.make_with(&again.values, &how).unwrap();
    assert_eq!(again.bytes, made.bytes, "{text}");
    // What does not hold is that, however it was found.
    let unheld = parser.unheld(&made.bytes, &made.fields).unwrap();
    assert_eq!(made.unheld, unheld, "{text}");
    // Code makes all that the reference makes.
    let gave_up = parser.wrote().gave_up;
    assert!(gave_up.is_empty(), "{gave_up:?} for {text}");
    let told = made.dropped.iter().map(|one| one.told(given::REST));
    let unsaid = made.unsaid.iter();
    let unsaid =
        unsaid.map(|one| format!("{} unsaid from {} in `{}`", one.count, one.at, one.path));
    let unheld = made.unheld.iter();
    let unheld = unheld.map(|one| format!("does not hold: {one}"));
    let not_so = made.not_so.iter();
    let not_so = not_so.map(|one| format!("does not hold: {one}"));
    let told = told.chain(unsaid).chain(unheld).chain(not_so);
    let others = made.others.iter();
    let others = others.map(|other| format!("{}: {}, not {}", other.path, other.is, other.given));
    Ok((made.bytes, told.chain(others).collect()))
}

/// Boxes with a length of their own: three bits that a value says and five
/// that none does, a byte, two bytes that nothing says, a byte that is said,
/// and what follows it.
const BOXES: &str = "
meta: {id: boxes, encoding: ASCII}
seq:
  - {id: n, type: u1}
  - {id: boxes, type: box, repeat: expr, repeat-expr: n}
types:
  box:
    seq: [{id: long, type: u1}, {id: body, size: long, type: body}]
  body:
    seq: [{id: v, type: b3}, {id: w, type: u1}]
    instances: {far: {pos: 4, type: u1}}
";

/// A box, as bytes and as what is printed of it.
fn a_box(choices: &mut Choices) -> Vec<u8> {
    let after = choices.below(4);
    let mut all = vec![5 + after as u8];
    all.extend((0..5 + after).map(|_| match choices.one_in(3) {
        true => 0,
        false => choices.byte(),
    }));
    all
}

#[test]
fn what_no_value_says_follows_its_structure() {
    let parsers = parsers(BOXES);
    drawn(300, 40, |choices| {
        let mut boxes: Vec<Vec<u8>> = (0..choices.below(5)).map(|_| a_box(choices)).collect();
        let tail = choices.bytes(3);
        let file = |boxes: &[Vec<u8>]| [&[boxes.len() as u8], &boxes.concat()[..], &tail].concat();
        let input = file(&boxes);
        let text = whole(&parsers[2], &input);
        let mut parts = text.split(r#"{"long":"#);
        let _ = parts.next();
        let mut parts: Vec<String> = parts.map(|part| format!(r#"{{"long":{part}"#)).collect();
        let end = match parts.last_mut() {
            Some(last) => {
                let end = last.find("],\"_rest\":{\"size\"").unwrap();
                last.split_off(end)
            }
            None => text[text.find(']').unwrap()..].to_string(),
        };
        for part in &mut parts {
            let long = part.trim_end_matches(',').len();
            part.truncate(long);
        }
        for _ in 0..choices.below(4) {
            if boxes.is_empty() {
                break;
            }
            let (at, other) = (choices.below(boxes.len()), choices.below(boxes.len()));
            match choices.below(4) {
                0 => {
                    boxes.remove(at);
                    parts.remove(at);
                }
                1 => {
                    boxes.insert(other, boxes[at].clone());
                    parts.insert(other, parts[at].clone());
                }
                2 => {
                    boxes.swap(at, other);
                    parts.swap(at, other);
                }
                _ => {
                    let (old, new) = (boxes[at][2], choices.byte());
                    boxes[at][2] = new;
                    let to = format!(r#""w":{new},"#);
                    parts[at] = parts[at].replacen(&format!(r#""w":{old},"#), &to, 1);
                }
            }
        }
        let text = format!(r#"{{"n":{},"boxes":[{}{end}"#, boxes.len(), parts.join(","));
        // The length that is given is that of the file as it is now.
        let (was, is) = (input.len(), file(&boxes).len());
        let size = |long: usize| format!(r#""_rest":{{"size":{long}"#);
        let now = text.replacen(&size(was), &size(is), 1);
        for parser in &parsers {
            let made_now = made(parser, &now, false);
            assert_eq!(made_now, Ok((file(&boxes), vec![])), "{now}");
            // The one that it had is refused, or left out and told.
            let mut told = vec![];
            if was != is {
                let why = match was < is {
                    true => "which of them go is not said",
                    false => "what follows them is not said",
                };
                let bytes = if is == 1 { "byte" } else { "bytes" };
                let why = format!("{was} is given, and the values make {is} {bytes}: {why}");
                let refused = Err(format!("_rest.size: {why}"));
                assert_eq!(made(parser, &text, false), refused, "{text}");
                told.push(format!("_rest: its size: {why}"));
            }
            let made = made(parser, &text, true);
            assert_eq!(made, Ok((file(&boxes), told)), "{text}");
        }
    });
}

/// Holds what comes of changes: each line is a description without its
/// `meta`, a file, the changes of what is printed of it as `this -> that`,
/// and the file that it makes, or why there is none and what there is when
/// what does not go with the values is left out.
#[track_caller]
fn makes(lines: &str) {
    table(lines, |cells| {
        let [description, file, changes] = cells else {
            panic!("a line has a description, a file, changes and what they make");
        };
        let source = format!("{{meta: {{id: t, endian: le, encoding: ASCII}}, {description}}}");
        let shown = |made: Result<(Vec<u8>, Vec<String>), String>| {
            let (bytes, told) = made?;
            let hex = bytes.iter().map(|byte| format!("{byte:02x}")).collect();
            let all: Vec<String> = [hex].into_iter().chain(told).collect();
            Ok::<String, String>(all.join(", "))
        };
        let input = bytes(file);
        let all = parsers(&source).map(|parser| {
            let mut text = whole(&parser, &input);
            let (same, told) = made(&parser, &text, false).unwrap();
            assert_eq!(same, input);
            let unheld = |one: &String| one.starts_with("does not hold: ");
            assert!(told.iter().all(unheld), "{told:?}");
            for change in changes.split(" ; ").filter(|change| !change.is_empty()) {
                let (from, to) = change.split_once("->").expect("this -> that");
                let (from, to) = (from.trim(), to.trim());
                assert_eq!(text.matches(from).count(), 1, "{from} in {text}");
                text = text.replace(from, to);
            }
            if changes.is_empty() {
                return text.replace("=>", "= >");
            }
            match shown(made(&parser, &text, false)) {
                Ok(made) => made,
                Err(why) => match shown(made(&parser, &text, true)) {
                    Ok(made) => format!("{why} / {made}"),
                    Err(again) => format!("{why} / {again}"),
                },
            }
        });
        assert!(all.iter().all(|one| *one == all[0]), "{all:?}");
        let [one, ..] = all;
        one
    });
}

#[test]
fn it_is_printed_with_the_structure_it_is_of() {
    makes(
        r#"
        seq: [{id: a, type: u1}] => 01 02 03 => => {"a":1,"_rest":{"size":3,"after":"0203"}}
        seq: [{id: a, type: u1}] => 01 02 00*15 03 00*16 04 00*17 => => {"a":1,"_rest":{"size":52,"after":["0200000000000000000000000000000003",16,"04",17]}}
        seq: [{id: a, type: u1}] => 01 00*16 03 => => {"a":1,"_rest":{"size":18,"after":[16,"03"]}}
        seq: [{id: a, type: u1}] => 01 00 03 00 => => {"a":1,"_rest":{"size":4,"after":"000300"}}
        seq: [{id: a, type: u1}] => 01 00 00 => => {"a":1,"_rest":{"size":3,"after":2}}
        seq: [{id: a, type: u1}] => 01 => => {"a":1,"_rest":{"size":1}}
        seq: [{id: a, type: b3}, {id: b, type: u1}, {id: c, type: b4}] => ff 01 1f => => {"a":7,"b":1,"c":1,"_rest":{"size":3,"gaps":["1f","0f"]}}
        seq: [{id: n, type: u1}, {id: s, size: n, type: s}, {id: t, size: 2, type: s}], types: {s: {seq: [{id: b, type: u1}]}} => 03 01 0203 04 00 => => {"n":3,"s":{"b":1,"_rest":{"after":"0203"}},"t":{"b":4,"_rest":{"after":1}},"_rest":{"size":6}}
        seq: [{id: z, size: 15, process: zlib, type: s}], types: {s: {seq: [{id: b, type: u1}]}} => 7801 01 0400fbff 05060708 0040001b => => {"z":{"b":5,"_rest":{"after":"060708"}},"_rest":{"size":15,"encoded":[{"of":"5c8f09cfd74330a20726faee4f2173ced180e3f5a161edb95ff3c0b967c8dab7","bytes":"7801010400fbff050607080040001b"}]}}
        ## Another structure takes its bytes: they are with that one.
        seq: [{id: a, size: 4, type: s}], types: {s: {seq: [{id: b, type: u1}, {id: t, type: s2}]}, s2: {seq: [{id: c, type: u1}], instances: {d: {pos: 3, type: u1}}}} => 01020304 05 => => {"a":{"b":1,"t":770,"_rest":{"after":"04"}},"_rest":{"size":5,"after":"05"}}
        ## What is spelled otherwise than values of its worth are.
        seq: [{id: a, type: strz, size: 5}, {id: f, type: f4}, {id: l, type: f4, repeat: expr, repeat-expr: 2}] => 6162004142 0100c07f 0000803f 0200c0ff => => {"a":"ab","f":"NaN","l":[1,"NaN"],"_rest":{"size":17,"written":{"a":["6162004142","6162000000"],"f":["0100c07f","0000c07f"],"l[1]":["0200c0ff","0000c07f"]}}}
        seq: [{id: n, type: u1}, {id: s, size: 6, type: s}, {id: l, repeat: eos, size: 3, type: s}], types: {s: {seq: [{id: b, type: strz, size: 3}]}} => 03 610062 040506 630064 650000 => => {"n":3,"s":{"b":"a","_rest":{"after":"040506","written":{"b":["610062","610000"]}}},"l":[{"b":"c","_rest":{"written":{"b":["630064","630000"]}}},{"b":"e"}],"_rest":{"size":13}}
        "#,
    );
}

#[test]
fn it_goes_where_the_structure_goes() {
    makes(
        r#"
        seq: [{id: a, type: u1}] => 01 02 03 => "a":1 -> "a":9 => 090203
        ## The file may be of another length, when that is the one that is given
        ## for it, or none is: the one that it had is refused, or left out and
        ## told.
        seq: [{id: n, type: u1}, {id: s, size: n, type: s}, {id: t, type: u1}], types: {s: {seq: [{id: b, type: u1}]}} => 03 01 0203 04 05 => "b":1 -> "b":9 => 030902030405
        => 03 01 0203 04 05 => "0203" -> "020304" ; "n":3 -> "n":4 ; "size":6 -> "size":7 => 04010203040405
        => 03 01 0203 04 05 => "0203" -> "020304" ; "n":3 -> "n":4 ; "size":6, ->  => 04010203040405
        => 03 01 0203 04 05 => "0203" -> "020304" ; "n":3 -> "n":4 => _rest.size: 6 is given, and the values make 7 bytes: which of them go is not said / 04010203040405, _rest: its size: 6 is given, and the values make 7 bytes: which of them go is not said
        => 03 01 0203 04 05 => "0203" -> 6 ; "n":3, ->  ; "size":6 -> "size":10 => 07010000000000000405
        ## There is room for what is given, or it is refused.
        => 03 01 0203 04 05 => "n":3 -> "n":4 ; "size":6 -> "size":7 => s._rest: 2 bytes that no value says are given, and there is room for 3 bytes / 04010000000405, s._rest: 2 bytes that no value says are given, and there is room for 3 bytes, 3 unsaid from 1 in `s`
        => 03 01 0203 04 05 => "n":3 -> "n":2 ; "size":6 -> "size":5 => s._rest: 2 bytes that no value says are given, and there is room for 1 byte / 0201000405, s._rest: 2 bytes that no value says are given, and there is room for 1 byte, 1 unsaid from 1 in `s`
        => 03 01 0203 04 05 => ,"_rest":{"after":"0203"} ->  => 030100000405, 2 unsaid from 1 in `s`
        ## A structure that is not there any more takes its bytes with it.
        seq: [{id: n, type: u1}, {id: s, size: 3, type: s, if: n == 1}, {id: t, type: u1}], types: {s: {seq: [{id: b, type: u1}]}} => 01 01 0203 04 05 => "s":{"b":1,"_rest":{"after":"0203"}}, ->  ; "n":1 -> "n":0 ; "size":6 -> "size":3 => 000405
        => 01 01 0203 04 05 => "s":{"b":1,"_rest":{"after":"0203"}}, ->  ; "n":1 -> "n":0 => _rest.size: 6 is given, and the values make 3 bytes: what follows them is not said / 000405, _rest: its size: 6 is given, and the values make 3 bytes: what follows them is not said
        ## In what is decoded too, which is then encoded anew.
        seq: [{id: n, type: u1}, {id: z, size: n, process: zlib, type: s}], types: {s: {seq: [{id: b, type: u1}]}} => 0f 7801 01 0400fbff 05060708 0040001b => "b":5 -> "b":6 ; "size":16 -> "size":13 => n: 15 is given, and 12 follows from the rest / 0c789c636363e700000044001c, n: 12, not 15
        => 0f 7801 01 0400fbff 05060708 0040001b => "b":5 -> "b":6 ; "n":15, ->  ; "size":16 -> "size":13 => 0c789c636363e700000044001c
        => 0f 7801 01 0400fbff 05060708 0040001b => ,"_rest":{"after":"060708"} ->  ; "n":15, ->  ; "size":16 -> "size":10 => 09789c63050000060006
        seq: [{id: x, size: 4, process: xor(255), type: s}], types: {s: {seq: [{id: b, type: u1}]}} => fe fd fc fb => "b":1 -> "b":2 => fdfdfcfb
        ## Gaps, when what is around them moves.
        seq: [{id: p, type: u1}], instances: {b: {pos: p, type: u1}} => 03 0a 0b 07 0c => "b":7 -> "b":8 => 030a0b080c
        => 03 0a 0b 07 0c => "p":3 -> "p":4 => _rest: 2 + 1 bytes that no value says are given, and there is room for 3 bytes / 0400000007, _rest: 2 + 1 bytes that no value says are given, and there is room for 3 bytes, 3 unsaid from 1 in ``
        => 03 0a 0b 07 0c => "p":3 -> "p":4 ; "0a0b" -> "0a0b0d" ; "size":5 -> "size":6 => 040a0b0d070c
        => 03 0a 0b 07 0c => "p":3 -> "p":1 ; "size":5 -> "size":2 => _rest: 2 + 1 bytes that no value says are given, and there is room for none / 0107, _rest: 2 + 1 bytes that no value says are given, and there is room for none
        "#,
    );
}

#[test]
fn a_value_is_spelled_as_it_was_while_it_is_the_same() {
    makes(
        r#"
        seq: [{id: a, type: strz, size: 5}, {id: f, type: f4}, {id: l, type: f4, repeat: expr, repeat-expr: 2}] => 6162004142 0100c07f 0000803f 0200c0ff => "l":[1 -> "l":[2 => 61620041420100c07f000000400200c0ff
        => 6162004142 0100c07f 0000803f 0200c0ff => "a":"ab" -> "a":"xy" => a: the bytes given for it are of another value (_rest.written) / 78790000000100c07f0000803f0200c0ff, a: the bytes given for it are of another value (_rest.written)
        => 6162004142 0100c07f 0000803f 0200c0ff => "l":[1,"NaN"] -> "l":["NaN",1] => l[1]: the bytes given for it are of another value (_rest.written) / 61620041420100c07f0000c07f0000803f, l[1]: the bytes given for it are of another value (_rest.written)
        => 6162004142 0100c07f 0000803f 0200c0ff => "a":["6162004142" -> "b":["6162004142" => _rest: not as parse prints it / _rest: not as parse prints it
        "#,
    );
}

/// A checksum that was wrong stays so, and is told, while nothing changes in
/// what it is over.
#[test]
fn what_did_not_hold_stays_while_it_is_the_same() {
    makes(
        r#"
        seq: [{id: a, size: 2}, {id: c, type: u1, -relation: {checksum: sum, field: a}}, {id: b, type: u1}] => 0102 03 00 => => {"a":"0102","c":3,"b":0,"_rest":{"size":4}}
        => 0102 07 00 => => {"a":"0102","c":7,"b":0,"_rest":{"size":4,"unheld":{"c":["7","3"]}}}
        => 0102 07 00 => "b":0 -> "b":1 => 01020701, does not hold: c is 0x07, and should be 0x03
        => 0102 07 00 => "a":"0102" -> "a":"0204" => c: 7 is given, and 6 follows from the rest / 02040600, c: 6, not 7
        => 0102 07 00 => "c":7 -> "c":8 => c: 8 is given, and 3 follows from the rest / 01020300, c: 3, not 8
        => 0102 07 00 => "c":7 -> "c":3 => 01020300
        => 0102 07 00 => "c":7, ->  => 01020300
        => 0102 07 00 => "a":"0102" -> "a":"0204" ; "c":7, ->  => 02040600
        ## Digits, bytes, and one of a list that is one field.
        seq: [{id: a, type: u1}, {id: c, type: str, size: 5, -relation: {checksum: sum, field: a, base: 8}}, {id: m, size: 16, -relation: {checksum: md5, field: a}}] => 01 '0"01 ' 00*16 => => {"a":1,"c":"0\"01 ","m":"00000000000000000000000000000000","_rest":{"size":22,"unheld":{"c":["0\"01 ","0001 "],"m":["00000000000000000000000000000000","55a54008ad1ba589aa210d2629c1df41"]}}}
        => 01 '0002 ' 00*16 => => {"a":1,"c":"0002 ","m":"00000000000000000000000000000000","_rest":{"size":22,"unheld":{"c":["0002 ","0001 "],"m":["00000000000000000000000000000000","55a54008ad1ba589aa210d2629c1df41"]}}}
        => 01 '0002 ' 00*16 => "a":1 -> "a":2 => m: 00000000000000000000000000000000 is given, and 9e688c58a5487b8eaf69c9e1005ad0bf follows from the rest / 0230303032209e688c58a5487b8eaf69c9e1005ad0bf, m: 9e688c58a5487b8eaf69c9e1005ad0bf, not 00000000000000000000000000000000
        seq: [{id: n, type: u2, repeat: expr, repeat-expr: 2, -relation: {value: 'b[_index]'}}, {id: b, type: u1, repeat: expr, repeat-expr: 2}] => 0100 0900 01 02 => => {"n":[1,9],"b":[1,2],"_rest":{"size":6,"unheld":{"n[1]":["9","2"]}}}
        => 0100 0900 01 02 => "b":[1,2] -> "b":[3,2] => n[0]: 1 is given, and 3 follows from the rest / 030009000302, does not hold: n[1] is 9, and should be 2, n[0]: 3, not 1
        => 0100 0900 01 02 => "b":[1,2] -> "b":[1,4] => n[1]: 9 is given, and 4 follows from the rest / 010004000104, n[1]: 4, not 9
        ## It goes where its structure goes.
        seq: [{id: l, type: l, repeat: eos}], types: {l: {seq: [{id: b, type: u1}, {id: c, type: u1, -relation: {checksum: sum, field: b}}]}} => 0101 0205 => => {"l":[{"b":1,"c":1},{"b":2,"c":5,"_rest":{"unheld":{"c":["5","2"]}}}],"_rest":{"size":4}}
        => 0101 0205 => {"b":1,"c":1}, ->  ; "size":4 -> "size":2 => 0205, does not hold: l[0].c is 0x05, and should be 0x02
        ## They are told in the order that the file is read in, whatever order it is made in.
        seq: [{id: b, size: p.k}, {id: c, type: u1, -relation: {checksum: sum, field: b}}], types: {t: {seq: [{id: k, type: u1}, {id: s, type: u1, -relation: {checksum: sum, field: k}}]}}, instances: {p: {pos: 3, type: t}} => 0102 07 02 09 => "k":2 -> "k":2 => 0102070209, does not hold: p.s is 0x09, and should be 0x02, does not hold: c is 0x07, and should be 0x03
        ## What cannot be worked out is told each time.
        seq: [{id: a, type: u1}, {id: c, type: u1, -relation: {checksum: unknown, field: a}}] => 01 02 => => {"a":1,"c":2,"_rest":{"size":2}}
        => 01 02 => "a":1 -> "a":2 => 0202, does not hold: c: what it should be cannot be worked out: unsupported checksum: nothing here says how to work it out
        "#,
    );
}

/// A byte that is put at a place of the file, once all that its values make
/// is there, is one of those that a checksum goes over.
#[test]
fn a_checksum_goes_over_what_is_put_in_last() {
    let source = "{meta: {id: t}, seq: [{id: a, size: 2, type: a}, \
        {id: c, type: u1, -relation: {checksum: sum, first: _io, last: _io, self: 0}}], \
        types: {a: {seq: [{id: b, type: u1}]}}}";
    let made = [1, 0, 1];
    let [text, put] = [0, 5].map(|byte| {
        let of: String = Hash::of(&made)
            .bytes()
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect();
        let bytes = format!("[{{at: 1, bytes: '{byte:02x}'}}]");
        format!("{{a: {{b: 1}}, c: 1, _rest: {{size: 3, of: '{of}', bytes: {bytes}}}}}")
    });
    for parser in parsers(source) {
        assert_eq!(given_back(&parser, &text), Ok(made.to_vec()));
        let why = "with these values c is 0x01, and should be 0x06";
        assert_eq!(given_back(&parser, &put), Err(why.into()));
    }
}

fn given_back(parser: &Parser, text: &str) -> Result<Vec<u8>, String> {
    let given = given::values(text)?;
    let how = Making {
        rest: given.rest.as_ref(),
        adjust: false,
    };
    let made = parser.make_with(&given.values, &how);
    made.map(|made| made.bytes).map_err(|why| why.to_string())
}

/// The blanks of a text stand at places of the file, and with no structure.
#[test]
fn what_stands_at_a_place_of_the_file_goes_with_no_other_values() {
    let parser = Parser::new(&known::json(), Engine::Tiered).unwrap();
    let input = b"{ \"a\": 1,\n  \"b\": [2] }";
    let text = whole(&parser, input);
    assert_eq!(made(&parser, &text, false), Ok((input.to_vec(), vec![])));
    let text = text.replace("\"a\":1", "\"a\":3");
    let why = "_rest: its bytes go with other values, by where they are in the file";
    assert_eq!(made(&parser, &text, false), Err(why.into()));
    // The file is not as long without them: its length goes too.
    let long = "_rest: its size: 22 is given, and the values make 15 bytes: \
        what follows them is not said";
    let told = vec![why.into(), long.into()];
    let without = (br#"{"a":3,"b":[2]}"#.to_vec(), told);
    assert_eq!(made(&parser, &text, true), Ok(without));
}
