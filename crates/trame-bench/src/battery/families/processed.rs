//! Processed: bytes under `process` (xor with a key, a rotation of bits,
//! zlib), with a structure inside.

use trame_core::model::Process;
use trame_core::write::Put;

use super::{Ask, plain, sized};
use crate::battery::piece::{Bound, Held, Names, Piece, Role, Says, held, joined};
use crate::battery::rng::Rng;
use crate::battery::say::{expr, num, number, sized as in_bytes, user};
use crate::battery::ways::Way;

/// A number, then a structure in the bytes whose size it says, once a
/// process that is drawn is undone. One in four is under xor with a key
/// that a byte before it says.
pub fn part(rng: &mut Rng, names: &mut Names, inside: &Held) -> Piece {
    let way = Way::itself(rng);
    let (len, body, key) = (names.next("len"), names.next("body"), names.next("key"));
    let shift = rng.between(1, 7);
    let (process, words, keyed) = match rng.below(8) {
        0 | 1 => (Process::Zlib, "zlib", false),
        2 => (
            Process::Rol(expr(&shift.to_string())),
            "a rotation to the left",
            false,
        ),
        3 => (
            Process::Ror(expr(&shift.to_string())),
            "a rotation to the right",
            false,
        ),
        4 => {
            let key = rng.between(1, 255);
            (
                Process::Xor(expr(&key.to_string())),
                "xor with a byte",
                false,
            )
        }
        5 => {
            let key: Vec<String> = (0..rng.count(2, 6))
                .map(|_| rng.between(1, 255).to_string())
                .collect();
            let key = format!("[{}]", key.join(", "));
            (Process::Xor(expr(&key)), "xor with a few bytes", false)
        }
        _ => (
            Process::Xor(expr(&key)),
            "xor with a byte that the file says",
            true,
        ),
    };
    let mut field = in_bytes(user(&body, &inside.id), &len);
    field.process = Some(process);
    let mut seq = vec![number(&len, way.prim), field];
    if keyed {
        seq.insert(0, num(&key, "u1"));
    }
    let (id, values, drawn_key) = (body.clone(), inside.values.clone(), key.clone());
    let piece = Piece::of(seq, move |draw| {
        let mut all = Vec::new();
        if keyed {
            all.push((drawn_key.clone(), Put::Int(draw.rng.between(1, 255))));
        }
        all.push((id.clone(), values(draw)?));
        Ok(all)
    });
    let piece = piece
        .with(inside)
        .role(&len, Role::Length)
        .says(&len, Says::Size, &body)
        .note(&format!("a structure in bytes under {words}"));
    match keyed {
        true => piece.says(&key, Says::Key, &body),
        false => piece,
    }
}

/// At level 1, one structure under a process. At level 2, one in another,
/// and one more after them.
pub fn piece(ask: &mut Ask<'_>) -> Result<Piece, Bound> {
    let (rng, names) = (&mut *ask.rng, &mut *ask.names);
    let inner = |rng: &mut Rng, names: &mut Names, most: usize| {
        let pieces = vec![plain::few(rng, names, 2, 5), sized::filler(names, most)];
        held(&names.next("part"), pieces)
    };
    if ask.level == 1 {
        let inside = inner(rng, names, 1500)?;
        return Ok(part(rng, names, &inside));
    }
    let innermost = inner(rng, names, 600)?;
    let pieces = vec![
        plain::few(rng, names, 1, 3),
        part(rng, names, &innermost),
        sized::filler(names, 200),
    ];
    let outer = held(&names.next("part"), pieces)?;
    let other = inner(rng, names, 600)?;
    joined(vec![part(rng, names, &outer), part(rng, names, &other)])
}
