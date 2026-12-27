//! Text: records of one drawn schema, in lines of a syntax that is drawn,
//! and in the two syntaxes that the model knows as descriptions.
//!
//! The syntax that is drawn is a description as any other: a row is fields
//! that are runs of a class of bytes, between separators, to the end of a
//! line. For the two that the model knows, the truth is the description of
//! the syntax itself, and the schema is only in what the files hold.

use trame_core::model::{Attr, Library, Repeat, Text, What, known};
use trame_core::plan::ByteSet;
use trame_core::write::Put;

use super::Ask;
use crate::battery::piece::{Bound, Draw, Held, Names, Piece, Values, held};
use crate::battery::rng::Rng;
use crate::battery::say::{named, user};
use crate::battery::values::letters;

/// What a field of a row holds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Class {
    /// A whole number, without a sign.
    Digits,
    /// A word in small letters.
    Word,
    /// A word in capitals.
    Capitals,
    /// So many digits of base 16.
    Hex(u64),
    /// Anything that prints, spaces too: only the last field of a row.
    Free,
}

impl Class {
    fn what(self) -> What {
        let (set, min, max) = match self {
            Class::Digits => (ByteSet::span(b'0', b'9'), 1, None),
            Class::Word => (ByteSet::span(b'a', b'z'), 1, None),
            Class::Capitals => (ByteSet::span(b'A', b'Z'), 1, None),
            Class::Hex(count) => {
                let set = ByteSet::span(b'0', b'9').and_span(b'a', b'f');
                (set, count, Some(count))
            }
            Class::Free => (ByteSet::span(0x20, 0x7e), 0, None),
        };
        What::Text(Text::Run { set, min, max })
    }

    fn value(self, rng: &mut Rng) -> String {
        let of = |rng: &mut Rng, among: &[u8], len: usize| -> String {
            (0..len).map(|_| *rng.pick(among) as char).collect()
        };
        match self {
            Class::Digits => match rng.below(4) {
                0 => rng.below(10).to_string(),
                1 => rng.below(1000).to_string(),
                _ => rng.below(1 << 31).to_string(),
            },
            Class::Word => {
                let len = rng.count(1, 12);
                letters(rng, len)
            }
            Class::Capitals => {
                let len = rng.count(1, 8);
                letters(rng, len).to_uppercase()
            }
            Class::Hex(count) => of(rng, b"0123456789abcdef", count as usize),
            Class::Free => {
                let len = rng.count(0, 40);
                of(rng, b"abcdefghij klmnop qrstuvwxyz ,.;:=|-_/()", len)
            }
        }
    }
}

/// The end of the content: no byte can be read.
fn end() -> Attr {
    let any = Text::Run {
        set: ByteSet::EMPTY.inverted(),
        min: 1,
        max: Some(1),
    };
    Attr::new(What::Text(Text::Not(Box::new(What::Text(any)))))
}

fn lit(bytes: &[u8]) -> Attr {
    Attr::new(What::Magic(bytes.to_vec()))
}

/// Rows of fields between separators, each on its line: the type of a row,
/// and what draws the rows of a file, `most` at most.
pub fn rows(rng: &mut Rng, names: &mut Names, most: usize) -> Result<Held, Bound> {
    let separators: [&[u8]; 7] = [b",", b";", b"\t", b"|", b" = ", b": ", b" "];
    let separator = *rng.pick(&separators);
    let newline: &[u8] = rng.pick(&[&b"\n"[..], b"\n", b"\r\n"]);
    let count = rng.count(2, 6);
    let mut classes: Vec<Class> = (0..count)
        .map(|_| match rng.below(5) {
            0 | 1 => Class::Digits,
            2 => Class::Word,
            3 => Class::Capitals,
            _ => Class::Hex(2 * rng.count(1, 8) as u64),
        })
        .collect();
    if rng.one_in(2) {
        classes.push(Class::Free);
    }
    let ids: Vec<String> = classes.iter().map(|_| names.next("f")).collect();
    let mut seq = Vec::new();
    for (index, (id, class)) in ids.iter().zip(&classes).enumerate() {
        if index > 0 {
            seq.push(lit(separator));
        }
        seq.push(named(id, class.what()));
    }
    seq.push(lit(newline));
    let row = Piece::of(seq, move |draw| {
        let one = |(id, class): (&String, &Class)| (id.clone(), Put::Str(class.value(draw.rng)));
        Ok(ids.iter().zip(&classes).map(one).collect())
    });
    let row = held(&names.next("row"), vec![row])?;
    let (id, each, list) = (row.id.clone(), row.values.clone(), names.next("rows"));
    let many = Attr {
        repeat: Some(Repeat::Many { min: 0 }),
        ..user(&list, &id)
    };
    let all = Piece::of(vec![many, end()], move |draw| {
        let count = draw.some(1, most);
        let rows: Result<Vec<Put>, String> = (0..count).map(|_| each(draw)).collect();
        Ok(vec![(list.clone(), Put::List(rows?.into()))])
    });
    let mut all = all.with(&row).note(&format!(
        "rows of {} fields between {:?}, each on its line",
        count,
        String::from_utf8_lossy(separator)
    ));
    all.to_end = true;
    held(&names.next("table"), vec![all])
}

/// A file that is rows of a drawn syntax after a first line that is always
/// the same.
pub fn piece(ask: &mut Ask<'_>) -> Result<Piece, Bound> {
    let (rng, names) = (&mut *ask.rng, &mut *ask.names);
    let table = rows(rng, names, 120)?;
    let len = rng.count(3, 8);
    let first = format!("#{}\n", letters(rng, len));
    // The first line has no name: the writer of texts writes a constant by
    // itself only then.
    let id = names.next("table");
    let (field, values) = (id.clone(), table.values.clone());
    let seq = vec![lit(first.as_bytes()), user(&id, &table.id)];
    let mut piece = Piece::of(seq, move |draw| Ok(vec![(field.clone(), values(draw)?)]));
    piece.to_end = true;
    Ok(piece.with(&table))
}

/// What a member of a record holds.
#[derive(Clone, Debug)]
enum Member {
    Whole(u64),
    Word,
    Truth,
    /// A whole number, or nothing.
    Maybe,
    /// A list of whole numbers.
    Numbers,
    /// A record in the record.
    Record(Vec<(String, Member)>),
}

impl Member {
    fn drawn(rng: &mut Rng, deep: bool) -> Member {
        match rng.below(if deep { 6 } else { 5 }) {
            0 => Member::Whole(*rng.pick(&[10, 256, 65536, 1 << 31])),
            1 => Member::Word,
            2 => Member::Truth,
            3 => Member::Maybe,
            4 => Member::Numbers,
            _ => Member::Record(schema(rng, false)),
        }
    }

    fn value(&self, rng: &mut Rng) -> Put {
        match self {
            Member::Whole(below) => Put::Int(i128::from(rng.below(*below))),
            Member::Word => {
                let len = rng.count(1, 10);
                Put::Str(letters(rng, len))
            }
            Member::Truth => Put::Bool(rng.one_in(2)),
            Member::Maybe => match rng.one_in(3) {
                true => Put::Null,
                false => Put::Int(i128::from(rng.below(1000))),
            },
            Member::Numbers => {
                let count = rng.count(0, 6);
                let all: Vec<Put> = (0..count)
                    .map(|_| Put::Int(i128::from(rng.below(100))))
                    .collect();
                Put::List(all.into())
            }
            Member::Record(members) => record(members, rng),
        }
    }
}

/// The members of a record, by their keys.
fn schema(rng: &mut Rng, deep: bool) -> Vec<(String, Member)> {
    let count = rng.count(2, 6);
    (0..count)
        .map(|index| {
            let len = rng.count(2, 7);
            let key = format!("{}{index}", letters(rng, len));
            (key, Member::drawn(rng, deep))
        })
        .collect()
}

fn record(members: &[(String, Member)], rng: &mut Rng) -> Put {
    let one = |(key, member): &(String, Member)| (key.clone(), member.value(rng));
    Put::Map(members.iter().map(one).collect())
}

/// A description that the model knows, and records of one drawn schema for
/// its files: the truth, what draws the values of a file, and words on it.
pub fn known(rng: &mut Rng, name: &str) -> (Library, Values, String) {
    let (words, mut library) = match rng.one_in(2) {
        true => ("JSON", known::json()),
        false => ("YAML in its block style", known::yaml()),
    };
    if let Some(first) = library.roots.first_mut() {
        first.id = name.into();
    }
    let members = schema(rng, true);
    let (title, list) = (members[0].0.clone() + "s", rng.one_in(2));
    let note = format!(
        "{words}: {} of records of {} members",
        if list {
            "a list"
        } else {
            "a member that is a list"
        },
        members.len()
    );
    let values = move |draw: &mut Draw<'_>| {
        let count = draw.some(1, 40);
        let all: Vec<Put> = (0..count).map(|_| record(&members, draw.rng)).collect();
        let all = Put::List(all.into());
        Ok(match list {
            true => all,
            false => Put::Map(vec![
                ("count".into(), Put::Int(count as i128)),
                (title.clone(), all),
            ]),
        })
    };
    (library, std::sync::Arc::new(values), note)
}
