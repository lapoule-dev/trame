//! What a collection of descriptions gives, as Markdown reports: once
//! imported ([`render`]) and once lowered to plans ([`lowering`]). Each
//! says how many made it, what they hold, and what stood in the way of the
//! others, by construct. The second says too what keeps instances unread
//! in those that are lowered, and tells apart those whose first type needs
//! values for its parameters, which a report has none to give.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write;

use trame_core::lower::{Field, Lowered, NEEDS_VALUES, Reading, Unsupported};
use trame_core::model::Type;

use crate::import::ImportError;
use crate::load::LoadError;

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

/// What lowering a description gave: a plan, the constructs in the way, or
/// a description that could not be read at all.
pub type Outcome = Result<Result<Lowered, Vec<Unsupported>>, LoadError>;

/// The report for these descriptions, each with its name and what lowering
/// it gave. `source` lines say where the descriptions came from.
///
/// A description whose first type has parameters is neither lowered nor
/// refused: it needs values. What else is in its way is told with it and
/// counted with nothing, since some of it may come from there being no
/// value.
pub fn lowering(outcomes: &[(String, Outcome)], source: &[String]) -> String {
    let count = |of: fn(&Outcome) -> bool| outcomes.iter().filter(|(_, one)| of(one)).count();
    let lowered = count(|one| matches!(one, Ok(Ok(_))));
    let whole = count(|one| matches!(one, Ok(Ok(plan)) if plan.unread.is_empty()));
    let share = |part: usize| 100.0 * part as f64 / outcomes.len().max(1) as f64;
    let mut out = String::from("# Descriptions lowered to plans\n\n");
    for line in source {
        writeln!(out, "- {line}").unwrap();
    }
    writeln!(out, "- Descriptions read: {}", outcomes.len()).unwrap();
    writeln!(out, "- Lowered: {lowered} ({:.1} %)", share(lowered)).unwrap();
    writeln!(
        out,
        "- Lowered with nothing left unread: {whole} ({:.1} %)",
        share(whole)
    )
    .unwrap();
    writeln!(out, "- Refused: {}", count(|one| refusals(one).is_some())).unwrap();
    // Said when there are some.
    let needing = count(needs_values);
    if needing > 0 {
        let of = "values for the parameters of their first type";
        writeln!(out, "- Needing {of}: {needing}").unwrap();
    }
    writeln!(out, "- Not read: {}", count(|one| one.is_err())).unwrap();

    // For each construct: the descriptions it is in the way of, the places
    // it is found at, and the descriptions nothing else stops.
    let mut by_construct: BTreeMap<&str, (usize, usize, usize)> = BTreeMap::new();
    for (_, outcome) in outcomes {
        let Some(refused) = refusals(outcome) else {
            continue;
        };
        let constructs = constructs_of(refused);
        for construct in &constructs {
            let entry = by_construct.entry(construct).or_default();
            entry.0 += 1;
            entry.1 += refused
                .iter()
                .filter(|one| one.construct == *construct)
                .count();
            entry.2 += usize::from(constructs.len() == 1);
        }
    }
    if !by_construct.is_empty() {
        out.push_str("\n## What stands in the way\n\n");
        out.push_str("\"Alone\" counts the descriptions that nothing else stops.\n\n");
        out.push_str("| Construct | Descriptions | Places | Alone |\n|---|---:|---:|---:|\n");
        let mut rows: Vec<_> = by_construct.into_iter().collect();
        rows.sort_by_key(|&(construct, (files, ..))| (std::cmp::Reverse(files), construct));
        for (construct, (files, places, alone)) in rows {
            writeln!(out, "| `{construct}` | {files} | {places} | {alone} |").unwrap();
        }
    }

    // For each construct, among the descriptions that are lowered: those
    // in which it keeps an instance unread, the instances it keeps, and
    // the descriptions in which it is all that keeps every unread instance.
    let mut keeping: BTreeMap<&str, (usize, usize, usize)> = BTreeMap::new();
    for (_, outcome) in outcomes {
        let Ok(Ok(plan)) = outcome else { continue };
        // What keeps each unread instance.
        let kept: Vec<BTreeSet<&str>> = plan.why_unread.iter().map(constructs_of).collect();
        let found: BTreeSet<&str> = kept.iter().flatten().copied().collect();
        for construct in &found {
            let only = |by: &BTreeSet<&str>| by.len() == 1 && by.contains(construct);
            let entry = keeping.entry(construct).or_default();
            entry.0 += 1;
            entry.1 += kept.iter().filter(|by| by.contains(construct)).count();
            entry.2 += usize::from(kept.iter().all(only));
        }
    }
    if !keeping.is_empty() {
        let alone = "the descriptions in which nothing else keeps an instance unread";
        out.push_str("\n## What keeps instances unread\n\n");
        writeln!(out, "\"Alone\" counts {alone}.\n").unwrap();
        out.push_str("| Construct | Descriptions | Instances | Alone |\n|---|---:|---:|---:|\n");
        let mut rows: Vec<_> = keeping.into_iter().collect();
        rows.sort_by_key(|&(construct, (files, ..))| (std::cmp::Reverse(files), construct));
        for (construct, (files, instances, alone)) in rows {
            writeln!(out, "| `{construct}` | {files} | {instances} | {alone} |").unwrap();
        }
    }

    out.push_str("\n## Descriptions\n\n");
    out.push_str("| Description | Rules | Fields | Instances unread | In the way |\n");
    out.push_str("|---|---:|---:|---:|---|\n");
    for (name, outcome) in outcomes {
        match outcome {
            Ok(Ok(Lowered {
                plan,
                fields,
                unread,
                why_unread,
                ..
            })) => {
                // What says that an instance was left out of a file is a
                // field of the plan and holds no data: it is not counted.
                // Nor is an instance another time, as the way to what it is.
                let data = |field: &&Field| {
                    let other = matches!(field.reading, Reading::LeftOut(_) | Reading::Same);
                    !other && field.reading != Reading::Found
                };
                let (rules, fields) = (plan.rules.len(), fields.iter().filter(data).count());
                // What keeps its unread instances, when it has some.
                let kept = constructs_of(why_unread.iter().flatten());
                let way = match kept.is_empty() {
                    true => String::new(),
                    false => format!("{} ", named(&kept)),
                };
                writeln!(
                    out,
                    "| `{name}` | {rules} | {fields} | {} | {way}|",
                    unread.len()
                )
                .unwrap();
            }
            Ok(Err(refused)) => {
                let mut constructs = constructs_of(refused);
                let mut way = Vec::new();
                if constructs.remove(NEEDS_VALUES) {
                    way.push("needs values for its parameters".to_string());
                }
                if !constructs.is_empty() {
                    way.push(named(&constructs));
                }
                writeln!(out, "| `{name}` | | | | {} |", way.join(", ")).unwrap();
            }
            Err(error) => {
                let why = format!("{}: {}", error.error.construct, error.error.msg);
                let why = why.replace('|', "\\|").replace(['\n', '\r'], " ");
                writeln!(out, "| `{name}` | | | | not read: {why} |").unwrap();
            }
        }
    }
    out
}

/// Whether the first type of a description has parameters, to which
/// nothing gives a value here.
fn needs_values(outcome: &Outcome) -> bool {
    matches!(outcome, Ok(Err(refused)) if refused.iter().any(|one| one.construct == NEEDS_VALUES))
}

/// What a description is refused for, when it is not for want of values.
fn refusals(outcome: &Outcome) -> Option<&Vec<Unsupported>> {
    let refused = outcome.as_ref().ok()?.as_ref().err()?;
    (!needs_values(outcome)).then_some(refused)
}

/// The constructs of these refusals, each once, sorted.
fn constructs_of<'a>(refused: impl IntoIterator<Item = &'a Unsupported>) -> BTreeSet<&'a str> {
    let construct = |one: &'a Unsupported| one.construct.as_str();
    refused.into_iter().map(construct).collect()
}

/// Constructs as a cell of a table names them.
fn named(constructs: &BTreeSet<&str>) -> String {
    let named: Vec<String> = constructs.iter().map(|one| format!("`{one}`")).collect();
    named.join(", ")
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
    #[test]
    fn the_lowering_report_counts_plans_and_ranks_what_is_in_the_way() {
        use crate::load::load;
        use std::fs;
        use trame_core::lower::lower;

        let dir = std::env::temp_dir().join(format!("trame-coverage-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let field = |keys: &str| format!("  - id: a\n{keys}");
        let own = "    size: 1\n    process: mine([])\n";
        let none = "    size: 1\n    process: xor([])\n";
        let files = [
            ("whole", field("    type: u1\n")),
            (
                "partly",
                field("    type: u1\ninstances:\n  far:\n    io: a\n    pos: 0\n    type: u1\n"),
            ),
            ("masked", field(&format!("{own}  - id: b\n{own}"))),
            ("both", field(&format!("{own}  - id: b\n{none}"))),
            ("zipped", field(none)),
            ("one", field(own)),
            // An instance that a file may be without: the fields that say
            // so are not counted.
            (
                "tried",
                field("    type: u1\ninstances:\n  far:\n    pos: 9\n    type: u1\n"),
            ),
            ("broken", "  - id: a\n    sise: 1 | 2\n".to_string()),
        ];
        let mut outcomes = Vec::new();
        for (name, seq) in &files {
            let path = dir.join(format!("{name}.ksy"));
            fs::write(&path, format!("meta:\n  id: {name}\nseq:\n{seq}")).unwrap();
            let outcome = load(&path, &dir).map(|library| lower(&library));
            outcomes.push((format!("{name}.ksy"), outcome));
        }
        fs::remove_dir_all(&dir).unwrap();
        let expected = "\
# Descriptions lowered to plans

- Source: somewhere
- Descriptions read: 8
- Lowered: 3 (37.5 %)
- Lowered with nothing left unread: 2 (25.0 %)
- Refused: 4
- Not read: 1

## What stands in the way

\"Alone\" counts the descriptions that nothing else stops.

| Construct | Descriptions | Places | Alone |
|---|---:|---:|---:|
| `process/argument that is an empty list` | 3 | 4 | 2 |
| `process/key of no byte` | 2 | 2 | 1 |

## What keeps instances unread

\"Alone\" counts the descriptions in which nothing else keeps an instance unread.

| Construct | Descriptions | Instances | Alone |
|---|---:|---:|---:|
| `instance/io that is not the stream of a structure` | 1 | 1 | 1 |

## Descriptions

| Description | Rules | Fields | Instances unread | In the way |
|---|---:|---:|---:|---|
| `whole.ksy` | 1 | 1 | 0 | |
| `partly.ksy` | 1 | 1 | 1 | `instance/io that is not the stream of a structure` |
| `masked.ksy` | | | | `process/argument that is an empty list` |
| `both.ksy` | | | | `process/argument that is an empty list`, `process/key of no byte` |
| `zipped.ksy` | | | | `process/key of no byte` |
| `one.ksy` | | | | `process/argument that is an empty list` |
| `tried.ksy` | 2 | 2 | 0 | |
| `broken.ksy` | | | | not read: unknown key/attribute: sise: not known |
";
        let source = ["Source: somewhere".to_string()];
        assert_eq!(lowering(&outcomes, &source), expected);

        // Nothing in the way: no table of it. Nothing read: no share.
        let report = lowering(&outcomes[..2], &[]);
        assert!(report.contains("- Lowered: 2 (100.0 %)\n"), "{report}");
        assert!(
            report.contains("- Refused: 0\n- Not read: 0\n\n## What keeps instances unread\n"),
            "{report}"
        );
        // No instance unread: no table of that either.
        let report = lowering(&outcomes[..1], &[]);
        assert!(
            report.contains("- Refused: 0\n- Not read: 0\n\n## Descriptions\n"),
            "{report}"
        );
        assert!(lowering(&[], &[]).contains("- Lowered: 0 (0.0 %)\n"));
        // A reason that would break the table is written so that it does not.
        let mut broken = outcomes.pop().unwrap();
        if let Err(error) = &mut broken.1 {
            error.error.msg = "a|b\nc".into();
        }
        let report = lowering(&[broken], &[]);
        assert!(
            report.ends_with("| not read: unknown key/attribute: sise: a\\|b c |\n"),
            "{report}"
        );
    }

    #[test]
    fn the_lowering_report_counts_what_keeps_instances_unread() {
        use trame_core::lower::lower;
        use trame_core::model::Library;

        let nowhere = "    size: 0\n    repeat: eos\n";
        let elsewhere = "    io: a\n    pos: 0\n    type: u1\n";
        let own = "    size: 1\n    process: mine([])\n";
        let nested = "        size: 1\n        process: mine([])\n";
        let inner =
            format!("types:\n  inner:\n    seq:\n      - id: b\n{nested}      - id: c\n{nested}");
        let files = [
            ("whole", String::new()),
            ("nowhere", format!("instances:\n  far:\n{nowhere}")),
            // Two instances that one construct keeps.
            (
                "twice",
                format!("instances:\n  far:\n{nowhere}  near:\n{nowhere}"),
            ),
            // Two instances, each kept by a construct of its own.
            (
                "mixed",
                format!("instances:\n  far:\n{nowhere}  near:\n{elsewhere}"),
            ),
            // One instance that two constructs keep.
            (
                "double",
                format!("instances:\n  far:\n    pos: nope\n{own}"),
            ),
            // One instance that one construct keeps, found at two places.
            (
                "inside",
                format!("instances:\n  far:\n    pos: 0\n    type: inner\n{inner}"),
            ),
            // An instance kept by what keeps the one it needs.
            (
                "needing",
                format!("instances:\n  far:\n{nowhere}  near:\n    pos: far.size\n    type: u1\n"),
            ),
            // What stops a description keeps no instance unread.
            ("zipped", format!("  - id: b\n{own}")),
        ];
        let lowered = |(name, rest): &(&str, String)| {
            let source = format!("meta:\n  id: {name}\nseq:\n  - id: a\n    type: u1\n{rest}");
            let library = Library {
                roots: vec![import(&source).unwrap()],
                imports: vec![Vec::new()],
            };
            (format!("{name}.ksy"), Ok(lower(&library)))
        };
        let outcomes: Vec<(String, Outcome)> = files.iter().map(lowered).collect();
        let expected = "\
# Descriptions lowered to plans

- Descriptions read: 8
- Lowered: 7 (87.5 %)
- Lowered with nothing left unread: 1 (12.5 %)
- Refused: 1
- Not read: 0

## What stands in the way

\"Alone\" counts the descriptions that nothing else stops.

| Construct | Descriptions | Places | Alone |
|---|---:|---:|---:|
| `process/argument that is an empty list` | 1 | 1 | 1 |

## What keeps instances unread

\"Alone\" counts the descriptions in which nothing else keeps an instance unread.

| Construct | Descriptions | Instances | Alone |
|---|---:|---:|---:|
| `instance/with no position, repeated to the end of its stream` | 4 | 6 | 3 |
| `process/argument that is an empty list` | 2 | 2 | 1 |
| `expr/name not found` | 1 | 1 | 0 |
| `instance/io that is not the stream of a structure` | 1 | 1 | 0 |

## Descriptions

| Description | Rules | Fields | Instances unread | In the way |
|---|---:|---:|---:|---|
| `whole.ksy` | 1 | 1 | 0 | |
| `nowhere.ksy` | 1 | 1 | 1 | `instance/with no position, repeated to the end of its stream` |
| `twice.ksy` | 1 | 1 | 2 | `instance/with no position, repeated to the end of its stream` |
| `mixed.ksy` | 1 | 1 | 2 | `instance/io that is not the stream of a structure`, `instance/with no position, repeated to the end of its stream` |
| `double.ksy` | 1 | 1 | 1 | `expr/name not found`, `process/argument that is an empty list` |
| `inside.ksy` | 1 | 1 | 1 | `process/argument that is an empty list` |
| `needing.ksy` | 1 | 1 | 2 | `instance/with no position, repeated to the end of its stream` |
| `zipped.ksy` | | | | `process/argument that is an empty list` |
";
        assert_eq!(lowering(&outcomes, &[]), expected);
    }
}
