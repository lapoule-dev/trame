//! What the README says that the command prints is what it prints.

use std::fs;
use std::path::Path;

use trame_cli::Engine;
use trame_cli::formats::Formats;
use trame_cli::formats::make::make;
use trame_testing::command::run;

const COMMAND: &str = env!("CARGO_BIN_EXE_trame");

/// The commands `trame parse --format` of the README, with the JSON that
/// follows each, on one line as the command gives it.
fn examples(text: &str) -> Vec<(Vec<&str>, String)> {
    let mut found = Vec::new();
    for part in text.split("```sh\ntrame parse --format ").skip(1) {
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
