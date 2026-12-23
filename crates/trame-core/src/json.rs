//! What a file holds, as JSON.
//!
//! A plan gives the fields found in a file and where they are, and the
//! lowering says what each field is ([`Lowered::fields`]). Together they
//! give the data, which [`json`] writes. Nothing is run here: the fields
//! are those an engine found, so two engines that find the same fields
//! print the same data.
//!
//! - A structure is an object, with a member for each field read. A field
//!   that was not read, under a condition that did not hold, is not there.
//! - A repeated field is an array.
//! - An integer is a number, written in full whatever its size. A float is
//!   a number too; one that is not finite is the string `NaN`, `Infinity`
//!   or `-Infinity`.
//! - A field of one bit is `true` or `false`, as in Kaitai.
//! - An integer whose value has a name in an enum is an object with that
//!   `name` and its `value`. A value with no name stays a number.
//! - Bytes are a string of hexadecimal digits, two for each byte.
//! - Text is a string, decoded as its encoding says, for the encodings that
//!   [`crate::encoding`] knows. Text in another encoding, in none, or that
//!   is not text in its own is an object with its `encoding`, named as the
//!   description names it, and its `bytes` in hexadecimal: nothing is
//!   guessed and nothing is lost.
//!
//! What follows a syntax is written with the same rules, and what has a
//! name there is what shows ([`crate::lower`] says which fields those are).
//! A run of a class of bytes is text, in the encoding of its type or in
//! UTF-8. A choice is an object with one member, the alternative that was
//! read, under its id; an alternative without an id is what its choice
//! read. As many of a field as read are an array. A field in which
//! nothing has a name is the text it read, with what stands between its
//! parts: a key of JSON with its quotes, a number with its sign. Pieces
//! without a name are not there, and what they hold that has a name is a
//! member of the structure around them: a name may come several times in
//! one object, in the order of the file. Nothing read ahead is there.
//!
//! A type that the description names and does not define is what the
//! function that read it found ([`crate::found`]), written with the same
//! rules: a structure with its members, a list, text, bytes, a number with
//! its name or without, `null` where the function says that nothing is
//! there. The way to a structure that the function gives is one from what
//! it found: it is written as one from the first structure of the file.
//!
//! An instance read at a position is a member of the structure that has it,
//! after the fields of its sequence, in the order instances are declared,
//! wherever it was read. The list of fields is the tree of the structure:
//! nothing asks that the bytes of a field be among those of what holds it.
//! An instance that a plan does not read ([`Lowered::unread`]) is not there,
//! and neither is one that was left out of this file, whose field says so
//! and covers no byte ([`Lowered::left_out`]).
//!
//! # What a description computes
//!
//! [`with_computed`] writes the computed instances too (`value`), which no
//! engine finds: they are worked out from the fields ([`crate::computed`]).
//! Each is a member of the structure that has it, among its other
//! instances, in the order they are declared.
//!
//! - A value is written as a field that reads it is. One that is a field,
//!   or an element of one, is written as that field is: a float of four
//!   bytes has the digits of four bytes. Any other float is one of eight.
//! - A list that is written out in the description is bytes when all of it
//!   is numbers that a byte holds, as Kaitai says, and an array otherwise.
//! - A structure is not written again: it is an object with its `path`,
//!   the names that lead to it from the first structure, joined by `/`, an
//!   element of an array by its number from 0. That of the first structure
//!   is empty.
//! - One whose `if` does not hold is not there, nor is one that is a field
//!   that was not read. One that cannot be worked out is not there either,
//!   and [`Written::uncomputed`] says so and why.

use std::collections::HashMap;
use std::fmt::{self, Write};
use std::sync::Arc;

use crate::computed::{
    At, FIRST, Known, Seen, Spans, TooMuch, Uncomputed, Values, brief, deeper, most_work,
    of_the_file,
};
use crate::encoding::Encoding;
use crate::expr::{EvalError, Value};
use crate::found::build::Builder;
use crate::found::{Found, Item, Kind as Holds, Out};
use crate::lower::{Cut, Field, Lowered, Reading};
use crate::model::Library;
use crate::plan::{MAX_DEPTH, Parsed, Span};
use crate::prim::{Kind, Order};

/// What a field that is written is counted for besides its value, in bytes:
/// no less than what a structure that holds nothing takes, with its name.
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

/// A structure or an array being written.
struct Open<O> {
    /// Where it is among the fields, for what is computed.
    at: At,
    /// The place after its last field.
    end: usize,
    array: bool,
    empty: bool,
    /// How many fields were found in it so far.
    found: usize,
    /// Whether what it is was said to what computes its instances.
    entered: Entered,
    /// The members that are written after the others, each with its place
    /// among them and its name.
    later: Vec<(usize, String, O)>,
    /// When it is itself such a member: its place, its name, and what was
    /// written before it.
    aside: Option<(usize, String, O)>,
}

/// Whether what a structure is was said to what computes its instances.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Entered {
    /// It was not: nothing in it is known to need it.
    No,
    /// It was, and it computes nothing.
    Quiet,
    /// It was, and its instances are written when it is closed.
    Computes,
    /// It could not be: nothing of it is known.
    Failed,
}

/// The data of `input` as JSON, on one line: an object with the fields of
/// the first type. `parsed` is what an engine found in `input` with the
/// plan of `lowered`. What the description computes is not there: see
/// [`with_computed`].
pub fn json(lowered: &Lowered, parsed: &Parsed, input: &[u8]) -> Result<String, Malformed> {
    match write(lowered, parsed, input, None, &mut u64::MAX.clone()) {
        Ok(json) => Ok(json),
        Err(Unwritten::Malformed(malformed)) => Err(malformed),
        Err(Unwritten::TooMuch(_)) => unreachable!("nothing is computed"),
    }
}

/// The data of a file with what its description computes.
#[derive(Clone, Debug, PartialEq)]
pub struct Written {
    pub json: String,
    /// The computed instances that are not in it because they could not be
    /// worked out, in the order in which the structures end.
    pub uncomputed: Vec<Uncomputed>,
}

/// Why the data of a file with what its description computes is not
/// written.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Unwritten {
    Malformed(Malformed),
    TooMuch(TooMuch),
}

/// The data of `input` as [`json`] gives it, with the computed instances of
/// the first description of `library`, whose lowering `lowered` is and of
/// which `known` is what is known.
pub fn with_computed(
    (library, known): (&Library, &Arc<Known>),
    lowered: &Lowered,
    parsed: &Parsed,
    input: &[u8],
) -> Result<Written, Unwritten> {
    let steps = most_work(input.len(), parsed.spans.len());
    let mut computing = Computing::of((library, known), lowered, parsed, input, steps);
    let room = &mut u64::MAX.clone();
    let json = write(lowered, parsed, input, Some(&mut computing), room)?;
    match computing.values.gave_up() {
        true => Err(Unwritten::TooMuch(TooMuch { steps })),
        false => Ok(Written {
            json,
            uncomputed: computing.uncomputed,
        }),
    }
}

/// The same data as a value, for what reads a type of another description
/// with this one: written as JSON it is what [`json`] gives, or
/// [`with_computed`] when it is told what is `computed`.
///
/// What is computed, and the bytes of the value, take `steps` at most, of
/// those that [`most_work`] counts, and what they took is no more there: a
/// file may say much more than it holds, and this value is held.
pub fn found(
    computed: Option<(&Library, &Arc<Known>)>,
    lowered: &Lowered,
    parsed: &Parsed,
    input: &[u8],
    steps: &mut u64,
) -> Result<Found, Unwritten> {
    let most = most_work(input.len(), parsed.spans.len()).min(*steps);
    let mut computing = computed.map(|of| Computing::of(of, lowered, parsed, input, most));
    let mut room = *steps;
    let written = write::<Builder>(lowered, parsed, input, computing.as_mut(), &mut room);
    let left = match &computing {
        Some(computing) if computing.values.gave_up() => None,
        Some(computing) => room.checked_sub(most - computing.values.left()),
        None => Some(room),
    };
    let written = match (written, left) {
        (Ok(_), None) => Err(Unwritten::TooMuch(TooMuch { steps: *steps })),
        (written, _) => written.map(Builder::finish),
    };
    *steps = match written {
        Err(Unwritten::TooMuch(_)) => 0,
        _ => left.unwrap_or(0),
    };
    written
}

/// What works out the computed instances while the data is written.
struct Computing<'a> {
    values: Values<'a, Spans<'a>>,
    uncomputed: Vec<Uncomputed>,
    /// Where those are that are told once for all the structures of a type.
    told: HashMap<String, usize>,
}

/// Writes the data. What the fields take is taken from the `room` there is,
/// in bytes; what is computed is counted where it is.
fn write<O: Out>(
    lowered: &Lowered,
    parsed: &Parsed,
    input: &[u8],
    mut computing: Option<&mut Computing>,
    room: &mut u64,
) -> Result<O, Unwritten> {
    let spans = &parsed.spans;
    let whole = *room;
    let mut out = O::default();
    out.open(false);
    // The first structure holds every field and is closed last.
    let mut open = vec![Open {
        at: FIRST,
        end: usize::MAX,
        array: false,
        empty: true,
        found: 0,
        entered: Entered::Computes,
        later: Vec::new(),
        aside: None,
    }];
    for (index, span) in spans.iter().enumerate() {
        let malformed = |what| Unwritten::Malformed(Malformed { span: index, what });
        close(&mut out, &mut open, index, &mut computing);
        let depth = open.len();
        let Some(field) = lowered.fields.get(span.field as usize) else {
            return Err(malformed("not a field of the plan"));
        };
        // It was written with the field that holds it.
        if field.reading == Reading::Found && opaque(lowered, spans, index) {
            continue;
        }
        let item = match field.reading {
            Reading::Opaque => {
                let item = item_in(lowered, parsed, input, index);
                Some(item.ok_or_else(|| malformed("not what was found of a type"))?)
            }
            _ => None,
        };
        let from = match item {
            Some(item) if item.names_a_place() => way(lowered, spans, &open, field),
            _ => String::new(),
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
        let mut aside = None;
        if let (Some(place), false) = (field.instance, holder.array) {
            aside = Some((place, field.name.clone(), std::mem::take(&mut out)));
        } else {
            if !holder.empty {
                out.another();
            }
            holder.empty = false;
            if !holder.array {
                out.key(&field.name);
            }
        }
        let before = out.len();
        let array = match field.reading {
            Reading::Structure => false,
            Reading::Array => true,
            Reading::Opaque => {
                if let Some(item) = item {
                    out.found(item, &from);
                }
                false
            }
            _ if span.inside != 0 => return Err(malformed("holds fields and is not a structure")),
            _ => {
                value_of(&mut out, lowered, field, bytes).map_err(malformed)?;
                false
            }
        };
        // A field may be read many times, and each is written.
        let taken = (out.len() - before + ENTRY) as u64;
        let Some(left) = room.checked_sub(taken) else {
            return Err(Unwritten::TooMuch(TooMuch { steps: whole }));
        };
        *room = left;
        if !matches!(field.reading, Reading::Structure | Reading::Array) {
            put_aside(&mut out, holder, aside);
            continue;
        }
        if depth > MAX_DEPTH {
            return Err(malformed("deeper than a run goes"));
        }
        out.open(array);
        open.push(Open {
            at: index as At + 1,
            end,
            array,
            empty: true,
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
    close(&mut out, &mut open, usize::MAX, &mut computing);
    Ok(out)
}

/// Whether the field at this place is what was found of a type, inside the
/// field of that type.
fn opaque(lowered: &Lowered, spans: &[Span], index: usize) -> bool {
    let holder = index.checked_sub(1).map(|before| &spans[before]);
    holder.is_some_and(|holder| {
        let field = lowered.fields.get(holder.field as usize);
        let opaque = field.is_some_and(|field| field.reading == Reading::Opaque);
        opaque && holder.inside == 1 && spans[index].inside == 0
    })
}

/// What was found of the type that the field at this place holds.
fn item_in<'p>(
    lowered: &Lowered,
    parsed: &'p Parsed,
    input: &'p [u8],
    index: usize,
) -> Option<Item<'p>> {
    let inside = parsed.spans.get(index + 1)?;
    let field = lowered.fields.get(inside.field as usize)?;
    let found = field.reading == Reading::Found && opaque(lowered, &parsed.spans, index + 1);
    Item::of(parsed.bytes(input, inside).filter(|_| found)?)
}

/// The names that lead to a field that starts now, from the first structure,
/// joined by `/`.
fn way<O>(lowered: &Lowered, spans: &[Span], open: &[Open<O>], field: &Field) -> String {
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
fn close<O: Out>(
    out: &mut O,
    open: &mut Vec<Open<O>>,
    index: usize,
    computing: &mut Option<&mut Computing>,
) {
    while let Some(mut last) = open.pop_if(|last| last.end <= index) {
        if let Some(computing) = computing
            && last.entered == Entered::Computes
        {
            computing.members(&mut last);
        }
        last.later.sort_by_key(|(place, ..)| *place);
        for (_, name, value) in last.later {
            if !last.empty {
                out.another();
            }
            last.empty = false;
            out.key(&name);
            out.apart(value);
        }
        out.close(last.array);
        if let Some(holder) = open.last_mut() {
            put_aside(out, holder, last.aside);
        }
    }
}

/// Keeps a member that was just written for the end of what holds it, and
/// goes back to what was written before it.
fn put_aside<O>(out: &mut O, holder: &mut Open<O>, aside: Option<(usize, String, O)>) {
    if let Some((place, name, before)) = aside {
        let value = std::mem::replace(out, before);
        holder.later.push((place, name, value));
    }
}

impl<'a> Computing<'a> {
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
        }
    }
}

impl Computing<'_> {
    /// Says what the structure that was just opened is, when it may compute
    /// something, and first what holds it.
    fn enter<O>(&mut self, lowered: &Lowered, parsed: &Parsed, open: &mut [Open<O>]) {
        let last = open.len() - 1;
        if self.values.computes_nothing(open[last].at) {
            return;
        }
        // What holds the last that was entered was too.
        let entered = |one: &Open<O>| !one.array && one.entered != Entered::No;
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
            let field = |one: &Open<O>| {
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
    /// members that are written after the others.
    fn members<O: Out>(&mut self, last: &mut Open<O>) {
        for &index in self.values.computed_of(last.at).iter() {
            let mut out = O::default();
            let value = self.values.computed_at(last.at, index);
            let written = value.and_then(|value| self.write(&mut out, &value, 0));
            match written {
                Ok(true) => {
                    let name = self.values.name_of(last.at, index).into();
                    last.later.push((index, name, out));
                }
                Ok(false) => {}
                Err(why) => {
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

    /// Writes a value that was worked out, in so many lists: `false` for what
    /// is nothing.
    fn write<O: Out>(&self, out: &mut O, value: &Value, lists: usize) -> Result<bool, EvalError> {
        let before = out.len();
        match value {
            Value::Int(number) => out.number(*number, None),
            Value::Float(float) => out.leaf(Holds::Float(*float)),
            Value::Bool(bit) => out.leaf(Holds::Bool(*bit)),
            Value::Str(text) => out.leaf(Holds::Text(text)),
            Value::Bytes(bytes) => out.leaf(Holds::Bytes(bytes)),
            Value::Enum { value: number, .. } => out.number(*number, self.values.label(value)),
            Value::Array(items) => {
                deeper(lists)?;
                out.open(true);
                for (index, item) in items.iter().enumerate() {
                    self.element(out, index, item, lists + 1)?;
                }
                out.close(true);
            }
            Value::Obj(object) => match self.values.seen(*object)? {
                Seen::Nothing => return Ok(false),
                Seen::Kept(value) => return self.write(out, &value, lists),
                Seen::Found(found, place) => out.found(found.part(place), ""),
                Seen::Structure(path) => out.leaf(Holds::Path(&path)),
                Seen::Field(at) => {
                    let spans = self.values.source();
                    let read = spans.field(at).zip(spans.field_bytes(at));
                    let written =
                        read.map(|(field, bytes)| value_of(out, spans.lowered(), field, bytes));
                    if !matches!(written, Some(Ok(()))) {
                        let what = "field that is not one of a run";
                        return Err(EvalError::Unsupported(what.into()));
                    }
                }
                Seen::Array(count) => {
                    out.open(true);
                    for index in 0..count {
                        self.element(out, index, &self.values.nth(*object, index)?, lists + 1)?;
                    }
                    out.close(true);
                }
            },
        }
        self.values.wrote(out.len().saturating_sub(before))?;
        Ok(true)
    }

    fn element<O: Out>(
        &self,
        out: &mut O,
        index: usize,
        item: &Value,
        lists: usize,
    ) -> Result<(), EvalError> {
        if index > 0 {
            out.another();
        }
        match self.write(out, item, lists)? {
            true => Ok(()),
            false => Err(EvalError::Invalid("value of what was not read".into())),
        }
    }
}

/// A field that holds no other, from its bytes.
fn value_of(
    out: &mut impl Out,
    lowered: &Lowered,
    field: &Field,
    bytes: &[u8],
) -> Result<(), &'static str> {
    match &field.reading {
        Reading::Number(prim) => {
            let word = prim.read(bytes).ok_or("shorter than its number")?;
            match prim.kind() {
                Kind::Float if prim.size() == 4 => {
                    out.leaf(Holds::Single(f32::from_bits(word as u32)));
                }
                Kind::Float => out.leaf(Holds::Float(f64::from_bits(word))),
                Kind::Signed => integer(out, lowered, field, word as i64, false),
                Kind::Unsigned => integer(out, lowered, field, word as i64, true),
            }
        }
        Reading::Bits {
            taken,
            width,
            order,
        } => {
            let bits = bits(bytes, *taken, *width, *order)?;
            match (width, field.names) {
                (1, None) => out.leaf(Holds::Bool(bits == 1)),
                _ => integer(out, lowered, field, bits as i64, true),
            }
        }
        Reading::Bytes(cut) => out.leaf(Holds::Bytes(kept(bytes, cut))),
        Reading::Text { encoding, cut } => {
            let bytes = kept(bytes, cut);
            let known = encoding.as_deref().and_then(Encoding::named);
            match known.and_then(|known| known.decode(bytes)) {
                Some(text) => out.leaf(Holds::Text(&text)),
                None => {
                    let encoding = encoding.as_deref();
                    out.leaf(Holds::Undecoded { encoding, bytes });
                }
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
fn integer(out: &mut impl Out, lowered: &Lowered, field: &Field, value: i64, unsigned: bool) {
    let names = field.names.and_then(|names| lowered.enums.get(names));
    let name = names.and_then(|names| names.iter().find(|(named, _)| *named == value));
    let name = name.map(|(_, name)| name.as_str());
    match unsigned {
        true => out.number(value as u64, name),
        false => out.number(value, name),
    }
}

/// A number, with its name when it has one.
pub(crate) fn named(out: &mut String, number: &dyn fmt::Display, name: Option<&str>) {
    match name {
        Some(name) => {
            out.push_str("{\"name\":");
            string(out, name);
            let _ = write!(out, ",\"value\":{number}}}");
        }
        None => _ = write!(out, "{number}"),
    }
}

/// A float whose digits these are, those that give it back and no more,
/// when it is finite.
pub(crate) fn finite_or_not(out: &mut String, value: f64, digits: &str) {
    if value.is_finite() {
        out.push_str(digits);
    } else if value.is_nan() {
        out.push_str("\"NaN\"");
    } else if value == f64::INFINITY {
        out.push_str("\"Infinity\"");
    } else {
        out.push_str("\"-Infinity\"");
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

pub(crate) fn hex(out: &mut String, bytes: &[u8]) {
    out.push('"');
    for byte in bytes {
        let _ = write!(out, "{byte:02x}");
    }
    out.push('"');
}

/// A string of JSON: quotes, backslashes and control characters escaped.
pub(crate) fn string(out: &mut String, text: &str) {
    out.push('"');
    for c in text.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if u32::from(c) < 0x20 => {
                let _ = write!(out, "\\u{:04x}", u32::from(c));
            }
            c => out.push(c),
        }
    }
    out.push('"');
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lower::Ender;
    use crate::plan::{Plan, Span};
    use crate::prim::Prim;

    type Described<'a> = (&'a str, Reading, Option<usize>);

    fn lowered(fields: &[Described], enums: &[&[(i64, &str)]]) -> Lowered {
        let named = |names: &&[(i64, &str)]| {
            let named = |(value, name): &(i64, &str)| (*value, name.to_string());
            names.iter().map(named).collect()
        };
        Lowered {
            plan: Plan {
                rules: Vec::new(),
                fields: fields.iter().map(|(name, ..)| name.to_string()).collect(),
            },
            fields: fields
                .iter()
                .map(|(name, reading, names)| Field {
                    name: name.to_string(),
                    reading: reading.clone(),
                    names: *names,
                    instance: None,
                })
                .collect(),
            enums: enums.iter().map(named).collect(),
            unread: Vec::new(),
            why_unread: Vec::new(),
        }
    }

    /// The JSON of spans given as `(field, start, end, inside)`.
    fn written(
        lowered: &Lowered,
        spans: &[(u32, u64, u64, u32)],
        input: &[u8],
    ) -> Result<String, Malformed> {
        let span = |&(field, start, end, inside): &(u32, u64, u64, u32)| Span {
            start,
            end,
            field,
            inside,
        };
        let parsed = Parsed {
            end: input.len(),
            spans: spans.iter().map(span).collect(),
            streams: Vec::new(),
        };
        json(lowered, &parsed, input)
    }

    /// The JSON of one field over all of these bytes.
    fn one(reading: Reading, input: &[u8]) -> String {
        let lowered = lowered(&[("x", reading, None)], &[]);
        let json = written(&lowered, &[(0, 0, input.len() as u64, 0)], input).unwrap();
        let value = json
            .strip_prefix("{\"x\":")
            .and_then(|rest| rest.strip_suffix('}'));
        value.unwrap_or_else(|| panic!("{json}")).to_string()
    }

    const WHOLE: Cut = Cut {
        pad: None,
        terminator: None,
    };

    #[test]
    fn structures_are_objects_and_repeated_fields_arrays() {
        let byte = || Reading::Number(Prim::U8);
        let lowered = lowered(
            &[
                ("head", Reading::Structure, None),
                ("n", byte(), None),
                ("items", Reading::Array, None),
                ("items", byte(), None),
                ("items", Reading::Structure, None),
            ],
            &[],
        );
        assert_eq!(written(&lowered, &[], b""), Ok("{}".into()));
        let spans = [
            (0, 0, 1, 1),
            (1, 0, 1, 0),
            (2, 1, 4, 4),
            (3, 1, 2, 0),
            (4, 2, 3, 1),
            (1, 2, 3, 0),
            (3, 3, 4, 0),
            (1, 4, 5, 0),
        ];
        // The elements of an array have no name; what follows the array
        // is in the structure the array is in.
        let expected = r#"{"head":{"n":1},"items":[2,{"n":3},4],"n":5}"#;
        assert_eq!(
            written(&lowered, &spans, &[1, 2, 3, 4, 5]).unwrap(),
            expected
        );
        // Empty fields at one place: where each is does not say what holds
        // it, the count does.
        let spans = [
            (0, 0, 0, 2),
            (2, 0, 0, 0),
            (0, 0, 0, 0),
            (2, 0, 0, 1),
            (0, 0, 0, 0),
        ];
        let expected = r#"{"head":{"items":[],"head":{}},"items":[{}]}"#;
        assert_eq!(written(&lowered, &spans, b"").unwrap(), expected);
        let spans = [
            (0, 0, 0, 1),
            (2, 0, 0, 0),
            (0, 0, 0, 0),
            (2, 0, 0, 0),
            (0, 0, 0, 0),
        ];
        let expected = r#"{"head":{"items":[]},"head":{},"items":[],"head":{}}"#;
        assert_eq!(written(&lowered, &spans, b"").unwrap(), expected);
    }

    #[test]
    fn an_instance_is_written_after_the_fields_wherever_it_was_read() {
        let byte = || Reading::Number(Prim::U8);
        let mut lowered = lowered(
            &[
                ("a", byte(), None),
                ("inner", Reading::Structure, None),
                ("second", Reading::Structure, None),
                ("first", byte(), None),
                ("many", Reading::Array, None),
                ("many", byte(), None),
            ],
            &[],
        );
        for (field, instance) in [(2, 1), (3, 0), (4, 2), (5, 2)] {
            lowered.fields[field].instance = Some(instance);
        }
        // Read before a field, one inside another, and at bytes that are
        // not among those of what holds them.
        let spans = [
            (4, 3, 5, 2),
            (5, 3, 4, 0),
            (5, 4, 5, 0),
            (2, 4, 5, 3),
            (3, 0, 1, 0),
            (0, 4, 5, 0),
            (2, 1, 1, 0),
            (3, 2, 3, 0),
            (1, 1, 1, 1),
            (3, 4, 5, 0),
            (0, 1, 2, 0),
        ];
        let expected = concat!(
            r#"{"inner":{"first":5},"a":2,"first":3,"#,
            r#""second":{"a":5,"first":1,"second":{}},"many":[4,5]}"#
        );
        assert_eq!(
            written(&lowered, &spans, &[1, 2, 3, 4, 5]).unwrap(),
            expected
        );
    }

    #[test]
    fn numbers_are_written_in_full() {
        let number = |prim: Prim, input: &[u8]| one(Reading::Number(prim), input);
        assert_eq!(number(Prim::U8, &[255]), "255");
        assert_eq!(number(Prim::S8, &[255]), "-1");
        assert_eq!(number(Prim::U16Le, &[1, 2]), "513");
        assert_eq!(number(Prim::U16Be, &[1, 2]), "258");
        assert_eq!(number(Prim::U64Le, &[255; 8]), "18446744073709551615");
        assert_eq!(
            number(Prim::S64Le, &[0, 0, 0, 0, 0, 0, 0, 0x80]),
            "-9223372036854775808"
        );
        // A number that was given more bytes than it takes is at their start.
        assert_eq!(number(Prim::U8, &[7, 9, 9]), "7");
        // Floats, with the digits that give them back.
        assert_eq!(number(Prim::F32Le, &0.1f32.to_le_bytes()), "0.1");
        assert_eq!(number(Prim::F32Be, &(-2.5f32).to_be_bytes()), "-2.5");
        assert_eq!(number(Prim::F64Le, &0.1f64.to_le_bytes()), "0.1");
        assert_eq!(
            number(Prim::F64Be, &1e300f64.to_be_bytes()),
            format!("1{}", "0".repeat(300))
        );
        assert_eq!(number(Prim::F64Le, &f64::NAN.to_le_bytes()), "\"NaN\"");
        assert_eq!(number(Prim::F32Le, &f32::NAN.to_le_bytes()), "\"NaN\"");
        assert_eq!(
            number(Prim::F64Le, &f64::INFINITY.to_le_bytes()),
            "\"Infinity\""
        );
        assert_eq!(
            number(Prim::F32Le, &f32::INFINITY.to_le_bytes()),
            "\"Infinity\""
        );
        assert_eq!(
            number(Prim::F64Le, &f64::NEG_INFINITY.to_le_bytes()),
            "\"-Infinity\""
        );
        assert_eq!(
            number(Prim::F32Le, &f32::NEG_INFINITY.to_le_bytes()),
            "\"-Infinity\""
        );
        assert_eq!(number(Prim::F32Le, &(-0.0f32).to_le_bytes()), "-0");
    }

    #[test]
    fn bits_are_taken_from_the_highest_or_from_the_lowest() {
        let bits = |taken, width, order, input: &[u8]| {
            let reading = Reading::Bits {
                taken,
                width,
                order,
            };
            one(reading, input)
        };
        // 0b1011_0110: three bits, then five.
        assert_eq!(bits(0, 3, Order::Big, &[0xb6]), "5");
        assert_eq!(bits(3, 5, Order::Big, &[0xb6]), "22");
        assert_eq!(bits(0, 3, Order::Little, &[0xb6]), "6");
        assert_eq!(bits(3, 5, Order::Little, &[0xb6]), "22");
        // Over two bytes: twelve bits after four.
        assert_eq!(bits(4, 12, Order::Big, &[0xab, 0xcd]), "3021");
        assert_eq!(bits(4, 12, Order::Little, &[0xab, 0xcd]), "3290");
        // One bit is a truth.
        assert_eq!(bits(0, 1, Order::Big, &[0x80]), "true");
        assert_eq!(bits(1, 1, Order::Big, &[0x80]), "false");
        assert_eq!(bits(0, 1, Order::Little, &[0x80]), "false");
        assert_eq!(bits(7, 1, Order::Little, &[0x80]), "true");
        // All 64 bits.
        assert_eq!(bits(0, 64, Order::Big, &[255; 8]), "18446744073709551615");
        assert_eq!(bits(0, 64, Order::Little, &[1, 0, 0, 0, 0, 0, 0, 0]), "1");
        // Sixty-four bits after one, and sixty-one after seven: nine bytes.
        let nine = [0x80, 0, 0, 0, 0, 0, 0, 0x01, 0x80];
        assert_eq!(bits(1, 64, Order::Big, &nine), "3");
        assert_eq!(bits(1, 64, Order::Little, &nine), "36028797018964032");
        assert_eq!(bits(7, 61, Order::Big, &nine), "24");
        assert_eq!(bits(7, 61, Order::Little, &nine), "562949953421313");
        // Bits that are not those of the bytes they were given.
        let lowered = |taken, width| {
            let reading = Reading::Bits {
                taken,
                width,
                order: Order::Big,
            };
            lowered(&[("x", reading, None)], &[])
        };
        let what = "not the bytes of its bits";
        let refused = Err(Malformed { span: 0, what });
        assert_eq!(written(&lowered(0, 3), &[(0, 0, 2, 0)], &[0, 0]), refused);
        assert_eq!(written(&lowered(4, 12), &[(0, 0, 1, 0)], &[0]), refused);
        assert_eq!(written(&lowered(0, 0), &[(0, 0, 0, 0)], &[]), refused);
        assert_eq!(written(&lowered(0, 65), &[(0, 0, 9, 0)], &[0; 9]), refused);
        assert_eq!(written(&lowered(8, 8), &[(0, 0, 2, 0)], &[0; 2]), refused);
        assert!(written(&lowered(0, 8), &[(0, 0, 1, 0)], &[0]).is_ok());
    }

    #[test]
    fn a_value_with_a_name_is_written_with_it() {
        let kinds: &[(i64, &str)] = &[(1, "one"), (-1, "last"), (3, "th\"ree")];
        let fields = [
            ("u", Reading::Number(Prim::U8), Some(0)),
            ("s", Reading::Number(Prim::S8), Some(0)),
            (
                "b",
                Reading::Bits {
                    taken: 0,
                    width: 1,
                    order: Order::Big,
                },
                Some(0),
            ),
            ("lost", Reading::Number(Prim::U8), Some(7)),
            ("wide", Reading::Number(Prim::U64Le), Some(0)),
        ];
        let lowered = lowered(&fields, &[kinds]);
        let spans = [
            (0, 0, 1, 0),
            (0, 1, 2, 0),
            (1, 2, 3, 0),
            (2, 3, 4, 0),
            (3, 0, 1, 0),
            (0, 4, 5, 0),
        ];
        // 2 has no name. 255 is -1 only where the field has a sign. One bit
        // that has a name is a number. An enum that is not there names
        // nothing.
        let expected = concat!(
            r#"{"u":{"name":"one","value":1},"u":2,"#,
            r#""s":{"name":"last","value":-1},"b":{"name":"one","value":1},"#,
            r#""lost":1,"u":{"name":"th\"ree","value":3}}"#
        );
        assert_eq!(
            written(&lowered, &spans, &[1, 2, 255, 0x80, 3]).unwrap(),
            expected
        );
        // Sixty-four bits without a sign, all set, are the number named -1.
        let json = written(&lowered, &[(4, 0, 8, 0)], &[255; 8]).unwrap();
        assert_eq!(
            json,
            r#"{"wide":{"name":"last","value":18446744073709551615}}"#
        );
        assert_eq!(
            written(&lowered, &[(0, 0, 1, 0)], &[255]).unwrap(),
            r#"{"u":255}"#
        );
    }

    #[test]
    fn bytes_are_hexadecimal_and_cut_as_their_field_says() {
        let bytes = |pad, terminator: Option<(u8, bool)>, input: &[u8]| {
            let terminator = terminator.map(|(byte, included)| Ender {
                byte,
                width: 1,
                included,
            });
            one(Reading::Bytes(Cut { pad, terminator }), input)
        };
        assert_eq!(bytes(None, None, &[0, 0x0a, 0xff]), "\"000aff\"");
        assert_eq!(bytes(None, None, &[]), "\"\"");
        // Padding is taken off the end only.
        assert_eq!(bytes(Some(0x20), None, b" a  "), "\"2061\"");
        assert_eq!(bytes(Some(0x20), None, b"   "), "\"\"");
        // A terminator ends the value at its first place.
        assert_eq!(bytes(None, Some((0, false)), b"ab\0c\0"), "\"6162\"");
        assert_eq!(bytes(None, Some((0, true)), b"ab\0c\0"), "\"616200\"");
        assert_eq!(bytes(None, Some((0, true)), b"abc"), "\"616263\"");
        // The terminator first, among all the bytes: one that is also the
        // padding is found, and kept when it is part of the value.
        assert_eq!(bytes(Some(b'.'), Some((b'.', true)), b"ab.."), "\"61622e\"");
        assert_eq!(bytes(Some(b'.'), Some((b'.', false)), b"ab.."), "\"6162\"");
        assert_eq!(bytes(Some(b' '), Some((b'.', false)), b"a.b. "), "\"61\"");
        // Padding before a terminator is part of the value.
        assert_eq!(bytes(Some(b' '), Some((b'.', false)), b"a . "), "\"6120\"");
        assert_eq!(bytes(Some(b' '), Some((b'.', true)), b"a . "), "\"61202e\"");
        // The padding is taken off only when no terminator is found.
        assert_eq!(
            bytes(Some(b' '), Some((b'.', true)), b"a b  "),
            "\"612062\""
        );
        assert_eq!(bytes(Some(b' '), Some((b'.', false)), b"    "), "\"\"");
    }

    #[test]
    fn a_terminator_of_several_bytes_is_found_at_a_multiple_of_its_width() {
        let wide = |width, included, pad, input: &[u8]| {
            let terminator = Some(Ender {
                byte: 0,
                width,
                included,
            });
            one(Reading::Bytes(Cut { pad, terminator }), input)
        };
        // Two zero bytes at an odd place are no terminator of two bytes.
        let input = [0x61, 0, 0, 2, 0, 0, 0x62, 0];
        assert_eq!(wide(2, false, None, &input), "\"61000002\"");
        assert_eq!(wide(2, true, None, &input), "\"610000020000\"");
        assert_eq!(wide(1, false, None, &input), "\"61\"");
        assert_eq!(wide(1, true, None, &input), "\"6100\"");
        // Four of them, for one of four bytes.
        let input = [0x61, 0, 0, 0, 0, 0, 1, 0, 0, 0, 0, 0, 7];
        assert_eq!(wide(4, false, None, &input), "\"6100000000000100\"");
        assert_eq!(wide(4, true, None, &input), "\"610000000000010000000000\"");
        assert_eq!(wide(2, false, None, &input), "\"6100\"");
        // None: the padding is taken off, whatever the width. Bytes left
        // after the last whole terminator are not one.
        assert_eq!(wide(2, false, Some(0), &[0x61, 0, 0]), "\"61\"");
        assert_eq!(wide(2, true, Some(0x2b), &[0x61, 0, 0, 0x2b]), "\"610000\"");
        assert_eq!(wide(4, false, None, &[0, 0, 0]), "\"000000\"");
        assert_eq!(wide(2, false, None, &[]), "\"\"");
        // A width that no lowering gives is that of one byte, not a crash.
        assert_eq!(wide(0, false, None, &[0x61, 0, 0x62]), "\"61\"");
    }

    #[test]
    fn text_is_decoded_or_given_as_it_is() {
        let text = |encoding: Option<&str>, input: &[u8]| {
            let reading = Reading::Text {
                encoding: encoding.map(str::to_string),
                cut: WHOLE,
            };
            one(reading, input)
        };
        assert_eq!(text(Some("ASCII"), b"abc"), "\"abc\"");
        assert_eq!(text(Some("ascii"), b""), "\"\"");
        assert_eq!(text(Some("US-ASCII"), b"a"), "\"a\"");
        assert_eq!(text(Some("UTF-8"), "é€".as_bytes()), "\"é€\"");
        assert_eq!(text(Some("utf8"), b"a"), "\"a\"");
        assert_eq!(text(Some("UTF-16LE"), &[0x61, 0, 0xac, 0x20]), "\"a€\"");
        assert_eq!(text(Some("UTF-16BE"), &[0, 0x61, 0x20, 0xac]), "\"a€\"");
        // Two units of UTF-16 for one character.
        assert_eq!(text(Some("UTF-16LE"), &[0x3d, 0xd8, 0x00, 0xde]), "\"😀\"");
        assert_eq!(text(Some("ISO-8859-1"), &[0x61, 0xe9]), "\"aé\"");
        assert_eq!(text(Some("iso8859-1"), &[0xe9]), "\"é\"");
        assert_eq!(text(Some("latin1"), &[0xe9]), "\"é\"");
        // What a string of JSON cannot hold as it is.
        assert_eq!(
            text(Some("ASCII"), b"a\"b\\c\nd\re\tf\x01\x1f g"),
            r#""a\"b\\c\nd\re\tf\u0001\u001f g""#
        );
        // Not text in its encoding, in an encoding that is not known, or
        // in none: the bytes, and what was said of them.
        let raw =
            |encoding: &str, hex: &str| format!("{{\"encoding\":{encoding},\"bytes\":\"{hex}\"}}");
        assert_eq!(text(Some("ASCII"), &[0x61, 0x80]), raw("\"ASCII\"", "6180"));
        assert_eq!(text(Some("UTF-8"), &[0xff]), raw("\"UTF-8\"", "ff"));
        assert_eq!(text(Some("UTF-16LE"), &[0x61]), raw("\"UTF-16LE\"", "61"));
        assert_eq!(
            text(Some("UTF-16LE"), &[0x61, 0, 0x62]),
            raw("\"UTF-16LE\"", "610062")
        );
        assert_eq!(
            text(Some("UTF-16BE"), &[0xd8, 0x3d]),
            raw("\"UTF-16BE\"", "d83d")
        );
        assert_eq!(text(Some("KOI8-U"), b"ab"), raw("\"KOI8-U\"", "6162"));
        assert_eq!(text(None, b"ab"), raw("null", "6162"));
        // The value is cut before it is decoded.
        let cut = Cut {
            pad: Some(b' '),
            terminator: Some(Ender {
                byte: 0,
                width: 1,
                included: false,
            }),
        };
        let reading = Reading::Text {
            encoding: Some("ASCII".into()),
            cut,
        };
        assert_eq!(one(reading, b"ab\0\xff  "), "\"ab\"");
    }

    #[test]
    fn fields_that_no_run_gives_are_refused_and_do_not_crash() {
        let fields = [
            ("s", Reading::Structure, None),
            ("n", Reading::Number(Prim::U16Le), None),
            ("a", Reading::Array, None),
        ];
        let lowered = lowered(&fields, &[]);
        let refused = |spans: &[(u32, u64, u64, u32)], span: usize, what: &'static str| {
            assert_eq!(
                written(&lowered, spans, &[0; 4]),
                Err(Malformed { span, what }),
                "{spans:?}"
            );
        };
        refused(&[(3, 0, 0, 0)], 0, "not a field of the plan");
        refused(&[(0, 0, 0, 0), (9, 0, 0, 0)], 1, "not a field of the plan");
        // More fields inside than there are after it, or than what holds
        // it has.
        refused(&[(0, 0, 0, 1)], 0, "holds more than what holds it");
        refused(
            &[(0, 0, 0, 1), (0, 0, 0, 1), (0, 0, 0, 0)],
            1,
            "holds more than what holds it",
        );
        assert!(written(&lowered, &[(0, 0, 0, 1), (0, 0, 0, 0)], &[]).is_ok());
        refused(&[(1, 3, 5, 0)], 0, "not bytes of the input");
        refused(&[(1, 2, 1, 0)], 0, "not bytes of the input");
        refused(&[(0, 5, 5, 0)], 0, "not bytes of the input");
        refused(&[(1, u64::MAX, u64::MAX, 0)], 0, "not bytes of the input");
        assert!(written(&lowered, &[(0, 4, 4, 0)], &[0; 4]).is_ok());
        refused(
            &[(1, 0, 2, 1), (1, 0, 2, 0)],
            0,
            "holds fields and is not a structure",
        );
        refused(&[(1, 0, 1, 0)], 0, "shorter than its number");
        let error = Malformed {
            span: 3,
            what: "shorter than its number",
        };
        assert_eq!(error.to_string(), "field 3: shorter than its number");

        // As deep as a run goes and no deeper, whether in structures or
        // in arrays.
        for field in [0, 2] {
            let nested = |depth: usize| -> Vec<(u32, u64, u64, u32)> {
                (0..depth)
                    .map(|at| (field, 0, 0, (depth - 1 - at) as u32))
                    .collect()
            };
            let deepest = written(&lowered, &nested(MAX_DEPTH), &[]).unwrap();
            let open = if field == 0 { "{\"s\":" } else { "[" };
            assert!(deepest.contains(&open.repeat(8)), "{}", &deepest[..40]);
            let spans = nested(MAX_DEPTH + 1);
            refused(&spans, MAX_DEPTH, "deeper than a run goes");
            assert!(written(&lowered, &nested(100_000), &[]).is_err());
        }
    }
}
