//! What a description that Kaitai accepts gives in trame, by both engines,
//! where trame once gave something else or refused it. The values were
//! worked out by hand from the bytes.

use trame_cli::{Engine, Found, Functions, Parser};
use trame_core::model::Library;
use trame_ksy::import::import;

/// What a description finds in the bytes it is given, the same by both
/// engines: the data, or why there is none, which is what is refused or `no
/// match`.
fn reader(description: &str) -> impl Fn(&[u8]) -> String {
    let library = Library::alone(import(description).unwrap_or_else(|error| panic!("{error}")));
    let of = |engine| Parser::new(&library, engine).map_err(|error| error.to_string());
    let parsers = [Engine::Reference, Engine::Compiled].map(of);
    move |input| {
        let [one, other] = [&parsers[0], &parsers[1]].map(|parser| {
            let parser = parser.as_ref().map_err(String::clone)?;
            let data = parser.data(input).map_err(|error| error.to_string())?;
            data.map(|data| data.json).ok_or("no match".to_string())
        });
        assert_eq!(one, other, "the engines differ");
        one.unwrap_or_else(|why| why)
    }
}

fn read(description: &str, input: &[u8]) -> String {
    reader(description)(input)
}

/// A description of this sequence, in little-endian, with nothing else but
/// these keys.
fn seq(fields: &str, keys: &str) -> String {
    format!("meta: {{id: t, endian: le, bit-endian: be, encoding: ASCII}}\nseq:\n{fields}{keys}")
}

/// A field `z` with these keys, then the bytes left.
fn then_rest(keys: &str) -> String {
    seq(
        &format!("  - {{id: z, {keys}}}\n  - {{id: rest, size-eos: true}}\n"),
        "",
    )
}

#[test]
fn a_terminator_that_is_kept_and_left_is_read_again() {
    let left = "include: true, consume: false";
    let bytes = then_rest(&format!("terminator: 0x2c, {left}"));
    assert_eq!(read(&bytes, b"ab,d"), r#"{"z":"61622c","rest":"2c64"}"#);
    assert_eq!(read(&bytes, b",d"), r#"{"z":"2c","rest":"2c64"}"#);
    // There has to be one, unless it is said that it may be missing.
    assert_eq!(read(&bytes, b"abd"), "no match");
    let open = then_rest(&format!("terminator: 0x2c, {left}, eos-error: false"));
    assert_eq!(read(&open, b"abd"), r#"{"z":"616264","rest":""}"#);
    assert_eq!(read(&open, b"a,d"), r#"{"z":"612c","rest":"2c64"}"#);

    // Strings, up to one byte and up to a zero of two.
    let text = then_rest(&format!("type: str, terminator: 0x2c, {left}"));
    assert_eq!(read(&text, b"ab,d"), r#"{"z":"ab,","rest":"2c64"}"#);
    let wide = then_rest(&format!("type: strz, encoding: UTF-16LE, {left}"));
    let input = [0x61, 0, 0, 2, 0, 0, 7];
    assert_eq!(
        read(&wide, &input),
        "{\"z\":\"a\u{200}\\u0000\",\"rest\":\"000007\"}"
    );

    // A structure is read in the bytes of the value, its terminator too.
    let pair = "types:\n  p: {seq: [{id: a, type: u1}], instances: {n: {value: _io.size}}}\n";
    let held = seq(
        &format!("  - {{id: z, type: p, terminator: 0x2c, {left}}}\n  - {{id: c, type: u1}}\n"),
        pair,
    );
    assert_eq!(read(&held, b"ab,d"), r#"{"z":{"a":97,"n":3},"c":44}"#);

    // Bytes that are decoded: `,` is found before they are.
    let decoded = then_rest(&format!("terminator: 0x2c, {left}, process: xor(1)"));
    assert_eq!(read(&decoded, b"ab,d"), r#"{"z":"60632d","rest":"2c64"}"#);
}

#[test]
fn fields_up_to_a_terminator_that_is_left_are_repeated() {
    // Each but the first starts at the terminator, and is the terminator.
    let keys = "terminator: 0x2c, include: true, consume: false";
    let three = then_rest(&format!("{keys}, repeat: expr, repeat-expr: 3"));
    assert_eq!(
        read(&three, b"ab,d"),
        r#"{"z":["61622c","2c","2c"],"rest":"2c64"}"#
    );
    // Kaitai repeats it for ever: no end is reached, so there is no match.
    let all = seq(&format!("  - {{id: z, {keys}, repeat: eos}}\n"), "");
    assert_eq!(read(&all, b"ab,"), "no match");
}

#[test]
fn a_stream_stands_at_the_terminator_that_is_left() {
    // Where the stream stands after `z`: what a plan decides with, and what
    // the data works out.
    let types = "types:\n  at: {params: [{id: p, type: u4}], instances: {got: {value: p}}}\n";
    let after = |keys: &str| {
        let fields = format!(
            "  - {{id: z, {keys}}}\n  - {{id: here, type: at(_io.pos)}}\n  \
             - {{id: two, type: u1, if: _io.pos == 2}}\n"
        );
        seq(&fields, types)
    };
    let left = "terminator: 0x2c, include: true, consume: false";
    assert_eq!(
        read(&after(left), b"ab,"),
        r#"{"z":"61622c","here":{"got":2},"two":44}"#
    );
    // A value that is first asked for there keeps that place.
    let fields = format!("  - {{id: z, {left}}}\n  - {{id: two, type: u1, if: v == 2}}\n");
    let source = seq(&fields, "instances: {v: {value: _io.pos}}\n");
    assert_eq!(read(&source, b"ab,"), r#"{"z":"61622c","two":44,"v":2}"#);
    // It is not one of the characters, whatever they end with.
    let open = "type: strz, encoding: UTF-16LE, include: true, consume: false, eos-error: false";
    let here = |bytes: &[u8]| {
        let data = read(&after(open), bytes);
        let (_, here) = data
            .split_once("\"got\":")
            .unwrap_or_else(|| panic!("{data}"));
        here.split_once('}').unwrap().0.to_string()
    };
    assert_eq!(here(&[0x61, 0, 0, 0]), "2");
    assert_eq!(here(&[0x61, 0, 0]), "3");
    assert_eq!(here(&[0x61, 0x61, 0, 0, 0]), "2");
    assert_eq!(here(&[0x61, 0x61, 0x61, 0, 0]), "5");
    assert_eq!(here(&[0, 0]), "0");
    assert_eq!(here(&[]), "0");
}

#[test]
fn a_terminator_that_is_written_is_one_byte_in_any_encoding() {
    let input = [0x01, 0x01, 0, 7, 0, 0];
    let ended = "{\"z\":\"\u{101}\",\"rest\":\"070000\"}";
    for encoding in ["UTF-16LE", "UTF-16BE"] {
        for ty in ["str", "strz"] {
            let source = then_rest(&format!("type: {ty}, encoding: {encoding}, terminator: 0"));
            assert_eq!(read(&source, &input), ended, "{ty} {encoding}");
        }
        // The zero that ends a `strz` of itself is a character.
        let source = then_rest(&format!("type: strz, encoding: {encoding}"));
        let data = read(&source, &input);
        assert!(data.ends_with(r#""rest":""}"#), "{encoding}: {data}");
    }
    // The first byte of `a` in UTF-32BE is a zero.
    let source = then_rest("type: str, encoding: UTF-32BE, terminator: 0");
    assert_eq!(
        read(&source, &[0, 0, 0, 0x61]),
        r#"{"z":"","rest":"000061"}"#
    );
    // In counted bytes too.
    let source = then_rest("type: str, encoding: UTF-16LE, terminator: 0, size: 5");
    assert_eq!(read(&source, &input), ended.replace("070000", "00"));
    // What a plan compares is that value.
    let fields = "  - {id: z, type: str, encoding: UTF-16LE, terminator: 0, size: 5}\n  \
                  - {id: c, type: u1, if: 'z == \"\u{101}\"'}\n";
    let data = read(&seq(fields, ""), &input);
    assert_eq!(data, ended.replace(r#""rest":"070000""#, r#""c":0"#));
    // And where the stream stands after it.
    let fields = "  - {id: z, type: strz, encoding: UTF-16LE, terminator: 0}\n  \
                  - {id: here, type: at(_io.pos)}\n";
    let types = "types:\n  at: {params: [{id: p, type: u4}], instances: {got: {value: p}}}\n";
    let data = read(&seq(fields, types), &input);
    assert!(data.ends_with(r#""here":{"got":3}}"#), "{data}");
}

#[test]
fn padding_that_is_the_terminator_is_not_taken_off() {
    let wide = |keys: &str| then_rest(&format!("type: strz, encoding: UTF-16LE, size: 4, {keys}"));
    // `ab`, whose last byte is a zero, and no zero of two bytes.
    let input = [0x61, 0, 0x62, 0, 7];
    let whole = r#"{"z":"ab","rest":"07"}"#;
    assert_eq!(read(&wide("pad-right: 0"), &input), whole);
    assert_eq!(read(&wide("pad-right: 0, include: true"), &input), whole);
    let cut = r#"{"z":{"encoding":"UTF-16LE","bytes":"610062"},"rest":"07"}"#;
    // With no terminator it is padding like any other.
    let source = then_rest("type: str, encoding: UTF-16LE, size: 4, pad-right: 0");
    assert_eq!(read(&source, &input), cut);
    // Another byte is taken off before a zero is looked for.
    let source = wide("pad-right: 0x20");
    assert_eq!(
        read(&source, &[0x61, 0, 0x20, 0x20, 7]),
        r#"{"z":"a","rest":"07"}"#
    );
}

#[test]
fn each_name_of_a_path_of_types_is_looked_for_outwards() {
    // `a` has neither `c` nor `e`: they are those around it.
    let keys = "types:
  a:
    types:
      b: {seq: [{id: v, type: \"a::b::c\"}, {id: w, type: u1, enum: \"a::b::e\"}]}
  c: {seq: [{id: x, type: u1}]}
enums: {e: {7: seven}}
instances: {i: {value: \"a::e::seven.to_i\"}}
";
    let source = seq(
        "  - {id: z, type: \"a::c\"}\n  - {id: y, type: \"a::b\"}\n",
        keys,
    );
    assert_eq!(
        read(&source, &[1, 2, 7]),
        r#"{"z":{"x":1},"y":{"v":{"x":2},"w":{"name":"seven","value":7}},"i":7}"#
    );
}

/// A generator of numbers, for descriptions and bytes.
struct Dice(u64);

impl Dice {
    fn below(&mut self, most: u64) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 11) % most
    }
}

/// Fields one after the other, and the same in types that share a stream,
/// which must read the same.
struct Alike {
    dice: Dice,
    /// The fields of one type, and those of the types of the other.
    flat: String,
    types: String,
    fields: usize,
    groups: usize,
}

impl Alike {
    /// Some fields, down to types inside one another. Each stands in the
    /// flat description once for each time its structures are read: `reads`
    /// says when, and what the name of a copy ends with.
    fn some(&mut self, deep: u64, reads: &[(String, String)]) -> String {
        let mut seq = String::new();
        for _ in 0..1 + self.dice.below(3) {
            if deep > 0 && self.dice.below(3) > 0 {
                seq += &self.group(deep, reads);
                continue;
            }
            let id = format!("f{}", self.fields);
            self.fields += 1;
            let what = match self.dice.below(8) {
                0 => "type: u1".to_string(),
                1 => "size: 1".to_string(),
                // What reads nothing: where the stream stands.
                2 => "type: 'told(_io.pos, _io.eof)'".to_string(),
                _ => format!("type: b{}", 1 + self.dice.below(13)),
            };
            let said = match self.dice.below(4) {
                0 => Some(format!("_root.n & {} != 0", 1 << self.dice.below(3))),
                _ => None,
            };
            let when = |also: &str| {
                let both = [said.as_deref().unwrap_or(""), also];
                let both: Vec<&str> = both.into_iter().filter(|one| !one.is_empty()).collect();
                match both.is_empty() {
                    true => String::new(),
                    false => format!(", if: {}", both.join(" and ")),
                }
            };
            seq += &format!("      - {{id: {id}, {what}{}}}\n", when(""));
            for (read, copy) in reads {
                // Copies are written later than what they are copies of.
                self.flat += &format!("{copy}|  - {{id: {id}_{copy}, {what}{}}}\n", when(read));
            }
        }
        seq
    }

    /// A field that reads a type, once, perhaps, or several times.
    fn group(&mut self, deep: u64, reads: &[(String, String)]) -> String {
        let name = format!("g{}", self.groups);
        self.groups += 1;
        let start = self.flat.len();
        let (keys, copies): (String, Vec<String>) = match self.dice.below(4) {
            0 => {
                let when = format!("_root.n & {} != 0", 1 << self.dice.below(3));
                (format!(", if: {when}"), vec![when])
            }
            1 => {
                let count = "(_root.n >> 3) % 4";
                let there = (0..3).map(|at| format!("{count} > {at}")).collect();
                (format!(", repeat: expr, repeat-expr: {count}"), there)
            }
            2 => (
                ", repeat: expr, repeat-expr: 2".into(),
                vec![String::new(); 2],
            ),
            _ => (String::new(), vec![String::new()]),
        };
        let mut inner = Vec::new();
        for (when, copy) in reads {
            for (at, there) in copies.iter().enumerate() {
                let both = [when.as_str(), there.as_str()];
                let both: Vec<&str> = both.into_iter().filter(|one| !one.is_empty()).collect();
                inner.push((both.join(" and "), format!("{copy}{at}")));
            }
        }
        let seq = self.some(deep - 1, &inner);
        // What was written of each copy goes together, the first ones
        // first.
        let written = self.flat.split_off(start);
        for (_, copy) in reads {
            for at in 0..copies.len() {
                let of = format!("{copy}{at}");
                for line in written.lines().filter(|line| line.starts_with(&of)) {
                    self.flat += &format!("{copy}{}\n", &line[line.find('|').unwrap()..]);
                }
            }
        }
        self.types += &format!("  {name}:\n    seq:\n{seq}");
        format!("      - {{id: {name}, type: {name}{keys}}}\n")
    }
}

/// The values of fields in the order in which they are read, without the
/// structures, the arrays and what a name ends with.
fn values(data: &str) -> String {
    let mut found = String::new();
    for part in data.split(['{', '}', '[', ']', ',']) {
        match part.split_once(':') {
            Some((name, value)) if !value.is_empty() => {
                let name = name.split('_').next().unwrap_or(name).trim_matches('"');
                found += &format!("{name}:{value} ");
            }
            _ => {}
        }
    }
    found
}

/// Kaitai keeps the bits left of a byte with the stream: fields that are
/// put in types of the same stream read what they read without them.
#[test]
fn types_of_one_stream_read_as_if_their_fields_were_there() {
    let mut dice = Dice(0x9e37_79b9_7f4a_7c15);
    let (mut matched, mut inside) = (0, 0);
    for round in 0..100 {
        let mut alike = Alike {
            dice: Dice(dice.0 | 1),
            flat: String::new(),
            types: String::new(),
            fields: 0,
            groups: 0,
        };
        dice.below(1);
        let seq = alike.some(3, &[(String::new(), "c".into())]);
        let order = ["be", "le"][round % 2];
        let head = format!("meta: {{id: t, bit-endian: {order}}}\nseq:\n");
        let n = "{id: n, type: u1}\n";
        let told = "types:\n  told:\n    params: [{id: p, type: u4}, {id: e, type: bool}]\n    \
                    instances: {at: {value: p}, end: {value: e}}\n";
        let flat = alike
            .flat
            .lines()
            .map(|line| line.split_once('|').unwrap().1);
        let flat: Vec<&str> = flat.collect();
        let flat = format!("{head}  - {n}{}\n{told}", flat.join("\n"));
        let nested = format!("{head}      - {n}{seq}{told}{}", alike.types);
        inside += usize::from(nested.contains("type: g") && nested.contains("type: b"));
        let (flat_reader, nested_reader) = (reader(&flat), reader(&nested));
        for _ in 0..3 {
            let len = 1 + dice.below(24);
            let bytes: Vec<u8> = (0..len).map(|_| dice.below(256) as u8).collect();
            let (one, other) = (flat_reader(&bytes), nested_reader(&bytes));
            assert!(!one.contains("bits/"), "{one}\n{flat}");
            assert_eq!(
                values(&other),
                values(&one),
                "{bytes:?}\n{nested}\n{flat}\n{other}\n{one}"
            );
            assert_eq!(
                other == "no match",
                one == "no match",
                "{bytes:?}\n{nested}"
            );
            matched += usize::from(one != "no match");
        }
    }
    // Enough of them read something, and have bits in types.
    assert!(matched > 130 && inside > 70, "{matched} {inside}");
}

#[test]
fn bits_left_by_one_structure_are_read_by_the_next() {
    let nibbles = "types: {nibbles: {seq: [{id: x, type: b12}]}}\n";
    // In the structure that holds it.
    let fields = "  - {id: l, type: nibbles}\n  - {id: y, type: b4}\n  - {id: z, type: u1}\n";
    assert_eq!(
        read(&seq(fields, nibbles), &[0x12, 0x34, 5]),
        r#"{"l":{"x":291},"y":4,"z":5}"#
    );
    // What reads bytes drops them.
    let dropped = fields.replace("y, type: b4", "y, size: 1");
    assert_eq!(
        read(&seq(&dropped, nibbles), &[0x12, 0x34, 5, 6]),
        r#"{"l":{"x":291},"y":"05","z":6}"#
    );
    // One after the other, by count, to the end, and up to one of them.
    let two = r#"{"l":[{"x":291},{"x":1110}],"y":"07"}"#;
    for repeat in ["expr, repeat-expr: 2", "until, repeat-until: _.x == 0x456"] {
        let fields = format!(
            "  - {{id: l, type: nibbles, repeat: {repeat}}}\n  - {{id: y, size-eos: true}}\n"
        );
        let data = read(&seq(&fields, nibbles), &[0x12, 0x34, 0x56, 7]);
        assert_eq!(data, two, "{repeat}");
    }
    let fields = "  - {id: l, type: nibbles, repeat: eos}\n";
    let data = read(&seq(fields, nibbles), &[0x12, 0x34, 0x56]);
    assert_eq!(data, r#"{"l":[{"x":291},{"x":1110}]}"#);
    // The four bits left are not the end of the stream.
    assert_eq!(read(&seq(fields, nibbles), &[0x12, 0x34]), "no match");
    // Elements of less than a byte, to the end.
    let half = nibbles.replace("b12", "b2");
    assert_eq!(
        read(&seq(fields, &half), &[0b0001_1011]),
        r#"{"l":[{"x":0},{"x":1},{"x":2},{"x":3}]}"#
    );
    // An instance reads from a whole byte, and what follows it in the
    // sequence goes on where the sequence was.
    let keys = format!("{nibbles}instances: {{i: {{pos: 0, type: nibbles}}}}\n");
    let fields = "  - {id: a, type: b4}\n  - {id: l, type: nibbles}\n";
    assert_eq!(
        read(&seq(fields, &keys), &[0x12, 0x34]),
        r#"{"a":1,"l":{"x":564},"i":{"x":291}}"#
    );
}

#[test]
fn structures_that_share_bytes_are_repeated() {
    // Until one of them says so: each takes a byte at least, or where it
    // stops in its byte is not known and it is refused by name.
    let fields =
        "  - {id: a, type: b4}\n  - {id: l, type: h, repeat: until, repeat-until: _.x == 0}\n";
    let types = "types: {h: {seq: [{id: x, type: b4}, {id: y, type: b8}]}}\n";
    assert_eq!(
        read(&seq(fields, types), &[0x12, 0x34, 0x01, 0x20]),
        r#"{"a":1,"l":[{"x":2,"y":52},{"x":0,"y":18}]}"#
    );
    let short = types.replace(", {id: y, type: b8}", "");
    let data = read(&seq(fields, &short), &[0x12, 0x30]);
    let refused =
        "bits/that end inside a byte of a repeated structure that may take less than a byte";
    assert!(data.contains(refused), "{data}");
    // Where the stream stands after them, and between two of them, is past
    // the byte that is begun.
    let of = |keys: &str, types: &str| {
        let fields = format!("  - {{id: a, type: b4}}\n  - {{id: l, type: {keys}}}\n");
        let v = "instances: {v: {value: _io.pos}}\n";
        read(&seq(&fields, &format!("{v}{types}")), &[0x12, 0x34, 0x50])
    };
    let keys = "h, repeat: expr, repeat-expr: 3}\n  - {id: c, size: v - 1";
    assert_eq!(
        of(keys, &short),
        r#"{"a":1,"l":[{"x":2},{"x":3},{"x":4}],"c":"50","v":2}"#
    );
    let handed = short.replace("{seq", "{params: [{id: p, type: u1}], seq");
    let keys = "'h(_index == 1 ? v : 0)', repeat: expr, repeat-expr: 3";
    assert_eq!(
        of(keys, &handed),
        r#"{"a":1,"l":[{"x":2},{"x":3},{"x":4}],"v":1}"#
    );
}

/// What a type starts and ends with is found once for each count of bits,
/// however many ways lead to it.
#[test]
fn bits_of_a_choice_go_on_whatever_the_size_of_their_field() {
    // Kaitai reads the bits from the stream of the field. Eight elements
    // take a byte, and the stream ends once no bit is left.
    let types = "types:
  p:
    seq:
      - {id: z, size: 1, type: {switch-on: _root.n, cases: {1: b1, _: q}}}
  q: {seq: [{id: a, type: u1}]}
";
    let source = seq(
        "  - {id: n, type: u1}\n  - {id: many, type: p, repeat: eos}\n",
        types,
    );
    let all = reader(&source);
    let bits = [
        "true", "false", "true", "false", "false", "false", "false", "true",
    ];
    let bits = bits.map(|bit| format!(r#"{{"z":{bit}}}"#)).join(",");
    assert_eq!(all(&[1, 0xa1]), format!(r#"{{"n":1,"many":[{bits}]}}"#));
    let sized = r#"{"n":2,"many":[{"z":{"a":161}},{"z":{"a":7}}]}"#;
    assert_eq!(all(&[2, 0xa1, 7]), sized);
}

#[test]
fn a_type_that_is_not_defined_is_read_from_a_whole_byte() {
    let description = "meta: {id: t, ks-opaque-types: true, bit-endian: be}
seq:
  - {id: a, type: b3}
  - {id: b, type: held}
  - {id: c, type: b4}
  - {id: d, type: byte, repeat: expr, repeat-expr: 2}
types:
  held: {seq: [{id: x, type: byte}, {id: y, type: b4}]}
";
    let library = Library::alone(import(description).unwrap());
    let functions = Functions::new().with_type("byte", |_| {
        Ok(Box::new(|bytes: &[u8]| match bytes.first() {
            Some(byte) => Ok((1, Found::int(*byte))),
            None => Err("there is no byte".into()),
        }))
    });
    for engine in Engine::ALL {
        let parser = Parser::new_with(&library, &[], engine, &functions).unwrap();
        let data = parser.data(&[0xe0, 9, 0x5a, 7, 8]).unwrap().unwrap();
        let expected = r#"{"a":7,"b":{"x":9,"y":5},"c":10,"d":[7,8]}"#;
        assert_eq!((data.end, &*data.json), (5, expected), "{engine:?}");
    }
}

#[test]
fn where_bits_go_through_many_types_is_found_once_for_each() {
    // Two of the next type in each, thirty types down: a billion ways. The
    // last reads a bit when `n` is not 0.
    let mut types = String::from("types:\n");
    for at in 0..30 {
        let next = format!("t{}", at + 1);
        types += &format!("  t{at}: {{seq: [{{id: a, type: {next}, if: _root.n > {at}}}, ");
        types += &format!("{{id: b, type: {next}, if: _root.n == {at}}}]}}\n");
    }
    types += "  t30: {seq: [{id: x, type: b1}]}\n";
    let fields = "  - {id: n, type: u1}\n  - {id: t, type: t0}\n  - {id: y, type: b7}\n";
    let data = read(&seq(fields, &types), &[29, 0b1000_0011]);
    assert!(
        data.contains(r#""x":true"#) && data.ends_with(r#""y":3}"#),
        "{data}"
    );
    // Types that read one another, until a bit is 0.
    let types = "types:\n  one: {seq: [{id: a, type: b1}, {id: more, type: two, if: a}]}\n  \
                 two: {seq: [{id: b, type: b2}, {id: more, type: one, if: b > 0}]}\n";
    let fields = "  - {id: t, type: one}\n  - {id: y, type: b3}\n  - {id: z, type: u1}\n";
    // 1 01 1 00, then 101 over two bytes.
    assert_eq!(
        read(&seq(fields, types), &[0b1011_0010, 0b1100_0000, 7]),
        r#"{"t":{"a":true,"more":{"b":1,"more":{"a":true,"more":{"b":0}}}},"y":5,"z":7}"#
    );
}

#[test]
fn an_element_that_shares_a_byte_is_asked_for_by_its_place() {
    // Where it starts in its byte is not kept: what it gives is.
    let types = "types: {nibbles: {seq: [{id: x, type: b12}]}}\n";
    let fields = "  - {id: n, type: u1}\n  - {id: l, type: nibbles, repeat: expr, \
                  repeat-expr: 2}\n  - {id: y, type: u1, if: 'l[n].x == 291'}\n";
    let data = read(&seq(fields, types), &[0, 0x12, 0x34, 0x56, 7]);
    assert_eq!(data, r#"{"n":0,"l":[{"x":291},{"x":1110}],"y":7}"#);
    let data = read(&seq(fields, types), &[1, 0x45, 0x61, 0x23, 7]);
    assert_eq!(data, r#"{"n":1,"l":[{"x":1110},{"x":291}],"y":7}"#);
    // One that takes whole bytes is, where the first starts at one.
    let whole = types.replace("b12", "b16");
    let data = read(&seq(fields, &whole), &[1, 0x12, 0x34, 1, 0x23, 7]);
    assert_eq!(data, r#"{"n":1,"l":[{"x":4660},{"x":291}],"y":7}"#);
    let after = fields.replace("- {id: l", "- {id: b, type: b4}\n  - {id: l");
    let input = [1, 0x51, 0x23, 0x40, 0x12, 0x30, 7];
    let data = read(&seq(&after, &whole), &input);
    assert_eq!(data, r#"{"n":1,"b":5,"l":[{"x":4660},{"x":291}],"y":7}"#);
}

/// A choice that has a size, and no case for the value, reads the bytes of
/// that size: a terminator and padding are those of what a case reads.
#[test]
fn a_choice_with_no_case_for_the_value_is_all_the_bytes_counted() {
    let types = "types: {p: {seq: [{id: v, size-eos: true}]}}\n";
    let of = |keys: &str, input: &[u8]| {
        let field = format!(
            "  - {{id: n, type: u1}}\n  - {{id: s, {keys}, type: {{switch-on: n, cases: \
             {{1: str, 2: p}}}}}}\n  - {{id: rest, size-eos: true}}\n"
        );
        read(&seq(&field, types), input)
    };
    for (keys, text, inner, all) in [
        ("size: 4, terminator: 0", "AB", "4142", "41420043"),
        (
            "size: 4, terminator: 0, include: true",
            "AB\\u0000",
            "414200",
            "41420043",
        ),
        (
            "size: 4, pad-right: 0x43",
            "AB\\u0000",
            "414200",
            "41420043",
        ),
        ("size: 4", "AB\\u0000C", "41420043", "41420043"),
    ] {
        let data = |n: u8, value: String| format!(r#"{{"n":{n},"s":{value},"rest":"09"}}"#);
        let bytes = |n: u8| [n, 0x41, 0x42, 0, 0x43, 9];
        assert_eq!(
            of(keys, &bytes(1)),
            data(1, format!("\"{text}\"")),
            "{keys}"
        );
        assert_eq!(
            of(keys, &bytes(2)),
            data(2, format!(r#"{{"v":"{inner}"}}"#)),
            "{keys}"
        );
        assert_eq!(of(keys, &bytes(3)), data(3, format!("\"{all}\"")), "{keys}");
    }
    // They are decoded as those of a case are.
    let fields = "  - {id: n, type: u1}\n  - {id: s, size: 2, pad-right: 0, process: xor(0x40), \
                  type: {switch-on: n, cases: {1: p}}}\n";
    assert_eq!(
        read(&seq(fields, types), &[1, 0x41, 0]),
        r#"{"n":1,"s":{"v":"01"}}"#
    );
    assert_eq!(
        read(&seq(fields, types), &[2, 0x41, 0]),
        r#"{"n":2,"s":"0140"}"#
    );
    // With no size nothing says how many to read: there is no field.
    let data = r#"{"n":3,"rest":"4100"}"#;
    assert_eq!(of("terminator: 0", &[3, 0x41, 0]), data);
    // Nothing is read of the byte that bits have begun either.
    let fields = "  - {id: a, type: b4}\n  - {id: s, terminator: 0, type: {switch-on: a, \
                  cases: {1: str}}}\n  - {id: b, type: b4}\n";
    assert_eq!(read(&seq(fields, ""), &[0x23]), r#"{"a":2,"b":3}"#);
    assert_eq!(
        read(&seq(fields, ""), &[0x13, 0x41, 0, 0x50]),
        r#"{"a":1,"s":"A","b":5}"#
    );
}

/// Strings are compared as text: one that the encoding of a field cannot
/// write is never what the field reads.
#[test]
fn a_constant_that_an_encoding_cannot_write_is_never_what_is_read() {
    for (encoding, written, never) in [
        ("ASCII", &b"ab"[..], "é"),
        ("windows-1252", &[0xe9, 0x62], "Ж"),
        ("SJIS", &[0x82, 0xa0], "é"),
        ("IBM437", b"ab", "あ"),
    ] {
        let of = |rest: &str| {
            let field = format!("  - {{id: s, type: str, size: 2, encoding: {encoding}}}\n");
            read(
                &seq(&format!("{field}{rest}"), ""),
                &[written, b"1"].concat(),
            )
        };
        let text = of("");
        let text = text.trim_end_matches('}');
        for (cond, holds) in [
            (format!("s == '{never}'"), false),
            (format!("s != '{never}'"), true),
            (format!("'{never}' == s or s.length == 0"), false),
            (format!("s.substring(0, 1) == '{never}'"), false),
            (format!("s.reverse == 'b{never}'"), false),
        ] {
            let found = of(&format!(
                "  - {{id: is, type: str, size: 1, if: \"{cond}\"}}\n"
            ));
            let is = if holds { r#","is":"1""# } else { "" };
            assert_eq!(found, format!("{text}{is}}}"), "{encoding} {cond}");
        }
        // Neither is it the case of a choice, nor what a field may be.
        let choice = format!(
            "  - {{id: is, type: {{switch-on: s, cases: {{\"'{never}'\": u2, _: u1}}}}}}\n"
        );
        assert_eq!(of(&choice), format!(r#"{text},"is":49}}"#), "{encoding}");
        let valid = format!(
            "  - {{id: v, type: str, size: 1, encoding: {encoding}, valid: \"'{never}'\"}}\n"
        );
        assert_eq!(of(&valid), "no match", "{encoding}");
    }
}

/// A list of constants of one byte is bytes, and a cast says of any other
/// list of bytes that it is one of them. Without it Kaitai takes a list of
/// fields of one byte for bytes too, and refuses to write it.
#[test]
fn a_cast_says_whether_a_list_is_bytes() {
    let fields = "  - {id: n, type: u1}\n  - {id: m, type: u1}\n";
    for (value, written) in [
        ("[0x61, 0x62]", r#""6162""#),
        ("[0x61, 0x62].as<bytes>", r#""6162""#),
        ("[0x61, 0x62].as<u1[]>", "[97,98]"),
        ("[n, m]", "[97,98]"),
        ("[n, m].as<u1[]>", "[97,98]"),
        ("[n, m].as<bytes>", r#""6162""#),
        ("[n, m].as<bytes>.to_s(\"ASCII\")", r#""ab""#),
        ("[n, m].as<bytes>.length", "2"),
    ] {
        let source = seq(fields, &format!("instances: {{v: {{value: '{value}'}}}}\n"));
        let data = format!(r#"{{"n":97,"m":98,"v":{written}}}"#);
        assert_eq!(read(&source, b"ab"), data, "{value}");
    }
}

/// An instance with no position is read where its stream stands when it is
/// first asked for.
#[test]
fn instances_that_one_field_asks_for_are_read_in_the_order_it_asks() {
    let instances = "instances: {w: {type: u1}, x: {type: u1}, v: {value: x - 1}}\n\
                     types: {p: {params: [{id: q, type: u1}, {id: k, type: u1}], \
                     seq: [{id: r, type: u1, if: q < k}]}}\n";
    for (keys, input, data) in [
        ("type: u1, if: w - x == 1", [5, 4, 9], (r#""a":9,"#, 5, 4)),
        ("type: u1, if: x - w == 1", [5, 4, 9], (r#""a":9,"#, 4, 5)),
        ("type: u1, if: x - w == 1", [4, 5, 9], ("", 5, 4)),
        // Through a value, and what is asked twice is read once.
        (
            "type: u1, if: v * w == x * 2",
            [3, 3, 9],
            (r#""a":9,"#, 3, 3),
        ),
        ("size: x - w", [2, 1, 9], (r#""a":"09","#, 1, 2)),
        ("type: 'p(x, w)'", [4, 5, 9], (r#""a":{"r":9},"#, 5, 4)),
        ("type: 'p(w, x)'", [4, 5, 9], (r#""a":{"r":9},"#, 4, 5)),
    ] {
        let source = seq(&format!("  - {{id: a, {keys}}}\n"), instances);
        let (a, w, x) = data;
        let data = format!(r#"{{{a}"w":{w},"x":{x},"v":{}}}"#, x - 1);
        assert_eq!(read(&source, &input), data, "{keys}");
    }
    // What chooses the order of bytes asks before the first field.
    let source = "meta: {id: t, endian: {switch-on: x, cases: {1: be, _: le}}}\n\
                  seq: [{id: a, type: u2, if: w == 2}]\n\
                  instances: {w: {type: u1}, x: {type: u1}}\n";
    assert_eq!(read(source, &[1, 2, 0, 3]), r#"{"a":3,"w":2,"x":1}"#);
}

#[test]
fn an_instance_with_no_position_passes_part_of_a_byte() {
    // After the sequence, and each after the other.
    let instances = "instances: {w: {type: u1}, x: {type: b3}, y: {type: u1}}\n";
    assert_eq!(
        read(
            &seq("  - {id: n, type: b3}\n", instances),
            &[0x2f, 5, 0x40, 7]
        ),
        r#"{"n":1,"w":5,"x":2,"y":7}"#
    );
    // Before a field that starts at a whole byte.
    let fields = "  - {id: n, type: b3}\n  - {id: s, size: w}\n  - {id: m, type: b4}\n";
    let instances = "instances: {w: {type: u1}}\n";
    assert_eq!(
        read(&seq(fields, instances), &[0x2f, 2, 5, 6, 0x70]),
        r#"{"n":1,"s":"0506","m":7,"w":2}"#
    );
    let bits = instances.replace("u1", "b3");
    assert_eq!(
        read(
            &seq(&fields.replace("b3", "u1"), &bits),
            &[1, 0x5f, 5, 6, 0x70]
        ),
        r#"{"n":1,"s":"0506","m":7,"w":2}"#
    );
    // Where bits would go from a field to the instance, or from it to the
    // next field, it is refused by name.
    let refused = "instance/with no position, before or after part of a byte";
    for (n, w) in [("b3", "u1"), ("u1", "b3"), ("b3", "b3")] {
        let fields = format!("  - {{id: n, type: {n}}}\n  - {{id: m, type: b5, if: w > 0}}\n");
        let instances = format!("instances: {{w: {{type: {w}}}}}\n");
        let data = read(&seq(&fields, &instances), &[1; 5]);
        assert!(data.contains(refused), "{n}, {w}: {data}");
    }
    let data = read(&seq(fields, &bits), &[0b0010_1011, 5, 6, 0x70]);
    assert!(data.contains(refused), "{data}");
}

#[test]
fn an_instance_that_a_field_may_not_ask_for_is_refused_by_name() {
    // With no element, nothing asks for the size.
    let field = |keys: &str| format!("  - {{id: n, type: u1}}\n  - {{id: a, {keys}}}\n");
    let instances = "instances: {w: {type: u1}}\n";
    let each = field("size: w, repeat: expr, repeat-expr: n");
    let data = read(&seq(&each, instances), &[1; 5]);
    let refused = "instance/with no position, asked for by a field that may not ask";
    assert!(data.contains(refused), "{data}");
    let count = field("size: 2, repeat: expr, repeat-expr: w");
    assert_eq!(
        read(&seq(&count, instances), &[9, 1, 2, 3]),
        r#"{"n":9,"a":["0203"],"w":1}"#
    );
}

/// A file that is read whole has the instances of what a field holds before
/// those of the structure that has the field.
#[test]
fn the_last_structure_of_a_stream_has_instances_after_it() {
    let s = "s: {seq: [{id: k, type: u1}], instances: {w: {type: u1}, x: {type: u1}}}";
    let types = format!("types:\n  {s}\n  q: {{seq: [{{id: v, type: b3}}, {{id: b, type: s}}]}}\n");
    let of = |field: &str, keys: &str, input: &[u8]| {
        let fields = format!("  - {{id: n, type: u1}}\n  - {{id: a, {field}}}\n");
        read(&seq(&fields, &format!("{keys}{types}")), input)
    };
    let input = [1, 2, 3, 4, 5];
    assert_eq!(
        of("type: s", "", &input),
        r#"{"n":1,"a":{"k":2,"w":3,"x":4}}"#
    );
    // Through another type, or a choice of both, and there or not.
    let inner = r#"{"n":1,"a":{"v":0,"b":{"k":3,"w":4,"x":5}}}"#;
    assert_eq!(of("type: q", "", &input), inner);
    let choice = "type: {switch-on: n, cases: {1: q, _: s}}";
    assert_eq!(of(choice, "", &input), inner);
    let data = r#"{"n":2,"a":{"k":2,"w":3,"x":4}}"#;
    assert_eq!(of(choice, "", &[2, 2, 3, 4, 5]), data);
    assert_eq!(of("type: s, if: n == 1", "", &[2, 2, 3, 4]), r#"{"n":2}"#);
    // The structure that has the field asks for them later.
    let keys = "instances: {far: {pos: a.w, type: u1}, sum: {value: a.x + 1}}\n";
    assert_eq!(
        of("type: s", keys, &[1, 2, 0, 4, 5]),
        r#"{"n":1,"a":{"k":2,"w":0,"x":4},"far":1,"sum":5}"#
    );
    // Beside another structure that has one, both are left out.
    let beside = types.replace("{id: v, type: b3}", "{id: v, type: o}");
    let beside =
        format!("{beside}  o: {{seq: [{{id: j, type: u1}}], instances: {{y: {{type: u1}}}}}}\n");
    let fields = "  - {id: n, type: u1}\n  - {id: a, type: q}\n";
    let data = read(&seq(fields, &beside), &input);
    assert_eq!(data, r#"{"n":1,"a":{"v":{"j":2},"b":{"k":3}}}"#);
    // Where the stream then stands is not said, and nothing else is.
    let keys = "instances: {far: {pos: _io.pos - 1, type: u1}, pos: {value: _io.pos}}\n";
    let data = r#"{"n":1,"a":{"k":2,"w":3,"x":4}}"#;
    assert_eq!(of("type: s", keys, &input), data);
}

/// A type that is handed a number, which it gives back and decides with.
const TOLD: &str = "types:
  at:
    params: [{id: p, type: u4}]
    seq: [{id: m, size: 'p == 3 ? 1 : 0'}]
    instances: {got: {value: p}}
";

#[test]
fn what_a_type_is_handed_is_worked_out_once_its_bytes_are_read() {
    // The bytes of the type are found first, and the terminator that ends
    // them is passed over when it is consumed.
    let fields = "  - {id: a, type: at(_io.pos), size: 3}
  - {id: b, type: at(_io.pos), terminator: 0x2c}
  - {id: c, type: at(_io.pos), terminator: 0x2c, consume: false}
  - {id: d, type: at(_io.pos), terminator: 0x2c, include: true}
  - {id: e, type: at(_io.pos)}
  - {id: f, type: at(_io.pos), size: 1, process: xor(1), repeat: expr, repeat-expr: 2}
  - {id: g, type: 'at(_io.eof ? 3 : 0)', size-eos: true}
";
    let source = seq(fields, TOLD);
    assert_eq!(
        read(&source, b"abcde,f,xyz"),
        "{\"a\":{\"m\":\"61\",\"got\":3},\"b\":{\"m\":\"\",\"got\":6},\"c\":{\"m\":\"\",\"got\":7},\
         \"d\":{\"m\":\"\",\"got\":8},\"e\":{\"m\":\"\",\"got\":8},\
         \"f\":[{\"m\":\"\",\"got\":9},{\"m\":\"\",\"got\":10}],\"g\":{\"m\":\"7a\",\"got\":3}}"
    );
    // One that is read at a position, and where nothing is worked out from
    // where the stream stands: nothing else changes.
    let instances =
        "instances: {i: {pos: 1, size: 2, type: at(_io.pos)}, j: {pos: 1, size: 2, type: at(3)}}\n";
    let source = seq("  - {id: a, type: u1}\n", &format!("{TOLD}{instances}"));
    assert_eq!(
        read(&source, b"abcd"),
        r#"{"a":97,"i":{"m":"62","got":3},"j":{"m":"62","got":3}}"#
    );
    // Whatever way the number takes to depend on it.
    let instances = "instances: {here: {value: _io.pos / 2 + 1}}\n";
    let fields = "  - {id: a, type: 'at([7, 8, 3, 9][_io.pos - 2])', size: 4}\n";
    let source = seq(fields, TOLD);
    assert_eq!(read(&source, b"abcd"), r#"{"a":{"m":"61","got":3}}"#);
    let source = seq(
        "  - {id: a, type: at(here), size: 4}\n",
        &format!("{TOLD}{instances}"),
    );
    assert_eq!(
        read(&source, b"abcd"),
        r#"{"a":{"m":"61","got":3},"here":3}"#
    );
    // It is worked out once: what follows finds the same number.
    let fields = "  - {id: a, type: at(here), size: 4}\n  - {id: b, size: here}\n";
    let source = seq(fields, &format!("{TOLD}{instances}"));
    assert_eq!(
        read(&source, b"abcdefgh"),
        r#"{"a":{"m":"61","got":3},"b":"656667","here":3}"#
    );
    // The data has that number too, whatever is read after.
    let fields = "  - {id: a, type: at(here), size: 4}\n  - {id: b, type: u1}\n";
    let here = "instances: {here: {value: _io.pos - 1}}\n";
    assert_eq!(
        read(&seq(fields, &format!("{TOLD}{here}")), b"abcde"),
        r#"{"a":{"m":"61","got":3},"b":101,"here":3}"#
    );
    // And so does a number that does not depend on it, beside one that does.
    let fields = "  - {id: a0, type: u1}
  - {id: a, type: 'at(three + _io.pos - 5)', size: 4}
  - {id: b, size: three}
";
    let three = "instances: {three: {value: a0 * 10 / 30 / 11}}\n";
    let source = seq(fields, &format!("{TOLD}{three}"));
    assert_eq!(
        read(&source, b"cdefghij"),
        r#"{"a0":99,"a":{"m":"64","got":3},"b":"68696a","three":3}"#
    );
    // So it is where it may not be asked for: it is worked out past the
    // bytes of the first element that asks, or after the sequence.
    let asking = |keys: &str| {
        let fields = format!("  - {{id: a0, type: u1}}\n  - {{id: a, type: at(here), {keys}}}\n");
        seq(&fields, &format!("{TOLD}{instances}"))
    };
    let perhaps = asking("size: 4, if: a0 == 1");
    assert_eq!(
        read(&perhaps, b"\x01abcd"),
        r#"{"a0":1,"a":{"m":"61","got":3},"here":3}"#
    );
    assert_eq!(read(&perhaps, b"abcd"), r#"{"a0":97,"here":1}"#);
    assert_eq!(
        read(&asking("size: 2, repeat: eos"), b"abcde"),
        r#"{"a0":97,"a":[{"m":"","got":2},{"m":"","got":2}],"here":2}"#
    );
    // Where that may be before the bytes are read, it is refused by name.
    for keys in ["size: here", "size: 2, repeat: expr, repeat-expr: 2"] {
        let data = read(&asking(keys), b"abcd");
        let refused = "t/a: type/arguments that ask first for an instance";
        assert!(data.contains(refused), "{keys}: {data}");
    }
}

#[test]
fn the_size_of_a_type_is_that_of_its_bits_added_up() {
    // Reading `p` takes three bytes: `y` starts at one.
    let keys = "types:
  p: {seq: [{id: x, type: b4}, {id: y, type: u1}, {id: w, type: b4}]}
  q: {seq: [{id: v, type: p}, {id: u, type: b1}]}
instances:
  a: {value: sizeof<p>}
  b: {value: z._sizeof}
  c: {value: bitsizeof<p>}
  d: {value: sizeof<q>}
  e: {value: bitsizeof<q>}
";
    let fields =
        "  - {id: z, type: p}\n  - {id: n, size: sizeof<p>}\n  - {id: m, size: z._sizeof - 1}\n";
    assert_eq!(
        read(&seq(fields, keys), &[0x12, 3, 0x45, 6, 7, 8]),
        "{\"z\":{\"x\":1,\"y\":3,\"w\":4},\"n\":\"0607\",\"m\":\"08\",\
         \"a\":2,\"b\":2,\"c\":16,\"d\":3,\"e\":17}"
    );
    // An element is found by what reading those before it takes.
    let keys = "types:
  p: {seq: [{id: x, type: b4}, {id: y, type: u1}, {id: w, type: b4}, {id: v, type: u1}]}
";
    let fields = "  - {id: z, type: p, repeat: expr, repeat-expr: 2}
  - {id: n, size: 'z[1].y'}
  - {id: m, size: sizeof<p>}
";
    assert_eq!(
        read(&seq(fields, keys), &[0, 1, 2, 3, 0, 1, 0, 4, 5, 6, 7, 8]),
        "{\"z\":[{\"x\":0,\"y\":1,\"w\":0,\"v\":3},{\"x\":0,\"y\":1,\"w\":0,\"v\":4}],\
         \"n\":\"05\",\"m\":\"060708\"}"
    );
}

#[test]
fn a_stream_above_that_is_the_same_stands_where_it_is_asked() {
    // The structure reads from the stream of the one above it, which has
    // gone on since the structure began: three bytes read, then five.
    let of = |types: &str| seq("  - {id: n, type: u1}\n  - {id: k, type: k}\n", types);
    let types = "types:
  k: {seq: [{id: a, type: u2}, {id: b, size: _parent._io.pos}, {id: m, type: m}]}
  m: {seq: [{id: c, type: u1}, {id: d, size: _root._io.pos - 6},
            {id: e, size: _parent._parent._io.pos - 7, if: not _root._io.eof}]}
";
    let read_all = "{\"n\":1,\"k\":{\"a\":770,\"b\":\"040506\",\"m\":{\"c\":7,\"d\":\"08\"";
    assert_eq!(
        read(&of(types), &[1, 2, 3, 4, 5, 6, 7, 8]),
        format!("{read_all}}}}}}}")
    );
    assert_eq!(
        read(&of(types), &[1, 2, 3, 4, 5, 6, 7, 8, 9]),
        format!("{read_all},\"e\":\"09\"}}}}}}")
    );
    // A byte that is begun counts.
    let types = "types:\n  k: {seq: [{id: a, type: b4}, {id: b, size: _parent._io.pos}]}\n";
    assert_eq!(
        read(&of(types), &[1, 0x23, 4, 5]),
        r#"{"n":1,"k":{"a":2,"b":"0405"}}"#
    );

    // One with bytes of its own: they are passed over before it is read,
    // and the stream above stands after them.
    let of = |types: &str| seq("  - {id: k, type: k, size: 4, repeat: eos}\n", types);
    let types = "types:\n  k: {seq: [{id: a, type: u1}, {id: b, size: _parent._io.pos / 4}]}\n";
    assert_eq!(
        read(&of(types), &[1, 2, 3, 4, 5, 6, 7, 8]),
        r#"{"k":[{"a":1,"b":"02"},{"a":5,"b":"0607"}]}"#
    );
    // One inside it goes on in the bytes of the structure and leaves the
    // file where it is.
    let types = "types:
  k: {seq: [{id: a, type: u1}, {id: m, type: m}]}
  m: {seq: [{id: b, type: u1}, {id: c, size: _parent._io.pos - 1}, {id: d, size: 5 - _root._io.pos}]}
";
    assert_eq!(
        read(&of(types), &[1, 2, 3, 4]),
        r#"{"k":[{"a":1,"m":{"b":2,"c":"03","d":"04"}}]}"#
    );

    // Read both ways, or below a structure that the description names, it
    // is refused.
    let moving = "expr/place in a stream that is still read, asked from another structure";
    let types = "types:\n  k: {seq: [{id: a, type: u1}, {id: b, size: _parent._io.pos}]}\n";
    let both = "  - {id: k, type: k}\n  - {id: l, type: k, size: 4}\n";
    let data = read(&seq(both, types), &[0; 9]);
    assert!(data.contains(&format!("t::k/b: {moving}")), "{data}");
    let types = "types:
  k: {seq: [{id: m, type: m, parent: _parent}]}
  m: {seq: [{id: a, type: u1}, {id: b, size: _parent._io.pos}]}
";
    let data = read(&seq("  - {id: k, type: k}\n", types), &[0; 9]);
    assert!(data.contains(&format!("t::m/b: {moving}")), "{data}");
    // A structure beside this one stood somewhere when it ended.
    let types = "types:
  l: {seq: [{id: a, type: u1}]}
  k: {seq: [{id: b, size: _parent.l._io.pos}]}
";
    let beside = "  - {id: l, type: l}\n  - {id: k, type: k}\n";
    let data = read(&seq(beside, types), &[0; 9]);
    assert!(data.contains(&format!("t/k: {moving}")), "{data}");
    let beside = beside.replace("type: l}", "type: l, size: 3}");
    assert_eq!(
        read(&seq(&beside, types), &[1, 2, 3, 4]),
        r#"{"l":{"a":1},"k":{"b":"04"}}"#
    );
}

#[test]
fn an_element_that_an_index_chooses_says_where_its_stream_stands() {
    // `xs` have bytes of their own and stop after three of them, `ys` have
    // the file; `b` is one byte of two.
    let of = |asked: &str| {
        let fields = format!(
            "  - {{id: n, type: u1}}
  - {{id: xs, type: x, size: 5, repeat: expr, repeat-expr: 2}}
  - {{id: ys, type: x, repeat: expr, repeat-expr: 2}}
  - {{id: ts, type: o, terminator: 0, repeat: expr, repeat-expr: 2}}
  - {{id: z, size: '{asked}'}}
"
        );
        let types = "types:
  o: {seq: [{id: v, type: u1}]}
  x: {seq: [{id: a, type: o}, {id: b, type: o, size: 2}]}
";
        seq(&fields, types)
    };
    let mut input = vec![1];
    input.extend([1; 16]);
    // Of the two that end at a zero, the first is read to its end.
    input.extend([9, 0, 9, 9, 0]);
    let before = input.len();
    input.extend([0xaa; 30]);
    let z = |asked: &str| {
        let data = read(&of(asked), &input);
        let (_, z) = data.split_once(r#""z":""#).unwrap_or(("", &data));
        z.strip_suffix("\"}").map(|z| z.len() / 2).ok_or(data)
    };
    for one in ["0", "1", "n", "n - 1"] {
        assert_eq!(z(&format!("xs[{one}]._io.pos")), Ok(3), "{one}");
        assert_eq!(z(&format!("xs[{one}]._io.eof ? 1 : 2")), Ok(2), "{one}");
        // One of its own, and one in the bytes of the element.
        assert_eq!(z(&format!("xs[{one}].b._io.pos")), Ok(1), "{one}");
        assert_eq!(z(&format!("xs[{one}].a._io.pos")), Ok(3), "{one}");
        assert_eq!(z(&format!("ys[{one}].b._io.pos")), Ok(1), "{one}");
        // That of the file is where the file stands.
        assert_eq!(z(&format!("ys[{one}]._io.pos - 20")), Ok(before - 20));
        assert_eq!(z(&format!("ys[{one}].a._io.pos - 20")), Ok(before - 20));
        assert_eq!(z(&format!("ys[{one}]._io.eof ? 1 : 2")), Ok(2), "{one}");
    }
    for (one, size) in [("first", 3), ("last", 3)] {
        assert_eq!(z(&format!("xs.{one}._io.pos")), Ok(size));
        assert_eq!(z(&format!("ys.{one}._io.pos - 20")), Ok(before - 20));
    }
    assert_eq!(z("ts[0]._io.eof ? 1 : 2"), Ok(1));
    assert_eq!(z("ts[1]._io.eof ? 1 : 2"), Ok(2));
    assert_eq!(z("ts.last._io.pos"), Ok(1));
    // Seen as the type that it is.
    assert_eq!(z("ts[0].as<o>._io.pos"), Ok(1));
    assert_eq!(z("ys[1].as<x>.b._io.pos"), Ok(1));
    // There has to be such an element, whatever stream it reads from.
    for asked in [
        "xs[2]",
        "ys[2]",
        "ys[n + 1]",
        "xs[n + 1]",
        "ys[0 - n]",
        "ys[n - 2].a",
    ] {
        let found = z(&format!("{asked}._io.pos > 0 ? 1 : 2"));
        assert_eq!(found, Err("no match".to_string()), "{asked}");
    }
    let none = of("ys.last._io.pos - 20").replace("repeat-expr: 2", "repeat-expr: n - 1");
    assert_eq!(read(&none, &input), "no match");
}
