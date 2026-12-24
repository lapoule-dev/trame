//! The walk that gives the values of a file from the fields that an engine
//! found in it.
//!
//! A plan gives the fields and where they are, and the lowering says what
//! each field is ([`Lowered::fields`]): together they give the data. What
//! each kind of field is worth is said in [`crate::json`], which writes it.

use std::collections::HashMap;
use std::fmt;
use std::ops::Range;
use std::sync::Arc;

use super::{Builder, Contents, Item, Opened};
use crate::computed::{
    At, FIRST, Known, Seen, Spans, TooMuch, Uncomputed, Values, brief, deeper, most_work,
    of_the_file,
};
use crate::encoding::Encoding;
use crate::expr::{EvalError, Value};
use crate::found;
use crate::lower::{Cut, Field, Lowered, Reading};
use crate::model::Library;
use crate::plan::{MAX_DEPTH, Parsed, Span};
use crate::prim::{Kind, Order};

/// What a field that is held is counted for besides its value, in bytes: no
/// less than what a structure that holds nothing takes, with its name.
const ENTRY: usize = 16;

/// Fields that are not those of a run of this plan over this input.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Malformed {
    /// The place of the field in the list.
    pub span: usize,
    pub what: &'static str,
}

impl fmt::Display for Malformed {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "field {}: {}", self.span, self.what)
    }
}

impl std::error::Error for Malformed {}

/// A structure or an array being read.
struct Open {
    /// Where it is among the fields, for what is computed.
    at: At,
    /// The place after its last field.
    end: usize,
    array: bool,
    /// The list or the map that it is.
    opened: Opened,
    /// How many members or elements it has so far.
    count: usize,
    /// How many fields were found in it so far.
    found: usize,
    /// Whether what it is was said to what computes its instances.
    entered: Entered,
    /// The members that come after the others, each with its place among
    /// them and where it stands.
    later: Vec<(usize, Range<usize>)>,
    /// When it is itself such a member: its place, and where it starts.
    aside: Option<(usize, usize)>,
}

/// Whether what a structure is was said to what computes its instances.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Entered {
    /// It was not: nothing in it is known to need it.
    No,
    /// It was, and it computes nothing.
    Quiet,
    /// It was, and its instances are worked out when it is closed.
    Computes,
    /// It could not be: nothing of it is known.
    Failed,
}

/// The values of `input`: a map with the fields of the first type. `parsed`
/// is what an engine found in `input` with the plan of `lowered`. What the
/// description computes is not there: see [`with_computed`].
pub fn contents<'a>(
    lowered: &'a Lowered,
    parsed: &'a Parsed,
    input: &'a [u8],
) -> Result<Contents<'a>, Malformed> {
    match walk(lowered, parsed, input, None, None) {
        Ok(contents) => Ok(contents),
        Err(Unwritten::Malformed(malformed)) => Err(malformed),
        Err(Unwritten::TooMuch(_)) => unreachable!("nothing is computed"),
    }
}

/// The values of a file with what its description computes.
#[derive(Clone, Debug, PartialEq)]
pub struct Filled<'a> {
    pub contents: Contents<'a>,
    /// The computed instances that are not in it because they could not be
    /// worked out, in the order in which the structures end.
    pub uncomputed: Vec<Uncomputed>,
}

/// Why the data of a file with what its description computes is not
/// given.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Unwritten {
    Malformed(Malformed),
    TooMuch(TooMuch),
}

/// The values of `input` as [`contents`] gives them, with the computed
/// instances of the first description of `library`, whose lowering `lowered`
/// is and of which `known` is what is known.
pub fn with_computed<'a>(
    (library, known): (&'a Library, &Arc<Known>),
    lowered: &'a Lowered,
    parsed: &'a Parsed,
    input: &'a [u8],
) -> Result<Filled<'a>, Unwritten> {
    let steps = most_work(input.len(), parsed.spans.len());
    let mut computing = Computing::of((library, known), lowered, parsed, input, steps);
    let contents = walk(lowered, parsed, input, Some(&mut computing), None)?;
    match computing.values.gave_up() {
        true => Err(Unwritten::TooMuch(TooMuch { steps })),
        false => Ok(Filled {
            contents,
            uncomputed: computing.uncomputed,
        }),
    }
}

/// The values of `input` as [`contents`] gives them, or [`with_computed`]
/// when what is `computed` is told, for who holds them once the file is
/// gone. What holding them takes, in bytes, and what is computed take `steps`
/// at most, and what they took is no more there: see [`crate::json::found`].
pub(crate) fn within<'a>(
    computed: Option<(&'a Library, &Arc<Known>)>,
    lowered: &'a Lowered,
    parsed: &'a Parsed,
    input: &'a [u8],
    steps: &mut u64,
) -> Result<Contents<'a>, Unwritten> {
    let most = most_work(input.len(), parsed.spans.len()).min(*steps);
    let mut computing = computed.map(|of| Computing {
        size: |item| item.held(),
        ..Computing::of(of, lowered, parsed, input, most)
    });
    let mut room = *steps;
    let contents = walk(lowered, parsed, input, computing.as_mut(), Some(&mut room));
    let left = match &computing {
        Some(computing) if computing.values.gave_up() => None,
        Some(computing) => room.checked_sub(most - computing.values.left()),
        None => Some(room),
    };
    let contents = match (contents, left) {
        (Ok(_), None) => Err(Unwritten::TooMuch(TooMuch { steps: *steps })),
        (contents, _) => contents,
    };
    *steps = match contents {
        Err(Unwritten::TooMuch(_)) => 0,
        _ => left.unwrap_or(0),
    };
    contents
}

/// What works out the computed instances while the data is read.
struct Computing<'a> {
    values: Values<'a, Spans<'a>>,
    uncomputed: Vec<Uncomputed>,
    /// Where those are that are told once for all the structures of a type.
    told: HashMap<String, usize>,
    /// How many steps each value takes, once it is worked out.
    size: fn(Item) -> usize,
}

/// Goes through the fields. When they are given `room`, in bytes, what
/// holding each takes is taken from it; what is computed is counted where it
/// is.
fn walk<'a>(
    lowered: &'a Lowered,
    parsed: &'a Parsed,
    input: &'a [u8],
    mut computing: Option<&mut Computing<'a>>,
    mut room: Option<&mut u64>,
) -> Result<Contents<'a>, Unwritten> {
    let spans = &parsed.spans;
    let whole = room.as_deref().copied().unwrap_or(u64::MAX);
    // A name and a value for each field.
    let mut to = Builder::with_room(1 + 2 * spans.len());
    // The first structure holds every field and is closed last.
    let mut open = vec![Open {
        at: FIRST,
        end: usize::MAX,
        array: false,
        opened: to.map(),
        count: 0,
        found: 0,
        entered: Entered::Computes,
        later: Vec::new(),
        aside: None,
    }];
    // The fields before this one were given with one that holds them.
    let mut next = 0;
    for (index, span) in spans.iter().enumerate() {
        if index < next {
            continue;
        }
        let malformed = |what| Unwritten::Malformed(Malformed { span: index, what });
        close(&mut to, &mut open, index, &mut computing);
        let depth = open.len();
        let Some(field) = lowered.fields.get(span.field as usize) else {
            return Err(malformed("not a field of the plan"));
        };
        let found = match field.reading {
            Reading::Opaque => {
                let item = found_in(lowered, parsed, input, index);
                let item = item.ok_or_else(|| malformed("not what was found of a type"))?;
                let from = match item.names_a_place() {
                    true => way(lowered, spans, &open, field),
                    false => String::new(),
                };
                Some((item, from))
            }
            _ => None,
        };
        let holder = open.last_mut().expect("the first structure is open");
        holder.found += 1;
        // An instance that was left out left a mark, and no data.
        if let Reading::LeftOut(_) = field.reading {
            match span.inside {
                0 => continue,
                _ => return Err(malformed("holds fields and is not a structure")),
            }
        }
        let end = (index + 1).saturating_add(span.inside as usize);
        if end > holder.end.min(spans.len()) {
            return Err(malformed("holds more than what holds it"));
        }
        // In the input, or in the stream the field was found in.
        let Some(bytes) = parsed.bytes(input, span) else {
            return Err(malformed("not bytes of the input"));
        };
        let place = field.instance.filter(|_| !holder.array);
        let aside = place.map(|place| (place, to.here()));
        holder.count += 1;
        if !holder.array {
            to.str(&field.name);
        }
        let start = to.here();
        let holds = matches!(field.reading, Reading::Structure | Reading::Array);
        match found {
            Some((item, from)) => {
                to.found(item, &from);
                next = end;
            }
            None if holds => {}
            None if span.inside != 0 => {
                return Err(malformed("holds fields and is not a structure"));
            }
            None => value_of(&mut to, lowered, field, bytes).map_err(malformed)?,
        }
        // A field may be read many times, and each is held.
        if let Some(room) = &mut room {
            let value = if holds { 0 } else { to.item(start).held() };
            let Some(left) = room.checked_sub((value + ENTRY) as u64) else {
                return Err(Unwritten::TooMuch(TooMuch { steps: whole }));
            };
            **room = left;
        }
        if !holds {
            put_aside(&to, holder, aside);
            continue;
        }
        let array = field.reading == Reading::Array;
        if depth > MAX_DEPTH {
            return Err(malformed("deeper than a run goes"));
        }
        open.push(Open {
            at: index as At + 1,
            end,
            array,
            opened: if array { to.list() } else { to.map() },
            count: 0,
            found: 0,
            entered: Entered::No,
            later: Vec::new(),
            aside,
        });
        if let Some(computing) = &mut computing
            && !array
        {
            computing.enter(lowered, parsed, &mut open);
        }
    }
    close(&mut to, &mut open, usize::MAX, &mut computing);
    Ok(to.finish())
}

/// What was found of the type that the field at this place holds: the one
/// field inside it says it.
fn found_in<'a>(
    lowered: &Lowered,
    parsed: &'a Parsed,
    input: &'a [u8],
    index: usize,
) -> Option<found::Item<'a>> {
    let (of, inside) = (parsed.spans.get(index)?, parsed.spans.get(index + 1)?);
    let field = lowered.fields.get(inside.field as usize)?;
    let found = field.reading == Reading::Found && (of.inside, inside.inside) == (1, 0);
    found::Item::of(parsed.bytes(input, inside).filter(|_| found)?)
}

/// The names that lead to a field that starts now, from the first structure,
/// joined by `/`.
fn way(lowered: &Lowered, spans: &[Span], open: &[Open], field: &Field) -> String {
    let mut names = Vec::new();
    for (holder, one) in open.iter().zip(open.iter().skip(1).map(Some).chain([None])) {
        let field = match one {
            Some(one) => &lowered.fields[spans[one.at as usize - 1].field as usize],
            None => field,
        };
        names.push(match holder.array {
            // The one that starts now is not among those found yet.
            true => (holder.found - usize::from(one.is_some())).to_string(),
            false => field.name.clone(),
        });
    }
    names.join("/")
}

/// Closes what ends before the field at this place.
fn close<'a>(
    to: &mut Builder<'a>,
    open: &mut Vec<Open>,
    index: usize,
    computing: &mut Option<&mut Computing<'a>>,
) {
    while let Some(mut last) = open.pop_if(|last| last.end <= index) {
        if let Some(computing) = computing
            && last.entered == Entered::Computes
        {
            computing.members(to, &mut last);
        }
        to.put_last(last.later);
        to.close(last.opened, last.count);
        if let Some(holder) = open.last_mut() {
            put_aside(to, holder, last.aside);
        }
    }
}

/// Says that a member that was just read comes after the others of what
/// holds it.
fn put_aside(to: &Builder, holder: &mut Open, aside: Option<(usize, usize)>) {
    if let Some((place, start)) = aside {
        holder.later.push((place, start..to.here()));
    }
}

impl<'a> Computing<'a> {
    /// What takes so many steps at most, and for each value what writing it
    /// as JSON takes.
    fn of(
        (library, known): (&'a Library, &Arc<Known>),
        lowered: &'a Lowered,
        parsed: &'a Parsed,
        input: &'a [u8],
        steps: u64,
    ) -> Computing<'a> {
        let spans = Spans::new(lowered, parsed, input, Arc::clone(known));
        Computing {
            values: Values::new(library, Arc::clone(known), spans, &lowered.unread, steps),
            uncomputed: Vec::new(),
            told: HashMap::new(),
            size: |item| item.written(),
        }
    }

    /// Says what the structure that was just opened is, when it may compute
    /// something, and first what holds it.
    fn enter(&mut self, lowered: &Lowered, parsed: &Parsed, open: &mut [Open]) {
        let last = open.len() - 1;
        if self.values.computes_nothing(open[last].at) {
            return;
        }
        // What holds the last that was entered was too.
        let entered = |one: &Open| !one.array && one.entered != Entered::No;
        let from = open.iter().rposition(entered).map_or(0, |at| at + 1);
        for this in from..open.len() {
            if open[this].array {
                continue;
            }
            // The structure around it, past the array it is an element of.
            let (by, index) = match open[this - 1].array {
                true => (this - 2, Some(open[this - 1].found - 1)),
                false => (this - 1, None),
            };
            let field = |one: &Open| {
                let span = &parsed.spans[one.at as usize - 1];
                let field = &lowered.fields[span.field as usize];
                (field.name.as_str(), field.instance)
            };
            let found = match open[by].entered {
                // Or an array in an array, which no description says.
                Entered::Failed | Entered::No => Err(EvalError::TooDeep),
                _ => {
                    let named = field(&open[by + 1]);
                    // What is inside it needs it, whatever it computes.
                    let always = this < last;
                    let at = open[this].at;
                    self.values.enter(at, open[by].at, named, index, always)
                }
            };
            open[this].entered = match found {
                Ok(Some(true)) => Entered::Computes,
                Ok(Some(false)) => Entered::Quiet,
                Ok(None) => Entered::No,
                Err(why) => {
                    if !matches!(open[by].entered, Entered::Failed | Entered::No) {
                        let named = field(&open[by + 1]);
                        for (path, name) in self.values.may_have(open[by].at, named, index) {
                            self.tell(path, name, why.clone());
                        }
                    }
                    Entered::Failed
                }
            };
        }
    }

    /// The computed instances of a structure that is being closed, as its
    /// members that come after the others.
    fn members(&mut self, to: &mut Builder<'a>, last: &mut Open) {
        for &index in self.values.computed_of(last.at).iter() {
            let (mark, start) = (to.mark(), to.here());
            to.str(self.values.name_of(last.at, index));
            let value = self.values.computed_at(last.at, index);
            match value.and_then(|value| self.give(to, &value, 0)) {
                Ok(true) => {
                    last.count += 1;
                    last.later.push((index, start..to.here()));
                }
                Ok(false) => to.back_to(mark),
                Err(why) => {
                    to.back_to(mark);
                    if let Ok(path) = self.values.path_of(last.at, index) {
                        let name = self.values.full_name(last.at, index);
                        self.tell(path, name, why);
                    }
                }
            }
            if self.values.gave_up() {
                return;
            }
        }
    }

    /// Says that an instance that would be at `path` is not there.
    fn tell(&mut self, path: String, name: String, why: EvalError) {
        // Each that is told is held until the end.
        if self.values.wrote(path.len() + name.len()).is_err() {
            return;
        }
        let why = brief(why);
        let known = self.told.get(&name).map(|told| &mut self.uncomputed[*told]);
        if let Some(known) = known.filter(|known| known.why == why) {
            known.others += 1;
            return;
        }
        if !of_the_file(&why) {
            self.told.insert(name.clone(), self.uncomputed.len());
        }
        self.uncomputed.push(Uncomputed {
            path,
            name,
            why,
            others: 0,
        });
    }

    /// Gives a value that was worked out, in so many lists: `false` for what
    /// is nothing.
    fn give(&self, to: &mut Builder<'a>, value: &Value, lists: usize) -> Result<bool, EvalError> {
        let start = to.here();
        match value {
            Value::Int(number) => to.int(*number),
            Value::Float(float) => to.float(*float),
            Value::Bool(bit) => to.bool(*bit),
            Value::Str(text) => to.made_str(text),
            Value::Bytes(bytes) => to.made_bytes(bytes),
            Value::Enum { value: number, .. } => match self.values.label(value) {
                Some(name) => to.named(name, *number),
                None => to.int(*number),
            },
            Value::Array(items) => {
                deeper(lists)?;
                let list = to.list();
                for item in items {
                    self.element(to, item, lists + 1)?;
                }
                to.close(list, items.len());
            }
            Value::Obj(object) => match self.values.seen(*object)? {
                Seen::Nothing => return Ok(false),
                Seen::Kept(value) => return self.give(to, &value, lists),
                Seen::Found(found, place) => to.made_found(found.part(place)),
                Seen::Structure(path) => to.path(&path),
                Seen::Field(at) => {
                    let spans = self.values.source();
                    let read = spans.field(at).zip(spans.field_bytes(at));
                    let given =
                        read.map(|(field, bytes)| value_of(to, spans.lowered(), field, bytes));
                    if !matches!(given, Some(Ok(()))) {
                        let what = "field that is not one of a run";
                        return Err(EvalError::Unsupported(what.into()));
                    }
                }
                Seen::Array(count) => {
                    let list = to.list();
                    for index in 0..count {
                        self.element(to, &self.values.nth(*object, index)?, lists + 1)?;
                    }
                    to.close(list, count);
                }
            },
        }
        self.values.wrote((self.size)(to.item(start)))?;
        Ok(true)
    }

    fn element(&self, to: &mut Builder<'a>, item: &Value, lists: usize) -> Result<(), EvalError> {
        match self.give(to, item, lists)? {
            true => Ok(()),
            false => Err(EvalError::Invalid("value of what was not read".into())),
        }
    }
}

/// A field that holds no other, from its bytes.
fn value_of<'a>(
    to: &mut Builder<'a>,
    lowered: &'a Lowered,
    field: &'a Field,
    bytes: &'a [u8],
) -> Result<(), &'static str> {
    match &field.reading {
        Reading::Number(prim) => {
            let word = prim.read(bytes).ok_or("shorter than its number")?;
            match prim.kind() {
                Kind::Float if prim.size() == 4 => to.single(f32::from_bits(word as u32)),
                Kind::Float => to.float(f64::from_bits(word)),
                Kind::Signed => integer(to, lowered, field, word as i64, false),
                Kind::Unsigned => integer(to, lowered, field, word as i64, true),
            }
        }
        Reading::Bits {
            taken,
            width,
            order,
        } => {
            let bits = bits(bytes, *taken, *width, *order)?;
            match (width, field.names) {
                (1, None) => to.bool(bits == 1),
                _ => integer(to, lowered, field, bits as i64, true),
            }
        }
        Reading::Bytes(cut) => to.bytes(kept(bytes, cut)),
        Reading::Text { encoding, cut } => {
            let (encoding, bytes) = (encoding.as_deref(), kept(bytes, cut));
            let borrowed = std::str::from_utf8(bytes);
            match (encoding.and_then(Encoding::named), borrowed) {
                (Some(Encoding::Utf8), Ok(text)) => to.str(text),
                (Some(Encoding::Ascii), Ok(text)) if text.is_ascii() => to.str(text),
                (known, _) => match known.and_then(|known| known.decode(bytes)) {
                    Some(text) => to.made_str(&text),
                    None => to.undecoded(encoding, bytes),
                },
            }
        }
        Reading::Structure | Reading::Array | Reading::Opaque => return Err("holds fields"),
        Reading::Found => return Err("what was found of no type"),
        Reading::LeftOut(_) => return Err("was left out"),
    }
    Ok(())
}

/// The number that `width` bits of these bytes are, after the `taken` first
/// ones, in this order.
pub(crate) fn bits(bytes: &[u8], taken: u8, width: u8, order: Order) -> Result<u64, &'static str> {
    let (taken, width) = (usize::from(taken), usize::from(width));
    let reach = taken + width;
    if width == 0 || width > 64 || taken > 7 || bytes.len() != reach.div_ceil(8) {
        return Err("not the bytes of its bits");
    }
    // The bytes as one number, the first one highest or lowest, then the
    // bits of the field brought down to the bottom. A field of 64 bits that
    // does not start a byte reaches into a ninth.
    let mut whole = [0; 16];
    whole[..bytes.len()].copy_from_slice(bytes);
    let (word, down) = match order {
        Order::Big => (u128::from_be_bytes(whole), 128 - reach),
        Order::Little => (u128::from_le_bytes(whole), taken),
    };
    Ok((word >> down) as u64 & (u64::MAX >> (64 - width)))
}

/// An integer, with its name when the field gives names to its values and
/// this one has a name. The 64 bits are a number above `2^63` when the
/// field has no sign.
fn integer<'a>(
    to: &mut Builder<'a>,
    lowered: &'a Lowered,
    field: &'a Field,
    value: i64,
    unsigned: bool,
) {
    let names = field.names.and_then(|names| lowered.enums.get(names));
    let name = names.and_then(|names| names.iter().find(|(named, _)| *named == value));
    match (name, unsigned) {
        (Some((_, name)), true) => to.named(name, (value as u64).into()),
        (Some((_, name)), false) => to.named(name, value.into()),
        (None, true) => to.unsigned(value as u64),
        (None, false) => to.signed(value),
    }
}

/// The bytes of a value among those of its field: up to the first
/// terminator, or without the padding at their end when there is none. A
/// terminator of several bytes is looked for at the multiples of its width.
pub(crate) fn kept<'a>(bytes: &'a [u8], cut: &Cut) -> &'a [u8] {
    if let Some(ender) = cut.terminator {
        let width = usize::from(ender.width.max(1));
        let mut units = bytes.chunks_exact(width);
        let ends = |unit: &[u8]| unit.iter().all(|byte| *byte == ender.byte);
        if let Some(at) = units.position(ends) {
            return &bytes[..(at + usize::from(ender.included)) * width];
        }
    }
    let padding = |pad: u8| bytes.iter().rev().take_while(|byte| **byte == pad).count();
    &bytes[..bytes.len() - cut.pad.map_or(0, padding)]
}
