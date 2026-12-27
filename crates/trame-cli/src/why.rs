//! Why a file is not what a description says, in words.
//!
//! A field is named by its path from the first type of the description,
//! the names of the fields that hold it and its own joined by `/`. In a
//! repeated field an element is its number, from 0, in place of its name,
//! which is that of the repeated field: `chunks/3/len` is the field `len`
//! of the fourth element of `chunks`. It is the way to the same value in
//! the data that parsing prints.

use std::fmt::{self, Write};
use std::ops::Range;

use trame_core::lower::{Lowered, Reading};
use trame_core::model::Meaning;
use trame_core::plan::{ByteSet, NO_CASE, Reason, Step, Stopped, Try, Undecoded, Unhanded, Unmade};

/// The most bytes of a constant that are written out.
const SHOWN: usize = 16;

/// Why a file is not what the description says.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Why {
    /// The furthest byte reached: of the file, of the bytes that `decoded`
    /// says, or of bytes that were made.
    pub at: usize,
    /// When the run stopped in bytes that it decoded: where the bytes they
    /// were decoded from start and end.
    pub decoded: Option<(u64, u64)>,
    /// Whether the run stopped in bytes that it made, which were decoded
    /// from none.
    pub made: bool,
    /// What could not go on there: at least one.
    pub tries: Vec<Tried>,
    /// How long the file has to be, at least, for the run to go on, when it
    /// may be that it is not all there: nothing when no more bytes would
    /// change what stopped it.
    pub wants: Option<usize>,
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
        // A run that stopped in bytes it decoded or made is told in those
        // bytes: places count from the first of them.
        let read = match &stopped.stream {
            Some(stream) => Read {
                bytes: &stream.bytes,
                start: stream.start as usize,
                name: kept(stream.is_made()),
            },
            None => Read {
                bytes: input,
                start: 0,
                name: FILE,
            },
        };
        let at = stopped.at - read.start;
        let tried = |one: &Try| {
            let after = one.after.map(|after| {
                let mut steps = one.fields.clone();
                steps.push(after);
                path(lowered, &steps)
            });
            Tried {
                field: path(lowered, &one.fields),
                after,
                reason: match in_column(lowered, one) {
                    Some(why) => why,
                    None => words(lowered, &one.why, at, &read),
                },
            }
        };
        // So many bytes were left: up to the end of the file, or of a window
        // that is there.
        let to_end = |left: &u64| at as u64 + left == input.len() as u64;
        let more = input.len() + 1;
        let wants = |one: &Try| match &one.why {
            Reason::Short { wanted, left } if to_end(left) => {
                Some(at.saturating_add(usize::try_from(*wanted).unwrap_or(usize::MAX)))
            }
            Reason::Rounds { left, .. } if to_end(left) => Some(more),
            Reason::NotBytes(constant) if constant.starts_with(input.get(at..)?) => {
                Some(at + constant.len())
            }
            // It is about what was read.
            Reason::Check | Reason::NoCase(_) | Reason::BadLength(_) | Reason::Stuck => None,
            _ => (at >= input.len()).then_some(more),
        };
        let stream = stopped.stream.as_ref();
        let wants = match stream {
            None => stopped.tries.iter().filter_map(wants).min(),
            Some(_) => None,
        };
        let decoded = stream.filter(|stream| !stream.is_made());
        Why {
            at,
            decoded: decoded.map(|stream| (stream.read.start, stream.read.end)),
            made: stream.is_some_and(|stream| stream.is_made()),
            tries: stopped.tries.iter().map(tried).collect(),
            wants: wants.map(|wants| wants.max(more)),
        }
    }

    /// One line for each thing that could not go on; those after the first
    /// start with `or`.
    pub fn lines(&self) -> Vec<String> {
        let line = |(index, one): (usize, &Tried)| {
            let mut line = String::from(if index == 0 { "" } else { "or " });
            write!(line, "at byte {}", self.at).unwrap();
            if let Some((start, end)) = self.decoded {
                write!(line, " of what the bytes {start} to {end} decode to").unwrap();
            }
            if self.made {
                line.push_str(" of bytes that were made");
            }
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

/// The path of a field, from the fields that lead to it. An element is its
/// number, and so are the keys and the values of a map that a text writes,
/// each by its pair. Any other piece of a text that has no name is what it
/// is worth.
pub(crate) fn path(lowered: &Lowered, steps: &[Step]) -> String {
    let mut path = Vec::new();
    let mut held: Option<&Reading> = None;
    for step in steps {
        let field = &lowered.fields[step.field as usize];
        // What was found of a type is no other field than the one that it
        // is in.
        if field.reading == Reading::Found {
            break;
        }
        let nth = step.nth;
        path.push(match (held, &field.reading) {
            (Some(Reading::Array | Reading::Means(Meaning::List)), _) => nth.to_string(),
            (Some(Reading::Means(Meaning::Map)), _) => {
                format!("{} {}", ["key", "value"][nth % 2], nth / 2)
            }
            (_, Reading::Means(meaning)) if field.name.is_empty() => word(meaning).to_string(),
            (_, Reading::Opaque) if field.name.is_empty() => "value".into(),
            _ => field.name.clone(),
        });
        held = Some(&field.reading);
    }
    path.join("/")
}

/// What a piece of a text is called when it has no name.
fn word(meaning: &Meaning) -> &'static str {
    match meaning {
        Meaning::Is(_) => "constant",
        Meaning::Number { .. } => "number",
        Meaning::Text => "text",
        Meaning::Char => "character",
        Meaning::List => "list",
        Meaning::Map => "map",
    }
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

/// The bytes a run stopped in: the file, or bytes that it decoded or made.
struct Read<'a> {
    bytes: &'a [u8],
    /// The address of the first of them: 0 for the file, and for no other.
    start: usize,
    /// What they are said to be.
    name: &'a str,
}

/// What a place is said to be in.
const FILE: &str = "the file";

/// The same for a stream that the run keeps, which was made or decoded.
fn kept(made: bool) -> &'static str {
    match made {
        true => "the bytes made",
        false => "the decoded bytes",
    }
}

/// What is wrong with a place that is not in the bytes where it is looked
/// for: `whole`, which starts and ends at these addresses.
fn outside(name: &str, [pos, end]: [i64; 2], these: Range<u64>, whole: &str) -> String {
    let Range { start, end: last } = these;
    let size = last - start;
    // A place is an address: it is told from the first of these bytes.
    let from_start = |address: i64| address.saturating_sub(start as i64);
    let (pos, end) = (from_start(pos), from_start(end));
    if pos < 0 {
        format!("{name} is read at byte {pos}, before the start of {whole}")
    } else if pos > end && u64::try_from(end) == Ok(size) {
        format!("{name} is read at byte {pos}, past the end of {whole} at byte {size}")
    } else if pos > end {
        format!("{name} is read at byte {pos}, past byte {end} where its bytes end")
    } else {
        format!("{name} is read up to byte {end}, past the end of {whole} at byte {size}")
    }
}

/// A reason in plain words, for what stopped in an array of numbers that are
/// found at once, as if they were read one by one.
fn in_column(lowered: &Lowered, one: &Try) -> Option<String> {
    let field = lowered.fields.get(one.fields.last()?.field as usize)?;
    let Reading::Column { of, .. } = field.reading else {
        return None;
    };
    let size = of.size() as u64;
    match one.why {
        Reason::Short { wanted, left } if wanted != size => Some(rounds(wanted / size, left)),
        Reason::Check => Some("more elements are asked for than there are bytes".into()),
        _ => None,
    }
}

fn rounds(rounds: u64, left: u64) -> String {
    let left = match left {
        1 => "1 byte is".into(),
        _ => format!("{left} bytes are"),
    };
    format!("{rounds} elements are asked for and {left} left")
}

/// What is read at a place, by its name when it has one.
fn named(lowered: &Lowered, field: Option<u32>) -> &str {
    let field = field.and_then(|field| lowered.fields.get(field as usize));
    field.map_or("something", |field| &field.name)
}

/// A reason in plain words, for what stopped at byte `at` of what is read.
fn words(lowered: &Lowered, why: &Reason, at: usize, read: &Read) -> String {
    let here = &read.bytes[at.min(read.bytes.len())..];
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
        Reason::Rounds {
            rounds: asked,
            left,
        } => rounds(*asked, *left),
        Reason::BadLength(length) => format!("a length or a count of {length}"),
        Reason::Check => "a check does not hold".into(),
        Reason::NoCase(number) => format!("{number} is not one of the values allowed"),
        Reason::Stuck => "a repetition does not move: an element takes no byte".into(),
        Reason::Outside { pos, end, field } => {
            let start = read.start as u64;
            let these = start..start + read.bytes.len() as u64;
            outside(named(lowered, *field), [*pos, *end], these, read.name)
        }
        // The place was looked for in other bytes: it is told in those.
        Reason::OutsideAnother {
            pos,
            end,
            stream,
            made,
            field,
        } => {
            let whole = match stream.start {
                0 => FILE,
                _ => kept(*made),
            };
            outside(named(lowered, *field), [*pos, *end], stream.clone(), whole)
        }
        Reason::Left(left) => format!("{} left where the end should be", bytes(*left)),
        Reason::Excluded => "found what must not be there".into(),
        // The codec says where, from the first byte it was given.
        Reason::Undecoded(Undecoded::Codec(error)) => {
            format!("what follows cannot be decoded: {error} of it")
        }
        Reason::Undecoded(Undecoded::NoCodec(NO_CASE)) => {
            "nothing says which codec what follows is in: no case has the value that chooses it"
                .to_string()
        }
        Reason::Undecoded(Undecoded::NoCodec(number)) => {
            format!("what follows is in no codec that is known: its number is {number}")
        }
        Reason::Undecoded(Undecoded::Key { len, .. }) => {
            format!("what follows is decoded with a key of {len} bytes, which is none")
        }
        // What it is handed is counted as a person counts: from 1.
        Reason::Undecoded(Undecoded::Argument { name, place, why }) => {
            let why = match why {
                Unhanded::Nowhere => "is not there",
                Unhanded::NotText => "is not text",
                Unhanded::NoValue => "holds what has no value",
                Unhanded::NotYet { what, .. } => what,
            };
            let place = place + 1;
            format!("the argument {place} of `{name}` {why}")
        }
        // What went wrong is said by who wrote the function.
        Reason::Undecoded(Undecoded::Function { name, why }) => {
            format!("the function `{name}` does not decode what follows: {why}")
        }
        Reason::Undecoded(Undecoded::Type { name, why }) => {
            format!("what follows is not read as the type `{name}`: {why}")
        }
        // A piece may stand in any bytes of the run: its place is told as
        // the run knows it.
        Reason::Unmade(Unmade::Piece { pos, len }) => {
            format!("bytes cannot be made: no {len} bytes stand at the address {pos}")
        }
        Reason::Unmade(Unmade::Byte(value)) => {
            format!("bytes cannot be made: {value} is not a byte")
        }
        Reason::Unmade(Unmade::NotText(encoding)) => {
            let name = encoding.name();
            format!("a text cannot be made: the bytes are not text in {name}")
        }
        Reason::Unmade(Unmade::NotWritten(encoding)) => {
            let name = encoding.name();
            format!("a text cannot be made: it is not written in {name}, or not in one way")
        }
        Reason::Unmade(Unmade::NoPart { from, to }) => {
            format!("a text cannot be made: no characters {from} to {to} in the one it is part of")
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use trame_core::encoding::Encoding;
    use trame_core::lower::Field;
    use trame_core::plan::build::*;
    use trame_core::plan::{Codec, Decoder, Num, Plan, Rule, Stream, Try, run_explained};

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
                unexplained: false,
            }],
            enums: Vec::new(),
            unread: Vec::new(),
            why_unread: Vec::new(),
            gathered: Default::default(),
        };
        let read = Read {
            bytes: input,
            start: 0,
            name: FILE,
        };
        let said = |why: Reason, at| words(&lowered, &why, at, &read);
        let outside = |pos, end, field| Reason::Outside { pos, end, field };
        // A place that was looked for in other bytes is told in those.
        let another = |stream: std::ops::Range<u64>, made| Reason::OutsideAnother {
            pos: 9,
            end: 8,
            stream,
            made,
            field: None,
        };
        for (stream, made, expected) in [
            (0..8, false, "9, past the end of the file at byte 8"),
            (
                5..8,
                false,
                "4, past the end of the decoded bytes at byte 3",
            ),
            (5..8, true, "4, past the end of the bytes made at byte 3"),
        ] {
            let expected = format!("something is read at byte {expected}");
            assert_eq!(said(another(stream, made), 0), expected);
        }
        // What a codec says of bytes it does not read.
        let hex = Plan {
            rules: vec![Rule {
                name: "top".into(),
                params: 0,
                slots: 0,
                gives: Vec::new(),
                body: decode(Decoder::Codec(Codec::Hex), skip(Num::Left)),
            }],
            fields: Vec::new(),
        };
        let undecoded = run_explained(&hex, b"77x1").1.unwrap().tries.remove(0).why;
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
            (
                undecoded,
                0,
                "what follows cannot be decoded: a byte that is not a digit, at byte 2 of it",
            ),
            (
                Reason::Undecoded(Undecoded::Key { pos: 9, len: 0 }),
                0,
                "what follows is decoded with a key of 0 bytes, which is none",
            ),
            (
                Reason::Undecoded(Undecoded::Function {
                    name: "nested.custom_fx".into(),
                    why: "an odd count of bytes".into(),
                }),
                0,
                "the function `nested.custom_fx` does not decode what follows: \
                 an odd count of bytes",
            ),
            (
                Reason::Undecoded(Undecoded::Type {
                    name: "other::point".into(),
                    why: "1 bytes hold no point".into(),
                }),
                0,
                "what follows is not read as the type `other::point`: 1 bytes hold no point",
            ),
            (
                Reason::Unmade(Unmade::Piece { pos: -1, len: 3 }),
                0,
                "bytes cannot be made: no 3 bytes stand at the address -1",
            ),
            (
                Reason::Unmade(Unmade::Byte(256)),
                0,
                "bytes cannot be made: 256 is not a byte",
            ),
            (
                Reason::Unmade(Unmade::NotText(Encoding::Utf16Le)),
                0,
                "a text cannot be made: the bytes are not text in UTF-16LE",
            ),
            (
                Reason::Unmade(Unmade::NotWritten(Encoding::Ascii)),
                0,
                "a text cannot be made: it is not written in ASCII, or not in one way",
            ),
            (
                Reason::Unmade(Unmade::NoPart { from: 2, to: 9 }),
                0,
                "a text cannot be made: no characters 2 to 9 in the one it is part of",
            ),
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
            unexplained: false,
        };
        let lowered = Lowered {
            fields: plan.fields.iter().map(field).collect(),
            plan,
            enums: Vec::new(),
            unread: Vec::new(),
            why_unread: Vec::new(),
            gathered: Default::default(),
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

    #[test]
    fn a_stop_in_decoded_bytes_is_told_in_those_bytes() {
        // Four bytes of the file, from the second, decode to `warp`.
        let body = seq([lit(b"wa"), lit(b"ft")]);
        let rule = Rule {
            name: "top".into(),
            params: 0,
            slots: 0,
            gives: Vec::new(),
            body: seq([skip(1), sub(4, decode(Decoder::Xor(num(0x20)), body))]),
        };
        let plan = Plan {
            rules: vec![rule],
            fields: vec!["far".into()],
        };
        let lowered = |plan: Plan| Lowered {
            plan,
            fields: vec![Field {
                name: "far".into(),
                reading: Reading::Structure,
                names: None,
                instance: None,
                unexplained: false,
            }],
            enums: Vec::new(),
            unread: Vec::new(),
            why_unread: Vec::new(),
            gathered: Default::default(),
        };
        let told = |plan: &Plan| {
            let stopped = run_explained(plan, b".WARP.").1.unwrap();
            Why::new(&lowered(plan.clone()), &stopped, b".WARP.").to_string()
        };
        assert_eq!(
            told(&plan),
            "at byte 2 of what the bytes 1 to 5 decode to: expected the bytes 66 74 (\"ft\"), \
             found 72 70 (\"rp\")"
        );
        // A place there is a place of those bytes.
        let mut far = plan.clone();
        far.rules[0].body = seq([
            skip(1),
            sub(4, decode(Decoder::Xor(num(0x20)), at(9, 12, lit(b"x")))),
        ]);
        assert_eq!(
            told(&far),
            "at byte 0 of what the bytes 1 to 5 decode to: something is read up to byte 5, \
             past the end of the decoded bytes at byte 4"
        );
        // One looked for in the other bytes is told in those: the first
        // byte of the decoded ones is at the address 7, after the file.
        let mut decoded = plan.clone();
        decoded.rules[0].body = seq([
            also(decode(Decoder::Xor(num(0x20)), skip(Num::Left))),
            skip(3),
            at(14, 13, lit(b"x")),
        ]);
        assert_eq!(
            told(&decoded),
            "at byte 3: something is read at byte 7, past the end of the decoded bytes at byte 6"
        );
        let mut file = plan.clone();
        let there = seq([skip(2), at(3, 2, lit(b"x"))]);
        file.rules[0].body = decode(Decoder::Xor(num(0x20)), there);
        assert_eq!(
            told(&file),
            "at byte 2 of what the bytes 0 to 6 decode to: something is read at byte 3, past \
             byte 2 where its bytes end"
        );
    }

    /// Bytes that were made were decoded from none, and are not said to be.
    #[test]
    fn a_stop_in_bytes_that_were_made_is_told_in_those_bytes() {
        let stopped = Stopped {
            at: 12,
            stream: Some(Stream {
                start: 10,
                bytes: b"warp".to_vec(),
                read: 10..10,
            }),
            tries: vec![Try {
                fields: Vec::new(),
                after: None,
                why: Reason::Outside {
                    pos: 12,
                    end: 19,
                    field: None,
                },
            }],
        };
        let lowered = Lowered {
            plan: Plan {
                rules: Vec::new(),
                fields: Vec::new(),
            },
            fields: Vec::new(),
            enums: Vec::new(),
            unread: Vec::new(),
            why_unread: Vec::new(),
            gathered: Default::default(),
        };
        let why = Why::new(&lowered, &stopped, b".WARP.");
        assert_eq!((why.at, why.decoded, why.made), (2, None, true));
        assert_eq!(
            why.to_string(),
            "at byte 2 of bytes that were made: something is read up to byte 9, \
             past the end of the bytes made at byte 4"
        );
    }
}
