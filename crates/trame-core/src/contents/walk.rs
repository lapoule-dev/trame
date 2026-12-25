//! The walk that gives the values of a file from the fields that an engine
//! found in it.
//!
//! A plan gives the fields and where they are, and the lowering says what
//! each field is ([`Lowered::fields`]): together they give the data. What
//! each kind of field is worth is said in [`crate::json`], which writes it.
//!
//! What a structure holds is given in the order of its fields, but where a
//! name comes several times in a text ([`Gathered::lists`]): all that have
//! the name are then given where the first one is. A structure of a text
//! that is one value ([`Gathered::value`]) is given as that value.

use std::collections::HashMap;
use std::fmt;
use std::ops::Range;
use std::sync::Arc;

use super::mean::{constant, number};
use super::{Builder, Column, Contents, Item, Opened};
use crate::computed::{
    At, FIRST, Known, Quick, Scratch, Seen, Spans, TooMuch, Uncomputed, Values, brief, deeper,
    most_work, of_the_file, same,
};
use crate::encoding::Encoding;
use crate::expr::{EvalError, Value};
use crate::found;
use crate::lower::{Cut, Field, Gathered, Lowered, Reading, Worth};
use crate::model::{Constant, Library, Meaning};
use crate::plan::{MAX_DEPTH, Parsed, Recorded, Span};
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

/// Text that a description reads, and that is worth nothing it can be given
/// as: `1e999` where a number is meant, or half a character.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NoValue {
    /// The place of the field in the list.
    pub span: usize,
    pub what: &'static str,
}

impl fmt::Display for NoValue {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "field {}: {}", self.span, self.what)
    }
}

impl std::error::Error for NoValue {}

/// Why one field has no value.
enum Wrong {
    Malformed(&'static str),
    NoValue(&'static str),
}

impl Wrong {
    fn of(self, span: usize) -> Unwritten {
        match self {
            Wrong::Malformed(what) => Unwritten::Malformed(Malformed { span, what }),
            Wrong::NoValue(what) => Unwritten::NoValue(NoValue { span, what }),
        }
    }
}

/// What holds others.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Holds {
    /// A structure: each of its fields has a name.
    Named,
    /// A structure that is the one value it holds.
    One,
    /// A repeated field.
    Array,
    /// A list, or the keys and the values of a map, that a text means.
    List,
    Map,
}

/// What holds others, being read.
struct Open<'a> {
    /// Where it is among the fields, for what is computed.
    at: At,
    /// The place after its last field.
    end: usize,
    holds: Holds,
    /// The list or the map that it is. A structure that is what it holds is
    /// neither.
    opened: Option<Opened>,
    /// How many members or elements it has so far.
    count: usize,
    /// How many fields were found in it so far.
    found: usize,
    /// Whether what it is was said to what computes its instances.
    entered: Entered,
    /// How many computed instances the run had said the numbers of when it was
    /// opened, and nothing had given yet: those said since are its own.
    recorded: usize,
    /// How many values were to come last when it was opened: those that were
    /// said to be since are its own ([`Builder::put_last`]).
    later: usize,
    /// When it is itself such a member: its place, and where it starts.
    aside: Option<(usize, usize)>,
    /// The order its fields are given in, when that is not their own.
    turns: Option<Turns<'a>>,
    /// Whether it is still being read: what it computes is not known then.
    still: bool,
}

impl Open<'_> {
    /// Whether what it holds are elements, which have no name.
    fn array(&self) -> bool {
        !matches!(self.holds, Holds::Named | Holds::One)
    }
}

/// What comes next in a structure in which a name may come several times.
enum Turn<'a> {
    /// The field at this place.
    Field(usize),
    /// The list of what has this name.
    List(&'a str),
    /// The end of that list.
    Listed,
}

struct Turns<'a> {
    /// The last one is the next.
    left: Vec<Turn<'a>>,
    /// The list being filled, and how many elements it has so far.
    list: Option<(Opened, usize)>,
}

impl<'a> Turns<'a> {
    /// The turns of what a structure holds, its fields from the first one
    /// on up to `end`: those that have a name of `lists` are given together
    /// where the first of them is.
    fn new(
        lowered: &'a Lowered,
        spans: &[Span],
        lists: &[String],
        fields: Range<usize>,
    ) -> Result<Turns<'a>, Unwritten> {
        let mut found: Vec<(Option<&str>, Vec<usize>)> = Vec::new();
        // Where the list of each name is among them, once there is one.
        let mut places: Vec<Option<usize>> = vec![None; lists.len()];
        let mut at = fields.start;
        while at < fields.end {
            let field = spans.get(at).and_then(|span| {
                let field = lowered.fields.get(span.field as usize)?;
                Some((&*field.name, span.after(at, fields.end)))
            });
            let Some((name, after)) = field else {
                return Err(Wrong::Malformed("not a field of the plan").of(at));
            };
            match lists.iter().position(|one| one == name) {
                None => found.push((None, vec![at])),
                Some(list) => match places[list] {
                    Some(known) => found[known].1.push(at),
                    None => {
                        places[list] = Some(found.len());
                        found.push((Some(name), vec![at]));
                    }
                },
            }
            at = after;
        }
        let mut left = Vec::new();
        for (name, places) in found.into_iter().rev() {
            left.extend(name.map(|_| Turn::Listed));
            left.extend(places.into_iter().rev().map(Turn::Field));
            left.extend(name.map(Turn::List));
        }
        Ok(Turns { left, list: None })
    }
}

/// Whether what a structure is was said to what computes its instances.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Entered {
    /// It was not: nothing in it is known to need it.
    No,
    /// It was not: it is of this type, and what that computes is worked out
    /// from its own fields when it is closed.
    Alone(usize),
    /// It was, and it computes nothing.
    Quiet,
    /// It was, and its instances are worked out when it is closed.
    Computes,
    /// It could not be: nothing of it is known.
    Failed,
}

/// The values of `input`: a map with the fields of the first type, or the
/// value that it is when a text says so. `parsed` is what an engine found
/// in `input` with the plan of `lowered`. What the description computes is
/// not there: see [`with_computed`].
pub fn contents<'a>(
    lowered: &'a Lowered,
    parsed: &'a Parsed,
    input: &'a [u8],
) -> Result<Contents<'a>, Unwritten> {
    walk(lowered, Whole(parsed.recorded()), input, None, None)
}

/// What is gone through of a run.
#[derive(Clone, Copy)]
enum Part<'a> {
    /// All that a run found.
    Whole(Recorded<'a>),
    /// The structure at a place, in a run that goes on: [`FIRST`] is still
    /// being read then.
    One(Recorded<'a>, At),
}

use Part::{One, Whole};

impl<'a> Part<'a> {
    fn run(self) -> Recorded<'a> {
        match self {
            Whole(run) | One(run, _) => run,
        }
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
    NoValue(NoValue),
    TooMuch(TooMuch),
}

impl fmt::Display for Unwritten {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Unwritten::Malformed(why) => write!(f, "{why}"),
            Unwritten::NoValue(why) => write!(f, "{why}"),
            Unwritten::TooMuch(why) => write!(f, "{why}"),
        }
    }
}

impl std::error::Error for Unwritten {}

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
    let run = parsed.recorded();
    let mut computing = Computing::of((library, known), lowered, run, input, steps);
    let contents = walk(lowered, Whole(run), input, Some(&mut computing), None)?;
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
    part(computed, lowered, Whole(parsed.recorded()), input, steps)
}

/// The data of the structure at a place, in a run that goes on, as
/// [`within`] gives that of a file. What holds it is gone through too, when
/// what it computes may name that: each field on the way takes a step.
pub(crate) fn one_within<'a>(
    computed: Option<(&'a Library, &Arc<Known>)>,
    lowered: &'a Lowered,
    (run, at): (Recorded<'a>, At),
    input: &'a [u8],
    steps: &mut u64,
) -> Result<Contents<'a>, Unwritten> {
    part(computed, lowered, One(run, at), input, steps)
}

fn part<'a>(
    computed: Option<(&'a Library, &Arc<Known>)>,
    lowered: &'a Lowered,
    part: Part<'a>,
    input: &'a [u8],
    steps: &mut u64,
) -> Result<Contents<'a>, Unwritten> {
    let run = part.run();
    let most = most_work(input.len(), run.spans.len()).min(*steps);
    let mut computing = computed.map(|of| Computing {
        size: |item| item.held(),
        ..Computing::of(of, lowered, run, input, most)
    });
    let mut room = *steps;
    let contents = walk(lowered, part, input, computing.as_mut(), Some(&mut room));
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
    lowered: &'a Lowered,
    run: Recorded<'a>,
    uncomputed: Vec<Uncomputed>,
    /// Where those are that are told once for all the structures of a type.
    told: HashMap<String, usize>,
    /// What the instances of the structure that is being closed are worth,
    /// as far as that is quickly known.
    quick: Vec<Quick>,
    /// The computed instances that the run recorded in the structures that
    /// are open: each by its place among those of its type.
    recorded: Vec<(usize, Quick)>,
    scratch: Scratch,
    /// How many steps each value takes, once it is worked out.
    size: fn(Item) -> usize,
}

/// Goes through the fields. When they are given `room`, in bytes, what
/// holding each takes is taken from it; what is computed is counted where it
/// is.
fn walk<'a>(
    lowered: &'a Lowered,
    part: Part<'a>,
    input: &'a [u8],
    mut computing: Option<&mut Computing<'a>>,
    room: Option<&mut u64>,
) -> Result<Contents<'a>, Unwritten> {
    let parsed = part.run();
    let spans = parsed.spans;
    let whole = room.as_deref().copied().unwrap_or(u64::MAX);
    let mut room = Room { left: room, whole };
    if let One(_, at @ 1..) = part
        && let Some(item) = opaque_at(lowered, parsed, input, at as usize - 1)
    {
        return found_alone(lowered, spans, (item, at), &mut room);
    }
    let texts = Texts::new(lowered, part, input);
    // The bytes that the ways to structures may still take: each may be as
    // long as the structures are deep.
    let most = most_work(input.len(), spans.len());
    let mut ways = most;
    // The first structure holds every field and is closed last. What holds
    // another one is not given.
    let (mut open, first) = match part {
        Whole(_) | One(_, FIRST) => (Vec::new(), (FIRST, spans.len(), Holds::Named, None)),
        One(_, at) => {
            let named = computing.is_some() || names_its_way(lowered, spans, at);
            let holding = match named {
                true => holding(lowered, spans, at, &mut room)?,
                false => Vec::new(),
            };
            let (index, malformed) = (at as usize - 1, "not a structure of the run");
            let span = spans.get(index).filter(|span| is_structure(lowered, span));
            let span = span.ok_or_else(|| Wrong::Malformed(malformed).of(index))?;
            let gathered = (!lowered.gathered.is_empty()).then_some(span.field);
            let end = span.after(index, spans.len()).min(spans.len());
            (holding, (at, end, Holds::Named, gathered))
        }
    };
    let (at, end, ..) = first;
    // A name and a value for each field.
    let mut to = Builder::with_room(1 + 2 * (end - at as usize));
    let above = open.len();
    open.push(Open {
        entered: match at {
            FIRST => Entered::Computes,
            _ => Entered::No,
        },
        still: match part {
            Whole(_) => false,
            One(_, FIRST) => true,
            One(_, at) => spans[at as usize - 1].is_open(),
        },
        ..opened(&mut to, lowered, parsed, None, first)?
    });
    if let Some(computing) = &mut computing
        && at != FIRST
        && !open[above].still
    {
        computing.enter(&mut open);
    }
    let mut index = at as usize;
    while open.len() > above
        && let Some(holder) = open.last_mut()
    {
        // What comes next in it, if something does.
        if let Some(turns) = &mut holder.turns {
            match turns.left.pop() {
                Some(Turn::Field(at)) => index = at,
                Some(Turn::List(name)) => {
                    holder.count += 1;
                    to.str(name);
                    room.take(&to, to.here())?;
                    turns.list = Some((to.list(), 0));
                    continue;
                }
                Some(Turn::Listed) => {
                    if let Some((list, count)) = turns.list.take() {
                        to.close(list, count);
                    }
                    continue;
                }
                None => {
                    index = holder.end;
                    close(&mut to, &mut open, &mut computing).map_err(|wrong| wrong.of(index))?;
                    continue;
                }
            }
        } else if holder.end <= index {
            close(&mut to, &mut open, &mut computing).map_err(|wrong| wrong.of(index))?;
            continue;
        }
        let malformed = |what| Wrong::Malformed(what).of(index);
        let Some(span) = spans.get(index) else {
            return Err(malformed("not a field of the run"));
        };
        let Some(field) = lowered.fields.get(span.field as usize) else {
            return Err(malformed("not a field of the plan"));
        };
        // Nothing holds what is still being read, but an array the elements
        // that were read before. It is the last thing there is.
        if span.is_open() && field.reading != Reading::Array {
            index = holder.end;
            continue;
        }
        let found = match field.reading {
            Reading::Opaque => {
                let item = found_in(lowered, parsed, input, index);
                Some(item.ok_or_else(|| malformed("not what was found of a type"))?)
            }
            _ => None,
        };
        holder.found += 1;
        // An instance that was left out left a mark, and no data.
        if let Reading::LeftOut(_) = field.reading {
            match span.inside {
                0 => {
                    index += 1;
                    continue;
                }
                _ => return Err(malformed("holds fields and is not a structure")),
            }
        }
        // What the plan worked out is given with what else is computed.
        if let Reading::Worth(_) = field.reading {
            let Some(instance) = field.instance.filter(|_| span.inside == 0) else {
                return Err(malformed("not a computed instance"));
            };
            if let Some(computing) = &mut computing {
                let (field, number) = (span.field, span.start);
                let worth = Quick::Recorded { field, number };
                computing.recorded.push((instance, worth));
            }
            index += 1;
            continue;
        }
        let end = span.after(index, holder.end);
        if end > holder.end.min(spans.len()) {
            return Err(malformed("holds more than what holds it"));
        }
        // In the input, or in the stream the field was found in.
        let Some(bytes) = parsed.bytes(input, span) else {
            return Err(malformed("not bytes of the input"));
        };
        let place = field.instance.filter(|_| !holder.array());
        let aside = place.map(|place| (place, to.here()));
        match holder.turns.as_mut().and_then(|turns| turns.list.as_mut()) {
            Some((_, count)) => *count += 1,
            None => {
                holder.count += 1;
                if holder.holds == Holds::Named {
                    to.str(&field.name);
                }
            }
        }
        let start = to.here();
        let holds = match &field.reading {
            Reading::Structure => Some(Holds::Named),
            Reading::Array => match column(lowered, parsed, input, index) {
                Some(column) => {
                    to.column(column);
                    None
                }
                None => Some(Holds::Array),
            },
            Reading::Means(Meaning::List) => Some(Holds::List),
            Reading::Means(Meaning::Map) => Some(Holds::Map),
            Reading::Means(Meaning::Text | Meaning::Char) if span.inside != 0 => {
                texts.of_pieces(&mut to, index)?;
                None
            }
            Reading::Opaque => {
                if let Some(item) = found {
                    let from = match item.names_a_place() {
                        true => way(lowered, spans, &open, index),
                        false => String::new(),
                    };
                    to.found(item, &from);
                }
                None
            }
            Reading::Same if span.inside == 0 => {
                let same = same(bytes).and_then(|at| {
                    let within = open.iter().position(|one| one.at == at)?;
                    let place = open[within].at.checked_sub(1);
                    let way = |place: At| way(lowered, spans, &open[..within], place as usize);
                    Some(place.map_or(String::new(), way))
                });
                let path = same.ok_or_else(|| malformed("not a structure that it is in"))?;
                to.path(&path);
                ways = (ways.checked_sub(path.len() as u64))
                    .ok_or(Unwritten::TooMuch(TooMuch { steps: most }))?;
                None
            }
            _ if span.inside != 0 => return Err(malformed("holds fields and is not a structure")),
            Reading::Means(Meaning::Text) => {
                to.str(texts.text(span, bytes).map_err(|wrong| wrong.of(index))?);
                None
            }
            _ => {
                value_of(&mut to, lowered, field, bytes).map_err(|wrong| wrong.of(index))?;
                room.take(&to, start)?;
                put_aside(&mut to, aside);
                index = end;
                // The elements of a list are of one field, most often: those
                // that follow it are given without a look at anything else.
                while matches!(holder.holds, Holds::Array | Holds::List)
                    && index < holder.end
                    && let Some(next) = spans.get(index)
                    && (next.field, next.inside) == (span.field, 0)
                    && let Some(bytes) = parsed.bytes(input, next)
                {
                    let start = to.here();
                    value_of(&mut to, lowered, field, bytes).map_err(|wrong| wrong.of(index))?;
                    room.take(&to, start)?;
                    holder.count += 1;
                    holder.found += 1;
                    index += 1;
                }
                continue;
            }
        };
        room.take(&to, start)?;
        let Some(holds) = holds else {
            put_aside(&mut to, aside);
            index = end;
            continue;
        };
        if open.len() > MAX_DEPTH {
            return Err(malformed("deeper than a run goes"));
        }
        let gathered = match holds {
            Holds::Named if !lowered.gathered.is_empty() => Some(span.field),
            _ => None,
        };
        let this = (index as At + 1, end, holds, gathered);
        let recorded = computing.as_ref().map_or(0, |one| one.recorded.len());
        open.push(Open {
            recorded,
            ..opened(&mut to, lowered, parsed, aside, this)?
        });
        index += 1;
        let last = open.len() - 1;
        if let Some(computing) = &mut computing
            && holds == Holds::Named
        {
            match computing.values.alone(index as At) {
                Some(ty) => open[last].entered = Entered::Alone(ty),
                None => computing.enter(&mut open),
            }
        }
    }
    Ok(to.finish())
}

/// What there is left to hold what is found, in bytes, when it is counted.
struct Room<'r> {
    left: Option<&'r mut u64>,
    /// What there was.
    whole: u64,
}

impl Room<'_> {
    /// Takes what a member or an element is counted for: the value at this
    /// place, once it is there, and nothing but itself for one that holds
    /// others. A field may be read many times, and each is held.
    fn take(&mut self, to: &Builder, at: usize) -> Result<(), Unwritten> {
        let Some(left) = &mut self.left else {
            return Ok(());
        };
        let value = if at < to.here() {
            to.item(at).held()
        } else {
            0
        };
        let steps = self.whole;
        **left = left
            .checked_sub((value + ENTRY) as u64)
            .ok_or(Unwritten::TooMuch(TooMuch { steps }))?;
        Ok(())
    }

    /// Takes so much of what is counted.
    fn spend(&mut self, count: u64) -> Result<(), Unwritten> {
        let steps = self.whole;
        if let Some(left) = &mut self.left {
            let less = left.checked_sub(count);
            **left = less.ok_or(Unwritten::TooMuch(TooMuch { steps }))?;
        }
        Ok(())
    }
}

/// The elements of the array at this place, when they are found as one field:
/// numbers that follow one another ([`Lowered::fields`]).
fn column<'a>(
    lowered: &Lowered,
    parsed: Recorded<'a>,
    input: &'a [u8],
    index: usize,
) -> Option<Column<'a>> {
    let inside = parsed.spans.get(index + 1)?;
    match lowered.fields.get(inside.field as usize)?.reading {
        Reading::Column(prim) => Some(Column::new(prim, parsed.bytes(input, inside)?)),
        _ => None,
    }
}

/// What was found of the type that the field at this place holds: the one
/// field inside it says it.
fn found_in<'a>(
    lowered: &Lowered,
    parsed: Recorded<'a>,
    input: &'a [u8],
    index: usize,
) -> Option<found::Item<'a>> {
    let (of, inside) = (parsed.spans.get(index)?, parsed.spans.get(index + 1)?);
    let field = lowered.fields.get(inside.field as usize)?;
    let found = field.reading == Reading::Found && (of.inside, inside.inside) == (1, 0);
    found::Item::of(parsed.bytes(input, inside).filter(|_| found)?)
}

/// The same, and nothing for a field that holds something else.
fn opaque_at<'a>(
    lowered: &Lowered,
    parsed: Recorded<'a>,
    input: &'a [u8],
    index: usize,
) -> Option<found::Item<'a>> {
    let field = lowered
        .fields
        .get(parsed.spans.get(index)?.field as usize)?;
    let found = || found_in(lowered, parsed, input, index);
    (field.reading == Reading::Opaque).then(found)?
}

/// What was found of a type that is not in the plan, in the field at a
/// place, by itself.
fn found_alone<'a>(
    lowered: &'a Lowered,
    spans: &[Span],
    (item, at): (found::Item<'a>, At),
    room: &mut Room,
) -> Result<Contents<'a>, Unwritten> {
    let from = match item.names_a_place() {
        true => way(
            lowered,
            spans,
            &holding(lowered, spans, at, room)?,
            at as usize - 1,
        ),
        false => String::new(),
    };
    let mut to = Builder::with_room(1);
    to.found(item, &from);
    room.take(&to, 0)?;
    Ok(to.finish())
}

/// The names that lead to the field at this place, which was just counted,
/// from the first structure, joined by `/`: an element is its number, and
/// what is the structure that holds it has no name of its own.
fn way(lowered: &Lowered, spans: &[Span], open: &[Open], index: usize) -> String {
    let mut names = Vec::new();
    let inside = open.iter().skip(1).map(|one| one.at as usize - 1);
    for (holder, at) in open.iter().zip(inside.chain([index])) {
        let list = holder.turns.as_ref().and_then(|turns| turns.list);
        if holder.holds == Holds::Named {
            names.push(lowered.fields[spans[at].field as usize].name.clone());
        }
        if holder.array() {
            names.push((holder.found - 1).to_string());
        } else if let Some((_, count)) = list {
            names.push((count - 1).to_string());
        }
    }
    names.join("/")
}

/// What holds others, once it is said to be there: what it is among the
/// fields, the place after its last one, what it holds, and the field that
/// it is when a text may say more of it.
fn opened<'a>(
    to: &mut Builder<'a>,
    lowered: &'a Lowered,
    parsed: Recorded,
    aside: Option<(usize, usize)>,
    (at, end, mut holds, gathered): (At, usize, Holds, Option<u32>),
) -> Result<Open<'a>, Unwritten> {
    let mut turns = None;
    if (at == FIRST || gathered.is_some())
        && let Some(Gathered { value, lists }) = lowered.gathered.get(&gathered)
    {
        if *value {
            holds = Holds::One;
        }
        if !lists.is_empty() {
            let fields = at as usize..end;
            turns = Some(Turns::new(lowered, parsed.spans, lists, fields)?);
        }
    }
    Ok(Open {
        at,
        end,
        holds,
        opened: match holds {
            Holds::One => None,
            Holds::Named | Holds::Map => Some(to.map()),
            Holds::Array | Holds::List => Some(to.list()),
        },
        count: 0,
        found: 0,
        entered: Entered::No,
        recorded: 0,
        later: to.coming_last(),
        aside,
        turns,
        still: false,
    })
}

fn is_structure(lowered: &Lowered, span: &Span) -> bool {
    let field = lowered.fields.get(span.field as usize);
    field.is_some_and(|field| field.reading == Reading::Structure)
}

/// Whether something is computed in the structure at a place, as far as its
/// fields say: nothing is by one that is still being read.
pub(super) fn computes_within(known: &Known, lowered: &Lowered, spans: &[Span], at: At) -> bool {
    let from = (at as usize).saturating_sub(1);
    let end = match at {
        FIRST => spans.len(),
        _ => spans
            .get(from)
            .map_or(0, |span| span.after(from, spans.len())),
    };
    let all = from..end.min(spans.len());
    all.into_iter().any(|index| {
        let span = &spans[index];
        // The first field that a structure has says what its type is.
        let first = spans.get(index + 1).filter(|_| span.inside > 0);
        is_structure(lowered, span)
            && !span.is_open()
            && first.is_none_or(|first| known.may_compute(first.field as usize))
    })
}

/// Whether what is in the structure at a place may be given by the names
/// that lead to it from the first one.
fn names_its_way(lowered: &Lowered, spans: &[Span], at: At) -> bool {
    let index = at as usize - 1;
    let end = spans.get(index).map(|span| span.after(index, spans.len()));
    let mut inside = spans[..end.unwrap_or(0).min(spans.len())]
        .iter()
        .skip(index);
    inside.any(|span| {
        let field = lowered.fields.get(span.field as usize);
        field.is_some_and(|field| matches!(field.reading, Reading::Same | Reading::Opaque))
    })
}

/// What holds the structure at a place, the first one first, each with how
/// many fields it had when that one was met. None of them is given.
fn holding<'a>(
    lowered: &Lowered,
    spans: &[Span],
    at: At,
    room: &mut Room,
) -> Result<Vec<Open<'a>>, Unwritten> {
    let holds_it = |at: At, end: usize, holds: Holds| Open {
        at,
        end,
        holds,
        opened: None,
        count: 0,
        found: 0,
        entered: match at {
            FIRST => Entered::Computes,
            _ => Entered::No,
        },
        recorded: 0,
        later: 0,
        aside: None,
        turns: None,
        still: true,
    };
    let sought = at as usize - 1;
    let mut holding = vec![holds_it(FIRST, spans.len(), Holds::Named)];
    let mut index = 0;
    while let Some(holder) = holding.last_mut() {
        room.spend(1)?;
        holder.found += 1;
        let malformed = |what| Wrong::Malformed(what).of(index);
        if index == sought {
            break;
        }
        let span = spans
            .get(index)
            .ok_or_else(|| malformed("not a field of the run"))?;
        let end = span.after(index, holder.end);
        if end <= sought {
            index = end;
            continue;
        }
        let field = lowered.fields.get(span.field as usize);
        let holds = match field.map(|field| &field.reading) {
            Some(Reading::Structure) => Holds::Named,
            Some(Reading::Array) => Holds::Array,
            _ => return Err(malformed("holds fields and is not a structure")),
        };
        index += 1;
        holding.push(holds_it(index as At, end, holds));
    }
    Ok(holding)
}

/// Closes what was opened last.
fn close<'a>(
    to: &mut Builder<'a>,
    open: &mut Vec<Open>,
    computing: &mut Option<&mut Computing<'a>>,
) -> Result<(), Wrong> {
    if let Some(computing) = computing {
        computing.members(to, open);
    }
    let Some(last) = open.pop() else {
        return Ok(());
    };
    if let Some(computing) = computing {
        computing.recorded.truncate(last.recorded);
    }
    to.put_last(last.later);
    let count = match last.holds {
        Holds::One if last.count != 1 => return Err(Wrong::Malformed("not one value")),
        Holds::Map if last.count % 2 != 0 => {
            return Err(Wrong::Malformed("a key without its value"));
        }
        Holds::Map => last.count / 2,
        _ => last.count,
    };
    if let Some(opened) = last.opened {
        to.close(opened, count);
    }
    put_aside(to, last.aside);
    Ok(())
}

/// Says that a member that was just read comes after the others of what
/// holds it, when it does.
fn put_aside(to: &mut Builder, aside: Option<(usize, usize)>) {
    if let Some((place, start)) = aside {
        to.comes_last(place, start);
    }
}

/// What reads the text of a file that is one.
struct Texts<'a> {
    lowered: &'a Lowered,
    parsed: Recorded<'a>,
    input: &'a [u8],
    /// The whole of the input, when it is looked at once to be UTF-8 and
    /// not at each piece: a file that is all text. A piece of a stream is
    /// past its end.
    whole: Option<&'a str>,
}

const NOT_UTF8: Wrong = Wrong::NoValue("text that is not UTF-8");

impl<'a> Texts<'a> {
    fn new(lowered: &'a Lowered, part: Part<'a>, input: &'a [u8]) -> Texts<'a> {
        let text = |field: &Field| {
            matches!(
                field.reading,
                Reading::Means(_) | Reading::Text { .. } | Reading::Structure | Reading::Array
            )
        };
        let means = |field: &Field| matches!(field.reading, Reading::Means(Meaning::Text));
        let all = matches!(part, Whole(_))
            && lowered.fields.iter().all(text)
            && lowered.fields.iter().any(means);
        let whole = all.then(|| std::str::from_utf8(input).ok()).flatten();
        Texts {
            lowered,
            parsed: part.run(),
            input,
            whole,
        }
    }

    /// The text of a piece in which nothing stands for something else.
    fn text(&self, span: &Span, bytes: &'a [u8]) -> Result<&'a str, Wrong> {
        let place = span.start as usize..span.end as usize;
        match self.whole.and_then(|whole| whole.get(place)) {
            Some(text) => Ok(text),
            None => std::str::from_utf8(bytes).map_err(|_| NOT_UTF8),
        }
    }

    /// A text some pieces of which stand for something else, or a character
    /// alone.
    fn of_pieces(&self, to: &mut Builder<'a>, index: usize) -> Result<(), Unwritten> {
        let spans = self.parsed.spans;
        let whole = &spans[index];
        let malformed = |span| Wrong::Malformed("not a piece of its text").of(span);
        let meaning = |span: &Span| match &self.lowered.fields.get(span.field as usize)?.reading {
            Reading::Means(meaning) => Some(meaning),
            _ => None,
        };
        let start = to.start_str();
        let end = index + 1 + whole.inside as usize;
        // A character alone is the only piece of its text.
        let mut at = match meaning(whole) {
            Some(Meaning::Char) => index,
            _ => index + 1,
        };
        // Where the last piece ends, and the first half of a character
        // that ends there.
        let (mut done, mut half) = (whole.start, None);
        const HALF: Wrong = Wrong::NoValue("half a character of UTF-16 alone");
        while at < end {
            let piece = &spans[at];
            let gap = Span {
                start: done,
                end: piece.start,
                ..*whole
            };
            self.gap(to, &gap, &mut half)
                .map_err(|wrong| wrong.of(at))?;
            let stands = meaning(piece).ok_or_else(|| malformed(at))?;
            let after = at + 1 + piece.inside as usize;
            match stands {
                Meaning::Is(Constant::Str(text)) => {
                    if half.is_some() {
                        return Err(HALF.of(at));
                    }
                    to.more_str(text);
                }
                Meaning::Char => {
                    let digits = spans.get(at + 1).filter(|_| piece.inside == 1);
                    let digits = digits.ok_or_else(|| malformed(at))?;
                    let Some(Meaning::Number { base }) = meaning(digits) else {
                        return Err(malformed(at + 1));
                    };
                    let bytes = self.parsed.bytes(self.input, digits);
                    let bytes = bytes.ok_or_else(|| malformed(at + 1))?;
                    let code = code(bytes, *base).map_err(|wrong| wrong.of(at + 1))?;
                    half = match (half, code) {
                        (None, 0xd800..=0xdbff) => Some(code),
                        (Some(first), 0xdc00..=0xdfff) => {
                            let both = 0x10000 + ((first - 0xd800) << 10) + (code - 0xdc00);
                            to.more_str(
                                character(both)
                                    .map_err(|wrong| wrong.of(at))?
                                    .encode_utf8(&mut [0; 4]),
                            );
                            None
                        }
                        (Some(_), _) => return Err(HALF.of(at)),
                        (None, _) => {
                            to.more_str(
                                character(code)
                                    .map_err(|wrong| wrong.of(at))?
                                    .encode_utf8(&mut [0; 4]),
                            );
                            None
                        }
                    };
                }
                _ => return Err(malformed(at)),
            }
            (done, at) = (piece.end, after);
        }
        let gap = Span {
            start: done,
            ..*whole
        };
        self.gap(to, &gap, &mut half)
            .map_err(|wrong| wrong.of(index))?;
        if half.is_some() {
            return Err(HALF.of(index));
        }
        to.end_str(start);
        Ok(())
    }

    /// What is written between two pieces.
    fn gap(&self, to: &mut Builder<'a>, gap: &Span, half: &mut Option<u32>) -> Result<(), Wrong> {
        if gap.start == gap.end {
            return Ok(());
        }
        let bytes = self.parsed.bytes(self.input, gap);
        let bytes = bytes.ok_or(Wrong::Malformed("not a piece of its text"))?;
        let text = self.text(gap, bytes)?;
        match half {
            Some(_) => Err(Wrong::NoValue("half a character of UTF-16 alone")),
            None => {
                to.more_str(text);
                Ok(())
            }
        }
    }
}

/// The number of a character.
fn code(bytes: &[u8], base: u32) -> Result<u32, Wrong> {
    let mut code = 0u32;
    for byte in bytes {
        let digit = char::from(*byte).to_digit(base);
        let digit = digit.ok_or(Wrong::NoValue("a character whose number is not written"))?;
        code = code.saturating_mul(base).saturating_add(digit);
    }
    Ok(code)
}

fn character(code: u32) -> Result<char, Wrong> {
    char::from_u32(code).ok_or(match code {
        0xd800..=0xdfff => Wrong::NoValue("half a character of UTF-16 alone"),
        _ => Wrong::NoValue("a number that no character has"),
    })
}

impl<'a> Computing<'a> {
    /// What takes so many steps at most, and for each value what writing it
    /// as JSON takes.
    fn of(
        (library, known): (&'a Library, &Arc<Known>),
        lowered: &'a Lowered,
        run: Recorded<'a>,
        input: &'a [u8],
        steps: u64,
    ) -> Computing<'a> {
        let spans = Spans::of(lowered, run, input, Arc::clone(known));
        Computing {
            values: Values::new(library, Arc::clone(known), spans, &lowered.unread, steps),
            lowered,
            run,
            uncomputed: Vec::new(),
            told: HashMap::new(),
            quick: Vec::new(),
            recorded: Vec::new(),
            scratch: Scratch::default(),
            size: |item| item.written(),
        }
    }

    /// Says what the structure that was just opened is, when it may compute
    /// something, and first what holds it.
    fn enter(&mut self, open: &mut [Open]) {
        let (lowered, parsed) = (self.lowered, self.run);
        let last = open.len() - 1;
        if self.values.computes_nothing(open[last].at) {
            return;
        }
        // What holds the last that was entered was too.
        let not = |one: &Open| matches!(one.entered, Entered::No | Entered::Alone(_));
        let entered = |one: &Open| !one.array() && !not(one);
        let from = open.iter().rposition(entered).map_or(0, |at| at + 1);
        for this in from..open.len() {
            if open[this].array() {
                continue;
            }
            // The structure around it, past the array it is an element of.
            let (by, index) = match open[this - 1].array() {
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
    fn members(&mut self, to: &mut Builder<'a>, open: &mut [Open]) {
        let Some(last) = open.last_mut() else {
            return;
        };
        if last.holds != Holds::Named || last.still {
            return;
        }
        let ty = match last.entered {
            Entered::Computes => self.values.type_of(last.at),
            Entered::Alone(ty) => ty,
            Entered::No | Entered::Quiet | Entered::Failed => return,
        };
        let computed = self.values.computed_of(ty);
        let recorded = match self.values.only_by_name() {
            true => &[],
            false => self.recorded.get(last.recorded..).unwrap_or_default(),
        };
        match recorded.len() < computed.len() {
            true => (self.values).quickly(last.at, ty, &mut self.scratch, &mut self.quick),
            // Nothing else is to be worked out.
            false => self.values.unknown(ty, &mut self.quick),
        }
        for (index, worth) in recorded {
            if let Some(quick) = self.quick.get_mut(*index) {
                *quick = *worth;
            }
        }
        // What is not quickly known needs all that is around it.
        if matches!(last.entered, Entered::Alone(_))
            && computed
                .iter()
                .any(|index| self.quick[*index] == Quick::Unknown)
        {
            self.enter(open);
        }
        let Some(last) = open
            .last_mut()
            .filter(|last| last.entered != Entered::Failed)
        else {
            return;
        };
        for &index in computed.iter() {
            let (mark, start) = (to.mark(), to.here());
            to.str(self.values.name_in(ty, index));
            let given = match self.quick[index] {
                Quick::Unknown => {
                    let value = self.values.computed_at(last.at, index);
                    value.and_then(|value| self.give(to, &value, 0))
                }
                known => self.give_quickly(to, known),
            };
            match given {
                Ok(true) => {
                    last.count += 1;
                    to.comes_last(index, start);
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

    fn give_quickly(&self, to: &mut Builder<'a>, value: Quick) -> Result<bool, EvalError> {
        let start = to.here();
        match value {
            Quick::Int(number) => to.int(i128::from(number)),
            Quick::Float(float) => to.float(float),
            Quick::Bool(bit) => to.bool(bit),
            Quick::Recorded { field, number } => {
                let field = &self.lowered.fields[field as usize];
                match field.reading {
                    Reading::Worth(Worth::Float) => to.float(f64::from_bits(number)),
                    Reading::Worth(Worth::Bool) => to.bool(number != 0),
                    _ => integer(to, self.lowered, field, number as i64, false),
                }
            }
            Quick::Nothing | Quick::Unknown => return Ok(false),
        }
        self.values.wrote((self.size)(to.item(start)))?;
        Ok(true)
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
        // What was not read keeps its place in a list.
        if !self.give(to, item, lists)? {
            to.null();
        }
        Ok(())
    }
}

/// A field that holds no other, from its bytes.
fn value_of<'a>(
    to: &mut Builder<'a>,
    lowered: &'a Lowered,
    field: &'a Field,
    bytes: &'a [u8],
) -> Result<(), Wrong> {
    let malformed = Wrong::Malformed;
    match &field.reading {
        Reading::Number(prim) => {
            let word = prim
                .read(bytes)
                .ok_or(malformed("shorter than its number"))?;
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
            let bits = bits(bytes, *taken, *width, *order).map_err(malformed)?;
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
        Reading::Means(Meaning::Is(value)) => constant(to, value),
        Reading::Means(Meaning::Number { base }) => {
            number(to, bytes, *base).map_err(Wrong::NoValue)?;
        }
        Reading::Structure | Reading::Array | Reading::Opaque | Reading::Means(_) => {
            return Err(malformed("holds fields"));
        }
        Reading::Column(_) => return Err(malformed("numbers of no array")),
        Reading::Found => return Err(malformed("what was found of no type")),
        Reading::Same => return Err(malformed("what stands elsewhere")),
        Reading::LeftOut(_) => return Err(malformed("was left out")),
        Reading::Worth(_) => return Err(malformed("a number of no structure")),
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
