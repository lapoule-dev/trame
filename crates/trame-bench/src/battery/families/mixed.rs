//! Mixed: binary that holds text, and text that holds binary under a layer.
//!
//! The text is rows of a drawn syntax ([`super::text::rows`]). The writer
//! writes a description that is text and nothing else, or one that has no
//! text: where both stand in one description, the inner part is made apart
//! by a writer of its own, and given as bytes ([`Piece::coded`]).

use trame_core::model::{Codec, Extent, Terminator};
use trame_core::write::Put;

use super::{Ask, layered, plain, sized, text};
use crate::battery::piece::{Bound, Names, Piece, Place, Role, held, joined};
use crate::battery::rng::Rng;
use crate::battery::say::{all, constant, user};
use crate::battery::values::letters;

/// A structure in binary that holds rows of text in bytes whose size a
/// number says.
fn binary_with_text(rng: &mut Rng, names: &mut Names, most: usize) -> Result<Piece, Bound> {
    let table = text::rows(rng, names, most)?;
    let part = layered::part(rng, names, &table, &[])?;
    Ok(part.note("binary that holds rows of text in bytes whose size a number says"))
}

/// At level 1, binary that holds text. At level 2 the file is text: lines
/// of a key and a structure in binary under a layer that writes text, and
/// that structure holds rows of text itself.
pub fn piece(ask: &mut Ask<'_>) -> Result<Piece, Bound> {
    let (rng, names) = (&mut *ask.rng, &mut *ask.names);
    if ask.level == 1 {
        return binary_with_text(rng, names, 60);
    }
    let pieces = vec![
        plain::few(rng, names, 1, 3),
        binary_with_text(rng, names, 8)?,
        sized::filler(names, 40),
    ];
    let inside = held(&names.next("record"), pieces)?;
    let (codec, words) = *rng.pick(&layered::TEXT);
    let len = rng.count(2, 6);
    let key = format!("{}=", letters(rng, len));
    // A line: the key, then the structure under its layer up to the end of
    // the line.
    let mut body = layered::under(user("body", &inside.id), &[codec]);
    body.extent = Some(Extent::Terminated(Terminator::new(b'\n')));
    let bytes = layered::apart(&inside, vec![codec as Codec])?;
    let mut line = Piece::of(vec![constant("key", key.as_bytes()), body], move |draw| {
        Ok(vec![("body".into(), bytes(draw)?)])
    });
    line.coded.push(Place::here("body"));
    // The key is the same in every line: a constant, and so a magic. A
    // tag is a value that chooses among several.
    let line = line.with(&inside);
    let line = held(&names.next("line"), vec![line])?;
    let len = rng.count(3, 8);
    let first = format!("#{}\n", letters(rng, len));
    let (magic, lines, each) = (
        names.next("magic"),
        names.next("lines"),
        line.values.clone(),
    );
    let seq = vec![
        constant(&magic, first.as_bytes()),
        all(user(&lines, &line.id)),
    ];
    let mut file = Piece::of(seq, move |draw| {
        let count = draw.some(1, 12);
        let every: Result<Vec<Put>, String> = (0..count).map(|_| each(draw)).collect();
        Ok(vec![(lines.clone(), Put::List(every?.into()))])
    });
    file.to_end = true;
    let file = file.with(&line).role(&magic, Role::Magic).note(&format!(
        "text: lines of a key and a structure in binary under {words}, to the end"
    ));
    joined(vec![file])
}
