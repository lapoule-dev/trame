//! What is known of a structure that is still being read.
//!
//! A function is handed structures in the middle of a file
//! ([`Arg::Tree`](crate::plan::Arg::Tree)). One that was read whole may
//! compute something from what holds it, of which a part is read and the
//! rest is not. What Kaitai has of the rest then depends on what the
//! function is called for:
//!
//! - for what is read with the sequences, they are not over in Kaitai
//!   either. It puts in a structure what it read whole: the field being read
//!   is not there, nor is one that comes after it, and an array has the
//!   elements before the one being read. What names one that is not there
//!   cannot be worked out, there as here;
//! - for an instance that nothing asks for while a sequence is read, Kaitai
//!   has read all the sequences around it. What this run did not read yet is
//!   there, and is not known here;
//! - for any other instance, which of the two it is depends on what asked.
//!
//! An instance that Kaitai did not read yet is read when it is named. Here
//! it is there when it was read, or when its `if` does not hold.
//!
//! The bytes of a stream that is still read are known: what says how many
//! there are is worked out where the stream starts. Where it stands is not
//! known until its sequence is read.
//!
//! What is not known is said to be so ([`EvalError::NotYet`]) and not left
//! out: once the file is read it is there.

use std::ops::Range;

use super::names::name_of;
use super::spans::Spans;
use super::streams::kept_of;
use super::{At, Evaluated, FIRST, Holding, Place, Source, Values, When, invalid};
use crate::expr::{EvalError, Expr, Value};
use crate::lower::{Field, Reading};
use crate::model::{Extent, Size};

/// What is being read in a structure that is still being read.
#[derive(Clone, Copy)]
pub(super) struct Still {
    at: At,
    /// The field, when it is known: index into the fields of the lowering.
    field: Option<u32>,
    /// Where it is, once it is begun.
    begun: Option<At>,
    kaitai: Kaitai,
}

impl Still {
    fn field<'r>(self, spans: &Spans<'r>) -> Option<&'r Field> {
        Some(&spans.lowered().fields[self.field? as usize])
    }
}

/// Which sequences Kaitai has read where a function is called.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Kaitai {
    /// Not that of the structure, which it is reading too.
    Reads,
    /// All those around the function.
    Read,
    /// One or the other.
    Either,
}

pub(super) fn not_yet<T>(what: impl Into<String>) -> Result<T, EvalError> {
    Err(EvalError::NotYet(what.into()))
}

/// What cannot be told of a run that goes on may be told once it is over.
fn or_not_yet(why: EvalError) -> EvalError {
    match why {
        EvalError::Unsupported(what) => EvalError::NotYet(what),
        why => why,
    }
}

impl<'a, S: Source> Values<'a, S> {
    /// What is being read in a structure, or nothing when it is read whole.
    pub(super) fn still(&self, at: At) -> Result<Option<Still>, EvalError> {
        let Some((spans, called_for)) = self
            .source
            .spans()
            .and_then(|spans| Some((spans, spans.goes_on()?)))
        else {
            return Ok(None);
        };
        if at != FIRST && !spans.is_open(at) {
            return Ok(None);
        }
        let known = self.still.borrow().is_some();
        if !known {
            let all = self.all_still(spans, called_for)?;
            *self.still.borrow_mut() = Some(all);
        }
        let all = self.still.borrow();
        Ok(all.iter().flatten().find(|one| one.at == at).copied())
    }

    /// The structures that are still being read, the first one first.
    /// `called_for` is the field that the function is called for.
    fn all_still(&self, spans: &Spans, called_for: Option<u32>) -> Result<Vec<Still>, EvalError> {
        // What is being read is the last thing that anything holds.
        let last = |at: At| {
            let mut last = None;
            for (one, span) in spans.of_structure(at) {
                self.spend(1)?;
                last = span.is_open().then_some((one, span.field));
            }
            Ok(last)
        };
        let reading = |(_, field): &(At, u32)| &spans.lowered().fields[*field as usize].reading;
        let mut all = Vec::new();
        let mut next = Some(FIRST);
        while let Some(at) = next {
            let begun = last(at)?;
            all.push(Still {
                at,
                field: begun.map(|(_, field)| field).or(called_for),
                begun: begun.map(|(at, _)| at),
                kaitai: Kaitai::Either,
            });
            let inside = match begun {
                Some(array) if *reading(&array) == Reading::Array => last(array.0)?,
                inside => inside,
            };
            let structure = inside.filter(|one| *reading(one) == Reading::Structure);
            next = structure.map(|(at, _)| at);
        }
        let mut kaitai = Kaitai::Reads;
        for one in all.iter_mut().rev() {
            kaitai = match (kaitai, one.field(spans)) {
                (Kaitai::Read, _) => Kaitai::Read,
                (_, None) => Kaitai::Either,
                (inside, Some(field)) if field.instance.is_none() => inside,
                (_, Some(field)) => match self.known.asked(&field.name) {
                    None if !self.known.asked_midway(&field.name) => Kaitai::Read,
                    _ => Kaitai::Either,
                },
            };
            one.kaitai = kaitai;
        }
        Ok(all)
    }

    /// Whether what a function is called for may be read with a sequence, in
    /// a run that goes on.
    pub(crate) fn may_be_needed(&self) -> bool {
        let still = self.still(FIRST);
        !matches!(still, Ok(Some(still)) if still.kaitai == Kaitai::Read)
    }

    /// Whether the sequence of a structure is still being read, or may be in
    /// Kaitai: where its stream stands is not known.
    pub(super) fn reads_on(&self, at: At) -> Result<bool, EvalError> {
        let (Some(still), Some(spans)) = (self.still(at)?, self.source.spans()) else {
            return Ok(false);
        };
        let is_after = (still.field(spans)).is_some_and(|field| field.instance.is_some());
        if !is_after || still.kaitai != Kaitai::Read {
            return Ok(true);
        }
        // The sequence may ask for an instance before it is over: its last
        // field says so, or those before when that has an `if`.
        for place in (0..self.ty(self.structure(at).ty).seq.len()).rev() {
            self.spend(1)?;
            match self.found_in(at, place) {
                Ok(None) => {}
                Err(EvalError::NotYet(_)) => return Ok(true),
                found => return found.map(|_| false),
            }
        }
        Ok(false)
    }

    /// Where the field at a place of a structure is, or the instance that
    /// is: nothing when it is not there.
    pub(super) fn found_in(&self, at: At, place: usize) -> Result<Option<At>, EvalError> {
        let ty = self.structure(at).ty;
        let described = self.ty(ty);
        let after = described.seq.len();
        let (name, instance) = (name_of(described, place), place.checked_sub(after));
        let found = || self.source.member(at, &name, instance);
        let (Some(still), Some(spans)) = (self.still(at)?, self.source.spans()) else {
            return found();
        };
        // The place of what is being read, in the sequence or after it.
        let here = still.field(spans).and_then(|field| match field.instance {
            Some(instance) => Some(after + instance),
            None => (0..after).find(|place| name_of(described, *place) == field.name),
        });
        let attr = self.attr_at(ty, place);
        let found = match here == Some(place) {
            false => found()?,
            // An array has the elements that were read.
            true if attr.is_some_and(|attr| attr.repeat.is_some()) => still.begun,
            true => match (still.kaitai, instance) {
                (Kaitai::Read, None) => still.begun,
                (Kaitai::Reads, _) => return invalid(format!("`{name}`, which is being read")),
                _ => return not_yet(format!("`{name}`, which is being read")),
            },
        };
        if found.is_some() {
            return Ok(found);
        }
        let later = format!("`{name}`, which is not read yet");
        match (attr.and_then(|attr| attr.cond.as_ref()), still.kaitai) {
            // Its `if` did not hold.
            _ if here.is_some_and(|here| place < here && here < after) => Ok(None),
            (_, Kaitai::Reads) if instance.is_none() => invalid(later),
            (Some(cond), _) => {
                let from = Place {
                    within: at,
                    field: Some(place),
                    index: None,
                    added: false,
                    when: When::Unknown,
                };
                match self.holds(cond, from).map_err(or_not_yet)? {
                    true => not_yet(later),
                    false => Ok(None),
                }
            }
            _ => not_yet(later),
        }
    }

    /// Which sequences Kaitai has read, for an array that is still being
    /// read, and the structure that its next element is, once it is begun.
    fn growing(&self, array: At) -> Result<Option<(Kaitai, Option<At>)>, EvalError> {
        let spans = self.source.spans();
        if spans.is_none_or(|spans| spans.goes_on().is_none() || !spans.is_open(array)) {
            return Ok(None);
        }
        self.still(FIRST)?;
        let all = self.still.borrow();
        let all = all.as_deref().unwrap_or_default();
        let by = all.iter().position(|one| one.begun == Some(array));
        Ok(by.map(|by| (all[by].kaitai, all.get(by + 1).map(|one| one.at))))
    }

    /// How many elements an array has.
    pub(super) fn count(&self, array: At) -> Result<usize, EvalError> {
        match self.growing(array)? {
            None | Some((Kaitai::Reads, _)) => Ok(self.source.count(array)),
            _ => not_yet("the size of an array that is being read"),
        }
    }

    /// The same where each of them is gone through. In one step, as what is
    /// given nests: the frames stay small.
    pub(super) fn count_once_more(&self, array: At) -> Result<usize, EvalError> {
        let count = self.count(array)?;
        self.spend(count)?;
        Ok(count)
    }

    /// The element of an array at a place past those that were read whole.
    pub(super) fn past_those(&self, array: At, index: i128) -> Evaluated {
        let len = self.source.count(array);
        match self.growing(array)? {
            Some((Kaitai::Read, Some(at))) if index == len as i128 => {
                let held = self.holdings.borrow()[&array];
                let index = Some(len);
                self.one(at, Holding { index, ..held })
            }
            Some((Kaitai::Read | Kaitai::Either, _)) if index >= 0 => {
                not_yet("an element of an array that is being read")
            }
            _ => Err(EvalError::IndexOutOfRange { index, len }),
        }
    }

    /// The addresses of the bytes that a structure with a stream of its own
    /// takes while it is read, and those of the ones that its stream has.
    pub(super) fn still_given(
        &self,
        spans: &Spans,
        mut at: At,
    ) -> Result<(Range<u64>, Range<u64>), EvalError> {
        // One that takes all that is left, or looks for the end, goes as far
        // as what it is read in, which may be still read too.
        let mut waiting = Vec::new();
        let mut end = loop {
            self.spend(1)?;
            let (range, held) = (spans.range(at), self.structure(at).held);
            let held = match held {
                Some(held) if spans.is_open(at) => held,
                held => break (range.end, kept_of(spans, range, held).end),
            };
            let taken = match (held.attr.is_decoded(), &held.attr.extent) {
                (true, _) => spans.stream_of(range.start),
                (false, Some(Extent::Sized { size, .. })) => match size {
                    Size::Bytes(size) => Some(self.so_many(size, at, held, range.start)?),
                    Size::ToEnd => None,
                },
                _ => None,
            };
            if let Some(end) = taken {
                let kept = kept_of(spans, range.start..end, Some(held));
                break (end, kept.end);
            }
            waiting.push((range.start, held));
            at = match self.elsewhere(held) {
                Some(_) => self.named_owner(at)?,
                None => self.owner(held.by)?,
            };
        };
        let mut start = spans.range(at).start;
        for (from, held) in waiting.into_iter().rev() {
            start = from;
            let all = start..end.1;
            let taken = match &held.attr.extent {
                Some(Extent::Terminated(ender)) => {
                    let bytes = spans.between(all.start, all.end).unwrap_or_default();
                    let ends = bytes.iter().position(|byte| *byte == ender.byte);
                    let long = ends.map(|at| at + usize::from(ender.include));
                    long.map_or(all.end, |long| start + long as u64)
                }
                _ => all.end,
            };
            end = (taken, kept_of(spans, start..taken, Some(held)).end);
        }
        Ok((start..end.0, start..end.1))
    }

    /// The address after so many bytes, as the size of a structure says it.
    fn so_many(
        &self,
        size: &'a Expr,
        at: At,
        held: Holding<'a>,
        start: u64,
    ) -> Result<u64, EvalError> {
        let from = Place {
            within: held.by,
            field: Some(held.place),
            index: held.index,
            added: false,
            when: self.when_chosen(at, held),
        };
        let size = self.work_out(size, from).and_then(|size| self.whole(size));
        match size.map_err(or_not_yet)? {
            Value::Int(size) if size >= 0 => Ok(start.saturating_add(size as u64)),
            _ => not_yet(SIZE),
        }
    }
}

/// The bytes that a structure is given, while it is read.
const SIZE: &str = "the size of a stream that is still read";
