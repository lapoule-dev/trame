//! The fields that an engine found, as what values are worked out from.

use std::cell::RefCell;
use std::ops::Range;
use std::rc::Rc;
use std::sync::Arc;

use super::places::Places;
use super::{At, Evaluated, FIRST, Held, Known, Source, invalid, unsupported};
use crate::contents::{bits, kept};
use crate::expr::{EvalError, Value};
use crate::found::Found;
use crate::lower::{Field, Lowered, Reading};
use crate::model::What;
use crate::plan::{Parsed, Recorded, Span, Stream, stream_at};
use crate::prim::{Kind, Prim};

/// What an engine found in an input with the plan of a lowering.
///
/// The place of a field is one more than its place in the list of the
/// fields: the first structure is no field and holds them all. The numbers of
/// an array that is one field ([`Reading::Column`]) are no fields of the run:
/// they are given places after all of its own once one is asked for, and are
/// then as fields.
pub struct Spans<'r> {
    lowered: &'r Lowered,
    run: Recorded<'r>,
    input: &'r [u8],
    known: Arc<Known>,
    /// In a run that goes on, the field that a function is called for, when
    /// it is known. Nothing once it is over.
    goes_on: Option<Option<u32>>,
    /// The elements of the arrays that were asked for some.
    elements: RefCell<Places<At, Rc<Elements>>>,
    /// Those of them that are one field, by the places of their numbers.
    numbers: RefCell<Vec<Numbers>>,
}

/// The numbers of an array that is one field, once they have places.
#[derive(Clone, Copy)]
struct Numbers {
    /// The array that they are of.
    array: At,
    /// The place of the first, and the one after the last.
    first: At,
    end: At,
    /// Where the first starts, and how many bytes each takes.
    start: u64,
    size: u32,
    /// The field that each would be.
    each: u32,
}

/// The place of the structure that an instance is, from the bytes that say
/// it ([`Reading::Same`]).
pub(crate) fn same(bytes: &[u8]) -> Option<At> {
    Some(At::from_le_bytes(bytes.try_into().ok()?))
}

enum Elements {
    /// So many, none of which holds a field: they follow one another, from
    /// this place on.
    Leaves(At, usize),
    Listed(Vec<At>),
}

impl<'r> Spans<'r> {
    pub fn new(
        lowered: &'r Lowered,
        parsed: &'r Parsed,
        input: &'r [u8],
        known: Arc<Known>,
    ) -> Spans<'r> {
        Spans::of(lowered, parsed.recorded(), input, known, None)
    }

    /// The same for what a run found so far, where it calls a function for
    /// this field, if it goes on.
    pub(crate) fn of(
        lowered: &'r Lowered,
        run: Recorded<'r>,
        input: &'r [u8],
        known: Arc<Known>,
        goes_on: Option<Option<u32>>,
    ) -> Spans<'r> {
        Spans {
            lowered,
            run,
            input,
            known,
            goes_on,
            elements: RefCell::default(),
            numbers: RefCell::default(),
        }
    }

    /// The field at a place, which is not the first structure.
    #[inline]
    fn span(&self, at: At) -> Option<Span> {
        match self.run.spans.get((at as usize).checked_sub(1)?) {
            Some(span) => Some(*span),
            None => self.number(at),
        }
    }

    /// The field that a number of an array would be.
    fn number(&self, at: At) -> Option<Span> {
        let all = self.numbers.borrow();
        let after = all.partition_point(|numbers| numbers.first <= at);
        let numbers = all.get(after.checked_sub(1)?)?;
        let nth = u64::from(at - numbers.first);
        let start = numbers.start + nth * u64::from(numbers.size);
        Some(Span {
            start,
            end: start + u64::from(numbers.size),
            field: numbers.each,
            inside: 0,
        })
    }

    /// The array that a number at such a place is of, and which one it is.
    pub(super) fn in_column(&self, at: At) -> Option<(At, usize)> {
        let all = self.numbers.borrow();
        let numbers = all.iter().find(|one| (one.first..one.end).contains(&at))?;
        Some((numbers.array, (at - numbers.first) as usize))
    }

    /// Gives places to so many numbers of an array that is one field: that of
    /// the first. There may be fewer places than numbers, past four billion
    /// in all: these have none.
    fn placed(&self, array: At, count: usize) -> Option<At> {
        let span = self.span(array)?;
        let Reading::Column { of, each } = self.field(array)?.reading else {
            return None;
        };
        let mut all = self.numbers.borrow_mut();
        let first = match all.last() {
            Some(last) => last.end,
            None => At::try_from(self.run.spans.len()).ok()?.checked_add(1)?,
        };
        all.push(Numbers {
            array,
            first,
            end: first.checked_add(At::try_from(count).ok()?)?,
            start: span.start,
            size: of.size() as u32,
            each,
        });
        Some(first)
    }

    /// The type and the bytes of the numbers of an array that is one field.
    #[inline]
    pub(super) fn column(&self, array: At) -> Option<(Prim, &'r [u8])> {
        let span = self.span(array)?;
        match self.lowered.fields.get(span.field as usize)?.reading {
            Reading::Column { of, .. } => Some((of, self.run.bytes(self.input, &span)?)),
            _ => None,
        }
    }

    /// What the field at a place is.
    pub(crate) fn field(&self, at: At) -> Option<&'r Field> {
        self.lowered.fields.get(self.span(at)?.field as usize)
    }

    /// The bytes of the field at a place.
    pub(crate) fn field_bytes(&self, at: At) -> Option<&'r [u8]> {
        self.run.bytes(self.input, &self.span(at)?)
    }

    pub(crate) fn recorded(&self) -> Recorded<'r> {
        self.run
    }

    pub(crate) fn lowered(&self) -> &'r Lowered {
        self.lowered
    }

    /// The field that a function is called for, in a run that goes on.
    pub(super) fn goes_on(&self) -> Option<Option<u32>> {
        self.goes_on
    }

    /// Whether the field at a place is still being read.
    pub(super) fn is_open(&self, at: At) -> bool {
        self.span(at).is_some_and(|span| span.is_open())
    }

    /// The addresses of the field at a place, or of the input for the first
    /// structure.
    pub(super) fn range(&self, at: At) -> Range<u64> {
        match self.span(at) {
            Some(span) => span.start..span.end,
            None => 0..self.input.len() as u64,
        }
    }

    /// The bytes between two addresses, when they are of one stream.
    pub(super) fn between(&self, start: u64, end: u64) -> Option<&'r [u8]> {
        crate::plan::bytes_at(self.input, self.run.streams, start, end)
    }

    /// The address after the last byte of the stream that an address is of,
    /// when it is one that the run decoded.
    pub(super) fn stream_of(&self, address: u64) -> Option<u64> {
        let stream = stream_at(self.run.streams, address)?;
        Some(stream.start + stream.bytes.len() as u64)
    }

    /// The addresses of the bytes that those of a field were decoded from:
    /// nothing for bytes that were made, which were decoded from none.
    pub(super) fn decoded_from(&self, at: At) -> Option<Range<u64>> {
        let start = self.range(at).start;
        let mut streams = self.run.streams.iter().rev();
        let found = streams.find(|stream| stream.start <= start)?;
        (!found.is_made()).then(|| found.read.clone())
    }

    /// The place of an address in the stream that `near` is of, when its
    /// own is a copy of that one ([`in_copy`]).
    pub(super) fn in_copy(&self, address: u64, near: u64) -> Option<u64> {
        in_copy(self.run.streams, address, near)
    }

    /// The type of the structure at a place, as the first field in it says.
    #[inline]
    pub(super) fn type_of(&self, at: At) -> Option<usize> {
        let holds = self.span(at).is_none_or(|span| span.inside != 0);
        let first = self.run.spans.get(at as usize).filter(|_| holds)?;
        self.known.holder(first.field as usize)
    }

    /// The fields that a structure or an array holds itself.
    fn held_by(&self, at: At) -> impl Iterator<Item = At> {
        let spans = self.run.spans;
        let mut next = at as usize;
        let end = match self.span(at) {
            Some(span) => span.after(next - 1, spans.len()),
            None => spans.len(),
        };
        std::iter::from_fn(move || {
            let index = Some(next).filter(|index| *index < end)?;
            next = spans.get(index)?.after(index, end);
            Some(index as At + 1)
        })
    }

    /// The same, each with its field.
    pub(super) fn of_structure(&self, at: At) -> impl Iterator<Item = (At, Span)> {
        let field = |at| Some((at, self.span(at)?));
        self.held_by(at).filter_map(field)
    }

    /// The elements of an array that were read whole.
    fn read_whole(&self, array: At) -> impl Iterator<Item = At> {
        self.held_by(array).filter(|at| !self.is_open(*at))
    }

    /// An element of an array of which none holds a field.
    pub(super) fn leaf(&self, array: At, index: usize) -> Option<At> {
        let inside = self.span(array)?.inside as usize;
        (index < inside).then(|| array + 1 + index as At)
    }

    /// How many elements an array has, for who asks once: where they are is
    /// not kept.
    pub(super) fn elements_of(&self, array: At) -> usize {
        match self.column(array) {
            Some((of, bytes)) => bytes.len() / of.size(),
            None => self.read_whole(array).count(),
        }
    }

    fn elements(&self, array: At) -> Rc<Elements> {
        if let Some(known) = self.elements.borrow().get(&array) {
            return Rc::clone(known);
        }
        let inside = self.span(array).map_or(0, |span| span.inside as usize);
        let count = self.elements_of(array);
        let found = Rc::new(match self.column(array) {
            Some(_) => match self.placed(array, count) {
                Some(first) => Elements::Leaves(first, count),
                None => Elements::Listed(Vec::new()),
            },
            None if count == inside => Elements::Leaves(array + 1, count),
            None => Elements::Listed(self.read_whole(array).collect()),
        });
        self.elements.borrow_mut().insert(array, Rc::clone(&found));
        found
    }
}

/// The place of an address in the stream that `near` is of, when the
/// stream it is of itself is the same one decoded another time: as many
/// bytes from the same bytes, or from the same place of two such streams.
/// An element that is read again, to find a value that an expression names,
/// is decoded again, and what is then read in its stream stands in that
/// copy. Each step goes to a stream decoded earlier. Bytes that were made
/// were decoded from none, so nothing says that they are a copy.
fn in_copy(streams: &[Stream], address: u64, near: u64) -> Option<u64> {
    let stream = |address| stream_at(streams, address);
    let (mut one, mut other) = (stream(address)?, stream(near)?);
    let place = other.start + (address - one.start);
    while one.start != other.start {
        if one.is_made() || other.is_made() || one.bytes.len() != other.bytes.len() {
            return None;
        }
        if one.read == other.read {
            break;
        }
        // Of one place, counted from where each of the two starts.
        let (from, to) = (stream(one.read.start)?, stream(other.read.start)?);
        let within = |read: &Range<u64>, of: &Stream| read.start - of.start..read.end - of.start;
        if within(&one.read, from) != within(&other.read, to) {
            return None;
        }
        (one, other) = (from, to);
    }
    Some(place)
}

impl Source for Spans<'_> {
    fn member(
        &self,
        structure: At,
        name: &str,
        instance: Option<usize>,
    ) -> Result<Option<At>, EvalError> {
        for at in self.held_by(structure) {
            match self.field(at) {
                Some(field) if field.instance == instance && field.name == name => {
                    return match field.reading {
                        // An array has the elements that were read.
                        Reading::Array => Ok(Some(at)),
                        _ if self.is_open(at) => invalid(format!("`{name}`, which is being read")),
                        Reading::LeftOut(_) => invalid(format!("`{name}`, which was left out")),
                        // It is the structure that it stands for.
                        Reading::Same => match self.field_bytes(at).and_then(same) {
                            Some(same) => Ok(Some(same)),
                            None => unsupported("field that is not one of a run"),
                        },
                        _ => Ok(Some(at)),
                    };
                }
                _ => {}
            }
        }
        Ok(None)
    }

    fn count(&self, array: At) -> usize {
        if let Some((of, bytes)) = self.column(array) {
            return bytes.len() / of.size();
        }
        match &*self.elements(array) {
            Elements::Leaves(_, count) => *count,
            Elements::Listed(elements) => elements.len(),
        }
    }

    fn element(&self, array: At, index: usize) -> Option<At> {
        match &*self.elements(array) {
            Elements::Leaves(first, count) => (index < *count).then(|| first + index as At),
            Elements::Listed(elements) => elements.get(index).copied(),
        }
    }

    fn held(&self, at: At) -> Option<Held> {
        if at == FIRST {
            return Some(Held::Structure(Some(0)));
        }
        Some(match self.field(at)?.reading {
            Reading::Structure => Held::Structure(self.type_of(at)),
            Reading::Opaque => Held::Opaque,
            _ => Held::Value,
        })
    }

    fn value(&self, at: At, _: &What) -> Result<Option<Value>, EvalError> {
        let (Some(field), Some(bytes)) = (self.field(at), self.field_bytes(at)) else {
            return unsupported("field that is not one of a run");
        };
        Ok(match &field.reading {
            Reading::Number(prim) if prim.kind() != Kind::Float || prim.size() == 8 => {
                let Some(word) = prim.read(bytes) else {
                    return unsupported("field that is not one of a run");
                };
                Some(match prim.kind() {
                    Kind::Unsigned => Value::Int(i128::from(word)),
                    Kind::Signed => Value::Int(i128::from(word as i64)),
                    Kind::Float => Value::Float(f64::from_bits(word)),
                })
            }
            Reading::Bits {
                taken,
                width,
                order,
            } => {
                let Ok(word) = bits(bytes, *taken, *width, *order) else {
                    return unsupported("field that is not one of a run");
                };
                Some(match (width, field.names) {
                    (1, None) => Value::Bool(word == 1),
                    _ => Value::Int(i128::from(word)),
                })
            }
            // A float of four bytes is written with fewer digits than one
            // of eight: it is handed out as the field it is.
            _ => None,
        })
    }

    fn whole(&self, at: At) -> Evaluated {
        let (Some(field), Some(bytes)) = (self.field(at), self.field_bytes(at)) else {
            return unsupported("field that is not one of a run");
        };
        match &field.reading {
            Reading::Bytes(cut) => Ok(Value::Bytes(kept(bytes, cut).to_vec())),
            Reading::Text { encoding, cut } => {
                let Some(encoding) = encoding else {
                    return unsupported("text in no encoding, which trame gives as bytes");
                };
                let name = encoding.name();
                let Some(known) = encoding.known() else {
                    return unsupported(format!("text in {name}, which trame gives as bytes"));
                };
                match known.decode(kept(bytes, cut)) {
                    Some(text) => Ok(Value::Str(text)),
                    None => invalid(format!("{name} text")),
                }
            }
            Reading::Number(prim) => match prim.read(bytes) {
                Some(word) if prim.size() == 4 => {
                    Ok(Value::Float(f64::from(f32::from_bits(word as u32))))
                }
                _ => unsupported("field that is not one of a run"),
            },
            Reading::Means(_) => unsupported("piece of a text that has a meaning"),
            _ => unsupported("field that holds others"),
        }
    }

    fn bytes(&self, at: At) -> Option<&[u8]> {
        match &self.field(at)?.reading {
            Reading::Bytes(cut) => Some(kept(self.field_bytes(at)?, cut)),
            _ => None,
        }
    }

    fn found(&self, at: At) -> Option<Found> {
        // What was found is the one field inside it.
        let inside = self.held_by(at).next()?;
        match self.field(inside)?.reading {
            Reading::Found => Found::read(self.field_bytes(inside)?),
            _ => None,
        }
    }

    fn label(&self, _: At) -> Option<Option<&str>> {
        None
    }

    fn spans(&self) -> Option<&Spans<'_>> {
        Some(self)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Library, Type};
    use crate::plan::{Plan, Stream};

    /// A field of bytes that were made says of no bytes that they were
    /// decoded from them, and one of the input neither.
    #[test]
    fn made_bytes_were_decoded_from_none() {
        let lowered = Lowered {
            plan: Plan {
                rules: Vec::new(),
                fields: Vec::new(),
            },
            fields: Vec::new(),
            enums: Vec::new(),
            unread: Vec::new(),
            why_unread: Vec::new(),
            gathered: Default::default(),
        };
        let stream = |start: u64, read| Stream {
            start,
            bytes: b"warp".to_vec(),
            read,
        };
        let span = |start: u64| Span {
            start,
            end: start + 1,
            field: 0,
            inside: 0,
        };
        let parsed = Parsed {
            end: 5,
            spans: [1, 7, 12].map(span).to_vec(),
            streams: vec![stream(6, 6..6), stream(11, 2..4)],
        };
        let known = Arc::new(Known::alone(&Library::alone(Type::default())));
        let spans = Spans::new(&lowered, &parsed, b"abcde", known);
        let from = [1, 2, 3].map(|at| spans.decoded_from(at));
        assert_eq!(from, [None, None, Some(2..4)]);
    }

    #[test]
    fn a_stream_decoded_again_is_the_same_stream() {
        // An input of ten bytes. Each stream: how many bytes it has, and
        // where those it was decoded from start and end.
        let mut streams: Vec<Stream> = Vec::new();
        let mut add = |bytes: usize, read: Range<u64>| {
            let last = streams.last();
            let start = last.map_or(11, |last| last.start + last.bytes.len() as u64 + 1);
            let read = match read.is_empty() {
                true => start..start,
                false => read,
            };
            let bytes = vec![0; bytes];
            streams.push(Stream { start, bytes, read });
            start
        };
        let one = add(4, 2..6);
        let again = add(4, 2..6);
        let beside = add(4, 3..7);
        let shorter = add(3, 2..6);
        let deep = add(2, one + 1..one + 3);
        let deep_again = add(2, again + 1..again + 3);
        let deep_beside = add(2, again + 2..again + 4);
        let deep_longer = add(2, again + 1..again + 4);
        let deep_elsewhere = add(2, beside + 1..beside + 3);
        let (made, made_again) = (add(4, 0..0), add(4, 0..0));
        let in_copy = |address, near| in_copy(&streams, address, near);
        // Every place of a copy, its end included, and either way.
        for at in 0..=4 {
            assert_eq!(in_copy(one + at, again), Some(again + at));
            assert_eq!(in_copy(again + at, one + 4), Some(one + at));
            assert_eq!(in_copy(one + at, one), Some(one + at));
        }
        for at in 0..=2 {
            assert_eq!(in_copy(deep + at, deep_again), Some(deep_again + at));
        }
        // Not of other bytes, nor of another place, nor what decodes to
        // more, nor the input.
        for other in [beside, shorter, deep, deep_again] {
            assert_eq!(in_copy(one, other), None);
            assert_eq!(in_copy(other, one), None);
        }
        for other in [deep_beside, deep_longer, deep_elsewhere] {
            assert_eq!(in_copy(deep, other), None);
        }
        // Bytes that were made are a copy of nothing, whatever they are.
        assert_eq!(in_copy(made, made_again), None);
        assert_eq!(in_copy(made_again, one), None);
        assert_eq!(in_copy(made + 1, made), Some(made + 1));
        assert_eq!(in_copy(3, one), None);
        assert_eq!(in_copy(one, 3), None);
    }
}
