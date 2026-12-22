//! What a collection of descriptions gives once imported, as a Markdown
//! report: how many were imported, what they hold, and each one that was
//! refused with the construct at fault.

use std::collections::BTreeMap;
use std::fmt::Write;

use trame_core::model::Type;

use crate::import::ImportError;

/// The report for these descriptions, each with its name and what importing
/// it gave. `source` lines say where the descriptions came from.
pub fn render(outcomes: &[(String, Result<Type, ImportError>)], source: &[String]) -> String {
    let imported: Vec<&Type> = outcomes
        .iter()
        .filter_map(|(_, outcome)| outcome.as_ref().ok())
        .collect();
    let refused: Vec<(&str, &ImportError)> = outcomes
        .iter()
        .filter_map(|(name, outcome)| Some((name.as_str(), outcome.as_ref().err()?)))
        .collect();
    let mut out = String::from("# Descriptions imported into the model\n\n");
    for line in source {
        writeln!(out, "- {line}").unwrap();
    }
    let share = 100.0 * imported.len() as f64 / outcomes.len().max(1) as f64;
    writeln!(out, "- Descriptions read: {}", outcomes.len()).unwrap();
    writeln!(out, "- Imported: {} ({share:.1} %)", imported.len()).unwrap();
    writeln!(out, "- Refused: {}", refused.len()).unwrap();

    let types: Vec<&Type> = imported.iter().flat_map(|ty| ty.all()).collect();
    let count = |of: fn(&Type) -> usize| types.iter().map(|ty| of(ty)).sum::<usize>();
    let rows = [
        ("Types", types.len()),
        ("Fields read in order", count(|ty| ty.seq.len())),
        ("Instances", count(|ty| ty.instances.len())),
        ("Parameters", count(|ty| ty.params.len())),
        ("Enums", count(|ty| ty.enums.len())),
        (
            "Values of enums",
            count(|ty| ty.enums.iter().map(|one| one.values.len()).sum()),
        ),
    ];
    out.push_str("\n## What was imported\n\n| | Count |\n|---|---:|\n");
    for (what, count) in rows {
        writeln!(out, "| {what} | {count} |").unwrap();
    }
    if refused.is_empty() {
        return out;
    }

    let mut by_construct: BTreeMap<&str, usize> = BTreeMap::new();
    for (_, error) in &refused {
        *by_construct.entry(&error.construct).or_default() += 1;
    }
    out.push_str("\n## Refused, by construct\n\n| Construct | Descriptions |\n|---|---:|\n");
    for (construct, files) in by_construct {
        writeln!(out, "| `{construct}` | {files} |").unwrap();
    }
    out.push_str("\n## Refused descriptions\n\n");
    out.push_str("| Description | Line | Construct | Why |\n|---|---:|---|---|\n");
    for (name, error) in refused {
        let why = error.msg.replace('|', "\\|").replace(['\n', '\r'], " ");
        let ImportError {
            line, construct, ..
        } = error;
        writeln!(out, "| `{name}` | {line} | `{construct}` | {why} |").unwrap();
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::import::import;

    #[test]
    fn the_report_counts_what_was_imported_and_names_what_was_not() {
        let good = "meta:\n  id: good\nseq:\n  - id: a\n    type: u1\n  - id: b\n    type: u1\n\
            instances:\n  c:\n    value: 1\ntypes:\n  inner:\n    params:\n      - id: p\n\
            \x20   seq:\n      - id: d\n        type: u1\n    enums:\n      e:\n        1: x\n        2: y\n";
        let bad = "meta:\n  id: bad\nseq:\n  - id: a\n    size: 1 | +\n";
        let worse = "meta:\n  id: worse\nfoo: 1\n";
        let named = |name: &str, source: &str| (name.to_string(), import(source));
        let outcomes = [
            named("dir/good.ksy", good),
            named("bad.ksy", bad),
            named("worse.ksy", worse),
            named("too.ksy", bad),
        ];
        let source = ["Source: somewhere".to_string()];
        let expected = "\
# Descriptions imported into the model

- Source: somewhere
- Descriptions read: 4
- Imported: 1 (25.0 %)
- Refused: 3

## What was imported

| | Count |
|---|---:|
| Types | 2 |
| Fields read in order | 3 |
| Instances | 1 |
| Parameters | 1 |
| Enums | 1 |
| Values of enums | 2 |

## Refused, by construct

| Construct | Descriptions |
|---|---:|
| `attr/size` | 2 |
| `unknown key/type: foo` | 1 |

## Refused descriptions

| Description | Line | Construct | Why |
|---|---:|---|---|
| `bad.ksy` | 5 | `attr/size` | `1 \\| +`: WHY |
| `worse.ksy` | 3 | `unknown key/type: foo` | not known |
| `too.ksy` | 5 | `attr/size` | `1 \\| +`: WHY |
";
        let why = match &outcomes[1].1 {
            Err(error) => error.msg.split_once(": ").unwrap().1.to_string(),
            Ok(_) => panic!("the description was imported"),
        };
        assert_eq!(render(&outcomes, &source), expected.replace("WHY", &why));

        // Nothing refused: the report stops after what was imported. Nothing
        // read: no share of nothing.
        let report = render(&outcomes[..1], &[]);
        assert!(report.contains("- Imported: 1 (100.0 %)\n- Refused: 0\n"));
        assert!(report.ends_with("| Values of enums | 2 |\n"));
        assert!(render(&[], &[]).contains("- Imported: 0 (0.0 %)\n"));
    }
}
