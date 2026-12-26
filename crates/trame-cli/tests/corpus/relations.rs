//! The lines of a table of relations, held to files that the test makes.

use std::fs;
use std::path::Path;

use trame_cli::corpus::{manifest, relations};
use trame_ksy::relations::table;

use crate::{corpus, fixture};

const SUM: &str = "{meta: {id: sum}, seq: [{id: a, type: u1}, {id: c, type: u1}]}";
const TWO: &str = "{meta: {id: two, imports: [sum]}, seq: [{id: all, type: sum, repeat: eos}]}";

#[test]
fn a_line_is_held_to_the_files_of_its_format_and_of_those_that_import_it() {
    let files: [(&str, &str, &[u8]); 5] = [
        ("t/sum.ksy", "right", &[1, 1]),
        ("t/sum.ksy", "wrong", &[1, 2]),
        ("t/sum.ksy", "short", &[1]),
        ("t/two.ksy", "both", &[1, 1, 2, 2]),
        ("t/none.ksy", "none", &[1, 1]),
    ];
    let fixture = fixture(&files);
    fixture.describe("t/sum.ksy", SUM);
    fixture.describe("t/two.ksy", TWO);
    let entries = fs::read(fixture.at("manifest.tsv")).unwrap();
    let entries = manifest::parse(&entries).unwrap();
    let known = "t/sum\t\tc\t{checksum: sum, field: a}\t\nt/sum\t\ta\t{value: c + 1}\t\nt/sum\t\tb\t{len: a}\t";
    let known = table::parse(known).unwrap();
    let at = |name: &str| fixture.at(name);
    let all = relations::corpus(
        &known,
        &entries,
        Path::new(&at("store")),
        Path::new(&at("descriptions")),
    );
    let report = "\
| Format | Field | Files | Not read | Fields that hold | That do not |
|---|---|---:|---:|---:|---:|
| t/sum | c | 3 | 1 | 3 | 1 |
| t/sum | a | 3 | 1 | 0 | 4 |
| t/sum | b | 0 | 0 | 0 | 0 |

3 lines, of 1 formats; held by no file: 2

Does not hold: 5
- wrong: c is 0x02, and should be 0x01
- right: a is 1, and should be 2
- wrong: a is 1, and should be 3
- both: all[0].a is 1, and should be 2
- both: all[1].a is 2, and should be 3

Not looked at: 2
- t/sum.ksy: formats/relations.tsv: line 3: relation/table: t/sum: b: the description has no such field
- t/two.ksy: formats/relations.tsv: line 3: relation/table: t/sum: b: the description has no such field
";
    assert_eq!(relations::render(&known, &all), report);
}

/// The command holds the lines of `formats/relations.tsv`, and it is wrong
/// that no file holds one.
#[test]
fn a_line_that_no_file_holds_is_wrong() {
    let fixture = fixture(&[("t/sum.ksy", "right", &[1, 1])]);
    fixture.describe("t/sum.ksy", SUM);
    let [manifest, store, descriptions] =
        ["manifest.tsv", "store", "descriptions"].map(|path| fixture.at(path));
    let run = corpus(["relations", &manifest, &store, &descriptions]);
    assert_eq!((run.code, &run.err[..]), (Some(1), ""));
    run.has("| image/png | chunk.crc | 0 | 0 | 0 | 0 |");
    run.has("Not looked at: 0");
}
