//! Writing a file back with other values.

use std::borrow::Cow;
use std::fmt;

use trame_core::lower::Lowered;
use trame_core::model::{Library, store};
use trame_core::plan::{self, Parsed};
use trame_core::write::{Change, Put, Refused, Said, Writer};

use crate::{Failed, Parser, why};

/// Why a file is not written.
#[derive(Debug, PartialEq)]
pub enum NotWritten {
    /// The file is not what the description says.
    NoMatch,
    /// The engine gave up on the file.
    Failed(Failed),
    /// A change that means nothing in this file: its path, then why.
    Change(String, String),
    /// What follows from the changes cannot be done.
    Refused(String),
    /// Once written, the file would not be read as the same fields: the
    /// first that is another, or nothing when it would not be read at all.
    ReadsAnother(Option<String>),
    /// The description that the program carries cannot be read.
    Damaged,
}

impl fmt::Display for NotWritten {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            NotWritten::NoMatch => f.write_str("not what the description says"),
            NotWritten::Failed(error) => error.fmt(f),
            NotWritten::Change(path, why) => write!(f, "{path}: {why}"),
            NotWritten::Refused(why) => f.write_str(why),
            NotWritten::Damaged => crate::formats::Damaged.fmt(f),
            NotWritten::ReadsAnother(None) => {
                f.write_str("with these values the file would not be what the description says")
            }
            NotWritten::ReadsAnother(Some(field)) => {
                write!(
                    f,
                    "with these values the file would be read otherwise, from {field} on"
                )
            }
        }
    }
}

impl std::error::Error for NotWritten {}

/// A file that was written.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Rewritten {
    pub bytes: Vec<u8>,
    /// What the engine found in it: the fields of the file it was, in the
    /// same order.
    pub fields: Parsed,
    /// The fields that changed because of those that were asked for: a
    /// size, a count or a position ([`Parser::path_of`]).
    pub followed: Vec<usize>,
}

impl Parser {
    /// A file with other values: each change is the path of a field, as
    /// `chunks[2].body.width`, and its new value as a text. What follows
    /// from them is changed too ([`trame_core::write`]).
    ///
    /// The file that is written is read again before it is given: it has
    /// the same fields, with these values.
    ///
    /// ```
    /// use trame_cli::{Engine, Parser};
    /// # use trame_core::model::Library;
    /// # let source = "
    /// # meta: {id: t, encoding: ASCII}
    /// # seq: [{id: size, type: u1}, {id: name, type: str, size: size}]
    /// # ";
    /// # let library = Library::alone(trame_ksy::import::import(source).unwrap());
    /// // seq: [{id: size, type: u1}, {id: name, type: str, size: size}]
    /// let parser = Parser::new(&library, Engine::Tiered).unwrap();
    /// let written = parser.write(b"\x05trame", &[("name", "a longer name")]).unwrap();
    /// assert_eq!(written.bytes, b"\x0da longer name");
    /// assert_eq!(parser.path_of(&written.fields, written.followed[0]), "size");
    /// ```
    pub fn write(&self, input: &[u8], changes: &[(&str, &str)]) -> Result<Rewritten, NotWritten> {
        let parsed = self.fields(input).map_err(failed)?;
        let parsed = parsed.ok_or(NotWritten::NoMatch)?;
        let library = self.described()?;
        let writer = self.writer(&library);
        let mut all: Vec<Change> = Vec::with_capacity(changes.len());
        for (path, value) in changes {
            let wrong = |why: String| NotWritten::Change(path.to_string(), why);
            let (field, number) = writer.find(&parsed, path).map_err(wrong)?;
            if all
                .iter()
                .any(|one| (one.field, one.number) == (field, number))
            {
                return Err(wrong("changed twice".into()));
            }
            let to = Put::Said(value.to_string());
            all.push(Change { field, number, to });
        }
        self.written(&writer, input, &parsed, &all)
    }

    /// The same with changes that are values, and the fields that were
    /// found in the file ([`Parser::fields`]).
    pub fn write_fields(
        &self,
        input: &[u8],
        parsed: &Parsed,
        changes: &[Change],
    ) -> Result<Rewritten, NotWritten> {
        let library = self.described()?;
        self.written(&self.writer(&library), input, parsed, changes)
    }

    /// The path in the data of a field that was found, by its place among
    /// them: that of the end for one past the last.
    pub fn path_of(&self, parsed: &Parsed, field: usize) -> String {
        path(&self.lowered, parsed, field)
    }

    /// The description, which one of the program is not read for before.
    fn described(&self) -> Result<Cow<'_, Library>, NotWritten> {
        Ok(match self.stored {
            // What is in the program was checked when it was put there.
            Some(stored) => Cow::Owned(store::parse(stored).map_err(|_| NotWritten::Damaged)?),
            None => Cow::Borrowed(&*self.library),
        })
    }

    fn writer<'a>(&'a self, library: &'a Library) -> Writer<'a> {
        Writer::new(library, &self.lowered, self.given.clone())
    }

    fn written(
        &self,
        writer: &Writer<'_>,
        input: &[u8],
        parsed: &Parsed,
        changes: &[Change],
    ) -> Result<Rewritten, NotWritten> {
        let written = writer.write(input, parsed, changes);
        let written = written
            .map_err(|refused| NotWritten::Refused(told(&self.lowered, parsed, &refused)))?;
        let again = self.fields(&written.bytes).map_err(failed)?;
        let again = again.ok_or(NotWritten::ReadsAnother(None))?;
        if let Some(field) = writer.differs(&written, &again) {
            return Err(NotWritten::ReadsAnother(Some(self.path_of(parsed, field))));
        }
        Ok(Rewritten {
            bytes: written.bytes,
            fields: again,
            followed: written.followed,
        })
    }
}

fn failed(error: plan::Error) -> NotWritten {
    NotWritten::Failed(Failed::Run(error))
}

/// The path of a field, as a change says it, or what stands for the end of
/// the file.
fn path(lowered: &Lowered, parsed: &Parsed, field: usize) -> String {
    if field >= parsed.spans.len() {
        return "its end".into();
    }
    let path = why::path(lowered, &parsed.path(field));
    let mut out = String::new();
    for step in path.split('/') {
        // No name starts with a digit.
        match (
            step.starts_with(|first: char| first.is_ascii_digit()),
            out.is_empty(),
        ) {
            (true, _) => out += &format!("[{step}]"),
            (false, true) => out += step,
            (false, false) => out += &format!(".{step}"),
        }
    }
    out
}

fn told(lowered: &Lowered, parsed: &Parsed, refused: &Refused) -> String {
    let path = |field: &usize| path(lowered, parsed, *field);
    let number = |said: &Said, wanted: &i128| match said {
        Said::Size if *wanted == 1 => "take 1 byte".into(),
        Said::Size => format!("take {wanted} bytes"),
        Said::Count if *wanted == 1 => "have 1 element".into(),
        Said::Count => format!("have {wanted} elements"),
        Said::Position => format!("stand at {wanted}"),
    };
    match refused {
        Refused::Value { field, why } => format!("{}: {why}", path(field)),
        Refused::Given { path, why } if path.is_empty() => why.clone(),
        Refused::Given { path, why } => format!("{path}: {why}"),
        Refused::Missing { field } => format!("{}: it is not given", path(field)),
        Refused::Stuck {
            field,
            said,
            is,
            wanted,
            why,
        } => {
            let does = number(said, wanted);
            format!(
                "{} would {does}, and its {said} is {is}: {why}",
                path(field)
            )
        }
        Refused::Twice {
            field,
            said,
            by,
            wanted,
        } => format!(
            "{} is asked to be {wanted} by the {said} of {}, and to be something else",
            path(field),
            path(by)
        ),
        Refused::Overlap { field } => {
            format!("{}: its bytes are also those of another field", path(field))
        }
        Refused::Made { field } => {
            format!(
                "{}: its bytes are made by what cannot be undone",
                path(field)
            )
        }
        Refused::OtherRest => "what no value says of the file goes with other values".into(),
        Refused::Endless => "sizes and positions that never settle".into(),
    }
}
