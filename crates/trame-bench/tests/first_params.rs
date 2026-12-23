//! What the reports say of a description whose first type has parameters:
//! neither the manifest of the corpus nor a specification of the suite
//! gives them a value.

use std::fs;
use std::path::PathBuf;

use trame_bench::read::{NotRun, Parsers};
use trame_bench::suite::{Outcome, read};
use trame_core::lower::NEEDS_VALUES;

const TAKES: &str = "\
meta:
  id: t
params:
  - id: n
    type: u1
seq:
  - id: a
    size: n
";

/// A directory of its own for a test, with these files, removed at the end.
struct Files(PathBuf);

impl Files {
    fn new(test: &str, files: &[(&str, &str)]) -> Files {
        let name = format!("trame-bench-first-params-{}-{test}", std::process::id());
        let dir = std::env::temp_dir().join(name);
        let _ = fs::remove_dir_all(&dir);
        for (name, text) in files {
            let path = dir.join(name);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, text).unwrap();
        }
        Files(dir)
    }
}

impl Drop for Files {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn a_file_of_the_corpus_is_not_run_without_values() {
    let dir = Files::new("corpus", &[("t.ksy", TAKES)]);
    let Parsers {
        reference,
        compiled,
    } = Parsers::new(&dir.0, "t.ksy");
    for parser in [reference, compiled] {
        let Err(why) = parser else {
            panic!("a parser without values");
        };
        assert_eq!(why, NotRun::Refused(vec![NEEDS_VALUES.into()]));
    }
}

#[test]
fn a_specification_of_the_suite_is_refused_without_values() {
    let spec = "id: t\ndata: t.bin\nasserts:\n  - actual: a\n    expected: '[1]'\n";
    let files = [
        ("formats/t.ksy", TAKES),
        ("src/t.bin", "a"),
        ("spec/ks/t.kst", spec),
    ];
    let dir = Files::new("suite", &files);
    let rows = read(&dir.0).unwrap();
    let outcomes: Vec<_> = rows.iter().map(|row| &row.outcome).collect();
    let refused = Outcome::Refused(vec![NEEDS_VALUES.into()]);
    assert_eq!(outcomes, [&refused]);
}
