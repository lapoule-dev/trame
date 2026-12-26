//! `corpus write`: files written back with other values, or with elements
//! that go and that come.

use super::{corpus, fixture};

#[test]
fn elements_go_and_come_when_they_are_asked_for() {
    let list = "{meta: {id: list}, seq: [{id: n, type: u1}, \
                {id: a, type: u1, repeat: expr, repeat-expr: n}]}";
    // The two bytes of the instance are also those of the fields.
    let again = "{meta: {id: again}, seq: [{id: a, type: u1, repeat: eos}], \
                 instances: {b: {pos: 0, type: u2le}}}";
    let fixture = fixture(&[
        ("t/list.ksy", "l", b"\x03abc"),
        ("t/again.ksy", "a", b"\x01\x02"),
    ]);
    fixture.describe("t/list.ksy", list);
    fixture.describe("t/again.ksy", again);
    let write = |options: &[&str]| {
        let [_, manifest, store, descriptions] = fixture.read_args();
        let files = [manifest, store, descriptions, "7".into(), "12".into()];
        let options = options.iter().map(|option| option.to_string());
        corpus(
            ["write".to_string()]
                .into_iter()
                .chain(options)
                .chain(files),
        )
    };
    let ran = write(&["--elements"]);
    assert_eq!((ran.code, &*ran.err), (Some(0), ""), "{}", ran.out);
    for line in [
        "| t/again.ksy | 1 | 1 | 12 | 0 | 0 |",
        "| t/list.ksy | 1 | 1 | 12 | 12 | 3 |",
        "| its bytes are also those of another field | 8 |",
        "Wrong: 0",
    ] {
        ran.has(line);
    }
    // Without, it is values that change: as many, and others.
    let values = write(&[]);
    assert_eq!((values.code, &*values.err), (Some(0), ""), "{}", values.out);
    assert_ne!(values.out, ran.out);
    assert_eq!(write(&["--others"]).code, Some(2));
}
