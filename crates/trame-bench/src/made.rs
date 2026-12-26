//! The files of the corpus made again from their values, and what that gave
//! as a Markdown report.
//!
//! The values are those that the command prints, as text, sizes and
//! positions included. Two files are made of them:
//!
//! - one with what no value says, printed beside them: it has every byte of
//!   the file;
//! - one from the values alone. It was read again by the engine and gives
//!   the same values ([`Parser::make`]). The bytes that no value says are
//!   zeros, and what was compressed may be so in another way.

use std::collections::BTreeMap;
use std::fmt::Write;
use std::path::Path;

use trame_cli::{Making, NotWritten, Parser, given};

use crate::manifest::Entry;
use crate::written::by_type;

/// What came of the files of a type.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Tally {
    pub files: usize,
    /// How many are the same to the last byte, with what no value says.
    pub whole: usize,
    /// How many are made from their values alone.
    pub alone: usize,
    /// How many of these are the same to the last byte.
    pub same: usize,
    /// How many bytes the files have.
    pub bytes: u64,
    /// How many of them were given beside the values.
    pub beside: u64,
    /// Why files were not made whole, each with the files.
    pub not_whole: Reasons,
    /// The same from the values alone.
    pub not_alone: Reasons,
}

/// Why a file that was made is not the one that its values are of. Of all the
/// reasons it is the one that there may never be: the others are told, and
/// there is no file.
pub const OTHER: &str = "other bytes";

/// Each file with why, by what the reason has that is not of this file.
type Reasons = BTreeMap<String, Vec<String>>;

/// Adds a file that was not made.
fn add(reasons: &mut Reasons, name: &str, why: &NotWritten) {
    let kind = match why {
        // What follows the first path is the reason.
        NotWritten::Refused(why) => match why.split_once(": ") {
            Some((_, why)) => why.to_string(),
            None => why.clone(),
        },
        NotWritten::NotWorth(_) => "it would be worth other values".into(),
        NotWritten::NotSo(_) => "it would not be read".into(),
        why => why.to_string(),
    };
    reasons
        .entry(kind)
        .or_default()
        .push(format!("{name}: {why}"));
}

/// Makes a file again from its values.
pub fn file(parser: &Parser, name: &str, input: &[u8], to: &mut Tally) {
    let Ok(Some(parsed)) = parser.fields(input) else {
        return;
    };
    let Ok(Some(data)) = parser.data(input) else {
        return;
    };
    to.files += 1;
    to.bytes += input.len() as u64;
    let mut not = |why: String| {
        let why = NotWritten::Refused(format!("its values: {why}"));
        add(&mut to.not_whole, name, &why);
        add(&mut to.not_alone, name, &why);
    };
    let values = match given::values(&data.json) {
        Ok(given) => given.values,
        Err(why) => return not(why),
    };
    // As text, and back: what is made is made of what the text says.
    let rest = parser.rest(input, &parsed).map(|rest| {
        let text = format!("{{\"{}\": {}}}", given::REST, given::rest(&rest));
        given::values(&text).ok().and_then(|given| given.rest)
    });
    let whole = rest.and_then(|rest| {
        let rest = rest.expect("what no value says, as it was written");
        let beside = rest.bytes.iter().map(|(_, bytes)| bytes.len());
        let beside = beside.chain(rest.encoded.iter().map(|(_, bytes)| bytes.len()));
        to.beside += beside.sum::<usize>() as u64;
        let how = Making {
            rest: Some(&rest),
            adjust: false,
        };
        parser.make_with(&values, &how)
    });
    match whole {
        Ok(made) if made.bytes == input => to.whole += 1,
        Ok(_) => add(&mut to.not_whole, name, &NotWritten::Refused(OTHER.into())),
        Err(why) => add(&mut to.not_whole, name, &why),
    }
    match parser.make(&values) {
        Ok(made) => {
            to.alone += 1;
            to.same += usize::from(made.bytes == input);
        }
        Err(why) => add(&mut to.not_alone, name, &why),
    }
}

pub fn corpus(entries: &[Entry], store: &Path, descriptions: &Path) -> BTreeMap<String, Tally> {
    by_type(entries, store, descriptions, file)
}

/// The report.
pub fn render(all: &BTreeMap<String, Tally>) -> String {
    let mut text = String::from(
        "| Type | Files | The same to the last byte | Bytes | Of them given beside the values \
         | Made from the values alone | Of them the same |\n|---|---:|---:|---:|---:|---:|---:|\n",
    );
    let mut sum = [0; 6];
    let mut line = |kind: &str, counts: [u64; 6]| {
        let counts: Vec<String> = counts.iter().map(u64::to_string).collect();
        let _ = writeln!(text, "| {kind} | {} |", counts.join(" | "));
    };
    for (kind, tally) in all {
        let [files, whole, alone, same] =
            [tally.files, tally.whole, tally.alone, tally.same].map(|count| count as u64);
        let counts = [files, whole, tally.bytes, tally.beside, alone, same];
        line(kind, counts);
        sum.iter_mut()
            .zip(counts)
            .for_each(|(sum, count)| *sum += count);
    }
    line("**all**", sum);
    let mut reasons = |title: &str, of: fn(&Tally) -> &Reasons| {
        let mut refused = BTreeMap::<&str, Vec<String>>::new();
        for (kind, tally) in all {
            for (why, files) in of(tally) {
                let files = files.iter().map(|file| format!("{kind}/{file}"));
                refused.entry(why).or_default().extend(files);
            }
        }
        let mut refused: Vec<_> = refused.into_iter().collect();
        refused.sort_by_key(|(why, files)| (std::cmp::Reverse(files.len()), *why));
        let _ = writeln!(text, "\n| {title} | Files |\n|---|---:|");
        for (why, files) in &refused {
            let _ = writeln!(text, "| {why} | {} |", files.len());
        }
        let _ = writeln!(text);
        for file in refused.iter().flat_map(|(_, files)| files) {
            let _ = writeln!(text, "- {file}");
        }
    };
    reasons("Why a file is not the same", |tally| &tally.not_whole);
    reasons("Why one is not made from its values alone", |tally| {
        &tally.not_alone
    });
    text
}
