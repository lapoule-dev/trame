//! The instances that read bytes which a run made, and the comparison of
//! what a run finds in a file that was written with what it had to find.
//!
//! An instance that joins the bytes of elements stands nowhere in the file:
//! it is a view of these elements. When something is changed in it, they are
//! cut again, and a run has to find in it what was asked, byte for byte.
//! When nothing is, it is what the elements now make, whatever it was: only
//! a run says how many fields that is.

use std::collections::{BTreeMap, HashSet};
use std::ops::Range;

use super::{Edit, Leaf, Of, Writer, Written, field_of, layout};
use crate::lower::Reading;
use crate::plan::{Parsed, Span};

/// The instances of a file that join bytes of elements and in which nothing
/// was changed.
#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct Views {
    /// Their places among the fields, in order.
    pub fields: Vec<usize>,
    /// The made streams that they are read in, by their numbers.
    pub made: HashSet<usize>,
}

impl Views {
    /// The one that a field is, or that holds it, among the fields of a file
    /// that has them.
    pub fn around(&self, parsed: &Parsed, field: usize) -> Option<usize> {
        let before = self.fields.partition_point(|view| *view <= field);
        let view = *self.fields.get(before.checked_sub(1)?)?;
        with_all(parsed, view).contains(&field).then_some(view)
    }

    /// Whether what is said of something is said of what one of them holds,
    /// and not of itself. It need not be so before a run reads that again.
    pub fn say(&self, parsed: &Parsed, of: Of) -> bool {
        let Some(field) = field_of(of) else {
            return false;
        };
        let is_held = matches!(of, Of::Absent(..));
        let view = self.around(parsed, field);
        view.is_some_and(|view| is_held || view != field)
    }
}

/// The stream that a run made and that all the bytes of another come from:
/// nothing when they come from the file.
fn made_of(parsed: &Parsed, mut stream: usize) -> Option<usize> {
    loop {
        let read = &parsed.streams[stream.checked_sub(1)?];
        if read.is_made() {
            return Some(stream);
        }
        stream = layout::stream_of(parsed, read.read.start);
    }
}

/// The fields of a structure and what they hold, by the place of the first.
fn with_all(parsed: &Parsed, field: usize) -> Range<usize> {
    field..field + 1 + parsed.spans[field].inside as usize
}

impl Writer<'_> {
    /// The made stream that a field is read in: nothing for one that stands
    /// in the file, or nowhere.
    pub(super) fn made_for(&self, parsed: &Parsed, span: &Span) -> Option<usize> {
        let field = self.lowered.fields.get(span.field as usize);
        let is_worked = |reading: &Reading| matches!(reading, Reading::Worth(_));
        match field.is_some_and(|field| is_worked(&field.reading)) {
            true => None,
            false => made_of(parsed, layout::stream_of(parsed, span.start)),
        }
    }

    /// The instances that read made bytes and in which nothing is changed:
    /// neither by these edits, nor by what came or went in these fields.
    pub(super) fn views(
        &self,
        parsed: &Parsed,
        edits: &BTreeMap<Leaf, Edit>,
        swapped: &[usize],
    ) -> Views {
        let mut fields = Vec::new();
        if !parsed.streams.iter().any(|stream| stream.is_made()) {
            return Views::default();
        }
        // The streams of those in which something is.
        let mut changed = HashSet::new();
        let mut field = 0;
        while let Some(span) = parsed.spans.get(field) {
            let made = self.made_for(parsed, span);
            let made = made.filter(|made| !changed.contains(made));
            let all = with_all(parsed, field);
            field += 1;
            let Some(made) = made else {
                continue;
            };
            let mut edited = edits.range((all.start, None)..(all.end, None));
            let mut swapped = swapped.iter();
            if edited.next().is_some() || swapped.any(|field| all.contains(field)) {
                changed.insert(made);
                continue;
            }
            fields.push(all.start);
            field = all.end;
        }
        let made = self.made_in(parsed, &fields);
        Views { fields, made }
    }

    /// The made streams that some instances are read in, with all that they
    /// hold.
    pub(super) fn made_in(&self, parsed: &Parsed, views: &[usize]) -> HashSet<usize> {
        let mut streams = HashSet::new();
        for view in views {
            let all = parsed.spans.get(with_all(parsed, *view));
            let made = all.unwrap_or_default().iter();
            streams.extend(made.filter_map(|span| self.made_for(parsed, span)));
        }
        streams
    }

    /// The fields of the instances in which nothing was changed and that are
    /// others once a run says what they are, as they were `found`: each that
    /// has other bytes, or the instance when it holds other fields. `to`
    /// gives the place where each field of the file was found.
    pub(super) fn others_in_views(
        &self,
        written: &Written,
        found: &Parsed,
        to: &[Option<usize>],
    ) -> Vec<usize> {
        let mut others = Vec::new();
        let bytes = &written.bytes;
        for view in &written.views.fields {
            let Some(new) = to[*view] else {
                continue;
            };
            let was = &written.fields.spans[with_all(&written.fields, *view)];
            let is = &found.spans[with_all(found, new)];
            let mut pairs = was.iter().zip(is);
            let is_same = |(one, other): (&Span, &Span)| {
                (one.field, one.inside) == (other.field, other.inside)
            };
            if was.len() != is.len() || !pairs.all(is_same) {
                others.push(new);
                continue;
            }
            for (nth, (one, other)) in was.iter().zip(is).enumerate() {
                let holds = matches!(self.reading(one), Reading::Structure | Reading::Array);
                let (was, is) = (written.fields.bytes(bytes, one), found.bytes(bytes, other));
                if !holds && !self.is_number(one) && !self.is_alike(one, was, is) {
                    others.push(new + nth);
                }
            }
        }
        others
    }
}

/// What a run found in a file, with the streams that are the same ones in
/// another run of the same file: how many a run makes goes by how many
/// elements it joins.
pub(super) struct Compared<'p> {
    parsed: &'p Parsed,
    /// The number of each stream among those that are compared, the file
    /// first: nothing for one that the run made, whose bytes are looked at
    /// with what is read in it.
    streams: Vec<Option<usize>>,
}

/// Where an address is: the number of its stream, and how far in it.
type Place = (Option<usize>, u64);

impl<'p> Compared<'p> {
    /// But for what is read in these streams that the run made.
    pub fn new(parsed: &'p Parsed, but: &HashSet<usize>) -> Compared<'p> {
        let mut count = 0;
        let mut streams = Vec::with_capacity(parsed.streams.len() + 1);
        for stream in 0..=parsed.streams.len() {
            let made = made_of(parsed, stream);
            let is_out = made.is_some_and(|made| made == stream || but.contains(&made));
            streams.push((!is_out).then_some(count));
            count += usize::from(!is_out);
        }
        Compared { parsed, streams }
    }

    pub fn place(&self, address: u64) -> Place {
        let stream = layout::stream_of(self.parsed, address);
        let within = address - layout::start_of(self.parsed, stream);
        (self.streams[stream], within)
    }

    /// The address of such a place, when there is one.
    pub fn address(&self, (number, within): Place) -> Option<u64> {
        let is_it = |one: &Option<usize>| one.is_some() && *one == number;
        let stream = self.streams.iter().position(is_it)?;
        Some(layout::start_of(self.parsed, stream) + within)
    }

    /// The stream that a field is in, when a run made it, and its bytes.
    pub fn joined(&self, span: &Span) -> Option<(usize, &[u8])> {
        let stream = layout::stream_of(self.parsed, span.start).checked_sub(1)?;
        let made = &self.parsed.streams[stream];
        made.is_made().then_some((stream, &made.bytes))
    }

    /// The bytes of the streams that are compared, but for the file.
    pub fn decoded(&self) -> impl Iterator<Item = &Vec<u8>> {
        let streams = self.streams[1..].iter().zip(&self.parsed.streams);
        streams.filter_map(|(number, stream)| number.map(|_| &stream.bytes))
    }
}
