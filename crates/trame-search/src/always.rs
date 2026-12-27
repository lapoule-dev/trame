//! What every file shows and the description does not claim: it is told,
//! not claimed.
//!
//! A leaf of plain bytes whose views all start with the same bytes, or all
//! end with the same bytes, or are all the same bytes, says so in the
//! outline of a candidate that is kept, when it has two views at least:
//! with one view nothing is always. So does a number, or bits, that is
//! worth the same in every view, and of which nothing more is said. It is an observation on the files
//! seen. The description says nothing of it: it refuses no file, costs
//! nothing and gains nothing. A run is told as far as a constant is
//! written, [`MAX_CONSTANT`] bytes.

use serde::Serialize;

use crate::moves::{MAX_CONSTANT, Reached, ends, hex, shared, starts};
use crate::views::{Is, Leaf};

/// What the views of a leaf all show, in the files seen: plain bytes, or a
/// number or bits. The bytes are in hexadecimal.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Always {
    /// The field of the leaf: `first::nested/name`.
    pub path: String,
    /// How many views the leaf has, and in how many files.
    pub views: usize,
    pub files: usize,
    /// The bytes that every view is, when they are all the same, and no
    /// more than a constant may be.
    pub bytes: Option<String>,
    /// The bytes that every view starts with, when they are not all the
    /// same.
    pub starts_with: Option<String>,
    /// The bytes that every view ends with, when they are not all the same.
    pub ends_with: Option<String>,
    /// What every view is worth, when the leaf is a number or bits.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub worth: Option<u64>,
}

impl Always {
    /// What it says, in words: what follows the line of the leaf in an
    /// outline.
    pub(crate) fn words(&self) -> String {
        let said = [
            ("always", &self.bytes),
            ("always starts with", &self.starts_with),
            ("always ends with", &self.ends_with),
        ];
        let said = said.iter().filter_map(|(what, bytes)| {
            let bytes = bytes.as_ref()?;
            Some(format!(", {what} {bytes}"))
        });
        // A number that has to be worth something is told in the same words
        // but the last.
        let worth = self.worth.map_or_else(String::new, |worth| {
            format!(", always {worth} in the files seen")
        });
        said.collect::<String>() + &worth
    }
}

/// What the views of each leaf all show: nothing for a leaf of one view, or
/// whose views share neither their first byte nor their last. A run that is
/// longer than a constant may be is cut there, and counted.
pub(crate) fn always(leaves: &[Leaf], reached: &mut Reached) -> Vec<Always> {
    let of = |leaf: &Leaf| {
        // With one view nothing is always.
        let [first, _, ..] = &leaf.views[..] else {
            return None;
        };
        if leaf.context.is != Is::Bytes {
            let values = leaf.values()?;
            let worth = values.first().copied();
            let same = values.iter().all(|value| Some(*value) == worth);
            return same.then(|| Always {
                path: leaf.path.clone(),
                views: leaf.views.len(),
                files: leaf.files(),
                bytes: None,
                starts_with: None,
                ends_with: None,
                worth,
            });
        }
        let first = first.bytes;
        let (start, end) = (shared(leaf, starts, reached), shared(leaf, ends, reached));
        let same = leaf.views.iter().all(|view| view.bytes == first);
        let whole = same && first.len() <= MAX_CONSTANT;
        let told = |bytes: &[u8]| (!bytes.is_empty()).then(|| hex(bytes));
        let always = Always {
            path: leaf.path.clone(),
            views: leaf.views.len(),
            files: leaf.files(),
            bytes: told(first).filter(|_| whole),
            starts_with: told(&first[..start]).filter(|_| !whole),
            ends_with: told(&first[first.len() - end..]).filter(|_| !whole),
            worth: None,
        };
        let says =
            always.bytes.is_some() || always.starts_with.is_some() || always.ends_with.is_some();
        says.then_some(always)
    };
    leaves.iter().filter_map(of).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::shape::{Place, Reach};
    use crate::views::View;

    /// A leaf of this path, found once in each of these files.
    fn leaf<'f>(path: &str, files: &[&'f [u8]]) -> Leaf<'f> {
        let view = |(file, bytes): (usize, &&'f [u8])| View {
            file,
            start: 0,
            bytes,
            tag: None,
        };
        Leaf {
            path: path.into(),
            place: Place {
                types: Vec::new(),
                attr: 0,
            },
            reach: Reach::ToEnd,
            room: false,
            tag: None,
            cases: 0,
            context: crate::views::Context::default(),
            determined: 0.0,
            two_places: false,
            views: files.iter().enumerate().map(view).collect(),
        }
    }

    /// What is told of one leaf found in these files.
    fn told(files: &[&[u8]]) -> Option<Always> {
        let mut all = always(&[leaf("null/f0", files)], &mut Reached::default());
        assert!(all.len() <= 1);
        all.pop()
    }

    #[test]
    fn what_the_views_all_start_with_and_end_with_is_told() {
        let both = told(&[b"\xff\xd8abc\xff\xd9", b"\xff\xd8x\xd9"]).unwrap();
        let expected = Always {
            path: "null/f0".into(),
            views: 2,
            files: 2,
            bytes: None,
            starts_with: Some("ff d8".into()),
            ends_with: Some("d9".into()),
            worth: None,
        };
        assert_eq!(both, expected);
        assert_eq!(
            both.words(),
            ", always starts with ff d8, always ends with d9"
        );
        // The start alone, and the end alone.
        let start = told(&[b"abc", b"abd", b"ab"]).unwrap();
        assert_eq!(
            (start.starts_with.as_deref(), &start.ends_with),
            (Some("61 62"), &None)
        );
        assert_eq!(start.words(), ", always starts with 61 62");
        let end = told(&[b"xbc", b"ybc"]).unwrap();
        assert_eq!(
            (&end.starts_with, end.ends_with.as_deref()),
            (&None, Some("62 63"))
        );
        assert_eq!(end.words(), ", always ends with 62 63");
        // Views that are in one file count as views.
        let mut twice = leaf("null/f0", &[b"abc", b"abd"]);
        twice.views[1].file = 0;
        let twice = always(&[twice], &mut Reached::default());
        assert_eq!((twice[0].views, twice[0].files), (2, 1));
    }

    #[test]
    fn views_that_are_all_the_same_bytes_are_told_whole() {
        let same = told(&[b"\xff\xd8", b"\xff\xd8", b"\xff\xd8"]).unwrap();
        assert_eq!(same.bytes.as_deref(), Some("ff d8"));
        assert_eq!((&same.starts_with, &same.ends_with), (&None, &None));
        assert_eq!(same.words(), ", always ff d8");
        // One that is shorter is not the same: it starts as the others.
        let shorter = told(&[b"\xff\xd8", b"\xff", b"\xff\xd8"]).unwrap();
        assert_eq!(shorter.bytes, None);
        assert_eq!(shorter.words(), ", always starts with ff");
    }

    #[test]
    fn a_number_and_bits_that_are_worth_the_same_are_told() {
        // Fourteen bits of two bytes, and the two that are left.
        let files: [&[u8]; 3] = [&[7, 0], &[7, 1], &[7, 3]];
        let bits = |path: &str, taken: u8, width: u8| {
            let mut bits = leaf(path, &files);
            bits.context.is = Is::Bits { taken, width };
            bits
        };
        let leaves = [bits("null/f0", 0, 14), bits("null/f1", 14, 2)];
        let told = always(&leaves, &mut Reached::default());
        let expected = Always {
            path: "null/f0".into(),
            views: 3,
            files: 3,
            bytes: None,
            starts_with: None,
            ends_with: None,
            worth: Some(448),
        };
        assert_eq!(told, [expected]);
        assert_eq!(told[0].words(), ", always 448 in the files seen");
        // With one view nothing is always.
        let one = [leaf("null/f0", &files[..1])];
        assert_eq!(always(&one, &mut Reached::default()), []);
    }

    #[test]
    fn one_view_and_views_that_share_nothing_tell_nothing() {
        assert_eq!(told(&[b"abc"]), None);
        assert_eq!(told(&[]), None);
        assert_eq!(told(&[b"abc", b"xyz"]), None);
        assert_eq!(told(&[b"", b""]), None);
        assert_eq!(told(&[b"abc", b""]), None);
        // Each leaf is told by itself, and one that tells nothing is left
        // out.
        let leaves = [
            leaf("null/f0", &[b"ab", b"xy"]),
            leaf("null/f1", &[b"ab", b"ay"]),
        ];
        let all = always(&leaves, &mut Reached::default());
        assert_eq!(all.len(), 1);
        assert_eq!(
            (all[0].path.as_str(), all[0].words().as_str()),
            ("null/f1", ", always starts with 61")
        );
    }

    #[test]
    fn a_run_is_told_as_far_as_a_constant_is_written() {
        let long = vec![7; MAX_CONSTANT + 10];
        let mut reached = Reached::default();
        let all = always(&[leaf("null/f0", &[&long, &long])], &mut reached);
        // The views are the same, and too long to be told whole: their
        // first bytes and their last are, and the bound is reached twice.
        let hex = vec!["07"; MAX_CONSTANT].join(" ");
        assert_eq!(all[0].bytes, None);
        assert_eq!(all[0].starts_with.as_deref(), Some(hex.as_str()));
        assert_eq!(all[0].ends_with.as_deref(), Some(hex.as_str()));
        assert_eq!(reached.of("constant"), 2);
        // As long as a constant may be, they are told whole.
        let most = vec![7; MAX_CONSTANT];
        let all = always(&[leaf("null/f0", &[&most, &most])], &mut reached);
        assert_eq!(all[0].bytes.as_deref(), Some(hex.as_str()));
        assert_eq!(reached.of("constant"), 2);
    }
}
