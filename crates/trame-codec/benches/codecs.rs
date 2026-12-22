//! The codecs kept, next to what they were chosen over.
//!
//! ```sh
//! cargo bench -p trame-codec --bench codecs
//! ```
//!
//! prints tables in Markdown: base64 and hex on several sizes, as this crate
//! gives them (which looks for line breaks too), then the kernel kept alone,
//! what trame wrote (`own`) and other crates; then the
//! compressed codecs on a mebibyte of text and one of machine code. The
//! numbers are gibibytes of data, not of text, in a second.
//!
//! How a time is taken is in the `timer` of `trame-jit`: `TRAME_BENCH_MS`
//! and `TRAME_BENCH_SAMPLES` set it, the lines of a table are sampled in
//! turn, and the time given is that of the fastest sample.
//! `TRAME_BENCH_ONLY=hex` runs only the tables whose name holds that text.
//!
//! The text is the sources of this workspace and the machine code is this
//! program, so the second kind of table changes with them.

use base64::Engine;
use base64::engine::Simd;
use base64::engine::general_purpose::{PAD, STANDARD};
use base64_simd::STANDARD as SIMD;
use hex_simd::AsciiCase::Lower;
use std::path::Path;
use trame_codec::{Codec, Settings, decode, encode};

mod own;
#[path = "../../trame-jit/benches/timer/mod.rs"]
#[allow(dead_code)]
mod timer;
use timer::{Call, Timer, call};

/// Something that writes what it makes of an input into a buffer.
type Work<'a> = Box<dyn Fn(&[u8], &mut Vec<u8>) + 'a>;

/// How fast each work goes over its input, `size` being that of the data.
/// All make the same of it.
fn time(timer: &Timer, size: usize, works: &[(&str, Work<'_>)], input: &[u8]) -> Vec<f64> {
    let mut calls: Vec<Call<'_>> = Vec::new();
    let mut first = Vec::new();
    works[0].1(input, &mut first);
    for (name, work) in works {
        let mut out = Vec::new();
        work(input, &mut out);
        assert!(out == first, "{name}");
        calls.push(call(move || {
            work(input, &mut out);
            out.len()
        }));
    }
    let gib = |nanos: f64| size as f64 / nanos * 1e9 / (1u64 << 30) as f64;
    timer.time(&mut calls).into_iter().map(gib).collect()
}

fn encoder(codec: Codec, settings: Settings<'static>) -> Work<'static> {
    Box::new(move |input, out| encode(codec, input, &settings, out).unwrap())
}

fn decoder(codec: Codec) -> Work<'static> {
    Box::new(move |input, out| {
        decode(codec, input, 1 << 24, out).unwrap();
    })
}

/// A work with a buffer of its own, emptied each time.
fn appends(work: impl Fn(&[u8], &mut Vec<u8>) + 'static) -> Work<'static> {
    Box::new(move |input, out| {
        out.clear();
        work(input, out);
    })
}

fn asked(name: &str) -> bool {
    std::env::var("TRAME_BENCH_ONLY").map_or(true, |only| name.contains(&only))
}

/// One table of a text codec: a column for each size.
fn text_table(
    timer: &Timer,
    name: &str,
    works: &[(&str, Work<'_>)],
    of: impl Fn(&[u8]) -> Vec<u8>,
) {
    if !asked(name) {
        return;
    }
    let sizes = [16, 57, 256, 4 << 10, 64 << 10, 1 << 20];
    println!("\n## {name}\n");
    println!("| | 16 | 57 | 256 | 4 Ki | 64 Ki | 1 Mi |");
    println!("|---|---:|---:|---:|---:|---:|---:|");
    let columns = sizes.map(|size| {
        let size = if timer.quick { size.min(4 << 10) } else { size };
        time(timer, size, works, &of(&noise(size)))
    });
    for (row, (name, _)) in works.iter().enumerate() {
        let speeds = columns
            .each_ref()
            .map(|column| format!("{:.2}", column[row]));
        println!("| {} | {} |", name, speeds.join(" | "));
    }
}

/// Bytes from xorshift64*.
fn noise(size: usize) -> Vec<u8> {
    let mut state = 0x6e6f_6973_u64;
    let next = |_| {
        state ^= state >> 12;
        state ^= state << 25;
        state ^= state >> 27;
        (state.wrapping_mul(0x2545_f491_4f6c_dd1d) >> 56) as u8
    };
    (0..size).map(next).collect()
}

fn sources(dir: &Path, out: &mut Vec<u8>) {
    let entries = std::fs::read_dir(dir).unwrap();
    let mut paths: Vec<_> = entries.map(|entry| entry.unwrap().path()).collect();
    paths.sort();
    for path in paths {
        if path.is_dir() {
            sources(&path, out);
        } else if path.extension().is_some_and(|extension| extension == "rs") {
            out.extend(std::fs::read(path).unwrap());
        }
    }
}

fn compressed_table(timer: &Timer, name: &str, data: &[u8]) {
    if !asked(name) {
        return;
    }
    println!("\n## {name}, {} bytes\n", data.len());
    println!("| | Compressed | Encode | Decode |");
    println!("|---|---:|---:|---:|");
    let effort = |effort| Settings {
        effort: Some(effort),
        ..Settings::default()
    };
    let miniz = |level: u8| -> (Work<'static>, Work<'static>) {
        (
            Box::new(move |input, out| *out = miniz_oxide::deflate::compress_to_vec(input, level)),
            Box::new(|input, out| *out = miniz_oxide::inflate::decompress_to_vec(input).unwrap()),
        )
    };
    let kept = |codec, settings| (encoder(codec, settings), decoder(codec));
    let none = Settings::default();
    let pairs = [
        ("deflate 1", kept(Codec::Deflate, effort(1))),
        ("deflate 1, miniz_oxide", miniz(1)),
        ("deflate 6", kept(Codec::Deflate, effort(6))),
        ("deflate 6, miniz_oxide", miniz(6)),
        ("deflate 9", kept(Codec::Deflate, effort(9))),
        ("deflate 9, miniz_oxide", miniz(9)),
        ("zlib 6", kept(Codec::Zlib, effort(6))),
        ("gzip 6", kept(Codec::Gzip, effort(6))),
        ("LZ4", kept(Codec::Lz4, none)),
        ("Zstandard", kept(Codec::Zstd, none)),
    ];
    for (name, (encoder, decoder)) in pairs {
        let mut packed = Vec::new();
        encoder(data, &mut packed);
        let encoding = time(timer, data.len(), &[(name, encoder)], data)[0];
        let decoding = time(timer, data.len(), &[(name, decoder)], &packed)[0];
        println!(
            "| {name} | {} | {encoding:.3} | {decoding:.3} |",
            packed.len()
        );
    }
}

fn main() {
    let timer = Timer::from_args();
    println!(
        "Samples of {} ms, the fastest of {}.",
        timer.sample.as_millis(),
        timer.samples
    );
    let none = Settings::default();
    let simd = &Simd::standard(PAD);
    let base64: Vec<(&str, Work<'_>)> = vec![
        ("kept, by `trame_codec`", encoder(Codec::Base64, none)),
        (
            "base64, `Simd`",
            Box::new(|input, out| {
                out.resize(input.len().div_ceil(3) * 4, 0);
                simd.encode_slice(input, out).unwrap();
            }),
        ),
        (
            "trame's own",
            appends(|input, out| own::base64_encode(input, false, out)),
        ),
        (
            "base64, `GeneralPurpose`",
            Box::new(|input, out| {
                out.resize(input.len().div_ceil(3) * 4, 0);
                STANDARD.encode_slice(input, out).unwrap();
            }),
        ),
        (
            "base64-simd",
            appends(|input, out| SIMD.encode_append(input, out)),
        ),
    ];
    text_table(&timer, "base64, encode", &base64, <[u8]>::to_vec);
    let lines = Settings {
        line_width: Some(76),
        ..none
    };
    text_table(
        &timer,
        "base64 in lines of 76, encode",
        &[("kept", encoder(Codec::Base64, lines))],
        <[u8]>::to_vec,
    );
    let base64: Vec<(&str, Work<'_>)> = vec![
        ("kept, by `trame_codec`", decoder(Codec::Base64)),
        (
            "base64, `Simd`",
            Box::new(|input, out| {
                out.resize(input.len() / 4 * 3, 0);
                let size = simd.decode_slice(input, out).unwrap();
                out.truncate(size);
            }),
        ),
        (
            "trame's own",
            appends(|input, out| own::base64_decode(input, false, out).unwrap()),
        ),
        (
            "base64, `GeneralPurpose`",
            appends(|input, out| STANDARD.decode_vec(input, out).unwrap()),
        ),
        (
            "base64-simd",
            appends(|input, out| SIMD.decode_append(input, out).unwrap()),
        ),
    ];
    let encoded = |codec, settings: Settings<'static>| {
        move |data: &[u8]| {
            let mut text = Vec::new();
            encode(codec, data, &settings, &mut text).unwrap();
            text
        }
    };
    text_table(
        &timer,
        "base64, decode",
        &base64,
        encoded(Codec::Base64, none),
    );
    text_table(
        &timer,
        "base64 in lines of 76, decode",
        &[("kept", decoder(Codec::Base64))],
        encoded(Codec::Base64, lines),
    );
    let hex: Vec<(&str, Work<'_>)> = vec![
        ("kept, by `trame_codec`", encoder(Codec::Hex, none)),
        (
            "faster-hex",
            Box::new(|input, out| {
                out.resize(2 * input.len(), 0);
                faster_hex::hex_encode(input, out).unwrap();
            }),
        ),
        (
            "trame's own",
            appends(|input, out| own::hex_encode(input, false, out)),
        ),
        (
            "hex-simd",
            appends(|input, out| hex_simd::encode_append(input, out, Lower)),
        ),
    ];
    text_table(&timer, "hex, encode", &hex, <[u8]>::to_vec);
    let hex: Vec<(&str, Work<'_>)> = vec![
        ("kept, by `trame_codec`", decoder(Codec::Hex)),
        (
            "faster-hex",
            Box::new(|input, out| {
                out.resize(input.len() / 2, 0);
                faster_hex::hex_decode(input, out).unwrap();
            }),
        ),
        (
            "trame's own",
            appends(|input, out| own::hex_decode(input, out).unwrap()),
        ),
        (
            "hex-simd",
            appends(|input, out| hex_simd::decode_append(input, out).unwrap()),
        ),
    ];
    text_table(&timer, "hex, decode", &hex, encoded(Codec::Hex, none));

    let size = if timer.quick { 4 << 10 } else { 1 << 20 };
    let mut text = Vec::new();
    sources(&Path::new(env!("CARGO_MANIFEST_DIR")).join(".."), &mut text);
    text.truncate(size);
    compressed_table(&timer, "compressed text", &text);
    let mut code = std::fs::read(std::env::current_exe().unwrap()).unwrap();
    code.truncate(size);
    compressed_table(&timer, "compressed machine code", &code);
}
