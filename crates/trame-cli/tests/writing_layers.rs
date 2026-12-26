//! Layers, composites and joined bytes, written: what every engine writes of
//! a file that has one, what it refuses and in which words, and what is
//! wrong.
//!
//! The table is `writing_layers/state.md`: this test makes it again and
//! holds it against the one that is kept. A cell is what every engine does,
//! or what each does when they differ. What is wrong is in capitals.

use std::fmt::Write as _;
use std::panic::{AssertUnwindSafe, catch_unwind};

use trame_cli::{Edit, Engine, Making, Parser, given};
use trame_codec::sums::{Algorithm, Sum, sum};
use trame_codec::{Settings, encode};
use trame_core::model::{Attr, InstanceBody, Knob, Layer, Level, Library, Setting, Type, known};
use trame_ksy::layers::CODECS;
use trame_testing::files::sample;
use trame_testing::lowering::library;
use trame_testing::tables::bytes;

mod holding;

/// What is under the layers of the field `a`: a number, then a text.
const UNDER: &[u8] = b"\x07warp and weft, warp and weft";

/// These bytes under layers, by the names that a description gives them, the
/// outer one first, as the encoders write them when they are told nothing.
fn under(layers: &str, content: &[u8]) -> Vec<u8> {
    let mut all = content.to_vec();
    let names = layers.split([' ', ',']).filter(|name| !name.is_empty());
    for name in names.rev() {
        let codec = CODECS.iter().find(|(known, _)| *known == name);
        let codec = codec.and_then(|(_, codec)| codec.of_bytes());
        let (codec, content) = (codec.expect(name), all.clone());
        encode(codec, &content, &Settings::default(), &mut all).unwrap();
    }
    all
}

/// What gives the level of a layer.
type Levelled = dyn Fn(&Layer) -> Level;

/// Sets the level of every layer of a library.
fn at_level(mut library: Library, level: &Levelled) -> Library {
    fn of_attr(attr: &mut Attr, level: &Levelled) {
        for layer in &mut attr.layers {
            layer.level = level(layer);
        }
    }
    fn of_type(ty: &mut Type, level: &Levelled) {
        ty.seq.iter_mut().for_each(|attr| of_attr(attr, level));
        for instance in &mut ty.instances {
            if let InstanceBody::Read { attr, .. } = &mut instance.body {
                of_attr(attr, level);
            }
        }
        ty.types.iter_mut().for_each(|ty| of_type(ty, level));
    }
    library.roots.iter_mut().for_each(|ty| of_type(ty, level));
    library
}

/// The level exact, with every setting that the encoder of the codec takes
/// recorded with the data.
fn recorded(layer: &Layer) -> Level {
    let codec = layer.codec.codecs().next();
    let codec = codec.and_then(|codec| codec.of_bytes());
    let knobs = codec.map_or(&[][..], |codec| codec.knobs());
    let knob = |knob: &trame_codec::Knob| match knob {
        trame_codec::Knob::Padding => Knob::Padding,
        trame_codec::Knob::LineWidth => Knob::LineWidth,
        trame_codec::Knob::LineEnd => Knob::LineEnd,
        trame_codec::Knob::Upper => Knob::Upper,
        trame_codec::Knob::Effort => Knob::Effort,
        trame_codec::Knob::Window => Knob::Window,
        trame_codec::Knob::Memory => Knob::Memory,
        trame_codec::Knob::Strategy => Knob::Strategy,
    };
    let setting = |one| Setting {
        knob: knob(one),
        value: None,
    };
    Level::Exact(knobs.iter().map(setting).collect())
}

/// The structure that is under the layers.
const P: &str = "p: {seq: [{id: x, type: u1}, {id: s, type: str, size-eos: true}]}";

/// A structure `a` under layers, between a byte that says how many bytes it
/// takes in the file and one more.
fn around(layers: &str, more: &str) -> String {
    format!(
        "{{meta: {{id: t, endian: le, encoding: ASCII}}, seq: [{{id: n, type: u1}}, \
         {{id: a, size: n, type: p, -layers: [{layers}]{more}}}, {{id: z, type: u1}}], \
         types: {{{P}}}}}"
    )
}

/// What one engine does, or that it panicked.
fn tried(does: impl FnOnce() -> String) -> String {
    match catch_unwind(AssertUnwindSafe(does)) {
        Ok(said) => said,
        Err(why) => {
            let why = why
                .downcast_ref::<String>()
                .map(String::as_str)
                .or_else(|| why.downcast_ref::<&str>().copied());
            format!("PANIC: {}", why.unwrap_or("?"))
        }
    }
}

/// What every engine does, once when it is the same.
fn by_each(library: &Library, does: impl Fn(&Parser) -> String) -> String {
    let all = Engine::ALL.map(|engine| match Parser::new(library, engine) {
        Ok(parser) => tried(|| does(&parser)),
        Err(why) => format!("no parser: {why}"),
    });
    match all.iter().all(|one| *one == all[0]) {
        true => all[0].clone(),
        false => {
            let each = Engine::ALL.iter().zip(&all);
            let each = each.map(|(engine, said)| format!("{}: {said}", engine.name()));
            each.collect::<Vec<_>>().join(" / ")
        }
    }
}

/// How bytes that were written compare with those of the file.
fn compared(written: &[u8], input: &[u8]) -> &'static str {
    match written == input {
        true => "same bytes",
        false => "OTHER BYTES",
    }
}

/// What code gave up on, when it did.
fn gave_up(parser: &Parser) -> String {
    let wrote = parser.wrote();
    let all: Vec<String> = wrote.gave_up.keys().cloned().collect();
    match all.is_empty() {
        true => String::new(),
        false => format!(" (code gave up: {})", all.join("; ")),
    }
}

/// One thing that is asked of a file.
enum Op {
    /// The file is written with no change.
    Again,
    /// It is made from its values and what they do not say of it.
    Whole,
    /// It is made from its values alone, and read again.
    Made,
    /// A value is another: its path, the value, and what the data hold
    /// when the file is read again.
    Set(&'static str, &'static str, &'static str),
    /// The same for an element that comes.
    Add(&'static str, &'static str, &'static str),
    /// The same for a value that is given whole, as JSON.
    Put(&'static str, &'static str, &'static str),
}

impl Op {
    fn name(&self) -> String {
        match self {
            Op::Again => "written again".into(),
            Op::Whole => "values and rest".into(),
            Op::Made => "values alone".into(),
            Op::Set(path, to, _) => format!("{path}={to}"),
            Op::Add(path, to, _) => format!("{path} gets {to}"),
            Op::Put(path, to, _) => format!("{path}:={to}"),
        }
    }

    fn done(&self, parser: &Parser, input: &[u8]) -> String {
        match self {
            Op::Again => match parser.write(input, &[]) {
                Ok(written) => compared(&written.bytes, input).into(),
                Err(why) => format!("refused: {why}"),
            },
            Op::Whole => whole(parser, input),
            Op::Made => from_values(parser, input),
            Op::Set(path, to, holds) => changed(parser, input, &[Edit::Set(path, to)], holds),
            Op::Add(path, to, holds) => {
                let comes = given::comes(to).unwrap();
                changed(parser, input, &[Edit::Add(path, &comes)], holds)
            }
            Op::Put(path, to, holds) => {
                let comes = given::comes(to).unwrap();
                changed(parser, input, &[Edit::Put(path, &comes)], holds)
            }
        }
    }
}

/// The file from its values and what they do not say: the same bytes, and
/// what is kept beside the values, as what decodes to others (`encoded`) and
/// by its place in the file (`by place`).
fn whole(parser: &Parser, input: &[u8]) -> String {
    let Some(fields) = parser.fields(input).unwrap() else {
        return "NOT READ".into();
    };
    let data = parser.data(input).unwrap().unwrap().json;
    let rest = match parser.rest(input, &fields) {
        Ok(rest) => rest,
        Err(why) => return format!("refused: {why}"),
    };
    let kept = match (rest.encoded.is_empty(), rest.other.is_none()) {
        (true, true) => "nothing kept",
        (false, true) => "kept encoded",
        (true, false) => "kept BY PLACE",
        (false, false) => "kept encoded and BY PLACE",
    };
    let text = given::whole(&data, &rest).unwrap();
    let values = given::values(&text).unwrap();
    let how = Making {
        rest: values.rest.as_ref(),
        adjust: false,
    };
    let made = match parser.make_with(&values.values, &how) {
        Ok(made) => compared(&made.bytes, input).to_string(),
        Err(why) => format!("refused: {why}"),
    };
    format!("{made}, {kept}{}", gave_up(parser))
}

/// The file from its values alone, read again.
fn from_values(parser: &Parser, input: &[u8]) -> String {
    let Some(data) = parser.data(input).unwrap() else {
        return "NOT READ".into();
    };
    let values = given::values(&data.json).unwrap();
    let made = match parser.make(&values.values) {
        Ok(made) => made,
        Err(why) => return format!("refused: {why}{}", gave_up(parser)),
    };
    let again = parser.data(&made.bytes).unwrap();
    let values = match again.map(|again| again.json == data.json) {
        Some(true) => "same values",
        Some(false) => "OTHER VALUES",
        None => "NOT READ AGAIN",
    };
    let bytes = match made.bytes == input {
        true => "same bytes",
        false => "other bytes",
    };
    format!("{values}, {bytes}{}", gave_up(parser))
}

/// The file with a change, read again: whether it holds what was asked, and
/// the fields that changed too.
fn changed(parser: &Parser, input: &[u8], edits: &[Edit], holds: &str) -> String {
    let written = match parser.edit(input, edits) {
        Ok(written) => written,
        Err(why) => return format!("refused: {why}"),
    };
    let followed = written.followed.iter();
    let followed = followed.map(|field| parser.path_of(&written.fields, *field));
    let followed = followed.collect::<Vec<_>>().join(", ");
    let followed = match followed.is_empty() {
        true => String::new(),
        false => format!(", changed too: {followed}"),
    };
    let unheld = written.unheld.iter().chain(&written.repaired);
    let unheld = unheld.map(|one| format!(", DOES NOT HOLD: {one}"));
    let not_so = written.not_so.iter();
    let not_so = not_so.map(|one| format!(", NOT SO: {one}"));
    let unheld: String = unheld.chain(not_so).collect();
    match parser.data(&written.bytes).unwrap() {
        Some(data) if data.json.contains(holds) => format!("as asked{followed}{unheld}"),
        Some(data) => format!("OTHER VALUES: {}", data.json),
        None => "NOT READ AGAIN".into(),
    }
}

/// A file and its description, and what is asked of it.
struct Case {
    name: String,
    library: Library,
    input: Vec<u8>,
    ops: Vec<Op>,
}

impl Case {
    fn new(name: impl Into<String>, library: Library, input: Vec<u8>, ops: Vec<Op>) -> Case {
        let name = name.into();
        Case {
            name,
            library,
            input,
            ops,
        }
    }

    /// One from a description.
    fn of(name: impl Into<String>, source: &str, input: Vec<u8>, ops: Vec<Op>) -> Case {
        Case::new(name, library(source), input, ops)
    }
}

/// The table of some cases: a line for each thing that is asked of each.
/// Words that are long are below it, by their numbers.
#[derive(Default)]
struct Table {
    text: String,
    words: Vec<String>,
}

impl Table {
    fn section(&mut self, title: &str, cases: Vec<Case>) {
        // Cases that give the same go on one line.
        let mut lines: Vec<(Vec<String>, String, String)> = Vec::new();
        for case in cases {
            for op in &case.ops {
                let said = by_each(&case.library, |parser| op.done(parser, &case.input));
                let said = self.short(said);
                let mut known = lines.iter_mut();
                let same = known.find(|(_, name, was)| *name == op.name() && *was == said);
                match same {
                    Some((names, ..)) => names.push(case.name.clone()),
                    None => lines.push((vec![case.name.clone()], op.name(), said)),
                }
            }
        }
        writeln!(self.text, "\n## {title}\n").unwrap();
        writeln!(self.text, "| what is read | what is asked | what is done |").unwrap();
        writeln!(self.text, "|---|---|---|").unwrap();
        for (names, op, said) in lines {
            writeln!(self.text, "| {} | {op} | {said} |", names.join("; ")).unwrap();
        }
    }

    /// What is said, by a number when it is long.
    fn short(&mut self, said: String) -> String {
        let said = said.replace('|', "/").replace('\n', " ");
        if said.len() <= 60 {
            return said;
        }
        let known = self.words.iter().position(|one| *one == said);
        let number = known.unwrap_or_else(|| {
            self.words.push(said.clone());
            self.words.len() - 1
        });
        let start = said.split([':', ',']).next().unwrap_or_default();
        format!("{start} [{}]", number + 1)
    }

    fn whole(mut self) -> String {
        self.text.push_str("\n## Words\n\n");
        for (number, said) in self.words.iter().enumerate() {
            writeln!(self.text, "{}. {said}", number + 1).unwrap();
        }
        self.text
    }
}

/// What is asked of the file of [`around`].
fn asked() -> Vec<Op> {
    vec![
        Op::Again,
        Op::Whole,
        Op::Made,
        Op::Set("a.x", "8", r#""x":8"#),
        Op::Set("a.s", "weft", r#""s":"weft""#),
        Op::Set("z", "1", r#""z":1"#),
    ]
}

/// The file of [`around`]: these bytes under these layers.
fn file(layers: &str, content: &[u8]) -> Vec<u8> {
    let packed = under(layers, content);
    [&[packed.len() as u8], &packed[..], &[9]].concat()
}

/// One layer, by each codec, at each level.
fn one_layer() -> Vec<Case> {
    let levels: [(&str, &Levelled); 3] = [
        ("frozen", &|_| Level::Frozen),
        ("exact", &|_| Level::Exact(Vec::new())),
        ("tree", &|_| Level::Tree),
    ];
    let mut cases = Vec::new();
    for (codec, _) in CODECS {
        for (level_name, level) in levels {
            let library = at_level(library(&around(codec, "")), level);
            let name = format!("{codec} {level_name}");
            cases.push(Case::new(name, library, file(codec, UNDER), asked()));
        }
    }
    cases
}

/// The files that other programs wrote, each under its codec, frozen and
/// then exact with its settings recorded.
fn of_others() -> Vec<Case> {
    let files = [
        ("base64", "base64-76.txt"),
        ("base64", "base64-crlf.txt"),
        ("base64url", "base64url.txt"),
        ("hex", "hex.txt"),
        ("hex", "hex-60.txt"),
        ("hex", "hex-upper.txt"),
        ("zlib", "zlib-9.bin"),
        ("zlib", "zlib-runs.bin"),
        ("zlib", "zlib-ng-3.bin"),
        ("zlib", "zlib-ng-8.bin"),
        ("deflate", "deflate.bin"),
        ("gzip", "gzip-name.bin"),
        ("gzip", "gzip-stdin.bin"),
        ("lz4", "lz4-linked.bin"),
        ("lz4", "lz4-size.bin"),
        ("lz4", "lz4-high.bin"),
        ("zstd", "zstd-3.bin"),
        ("zstd", "zstd-19.bin"),
    ];
    let mut cases = Vec::new();
    for (codec, name) in files {
        let source = format!(
            "{{meta: {{id: t}}, seq: [{{id: a, size-eos: true, type: p, -layers: [{codec}]}}], \
             types: {{p: {{seq: [{{id: x, type: u1}}, {{id: rest, size-eos: true}}]}}}}}}"
        );
        let path = format!(
            "{}/../trame-codec/tests/data/{name}",
            env!("CARGO_MANIFEST_DIR")
        );
        let input = std::fs::read(path).unwrap();
        let ops = || vec![Op::Again, Op::Whole, Op::Set("a.x", "33", r#""x":33"#)];
        let frozen = library(&source);
        let exact = at_level(frozen.clone(), &recorded);
        let name = |level: &str| format!("{name} {level}");
        cases.push(Case::new(name("frozen"), frozen, input.clone(), ops()));
        cases.push(Case::new(name("exact"), exact, input, ops()));
    }
    cases
}

/// What is said outside a layer of the bytes that it takes: a size, a
/// checksum, a position, a count of what is under it.
fn said_outside() -> Vec<Case> {
    let mut cases = Vec::new();
    for codec in ["zlib", "base64"] {
        let packed = under(codec, UNDER);
        let long = packed.len() as u8;
        // A relation says the size, and a checksum is over the encoded bytes.
        let source = format!(
            "{{meta: {{id: t, endian: le, encoding: ASCII}}, seq: [\
             {{id: n, type: u1, -relation: {{len: a}}}}, \
             {{id: a, size: n, type: p, -layers: [{codec}]}}, \
             {{id: crc, type: u4, -relation: {{checksum: crc32, field: a}}}}], \
             types: {{{P}}}}}"
        );
        let Sum::Number(crc) = sum(Algorithm::Crc32, &packed) else {
            unreachable!("it is a number");
        };
        let input = [&[long], &packed[..], &(crc as u32).to_le_bytes()].concat();
        let ops = vec![
            Op::Again,
            Op::Made,
            Op::Set("a.x", "8", r#""x":8"#),
            Op::Set("a.s", "weft", r#""s":"weft""#),
        ];
        let name = format!("{codec}, a size and a checksum");
        cases.push(Case::of(name, &source, input, ops));
        // What stands after the layer is at a position that a field says.
        let source = format!(
            "{{meta: {{id: t, endian: le, encoding: ASCII}}, seq: [\
             {{id: at, type: u1}}, {{id: n, type: u1}}, \
             {{id: a, size: n, type: p, -layers: [{codec}]}}, {{id: pad, size: 2}}], \
             instances: {{far: {{pos: at, type: u1}}}}, types: {{{P}}}}}"
        );
        let input = [&[long + 3, long], &packed[..], &[1, 2]].concat();
        let ops = vec![Op::Again, Op::Made, Op::Set("a.s", "weft", r#""s":"weft""#)];
        let name = format!("{codec}, a position after it");
        cases.push(Case::of(name, &source, input, ops));
        // A count of what is under the layer is said outside it.
        let source = format!(
            "{{meta: {{id: t, endian: le}}, seq: [{{id: k, type: u1}}, {{id: n, type: u1}}, \
             {{id: a, size: n, type: list, -layers: [{codec}]}}], types: {{list: {{seq: [\
             {{id: items, type: u2, repeat: expr, repeat-expr: _parent.k}}]}}}}}}"
        );
        let packed = under(codec, &[1, 0, 2, 0, 3, 0]);
        let input = [&[3, packed.len() as u8], &packed[..]].concat();
        let ops = vec![
            Op::Again,
            Op::Made,
            Op::Set("a.items[1]", "7", r#""items":[1,7,3]"#),
            Op::Add("a.items[]", "4", r#""k":4"#),
        ];
        let name = format!("{codec}, a count under it");
        cases.push(Case::of(name, &source, input, ops));
    }
    cases
}

/// A codec that a value of the file chooses.
fn chosen() -> Vec<Case> {
    let source = "{meta: {id: t, encoding: ASCII, endian: le}, \
        seq: [{id: pages, type: page, repeat: eos}], \
        types: {page: {seq: [\
            {id: codec, type: u1}, {id: len, type: u2}, \
            {id: values, size: len, type: values, \
             -layers: [{switch-on: codec, cases: {0: none, 1: snappy, 2: gzip, 6: zstd}}]}]}, \
         values: {seq: [{id: all, type: u2, repeat: eos}]}}}";
    let values = [1, 0, 2, 0, 3, 0];
    let page = |(number, layers): &(u8, &str)| {
        let packed = under(layers, &values);
        let len = (packed.len() as u16).to_le_bytes();
        [&[*number], &len[..], &packed[..]].concat()
    };
    let pages = [(0, ""), (1, "snappy"), (2, "gzip"), (6, "zstd")];
    let input = pages.iter().map(page).collect::<Vec<_>>().concat();
    let set = |path, to, holds| Op::Set(path, to, holds);
    let ops = vec![
        Op::Again,
        Op::Whole,
        Op::Made,
        set(
            "pages[0].values.all[1]",
            "9",
            r#"{"codec":0,"len":6,"values":{"all":[1,9,3]}}"#,
        ),
        set(
            "pages[1].values.all[1]",
            "9",
            r#"{"codec":1,"len":8,"values":{"all":[1,9,3]}}"#,
        ),
        set(
            "pages[2].values.all[1]",
            "9",
            r#""values":{"all":[1,9,3]}},{"codec":6"#,
        ),
        set(
            "pages[3].values.all[1]",
            "9",
            r#"{"codec":6,"len":15,"values":{"all":[1,9,3]}}]"#,
        ),
        Op::Add(
            "pages[1].values.all[]",
            "4",
            r#"{"codec":1,"len":10,"values":{"all":[1,2,3,4]}}"#,
        ),
        // The value that chooses is another: the same values, under another
        // codec.
        set(
            "pages[0].codec",
            "1",
            r#"{"pages":[{"codec":1,"len":8,"values":{"all":[1,2,3]}}"#,
        ),
        set(
            "pages[1].codec",
            "0",
            r#"{"codec":0,"len":6,"values":{"all":[1,2,3]}},{"codec":2"#,
        ),
        set(
            "pages[1].codec",
            "6",
            r#"{"codec":6,"len":15,"values":{"all":[1,2,3]}},{"codec":2"#,
        ),
        set("pages[1].codec", "3", r#"{"codec":3"#),
    ];
    let name = "pages under none, snappy, gzip and zstd";
    vec![Case::of(name, source, input, ops)]
}

/// Layers in one another, and a layer in a structure that is under one.
fn deep() -> Vec<Case> {
    let mut cases = Vec::new();
    let several = [
        "base64, gzip",
        "hex, zlib, base64url",
        "zstd, lz4, snappy, deflate",
    ];
    for layers in several {
        let name = format!("{layers} on one field");
        let (source, input) = (around(layers, ""), file(layers, UNDER));
        cases.push(Case::of(name, &source, input, asked()));
    }
    // A structure under a layer holds a field under another, and so on.
    let source = format!(
        "{{meta: {{id: t, endian: le, encoding: ASCII}}, seq: [{{id: n, type: u1}}, \
         {{id: a, size: n, type: outer, -layers: [base64]}}, {{id: z, type: u1}}], types: {{\
         outer: {{seq: [{{id: m, type: u1}}, {{id: b, size: m, type: inner, -layers: [zlib]}}, \
          {{id: y, type: u1}}]}}, \
         inner: {{seq: [{{id: l, type: u1}}, {{id: c, size: l, type: p, -layers: [hex]}}, \
          {{id: w, type: u1}}]}}, {P}}}}}"
    );
    let content = under("hex", b"\x07warp");
    let inner = [&[content.len() as u8], &content[..], &[5]].concat();
    let inner = under("zlib", &inner);
    let outer = [&[inner.len() as u8], &inner[..], &[6]].concat();
    let ops = vec![
        Op::Again,
        Op::Whole,
        Op::Made,
        Op::Set("a.b.c.x", "8", r#""x":8"#),
        Op::Set("a.b.c.s", "warp and weft", r#""s":"warp and weft""#),
        Op::Set("a.b.w", "1", r#""w":1"#),
        Op::Set("a.y", "1", r#""y":1"#),
    ];
    let name = "a layer in a structure under a layer, three deep";
    cases.push(Case::of(name, &source, file("base64", &outer), ops));
    cases
}

/// A `process` and layers on one field: it is undone before them.
fn processed() -> Vec<Case> {
    let mut cases = Vec::new();
    let xor = |bytes: &[u8]| bytes.iter().map(|byte| byte ^ 0x5a).collect::<Vec<u8>>();
    let rol = |bytes: &[u8]| -> Vec<u8> { bytes.iter().map(|byte| byte.rotate_right(3)).collect() };
    let all: [(&str, &str, Vec<u8>); 4] = [
        ("xor(0x5a)", "hex", xor(&under("hex", UNDER))),
        (
            "xor(0x5a)",
            "zlib, base64",
            xor(&under("zlib, base64", UNDER)),
        ),
        ("rol(3)", "gzip", rol(&under("gzip", UNDER))),
        ("zlib", "base64", under("zlib, base64", UNDER)),
    ];
    for (process, layers, packed) in all {
        let source = around(layers, &format!(", process: {process}"));
        let input = [&[packed.len() as u8], &packed[..], &[9]].concat();
        let name = format!("process: {process}, then {layers}");
        cases.push(Case::of(name, &source, input, asked()));
    }
    // The key is a value of the file.
    let source = format!(
        "{{meta: {{id: t, endian: le, encoding: ASCII}}, seq: [{{id: key, type: u1}}, \
         {{id: n, type: u1}}, {{id: a, size: n, type: p, process: xor(key), -layers: [hex]}}, \
         {{id: z, type: u1}}], types: {{{P}}}}}"
    );
    let packed = xor(&under("hex", UNDER));
    let input = [&[0x5a, packed.len() as u8], &packed[..], &[9]].concat();
    let mut ops = asked();
    ops.push(Op::Set(
        "key",
        "3",
        r#""key":3,"n":58,"a":{"x":7,"s":"warp and weft, warp and weft"}"#,
    ));
    let name = "process: xor(key), then hex";
    cases.push(Case::of(name, &source, input, ops));
    cases
}

/// What is asked of every file, and more.
fn three(more: Vec<Op>) -> Vec<Op> {
    let mut ops = vec![Op::Again, Op::Whole, Op::Made];
    ops.extend(more);
    ops
}

/// The composites of the model, and one that is given types, in binary and
/// in text.
fn composites() -> Vec<Case> {
    let set = |path, to, holds| Op::Set(path, to, holds);
    let known = |name: &str| {
        let mut all = known::all().into_iter();
        all.find(|(known, _)| *known == name).expect(name).1
    };
    let text = |body: &str| {
        let long = (body.len() as u16).to_be_bytes();
        [&long[..], body.as_bytes(), b"7;\x07"].concat()
    };
    vec![
        Case::new(
            "names",
            holding::library("names"),
            bytes("02 00 'ab' 05 00 'cde'"),
            three(vec![
                set("first.text", "abc", r#""first":{"length":3,"text":"abc"}"#),
                set(
                    "second.text",
                    "cdef",
                    r#""second":{"length":6,"text":"cdef"}"#,
                ),
            ]),
        ),
        Case::new(
            "lists",
            holding::library("lists"),
            bytes("02 00 00 00 00 07 00 00 00 08 01 00 01 00 'a'"),
            three(vec![
                set(
                    "numbers.items[1]",
                    "9",
                    r#""numbers":{"count":2,"items":[7,9]}"#,
                ),
                Op::Add(
                    "numbers.items[]",
                    "5",
                    r#""numbers":{"count":3,"items":[7,8,5]}"#,
                ),
                set(
                    "strings.items[0].text",
                    "abc",
                    r#""items":[{"length":3,"text":"abc"}]"#,
                ),
            ]),
        ),
        Case::new(
            "records (a composite that is given types)",
            holding::library("records"),
            bytes("01 08 00 05 00 00 00 06 00 00 00 02 04 00 02 00 'ab'"),
            three(vec![
                set("point.value.y", "9", r#""value":{"x":5,"y":9}"#),
                Op::Add(
                    "bytes.value.items[]",
                    "99",
                    r#""length":5,"value":{"count":3,"items":[97,98,99]}"#,
                ),
            ]),
        ),
        Case::new(
            "pairs (a composite given a composite)",
            holding::library("pairs"),
            bytes("07 00 08 00 00 00 09 00 00 00 0a"),
            three(vec![
                set("small.second", "513", r#""second":513"#),
                set(
                    "great.first.is.long",
                    "1",
                    r#""great":{"first":{"is":{"long":1}}"#,
                ),
            ]),
        ),
        Case::new(
            "png (a layer of the model, its settings recorded)",
            known("png"),
            sample("tiny.png"),
            three(vec![set(
                "chunks[1].data.pixels",
                "0000010203040506070900090a0b0c0d0e0f1011",
                r#""pixels":"00000102030405060709"#,
            )]),
        ),
        Case::new(
            "json in a file",
            holding::library("json"),
            text(r#"{"a":[1]}"#),
            three(vec![
                set("body.a[0]", "2", r#""body":{"a":[2]}"#),
                Op::Put(
                    "body",
                    r#"{"a": [2, 3]}"#,
                    r#""long":11,"body":{"a":[2,3]}"#,
                ),
            ]),
        ),
        Case::new(
            "json in a file, spelled with spaces",
            holding::library("json"),
            text(r#"{"a": [1]}"#),
            three(vec![Op::Put(
                "body",
                r#"{"a": [2, 3]}"#,
                r#""long":11,"body":{"a":[2,3]}"#,
            )]),
        ),
        Case::new(
            "json of composites in a file",
            holding::library("json of composites"),
            text(r#"{"a":{"b":1}}"#),
            three(vec![
                set("body.a.b", "2", r#""body":{"a":{"b":2}}"#),
                Op::Put("body", r#"{"a": {"b": [2]}}"#, r#""body":{"a":{"b":[2]}}"#),
            ]),
        ),
        Case::new(
            "yaml in a file",
            holding::library("yaml"),
            text("a: 1\n"),
            three(vec![
                set("body.a", "2", r#""body":{"a":2}"#),
                Op::Put("body", r#"{"a": 2}"#, r#""body":{"a":2}"#),
            ]),
        ),
        Case::new(
            "lines in a file",
            holding::library("lines"),
            text("a\nb"),
            three(vec![set("body.line", "cd", r#""line":"cd"}"#)]),
        ),
        Case::new(
            "json alone",
            holding::library("only json"),
            br#"{"a": [1, {"b": null}]}"#.to_vec(),
            three(vec![set("a[0]", "2", r#"{"a":[2,{"b":null}]}"#)]),
        ),
    ]
}

/// Bytes that several elements hold, read as one stream.
fn joined() -> Vec<Case> {
    let parts = |all: &[&[u8]]| {
        let each = all.iter();
        let each = each.map(|part| [&[part.len() as u8], *part].concat());
        let each: Vec<u8> = each.collect::<Vec<_>>().concat();
        [&[all.len() as u8], &each[..]].concat()
    };
    let described = |instance: &str| {
        format!(
            "{{meta: {{id: t, endian: le, encoding: ASCII}}, seq: [{{id: n, type: u1}}, \
             {{id: parts, type: part, repeat: expr, repeat-expr: n}}], \
             instances: {{all: {{{instance}}}}}, \
             types: {{part: {{seq: [{{id: len, type: u1}}, {{id: data, size: len}}]}}, {P}}}}}"
        )
    };
    let plain = described("-join: {of: parts, each: _.data}, type: p");
    let packed = under("zlib", UNDER);
    let layered = described("-join: {of: parts, each: _.data}, -layers: [zlib], type: p");
    vec![
        Case::of(
            "the bytes of three parts, joined",
            &plain,
            parts(&[b"\x07wa", b"", b"rp and weft"]),
            three(vec![
                Op::Set("all.x", "8", r#""all":{"x":8,"s":"warp and weft"}"#),
                Op::Set("all.s", "warp and wefts", r#""s":"warp and wefts""#),
                Op::Set("all.s", "weft", r#""s":"weft""#),
                Op::Set(
                    "parts[0].data",
                    "0961",
                    r#""all":{"x":9,"s":"arp and weft"}"#,
                ),
            ]),
        ),
        Case::of(
            "the bytes of three parts, joined, under zlib",
            &layered,
            parts(&[&packed[..5], &packed[5..9], &packed[9..]]),
            three(vec![
                Op::Set(
                    "all.x",
                    "8",
                    r#""all":{"x":8,"s":"warp and weft, warp and weft"}"#,
                ),
                Op::Set("all.s", "weft", r#""s":"weft""#),
            ]),
        ),
    ]
}

/// The whole table.
fn state() -> String {
    let mut table = Table::default();
    table.section("One layer, by each codec, at each level", one_layer());
    table.section("Bytes that other programs wrote", of_others());
    table.section("What is said outside the layer", said_outside());
    table.section("A codec that a value chooses", chosen());
    table.section("Layers in one another", deep());
    table.section("A process and layers", processed());
    table.section("Composites", composites());
    table.section("Joined bytes", joined());
    table.whole()
}

/// The state of writing is the one that is kept: what is written, what is
/// refused and how, and what is wrong.
#[test]
fn the_state_of_writing_is_the_one_that_is_kept() {
    let found = state();
    let kept = include_str!("writing_layers/state.md");
    if found != kept {
        let path = format!("{}/writing_layers-state.md", env!("CARGO_TARGET_TMPDIR"));
        std::fs::write(&path, &found).unwrap();
        let mut lines = found.lines().zip(kept.lines());
        let differ = lines.find(|(found, kept)| found != kept);
        panic!(
            "the state is another one, written in {path}: the first lines that differ are {differ:#?}"
        );
    }
}
