//! Structures written with the types of the model: checked, stored, lowered.

#[path = "../by_hand/mod.rs"]
mod by_hand;
mod check;
mod check_bound;
mod columns;
#[path = "../composite_json/mod.rs"]
mod composite_json;
mod composite_types;
mod deps;
mod drawn;
mod enrich;
mod found;
mod functions_handed;
mod known;
mod lower_composites;
mod lower_nav_model;
mod lower_process;
mod lower_text;
mod nesting;
mod syntax_layers;
mod syntax_values;
mod tree_index;
mod types_of_values;
mod values_of_a_file;
mod written;

use trame_core::hash::Hash;
use trame_core::model::Library;
use trame_core::model::store::{Error, ErrorKind, parse, to_bytes};

/// The stored form, which is read back as it was, with the same hash.
#[track_caller]
fn kept(library: &Library) -> Vec<u8> {
    let bytes = to_bytes(library);
    let back = parse(&bytes).unwrap_or_else(|error| panic!("{error}"));
    assert_eq!(&back, library);
    assert_eq!(back.hash(), library.hash());
    assert_eq!(to_bytes(&back), bytes);
    bytes
}

/// Libraries that differ by one thing each: all are kept, and no two have
/// one hash or one writing.
#[track_caller]
fn told_apart(libraries: &[Library]) {
    let all: Vec<(Hash, Vec<u8>)> = libraries
        .iter()
        .map(|one| (one.hash(), kept(one)))
        .collect();
    for (i, (hash, bytes)) in all.iter().enumerate() {
        for (j, (other_hash, other_bytes)) in all.iter().enumerate().skip(i + 1) {
            assert_ne!(hash, other_hash, "hashes of {i} and {j}");
            assert_ne!(bytes, other_bytes, "writings of {i} and {j}");
        }
    }
}

/// Two libraries written alike up to a tag: another tag there is refused.
#[track_caller]
fn unknown_tag(what: &'static str, one: &Library, other: &Library) {
    let (mut bytes, others) = (kept(one), kept(other));
    let at = bytes.iter().zip(&others).position(|(a, b)| a != b);
    let at = at.expect("two writings");
    bytes[at] = 99;
    let kind = ErrorKind::Tag { what, tag: 99 };
    assert_eq!(parse(&bytes), Err(Error { at, kind }));
}
