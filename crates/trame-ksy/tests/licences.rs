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
    assert!(checked.notices.is_empty(), "{:?}", checked.notices);
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn what_the_descriptions_say_of_a_copyright_is_kept_as_it_is() {
    let main = "\
# A comment of another matter: copyright is a word.
meta: {id: t, license: MIT, imports: [a]}

  #  Copyright (c) 2000, 2001 Someone,
  #  All rights reserved.
  # The rest of the terms.

# Not that one.
seq:
  - {id: x, type: p, doc: 'Taken from a book. COPYRIGHT 1999 Someone Else.'}
types:
  p:
    doc: Made of another text, copyright © A Third.
    seq: [{id: copyright, size: 1, doc: The copyright of the file.}]
";
    // What two of them say is told once.
    let a = "# Copyright 2004 A Fourth\nmeta: {id: a, license: MIT}\n\
             doc: Made of another text, copyright © A Third.\nseq: []\n";
    let dir = directory("notices", &[("main.ksy", main), ("a.ksy", a)]);
    let checked = check_from(&dir.join("main.ksy"), &[&dir]).unwrap();
    assert_eq!(
        checked.notices,
        [
            "Copyright (c) 2000, 2001 Someone,\nAll rights reserved.\nThe rest of the terms.",
            "Taken from a book. COPYRIGHT 1999 Someone Else.",
            "Made of another text, copyright © A Third.",
            "Copyright 2004 A Fourth",
        ]
    );
    std::fs::remove_dir_all(dir).unwrap();
}
