//! `process`: the bytes of a field are decoded before they are its value,
//! or before a type is read in them.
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
//! - `xor(key)`: a number is one byte. A list of constant bytes, or bytes
//!   read before in the same structure, are used in turn and again from
//!   the first. So are a list of bytes one of which is worked out, and
//!   the one of two keys that a condition takes: `keys` says how.
//! - `rol(n)` and `ror(n)`: each byte rotated by `n` bits to the left or to
//!   the right.
//! - `zlib`: one stream, at the start of the bytes.
//! - Any other name: a function that the description does not define. The
//!   plan names it, and whoever runs the plan gives it, written in Rust:
//!   all the bytes in, any bytes out. The module `functions` says what it
//!   may be handed.
//!
//! A key, a count or an argument that depends on where the stream is
//! (`_io.pos`) is worked out past the bytes of the field, and past their
//! terminator when it is consumed: Kaitai has read them by then. What a type
//! is handed is worked out where the bytes start, as for a type whose bytes
//! are not decoded.
//!
//! Where the documentation of Kaitai says nothing, this is what a plan
//! does:
//!
//! - A number that is a key is its low eight bits. A count of bits is
//!   taken modulo 8, and a negative one rotates to the other side.
//! - What follows a zlib stream in the bytes of the field is not read.
//! - With a key that is bytes that were not read, under a condition that
//!   did not hold, there is no match.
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
//! What looks at bytes before they are read is refused when they are to be
//! decoded first: a comparison with a constant, `valid`. So is `process` on
//! anything but bytes and types: a composite, or the type that a use gives,
//! is a type here.

use crate::expr::Expr;
use crate::model::{Attr, Extent, Instance, InstanceBody, Process, What};
use crate::plan::build::{ahead, decode, field, num, set, skip, slot, sub};
use crate::plan::{Codec, Decoder, Given, MAX_ARGS, MAX_KEY, Num, Op};

use super::bytes::{cut, measured, up_to};
use super::constants::Fixed;
use super::numbers::reads_here;
use super::opaque::reads_outside;
use super::paths::{anchor, chain};
use super::scope::Scope;
use super::{Cut, Lowerer};

/// Whether a plan decodes the bytes of this attribute.
pub(super) fn decodes(attr: &Attr) -> bool {
    attr.process.is_some()
}

/// The names under which a rule keeps where the bytes of a key start and
/// where they end. No field has such a name.
fn marks(id: &str) -> [String; 2] {
    [format!("{id} starts"), format!("{id} ends")]
}

/// The bytes that are decoded: how many are counted, how many of those are
/// the value when a terminator or padding cuts it, or how many come before
/// a terminator.
enum Bytes {
    Counted(Num),
    Cut(Num, Num),
    Ended(Num),
}

impl Lowerer<'_> {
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
                // A number of a choice is not of the bytes decoded.
                What::Switch(choice) => {
                    let cases = choice.cases.iter().map(|(_, what)| what);
                    let number = |what: &&What| matches!(what, What::Number(_) | What::Bits { .. });
                    cases.filter(|what| !number(what)).find_map(other)
                }
                _ => None,
            }
        }
        if let Some(on) = other(&attr.what) {
            self.refuse(scope, format!("process/on {on}"));
        }
        // What looks at the bytes ahead would look at them undecoded.
        let bytes = matches!(attr.what, What::Bytes);
        if bytes && self.compared.contains_key(&(scope.ty, scope.place())) {
            self.refuse(scope, "process/bytes compared with a constant");
        }
        if bytes && attr.valid.is_some() {
            self.refuse(scope, "process/bytes with valid");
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
            Op::Prim { .. } => return vec![self.no(scope, "process/on a number")],
            read if reads_outside(&read) => Op::Seq(vec![read, skip(Num::Left)]),
            read => read,
        };
        let since = scope.busy.len();
        // The bytes of the field, what passes over them, and what follows
        // the value they hold.
        let (bytes, passes, after) = match &attr.extent {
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
            Some(Extent::Terminated(ender)) => match up_to(*ender, 1) {
                Some((value, found)) => {
                    let end = scope.borrow();
                    let passes: Vec<Op> =
                        [value.clone()].into_iter().chain(found.clone()).collect();
                    before.push(ahead(Op::Seq(vec![value, set(end, Num::Pos)])));
                    (Bytes::Ended(slot(end) - Num::Pos), Op::Seq(passes), found)
                }
                None => return vec![self.no(scope, "attr/terminator kept and not consumed")],
            },
        };
        let Some(decoder) = self.decoder(scope, attr, passes, &mut before) else {
            return before;
        };
        let inside = decode(decoder, field(id, read));
        before.push(match bytes {
            Bytes::Counted(len) => sub(len, inside),
            Bytes::Cut(len, value) => sub(len, Op::Seq(vec![sub(value, inside), skip(Num::Left)])),
            Bytes::Ended(value) => sub(value, inside),
        });
        before.extend(after);
        // A key and where the bytes end are only for this: a rule has few
        // slots.
        scope.give_back(since, &[]);
        before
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

    /// How the bytes of an attribute are decoded, or nothing when that is
    /// refused. `passes` is what passes over those bytes where they stand.
    fn decoder(
        &mut self,
        scope: &mut Scope,
        attr: &Attr,
        passes: Op,
        before: &mut Vec<Op>,
    ) -> Option<Decoder> {
        let key = match attr.process.as_ref()? {
            Process::Zlib => return Some(Decoder::Codec(Codec::Zlib)),
            Process::Custom { name, args } => {
                return self.function(scope, name, args, passes, before);
            }
            Process::Xor(key) => {
                if let Some(decoder) = self.made_key(scope, key, &passes, before) {
                    return decoder;
                }
                match self.bytes_of(scope, key) {
                    Some(decoder) => return decoder,
                    None => key,
                }
            }
            Process::Rol(by) | Process::Ror(by) => by,
        };
        let mut value = self.num(scope, key);
        scope.flush(before);
        // Kaitai works it out once it has read the bytes of the field.
        if reads_here(&value) {
            let kept = scope.borrow();
            before.push(ahead(Op::Seq(vec![passes, set(kept, value)])));
            value = slot(kept);
        }
        Some(match attr.process {
            Some(Process::Xor(_)) => Decoder::Xor(value),
            Some(Process::Ror(_)) => Decoder::Rotate(num(0) - value),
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
        let args: Vec<_> = args
            .iter()
            .map(|arg| self.function_arg(scope, arg, "process"))
            .collect();
        let mut args: Vec<Given> = args.into_iter().collect::<Option<_>>()?;
        scope.flush(before);
        // As a key: worked out once the bytes of the field are read.
        let mut ops = vec![passes];
        for value in args.iter_mut().map(Given::num_mut) {
            if reads_here(value) {
                let kept = scope.borrow();
                ops.push(set(kept, std::mem::replace(value, slot(kept))));
            }
        }
        if ops.len() > 1 {
            before.push(ahead(Op::Seq(ops)));
        }
        let name = name.into();
        Some(Decoder::Function { name, args })
    }

    /// The decoder of a key that is bytes: a constant, or a field read
    /// before. Nothing for a key that is a number; nothing inside for one
    /// that is refused.
    fn bytes_of(&mut self, scope: &mut Scope, key: &Expr) -> Option<Option<Decoder>> {
        let no = |this: &mut Self, construct: &str| {
            this.refuse(scope, format!("process/{construct}"));
            Some(None)
        };
        match Fixed::of(key) {
            Some(Fixed::Bytes(bytes)) if bytes.len() <= MAX_KEY => {
                return Some(Some(Decoder::XorBytes(bytes)));
            }
            Some(Fixed::Bytes(_)) => return no(self, "key of more bytes than a plan holds"),
            Some(Fixed::Text(_)) | None => {}
        }
        match key {
            Expr::Array(items) if items.is_empty() => return no(self, "key of no byte"),
            Expr::Array(_) => return no(self, "key that is a list of other than bytes"),
            _ => {}
        }
        match self.text_of(scope, key)? {
            "bytes" => {}
            _ => return no(self, "key that is a string"),
        }
        // A field of this structure, read as it stands before this one:
        // where its bytes start and end was kept when it was read.
        let names = chain(key).unwrap_or_default();
        let found = match names[..] {
            [name] => self.field_named(scope.ty, &[name]),
            _ => None,
        };
        let Some((_, attr)) = found else {
            return no(self, "key that is bytes of another structure");
        };
        let whole = match &attr.extent {
            Some(extent @ Extent::Sized { .. }) => cut(extent, false, 1) == Cut::default(),
            _ => false,
        };
        if !whole || attr.process.is_some() {
            return no(self, "key that is not bytes as they stand");
        }
        let [start, end] = marks(names[0]).map(|mark| scope.held.get(&mark).copied());
        let (Some(start), Some(end)) = (start, end) else {
            return no(self, "key that is bytes not read before");
        };
        Some(Some(Decoder::XorAt {
            pos: slot(start),
            len: slot(end) - slot(start),
        }))
    }

    /// What reads an attribute, keeping where its bytes start and end when
    /// they are the key of a `process` of the same structure.
    pub(super) fn marked(&mut self, scope: &mut Scope, attr: &Attr, read: Vec<Op>) -> Vec<Op> {
        let ty = self.nodes[scope.ty].ty;
        let names = |other: &Attr| match (&other.process, &attr.id) {
            (Some(Process::Xor(key)), Some(id)) => chain(key).is_some_and(|names| names == [id]),
            _ => false,
        };
        let named = |one: &Instance| match &one.body {
            InstanceBody::Read { attr, .. } => names(attr),
            InstanceBody::Value { .. } => false,
        };
        let key = matches!(attr.what, What::Bytes)
            && ty.seq.iter().any(|one| std::ptr::eq(one, attr))
            && (ty.seq.iter().any(names) || ty.instances.iter().any(named));
        let Some(id) = attr.id.as_ref().filter(|_| key) else {
            return read;
        };
        let [start, end] = marks(id).map(|mark| scope.hold(Some(&mark)));
        let mut ops = vec![set(start, Num::Pos)];
        ops.extend(read);
        ops.push(set(end, Num::Pos));
        ops
    }
}
