//! `trame-lab`: the instrument of the research, for the notebooks of
//! `research/`.
//!
//! ```sh
//! trame-lab spans [-I DIR]... DESCRIPTION FILE...
//! ```
//!
//! `spans` writes one record for each file, one after the other, to the
//! standard output: a line of JSON, the fields that the description finds
//! in the file, and the bytes that were decoded ([`trame_lab`]). An import
//! whose path starts with `/` is looked for in each DIR, and where none is
//! given, beside the description. A description that is at the path of a
//! format in a DIR is read with what trame knows of that format.

#![forbid(unsafe_code)]

use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use trame_cli::{Engine, Parser};

const USAGE: &str = "usage: trame-lab spans [-I DIR]... DESCRIPTION FILE...";

fn spans(dirs: &[PathBuf], description: &Path, files: &[String]) -> Result<(), String> {
    let beside = [description.parent().unwrap_or(Path::new(".")).to_path_buf()];
    let dirs = if dirs.is_empty() { &beside } else { dirs };
    let parser = Parser::load_format(description, dirs, Engine::Tiered)
        .map_err(|error| format!("{}: {error}", description.display()))?;
    let mut out = io::stdout().lock();
    for file in files {
        let input = std::fs::read(file).map_err(|error| format!("{file}: {error}"))?;
        let record = trame_lab::record(&parser, file, &input);
        out.write_all(&record).map_err(|error| error.to_string())?;
    }
    out.flush().map_err(|error| error.to_string())
}

fn main() -> ExitCode {
    let mut args = std::env::args().skip(1);
    if args.next().as_deref() != Some("spans") {
        eprintln!("{USAGE}");
        return ExitCode::from(2);
    }
    let (mut dirs, mut rest) = (Vec::new(), Vec::new());
    while let Some(arg) = args.next() {
        match (arg.as_str(), rest.is_empty()) {
            ("-I", true) => match args.next() {
                Some(dir) => dirs.push(PathBuf::from(dir)),
                None => {
                    eprintln!("{USAGE}");
                    return ExitCode::from(2);
                }
            },
            _ => rest.push(arg),
        }
    }
    let Some((description, files)) = rest.split_first() else {
        eprintln!("{USAGE}");
        return ExitCode::from(2);
    };
    match spans(&dirs, Path::new(description), files) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("trame-lab: {error}");
            ExitCode::FAILURE
        }
    }
}
