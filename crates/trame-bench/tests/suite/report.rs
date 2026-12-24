//! The report of the `suite` command: the outcome of each specification,
//! what is counted, and how the command ends.

use std::fs;
use std::process::Command;

use trame_bench::suite::{Outcome, render};

use crate::{BYTE, Suite, asserts, found, joined, refused, row_of};

/// The lines of a report under a title, to the next title.
fn part<'r>(report: &'r str, title: &str) -> Vec<&'r str> {
    let title = format!("## {title}");
    let from = report.lines().skip_while(|line| *line != title).skip(1);
    let lines: Vec<&str> = from.take_while(|line| !line.starts_with("## ")).collect();
    assert!(!lines.is_empty(), "no {title:?} in:\n{report}");
    lines
}

/// One specification of each outcome, but two engines that disagree, which
/// takes a fault in one of them.
fn one_of_each() -> Suite {
    let suite = Suite::new();
    let valid = "seq:\n  - {id: x, type: u1, valid: 1}\n";
    suite
        .add("a_pass", BYTE, &[1], &asserts(&[("x", "1")]))
        .add("b_fail", BYTE, &[1], &asserts(&[("x", "1"), ("x", "2")]))
        .add(
            "c_refused",
            "  ks-opaque-types: true\nseq:\n  - {id: x, size: 1, process: 'mine([])'}\n  \
             - {id: y, type: gone}\n  - {id: w, size: y._io.size}\n  \
             - {id: z, size: 1, process: 'mine([])'}\n",
            &[1],
            &asserts(&[("x", "1")]),
        )
        .add("d_no_match", valid, &[2], &asserts(&[("x", "2")]))
        .add(
            "e_left",
            BYTE,
            &[1],
            &asserts(&[("x", "1"), ("x.to_x", "1")]),
        )
        .add("f_error", valid, &[2], "exception: NotOne\n")
        .add(
            "g_no_error",
            &format!("{BYTE}instances:\n  z: {{pos: 0, size: 1, process: 'mine([])'}}\n"),
            &[2],
            "exception:\n  type: NotOne\n  message: it is two\n",
        )
        .add(
            "h_gives_up",
            &format!(
                "{BYTE}  - {{id: y, size: me.x}}\ninstances:\n  me: {{pos: 0, type: h_gives_up}}\n"
            ),
            &[1],
            &asserts(&[("x", "1")]),
        )
        .add("i_wrong", BYTE, &[1], "skip: true\n")
        .add("j_nothing_said", BYTE, &[1], "");
    fs::remove_file(suite.0.join("src/j_nothing_said.bin")).unwrap();
    suite.write("spec/ks/notes.txt", "not a specification");
    suite
}

#[test]
fn each_specification_has_one_outcome() {
    let suite = one_of_each();
    let rows = suite.rows();
    let outcomes: Vec<(&str, String, bool)> = rows
        .iter()
        .map(|row| (row.name.as_str(), row.outcome.to_string(), row.stands()))
        .collect();
    let expected = [
        ("a_pass", "passes", true),
        ("b_fail", "fails", false),
        ("c_refused", "refused", true),
        ("d_no_match", "does not match", false),
        ("e_left", "not judged", true),
        ("f_error", "passes", true),
        ("g_no_error", "error expected, none given", false),
        ("h_gives_up", "the engines give up", false),
        ("i_wrong", "specification not read", false),
        ("j_nothing_said", "specification not read", false),
    ];
    assert_eq!(outcomes, expected.map(|(a, b, c)| (a, b.to_string(), c)));

    let refused = Outcome::Refused(vec![
        "expr/more than members of a type that is not defined".into(),
        "process/argument that is an empty list".into(),
    ]);
    assert_eq!(rows[2].outcome, refused);
    let why = "at byte 1, after x: a check does not hold".to_string();
    assert_eq!(rows[3].outcome, Outcome::NoMatch(why.clone()));
    assert_eq!(rows[5].outcome, Outcome::Passes(Some(why)));
    assert_eq!(rows[5].error.as_deref(), Some("NotOne"));
    assert_eq!(rows[6].unread, ["g_no_error/z"]);
    let wrong = "line 3: `skip`: unknown key".to_string();
    assert_eq!(rows[8].outcome, Outcome::Unreadable(wrong));
    let missing = matches!(&rows[9].outcome, Outcome::Unreadable(why) if why.starts_with("j_nothing_said.bin: "));
    assert!(missing, "{:?}", rows[9]);

    // The bytes are read and nothing is said of them.
    suite.write("src/j_nothing_said.bin", [1]);
    assert_eq!(suite.rows()[9].outcome, Outcome::Passes(None));
    // A description that is not there is not one that is refused.
    fs::remove_file(suite.0.join("formats/j_nothing_said.ksy")).unwrap();
    let missing = &suite.rows()[9].outcome;
    assert!(
        matches!(missing, Outcome::Unreadable(why) if why.starts_with("j_nothing_said.ksy: ")),
        "{missing:?}"
    );
}

#[test]
fn the_report_has_every_part_and_no_place_of_the_machine() {
    let suite = one_of_each();
    let rows = suite.rows();
    let report = render(&rows, &["Source: a test".to_string()]);
    for line in [
        "- Source: a test",
        "- Specifications: 10",
        "- Asserts judged on bytes that were read: 5, of which 3 hold",
        "- Asserts that the data alone does not settle: 1, of which the engines confirm 0",
        "| fails | 1 |",
        "| passes | 2 |",
        "| the engines disagree | 0 |",
        "| `process/argument that is an empty list` | 1 | 0 |",
        "| `expr/more than members of a type that is not defined` | 1 | 0 |",
        "| `b_fail` | `x` | `1` | `2` | - |",
        "- `d_no_match`: does not match: at byte 1, after x: a check does not hold",
        "- `i_wrong`: specification not read: line 3: `skip`: unknown key",
        "- `g_no_error`: `NotOne: it is two`; left unread: `g_no_error/z`",
        "| `f_error` | `NotOne` | at byte 1, after x: a check does not hold |",
        "| `` evaluator: no `to_x` on int `` | 1 | 1 |",
        "| `a_pass` | passes | 1 of 1 | 0 |  |",
        "| `b_fail` | fails | 1 of 2 | 0 |  |",
        "| `c_refused` | refused | - | 0 | `expr/more than members of a type that is not defined`, \
         `process/argument that is an empty list` |",
        "| `e_left` | not judged | 1 of 2 | 0 | evaluator: no `to_x` on int |",
    ] {
        assert!(
            report.lines().any(|one| one == line),
            "missing {line:?} in:\n{report}"
        );
    }
    let gives_up = "- `h_gives_up`: the engines give up: ";
    assert!(report.contains(gives_up), "{report}");
    assert!(!report.contains(suite.0.to_str().unwrap()), "{report}");
    assert_eq!(
        report,
        render(&suite.rows(), &["Source: a test".to_string()])
    );

    // A value that only the evaluator works out is counted, with why.
    let suite = Suite::new();
    suite.add("joined", &joined(), &[1], &asserts(&[("many", "65")]));
    let report = render(&suite.rows(), &[]);
    let start = "| `joined` | passes | 1 of 1 | 1 | `expr/";
    assert!(report.lines().any(|one| one.starts_with(start)), "{report}");

    let empty = render(&[], &[]);
    assert_eq!(empty.matches("None.").count(), 7, "{empty}");
}

#[test]
fn what_keeps_the_engines_from_a_value_is_counted_once_for_each_assert() {
    let said = [("many", "65"), ("many", "65")];
    let row = row_of(&joined(), &[1], &said);
    let named = |one| {
        let names = refused(one).into_iter();
        names.map(|name| format!("`{name}`")).collect::<Vec<_>>()
    };
    let names = named(&row.asserts[0]);
    assert_eq!(named(&row.asserts[1]), names, "{row:?}");
    let report = render(&[row], &[]);
    let counted = part(&report, "Computed values that no engine works out");
    // In one specification, for two asserts.
    for name in names {
        let line = format!("| {name} | 1 | 2 |");
        assert!(counted.contains(&line.as_str()), "{line:?} in:\n{report}");
    }
}

#[test]
fn a_failure_says_what_kept_the_engines_from_its_value() {
    let row = row_of(&joined(), &[1], &[("many", "2")]);
    assert_eq!(found(&row.asserts[0]), "65");
    let names = refused(&row.asserts[0]).join("`, `");
    let report = render(&[row], &[]);
    let line = format!("| `t` | `many` | `65` | `2` | cannot say: `{names}` |");
    let failures = part(&report, "Failures");
    assert!(failures.contains(&line.as_str()), "{line:?} in:\n{report}");
}

#[test]
fn an_error_that_did_not_come_is_named_in_the_row_of_its_specification() {
    let said = "exception:\n  type: NotOne\n  message: it is two\n";
    let row = Suite::new().add("t", BYTE, &[2], said).row();
    assert_eq!(row.outcome, Outcome::NoError, "{row:?}");
    let report = render(&[row], &[]);
    let line = "| `t` | error expected, none given | - | 0 | `NotOne: it is two` |";
    let rows = part(&report, "Specifications");
    assert!(rows.contains(&line), "{line:?} in:\n{report}");
}

#[test]
fn the_command_reports_and_ends_as_it_says() {
    let run = |args: &[&str]| {
        let out = Command::new(env!("CARGO_BIN_EXE_suite"))
            .args(args)
            .output();
        let out = out.unwrap();
        let text = |bytes| String::from_utf8(bytes).unwrap();
        (out.status.code(), text(out.stdout), text(out.stderr))
    };
    let suite = one_of_each();
    let root = suite.0.to_str().unwrap();
    let (code, report, _) = run(&[root, "here"]);
    assert_eq!(code, Some(1));
    assert_eq!(report, render(&suite.rows(), &["Source: here".to_string()]));

    // What is refused and what is not judged is work left, not a failure.
    for name in [
        "b_fail",
        "d_no_match",
        "g_no_error",
        "h_gives_up",
        "i_wrong",
        "j_nothing_said",
    ] {
        fs::remove_file(suite.0.join(format!("spec/ks/{name}.kst"))).unwrap();
    }
    let (code, report, _) = run(&[root]);
    assert_eq!(code, Some(0), "{report}");
    assert!(report.contains("\n- Specifications: 4\n"), "{report}");

    // A directory for imports is given anywhere, and changes nothing here.
    for args in [&["-I", root, root][..], &[root, "-I", root]] {
        let (code, again, _) = run(args);
        assert_eq!((code, &again), (Some(0), &report), "{args:?}");
    }

    let nowhere = "/nowhere/at/all";
    for args in [
        &[][..],
        &[root, "here", "more"],
        &[nowhere],
        &[root, "-I"],
        &["-I", root],
        &["-I", nowhere, root],
    ] {
        let (code, report, error) = run(args);
        assert_eq!((code, report.as_str()), (Some(2), ""), "{args:?}");
        assert!(!error.is_empty(), "{args:?}");
        // The directory that is not there is the one named.
        assert_eq!(error.contains(nowhere), args.contains(&nowhere), "{error}");
    }
}
