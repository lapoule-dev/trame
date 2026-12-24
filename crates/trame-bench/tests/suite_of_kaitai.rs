//! Kaitai's own test suite, when its submodule is there: what it states of
//! its files is what trame reads, whichever engine runs.

use std::path::Path;

use trame_bench::suite::{Engines, Outcome, Row, Verdict, read_from};

#[test]
fn what_the_suite_states_of_its_files_is_what_is_read() {
    let kaitai = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../kaitai");
    let [suite, gallery] = ["tests", "formats"].map(|name| kaitai.join(name));
    if !suite.join("spec/ks").is_dir() || !gallery.join("image").is_dir() {
        eprintln!("skipped: no suite and gallery of Kaitai Struct (git submodule update --init)");
        return;
    }
    let rows = read_from(&suite, &[gallery]).unwrap();
    let passes = |row: &&Row| matches!(row.outcome, Outcome::Passes(_));
    let others = rows.iter().filter(|row| !passes(row));
    let others: Vec<&str> = others.map(|row| row.name.as_str()).collect();
    // Its values are what was read before the end came too soon.
    assert_eq!(others, ["debug_array_user_eof_exception"]);
    let asserts = || rows.iter().flat_map(|row| &row.asserts);
    let wrong: Vec<_> = asserts()
        .filter(|one| one.verdict != Verdict::Holds)
        .collect();
    assert!(wrong.is_empty(), "{wrong:?}");
    // What is computed is asked of a plan as well as of the data.
    let asked = asserts().filter(|one| one.engines == Engines::Hold);
    let (all, asked) = (asserts().count(), asked.count());
    assert!(
        rows.len() >= 320 && all > 1400 && asked > 300,
        "{all} {asked}"
    );
}
