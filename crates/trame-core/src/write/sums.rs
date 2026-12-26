//! The relations of a description in a file: which do not hold.

use super::{Put, Writer, digits_like};
use crate::computed::{Related, Worth};
use crate::expr::EvalError;
use crate::plan::Parsed;

/// A relation that does not hold in a file, or that is not known to.
#[derive(Clone, Debug, PartialEq)]
pub struct Unheld {
    /// The field, by its place among those of the run.
    pub field: usize,
    /// Which of its numbers, for an array of numbers that is one field.
    pub number: Option<usize>,
    /// Whether it says a checksum.
    pub is_checksum: bool,
    /// What the field is, or why that is not known.
    pub is: Result<Put, String>,
    /// What it should be, or why that cannot be worked out.
    pub wanted: Result<Put, String>,
}

impl Writer<'_> {
    /// The relations that the description states and that do not hold in a
    /// file, in the order of its fields: [`Unheld`]. The file is what the
    /// description says all the same.
    pub fn unheld(&self, input: &[u8], parsed: &Parsed) -> Vec<Unheld> {
        if !self.library.has_relations() {
            return Vec::new();
        }
        self.look(input, parsed, |values, reads| {
            let related = values.related(reads);
            let wrong = related.iter().filter_map(|one| {
                let wanted = values.wanted(one).transpose()?;
                let is = values.is_worth(one);
                let holds = is.is_ok() && is == wanted;
                (!holds).then(|| told(one, values.text_said(one), is, wanted))
            });
            wrong.collect()
        })
    }
}

fn told(
    one: &Related<'_>,
    text: Option<String>,
    is: Result<Worth, EvalError>,
    wanted: Result<Worth, EvalError>,
) -> Unheld {
    let put = |worth: Worth| put(worth, one, text.as_deref());
    let (field, number) = one.leaf;
    Unheld {
        field,
        number,
        is_checksum: one.relation.is_checksum(),
        // Digits are told as the text that they are.
        is: match (is, &text) {
            (Ok(_), Some(text)) => Ok(Put::Str(text.clone())),
            (is, _) => is.map(put).map_err(|why| why.to_string()),
        },
        wanted: wanted.map(put).map_err(|why| why.to_string()),
    }
}

/// The value that a field is given to be worth something. A number in digits
/// takes the place of those that the text has: with the zeros or the spaces
/// that these start with, and what follows them.
fn put(worth: Worth, one: &Related<'_>, text: Option<&str>) -> Put {
    let number = match worth {
        Worth::Number(number) => return Put::Int(number),
        Worth::Bytes(bytes) => return Put::Bytes(bytes),
        Worth::Digits(number) => number,
    };
    let old = text.unwrap_or_default();
    let mut text = digits_like(old, number, one.relation.base.unwrap_or(10));
    let after = old.len() - old.trim_end_matches(['\0', ' ']).len();
    // Digits that need the place of what follows take it.
    let after = after.min(old.len().saturating_sub(text.len()));
    text.push_str(&old[old.len() - after..]);
    Put::Str(text)
}
