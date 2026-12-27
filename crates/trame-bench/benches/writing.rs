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
//! formats and their inputs are those of the bench `values`, with two that no
//! crate writes: columns of numbers of several types in structures, described
//! here beside the loop that one would write by hand, and a syntax of this
//! repository, which no writer was made for but a loop beside its description
//! ([`settings`]). Times are taken as `values` takes them: `TRAME_BENCH_MS`,
//! `TRAME_BENCH_SAMPLES` and `TRAME_BENCH_ONLY` mean the same here. Words after
//! `--` name the formats that are timed, by a part of their title: all are
//! when there is none.
//!
//! [`Parser::make`]: trame_cli::Parser::make

use std::io::Cursor;
use std::sync::Arc;

use img_parts::Bytes;
use saphyr::{LoadableYamlNode, YamlEmitter};
use trame_cli::{Engine, Put};
use trame_core::lower::lower;
use trame_core::model::Library;
use trame_core::write::Writer;
use trame_core::write::writing::Writing;
use trame_jit::Units;
use trame_ksy::import::import;
use trame_testing::settings;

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
use inputs::sizes;
use table::Table;
use timer::Timer;

/// What no file format is: numbers of both orders, whole and not, in columns
/// that stand in structures.
const TRACKS: &str = "
meta: {id: tracks, endian: be}
seq:
  - {id: count, type: u4}
  - {id: tracks, type: track, repeat: expr, repeat-expr: count}
types:
  track:
    seq:
      - {id: name, type: strz, encoding: ASCII}
      - {id: points, type: u4}
      - {id: times, type: u8, repeat: expr, repeat-expr: points}
      - {id: heights, type: f4, repeat: expr, repeat-expr: points}
      - {id: places, type: f8le, repeat: expr, repeat-expr: points}
      - {id: kinds, type: u2, repeat: expr, repeat-expr: points}
";

struct Track {
    name: String,
    times: Vec<u64>,
    heights: Vec<f32>,
    places: Vec<f64>,
    kinds: Vec<u16>,
}

/// How many points each has, of 22 bytes.
const POINTS: usize = 1000;

fn tracks(count: usize) -> Vec<Track> {
    let mut seed = 1_u64;
    let mut next = move || {
        // Any numbers do, when they are the same each time.
        seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
        seed >> 16
    };
    let one = |index| Track {
        name: format!("track {index}"),
        times: (0..POINTS).map(|_| next() >> 8).collect(),
        heights: (0..POINTS).map(|_| next() as f32 / 1e6).collect(),
        places: (0..POINTS).map(|_| next() as f64 / 1e9).collect(),
        kinds: (0..POINTS).map(|_| next() as u16).collect(),
    };
    (0..count).map(one).collect()
}

/// The file of these, as one writes it by hand.
fn file_of(tracks: &[Track]) -> Vec<u8> {
    let mut out = Vec::new();
    out.extend((tracks.len() as u32).to_be_bytes());
    for track in tracks {
        out.extend(track.name.as_bytes());
        out.push(0);
        out.extend((track.times.len() as u32).to_be_bytes());
        out.extend(track.times.iter().flat_map(|one| one.to_be_bytes()));
        out.extend(track.heights.iter().flat_map(|one| one.to_be_bytes()));
        out.extend(track.places.iter().flat_map(|one| one.to_le_bytes()));
        out.extend(track.kinds.iter().flat_map(|one| one.to_be_bytes()));
    }
    out
}

/// The lines of the other writers of a format, each given what its own
/// parser found in the same file, or `data`, which ours did.
fn others<'a>(table: &mut Table<'a>, format: &'a Format, data: &'a Put) {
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
    } else if title.starts_with("Tracks") {
        let tracks = tracks(input.len() / (22 * POINTS));
        assert!(file_of(&tracks) == input, "the same tracks");
        table.row(
            "a loop written by hand",
            "`to_be_bytes` of each number, added to a `Vec`",
            move || file_of(&tracks),
        );
    } else if title.starts_with("Lines") {
        let text = std::str::from_utf8(input).unwrap();
        let lines: Vec<&str> = text.lines().collect();
        table.row("std, `join`", "the lines, not checked", move || {
            lines.join("\n")
        });
    } else if title.starts_with("Settings") {
        table.row(
            "a loop made for this syntax",
            "the same values, not checked",
            || settings::printed(data),
        );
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
    let mut formats = formats::all(timer.quick);
    let library = Library::alone(import(TRACKS).expect("a description"));
    let file = file_of(&tracks(
        (inputs::sizes(timer.quick).0 / 2).div_ceil(22 * POINTS),
    ));
    let gives = "each track; every number of its columns";
    formats.push(Format::new("Tracks, described here", library, file, gives));
    let sections = settings::sections(sizes(timer.quick).0);
    formats.push(Format::new(
        "Settings in sections",
        settings::settings(),
        settings::printed(&sections),
        "the tree: numbers converted, escapes resolved",
    ));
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
        others(&mut table, format, data);
        table.print();
    }
}
