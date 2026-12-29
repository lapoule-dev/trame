//! What the tests of layers that are written share.
#![allow(dead_code)]

use trame_codec::{Settings, encode};
use trame_core::model::{Attr, InstanceBody, Knob, Layer, Level, Library, Setting, Type};
use trame_ksy::layers::CODECS;

/// The codec of bytes that a description names.
pub fn codec(name: &str) -> trame_codec::Codec {
    let codec = CODECS.iter().find(|(known, _)| *known == name);
    let codec = codec.and_then(|(_, codec)| codec.of_bytes());
    codec.unwrap_or_else(|| panic!("{name} is no codec of bytes"))
}

/// These bytes under layers, by the names that a description gives them, the
/// outer one first, as the encoders write them when they are told nothing.
pub fn under(layers: &str, content: &[u8]) -> Vec<u8> {
    let mut all = content.to_vec();
    let names = layers.split([' ', ',']).filter(|name| !name.is_empty());
    for name in names.rev() {
        let content = all.clone();
        encode(codec(name), &content, &Settings::default(), &mut all).unwrap();
    }
    all
}

/// What gives the level of a layer.
pub type Levelled = dyn Fn(&Layer) -> Level;

/// Sets the level of every layer of a library.
pub fn at_level(mut library: Library, level: &Levelled) -> Library {
    fn of_attr(attr: &mut Attr, level: &Levelled) {
        for layer in &mut attr.layers {
            layer.level = level(layer);
        }
    }
    fn of_type(ty: &mut Type, level: &Levelled) {
        ty.seq.iter_mut().for_each(|attr| of_attr(attr, level));
        for instance in &mut ty.instances {
            if let InstanceBody::Read { attr, .. } = &mut instance.body {
                of_attr(attr, level);
            }
        }
        ty.types.iter_mut().for_each(|ty| of_type(ty, level));
    }
    library.roots.iter_mut().for_each(|ty| of_type(ty, level));
    library
}

/// The level exact, with every setting that the encoder of the codec takes
/// recorded with the data.
pub fn recorded(layer: &Layer) -> Level {
    let codec = layer.codec.codecs().next();
    let codec = codec.and_then(|codec| codec.of_bytes());
    let knobs = codec.map_or(&[][..], |codec| codec.knobs());
    let knob = |knob: &trame_codec::Knob| match knob {
        trame_codec::Knob::Padding => Knob::Padding,
        trame_codec::Knob::LineWidth => Knob::LineWidth,
        trame_codec::Knob::LineEnd => Knob::LineEnd,
        trame_codec::Knob::Upper => Knob::Upper,
        trame_codec::Knob::Effort => Knob::Effort,
        trame_codec::Knob::Window => Knob::Window,
        trame_codec::Knob::Memory => Knob::Memory,
        trame_codec::Knob::Strategy => Knob::Strategy,
    };
    let setting = |one| Setting {
        knob: knob(one),
        value: None,
    };
    Level::Exact(knobs.iter().map(setting).collect())
}

/// The files that other programs wrote, each with the codec that it is
/// under (`trame-codec/tests/data`, where `make.py` says how each was made).
pub const FILES: [(&str, &str); 18] = [
    ("base64", "base64-76.txt"),
    ("base64", "base64-crlf.txt"),
    ("base64url", "base64url.txt"),
    ("hex", "hex.txt"),
    ("hex", "hex-60.txt"),
    ("hex", "hex-upper.txt"),
    ("zlib", "zlib-9.bin"),
    ("zlib", "zlib-runs.bin"),
    ("zlib", "zlib-ng-3.bin"),
    ("zlib", "zlib-ng-8.bin"),
    ("deflate", "deflate.bin"),
    ("gzip", "gzip-name.bin"),
    ("gzip", "gzip-stdin.bin"),
    ("lz4", "lz4-linked.bin"),
    ("lz4", "lz4-size.bin"),
    ("lz4", "lz4-high.bin"),
    ("zstd", "zstd-3.bin"),
    ("zstd", "zstd-19.bin"),
];

/// One of these files.
pub fn data(name: &str) -> Vec<u8> {
    let path = format!(
        "{}/../trame-codec/tests/data/{name}",
        env!("CARGO_MANIFEST_DIR")
    );
    std::fs::read(&path).unwrap_or_else(|error| panic!("{path}: {error}"))
}
