//! `process`, and the layers of a field: its bytes are decoded before they
//! are its value, or before a type is read in them.
//!
//! The bytes are found as those of any field: by their count or up to
//! their terminator, and a terminator or padding inside counted bytes cuts
//! them as it cuts any value, as they stand in the stream. What is left is
//! then decoded ([`Op::Decode`]), and the field is what is found in the
//! decoded bytes: all of them for bytes, a structure that need not fill
//! them for a type, one of several types or the bytes when a value chooses.
//! The field of the plan is in a stream of its own, and the data reads its
//! bytes there. A repeated field decodes each of its elements. The field
//! starts at a whole byte, as any that is not bits, and bit fields of a
//! structure read in decoded bytes start at their first bit.
//!
//! - `xor(key)`: a number is one byte. Bytes are used in turn and again
//!   from the first, whether they are written, read, handed or made:
//!   `keys` says how.
//! - `rol(n)` and `ror(n)`: each byte rotated by `n` bits to the left or to
//!   the right.
//! - `zlib`: one stream, at the start of the bytes.
//! - Any other name: a function that the description does not define. The
//!   plan names it, and whoever runs the plan gives it, written in Rust:
//!   all the bytes in, any bytes out. The module `functions` says what it
//!   may be handed.
//!
//! A layer ([`crate::model::Layer`]) is a codec of `trame-codec`. A field
//! has any number of them, the outer one first: what one gives is what the
//! next decodes ([`Decoder::Layer`]), each in a stream of its own, and the
//! field is read in the last. A `process` is undone before them.
//!
//! A key, a count or an argument that depends on where the stream is
//! (`_io.pos`) is worked out past the bytes of the field, and past their
//! terminator when it is consumed: Kaitai has read them by then. What a type
//! is handed is worked out there too, as for any type whose bytes are found
//! first.
//!
//! Where the documentation of Kaitai says nothing, this is what a plan
//! does:
//!
//! - A number that is a key is its low eight bits. A count of bits is
//!   taken modulo 8, and a negative one rotates to the other side.
//! - What follows a zlib stream in the bytes of the field is not read.
//! - With a key that is bytes that were not read, under a condition that
//!   did not hold, there is no match, and neither is there with a key of
//!   no byte.
//! - Where a function says that it failed there is no match, as where
//!   compressed bytes are no stream.
//! - Decoding takes steps of the run, and what all the streams of a run
//!   hold is bounded: a file that decodes to too much is an error.
//!
//! Places go in and out as numbers do. A place is an address of the run,
//! which says its stream, and a plan reads in any stream of the run
//! ([`Op::At`]): an instance of a structure that is read in decoded bytes
//! may be read in the stream of what holds it (`io: _root._io`), one
//! outside may be read in the decoded bytes (`io: body._io`), and bytes of
//! one are compared with bytes of the other. What decoded bytes are asked,
//! how many they are or one of them, is asked of what they decode to.
//!
//! What looks at bytes before they are read (a comparison with a constant,
//! `valid`) looks at the decoded bytes, once they are. `process` is refused
//! on anything but bytes and types: a composite, or the type that a use
//! gives, is a type here. Among the types that a value chooses, only the
//! bytes of a structure, and those that no case names, are decoded: Kaitai
//! reads a string or a number there as if nothing were said, and the key is
//! not worked out for it.
//!
//! Under a layer anything is read in what comes out of the last, whatever a
//! `process` would do of it: bytes, a string, contents that are all of what
//! comes out, a number, a structure, and any case of a choice. A number or a
//! structure need not fill it. A layer covers all the bytes of its field:
//! where bytes are left after the stream there is no match, unless they are
//! streams too and the codec has files made so, as gzip does. A codec that
//! a value chooses is a number that the run works out, as it does a key, and
//! where the value is that of no case there is no match. What is
//! refused under a layer is a bit field. A layer that is a syntax gives a
//! tree and no bytes: what is said of it is written first as what reads it
//! (`trees`), and one that is still there is refused by name.

use crate::expr::Expr;
use crate::model::{self, Attr, Coding, Extent, Process, Switch, What};
use crate::plan::build::{ahead, case, decode, field, num, set, skip, slot, sub, switch_or};
use crate::plan::{Codec, Decoder, Given, MAX_ARGS, NO_CASE, NO_LAYER, Num, Op};

use super::bytes::{cut, measured, up_to};
use super::instances::moved;
use super::numbers::reads_here;
use super::opaque::reads_outside;
use super::paths::anchor;
use super::scope::Scope;
use super::{Cut, Lowerer};

/// The bytes that are decoded: how many are counted, how many of those are
/// the value when a terminator or padding cuts it, or how many come before
/// a terminator.
enum Bytes {
    Counted(Num),
    Cut(Num, Num),
    Ended(Num),
}

impl Lowerer<'_> {
    /// Refuses the layers that a plan cannot say, by name.
    pub(super) fn layers(&mut self, scope: &Scope, attr: &Attr) {
        for codec in attr.layers.iter().flat_map(|layer| layer.codec.codecs()) {
            // Every codec is named: one that is no codec of bytes has nothing
            // that undoes it here.
            let syntax = match codec {
                model::Codec::Json => "json",
                model::Codec::Yaml => "yaml",
                model::Codec::Base64(_)
                | model::Codec::Hex
                | model::Codec::Zlib
                | model::Codec::Gzip
                | model::Codec::Deflate
                | model::Codec::Lz4
                | model::Codec::Lz4Block
                | model::Codec::Zstd
                | model::Codec::Snappy => continue,
            };
            self.refuse(scope, format!("enrich/layer that is {syntax}"));
        }
        if attr.is_layered() && attr.extent.is_none() {
            self.refuse(scope, "enrich/layer with no size");
        }
        let bits = |what: &What| matches!(what, What::Bits { .. });
        let any = match &attr.what {
            What::Switch(choice) => choice.cases.iter().any(|(_, what)| bits(what)),
            what => bits(what),
        };
        if attr.is_layered() && any {
            self.refuse(scope, "enrich/layer over bits");
        }
    }

    /// Refuses the processing that a plan cannot say, by name.
    pub(super) fn process(&mut self, scope: &Scope, attr: &Attr, process: &Process) {
        if let Process::Custom { name, args } = process {
            if name.is_empty() {
                self.refuse(scope, "process/function with no name");
            }
            if args.len() > MAX_ARGS {
                self.refuse(scope, "process/more arguments than a plan hands");
            }
        }
        // Kaitai decodes bytes, and the bytes a type is read in. A piece
        // of text has no bytes of its own to decode: it is not counted.
        fn other(what: &What) -> Option<&'static str> {
            match what {
                What::Magic(_) => Some("contents"),
                What::Str { .. } => Some("a string"),
                What::Number(_) | What::Bits { .. } => Some("a number"),
                What::Text(_) => Some("text"),
                // A number of a choice is not of the bytes decoded, and a
                // string is read as they stand.
                What::Switch(choice) => {
                    let cases = choice.cases.iter().map(|(_, what)| what);
                    let as_they_stand = |what: &&What| {
                        matches!(what, What::Number(_) | What::Bits { .. } | What::Str { .. })
                    };
                    cases.filter(|what| !as_they_stand(what)).find_map(other)
                }
                _ => None,
            }
        }
        // What a `process` gives a layer is bytes.
        if let Some(on) = other(&attr.what).filter(|_| !attr.is_layered()) {
            self.refuse(scope, format!("process/on {on}"));
        }
    }

    /// What is read in the decoded bytes of an attribute, as a field: the
    /// same as [`Lowerer::fitted`] for one whose bytes are decoded first.
    pub(super) fn decoded(
        &mut self,
        scope: &mut Scope,
        attr: &Attr,
        id: u32,
        mut before: Vec<Op>,
        read: Op,
    ) -> Vec<Op> {
        let read = match read {
            // A structure need not fill its bytes.
            Op::Call { rule, args, into } => {
                let args = self.handed_inside(scope, rule, args, &mut before);
                Op::Seq(vec![Op::Call { rule, args, into }, skip(Num::Left)])
            }
            Op::Prim { .. } if !attr.is_layered() => {
                return vec![self.no(scope, "process/on a number")];
            }
            read if matches!(read, Op::Prim { .. }) || reads_outside(&read) => {
                Op::Seq(vec![read, skip(Num::Left)])
            }
            read => read,
        };
        let since = scope.busy.len();
        // The bytes of the field, what passes over them, and what they are
        // found by when that is a terminator.
        let (bytes, passes, ended) = match &attr.extent {
            // The same is refused of a layer, where all of them are.
            None if attr.is_layered() => return before,
            None => return vec![self.no(scope, "process/with no size")],
            Some(extent @ Extent::Sized { size, .. }) => {
                let len = self.size(scope, size);
                scope.flush(&mut before);
                let cut = cut(extent, false, 1);
                let bytes = match cut == Cut::default() {
                    true => Bytes::Counted(len.clone()),
                    false => {
                        let end = scope.borrow();
                        before.push(ahead(sub(len.clone(), measured(&cut, end))));
                        Bytes::Cut(len.clone(), slot(end) - Num::Pos)
                    }
                };
                (bytes, skip(len), None)
            }
            Some(Extent::Terminated(ender)) => {
                let end = scope.borrow();
                let found = up_to(*ender, 1);
                let value = found.value.clone();
                before.push(ahead(Op::Seq(vec![value, set(end, Num::Pos)])));
                (
                    Bytes::Ended(slot(end) - Num::Pos),
                    found.passes(),
                    Some(found),
                )
            }
        };
        let Some(decoders) = self.decoders(scope, attr, passes, &mut before) else {
            return before;
        };
        let read = field(id, read);
        let inside = (decoders.into_iter().rev()).fold(read, |read, one| decode(one, read));
        let read = vec![match bytes {
            Bytes::Counted(len) => sub(len, inside),
            Bytes::Cut(len, value) => sub(len, Op::Seq(vec![sub(value, inside), skip(Num::Left)])),
            Bytes::Ended(value) => sub(value, inside),
        }];
        before.extend(match ended {
            Some(bytes) => bytes.around(read),
            None => read,
        });
        // A key and where the bytes end are only for this: a rule has few
        // slots.
        let read = self.called_for_good(scope, attr, before);
        scope.give_back(since, &[]);
        read
    }

    /// What a rule that is called in decoded bytes is handed. Where the
    /// stream of the rule starts is found there. Anything else is worked
    /// out before, where the bytes of the field stand: a place is then the
    /// address that it is there.
    fn handed_inside(
        &mut self,
        scope: &mut Scope,
        rule: usize,
        mut args: Vec<Num>,
        before: &mut Vec<Op>,
    ) -> Vec<Num> {
        let key = self.index.iter().find(|(_, index)| **index == rule);
        let Some((&key, _)) = key else {
            return args;
        };
        let params = self.nodes[key.0].ty.params.len();
        let needs = self.needs.get(&key).map_or(&[][..], Vec::as_slice);
        for (index, arg) in args.iter_mut().enumerate() {
            let need = index.checked_sub(params).and_then(|index| needs.get(index));
            let start = need.is_some_and(|need| anchor(need) == "_io");
            if !start && reads_here(arg) {
                let kept = scope.borrow();
                before.push(set(kept, arg.clone()));
                *arg = slot(kept);
            }
        }
        args
    }

    /// What decodes the bytes of an attribute, the first one that does
    /// first, or nothing when that is refused. `passes` is what passes over
    /// those bytes where they stand.
    fn decoders(
        &mut self,
        scope: &mut Scope,
        attr: &Attr,
        passes: Op,
        before: &mut Vec<Op>,
    ) -> Option<Vec<Decoder>> {
        // What was put before the field for something else stays there.
        scope.flush(before);
        let mut all = Vec::new();
        if let Some(process) = &attr.process {
            all.push(self.processed(scope, process, passes.clone(), before)?);
        }
        for layer in &attr.layers {
            all.push(Decoder::Layer(match &layer.codec {
                Coding::Fixed(codec) => number_of(Some(*codec))?,
                Coding::Switch(choice) => {
                    self.chosen_codec(scope, choice, passes.clone(), before)?
                }
            }));
        }
        Some(all)
    }

    /// The number of the codec that a value chooses, kept in a slot of the
    /// rule, or nothing when one of them is refused.
    fn chosen_codec(
        &mut self,
        scope: &mut Scope,
        choice: &Switch<Option<model::Codec>>,
        passes: Op,
        before: &mut Vec<Op>,
    ) -> Option<Num> {
        let (on, keys) = self.once_read(scope, |own, scope| own.chosen(scope, choice));
        let number = scope.borrow();
        let (mut cases, mut other) = (Vec::new(), set(number, NO_CASE));
        for ((_, codec), key) in choice.cases.iter().zip(keys) {
            let taken = set(number, number_of(*codec)?);
            match key {
                Some(key) => cases.push(case(key, taken)),
                None => other = taken,
            }
        }
        let mut on = on;
        past_the_bytes(scope, passes, vec![&mut on], before);
        before.push(switch_or(on, cases, other));
        Some(slot(number))
    }

    /// What undoes a `process`, or nothing when it is refused.
    fn processed(
        &mut self,
        scope: &mut Scope,
        process: &Process,
        passes: Op,
        before: &mut Vec<Op>,
    ) -> Option<Decoder> {
        let key = match process {
            Process::Zlib => return Some(Decoder::Codec(Codec::Zlib)),
            Process::Custom { name, args } => {
                return self.function(scope, name, args, passes, before);
            }
            Process::Xor(key) => {
                match self.once_read(scope, |own, scope| own.bytes_of(scope, key)) {
                    Some(mut decoder) => {
                        let place = match &mut decoder {
                            Some(Decoder::XorAt { pos, len }) => vec![pos, len],
                            _ => Vec::new(),
                        };
                        past_the_bytes(scope, passes, place, before);
                        return decoder;
                    }
                    None => key,
                }
            }
            Process::Rol(by) | Process::Ror(by) => by,
        };
        let mut value = self.once_read(scope, |own, scope| own.num(scope, key));
        past_the_bytes(scope, passes, vec![&mut value], before);
        Some(match process {
            Process::Xor(_) => Decoder::Xor(value),
            Process::Ror(_) => Decoder::Rotate(num(0) - value),
            _ => Decoder::Rotate(value),
        })
    }

    /// The function of this name, with what it is handed, or nothing when
    /// that is refused.
    fn function(
        &mut self,
        scope: &mut Scope,
        name: &str,
        args: &[Expr],
        passes: Op,
        before: &mut Vec<Op>,
    ) -> Option<Decoder> {
        let args: Vec<_> = self.once_read(scope, |own, scope| {
            let each = args.iter();
            each.map(|arg| own.function_arg(scope, arg, "process"))
                .collect()
        });
        let mut args: Vec<Given> = args.into_iter().collect::<Option<_>>()?;
        let values = args.iter_mut().flat_map(Given::nums_mut).collect();
        past_the_bytes(scope, passes, values, before);
        let name = name.into();
        Some(Decoder::Function { name, args })
    }
}

/// The number of a codec in a plan, or of none; nothing for a syntax.
fn number_of(codec: Option<model::Codec>) -> Option<Num> {
    let number = match codec {
        Some(codec) => codec.of_bytes()? as i64,
        None => NO_LAYER,
    };
    Some(num(number))
}

/// Puts before a field what works out the key, the count or the arguments
/// that its bytes are decoded with. Kaitai works them out once it has read
/// these bytes: past them, when that depends on where the stream is.
fn past_the_bytes(scope: &mut Scope, passes: Op, values: Vec<&mut Num>, before: &mut Vec<Op>) {
    let mut ops = std::mem::take(&mut scope.before);
    let late = ops.iter().any(moved) || values.iter().any(|value| reads_here(value));
    if !late {
        before.append(&mut ops);
        return;
    }
    ops.insert(0, passes);
    for value in values {
        if reads_here(value) {
            let kept = scope.borrow();
            ops.push(set(kept, std::mem::replace(value, slot(kept))));
        }
    }
    before.push(ahead(Op::Seq(ops)));
}
