//! The relations of a description over what a run found: what the value of a
//! field has to be, from what is measured in the file
//! ([`crate::model::enrich::Relation`]).
//!
//! No engine asks: who checks a file that was read does, and who writes one
//! again ([`crate::write`]).
//!
//! What is measured is measured in the bytes that the run read, those of the
//! input and those that were decoded. Each byte that a checksum goes over, or
//! that is decoded for one, is a step of [`super::most_work`], so a file that
//! has many checksums over all of it is given up on, and no stream decodes to
//! more than a run may ([`most_decoded`]).

use std::borrow::Cow;
use std::cell::Cell;
use std::ops::Range;

use trame_codec::sums::{self, Sum};

use super::names::{Member, Scope};
use super::streams::{is_only_joined, taken_from};
use super::{
    At, Evaluated, FIRST, Handle, Holding, Leaf, Place, Reads, Source, Spans, Values, When,
    invalid, unsupported,
};
use crate::expr::{EvalError, Expr, MAX_DEPTH, Value};
use crate::hash::Hash;
use crate::lower::Reading;
use crate::model::{Alphabet, Attr, Codec, Own, Quantity, Region, Relation, What};
use crate::plan::most_decoded;

/// A relation on one number, one text or the bytes of one field.
#[derive(Clone, Copy)]
pub(crate) struct Related<'a> {
    pub leaf: Leaf,
    pub relation: &'a Relation,
    attr: &'a Attr,
    at: At,
    /// Where the expressions of the relation stand.
    place: Place,
}

/// What a field that has a relation is worth, or has to be.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Worth {
    Number(i128),
    /// The number that a text says, in the base of the relation.
    Digits(i128),
    Bytes(Vec<u8>),
}

/// What was measured of a file: as long as it is the same, nothing of what
/// says it changed.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Measured {
    Number(i128),
    /// The bytes that a checksum goes over, or that are decoded, once
    /// something asks whether they are the same ([`Values::digested`]).
    Bytes(Option<Hash>),
    /// Why it could not be.
    Not(EvalError),
}

/// What was worked out of a relation: what the field has to be worth, or
/// nothing where the relation is not stated.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Worked {
    pub wanted: Result<Option<Worth>, EvalError>,
    /// What was measured for that, by its place in the relation.
    of: Vec<Option<Measured>>,
}

impl Worked {
    /// Whether nothing of what the relation measures is another than it was.
    /// It is not known to be so where something cannot be measured.
    pub(crate) fn is_still(&self, before: &Worked) -> bool {
        let known =
            |one: &Option<Measured>| !matches!(one, Some(Measured::Not(_) | Measured::Bytes(None)));
        let bytes = |one: &Option<Measured>| matches!(one, Some(Measured::Bytes(_)));
        self == before
            && self.of.iter().all(known)
            && (self.wanted.is_ok() || self.of.iter().any(bytes))
    }
}

/// A field, or a repeated one, that an expression names.
struct Named<'a> {
    at: At,
    held: Holding<'a>,
}

impl Named<'_> {
    fn is_list(&self) -> bool {
        self.held.attr.repeat.is_some() && self.held.index.is_none()
    }
}

impl<'a> Values<'a, Spans<'a>> {
    /// The relations of the fields of the run, in their order.
    pub(crate) fn related(&self, reads: &Reads<'a>) -> Vec<Related<'a>> {
        let spans = self.source();
        let mut all = Vec::new();
        for met in reads {
            let (index, read) = (met.index, &met.read);
            let Some(relation) = read.attr().relation.as_ref() else {
                continue;
            };
            let at = index as At + 1;
            let one = Related {
                leaf: (index, None),
                relation,
                attr: read.attr(),
                at,
                // Once the file is read: where the stream then stands is no
                // place of the field.
                place: Place {
                    within: read.held().by,
                    field: None,
                    // That of the structure that holds a field that has none.
                    index: read.held().index.or(met.holder),
                    added: false,
                    when: When::Unknown,
                },
            };
            match spans.field(at).map(|field| &field.reading) {
                Some(Reading::Column { .. }) => all.extend((0..spans.count(at)).map_while(|nth| {
                    let index = Some(nth);
                    Some(Related {
                        leaf: (one.leaf.0, index),
                        at: spans.element(at, nth)?,
                        place: Place { index, ..one.place },
                        ..one
                    })
                })),
                // Each element of an array has it, and what an instance
                // stands for is read elsewhere.
                Some(Reading::Array | Reading::LeftOut(_) | Reading::Same) | None => {}
                Some(_) => all.push(one),
            }
        }
        all
    }

    /// What a field that has a relation is worth.
    pub(crate) fn is_worth(&self, one: &Related<'a>) -> Result<Worth, EvalError> {
        let spans = self.source();
        let Some(field) = spans.field(one.at) else {
            return unsupported("field that is not one of a run");
        };
        let value = match field.reading {
            Reading::Number(_) | Reading::Bits { .. } => spans.value(one.at, &What::Bytes)?,
            _ => Some(spans.whole(one.at)?),
        };
        match (one.relation.base, value) {
            (None, Some(Value::Int(number))) => Ok(Worth::Number(number)),
            (None, Some(Value::Bool(bit))) => Ok(Worth::Number(i128::from(bit))),
            (None, Some(Value::Bytes(bytes))) => Ok(Worth::Bytes(bytes)),
            (Some(base), Some(Value::Str(text))) => match digits(&text, base) {
                Some(number) => Ok(Worth::Digits(number)),
                None => invalid(format!("{text:?}, which is no number in base {base}")),
            },
            _ => unsupported("a relation on what holds no number, no digits and no bytes"),
        }
    }

    /// The text of a field that says a number in digits.
    pub(crate) fn text_said(&self, one: &Related<'a>) -> Option<String> {
        one.relation.base?;
        match self.source().whole(one.at).ok()? {
            Value::Str(text) => Some(text),
            _ => None,
        }
    }

    /// What it has to be worth.
    pub(crate) fn wanted(&self, one: &Related<'a>) -> Worked {
        let relation = one.relation;
        let mut worked = Worked {
            wanted: Ok(None),
            of: vec![None; relation.of.len()],
        };
        if let Some(cond) = &relation.cond {
            match self.stated_whole(cond, one.place) {
                Ok(Value::Bool(true)) => {}
                not => {
                    worked.wanted = match not {
                        Ok(Value::Bool(false)) => Ok(None),
                        Ok(other) => unsupported(format!("a condition that is {}", other.kind())),
                        Err(error) => Err(error),
                    };
                    return worked;
                }
            }
        }
        let mut known: Vec<Option<Evaluated>> = vec![None; relation.of.len()];
        let asked = Cell::new(None);
        // What the value asks for is measured on its own, from no depth, and
        // the value is worked out again.
        let value = loop {
            let of = |index: i128| {
                let place = usize::try_from(index).ok();
                match place.and_then(|place| Some((place, known.get(place)?))) {
                    Some((_, Some(known))) => known.clone(),
                    Some((place, None)) => {
                        asked.set(Some(place));
                        unsupported("what is not measured yet")
                    }
                    None => unsupported(format!("`_[{index}]`, which nothing measures")),
                }
            };
            let scope = Scope::of_relation(self, one.place, &of);
            let value = self.settle(|| self.whole(self.work_out_in(&relation.value, &scope)?));
            let Some(place) = asked.take() else {
                break value;
            };
            let (value, measured) = self.measure(&relation.of[place], one);
            known[place] = Some(value);
            worked.of[place] = Some(measured);
        };
        worked.wanted = value.and_then(|value| match value {
            Value::Int(number) | Value::Enum { value: number, .. } => match relation.base {
                Some(_) if number < 0 => invalid(format!("{number}, which no digits say")),
                Some(_) => Ok(Some(Worth::Digits(number))),
                None => Ok(Some(Worth::Number(number))),
            },
            Value::Bool(bit) => Ok(Some(Worth::Number(i128::from(bit)))),
            Value::Bytes(bytes) => Ok(Some(Worth::Bytes(bytes))),
            other => unsupported(format!("a relation that gives {}", other.kind())),
        });
        worked
    }

    /// The same, with what says whether the bytes that were measured are
    /// those of another file.
    pub(crate) fn digested(&self, one: &Related<'a>, worked: &Worked) -> Worked {
        let mut worked = worked.clone();
        for (of, measured) in one.relation.of.iter().zip(&mut worked.of) {
            let (region, own) = match of {
                Quantity::Len(region) => (region, None),
                Quantity::Checksum { region, own, .. } => (region, *own),
                Quantity::Count(_) | Quantity::Offset(_) => continue,
            };
            if let Some(Measured::Bytes(digest)) = measured {
                let bytes = self.settle(|| self.without_own(region, one, own));
                *digest = bytes.ok().map(|bytes| Hash::of(&bytes));
            }
        }
        worked
    }

    /// What an expression of a relation that takes nothing measured names.
    fn stated(&self, expr: &'a Expr, at: Place) -> Evaluated {
        let none = |index| unsupported(format!("`_[{index}]`, which nothing measures"));
        let scope = Scope::of_relation(self, at, &none);
        self.settle(|| self.work_out_in(expr, &scope))
    }

    /// The value of one.
    fn stated_whole(&self, expr: &'a Expr, at: Place) -> Evaluated {
        let value = self.stated(expr, at)?;
        self.settle(|| self.whole(value.clone()))
    }

    /// Measures one thing.
    fn measure(&self, of: &'a Quantity, one: &Related<'a>) -> (Evaluated, Measured) {
        match of {
            Quantity::Count(list) => number(self.counts(list, one)),
            Quantity::Offset(field) => number(self.stands(field, one)),
            Quantity::Len(region) => match region.decoded {
                None => {
                    let range = self.region(region, one.place);
                    let long = range.map(|range| i128::from(range.end - range.start));
                    number(long)
                }
                Some(_) => self.over(region, one, None, |bytes| {
                    Ok(Value::Int(bytes.len() as i128))
                }),
            },
            Quantity::Checksum {
                algorithm,
                region,
                own,
            } => self.over(region, one, *own, |bytes| {
                match sums::sum(*algorithm, bytes) {
                    Sum::Number(number) => Ok(Value::Int(number as i128)),
                    Sum::Bytes(bytes) => Ok(Value::Bytes(bytes)),
                    Sum::Unknown => unsupported("checksum: nothing here says how to work it out"),
                }
            }),
        }
    }

    /// How many elements a list has.
    fn counts(&self, list: &'a Expr, one: &Related<'a>) -> Result<i128, EvalError> {
        let list = self.named(list, one.place)?;
        match list.is_list() {
            true => Ok(self.source().elements_of(list.at) as i128),
            false => invalid("the elements of what is no list"),
        }
    }

    /// Where a field stands in its stream.
    fn stands(&self, field: &'a Expr, one: &Related<'a>) -> Result<i128, EvalError> {
        let field = self.named(field, one.place)?;
        let start = self.taken_by(&field)?.start;
        let stream = self.stream_of_field(&field)?.start;
        Ok(i128::from(start) - i128::from(stream))
    }

    /// Something of the bytes of a region, or of those that they decode to.
    fn over(
        &self,
        region: &'a Region,
        one: &Related<'a>,
        own: Option<Own>,
        of: impl Fn(&[u8]) -> Evaluated,
    ) -> (Evaluated, Measured) {
        let bytes = self.without_own(region, one, own).and_then(|bytes| {
            self.spend(bytes.len())?;
            Ok(bytes)
        });
        let bytes = match bytes {
            Ok(bytes) => bytes,
            Err(error) => return (Err(error.clone()), Measured::Not(error)),
        };
        let value = match region.decoded {
            None => of(&bytes),
            Some(codec) => self.decoded(codec, &bytes).and_then(|bytes| of(&bytes)),
        };
        (value, Measured::Bytes(None))
    }

    /// What bytes decode to, all of them.
    fn decoded(&self, codec: Codec, bytes: &[u8]) -> Result<Vec<u8>, EvalError> {
        let codec = match codec {
            Codec::Base64(Alphabet::Standard) => trame_codec::Codec::Base64,
            Codec::Base64(Alphabet::Url) => trame_codec::Codec::Base64Url,
            Codec::Hex => trame_codec::Codec::Hex,
            Codec::Zlib => trame_codec::Codec::Zlib,
            Codec::Gzip => trame_codec::Codec::Gzip,
            Codec::Deflate => trame_codec::Codec::Deflate,
            Codec::Lz4 => trame_codec::Codec::Lz4,
            Codec::Lz4Block => trame_codec::Codec::Lz4Block,
            Codec::Zstd => trame_codec::Codec::Zstd,
            Codec::Snappy => trame_codec::Codec::Snappy,
            Codec::Json | Codec::Yaml => return unsupported("the bytes of a syntax"),
        };
        let input = self.source().range(FIRST).end;
        let most = most_decoded(input as usize).min(self.left());
        let mut decoded = Vec::new();
        match trame_codec::decode(codec, bytes, most as usize, &mut decoded) {
            Ok(used) if used == bytes.len() => {}
            Ok(used) => {
                let more = bytes.len() - used;
                return invalid(format!("{more} bytes after the end of what is decoded"));
            }
            Err(error) => return invalid(format!("bytes that do not decode: {error}")),
        }
        self.spend(decoded.len())?;
        Ok(decoded)
    }

    /// The bytes of a region, where those of the field itself, when it holds
    /// them, are what `own` says.
    fn without_own(
        &self,
        region: &'a Region,
        one: &Related<'a>,
        own: Option<Own>,
    ) -> Result<Cow<'a, [u8]>, EvalError> {
        let spans = self.source();
        let range = self.region(region, one.place)?;
        let Some(bytes) = spans.between(range.start, range.end) else {
            return invalid("a region whose ends are not in one run of bytes");
        };
        let Some(itself) = taken_from(spans, one.at, one.attr) else {
            return Ok(Cow::Borrowed(bytes));
        };
        if itself.start >= range.end || itself.end <= range.start {
            return Ok(Cow::Borrowed(bytes));
        }
        let bits = (spans.field(one.at))
            .is_some_and(|field| matches!(field.reading, Reading::Bits { .. }));
        if itself.start < range.start || itself.end > range.end || bits {
            return unsupported("a region that holds a part of the field itself");
        }
        let itself = (itself.start - range.start) as usize..(itself.end - range.start) as usize;
        let mut bytes = bytes.to_vec();
        match own {
            None => return invalid("a region that holds the field itself"),
            Some(Own::Byte(byte)) => bytes[itself].fill(byte),
            Some(Own::LeftOut) => drop(bytes.drain(itself)),
        }
        Ok(Cow::Owned(bytes))
    }

    /// The addresses of a region.
    fn region(&self, region: &'a Region, at: Place) -> Result<Range<u64>, EvalError> {
        let end = |end: &'a Expr| {
            let stream = match end {
                Expr::Name(name) | Expr::Member(_, name) => name == "_io",
                _ => false,
            };
            match stream {
                false => self.taken_by(&self.named(end, at)?),
                true => self.stream_at(self.stated(end, at)?),
            }
        };
        let (start, end) = (end(&region.first)?.start, end(&region.last)?.end);
        match start <= end {
            true => Ok(start..end),
            false => invalid("a region that ends before it starts"),
        }
    }

    /// The addresses of a stream.
    fn stream_at(&self, stream: Value) -> Result<Range<u64>, EvalError> {
        match stream {
            Value::Obj(stream) => match Handle::of(stream) {
                Handle::Stream(owner) => self.stream_range(self.source(), owner),
                _ => invalid("a stream that is none"),
            },
            _ => invalid("a stream that is none"),
        }
    }

    /// The stream that a field is read from.
    fn stream_of_field(&self, field: &Named<'a>) -> Result<Range<u64>, EvalError> {
        let by = field.held.by;
        let from = Place {
            within: by,
            field: None,
            index: None,
            added: false,
            when: When::Unknown,
        };
        let stream = self.settle(|| match self.elsewhere(field.held) {
            Some(io) => self.work_out(io, from),
            None => self.stream(by),
        });
        self.stream_at(stream?)
    }

    /// The addresses that a field takes in the stream it is read from, with
    /// what says where it ends.
    fn taken_by(&self, field: &Named<'a>) -> Result<Range<u64>, EvalError> {
        let spans = self.source();
        if field.is_list() || is_only_joined(field.held.attr) {
            return Ok(spans.range(field.at));
        }
        let Some(Range { start, .. }) = taken_from(spans, field.at, field.held.attr) else {
            return unsupported("the place of what was decoded from no bytes");
        };
        let end = self.settle(|| self.past(spans, field.at, field.held))?;
        Ok(start..end.at)
    }

    /// The field that an expression names, by its name, by that of what
    /// holds it, or by its place in a list: [`crate::model::check`] refuses
    /// any other way.
    fn named(&self, expr: &'a Expr, at: Place) -> Result<Named<'a>, EvalError> {
        // The elements that are picked on the way to it, the last one first.
        let (mut picked, mut inner) = (Vec::new(), expr);
        let mut field = loop {
            if picked.len() > MAX_DEPTH {
                return unsupported("an element of too many others");
            }
            match inner {
                Expr::Name(name) => break self.member_named(at.within, name)?,
                Expr::Member(of, name) => {
                    let of = match self.stated(of, at)? {
                        Value::Obj(of) => Handle::of(of),
                        _ => Handle::Nothing,
                    };
                    let Handle::Structure(of) = of else {
                        return invalid(format!("`{name}` of what is no structure"));
                    };
                    break self.member_named(of, name)?;
                }
                Expr::Index(list, index) => {
                    picked.push(index);
                    inner = list;
                }
                _ => return unsupported("a field that is named in another way"),
            }
        };
        for index in picked.into_iter().rev() {
            let index = self.stated_whole(index, at)?;
            let (Value::Int(index), true) = (index, field.is_list()) else {
                return invalid("an element of what is no list");
            };
            let nth = usize::try_from(index).ok();
            let element = nth.and_then(|nth| self.source().element(field.at, nth));
            let Some(element) = element else {
                let len = self.source().count(field.at);
                return Err(EvalError::IndexOutOfRange { index, len });
            };
            field = Named {
                at: element,
                held: Holding {
                    index: nth,
                    ..field.held
                },
            };
        }
        Ok(field)
    }

    fn member_named(&self, of: At, name: &str) -> Result<Named<'a>, EvalError> {
        let ty = self.structure(of).ty;
        let place = match self.table(ty).get(name) {
            Some(Member::Field(place)) => place,
            Some(_) => return unsupported(format!("`{name}`, which takes no bytes")),
            None => return unsupported(format!("name that the description does not say: {name}")),
        };
        let Some(attr) = self.attr_at(ty, place) else {
            return unsupported(format!("`{name}`, which takes no bytes"));
        };
        let instance = place.checked_sub(self.ty(ty).seq.len());
        match self.source().member(of, name, instance)? {
            Some(at) => Ok(Named {
                at,
                held: Holding {
                    by: of,
                    attr,
                    place,
                    index: None,
                },
            }),
            None => invalid(format!("`{name}`, which was not read")),
        }
    }
}

impl From<Result<i128, EvalError>> for Measured {
    fn from(number: Result<i128, EvalError>) -> Measured {
        number.map_or_else(Measured::Not, Measured::Number)
    }
}

/// A number that was measured.
fn number(number: Result<i128, EvalError>) -> (Evaluated, Measured) {
    (number.clone().map(Value::Int), number.into())
}

/// The number that a text says in digits, which archives put spaces and
/// zeros around.
fn digits(text: &str, base: u32) -> Option<i128> {
    i128::from_str_radix(text.trim_matches(['\0', ' ']), base).ok()
}
