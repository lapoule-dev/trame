//! The keys that start with `-` and are read: those of trame itself.
//!
//! Kaitai's own tools pass over any key that starts with `-`, and so does
//! the importer: they are the notes of someone else. One that was meant for
//! trame would then say nothing, and no one would know. So one of ours that
//! stands where it is not read is refused, and so is one that is nearly one
//! of ours: a `-layer`, a `-Relation`.

use crate::import::{Res, refuse};
use crate::yaml::Yaml;
use crate::{joins, layers, relations};

/// The key of a field of bytes that nothing explains
/// ([`What::Opaque`](trame_core::model::What::Opaque)), whose value is then
/// true. They have a size or a terminator, as any bytes do, and no type.
pub(crate) const OPAQUE: &str = "-opaque";

/// The keys that are ours, and where each is read.
const OURS: [(&str, &str); 4] = [
    (relations::KEY, "a field that is read"),
    (layers::KEY, "a field that is read"),
    (OPAQUE, "a field that is read"),
    (joins::KEY, "an instance that is read"),
];

pub(crate) fn is(name: &str) -> bool {
    OURS.iter().any(|(ours, _)| *ours == name)
}

/// Passes over a note, a key that starts with `-` and that is not read where
/// it stands.
pub(crate) fn passed(key: &Yaml, name: &str) -> Res<()> {
    let written = name.trim_start_matches('-').to_ascii_lowercase();
    for (ours, place) in OURS {
        if name == ours {
            let said = format!("`{ours}` goes on {place}, and says nothing here");
            return refuse(key, format!("misplaced key/{ours}"), said);
        }
        if near(&written.replace('_', "-"), &ours[1..]) {
            let said = format!("no such key: is it `{ours}`?");
            return refuse(key, format!("unknown key/{name}"), said);
        }
    }
    Ok(())
}

/// Whether a word is another one, but for one letter added, taken away or
/// changed after the first, or two neighbours that changed places.
fn near(written: &str, ours: &str) -> bool {
    let [mut written, mut ours] = [written, ours].map(str::as_bytes);
    if written.first() != ours.first() {
        return false;
    }
    let same = |ends: (Option<&u8>, Option<&u8>)| ends.0.is_some() && ends.0 == ends.1;
    while same((written.first(), ours.first())) {
        (written, ours) = (&written[1..], &ours[1..]);
    }
    while same((written.last(), ours.last())) {
        written = &written[..written.len() - 1];
        ours = &ours[..ours.len() - 1];
    }
    match (written, ours) {
        ([a, b], [c, d]) => (a, b) == (d, c),
        _ => written.len() <= 1 && ours.len() <= 1,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_word_is_near_when_one_letter_is_not_that_of_the_other() {
        for (written, ours, expected) in [
            ("layers", "layers", true),
            ("layer", "layers", true),
            ("lyers", "layers", true),
            ("layesr", "layers", true),
            ("layerss", "layers", true),
            ("lay", "layers", false),
            ("layout", "layers", false),
            ("players", "layers", false),
            ("layers-of-it", "layers", false),
            ("", "layers", false),
            ("relations", "relation", true),
            ("realtion", "relation", true),
            ("relatoin", "relation", true),
            ("rotation", "relation", false),
            ("revision", "relation", false),
            ("joins", "join", true),
            ("joined", "join", false),
            ("jon", "join", true),
        ] {
            assert_eq!(near(written, ours), expected, "{written} {ours}");
        }
    }
}
