//! What an encoder can be told.

use crate::Codec;
use std::fmt;

/// What an encoder can be told. `None` is what the codec does by default.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Settings<'a> {
    /// Whether base64 is padded with `=`. It is by default, with either
    /// alphabet.
    pub padding: Option<bool>,
    /// Characters on a line; 0, the default, for a single line.
    pub line_width: Option<usize>,
    /// What stands between two lines, `\n` by default. It is made of line
    /// feeds and carriage returns, which is what decoding steps over. The
    /// last line has none.
    pub line_end: Option<&'a [u8]>,
    /// Whether the letters of hex are capitals. They are not by default.
    pub upper: Option<bool>,
    /// The compression level of deflate, 0 to 9, 6 by default.
    ///
    /// The bytes are those of zlib 1.3 at levels 1 to 9 with strategies 2
    /// and 3, and at level 0 those of its `compress2`. Otherwise they are
    /// not, as soon as there is something to compress. At levels 2 to 4 and
    /// 7 to 9 they are those of zlib-ng 2.3, whose algorithms these are.
    /// "Those of" is what trials found, not what the crate promises.
    pub effort: Option<i32>,
    /// The window of deflate as a power of two, 15 by default: 9 to 15. A
    /// window of 8 is taken for zlib and is one of 9, as in zlib.
    pub window: Option<i32>,
    /// The memory level of deflate, 1 to 9, 8 by default.
    pub memory: Option<i32>,
    /// The strategy of deflate as zlib numbers them, 0 by default: 0 as the
    /// level says, 1 filtered, 2 Huffman only, 3 runs, 4 fixed codes.
    pub strategy: Option<i32>,
}

/// One of the [`Settings`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Knob {
    Padding,
    LineWidth,
    LineEnd,
    Upper,
    Effort,
    Window,
    Memory,
    Strategy,
}

/// A setting the encoder of a codec does not take.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refused {
    /// The encoder has no such setting.
    Knob(Knob),
    /// It has it, and not with this value.
    Value(Knob),
}

impl fmt::Display for Refused {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Refused::Knob(knob) => write!(f, "this encoder has no setting {knob:?}"),
            Refused::Value(knob) => write!(f, "this encoder does not take this value of {knob:?}"),
        }
    }
}

impl std::error::Error for Refused {}

impl Codec {
    /// What the encoder of this codec can be told. Those of LZ4,
    /// Zstandard and Snappy have one way of working, and nothing to choose.
    pub fn knobs(self) -> &'static [Knob] {
        match self {
            Codec::Base64 | Codec::Base64Url => &[Knob::Padding, Knob::LineWidth, Knob::LineEnd],
            Codec::Hex => &[Knob::Upper, Knob::LineWidth, Knob::LineEnd],
            Codec::Zlib | Codec::Gzip | Codec::Deflate => {
                &[Knob::Effort, Knob::Window, Knob::Memory, Knob::Strategy]
            }
            Codec::Lz4 | Codec::Zstd | Codec::Snappy | Codec::Lz4Block => &[],
        }
    }
}

impl Settings<'_> {
    pub(crate) fn check(&self, codec: Codec) -> Result<(), Refused> {
        let within = |value: Option<i32>, lo, hi| value.map(|value| (lo..=hi).contains(&value));
        let breaks = |end: &[u8]| !end.is_empty() && end.iter().all(|byte| b"\r\n".contains(byte));
        let least = if codec == Codec::Zlib { 8 } else { 9 };
        // For each that is set, whether its value is right.
        let set = [
            (Knob::Padding, self.padding.map(|_| true)),
            (Knob::LineWidth, self.line_width.map(|_| true)),
            (Knob::LineEnd, self.line_end.map(breaks)),
            (Knob::Upper, self.upper.map(|_| true)),
            (Knob::Effort, within(self.effort, 0, 9)),
            (Knob::Window, within(self.window, least, 15)),
            (Knob::Memory, within(self.memory, 1, 9)),
            (Knob::Strategy, within(self.strategy, 0, 4)),
        ];
        for (knob, right) in set {
            match right {
                Some(_) if !codec.knobs().contains(&knob) => return Err(Refused::Knob(knob)),
                Some(false) => return Err(Refused::Value(knob)),
                _ => {}
            }
        }
        Ok(())
    }
}
