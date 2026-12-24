//! `corpus read` on text: a type that the model knows as text is read with
//! the structure the model holds for it, by both engines, and stands in the
//! report as the others do. A type that neither a description nor the model
//! knows has no description.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use trame_bench::manifest::{self, Entry, HEADER};
use trame_bench::read::{self, Data, Left, NotRun, Outcome, Parsers, Row};
use trame_core::hash::Hash;
use trame_core::model::known;
use trame_core::plan;

const JSON: &[u8] = b" {\"a\": [1, true, \"x\"], \"b\": {}} \n";
const YAML: &[u8] = b"# c\na: 1\nb:\n  - x\n  - y: 2 # z\n";
const PLAIN: &[u8] = b"one\r\n\ntwo\tthree\nlast";

/// A manifest, the store that holds its files, and a directory of
/// descriptions, empty unless a test writes one.
struct Fixture {
    manifest: PathBuf,
    store: PathBuf,
    descriptions: PathBuf,
}

/// These files, each with its type and its path.
fn fixture(name: &str, files: &[(&str, &str, &[u8])]) -> Fixture {
    let directory = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("text-{name}"));
    let _ = fs::remove_dir_all(&directory);
    let fixture = Fixture {
        manifest: directory.join("manifest.tsv"),
        store: directory.join("store"),
        descriptions: directory.join("descriptions"),
    };
    fs::create_dir_all(&fixture.descriptions).unwrap();
    let mut text = format!("{HEADER}\n");
    let commit = "0".repeat(40);
    for (kind, path, content) in files {
        let (hash, size) = (Hash::of(content), content.len());
        text += &format!("{kind}\tnowhere\t{commit}\t{path}\tunstated\t{size}\t{hash}\n");
        let directory = fixture.store.join(kind);
        fs::create_dir_all(&directory).unwrap();
        fs::write(directory.join(hash.to_string()), content).unwrap();
    }
    fs::write(&fixture.manifest, text).unwrap();
    fixture
}

struct Run {
    code: Option<i32>,
    out: String,
    err: String,
}

impl Fixture {
    /// What the command gives.
    fn read(&self) -> Run {
        let mut corpus = Command::new(env!("CARGO_BIN_EXE_corpus"));
        corpus.arg("read").arg(&self.manifest);
        let output = corpus.arg(&self.store).arg(&self.descriptions).output();
        let output = output.unwrap();
        Run {
            code: output.status.code(),
            out: String::from_utf8(output.stdout).unwrap(),
            err: String::from_utf8(output.stderr).unwrap(),
        }
    }

    /// What reading gives, a row for each file.
    fn rows(&self) -> Vec<Row> {
        let entries = manifest::parse(&fs::read(&self.manifest).unwrap()).unwrap();
        read::read(&entries, &self.store, &self.descriptions, &mut |_| {})
    }
}

fn has_line(report: &str, line: &str) {
    assert!(
        report.lines().any(|one| one == line),
        "missing {line:?} in:\n{report}"
    );
}

/// The line of the report that starts so.
fn line<'a>(report: &'a str, start: &str) -> &'a str {
    let found = report.lines().find(|one| one.starts_with(start));
    found.unwrap_or_else(|| panic!("no line starts with {start:?} in:\n{report}"))
}

const NAMED: &str = "- Types with no description, read with a structure of the model: ";

#[test]
fn text_that_the_model_knows_is_read_by_both_engines_without_a_description() {
    let files: [(&str, &str, &[u8]); 8] = [
        ("text/json", "a.json", JSON),
        ("text/json", "comma.json", b"[1,]"),
        ("text/json", "two.json", b"{\"a\":1}\n{\"a\":2}\n"),
        ("text/yaml", "a.yaml", YAML),
        ("text/yaml", "flow.yaml", b"a: [1, 2]\n"),
        ("text/plain", "a.txt", PLAIN),
        ("text/plain", "caf\u{e9}.txt", "caf\u{e9}\n".as_bytes()),
        ("text/plain", "empty.txt", b""),
    ];
    let ran = fixture("known", &files).read();
    // A file that is not what the structure says is read all the same.
    assert_eq!((ran.code, &*ran.err), (Some(0), ""), "{}", ran.out);
    let start = format!(
        "# The corpus read by both engines\n\n- Manifest: `manifest.tsv`\n\
         {NAMED}`text/json` (`json`), `text/yaml` (`yaml`), `text/plain` (`lines`)\n\
         - Files named: 8\n- Types: 3\n"
    );
    assert!(ran.out.starts_with(&start), "{}", ran.out);
    // What is given to a field is what is worth something: in the first file
    // two keys, a number, a literal, a string without its quotes, and an
    // object that holds nothing.
    for line in [
        "| Read whole | 4 | 4 |",
        "| Read in part | 0 | 0 |",
        "| Does not match | 4 | 4 |",
        "| Gave up | 0 | 0 |",
        "| Not run: description missing or unreadable | 0 | 0 |",
        "- Engines agree: 8 of 8 files both ran on",
        "- Read whole by both: 4 with no instance left out, 0 with instances left out",
        "- Data: 4 same, 0 differ, 0 not written, 0 over 1 MiB",
        "- Explained whole: 1 of 4 files that match and are at most 1 MiB",
        "- Bytes given to a field, in those files: 32 of 84",
        "| `text/json` | 3 | 1 | 0 | 2 | 0 | 0 | 0 | 0 | 10 of 33 |",
        "| `text/yaml` | 2 | 1 | 0 | 1 | 0 | 0 | 0 | 0 | 6 of 31 |",
        "| `text/plain` | 3 | 2 | 0 | 1 | 0 | 0 | 0 | 1 | 16 of 20 |",
        "| `text/json` | `a.json` | 33 | whole | whole | yes | same | 10 |",
        "| `text/json` | `comma.json` | 4 | no match | no match | yes | - | - |",
        "| `text/json` | `two.json` | 16 | no match | no match | yes | - | - |",
        "| `text/yaml` | `a.yaml` | 31 | whole | whole | yes | same | 6 |",
        "| `text/yaml` | `flow.yaml` | 10 | no match | no match | yes | - | - |",
        "| `text/plain` | `a.txt` | 20 | whole | whole | yes | same | 16 |",
        "| `text/plain` | `caf\u{e9}.txt` | 6 | no match | no match | yes | - | - |",
        "| `text/plain` | `empty.txt` | 0 | whole | whole | yes | same | 0 |",
    ] {
        has_line(&ran.out, line);
    }
    // Where each file that is not the text stops being it.
    for (file, at) in [
        (
            "`text/json` | `comma.json`",
            "at byte 3, in list, after list/0: the byte 5d is not one of [22 ",
        ),
        ("`text/json` | `two.json`", "at byte 8, after map: "),
        (
            "`text/yaml` | `flow.yaml`",
            "at byte 3, in map, after map/key 0: ",
        ),
        ("`text/plain` | `caf\u{e9}.txt`", "at byte 3, in lines/0, "),
    ] {
        let start = format!("| {file} | {at}");
        let stopped = ran.out.lines().filter(|one| one.starts_with(&start));
        assert_eq!(stopped.count(), 1, "{start}\n{}", ran.out);
    }
}

#[test]
fn a_string_with_escapes_is_given_all_its_bytes() {
    // Two letters, an escape of two bytes and one of six: one string.
    let files: [(&str, &str, &[u8]); 1] = [("text/json", "a", br#"["ab\n\u00e9", 7]"#)];
    let rows = fixture("escapes", &files).rows();
    assert_eq!((&rows[0].data, rows[0].given), (&Data::Same, Some(11)));
}

#[test]
fn text_that_the_model_does_not_know_has_no_description() {
    let files: [(&str, &str, &[u8]); 6] = [
        ("text/csv", "a.csv", b"a,b\n1,2\n"),
        ("text/c", "a.c", b"int main(void) { return 0; }\n"),
        ("text/base64", "a.base64", b"YWJj\n"),
        ("text/plain", "a.txt", PLAIN),
        ("text/jsonl", "a.jsonl", b"1\n2\n"),
        ("json", "a", b"1"),
    ];
    let ran = fixture("unknown", &files).read();
    assert_eq!(ran.code, Some(1), "{}", ran.err);
    // The types the model reads are named, and no other.
    assert_eq!(
        line(&ran.out, NAMED),
        format!("{NAMED}`text/plain` (`lines`)")
    );
    has_line(
        &ran.out,
        "| Not run: description missing or unreadable | 5 | 5 |",
    );
    has_line(&ran.out, "- Engines agree: 1 of 1 files both ran on");
    let missing = "not run: description missing";
    for (kind, path, size) in [
        ("text/csv", "a.csv", 8),
        ("text/c", "a.c", 29),
        ("text/base64", "a.base64", 5),
        ("text/jsonl", "a.jsonl", 4),
        ("json", "a", 1),
    ] {
        has_line(
            &ran.out,
            &format!("| `{kind}` | `{path}` | {size} | {missing} | {missing} | - | - | - |"),
        );
        has_line(
            &ran.out,
            &format!("| `{kind}` | 1 | 0 | 0 | 0 | 1 | 0 | - | - | - |"),
        );
        has_line(&ran.err, &format!("corpus: {kind}: description missing"));
    }
    assert_eq!(ran.err.lines().count(), 5, "{}", ran.err);
}

#[test]
fn a_description_of_a_type_comes_before_the_structure_of_the_model() {
    // Not JSON: what the description of the directory says it is.
    let files: [(&str, &str, &[u8]); 2] = [
        ("text/json", "mine", b"A\x01"),
        ("text/plain", "a.txt", PLAIN),
    ];
    let fixture = fixture("described", &files);
    let mine =
        "meta:\n  id: mine\nseq:\n  - id: magic\n    contents: [0x41]\n  - id: n\n    type: u1\n";
    fs::create_dir_all(fixture.descriptions.join("text")).unwrap();
    fs::write(fixture.descriptions.join("text/json"), mine).unwrap();
    let ran = fixture.read();
    assert_eq!((ran.code, &*ran.err), (Some(0), ""), "{}", ran.out);
    has_line(
        &ran.out,
        "| `text/json` | `mine` | 2 | whole | whole | yes | same | 2 |",
    );
    assert_eq!(
        line(&ran.out, NAMED),
        format!("{NAMED}`text/plain` (`lines`)")
    );
    // With a description for each, the model reads none, and none is named.
    fs::write(fixture.descriptions.join("text/plain"), mine).unwrap();
    let ran = fixture.read();
    assert_eq!(ran.code, Some(0), "{}", ran.err);
    assert!(!ran.out.contains("structure of the model: "), "{}", ran.out);
    has_line(
        &ran.out,
        "| `text/plain` | `a.txt` | 20 | no match | no match | yes | - | - |",
    );
}

#[test]
fn the_structures_are_those_of_the_model_and_each_engine_reads_with_its_own() {
    let all = known::all();
    let nowhere = Path::new(env!("CARGO_TARGET_TMPDIR")).join("text-no-descriptions");
    for (kind, name, input, data) in [
        ("text/json", "json", &b"[-0.5e3, null]"[..], "[-500,null]"),
        (
            "text/yaml",
            "yaml",
            b"a:\n    b: 'c'\n",
            r#"{"a":{"b":"c"}}"#,
        ),
        (
            "text/plain",
            "lines",
            b"one\r\n\nlast",
            r#"{"lines":[{"line":"one"},{"line":""}],"line":"last"}"#,
        ),
    ] {
        let (named, library) = read::text(kind).expect(kind);
        assert_eq!(named, name);
        let held = all.iter().find(|(one, _)| *one == name).expect(name);
        assert_eq!(library, held.1, "{kind}");
        let parsers = Parsers::new(&nowhere, kind);
        let (reference, compiled) = (parsers.reference.unwrap(), parsers.compiled.unwrap());
        // The second answer of a row is that of compiled code.
        assert_eq!((reference.compiled(), compiled.compiled()), (false, true));
        for parser in [reference, compiled] {
            let read = parser.data(input).unwrap().expect(kind);
            assert_eq!((read.end, &*read.json), (input.len(), data), "{kind}");
        }
    }
    for kind in [
        "text/csv",
        "text/c",
        "text/base64",
        "text",
        "json",
        "text/json/",
    ] {
        assert!(read::text(kind).is_none(), "{kind}");
        let parsers = Parsers::new(&nowhere, kind);
        let missing = Some(NotRun::NoDescription);
        assert_eq!(parsers.reference.err(), missing, "{kind}");
        assert_eq!(parsers.compiled.err(), missing, "{kind}");
    }
}

#[test]
fn a_description_is_read_by_each_engine_with_its_own_parser_too() {
    let fixture = fixture("engines", &[]);
    let all = "meta:\n  id: all\nseq:\n  - id: all\n    size-eos: true\n";
    fs::write(fixture.descriptions.join("all.ksy"), all).unwrap();
    let parsers = Parsers::new(&fixture.descriptions, "all.ksy");
    let (reference, compiled) = (parsers.reference.unwrap(), parsers.compiled.unwrap());
    assert_eq!((reference.compiled(), compiled.compiled()), (false, true));
}

#[test]
fn text_nested_deeper_than_an_engine_goes_is_given_up_on_and_no_crash() {
    // An engine nests so many operations and no more (`plan::MAX_DEPTH`):
    // text that asks for more is an error of both, the same.
    let arrays = |deep: usize| [b"[".repeat(deep), b"]".repeat(deep)].concat();
    let items = |deep: usize| [b"- ".repeat(deep), b"a\n".to_vec()].concat();
    let (shallow, deep, long) = (arrays(20), arrays(5000), items(5000));
    let files: [(&str, &str, &[u8]); 3] = [
        ("text/json", "shallow", &shallow),
        ("text/json", "deep", &deep),
        ("text/yaml", "long", &long),
    ];
    let fixture = fixture("deep", &files);
    let rows = fixture.rows();
    let gave_up = Outcome::GaveUp(plan::Error::TooDeep.to_string());
    assert_eq!(rows[0].reference, Outcome::Whole);
    assert_eq!((&rows[0].data, rows[0].given), (&Data::Same, Some(2)));
    for row in &rows[1..] {
        assert_eq!((&row.reference, &row.compiled), (&gave_up, &gave_up));
        assert_eq!(row.agree(), Some(true));
        assert_eq!(
            (&row.data, &row.left_out),
            (&Data::NotAsked, &Left::NotTold)
        );
        assert!(!row.passed());
    }
    let ran = fixture.read();
    assert_eq!(ran.code, Some(1), "{}", ran.out);
    has_line(&ran.out, "| Gave up | 2 | 2 |");
    assert_eq!(ran.err.lines().count(), 2, "{}", ran.err);
}

/// The store of the corpus, when a test is told where it is and it holds
/// the text of the manifest of this repository.
fn corpus() -> Option<(Vec<Entry>, PathBuf)> {
    let Some(store) = std::env::var_os("TRAME_CORPUS_STORE").map(PathBuf::from) else {
        eprintln!("skipped: no store of the corpus (set TRAME_CORPUS_STORE to its directory)");
        return None;
    };
    let manifest = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../corpus/manifest.tsv");
    let entries = manifest::parse(&fs::read(manifest).unwrap()).unwrap();
    let text = |entry: &Entry| entry.kind.starts_with("text/");
    let entries: Vec<Entry> = entries.into_iter().filter(text).collect();
    if !store.join("text").is_dir() {
        eprintln!("skipped: {} holds no text", store.display());
        return None;
    }
    Some((entries, store))
}

#[test]
fn the_text_of_the_corpus_is_read_the_same_by_both_engines() {
    let Some((entries, store)) = corpus() else {
        return;
    };
    let nowhere = Path::new(env!("CARGO_TARGET_TMPDIR")).join("text-no-descriptions");
    let mut failed = Vec::new();
    let rows = read::read(&entries, &store, &nowhere, &mut |why| {
        failed.push(why.to_string())
    });
    let of = |path: &str| {
        let found = rows.iter().find(|row| row.path == path);
        found.unwrap_or_else(|| panic!("the manifest does not name {path}"))
    };
    // Read whole, and how many bytes are those of a field.
    for (path, given) in [
        ("json.json", 1),
        ("autotest/ogr/data/geojson/featurecollection_point.json", 84),
        ("tests/conformance/data/NoData/NoData-pad.json", 173),
        ("README.privsep", 8008),
        ("README.dns", 1568),
        (".github/workflows/ci.yml", 960),
    ] {
        let row = of(path);
        assert_eq!(
            (&row.reference, &row.compiled),
            (&Outcome::Whole, &Outcome::Whole),
            "{path}"
        );
        assert_eq!((&row.data, row.given), (&Data::Same, Some(given)), "{path}");
        assert_eq!(row.left_out, Left::Same(0), "{path}");
    }
    // Not the text they are named after: a comma before the end of an
    // array, two values in one file, and bytes that are not ASCII.
    for (path, at) in [
        ("autotest/ogr/data/geojson/stac_item.json", "at byte 146, "),
        (
            "src/cmd/internal/test2json/testdata/ascii.json",
            "at byte 19, ",
        ),
        ("images/README", "at byte 864, "),
        ("Lib/test/cjkencodings/gb18030-utf8.txt", "at byte 6, "),
    ] {
        let row = of(path);
        assert_eq!(
            (&row.reference, &row.compiled),
            (&Outcome::NoMatch, &Outcome::NoMatch),
            "{path}"
        );
        let why = row.why.as_deref().unwrap_or_default();
        assert!(why.starts_with(at), "{path}: {why}");
    }
    // Whatever the model comes to read of YAML, both engines say the same.
    for row in &rows {
        let known = read::text(&row.kind).is_some();
        match known {
            true => assert!(row.passed(), "{}: {row:?}", row.path),
            false => {
                let missing = Outcome::NotRun(NotRun::NoDescription);
                assert_eq!((&row.reference, &row.compiled), (&missing, &missing));
            }
        }
    }
    let kinds = |known: bool| {
        let rows = rows
            .iter()
            .filter(|row| read::text(&row.kind).is_some() == known);
        rows.count()
    };
    assert_eq!((kinds(true), kinds(false)), (12, 14));
    // One line for each type that has nothing to read it.
    assert_eq!(failed.len(), 3, "{failed:?}");
}
