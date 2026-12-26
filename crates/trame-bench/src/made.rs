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
//!
//! Each is made by the reference and by compiled code, which make the same
//! file, or say the same of why there is none. So is a third, from the values
//! without the numbers that follow from the others: sizes, counts, positions.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write;
use std::path::Path;

use trame_cli::{Made, Making, NotWritten, Parser, Put, given};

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
    /// How many of them were given beside the values, zeros left out.
    pub beside: u64,
    /// How many of these stand at a place of the file, and not with a
    /// structure: they go with no other values.
    pub placed: u64,
    /// Why files were not made whole, each with the files.
    pub not_whole: Reasons,
    /// The same from the values alone.
    pub not_alone: Reasons,
    /// The numbers that follow from others, by their names, in the first file
    /// that shows it.
    follow: Option<BTreeSet<String>>,
    /// The files made whole, from the values alone, and from those that follow
    /// from no others: how many are made, and how many of them by code.
    pub made: [[usize; 2]; 3],
    /// What code gave up on and the reference made, by why.
    pub gave_up: BTreeMap<String, u64>,
    /// The fields that the reference wrote for the code, as `type/field`.
    pub asked: BTreeMap<String, u64>,
    /// The files that are not the same by code, or not refused alike.
    pub other: Vec<String>,
}

/// The largest file that is made many times, to know which of its numbers
/// follow from others.
const SMALL: usize = 50_000;

/// The values without the numbers of these names.
fn without(data: &Put, names: &BTreeSet<String>) -> Put {
    let is_left_out = |name: &String, one: &Put| {
        let is_number = match one {
            Put::Word(word) => word.parse::<i128>().is_ok(),
            one => matches!(one, Put::Int(_)),
        };
        is_number && names.contains(name)
    };
    match data {
        Put::List(items) => Put::List(items.iter().map(|one| without(one, names)).collect()),
        Put::Map(items) => {
            let left = items.iter().filter(|(name, one)| !is_left_out(name, one));
            let left = left.map(|(name, one)| (name.clone(), without(one, names)));
            Put::Map(left.collect())
        }
        one => one.clone(),
    }
}

/// The names of the values there are.
fn names(data: &Put, all: &mut BTreeSet<String>) {
    match data {
        Put::List(items) => items.iter().for_each(|one| names(one, all)),
        Put::Map(items) => {
            for (name, one) in items {
                all.insert(name.clone());
                names(one, all);
            }
        }
        _ => {}
    }
}

/// The names of numbers that can all be left out at once: the file is the
/// same.
fn follow(parser: &Parser, data: &Put, bytes: &[u8]) -> BTreeSet<String> {
    let mut all = BTreeSet::new();
    names(data, &mut all);
    let mut follow = BTreeSet::new();
    for name in all {
        follow.insert(name.clone());
        let left = without(data, &follow);
        let is_same = |made: Result<Made, _>| made.is_ok_and(|made| made.bytes == bytes);
        if left == *data || !is_same(parser.make(&left)) {
            follow.remove(&name);
        }
    }
    follow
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

/// Makes a file by both engines: gives what the reference made, and counts
/// what code did.
fn by_both(
    [reference, compiled]: [&Parser; 2],
    data: &Put,
    how: &Making<'_>,
    (way, name): (usize, &str),
    to: &mut Tally,
) -> Result<Made, NotWritten> {
    let made = reference.make_with(data, how);
    let before = compiled.wrote();
    let by_code = compiled.make_with(data, how);
    if by_code != made {
        const WAYS: [&str; 3] = ["whole", "from its values", "from fewer values"];
        to.other.push(format!("{name}, {}", WAYS[way]));
    }
    let wrote = compiled.wrote();
    let [all, code] = &mut to.made[way];
    *all += usize::from(made.is_ok());
    *code += usize::from(made.is_ok() && wrote.by_code > before.by_code);
    (to.gave_up, to.asked) = (wrote.gave_up, wrote.asked);
    made
}

/// Makes a file again from its values, by the reference and by code.
pub fn file(parsers: [&Parser; 2], name: &str, input: &[u8], to: &mut Tally) {
    let [parser, _] = parsers;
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
    let whole = parser.rest(input, &parsed).and_then(|rest| {
        // The values of a text may be a list, which has no name to give it.
        let given = match given::whole(&data.json, &rest) {
            Some(text) => {
                let given = given::values(&text).expect("what no value says, as it was written");
                assert_eq!(given.values, values, "{name}");
                given.rest.expect("what no value says")
            }
            None => rest.clone(),
        };
        assert_eq!(given, rest, "{name}");
        let other = rest.other.iter().flat_map(|(_, all)| all);
        let other: usize = other.map(|one| one.bytes.len()).sum();
        let encoded = rest.encoded.iter().map(|(_, bytes)| bytes.len());
        to.beside += (rest.left.count() + other + encoded.sum::<usize>()) as u64;
        to.placed += other as u64;
        let how = Making {
            rest: Some(&given),
            adjust: false,
        };
        by_both(parsers, &values, &how, (0, name), to)
    });
    match whole {
        Ok(made) if made.bytes == input => to.whole += 1,
        Ok(_) => add(&mut to.not_whole, name, &NotWritten::Refused(OTHER.into())),
        Err(why) => add(&mut to.not_whole, name, &why),
    }
    let alone = Making::default();
    match by_both(parsers, &values, &alone, (1, name), to) {
        Ok(made) => {
            to.alone += 1;
            to.same += usize::from(made.bytes == input);
            if to.follow.is_none() && input.len() <= SMALL {
                to.follow = Some(follow(parsers[1], &values, &made.bytes));
            }
        }
        Err(why) => add(&mut to.not_alone, name, &why),
    }
    if let Some(follow) = &to.follow {
        let fewer = without(&values, follow);
        let _ = by_both(parsers, &fewer, &alone, (2, name), to);
    }
}

pub fn corpus(entries: &[Entry], store: &Path, descriptions: &Path) -> BTreeMap<String, Tally> {
    by_type(entries, store, descriptions, file)
}

/// What code made of the files that are made, and what it left.
fn engines(all: &BTreeMap<String, Tally>, text: &mut String) {
    let _ = writeln!(
        text,
        "\n| Type | Made whole | By code | From the values alone | By code \
         | Without the numbers that follow | By code | Fields left to the reference \
         |\n|---|---:|---:|---:|---:|---:|---:|---:|"
    );
    let mut sum = [0; 7];
    let mut line = |kind: &str, counts: &[u64]| {
        let counts: Vec<String> = counts.iter().map(u64::to_string).collect();
        let _ = writeln!(text, "| {kind} | {} |", counts.join(" | "));
    };
    for (kind, tally) in all {
        let made = tally.made.iter().flatten().map(|count| *count as u64);
        let asked = tally.asked.values().sum();
        let counts: Vec<u64> = made.chain([asked]).collect();
        line(kind, &counts);
        sum.iter_mut()
            .zip(counts)
            .for_each(|(sum, one)| *sum += one);
    }
    line("**all**", &sum);
    let _ = writeln!(
        text,
        "\n| Field left to the reference | Times |\n|---|---:|"
    );
    // A type that several formats import is counted once.
    let mut asked = BTreeMap::<&str, u64>::new();
    for (name, times) in all.values().flat_map(|tally| &tally.asked) {
        *asked.entry(name).or_default() += times;
    }
    let mut asked: Vec<_> = asked.into_iter().collect();
    asked.sort_by_key(|(name, times)| (std::cmp::Reverse(*times), *name));
    for (name, times) in &asked {
        let _ = writeln!(text, "| `{name}` | {times} |");
    }
    let _ = writeln!(text);
    for (kind, tally) in all {
        for (why, times) in &tally.gave_up {
            let _ = writeln!(text, "- {kind}: code gave up {times} times: {why}");
        }
        for name in &tally.other {
            let _ = writeln!(text, "- {kind}/{name}: **other by code**");
        }
    }
}

/// The report.
pub fn render(all: &BTreeMap<String, Tally>) -> String {
    let mut text = String::from(
        "| Type | Files | The same to the last byte | Bytes | Of them given beside the values \
         | Of these by their place in the file | Made from the values alone | Of them the same \
         |\n|---|---:|---:|---:|---:|---:|---:|---:|\n",
    );
    let mut sum = [0; 7];
    let mut line = |kind: &str, counts: [u64; 7]| {
        let counts: Vec<String> = counts.iter().map(u64::to_string).collect();
        let _ = writeln!(text, "| {kind} | {} |", counts.join(" | "));
    };
    for (kind, tally) in all {
        let [files, whole, alone, same] =
            [tally.files, tally.whole, tally.alone, tally.same].map(|count| count as u64);
        let counts = [
            files,
            whole,
            tally.bytes,
            tally.beside,
            tally.placed,
            alone,
            same,
        ];
        line(kind, counts);
        sum.iter_mut()
            .zip(counts)
            .for_each(|(sum, count)| *sum += count);
    }
    line("**all**", sum);
    engines(all, &mut text);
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
