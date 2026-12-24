//! Descriptions of a suite that import others: where they are looked for,
//! and what each says of the other.

use std::path::PathBuf;

use trame_bench::suite::{Engines, Outcome, Row, Verdict, read_from};

use crate::{Suite, all_hold, asserts};

/// Says of `a` and `b`, read with another description, and of `c`, read
/// with this one, what is around them.
const AROUND: &str = "
seq:
  - {id: a, type: other}
  - {id: b, type: 'other::part'}
  - {id: c, type: own}
types:
  own:
    seq: [{id: x, type: u1}]
";
const OTHER: &str = "
seq: [{id: x, type: u1}]
types:
  part:
    seq: [{id: x, type: u1}]
enums:
  k: {1: one}
";

#[test]
fn the_engines_are_asked_of_descriptions_that_import_each_other() {
    let suite = Suite::new();
    let other = "meta: {id: other, imports: [t]}\nseq: [{id: back, type: t}]\n";
    let description = "  imports: [other]
seq:
  - {id: n, type: u1}
  - {id: o, type: other, if: n == 9}
instances:
  more: {value: n + 1}
";
    let said = asserts(&[("o.back.more", "2"), ("more", "10")]);
    suite.write("formats/other.ksy", other);
    let row = suite.add("t", description, &[9, 1], &said).row();
    assert_eq!(row.asserts.len(), 2, "{row:?}");
    all_hold(&row.asserts, &Engines::Hold);
}

#[test]
fn a_structure_of_another_description_knows_nothing_of_this_one() {
    let said = asserts(&[
        ("a.x", "1"),
        ("a._parent", "null"),
        ("a._root.x", "1"),
        ("b.x", "2"),
        ("b._parent", "null"),
        ("b._root", "null"),
        ("c._parent.c.x", "3"),
        ("c._root.a.x", "1"),
        ("other::k::one", "k::one"),
    ]);
    let other = format!("meta:\n  id: other{OTHER}");
    // Imported from beside, then from the directory kept for the imports
    // that start with `/`.
    for (import, file) in [
        ("other", "formats/other.ksy"),
        ("/far/other", "formats/ks_path/far/other.ksy"),
    ] {
        let suite = Suite::new();
        suite.write(file, &other);
        suite.add(
            "t",
            &format!("  imports: [{import}]{AROUND}"),
            &[1, 2, 3],
            &said,
        );
        let row = suite.row();
        assert_eq!(row.asserts.len(), 9, "{row:?}");
        let (last, asserts) = row.asserts.split_last().unwrap();
        all_hold(asserts, &Engines::NotAsked);
        // A specification names what any description holds.
        assert_eq!(last.verdict, Verdict::Holds, "{last:?}");
    }
    let suite = Suite::new();
    suite.add(
        "t",
        &format!("  imports: [other]{AROUND}"),
        &[1, 2, 3],
        &said,
    );
    let refused = Outcome::Refused(vec!["import/not found".into()]);
    assert_eq!(suite.row().outcome, refused);
}

/// An import that starts with `/` is looked for in the directories given
/// before those of the suite, the first given first.
#[test]
fn an_import_from_the_root_is_looked_for_in_the_directories_given_first() {
    let suite = Suite::new();
    let far = |name: &str, size: &str| {
        let path = format!("{name}/far/other.ksy");
        let other = format!("meta: {{id: other}}\nseq: [{{id: x, type: {size}}}]\n");
        suite.write(&path, other);
        suite.0.join(name)
    };
    let (first, second) = (far("first", "u1"), far("second", "u2le"));
    let description = "  imports: [/far/other]\nseq:\n  - {id: o, type: other}\n";
    suite.add("t", description, &[1, 2], &asserts(&[("o.x", "1")]));
    let outcome = |dirs: &[&PathBuf]| {
        let dirs: Vec<PathBuf> = dirs.iter().map(|dir| (*dir).clone()).collect();
        let [row] = <[Row; 1]>::try_from(read_from(&suite.0, &dirs).unwrap()).unwrap();
        row.outcome
    };
    // Nowhere in the suite: only a directory that is given has it.
    assert_eq!(
        outcome(&[]),
        Outcome::Refused(vec!["import/not found".into()])
    );
    assert_eq!(outcome(&[&first]), Outcome::Passes(None));
    assert_eq!(outcome(&[&first, &second]), Outcome::Passes(None));
    // One byte is 1, two are 513.
    assert_eq!(outcome(&[&second, &first]), Outcome::Fails);
    // What is given comes before what the suite keeps.
    far("formats", "u2le");
    far("formats/ks_path", "u2le");
    assert_eq!(outcome(&[]), Outcome::Fails);
    assert_eq!(outcome(&[&first]), Outcome::Passes(None));
    // A directory that is not there is said, and nothing is read.
    let nowhere = suite.0.join("nowhere");
    assert!(read_from(&suite.0, &[first, nowhere]).is_err());
}

#[test]
fn a_specification_names_what_an_import_imports() {
    let suite = Suite::new();
    suite
        .write(
            "formats/middle.ksy",
            "meta: {id: middle, imports: [deep]}\nseq: [{id: d, type: deep}]\n",
        )
        .write(
            "formats/deep.ksy",
            "meta: {id: deep}\nseq: [{id: x, type: u1, enum: k}]\nenums: {k: {1: one}}\n",
        );
    let description = "  imports: [middle]\nseq:\n  - {id: m, type: middle}\n";
    let said = asserts(&[("m.d.as<deep>.x", "deep::k::one")]);
    let row = suite.add("t", description, &[1], &said).row();
    assert_eq!(row.outcome, Outcome::Passes(None), "{row:?}");
}
