//! What `_io` is in a value that is computed: which stream, its size, and
//! where it stands.
//!
//! The stream of a structure is the bytes that its field was given, when it
//! has a size, a terminator or a `process`; the one that the key `io`
//! names; or else the stream of what holds it. Its size is known whenever
//! it is asked.
//!
//! Where it stands, and so whether it is at its end, depends on when it is
//! asked. Kaitai works a computed instance out when something first names
//! it. That is told here when it is certain, and refused by name otherwise:
//!
//! - the stream of a structure that has one of its own, asked for from
//!   outside that structure (`part._io.pos`), stands where the sequence of
//!   the structure ended: a parser that reads each structure whole hands it
//!   over once it is read. What is read at a position puts the stream back,
//!   and is refused where it may be the first to ask: the stream is where it
//!   went by then.
//!   Asked for from inside, by an instance that nothing asks for while
//!   anything is read, it stands there too;
//! - the arguments of a type that is read where its field is, and what a
//!   choice looks at, are worked out where the field starts; those of a type
//!   whose bytes are found first, by their size or their terminator, once
//!   these are read;
//! - an instance that a field of its own structure asks for is worked out
//!   where that field starts when its `if`, its count, its size, its choice
//!   or its arguments ask, or the element for what is said of each; once
//!   its bytes are read for the key of a `process`; and once it is read for
//!   `valid` and `repeat-until`. The expressions that may ask are worked
//!   out again, in their order, to see whether they do;
//! - one that a structure inside asks for, through `_parent` or `_root`, is
//!   worked out where the stream stands then: the same is done along what
//!   was read in that structure, [`INSIDE`] deep at most. When that
//!   structure has bytes of its own, the stream stands past them;
//! - an instance that nothing may ask for in the middle of reading
//!   something is worked out once the whole file is read: its stream then
//!   stands at the end of the sequence, if the structure has a stream of its
//!   own. Asking for it in the `pos` of an instance is not in the middle:
//!   the stream has not moved yet;
//! - where an instance that has no position takes bytes of a stream, it
//!   moves the stream when it is asked for. Those of the structure itself
//!   are found where they were read, between two of its fields: where the
//!   stream stands is known before a field when none of them starts there.
//!   It is refused in every other structure that is read in the stream;
//! - an instance that may be asked for at another time is refused: by what
//!   names the element just read (`_`), by the cases of a choice or one of
//!   several valid values, by an instance read at a position that a
//!   sequence asks for, or by a structure beside.

use std::ops::Range;

use super::about::MayAsk;
use super::names::{asked_by, each_name, name_of};
use super::spans::Spans;
use super::still::not_yet;
use super::{
    At, DEPTH, Evaluated, Handle, Held, Holding, Item, NONE, Place, STREAM, Source, Stop, Values,
    When, handle, unsupported,
};
use crate::contents::kept;
use crate::encoding::Charset;
use crate::expr::{EvalError, Expr, MAX_DEPTH, Value};
use crate::lower::{Reading, cut, ender_width, says_where};
use crate::model::{Attr, Extent, InstanceBody, Terminator, What};
use crate::plan::stream_at;

/// How many structures inside one another are walked along to find who asks
/// first. An expression of the innermost still fits in [`DEPTH`].
const INSIDE: usize = DEPTH - MAX_DEPTH;

/// Where the stream of a structure that is still being read stands.
const STANDS: &str = "where a stream that is still read stands";

/// Where a stream stands.
#[derive(Clone, Copy)]
pub(super) struct Stand {
    /// The address of the next byte.
    pub(super) at: u64,
    /// Whether bits of the byte before it are left. Kaitai says until the
    /// next read that a stream is not at its end then.
    bits_left: bool,
}

impl Stand {
    /// It as a value, to be kept: twice the address, and one more when bits
    /// are left.
    fn told(self) -> Evaluated {
        let bits_left = i128::from(self.bits_left);
        Ok(Value::Int(i128::from(self.at) << 1 | bits_left))
    }

    fn of(told: i128) -> Stand {
        Stand {
            at: (told >> 1) as u64,
            bits_left: told & 1 == 1,
        }
    }
}

impl<'a, S: Source> Values<'a, S> {
    /// The structure whose stream the one at a place is read in.
    pub(super) fn owner(&self, mut at: At) -> Result<At, EvalError> {
        loop {
            self.spend(1)?;
            let one = self.structure(at);
            let Some(held) = one.held else {
                return Ok(at);
            };
            if held.attr.extent.is_some() || held.attr.is_decoded() {
                return Ok(at);
            }
            if self.elsewhere(held).is_some() {
                return self.named_owner(at);
            }
            at = held.by;
        }
    }

    /// The structure whose stream the key `io` names, for the one read in it.
    pub(super) fn named_owner(&self, at: At) -> Result<At, EvalError> {
        let stream = self.beside(Item::Io(at), || self.named_stream(at))?;
        match stream {
            Value::Obj(stream) => match Handle::of(stream) {
                Handle::Stream(owner) => Ok(owner),
                _ => unsupported("`io` that is no stream"),
            },
            _ => unsupported("`io` that is no stream"),
        }
    }

    /// What the key `io` says of what is held, when it is an instance that
    /// has one.
    pub(super) fn elsewhere(&self, held: Holding<'a>) -> Option<&'a Expr> {
        let ty = self.ty(self.structure(held.by).ty);
        let one = ty.instances.get(held.place.checked_sub(ty.seq.len())?)?;
        match &one.body {
            InstanceBody::Read { io, .. } => io.as_ref(),
            InstanceBody::Value { .. } => None,
        }
    }

    /// The stream that the key `io` names, for the structure read in it.
    pub(super) fn named_stream(&self, at: At) -> Evaluated {
        let held = self.structure(at).held;
        let Some((held, io)) = held.and_then(|held| Some((held, self.elsewhere(held)?))) else {
            return unsupported("`io` that is no stream");
        };
        let from = Place {
            within: held.by,
            field: None,
            index: None,
            added: false,
            when: When::Unknown,
        };
        self.work_out(io, from)
    }

    /// When the arguments of a type are worked out: where the type starts,
    /// or once the bytes that it is read in are read, when they are found
    /// first.
    pub(super) fn when_called(&self, at: At, held: Holding<'a>) -> When {
        match (&held.attr.extent, self.source.spans()) {
            (Some(_), Some(spans)) if self.elsewhere(held).is_none() => {
                let past = self.past(spans, at, held);
                past.map_or(When::Unknown, When::Read)
            }
            (Some(_), _) => When::Unknown,
            (None, _) => self.when_chosen(at, held),
        }
    }

    pub(super) fn when_chosen(&self, at: At, held: Holding<'a>) -> When {
        match self.source.spans() {
            Some(spans) if !held.attr.is_decoded() && self.elsewhere(held).is_none() => {
                let stand = self.begins(spans, at, held);
                stand.map_or(When::Unknown, When::Read)
            }
            _ => When::Unknown,
        }
    }

    /// Where the stream stands when what is read at a place starts. What
    /// goes on from the bits that are left of a byte starts in that byte,
    /// and the stream stands after it.
    pub(super) fn begins(
        &self,
        spans: &Spans,
        at: At,
        held: Holding<'a>,
    ) -> Result<Stand, EvalError> {
        let start = spans.range(at).start;
        let bits_left = self.goes_on(spans, at, held)?;
        Ok(Stand {
            at: start + u64::from(bits_left),
            bits_left,
        })
    }

    /// Whether what is read at a place starts where bits of a byte were
    /// left. A structure does when the first thing read of it goes on from
    /// them, or starts after them: the structure starts in their byte. So
    /// does one of which nothing is read, and that has a byte.
    fn goes_on(&self, spans: &Spans, at: At, held: Holding<'a>) -> Result<bool, EvalError> {
        if !self.sizes().has_bits() {
            return Ok(false);
        }
        let start = start_of(spans, at, held.attr);
        let said = |at: At, attr: &Attr| {
            let reading = spans.field(at).map(|field| &field.reading);
            let inside = matches!(reading, Some(Reading::Bits { taken, .. }) if *taken > 0);
            inside || start_of(spans, at, attr) != start
        };
        if !self.shares(at, held)? {
            return Ok(said(at, held.attr));
        }
        let ty = self.structure(at).ty;
        if self.sizes().starts_whole(ty) {
            return Ok(false);
        }
        // An instance with no position may be read before all the rest.
        if self.sizes().is_moved(ty) {
            return Err(asked_when("pos"));
        }
        // From the start: what is left to look at of each structure and
        // each array, the innermost last.
        let mut left = vec![Part::Sequence(at, 0)];
        while let Some(part) = left.last_mut() {
            self.spend(1)?;
            let (found, held) = match part {
                Part::Sequence(by, next) => {
                    let (by, place) = (*by, *next);
                    let ty = self.ty(self.structure(by).ty);
                    let Some(attr) = ty.seq.get(place) else {
                        left.pop();
                        continue;
                    };
                    *next += 1;
                    let Some(found) = self.source.member(by, &name_of(ty, place), None)? else {
                        continue;
                    };
                    let index = None;
                    let held = Holding {
                        by,
                        attr,
                        place,
                        index,
                    };
                    if attr.repeat.is_some() {
                        left.push(Part::Elements(found, 0, held));
                        continue;
                    }
                    (found, held)
                }
                Part::Elements(array, next, held) => {
                    let index = Some(*next);
                    let Some(found) = self.source.element(*array, *next) else {
                        left.pop();
                        continue;
                    };
                    *next += 1;
                    (found, Holding { index, ..*held })
                }
            };
            match self.shares(found, held)? {
                true => left.push(Part::Sequence(found, 0)),
                false => return Ok(said(found, held.attr)),
            }
        }
        match spans.is_open(at) {
            true => not_yet(STANDS),
            false => Ok(!spans.range(at).is_empty()),
        }
    }

    /// What a stream says of itself, asked from a place.
    pub(super) fn of_stream(&self, owner: At, name: &str, from: Place) -> Evaluated {
        let Some(spans) = self.source.spans() else {
            let said = self.source.stream(owner, name);
            return said.map_or_else(|| unsupported("stream (`_io`)"), Ok);
        };
        let all = self.stream_range(spans, owner)?;
        match name {
            "size" => return Ok(Value::Int(i128::from(all.end - all.start))),
            "pos" | "eof" => {}
            _ => {
                return Err(EvalError::UnknownMember {
                    on: "stream",
                    name: name.to_string(),
                });
            }
        }
        let stand = match from.when {
            _ if self.owner(from.within)? != owner => {
                if !self.is_read(owner, from)? {
                    return unknown(name);
                }
                match self.beside(Item::Rest(owner), || self.rest(owner))? {
                    Value::Int(told) => Stand::of(told),
                    _ => return unknown(name),
                }
            }
            When::Unknown | When::Ended(None) => return unknown(name),
            When::Read(stand) | When::Ended(Some(stand)) => stand,
            When::Asked(index) => {
                let item = Item::Position(from.within, index);
                match self.beside(item, || self.position(from.within, index))? {
                    Value::Int(told) => Stand::of(told),
                    _ => return unknown(name),
                }
            }
        };
        // A stream that was decoded more than once is one stream.
        let within = |at: &u64| (all.start..=all.end).contains(at);
        let copied = || spans.in_copy(stand.at, all.start).filter(within);
        let Some(at) = Some(stand.at).filter(within).or_else(copied) else {
            return unknown(name);
        };
        Ok(match name {
            "pos" => Value::Int(i128::from(at - all.start)),
            _ => Value::Bool(at == all.end && !stand.bits_left),
        })
    }

    /// Whether a structure was read whole when an expression is worked out
    /// in another stream than its own.
    fn is_read(&self, owner: At, from: Place) -> Result<bool, EvalError> {
        let (mut at, mut inside) = (from.within, true);
        while inside && at != owner {
            self.spend(1)?;
            match self.structure(at).held {
                Some(held) => at = held.by,
                None => inside = false,
            }
        }
        let When::Asked(index) = from.when else {
            return Ok(!inside);
        };
        let ty = self.ty(self.structure(from.within).ty);
        let naming = self.naming(&ty.instances[index].id);
        let mut names = naming.keys();
        Ok(match inside {
            // What asks stands in it: it is read once everything is.
            true => {
                !names.any(|name| self.known.asked(name).is_some() || self.known.asked_midway(name))
            }
            // An instance that went to a place of it may be the first to ask.
            false => !names.any(|name| self.known.asked_apart(name)),
        })
    }

    /// Where the stream of a structure stands once it is read
    /// ([`Stand::told`]).
    pub(super) fn rest(&self, at: At) -> Evaluated {
        match self.source.spans() {
            Some(_) if self.reads_on(at)? => not_yet(STANDS),
            Some(spans) => self.last_read(spans, at)?.told(),
            None => unknown("pos"),
        }
    }

    /// Where the stream that a structure is read from stood once its
    /// sequence was read: after the last thing that was read of it.
    fn last_read(&self, spans: &Spans, at: At) -> Result<Stand, EvalError> {
        // An instance with no position moves it once more, when it is asked
        // for.
        if self.sizes().is_moved(self.structure(at).ty) {
            return Err(asked_when("pos"));
        }
        // From the end: what is left to look at of each structure and each
        // array, the innermost last. Structures nest as deep as a file says.
        let fields = |at: At| Part::Sequence(at, self.ty(self.structure(at).ty).seq.len());
        let mut left = vec![fields(at)];
        while let Some(part) = left.last_mut() {
            self.spend(1)?;
            let (found, held) = match part {
                Part::Sequence(_, 0) | Part::Elements(_, 0, _) => {
                    left.pop();
                    continue;
                }
                Part::Sequence(by, count) => {
                    *count -= 1;
                    let (by, place) = (*by, *count);
                    let ty = self.ty(self.structure(by).ty);
                    let attr = &ty.seq[place];
                    let Some(found) = self.source.member(by, &name_of(ty, place), None)? else {
                        continue;
                    };
                    let index = None;
                    let held = Holding {
                        by,
                        attr,
                        place,
                        index,
                    };
                    if attr.repeat.is_some() {
                        left.push(Part::Elements(found, self.source.count(found), held));
                        continue;
                    }
                    (found, held)
                }
                Part::Elements(array, count, held) => {
                    *count -= 1;
                    let index = Some(*count);
                    let Some(found) = self.source.element(*array, *count) else {
                        return Err(asked_when("pos"));
                    };
                    (found, Holding { index, ..*held })
                }
            };
            match self.shares(found, held)? {
                true => left.push(fields(found)),
                false => return self.past(spans, found, held),
            }
        }
        self.enters(spans, at)
    }

    /// Where the stream of a structure stands before its sequence is read.
    fn enters(&self, spans: &Spans, at: At) -> Result<Stand, EvalError> {
        match self.structure(at).held {
            Some(held) if held.attr.extent.is_none() && !held.attr.is_decoded() => {
                self.begins(spans, at, held)
            }
            _ => Ok(Stand {
                at: spans.range(at).start,
                bits_left: false,
            }),
        }
    }

    /// Whether what was read at a place is a structure that has no stream of
    /// its own.
    fn shares(&self, at: At, held: Holding<'a>) -> Result<bool, EvalError> {
        if held.attr.extent.is_some() || held.attr.is_decoded() {
            return Ok(false);
        }
        let Some(Held::Structure(ty)) = self.source.held(at) else {
            return Ok(false);
        };
        self.open(at, held, ty)?;
        Ok(true)
    }

    /// The addresses of the stream of a structure that has one of its own.
    pub(super) fn stream_range(&self, spans: &Spans, owner: At) -> Result<Range<u64>, EvalError> {
        match spans.is_open(owner) {
            true => Ok(self.still_given(spans, owner)?.1),
            false => Ok(kept_of(
                spans,
                spans.range(owner),
                self.structure(owner).held,
            )),
        }
    }

    /// Where the stream of a structure stands when an instance of it is
    /// first asked for ([`Stand::told`]).
    pub(super) fn position(&self, at: At, index: usize) -> Evaluated {
        let stand = match self.until_asked(at, index)? {
            Walked::Asked(stand) => return stand.told(),
            Walked::Read(stand) => stand,
        };
        // Nothing in the sequence asks for it. What reads an instance at a
        // position may, in the middle of reading it.
        let naming = self.naming(&self.ty(self.structure(at).ty).instances[index].id);
        let midway = naming.keys().any(|name| self.known.asked_midway(name));
        match self.owner(at)? == at && !midway {
            true => stand.told(),
            false => unknown("pos"),
        }
    }

    /// What an instance of a structure is whose `if` said no the first time:
    /// nothing, or not known when that said where the stream stood. Kaitai
    /// asks for it again the next time.
    pub(super) fn left_out(&self, at: At, index: usize, cond: &Expr) -> Evaluated {
        match says_where(cond) && matches!(self.until_asked(at, index)?, Walked::Asked(_)) {
            true => unknown("pos"),
            false => Ok(Value::Obj(NONE)),
        }
    }

    /// Goes along the sequence of a structure until something in it asks for
    /// an instance of it.
    fn until_asked(&self, at: At, index: usize) -> Result<Walked, EvalError> {
        let Some(spans) = self.source.spans() else {
            return Err(asked_when("pos"));
        };
        if self.reads_on(at)? {
            return not_yet(STANDS);
        }
        let ty = self.ty(self.structure(at).ty);
        let naming = self.naming(&ty.instances[index].id);
        let through = |name: &String| self.known.asked(name) == Some(true);
        let look = Look {
            item: Item::Value(at, index),
            // What an instance that was read asked for does not show.
            hidden: naming
                .iter()
                .any(|(name, read)| *read && self.known.asked(name).is_some()),
            naming: &naming,
            inside: naming.keys().any(through),
            nested: 0,
            moves: &self.moves(spans, at)?,
        };
        let walked = self.walk(spans, look, at, self.enters(spans, at)?)?;
        // One that starts there may have been asked for before.
        let (Walked::Read(stand) | Walked::Asked(stand)) = walked;
        look.at_rest(stand)?;
        Ok(walked)
    }

    /// Where each instance with no position of a structure started that took
    /// bytes, and where it left the stream. All must be known.
    fn moves(&self, spans: &Spans, at: At) -> Result<Vec<(u64, Stand)>, EvalError> {
        let ty = self.structure(at).ty;
        if !self.sizes().is_moved(ty) {
            return Ok(Vec::new());
        }
        let by = self.sizes().moved_by(ty);
        let by = by.filter(|_| !self.sizes().has_bits());
        let described = self.ty(ty);
        let one = |index: usize| {
            let place = described.seq.len() + index;
            let InstanceBody::Read { attr, .. } = &described.instances[index].body else {
                return Err(asked_when("pos"));
            };
            let found = self
                .source
                .member(at, &name_of(described, place), Some(index))?;
            let Some(found) = found.filter(|_| attr.repeat.is_none()) else {
                return Err(asked_when("pos"));
            };
            let held = Holding {
                by: at,
                attr,
                place,
                index: None,
            };
            let start = start_of(spans, found, attr);
            let start = start.ok_or_else(|| asked_when("pos"))?;
            // With no bits of a byte left, this is known of a structure too.
            Ok((start, self.past(spans, found, held)?))
        };
        let by = by.ok_or_else(|| asked_when("pos"))?;
        let all: Result<Vec<_>, _> = by.iter().copied().map(one).collect();
        Ok(all?
            .into_iter()
            .filter(|(start, end)| *start != end.at)
            .collect())
    }

    /// Goes along the sequence of a structure, from where its stream stands
    /// before it, until something in it asks for what is looked for.
    fn walk(&self, spans: &Spans, look: Look, at: At, start: Stand) -> Result<Walked, EvalError> {
        let ty = self.ty(self.structure(at).ty);
        let place = |index: Option<usize>, stand: Stand| Place {
            within: at,
            field: None,
            index,
            added: false,
            when: When::Read(stand),
        };
        let may_ask = |exprs: &[&'a Expr]| {
            let mut asking = exprs.to_vec();
            asking.retain(|expr| {
                let mut asks = false;
                each_name(expr, &mut |name, _| asks |= look.naming.contains_key(name));
                asks
            });
            asking
        };
        let mut stand = start;
        for (nth, attr) in ty.seq.iter().enumerate() {
            let asked = asked_by(attr);
            let (each, passed) = (may_ask(&asked.each), may_ask(&asked.passed));
            let (size, keys) = (may_ask(asked.size.as_slice()), may_ask(&asked.keys));
            let read = may_ask(&asked.read);
            let cond = may_ask(asked.cond.as_slice());
            let count = may_ask(asked.count.as_slice());
            // Once a type of a choice is handed its arguments, one of them
            // may have asked first.
            let chosen_with = !may_ask(&asked.after).is_empty();
            if self.any_asks(&cond, look, place(None, stand))? {
                return Ok(Walked::Asked(stand));
            }
            let Some(found) = self.source.member(at, &name_of(ty, nth), None)? else {
                // It is not there, or its choice took no case. One that is
                // repeated is there, if only with no element.
                let from = place(None, stand);
                let chosen = match &attr.cond {
                    Some(cond) if !each.is_empty() => self.holds(cond, from)?,
                    _ => true,
                };
                if chosen && self.any_asks(&each, look, from)? {
                    return Ok(Walked::Asked(stand));
                }
                continue;
            };
            if self.any_asks(&count, look, place(None, stand))? {
                return Ok(Walked::Asked(stand));
            }
            // What is read in a structure may ask too.
            let structure = matches!(attr.what, What::User { .. } | What::Switch(_));
            let inside = look.inside && structure;
            let count = attr.repeat.as_ref().map(|_| self.source.count(found));
            // One by one when what is said of each may ask, and otherwise
            // the last alone.
            let nobody = [&size, &each, &keys, &passed, &read];
            let nobody = nobody.iter().all(|asking| asking.is_empty());
            let first = match (count, nobody && !inside) {
                (Some(count), true) => count.saturating_sub(1),
                _ => 0,
            };
            for nth_of_all in first..count.unwrap_or(1) {
                self.spend(1)?;
                let index = count.map(|_| nth_of_all);
                // From an element, the array has those before it.
                let place = |added: bool, stand| Place {
                    field: Some(nth),
                    added,
                    ..place(index, stand)
                };
                if self.any_asks(&each, look, place(false, stand))? {
                    if chosen_with && nth_of_all > 0 {
                        return Err(asked_when("pos"));
                    }
                    return Ok(Walked::Asked(stand));
                }
                let element = match index {
                    Some(index) => self.source.element(found, index),
                    None => Some(found),
                };
                let held = Holding {
                    by: at,
                    attr,
                    place: nth,
                    index,
                };
                let follows = first == 0;
                let Some(element) = element else {
                    return Err(asked_when("pos"));
                };
                // A number that a choice takes has no use for the bytes of
                // its field, and a string for what decodes them, but for one
                // under a layer.
                let reading = spans.field(element).map(|field| &field.reading);
                let reading = reading.filter(|_| !attr.is_layered());
                let number = reading.is_some_and(is_number);
                let decodes = !reading.is_some_and(is_undecoded);
                if !number && self.any_asks(&size, look, place(false, stand))? {
                    return Ok(Walked::Asked(stand));
                }
                // Every field starts where the one before it ended, or where
                // what was asked for in between did.
                if follows {
                    stand = look.passes(stand, start_of(spans, element, attr));
                }
                let goes_on = stand.bits_left && self.goes_on(spans, element, held)?;
                let after = stand.at - u64::from(goes_on);
                if follows && start_of(spans, element, attr) != Some(after) {
                    return Err(asked_when("pos"));
                }
                let shares = self.shares(element, held)?;
                let before = stand;
                stand = match shares {
                    true if inside => stand,
                    true => self.last_read(spans, element)?,
                    false => self.past(spans, element, held)?,
                };
                if decodes && self.any_asks(&keys, look, place(false, stand))? {
                    return Ok(Walked::Asked(stand));
                }
                if self.any_asks(&passed, look, place(false, stand))? {
                    return Ok(Walked::Asked(stand));
                }
                if inside {
                    match (
                        self.walk_inside(spans, look, element, held, before)?,
                        shares,
                    ) {
                        // The stream of a structure that has its own is not
                        // the one that is told.
                        (Walked::Asked(_), false) => return Ok(Walked::Asked(stand)),
                        (Walked::Asked(stand), true) => return Ok(Walked::Asked(stand)),
                        (Walked::Read(read), true) => stand = read,
                        (Walked::Read(_), false) => {}
                    }
                }
                if self.any_asks(&read, look, place(true, stand))? {
                    // Of one that is given bytes, both are asked past them.
                    if chosen_with && attr.extent.is_none() {
                        return Err(asked_when("pos"));
                    }
                    return Ok(Walked::Asked(stand));
                }
            }
            // From here on, it may have been asked for in the middle.
            if chosen_with {
                return Err(asked_when("pos"));
            }
        }
        Ok(Walked::Read(stand))
    }

    /// The same along what was read at a place, when that is a structure:
    /// its stream stands at `stand` if that is the one around it.
    fn walk_inside(
        &self,
        spans: &Spans,
        look: Look,
        at: At,
        held: Holding<'a>,
        stand: Stand,
    ) -> Result<Walked, EvalError> {
        let Some(Held::Structure(ty)) = self.source.held(at) else {
            return Ok(Walked::Read(stand));
        };
        if look.nested == INSIDE {
            return Err(asked_when("pos"));
        }
        self.open(at, held, ty)?;
        let nested = look.nested + 1;
        let look = Look { nested, ..look };
        // What an expression in it asks for nests that much deeper.
        let depth = self.depth.get();
        let stand = match held.attr.extent.is_some() || held.attr.is_decoded() {
            true => self.enters(spans, at)?,
            false => stand,
        };
        self.depth.set(depth + 1);
        let walked = self.walk(spans, look, at, stand);
        self.depth.set(depth);
        walked
    }

    /// Whether working one of these expressions out asks for an item.
    fn any_asks(&self, exprs: &[&'a Expr], look: Look, from: Place) -> Result<bool, EvalError> {
        if let (When::Read(stand), false) = (from.when, exprs.is_empty()) {
            look.at_rest(stand)?;
        }
        for expr in exprs {
            self.looked_for.borrow_mut().push(look.item);
            let value = self.work_out(expr, from);
            self.looked_for.borrow_mut().pop();
            match self.stop.take() {
                Some(Stop::Asked(asked)) if asked == look.item => return Ok(true),
                Some(Stop::Hidden(hidden)) if hidden == look.item => {
                    return Err(asked_when("pos"));
                }
                Some(stop) => {
                    self.stop.set(Some(stop));
                    return Err(EvalError::TooDeep);
                }
                None if value.is_err() || look.hidden => return unknown("pos").map(|_| false),
                None => {}
            }
        }
        Ok(false)
    }

    /// Where the stream stands once what is at a place was read.
    pub(super) fn after(
        &self,
        spans: &Spans,
        at: At,
        held: Holding<'a>,
    ) -> Result<Stand, EvalError> {
        match self.shares(at, held)? {
            true => self.last_read(spans, at),
            false => self.past(spans, at, held),
        }
    }

    /// Where a stream stands once a field is read from it, that is no
    /// structure which shares it.
    pub(super) fn past(
        &self,
        spans: &Spans,
        at: At,
        held: Holding<'a>,
    ) -> Result<Stand, EvalError> {
        let range = match held.attr.is_decoded() {
            false if spans.is_open(at) => Some(self.still_given(spans, at)?.0),
            _ => taken_from(spans, at, held.attr),
        };
        let (Some(Range { start, mut end }), Some(field)) = (range, spans.field(at)) else {
            return Err(asked_when("pos"));
        };
        let bits_left = match field.reading {
            Reading::Bits { taken, width, .. } => !(taken + width).is_multiple_of(8),
            _ => false,
        };
        // A terminator that is not part of the value comes after it, unless
        // the stream ended first.
        let text = match (&field.reading, &held.attr.extent) {
            // Under layers it ends the bytes that they decode, whatever is
            // read of them, and one byte says it.
            (_, Some(Extent::Terminated(_))) if held.attr.is_layered() => None,
            (Reading::Text { encoding, .. }, _) => encoding.as_ref().map(Charset::name),
            (_, Some(Extent::Terminated(_))) if !is_number(&field.reading) => None,
            _ => {
                return Ok(Stand { at: end, bits_left });
            }
        };
        let what = self.case(at, held)?;
        let zero = matches!(what, Some(What::Str { zero_ended, .. }) if *zero_ended);
        let ender = match &held.attr.extent {
            Some(Extent::Terminated(ender)) => Some(*ender),
            None if zero => Some(Terminator::new(0)),
            _ => None,
        };
        let Some(ender) = ender.filter(|ender| ender.consume != ender.include) else {
            return Ok(Stand { at: end, bits_left });
        };
        let width = u64::from(ender_width(ender.byte, text, zero));
        let ends = |from: Option<u64>, to: u64| {
            let found = from.and_then(|from| spans.between(from, to));
            found.is_some_and(|found| found.iter().all(|byte| *byte == ender.byte))
        };
        if ender.consume {
            if ends(Some(end), end + width) {
                end += width;
            }
            return Ok(Stand { at: end, bits_left });
        }
        // One that is part of the value and left for what follows: the
        // stream stands where it starts.
        let long = end - start;
        if long >= width && long.is_multiple_of(width) && ends(end.checked_sub(width), end) {
            end -= width;
        }
        Ok(Stand { at: end, bits_left })
    }

    /// The handle of the stream that a structure is read in.
    pub(super) fn stream(&self, at: At) -> Evaluated {
        match self.source.knows_streams() {
            true => Ok(handle(STREAM, self.owner(at)?)),
            false => unsupported("stream (`_io`)"),
        }
    }
}

/// What is looked for in the expressions of a structure.
#[derive(Clone, Copy)]
struct Look<'l> {
    item: Item,
    /// Whether it may be asked for without being seen.
    hidden: bool,
    /// The names that may ask for it ([`Values::naming`]).
    naming: &'l MayAsk,
    /// Whether something that is read in a structure inside may ask for it.
    inside: bool,
    /// How many structures the one that is walked along is inside of.
    nested: usize,
    /// Where each instance with no position of the structure started, and
    /// where it left the stream ([`Values::moves`]).
    moves: &'l [(u64, Stand)],
}

impl Look<'_> {
    /// Whether nothing moved the stream from here before a field did.
    fn at_rest(&self, stand: Stand) -> Result<(), EvalError> {
        match self.moves.iter().any(|(start, _)| *start == stand.at) {
            true => Err(asked_when("pos")),
            false => Ok(()),
        }
    }

    /// Where the stream stands after the instances that were read from here
    /// on, one after the other, up to where a field starts.
    fn passes(&self, mut stand: Stand, field: Option<u64>) -> Stand {
        for _ in self.moves {
            let next = self.moves.iter().find(|(start, _)| *start == stand.at);
            match next.filter(|_| field != Some(stand.at)) {
                Some((_, end)) => stand = *end,
                None => break,
            }
        }
        stand
    }
}

/// Where a stream stands after a walk along what was read from it: where
/// what is looked for was asked for, or once all is read.
enum Walked {
    Asked(Stand),
    Read(Stand),
}

fn asked_when(name: &str) -> EvalError {
    EvalError::Unsupported(format!("`_io.{name}` that depends on when it is asked"))
}

fn unknown(name: &str) -> Evaluated {
    Err(asked_when(name))
}

/// What is left to look at of what was read from a stream: from the end, or
/// from the start.
enum Part<'a> {
    /// So many fields of the sequence of a structure, or those from this one
    /// on.
    Sequence(At, usize),
    /// So many elements of an array, or those from this one on, and what
    /// holds them.
    Elements(At, usize, Holding<'a>),
}

/// The addresses that a stream has of those of the field it is given: less
/// what is taken off their end, when they are counted.
pub(super) fn kept_of(spans: &Spans, all: Range<u64>, held: Option<Holding>) -> Range<u64> {
    let counted = held.filter(|held| !held.attr.is_decoded());
    let extent = counted.and_then(|held| held.attr.extent.as_ref());
    match (extent, spans.between(all.start, all.end)) {
        (Some(extent @ Extent::Sized { .. }), Some(bytes)) => {
            let kept = kept(bytes, &cut(extent, false, 1)).len();
            all.start..all.start + kept as u64
        }
        _ => all,
    }
}

/// Whether a field is a number or bits. One that a choice takes stands by
/// itself in its stream, whatever is said of the bytes of its field.
fn is_number(reading: &Reading) -> bool {
    matches!(reading, Reading::Number(_) | Reading::Bits { .. })
}

/// Whether a field that a choice took is read as its bytes stand, though
/// something decodes them: a number or a string.
pub(super) fn is_undecoded(reading: &Reading) -> bool {
    is_number(reading) || matches!(reading, Reading::Text { .. })
}

/// How the bytes of a field are decoded before something is read of them
/// ([`Attr::is_decoded`], [`Attr::is_layered`]), and by how many decoders: a
/// `process` and each layer.
#[derive(Clone, Copy, Debug)]
pub(super) struct Decoding {
    pub is_decoded: bool,
    is_layered: bool,
    decoders: usize,
}

impl Decoding {
    pub(super) fn of(attr: &Attr) -> Decoding {
        Decoding {
            is_decoded: attr.is_decoded(),
            is_layered: attr.is_layered(),
            decoders: usize::from(attr.process.is_some()) + attr.layers.len(),
        }
    }
}

/// The addresses that a field takes, in the stream it is read from.
pub(super) fn taken_from(spans: &Spans, at: At, attr: &Attr) -> Option<Range<u64>> {
    taken(spans, at, Decoding::of(attr))
}

/// Whether nothing decodes the bytes that an instance joins: it takes those
/// of the stream that they are joined in, which is decoded from none.
pub(super) fn is_only_joined(attr: &Attr) -> bool {
    attr.joined.is_some() && Decoding::of(attr).decoders == 0
}

/// The same, by how the field is decoded.
pub(super) fn taken(spans: &Spans, at: At, decoding: Decoding) -> Option<Range<u64>> {
    let undecoded = (spans.field(at)).is_some_and(|field| is_undecoded(&field.reading));
    // A layer decodes these too.
    if !decoding.is_decoded || undecoded && !decoding.is_layered {
        return Some(spans.range(at));
    }
    let mut range = spans.decoded_from(at)?;
    // Each of what decodes it, but the last, gave a stream that the next one
    // read.
    for _ in 1..decoding.decoders {
        let read = stream_at(spans.recorded().streams, range.start)?;
        range = read.read.clone();
    }
    Some(range)
}

/// Where the first of them is.
fn start_of(spans: &Spans, at: At, attr: &Attr) -> Option<u64> {
    taken_from(spans, at, attr).map(|range| range.start)
}
