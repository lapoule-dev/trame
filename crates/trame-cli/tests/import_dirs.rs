//! The option of the `trame` command that says where an import that starts
//! with `/` is looked for: `-I DIR`, once for each directory. Every
//! description and every file here is written for this test.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use trame_cli::{Engine, Error, Parser};

const TRAME: &str = env!("CARGO_BIN_EXE_trame");

/// Imports a description that its own directory does not have.
const FIRST: &str = "\
meta:
  id: first
  imports:
    - /common/byte
seq:
  - id: one
    type: byte
";

/// The description that is imported, reading its byte as this type.
fn byte(ty: &str) -> String {
    format!("meta:\n  id: byte\nseq:\n  - id: value\n    type: {ty}\n")
}

/// What the file holds when its byte is read without a sign, and with one.
const UNSIGNED: &str = "{\"one\":{\"value\":255}}\n";
const SIGNED: &str = "{\"one\":{\"value\":-1}}\n";

/// A directory of its own for a test: `formats` asks for a description
/// that `unsigned` and `signed` both have, and `empty` does not; `own` has
/// the same description as `formats`, and what it asks for.
fn directory(test: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("trame-cli-dirs-{}-{test}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    let (unsigned, signed, bits) = (byte("u1"), byte("s1"), byte("b8"));
    let files: [(&str, &[u8]); 8] = [
        ("formats/first.ksy", FIRST.as_bytes()),
        ("unsigned/common/byte.ksy", unsigned.as_bytes()),
        ("signed/common/byte.ksy", signed.as_bytes()),
        ("empty/unrelated.ksy", bits.as_bytes()),
        ("own/first.ksy", FIRST.as_bytes()),
        ("own/common/byte.ksy", unsigned.as_bytes()),
        ("file.bin", &[0xff]),
        ("not-a-directory", &[]),
    ];
    for (name, content) in files {
        let path = dir.join(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, content).unwrap();
    }
    dir
}

/// The exit code, standard output and standard error of a run in `dir`.
fn run(dir: &Path, args: &[&str]) -> (Option<i32>, String, String) {
    let output = Command::new(TRAME)
        .args(args)
        .current_dir(dir)
        .output()
        .unwrap();
    let text = |bytes: Vec<u8>| String::from_utf8(bytes).unwrap();
    (
        output.status.code(),
        text(output.stdout),
        text(output.stderr),
    )
}

/// What a run prints when all went well.
fn printed(dir: &Path, args: &[&str]) -> String {
    let (code, out, err) = run(dir, args);
    assert_eq!((code, err.as_str()), (Some(0), ""), "{args:?}");
    out
}

#[test]
fn an_import_is_found_in_a_directory_of_the_option() {
    let dir = directory("found");
    let rest = ["formats/first.ksy", "file.bin"];
    // Without the option, as before: only where the description is.
    let (code, out, err) = run(&dir, &["parse", rest[0], rest[1]]);
    assert_eq!((code, out.as_str()), (Some(2), ""));
    let canonical = fs::canonicalize(dir.join("formats/first.ksy")).unwrap();
    let expected = format!(
        "trame: {}: line 0: import/not found: /common/byte\n",
        canonical.display()
    );
    assert_eq!(err, expected);

    // With it, before or after the other arguments.
    for args in [
        ["parse", "-I", "signed", rest[0], rest[1]],
        ["parse", rest[0], "-I", "signed", rest[1]],
        ["parse", rest[0], rest[1], "-I", "signed"],
    ] {
        assert_eq!(printed(&dir, &args), SIGNED, "{args:?}");
    }
    let args = ["parse", "-I", "unsigned", rest[0], rest[1]];
    assert_eq!(printed(&dir, &args), UNSIGNED);
    // `check` takes it as `parse` does.
    let args = ["check", "-I", "signed", rest[0], rest[1]];
    assert_eq!(printed(&dir, &args), "file.bin: ok, 1 of 1 bytes\n");
    let (code, out, _) = run(&dir, &["check", rest[0], rest[1]]);
    assert_eq!((code, out.as_str()), (Some(2), ""));
    // With every engine.
    for engine in ["tiered", "compiled", "reference"] {
        let args = [
            "parse", "--engine", engine, "-I", "signed", rest[0], rest[1],
        ];
        assert_eq!(printed(&dir, &args), SIGNED, "{engine}");
    }
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn the_first_directory_given_that_has_the_import_gives_it() {
    let dir = directory("order");
    let parse = |options: &[&str], description: &str| {
        let mut args = vec!["parse"];
        args.extend(options);
        args.extend([description, "file.bin"]);
        printed(&dir, &args)
    };
    let first = "formats/first.ksy";
    assert_eq!(parse(&["-I", "signed", "-I", "unsigned"], first), SIGNED);
    assert_eq!(parse(&["-I", "unsigned", "-I", "signed"], first), UNSIGNED);
    // One that does not have it is passed over.
    assert_eq!(parse(&["-I", "empty", "-I", "signed"], first), SIGNED);
    assert_eq!(
        parse(&["-I", "empty", "-I", "unsigned", "-I", "signed"], first),
        UNSIGNED
    );

    // The directories of the option come before the root, said or not.
    let own = "own/first.ksy";
    assert_eq!(parse(&[], own), UNSIGNED);
    assert_eq!(parse(&["-I", "empty"], own), UNSIGNED);
    assert_eq!(parse(&["-I", "signed"], own), SIGNED);
    assert_eq!(parse(&["--root", "own", "-I", "signed"], own), SIGNED);
    assert_eq!(parse(&["-I", "signed", "--root", "own"], own), SIGNED);
    // The root is looked in last, and is looked in.
    assert_eq!(parse(&["--root", "signed", "-I", "empty"], first), SIGNED);
    assert_eq!(
        parse(&["--root", "signed", "-I", "unsigned"], first),
        UNSIGNED
    );
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn what_is_found_nowhere_is_named_and_nothing_is_run() {
    let dir = directory("nowhere");
    let canonical = fs::canonicalize(dir.join("formats/first.ksy")).unwrap();
    let not_found = format!(
        "trame: {}: line 0: import/not found: /common/byte\n",
        canonical.display()
    );
    for command in ["parse", "check"] {
        let args = [command, "-I", "empty", "formats/first.ksy", "file.bin"];
        let (code, out, err) = run(&dir, &args);
        assert_eq!((code, out.as_str()), (Some(2), ""), "{command}");
        assert_eq!(err, not_found, "{command}");

        // A directory of the option that is not one is named.
        for absent in ["absent", "not-a-directory/below"] {
            let args = [
                command,
                "-I",
                absent,
                "-I",
                "signed",
                "formats/first.ksy",
                "file.bin",
            ];
            let (code, out, err) = run(&dir, &args);
            assert_eq!((code, out.as_str()), (Some(2), ""), "{command}");
            let start = format!("trame: {absent}: line 0: file/not readable: ");
            assert!(err.starts_with(&start), "{command}: {err}");
        }
    }
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn the_option_without_its_directory_makes_no_command() {
    let dir = directory("usage");
    for args in [
        vec!["parse", "formats/first.ksy", "file.bin", "-I"],
        vec![
            "check",
            "-I",
            "signed",
            "formats/first.ksy",
            "file.bin",
            "-I",
        ],
    ] {
        let (code, out, err) = run(&dir, &args);
        assert_eq!((code, out.as_str()), (Some(2), ""), "{args:?}");
        let start = "trame: -I: no directory\n\nusage: trame parse [--engine NAME] [-I DIR]... ";
        assert!(err.starts_with(start), "{args:?}: {err}");
        assert!(err.contains("\n-I DIR "), "{err}");
    }
    // What follows the option is its directory, whatever it looks like:
    // the description is then the file, and no file is left.
    let args = ["parse", "-I", "formats/first.ksy", "file.bin"];
    let (code, out, err) = run(&dir, &args);
    assert_eq!((code, out.as_str()), (Some(2), ""));
    assert!(err.starts_with("trame: no file\n\nusage: "), "{err}");
    // Another spelling is no option.
    for other in ["-Isigned", "-i", "--import-path"] {
        let args = ["parse", other, "signed", "formats/first.ksy", "file.bin"];
        let (code, out, err) = run(&dir, &args);
        assert_eq!((code, out.as_str()), (Some(2), ""), "{other}");
        let start = format!("trame: unknown option: {other}\n\nusage: ");
        assert!(err.starts_with(&start), "{other}: {err}");
    }
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn a_parser_is_loaded_with_the_directories_of_its_imports() {
    let dir = directory("library");
    let first = dir.join("formats/first.ksy");
    let at = |name: &str| dir.join(name);
    let data = |dirs: &[PathBuf]| {
        let parser = Parser::load_from(&first, dirs, Engine::Reference);
        let parser = parser.unwrap_or_else(|error| panic!("{error}"));
        let (_, data) = parser.parse(&[0xff]).unwrap().unwrap();
        format!("{data}\n")
    };
    assert_eq!(data(&[at("formats"), at("signed"), at("unsigned")]), SIGNED);
    assert_eq!(
        data(&[at("unsigned"), at("signed"), at("formats")]),
        UNSIGNED
    );
    // One directory is what `load` takes.
    let loaded = |root: &str| Parser::load(&first, &at(root), Engine::Reference);
    assert!(matches!(loaded("formats"), Err(Error::Load(_))));
    for (root, expected) in [("signed", SIGNED), ("unsigned", UNSIGNED)] {
        let parser = loaded(root).unwrap_or_else(|error| panic!("{root}: {error}"));
        let (_, data) = parser.parse(&[0xff]).unwrap().unwrap();
        assert_eq!(format!("{data}\n"), expected, "{root}");
    }
    let both = [at("formats"), at("empty")];
    let found = Parser::load_from(&first, &both, Engine::Reference);
    let Err(Error::Load(error)) = found else {
        panic!("found in a directory that does not have it");
    };
    assert_eq!(error.error.construct, "import/not found");
    assert_eq!(error.error.msg, "/common/byte");
    fs::remove_dir_all(dir).unwrap();
}
