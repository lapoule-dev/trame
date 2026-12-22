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

use std::hint::black_box;
use std::io::Cursor;
use std::time::{Duration, Instant};

use base64::Engine;
use trame_core::plan::{Plan, Span, known, run};
use trame_jit::{Program, Units, ir};

/// xorshift64*, the generator of the tests: small, fixed, good enough.
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        self.0.wrapping_mul(0x2545_f491_4f6c_dd1d)
    }

    fn below(&mut self, bound: usize) -> usize {
        (self.next() >> 11) as usize % bound
    }

    fn pick<'a>(&mut self, from: &[&'a str]) -> &'a str {
        from[self.below(from.len())]
    }
}

const WORDS: &[&str] = &[
    "trame", "fil", "navette", "lisse", "peigne", "ensouple", "duite", "armure", "sergé", "satin",
    "toile", "chaîne", "lin", "laine", "soie", "coton", "a", "de", "le", "et",
];
const ASCII_WORDS: &[&str] = &[
    "warp", "weft", "shuttle", "heddle", "reed", "beam", "pick", "weave", "twill", "satin",
    "plain", "thread", "linen", "wool", "silk", "cotton", "a", "of", "the", "and",
];

fn words(rng: &mut Rng, from: &[&str], count: usize) -> String {
    (0..count)
        .map(|_| rng.pick(from))
        .collect::<Vec<_>>()
        .join(" ")
}

/// An array of records, as an API would return it.
fn json_text(size: usize, pretty: bool) -> Vec<u8> {
    let mut rng = Rng(0x6a73_6f6e);
    let (nl, pad, pad2, colon) = if pretty {
        ("\n", "  ", "    ", ": ")
    } else {
        ("", "", "", ":")
    };
    let mut out = String::from("[");
    let mut first = true;
    while out.len() < size {
        if !first {
            out.push(',');
        }
        first = false;
        let tags: Vec<String> = (0..rng.below(5))
            .map(|_| format!("\"{}\"", rng.pick(WORDS)))
            .collect();
        let fields = [
            format!("\"id\"{colon}{}", rng.below(1_000_000)),
            format!("\"name\"{colon}\"{}\"", words(&mut rng, WORDS, 2)),
            format!(
                "\"note\"{colon}\"{} \\\"{}\\\"\\n\\u00e9\"",
                words(&mut rng, WORDS, 6),
                rng.pick(WORDS)
            ),
            format!(
                "\"active\"{colon}{}",
                ["true", "false", "null"][rng.below(3)]
            ),
            format!(
                "\"score\"{colon}-{}.{}e{}",
                rng.below(1000),
                rng.below(100),
                rng.below(20)
            ),
            format!("\"tags\"{colon}[{}]", tags.join(",")),
            format!(
                "\"place\"{colon}{{\"street\"{colon}\"{} {}\",\"geo\"{colon}[{}.{},{}.{}]}}",
                rng.below(200),
                words(&mut rng, WORDS, 3),
                rng.below(90),
                rng.below(100_000),
                rng.below(180),
                rng.below(100_000)
            ),
        ];
        out.push_str(&format!(
            "{nl}{pad}{{{nl}{pad2}{}{nl}{pad}}}",
            fields.join(&format!(",{nl}{pad2}"))
        ));
    }
    out.push_str(nl);
    out.push(']');
    out.push_str(nl);
    out.into_bytes()
}

/// Records in the block style that emitters write.
fn yaml_text(size: usize) -> Vec<u8> {
    let mut rng = Rng(0x7961_6d6c);
    let mut out = String::from("# generated\n---\nrecords:\n");
    while out.len() < size {
        out.push_str(&format!("  - id: {}\n", rng.below(1_000_000)));
        out.push_str(&format!(
            "    name: '{}'\n",
            words(&mut rng, ASCII_WORDS, 2)
        ));
        out.push_str(&format!(
            "    title: \"{} \\\"{}\\\"\"\n",
            words(&mut rng, ASCII_WORDS, 3),
            rng.pick(ASCII_WORDS)
        ));
        out.push_str(&format!(
            "    note: {}  # {}\n",
            words(&mut rng, ASCII_WORDS, 6),
            rng.pick(ASCII_WORDS)
        ));
        out.push_str("    tags:\n");
        for _ in 0..1 + rng.below(4) {
            out.push_str(&format!("      - {}\n", rng.pick(ASCII_WORDS)));
        }
        out.push_str("    place:\n");
        out.push_str(&format!(
            "      street: {} {}\n",
            rng.below(200),
            words(&mut rng, ASCII_WORDS, 3)
        ));
        out.push_str(&format!("      zip: {}\n\n", 10_000 + rng.below(89_999)));
    }
    out.into_bytes()
}

/// Lines of words, some long, some empty.
fn ascii_text(size: usize) -> Vec<u8> {
    let mut rng = Rng(0x61_7363_6969);
    let mut out = String::new();
    while out.len() < size {
        let count = rng.below(24);
        out.push_str(&words(&mut rng, ASCII_WORDS, count));
        out.push('\n');
    }
    out.into_bytes()
}

fn noise(seed: u64, len: usize) -> Vec<u8> {
    let mut rng = Rng(seed);
    (0..len).map(|_| rng.next() as u8).collect()
}

/// An image that neither compresses to nothing nor is pure noise.
fn pixels(side: usize) -> Vec<u8> {
    let mut rng = Rng(0x69_6d61_6765);
    let mut out = Vec::with_capacity(side * side * 3);
    for y in 0..side {
        for x in 0..side {
            let grain = (rng.next() >> 58) as usize;
            out.extend([
                (x / 4 + grain) as u8,
                (y / 4 + grain) as u8,
                ((x + y) / 8 + grain) as u8,
            ]);
        }
    }
    out
}

fn png_file(side: usize) -> Vec<u8> {
    let mut out = Vec::new();
    let mut encoder = png::Encoder::new(&mut out, side as u32, side as u32);
    encoder.set_color(png::ColorType::Rgb);
    encoder.set_depth(png::BitDepth::Eight);
    let mut writer = encoder.write_header().unwrap();
    writer.write_image_data(&pixels(side)).unwrap();
    writer.finish().unwrap();
    out
}

fn jpeg_file(side: usize) -> Vec<u8> {
    let mut out = Vec::new();
    let mut encoder = jpeg_encoder::Encoder::new(&mut out, 90);
    encoder.set_restart_interval(64);
    encoder
        .encode(
            &pixels(side),
            side as u16,
            side as u16,
            jpeg_encoder::ColorType::Rgb,
        )
        .unwrap();
    out
}

/// 16-bit mono PCM.
fn wav_file(samples: usize) -> Vec<u8> {
    let data = noise(0x77_6176, samples * 2);
    let mut out = Vec::new();
    out.extend(b"RIFF");
    out.extend((36 + data.len() as u32).to_le_bytes());
    out.extend(b"WAVEfmt ");
    out.extend(16u32.to_le_bytes());
    for field in [1u16, 1] {
        out.extend(field.to_le_bytes());
    }
    out.extend(44_100u32.to_le_bytes());
    out.extend(88_200u32.to_le_bytes());
    for field in [2u16, 16] {
        out.extend(field.to_le_bytes());
    }
    out.extend(b"data");
    out.extend((data.len() as u32).to_le_bytes());
    out.extend(data);
    out
}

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

struct Timer {
    sample: Duration,
    samples: usize,
}

impl Timer {
    fn from_env() -> Timer {
        let number = |name: &str, default: u64| {
            std::env::var(name)
                .ok()
                .and_then(|text| text.parse().ok())
                .unwrap_or(default)
        };
        Timer {
            sample: Duration::from_millis(number("TRAME_BENCH_MS", 20)),
            samples: number("TRAME_BENCH_SAMPLES", 25) as usize,
        }
    }

    /// The time of one call of each of `calls`, in nanoseconds: that of its
    /// fastest sample. Samples are taken in turn, one of each per round.
    fn time(&self, calls: &mut [Call<'_>]) -> Vec<f64> {
        let batch = |call: &mut Call<'_>, count: u64| {
            let start = Instant::now();
            for _ in 0..count {
                call();
            }
            start.elapsed()
        };
        // For each, as many calls as fill one sample.
        let counts: Vec<u64> = calls
            .iter_mut()
            .map(|call| {
                let mut count = 1;
                while batch(call, count) < self.sample && count < 1 << 30 {
                    count *= 2;
                }
                count
            })
            .collect();
        let mut best = vec![f64::INFINITY; calls.len()];
        for _ in 0..self.samples {
            for (index, call) in calls.iter_mut().enumerate() {
                let nanos = batch(call, counts[index]).as_nanos() as f64 / counts[index] as f64;
                best[index] = best[index].min(nanos);
            }
        }
        best
    }
}

/// Something to time.
type Call<'a> = Box<dyn FnMut() + 'a>;

fn call<'a, T>(mut work: impl FnMut() -> T + 'a) -> Call<'a> {
    Box::new(move || {
        black_box(work());
    })
}

fn pretty_time(nanos: f64) -> String {
    match nanos {
        n if n < 1e3 => format!("{n:.0} ns"),
        n if n < 1e6 => format!("{:.1} µs", n / 1e3),
        n => format!("{:.2} ms", n / 1e6),
    }
}

struct Table<'a> {
    timer: &'a Timer,
    bytes: usize,
    /// The name of each line and what its parser does.
    rows: Vec<(String, String)>,
    calls: Vec<Call<'a>>,
}

impl<'a> Table<'a> {
    /// Opens with the two engines of this repository, after checking that
    /// they give the same answer and that it is a match.
    fn new(timer: &'a Timer, title: &str, plan: &Plan, input: &'a [u8]) -> Table<'a> {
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
        println!(
            "\n### {title}\n\n{} bytes, {} spans.\n",
            input.len(),
            reference.spans.len()
        );
        let mut table = Table {
            timer,
            bytes: input.len(),
            rows: Vec::new(),
            calls: Vec::new(),
        };
        let mut spans: Vec<Span> = Vec::with_capacity(reference.spans.len());
        table.row("**trame, compiled**", "delimits", move || {
            program.run_into(input, &mut spans).unwrap()
        });
        let plan = plan.clone();
        table.row("trame, reference engine", "delimits", move || {
            run(&plan, input).unwrap().map(|parsed| parsed.spans.len())
        });
        table
    }

    fn row<T>(&mut self, name: &str, does: &str, work: impl FnMut() -> T + 'a) {
        let skipped = std::env::var("TRAME_BENCH_ONLY").is_ok_and(|only| !name.contains(&only));
        if self.rows.is_empty() || !skipped {
            self.rows.push((name.to_string(), does.to_string()));
            self.calls.push(call(work));
        }
    }

    /// Times every line and prints the table.
    fn print(mut self) {
        let times = self.timer.time(&mut self.calls);
        let ours = times[0];
        println!("| Parser | What it does | Time | MiB/s | Against compiled |");
        println!("|---|---|---:|---:|---:|");
        for ((name, does), nanos) in self.rows.into_iter().zip(times) {
            let rate = self.bytes as f64 / (1 << 20) as f64 / (nanos / 1e9);
            let rate = if rate >= 100_000.0 {
                "—".to_string()
            } else {
                format!("{rate:.0}")
            };
            let against = match nanos / ours {
                ratio if ratio >= 100.0 => format!("{ratio:.0}"),
                ratio if ratio >= 10.0 => format!("{ratio:.1}"),
                ratio if ratio >= 0.1 => format!("{ratio:.2}"),
                ratio => format!("{ratio:.3}"),
            };
            println!(
                "| {name} | {does} | {} | {rate} | ×{against} |",
                pretty_time(nanos)
            );
        }
    }
}

fn json_table(timer: &Timer, title: &str, input: &[u8]) {
    let mut table = Table::new(timer, title, &known::json(), input);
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
    let mut table = Table::new(timer, title, &known::base64(), input);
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
    let mut table = Table::new(timer, title, &known::yaml(), input);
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
    let mut table = Table::new(timer, title, &known::ascii_lines(), input);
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
    let mut table = Table::new(timer, title, &known::png(), input);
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
    let mut table = Table::new(timer, title, &known::jpeg(), input);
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
    let mut table = Table::new(timer, title, &known::riff(), input);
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

fn sample(name: &str) -> Vec<u8> {
    let path = format!(
        "{}/../trame-core/tests/data/{name}",
        env!("CARGO_MANIFEST_DIR")
    );
    std::fs::read(&path).unwrap_or_else(|error| panic!("{path}: {error}"))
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
    // `cargo bench` passes `--bench`; `cargo test --benches` does not, and
    // then one quick pass is enough to know that everything still runs.
    let quick = !std::env::args().any(|arg| arg == "--bench");
    let timer = if quick {
        Timer {
            sample: Duration::ZERO,
            samples: 1,
        }
    } else {
        Timer::from_env()
    };
    let size = if quick { 4 << 10 } else { 1 << 20 };
    let side = if quick { 32 } else { 1024 };

    println!("## About a mebibyte\n");
    println!(
        "Samples of {} ms, the fastest of {}.",
        timer.sample.as_millis(),
        timer.samples
    );
    json_table(&timer, "JSON, compact", &json_text(size, false));
    json_table(&timer, "JSON, indented", &json_text(size, true));
    let raw = noise(0x62_3634, size / 4 * 3 - 1);
    base64_table(
        &timer,
        "Base64, one line",
        base64::engine::general_purpose::STANDARD
            .encode(raw)
            .as_bytes(),
    );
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
