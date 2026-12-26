//! `trame-lab`: the instrument of the research, for the notebooks of
//! `research/`.
//!
//! ```sh
//! trame-lab spans [-I DIR]... DESCRIPTION FILE...
//! trame-lab follows [-I DIR]... [--most COUNT] DESCRIPTION FILE...
//! ```
//!
//! `spans` writes one record for each file, one after the other, to the
//! standard output: a line of JSON, the fields that the description finds
//! in the file, and the bytes that were decoded ([`trame_lab`]). An import
//! whose path starts with `/` is looked for in each DIR, and where none is
//! given, beside the description. A description that is at the path of a
//! format in a DIR is read with what trame knows of that format.
//!
//! `follows` writes one line of JSON for each file: the classes of its
//! values that can be left out, since the writer works them out again
//! ([`trame_lab::follows`]). It makes the file once for each class, COUNT
//! classes at most, 1000 where none is given.

#![forbid(unsafe_code)]

use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use trame_cli::{Engine, Parser};

const USAGE: &str = "usage: trame-lab spans [-I DIR]... DESCRIPTION FILE...
       trame-lab follows [-I DIR]... [--most COUNT] DESCRIPTION FILE...";

/// What a command writes for one file.
type Written<'a> = &'a dyn Fn(&Parser, &str, &[u8]) -> Vec<u8>;

fn each(
    dirs: &[PathBuf],
    description: &Path,
    files: &[String],
    written: Written,
) -> Result<(), String> {
    let beside = [description.parent().unwrap_or(Path::new(".")).to_path_buf()];
    let dirs = if dirs.is_empty() { &beside } else { dirs };
    let parser = Parser::load_format(description, dirs, Engine::Tiered)
        .map_err(|error| format!("{}: {error}", description.display()))?;
    let mut out = io::stdout().lock();
    for file in files {
        let input = std::fs::read(file).map_err(|error| format!("{file}: {error}"))?;
        let record = written(&parser, file, &input);
        out.write_all(&record).map_err(|error| error.to_string())?;
    }
    out.flush().map_err(|error| error.to_string())
}

fn usage() -> ExitCode {
    eprintln!("{USAGE}");
    ExitCode::from(2)
}

fn main() -> ExitCode {
    let mut args = std::env::args().skip(1);
    let command = args.next().unwrap_or_default();
    if !["spans", "follows"].contains(&command.as_str()) {
        return usage();
    }
    let (mut dirs, mut rest, mut most) = (Vec::new(), Vec::new(), 1000);
    while let Some(arg) = args.next() {
        let is_most = arg == "--most" && command == "follows";
        if !rest.is_empty() || !(arg == "-I" || is_most) {
            rest.push(arg);
            continue;
        }
        match (args.next(), is_most) {
            (Some(dir), false) => dirs.push(PathBuf::from(dir)),
            (Some(count), true) => match count.parse() {
                Ok(count) => most = count,
                Err(_) => return usage(),
            },
            (None, _) => return usage(),
        }
    }
    let Some((description, files)) = rest.split_first() else {
        return usage();
    };
    let spans: Written = &trame_lab::record;
    let follows: Written = &|parser, file, input| {
        let line = trame_lab::follows(parser, file, input, most);
        format!("{line}\n").into_bytes()
    };
    let written = if command == "spans" { spans } else { follows };
    match each(&dirs, Path::new(description), files, written) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("trame-lab: {error}");
            ExitCode::FAILURE
        }
    }
}
