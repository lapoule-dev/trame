//! Makes a pack of formats: what `cargo xtask formats` runs.
//!
//! ```sh
//! cargo run --release -p trame-cli --example formats -- FILE [DIRECTORY SOURCE]...
//! ```
//!
//! `SOURCE` is what stands before the path of a description to say where it
//! is, and may be empty. What is left out is told on standard error, with
//! why.

use std::path::PathBuf;
use std::process::ExitCode;

use trame_cli::formats::Formats;
use trame_cli::formats::make::{Directory, make};

fn main() -> ExitCode {
    match run(std::env::args().skip(1).collect()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(why) => {
            eprintln!("{why}");
            ExitCode::FAILURE
        }
    }
}

fn run(args: Vec<String>) -> Result<(), String> {
    let [file, from @ ..] = &args[..] else {
        return Err("usage: formats FILE [DIRECTORY SOURCE]...".into());
    };
    let from = from.chunks(2).map(|of| Directory {
        path: PathBuf::from(&of[0]),
        source: of.get(1).cloned().unwrap_or_default(),
    });
    let made = make(&from.collect::<Vec<_>>())?;
    for (name, why) in &made.left_out {
        eprintln!("left out: {name}: {}", why.replace('\n', " "));
    }
    std::fs::write(file, &made.bytes).map_err(|error| format!("{file}: {error}"))?;
    let bytes = made.bytes.len();
    let formats = Formats::of(made.bytes.leak()).map_err(|error| error.to_string())?;
    let (count, left) = (formats.list().len(), made.left_out.len());
    println!("{file}: {count} formats, {bytes} bytes; {left} left out");
    Ok(())
}
