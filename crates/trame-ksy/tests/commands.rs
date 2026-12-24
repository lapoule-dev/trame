//! The commands of this crate, run as a user runs them, and the option that
//! says where an import that starts with `/` is looked for: `-I <directory>`,
//! once for each.

use std::process::{Command, Output};

use trame_testing::directory::Directory;
use trame_testing::tables::table;

/// The commands by their names: first the three that read a description with
/// what it imports, then the two that read each description alone.
const COMMANDS: [(&str, &str); 5] = [
    ("ksy-lower", env!("CARGO_BIN_EXE_ksy-lower")),
    ("ksy-store", env!("CARGO_BIN_EXE_ksy-store")),
    ("ksy-deps", env!("CARGO_BIN_EXE_ksy-deps")),
    ("ksy-import", env!("CARGO_BIN_EXE_ksy-import")),
    ("ksy-scan", env!("CARGO_BIN_EXE_ksy-scan")),
];

/// Runs a command in a directory: its code, and what it prints on each of
/// its outputs.
fn run(dir: &Directory, name: &str, args: &[&str]) -> (i32, String, String) {
    let (_, command) = COMMANDS.iter().find(|(one, _)| *one == name).unwrap();
    let Output {
        status,
        stdout,
        stderr,
    } = Command::new(command)
        .args(args)
        .current_dir(dir)
        .output()
        .unwrap();
    let text = |bytes: Vec<u8>| String::from_utf8(bytes).unwrap();
    (status.code().unwrap(), text(stdout), text(stderr))
}

/// What a command prints of the directory `read`, ending with this code.
fn printed(dir: &Directory, name: &str, code: i32) -> String {
    let (ended, out, err) = run(dir, name, &["read", "somewhere"]);
    assert_eq!((ended, err.as_str()), (code, ""), "{out}");
    out
}

/// Two descriptions, one of which imports the other and refers to types in
/// every way.
const TWO: &str = "\
== read/b/good.ksy
meta: {id: good}
seq: [{id: a, type: u1}]
== read/a/one.ksy
meta: {id: one, imports: [/b/good], endian: le}
seq:
  - {id: kind, type: u1, enum: kinds}
  - {id: body, type: {switch-on: kind, cases: {'kinds::a': item, _: good}}}
  - {id: chain, type: node}
types:
  item: {seq: [{id: x, size: sizeof<item>}]}
  node: {seq: [{id: next, type: list, if: '_root.kind == kinds::a'}]}
  list: {seq: [{id: len, type: u2}, {id: head, type: node, if: len > 0}]}
enums: {kinds: {1: a}}
";
const BAD: &str = "meta: {id: bad}\nseq:\n  - id: a\n    sise: 1\n";

/// What is told of the description above.
const SISE: &str = "| `a/bad.ksy` | not read: unknown key/attribute: sise: not known |";

#[test]
fn ksy_import_reports_on_every_description_of_a_directory() {
    let dir = Directory::of("== read/b/good.ksy\nmeta: {id: good}\nseq: [{id: a, type: u1}]\n");
    dir.write("read/a/bad.ksy", BAD);
    let expected = "\
# Descriptions imported into the model

- Source: somewhere
- Descriptions read: 2
- Imported: 1 (50.0 %)
- Refused: 1

## What was imported

| | Count |
|---|---:|
| Types | 1 |
| Fields read in order | 1 |
| Instances | 0 |
| Parameters | 0 |
| Enums | 0 |
| Values of enums | 0 |

## Refused, by construct

| Construct | Descriptions |
|---|---:|
| `unknown key/attribute: sise` | 1 |

## Refused descriptions

| Description | Line | Construct | Why |
|---|---:|---|---|
| `a/bad.ksy` | 4 | `unknown key/attribute: sise` | not known |
";
    assert_eq!(printed(&dir, "ksy-import", 0), expected);
    let scanned = printed(&dir, "ksy-scan", 0);
    for line in [
        "- Source: somewhere",
        "- Descriptions read: 2",
        "| `seq` | 2 | 100.0 % | 2 |",
    ] {
        assert!(scanned.lines().any(|one| one == line), "{line}: {scanned}");
    }
    assert!(scanned.contains("`attribute: sise`"), "{scanned}");
    // A file that is not text is a description that was refused.
    dir.write("read/b/good.ksy", [0xff, 0xfe]);
    let (code, out, _) = run(&dir, "ksy-import", &["read"]);
    assert_eq!(code, 0);
    assert!(
        out.contains("- Imported: 0 (0.0 %)\n- Refused: 2\n"),
        "{out}"
    );
    assert!(
        out.contains("| `b/good.ksy` | 0 | `file/not readable` | "),
        "{out}"
    );
    assert!(!out.contains("Source:"));
}

#[test]
fn ksy_lower_reports_on_every_description_of_a_directory() {
    let dir = Directory::of(TWO);
    dir.write("read/a/bad.ksy", BAD);
    let expected = "\
# Descriptions lowered to plans

- Source: somewhere
- Descriptions read: 3
- Lowered: 1 (33.3 %)
- Lowered with nothing left unread: 1 (33.3 %)
- Refused: 1
- Not read: 1

## What stands in the way

\"Alone\" counts the descriptions that nothing else stops.

| Construct | Descriptions | Places | Alone |
|---|---:|---:|---:|
| `expr/sizeof of what has no fixed size` | 1 | 1 | 1 |

## Descriptions

| Description | Rules | Fields | Instances unread | In the way |
|---|---:|---:|---:|---|
| `a/bad.ksy` | | | | not read: unknown key/attribute: sise: not known |
| `a/one.ksy` | | | | `expr/sizeof of what has no fixed size` |
| `b/good.ksy` | 1 | 1 | 0 | |
";
    assert_eq!(printed(&dir, "ksy-lower", 0), expected);
}

#[test]
fn ksy_store_says_whether_every_description_comes_back_the_same() {
    let dir = Directory::of(TWO);
    let expected = "\
# Descriptions stored and read back

- Source: somewhere
- Descriptions: 2
- Stored and read back the same, hashes included: 2
- Not the same: 0
- Not read: 0
- Bytes stored: 1125
- Types hashed: 6
- Distinct hashes: 5

A description is stored with those it imports, so their bytes and their
types are counted once for each description that imports them.
";
    assert_eq!(printed(&dir, "ksy-store", 0), expected);
    // One description that is not read fails the whole.
    dir.write("read/a/bad.ksy", BAD);
    let out = printed(&dir, "ksy-store", 1);
    assert!(
        out.contains("\n- Descriptions: 3\n") && out.contains("\n- Not read: 1\n"),
        "{out}"
    );
    let end = format!("\n## Not the same\n\n| Description | Why |\n|---|---|\n{SISE}\n");
    assert!(out.ends_with(&end), "{out}");
}

#[test]
fn ksy_deps_says_what_the_types_of_every_description_depend_on() {
    let dir = Directory::of(TWO);
    // Types: `one`, `item`, `node`, `list`, `good`. To types: the field
    // `chain`, `next`, `head`, two cases and one `sizeof`. To enums: the field
    // `kind` and two labels. `node` and `list` refer to each other, and `list`
    // uses the order of the root. Alone: `one`, `item` and `good`, but `one`
    // depends on `node`, which is not. The chain: `one`, then `node` and
    // `list` together.
    let expected = "\
# What the types of descriptions depend on

- Source: somewhere
- Descriptions: 2
- Read: 2
- Types: 5
- References to types: 6
- References to enums: 3
- Names that name nothing: 0
- Types that can be read alone: 3
- Of which all they depend on can be too: 2
- Components of more than one type: 1
- Longest chain of components: 2

A type is counted with the description that declares it: with those each
description imports, 6 types were looked at. A type can be read alone
when its own text uses neither `_parent` nor `_root` (a root is its own
`_root`), it has no parameter, and it inherits no byte order, bit order
or encoding that it uses. Descriptions that import each other find the
same component: it is listed once.

## References

| Made by | Count |
|---|---:|
| Type of a field of the sequence | 3 |
| Type of an instance | 0 |
| Case of a switch | 2 |
| Type of a parameter | 0 |
| `.as<...>` | 0 |
| `sizeof<...>` or `bitsizeof<...>` | 1 |
| Enum of a field, instance or parameter | 1 |
| `enum::label` | 2 |

## Components of more than one type

| Description | Size | Types |
|---|---:|---|
| `a/one.ksy` | 2 | `one::list`, `one::node` |
";
    assert_eq!(printed(&dir, "ksy-deps", 0), expected);
    // A name of nothing fails the whole, and so does what is not read.
    dir.write(
        "read/a/bad.ksy",
        "meta: {id: lost}\nseq: [{id: a, type: gone}]\n",
    );
    let out = printed(&dir, "ksy-deps", 1);
    assert!(
        out.contains("| `a/bad.ksy` | `lost` | Type of a field of the sequence | `gone` |\n"),
        "{out}"
    );
    dir.write("read/a/bad.ksy", BAD);
    let out = printed(&dir, "ksy-deps", 1);
    assert!(
        out.ends_with(&(SISE.replace("not read: ", "") + "\n")),
        "{out}"
    );
}

/// `read` asks for a description that `small` and `large` both have, with one
/// type and with two; `inside` asks for it and has it.
const ASKS: &str = "\
== read/main.ksy
meta: {id: main, imports: [/common/shared]}
seq: [{id: a, type: shared}]
== inside/main.ksy
meta: {id: main, imports: [/common/shared]}
seq: [{id: a, type: shared}]
== inside/common/shared.ksy
meta: {id: shared}
seq: [{id: a, type: u1}]
== small/common/shared.ksy
meta: {id: shared}
seq: [{id: a, type: u1}]
== large/common/shared.ksy
meta: {id: shared}
seq: [{id: a, type: u1}, {id: b, type: inner}]
types: {inner: {seq: [{id: c, type: u1}]}}
== empty/unrelated.ksy
meta: {id: unrelated}
";

/// How many types a command says that `main` has with what it imports, or why
/// it is not read.
fn types(dir: &Directory, name: &str, args: &str) -> String {
    let (code, out, err) = run(dir, name, &args.split_whitespace().collect::<Vec<_>>());
    assert_eq!(err, "", "{name} {args}");
    let after = |start: &str| {
        out.lines()
            .find_map(|line| line.strip_prefix(start))
            .map(str::to_string)
    };
    let not_read = after("| `main.ksy` | not read: ")
        .or(after("| `main.ksy` | | | | not read: "))
        .or(after("| `main.ksy` | import/").map(|why| "import/".to_string() + &why));
    if let Some(why) = not_read {
        assert_eq!(code, i32::from(name != "ksy-lower"), "{name} {args}");
        return why.trim_end_matches(" |").into();
    }
    assert_eq!(code, 0, "{name} {args}");
    let line = after("| `main.ksy` | ")
        .or(after("- Types hashed: "))
        .or(after("description imports, "))
        .unwrap();
    line.split(' ').next().unwrap().into()
}

#[test]
fn an_import_is_found_in_the_directories_of_the_option() {
    let dir = Directory::of(ASKS);
    let lines = "
        # Without the option, the directory read is the only one.
        read => import/not found: /common/shared
        read somewhere => import/not found: /common/shared
        # The option before, between or after the other arguments.
        -I small read somewhere => 2
        read -I small somewhere => 2
        read somewhere -I small => 2
        -I large read => 3
        # The first directory given that has it. One that does not is passed
        # over.
        -I small -I large read => 2
        -I large -I small read => 3
        -I large read -I small => 3
        -I read -I large read => 3
        ";
    for name in ["ksy-lower", "ksy-store", "ksy-deps"] {
        table(lines, |cells| types(&dir, name, cells[0]));
    }
    // Its own directory has it: that is where it is found without the option,
    // and with one that does not have it. A directory of the option that has
    // it comes first, wherever it is written.
    table(
        "
        inside => 2
        -I empty inside => 2
        -I large inside => 3
        inside -I large => 3
        ",
        |cells| types(&dir, "ksy-lower", cells[0]),
    );
    // The descriptions of the option's directories are not in the report.
    let (_, report, _) = run(&dir, "ksy-lower", &["-I", "large", "-I", "empty", "inside"]);
    assert!(
        report.contains("- Descriptions read: 2\n")
            && report.contains("| `common/shared.ksy` | 1 | 1 | 0 | |\n")
    );
    assert!(!report.contains("unrelated"), "{report}");
    // The option changes nothing for what reads each description alone.
    for name in ["ksy-import", "ksy-scan"] {
        let alone = printed(&dir, name, 0);
        for args in [
            "-I small read somewhere",
            "read -I large somewhere -I small",
            "read somewhere -I read",
        ] {
            let args: Vec<&str> = args.split(' ').collect();
            assert_eq!(
                run(&dir, name, &args),
                (0, alone.clone(), String::new()),
                "{args:?}"
            );
        }
    }
}

#[test]
fn what_no_command_takes_is_told_by_each() {
    let dir = Directory::of(ASKS);
    for (name, _) in COMMANDS {
        let usage = format!("usage: {name} [-I <directory>]... <directory> [where it came from]\n");
        // The directory of the option, and none to read, is no use either.
        for args in ["", "read -I", "-I", "read somewhere -I small -I", "-I read"] {
            let args: Vec<&str> = args.split_whitespace().collect();
            assert_eq!(
                run(&dir, name, &args),
                (2, String::new(), usage.clone()),
                "{name} {args:?}"
            );
        }
        // A directory that cannot be listed, of the option or to read.
        for (args, not_listed) in [
            ("missing", "missing"),
            ("-I small missing", "missing"),
            ("-I missing read", "missing"),
            ("-I read/main.ksy read", "read/main.ksy"),
            ("read -I small -I missing", "missing"),
        ] {
            let (code, out, err) = run(&dir, name, &args.split(' ').collect::<Vec<_>>());
            assert_eq!((code, out.as_str()), (1, ""), "{name} {args}");
            assert!(
                err.starts_with(&format!("{not_listed}: ")) && err.lines().count() == 1,
                "{name} {args}: {err}"
            );
        }
    }
}
