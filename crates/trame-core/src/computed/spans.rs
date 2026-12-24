//! The fields that an engine found, as what values are worked out from.

use std::cell::RefCell;
use std::ops::Range;
use std::rc::Rc;
use std::sync::Arc;

use super::places::Places;
use super::{At, Evaluated, FIRST, Held, Known, Source, invalid, unsupported};
use crate::encoding::Encoding;
use crate::expr::{EvalError, Value};
use crate::json::{bits, kept};
use crate::lower::{Field, Lowered, Reading};
use crate::model::What;
use crate::plan::{Parsed, Span};
use crate::prim::Kind;

/// What an engine found in an input with the plan of a lowering.
///
/// The place of a field is one more than its place in the list of the
/// fields: the first structure is no field and holds them all.
pub struct Spans<'r> {
    lowered: &'r Lowered,
    parsed: &'r Parsed,
    input: &'r [u8],
    known: Arc<Known>,
    /// The elements of the arrays that were asked for some.
    elements: RefCell<Places<At, Rc<Elements>>>,
}

enum Elements {
    /// So many, none of which holds a field: they follow one another.
    Leaves(usize),
    Listed(Vec<At>),
}

impl<'r> Spans<'r> {
    pub fn new(
        lowered: &'r Lowered,
        parsed: &'r Parsed,
        input: &'r [u8],
        known: Arc<Known>,
    ) -> Spans<'r> {
        Spans {
            lowered,
            parsed,
            input,
            known,
            elements: RefCell::default(),
        }
    }

    /// The field at a place, which is not the first structure.
    fn span(&self, at: At) -> Option<&'r Span> {
        self.parsed.spans.get((at as usize).checked_sub(1)?)
    }

    /// What the field at a place is.
    pub(crate) fn field(&self, at: At) -> Option<&'r Field> {
        self.lowered.fields.get(self.span(at)?.field as usize)
    }

    /// The bytes of the field at a place.
    pub(crate) fn field_bytes(&self, at: At) -> Option<&'r [u8]> {
        self.parsed.bytes(self.input, self.span(at)?)
    }

    pub(crate) fn lowered(&self) -> &'r Lowered {
        self.lowered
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
        crate::plan::bytes_at(self.input, &self.parsed.streams, start, end)
    }

    /// The addresses of the bytes that those of a field were decoded from:
    /// nothing for bytes that were made, which were decoded from none.
    pub(super) fn decoded_from(&self, at: At) -> Option<Range<u64>> {
        let start = self.range(at).start;
        let mut streams = self.parsed.streams.iter().rev();
        let found = streams.find(|stream| stream.start <= start)?;
        (!found.is_made()).then(|| found.read.clone())
    }

    /// The fields that a structure or an array holds itself.
    fn held_by(&self, at: At) -> impl Iterator<Item = At> {
        let spans = &self.parsed.spans;
        let mut next = at as usize;
        let end = match self.span(at) {
            Some(span) => next.saturating_add(span.inside as usize),
            None => spans.len(),
        };
        std::iter::from_fn(move || {
            let index = Some(next).filter(|index| *index < end)?;
            next = index + 1 + spans.get(index)?.inside as usize;
            Some(index as At + 1)
        })
    }

    fn elements(&self, array: At) -> Rc<Elements> {
        if let Some(known) = self.elements.borrow().get(&array) {
            return Rc::clone(known);
        }
        let inside = self.span(array).map_or(0, |span| span.inside as usize);
        let count = self.held_by(array).count();
        let found = Rc::new(match count == inside {
            true => Elements::Leaves(count),
            false => Elements::Listed(self.held_by(array).collect()),
        });
        self.elements.borrow_mut().insert(array, Rc::clone(&found));
        found
    }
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
                        Reading::LeftOut(_) => invalid(format!("`{name}`, which was left out")),
                        _ => Ok(Some(at)),
                    };
                }
                _ => {}
            }
        }
        Ok(None)
    }

    fn count(&self, array: At) -> usize {
        match &*self.elements(array) {
            Elements::Leaves(count) => *count,
            Elements::Listed(elements) => elements.len(),
        }
    }

    fn element(&self, array: At, index: usize) -> Option<At> {
        match &*self.elements(array) {
            Elements::Leaves(count) => (index < *count).then(|| array + 1 + index as At),
            Elements::Listed(elements) => elements.get(index).copied(),
        }
    }

    fn held(&self, at: At) -> Option<Held> {
        if at == FIRST {
            return Some(Held::Structure(Some(0)));
        }
        Some(match self.field(at)?.reading {
            Reading::Structure => {
                let first = self.held_by(at).next();
                let holder = |at| self.known.holder(self.span(at)?.field as usize);
                Held::Structure(first.and_then(holder))
            }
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
                let Some(name) = encoding else {
                    return unsupported("text in no encoding, which trame gives as bytes");
                };
                let Some(known) = Encoding::named(name) else {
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
            _ => unsupported("field that holds others"),
        }
    }

    fn bytes(&self, at: At) -> Option<&[u8]> {
        match &self.field(at)?.reading {
            Reading::Bytes(cut) => Some(kept(self.field_bytes(at)?, cut)),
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
}
