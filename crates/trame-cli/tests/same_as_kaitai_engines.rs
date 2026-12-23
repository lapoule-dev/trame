//! What a description that Kaitai accepts gives in trame, by both engines,
//! where trame once gave something else or refused it. The values were
//! worked out by hand from the bytes.

use trame_cli::{Engine, Parser};
use trame_core::model::Library;
use trame_ksy::import::import;

/// The data a description finds in these bytes, the same by both engines;
/// why there is none otherwise: what is refused, or `no match`.
fn read(description: &str, input: &[u8]) -> String {
    let library = Library::alone(import(description).unwrap_or_else(|error| panic!("{error}")));
    let run = |engine| {
        let parser = Parser::new(&library, engine).map_err(|error| error.to_string())?;
        let data = parser.data(input).map_err(|error| error.to_string())?;
        data.map(|data| data.json).ok_or("no match".to_string())
    };
    let [one, other] = [Engine::Reference, Engine::Compiled].map(run);
    assert_eq!(one, other, "the engines differ: {description}");
    one.unwrap_or_else(|why| why)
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
