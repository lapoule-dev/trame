//! The census as a Markdown report.

use std::fmt::Write;

use crate::scan::{Census, Count};

/// Groups in the order they are reported, with their titles. A group that is
/// not listed here is reported last under its own name.
const GROUPS: [(&str, &str); 13] = [
    ("spec", "Types"),
    ("meta", "Meta"),
    ("attr", "Attributes"),
    ("type", "Types of attributes"),
    ("switch case", "Types chosen by a switch"),
    ("param type", "Types of parameters"),
    ("instance", "Instances"),
    ("valid", "Validation"),
    ("process", "Processing"),
    ("encoding", "String encodings"),
    ("expr", "Expressions"),
    ("extension key", "Keys that Kaitai ignores (`-` prefix)"),
    ("unknown key", "Keys the scan does not know"),
];

/// Text for a table cell, as code.
fn cell(text: &str) -> String {
    let text = text.replace('|', "\\|").replace(['\n', '\r'], " ");
    // A backtick inside needs a longer fence.
    if text.contains('`') {
        format!("`` {text} ``")
    } else {
        format!("`{text}`")
    }
}

/// The start of a long text, with its full length.
fn shorten(text: &str) -> String {
    const KEEP: usize = 80;
    let length = text.chars().count();
    if length <= KEEP {
        return text.to_string();
    }
    let start: String = text.chars().take(KEEP).collect();
    format!("{start}... ({length} characters)")
}

fn percent(part: usize, whole: usize) -> String {
    if whole == 0 {
        "-".to_string()
    } else {
        format!("{:.1} %", 100.0 * part as f64 / whole as f64)
    }
}

/// Renders the census. `source` lines open the report and say where the
/// descriptions came from.
pub fn render(census: &Census, source: &[String]) -> String {
    let mut out = String::new();
    let w = &mut out;
    let parsed = census.expressions - census.rejected.len();

    writeln!(
        w,
        "# Construct usage in a collection of `.ksy` descriptions\n"
    )
    .unwrap();
    for line in source {
        writeln!(w, "- {line}").unwrap();
    }
    writeln!(w, "- Descriptions read: {}", census.files).unwrap();
    writeln!(
        w,
        "- Files that are not a readable YAML document: {}",
        census.unreadable.len()
    )
    .unwrap();
    writeln!(
        w,
        "- Expressions: {}, of which trame's parser reads {} ({})",
        census.expressions,
        parsed,
        percent(parsed, census.expressions)
    )
    .unwrap();
    writeln!(w, "\n\"Files\" counts descriptions that use a construct at least once; \"uses\" counts every occurrence.").unwrap();

    let mut groups: Vec<&str> = GROUPS.iter().map(|(key, _)| *key).collect();
    for construct in census.constructs.keys() {
        let group = construct.split_once('/').map_or("", |(group, _)| group);
        if !groups.contains(&group) {
            groups.push(group);
        }
    }
    for group in groups {
        let mut rows: Vec<(&str, Count)> = census
            .constructs
            .iter()
            .filter_map(|(name, count)| match name.split_once('/') {
                Some((g, label)) if g == group => Some((label, *count)),
                None if group.is_empty() => Some((name.as_str(), *count)),
                _ => None,
            })
            .collect();
        if rows.is_empty() {
            continue;
        }
        rows.sort_by(|a, b| (b.1.files, b.1.uses, a.0).cmp(&(a.1.files, a.1.uses, b.0)));
        let title = GROUPS
            .iter()
            .find(|(key, _)| *key == group)
            .map_or(group, |(_, title)| title);
        writeln!(w, "\n## {title}\n").unwrap();
        writeln!(w, "| Construct | Files | Share | Uses |").unwrap();
        writeln!(w, "|---|---:|---:|---:|").unwrap();
        for (label, count) in rows {
            let share = percent(count.files, census.files);
            writeln!(
                w,
                "| {} | {} | {share} | {} |",
                cell(label),
                count.files,
                count.uses
            )
            .unwrap();
        }
    }

    writeln!(w, "\n## Expressions trame's parser refuses\n").unwrap();
    if census.rejected.is_empty() {
        writeln!(w, "None.").unwrap();
    } else {
        writeln!(w, "| File | Line | Key | Expression | Error |").unwrap();
        writeln!(w, "|---|---:|---|---|---|").unwrap();
        for r in &census.rejected {
            let (file, key, text) = (cell(&r.file), cell(&r.key), cell(&shorten(&r.text)));
            writeln!(w, "| {file} | {} | {key} | {text} | {} |", r.line, r.error).unwrap();
        }
    }

    if !census.unreadable.is_empty() {
        writeln!(w, "\n## Unreadable files\n").unwrap();
        for (file, reason) in &census.unreadable {
            writeln!(w, "- {}: {reason}", cell(file)).unwrap();
        }
    }

    writeln!(w, "\n## Licences of the descriptions\n").unwrap();
    writeln!(w, "| `meta.license` | Files |").unwrap();
    writeln!(w, "|---|---:|").unwrap();
    let mut licences: Vec<_> = census.licences.iter().collect();
    licences.sort_by(|a, b| (b.1, a.0).cmp(&(a.1, b.0)));
    for (licence, files) in licences {
        writeln!(w, "| {} | {files} |", cell(licence)).unwrap();
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn renders_every_part() {
        let mut census = Census::default();
        census.add("a.ksy", "meta: {id: a, license: MIT}\nseq:\n  - {id: x, type: u1, if: 'a | b'}\n  - {id: y, size: 1 +}\nodd: 1\n");
        census.add("b.ksy", "seq:\n  - {id: x, type: u1}\n");
        census.add("c.ksy", "seq: [");
        let report = render(&census, &["Source: a test".to_string()]);

        for line in [
            "- Source: a test",
            "- Descriptions read: 2",
            "- Files that are not a readable YAML document: 1",
            "- Expressions: 2, of which trame's parser reads 1 (50.0 %)",
            "| `integer, one byte` | 2 | 100.0 % | 2 |",
            "| `operator: \\|` | 1 | 50.0 % | 1 |",
            "| `type: odd` | 1 | 50.0 % | 1 |",
            "| `a.ksy` | 4 | `size` | `1 +` | unexpected end of expression at offset 3 |",
            "| `MIT` | 1 |",
            "| `(none)` | 1 |",
        ] {
            assert!(
                report.lines().any(|l| l == line),
                "missing {line:?} in:\n{report}"
            );
        }
        assert!(report.contains("- `c.ksy`: "));
        // Sorted by files, then uses: the construct in both files comes first.
        let seq = report.find("| `seq` | 2 |").unwrap();
        assert!(seq < report.find("## Attributes").unwrap());
        assert!(report.find("## Types\n").unwrap() < report.find("## Expressions\n").unwrap());
    }

    #[test]
    fn an_unlisted_group_is_still_reported() {
        let mut census = Census {
            files: 1,
            ..Census::default()
        };
        census
            .constructs
            .insert("novel/thing".into(), Count { files: 1, uses: 3 });
        census
            .constructs
            .insert("bare".into(), Count { files: 1, uses: 1 });
        let report = render(&census, &[]);
        assert!(report.contains("\n## novel\n"));
        assert!(report.contains("| `thing` | 1 | 100.0 % | 3 |"));
        assert!(report.contains("| `bare` | 1 | 100.0 % | 1 |"));
    }

    #[test]
    fn rows_are_ordered_by_files_then_uses_then_name() {
        let mut census = Census {
            files: 2,
            ..Census::default()
        };
        for (name, files, uses) in [("a", 1, 9), ("b", 2, 2), ("c", 2, 5), ("d", 2, 5)] {
            census
                .constructs
                .insert(format!("spec/{name}"), Count { files, uses });
        }
        let report = render(&census, &[]);
        let at = |name: &str| report.find(&format!("| `{name}` |")).unwrap();
        assert!(
            at("c") < at("d") && at("d") < at("b") && at("b") < at("a"),
            "{report}"
        );
    }

    #[test]
    fn cells_cannot_break_the_table() {
        assert_eq!(cell("a|b"), "`a\\|b`");
        assert_eq!(cell("a`b"), "`` a`b ``");
        assert_eq!(cell("two\nlines"), "`two lines`");
        assert_eq!(shorten(&"é".repeat(80)), "é".repeat(80));
        assert_eq!(
            shorten(&"é".repeat(81)),
            format!("{}... (81 characters)", "é".repeat(80))
        );
    }
}
