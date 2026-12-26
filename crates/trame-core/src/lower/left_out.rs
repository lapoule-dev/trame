//! The instances that a file is without: read from the marks that the plan
//! left among the fields it found.

use std::fmt;

use crate::plan::Parsed;

use super::{Lowered, Missing, Reading};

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
        let mut left = Vec::new();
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
            if let Reading::LeftOut(why) = field.reading {
                let held = open.iter().map(|holder| holder.name.as_str());
                let path: Vec<&str> = held.chain([name.as_str()]).collect();
                left.push(LeftOut {
                    path: path.join("/"),
                    name: self
                        .plan
                        .fields
                        .get(span.field as usize)
                        .cloned()
                        .unwrap_or_default(),
                    why,
                });
            } else if span.inside != 0 {
                open.push(Open {
                    end: (index + 1).saturating_add(span.inside as usize),
                    array: field.reading == Reading::Array,
                    name,
                    found: 0,
                });
            }
        }
        left
    }
}
