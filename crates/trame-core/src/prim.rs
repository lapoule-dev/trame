//! Primitive types: the fixed-width integers and floats that every structure
//! is made of.
//!
//! One table lists them. A macro turns it into the [`Prim`] enum and into a
//! reader, a writer and a column kernel for each entry, so every primitive
//! gets its own straight-line native code and none is written twice.
//!
//! A value travels as a **word**: 64 bits holding an unsigned integer
//! zero-extended, a signed integer sign-extended, or the bit pattern of a
//! float. Floats are never converted on the way, so a NaN is written back
//! exactly as it was read.

use crate::expr::Value;
use serde::{Deserialize, Serialize};
use std::fmt;

/// What the bits of a primitive mean.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Kind {
    Unsigned,
    Signed,
    Float,
}

/// Byte order of a primitive wider than one byte.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Order {
    Little,
    Big,
}

/// How many bits a type of the language is by its name, `b3`, with a bit
/// order or without. Nothing for any other type.
pub(crate) fn bits_named(name: &str) -> Option<u64> {
    let digits = name.strip_prefix('b')?;
    let order = digits.strip_suffix("le").or(digits.strip_suffix("be"));
    order.unwrap_or(digits).parse().ok()
}

/// A word that does not fit the primitive it was to be written as.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct OutOfRange {
    pub prim: Prim,
    pub word: u64,
}

impl fmt::Display for OutOfRange {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:#x} does not fit in {}", self.word, self.prim.name())
    }
}

impl std::error::Error for OutOfRange {}

/// The integer type whose bytes are stored, and how it becomes a word.
trait Carrier: Copy {
    fn to_word(self) -> u64;
    fn from_word(word: u64) -> Option<Self>;
}

macro_rules! carriers {
    (unsigned: $($u:ty),*; signed: $($s:ty),*) => {
        $(impl Carrier for $u {
            #[inline]
            fn to_word(self) -> u64 {
                u64::from(self)
            }
            #[inline]
            fn from_word(word: u64) -> Option<Self> {
                <$u>::try_from(word).ok()
            }
        })*
        $(impl Carrier for $s {
            #[inline]
            fn to_word(self) -> u64 {
                i64::from(self) as u64
            }
            #[inline]
            fn from_word(word: u64) -> Option<Self> {
                <$s>::try_from(word as i64).ok()
            }
        })*
    };
}
carriers!(unsigned: u8, u16, u32, u64; signed: i8, i16, i32, i64);

/// A type of Rust whose values are those of a primitive.
pub trait Number: Copy + sealed::Sealed {
    /// The numbers of this primitive that these bytes are, one after the
    /// other, or `None` when its values are of another type. What is left
    /// after the last whole one is none.
    fn all(prim: Prim, bytes: &[u8]) -> Option<Vec<Self>>;
}

mod sealed {
    pub trait Sealed {}
}

macro_rules! numbers {
    ($($type:ty: $kind:ident),*) => {$(
        impl sealed::Sealed for $type {}
        impl Number for $type {
            fn all(prim: Prim, bytes: &[u8]) -> Option<Vec<$type>> {
                if (prim.kind(), prim.size()) != (Kind::$kind, size_of::<$type>()) {
                    return None;
                }
                /// AVX2 puts the bytes of many in the other order at once.
                #[multiversion::multiversion(targets("x86_64+avx2"))]
                fn big(bytes: &[u8]) -> Vec<$type> {
                    let (each, _) = bytes.as_chunks();
                    each.iter().map(|one| <$type>::from_be_bytes(*one)).collect()
                }
                let (each, _) = bytes.as_chunks();
                Some(match prim.order() {
                    Some(Order::Big) => big(bytes),
                    _ => each.iter().map(|one| <$type>::from_le_bytes(*one)).collect(),
                })
            }
        }
    )*};
}
numbers!(
    u8: Unsigned, u16: Unsigned, u32: Unsigned, u64: Unsigned,
    i8: Signed, i16: Signed, i32: Signed, i64: Signed,
    f32: Float, f64: Float
);

/// The bytes of one field, `offset` bytes into a record.
#[inline]
fn field<const N: usize>(record: &[u8], offset: usize) -> [u8; N] {
    let mut raw = [0; N];
    raw.copy_from_slice(&record[offset..offset + N]);
    raw
}

macro_rules! primitives {
    ($($variant:ident, $name:literal, $carrier:ty, $kind:ident, $order:expr, $decode:ident, $encode:ident;)*) => {
        /// A fixed-width integer or float. Names are those of Kaitai Struct.
        #[derive(
            Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize,
        )]
        pub enum Prim {
            $(#[doc = concat!("`", $name, "`")] $variant,)*
        }

        impl Prim {
            /// Every primitive, in the order of the table.
            pub const ALL: &'static [Prim] = &[$(Prim::$variant,)*];

            pub const fn name(self) -> &'static str {
                match self {
                    $(Prim::$variant => $name,)*
                }
            }

            pub fn from_name(name: &str) -> Option<Prim> {
                match name {
                    $($name => Some(Prim::$variant),)*
                    _ => None,
                }
            }

            /// Width in bytes.
            pub const fn size(self) -> usize {
                match self {
                    $(Prim::$variant => size_of::<$carrier>(),)*
                }
            }

            pub const fn kind(self) -> Kind {
                match self {
                    $(Prim::$variant => Kind::$kind,)*
                }
            }

            /// `None` for a single byte, which has no order.
            pub const fn order(self) -> Option<Order> {
                match self {
                    $(Prim::$variant => $order,)*
                }
            }

            /// Whether `word` can be written as this primitive.
            pub fn fits(self, word: u64) -> bool {
                match self {
                    $(Prim::$variant => <$carrier as Carrier>::from_word(word).is_some(),)*
                }
            }

            /// Reads the word at the start of `bytes`, or `None` when they
            /// are too short.
            #[inline]
            pub fn read(self, bytes: &[u8]) -> Option<u64> {
                match self {
                    $(Prim::$variant => Some(<$carrier>::$decode(*bytes.first_chunk()?).to_word()),)*
                }
            }

            /// Appends the bytes of `word`.
            #[inline]
            pub fn write(self, word: u64, out: &mut Vec<u8>) -> Result<(), OutOfRange> {
                match self {
                    $(Prim::$variant => {
                        let carried = <$carrier as Carrier>::from_word(word);
                        let value = carried.ok_or(OutOfRange { prim: self, word })?;
                        out.extend_from_slice(&value.$encode());
                    })*
                }
                Ok(())
            }

            /// Reads one word per record.
            ///
            /// `input` is cut into records of `stride` bytes and the value
            /// sits `offset` bytes into each. One word is appended per whole
            /// record and their number is returned; bytes after the last
            /// whole record are left alone. `None` when the value does not
            /// fit inside a record.
            pub fn read_column(
                self,
                input: &[u8],
                stride: usize,
                offset: usize,
                out: &mut Vec<u64>,
            ) -> Option<usize> {
                if offset.checked_add(self.size())? > stride {
                    return None;
                }
                let records = input.chunks_exact(stride);
                let count = records.len();
                match self {
                    $(Prim::$variant => {
                        out.extend(records.map(|record| <$carrier>::$decode(field(record, offset)).to_word()));
                    })*
                }
                Some(count)
            }
        }
    };
}

primitives! {
    U8,    "u1",   u8,  Unsigned, None,                from_le_bytes, to_le_bytes;
    U16Le, "u2le", u16, Unsigned, Some(Order::Little), from_le_bytes, to_le_bytes;
    U16Be, "u2be", u16, Unsigned, Some(Order::Big),    from_be_bytes, to_be_bytes;
    U32Le, "u4le", u32, Unsigned, Some(Order::Little), from_le_bytes, to_le_bytes;
    U32Be, "u4be", u32, Unsigned, Some(Order::Big),    from_be_bytes, to_be_bytes;
    U64Le, "u8le", u64, Unsigned, Some(Order::Little), from_le_bytes, to_le_bytes;
    U64Be, "u8be", u64, Unsigned, Some(Order::Big),    from_be_bytes, to_be_bytes;
    S8,    "s1",   i8,  Signed,   None,                from_le_bytes, to_le_bytes;
    S16Le, "s2le", i16, Signed,   Some(Order::Little), from_le_bytes, to_le_bytes;
    S16Be, "s2be", i16, Signed,   Some(Order::Big),    from_be_bytes, to_be_bytes;
    S32Le, "s4le", i32, Signed,   Some(Order::Little), from_le_bytes, to_le_bytes;
    S32Be, "s4be", i32, Signed,   Some(Order::Big),    from_be_bytes, to_be_bytes;
    S64Le, "s8le", i64, Signed,   Some(Order::Little), from_le_bytes, to_le_bytes;
    S64Be, "s8be", i64, Signed,   Some(Order::Big),    from_be_bytes, to_be_bytes;
    F32Le, "f4le", u32, Float,    Some(Order::Little), from_le_bytes, to_le_bytes;
    F32Be, "f4be", u32, Float,    Some(Order::Big),    from_be_bytes, to_be_bytes;
    F64Le, "f8le", u64, Float,    Some(Order::Little), from_le_bytes, to_le_bytes;
    F64Be, "f8be", u64, Float,    Some(Order::Big),    from_be_bytes, to_be_bytes;
}

/// Puts these numbers one after the other in `out`, which is as long as they
/// take. Gives whether every one of them fits; those that do not are cut.
type Pack = fn(numbers: &[i64], order: Order, out: &mut [u8]) -> bool;

macro_rules! packs {
    ($($type:ty),*) => {
        /// What packs whole numbers of a primitive: nothing for a float.
        fn pack(prim: Prim) -> Option<Pack> {
            $({
                /// AVX2 cuts many at once, and puts them in the other order.
                #[multiversion::multiversion(targets("x86_64+avx2"))]
                fn all(numbers: &[i64], order: Order, out: &mut [u8]) -> bool {
                    let (each, _) = out.as_chunks_mut();
                    let mut lost = false;
                    let mut one = |number: i64| {
                        let cut = number as $type;
                        lost |= cut as i64 != number || (<$type>::MIN == 0 && number < 0);
                        cut
                    };
                    match order {
                        Order::Big => (each.iter_mut().zip(numbers))
                            .for_each(|(out, number)| *out = one(*number).to_be_bytes()),
                        Order::Little => (each.iter_mut().zip(numbers))
                            .for_each(|(out, number)| *out = one(*number).to_le_bytes()),
                    }
                    !lost
                }
                let kind = if <$type>::MIN == 0 { Kind::Unsigned } else { Kind::Signed };
                if (prim.kind(), prim.size()) == (kind, size_of::<$type>()) {
                    return Some(all);
                }
            })*
            None
        }
    };
}
packs!(u8, u16, u32, u64, i8, i16, i32, i64);

impl Prim {
    /// Appends the bytes of these whole numbers, one after the other. Where
    /// one does not fit nothing is appended, and its place is given: that of
    /// the first when this is a float, which no whole number is.
    pub fn write_wholes(self, numbers: &[i64], out: &mut Vec<u8>) -> Result<(), usize> {
        if numbers.is_empty() {
            return Ok(());
        }
        let pack = pack(self).ok_or(0usize)?;
        let start = out.len();
        out.resize(start + numbers.len() * self.size(), 0);
        if pack(
            numbers,
            self.order().unwrap_or(Order::Little),
            &mut out[start..],
        ) {
            return Ok(());
        }
        out.truncate(start);
        let is_lost = |number: &i64| {
            let is_below = self.kind() == Kind::Unsigned && *number < 0;
            is_below || !self.fits(*number as u64)
        };
        Err(numbers.iter().position(is_lost).unwrap_or(0))
    }

    /// The word of a float. Nothing when this is no float, and when the
    /// number would be infinite there and is not, or zero. A value says that
    /// one is no number, and not which of these it is: they are all one.
    pub fn float(self, value: f64) -> Option<u64> {
        let value = if value.is_nan() { f64::NAN } else { value };
        let single = value as f32;
        match (self.kind(), self.size()) {
            (Kind::Float, 4) => {
                let is_lost = single.is_infinite() != value.is_infinite()
                    || (single == 0.0) != (value == 0.0);
                (!is_lost).then(|| u64::from(single.to_bits()))
            }
            (Kind::Float, _) => Some(value.to_bits()),
            _ => None,
        }
    }

    /// Appends the bytes of these floats, one after the other. Where one
    /// does not fit nothing is appended, and its place is given.
    pub fn write_floats(self, numbers: &[f64], out: &mut Vec<u8>) -> Result<(), usize> {
        let start = out.len();
        for (place, number) in numbers.iter().enumerate() {
            let word = self.float(*number);
            if word.is_none_or(|word| self.write(word, out).is_err()) {
                out.truncate(start);
                return Err(place);
            }
        }
        Ok(())
    }

    /// The word as a value of the expression language.
    pub fn value(self, word: u64) -> Value {
        match (self.kind(), self.size()) {
            (Kind::Unsigned, _) => Value::Int(i128::from(word)),
            (Kind::Signed, _) => Value::Int(i128::from(word as i64)),
            (Kind::Float, 4) => Value::Float(f64::from(f32::from_bits(word as u32))),
            (Kind::Float, _) => Value::Float(f64::from_bits(word)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use trame_testing::drawn::{Choices, drawn};
    use trame_testing::tag;

    /// The start of a PNG written by `zlib` and `struct` in Python 3:
    /// signature, then the length, type and first fields of `IHDR`.
    const PNG: [u8; 33] = [
        0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 0x00, 0x00, 0x00, 0x0d, 0x49, 0x48, 0x44,
        0x52, 0x00, 0x00, 0x00, 0x03, 0x00, 0x00, 0x00, 0x02, 0x08, 0x02, 0x00, 0x00, 0x00, 0x12,
        0x16, 0xf1, 0x4d,
    ];

    /// A whole WAV file written by the `wave` module of Python 3: two
    /// channels, 16 bits, 44100 Hz, four frames.
    const WAV: [u8; 60] = [
        0x52, 0x49, 0x46, 0x46, 0x34, 0x00, 0x00, 0x00, 0x57, 0x41, 0x56, 0x45, 0x66, 0x6d, 0x74,
        0x20, 0x10, 0x00, 0x00, 0x00, 0x01, 0x00, 0x02, 0x00, 0x44, 0xac, 0x00, 0x00, 0x10, 0xb1,
        0x02, 0x00, 0x04, 0x00, 0x10, 0x00, 0x64, 0x61, 0x74, 0x61, 0x10, 0x00, 0x00, 0x00, 0x00,
        0x00, 0xff, 0xff, 0xe8, 0x03, 0x18, 0xfc, 0xff, 0x7f, 0x00, 0x80, 0x0c, 0x00, 0xf4, 0xff,
    ];

    fn int(prim: Prim, bytes: &[u8]) -> i128 {
        match prim.value(prim.read(bytes).unwrap()) {
            Value::Int(v) => v,
            other => panic!("{} gave {other:?}", prim.name()),
        }
    }

    fn written(prim: Prim, word: u64) -> Vec<u8> {
        let mut out = Vec::new();
        prim.write(word, &mut out).unwrap();
        out
    }

    #[test]
    fn names_identify_primitives() {
        for &prim in Prim::ALL {
            assert_eq!(Prim::from_name(prim.name()), Some(prim));
        }
        assert_eq!(Prim::ALL.len(), 18);
        assert_eq!(Prim::from_name("u3le"), None);
        assert_eq!(Prim::from_name("U4LE"), None);
    }

    #[test]
    fn the_table_gives_width_kind_and_order() {
        assert_eq!(Prim::U8.size(), 1);
        assert_eq!(Prim::S16Be.size(), 2);
        assert_eq!(Prim::F32Le.size(), 4);
        assert_eq!(Prim::U64Be.size(), 8);
        assert_eq!(Prim::S32Le.kind(), Kind::Signed);
        assert_eq!(Prim::F64Be.kind(), Kind::Float);
        assert_eq!(Prim::U8.order(), None);
        assert_eq!(Prim::U16Le.order(), Some(Order::Little));
        assert_eq!(Prim::U16Be.order(), Some(Order::Big));
    }

    #[test]
    fn byte_order_and_sign_are_respected() {
        assert_eq!(int(Prim::U16Be, &[0x12, 0x34]), 0x1234);
        assert_eq!(int(Prim::U16Le, &[0x12, 0x34]), 0x3412);
        assert_eq!(int(Prim::U8, &[0xff]), 255);
        assert_eq!(int(Prim::S8, &[0xff]), -1);
        assert_eq!(int(Prim::S16Be, &[0x80, 0x00]), -32768);
        assert_eq!(int(Prim::U64Le, &[0xff; 8]), i128::from(u64::MAX));
        assert_eq!(int(Prim::S64Le, &[0xff; 8]), -1);
    }

    #[test]
    fn fields_of_a_real_png_header() {
        assert_eq!(int(Prim::U32Be, &PNG[8..]), 13);
        assert_eq!(int(Prim::U32Be, &PNG[16..]), 3);
        assert_eq!(int(Prim::U32Be, &PNG[20..]), 2);
        assert_eq!(int(Prim::U8, &PNG[24..]), 8);
        assert_eq!(int(Prim::U32Be, &PNG[29..]), 0x1216_f14d);
    }

    #[test]
    fn fields_of_a_real_wav_file() {
        assert_eq!(int(Prim::U32Le, &WAV[4..]), WAV.len() as i128 - 8);
        assert_eq!(int(Prim::U16Le, &WAV[22..]), 2);
        assert_eq!(int(Prim::U32Le, &WAV[24..]), 44100);
        assert_eq!(int(Prim::U32Le, &WAV[28..]), 44100 * 4);
        assert_eq!(int(Prim::S16Le, &WAV[46..]), -1);
        assert_eq!(int(Prim::S16Le, &WAV[50..]), -1000);
        assert_eq!(int(Prim::S16Le, &WAV[54..]), -32768);
    }

    /// What the bytes of a primitive are worth, by the definition: the first
    /// weighs the most in one order, the least in the other.
    fn worth(prim: Prim, bytes: &[u8]) -> u64 {
        let more = |word: u64, byte: &u8| word << 8 | u64::from(*byte);
        let word = match prim.order() {
            Some(Order::Big) => bytes.iter().fold(0, more),
            _ => bytes.iter().rev().fold(0, more),
        };
        let unused = 64 - 8 * bytes.len();
        match prim.kind() {
            Kind::Signed => ((word << unused) as i64 >> unused) as u64,
            _ => word,
        }
    }

    #[tag(drawn)]
    #[test]
    fn a_word_is_read_and_written_as_it_is_defined() {
        drawn(500, 40, |c| {
            let prim = c.pick(Prim::ALL);
            // Bytes of the edges of each width come often.
            let byte = |c: &mut Choices| match c.below(3) {
                0 => c.pick(&[0, 1, 0x7f, 0x80, 0xff]),
                _ => c.byte(),
            };
            let bytes: Vec<u8> = (0..prim.size()).map(|_| byte(c)).collect();
            let what = || format!("{} {bytes:x?}", prim.name());
            // The first bytes only, and all of them.
            let more = [&bytes[..], &c.bytes(3)].concat();
            let word = prim.read(&more);
            assert_eq!(word, Some(worth(prim, &bytes)), "{}", what());
            assert_eq!(prim.read(&bytes[1..]), None, "{}", what());
            assert_eq!(written(prim, word.unwrap()), bytes, "{}", what());
            // Any other word fits when it is what its bytes are worth.
            let any: Vec<u8> = (0..8).map(|_| byte(c)).collect();
            let cut = 8 * c.below(8) as u32;
            let any = u64::from_le_bytes(any.try_into().unwrap());
            let any = c.pick(&[any >> cut, (any as i64 >> cut) as u64]);
            let mut own = any.to_le_bytes()[..prim.size()].to_vec();
            if prim.order() == Some(Order::Big) {
                own.reverse();
            }
            let fits = worth(prim, &own) == any;
            let mut out = vec![0xaa];
            let refused = OutOfRange { prim, word: any };
            let expected = if fits { Ok(()) } else { Err(refused) };
            assert_eq!(prim.fits(any), fits, "{any:#x} as {}", what());
            assert_eq!(
                prim.write(any, &mut out),
                expected,
                "{any:#x} as {}",
                what()
            );
            // A word that is refused writes nothing.
            let kept = if fits { &own[..] } else { &[] };
            assert_eq!(out[1..], *kept, "{any:#x} as {}", what());
        });
    }

    #[tag(drawn)]
    #[test]
    fn a_column_is_what_each_record_reads() {
        drawn(300, 80, |c| {
            let prim = c.pick(Prim::ALL);
            let (stride, offset) = (c.below(13), c.below(6));
            let input = c.bytes(60);
            let mut column = vec![7];
            let count = prim.read_column(&input, stride, offset, &mut column);
            let single: Option<Vec<u64>> = (offset + prim.size() <= stride).then(|| {
                let records = input.chunks_exact(stride);
                records
                    .map(|one| prim.read(&one[offset..]).unwrap())
                    .collect()
            });
            let what = format!("{} at {offset} of {stride} in {input:x?}", prim.name());
            assert_eq!(count, single.as_ref().map(Vec::len), "{what}");
            assert_eq!(column[0], 7, "words are appended");
            assert_eq!(column[1..], single.unwrap_or_default(), "{what}");
        });
    }

    #[test]
    fn a_word_that_does_not_fit_says_so() {
        let error = Prim::U8.write(256, &mut Vec::new()).unwrap_err();
        assert_eq!(error.to_string(), "0x100 does not fit in u1");
    }

    #[test]
    fn floats_keep_their_bits() {
        // pi as written by `struct.pack` in Python 3.
        let double = [0x40, 0x09, 0x21, 0xfb, 0x54, 0x44, 0x2d, 0x18];
        let single = [0xdb, 0x0f, 0x49, 0x40];
        let word = Prim::F64Be.read(&double).unwrap();
        assert_eq!(Prim::F64Be.value(word), Value::Float(std::f64::consts::PI));
        let word = Prim::F32Le.read(&single).unwrap();
        assert_eq!(Prim::F32Le.value(word), Value::Float(3.1415927410125732));
        // A signalling NaN with a payload: converting it would change it.
        let nan = [0x7f, 0xa0, 0x00, 0x01];
        let word = Prim::F32Be.read(&nan).unwrap();
        assert_eq!(word, 0x7fa0_0001);
        assert_eq!(written(Prim::F32Be, word), nan);
        assert!(matches!(Prim::F32Be.value(word), Value::Float(v) if v.is_nan()));
    }

    #[test]
    fn a_column_is_the_same_field_of_every_record() {
        // The samples of the WAV file: records of 4 bytes, two fields each.
        let samples = &WAV[44..];
        let (mut left, mut right) = (Vec::new(), Vec::new());
        assert_eq!(Prim::S16Le.read_column(samples, 4, 0, &mut left), Some(4));
        assert_eq!(Prim::S16Le.read_column(samples, 4, 2, &mut right), Some(4));
        let signed = |words: &[u64]| words.iter().map(|&w| w as i64).collect::<Vec<_>>();
        assert_eq!(signed(&left), [0, 1000, 32767, 12]);
        assert_eq!(signed(&right), [-1, -1000, -32768, -12]);
    }

    #[test]
    fn a_column_past_every_address_is_refused() {
        let mut out = Vec::new();
        let column = Prim::U8.read_column(&[0; 16], 4, usize::MAX, &mut out);
        assert_eq!((column, out), (None, Vec::new()));
    }

    #[tag(drawn)]
    #[test]
    fn numbers_written_at_once_are_those_written_one_by_one() {
        drawn(400, 200, |c| {
            let prim = Prim::ALL[c.below(Prim::ALL.len())];
            let count = c.below(40);
            // Few are out of range, so that long lists of those that fit come
            // too.
            let bits = 8 * prim.size() as u32;
            let any = c.below(4) == 0;
            let one = |c: &mut Choices| {
                let word = u64::from_le_bytes(std::array::from_fn(|_| c.byte()));
                match (any, prim.kind()) {
                    (true, _) | (_, Kind::Float) => word as i64,
                    (_, Kind::Unsigned) => (word >> (64 - bits.min(63))) as i64,
                    (_, Kind::Signed) => word as i64 >> (64 - bits),
                }
            };
            let words: Vec<i64> = (0..count).map(|_| one(c)).collect();
            let mut out = vec![7];
            let (found, wanted) = match prim.kind() {
                Kind::Float => {
                    let floats: Vec<f64> = words
                        .iter()
                        .map(|word| f64::from_bits(*word as u64))
                        .collect();
                    let found = prim.write_floats(&floats, &mut out);
                    (
                        found,
                        floats
                            .iter()
                            .map(|one| prim.float(*one))
                            .collect::<Vec<_>>(),
                    )
                }
                kind => {
                    let word = |number: &i64| {
                        let is_there = kind == Kind::Signed || *number >= 0;
                        Some(*number as u64).filter(|word| is_there && prim.fits(*word))
                    };
                    let found = prim.write_wholes(&words, &mut out);
                    (found, words.iter().map(word).collect())
                }
            };
            let mut one_by_one = vec![7];
            let lost = wanted.iter().position(Option::is_none);
            if lost.is_none() {
                for word in wanted.iter().flatten() {
                    prim.write(*word, &mut one_by_one).unwrap();
                }
            }
            assert_eq!(found, lost.map_or(Ok(()), Err), "{prim:?} {words:?}");
            assert_eq!(out, one_by_one, "{prim:?} {words:?}");
        });
    }

    #[test]
    fn a_float_that_would_be_another_does_not_fit() {
        let single = Prim::F32Le;
        for (value, is) in [
            (1.5, Some(1.5f32)),
            // The nearest one is taken.
            (0.1, Some(0.1)),
            (f64::INFINITY, Some(f32::INFINITY)),
            (-0.0, Some(-0.0)),
            (1e300, None),
            (1e-300, None),
        ] {
            let bits = is.map(|is| u64::from(is.to_bits()));
            assert_eq!(single.float(value), bits, "{value}");
        }
        let other = f64::from_bits(f64::NAN.to_bits() | 1);
        assert_eq!(Prim::F64Le.float(other), Some(f64::NAN.to_bits()));
        assert_eq!(Prim::U32Le.float(1.0), None);
        assert_eq!(single.write_wholes(&[1], &mut Vec::new()), Err(0));
    }
}
