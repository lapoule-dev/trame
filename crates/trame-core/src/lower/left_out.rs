//! What is told of a file beside its data: the instances that it is without,
//! read from the marks that the plan left among the fields it found, and the
//! bytes that the description says nothing explains.

use std::fmt;

use crate::plan::{Parsed, Span};

use super::{Field, Lowered, Missing, Reading};

/// An instance read at a position that is not in the data of a file: it
/// could not be read there, and nothing that the file needs asked for it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LeftOut {
    /// Where it would be in the data: the names of the fields that hold
    /// it and its own, joined by `/`, an element of a repeated field by
    /// its number from 0.
    pub path: String,
    /// The instance, as `type/instance`.
    pub name: String,
    pub why: Missing,
}

impl fmt::Display for Missing {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Missing::Unplaced => "its position cannot be worked out",
            Missing::Outside => "its position is not in its stream",
            Missing::NoMatch => "the bytes at its position do not match",
            Missing::TooDeep => "it is nested too deep",
            Missing::TooLong => "reading it takes too many steps",
            Missing::TooMuch => "reading it decodes too many bytes",
            Missing::GaveUp => "a function, or what reads its type, gave up",
        })
    }
}

impl fmt::Display for LeftOut {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} ({}): {}", self.path, self.name, self.why)
    }
}

/// Bytes of a file that its description says nothing explains
/// ([`What::Opaque`](crate::model::What::Opaque)): they are in the data as
/// any bytes are.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Unexplained {
    /// The field that they are, as [`LeftOut::path`] says it.
    pub path: String,
    /// How many they are. Of bytes that are decoded first, it is how many
    /// they decode to.
    pub bytes: u64,
}

impl fmt::Display for Unexplained {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let s = if self.bytes == 1 { "" } else { "s" };
        write!(f, "{}: {} byte{s}", self.path, self.bytes)
    }
}

/// A field that holds others, while they are walked.
struct Open {
    /// The place after its last field.
    end: usize,
    array: bool,
    /// Its name, or its number in an array.
    name: String,
    /// How many fields were found in it so far.
    found: usize,
}

impl Lowered {
    /// The instances left out of what an engine found with the plan, in
    /// the order of the fields. Fields that are not those of the plan say
    /// nothing.
    pub fn left_out(&self, parsed: &Parsed) -> Vec<LeftOut> {
        let is = |field: &Field| matches!(field.reading, Reading::LeftOut(_));
        self.told(parsed, is, |path, span, field| {
            let Reading::LeftOut(why) = field.reading else {
                unreachable!("a field that is the mark of an instance");
            };
            let name = self.plan.fields.get(span.field as usize);
            LeftOut {
                path,
                name: name.cloned().unwrap_or_default(),
                why,
            }
        })
    }

    /// What nothing explains of a file, by what an engine found with the
    /// plan, in the order of the fields. A region of no byte is none.
    pub fn unexplained(&self, parsed: &Parsed) -> Vec<Unexplained> {
        if !self.leaves_unexplained() {
            return Vec::new();
        }
        let is = |field: &Field| field.unexplained;
        let mut all = self.told(parsed, is, |path, span, _| Unexplained {
            path,
            bytes: span.end - span.start,
        });
        all.retain(|one| one.bytes > 0);
        all
    }

    /// Whether a file may have bytes that the description says nothing
    /// explains.
    pub fn leaves_unexplained(&self) -> bool {
        self.fields.iter().any(|field| field.unexplained)
    }

    /// What is told of each field that is one of these, by its path.
    fn told<T>(
        &self,
        parsed: &Parsed,
        is: impl Fn(&Field) -> bool,
        one: impl Fn(String, &Span, &Field) -> T,
    ) -> Vec<T> {
        let mut told = Vec::new();
        let mut open: Vec<Open> = Vec::new();
        // What was found outside every field.
        let mut first = 0;
        for (index, span) in parsed.spans.iter().enumerate() {
            while open.pop_if(|last| last.end <= index).is_some() {}
            let Some(field) = self.fields.get(span.field as usize) else {
                continue;
            };
            let (array, nth) = match open.last_mut() {
                Some(holder) => (holder.array, &mut holder.found),
                None => (false, &mut first),
            };
            let name = match array {
                true => nth.to_string(),
                false => field.name.clone(),
            };
            *nth += 1;
            if is(field) {
                let held = open.iter().map(|holder| holder.name.as_str());
                let path: Vec<&str> = held.chain([name.as_str()]).collect();
                told.push(one(path.join("/"), span, field));
            } else if span.inside != 0 {
                open.push(Open {
                    end: (index + 1).saturating_add(span.inside as usize),
                    array: field.reading == Reading::Array,
                    name,
                    found: 0,
                });
            }
        }
        told
    }
}
