//! Why a file is not what a description says, in words.
//!
//! A field is named by its path from the first type of the description,
//! the names of the fields that hold it and its own joined by `/`. In a
//! repeated field an element is its number, from 0, in place of its name,
//! which is that of the repeated field: `chunks/3/len` is the field `len`
//! of the fourth element of `chunks`. It is the way to the same value in
//! the data that parsing prints.

use std::fmt::{self, Write};

use trame_core::lower::{Lowered, Reading};
use trame_core::plan::{ByteSet, Reason, Step, Stopped};

/// The most bytes of a constant that are written out.
const SHOWN: usize = 16;

/// Why a file is not what the description says.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Why {
    /// The furthest byte reached.
    pub at: usize,
    /// What could not go on there: at least one.
    pub tries: Vec<Tried>,
}

/// One thing that could not go on.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Tried {
    /// The path of the innermost field being read, empty when in none.
    pub field: String,
    /// The path of the field last read before, inside that one.
    pub after: Option<String>,
    /// Why, in plain words.
    pub reason: String,
}

impl Why {
    pub(crate) fn new(lowered: &Lowered, stopped: &Stopped, input: &[u8]) -> Why {
        let tried = |one: &trame_core::plan::Try| {
            let after = one.after.map(|after| {
                let mut steps = one.fields.clone();
                steps.push(after);
                path(lowered, &steps)
            });
            Tried {
                field: path(lowered, &one.fields),
                after,
                reason: words(lowered, &one.why, stopped.at, input),
            }
        };
        Why {
            at: stopped.at,
            tries: stopped.tries.iter().map(tried).collect(),
        }
    }

    /// One line for each thing that could not go on; those after the first
    /// start with `or`.
    pub fn lines(&self) -> Vec<String> {
        let line = |(index, one): (usize, &Tried)| {
            let mut line = String::from(if index == 0 { "" } else { "or " });
            write!(line, "at byte {}", self.at).unwrap();
            if !one.field.is_empty() {
                write!(line, ", in {}", one.field).unwrap();
            }
            if let Some(after) = &one.after {
                write!(line, ", after {after}").unwrap();
            }
            write!(line, ": {}", one.reason).unwrap();
            line
        };
        self.tries.iter().enumerate().map(line).collect()
    }
}

/// The lines on one.
impl fmt::Display for Why {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.lines().join("; "))
    }
}

/// The path of a field, from the fields that lead to it.
pub(crate) fn path(lowered: &Lowered, steps: &[Step]) -> String {
    let mut path = Vec::new();
    let mut in_array = false;
    for step in steps {
        let field = &lowered.fields[step.field as usize];
        path.push(match in_array {
            true => step.nth.to_string(),
            false => field.name.clone(),
        });
        in_array = field.reading == Reading::Array;
    }
    path.join("/")
}

fn bytes(count: u64) -> String {
    match count {
        1 => "1 byte".into(),
        _ => format!("{count} bytes"),
    }
}

/// Bytes in hexadecimal, and as text when all of them are printable.
fn shown(these: &[u8]) -> String {
    let cut = &these[..these.len().min(SHOWN)];
    let mut out: Vec<String> = cut.iter().map(|byte| format!("{byte:02x}")).collect();
    if cut.len() < these.len() {
        out.push("...".into());
    }
    let mut out = out.join(" ");
    if !cut.is_empty() && cut.iter().all(|byte| (b' '..=b'~').contains(byte)) {
        let text = String::from_utf8_lossy(cut);
        write!(out, " (\"{text}\")").unwrap();
    }
    out
}

fn set(set: ByteSet) -> String {
    match set.len() > 128 {
        true => format!("every byte but {:?}", set.inverted()),
        false => format!("{set:?}"),
    }
}

/// What is wrong with a place that is not in the input.
fn outside(name: &str, pos: i64, end: i64, size: usize) -> String {
    if pos < 0 {
        format!("{name} is read at byte {pos}, before the start of the file")
    } else if pos > end && usize::try_from(end) == Ok(size) {
        format!("{name} is read at byte {pos}, past the end of the file at byte {size}")
    } else if pos > end {
        format!("{name} is read at byte {pos}, past byte {end} where its bytes end")
    } else {
        format!("{name} is read up to byte {end}, past the end of the file at byte {size}")
    }
}

/// A reason in plain words, for what stopped at byte `at` of `input`.
fn words(lowered: &Lowered, why: &Reason, at: usize, input: &[u8]) -> String {
    let here = &input[at.min(input.len())..];
    match why {
        Reason::NotBytes(constant) => format!(
            "expected the bytes {}, found {}",
            shown(constant),
            shown(&here[..here.len().min(constant.len())])
        ),
        Reason::NotInSet(allowed) => match here.first() {
            Some(byte) => format!("the byte {byte:02x} is not one of {}", set(*allowed)),
            None => format!("no byte of {}", set(*allowed)),
        },
        Reason::Short { wanted, left } => format!(
            "the end comes too soon: {} wanted, {left} left",
            bytes(*wanted)
        ),
        Reason::Rounds { rounds, left } => format!(
            "{rounds} elements are asked for and {} left",
            match left {
                1 => "1 byte is".into(),
                _ => format!("{left} bytes are"),
            }
        ),
        Reason::BadLength(length) => format!("a length or a count of {length}"),
        Reason::Check => "a check does not hold".into(),
        Reason::NoCase(number) => format!("{number} is not one of the values allowed"),
        Reason::Stuck => "a repetition does not move: an element takes no byte".into(),
        Reason::Outside { pos, end, field } => {
            let field = field.and_then(|field| lowered.fields.get(field as usize));
            let name = field.map_or("something", |field| &field.name);
            outside(name, *pos, *end, input.len())
        }
        Reason::Left(left) => format!("{} left where the end should be", bytes(*left)),
        Reason::Excluded => "found what must not be there".into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use trame_core::lower::Field;

    #[test]
    fn every_reason_is_said_in_words() {
        let input = b"RE~^\x00";
        let lowered = Lowered {
            plan: trame_core::plan::Plan {
                rules: Vec::new(),
                fields: Vec::new(),
            },
            fields: vec![Field {
                name: "table".into(),
                reading: Reading::Array,
                names: None,
                instance: Some(0),
            }],
            enums: Vec::new(),
            unread: Vec::new(),
            why_unread: Vec::new(),
        };
        let said = |why: Reason, at| words(&lowered, &why, at, input);
        let outside = |pos, end, field| Reason::Outside { pos, end, field };
        let cases = [
            (
                Reason::NotBytes(b"Rar!".to_vec()),
                0,
                "expected the bytes 52 61 72 21 (\"Rar!\"), found 52 45 7e 5e (\"RE~^\")",
            ),
            (
                Reason::NotBytes(vec![1, 2]),
                4,
                "expected the bytes 01 02, found 00",
            ),
            (
                Reason::NotBytes((0..17).collect()),
                5,
                "expected the bytes 00 01 02 03 04 05 06 07 08 09 0a 0b 0c 0d 0e 0f ..., found ",
            ),
            (
                Reason::NotInSet(ByteSet::span(b'0', b'9')),
                0,
                "the byte 52 is not one of [30-39]",
            ),
            (
                Reason::NotInSet(ByteSet::of(&[0]).inverted()),
                4,
                "the byte 00 is not one of every byte but [00]",
            ),
            (Reason::NotInSet(ByteSet::of(&[0])), 9, "no byte of [00]"),
            (
                Reason::Short { wanted: 4, left: 1 },
                4,
                "the end comes too soon: 4 bytes wanted, 1 left",
            ),
            (
                Reason::Short { wanted: 1, left: 0 },
                5,
                "the end comes too soon: 1 byte wanted, 0 left",
            ),
            (
                Reason::Rounds { rounds: 9, left: 1 },
                4,
                "9 elements are asked for and 1 byte is left",
            ),
            (
                Reason::Rounds { rounds: 9, left: 2 },
                3,
                "9 elements are asked for and 2 bytes are left",
            ),
            (Reason::BadLength(-3), 0, "a length or a count of -3"),
            (Reason::Check, 0, "a check does not hold"),
            (Reason::NoCase(7), 0, "7 is not one of the values allowed"),
            (
                Reason::Stuck,
                0,
                "a repetition does not move: an element takes no byte",
            ),
            (
                outside(2, 9, Some(0)),
                0,
                "table is read up to byte 9, past the end of the file at byte 5",
            ),
            (
                outside(9, 4, None),
                0,
                "something is read at byte 9, past byte 4 where its bytes end",
            ),
            (
                outside(9, 5, None),
                0,
                "something is read at byte 9, past the end of the file at byte 5",
            ),
            (
                outside(-1, 5, Some(7)),
                0,
                "something is read at byte -1, before the start of the file",
            ),
            (Reason::Left(2), 3, "2 bytes left where the end should be"),
            (Reason::Excluded, 0, "found what must not be there"),
        ];
        for (why, at, words) in cases {
            assert_eq!(said(why, at), words);
        }
    }

    /// A real ZIP whose last record gives its directory a place that ends
    /// past the file: that is what is wrong with the place, wherever it
    /// starts. The plan is the layout of a ZIP written by hand, which reads
    /// the directory where the last record says it is.
    #[test]
    fn a_place_that_ends_past_the_file_is_said_by_where_it_ends() {
        let data = concat!(env!("CARGO_MANIFEST_DIR"), "/../trame-core/tests/data");
        let zip = std::fs::read(format!("{data}/tiny.zip")).unwrap();
        let plan = trame_core::plan::known::zip();
        let field = |name: &String| Field {
            name: name.clone(),
            reading: Reading::Structure,
            names: None,
            instance: None,
        };
        let lowered = Lowered {
            fields: plan.fields.iter().map(field).collect(),
            plan,
            enums: Vec::new(),
            unread: Vec::new(),
            why_unread: Vec::new(),
        };
        let explained = |zip: &[u8]| {
            let (answer, stopped) = trame_core::plan::run_explained(&lowered.plan, zip);
            assert!(answer.is_ok());
            stopped.map(|stopped| Why::new(&lowered, &stopped, zip).lines())
        };
        assert_eq!(explained(&zip), None);
        // The last record is the last 22 bytes: 12 bytes into it, how many
        // bytes the directory takes, then where it starts.
        let record = zip.len() - 22;
        let said = |start: u32, size: u32| {
            let mut zip = zip.clone();
            zip[record + 12..record + 16].copy_from_slice(&size.to_le_bytes());
            zip[record + 16..record + 20].copy_from_slice(&start.to_le_bytes());
            explained(&zip).expect("a reason")
        };
        let past = "at byte 0, after last: directory is read up to byte 300, \
                    past the end of the file at byte 270";
        // From the first byte of the file.
        assert_eq!(said(0, 300), [past]);
        // No byte, where the file has none.
        assert_eq!(said(300, 0), [past]);
        // And from inside the file.
        assert_eq!(said(125, 175), [past]);
    }
}
