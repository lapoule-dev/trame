//! Layers, written: the bytes that a field has under codecs, encoded again.
//!
//! A run decodes the bytes of a field by its `process`, then by each of its
//! layers, the outer one first: each gives a stream, which the next one
//! reads. A writer goes the other way. What is under the last layer is
//! written first, then each stream is encoded into the one that it was
//! decoded from, the inner one first, down to the bytes of the file.
//!
//! How a layer is encoded follows its level ([`Level`]):
//!
//! - what did not change under it keeps the bytes that it had, at any level;
//! - at the level exact, what changed is encoded with the settings that the
//!   description states. Those that it says are recorded with the data are
//!   found again from the bytes of the file ([`trame_codec::told`]). When
//!   none gives these bytes back, what they show is kept, as the width of
//!   their lines, and the rest is by default ([`trame_codec::shown`]);
//! - at the level frozen, and for bytes at the level of a tree, what changed
//!   is encoded with the settings by default.
//!
//! When the settings that are used do not give the bytes that the file had
//! for what it held, all the bytes of the layer are others, and not only
//! those of what changed: that is told ([`Recoded`]), and never silent.
//!
//! A codec that a value chooses is the one that the value says once the
//! change is made: when the value is another, what was under the other
//! codec is encoded by this one.

use std::fmt;

use trame_codec::{Codec, Knob, Settings};

use super::{Undo, Writer, Written, layout};
use crate::expr::{self, Expr, Value};
use crate::hash::Hash;
use crate::model::{self, Attr, Coding, Layer, Level};
use crate::plan::Parsed;

/// How many bytes a layer may write for each byte that it holds
/// ([`MORE`] more whatever it holds): lines of a few digits that each end
/// with many bytes are refused before they are written.
pub const TIMES: usize = 16;

/// How many bytes a layer may write besides [`TIMES`] for each that it
/// holds.
pub const MORE: usize = 1024;

/// How many layers are encoded in one another, at most: those of one field,
/// and those of the fields that are under them. Each may write several
/// bytes for one, and so many times more together. A run reads more of
/// them, and a file that has more is written again as it is, while nothing
/// changes under them.
pub const DEEPEST: usize = 8;

/// What is said of a layer that is under more than [`DEEPEST`].
pub(super) fn too_deep() -> String {
    format!("it is under more than {DEEPEST} layers in one another, and no more are encoded")
}

/// What the encoder of a layer is told, as the values of a file say it.
#[derive(Clone, Debug, Default, PartialEq)]
struct Told {
    padding: Option<bool>,
    line_width: Option<usize>,
    line_end: Option<Vec<u8>>,
    upper: Option<bool>,
    effort: Option<i32>,
    window: Option<i32>,
    memory: Option<i32>,
    strategy: Option<i32>,
}

impl Told {
    fn settings(&self) -> Settings<'_> {
        Settings {
            padding: self.padding,
            line_width: self.line_width,
            line_end: self.line_end.as_deref(),
            upper: self.upper,
            effort: self.effort,
            window: self.window,
            memory: self.memory,
            strategy: self.strategy,
        }
    }

    /// Takes the value of a setting, or says why it is none.
    fn set(&mut self, knob: model::Knob, value: &Value) -> Result<(), String> {
        let flag = || match value {
            Value::Bool(flag) => Ok(Some(*flag)),
            _ => Err(format!("{knob:?} is true or false")),
        };
        let number = || match value {
            Value::Int(number) => i32::try_from(*number).map(Some).map_err(|_| ()),
            _ => Err(()),
        };
        let number = || number().map_err(|()| format!("{knob:?} is a small number"));
        match knob {
            model::Knob::Padding => self.padding = flag()?,
            model::Knob::Upper => self.upper = flag()?,
            model::Knob::Effort => self.effort = number()?,
            model::Knob::Window => self.window = number()?,
            model::Knob::Memory => self.memory = number()?,
            model::Knob::Strategy => self.strategy = number()?,
            model::Knob::LineWidth => {
                let width = match value {
                    Value::Int(width) => usize::try_from(*width).ok(),
                    _ => None,
                };
                self.line_width = Some(width.ok_or("LineWidth is a number of characters")?);
            }
            model::Knob::LineEnd => {
                let byte = |one: &Value| match one {
                    Value::Int(byte) => u8::try_from(*byte).ok(),
                    _ => None,
                };
                let end = match value {
                    Value::Str(end) => Some(end.as_bytes().to_vec()),
                    Value::Bytes(end) => Some(end.clone()),
                    Value::Array(end) => end.iter().map(byte).collect(),
                    _ => None,
                };
                self.line_end = Some(end.ok_or("LineEnd is bytes")?);
            }
        }
        Ok(())
    }
}

/// The setting of an encoder that a setting of the model is.
fn knob(knob: model::Knob) -> Knob {
    match knob {
        model::Knob::Padding => Knob::Padding,
        model::Knob::LineWidth => Knob::LineWidth,
        model::Knob::LineEnd => Knob::LineEnd,
        model::Knob::Upper => Knob::Upper,
        model::Knob::Effort => Knob::Effort,
        model::Knob::Window => Knob::Window,
        model::Knob::Memory => Knob::Memory,
        model::Knob::Strategy => Knob::Strategy,
    }
}

/// Why a layer is not encoded again.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Uncoded {
    pub why: String,
    /// Whether the values of the file say so, and not something that cannot
    /// be worked out: no run decodes the layer any more.
    pub is_wrong: bool,
}

/// How the bytes of one layer are encoded again.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Coded {
    /// Its codec: none where a value says that the bytes stand as they are.
    codec: Option<Codec>,
    /// What the description states of its encoder.
    stated: Told,
    /// The settings that are recorded with the data: the bytes of the file
    /// tell them.
    recorded: Vec<Knob>,
    /// Whether a value chooses the codec: it may be another one than the
    /// bytes of the file were written by.
    is_chosen: bool,
}

impl Coded {
    /// How a layer is encoded, when `value` is what an expression of it is
    /// worth beside its field: nothing where that cannot be worked out. Or
    /// why it cannot be encoded.
    pub(super) fn of<'a>(
        layer: &'a Layer,
        value: &dyn Fn(&'a Expr) -> Option<Value>,
    ) -> Result<Coded, Uncoded> {
        let unknown = |why: String| Uncoded {
            why,
            is_wrong: false,
        };
        let (codec, is_chosen) = match &layer.codec {
            Coding::Fixed(codec) => (Some(*codec), false),
            Coding::Switch(choice) => {
                let not_known = "what chooses the codec of its layer cannot be worked out";
                let not_known = || unknown(not_known.into());
                let on = value(&choice.on).ok_or_else(not_known)?;
                let mut taken = None;
                for (key, codec) in &choice.cases {
                    let Some(key) = key else {
                        continue;
                    };
                    let key = value(key).ok_or_else(not_known)?;
                    if expr::equal("==", &on, &key).unwrap_or(false) {
                        taken = Some(codec);
                        break;
                    }
                }
                let other = || choice.cases.iter().find(|(key, _)| key.is_none());
                let taken = taken.or_else(|| other().map(|(_, codec)| codec));
                let none = || Uncoded {
                    why: "the value that chooses the codec of its layer is no case of it".into(),
                    is_wrong: true,
                };
                (*taken.ok_or_else(none)?, true)
            }
        };
        let codec = match codec {
            Some(codec) => {
                let syntax = "its layer is a syntax, which gives no bytes";
                Some(codec.of_bytes().ok_or_else(|| unknown(syntax.into()))?)
            }
            None => None,
        };
        let mut coded = Coded {
            codec,
            stated: Told::default(),
            recorded: Vec::new(),
            is_chosen,
        };
        let settings = match &layer.level {
            Level::Exact(settings) => &settings[..],
            Level::Tree | Level::Frozen => &[],
        };
        // The settings of a codec that is chosen are for those that take
        // them: the others have nothing to be told.
        let taken = |setting: &&model::Setting| {
            let knobs = codec.map_or(&[][..], |codec| codec.knobs());
            !is_chosen || knobs.contains(&knob(setting.knob))
        };
        for setting in settings.iter().filter(taken) {
            match &setting.value {
                None => coded.recorded.push(knob(setting.knob)),
                Some(said) => {
                    let name = setting.knob;
                    let not_known = || {
                        unknown(format!(
                            "{name:?}, a setting of its layer, cannot be worked out"
                        ))
                    };
                    let said = value(said).ok_or_else(not_known)?;
                    let wrong = |why| unknown(format!("a setting of its layer is not one: {why}"));
                    coded.stated.set(name, &said).map_err(wrong)?;
                }
            }
        }
        Ok(coded)
    }

    /// The bytes that `new` is decoded from, where `read` were those of
    /// `old`: nothing when they are those that were read.
    pub(super) fn encode(
        &self,
        read: &[u8],
        old: &[u8],
        new: Option<&[u8]>,
    ) -> Result<Option<Vec<u8>>, String> {
        let Some(new) = new else {
            // What was read is kept as it is, unless a value now chooses
            // another codec than the one that wrote it.
            return match self.is_chosen && !self.decodes(read, old) {
                true => self.written(old, &self.stated.settings()).map(Some),
                false => Ok(None),
            };
        };
        // Nothing was read of a file that is made.
        if read.is_empty() && old.is_empty() {
            return self.written(new, &self.stated.settings()).map(Some);
        }
        let settings = self.as_read(read, old);
        let settings = settings.unwrap_or_else(|| self.shown(read, old));
        self.written(new, &settings).map(Some)
    }

    /// Whether what changes under the layer is encoded as the file had it:
    /// the settings that are used give the bytes of the file back for what
    /// it held.
    pub(super) fn is_as_read(&self, read: &[u8], old: &[u8]) -> bool {
        self.as_read(read, old).is_some()
    }

    /// The settings that give the bytes of the file back for what they
    /// held: those that are stated, with those that the bytes tell.
    fn as_read<'s>(&'s self, read: &'s [u8], old: &[u8]) -> Option<Settings<'s>> {
        let stated = self.stated.settings();
        match self.codec {
            None => (read == old).then_some(stated),
            Some(codec) => trame_codec::told(codec, read, old, &stated, &self.recorded),
        }
    }

    /// What the encoder is told when no settings give the bytes of the file
    /// back: those that are stated, and what the bytes show of the others.
    fn shown<'s>(&'s self, read: &'s [u8], old: &[u8]) -> Settings<'s> {
        let stated = self.stated.settings();
        match self.codec {
            // Another codec may have written them, when a value chooses it.
            Some(codec) if !self.is_chosen || self.decodes(read, old) => {
                trame_codec::shown(codec, read, old, &stated, &self.recorded)
            }
            _ => stated,
        }
    }

    /// Whether these bytes decode to those by the codec of the layer.
    fn decodes(&self, read: &[u8], old: &[u8]) -> bool {
        let Some(codec) = self.codec else {
            return read == old;
        };
        let mut out = Vec::new();
        // No more than was read of them.
        trame_codec::decode_all(codec, read, old.len(), &mut out).is_ok() && out == old
    }

    /// These bytes under the layer, with these settings.
    fn written(&self, bytes: &[u8], settings: &Settings<'_>) -> Result<Vec<u8>, String> {
        let Some(codec) = self.codec else {
            return Ok(bytes.to_vec());
        };
        let room = bytes.len().saturating_mul(TIMES).saturating_add(MORE);
        if trame_codec::most(codec, bytes.len(), settings).is_none_or(|most| most > room) {
            return Err(format!(
                "its layer would write more than {room} bytes for the {} that it holds: \
                 a layer writes {TIMES} for one at most, and {MORE}",
                bytes.len()
            ));
        }
        let mut out = Vec::new();
        let refused = |why| format!("its layer is not encoded: {why}");
        trame_codec::encode(codec, bytes, settings, &mut out).map_err(refused)?;
        Ok(out)
    }

    /// What the bytes that decode to these are kept by, beside the values of
    /// a file.
    pub(super) fn key(&self, decoded: &[u8]) -> Hash {
        let of = Hash::of(decoded);
        match self.codec {
            Some(codec) => Hash::of(format!("{of} under codec {}", codec as u8).as_bytes()),
            None => of,
        }
    }
}

/// The streams that the bytes of a field are decoded through, by their
/// places among those of a run, that of what decodes first first: a
/// `process`, then each layer. `last` is the one that the field is read in.
/// Nothing when one of them was not decoded from the bytes of another.
pub(super) fn streams(parsed: &Parsed, last: usize, attr: &Attr) -> Option<Vec<usize>> {
    let decoders = usize::from(attr.process.is_some()) + attr.layers.len();
    let mut all = vec![last];
    while all.len() < decoders {
        let (from, _) = layout::read_from(parsed, all[all.len() - 1]);
        all.push(from.checked_sub(1)?);
    }
    all.reverse();
    let is_decoded = |place: &usize| !parsed.streams[*place].is_made();
    (decoders != 0 && all.iter().all(is_decoded)).then_some(all)
}

/// Refuses to encode the layers that are under more than [`DEEPEST`]: what
/// they hold is kept while it is as it was.
pub(super) fn bound(parsed: &Parsed, keys: &mut [Option<(usize, Undo)>]) {
    let is_layer =
        |key: &Option<(usize, Undo)>| matches!(key, Some((_, Undo::Layer(_) | Undo::NoLayer(_))));
    // How many layers each stream is under, itself among them: those of
    // the stream that it is decoded from, which comes before it.
    let mut deep = vec![0; keys.len()];
    for place in 0..keys.len() {
        let (from, _) = layout::read_from(parsed, place);
        let around = from.checked_sub(1).map_or(0, |from| deep[from.min(place)]);
        deep[place] = around + usize::from(is_layer(&keys[place]));
        if let Some((_, undo @ Undo::Layer(_))) = &mut keys[place]
            && deep[place] > DEEPEST
        {
            *undo = Undo::NoLayer(Uncoded {
                why: too_deep(),
                is_wrong: false,
            });
        }
    }
}

/// A layer whose bytes are not those that the file had, beyond what changed
/// under it: no setting that is stated or that the bytes tell gives them
/// back, and it was encoded again with the settings that are stated, those
/// that the bytes show, and by default for the others.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Recoded {
    /// The field, by its place among those of the run.
    pub field: usize,
    /// Which of its layers, the outer one first.
    pub layer: usize,
}

impl fmt::Display for Recoded {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "layer {}: no setting that is known gives the bytes that the file had",
            self.layer + 1
        )
    }
}

impl Writer<'_> {
    /// The layers of a file that was written whose bytes are not as the
    /// file had them, beyond what changed under them. `to` gives the place
    /// of a field in the file that was written.
    pub(super) fn recoded(
        &self,
        (input, parsed): (&[u8], &Parsed),
        to: impl Fn(usize) -> Option<usize>,
        written: &Written,
    ) -> Vec<Recoded> {
        let was = self.keys_of(input, parsed);
        let is_layer = |key: &Option<(usize, Undo)>| matches!(key, Some((_, Undo::Layer(_))));
        if !was.iter().any(is_layer) {
            return Vec::new();
        }
        let now = self.keys_of(&written.bytes, &written.fields);
        // The streams of a field, in the order that they are decoded in.
        let of = |keys: &[Option<(usize, Undo)>], field: usize| -> Vec<usize> {
            let is_of = |place: &usize| matches!(&keys[*place], Some((of, _)) if *of == field);
            (0..keys.len()).filter(is_of).collect()
        };
        let mut all = Vec::new();
        let mut fields: Vec<usize> = was.iter().flatten().map(|(field, _)| *field).collect();
        fields.sort_unstable();
        fields.dedup();
        for field in fields {
            let Some(new) = to(field) else {
                continue;
            };
            let (old_places, new_places) = (of(&was, field), of(&now, new));
            if old_places.len() != new_places.len() {
                continue;
            }
            let mut layer = 0;
            for (old_place, new_place) in old_places.into_iter().zip(new_places) {
                let Some((_, Undo::Layer(coded))) = &was[old_place] else {
                    continue;
                };
                layer += 1;
                let old = &parsed.streams[old_place].bytes;
                if *old == written.fields.streams[new_place].bytes {
                    continue;
                }
                let (from, read) = layout::read_from(parsed, old_place);
                let read = layout::bytes_of(input, parsed, from).get(read);
                if read.is_some_and(|read| !coded.is_as_read(read, old)) {
                    let layer = layer - 1;
                    all.push(Recoded { field: new, layer });
                }
            }
        }
        all
    }
}

#[cfg(test)]
mod tests;
