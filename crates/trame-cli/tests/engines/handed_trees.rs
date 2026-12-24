//! What a function is handed for a stream, for a structure and for an array
//! of structures, in the parser of a description: every engine hands the
//! same, on whole files and on damaged ones, and the data of a structure is
//! what the data of the file has in its place.

use std::sync::{Arc, Mutex};

use trame_cli::{Arg, Engine, Found, Functions, Parser};
use trame_testing::lowering::library;
use trame_testing::tag;

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

/// An argument, as the text that a function was handed it.
fn told(arg: &Arg) -> String {
    match arg {
        Arg::Stream { bytes, pos } => format!("{}@{pos}", hex(bytes)),
        Arg::Tree(tree) => tree.to_json(),
        Arg::List(items) => {
            let items: Vec<String> = items.iter().map(told).collect();
            format!("[{}]", items.join(","))
        }
        other => format!("{other:?}"),
    }
}

/// What a function was handed, as text: `said` gives it in place of the
/// bytes that it decodes, and the type `said`, which has no byte, is it.
/// The type `rest` is what its stream has after where it stands.
pub(super) fn functions() -> Functions {
    let all = |args: &[Arg]| args.iter().map(told).collect::<Vec<_>>().join(" ");
    Functions::new()
        .with("said", move |args| {
            let told = all(args).into_bytes();
            Ok(Box::new(move |_: &[u8]| Ok(told.clone())))
        })
        .with_type("said", move |args| {
            let told = Found::text(&all(args));
            Ok(Box::new(move |_: &[u8]| Ok((0, told.clone()))))
        })
        .with_type("rest", |args| match args {
            [Arg::Stream { bytes, pos }] => {
                let rest = bytes.get(*pos as usize..).map(hex);
                let rest = Found::text(&rest.ok_or("it stands past its bytes")?);
                Ok(Box::new(move |_: &[u8]| Ok((0, rest.clone()))))
            }
            _ => Err("it takes a stream".into()),
        })
}

/// The parsers of a description, one for each engine.
pub(super) fn parsers(source: &str, functions: &Functions) -> [Parser; 3] {
    let library = library(source);
    Engine::ALL.map(|engine| {
        let parser = Parser::new_with(&library, &[], engine, functions);
        parser.unwrap_or_else(|error| panic!("{error}\n{source}"))
    })
}

/// Whether these bytes match, which every engine says, with the same data;
/// and so does the command that checks a file only.
pub(super) fn agreed(parsers: &[Parser; 3], input: &[u8]) -> Option<String> {
    let [first, others @ ..] = parsers.each_ref().map(|parser| {
        let found = parser.parse(input).unwrap();
        let checked = parser.check(input).unwrap();
        assert_eq!(checked, found.as_ref().map(|(end, _)| *end), "{input:?}");
        found
    });
    for (other, engine) in others.iter().zip(&Engine::ALL[1..]) {
        assert_eq!(*other, first, "{engine:?} on {input:?}");
    }
    first.map(|(_, data)| data)
}

/// Streams of elements, of bytes that were decoded and of the file.
const STREAMS: &str = "
meta: {id: t, endian: le, encoding: ASCII, ks-opaque-types: true}
seq:
  - {id: count, type: u1}
  - {id: parts, type: part, size: 3, repeat: expr, repeat-expr: count}
  - {id: far, type: part, size: 3, process: xor(1), if: count == 2}
  - {id: said, size: 0, process: 'said(_io, [parts[0]._io, parts.last._io])', type: words}
  - {id: rest, type: 'rest(count == 2 ? far._io : _io)'}
types:
  words: {seq: [{id: words, type: str, size-eos: true}]}
  part:
    seq:
      - {id: len, type: u1}
      - {id: own, type: 'said(_io, _parent._io)'}
";

#[test]
fn every_engine_hands_the_same_streams() {
    let parsers = parsers(STREAMS, &functions());
    let input = b"\x02\x01ab\x02cd\x01ef";
    let whole = format!("{}@", hex(input));
    let part =
        |len: u8, bytes: &str, at: u8| format!(r#"{{"len":{len},"own":"{bytes}@1 {whole}{at}"}}"#);
    let (one, two) = (part(1, "016162", 4), part(2, "026364", 7));
    assert_eq!(
        agreed(&parsers, input).unwrap(),
        format!(
            r#"{{"count":2,"parts":[{one},{two}],"far":{},"said":{{"words":"{whole}10 [016162@1,026364@1]"}},"rest":"6467"}}"#,
            part(0, "006467", 10)
        )
    );
    // One that is not there is no match, and every engine says so.
    let mut there = 0;
    for len in 0..input.len() {
        there += usize::from(agreed(&parsers, &input[..len]).is_some());
        for byte in [0, 1, 2, 3, 0xff] {
            let mut damaged = input.to_vec();
            damaged[len] = byte;
            there += usize::from(agreed(&parsers, &damaged).is_some());
        }
    }
    // Some do, and some do not.
    assert_eq!(there, 48);
}

/// A type that a parser of another description reads takes no stream and no
/// structure: one that says it does is no such type, and one that takes
/// something else is not handed one.
#[test]
fn a_type_of_another_description_takes_no_stream_and_no_structure() {
    let other = |ty: &str| {
        let params = format!("[{{id: of, type: {ty}}}]");
        library(&format!(
            "{{meta: {{id: other}}, params: {params}, seq: [{{id: a, type: u1}}]}}"
        ))
    };
    for (ty, what) in [("io", "a stream"), ("struct", "struct")] {
        let refused = Parser::type_of(&other(ty), Engine::Reference, &Functions::new());
        let refused = refused.err().unwrap().to_string();
        assert!(refused.contains(what), "{refused}");
    }
    let handing = |arg: &str| {
        format!(
            "{{meta: {{id: t, ks-opaque-types: true}}, seq: [{{id: a, type: 'other({arg})'}}]}}"
        )
    };
    let each = Engine::ALL.into_iter();
    for (engine, arg) in each.flat_map(|engine| ["_io", "_root"].map(|arg| (engine, arg))) {
        let source = handing(arg);
        let other = Parser::type_of(&other("u4"), engine, &Functions::new()).unwrap();
        let functions = Functions::new().with_type("other", other);
        let parser = Parser::new_with(&library(&source), &[], engine, &functions).unwrap();
        assert_eq!(parser.parse(b"ab").unwrap(), None);
        let why = parser.explain(b"ab").unwrap().unwrap().to_string();
        assert!(why.contains("is not something that it takes"), "{why}");
    }
}

/// What `kept` was handed each time that it was called, in order.
type Kept = Arc<Mutex<Vec<String>>>;

/// The functions, and `kept`, which gives nothing and keeps what it was
/// handed.
fn keeping() -> (Functions, Kept) {
    let kept = Kept::default();
    let to = Arc::clone(&kept);
    let functions = functions().with("kept", move |args| {
        to.lock().unwrap().extend(args.iter().map(told));
        Ok(Box::new(|_: &[u8]| Ok(Vec::new())))
    });
    (functions, kept)
}

/// What gives, of some bytes, the data and what each engine hands to `kept`
/// over them, which is the same.
fn handing(source: &str) -> impl Fn(&[u8]) -> (Option<String>, Vec<String>) {
    let (functions, kept) = keeping();
    let parsers = parsers(source, &functions);
    move |input| handed(&parsers, &kept, input)
}

fn handed(parsers: &[Parser; 3], kept: &Kept, input: &[u8]) -> (Option<String>, Vec<String>) {
    kept.lock().unwrap().clear();
    let data = agreed(parsers, input);
    // By each engine, for the data and for the check.
    let kept = kept.lock().unwrap();
    let each = kept.len() / 6;
    assert_eq!(kept.len(), 6 * each);
    for more in kept.chunks(each.max(1)) {
        assert_eq!(more, &kept[..each], "{input:?}");
    }
    (data, kept[..each].to_vec())
}

/// Every sort of value, in structures that are handed once they are read.
const VALUES: &str = "
meta: {id: t, endian: le, bit-endian: be, encoding: ASCII, ks-opaque-types: true}
seq:
  - {id: n, type: u1}
  - {id: h, type: hdr, size: 8}
  - {id: kept_h, size: 0, process: kept(h)}
  - {id: all, type: {switch-on: _index, cases: {0: num, 1: hdr}}, repeat: expr, repeat-expr: 2}
  - {id: kept_all, size: 0, process: 'kept(all, all[1])'}
  - {id: s, type: low, size: 4, process: xor(3)}
  - {id: kept_s, size: 0, process: 'kept(s, s.in, far, fars)'}
instances:
  far: {pos: 1, type: num}
  fars: {pos: 1, type: num, repeat: expr, repeat-expr: 3}
types:
  num: {seq: [{id: a, type: s2}]}
  hdr:
    seq:
      - {id: e, type: u1, enum: e}
      - {id: b, type: b3}
      - {id: c, type: b1}
      - {id: rest, type: b4}
      - {id: text, type: str, size: 2}
      - {id: raw, size: 2}
      - {id: many, type: u1, repeat: expr, repeat-expr: 2}
    instances:
      sum: {value: 'many[0] + many[1] + _root.n'}
      up: {value: _parent}
      first: {pos: 0, type: f4, io: _root._io}
      half: {value: 0.5 * b}
      gone: {pos: 100, type: u1}
      no: {value: 1, if: false}
  low:
    seq:
      - {id: in, type: num}
      - {id: said, type: said(_parent.h.e)}
    instances:
      list: {value: '[1, 2, in.a]'}
      name: {value: '_parent.h.text + \"!\"'}
enums: {e: {1: one}}
";

/// The data of each structure is the text that the data of the file has for
/// it.
#[test]
fn a_structure_is_handed_as_the_data_of_the_file_has_it() {
    let input = b"\x07\x01\xb5ab\x00\xff\x05\x06\xfe\xff\x02\x10cd\x01\x02\x08\x09\x02\x03\x04\x05";
    let handed = handing(VALUES);
    let (data, kept) = handed(input);
    let data = data.unwrap();
    let names = ["h", "all", "", "s", "in", "far", "fars"];
    assert_eq!(kept.len(), names.len());
    for (name, kept) in names.iter().zip(&kept) {
        let there = match name.is_empty() {
            true => format!(",{kept}]"),
            false => format!("\"{name}\":{kept}"),
        };
        assert!(data.contains(&there), "{name}: {kept}\nin {data}");
    }
    assert!(kept[0].contains(r#""sum":18"#), "{}", kept[0]);
    // Whatever the bytes are, the engines agree.
    let mut there = 0;
    for at in 0..input.len() {
        there += usize::from(handed(&input[..at]).0.is_some());
        for byte in [0, 1, 0x80, 0xff] {
            let mut damaged = input.to_vec();
            damaged[at] = byte;
            there += usize::from(handed(&damaged).0.is_some());
        }
    }
    assert!(there > 40, "{there}");
}

/// A PNG file whose chunks are checked by a function: it is handed the
/// chunk as far as it is read, and the stream that it is in.
const PNG: &str = "
meta: {id: t, endian: be, encoding: ASCII}
seq:
  - {id: magic, contents: [137, 80, 78, 71, 13, 10, 26, 10]}
  - {id: chunks, type: chunk, repeat: until, repeat-until: '_.kind == \"IEND\"'}
  - {id: sizes, size: 0, process: 'sizes(chunks)', type: text}
types:
  text: {seq: [{id: text, type: str, size-eos: true}]}
  chunk:
    seq:
      - {id: len, type: u4}
      - {id: kind, type: str, size: 4}
      - {id: body, size: len}
      - {id: crc, type: u4}
      - {id: checked, type: checked}
  checked: {seq: [{id: right, size: 0, process: 'crc(_parent, _io)'}]}
";

fn crc_of(bytes: &[u8]) -> u32 {
    !bytes.iter().fold(!0, |crc, byte| {
        (0..8).fold(crc ^ u32::from(*byte), |crc, _| {
            (crc >> 1) ^ (0xedb8_8320 * (crc & 1))
        })
    })
}

/// `crc` fails for a chunk that is not what its sum says, and `sizes` says
/// how long each chunk is.
fn png_functions() -> Functions {
    Functions::new()
        .with("crc", |args| {
            let [Arg::Tree(chunk), Arg::Stream { bytes, pos }] = args else {
                return Err("it takes a chunk and its stream".into());
            };
            let number = |name: &str| chunk.root().get(name).and_then(|item| item.as_int());
            let (len, crc) = (number("len"), number("crc"));
            let len = len.ok_or("no length")? as usize;
            // The chunk is not read to its end: it has not all its fields.
            if chunk.root().get("checked").is_some() {
                return Err("the field that is being read is there".into());
            }
            let end = *pos as usize - 4;
            let sum = crc_of(&bytes[end - len - 4..end]);
            match crc == Some(sum.into()) {
                true => Ok(Box::new(|_: &[u8]| Ok(Vec::new()))),
                false => Err(format!("the sum is {sum:08x}")),
            }
        })
        .with("sizes", |args| {
            let [Arg::List(chunks)] = args else {
                return Err("it takes the chunks".into());
            };
            let size = |chunk: &Arg| match chunk {
                Arg::Tree(chunk) => {
                    let of = |name: &str| chunk.root().get(name);
                    let (kind, len) = (of("kind")?.as_str()?.to_string(), of("len")?.as_int()?);
                    of("checked")?;
                    Some(format!("{kind}:{len}"))
                }
                _ => None,
            };
            let sizes: Option<Vec<String>> = chunks.iter().map(size).collect();
            let sizes = sizes.ok_or("not a chunk")?.join(" ").into_bytes();
            Ok(Box::new(move |_: &[u8]| Ok(sizes.clone())))
        })
}

#[test]
fn a_real_file_is_checked_by_a_function_that_is_handed_its_chunks() {
    let file = include_bytes!("../../../trame-core/tests/data/tiny.png");
    let parsers = parsers(PNG, &png_functions());
    let data = agreed(&parsers, file).unwrap();
    // The length and the name of each chunk, as the file has them.
    let (mut at, mut sizes) = (8, Vec::new());
    while at < file.len() {
        let len = u32::from_be_bytes(*file[at..].first_chunk().unwrap());
        let kind = str::from_utf8(&file[at + 4..at + 8]).unwrap();
        sizes.push(format!("{kind}:{len}"));
        at += 12 + len as usize;
    }
    assert!(sizes.len() > 2);
    let sizes = format!(r#""sizes":{{"text":"{}"}}"#, sizes.join(" "));
    assert!(data.contains(&sizes), "{sizes}");
    // No byte of a chunk may be another.
    for at in 8..file.len() {
        let mut damaged = file.to_vec();
        damaged[at] ^= 1;
        assert_eq!(agreed(&parsers, &damaged), None, "{at}");
    }
}

/// A structure costs the steps that putting its data together takes, those
/// of what it computes included: with too few, every engine gives up.
#[tag(slow)]
#[test]
fn a_structure_that_holds_too_much_ends_the_run() {
    let source = "
meta: {id: t}
seq: [{id: pts, type: pt, repeat: eos}]
types:
  pt:
    seq: [{id: q, type: u1}, {id: x, size: 0, process: 'nothing(_parent)'}]
    instances: {twice: {value: q * 2}}
";
    let functions = Functions::new().with("nothing", |_| Ok(Box::new(|_: &[u8]| Ok(Vec::new()))));
    let parsers = parsers(source, &functions);
    assert!(agreed(&parsers, &[1; 100]).is_some());
    for parser in &parsers {
        let error = parser.parse(&[1; 3_000]).unwrap_err().to_string();
        assert!(error.contains("steps"), "{error}");
        assert!(parser.check(&[1; 3_000]).is_err());
    }
}

/// What the plan that checks a file leaves out is what a function would be
/// handed: such a description is checked with all its fields.
#[test]
fn a_file_is_checked_with_the_fields_that_a_function_is_handed() {
    let source = "
meta: {id: t, encoding: ASCII}
seq:
  - {id: h, type: hdr}
  - {id: x, size: 0, process: 'odd(h)'}
types: {hdr: {seq: [{id: a, type: u1}], instances: {far: {pos: 9, type: u1}}}}
";
    let functions = Functions::new().with("odd", |args| match args {
        [Arg::Tree(hdr)] => match hdr.root().get("a").and_then(|a| a.as_int()) {
            Some(a) if a % 2 == 1 => Ok(Box::new(|_: &[u8]| Ok(Vec::new()))),
            a => Err(format!("{a:?} is not odd")),
        },
        _ => Err("it takes a structure".into()),
    });
    let parsers = parsers(source, &functions);
    for parser in &parsers {
        assert_eq!(parser.check(b"\x01").unwrap(), Some(1));
        assert_eq!(parser.check(b"\x02").unwrap(), None);
        // The instance that is past the end is said to be left out.
        let checked = parser.check_told(b"\x03").unwrap().unwrap();
        assert_eq!(checked.left_out.unwrap().len(), 1);
        let why = parser.explain(b"\x02").unwrap().unwrap().to_string();
        assert!(why.contains("Some(2) is not odd"), "{why}");
    }
}
