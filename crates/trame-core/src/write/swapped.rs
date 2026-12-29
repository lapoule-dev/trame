//! Elements that come in the lists of a file, and that go from them, and the
//! fields that are there at times.
//!
//! What comes is made from its values where it is to stand, and its bytes are
//! put there; what goes takes its own with it. Everything else keeps the bytes
//! that it had, but for what follows: the sizes, the numbers of elements, the
//! positions, the conditions and the checksums.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::ops::Range;

use super::given::Given;
use super::make::{self, Here, join};
use super::same::Same;
use super::spliced::{Moved, Splice};
use super::views::Compared;
use super::{
    Change, Dropped, Edit, File, Free, Left, Other, Put, Refused, Step, Unmade, Unsaid, Writer,
    Written, given_unheld, layout, steps, sums,
};
use crate::computed::{At, FIRST, Leaf, Looked, Read, Spans, Values};
use crate::contents::{Item, bits};
use crate::lower::{Lowered, Reading, ender_width};
use crate::model::{Attr, Extent, What};
use crate::plan::{Parsed, Span};

/// Something that comes in a file or goes from it, or both: what comes is
/// then where the other was.
#[derive(Clone, Debug, PartialEq)]
pub struct Swap {
    /// The list or the structure that it is in, by its place among the
    /// fields of the file that was read: nothing for its first structure.
    pub holder: Option<usize>,
    pub spot: Spot,
    /// Whether what is there goes. An element that only comes is before the
    /// one that is there.
    pub goes: bool,
    pub comes: Option<Comes>,
}

/// A place in a list or in a structure.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Spot {
    /// An element of the file that was read, or the place after its last.
    Nth(usize),
    /// A field, by its name.
    Field(String),
}

/// What comes in a file.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Comes {
    pub is: Put,
    /// What its values do not say of it, when that is known.
    pub left: Left,
}

/// A file with other elements.
#[derive(Clone, Debug)]
pub struct Edited {
    pub written: Written,
    /// The bytes of what came that no value says, and that were not given
    /// beside: they are zeros.
    pub unsaid: Vec<Unsaid>,
    /// What was given beside what came, and does not go with it.
    pub dropped: Vec<Dropped>,
    pub came: Came,
}

/// What came in a file, and where it is there.
#[derive(Clone, Debug, Default)]
pub struct Came {
    all: Vec<(Vec<Way>, Put)>,
    /// The texts among that, by their places among the fields, in order.
    texts: Vec<usize>,
}

/// A step that leads to a value.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Way {
    Nth(usize),
    Field(String),
}

impl Came {
    pub fn is_empty(&self) -> bool {
        self.all.is_empty()
    }

    /// The values that came and that the file is not worth, once it is read:
    /// `root` is what it is worth.
    pub fn others(&self, root: Item<'_>) -> Vec<Other> {
        self.all
            .iter()
            .flat_map(|(way, is)| other(way, is, root))
            .collect()
    }

    /// Adds to the fields of a file that was written those that only a run
    /// finds, as they were `found` in it: what the texts that came hold, since
    /// each is made whole from its values, and what the plan works out. What
    /// came is still to be worth what was given ([`Came::others`]).
    ///
    /// When others are found, it gives the first field that is another, and
    /// adds nothing.
    pub fn fill(
        &self,
        writer: &Writer<'_>,
        written: &mut Written,
        found: &Parsed,
    ) -> Result<(), usize> {
        if self.is_empty() && written.views.fields.is_empty() {
            return Ok(());
        }
        let (spans, to, new) =
            self.filled(writer, (&written.fields, &written.views.fields), found)?;
        let others = writer.others_in_views(written, found, &to);
        written.fields.spans = spans;
        let stays = |field: &mut usize| {
            let new = to[*field];
            *field = new.unwrap_or(*field);
            new.is_some()
        };
        written.followed.retain_mut(stays);
        written.chosen.retain_mut(|one| stays(&mut one.field));
        written.unheld.retain_mut(|one| stays(&mut one.field));
        written.not_so.retain_mut(|one| stays(&mut one.field));
        written.recoded.retain_mut(|one| stays(&mut one.field));
        written.views.fields.retain_mut(stays);
        written.views.fields.extend(new);
        written.views.fields.sort_unstable();
        written.followed.extend(others);
        written.followed.sort_unstable();
        written.followed.dedup();
        Ok(())
    }

    /// The fields that a file has to have, with those that only a run finds,
    /// and the new place of each: nothing for one that the plan works out no
    /// more. What an instance joins is as it was found, when nothing was
    /// changed in it: `views`, to which those that came with the elements
    /// that they join are to be added.
    fn filled(
        &self,
        writer: &Writer<'_>,
        (fields, views): (&Parsed, &[usize]),
        found: &Parsed,
    ) -> Result<Filled, usize> {
        let (all, others) = (&fields.spans, &found.spans);
        let is_worked = |span: &Span| {
            matches!(
                writer.reading(span),
                Reading::Worth(_) | Reading::LeftOut(_)
            )
        };
        // A type may be in the plan more than once, as the first structure and
        // as one within another.
        let Lowered {
            plan, fields: of, ..
        } = writer.lowered;
        let is_one = |one: u32, other: u32| {
            let (one, other) = (one as usize, other as usize);
            one == other
                || plan.fields[one] == plan.fields[other] && of[one].reading == of[other].reading
        };
        // The same place in the same stream.
        let [was, is] = [fields, found].map(|parsed| Compared::new(parsed, &HashSet::new()));
        let moved = |address: u64| was.address(is.place(address)).unwrap_or(address);
        let copied = |span: &Span| match writer.is_number(span) {
            true => *span,
            false => Span {
                start: moved(span.start),
                end: moved(span.end),
                ..*span
            },
        };
        let mut spans = Vec::with_capacity(others.len());
        let mut to = Vec::with_capacity(all.len());
        // Where what is around ends, in both.
        let mut around = vec![(all.len(), others.len())];
        let mut at = 0;
        // Those that came join what came with them.
        let is_new = |other: &Span| !self.is_empty() && writer.made_for(found, other).is_some();
        let mut new = Vec::new();
        while let Some((end, other_end)) = around.last().copied() {
            let one = all[..end].get(at);
            let other = others[..other_end].get(spans.len());
            match (one, other) {
                (None, None) => {
                    around.pop();
                }
                (Some(one), Some(other))
                    if is_one(one.field, other.field) && views.binary_search(&at).is_ok() =>
                {
                    let next = spans.len();
                    // What it holds has another place when it holds others.
                    let is_kept = |nth: usize| nth == 0 || one.inside == other.inside;
                    let all = 0..=one.inside as usize;
                    to.extend(all.map(|nth| is_kept(nth).then_some(next + nth)));
                    spans.extend(&others[next..=next + other.inside as usize]);
                    at = to.len();
                }
                (Some(one), Some(other)) if is_one(one.field, other.field) => {
                    let Span { inside, field, .. } = *other;
                    to.push(Some(spans.len()));
                    spans.push(Span {
                        inside,
                        field,
                        ..*one
                    });
                    let (next, inside) = (spans.len(), inside as usize);
                    if self.texts.binary_search(&at).is_ok() {
                        spans.extend(others[next..next + inside].iter().map(copied));
                    } else {
                        around.push((at + 1 + one.inside as usize, next + inside));
                    }
                    at += 1;
                }
                (_, Some(other)) if is_worked(other) => spans.push(copied(other)),
                (_, Some(other)) if is_new(other) => {
                    let next = spans.len();
                    new.push(next);
                    spans.extend(&others[next..=next + other.inside as usize]);
                }
                (Some(one), _) if is_worked(one) => {
                    to.push(None);
                    at += 1;
                }
                _ => return Err(at),
            }
        }
        Ok((spans, to, new))
    }
}

/// The fields of a file, the new place of each that it had, and the
/// instances that came with what they join.
type Filled = (Vec<Span>, Vec<Option<usize>>, Vec<usize>);

fn other(way: &[Way], is: &Put, root: Item<'_>) -> Vec<Other> {
    let mut path = String::new();
    let mut item = Some(root);
    for step in way {
        (path, item) = match step {
            Way::Nth(nth) => (
                format!("{path}[{nth}]"),
                item.and_then(|item| item.nth(*nth)),
            ),
            Way::Field(name) => (join(&path, name), item.and_then(|item| item.get(name))),
        };
    }
    let given = Given::new(is).expect("values that were written");
    let Some(item) = item else {
        let (given, is) = (super::same::short(is), "nothing".into());
        return vec![Other { path, given, is }];
    };
    // What follows from others may not be given, in a structure: all the
    // values alone are told.
    let is_alone = |at: &At| !matches!(given.get(*at), Some(Put::Map(_) | Put::List(_)));
    let mut same = Same {
        given: &given,
        follow: (0..given.how_many() as At).filter(is_alone).collect(),
        others: Vec::new(),
    };
    let is_same = same.look(item);
    let mut others = same.others;
    others.extend(is_same.err().map(|one| *one));
    for one in &mut others {
        one.path = join(&path, &one.path);
    }
    others
}

/// An element of a list, once some came and others went.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Entry {
    Was(usize),
    Gone(usize),
    /// What came by one of the swaps.
    New(usize),
}

/// A file while elements come and go.
struct Now<'d> {
    /// Nothing before the first of them.
    file: Option<File>,
    data: Put,
    /// What the file that was read is worth.
    read: &'d Put,
    edits: BTreeMap<Leaf, Edit>,
    moves: Vec<Moved>,
    /// The elements of each list that has others, by its place in the file
    /// that was read.
    lists: HashMap<usize, Vec<Entry>>,
    /// The fields that came with a value, and what nobody gave.
    given: HashSet<usize>,
    free: Free,
    /// The texts that came.
    texts: Vec<usize>,
    came: Vec<Arrived<'d>>,
    /// The fields that came and whose relation is known not to hold: what
    /// they are, and what they should be.
    unheld: HashMap<Leaf, (String, String)>,
}

/// What came by one of the swaps.
struct Arrived<'d> {
    nth: usize,
    is: &'d Put,
    /// Its path when it was made, and what was then told of it.
    path: String,
    unsaid: Vec<Unsaid>,
    dropped: Vec<Dropped>,
}

/// Where fields come and go.
struct Where {
    /// The place among the fields of the first that goes, or before which
    /// they come.
    at: usize,
    gone: usize,
    /// The addresses of the bytes that go.
    place: Range<u64>,
}

fn given(path: &str, why: impl Into<String>) -> Refused {
    Refused::Given {
        path: path.into(),
        why: why.into(),
    }
}

fn no<T>(path: &str, why: impl Into<String>) -> Result<T, Refused> {
    Err(given(path, why))
}

/// The names that lead to a value.
fn path_of(way: &[Way]) -> String {
    way.iter().fold(String::new(), |path, step| match step {
        Way::Nth(nth) => format!("{path}[{nth}]"),
        Way::Field(name) => join(&path, name),
    })
}

/// What is refused of a file that others came in, by the places of the file
/// that was read: as it was for a field that is not in it.
fn as_read(refused: Refused, moves: &[Moved]) -> Result<Refused, Refused> {
    let back = |field: usize| {
        let mut moves = moves.iter().rev();
        moves.try_fold(field, |field, moved| moved.from(field))
    };
    match refused {
        Refused::Value { field, why } => match back(field) {
            Some(field) => Ok(Refused::Value { field, why }),
            None => Err(Refused::Value { field, why }),
        },
        Refused::Overlap { field } => match back(field) {
            Some(field) => Ok(Refused::Overlap { field }),
            None => Err(Refused::Overlap { field }),
        },
        refused => Err(refused),
    }
}

impl Writer<'_> {
    /// Where something comes or goes, by its path: `chunks[2]` for an element,
    /// or the place before it, `chunks[]` for the place after the last, and
    /// `ext.name` for a field, there or not.
    pub fn spot(&self, parsed: &Parsed, path: &str) -> Result<(Option<usize>, Spot), String> {
        if let Some((list, place)) = path
            .strip_suffix(']')
            .and_then(|start| start.rsplit_once('['))
        {
            if list.is_empty() {
                return Err("a path starts with a name".into());
            }
            let (list, number) = self.find(parsed, list)?;
            let count = match number {
                None => self.count(parsed, list),
                Some(_) => None,
            };
            let count = count.ok_or("no list has it")?;
            let nth = match place {
                "" => Some(count),
                place => {
                    let place: isize = place
                        .parse()
                        .map_err(|_| format!("not a place: [{place}]"))?;
                    match place < 0 {
                        true => count.checked_sub(place.unsigned_abs()),
                        false => Some(place as usize).filter(|nth| *nth <= count),
                    }
                }
            };
            let nth = nth.ok_or(format!("the list has {count} elements"))?;
            return Ok((Some(list), Spot::Nth(nth)));
        }
        // It is a path, whether something is there or not.
        steps(path)?;
        let (holder, name) = match path.rsplit_once('.') {
            Some((holder, name)) => (Some(self.find(parsed, holder)?), name),
            None => (None, path),
        };
        match holder {
            Some((_, Some(_))) => Err("no structure has it".into()),
            Some((holder, None)) => Ok((Some(holder), Spot::Field(name.into()))),
            None => Ok((None, Spot::Field(name.into()))),
        }
    }

    /// The text that a path leads into, `the file` when that is one: what it
    /// holds is in what the file is worth, `data`, and is no field.
    pub fn text_around(&self, parsed: &Parsed, data: &Put, path: &str) -> Option<String> {
        let (mut went, mut value) = (String::new(), data);
        // After the last is in the list too.
        let after = path.strip_suffix("[]").map(|list| format!("{list}[0]"));
        for step in steps(after.as_deref().unwrap_or(path)).ok()? {
            let held: Vec<String> = match value {
                Put::Map(items) => items.iter().map(|(name, _)| join(&went, name)).collect(),
                Put::List(items) if !items.is_empty() => vec![format!("{went}[0]")],
                _ => return None,
            };
            let holder = match went.is_empty() {
                true => None,
                false => Some(self.find(parsed, &went).ok()?.0),
            };
            let mut near = holder.into_iter().chain(kids(parsed, holder));
            let is_worth =
                |field: usize| matches!(self.reading(&parsed.spans[field]), Reading::Means(_));
            if near.any(is_worth) && held.iter().all(|one| self.find(parsed, one).is_err()) {
                return Some(match went.is_empty() {
                    true => "the file".into(),
                    false => went,
                });
            }
            value = match (value, &step) {
                (Put::Map(items), Step::Name(name)) => {
                    &items.iter().find(|(one, _)| one == name)?.1
                }
                (Put::List(items), Step::Place(place)) => {
                    let place = match *place < 0 {
                        true => items.len().checked_sub(place.unsigned_abs())?,
                        false => *place as usize,
                    };
                    items.get(place)?
                }
                _ => return None,
            };
            went = join(&went, &step.to_string());
        }
        None
    }

    /// How many elements a list has: nothing for what is none.
    fn count(&self, parsed: &Parsed, list: usize) -> Option<usize> {
        let span = &parsed.spans[list];
        match &self.lowered.fields[span.field as usize].reading {
            Reading::Array => Some(kids(parsed, Some(list)).len()),
            Reading::Column { of, .. } => Some((span.end - span.start) as usize / of.size()),
            _ => None,
        }
    }

    /// The file with these changes, once what goes has gone and what comes
    /// has come, and with what follows from all that. `data` is what the file
    /// is worth, as [`Writer::rest`] takes it. The places are those of the
    /// file that was read, for the changes and the swaps alike, and several
    /// elements that come before the same one come in the order that they are
    /// given.
    ///
    /// Who writes the file reads it again first: what came is to be worth what
    /// was given ([`Came::others`]).
    pub fn edit(
        &self,
        input: &[u8],
        parsed: &Parsed,
        data: &Put,
        changes: &[Change],
        swaps: &[Swap],
    ) -> Result<Edited, Box<Unmade>> {
        let mut was = self.was(input, parsed)?;
        let mut now = Now {
            file: None,
            data: data.clone(),
            read: data,
            edits: BTreeMap::new(),
            moves: Vec::new(),
            lists: HashMap::new(),
            given: HashSet::new(),
            free: Free::default(),
            texts: Vec::new(),
            came: Vec::new(),
            unheld: HashMap::new(),
        };
        if let Err((swap, why)) = self.apart(parsed, changes, swaps) {
            let path = path_of(&self.asked(parsed, swap));
            let (fields, why) = (parsed.clone(), why.into());
            let refused = Refused::Given { path, why };
            return Err(Box::new(Unmade { refused, fields }));
        }
        for Change { field, number, to } in changes {
            if let Some(value) = self
                .ways(parsed, Some(*field), *number)
                .and_then(|way| value_at(&mut now.data, &way))
            {
                *value = to.clone();
            }
            let edit = Edit::new(to.clone(), super::By::Hand);
            now.edits.insert((*field, *number), edit);
        }
        for (nth, swap) in swaps.iter().enumerate() {
            let file = now.file.take();
            let (bytes, fields) = match &file {
                Some((bytes, fields)) => (&bytes[..], fields),
                None => (input, parsed),
            };
            let (next, moved) = match self.swap((bytes, fields), parsed, &mut now, (nth, swap)) {
                Ok(next) => next,
                Err(refused) => {
                    let as_read = as_read(refused, &now.moves);
                    let (refused, fields) = match as_read {
                        Ok(refused) => (refused, parsed.clone()),
                        Err(refused) => (refused, fields.clone()),
                    };
                    return Err(Box::new(Unmade { refused, fields }));
                }
            };
            was = was.moved(&moved);
            // What it is in was found where it is: nothing before it moved.
            let holder = swap.holder.and_then(|holder| {
                let mut moves = now.moves.iter();
                moves.try_fold(holder, |field, moved| moved.to(field))
            });
            was.swapped.extend(holder);
            now.file = Some(next);
            now.moves.push(moved);
        }
        let (bytes, fields) = match &now.file {
            Some((bytes, fields)) => (&bytes[..], fields),
            None => (input, parsed),
        };
        if !now.unheld.is_empty() {
            let mut all = self.seen((bytes, fields), Looked::RELATED).not_held().1;
            all.retain(|(one, _)| {
                let known = now.unheld.get(&(one.field, one.number));
                let is = |put: &Result<Put, String>| put.as_ref().ok().map(sums::said);
                known.is_some_and(|(was, wanted)| {
                    is(&one.is).as_ref() == Some(was) && is(&one.wanted).as_ref() == Some(wanted)
                })
            });
            was.knows(all);
        }
        let edits = std::mem::take(&mut now.edits);
        let kept = |field: usize| now.given.contains(&field);
        let mut swapped = was.swapped.clone();
        let settled = self.settled((bytes, fields), edits, true, was, (&kept, &now.free));
        let (settled, moves) = settled?;
        for moved in &moves {
            now.free.moved(moved);
            moved.fields(&mut now.texts);
            swapped = swapped.iter().filter_map(|one| moved.to(*one)).collect();
        }
        let mut written = settled.written(|| (bytes.to_vec(), fields.clone()));
        now.moves.extend(moves);
        let to = |field: usize| (now.moves.iter()).try_fold(field, |field, moved| moved.to(field));
        let known = changes.iter().filter_map(|one| to(one.field));
        let mut known: BTreeSet<usize> = known.chain(written.followed.iter().copied()).collect();
        let lists = now.lists.keys().filter_map(|list| to(*list));
        let others = known.iter().copied().chain(lists).collect();
        let others = self.others((input, parsed), to, &others, &written);
        // Those that an instance joins follow from what is another in it.
        let changed = known.iter().copied().chain(swapped);
        known.extend(self.joined_for(&written, changed));
        let is_shared = |field: &usize| {
            let (fields, spans) = (&written.fields, &written.fields.spans);
            let is = |other: &usize| layout::share(fields, &spans[*field], &spans[*other]);
            known.iter().any(is)
        };
        if let Some(field) = others.iter().find(|field| !is_shared(field)) {
            let refused = Refused::Overlap { field: *field };
            let fields = written.fields;
            return Err(Box::new(Unmade { refused, fields }));
        }
        written.followed.extend(others);
        // What nobody gave is told with what followed: it is worked out too.
        written.followed.extend(&now.free.fields);
        written.followed.sort_unstable();
        written.followed.dedup();
        written.recoded = self.recoded((input, parsed), to, &written);
        let mut edited = Edited {
            written,
            unsaid: Vec::new(),
            dropped: Vec::new(),
            came: Came {
                all: Vec::new(),
                texts: std::mem::take(&mut now.texts),
            },
        };
        for one in std::mem::take(&mut now.came) {
            let way = self.way_now(&edited.written.fields, &now, &swaps[one.nth], one.nth);
            let Some(way) = way else {
                let path = path_of(&self.asked(parsed, &swaps[one.nth]));
                let refused = given(&path, "it is not where it was put");
                let fields = edited.written.fields;
                return Err(Box::new(Unmade { refused, fields }));
            };
            let path = path_of(&way);
            let renamed = |old: String| match old.strip_prefix(&one.path) {
                Some(rest) => format!("{path}{rest}"),
                None => old,
            };
            edited
                .unsaid
                .extend(one.unsaid.into_iter().map(|of| Unsaid {
                    path: renamed(of.path),
                    ..of
                }));
            edited
                .dropped
                .extend(one.dropped.into_iter().map(|of| Dropped {
                    path: renamed(of.path),
                    ..of
                }));
            edited.came.all.push((way, one.is.clone()));
        }
        Ok(edited)
    }

    /// The fields that stayed and whose bytes are others, though nobody asked
    /// for that and nothing makes it follow: in a file that is sound, those
    /// that read bytes which are also of a field that is another. `to` gives
    /// the place of a field in the file that was written, and `known` the
    /// places there of those that are others.
    pub(super) fn others(
        &self,
        (input, parsed): (&[u8], &Parsed),
        to: impl Fn(usize) -> Option<usize>,
        known: &BTreeSet<usize>,
        written: &Written,
    ) -> Vec<usize> {
        let is_other = |old: usize| {
            let span = &parsed.spans[old];
            let holds = matches!(self.reading(span), Reading::Structure | Reading::Array);
            if holds || span.inside > 0 || self.is_number(span) {
                return None;
            }
            let new = to(old).filter(|new| !known.contains(new))?;
            let now = &written.fields.spans[new];
            let now = written.fields.bytes(&written.bytes, now);
            let was = parsed.bytes(input, span);
            (!self.is_alike(span, was, now)).then_some(new)
        };
        (0..parsed.spans.len()).filter_map(is_other).collect()
    }

    /// Whether a field that was read is worth the same with other bytes.
    pub(super) fn is_alike(&self, span: &Span, was: Option<&[u8]>, now: Option<&[u8]>) -> bool {
        match *self.reading(span) {
            Reading::Bits {
                taken,
                width,
                order,
            } => {
                let bits = |bytes: Option<&[u8]>| bits(bytes?, taken, width, order).ok();
                bits(was) == bits(now)
            }
            _ => was == now,
        }
    }

    /// The way to what came by one of the swaps, once all is done.
    fn way_now(
        &self,
        parsed: &Parsed,
        now: &Now<'_>,
        Swap { holder, spot, .. }: &Swap,
        nth: usize,
    ) -> Option<Vec<Way>> {
        let last = match spot {
            Spot::Field(name) => Way::Field(name.clone()),
            Spot::Nth(_) => {
                let entries = now.lists.get(&(*holder)?)?;
                let place = entries.iter().position(|one| *one == Entry::New(nth))?;
                Way::Nth(there(&entries[..place]))
            }
        };
        let holder = match holder {
            None => None,
            Some(field) => {
                let mut moves = now.moves.iter();
                Some(moves.try_fold(*field, |field, moved: &Moved| moved.to(field))?)
            }
        };
        let mut way = self.ways(parsed, holder, None)?;
        way.push(last);
        Some(way)
    }

    /// The way to what comes or goes, in the file that was read.
    fn asked(&self, parsed: &Parsed, swap: &Swap) -> Vec<Way> {
        let mut way = self.ways(parsed, swap.holder, None).unwrap_or_default();
        way.push(match &swap.spot {
            Spot::Nth(nth) => Way::Nth(*nth),
            Spot::Field(name) => Way::Field(name.clone()),
        });
        way
    }

    /// Refuses to do something in what goes, whichever is given first.
    fn apart<'s>(
        &self,
        parsed: &Parsed,
        changes: &[Change],
        swaps: &'s [Swap],
    ) -> Result<(), (&'s Swap, &'static str)> {
        for (nth, swap) in swaps.iter().enumerate().filter(|(_, swap)| swap.goes) {
            let held = kids(parsed, swap.holder);
            let is_named = |kid: &usize, name: &str| {
                self.lowered.fields[parsed.spans[*kid].field as usize].name == name
            };
            let mut column = None;
            let first = match (&swap.spot, swap.holder) {
                (Spot::Nth(at), Some(list)) if held.is_empty() => {
                    column = Some((list, Some(*at)));
                    None
                }
                (Spot::Nth(at), _) => held.get(*at).copied(),
                (Spot::Field(name), _) => held.into_iter().find(|kid| is_named(kid, name)),
            };
            let gone = first.map_or(0..0, |first| {
                first..first + 1 + parsed.spans[first].inside as usize
            });
            let is_in =
                |one: &Change| gone.contains(&one.field) || column == Some((one.field, one.number));
            if changes.iter().any(is_in) {
                return Err((
                    swap,
                    "it is taken out or is another, and a value of it is changed",
                ));
            }
            for (other, one) in swaps.iter().enumerate() {
                if one.holder.is_some_and(|holder| gone.contains(&holder)) {
                    return Err((one, "what it is in is taken out, or is another"));
                }
                let is_same = (one.holder, &one.spot) == (swap.holder, &swap.spot);
                if other > nth && one.goes && is_same {
                    return Err((one, "it is taken out twice, or is another too"));
                }
            }
        }
        Ok(())
    }

    /// Makes one thing come, or go, in the file as it is now: `parsed` is what
    /// was read.
    fn swap<'d>(
        &self,
        (bytes, fields): (&[u8], &Parsed),
        parsed: &Parsed,
        now: &mut Now<'d>,
        (nth, swap): (usize, &'d Swap),
    ) -> Result<(File, Moved), Refused> {
        let asked = path_of(&self.asked(parsed, swap));
        if self.is_text() {
            return no(&asked, "the file is a text, which is given whole");
        }
        if let Some(text) = self.text_around(parsed, now.read, &asked) {
            return no(&asked, format!("{text} is a text, which is given whole"));
        }
        let was = swap.holder;
        let holder = match was {
            None => None,
            Some(field) => {
                let mut moves = now.moves.iter();
                match moves.try_fold(field, |field, moved| moved.to(field)) {
                    Some(to) => Some(to),
                    None => return no(&asked, "what it is in is not there"),
                }
            }
        };
        let mut way = self.ways(fields, holder, None).unwrap_or_default();
        let mut nth_of = 0;
        let (at, column) = match &swap.spot {
            Spot::Nth(place) => {
                let Some(list) = holder else {
                    return no(&asked, "only a list has elements");
                };
                let count = self.count(parsed, was.unwrap_or_default()).unwrap_or(0);
                let entries = now
                    .lists
                    .entry(was.unwrap_or_default())
                    .or_insert_with(|| (0..count).map(Entry::Was).collect());
                let place = entry(entries, *place, count, swap.goes)
                    .ok_or_else(|| given(&asked, format!("the list has {count} elements")))?;
                let nth_now = there(&entries[..place]);
                nth_of = nth_now;
                if swap.goes
                    && let Entry::Was(old) = entries[place]
                {
                    entries[place] = Entry::Gone(old);
                }
                if swap.comes.is_some() {
                    entries.insert(place, Entry::New(nth));
                }
                way.push(Way::Nth(nth_now));
                self.of_element(bytes, fields, (list, nth_now), swap.goes)?
            }
            Spot::Field(name) => {
                way.push(Way::Field(name.clone()));
                let at = self.of_field((bytes, fields), (holder, name), swap, &asked)?;
                (at, None)
            }
        };
        self.stands_alone(fields, &at, holder, swap.comes.is_some())?;
        put_in(&mut now.data, &way, swap);
        let (mut made, mut unheld) = (None, HashMap::new());
        if let Some(Comes { is, left }) = &swap.comes {
            let steps = places(&now.data, &way);
            let mut beside = Left::default();
            *beside.at(&steps) = left.clone();
            let stream = layout::stream_of(fields, at.place.start);
            let from = (at.place.start - layout::start_of(fields, stream)) as usize;
            let here = Here {
                steps: &steps,
                at: from,
                left: &beside,
            };
            let path = path_of(&way);
            let mut one = make::placed(self, &now.data, &here).map_err(|why| match why {
                Refused::Given { path: old, why } => Refused::Given {
                    path: match old.strip_prefix(&path) {
                        Some(rest) => format!("{asked}{rest}"),
                        None => old,
                    },
                    why,
                },
                why => why,
            })?;
            now.came.push(Arrived {
                nth,
                is,
                path,
                unsaid: one.unsaid.take().into_iter().collect(),
                dropped: std::mem::take(&mut one.dropped),
            });
            unheld = given_unheld(&now.data, &beside, &one.given)
                .into_iter()
                .map(|((field, number), both)| ((at.at + field, number), both.clone()))
                .collect();
            made = Some(one);
        }
        let (mut new, mut spans, mut streams) = (Vec::new(), Vec::new(), Vec::new());
        if let Some(made) = &mut made {
            new = std::mem::take(&mut made.bytes);
            spans = std::mem::take(&mut made.fields.spans);
            streams = std::mem::take(&mut made.fields.streams);
        }
        if let (Some(first), true) = (spans.first(), at.at > 0) {
            self.starts_a_byte(fields, at.at - 1, &spans, first)?;
        }
        let moved = Moved {
            at: at.at,
            gone: at.gone,
            come: spans.len(),
            like: None,
        };
        let splice = Splice {
            holder,
            at: column.unwrap_or(at.at),
            gone: at.gone,
            place: at.place,
            bytes: new,
            spans,
            streams,
        };
        let next = self.spliced(bytes, fields, splice)?;
        now.edits = moved.leaves(std::mem::take(&mut now.edits));
        now.unheld = moved.leaves(std::mem::take(&mut now.unheld));
        now.unheld.extend(unheld);
        if let Some(array) = column {
            renumbered(
                &mut now.edits,
                array,
                nth_of,
                (swap.goes, swap.comes.is_some()),
            );
        }
        let to = |all: &mut HashSet<usize>| {
            *all = all.iter().filter_map(|field| moved.to(*field)).collect();
        };
        to(&mut now.given);
        now.free.moved(&moved);
        moved.fields(&mut now.texts);
        if let Some(made) = made {
            let given = made.given.iter().enumerate();
            let given = given.filter_map(|(field, value)| value.map(|_| at.at + field));
            now.given.extend(given);
            now.free
                .fields
                .extend(made.free.iter().map(|field| at.at + field));
            let lists = made.lists.iter().map(|field| at.at + field);
            now.free.lists.extend(lists);
            now.texts
                .extend(made.texts.iter().map(|field| at.at + field));
            now.texts.sort_unstable();
        }
        Ok((next, moved))
    }

    /// The names and the places that lead to a field, or to one of its
    /// numbers.
    fn ways(
        &self,
        parsed: &Parsed,
        field: Option<usize>,
        number: Option<usize>,
    ) -> Option<Vec<Way>> {
        let mut way = Vec::new();
        let mut in_list = false;
        for one in field.map_or(Vec::new(), |field| parsed.path(field)) {
            let field = self.lowered.fields.get(one.field as usize)?;
            way.push(match in_list {
                true => Way::Nth(one.nth),
                false => Way::Field(field.name.clone()),
            });
            in_list = matches!(field.reading, Reading::Array);
        }
        way.extend(number.map(Way::Nth));
        Some(way)
    }

    /// Where an element of a list is, or one that comes is to be: for an array
    /// of numbers that is one field, with that field.
    fn of_element(
        &self,
        input: &[u8],
        parsed: &Parsed,
        (list, nth): (usize, usize),
        goes: bool,
    ) -> Result<(Where, Option<usize>), Refused> {
        let span = parsed.spans[list];
        if let Reading::Column { of, .. } = &self.lowered.fields[span.field as usize].reading {
            let start = span.start + (nth * of.size()) as u64;
            let end = start + if goes { of.size() as u64 } else { 0 };
            let at = list + 1;
            let place = start..end;
            return Ok((Where { at, gone: 0, place }, Some(list)));
        }
        let held = kids(parsed, Some(list));
        let starts = self.look(input, parsed, |values, reads| {
            let start = |kid: &usize| Some(values.counted(*kid, reads[*kid].as_ref()?)?.start);
            let near = held.iter().skip(nth).take(2);
            near.map(start).collect::<Vec<Option<u64>>>()
        })?;
        let start = |nth: usize| match starts.get(nth) {
            Some(Some(start)) => Ok(*start),
            Some(None) => Err(Refused::Overlap { field: held[nth] }),
            None => Ok(span.end),
        };
        let at = held.get(nth).copied();
        let gone = match (at, goes) {
            (Some(at), true) => 1 + parsed.spans[at].inside as usize,
            _ => 0,
        };
        let end = start(usize::from(goes))?;
        let place = start(0)?..end;
        let at = at.unwrap_or(list + 1 + span.inside as usize);
        Ok((Where { at, gone, place }, None))
    }

    /// Where a field of a structure is, or is to be.
    fn of_field(
        &self,
        (input, parsed): (&[u8], &Parsed),
        (holder, name): (Option<usize>, &str),
        swap: &Swap,
        asked: &str,
    ) -> Result<Where, Refused> {
        let held = kids(parsed, holder);
        let is_there = held.iter().copied().find(|kid| {
            let field = &self.lowered.fields[parsed.spans[*kid].field as usize];
            field.name == name && !matches!(field.reading, Reading::LeftOut(_))
        });
        match (is_there, swap.goes) {
            (Some(_), false) => return no(asked, "it is there already"),
            (None, true) => return no(asked, "it is not there"),
            _ => {}
        }
        let is_structure = |holder: usize| {
            let reading = self.reading(&parsed.spans[holder]);
            matches!(reading, Reading::Structure)
        };
        if !holder.is_none_or(is_structure) {
            return no(asked, "only a structure has fields");
        }
        self.look(input, parsed, |values, reads| {
            let by = holder.map_or(FIRST, |holder| holder as At + 1);
            if let Some(why) = holder.and_then(|holder| untyped(parsed, values, reads, holder)) {
                let of = path_of(&self.ways(parsed, holder, None).unwrap_or_default());
                return no(asked, format!("the type of {of} is not known{why}"));
            }
            let (ty, of) = values.type_at(by);
            let mut all = 0..of.seq.len() + of.instances.len();
            let Some(place) = all.find(|place| values.name_at(ty, *place) == name) else {
                return no(asked, "the description has no such field");
            };
            let Some(slot) = values.slot(by, place) else {
                return no(asked, "the description works it out");
            };
            if place >= of.seq.len() {
                return no(
                    asked,
                    "it stands at a position, and only what stands in its place is added \
                           or taken out",
                );
            }
            if slot.attr().cond.is_none() && swap.comes.is_none() {
                return no(asked, "it has no condition: it is always there");
            }
            // Those of the sequence, in its order, each with its bytes.
            let mut all: Vec<(usize, usize, Range<u64>)> = Vec::new();
            for kid in held {
                if let Some(read) = &reads[kid]
                    && read.place() < of.seq.len()
                {
                    let taken = values.counted(kid, read);
                    let taken = taken.ok_or(Refused::Overlap { field: kid })?;
                    let end = self.ended((input, parsed), taken.end, read);
                    all.push((kid, read.place(), taken.start..end));
                }
            }
            let after = all.partition_point(|(_, one, _)| *one < place);
            let past = |kid: usize| kid + 1 + parsed.spans[kid].inside as usize;
            // Where the fields before it end.
            let (at, end) = match after.checked_sub(1).map(|before| &all[before]) {
                Some((kid, _, taken)) => (past(*kid), taken.end),
                None => match holder {
                    Some(holder) => (holder + 1, parsed.spans[holder].start),
                    None => (0, 0),
                },
            };
            let (at, first) = match all.get(after) {
                Some((kid, _, taken)) => (*kid, taken.start),
                None => (at, end),
            };
            let (gone, last) = match (swap.goes, all.get(after), all.get(after + 1)) {
                (false, ..) | (_, None, _) => (0, first),
                (true, Some(_), Some((_, _, taken))) => (past(at) - at, taken.start),
                (true, Some((_, _, taken)), None) => (past(at) - at, taken.end),
            };
            Ok(Where {
                at,
                gone,
                place: first..last,
            })
        })?
    }

    /// The end of a field, with what ends it.
    fn ended(&self, (input, parsed): (&[u8], &Parsed), end: u64, read: &Read<'_>) -> u64 {
        let attr = read.attr();
        if read.array {
            return end;
        }
        let Some((byte, width)) = ender(attr) else {
            return end;
        };
        let stream = layout::stream_of(parsed, end);
        let at = (end - layout::start_of(parsed, stream)) as usize;
        let bytes = layout::bytes_of(input, parsed, stream);
        match bytes.get(at..at + width) {
            Some(there) if there.iter().all(|one| *one == byte) => end + width as u64,
            _ => end,
        }
    }

    /// Refuses what has bytes that others have too, or that stands in several
    /// places.
    fn stands_alone(
        &self,
        parsed: &Parsed,
        at: &Where,
        holder: Option<usize>,
        comes: bool,
    ) -> Result<(), Refused> {
        let Where { at, gone, place } = at;
        let gone = *at..at + gone;
        let has_place =
            |span: &Span| !matches!(self.reading(span), Reading::Worth(_) | Reading::LeftOut(_));
        let stream = layout::stream_of(parsed, place.start);
        for (field, span) in parsed.spans.iter().enumerate() {
            if !has_place(span) {
                continue;
            }
            if gone.contains(&field) {
                // What it joins goes with it, and stands nowhere else.
                if self.made_for(parsed, span).is_some() {
                    continue;
                }
                let (mut from, mut to) = (span.start, span.end);
                while layout::stream_of(parsed, from) != stream {
                    let Some(read) = layout::stream_of(parsed, from).checked_sub(1) else {
                        break;
                    };
                    let read = &parsed.streams[read];
                    (from, to) = (read.read.start, read.read.end);
                }
                let is_out = from < place.start || to > place.end;
                if is_out && matches!(self.reading(span), Reading::Bits { .. }) {
                    return Err(Refused::Overlap { field });
                }
                if is_out {
                    return Err(Refused::Value {
                        field,
                        why: "it stands elsewhere than what holds it, which cannot go".into(),
                    });
                }
                continue;
            }
            let is_around = holder
                .is_some_and(|holder| (field..=field + span.inside as usize).contains(&holder));
            let is_apart = span.end <= place.start || place.end <= span.start;
            let is_whole = span.start <= place.start && place.end <= span.end;
            let is_all = span.start == place.start && place.end == span.end;
            // What holds others may hold it too, by another way.
            let holds = matches!(self.reading(span), Reading::Structure | Reading::Array);
            let is_fine =
                is_around || is_apart || holds && is_whole && (place.is_empty() || !is_all);
            if !is_fine {
                return Err(Refused::Overlap { field });
            }
        }
        // Bits go on from those before them.
        let next = (gone.end..parsed.spans.len()).find(|field| {
            let span = &parsed.spans[*field];
            has_place(span) && span.inside == 0 && !matches!(self.reading(span), Reading::Array)
        });
        if let Some(field) = next
            && let Reading::Bits { taken: 1.., .. } = self.reading(&parsed.spans[field])
            && (comes || !gone.is_empty())
            && parsed.spans[field].start + 1 >= place.start
            && parsed.spans[field].start <= place.end
        {
            return Err(Refused::Overlap { field });
        }
        Ok(())
    }

    pub(super) fn reading(&self, span: &Span) -> &Reading {
        &self.lowered.fields[span.field as usize].reading
    }

    /// Refuses bits that would go on from others, which left a byte
    /// unfinished.
    fn starts_a_byte(
        &self,
        parsed: &Parsed,
        before: usize,
        spans: &[Span],
        first: &Span,
    ) -> Result<(), Refused> {
        let leaf = spans.iter().find(|span| span.inside == 0).unwrap_or(first);
        let is_bits = matches!(self.reading(leaf), Reading::Bits { .. });
        let Reading::Bits { taken, width, .. } = self.reading(&parsed.spans[before]) else {
            return Ok(());
        };
        match is_bits && (u32::from(*taken) + u32::from(*width)) % 8 != 0 {
            true => Err(Refused::Overlap { field: before }),
            false => Ok(()),
        }
    }
}

/// The byte that ends a field and that is not in it, and how many times.
fn ender(attr: &Attr) -> Option<(u8, usize)> {
    let (encoding, zero_ended) = match &attr.what {
        What::Str {
            encoding,
            zero_ended,
        } => (encoding.as_deref(), *zero_ended),
        _ => (None, false),
    };
    let byte = match &attr.extent {
        Some(Extent::Terminated(ender)) if ender.consume && !ender.include => ender.byte,
        None if zero_ended => 0,
        _ => return None,
    };
    Some((byte, ender_width(byte, encoding, zero_ended).into()))
}

/// Why the type of a structure of the file is not known, where it is not:
/// what it is was not found when the file was looked at, for another reason
/// than the steps, and neither is which fields it may have. It is asked for
/// again, as the field that it is in what holds it, which says why: that
/// comes after a colon.
fn untyped<'v>(
    parsed: &Parsed,
    values: &Values<'v, Spans<'v>>,
    reads: &[Option<Read<'v>>],
    field: usize,
) -> Option<String> {
    let around = |field: usize| {
        let holds = |one: &usize| one + parsed.spans[*one].inside as usize >= field;
        (0..field).rev().find(holds)
    };
    // An element is the field that its list is, in what holds the list.
    let is_list = |one: &usize| reads[*one].is_some_and(|read| read.array);
    let (within, nth) = match around(field).filter(is_list) {
        Some(list) => {
            let held = kids(parsed, Some(list));
            (around(list), held.iter().position(|kid| *kid == field))
        }
        None => (around(field), None),
    };
    let within = within.map_or(FIRST, |within| within as At + 1);
    let Some(slot) = reads[field].and_then(|read| values.slot(within, read.place())) else {
        return Some(String::new());
    };
    let slot = nth.map_or(slot, |nth| slot.element(nth));
    let known = values.opened(field as At + 1, slot);
    known.err().map(|why| format!(": {why}"))
}

/// The fields right in one, or those of the first structure.
fn kids(parsed: &Parsed, holder: Option<usize>) -> Vec<usize> {
    let (mut next, end) = match holder {
        Some(holder) => {
            let inside = parsed.spans[holder].inside as usize;
            (holder + 1, holder + 1 + inside)
        }
        None => (0, parsed.spans.len()),
    };
    let mut all = Vec::new();
    while next < end {
        all.push(next);
        next += 1 + parsed.spans[next].inside as usize;
    }
    all
}

/// Where among the entries of a list a place of the file that was read is.
fn entry(entries: &[Entry], place: usize, count: usize, goes: bool) -> Option<usize> {
    if place == count && !goes {
        return Some(entries.len());
    }
    let is_it = |one: &Entry| matches!(one, Entry::Was(at) | Entry::Gone(at) if *at == place);
    entries.iter().position(is_it)
}

/// How many of these are there now.
fn there(entries: &[Entry]) -> usize {
    let gone = |one: &&Entry| matches!(one, Entry::Gone(_));
    entries.len() - entries.iter().filter(gone).count()
}

/// Gives the numbers of an array that were changed the places that they have
/// once one goes, or comes, or both.
fn renumbered(
    edits: &mut BTreeMap<Leaf, Edit>,
    array: usize,
    nth: usize,
    (goes, comes): (bool, bool),
) {
    let all = std::mem::take(edits).into_iter();
    *edits = all
        .map(|((field, number), edit)| {
            let number = number.map(|number| match field == array && number >= nth {
                true => number + usize::from(comes) - usize::from(goes),
                false => number,
            });
            ((field, number), edit)
        })
        .collect();
}

fn value_at<'d>(data: &'d mut Put, way: &[Way]) -> Option<&'d mut Put> {
    way.iter()
        .try_fold(data, |value, step| match (value, step) {
            (Put::List(items), Way::Nth(nth)) => items.get_mut(*nth),
            (Put::Map(items), Way::Field(name)) => {
                let found = items.iter_mut().find(|(one, _)| one == name);
                found.map(|(_, value)| value)
            }
            _ => None,
        })
}

/// Makes a value come or go among those of the file.
fn put_in(data: &mut Put, way: &[Way], swap: &Swap) {
    let Some((last, holder)) = way.split_last() else {
        return;
    };
    let comes = swap.comes.as_ref().map(|comes| comes.is.clone());
    match (value_at(data, holder), last) {
        (Some(Put::List(items)), Way::Nth(nth)) => {
            let end = (*nth + usize::from(swap.goes)).min(items.len());
            items.splice((*nth).min(end)..end, comes);
        }
        (Some(Put::Map(items)), Way::Field(name)) => {
            items.retain(|(one, _)| one != name || !swap.goes);
            items.extend(comes.map(|value| (name.clone(), value)));
        }
        _ => {}
    }
}

/// The places that lead to a value, each among those that the one before
/// holds.
fn places(data: &Put, way: &[Way]) -> Vec<usize> {
    let mut value = data;
    let mut places = Vec::new();
    for step in way {
        let place = match (value, step) {
            (Put::List(_), Way::Nth(nth)) => Some(*nth),
            (Put::Map(items), Way::Field(name)) => items.iter().position(|(one, _)| one == name),
            _ => None,
        };
        let Some(place) = place else {
            break;
        };
        places.push(place);
        value = match value {
            Put::List(items) => &items[place],
            Put::Map(items) => &items[place].1,
            _ => break,
        };
    }
    places
}
