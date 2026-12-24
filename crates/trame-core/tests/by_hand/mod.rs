//! What the plans written by hand find in JSON and in YAML, and what the
//! structures of the model do, in the same words.
//!
//! A plan by hand names what it finds; a structure of the model says what
//! each piece is worth. Both say where the maps, the lists and the scalars
//! are, and that is what is compared. A string by hand has its quotes, one
//! of the model has not.

use trame_core::model::{Constant, Meaning};

/// What was found, in one word, where it starts and where it ends.
pub type Found = (String, usize, usize);

const TEXT: &str = "text";
/// What stands for something else in a text.
const PIECE: &str = "piece";

/// The word for a meaning, for [`of_the_model`].
pub fn word(meaning: &Meaning) -> String {
    match meaning {
        Meaning::Map => "map".into(),
        Meaning::List => "list".into(),
        Meaning::Text => TEXT.into(),
        Meaning::Char | Meaning::Is(Constant::Str(_)) => PIECE.into(),
        Meaning::Is(_) => "constant".into(),
        Meaning::Number { base } => format!("base {base}"),
    }
}

/// What a structure of the model found, each named by [`word`].
pub fn of_the_model(found: Vec<Found>) -> Vec<Found> {
    // Where the last text ends: what is before is a piece of it.
    let mut until = 0;
    let mut all = Vec::new();
    for (word, start, end) in found {
        if start < until || word == PIECE {
            continue;
        }
        let start = match word.as_str() {
            "map" | "list" => {
                all.push((word, start, end));
                continue;
            }
            // A value that is missing covers no byte.
            "constant" if start == end => continue,
            // The plan by hand has what says the base.
            "base 8" | "base 16" => start - 2,
            TEXT => {
                until = end;
                start
            }
            _ => start,
        };
        all.push(("scalar".into(), start, end));
    }
    all
}

/// What a plan by hand found in this input.
pub fn of_the_plan(input: &[u8], found: Vec<Found>) -> Vec<Found> {
    let mut all = Vec::new();
    for (name, start, end) in found {
        let word = match name.as_str() {
            "object" | "map" => "map",
            "array" | "seq" => "list",
            "comment" => continue,
            _ => "scalar",
        };
        if word != "scalar" {
            all.push((word.into(), start, end));
            continue;
        }
        // By hand, a key goes up to its colon, and a tab is a character as
        // any other: around a scalar it is white space.
        let white = |byte: &&u8| b" \t".contains(byte);
        let start = start + input[start..end].iter().take_while(white).count();
        let text = &input[start..end];
        let text = &text[..text.len() - text.iter().rev().take_while(white).count()];
        let (start, end) = match text {
            [] => continue,
            [b'"' | b'\'', .., _] => (start + 1, start + text.len() - 1),
            _ => (start, start + text.len()),
        };
        all.push((word.into(), start, end));
    }
    all
}
