//! What a structure requires of a file, and nothing more: a [`Form`].
//!
//! A form is a set of files. It is less than the structure it comes from:
//! what it cannot say is left out, so that it reads every file the structure
//! reads and maybe others. That is the one direction that matters here: when
//! the form of a format is inside another ([`covers`]), so is the format.
//!
//! A form says fixed bytes and where they are, lengths and counts with what
//! they measure, repetitions, choices, strings that a byte ends, and the
//! bytes a text is made of. A field that refuses no file but one that is too
//! short is a gap.
//!
//! What is read at a position, as instances are, is said by a sequence of its
//! own, which starts again from the first byte: a file is one of the form
//! when each of its sequences reads it.

use std::cell::Cell;
use std::collections::{BTreeMap, BTreeSet};

use trame_core::plan::ByteSet;

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Item {
    /// Bytes that may be anything.
    Gap(Width),
    Lit(Vec<u8>),
    /// A whole number that a length or a count refers to. What is not said
    /// of it may be anything.
    Num {
        id: u32,
        width: Width,
        big: Big,
    },
    /// Bytes whose number is said; `body` reads the first of them.
    Sized {
        len: Len,
        body: Vec<Item>,
    },
    /// Up to this byte, and the byte itself.
    Term(u8),
    Rep {
        count: Count,
        body: Vec<Item>,
    },
    Opt(Vec<Item>),
    Choice(Vec<Vec<Item>>),
    /// What follows is read from this place of the file, before or after.
    /// It stands in a sequence or in one of its choices, and nowhere else.
    Seek(Place),
}

/// Where in a file. A place that is always the same is a gap that a sequence
/// starts with.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Place {
    /// After as many bytes as the number of this id says, and this much more.
    Field(u32, More),
    /// So many bytes before the end.
    End(u64),
}

/// How many bytes. A hole is a number that is not said, and is one: the same
/// each time it is read, in every file of one format.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Width {
    Is(u64),
    Hole(u32),
    /// Any number, another each time.
    Any,
}

/// The order of the bytes of a number: whether the first is the highest.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Big {
    Is(bool),
    Hole(u32),
    /// Either, another for each file.
    Any,
}

/// What is added to a number to make a length.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum More {
    Is(i64),
    Hole(u32),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Len {
    Const(u64),
    /// The number of this id, and this much more.
    Field(u32, More),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Count {
    Const(u64),
    Field(u32),
    /// To the end of the bytes it is in.
    End,
    /// Once at least.
    Some,
    Any,
}

/// The files that start with `items`, and with each of `also`, and hold no
/// byte out of `bytes`. The numbers of a sequence are its own; a hole is the
/// same in all of them.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Form {
    pub items: Vec<Item>,
    pub also: Vec<Vec<Item>>,
    pub bytes: ByteSet,
}

pub fn every_byte() -> ByteSet {
    ByteSet::EMPTY.inverted()
}

pub fn union(a: ByteSet, b: ByteSet) -> ByteSet {
    let held: Vec<u8> = (0..=255).filter(|&x| a.has(x) || b.has(x)).collect();
    ByteSet::of(&held)
}

impl Form {
    /// Every file.
    pub fn anything() -> Form {
        Form::new(Vec::new(), every_byte())
    }

    /// The form in its one way of being written.
    pub fn new(items: Vec<Item>, bytes: ByteSet) -> Form {
        Form::told(items, bytes).0
    }

    /// The same, and whether it is the same files: the last bytes of a file
    /// are not asked for when they may be anything, so that a file that is
    /// too short by them is one of the form.
    pub fn told(items: Vec<Item>, bytes: ByteSet) -> (Form, bool) {
        Form::of_all(vec![items], bytes)
    }

    /// The same, of files that each of these sequences reads.
    pub fn of_all(sequences: Vec<Vec<Item>>, bytes: ByteSet) -> (Form, bool) {
        let (mut all, mut same) = (Vec::new(), true);
        let mut names = Names::default();
        for mut items in sequences {
            loop {
                let mut used = Used::default();
                refs(&items, &mut used.numbers);
                let next = simple(items.clone(), true, &used);
                same &= !used.cut.get();
                if next == items {
                    break;
                }
                items = next;
            }
            names.numbers.clear();
            number(&mut items, &mut names);
            if !items.is_empty() && !all.contains(&items) {
                all.push(items);
            }
        }
        let mut all = all.into_iter();
        let (items, also) = (all.next().unwrap_or_default(), all.collect());
        (Form { items, also, bytes }, same)
    }

    /// Each sequence: one at least.
    pub fn sequences(&self) -> impl Iterator<Item = &Vec<Item>> {
        std::iter::once(&self.items).chain(&self.also)
    }

    pub fn is_anything(&self) -> bool {
        self.items.is_empty() && self.bytes == every_byte()
    }
}

/// What is known while a form is made simple.
#[derive(Default)]
struct Used {
    /// The numbers that lengths and counts refer to.
    numbers: BTreeSet<u32>,
    /// Whether bytes that a file must have were left out.
    cut: Cell<bool>,
}

/// The numbers that lengths and counts refer to.
fn refs(items: &[Item], used: &mut BTreeSet<u32>) {
    for item in items {
        match item {
            Item::Sized { len, body } => {
                if let Len::Field(id, _) = len {
                    used.insert(*id);
                }
                refs(body, used);
            }
            Item::Rep { count, body } => {
                if let Count::Field(id) = count {
                    used.insert(*id);
                }
                refs(body, used);
            }
            Item::Opt(body) => refs(body, used),
            Item::Choice(all) => all.iter().for_each(|one| refs(one, used)),
            Item::Seek(Place::Field(id, _)) => {
                used.insert(*id);
            }
            _ => {}
        }
    }
}

/// The new names of the numbers and of the holes.
#[derive(Default)]
struct Names {
    numbers: BTreeMap<u32, u32>,
    holes: BTreeMap<u32, u32>,
}

fn renamed(ids: &mut BTreeMap<u32, u32>, id: &mut u32) {
    let next = ids.len() as u32;
    *id = *ids.entry(*id).or_insert(next);
}

/// Numbers them anew, in the order they are met.
fn number(items: &mut [Item], names: &mut Names) {
    for item in items {
        match item {
            Item::Gap(Width::Hole(hole)) => renamed(&mut names.holes, hole),
            Item::Num { id, width, big } => {
                renamed(&mut names.numbers, id);
                if let Width::Hole(hole) = width {
                    renamed(&mut names.holes, hole);
                }
                if let Big::Hole(hole) = big {
                    renamed(&mut names.holes, hole);
                }
            }
            Item::Sized { len, body } => {
                if let Len::Field(id, more) = len {
                    renamed(&mut names.numbers, id);
                    if let More::Hole(hole) = more {
                        renamed(&mut names.holes, hole);
                    }
                }
                number(body, names);
            }
            Item::Rep { count, body } => {
                if let Count::Field(id) = count {
                    renamed(&mut names.numbers, id);
                }
                number(body, names);
            }
            Item::Seek(Place::Field(id, more)) => {
                renamed(&mut names.numbers, id);
                if let More::Hole(hole) = more {
                    renamed(&mut names.holes, hole);
                }
            }
            Item::Opt(body) => number(body, names),
            Item::Choice(all) => all.iter_mut().for_each(|one| number(one, names)),
            _ => {}
        }
    }
}

/// How many bytes an item takes: [`Width::Any`] when it is not always as many.
pub fn width(item: &Item) -> Width {
    match item {
        Item::Gap(width) | Item::Num { width, .. } => *width,
        Item::Lit(bytes) => Width::Is(bytes.len() as u64),
        Item::Sized {
            len: Len::Const(n), ..
        } => Width::Is(*n),
        // Whichever is read, when all take as many.
        Item::Choice(all) => {
            let sum = |one: &Vec<Item>| one.iter().map(fixed).sum::<Option<u64>>();
            let mut widths = all.iter().map(sum);
            match widths.next() {
                Some(Some(n)) if widths.all(|width| width == Some(n)) => Width::Is(n),
                _ => Width::Any,
            }
        }
        _ => Width::Any,
    }
}

/// The same, when it is a number that is said.
pub fn fixed(item: &Item) -> Option<u64> {
    match width(item) {
        Width::Is(n) => Some(n),
        _ => None,
    }
}

/// Whether an item may take no byte, whatever comes after it.
fn nullable(item: &Item) -> bool {
    let rep = |count: &Count| matches!(count, Count::Any | Count::End);
    match item {
        Item::Opt(_) => true,
        Item::Rep { count, .. } => rep(count),
        _ => false,
    }
}

/// The items with nothing in them that refuses no file. After `open` items
/// any byte may follow.
fn simple(items: Vec<Item>, open: bool, used: &Used) -> Vec<Item> {
    let mut out: Vec<Item> = Vec::new();
    for item in items {
        // Where the bytes before stop does not matter to what is read from
        // another place.
        if matches!(item, Item::Seek(_)) {
            while let Some(Item::Gap(width)) = out.last() {
                used.cut.set(used.cut.get() || *width != Width::Any);
                out.pop();
            }
        }
        for item in simple_one(item, used) {
            push(&mut out, item);
        }
    }
    if open {
        loop {
            let last = match out.last() {
                Some(Item::Seek(_)) => {
                    used.cut.set(true);
                    Vec::new()
                }
                Some(Item::Gap(width)) => {
                    used.cut.set(used.cut.get() || *width != Width::Any);
                    Vec::new()
                }
                Some(Item::Rep {
                    count: Count::Some,
                    body,
                }) => body.clone(),
                Some(Item::Rep {
                    count: Count::Any, ..
                })
                | Some(Item::Opt(_)) => Vec::new(),
                _ => break,
            };
            out.pop();
            last.into_iter().for_each(|item| push(&mut out, item));
        }
    }
    out
}

fn simple_one(item: Item, used: &Used) -> Vec<Item> {
    let any = || vec![Item::Gap(Width::Any)];
    match item {
        Item::Num { id, width, .. } if !used.numbers.contains(&id) => {
            vec![Item::Gap(width)]
        }
        Item::Sized { len, body } => {
            let body = simple(body, true, used);
            match (len, body.first()) {
                (Len::Const(n), None) => vec![Item::Gap(Width::Is(n))],
                (Len::Const(n), Some(Item::Lit(bytes))) if bytes.len() as u64 == n => body,
                _ => vec![Item::Sized { len, body }],
            }
        }
        Item::Rep { count, body } => {
            let body = simple(body, false, used);
            let gap = match body[..] {
                [] => return any(),
                [Item::Gap(width)] => Some(width),
                _ => None,
            };
            match (count, gap) {
                (Count::Const(0), _) => Vec::new(),
                (Count::Const(1), _) => body,
                (Count::Const(n), Some(Width::Is(width))) => {
                    vec![Item::Gap(
                        width.checked_mul(n).map_or(Width::Any, Width::Is),
                    )]
                }
                (Count::Const(_), Some(Width::Hole(hole))) => vec![Item::Gap(Width::Hole(hole))],
                (_, Some(Width::Any)) | (Count::Some | Count::Any, Some(_)) => any(),
                (Count::End, Some(Width::Is(1))) => any(),
                _ => vec![Item::Rep { count, body }],
            }
        }
        Item::Opt(body) => match simple(body, false, used) {
            body if body.is_empty() => body,
            body if matches!(body[..], [Item::Gap(_)]) => any(),
            body => vec![Item::Opt(body)],
        },
        Item::Choice(all) => {
            let all: BTreeSet<Vec<Item>> = all
                .into_iter()
                .map(|one| simple(one, false, used))
                .collect();
            let mut all: Vec<Vec<Item>> = all.into_iter().collect();
            if all.contains(&any()) {
                return any();
            }
            if all.first().is_some_and(Vec::is_empty) {
                all.remove(0);
                return match all.is_empty() {
                    true => Vec::new(),
                    false => simple_one(Item::Opt(vec![Item::Choice(all)]), used),
                };
            }
            match all.len() {
                0 => any(),
                1 => all.remove(0),
                _ if all.iter().all(|one| matches!(one[..], [Item::Gap(_)])) => any(),
                _ => vec![Item::Choice(all)],
            }
        }
        item => vec![item],
    }
}

/// Puts an item after others, joined with the last ones where the two say no
/// more than one.
fn push(out: &mut Vec<Item>, item: Item) {
    match item {
        Item::Gap(Width::Is(0)) => {}
        Item::Gap(Width::Any) => {
            while out
                .last()
                .is_some_and(|last| nullable(last) || matches!(last, Item::Gap(_)))
            {
                out.pop();
            }
            out.push(item);
        }
        Item::Gap(width) => match (out.last_mut(), width) {
            (Some(Item::Gap(Width::Is(before))), Width::Is(n)) => *before += n,
            // A hole and more bytes are a hole.
            (Some(Item::Gap(before @ Width::Is(_))), _) => *before = width,
            (Some(Item::Gap(_)), _) => {}
            _ => out.push(item),
        },
        Item::Lit(bytes) if bytes.is_empty() => {}
        Item::Lit(bytes) => match out.last_mut() {
            Some(Item::Lit(before)) => before.extend(bytes),
            _ => out.push(Item::Lit(bytes)),
        },
        // `n` bytes, then a number of bytes less `n`: both are the number.
        Item::Sized {
            len: Len::Field(id, More::Is(less)),
            body,
        } if less < 0 => match before(out, id, less.unsigned_abs()) {
            Some(mut inside) => {
                inside.extend(body);
                out.push(Item::Sized {
                    len: Len::Field(id, More::Is(0)),
                    body: inside,
                });
            }
            None => out.push(Item::Sized {
                len: Len::Field(id, More::Is(less)),
                body,
            }),
        },
        item if nullable(&item) && matches!(out.last(), Some(Item::Gap(Width::Any))) => {}
        item => out.push(item),
    }
}

/// Takes the last `n` bytes off the items, when they are fixed ones that
/// come after the number `id`.
fn before(out: &mut Vec<Item>, id: u32, n: u64) -> Option<Vec<Item>> {
    let (mut at, mut left) = (out.len(), n);
    while left > 0 {
        at = at.checked_sub(1)?;
        if matches!(out[at], Item::Num { id: own, .. } if own == id) {
            return None;
        }
        let width = fixed(&out[at])?;
        if width > left {
            let Item::Gap(_) = out[at] else { return None };
            out[at] = Item::Gap(Width::Is(width - left));
            out.insert(at + 1, Item::Gap(Width::Is(left)));
            at += 1;
            break;
        }
        left -= width;
    }
    Some(out.split_off(at))
}

/// What fills holes, by their number.
pub type Filled = BTreeMap<u32, i64>;

/// A form with its holes filled. One that nothing fills is left.
pub fn filled(form: &Form, holes: &Filled) -> Form {
    let mut all: Vec<Vec<Item>> = form.sequences().cloned().collect();
    all.iter_mut().for_each(|items| fill(items, holes));
    Form::of_all(all, form.bytes).0
}

fn fill(items: &mut [Item], holes: &Filled) {
    let wide = |width: &mut Width| {
        if let Width::Hole(hole) = width
            && let Some(n) = holes.get(hole)
        {
            *width = Width::Is(n.unsigned_abs());
        }
    };
    for item in items {
        match item {
            Item::Gap(width) => wide(width),
            Item::Num { width, big, .. } => {
                wide(width);
                if let Big::Hole(hole) = big {
                    *big = holes.get(hole).map_or(Big::Any, |n| Big::Is(*n == 1));
                }
            }
            Item::Sized { len, body } => {
                if let Len::Field(_, more @ More::Hole(_)) = len
                    && let More::Hole(hole) = more
                    && let Some(n) = holes.get(hole)
                {
                    *more = More::Is(*n);
                }
                fill(body, holes);
            }
            Item::Seek(Place::Field(_, more)) => {
                if let More::Hole(hole) = more
                    && let Some(n) = holes.get(hole)
                {
                    *more = More::Is(*n);
                }
            }
            Item::Rep { body, .. } | Item::Opt(body) => fill(body, holes),
            Item::Choice(all) => all.iter_mut().for_each(|one| fill(one, holes)),
            _ => {}
        }
    }
}

/// The search for whether a file is one of a form took too many steps.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct GaveUp;

/// Where a reading stands. `any`: here or anywhere after.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct At {
    pos: usize,
    any: bool,
    numbers: Vec<(u32, u64)>,
}

/// Whether a file is one of a form with no hole: see [`filled`].
pub fn reads(form: &Form, file: &[u8]) -> Result<bool, GaveUp> {
    if !file.iter().all(|&byte| form.bytes.has(byte)) {
        return Ok(false);
    }
    let start = At {
        pos: 0,
        any: false,
        numbers: Vec::new(),
    };
    for items in form.sequences() {
        let left = 4_000_000;
        let read = Reader { file, left }.items(items, vec![start.clone()], file.len())?;
        if read.is_empty() {
            return Ok(false);
        }
    }
    Ok(true)
}

struct Reader<'a> {
    file: &'a [u8],
    left: usize,
}

impl Reader<'_> {
    fn spend(&mut self, n: usize) -> Result<(), GaveUp> {
        self.left = self.left.checked_sub(n + 1).ok_or(GaveUp)?;
        Ok(())
    }

    /// Everywhere the items may end, from anywhere they may start.
    fn items(&mut self, items: &[Item], mut at: Vec<At>, end: usize) -> Result<Vec<At>, GaveUp> {
        for item in items {
            let mut next = BTreeSet::new();
            for start in at {
                self.spend(1)?;
                self.item(item, start, end, &mut next)?;
            }
            at = next.into_iter().collect();
            if at.is_empty() {
                break;
            }
        }
        Ok(at)
    }

    fn item(
        &mut self,
        item: &Item,
        at: At,
        end: usize,
        next: &mut BTreeSet<At>,
    ) -> Result<(), GaveUp> {
        let file = self.file;
        let moved = |pos: usize| At {
            pos,
            any: false,
            numbers: at.numbers.clone(),
        };
        match item {
            Item::Gap(Width::Any) => {
                next.insert(At { any: true, ..at });
                return Ok(());
            }
            Item::Gap(Width::Is(n)) => {
                let to = usize::try_from(*n).ok().and_then(|n| at.pos.checked_add(n));
                if let Some(pos) = to.filter(|&to| to <= end) {
                    next.insert(At { pos, ..at });
                }
                return Ok(());
            }
            Item::Lit(bytes) if at.any => {
                self.spend(end - at.pos)?;
                let found = file[at.pos..end].windows(bytes.len()).enumerate();
                let found = found.filter(|(_, held)| held == bytes);
                next.extend(found.map(|(i, _)| moved(at.pos + i + bytes.len())));
                return Ok(());
            }
            Item::Seek(place) => {
                let held = |id: u32| at.numbers.iter().rev().find(|(own, _)| *own == id);
                let to = match *place {
                    Place::Field(id, More::Is(more)) => {
                        held(id).and_then(|(_, n)| n.checked_add_signed(more))
                    }
                    Place::Field(_, More::Hole(_)) => None,
                    Place::End(n) => (file.len() as u64).checked_sub(n),
                };
                let to = to.and_then(|to| usize::try_from(to).ok());
                next.extend(to.filter(|&to| to <= end).map(moved));
                return Ok(());
            }
            // Read from each place in turn.
            _ if at.any => {
                for pos in at.pos..=end {
                    self.spend(1)?;
                    self.item(item, moved(pos), end, next)?;
                }
                return Ok(());
            }
            _ => {}
        }
        let number = |id: u32| {
            let held = at.numbers.iter().rev().find(|(own, _)| *own == id);
            held.map(|(_, value)| *value)
        };
        match item {
            Item::Gap(_) | Item::Seek(_) => {}
            Item::Lit(bytes) => {
                if file[at.pos..end].starts_with(bytes) {
                    next.insert(moved(at.pos + bytes.len()));
                }
            }
            Item::Num { id, width, big } => {
                for bytes in [1u8, 2, 4, 8] {
                    let Some(held) = file[at.pos..end].get(..usize::from(bytes)) else {
                        break;
                    };
                    if *width != Width::Is(u64::from(bytes)) {
                        continue;
                    }
                    for order in [true, false] {
                        if bytes > 1 && matches!(big, Big::Is(big) if *big != order) {
                            continue;
                        }
                        let add = |sum: u64, byte: &u8| sum << 8 | u64::from(*byte);
                        let value = match order {
                            true => held.iter().fold(0, add),
                            false => held.iter().rev().fold(0, add),
                        };
                        let mut to = moved(at.pos + held.len());
                        to.numbers.push((*id, value));
                        next.insert(to);
                    }
                }
            }
            Item::Sized { len, body } => {
                let len = match *len {
                    Len::Const(n) => Some(n),
                    Len::Field(id, More::Is(more)) => {
                        number(id).and_then(|n| n.checked_add_signed(more))
                    }
                    Len::Field(_, More::Hole(_)) => None,
                };
                let to = len
                    .and_then(|len| usize::try_from(len).ok())
                    .and_then(|len| at.pos.checked_add(len));
                if let Some(to) = to.filter(|&to| to <= end) {
                    // What was read inside may rule what follows.
                    let inside = self.items(body, vec![moved(at.pos)], to)?;
                    next.extend(inside.into_iter().map(|held| At {
                        pos: to,
                        any: false,
                        ..held
                    }));
                }
            }
            Item::Term(byte) => {
                let found = file[at.pos..end].iter().position(|held| held == byte);
                if let Some(found) = found {
                    self.spend(found)?;
                    next.insert(moved(at.pos + found + 1));
                }
            }
            Item::Opt(body) => {
                next.extend(self.items(body, vec![moved(at.pos)], end)?);
                next.insert(moved(at.pos));
            }
            Item::Choice(all) => {
                for one in all {
                    next.extend(self.items(one, vec![moved(at.pos)], end)?);
                }
            }
            Item::Rep { count, body } => {
                let times = match *count {
                    Count::Const(n) => Some(n),
                    Count::Field(id) => match number(id) {
                        Some(n) => Some(n),
                        None => return Ok(()),
                    },
                    _ => None,
                };
                let mut ends = BTreeSet::from([(at.pos, false)]);
                let mut seen = ends.clone();
                let mut done = 0;
                loop {
                    match count {
                        Count::End if ends.iter().any(|&(pos, any)| pos == end || any) => {
                            next.insert(moved(end));
                            return Ok(());
                        }
                        Count::Any => {
                            next.extend(ends.iter().map(|&(pos, any)| At { any, ..moved(pos) }))
                        }
                        _ if Some(done) == times => {
                            next.extend(ends.iter().map(|&(pos, any)| At { any, ..moved(pos) }));
                            return Ok(());
                        }
                        _ => {}
                    }
                    let starts = ends.iter().map(|&(pos, any)| At { any, ..moved(pos) });
                    let found = self.items(body, starts.collect(), end)?;
                    // One that reads nothing more than another is not read on.
                    ends = found.iter().map(|at| (at.pos, at.any)).collect();
                    // A turn that takes no byte is one too.
                    if *count == Count::Some {
                        next.extend(ends.iter().map(|&(pos, any)| At { any, ..moved(pos) }));
                    }
                    if times.is_none() {
                        ends.retain(|&end| seen.insert(end));
                    }
                    if ends.is_empty() {
                        return Ok(());
                    }
                    done += 1;
                }
            }
        }
        Ok(())
    }
}
