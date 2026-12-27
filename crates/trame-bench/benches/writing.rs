//! From the values of a file to its bytes, next to writers of the Rust world
//! that are given values too.
//!
//! ```sh
//! cargo bench -p trame-bench --bench writing
//! ```
//!
//! The first line of each table is what `trame write --from` does with values
//! that are in memory: the file is made, read again, and its values compared
//! with those that were given ([`Parser::make`]), all by compiled code. The
//! second is the same by the reference. The two that follow are the file made
//! by each, and nothing held of it. A text is printed by one writer, whatever
//! the engine: it has one line for that. No other writer that is timed reads
//! again what it wrote. Making the parser, compiling, and reading the values
//! from JSON, are not in a time.
//!
//! What each side does is written next to its name: not all do the same. The
//! formats and their inputs are those of the bench `values`, and times are
//! taken as it takes them: `TRAME_BENCH_MS`, `TRAME_BENCH_SAMPLES` and
//! `TRAME_BENCH_ONLY` mean the same here. Words after `--` name the formats
//! that are timed, by a part of their title: all are when there is none.
//!
//! [`Parser::make`]: trame_cli::Parser::make

use std::io::Cursor;
use std::sync::Arc;

use img_parts::Bytes;
use saphyr::{LoadableYamlNode, YamlEmitter};
use trame_cli::{Engine, Put};
use trame_core::lower::lower;
use trame_core::write::Writer;
use trame_core::write::writing::Writing;
use trame_jit::Units;

#[allow(dead_code)]
mod formats;
#[path = "../../trame-jit/benches/inputs/mod.rs"]
mod inputs;
#[path = "../../trame-jit/benches/table/mod.rs"]
mod table;
#[allow(dead_code)]
#[path = "../../trame-jit/benches/timer/mod.rs"]
mod timer;
use formats::Format;
use table::Table;
use timer::Timer;

/// The lines of the other writers of a format, each given what its own
/// parser found in the same file.
fn others<'a>(table: &mut Table<'a>, format: &'a Format) {
    let input = &format.input[..];
    let shared = Bytes::copy_from_slice(input);
    let title = format.title;
    if title.starts_with("JSON") {
        let value: serde_json::Value = serde_json::from_slice(input).unwrap();
        table.row(
            "serde_json, `to_vec`",
            "the same tree, compact",
            move || serde_json::to_vec(&value).unwrap(),
        );
        let value = simd_json::to_owned_value(&mut input.to_vec()).unwrap();
        table.row("simd-json, `to_vec`", "the same tree, compact", move || {
            simd_json::to_vec(&value).unwrap()
        });
    } else if title.starts_with("YAML") {
        let text = std::str::from_utf8(input).unwrap();
        let all = saphyr::Yaml::load_from_str(text).unwrap();
        table.row(
            "saphyr, `YamlEmitter`",
            "the same tree, block style",
            move || {
                let mut out = String::new();
                YamlEmitter::new(&mut out).dump(&all[0]).unwrap();
                out
            },
        );
    } else if title.starts_with("PNG") {
        let png = img_parts::png::Png::from_bytes(shared).unwrap();
        table.row(
            "img-parts, `Png::encoder`",
            "each chunk from its kind and bytes; checksums worked out",
            move || png.clone().encoder().bytes(),
        );
    } else if title.starts_with("JPEG") {
        let jpeg = img_parts::jpeg::Jpeg::from_bytes(shared).unwrap();
        table.row(
            "img-parts, `Jpeg::encoder`",
            "each segment from its marker and bytes; the scan as bytes",
            move || jpeg.clone().encoder().bytes(),
        );
    } else if title.starts_with("WAV") {
        let reader = hound::WavReader::new(Cursor::new(input)).unwrap();
        let spec = reader.spec();
        let samples: Result<Vec<i16>, _> = reader.into_samples().collect();
        let samples = samples.unwrap();
        table.row(
            "hound, `WavWriter`",
            "the header; every sample from a number",
            move || {
                let mut out = Cursor::new(Vec::new());
                let mut writer = hound::WavWriter::new(&mut out, spec).unwrap();
                for sample in &samples {
                    writer.write_sample(*sample).unwrap();
                }
                writer.finalize().unwrap();
                out.into_inner()
            },
        );
        let riff = img_parts::riff::RiffChunk::from_bytes(shared).unwrap();
        table.row(
            "img-parts, `RiffChunk::encoder`",
            "each chunk with its kind; samples as bytes",
            move || riff.clone().encoder().bytes(),
        );
    } else if title.starts_with("Lines") {
        let text = std::str::from_utf8(input).unwrap();
        let lines: Vec<&str> = text.lines().collect();
        table.row("std, `join`", "the lines, not checked", move || {
            lines.join("\n")
        });
    } else {
        let bytes = base64_simd::STANDARD.decode_to_vec(input).unwrap();
        table.row(
            "base64-simd, `encode_to_string`",
            "the same bytes",
            move || base64_simd::STANDARD.encode_to_string(&bytes),
        );
    }
}

fn main() {
    let timer = Timer::from_args();
    println!("## From values to bytes\n");
    println!(
        "Samples of {} ms, the fastest of {}.",
        timer.sample.as_millis(),
        timer.samples
    );
    // What is made of values alone has no indentation: it is the text above.
    let formats = formats::all(timer.quick);
    let words: Vec<String> = std::env::args().skip(1).collect();
    let words: Vec<&String> = words.iter().filter(|word| !word.starts_with('-')).collect();
    let is_asked =
        |title: &str| words.is_empty() || words.iter().any(|word| title.contains(&word[..]));
    let formats =
        (formats.iter()).filter(|one| one.title != "JSON, indented" && is_asked(one.title));
    for format in formats {
        let input = &format.input[..];
        let parsers = [Engine::Compiled, Engine::Reference].map(|engine| format.parser(engine));
        let [parser, reference] = &parsers;
        let fields = parser.fields(input).unwrap().expect("a match");
        let values = parser.values(input, &fields).unwrap().contents;
        let data = &Put::from(values.root());
        let lowered = lower(&format.library).unwrap();
        let writer = Writer::new(&format.library, &lowered, Vec::new());
        let writer = writer.with_functions(&format.functions);
        let writing = Arc::new(Writing::of(&format.library, &lowered));
        let program = Units::new().compile_writing(writing).unwrap();
        let by_code = writer.clone().with_code(&program);
        let made = parser
            .make(data)
            .unwrap_or_else(|why| panic!("{}: {why}", format.title));
        let is_same = match made.bytes == input {
            true => "the same file",
            false => "another file with the same values",
        };
        let found = format!("{} values, which make {is_same}", values.len());
        let table = Table::new(&timer, format.title, made.bytes.len(), &found);
        let mut table = table.named(["Writer", "trame"]);
        table.row(
            "**trame**, `make`",
            "the file, read again and compared with the values",
            move || parser.make(data).unwrap(),
        );
        table.row(
            "trame, `make` by the reference",
            "the same, with no code",
            move || reference.make(data).unwrap(),
        );
        let alone = |writer: &Writer<'_>| writer.make(data, None).map_err(|_| "not made").unwrap();
        if !writer.is_text() {
            table.row("trame, the file alone", "nothing is read again", || {
                alone(&by_code)
            });
        }
        table.row(
            "trame, the file alone by the reference",
            "the same, with no code",
            || alone(&writer),
        );
        others(&mut table, format);
        table.print();
    }
}
