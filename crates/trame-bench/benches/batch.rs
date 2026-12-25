//! Twenty files of one format, from their bytes in memory to their values,
//! next to parsers of the Rust world that give values too.
//!
//! ```sh
//! cargo bench -p trame-bench --bench batch
//! ```
//!
//! What is timed is the whole of a batch, each value told and read
//! ([`Told::each`]), or kept in memory where a line says so: a line that says "from the
//! description" makes the parser too, checked, lowered and compiled, as a
//! command that starts does. The others are given a parser that is made, as
//! a process that reads one batch after the other. Each is timed on one
//! thread, then on one for each core; the other parsers are shared out by
//! the same code ([`trame_cli::batch`]).
//!
//! The files are made from fixed seeds. `TRAME_BENCH_MS`,
//! `TRAME_BENCH_SAMPLES` and `TRAME_BENCH_ONLY` mean what they do for the
//! bench `values`.
//!
//! [`Told::each`]: trame_cli::Told::each

use std::hint::black_box;
use std::io::Cursor;
use std::num::NonZero;
use std::ops::ControlFlow;

use img_parts::Bytes;
use trame_cli::{Engine, Parser, batch};

mod batches;
#[allow(dead_code)]
mod formats;
#[path = "../../trame-jit/benches/inputs/mod.rs"]
mod inputs;
#[path = "../../trame-jit/benches/table/mod.rs"]
mod table;
#[allow(dead_code)]
#[path = "../../trame-jit/benches/timer/mod.rs"]
mod timer;
use batches::Batch;
use formats::told;
use table::Table;
use timer::Timer;

/// Does this for each file, on so many threads.
fn each<T: Send>(files: &[Vec<u8>], threads: NonZero<usize>, read: impl Fn(&[u8]) -> T + Sync) {
    batch::in_order(
        files.len(),
        threads,
        |at| read(&files[at]),
        |_, done| {
            black_box(done);
            ControlFlow::Continue(())
        },
    );
}

/// How many values a file holds, once they are all in memory.
fn values(parser: &Parser, file: &[u8]) -> usize {
    let fields = parser.fields(file).unwrap().expect("a match");
    parser.values(file, &fields).unwrap().contents.len()
}

/// The parser that files of this format are timed next to.
fn other(title: &str) -> (&'static str, &'static str, fn(&[u8])) {
    match title {
        "MP3" => (
            "symphonia, `MpaReader`",
            "each frame with its bytes, a copy; the header of the first",
            |file| {
                use symphonia_core::formats::{FormatOptions, FormatReader};
                use symphonia_core::io::MediaSourceStream;
                let source = Box::new(Cursor::new(file.to_vec()));
                let source = MediaSourceStream::new(source, Default::default());
                let options = FormatOptions::default();
                let mut reader = symphonia_bundle_mp3::MpaReader::try_new(source, options).unwrap();
                while let Some(packet) = reader.next_packet().unwrap() {
                    black_box(packet);
                }
            },
        ),
        "JPEG" => (
            "img-parts, `Jpeg::from_bytes`",
            "each segment up to the scan with its marker and bytes; the scan as bytes",
            |file| {
                let file = Bytes::copy_from_slice(file);
                black_box(img_parts::jpeg::Jpeg::from_bytes(file).unwrap());
            },
        ),
        "Base64" => ("base64-simd, `decode_to_vec`", "the same bytes", |file| {
            black_box(base64_simd::STANDARD.decode_to_vec(file).unwrap());
        }),
        _ => (
            "apache-avro, `Reader`",
            "each record with its fields by name, by the schema of the header",
            |file| {
                for record in apache_avro::Reader::new(file).unwrap() {
                    black_box(record.unwrap());
                }
            },
        ),
    }
}

fn main() {
    let timer = Timer::from_args();
    let cores = batch::cores();
    println!("## A batch of files, to values\n");
    println!(
        "Samples of {} ms, the fastest of {}. {cores} cores.",
        timer.sample.as_millis(),
        timer.samples
    );
    for Batch { format, files } in &batches::all(timer.quick) {
        let parser = &format.parser(Engine::Compiled);
        let count: usize = files.iter().map(|file| values(parser, file)).sum();
        let bytes = files.iter().map(Vec::len).sum();
        let found = format!("{} files, {count} values", files.len());
        let mut table = Table::new(&timer, format.title, bytes, &found);
        let (name, gives, read) = other(format.title);
        for threads in [NonZero::<usize>::MIN, cores] {
            let on = |name: &str| match threads.get() {
                1 => format!("{name}, one thread"),
                many => format!("{name}, {many} threads"),
            };
            table.row(&on("**trame**"), format.gives, move || {
                each(files, threads, |file| told(parser, file));
            });
            table.row(&on("trame, from the description"), "the same", move || {
                let parser = &format.parser(Engine::Tiered);
                parser.expect(bytes as u64);
                each(files, threads, |file| told(parser, file));
            });
            table.row(&on("trame, kept"), "the same, all in memory", move || {
                each(files, threads, |file| values(parser, file));
            });
            table.row(&on(name), gives, move || each(files, threads, read));
        }
        table.print();
    }
}
