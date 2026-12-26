//! `trame corpus times`: which files are timed. How long they take is not
//! looked at.

use crate::{corpus, fixture};

#[test]
fn the_files_that_are_read_and_made_again_are_timed() {
    let pair = "{meta: {id: pair}, seq: [{id: a, type: u1}, {id: b, type: u1}]}";
    let files: [(&str, &str, &[u8]); 3] = [
        ("t/pair.ksy", "whole", &[1, 2]),
        ("t/pair.ksy", "short", &[1]),
        ("t/none.ksy", "undescribed", &[1, 2]),
    ];
    let fixture = fixture(&files);
    fixture.describe("t/pair.ksy", pair);
    let [_, manifest, store, descriptions] = fixture.read_args();
    let times = |long: &str| corpus(["times", &*manifest, &*store, &*descriptions, long]);
    let ran = times("0");
    assert_eq!((ran.code, &*ran.err), (Some(0), ""), "{}", ran.out);
    let rows: Vec<&str> = ran.out.lines().skip(2).collect();
    assert_eq!(rows.len(), 1, "{}", ran.out);
    // Its two numbers, and what holds them.
    assert!(
        rows[0].starts_with("| t/pair.ksy | 1 | 2 | 3 | "),
        "{rows:?}"
    );
    assert_eq!(times("soon").code, Some(2));
}
