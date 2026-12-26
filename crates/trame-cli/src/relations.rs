//! What a description says that a field has to be, and is not in a file.

use std::fmt;

use trame_core::lower::{Lowered, Reading};
use trame_core::plan::Parsed;
use trame_core::write::{self, Among, Put};

use crate::formats::Damaged;
use crate::{Parser, write::path};

/// A relation that a description states of a field, a checksum among others,
/// and that does not hold in a file, or is not known to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Unheld {
    /// The path of the field, as [`Parser::write`] takes it.
    pub path: String,
    /// What the field is, or why that is not known.
    pub is: Result<String, String>,
    /// What it should be, or why that cannot be worked out.
    pub wanted: Result<String, String>,
}

impl fmt::Display for Unheld {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let path = &self.path;
        match (&self.is, &self.wanted) {
            (Ok(is), Ok(wanted)) => write!(f, "{path} is {is}, and should be {wanted}"),
            (Err(why), Ok(wanted)) => write!(f, "{path} should be {wanted}, and is not: {why}"),
            (_, Err(why)) => {
                write!(f, "{path}: what it should be cannot be worked out: {why}")
            }
        }
    }
}

/// A number that follows from others and that could be a different one:
/// nothing in the file says which, and this one was taken.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Chosen {
    /// The path of the field, as [`Parser::write`] takes it.
    pub path: String,
    pub is: i128,
    pub among: Among,
}

impl fmt::Display for Chosen {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let Chosen { path, is, among } = self;
        match among {
            Among::To(last) => write!(f, "{path} is {is}, and any number up to {last} would do"),
            Among::Bits(bits) => {
                write!(
                    f,
                    "{path} is {is}, and only its bits {bits:#x} follow from the rest"
                )
            }
            Among::Any => write!(f, "{path} is {is}, and others would do"),
        }
    }
}

/// A size, a number of elements or a position that a file says and that is
/// not so. No engine looks at it, and the file is what the description says.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NotSo {
    /// The path of the field that it is of.
    pub path: String,
    pub of: write::Said,
    pub said: i128,
    pub is: i128,
}

impl fmt::Display for NotSo {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let NotSo { path, of, said, is } = self;
        write!(f, "{path}: its {of} is said to be {said}, and is {is}")
    }
}

/// The relations that a description states of the fields of a file.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Relations {
    /// How many hold.
    pub held: usize,
    /// Those that do not, in the order of the fields.
    pub unheld: Vec<Unheld>,
}

impl Parser {
    /// The relations that the description states of the fields that were
    /// found in a file ([`Parser::fields`]). The file is what the
    /// description says whether they hold or not.
    pub fn relations(&self, input: &[u8], parsed: &Parsed) -> Result<Relations, Damaged> {
        let library = self.described()?;
        if !library.has_relations() {
            return Ok(Relations::default());
        }
        let (held, found) = self.writer(library).relations(input, parsed);
        let named = found.into_iter().map(|one| self.named(parsed, one));
        Ok(Relations {
            held,
            unheld: named.collect(),
        })
    }

    /// Those that do not hold ([`Parser::relations`]).
    pub fn unheld(&self, input: &[u8], parsed: &Parsed) -> Result<Vec<Unheld>, Damaged> {
        Ok(self.relations(input, parsed)?.unheld)
    }

    /// Whether the description states relations: a checksum of a field, a
    /// length, a count.
    pub fn states_relations(&self) -> Result<bool, Damaged> {
        Ok(self.described()?.has_relations())
    }

    pub(crate) fn named(&self, parsed: &Parsed, one: write::Unheld) -> Unheld {
        let shown = |put: Put| shown(&self.lowered, parsed, one.field, one.is_checksum, &put);
        let number = one.number.map(|number| format!("[{number}]"));
        Unheld {
            path: path(&self.lowered, parsed, one.field) + &number.unwrap_or_default(),
            is: one.is.map(shown),
            wanted: one.wanted.map(shown),
        }
    }
}

/// A value as a change gives it: a checksum in hexadecimal, with every digit
/// of its field, and any other number in digits. A text is between quotes.
pub(crate) fn shown(
    lowered: &Lowered,
    parsed: &Parsed,
    field: usize,
    is_checksum: bool,
    put: &Put,
) -> String {
    let size = match lowered.fields[parsed.spans[field].field as usize].reading {
        Reading::Number(of) | Reading::Column { of, .. } => of.size(),
        _ => 0,
    };
    match put {
        Put::Int(number) if is_checksum && *number >= 0 => {
            format!("0x{number:0digits$x}", digits = 2 * size)
        }
        Put::Int(number) => number.to_string(),
        Put::Float(number) => format!("{number:?}"),
        Put::Bool(bit) => bit.to_string(),
        Put::Str(text) => format!("{text:?}"),
        Put::Bytes(bytes) => bytes.iter().map(|byte| format!("{byte:02x}")).collect(),
        // As it was given.
        Put::Said(text) | Put::Word(text) => text.clone(),
        Put::List(_) | Put::Map(_) | Put::Null => "no value of its own".into(),
    }
}
