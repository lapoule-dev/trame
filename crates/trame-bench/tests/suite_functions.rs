//! Functions of `process` in the benchmark: what the judge of the suite is
//! given, and what is said of a description that needs another.

use std::fs;
use std::path::PathBuf;

use trame_bench::read::{NotRun, Parsers};
use trame_bench::suite::{Outcome, Row, read};

/// A suite with one description, `t`, in a directory of its own, removed at
/// the end.
struct Suite(PathBuf);

impl Suite {
    fn new(test: &str, description: &str, bytes: &[u8], said: &[(&str, &str)]) -> Suite {
        let name = format!("trame-suite-functions-{}-{test}", std::process::id());
        let suite = Suite(std::env::temp_dir().join(name));
        let _ = fs::remove_dir_all(&suite.0);
        let one = |(actual, expected): &(&str, &str)| {
            format!("  - actual: '{actual}'\n    expected: '{expected}'\n")
        };
        let asserts: String = said.iter().map(one).collect();
        for (path, content) in [
            (
                "formats/t.ksy",
                format!("meta:\n  id: t\n{description}").as_bytes(),
            ),
            ("src/t.bin", bytes),
            (
                "spec/ks/t.kst",
                format!("id: t\ndata: t.bin\nasserts:\n{asserts}").as_bytes(),
            ),
        ] {
            let path = suite.0.join(path);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, content).unwrap();
        }
        suite
    }

    fn row(&self) -> Row {
        let [row] = <[Row; 1]>::try_from(read(&self.0).unwrap()).unwrap();
        row
    }
}

impl Drop for Suite {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn a_function_that_is_not_given_is_what_stands_in_the_way() {
    let description = "
seq:
  - {id: a, size: 1, process: gone(1)}
  - {id: b, size: 1, process: also.gone}
  - {id: c, size: 1, process: gone}
";
    let names = vec![
        "process/function that is not given: also.gone".to_string(),
        "process/function that is not given: gone".to_string(),
    ];
    let suite = Suite::new("gone", description, b"abc", &[("a", "[0]")]);
    assert_eq!(suite.row().outcome, Outcome::Refused(names.clone()));
    // Reading the corpus gives none.
    let parsers = Parsers::new(&suite.0.join("formats"), "t.ksy");
    for parser in [parsers.reference, parsers.compiled] {
        assert_eq!(parser.err(), Some(NotRun::Refused(names.clone())));
    }
}
