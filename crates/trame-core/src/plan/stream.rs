//! Streams: bytes that a run decoded or made, and the one place that does
//! either.
//!
//! Both engines come here, so that they give the same bytes, take the same
//! steps and give up at the same point. The rules are stated in the module
//! above.

use super::function::{
    Broken, Functions, Given, Handed, Not, RECORD, SoFar, Unhanded, handed, numbers, with_texts,
};
use super::make::{DIGITS, Part, Turn, Unmade, decimal};
use super::nodes::{self, Answer, Unanswered};
use super::reader::{Left, Made, NotRead};
use super::run::{Recorded, Span};
use super::{Num, RUN_STEP};
use crate::found::MAX_NESTED;
use serde::{Deserialize, Serialize};
use std::ops::Range;
pub use trame_codec::Codec;

/// The most bytes of a constant key ([`Decoder::XorBytes`]).
pub const MAX_KEY: usize = 256;

/// The most bytes the streams of a run may hold, all together, over an input
/// of `len` bytes when its caller gives no bound of its own. The one place
/// that holds the rule: both engines ask it.
///
/// Sixteen times the input, and four mebibytes however short it is: what
/// the steps of [`most_steps`](super::most_steps) pay for an empty input.
pub fn most_decoded(len: usize) -> u64 {
    FREE_BYTES.saturating_add(INPUT_BYTES.saturating_mul(len as u64))
}

const FREE_BYTES: u64 = 1 << 22;
const INPUT_BYTES: u64 = 16;

/// The number that is no codec for [`Decoder::Layer`]: the bytes are as they
/// stand.
pub const NO_LAYER: i64 = -1;

/// The number of a layer where the value that chooses it is that of no case.
/// It is the number of no codec, and nothing is decoded.
pub const NO_CASE: i64 = -2;

/// How [`Op::Decode`](super::Op::Decode) gets the bytes of its stream from
/// those of its view.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Decoder {
    /// Each byte xored with the low eight bits of a number.
    Xor(Num),
    /// Each byte xored with one of these, taken in turn and again from the
    /// first: one at least, [`MAX_KEY`] at most.
    XorBytes(Vec<u8>),
    /// As [`Decoder::XorBytes`], with the `len` bytes that stand at the
    /// address `pos`: in the input, or in a stream of the run. It fails
    /// when they do not stand there, and when there is none.
    XorAt { pos: Num, len: Num },
    /// Each byte rotated to the left by a number of bits, taken modulo 8:
    /// a negative number rotates to the right.
    Rotate(Num),
    /// One stream of a codec, read at the start of the view. What the view
    /// holds after the end of that stream is not read.
    Codec(#[serde(with = "super::stored::codec")] Codec),
    /// What a function that is not in the plan makes of all the bytes of
    /// the view: the engine is given it by this name, in [`Functions`]. It
    /// is handed [`MAX_ARGS`](super::MAX_ARGS) arguments at most.
    Function { name: String, args: Vec<Given> },
    /// What a type holds that is not in the plan: the engine is given what
    /// reads it by this name, in [`Functions`] ([`Reader`](super::Reader)).
    /// It is shown the bytes of the view and says how many it read, and what
    /// follows is read after those: not from the end of the view, as after
    /// any other decoder.
    ///
    /// The stream is what is asked for, [`MAX_SLOTS`](super::MAX_SLOTS) at
    /// most, then all that was found, as [`Found::write`](crate::found::Found::write)
    /// writes it. What is asked for is a number, by the names that lead to
    /// it ([`Item::number`](crate::found::Item::number)): a byte that is 1
    /// when it was found and 0 when it was not, then its 64 bits in eight
    /// bytes, the lowest first.
    Type {
        name: String,
        args: Vec<Given>,
        asked: Vec<Vec<String>>,
    },
    /// All the bytes of the view, through the codec of this number: its
    /// place in [`Codec::ALL`]. They are one stream, or several one after
    /// the other where the codec has files made so
    /// ([`decode_all`](trame_codec::decode_all)), and it fails when bytes
    /// are left after them. [`NO_LAYER`] is no codec, and the stream is a
    /// copy of the bytes. It fails with any other number.
    Layer(Num),
}

impl Decoder {
    /// The numbers it works out.
    pub fn nums(&self) -> impl Iterator<Item = &Num> {
        let (first, second, args) = match self {
            Decoder::Xor(value) | Decoder::Rotate(value) | Decoder::Layer(value) => {
                (Some(value), None, &[][..])
            }
            Decoder::XorAt { pos, len } => (Some(pos), Some(len), &[][..]),
            Decoder::XorBytes(_) | Decoder::Codec(_) => (None, None, &[][..]),
            Decoder::Function { args, .. } | Decoder::Type { args, .. } => (None, None, &args[..]),
        };
        (first.into_iter().chain(second)).chain(args.iter().flat_map(Given::nums))
    }
}

/// A decoder with its numbers worked out.
#[derive(Clone, Copy, Debug)]
pub enum How<'a> {
    Xor(i64),
    Key(&'a [u8]),
    KeyAt {
        pos: i64,
        len: i64,
    },
    Rotate(i64),
    Codec(Codec),
    Layer(i64),
    Function {
        /// Those the engine was given.
        functions: &'a Functions,
        name: &'a str,
        args: &'a [Handed<'a>],
        /// What the run recorded so far, for the structures it is handed.
        spans: &'a [Span],
        /// How many levels of [`MAX_DEPTH`](super::MAX_DEPTH) the run is not
        /// in.
        levels: usize,
        /// The first field that is read in the decoded bytes.
        called_for: Option<u32>,
    },
    Type(Typed<'a>),
}

/// [`Decoder::Type`] with its numbers worked out.
#[derive(Clone, Copy, Debug)]
pub struct Typed<'a> {
    /// Those the engine was given.
    pub functions: &'a Functions,
    pub name: &'a str,
    pub args: &'a [Handed<'a>],
    pub asked: &'a [Vec<String>],
    /// What the run recorded so far, for the structures it is handed.
    pub spans: &'a [Span],
    /// How many levels of [`MAX_DEPTH`](super::MAX_DEPTH) the run is not in.
    pub levels: usize,
    /// The first field that is read in what was found.
    pub called_for: Option<u32>,
}

/// How many bytes say what a member that was asked for is.
const ASKED: usize = 1 + size_of::<i64>();

/// Bytes that a run decoded, or made.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Stream {
    /// The address of its first byte.
    pub start: u64,
    pub bytes: Vec<u8>,
    /// The addresses of the bytes it was decoded from. One that was made
    /// was decoded from none, and has the empty range that stands at its
    /// own start: see [`Stream::is_made`].
    pub read: Range<u64>,
}

impl Stream {
    /// Whether its bytes were made ([`Op::Make`](super::Op::Make)): then
    /// they were decoded from no bytes, not even from an empty view.
    pub fn is_made(&self) -> bool {
        // What a stream is decoded from comes before it.
        self.read.start == self.start
    }
}

/// Why bytes could not be decoded.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Undecoded {
    /// They are not what the codec reads.
    Codec(trame_codec::Error),
    /// This number is that of no codec.
    NoCodec(i64),
    /// The key is not bytes of the run, or is no byte at all: `len` bytes
    /// from the address `pos`.
    Key { pos: i64, len: i64 },
    /// What the function or the type of that name was to be handed at this
    /// place, counted from 0, is not there.
    Argument {
        name: String,
        place: usize,
        why: Unhanded,
    },
    /// The function of that name says that they are not what it reads, or
    /// that its arguments are not what it takes, in these words.
    Function { name: String, why: String },
    /// What reads the type of that name says that they are not what it
    /// reads, or that its arguments are not what it takes, in these words.
    Type { name: String, why: String },
}

/// What ends a run where it decodes, or where it makes bytes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Over {
    /// No step is left: all were taken.
    Steps,
    /// The streams would hold more than they may.
    Bytes,
    /// A function that was not given, or that panicked.
    Function(Broken),
}

/// The bytes from the address `start` to the address `end` of a run over
/// `input` that has these streams; nothing when they are not bytes of one
/// of them.
#[inline]
pub fn bytes_at<'a>(
    input: &'a [u8],
    streams: &'a [Stream],
    start: u64,
    end: u64,
) -> Option<&'a [u8]> {
    let within = |bytes: &'a [u8], first: u64| {
        let from = usize::try_from(start.checked_sub(first)?).ok()?;
        let to = usize::try_from(end.checked_sub(first)?).ok()?;
        bytes.get(from..to)
    };
    if end <= input.len() as u64 {
        return within(input, 0);
    }
    let stream = stream_at(streams, start)?;
    within(&stream.bytes, stream.start)
}

/// The stream whose bytes hold an address, its end included; nothing for
/// an address of the input.
pub(crate) fn stream_at(streams: &[Stream], address: u64) -> Option<&Stream> {
    // Streams stand in the order of their addresses, after the input.
    let after = streams.partition_point(|stream| stream.start <= address);
    streams.get(after.checked_sub(1)?)
}

/// The bytes of the run that an address is of: all of the input, or all of
/// a stream.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Around<'a> {
    /// The place of the stream in the list; nothing for the input.
    pub stream: Option<usize>,
    /// The address of the first of these bytes.
    pub start: u64,
    pub bytes: &'a [u8],
}

/// The streams of one run.
#[derive(Debug)]
pub struct Streams {
    list: Vec<Stream>,
    /// How many bytes they hold, those of what is tried counted apart, and
    /// how many either may.
    held: [u64; 2],
    most: u64,
    /// Whether what is decoded now is only tried.
    tried: bool,
    /// The address of the stream that comes next.
    next: u64,
    /// What reads types and takes steps to make.
    made: Made,
}

impl Streams {
    /// Those of a run over an input of `len` bytes, which may hold `most`
    /// bytes, and as many for what is tried ([`Streams::turn`]). The input
    /// takes the addresses up to `len`, the end included.
    pub fn new(len: usize, most: u64) -> Streams {
        Streams {
            list: Vec::new(),
            held: [0; 2],
            most,
            tried: false,
            next: len as u64 + 1,
            made: Made::default(),
        }
    }

    pub fn get(&self, index: usize) -> &Stream {
        &self.list[index]
    }

    /// Turns to what is tried ([`Op::Tried`](super::Op::Tried)), or back to
    /// what is not: from here on what is decoded or made counts there.
    pub fn turn(&mut self, tried: bool) {
        self.tried = tried;
    }

    /// How many bytes more the streams may hold.
    fn room(&self) -> u64 {
        self.most - self.held[usize::from(self.tried)]
    }

    /// The bytes that the addresses `pos` and `end` are both of, the end of
    /// them included, of a run over `input`; nothing when they are not in
    /// this order, or not addresses of one stream. It is where
    /// [`Op::At`](super::Op::At) goes to read.
    pub fn around<'a>(&'a self, input: &'a [u8], pos: i64, end: i64) -> Option<Around<'a>> {
        let pos = u64::try_from(pos).ok()?;
        let end = u64::try_from(end).ok().filter(|end| pos <= *end)?;
        let after = self.list.partition_point(|stream| stream.start <= pos);
        let around = match after.checked_sub(1) {
            None => Around {
                stream: None,
                start: 0,
                bytes: input,
            },
            Some(index) => Around {
                stream: Some(index),
                start: self.list[index].start,
                bytes: &self.list[index].bytes,
            },
        };
        (end - around.start <= around.bytes.len() as u64).then_some(around)
    }

    /// The streams, in the order the run came to them, which is that of
    /// their addresses.
    pub fn into_list(self) -> Vec<Stream> {
        self.list
    }

    /// Decodes the bytes from the address `pos` to the address `limit` into
    /// a new stream, and gives its place in the list. `left` is the steps
    /// the run may still take: what the decoding costs is taken from it.
    pub fn decode(
        &mut self,
        input: &[u8],
        how: How<'_>,
        pos: u64,
        limit: u64,
        left: &mut u64,
    ) -> Result<Result<usize, Undecoded>, Over> {
        // An engine asks for the view it is in, which is bytes of the run.
        let raw = bytes_at(input, &self.list, pos, limit).unwrap_or_default();
        if let How::Type(typed) = how {
            return self.typed(typed, raw.len(), input, pos, left);
        }
        take(left, 1 + raw.len() as u64 / RUN_STEP)?;
        let (room, paid) = (self.room(), paid(*left));
        let bytes = |count: u64| usize::try_from(count).unwrap_or(usize::MAX);
        let mut out = Vec::new();
        // The codec, and whether it reads all of the bytes.
        let coded = match how {
            How::Codec(codec) => Some((codec, false)),
            How::Layer(NO_LAYER) => None,
            How::Layer(number) => {
                let codec = usize::try_from(number).ok();
                match codec.and_then(|number| Codec::ALL.get(number)) {
                    Some(codec) => Some((*codec, true)),
                    None => return Ok(Err(Undecoded::NoCodec(number))),
                }
            }
            _ => None,
        };
        let key = match how {
            _ if let Some((codec, all)) = coded => {
                // Little room at first, and `RUN_STEP` times more each time
                // the stream is shown to need more. One that fails has cost
                // the room it was given, whatever it wrote: when that is
                // not the first room, one part in `RUN_STEP` of it at
                // least. What the steps left pay for changes nothing to
                // what is taken.
                let mut given = room.min(first_room(raw.len()));
                let read = |most: u64, out: &mut Vec<u8>| match all {
                    true => trame_codec::decode_all(codec, raw, bytes(most), out)
                        .map(|streams| (raw.len(), streams)),
                    false => {
                        trame_codec::decode(codec, raw, bytes(most), out).map(|used| (used, 1))
                    }
                };
                let (used, streams) = loop {
                    let most = given.min(paid);
                    match read(most, &mut out) {
                        Ok(read) => break read,
                        Err(error) if error.wrong != trame_codec::Wrong::TooMuch => {
                            take(left, given / RUN_STEP)?;
                            return Ok(Err(Undecoded::Codec(error)));
                        }
                        Err(_) if most < given || given == room => {
                            return Err(over(room, paid, left));
                        }
                        Err(_) => given = room.min(given.saturating_mul(RUN_STEP)),
                    }
                };
                // Each stream costs one step, as one that is decoded alone.
                take(left, streams as u64 - 1)?;
                self.fits(out.len(), left)?;
                return Ok(Ok(self.keep(out, pos..pos + used as u64, left)));
            }
            How::Function {
                functions,
                name,
                args,
                spans,
                levels,
                called_for,
            } => {
                let streams = &self.list;
                let run = SoFar {
                    input,
                    found: Recorded { spans, streams },
                    levels,
                    called_for,
                };
                if nodes::is_own(name) {
                    let args = match with_texts(run, functions, args, left) {
                        Ok(args) => args,
                        Err(not) => return not_handed(not, name, left),
                    };
                    let asked = nodes::asked(run, functions.trees(), name, &args, left);
                    let Answer { bytes, from } = match asked {
                        Ok(answer) => answer,
                        Err(Unanswered::Steps) => return Err(no_step(left)),
                        Err(Unanswered::Told) => {
                            return Err(Over::Function(Broken::NotTold(name.into())));
                        }
                        Err(Unanswered::Not(why)) => {
                            let name = name.into();
                            return Ok(Err(Undecoded::Function { name, why }));
                        }
                    };
                    self.fits(bytes.len(), left)?;
                    return Ok(Ok(self.keep(bytes, from, left)));
                }
                let args = match handed(run, functions, args, left) {
                    Ok(args) => args,
                    Err(not) => return not_handed(not, name, left),
                };
                let given = functions.decode(name, &args, raw);
                let given = match given.map_err(Over::Function)? {
                    Ok(given) => given,
                    Err(why) => {
                        let name = name.into();
                        return Ok(Err(Undecoded::Function { name, why }));
                    }
                };
                // How much it gives is known once it gave it.
                self.fits(given.len(), left)?;
                return Ok(Ok(self.keep(given, pos..limit, left)));
            }
            How::Rotate(_) | How::Type(_) | How::Codec(_) | How::Layer(_) => &[][..],
            How::Xor(key) => &[key as u8][..],
            How::Key(key) => key,
            How::KeyAt { pos, len } => {
                let end = pos.checked_add(len).filter(|_| pos >= 0 && len > 0);
                let key = end.and_then(|end| bytes_at(input, &self.list, pos as u64, end as u64));
                match key {
                    Some(key) => key,
                    None => return Ok(Err(Undecoded::Key { pos, len })),
                }
            }
        };
        // A byte out for each byte in.
        self.fits(raw.len(), left)?;
        match how {
            How::Rotate(by) => {
                let by = by.rem_euclid(8) as u32;
                out.extend(raw.iter().map(|byte| byte.rotate_left(by)));
            }
            How::Layer(_) => out.extend_from_slice(raw),
            // A key holds a byte: an engine checks its plan first, and a
            // key read in the run is asked for one byte at least.
            _ => out.extend(
                raw.iter()
                    .zip(key.iter().cycle())
                    .map(|(byte, key)| byte ^ key),
            ),
        }
        Ok(Ok(self.keep(out, pos..limit, left)))
    }

    /// Reads a type that is not in the plan in the `len` bytes from the
    /// address `pos`. The stream was decoded from those that it read.
    fn typed(
        &mut self,
        typed: Typed<'_>,
        len: usize,
        input: &[u8],
        pos: u64,
        left: &mut u64,
    ) -> Result<Result<usize, Undecoded>, Over> {
        let Typed { name, asked, .. } = typed;
        let raw = bytes_at(input, &self.list, pos, pos + len as u64).unwrap_or_default();
        take(left, 1)?;
        let (spans, streams) = (typed.spans, &self.list);
        let run = SoFar {
            input,
            found: Recorded { spans, streams },
            levels: typed.levels,
            called_for: typed.called_for,
        };
        let args = match handed(run, typed.functions, typed.args, left) {
            Ok(args) => args,
            Err(not) => return not_handed(not, name, left),
        };
        let mut room = Left {
            steps: *left,
            levels: typed.levels,
        };
        let read = typed
            .functions
            .read(name, &args, raw, &mut room, &mut self.made);
        // It takes steps and gives none.
        *left = room.steps.min(*left);
        let given_up = |why| {
            let name = name.into();
            Err(Over::Function(Broken::GaveUp { name, why }))
        };
        let not = |why| {
            let name = name.into();
            Ok(Err(Undecoded::Type { name, why }))
        };
        let (count, found) = match read.map_err(Over::Function)? {
            Ok((count, _)) if count > len => {
                return not(format!("it says that it read {count} bytes of {len}"));
            }
            Ok(read) => read,
            Err(NotRead::No(why)) => return not(why),
            Err(NotRead::GaveUp(_)) if *left == 0 => return Err(Over::Steps),
            Err(NotRead::GaveUp(why)) => return given_up(why),
        };
        if found.nested() > MAX_NESTED {
            return given_up(format!("what was found nests more than {MAX_NESTED} deep"));
        }
        // Each name that is asked for is looked for among all that is there.
        let names: usize = asked.iter().map(Vec::len).sum();
        let looks = (names as u64).saturating_mul(found.size() as u64) / RUN_STEP;
        take(left, count as u64 / RUN_STEP + looks)?;
        self.fits(asked.len() * ASKED + found.size(), left)?;
        let mut bytes = Vec::new();
        for path in asked {
            let word = found.root().number(path);
            bytes.push(word.is_some().into());
            bytes.extend_from_slice(&word.unwrap_or(0).to_le_bytes());
        }
        found.write(&mut bytes);
        Ok(Ok(self.keep(bytes, pos..pos + count as u64, left)))
    }

    /// Makes a new stream of these parts, joined, and of what these turns
    /// make of the whole, and gives its place in the list. What that costs
    /// is taken from `left`, as [`Streams::decode`] does.
    pub fn make(
        &mut self,
        input: &[u8],
        parts: &[Part<'_>],
        turns: &[Turn],
        left: &mut u64,
    ) -> Result<Result<usize, Unmade>, Over> {
        take(left, 1)?;
        let mut made = Vec::new();
        let joined = self.join(input, parts, &mut made, left)?;
        // What was joined is paid for, whether all of it was there or not.
        *left -= made.len() as u64 / RUN_STEP;
        if let Err(why) = joined {
            return Ok(Err(why));
        }
        for turn in turns {
            made = match turn.of(&made) {
                Ok(turned) => turned,
                Err(why) => return Ok(Err(why)),
            };
            self.fits(made.len(), left)?;
            *left -= made.len() as u64 / RUN_STEP;
        }
        let start = self.next;
        Ok(Ok(self.add(made, start..start)))
    }

    /// Adds the bytes of each part to `made`, as long as they fit and the
    /// parts are bytes. How many they are is known before they are copied.
    fn join(
        &self,
        input: &[u8],
        parts: &[Part<'_>],
        made: &mut Vec<u8>,
        left: &mut u64,
    ) -> Result<Result<(), Unmade>, Over> {
        for part in parts {
            let Part::Each { last, count } = *part else {
                match self.join_one(input, *part, made, left)? {
                    Ok(()) => continue,
                    Err(why) => return Ok(Err(why)),
                }
            };
            // Where they all are is known before the first is copied: what
            // these steps leave is what pays for the bytes.
            let each = match self.each(input, last, count, made.len(), left)? {
                Ok(each) => each,
                Err(why) => return Ok(Err(why)),
            };
            for part in each {
                if let Err(why) = self.join_one(input, part, made, left)? {
                    return Ok(Err(why));
                }
            }
        }
        Ok(Ok(()))
    }

    /// Adds the bytes of one part, which is not those of a list.
    fn join_one(
        &self,
        input: &[u8],
        part: Part<'_>,
        made: &mut Vec<u8>,
        left: &mut u64,
    ) -> Result<Result<(), Unmade>, Over> {
        let mut digits = [0; DIGITS];
        let bytes = match self.part(input, part, &mut digits) {
            Ok(bytes) => bytes,
            Err(why) => return Ok(Err(why)),
        };
        self.fits(made.len() + bytes.len(), left)?;
        made.extend_from_slice(bytes);
        Ok(Ok(()))
    }

    /// The parts that the elements of a list are, in order, by the chain of
    /// its records. Each record takes a step, of those that the `joined`
    /// bytes before them, not paid for yet, do not need.
    fn each(
        &self,
        input: &[u8],
        mut last: i64,
        count: i64,
        joined: usize,
        left: &mut u64,
    ) -> Result<Result<Vec<Part<'static>>, Unmade>, Over> {
        let mut each = Vec::new();
        // There are no fewer than none.
        for _ in 0..count {
            take(left, 1)?;
            self.fits(joined, left)?;
            let there = last as u64;
            let record = bytes_at(input, &self.list, there, there.wrapping_add(RECORD as u64));
            let Some(record) = record else {
                let len = RECORD as i64;
                return Ok(Err(Unmade::Piece { pos: last, len }));
            };
            let [before, pos, len] = numbers(record);
            each.push(Part::At { pos, len });
            last = before;
        }
        each.reverse();
        Ok(Ok(each))
    }

    /// The bytes of a part, those of a number being written in `digits`.
    fn part<'a>(
        &'a self,
        input: &'a [u8],
        part: Part<'a>,
        digits: &'a mut [u8; DIGITS],
    ) -> Result<&'a [u8], Unmade> {
        match part {
            Part::Const(bytes) => Ok(bytes),
            Part::At { pos, len } => {
                // A number below zero is an address past every stream, and
                // no bytes end before they start: both are nowhere.
                let end = pos.wrapping_add(len);
                let bytes = bytes_at(input, &self.list, pos as u64, end as u64);
                bytes.ok_or(Unmade::Piece { pos, len })
            }
            Part::Byte(value) => {
                digits[0] = u8::try_from(value).map_err(|_| Unmade::Byte(value))?;
                Ok(&digits[..1])
            }
            Part::Word(value) => {
                let word = &mut digits[..size_of::<i64>()];
                word.copy_from_slice(&value.to_le_bytes());
                Ok(word)
            }
            Part::Decimal { value, signed } => Ok(decimal(value, signed, digits)),
            // A list is no part of another: it is taken apart before.
            Part::Each { last, count } => Err(Unmade::Piece {
                pos: last,
                len: count,
            }),
        }
    }

    /// Whether so many bytes fit in what the streams may still hold and in
    /// what the steps left pay for: the run ends when they do not.
    fn fits(&self, len: usize, left: &mut u64) -> Result<(), Over> {
        let (room, paid) = (self.room(), paid(*left));
        match len as u64 <= room.min(paid) {
            true => Ok(()),
            false => Err(over(room, paid, left)),
        }
    }

    /// Keeps a stream that was decoded, takes the steps of what was
    /// written, which were left, and gives its place in the list.
    fn keep(&mut self, bytes: Vec<u8>, read: Range<u64>, left: &mut u64) -> usize {
        *left -= bytes.len() as u64 / RUN_STEP;
        self.add(bytes, read)
    }

    /// Adds a stream, for which there is room, and gives its place in the
    /// list.
    fn add(&mut self, bytes: Vec<u8>, read: Range<u64>) -> usize {
        self.held[usize::from(self.tried)] += bytes.len() as u64;
        let start = self.next;
        self.next = start + bytes.len() as u64 + 1;
        self.list.push(Stream { start, bytes, read });
        self.list.len() - 1
    }
}

/// The room a codec is first given for what it writes: sixteen bytes for
/// each byte it reads, and sixteen steps' worth more. It is never none, so
/// that the room given next is more.
fn first_room(raw: usize) -> u64 {
    (raw as u64)
        .saturating_add(RUN_STEP)
        .saturating_mul(RUN_STEP)
}

/// How many bytes the steps left pay for: a step for each [`RUN_STEP`]
/// whole bytes, and what is left of them for nothing.
fn paid(left: u64) -> u64 {
    left.saturating_mul(RUN_STEP).saturating_add(RUN_STEP - 1)
}

/// A stream that fits neither in the room there is nor in what is paid for
/// ends the run for the bound it met first.
fn over(room: u64, paid: u64, left: &mut u64) -> Over {
    match paid < room {
        true => {
            *left = 0;
            Over::Steps
        }
        false => Over::Bytes,
    }
}

/// What comes of a function that was not handed all that it takes.
fn not_handed(not: Not, name: &str, left: &mut u64) -> Result<Result<usize, Undecoded>, Over> {
    let name = name.into();
    match not {
        Not::Steps => Err(no_step(left)),
        // It says nothing of the bytes.
        Not::There(_, Unhanded::NotYet { what, needed }) => {
            Err(Over::Function(Broken::NotYet { name, what, needed }))
        }
        Not::There(place, why) => Ok(Err(Undecoded::Argument { name, place, why })),
        Not::Told => Err(Over::Function(Broken::NotTold(name))),
    }
}

/// The run ends where more steps are asked for than there are left.
fn no_step(left: &mut u64) -> Over {
    *left = 0;
    Over::Steps
}

/// Takes `count` steps, or all there are when there are fewer, and then
/// gives up.
fn take(left: &mut u64, count: u64) -> Result<(), Over> {
    let enough = count <= *left;
    *left -= count.min(*left);
    match enough {
        true => Ok(()),
        false => Err(Over::Steps),
    }
}
