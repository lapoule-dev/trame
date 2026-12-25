//! From the bytes of a file to its values, by both engines, next to parsers
//! of the Rust world that give values too.
//!
//! ```sh
//! cargo bench -p trame-bench --bench values
//! ```
//!
//! A line of this repository is the whole of the way: the fields found by
//! the engine, then the values made from them ([`Parser::values`]), in
//! memory, text and bytes borrowed from the file where they stand in it.
//! Nothing is written as JSON. One line has each value told and read, and none
//! kept ([`Told::each`]), and the last gives the engine's part alone.
//! Making the parser, which is done once for all files, is not in a time.
//!
//! What each side gives is written next to its name: not all give the same.
//! That those given by both are the same is held by a test
//! (`tests/values_bench.rs`). The inputs are those of `trame-jit`'s
//! `compare`, made from fixed seeds, and times are taken as it takes them:
//! `TRAME_BENCH_MS`, `TRAME_BENCH_SAMPLES` and `TRAME_BENCH_ONLY` mean the
//! same here.
//!
//! [`Parser::values`]: trame_cli::Parser::values
//! [`Told::each`]: trame_cli::Told::each

use std::io::Cursor;

use img_parts::Bytes;
use saphyr::LoadableYamlNode;
use trame_cli::{Contents, Engine};

mod formats;
#[path = "../../trame-jit/benches/inputs/mod.rs"]
mod inputs;
#[path = "../../trame-jit/benches/table/mod.rs"]
mod table;
#[allow(dead_code)]
#[path = "../../trame-jit/benches/timer/mod.rs"]
mod timer;
use formats::{Format, told};
use table::Table;
use timer::Timer;

/// The lines of the other parsers of a format.
fn others<'a>(table: &mut Table<'a>, format: &'a Format) {
    let input = &format.input[..];
    let shared = Bytes::copy_from_slice(input);
    let title = format.title;
    if title.starts_with("JSON") {
        table.row(
            "serde_json, `Value`",
            "the same tree; objects as sorted maps",
            move || serde_json::from_slice::<serde_json::Value>(input).unwrap(),
        );
        let mut copy = input.to_vec();
        table.row(
            "simd-json, `BorrowedValue`",
            "the same tree; objects as hash maps; time of the copy it needs included",
            move || {
                copy.copy_from_slice(input);
                let value = simd_json::to_borrowed_value(&mut copy).unwrap();
                std::hint::black_box(&value);
            },
        );
    } else if title.starts_with("YAML") {
        let text = std::str::from_utf8(input).unwrap();
        table.row(
            "saphyr, `Yaml`",
            "the same tree; all of YAML; mappings as hash maps",
            move || saphyr::Yaml::load_from_str(text).unwrap(),
        );
    } else if title.starts_with("PNG") {
        table.row(
            "img-parts, `Png::from_bytes`",
            "each chunk with its kind and bytes; checksums verified",
            move || img_parts::png::Png::from_bytes(shared.clone()).unwrap(),
        );
        table.row(
            "png, `read_info`",
            "the header; the chunks before the image data",
            move || {
                png::Decoder::new(Cursor::new(input))
                    .read_info()
                    .unwrap()
                    .info()
                    .size()
            },
        );
    } else if title.starts_with("JPEG") {
        table.row(
            "img-parts, `Jpeg::from_bytes`",
            "each segment up to the scan with its marker and bytes; the scan as bytes",
            move || img_parts::jpeg::Jpeg::from_bytes(shared.clone()).unwrap(),
        );
    } else if title.starts_with("WAV") {
        table.row(
            "hound, `into_samples`",
            "the format; every sample as a number",
            move || {
                let reader = hound::WavReader::new(Cursor::new(input)).unwrap();
                let samples: Result<Vec<i16>, _> = reader.into_samples().collect();
                samples.unwrap()
            },
        );
        table.row(
            "img-parts, `RiffChunk::from_bytes`",
            "each chunk with its kind; samples as bytes",
            move || img_parts::riff::RiffChunk::from_bytes(shared.clone()).unwrap(),
        );
    } else if title.starts_with("Lines") {
        table.row(
            "std, `is_ascii` and `str::lines`",
            "the list of the lines; control bytes pass",
            move || {
                assert!(input.is_ascii());
                let text = std::str::from_utf8(input).unwrap();
                text.lines().collect::<Vec<&str>>()
            },
        );
    } else {
        table.row(
            "base64-simd, `decode_to_vec`",
            "the same bytes",
            move || base64_simd::STANDARD.decode_to_vec(input).unwrap(),
        );
    }
}

/// The samples of a sound, as the other parser gives them: ours leaves the
/// numbers of a list where they are until they are asked for.
fn samples(values: &Contents) -> Option<Vec<i16>> {
    let data = values.root().get("body")?.get("chunks")?.nth(1)?;
    data.get("body")?.get("samples")?.as_column()?.numbers()
}

fn main() {
    let timer = Timer::from_args();
    println!("## From bytes to values\n");
    println!(
        "Samples of {} ms, the fastest of {}.",
        timer.sample.as_millis(),
        timer.samples
    );
    for format in &formats::all(timer.quick) {
        let input = &format.input[..];
        let compiled = format.parser(Engine::Compiled);
        let reference = format.parser(Engine::Reference);
        let fields = compiled.fields(input).unwrap().expect("a match");
        let count = compiled.values(input, &fields).unwrap().contents.len();
        let found = format!("{} fields, {count} values", fields.spans.len());
        let mut table = Table::new(&timer, format.title, input.len(), &found);
        for (name, parser) in [
            ("**trame, compiled**", &compiled),
            ("trame, reference engine", &reference),
        ] {
            table.row(name, format.gives, move || {
                let fields = parser.fields(input).unwrap().unwrap();
                let values = parser.values(input, &fields).unwrap().contents;
                (values.len(), samples(&values))
            });
        }
        let parser = &compiled;
        table.row(
            "**trame, compiled**, value by value",
            "the same, each told and read, none kept",
            move || told(parser, input),
        );
        others(&mut table, format);
        let compiled = &compiled;
        table.row(
            "trame, compiled, the fields alone",
            "where each field is, and no value",
            move || compiled.fields(input).unwrap(),
        );
        table.print();
    }
}
