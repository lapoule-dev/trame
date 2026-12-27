//! Whether a file is worth the values that it was made from.

use std::collections::HashSet;
use std::fmt::Write;

use super::given::Given;
use super::make::join;
use super::{List, Put, leaf};
use crate::computed::{At, FIRST};
use crate::contents::{Item, Kind, key};

/// A value that was given, and that the file is not worth.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Other {
    /// The names that lead to it.
    pub path: String,
    pub given: String,
    /// What the file is worth there.
    pub is: String,
}

/// The names that lead to a value, one step for each that holds it: they are
/// put together once one is told.
struct Way<'w> {
    up: Option<&'w Way<'w>>,
    step: Step<'w>,
}

#[derive(Clone, Copy)]
enum Step<'w> {
    Name(&'w str),
    Nth(usize),
}

impl Way<'_> {
    fn told(mut self: &Self) -> String {
        let mut steps = vec![self.step];
        while let Some(up) = self.up {
            steps.push(up.step);
            self = up;
        }
        let steps = steps.iter().rev();
        steps.fold(String::new(), |path, step| match step {
            Step::Name(name) => join(&path, name),
            Step::Nth(nth) => format!("{path}[{nth}]"),
        })
    }
}

/// Values, and those of a file.
pub(super) struct Same<'s, 'p> {
    pub given: &'s Given<'p>,
    /// The values that may be others: those that follow from others.
    pub follow: HashSet<At>,
    /// Those that are.
    pub others: Vec<Other>,
}

impl Same<'_, '_> {
    /// The first value that the file is not worth, and that is to be what
    /// was given.
    pub fn look(&mut self, read: Item<'_>) -> Result<(), Box<Other>> {
        self.one(FIRST, None, read)
    }

    /// It nests no deeper than the values ([`super::given::DEEPEST`]).
    fn one(&mut self, at: At, up: Option<&Way<'_>>, read: Item<'_>) -> Result<(), Box<Other>> {
        let Some(value) = self.given.get(at) else {
            return Ok(());
        };
        if is_column(value, read) {
            return Ok(());
        }
        let held: Vec<At> = self.given.held(at).iter().collect();
        let follows = self.follow.contains(&at);
        let is_same = match (value, read.kind()) {
            (Put::List(items), Kind::List(list)) if items.len() == list.len() => {
                // Where a list is one field, each of its numbers follows.
                if follows {
                    self.follow.extend(&held);
                }
                for (nth, (at, item)) in held.into_iter().zip(list).enumerate() {
                    let step = Step::Nth(nth);
                    self.one(at, Some(&Way { up, step }), item)?;
                }
                true
            }
            (Put::Map(items), Kind::Map(_)) if !follows => {
                for (at, (name, value)) in held.into_iter().zip(items) {
                    let step = Step::Name(name);
                    let way = Some(&Way { up, step });
                    match read.get(name) {
                        Some(item) => self.one(at, way, item)?,
                        None if *value == Put::Null => {}
                        None => self.other(at, way, "nothing".into())?,
                    }
                }
                true
            }
            (value, kind) => is(value, kind),
        };
        match is_same {
            true => Ok(()),
            false => self.other(at, up, short(&Put::from(read))),
        }
    }

    fn other(&mut self, at: At, way: Option<&Way<'_>>, is: String) -> Result<(), Box<Other>> {
        let path = way.map_or(String::new(), Way::told);
        let given = self.given.get(at).map_or(String::new(), short);
        let other = Other { path, given, is };
        match self.follow.contains(&at) {
            true => {
                self.others.push(other);
                Ok(())
            }
            false => Err(Box::new(other)),
        }
    }
}

/// Whether a list that was given is a column that was read, looked at all at
/// once: the numbers that were given take the same bytes. When they do not,
/// each says by itself whether it is another.
fn is_column(value: &Put, read: Item<'_>) -> bool {
    let (Put::List(items), Some(column)) = (value, read.as_column()) else {
        return false;
    };
    leaf::column(column.prim(), items).is_some_and(|bytes| *bytes == *column.bytes())
}

/// How many characters of a value are told.
const TOLD: usize = 40;

/// What is told of a value.
pub(super) fn short(value: &Put) -> String {
    let mut text = match value {
        Put::Int(number) => number.to_string(),
        Put::Float(number) => format!("{number:?}"),
        Put::Bool(truth) => truth.to_string(),
        Put::Str(text) | Put::Said(text) | Put::Word(text) => match &text[..] {
            "" => "an empty text".into(),
            text => text.into(),
        },
        Put::Bytes(bytes) if bytes.is_empty() => "no bytes".into(),
        Put::Bytes(bytes) => bytes
            .iter()
            .take(TOLD)
            .fold(String::new(), |mut all, byte| {
                let _ = write!(all, "{byte:02x}");
                all
            }),
        Put::List(items) => format!("{} elements", items.len()),
        Put::Map(_) => match (leaf::part(value, "name"), leaf::part(value, "value")) {
            (Some(name), Some(number)) => format!("{} ({})", short(number), short(name)),
            _ => match leaf::undecoded(value) {
                Some(bytes) => short(&Put::Bytes(bytes)),
                None => "a structure".into(),
            },
        },
        Put::Null => "nothing".into(),
    };
    if let Some((end, _)) = text.char_indices().nth(TOLD) {
        text.truncate(end);
        text.push_str("...");
    }
    text
}

/// The values of a file, as they are given to make one.
impl From<Item<'_>> for Put {
    fn from(read: Item<'_>) -> Put {
        if let Some(column) = read.as_column() {
            return Put::List(List::of_numbers(column));
        }
        let map = |items: Vec<(&str, Put)>| {
            let named = items.into_iter().map(|(name, value)| (name.into(), value));
            Put::Map(named.collect())
        };
        match read.kind() {
            Kind::Null => Put::Null,
            Kind::Bool(truth) => Put::Bool(truth),
            Kind::Int(number) => Put::Int(number),
            Kind::Float(number) => Put::Float(number),
            Kind::Single(number) => Put::Float(number.into()),
            Kind::Str(text) => Put::Str(text.into()),
            Kind::Bytes(bytes) => Put::Bytes(bytes.into()),
            Kind::List(list) => Put::List(list.map(Put::from).collect()),
            Kind::Map(items) => Put::Map(
                items
                    .map(|(name, item)| (key(name.kind()).into_owned(), item.into()))
                    .collect(),
            ),
            Kind::Named { name, value } => map(vec![
                ("name", Put::Str(name.into())),
                ("value", Put::Int(value)),
            ]),
            Kind::Undecoded { encoding, bytes } => map(vec![
                ("encoding", Put::Str(encoding.unwrap_or_default().into())),
                ("bytes", Put::Bytes(bytes.into())),
            ]),
            Kind::Path(path) => map(vec![("path", Put::Str(path.into()))]),
        }
    }
}

/// Whether a value that was given is one that was read.
fn is(value: &Put, read: Kind<'_>) -> bool {
    match read {
        Kind::Null => false,
        Kind::Bool(truth) => leaf::as_int(value) == Some(i128::from(truth)),
        Kind::Int(number) => leaf::as_int(value) == Some(number),
        Kind::Named {
            name,
            value: number,
        } => value.as_text() == Some(name) || leaf::as_int(value) == Some(number),
        Kind::Float(number) => leaf::as_float(value)
            .is_some_and(|value| value == number || value.is_nan() && number.is_nan()),
        Kind::Single(number) => leaf::as_float(value)
            .map(|value| value as f32)
            .is_some_and(|value| value == number || value.is_nan() && number.is_nan()),
        Kind::Str(text) => value.as_text() == Some(text),
        Kind::Bytes(bytes) => leaf::bytes_in(value).is_some_and(|value| *value == *bytes),
        Kind::Undecoded { encoding, bytes } => {
            let name = leaf::part(value, "encoding");
            name.is_some_and(|name| is(name, Kind::Str(encoding.unwrap_or_default())))
                && leaf::undecoded_in(value).is_some_and(|value| *value == *bytes)
        }
        // It is another structure, which is looked at where it stands.
        Kind::Path(path) => leaf::part(value, "path").is_some_and(|one| is(one, Kind::Str(path))),
        // What a function read, or what a text is worth.
        Kind::List(list) => match value {
            Put::List(items) => {
                items.len() == list.len()
                    && items
                        .iter()
                        .zip(list)
                        .all(|(one, item)| is(one, item.kind()))
            }
            _ => false,
        },
        Kind::Map(mut items) => match value {
            Put::Map(given) => {
                let count = items.count();
                let same = |(name, item): (Item<'_>, Item<'_>)| {
                    let one = name.as_str().and_then(|name| leaf::part(value, name));
                    one.is_some_and(|one| is(one, item.kind()))
                };
                given.len() == count && items.all(same)
            }
            _ => false,
        },
    }
}
