//! Run times of the known plans, compiled and in the reference engine, next
//! to parsers of the Rust world on the same bytes.
//!
//! ```sh
//! cargo bench -p trame-jit --bench compare
//! ```
//!
//! Inputs are generated here from fixed seeds: nothing is read but the small
//! samples of `trame-core`. `TRAME_BENCH_MS` is the length of one sample in
//! milliseconds (default 20) and `TRAME_BENCH_SAMPLES` how many are taken
//! (default 25). The time given is that of the fastest sample: what else
//! runs on the machine only ever adds to a time. The lines of a table are
//! sampled in turn, one sample of each per round, so that a busy moment of
//! the machine does not fall on one line alone. `TRAME_BENCH_ONLY=compiled`
//! times only the lines whose name holds that text, to try a change of the
//! code generator without waiting for the rest.
//!
//! A plan delimits and decodes nothing. What each other parser does besides
//! is written next to its name: the comparison is of times, not of equal
//! work.

use std::io::Cursor;

use base64::Engine;
use trame_core::plan::{Plan, Span, known, run};
use trame_jit::pack::Packing;
use trame_jit::{Program, Units, ir};

mod inputs;
mod table;
mod timer;
use inputs::{ascii_text, base64_text, jpeg_file, json_text, png_file, sizes, wav_file, yaml_text};
use table::Table;
use timer::{Timer, call, pretty_time, sample};

/// What the JPEG plan does, as one would write it by hand: `memchr` looks
/// for the next `ff` of the scan. Gives the number of segments.
fn jpeg_by_hand(bytes: &[u8]) -> Option<usize> {
    let mut at = bytes.strip_prefix(&[0xff, 0xd8]).map(|_| 2)?;
    let mut segments = 0;
    loop {
        if *bytes.get(at)? != 0xff {
            return None;
        }
        let marker = *bytes.get(at + 1)?;
        at += 2;
        match marker {
            0xd9 => return (at == bytes.len()).then_some(segments),
            0x01 | 0xd0..=0xd7 => {}
            0xc0..=0xfe if marker != 0xd8 => {
                let length = u16::from_be_bytes([*bytes.get(at)?, *bytes.get(at + 1)?]) as usize;
                at = at
                    .checked_add(length)
                    .filter(|end| length >= 2 && *end <= bytes.len())?;
                if marker == 0xda {
                    loop {
                        at += memchr::memchr(0xff, &bytes[at..]).unwrap_or(bytes.len() - at);
                        match bytes.get(at + 1) {
                            Some(0x00 | 0xd0..=0xd7) => at += 2,
                            _ => break,
                        }
                    }
                }
            }
            _ => return None,
        }
        segments += 1;
    }
}

/// The program that a plan is from a pack: made for any processor of this
/// kind, where compiled code is made for this one.
fn packed(plan: &Plan) -> Program {
    let packing = Packing::new().unwrap();
    packing.add(plan).unwrap();
    let units = Units::new().with_pack(packing.bytes().leak());
    let program = units.compile(plan).unwrap();
    assert_eq!(units.counts().compiled, 0);
    program
}

/// Opens a table with the two engines of this repository, after checking
/// that they give the same answer and that it is a match.
fn opened<'a>(timer: &'a Timer, title: &str, plan: &Plan, input: &'a [u8]) -> Table<'a> {
    let program = Program::compile(plan).unwrap();
    let reference = run(plan, input)
        .unwrap()
        .expect("the plan matches its input");
    let compiled = program
        .run(input)
        .unwrap()
        .expect("the program matches its input");
    assert_eq!(compiled, reference);
    assert_eq!(reference.end, input.len());
    let found = format!("{} spans", reference.spans.len());
    let mut table = Table::new(timer, title, input.len(), &found);
    let mut spans: Vec<Span> = Vec::with_capacity(reference.spans.len());
    let mut streams = Vec::new();
    table.row("**trame, compiled**", "delimits", move || {
        program.run_into(input, &mut spans, &mut streams).unwrap()
    });
    let (program, mut spans, mut streams) = (packed(plan), Vec::new(), Vec::new());
    table.row("trame, compiled, from a pack", "delimits", move || {
        program.run_into(input, &mut spans, &mut streams).unwrap()
    });
    let plan = plan.clone();
    table.row("trame, reference engine", "delimits", move || {
        run(&plan, input).unwrap().map(|parsed| parsed.spans.len())
    });
    table
}

fn json_table(timer: &Timer, title: &str, input: &[u8]) {
    let mut table = opened(timer, title, &known::json(), input);
    table.row(
        "serde_json, `IgnoredAny`",
        "validates, UTF-8 included; builds nothing",
        move || serde_json::from_slice::<serde::de::IgnoredAny>(input).unwrap(),
    );
    table.row(
        "serde_json, `Value`",
        "builds the tree, converts numbers and strings",
        move || serde_json::from_slice::<serde_json::Value>(input).unwrap(),
    );
    let mut copy = input.to_vec();
    table.row(
        "simd-json, `to_tape`",
        "builds a tape, converts numbers and strings; time of the copy it needs included",
        move || {
            copy.copy_from_slice(input);
            simd_json::to_tape(&mut copy).unwrap().0.len()
        },
    );
    table.print();
}

fn base64_table(timer: &Timer, title: &str, input: &[u8]) {
    let mut table = opened(timer, title, &known::base64(), input);
    let mut decoded = vec![0u8; input.len()];
    table.row(
        "base64-simd, `check`",
        "validates, trailing bits included",
        move || base64_simd::STANDARD.check(input).unwrap(),
    );
    table.row("base64-simd, `decode`", "decodes", move || {
        base64_simd::STANDARD
            .decode(input, base64_simd::Out::from_slice(&mut decoded))
            .unwrap()
            .len()
    });
    let mut decoded = vec![0u8; input.len()];
    table.row("base64, `decode_slice`", "decodes", move || {
        base64::engine::general_purpose::STANDARD
            .decode_slice(input, &mut decoded)
            .unwrap()
    });
    table.print();
}

fn yaml_table(timer: &Timer, title: &str, input: &[u8]) {
    let mut table = opened(timer, title, &known::yaml(), input);
    let text = std::str::from_utf8(input).unwrap();
    assert!(saphyr_parser::Parser::new_from_str(text).all(|event| event.is_ok()));
    table.row(
        "saphyr-parser, events",
        "all of YAML; an event for each node, scalars copied",
        move || {
            saphyr_parser::Parser::new_from_str(text)
                .fold(0usize, |count, event| count + usize::from(event.is_ok()))
        },
    );
    table.print();
}

fn ascii_table(timer: &Timer, title: &str, input: &[u8]) {
    let mut table = opened(timer, title, &known::ascii_lines(), input);
    table.row(
        "std, `is_ascii`",
        "a weaker test: control bytes pass; no lines",
        move || assert!(input.is_ascii()),
    );
    table.row(
        "std, `str::from_utf8`",
        "another test: UTF-8; no lines",
        move || std::str::from_utf8(input).unwrap().len(),
    );
    table.row(
        "memchr, count of `\\n`",
        "finds the lines, tests nothing",
        move || memchr::memchr_iter(b'\n', input).count(),
    );
    table.row("`is_ascii` and memchr", "both of the above", move || {
        assert!(input.is_ascii());
        memchr::memchr_iter(b'\n', input).count()
    });
    table.print();
}

fn png_table(timer: &Timer, title: &str, input: &[u8]) {
    let mut table = opened(timer, title, &known::png(), input);
    let shared = img_parts::Bytes::copy_from_slice(input);
    table.row(
        "img-parts, `Png::from_bytes`",
        "delimits the chunks and verifies each checksum",
        move || {
            img_parts::png::Png::from_bytes(shared.clone())
                .unwrap()
                .chunks()
                .len()
        },
    );
    table.row(
        "png, `read_info`",
        "reads the chunks before the image data",
        move || {
            png::Decoder::new(Cursor::new(input))
                .read_info()
                .unwrap()
                .info()
                .width
        },
    );
    let mut image = vec![
        0u8;
        png::Decoder::new(Cursor::new(input))
            .read_info()
            .unwrap()
            .output_buffer_size()
            .unwrap()
    ];
    table.row("png, `next_frame`", "decodes the image", move || {
        let mut reader = png::Decoder::new(Cursor::new(input)).read_info().unwrap();
        reader.next_frame(&mut image).unwrap().width
    });
    table.print();
}

fn jpeg_table(timer: &Timer, title: &str, input: &[u8]) {
    let mut table = opened(timer, title, &known::jpeg(), input);
    let by_hand = jpeg_by_hand(input).expect("the hand-written scan accepts the file");
    let reference = run(&known::jpeg(), input).unwrap().unwrap();
    assert_eq!(
        by_hand,
        reference
            .spans
            .iter()
            .filter(|span| span.field == 1)
            .count()
    );
    table.row(
        "by hand, with memchr",
        "the same segments and the same scan; records nothing",
        move || jpeg_by_hand(input).unwrap(),
    );
    let shared = img_parts::Bytes::copy_from_slice(input);
    table.row(
        "img-parts, `Jpeg::from_bytes`",
        "delimits the segments up to the scan and stops there",
        move || {
            img_parts::jpeg::Jpeg::from_bytes(shared.clone())
                .unwrap()
                .segments()
                .len()
        },
    );
    table.row(
        "memchr, count of `ff`",
        "not a parser: the fastest look at every byte",
        move || memchr::memchr_iter(0xff, input).count(),
    );
    table.print();
}

fn riff_table(timer: &Timer, title: &str, input: &[u8]) {
    let mut table = opened(timer, title, &known::riff(), input);
    let shared = img_parts::Bytes::copy_from_slice(input);
    table.row(
        "img-parts, `RiffChunk::from_bytes`",
        "delimits the chunks",
        move || {
            img_parts::riff::RiffChunk::from_bytes(shared.clone())
                .unwrap()
                .len()
        },
    );
    table.print();
}

fn compile_table(timer: &Timer) {
    println!("\n## From a plan to code\n");
    println!(
        "| Plan | Rules | Units | Text of the IR | Plan to text | Plan to code | Text to code | Units already compiled |"
    );
    println!("|---|---:|---:|---:|---:|---:|---:|---:|");
    let plans = [
        ("PNG", known::png()),
        ("RIFF", known::riff()),
        ("JPEG", known::jpeg()),
        ("base64", known::base64()),
        ("JSON", known::json()),
        ("YAML", known::yaml()),
        ("ASCII lines", known::ascii_lines()),
    ];
    let texts: Vec<_> = plans.iter().map(|(_, plan)| ir(plan).unwrap()).collect();
    // What compiling a plan costs once all its units are there.
    let units = Units::new();
    for (_, plan) in &plans {
        units.compile(plan).unwrap();
    }
    let units = &units;
    let mut calls = Vec::new();
    for ((_, plan), text) in plans.iter().zip(&texts) {
        calls.push(call(|| ir(plan).unwrap().len()));
        calls.push(call(|| Program::compile(plan).unwrap()));
        calls.push(call(|| Program::from_ir(plan, text).unwrap()));
        calls.push(call(|| units.compile(plan).unwrap()));
    }
    let times = timer.time(&mut calls);
    for (((name, plan), text), times) in plans.iter().zip(&texts).zip(times.chunks(4)) {
        let bytes: usize = text.iter().map(|(_, text)| text.len()).sum();
        println!(
            "| {name} | {} | {} | {bytes} bytes | {} | {} | {} | {} |",
            plan.rules.len(),
            text.len(),
            pretty_time(times[0]),
            pretty_time(times[1]),
            pretty_time(times[2]),
            pretty_time(times[3])
        );
    }
}

fn main() {
    let timer = Timer::from_args();
    let (size, side) = sizes(timer.quick);

    println!("## About a mebibyte\n");
    println!(
        "Samples of {} ms, the fastest of {}.",
        timer.sample.as_millis(),
        timer.samples
    );
    json_table(&timer, "JSON, compact", &json_text(size, false));
    json_table(&timer, "JSON, indented", &json_text(size, true));
    base64_table(&timer, "Base64, one line", &base64_text(size));
    yaml_table(&timer, "YAML, block style", &yaml_text(size));
    ascii_table(&timer, "Lines of ASCII", &ascii_text(size));
    jpeg_table(
        &timer,
        &format!("JPEG, {side} × {side}, restart markers"),
        &jpeg_file(side),
    );
    png_table(&timer, &format!("PNG, {side} × {side}"), &png_file(side));
    riff_table(&timer, "WAV", &wav_file(size / 2));

    println!("\n## Small files\n");
    println!("The samples of `trame-core/tests/data`: what one call costs.");
    json_table(&timer, "sample.json", &sample("sample.json"));
    json_table(&timer, "compact.json", &sample("compact.json"));
    // The other decoders take no line break: the sample is put on one line.
    let one_line: Vec<u8> = sample("tiny.png.b64")
        .into_iter()
        .filter(|byte| *byte != b'\n')
        .collect();
    base64_table(&timer, "tiny.png.b64, on one line", &one_line);
    yaml_table(&timer, "sample.yaml", &sample("sample.yaml"));
    jpeg_table(&timer, "tiny.jpg", &sample("tiny.jpg"));
    png_table(&timer, "tiny.png", &sample("tiny.png"));
    riff_table(&timer, "tiny.wav", &sample("tiny.wav"));

    compile_table(&timer);
}
