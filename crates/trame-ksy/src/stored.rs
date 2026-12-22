//! What storing a description and reading it back gives: the measure of
//! the first step of phase 1 (brief, section 11.1).

use std::collections::BTreeSet;
use std::fmt::Write;

use trame_core::hash::Hash;
use trame_core::model::Library;
use trame_core::model::hash::Hashes;
use trame_core::model::store;
use trame_core::model::tree::Tree;

use crate::load::LoadError;

/// What became of one description, stored then read back.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Kept {
    /// How many bytes its stored form takes, with what it imports.
    pub bytes: usize,
    /// The hash of each of its types, those it imports included.
    pub types: Vec<Hash>,
    /// Why it did not come back the same, when it did not.
    pub lost: Option<String>,
}

/// Stores a library, reads it back and compares.
pub fn keep(library: &Library) -> Kept {
    let bytes = store::to_bytes(library);
    let lost = match store::parse(&bytes) {
        Err(error) => Some(format!("not read back: {error}")),
        Ok(back) => differs(library, &bytes, &back).map(str::to_string),
    };
    Kept {
        bytes: bytes.len(),
        types: hashes(library),
        lost,
    }
}

/// The hash of each type of a library.
fn hashes(library: &Library) -> Vec<Hash> {
    let tree = Tree::new(library);
    let hashes = Hashes::of(&tree);
    (0..tree.nodes().len()).map(|ty| hashes.get(ty)).collect()
}

/// Why a library read back is not the one that was stored as these bytes:
/// by the hash of a type, by anything else the model holds, which is more
/// than the hashes cover, or by the bytes it is written to in its turn.
fn differs(library: &Library, bytes: &[u8], back: &Library) -> Option<&'static str> {
    if hashes(back) != hashes(library) {
        return Some("read back with other hashes");
    }
    if back != library {
        return Some("read back as another description");
    }
    if store::to_bytes(back) != bytes {
        return Some("written again otherwise");
    }
    None
}

/// The report, in Markdown, and whether every description came back the
/// same.
pub fn render(outcomes: &[(String, Result<Kept, LoadError>)], source: &[String]) -> (String, bool) {
    let kept: Vec<&Kept> = outcomes
        .iter()
        .flat_map(|(_, one)| one.as_ref().ok())
        .collect();
    let same = kept.iter().filter(|one| one.lost.is_none()).count();
    let types: Vec<Hash> = kept
        .iter()
        .flat_map(|one| one.types.iter().copied())
        .collect();
    let distinct: BTreeSet<Hash> = types.iter().copied().collect();
    let bytes: usize = kept.iter().map(|one| one.bytes).sum();
    let mut out = String::from("# Descriptions stored and read back\n\n");
    for line in source {
        writeln!(out, "- {line}").unwrap();
    }
    writeln!(out, "- Descriptions: {}", outcomes.len()).unwrap();
    writeln!(
        out,
        "- Stored and read back the same, hashes included: {same}"
    )
    .unwrap();
    writeln!(out, "- Not the same: {}", kept.len() - same).unwrap();
    writeln!(out, "- Not read: {}", outcomes.len() - kept.len()).unwrap();
    writeln!(out, "- Bytes stored: {bytes}").unwrap();
    writeln!(out, "- Types hashed: {}", types.len()).unwrap();
    writeln!(out, "- Distinct hashes: {}", distinct.len()).unwrap();
    out.push_str(
        "\nA description is stored with those it imports, so their bytes and their\n\
         types are counted once for each description that imports them.\n",
    );
    let failed: Vec<(&str, String)> = outcomes
        .iter()
        .filter_map(|(name, one)| match one {
            Ok(Kept { lost: None, .. }) => None,
            Ok(Kept {
                lost: Some(why), ..
            }) => Some((name.as_str(), why.clone())),
            // As the other reports say it: no path, which is not the same
            // from one machine to the next.
            Err(LoadError { error, .. }) => {
                let why = format!("not read: {}: {}", error.construct, error.msg);
                Some((name.as_str(), why))
            }
        })
        .collect();
    if !failed.is_empty() {
        out.push_str("\n## Not the same\n\n| Description | Why |\n|---|---|\n");
        for (name, why) in &failed {
            let why = why.replace('|', "\\|").replace(['\n', '\r'], " ");
            writeln!(out, "| `{name}` | {why} |").unwrap();
        }
    }
    (out, failed.is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::import::import;

    fn library(text: &str) -> Library {
        Library::alone(import(text).unwrap())
    }

    const TWO: &str = "meta:\n  id: two\nseq:\n  - id: a\n    type: one\n  - id: b\n    type: one\n\
        types:\n  one:\n    seq:\n      - id: x\n        type: u1\n";

    #[test]
    fn a_description_comes_back_the_same_with_a_hash_for_each_type() {
        let kept = keep(&library(TWO));
        assert_eq!(kept.lost, None);
        assert_eq!(kept.types.len(), 2);
        assert_ne!(kept.types[0], kept.types[1]);
        assert_eq!(kept.bytes, store::to_bytes(&library(TWO)).len());
    }

    #[test]
    fn each_way_of_not_coming_back_the_same_is_told() {
        let stored = library(TWO);
        let bytes = store::to_bytes(&stored);
        assert_eq!(differs(&stored, &bytes, &stored), None);

        // Another field: the hash of its type says so.
        let other = library(&TWO.replace("type: u1", "type: u2"));
        let why = differs(&stored, &bytes, &other);
        assert_eq!(why, Some("read back with other hashes"));

        // Another name for a type, which no hash covers.
        let mut renamed = stored.clone();
        renamed.roots[0].id = "deux".into();
        assert_eq!(hashes(&renamed), hashes(&stored));
        let why = differs(&stored, &bytes, &renamed);
        assert_eq!(why, Some("read back as another description"));

        // The same library from bytes that are not its writing.
        let why = differs(&stored, &bytes[1..], &stored);
        assert_eq!(why, Some("written again otherwise"));
    }

    #[test]
    fn what_cannot_be_read_back_is_said_and_fails_the_report() {
        // A model built by hand with a name that is no name: the stored
        // form says it writes what its reader refuses.
        let mut broken = library(TWO);
        broken.roots[0].seq[0].cond = Some(trame_core::expr::Expr::Name("no name".into()));
        let lost = keep(&broken).lost.expect("not read back");
        assert!(lost.starts_with("not read back: an expression"), "{lost}");

        let good = keep(&library(TWO));
        let other = Kept {
            lost: Some("why | so\nand so".into()),
            ..good.clone()
        };
        let outcomes = [
            ("a.ksy".to_string(), Ok(good)),
            ("b.ksy".to_string(), Ok(other)),
        ];
        let (report, same) = render(&outcomes, &["Source: here".to_string()]);
        assert!(!same);
        let bytes = store::to_bytes(&library(TWO)).len();
        let expected = format!(
            "\
# Descriptions stored and read back

- Source: here
- Descriptions: 2
- Stored and read back the same, hashes included: 1
- Not the same: 1
- Not read: 0
- Bytes stored: {}
- Types hashed: 4
- Distinct hashes: 2

A description is stored with those it imports, so their bytes and their
types are counted once for each description that imports them.

## Not the same

| Description | Why |
|---|---|
| `b.ksy` | why \\| so and so |
",
            2 * bytes
        );
        assert_eq!(report, expected);
    }
}
