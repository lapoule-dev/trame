//! Fields under layers, drawn with the bytes that they are read from.
//!
//! What is under a layer is read from bytes that an encoder wrote, and a
//! file that is drawn by itself has none. So these fields are drawn before
//! all the others, each with its bytes, and the file begins with them:
//!
//! - one to three layers in one another;
//! - a codec that is stated, or one that a byte of the file chooses among
//!   two and none;
//! - a layer by its name alone, or with something that its encoder was
//!   told, and the bytes are then written with that;
//! - bytes, a text or a structure under them;
//! - a size that is written, or that a field before it says: that one
//!   follows when the bytes are others;
//! - or, for an instance that joins them, the bytes cut over the elements
//!   of a list: all the elements, or those that a value of theirs says.
//!   Such an instance may be under no layer.
//!
//! The codecs are those of bytes that a description names, by their names
//! there. A syntax is not drawn: it gives a tree, and nothing that is under
//! one is written yet.
//!
//! One time in two, the structures that stand alone are used as composites.

use trame_codec::{Codec, Knob, Settings, encode};
use trame_core::model::{self, Library};
use trame_ksy::import::import;
use trame_ksy::layers::{CODECS, KNOBS};

use super::{Drawing, Sort, composed, file};
use crate::drawn::Choices;

/// How many layers a field is under at most.
const DEEPEST: usize = 3;

/// An encoder that is told nothing writes any bytes.
const PLAIN: &str = "an encoder that is told nothing";

/// A file, and what reads it or not.
pub struct Layered {
    pub input: Vec<u8>,
    pub source: String,
    /// What the description says: nothing when it is refused.
    pub library: Option<Library>,
    /// How many of its structures are composites there, which `source` does
    /// not say.
    pub composites: usize,
}

/// A file of at most `most` bytes and a description drawn after it, as
/// [`file`] and [`description`](super::description) draw them. Two times
/// in three the description begins with fields under layers, or with lists
/// whose elements an instance joins, and the file with the bytes that they
/// read.
pub fn layered(choices: &mut Choices, most: usize) -> Layered {
    let mut drawing = Drawing::default();
    let mut input = Vec::new();
    let is_composed = choices.below(2) == 1;
    if choices.below(3) != 0 {
        for _ in 0..=choices.below(2) {
            match choices.below(3) {
                2 => drawing.joined(choices, &mut input),
                _ => drawing.under_layers(choices, &mut input),
            }
        }
    }
    input.extend(file(choices, most));
    for _ in 0..=choices.below(8) {
        let field = drawing.field(choices);
        drawing.seq.push(field);
    }
    drawing.little = choices.one_in(4);
    drawing.computed(choices);
    let source = drawing.written();
    let library = import(&source).ok().map(Library::alone);
    let (library, composites) = match library {
        Some(library) if is_composed => {
            let (library, composites) = composed(library);
            (Some(library), composites)
        }
        library => (library, 0),
    };
    Layered {
        input,
        source,
        library,
        composites,
    }
}

/// Something that an encoder is told: its name in a description, what it
/// is there, and the same as the encoder takes it. Nothing for what a
/// description says with bytes.
fn told(knob: Knob, choices: &mut Choices) -> Option<(&'static str, String, Settings<'static>)> {
    let mut told = Settings::default();
    let flag = |choices: &mut Choices| choices.below(2) == 1;
    let (named, value) = match knob {
        Knob::Padding => {
            told.padding = Some(flag(choices));
            (model::Knob::Padding, told.padding?.to_string())
        }
        Knob::LineWidth => {
            told.line_width = Some(choices.pick(&[0, 4, 8, 76]));
            (model::Knob::LineWidth, told.line_width?.to_string())
        }
        Knob::LineEnd => return None,
        Knob::Upper => {
            told.upper = Some(flag(choices));
            (model::Knob::Upper, told.upper?.to_string())
        }
        Knob::Effort => {
            told.effort = Some(choices.pick(&[6, 1, 9, 0]));
            (model::Knob::Effort, told.effort?.to_string())
        }
        Knob::Window => {
            told.window = Some(choices.pick(&[15, 12, 9]));
            (model::Knob::Window, told.window?.to_string())
        }
        Knob::Memory => {
            told.memory = Some(choices.pick(&[8, 9, 1]));
            (model::Knob::Memory, told.memory?.to_string())
        }
        Knob::Strategy => {
            told.strategy = Some(choices.pick(&[0, 1, 2, 3, 4]));
            (model::Knob::Strategy, told.strategy?.to_string())
        }
    };
    let (name, _) = KNOBS.iter().find(|(_, known)| *known == named)?;
    Some((name, value, told))
}

/// These bytes as an encoder writes them when it is told this, or as they
/// are with no codec: nothing when the encoder does not take what it is
/// told.
fn written(codec: Option<Codec>, told: &Settings<'_>, bytes: &[u8]) -> Option<Vec<u8>> {
    let Some(codec) = codec else {
        return Some(bytes.to_vec());
    };
    let mut out = Vec::new();
    encode(codec, bytes, told, &mut out).ok()?;
    Some(out)
}

/// What is under the layers of a field.
#[derive(Clone, Copy)]
enum Held {
    Bytes,
    Text,
    Structure,
}

impl Drawing {
    /// A field under layers after those that are there, with what says
    /// its size and what chooses its codecs before it: `file` gets the
    /// bytes of them all.
    fn under_layers(&mut self, choices: &mut Choices, file: &mut Vec<u8>) {
        let (held, bytes) = Held::drawn(choices);
        let count = 1 + choices.below(DEEPEST);
        let (layers, bytes) = self.layers(choices, count, file, bytes);
        let size = match choices.below(3) {
            0 => bytes.len().to_string(),
            _ => {
                let id = self.next_name();
                file.extend((bytes.len() as u16).to_le_bytes());
                self.seq.push(format!("{{id: {id}, type: u2}}"));
                self.named.push((id.clone(), Sort::Int));
                id
            }
        };
        file.extend(&bytes);
        let id = self.next_name();
        let what = self.held(choices, held, &id);
        self.seq
            .push(format!("{{id: {id}, size: {size}{what}{layers}}}"));
    }

    /// A list of structures that each hold a piece of some bytes, and an
    /// instance that joins these pieces: `file` gets the bytes of the list.
    fn joined(&mut self, choices: &mut Choices, file: &mut Vec<u8>) {
        let (held, bytes) = Held::drawn(choices);
        let count = choices.below(DEEPEST + 1);
        let (layers, bytes) = self.layers(choices, count, file, bytes);
        let (list, id) = (self.next_name(), self.next_name());
        let ty = format!("t{}", self.next_name());
        // Whether a value of each says that its piece is one of them.
        let is_said = choices.below(2) == 1;
        let mut left = &bytes[..];
        let mut pieces = Vec::new();
        for _ in 0..choices.below(4) {
            let long = choices.below(left.len() + 1);
            pieces.push((0, &left[..long]));
            left = &left[long..];
            if is_said && choices.one_in(3) {
                pieces.push((1, b"none"));
            }
        }
        pieces.push((0, left));
        for (kind, piece) in &pieces {
            file.extend(is_said.then_some(*kind as u8));
            file.extend((piece.len() as u16).to_le_bytes());
            file.extend(*piece);
        }
        let (kind, cond) = match is_said {
            true => ("{id: k, type: u1}, ", ", if: _.k == 0"),
            false => ("", ""),
        };
        self.types.push(format!(
            "{ty}: {{seq: [{kind}{{id: n, type: u2}}, {{id: d, size: n}}]}}"
        ));
        let count = pieces.len();
        self.seq.push(format!(
            "{{id: {list}, type: {ty}, repeat: expr, repeat-expr: {count}}}"
        ));
        self.arrays.push((list.clone(), ".d".into(), Sort::Bytes));
        let what = self.held(choices, held, &id);
        self.instance(
            &id,
            &format!("-join: {{of: {list}, each: _.d{cond}}}{what}{layers}"),
        );
    }

    /// The keys of what is read of the bytes under the layers of a field, or
    /// of an instance, and what may be asked of it: of the fields of a
    /// structure one time in two, as it is no composite then.
    fn held(&mut self, choices: &mut Choices, held: Held, id: &str) -> String {
        match held {
            Held::Bytes => {
                self.named.push((id.into(), Sort::Bytes));
                String::new()
            }
            Held::Text => {
                self.named.push((id.into(), Sort::Text));
                ", type: str".into()
            }
            Held::Structure => {
                let ty = format!("t{}", self.next_name());
                let fields = "{id: a, type: u1}, {id: b, size-eos: true}";
                self.types.push(format!("{ty}: {{seq: [{fields}]}}"));
                if choices.below(2) == 0 {
                    self.named.push((format!("{id}.a"), Sort::Int));
                    self.named.push((format!("{id}.b"), Sort::Bytes));
                }
                format!(", type: {ty}")
            }
        }
    }

    /// So many layers over these bytes: the key that says them, and the
    /// bytes as their encoders write them.
    fn layers(
        &mut self,
        choices: &mut Choices,
        count: usize,
        file: &mut Vec<u8>,
        mut bytes: Vec<u8>,
    ) -> (String, Vec<u8>) {
        // The inner one first: it is encoded first.
        let mut layers = Vec::new();
        for _ in 0..count {
            let (said, encoded) = self.layer(choices, file, &bytes);
            layers.push(said);
            bytes = encoded;
        }
        layers.reverse();
        let key = match count {
            0 => String::new(),
            _ => format!(", -layers: [{}]", layers.join(", ")),
        };
        (key, bytes)
    }

    /// A layer over these bytes: how a description says it, and the bytes
    /// as its encoder writes them. What chooses its codec is a field
    /// before it, and `file` gets its byte.
    fn layer(
        &mut self,
        choices: &mut Choices,
        file: &mut Vec<u8>,
        bytes: &[u8],
    ) -> (String, Vec<u8>) {
        let (name, codec) = CODECS[choices.below(CODECS.len())];
        let codec = codec.of_bytes();
        let plain = Settings::default();
        match choices.below(6) {
            // Chosen by a byte among two and none: the last is any other.
            5 => {
                let (other, second) = CODECS[choices.below(CODECS.len())];
                let key = choices.below(3);
                let chosen = [None, codec, second.of_bytes()][key];
                let id = self.next_name();
                file.push(key as u8);
                self.seq.push(format!("{{id: {id}, type: u1}}"));
                self.named.push((id.clone(), Sort::Int));
                let cases = format!("{{0: none, 1: {name}, _: {other}}}");
                let said = format!("{{switch-on: {id}, cases: {cases}}}");
                (said, written(chosen, &plain, bytes).expect(PLAIN))
            }
            // With something that its encoder is told, when it takes some.
            3 | 4 => {
                let knobs = codec.map_or(&[][..], |codec| codec.knobs());
                let one = (!knobs.is_empty()).then(|| choices.pick(knobs));
                let exact = one.and_then(|knob| told(knob, choices));
                let exact = exact.and_then(|(key, value, told)| {
                    let said = format!("{{codec: {name}, {key}: {value}}}");
                    Some((said, written(codec, &told, bytes)?))
                });
                exact.unwrap_or_else(|| {
                    let encoded = written(codec, &plain, bytes).expect(PLAIN);
                    (name.to_string(), encoded)
                })
            }
            _ => (
                name.to_string(),
                written(codec, &plain, bytes).expect(PLAIN),
            ),
        }
    }
}

impl Held {
    /// One of them, and its bytes.
    fn drawn(choices: &mut Choices) -> (Held, Vec<u8>) {
        let mut bytes = choices.bytes(12);
        let held = choices.pick(&[Held::Bytes, Held::Bytes, Held::Text, Held::Structure]);
        match held {
            Held::Bytes => {}
            // Of letters.
            Held::Text => bytes.iter_mut().for_each(|byte| *byte = b'a' + *byte % 26),
            // It has its first field.
            Held::Structure if bytes.is_empty() => bytes.push(choices.byte()),
            Held::Structure => {}
        }
        (held, bytes)
    }
}
