//! What the descriptions of a library say of their licence.

use trame_ksy::check::check_from;
use trame_testing::command::directory;

#[test]
fn each_description_states_its_licence_or_none() {
    let of = |meta: &str| format!("meta: {{id: t{meta}}}\nseq: []\n");
    let files = [
        (
            "main.ksy",
            of(", license: ' CC0-1.0 ', imports: [a, none, empty]"),
        ),
        ("a.ksy", of(", license: MIT")),
        ("none.ksy", of("")),
        ("empty.ksy", of(", license: ' '")),
    ];
    let dir = directory("licences", &files);
    let checked = check_from(&dir.join("main.ksy"), &[&dir]).unwrap();
    let stated: Vec<Option<&str>> = checked.licences.iter().map(Option::as_deref).collect();
    assert_eq!(stated, [Some("CC0-1.0"), Some("MIT"), None, None]);
    assert_eq!(stated.len(), checked.library.roots.len());
    std::fs::remove_dir_all(dir).unwrap();
}
