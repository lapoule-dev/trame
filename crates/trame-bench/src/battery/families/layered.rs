//! Layered: bytes under a layer (base64, hex, zlib, gzip, deflate, LZ4,
//! Zstandard, Snappy) with a structure inside, and two layers in one
//! another.
//!
//! The writer does not write a value under a layer yet. The structure inside
//! is made by the writer apart, from its own description; the code here
//! encodes its bytes with `trame_codec`, and gives them to the writer as
//! plain bytes ([`Piece::coded`]). The truth then reads the file through its
//! layers, as any other.

use std::sync::Arc;

use trame_codec::Settings;
use trame_core::model::{Alphabet, Attr, Codec, Layer, Level};
use trame_core::write::Put;

use super::{Ask, plain, sized};
use crate::battery::format::parser;
use crate::battery::piece::{Bound, Held, Names, Piece, Place, Role, Says, Values, held, joined};
use crate::battery::rng::Rng;
use crate::battery::say::{number, sized as in_bytes, user};
use crate::battery::ways::Way;

/// The codecs that write text, and those that compress.
pub const TEXT: [(Codec, &str); 3] = [
    (Codec::Base64(Alphabet::Standard), "base64"),
    (Codec::Base64(Alphabet::Url), "base64 of URLs"),
    (Codec::Hex, "hex"),
];
const PACKED: [(Codec, &str); 6] = [
    (Codec::Zlib, "zlib"),
    (Codec::Gzip, "gzip"),
    (Codec::Deflate, "deflate"),
    (Codec::Lz4, "LZ4"),
    (Codec::Zstd, "Zstandard"),
    (Codec::Snappy, "Snappy"),
];

/// Bytes as they stand under these layers, the outer one first.
fn encoded(codecs: &[Codec], mut bytes: Vec<u8>) -> Result<Vec<u8>, String> {
    for codec in codecs.iter().rev() {
        let codec = codec.of_bytes().ok_or("a layer that is a syntax")?;
        let mut out = Vec::new();
        trame_codec::encode(codec, &bytes, &Settings::default(), &mut out)
            .map_err(|why| format!("{why:?}"))?;
        bytes = out;
    }
    Ok(bytes)
}

/// The bytes of a structure under these layers, for each file: the
/// structure is made apart, by a writer of its own, and encoded here.
pub fn apart(inside: &Held, codecs: Vec<Codec>) -> Result<Values, Bound> {
    let (_, written) = inside.alone()?;
    let writer = Arc::new(parser(&written)?);
    let (id, values) = (inside.id.clone(), inside.values.clone());
    Ok(Arc::new(move |draw| {
        let made = writer.make(&values(draw)?);
        let made = made.map_err(|why| format!("{id}: {why}"))?;
        Ok(Put::Bytes(encoded(&codecs, made.bytes)?))
    }))
}

/// The same field under these layers, the outer one first.
pub fn under(mut field: Attr, codecs: &[Codec]) -> Attr {
    let layer = |codec: &Codec| Layer::new(*codec, Level::Frozen);
    field.layers = codecs.iter().map(layer).collect();
    field
}

/// A number, then a structure under these layers in the bytes whose size it
/// says.
pub fn part(
    rng: &mut Rng,
    names: &mut Names,
    inside: &Held,
    layers: &[(Codec, &str)],
) -> Result<Piece, Bound> {
    let way = Way::itself(rng);
    let (len, body) = (names.next("len"), names.next("body"));
    let codecs: Vec<Codec> = layers.iter().map(|(codec, _)| *codec).collect();
    let field = under(in_bytes(user(&body, &inside.id), &len), &codecs);
    let seq = vec![number(&len, way.prim), field];
    let (id, bytes) = (body.clone(), apart(inside, codecs)?);
    let mut piece = Piece::of(seq, move |draw| Ok(vec![(id.clone(), bytes(draw)?)]));
    piece.coded.push(Place::here(&body));
    let words: Vec<&str> = layers.iter().map(|(_, words)| *words).collect();
    let words = match words.is_empty() {
        true => "a structure in bytes that the code of the battery makes".to_string(),
        false => format!("a structure in bytes under {}", words.join(" over ")),
    };
    Ok(piece
        .with(inside)
        .role(&len, Role::Length)
        .says(&len, Says::Size, &body)
        .note(&words))
}

/// At level 1, one structure under one layer. At level 2, one under two
/// layers, text over what compresses, and one whose structure holds
/// another under a layer of its own.
pub fn piece(ask: &mut Ask<'_>) -> Result<Piece, Bound> {
    let (rng, names) = (&mut *ask.rng, &mut *ask.names);
    let inner = |rng: &mut Rng, names: &mut Names, most: usize| {
        let pieces = vec![plain::few(rng, names, 2, 5), sized::filler(names, most)];
        held(&names.next("part"), pieces)
    };
    if ask.level == 1 {
        let inside = inner(rng, names, 1500)?;
        let all: Vec<(Codec, &str)> = TEXT.iter().chain(&PACKED).copied().collect();
        let layer = *rng.pick(&all);
        return part(rng, names, &inside, &[layer]);
    }
    let first = inner(rng, names, 900)?;
    let two = [*rng.pick(&TEXT), *rng.pick(&PACKED)];
    let first = part(rng, names, &first, &two)?;
    let innermost = inner(rng, names, 500)?;
    let (packed, text) = (*rng.pick(&PACKED), *rng.pick(&TEXT));
    let pieces = vec![
        plain::few(rng, names, 1, 3),
        part(rng, names, &innermost, &[packed])?,
        sized::filler(names, 100),
    ];
    let outer = held(&names.next("part"), pieces)?;
    let second = part(rng, names, &outer, &[text])?;
    joined(vec![first, second])
}
