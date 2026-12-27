//! Strings: texts of a fixed size with padding, texts ended by a byte, in
//! several encodings.

use trame_core::model::{Attr, Extent, Size, Terminator, What};
use trame_core::write::Put;

use super::Ask;
use crate::battery::piece::{Bound, Draw, Names, Piece, Role, Says, held, joined};
use crate::battery::rng::Rng;
use crate::battery::say::{expr, named, number, sized, times, user};
use crate::battery::values::words;
use crate::battery::ways::Way;

/// The letters that texts of an encoding are drawn among, besides the small
/// letters and the space that every one has.
fn letters(encoding: &str) -> &'static [char] {
    match encoding {
        "ASCII" => &[],
        "ISO-8859-1" => &['é', 'ü', 'ñ', 'ß', 'Å'],
        _ => &['é', 'ß', 'ж', 'λ', '日', '本', '€'],
    }
}

/// A text of so many characters at most, with some letters of its encoding.
fn text(rng: &mut Rng, encoding: &str, most: usize) -> String {
    let len = rng.count(0, most);
    let plain = words(rng, len);
    let other = letters(encoding);
    if other.is_empty() {
        return plain;
    }
    let one = |letter: char| match rng.one_in(9) {
        true if letter != ' ' => *rng.pick(other),
        _ => letter,
    };
    plain.chars().map(one).collect()
}

/// How many bytes a text takes in an encoding.
fn size(text: &str, encoding: &str) -> usize {
    match encoding {
        "UTF-8" => text.len(),
        "UTF-16LE" | "UTF-16BE" => 2 * text.encode_utf16().count(),
        _ => text.chars().count(),
    }
}

fn string(id: &str, encoding: &str, zero_ended: bool) -> Attr {
    let encoding = Some(encoding.to_string());
    named(
        id,
        What::Str {
            encoding,
            zero_ended,
        },
    )
}

/// What a string of the family is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    /// So many bytes, the text and then padding.
    Padded,
    /// So many bytes, the text, a zero and whatever follows it.
    Within,
    /// To a zero.
    Zero,
    /// To another byte.
    Ended,
    /// After a number that says its size.
    Sized,
}

/// One string, of a kind and an encoding that are drawn.
pub fn one(rng: &mut Rng, names: &mut Names) -> Piece {
    let kind = *rng.pick(&[
        Kind::Padded,
        Kind::Padded,
        Kind::Within,
        Kind::Zero,
        Kind::Ended,
        Kind::Sized,
    ]);
    // A text of two bytes a character is not ended by one byte.
    let encodings: &[&str] = match kind {
        Kind::Sized => &["UTF-16LE", "UTF-16BE", "UTF-8", "ISO-8859-1"],
        _ => &["ASCII", "UTF-8", "ISO-8859-1"],
    };
    let encoding = *rng.pick(encodings);
    let id = names.next("text");
    let room = rng.count(4, 40);
    // What pads is no letter of a text, and no text ends with it.
    let pad = *rng.pick(&[0x20, 0x00, 0x2e]);
    let end = *rng.pick(b";\n|\t");
    let fixed = |terminator, pad_right| Extent::Sized {
        size: Size::Bytes(expr(&room.to_string())),
        terminator,
        pad_right,
    };
    let mut seq = Vec::new();
    let mut piece = Piece::default();
    let field = match kind {
        Kind::Padded => Attr {
            extent: Some(fixed(None, Some(pad))),
            ..string(&id, encoding, false)
        },
        Kind::Within => Attr {
            extent: Some(fixed(Some(Terminator::new(0)), None)),
            ..string(&id, encoding, false)
        },
        Kind::Zero => string(&id, encoding, true),
        Kind::Ended => Attr {
            extent: Some(Extent::Terminated(Terminator::new(end))),
            ..string(&id, encoding, false)
        },
        Kind::Sized => {
            let way = Way::itself(rng);
            let len = names.next("len");
            seq.push(number(&len, way.prim));
            piece = piece.role(&len, Role::Length).says(&len, Says::Size, &id);
            sized(string(&id, encoding, false), &len)
        }
    };
    seq.push(field);
    piece.seq = seq;
    let most = match kind {
        // One byte is left for the zero.
        Kind::Within => room - 1,
        Kind::Padded => room,
        _ => 60,
    };
    piece.fields = std::sync::Arc::new(move |draw: &mut Draw<'_>| {
        let mut drawn = text(draw.rng, encoding, most);
        // A fixed size holds the bytes of the text, not its characters.
        while matches!(kind, Kind::Padded | Kind::Within) && size(&drawn, encoding) > most {
            drawn.pop();
        }
        Ok(vec![(id.clone(), Put::Str(drawn.trim_end().to_string()))])
    });
    piece
}

/// At level 1, a few strings of several kinds. At level 2, a list of
/// records of strings after its count as well.
pub fn piece(ask: &mut Ask<'_>) -> Result<Piece, Bound> {
    let (rng, names) = (&mut *ask.rng, &mut *ask.names);
    let count = rng.count(6, 10);
    let mut pieces: Vec<Piece> = (0..count).map(|_| one(rng, names)).collect();
    if ask.level == 1 {
        return Ok(joined(pieces)?.note(
            "texts of a fixed size with padding, ended by a byte, after their size, in several encodings",
        ));
    }
    let inside = (0..rng.count(2, 3)).map(|_| one(rng, names)).collect();
    let record = held(&names.next("entry"), inside)?;
    let way = Way::itself(rng);
    let (counter, list) = (names.next("count"), names.next("entries"));
    let seq = vec![
        number(&counter, way.prim),
        times(user(&list, &record.id), &counter),
    ];
    let (said, values) = (list.clone(), record.values.clone());
    let listed = Piece::of(seq, move |draw| {
        let count = draw.some(0, 30);
        let all: Result<Vec<Put>, String> = (0..count).map(|_| values(draw)).collect();
        Ok(vec![(list.clone(), Put::List(all?.into()))])
    });
    pieces.push(listed.with(&record).role(&counter, Role::Count).says(
        &counter,
        Says::Count,
        &said,
    ));
    Ok(joined(pieces)?
        .note("texts of several kinds and encodings, and records of texts after their count"))
}
