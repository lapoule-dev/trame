//! Imports that start with `/`, looked for in several directories. Every
//! description here is written for this file.

use std::fs;
use std::path::{Path, PathBuf};

use trame_core::model::Library;
use trame_ksy::load::{LoadError, load, load_from};

/// A directory of its own for a test, with these descriptions: each is
/// given its path, the name of the one field it reads, and what it imports.
/// The field tells two descriptions of the same name apart.
fn directory(test: &str, files: &[(&str, &str, &[&str])]) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("trame-paths-{}-{test}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    for (name, field, imports) in files {
        let path = dir.join(format!("{name}.ksy"));
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        let id = Path::new(name).file_name().unwrap().to_str().unwrap();
        let mut text = format!("meta:\n  id: {id}\n");
        if !imports.is_empty() {
            text.push_str("  imports:\n");
        }
        for import in *imports {
            text.push_str(&format!("    - {import}\n"));
        }
        text.push_str(&format!("seq:\n  - id: {field}\n    type: u1\n"));
        fs::write(path, text).unwrap();
    }
    fs::canonicalize(&dir).unwrap()
}

/// The descriptions of a library, each as its name and its one field.
fn read(library: &Library) -> Vec<(&str, &str)> {
    let roots = library.roots.iter();
    roots
        .map(|ty| (ty.id.as_str(), ty.seq[0].id.as_deref().unwrap()))
        .collect()
}

/// The file, the construct and the message of what is refused.
fn refused<D: AsRef<Path>>(file: &Path, dirs: &[D]) -> (PathBuf, String, String) {
    let LoadError { file, error } = load_from(file, dirs).unwrap_err();
    assert_eq!(error.line, 0);
    (file, error.construct, error.msg)
}

#[test]
fn an_import_with_a_slash_is_found_in_the_second_directory_given() {
    let files: &[(&str, &str, &[&str])] = &[
        ("formats/main", "in_formats", &["/common/shared"]),
        ("library/common/shared", "in_library", &[]),
        ("empty/unrelated", "in_empty", &[]),
    ];
    let dir = directory("second", files);
    let main = dir.join("formats/main.ksy");
    let (formats, library, empty) = (dir.join("formats"), dir.join("library"), dir.join("empty"));

    // One directory, as before: it is not there.
    let lost = (
        main.clone(),
        "import/not found".to_string(),
        "/common/shared".to_string(),
    );
    assert_eq!(refused(&main, &[&formats]), lost);
    assert_eq!(
        load(&main, &formats).unwrap_err().error.construct,
        "import/not found"
    );
    // Wherever the directory that has it stands in the list.
    let expected = [("main", "in_formats"), ("shared", "in_library")];
    for dirs in [
        vec![&formats, &library],
        vec![&library, &formats],
        vec![&empty, &formats, &library],
        vec![&formats, &empty, &library],
    ] {
        let found = load_from(&main, &dirs).unwrap_or_else(|error| panic!("{error}"));
        assert_eq!(read(&found), expected);
        assert_eq!(found.imports, [vec![1], vec![]]);
    }
    assert_eq!(refused(&main, &[&formats, &empty]), lost);
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn the_first_directory_that_has_it_gives_it() {
    let files: &[(&str, &str, &[&str])] = &[
        ("formats/main", "in_formats", &["/common/shared"]),
        ("formats/common/shared", "in_formats", &[]),
        ("library/common/shared", "in_library", &[]),
        ("other/common/shared", "in_other", &[]),
        ("empty/unrelated", "in_empty", &[]),
    ];
    let dir = directory("order", files);
    let main = dir.join("formats/main.ksy");
    let at = |name: &str| dir.join(name);
    let from = |dirs: &[&str]| {
        let dirs: Vec<PathBuf> = dirs.iter().map(|name| at(name)).collect();
        let found = load_from(&main, &dirs).unwrap_or_else(|error| panic!("{error}"));
        read(&found)[1].1.to_string()
    };
    assert_eq!(from(&["formats", "library", "other"]), "in_formats");
    assert_eq!(from(&["library", "formats", "other"]), "in_library");
    assert_eq!(from(&["other", "library", "formats"]), "in_other");
    assert_eq!(from(&["other", "formats"]), "in_other");
    // A directory that does not have it is passed over.
    assert_eq!(from(&["empty", "library", "formats"]), "in_library");
    assert_eq!(from(&["empty", "formats", "library"]), "in_formats");
    // With one directory it is that one, as it was.
    assert_eq!(from(&["formats"]), "in_formats");
    let alone = load(&main, &at("formats")).unwrap();
    assert_eq!(Ok(alone), load_from(&main, &[at("formats")]));
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn an_import_found_nowhere_is_named_with_the_description_that_asks_for_it() {
    let files: &[(&str, &str, &[&str])] = &[
        ("formats/main", "a", &["/common/shared"]),
        ("formats/asks", "a", &["/common/absent"]),
        ("library/common/shared", "a", &["/deeper/absent"]),
        ("other/unrelated", "a", &[]),
    ];
    let dir = directory("nowhere", files);
    let dirs = [dir.join("formats"), dir.join("library"), dir.join("other")];
    let named = |file: &str, import: &str| {
        (
            dir.join(file),
            "import/not found".to_string(),
            import.to_string(),
        )
    };
    assert_eq!(
        refused(&dir.join("formats/asks.ksy"), &dirs),
        named("formats/asks.ksy", "/common/absent")
    );
    // The description that asks is the one found in another directory.
    assert_eq!(
        refused(&dir.join("formats/main.ksy"), &dirs),
        named("library/common/shared.ksy", "/deeper/absent")
    );
    let shown = load_from(&dir.join("formats/asks.ksy"), &dirs)
        .unwrap_err()
        .to_string();
    let expected = format!(
        "{}: line 0: import/not found: /common/absent",
        dir.join("formats/asks.ksy").display()
    );
    assert_eq!(shown, expected);
    // With no directory at all, nothing that starts with `/` is found.
    let none: [&Path; 0] = [];
    assert_eq!(
        refused(&dir.join("formats/main.ksy"), &none),
        named("formats/main.ksy", "/common/shared")
    );
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn an_import_without_a_slash_is_read_beside_the_description_as_before() {
    let files: &[(&str, &str, &[&str])] = &[
        ("formats/main", "a", &["shared", "sub/below", "/common/far"]),
        ("formats/shared", "beside_main", &[]),
        ("formats/sub/below", "below_main", &["../shared"]),
        // The same names in the other directory: never taken for those.
        ("library/shared", "in_library", &[]),
        ("library/sub/below", "in_library", &[]),
        // What is found there imports beside itself, not beside `main`.
        ("library/common/far", "far", &["shared", "../shared"]),
        ("library/common/shared", "beside_far", &[]),
    ];
    let dir = directory("relative", files);
    let main = dir.join("formats/main.ksy");
    let (formats, library) = (dir.join("formats"), dir.join("library"));
    let expected = [
        ("main", "a"),
        ("shared", "beside_main"),
        ("below", "below_main"),
        ("far", "far"),
        ("shared", "beside_far"),
        ("shared", "in_library"),
    ];
    for dirs in [[&formats, &library], [&library, &formats]] {
        let found = load_from(&main, &dirs).unwrap_or_else(|error| panic!("{error}"));
        assert_eq!(read(&found), expected);
        assert_eq!(
            found.imports,
            [vec![1, 2, 3], vec![], vec![1], vec![4, 5], vec![], vec![]]
        );
    }
    // A description that imports nothing outside one directory is read the
    // same whatever else is given.
    let below = dir.join("formats/sub/below.ksy");
    let alone = load(&below, &formats).unwrap();
    assert_eq!(
        read(&alone),
        [("below", "below_main"), ("shared", "beside_main")]
    );
    assert_eq!(load_from(&below, &[&library, &formats]), Ok(alone.clone()));
    assert_eq!(load_from(&below, &[&formats, &library]), Ok(alone));
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn no_import_leaves_the_directories_given() {
    let files: &[(&str, &str, &[&str])] = &[
        ("formats/out", "a", &["../outside"]),
        ("formats/across", "a", &["../library/common/shared"]),
        ("formats/far", "a", &["/../outside"]),
        ("formats/through", "a", &["/common/leaves"]),
        ("library/common/shared", "in_library", &[]),
        ("library/common/leaves", "a", &["../../outside"]),
        ("outside", "outside", &[]),
    ];
    let dir = directory("outside", files);
    let (formats, library) = (dir.join("formats"), dir.join("library"));
    let outside = |file: &str, import: &str| {
        let construct = "import/outside the directory".to_string();
        (dir.join(file), construct, import.to_string())
    };
    let both = [&formats, &library];
    assert_eq!(
        refused(&dir.join("formats/out.ksy"), &both),
        outside("formats/out.ksy", "../outside")
    );
    assert_eq!(
        refused(&dir.join("formats/far.ksy"), &both),
        outside("formats/far.ksy", "/../outside")
    );
    // What is found in another directory may not leave them either.
    assert_eq!(
        refused(&dir.join("formats/through.ksy"), &both),
        outside("library/common/leaves.ksy", "../../outside")
    );
    // From one directory given into another: it leaves neither.
    let across = dir.join("formats/across.ksy");
    assert_eq!(
        refused(&across, &[&formats]),
        outside("formats/across.ksy", "../library/common/shared")
    );
    let found = load_from(&across, &both).unwrap_or_else(|error| panic!("{error}"));
    assert_eq!(read(&found), [("across", "a"), ("shared", "in_library")]);
    // A directory wide enough holds them all.
    let wide = load_from(
        &dir.join("formats/through.ksy"),
        &[&formats, &library, &dir],
    )
    .unwrap();
    assert_eq!(read(&wide)[2], ("outside", "outside"));
    // With no directory, every import leaves.
    let none: [&Path; 0] = [];
    assert_eq!(
        refused(&dir.join("formats/out.ksy"), &none),
        outside("formats/out.ksy", "../outside")
    );
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_description_reached_two_ways_is_read_once() {
    let files: &[(&str, &str, &[&str])] = &[
        (
            "formats/main",
            "a",
            &["/common/shared", "../library/common/shared", "next"],
        ),
        ("formats/next", "a", &["/common/shared"]),
        ("library/common/shared", "in_library", &[]),
    ];
    let dir = directory("twice", files);
    let dirs = [dir.join("formats"), dir.join("library")];
    let found = load_from(&dir.join("formats/main.ksy"), &dirs).unwrap();
    assert_eq!(
        read(&found),
        [("main", "a"), ("shared", "in_library"), ("next", "a")]
    );
    assert_eq!(found.imports, [vec![1, 1, 2], vec![], vec![1]]);
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_directory_that_is_not_there_is_named() {
    let files: &[(&str, &str, &[&str])] = &[("formats/main", "a", &[])];
    let dir = directory("absent", files);
    let (formats, absent) = (dir.join("formats"), dir.join("absent"));
    let main = dir.join("formats/main.ksy");
    for dirs in [[&formats, &absent], [&absent, &formats]] {
        let (file, construct, _) = refused(&main, &dirs);
        assert_eq!(
            (file, construct.as_str()),
            (absent.clone(), "file/not readable")
        );
    }
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn an_import_with_a_slash_is_not_looked_for_beside_the_description() {
    let files: &[(&str, &str, &[&str])] = &[
        ("formats/sub/main", "a", &["/near"]),
        ("formats/sub/near", "beside_main", &[]),
        ("library/unrelated", "a", &[]),
    ];
    let dir = directory("beside", files);
    let main = dir.join("formats/sub/main.ksy");
    let (formats, library, sub) = (
        dir.join("formats"),
        dir.join("library"),
        dir.join("formats/sub"),
    );
    let lost = (
        main.clone(),
        "import/not found".to_string(),
        "/near".to_string(),
    );
    assert_eq!(refused(&main, &[&formats]), lost);
    assert_eq!(refused(&main, &[&formats, &library]), lost);
    // It is found there when that is a directory given.
    let found = load_from(&main, &[&formats, &sub]).unwrap();
    assert_eq!(read(&found), [("main", "a"), ("near", "beside_main")]);
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_directory_is_the_same_however_its_path_is_written() {
    let files: &[(&str, &str, &[&str])] = &[
        ("formats/main", "a", &["/common/shared", "beside"]),
        ("formats/beside", "beside_main", &[]),
        ("formats/sub/unrelated", "a", &[]),
        ("library/common/shared", "in_library", &[]),
    ];
    let dir = directory("written", files);
    let main = dir.join("formats/main.ksy");
    let expected = [
        ("main", "a"),
        ("shared", "in_library"),
        ("beside", "beside_main"),
    ];
    for (formats, library) in [
        ("formats", "library"),
        ("formats/sub/..", "formats/../library"),
        ("library/../formats/.", "./library/common/.."),
    ] {
        let dirs = [dir.join(formats), dir.join(library)];
        let found = load_from(&main, &dirs).unwrap_or_else(|error| panic!("{formats}: {error}"));
        assert_eq!(read(&found), expected, "{formats}");
        // The description too.
        let written = dir.join(formats).join("main.ksy");
        assert_eq!(load_from(&written, &dirs), Ok(found), "{formats}");
    }
    fs::remove_dir_all(&dir).unwrap();
}
