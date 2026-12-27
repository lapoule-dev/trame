//! The layers over the bytes of a field, said in a description by the key
//! `-layers`: one that Kaitai's own tools pass over, as all those that start
//! with `-`.
//!
//! ```yaml
//! seq:
//!   - id: page
//!     size: len_page
//!     type: page
//!     -layers: [base64, gzip]
//! ```
//!
//! The bytes that the field has in the file, those that its size counts or
//! that its terminator ends, are decoded by each layer in turn, the outer
//! one first: here the text of a base64, which holds a file of gzip. The
//! field is then what its type reads in what comes out of the last.
//!
//! A layer is one of the names of [`CODECS`]. Nothing is known then of who
//! wrote the bytes, and they are kept as they are ([`Level::Frozen`]). With
//! what its encoder was told, it is a mapping, and encoding again gives the
//! same bytes ([`Level::Exact`]): `{codec: base64, padding: false}`. A
//! setting is one of the names of [`KNOBS`], and its value an expression.
//!
//! The last layer may be a syntax, one of the names of [`SYNTAXES`]: what
//! comes out of the layers before it is a text, and the type of the field
//! speaks of the tree that the text writes, which is kept as it is written
//! ([`Level::Tree`]). `{codec: json}` says the same as `json`, as it does for
//! any codec: a syntax takes no setting, and what is kept of it is its tree.
//!
//! ```yaml
//! seq:
//!   - id: document
//!     size-eos: true
//!     type: document
//!     -layers: [gzip, json]
//! types:
//!   document:
//!     instances:
//!       name: {value: '_io["name"].as<str>'}
//! ```
//!
//! The codec may be chosen by a value of the file, as a type is, and `none`
//! is then no layer: the bytes are read as they stand.
//!
//! ```yaml
//! -layers: [{switch-on: codec, cases: {0: none, 1: snappy, 2: gzip}}]
//! ```
//!
//! Where no case has the value and none is `_`, nothing says what the bytes
//! are in, and there is no match. A choice is a codec too, when settings go
//! with it: `{codec: {switch-on: ..., cases: ...}, effort: 9}`. They are for
//! those of the codecs that take them.

use trame_core::model::{Alphabet, Codec, Coding, Knob, Layer, Level, Setting};

use crate::import::{Res, expression, key_text, mapping, refuse, switch, text};
use crate::yaml::Yaml;

/// The key of a field that says its layers.
pub(crate) const KEY: &str = "-layers";

/// What each codec of bytes is named.
pub const CODECS: [(&str, Codec); 10] = [
    ("deflate", Codec::Deflate),
    ("zlib", Codec::Zlib),
    ("gzip", Codec::Gzip),
    ("lz4", Codec::Lz4),
    ("lz4-block", Codec::Lz4Block),
    ("zstd", Codec::Zstd),
    ("snappy", Codec::Snappy),
    ("base64", Codec::Base64(Alphabet::Standard)),
    ("base64url", Codec::Base64(Alphabet::Url)),
    ("hex", Codec::Hex),
];

/// What each syntax is named: a layer that gives a tree, and no bytes.
pub const SYNTAXES: [(&str, Codec); 2] = [("json", Codec::Json), ("yaml", Codec::Yaml)];

/// No layer, as a case of a choice.
const NONE: &str = "none";

/// What each thing that an encoder can be told is named.
pub const KNOBS: [(&str, Knob); 8] = [
    ("padding", Knob::Padding),
    ("line-width", Knob::LineWidth),
    ("line-end", Knob::LineEnd),
    ("upper", Knob::Upper),
    ("effort", Knob::Effort),
    ("window", Knob::Window),
    ("memory", Knob::Memory),
    ("strategy", Knob::Strategy),
];

/// The codec of this name; `construct` is what is refused of any other.
pub(crate) fn codec(node: &Yaml, construct: &str) -> Res<Codec> {
    let name = text(node, construct)?;
    match CODECS.iter().find(|(known, _)| *known == name) {
        Some((_, codec)) => Ok(*codec),
        None => refuse(node, construct, format!("`{name}` is no codec")),
    }
}

/// The codec of a layer: one of bytes, or a syntax.
fn of_layer(node: &Yaml) -> Res<Codec> {
    let syntax = |(name, _): &&(&str, Codec)| node.text() == Some(*name);
    match SYNTAXES.iter().find(syntax) {
        Some((_, codec)) => Ok(*codec),
        None => codec(node, "layers/codec"),
    }
}

/// What a thing that an encoder can be told is named.
pub(crate) fn told(knob: Knob) -> &'static str {
    let named = KNOBS.iter().find(|(_, known)| *known == knob);
    named.map_or("?", |(name, _)| name)
}

/// The layers of a field, as the value of the key says them.
pub(crate) fn layers(key: &Yaml, node: &Yaml) -> Res<Vec<Layer>> {
    match node {
        Yaml::Seq(all) if !all.is_empty() => all.iter().map(layer).collect(),
        _ => refuse(key, "layers/not a list", "a list of layers is expected"),
    }
}

/// The codec of a layer, or what chooses it.
fn coding(node: &Yaml) -> Res<Coding> {
    if !matches!(node, Yaml::Map(_)) {
        return Ok(of_layer(node)?.into());
    }
    let case = |case: &Yaml| match case.text() {
        Some(NONE) => Ok(None),
        _ => of_layer(case).map(Some),
    };
    let choice = switch(node, "layers/switch-on", case, |_| &mut [])?;
    Ok(choice.into())
}

/// How a layer gives its bytes back when nothing is said of its encoder: a
/// syntax by the tree that it gives, which has all that the text says, and a
/// codec by the bytes, which are kept. A choice is one of codecs.
fn level(coded: &Coding) -> Level {
    match coded {
        Coding::Fixed(codec) if codec.of_bytes().is_none() => Level::Tree,
        Coding::Fixed(_) | Coding::Switch(_) => Level::Frozen,
    }
}

/// One layer: its codec, or a mapping of what its encoder was told too.
fn layer(node: &Yaml) -> Res<Layer> {
    if !matches!(node, Yaml::Map(_)) || node.get("switch-on").is_some() {
        let coded = coding(node)?;
        let level = level(&coded);
        return Ok(Layer::new(coded, level));
    }
    let (mut coded, mut settings) = (None, Vec::new());
    for (key, value) in mapping(node, "layers/not a mapping")? {
        match key_text(key, "layers")? {
            "codec" => coded = Some(coding(value)?),
            name => {
                let Some((_, knob)) = KNOBS.iter().find(|(known, _)| *known == name) else {
                    return refuse(key, format!("unknown key/layers: {name}"), "not known");
                };
                let value = Some(expression(value, "layers/setting")?);
                settings.push(Setting { knob: *knob, value });
            }
        }
    }
    let Some(coded) = coded else {
        return refuse(node, "layers/codec", "a layer has a codec");
    };
    let level = match settings.is_empty() {
        true => level(&coded),
        false => Level::Exact(settings),
    };
    Ok(Layer::new(coded, level))
}
