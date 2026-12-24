//! Imports: which file each names, looked for beside the description or, when
//! it starts with `/`, in several directories. Every description here is
//! written for this file.

use std::path::{Path, PathBuf};

use trame_ksy::load::{LoadError, load, load_from};
use trame_testing::directory::Directory;
use trame_testing::tables::table;

/// The descriptions, `path: field < imports`. The one field that each reads
/// tells two of the same name apart.
const FILES: &str = "
formats/main: in_formats < /common/shared
formats/common/both: in_formats
library/common/both: in_library
other/common/both: in_other
formats/asks_both: a < /common/both
library/common/shared: in_library
empty/unrelated: in_empty

formats/asks: a < /common/absent
formats/deep: a < /common/lacks
library/common/lacks: a < /deeper/absent

formats/beside: a < shared, sub/below, /common/far
formats/shared: beside_main
formats/sub/below: below_main < ../shared
library/shared: in_library
library/sub/below: in_library
library/common/far: far < near, ../shared
library/common/near: beside_far
formats/sub/slash: a < /slashed
formats/sub/slashed: beside_slash

formats/out: a < ../outside
formats/across: a < ../library/common/shared
formats/far: a < /../outside
formats/through: a < /common/leaves
library/common/leaves: a < ../../outside
outside: outside

formats/twice: a < /common/shared, ../library/common/shared, next
formats/next: a < /common/shared
";

/// A directory with those files.
fn written() -> Directory {
    let dir = Directory::of("");
    for line in FILES.lines().filter(|line| !line.is_empty()) {
        let (path, rest) = line.split_once(": ").unwrap();
        let (field, imports) = rest.split_once(" < ").unwrap_or((rest, ""));
        let id = path.rsplit('/').next().unwrap();
        dir.write(
            &format!("{path}.ksy"),
            format!("meta: {{id: {id}, imports: [{imports}]}}\nseq: [{{id: {field}, type: u1}}]\n"),
        );
    }
    dir
}

#[test]
fn an_import_is_the_file_that_the_directories_given_say() {
    let dir = written();
    // What is read of a description when these directories are given: each
    // type by its field, with the types it imports by their places. Or what
    // is refused, of which description.
    let answer = |cells: &[&str]| {
        let dirs: Vec<PathBuf> = cells[1]
            .split_whitespace()
            .map(|name| dir.join(name))
            .collect();
        let main = dir.join(format!("{}.ksy", cells[0]));
        match load_from(&main, &dirs) {
            Ok(library) => {
                let both = library.roots.iter().zip(&library.imports);
                both.map(|(ty, imports)| {
                    format!("{}: {}{imports:?}", ty.id, ty.seq[0].id.as_deref().unwrap())
                })
                .collect::<Vec<_>>()
                .join(", ")
            }
            Err(LoadError { file, error }) => {
                assert_eq!(error.line, 0);
                let file = file.strip_prefix(&dir).unwrap().display().to_string();
                format!(
                    "{} {}: {}",
                    file.trim_end_matches(".ksy"),
                    error.construct,
                    error.msg
                )
            }
        }
    };
    table(
        "
        # Wherever the directory that has it stands in the list. With none at
        # all, nothing that starts with `/` is found.
        formats/main => formats => formats/main import/not found: /common/shared
        => formats empty => formats/main import/not found: /common/shared
        => => formats/main import/not found: /common/shared
        => formats library => main: in_formats[1], shared: in_library[]
        => library formats => main: in_formats[1], shared: in_library[]
        => empty formats library => main: in_formats[1], shared: in_library[]
        => formats empty library => main: in_formats[1], shared: in_library[]
        # The first directory that has it gives it, and one that does not is
        # passed over.
        formats/asks_both => formats library other => asks_both: a[1], both: in_formats[]
        => library formats other => asks_both: a[1], both: in_library[]
        => other library formats => asks_both: a[1], both: in_other[]
        => empty library formats => asks_both: a[1], both: in_library[]
        => formats => asks_both: a[1], both: in_formats[]
        # What is found nowhere is named with the description that asks for it,
        # which may be one found in another directory.
        formats/asks => formats library other => formats/asks import/not found: /common/absent
        formats/deep => formats library other => library/common/lacks import/not found: /deeper/absent
        # Without a slash, it is read beside the description, and never in
        # another directory that has the name. What is found there imports
        # beside itself.
        formats/beside => formats library => beside: a[1, 2, 3], shared: beside_main[], below: below_main[1], far: far[4, 5], near: beside_far[], shared: in_library[]
        => library formats => beside: a[1, 2, 3], shared: beside_main[], below: below_main[1], far: far[4, 5], near: beside_far[], shared: in_library[]
        formats/sub/below => formats => below: below_main[1], shared: beside_main[]
        => library formats => below: below_main[1], shared: beside_main[]
        # With one, it is not looked for beside the description, but where that
        # is a directory given.
        formats/sub/slash => formats => formats/sub/slash import/not found: /slashed
        => formats library => formats/sub/slash import/not found: /slashed
        => formats formats/sub => slash: a[1], slashed: beside_slash[]
        # None leaves the directories given, nor does what is found in another
        # of them. From one into another, it leaves neither. A directory wide
        # enough holds them all, and with none every import leaves.
        formats/out => formats library => formats/out import/outside the directory: ../outside
        => => formats/out import/outside the directory: ../outside
        formats/far => formats library => formats/far import/outside the directory: /../outside
        formats/through => formats library => library/common/leaves import/outside the directory: ../../outside
        => formats library . => through: a[1], leaves: a[2], outside: outside[]
        formats/across => formats => formats/across import/outside the directory: ../library/common/shared
        => formats library => across: a[1], shared: in_library[]
        # What is reached two ways is read once.
        formats/twice => formats library => twice: a[1, 1, 2], shared: in_library[], next: a[1]
        # A directory is the same however its path is written.
        formats/sub/../twice => formats/sub/.. formats/../library => twice: a[1, 1, 2], shared: in_library[], next: a[1]
        library/../formats/./main => library/../formats/. ./library/common/.. => main: in_formats[1], shared: in_library[]
        ",
        answer,
    );
}

#[test]
fn what_is_refused_of_an_import_is_said_with_its_file() {
    let dir = written();
    let formats = dir.join("formats");
    let [main, asks] = ["main", "asks_both"].map(|name| formats.join(format!("{name}.ksy")));
    let error = load(&main, &formats).unwrap_err();
    assert_eq!(
        error.to_string(),
        format!(
            "{}: line 0: import/not found: /common/shared",
            main.display()
        )
    );
    // One directory alone is one in the list of them.
    let alone = load(&asks, &formats).unwrap();
    assert_eq!(load_from(&asks, &[&formats]), Ok(alone));
    // A directory that is not there is named.
    let absent = dir.join("absent");
    for dirs in [[&formats, &absent], [&absent, &formats]] {
        let LoadError { file, error } = load_from(&main, &dirs).unwrap_err();
        assert_eq!(
            (file.as_path(), error.construct.as_str()),
            (absent.as_path() as &Path, "file/not readable")
        );
    }
}
