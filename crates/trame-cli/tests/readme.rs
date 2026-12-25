//! What the README says that the command prints is what it prints.

use std::fs;
use std::path::Path;

use trame_cli::Engine;
use trame_cli::formats::Formats;
use trame_cli::formats::make::make;
use trame_testing::command::{run, run_bytes};

const COMMAND: &str = env!("CARGO_BIN_EXE_trame");

/// The commands `trame parse --format` of the README that stand alone, with
/// the JSON that follows each, on one line as the command gives it.
fn examples(text: &str) -> Vec<(Vec<&str>, String)> {
    let mut found = Vec::new();
    for part in text.split("```sh\ntrame parse --format ").skip(1) {
        // What it prints goes to another command.
        if part.lines().next().unwrap().ends_with('|') {
            continue;
        }
        let (args, rest) = part.split_once("\n```\n\n```json\n").unwrap();
        let (json, _) = rest.split_once("\n```\n").unwrap();
        let json = json.lines().map(str::trim_start).collect();
        found.push((args.split(' ').collect(), json));
    }
    found
}

#[test]
fn the_readme_shows_what_is_printed() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let text = fs::read_to_string(root.join("README.md")).unwrap();
    let syntaxes = Formats::of(make(&[]).unwrap().bytes.leak()).unwrap();
    let (mut parquet, mut others) = (0, 0);
    for (args, json) in examples(&text) {
        let (format, given) = args.split_first().unwrap();
        if let Ok(parser) = syntaxes.parser(format, Engine::Compiled) {
            let data = parser.data(&fs::read(root.join(given[0])).unwrap());
            assert_eq!(data.unwrap().unwrap().json, json, "{format}");
            others += 1;
            continue;
        }
        // The tests carry no pack: a format is read from its description,
        // where the submodule that has it is there.
        let description = format!("kaitai/formats/{format}.ksy");
        let how = match *format {
            "parquet" => vec!["--format", "parquet"],
            _ if !root.join(&description).is_file() => continue,
            _ => vec!["--root", "kaitai/formats", &description],
        };
        parquet += usize::from(*format == "parquet");
        let args = [&["parse"], &how[..], given].concat();
        let printed = run(COMMAND, &root, &args);
        assert_eq!(printed, (Some(0), json + "\n", String::new()), "{args:?}");
    }
    assert_eq!((parquet, others), (2, 1));
}

/// The command that writes a file, and what it says of one that it refuses.
#[test]
fn the_readme_shows_what_a_file_that_is_written_changes() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    if !root.join("kaitai/formats/media/wav.ksy").is_file() {
        return;
    }
    let text = fs::read_to_string(root.join("README.md")).unwrap();
    let (_, part) = text
        .split_once("```sh\ntrame write --format media/wav ")
        .unwrap();
    let mut blocks = part.split("```").step_by(2);
    let given = blocks.next().unwrap().replace("\\\n", "");
    let (given, _) = given.split_once(" >").unwrap();
    let write = |given: &str| {
        let how = "write --root kaitai/formats kaitai/formats/media/wav.ksy ";
        let all = format!("{how}{given}");
        let args: Vec<&str> = all.split_whitespace().collect();
        run_bytes(COMMAND, &root, &args)
    };
    let (code, bytes, told) = write(given);
    assert_eq!((code, bytes.len()), (Some(0), 56));
    let mut shown = part.split("```\n\n```\n").skip(1);
    assert_eq!(shown.next().unwrap().split("```").next().unwrap(), told);
    let refused = part.split("told:\n\n```\n").nth(1).unwrap();
    let (code, bytes, told) = write("--set chunk.len=45 crates/trame-cli/tests/data/tone.wav");
    assert_eq!((code, bytes.len()), (Some(1), 0));
    assert_eq!(refused.split("```").next().unwrap(), told);
}
