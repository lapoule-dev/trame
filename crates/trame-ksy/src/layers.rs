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

use trame_core::model::{Alphabet, Codec, Knob, Layer, Level, Setting};

use crate::import::{Res, expression, key_text, mapping, refuse, text};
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

/// One layer: its name, or a mapping of what its encoder was told too.
fn layer(node: &Yaml) -> Res<Layer> {
    if !matches!(node, Yaml::Map(_)) {
        return Ok(Layer::new(codec(node, "layers/codec")?, Level::Frozen));
    }
    let (mut coded, mut settings) = (None, Vec::new());
    for (key, value) in mapping(node, "layers/not a mapping")? {
        match key_text(key, "layers")? {
            "codec" => coded = Some(codec(value, "layers/codec")?),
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
        true => Level::Frozen,
        false => Level::Exact(settings),
    };
    Ok(Layer::new(coded, level))
}
