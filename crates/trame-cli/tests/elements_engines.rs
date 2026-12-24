//! Elements of an array asked for while the array is read, which are written
//! down as they are read, and values asked for through the structures around
//! them: every engine gives the same data, and the data is what Kaitai gives
//! of these descriptions.

use trame_cli::{Engine, Parser};
use trame_core::model::Library;
use trame_ksy::import::import;

const INPUT: &[u8] = b"zyxwzyxwzyxwzyxw";

/// What every engine gives of an input, or that it is no match.
fn read(description: &str, input: &[u8]) -> Option<String> {
    let source =
        format!("meta: {{id: t, endian: le, bit-endian: be, encoding: UTF-8}}\n{description}");
    let library = Library::alone(import(&source).unwrap_or_else(|e| panic!("{e}\n{source}")));
    let given = Engine::ALL.map(|engine| {
        let parser =
            Parser::new(&library, engine).unwrap_or_else(|refused| panic!("{refused}\n{source}"));
        assert_eq!(parser.unread(), Vec::<String>::new(), "{source}");
        parser.data(input).unwrap().map(|data| data.json)
    });
    let [first, others @ ..] = given;
    for other in others {
        assert_eq!(other, first, "the engines differ\n{source}");
    }
    first
}

/// Descriptions, each with an input and the data it gives.
fn gives(cases: &[(&str, &[u8], &str)]) {
    for (description, input, data) in cases {
        assert_eq!(
            read(description, input).as_deref(),
            Some(*data),
            "{description}"
        );
    }
}

#[test]
fn an_element_asks_for_any_that_is_before_it() {
    gives(&[
        // Of a structure that it holds, handed to one that the next holds.
        (
            r#"seq:
  - {id: x, type: p(_index), repeat: expr, repeat-expr: 3}
types:
  p: {params: [{id: i, type: u1}], seq: [{id: a, type: u1}, {id: r, type: "r(i, i == 0 ? 0 : _parent.x[i - 1].r.v)"}]}
  r: {params: [{id: h, type: u1}, {id: k, type: u1}], seq: [{id: v, type: u1}, {id: w, type: u1, if: "h == 2 and k == 119"}]}"#,
            INPUT,
            r#"{"x":[{"a":122,"r":{"v":121}},{"a":120,"r":{"v":119}},{"a":122,"r":{"v":121,"w":120}}]}"#,
        ),
        // A computed instance of it, and one that takes it from the one
        // before.
        (
            r#"seq:
  - {id: x, type: p(_index), repeat: eos}
instances:
  m: {value: "x[0].t + x[x.size - 1].t"}
types:
  p: {params: [{id: i, type: u1}], seq: [{id: a, type: u1}], instances: {t: {value: "a + (i == 0 ? 0 : _parent.x[i - 1].a)"}}}"#,
            b"zyxwz",
            r#"{"x":[{"a":122,"t":122},{"a":121,"t":243},{"a":120,"t":241},{"a":119,"t":239},{"a":122,"t":241}],"m":363}"#,
        ),
        // What it reads where it says, and then asks for of another.
        (
            r#"seq:
  - {id: x, type: p(_index), repeat: expr, repeat-expr: 3}
types:
  p: {params: [{id: i, type: u1}], seq: [{id: a, type: u1}, {id: c, type: u1, if: "i == 0 or _parent.x[0].n == 121"}], instances: {n: {pos: a - 121, type: u1, if: a > 120}}}"#,
            INPUT,
            r#"{"x":[{"a":122,"c":121,"n":121},{"a":120,"c":119},{"a":122,"c":121,"n":121}]}"#,
        ),
        // Once all are read: each is asked for the one before, whoever asks.
        (
            r#"seq:
  - {id: x, type: p(_index), repeat: expr, repeat-expr: 3}
  - {id: z, type: u1, if: "x[1].n == 122 and x.last.n == 121"}
types:
  p: {params: [{id: i, type: u1}], seq: [{id: a, type: u1}], instances: {n: {value: "_parent.x[i - 1].a", if: i > 0}}}"#,
            INPUT,
            r#"{"x":[{"a":122},{"a":121,"n":122},{"a":120,"n":121}],"z":119}"#,
        ),
        // Where the stream stood as its own sequence asked.
        (
            r#"seq:
  - {id: x, type: p(_index), repeat: expr, repeat-expr: 3}
types:
  p: {params: [{id: i, type: u1}], seq: [{id: a, type: u1}, {id: k, size: 0, if: "o > 100"}, {id: c, type: u1, if: "i == 2 and _parent.x[i - 2].o == 1"}], instances: {o: {value: _io.pos}}}"#,
            INPUT,
            r#"{"x":[{"a":122,"o":1},{"a":121,"o":2},{"a":120,"c":119,"o":3}]}"#,
        ),
    ]);
}

#[test]
fn each_sort_of_value_is_written_down() {
    gives(&[
        // Floats.
        (
            r#"seq:
  - {id: x, type: p(_index), repeat: expr, repeat-expr: 2}
types:
  p: {params: [{id: i, type: u1}], seq: [{id: f, type: f4}, {id: g, type: f8}, {id: c, type: u1, if: "i == 0 or _parent.x[0].f > 1.25 and _parent.x[0].g == -0.5"}]}"#,
            b"\x00\x00\xc0?\x00\x00\x00\x00\x00\x00\xe0\xbfc\x00\x00 @\x00\x00\x00\x00\x00\x00\xd0?d",
            r#"{"x":[{"f":1.5,"g":-0.5,"c":99},{"f":2.5,"g":0.25,"c":100}]}"#,
        ),
        // Integers of eight bytes, with a sign and without.
        (
            r#"seq:
  - {id: x, type: p(_index), repeat: expr, repeat-expr: 2}
types:
  p: {params: [{id: i, type: u1}], seq: [{id: a, type: u8}, {id: b, type: s8}, {id: c, type: u1, if: "i == 0 or _parent.x[0].a > 0x8000000000000000 and _parent.x[0].b < 0"}]}"#,
            b"\xff\xff\xff\xff\xff\xff\xff\xf0\xfe\xff\xff\xff\xff\xff\xff\xffc\xff\xff\xff\xff\xff\xff\xff\xf0\xfe\xff\xff\xff\xff\xff\xff\xffc",
            r#"{"x":[{"a":17365880163140632575,"b":-2,"c":99},{"a":17365880163140632575,"b":-2,"c":99}]}"#,
        ),
        // Bytes and strings.
        (
            r#"seq:
  - {id: x, type: p(_index), repeat: expr, repeat-expr: 3}
types:
  p: {params: [{id: i, type: u1}], seq: [{id: a, size: "i == 0 ? 1 : _parent.x[0].s.length"}, {id: s, type: str, size: 2}, {id: c, type: u1, if: "i > 0 and _parent.x[0].s == \"yx\" and _parent.x[i - 1].a == [122]"}]}"#,
            INPUT,
            r#"{"x":[{"a":"7a","s":"yx"},{"a":"777a","s":"yx","c":119},{"a":"7a79","s":"xw"}]}"#,
        ),
        // Arrays that the element holds, how many they have, and their last.
        (
            r#"seq:
  - {id: x, type: p(_index), repeat: expr, repeat-expr: 4}
types:
  p: {params: [{id: i, type: u1}], seq: [{id: y, type: u1, repeat: expr, repeat-expr: "i == 0 ? 1 : _parent.x[i - 1].y.size + 1"}, {id: c, type: u1, if: "i == 0 or _parent.x[i - 1].y.last > 118"}]}"#,
            INPUT,
            r#"{"x":[{"y":[122],"c":121},{"y":[120,119],"c":122},{"y":[121,120,119],"c":122},{"y":[121,120,119,122],"c":121}]}"#,
        ),
        // One element of them, in a structure between.
        (
            r#"seq:
  - {id: x, type: p(_index), repeat: expr, repeat-expr: 3}
types:
  p: {params: [{id: i, type: u1}], seq: [{id: h, type: q}, {id: c, type: u1, if: "i == 0 or _parent.x[0].h.k == 122 and _parent.x[0].h.y[1] == 120"}]}
  q: {seq: [{id: k, type: u1}, {id: y, type: u1, repeat: expr, repeat-expr: 2}]}"#,
            INPUT,
            r#"{"x":[{"h":{"k":122,"y":[121,120]},"c":119},{"h":{"k":122,"y":[121,120]},"c":119},{"h":{"k":122,"y":[121,120]},"c":119}]}"#,
        ),
        // Bits, a boolean and an enum.
        (
            r#"seq:
  - {id: x, type: p(_index), repeat: expr, repeat-expr: 4}
  - {id: z, type: u1}
enums: {e: {3: three}}
types:
  p: {params: [{id: i, type: u1}], seq: [{id: a, type: b1}, {id: b, type: b3, enum: e}, {id: c, type: b4, if: "i == 0 or not _parent.x[0].a and _parent.x[i - 1].b != e::three"}]}"#,
            INPUT,
            r#"{"x":[{"a":false,"b":7,"c":10},{"a":false,"b":7,"c":9},{"a":false,"b":7,"c":8},{"a":false,"b":7,"c":7}],"z":122}"#,
        ),
        // Values of elements of two types.
        (
            r#"seq:
  - {id: x, type: {switch-on: _index % 2, cases: {0: p(_index), 1: q(_index)}}, repeat: expr, repeat-expr: 4}
  - {id: z, type: u1, if: "x[3].as<q>.k == 121"}
types:
  p: {params: [{id: i, type: u1}], seq: [{id: a, type: u1}, {id: c, type: u1, if: "i >= 2 and _parent.x[i - 1].as<q>.k == 121"}]}
  q: {params: [{id: i, type: u1}], seq: [{id: k, type: u1}, {id: c, type: u1, if: "_parent.x[i - 1].as<p>.a == 122"}]}"#,
            INPUT,
            r#"{"x":[{"a":122},{"k":121,"c":120},{"a":119,"c":122},{"k":121}],"z":120}"#,
        ),
    ]);
}

#[test]
fn elements_that_are_values_are_written_down() {
    gives(&[
        // Strings, whose text is not their bytes.
        (
            r#"seq:
  - {id: x, type: str, encoding: UTF-16LE, size: "_index == 0 ? 2 : x[0].length * 4", repeat: expr, repeat-expr: 3}
  - {id: z, size: "x[2].length"}"#,
            b"a\x00b\x00c\x00d\x00e\x00f\x00",
            r#"{"x":["a","bc","de"],"z":"6600"}"#,
        ),
        // Compared.
        (
            r#"seq:
  - {id: x, type: str, size: "_index == 0 ? 1 : x[0] == \"z\" ? 2 : 3", repeat: expr, repeat-expr: 3}
  - {id: z, size: "x[2].length"}"#,
            INPUT,
            r#"{"x":["z","yx","wz"],"z":"7978"}"#,
        ),
        // Bytes, one of them, and how many.
        (
            r#"seq:
  - {id: x, size: "_index == 0 ? 1 : x[0][0] - 120 + _index", repeat: expr, repeat-expr: 3}
  - {id: z, size: "x[2].length"}"#,
            INPUT,
            r#"{"x":["7a","797877","7a797877"],"z":"7a797877"}"#,
        ),
        // Numbers, of the types that each chooses.
        (
            r#"seq:
  - {id: x, type: {switch-on: "_index == 0 ? 0 : x[0] == 122 ? 1 : 2", cases: {0: u1, 1: u2, 2: u4}}, repeat: expr, repeat-expr: 3}
  - {id: z, type: u1, if: "x[2] == 0x7a77"}"#,
            INPUT,
            r#"{"x":[122,30841,31351],"z":121}"#,
        ),
        // The least of those before it.
        (
            r#"seq:
  - {id: x, size: "_index > 0 and x.min == [121] ? 2 : 1", repeat: expr, repeat-expr: 4}
  - {id: z, size: "x[3].length + x[1].length"}"#,
            INPUT,
            r#"{"x":["7a","79","7877","7a"],"z":"7978"}"#,
        ),
        // The last of them.
        (
            r#"seq:
  - {id: x, size: "_index > 0 and x.last == [122] ? 2 : 1", repeat: expr, repeat-expr: 4}
  - {id: z, size: "x[1].length + x[0].length"}"#,
            INPUT,
            r#"{"x":["7a","7978","77","7a"],"z":"797877"}"#,
        ),
    ]);
}

#[test]
fn an_array_is_written_down_wherever_it_ends() {
    gives(&[
        // Where the stream ends.
        (
            r#"seq:
  - {id: x, type: p(_index), repeat: eos}
types:
  p: {params: [{id: i, type: u1}], seq: [{id: a, type: u1}, {id: c, type: u1, if: "i == 0 or _parent.x[0].c == 121 and i % 2 == 0"}]}"#,
            b"zyxwvutsr",
            r#"{"x":[{"a":122,"c":121},{"a":120},{"a":119,"c":118},{"a":117},{"a":116,"c":115},{"a":114}]}"#,
        ),
        // Where one says that it is the last, for what the first is.
        (
            r#"seq:
  - {id: x, type: p(_index), repeat: until, repeat-until: "_.a == x[0].c - 1"}
  - {id: z, type: u1, if: "x.last.a == 120 and x[1].c == 119"}
types:
  p: {params: [{id: i, type: u1}], seq: [{id: a, type: u1}, {id: c, type: u1, if: "i == 0 or _parent.x[i - 1].a % 2 == 0"}]}"#,
            INPUT,
            r#"{"x":[{"a":122,"c":121},{"a":120,"c":119}],"z":122}"#,
        ),
        // Where the last one is empty.
        (
            r#"seq:
  - {id: x, size: "_index < 2 ? 1 : x[0][0] - 122", repeat: until, repeat-until: "_.length == 0"}
  - {id: z, size: "x[1].length + x[2].length"}"#,
            INPUT,
            r#"{"x":["7a","79",""],"z":"78"}"#,
        ),
        // Where there is none.
        (
            r#"seq:
  - {id: x, type: p(_index), repeat: expr, repeat-expr: 0}
  - {id: z, type: u1, if: "x.size == 0"}
types:
  p: {params: [{id: i, type: u1}], seq: [{id: a, type: u1}, {id: c, type: u1, if: "i > 1 and _parent.x[0].a == 122"}]}"#,
            INPUT,
            r#"{"x":[],"z":122}"#,
        ),
        // Of an instance, read elsewhere.
        (
            r#"seq:
  - {id: k, type: u1}
  - {id: z, type: u1, if: "k == 122 and o[1].c == 119 and o.last.a == 122"}
instances:
  o: {pos: 1, type: p(_index), repeat: expr, repeat-expr: 3, if: k == 122}
types:
  p: {params: [{id: i, type: u1}], seq: [{id: a, type: u1}, {id: c, type: u1, if: "i == 0 or _parent.o[0].c == 120 and i == 1"}]}"#,
            INPUT,
            r#"{"k":122,"o":[{"a":121,"c":120},{"a":119,"c":122},{"a":121}]}"#,
        ),
    ]);
}

#[test]
fn arrays_that_are_written_down_hold_one_another() {
    gives(&[
        // Each of its own: the inner one starts again in each element.
        (
            r#"seq:
  - {id: x, type: p(_index), repeat: expr, repeat-expr: 3}
  - {id: z, type: u1, if: "x[2].y[1].c == 109"}
types:
  p: {params: [{id: i, type: u1}], seq: [{id: y, type: q(_index), repeat: expr, repeat-expr: 2}, {id: c, type: u1, if: "i == 0 or _parent.x[0].c == 118"}]}
  q: {params: [{id: j, type: u1}], seq: [{id: b, type: u1}, {id: c, type: u1, if: "j == 0 or _parent.y[0].c > 0"}]}"#,
            b"zyxwvutsrqponmlkjihgfedcba",
            r#"{"x":[{"y":[{"b":122,"c":121},{"b":120,"c":119}],"c":118},{"y":[{"b":117,"c":116},{"b":115,"c":114}],"c":113},{"y":[{"b":112,"c":111},{"b":110,"c":109}],"c":108}],"z":107}"#,
        ),
        // The inner one alone, in elements that are read again.
        (
            r#"seq:
  - {id: x, type: p, repeat: expr, repeat-expr: 3}
  - {id: z, type: u1, if: "x[1].y[1].c == 119"}
types:
  p: {seq: [{id: y, type: q(_index), repeat: expr, repeat-expr: 2}]}
  q: {params: [{id: j, type: u1}], seq: [{id: b, type: u1}, {id: c, type: u1, if: "j > 0 and _parent.y[0].b > 0"}]}"#,
            INPUT,
            r#"{"x":[{"y":[{"b":122},{"b":121,"c":120}]},{"y":[{"b":119},{"b":122,"c":121}]},{"y":[{"b":120},{"b":119,"c":122}]}]}"#,
        ),
        // Two side by side, one of which asks for the other.
        (
            r#"seq:
  - {id: x, type: p(_index), repeat: expr, repeat-expr: 3}
  - {id: y, type: q(_index), repeat: expr, repeat-expr: 3}
types:
  p: {params: [{id: i, type: u1}], seq: [{id: a, type: u1}, {id: c, type: u1, if: "i > 0 and _parent.x[0].a == 122"}]}
  q: {params: [{id: i, type: u1}], seq: [{id: a, type: u1}, {id: c, type: u1, if: "i > 0 and _parent.y[0].a == 121 and _parent.x[i].c == 120"}]}"#,
            INPUT,
            r#"{"x":[{"a":122},{"a":121,"c":120},{"a":119,"c":122}],"y":[{"a":121},{"a":120,"c":119},{"a":122}]}"#,
        ),
        // A type inside itself, whose elements hold one of the same.
        (
            r#"seq:
  - {id: t, type: node(0)}
types:
  node:
    params: [{id: i, type: u1}]
    seq:
      - {id: n, type: u1}
      - {id: y, type: node(_index), repeat: expr, repeat-expr: n}
      - {id: v, type: u1, if: "i == 0 or _parent.as<node>.y[0].v == 5"}"#,
            &[3, 0, 5, 2, 0, 5, 0, 6, 7, 0, 7, 8],
            r#"{"t":{"n":3,"y":[{"n":0,"y":[],"v":5},{"n":2,"y":[{"n":0,"y":[],"v":5},{"n":0,"y":[],"v":6}],"v":7},{"n":0,"y":[],"v":7}],"v":8}}"#,
        ),
    ]);
}

#[test]
fn what_is_in_a_stream_of_its_own_is_written_down() {
    gives(&[
        // Decoded: the bytes are no longer there once the element is read.
        (
            r#"seq:
  - {id: x, type: p(_index), size: 2, process: xor(1), repeat: expr, repeat-expr: 3}
types:
  p: {params: [{id: i, type: u1}], seq: [{id: a, type: u1}, {id: c, type: u1, if: "i == 0 or _parent.x[0].c == 120"}], instances: {l: {pos: 0, type: u1}}}"#,
            INPUT,
            r#"{"x":[{"a":123,"c":120,"l":123},{"a":121,"c":118,"l":121},{"a":123,"c":120,"l":123}]}"#,
        ),
        // Bytes of it.
        (
            r#"seq:
  - {id: x, type: p(_index), size: 3, process: xor(1), repeat: expr, repeat-expr: 3}
  - {id: z, size: "x[1].b[0] - 121"}
types:
  p: {params: [{id: i, type: u1}], seq: [{id: a, type: u1}, {id: b, size: "i == 0 ? 2 : _parent.x[0].b == [120, 121] ? 1 : 0"}]}"#,
            INPUT,
            r#"{"x":[{"a":123,"b":"7879"},{"a":118,"b":"7b"},{"a":121,"b":"76"}],"z":"7978"}"#,
        ),
    ]);
}

#[test]
fn an_array_that_takes_too_many_bytes_to_write_down_is_an_error_of_every_engine() {
    // 40 bytes for each element of one byte: past the bytes that a run may
    // hold it gives up, and says so.
    let source = "meta: {id: t}
seq:
  - {id: x, type: p(_index), repeat: eos}
types:
  p: {params: [{id: i, type: u4}], seq: [{id: a, type: u1}, {id: c, size: 0, if: 'i == 1 and _parent.x[0].a == 1'}]}";
    let library = Library::alone(import(source).unwrap());
    let input = vec![1; 300_000];
    for engine in Engine::ALL {
        let parser = Parser::new(&library, engine).unwrap();
        assert!(parser.data(&input[..100_000]).unwrap().is_some());
        let Err(error) = parser.data(&input) else {
            panic!("no error");
        };
        let error = error.to_string();
        assert!(error.contains("bytes decoded"), "{error}");
    }
}

#[test]
fn a_first_type_read_inside_itself_has_a_parent_there() {
    // What it asks of it goes from `p`, whatever it is. The outermost
    // structure has none, and does not ask.
    let of = |asks: &str| {
        format!(
            r#"seq:
  - {{id: n, type: u1}}
  - {{id: x, type: p, if: n == 122}}
  - {{id: g, type: u1, if: '{asks}'}}
types:
  p: {{seq: [{{id: s, type: str, size: 2}}, {{id: l, type: u1, repeat: expr, repeat-expr: 2}}, {{id: i, type: t}}]}}"#
        )
    };
    let input = b"zyxwz\x01\x02\x03";
    let given = r#"{"n":122,"x":{"s":"yx","l":[119,122],"i":{"n":1,"g":2}},"g":3}"#;
    let without = r#"{"n":122,"x":{"s":"yx","l":[119,122],"i":{"n":1}},"g":2}"#;
    for (asks, data) in [
        (r#"_parent.as<p>.s == "yx""#, given),
        (r#"_parent.as<p>.s == "xy""#, without),
        ("_parent.as<p>.l[1] == 122", given),
        (
            "_parent.as<p>.l.size == 2 and _parent.as<p>.l.last > n",
            given,
        ),
        ("_parent._parent.as<t>.n == 122", given),
    ] {
        let source = of(&format!("n == 122 or {asks}"));
        assert_eq!(read(&source, input).as_deref(), Some(data), "{asks}");
        // Where the outermost asks too, there is nothing to ask.
        assert_eq!(read(&of(asks), input), None, "{asks}");
        assert_eq!(
            read(&of(&format!("n == 1 and {asks}")), b"\x05\x06").as_deref(),
            Some(r#"{"n":5}"#)
        );
    }
}

#[test]
fn an_element_of_the_first_type_asks_the_first_type_that_holds_it() {
    gives(&[(
        "seq:
  - {id: n, type: u1}
  - {id: x, type: t, repeat: expr, repeat-expr: 'n == 122 ? 2 : 0'}
  - {id: g, type: u1, if: n == 122 or _parent.as<t>.n == 122}
  - {id: h, size: 0, if: n != 122 and _parent.as<t>.x.size > 0}",
        INPUT,
        r#"{"n":122,"x":[{"n":121,"x":[],"g":120},{"n":119,"x":[],"g":122,"h":""}],"g":121}"#,
    )]);
}

#[test]
fn what_an_instance_asks_of_no_parent_is_left_out_of_the_outermost_alone() {
    gives(&[(
        "seq:
  - {id: n, type: u1}
  - {id: x, type: p, if: n == 122}
  - {id: g, type: u1}
instances:
  w: {pos: _parent.as<p>.k - 119, type: u1}
types:
  p: {seq: [{id: k, type: u1}, {id: i, type: t}]}",
        b"zx\x01\x05\x06",
        r#"{"n":122,"x":{"k":120,"i":{"n":1,"g":5,"w":120}},"g":6}"#,
    )]);
}

#[test]
fn a_value_made_of_a_field_read_later_is_worked_out_where_it_is_asked_for() {
    gives(&[
        (
            "seq:
  - {id: x, type: p}
  - {id: m, type: u1}
  - {id: z, type: u1, if: 'x.v == 121'}
types:
  p: {seq: [{id: a, type: u1}], instances: {v: {value: _root.m}}}",
            INPUT,
            r#"{"x":{"a":122,"v":121},"m":121,"z":120}"#,
        ),
        (
            "seq:
  - {id: x, type: o}
  - {id: m, type: u1}
  - {id: z, type: u1, if: 'x.p.v == 242'}
types:
  o: {seq: [{id: p, type: p}]}
  p: {seq: [{id: a, type: u1}], instances: {v: {value: _root.m * 2}}}",
            INPUT,
            r#"{"x":{"p":{"a":122,"v":242}},"m":121,"z":120}"#,
        ),
        (
            "seq:
  - {id: x, type: p}
  - {id: m, type: u1}
  - {id: z, type: u1, if: 'x.v == 244'}
types:
  p: {seq: [{id: a, type: u1}], instances: {v: {value: w + a}, w: {value: _parent.m + 1}}}",
            INPUT,
            r#"{"x":{"a":122,"v":244,"w":122},"m":121,"z":120}"#,
        ),
        (
            "seq:
  - {id: x, type: p}
  - {id: m, type: u1}
  - {id: y, type: q}
types:
  p: {seq: [{id: a, type: u1}], instances: {v: {value: _root.m}}}
  q: {seq: [{id: b, type: u1, if: _root.x.v == 121}, {id: c, type: u1, if: _parent.x.v == 1}]}",
            INPUT,
            r#"{"x":{"a":122,"v":121},"m":121,"y":{"b":120}}"#,
        ),
        (
            "seq:
  - {id: x, type: p}
  - {id: m, type: u1}
  - {id: z, type: u1, if: j == 122}
instances: {j: {value: x.v + 1}}
types:
  p: {seq: [{id: a, type: u1}], instances: {v: {value: _root.m}}}",
            INPUT,
            r#"{"x":{"a":122,"v":121},"m":121,"z":120,"j":122}"#,
        ),
        (
            "seq:
  - {id: x, type: p}
  - {id: m, type: u1}
  - {id: z, type: u1, if: x.v == 121}
types:
  p: {seq: [{id: a, type: u1}], instances: {v: {value: _parent.m}}}",
            INPUT,
            r#"{"x":{"a":122,"v":121},"m":121,"z":120}"#,
        ),
        (
            "seq:
  - {id: x, type: o}
  - {id: m, type: u1}
  - {id: z, type: u1, if: x.p.v == 121}
types:
  o: {seq: [{id: p, type: p}]}
  p: {seq: [{id: a, type: u1}], instances: {v: {value: _parent._parent.m}}}",
            INPUT,
            r#"{"x":{"p":{"a":122,"v":121}},"m":121,"z":120}"#,
        ),
        (
            "seq:
  - {id: n, type: u1}
  - {id: x, type: p(n)}
  - {id: m, type: u1}
  - {id: z, type: u1, if: 'x.v == 122 + 121 * 2 + 120'}
types:
  p: {params: [{id: k, type: u1}], seq: [{id: a, type: u1}], instances: {v: {value: _root.m + k + a * 2}}}",
            INPUT,
            r#"{"n":122,"x":{"a":121,"v":484},"m":120,"z":119}"#,
        ),
        (
            "seq:
  - {id: x, type: p}
  - {id: m, type: u1}
instances:
  q: {pos: x.v - 121, type: u1}
  w: {value: x.v + 1}
types:
  p: {seq: [{id: a, type: u1}], instances: {v: {value: _root.m}}}",
            INPUT,
            r#"{"x":{"a":122,"v":121},"m":121,"q":122,"w":122}"#,
        ),
        (
            "seq:
  - {id: x, type: p}
  - {id: m, type: u1}
  - {id: s, size: x.v - 119}
  - {id: l, type: u1, repeat: expr, repeat-expr: x.v - 118}
  - {id: c, type: {switch-on: x.v, cases: {121: u2, 7: u1}}}
  - {id: g, type: q(x.v), valid: {expr: x.v == 121}}
types:
  p: {seq: [{id: a, type: u1}], instances: {v: {value: _root.m}}}
  q: {params: [{id: k, type: u1}], seq: [{id: b, type: u1, if: k == 121}]}",
            INPUT,
            r#"{"x":{"a":122,"v":121},"m":121,"s":"7877","l":[122,121,120],"c":31351,"g":{"b":121}}"#,
        ),
        (
            "seq:
  - {id: x, type: p}
  - {id: m, type: u1}
  - {id: l, type: u1, repeat: until, repeat-until: _ == x.v - 1 or _io.eof}
types:
  p: {seq: [{id: a, type: u1}], instances: {v: {value: _root.m}}}",
            b"zyzzxab",
            r#"{"x":{"a":122,"v":121},"m":121,"l":[122,122,120]}"#,
        ),
        (
            "seq:
  - {id: x, type: p}
  - {id: s, type: h}
  - {id: z, type: u1, if: x.v == 121}
types:
  h: {seq: [{id: m, type: u1}]}
  p: {seq: [{id: a, type: u1}], instances: {v: {value: _root.s.m}}}",
            INPUT,
            r#"{"x":{"a":122,"v":121},"s":{"m":121},"z":120}"#,
        ),
        (
            "seq:
  - {id: x, type: p}
  - {id: m, type: u1}
  - {id: y, type: q}
types:
  p: {seq: [{id: a, type: u1}], instances: {v: {value: _parent.m + a}}}
  q: {seq: [{id: m, type: u1}, {id: a, type: u1}, {id: b, type: u1, if: _root.x.v == 243}]}",
            INPUT,
            r#"{"x":{"a":122,"v":243},"m":121,"y":{"m":120,"a":119,"b":122}}"#,
        ),
        (
            "seq:
  - {id: x, type: p}
  - {id: m, type: u1}
  - {id: z, type: u1, if: 'x.v == 241 and x.w == 120'}
types:
  p: {seq: [{id: a, type: u1}], instances: {w: {value: a - 2}, v: {value: _root.m + w}}}",
            INPUT,
            r#"{"x":{"a":122,"w":120,"v":241},"m":121,"z":120}"#,
        ),
        (
            "seq:
  - {id: h, type: h}
types:
  p: {seq: [{id: a, type: u1}], instances: {v: {value: _parent.m}}}
  h: {seq: [{id: x, type: p}, {id: m, type: u1}, {id: y, type: q}]}
  q: {seq: [{id: b, type: u1, if: _parent.x.v == 121}]}",
            INPUT,
            r#"{"h":{"x":{"a":122,"v":121},"m":121,"y":{"b":120}}}"#,
        ),
        (
            "seq:
  - {id: x, type: p}
  - {id: m, type: u1}
  - {id: z, type: u1, if: 'x.v == 122'}
types:
  p: {seq: [{id: a, type: u1}], instances: {v: {value: 'a == 122 ? a : _root.m'}}}",
            INPUT,
            r#"{"x":{"a":122,"v":122},"m":121,"z":120}"#,
        ),
        (
            "seq:
  - {id: x, type: p}
  - {id: m, type: u1}
  - {id: z, type: u1, if: 'x.v == 121'}
types:
  p: {seq: [{id: a, type: u1}], instances: {v: {value: 'a == 121 ? a : _root.m'}}}",
            INPUT,
            r#"{"x":{"a":122,"v":121},"m":121,"z":120}"#,
        ),
        (
            "seq:
  - {id: m, type: u1}
  - {id: x, type: p}
  - {id: k, type: u1}
  - {id: z, type: u1, if: 'x.v == 242'}
types:
  p: {seq: [{id: a, type: u1}], instances: {v: {value: _root.m + _root.k}}}",
            INPUT,
            r#"{"m":122,"x":{"a":121,"v":242},"k":120,"z":119}"#,
        ),
        (
            "seq:
  - {id: l, type: h, repeat: expr, repeat-expr: 2}
types:
  p: {seq: [{id: a, type: u1}], instances: {v: {value: _parent.m}}}
  h: {seq: [{id: x, type: p}, {id: m, type: u1}, {id: z, type: u1, if: x.v == 121}]}",
            INPUT,
            r#"{"l":[{"x":{"a":122,"v":121},"m":121,"z":120},{"x":{"a":119,"v":122},"m":122}]}"#,
        ),
        (
            "seq:
  - {id: x, type: p}
  - {id: m, type: u1, if: x.a == 122}
  - {id: z, type: u1, if: 'x.v == 121'}
types:
  p: {seq: [{id: a, type: u1}], instances: {v: {value: _root.m}}}",
            INPUT,
            r#"{"x":{"a":122,"v":121},"m":121,"z":120}"#,
        ),
    ]);
}

#[test]
fn one_of_every_sort_is_worked_out_where_it_is_asked_for() {
    gives(&[
        (
            r#"seq:
  - {id: x, type: p}
  - {id: m, type: str, size: 2}
  - {id: z, type: u1, if: 'x.v == "yx" and x.v.length == 2'}
types:
  p: {seq: [{id: a, type: u1}], instances: {v: {value: _root.m}}}"#,
            INPUT,
            r#"{"x":{"a":122,"v":"yx"},"m":"yx","z":119}"#,
        ),
        (
            "seq:
  - {id: x, type: p}
  - {id: m, type: f4}
  - {id: z, type: u1, if: 'x.v > 1.25'}
types:
  p: {seq: [{id: a, type: u1}], instances: {v: {value: _root.m}}}",
            b"z\x00\x00\xc0?abc",
            r#"{"x":{"a":122,"v":1.5},"m":1.5,"z":97}"#,
        ),
        (
            "seq:
  - {id: x, type: p}
  - {id: m, type: u1, enum: e}
  - {id: z, type: u1, if: 'x.v == 1 and x.w == 121'}
enums: {e: {121: one}}
types:
  p: {seq: [{id: a, type: u1}], instances: {v: {value: '_root.m == e::one ? 1 : 2'}, w: {value: '_root.m.to_i.as<u1>'}}}",
            INPUT,
            r#"{"x":{"a":122,"v":1,"w":121},"m":{"name":"one","value":121},"z":120}"#,
        ),
        (
            r#"seq:
  - {id: x, type: p}
  - {id: m, type: str, size: 1}
  - {id: z, type: u1, if: 'x.v == "y-z"'}
types:
  p: {seq: [{id: a, type: str, size: 1}], instances: {v: {value: '_root.m + "-" + a'}}}"#,
            INPUT,
            r#"{"x":{"a":"z","v":"y-z"},"m":"y","z":120}"#,
        ),
        (
            "seq:
  - {id: x, type: p}
  - {id: m, type: u1}
  - {id: z, type: u1, if: 'x.v'}
types:
  p:
    seq: [{id: a, type: u1}]
    instances: {v: {value: 'e::one.to_i == _root.m'}}
    enums: {e: {121: one}}",
            INPUT,
            r#"{"x":{"a":122,"v":true},"m":121,"z":120}"#,
        ),
        (
            "seq:
  - {id: x, type: p}
  - {id: m, type: u8}
  - {id: z, type: u1, if: 'x.v > 1'}
types:
  p: {seq: [{id: a, type: u1}], instances: {v: {value: _root.m}}}",
            b"\x01\xff\xff\xff\xff\xff\xff\xff\xff\x02",
            r#"{"x":{"a":1,"v":18446744073709551615},"m":18446744073709551615,"z":2}"#,
        ),
        (
            "seq:
  - {id: x, type: p}
  - {id: m, size: 3}
  - {id: z, type: u1, if: 'x.v[1] == 120 and x.v.size == 3 and x.v == [121, 120, 119]'}
types:
  p: {seq: [{id: a, type: u1}], instances: {v: {value: _root.m}}}",
            INPUT,
            r#"{"x":{"a":122,"v":"797877"},"m":"797877","z":122}"#,
        ),
        (
            r#"seq:
  - {id: x, type: p}
  - {id: m, type: str, size: 3}
  - {id: z, type: u1, if: 'x.v == "xw" and x.w == 3'}
types:
  p: {seq: [{id: a, type: u1}], instances: {v: {value: '_root.m.substring(1, 3)'}, w: {value: _root.m.length}}}"#,
            INPUT,
            r#"{"x":{"a":122,"v":"xw","w":3},"m":"yxw","z":122}"#,
        ),
        (
            "seq:
  - {id: x, type: p}
  - {id: m, type: u1}
  - {id: z, type: u1, if: 'x.v == -121 and x.w == 5'}
types:
  p: {seq: [{id: a, type: u1}], instances: {v: {value: '-_root.m'}, w: {value: '[4, 5][_root.m - 120]'}}}",
            INPUT,
            r#"{"x":{"a":122,"v":-121,"w":5},"m":121,"z":120}"#,
        ),
        (
            r#"seq:
  - {id: x, type: p}
  - {id: m, type: str, size: 1}
  - {id: z, type: u1, if: 'x.v == "y!"'}
types:
  p: {seq: [{id: a, type: u1}], instances: {v: {value: 'f"{_root.m}!"'}}}"#,
            INPUT,
            r#"{"x":{"a":122,"v":"y!"},"m":"y","z":120}"#,
        ),
        (
            "seq:
  - {id: x, type: p}
  - {id: b, type: b4}
  - {id: m, type: b4}
  - {id: z, type: u1, if: 'x.v == 9'}
types:
  p: {seq: [{id: a, type: u1}], instances: {v: {value: _root.m}}}",
            INPUT,
            r#"{"x":{"a":122,"v":9},"b":7,"m":9,"z":120}"#,
        ),
    ]);
}
