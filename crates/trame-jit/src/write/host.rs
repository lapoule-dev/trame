//! What generated code asks for while it writes.
//!
//! Each function takes the context that the code was handed, whose state is
//! that of the run ([`State`]), and does what it is asked with the writer of
//! the reference ([`Host`]). That one may come to a structure in its turn, and
//! run code again: nothing of the state is borrowed while it works.

use std::cell::UnsafeCell;
use std::mem::size_of;
use std::ptr::null_mut;

use trame_core::write::code::{Entered, Given, Host, Note, Places, Run, Stood};
use trame_core::write::writing::{Rule, Step};
use trame_core::write::{Put, Refused};

use super::emit::{
    Asks, Cell, Context, HAS_INSTANCES, IS_TOLD, NO_DIGITS, NOWHERE, Noted, REFUSED, Record, kind,
    tie,
};
use super::{Asked, Program};

/// How many bytes of a window are looked at at once, to know that no value
/// says them, and the most that one is given at first.
const LOOKED_AT: usize = 1 << 12;

/// How many words of records are made at once, at least.
const RECORDS: usize = 1 << 12;

/// The least room that a window is given.
const ROOM: usize = 1 << 8;

/// The most bytes of a value told in hexadecimal that are kept for the
/// expressions to come.
const TOLD: usize = 1 << 8;

/// How many fields there is room for at first.
const NOTES: usize = 1 << 8;

/// How many elements a list has whose cells wait until they are asked for.
const LONG: usize = 1 << 6;

type Structure = unsafe extern "C" fn(*mut Context, i64, i64, i64) -> i64;

/// The writer of one file.
pub(super) struct Running<'p> {
    state: Box<UnsafeCell<State<'p>>>,
}

/// What a run works with. Generated code reads and writes the context, and
/// the records that it was given the addresses of.
struct State<'p> {
    context: Context,
    program: &'p Program,
    /// Whether the values were looked at.
    is_ready: bool,
    cells: Vec<Cell>,
    /// The places of the elements of the lists that were looked at first, then
    /// of each that was left for later.
    items: Vec<u32>,
    late: Vec<Box<[u32]>>,
    /// The records, and how many words of the last piece are taken. A piece
    /// is never moved.
    pieces: Vec<Vec<u64>>,
    taken: usize,
    /// The records in the order they were made, and how many of them the
    /// reference knows the window of.
    records: Vec<*mut Record>,
    known: usize,
    noted: Vec<Noted>,
    /// The bytes of values that are told in hexadecimal, and that are short.
    /// None is moved.
    told: Vec<Box<[u8]>>,
    /// How long the window that is written was when the code was let into it,
    /// and where it was let in.
    long: usize,
    from: usize,
    /// The names of the last structure of each type, by the places of their
    /// fields: those of the next are most often the same.
    shapes: Vec<Vec<u32>>,
    refused: Option<Refused>,
    /// Where the last fields that the reference wrote ended: it may be in the
    /// middle of a byte, which the code knows nothing of.
    ended: Option<Stood>,
    asked: Asked,
}

/// Who the code runs for.
struct For<'h> {
    host: &'h mut dyn Host,
}

impl<'p> Running<'p> {
    pub fn new(program: &'p Program) -> Running<'p> {
        let asks = Asks {
            open,
            asked,
            element,
            instances,
            value,
            leaf,
            column,
            enter,
            leave,
            order,
            same,
            ascii,
            digits,
            more,
            ends,
            fill,
        };
        let context = Context {
            bytes: null_mut(),
            said: null_mut(),
            limit: 0,
            window: 0,
            long: -1,
            stands: -1,
            cells: null_mut(),
            noted: null_mut(),
            first: 0,
            next: 0,
            most: 0,
            asks,
            state: null_mut(),
            host: null_mut(),
        };
        Running {
            state: Box::new(UnsafeCell::new(State {
                context,
                program,
                is_ready: false,
                cells: Vec::new(),
                items: Vec::new(),
                late: Vec::new(),
                pieces: Vec::new(),
                taken: 0,
                records: Vec::new(),
                known: 0,
                noted: Vec::with_capacity(NOTES),
                told: Vec::new(),
                long: 0,
                from: 0,
                shapes: vec![Vec::new(); program.writing.rules.len()],
                refused: None,
                ended: None,
                asked: Asked::new(),
            })),
        }
    }
}

impl Drop for Running<'_> {
    fn drop(&mut self) {
        let state = self.state.get_mut();
        state.program.has_asked(std::mem::take(&mut state.asked));
    }
}

impl Run for Running<'_> {
    fn structure(&self, host: &mut dyn Host, one: Entered) -> Option<Result<Stood, Refused>> {
        // The code counts places in a signed word, and adds to them: one
        // that is past what that holds is left to the reference, which says
        // why nothing stands there.
        i64::try_from(one.stood.at).ok()?;
        let state = self.state.get();
        // SAFETY: the state is that of this run, which one thread has, and no
        // reference to it is alive: the functions below that call the host,
        // which calls this one, hold none meanwhile.
        let (record, code) = unsafe { (*state).enter(host, &one)? };
        let mut who = For { host };
        let who = &raw mut who;
        // SAFETY: as above. The context is put back as the code around this
        // one, if there is some, left it, but for what `resume` sets when it
        // goes on.
        unsafe {
            let outer = (*state).context.host;
            // The lifetime of what it points at is that of this call, and it
            // is taken away when it is over.
            (*state).context.host = who.cast();
            (*state).context.state = state.cast();
            let context = &raw mut (*state).context;
            (*state).resume(&mut *(*who).host, one.stood.window, one.stood.at);
            // The code of the type, which takes a record of that type. It
            // writes in the window up to the limit, reads the cells, the
            // lists and the records, which are not moved while the file is
            // written, and calls the functions below.
            let code = std::mem::transmute::<u64, Structure>(code);
            let node = one.node as i64;
            let end = code(context, record as i64, one.stood.at as i64, node);
            (*state).context.host = outer;
            if end < 0 {
                let why = (*state).refused.take();
                return Some(Err(why.unwrap_or(Refused::Endless)));
            }
            (*state).pause(&mut *(*who).host, end as usize);
            (*state).hand_over(&mut *(*who).host);
            let program: &Program = (*state).program;
            if program.writing.names_streams {
                (*state).place(&mut *(*who).host);
            }
            Some(Ok((*state).end(one.ty, one.stood.window, end as usize)))
        }
    }
}

/// The ways in which a value can be taken.
fn cell(value: &Put) -> Cell {
    let long = |long: usize| u32::try_from(long);
    let text = |text: &str, number: Option<(u32, i64)>| {
        let Ok(long) = long(text.len()) else {
            return Cell {
                kind: kind::OTHER,
                ..Cell::default()
            };
        };
        let (is, number) = number.unwrap_or_default();
        Cell {
            kind: kind::TEXT | is,
            long,
            word: text.as_ptr() as u64,
            number,
        }
    };
    match value {
        Put::Null => Cell::default(),
        Put::Int(number) => match i64::try_from(*number) {
            Ok(number) => Cell {
                kind: kind::INT,
                number,
                ..Cell::default()
            },
            Err(_) => Cell {
                kind: kind::OTHER,
                ..Cell::default()
            },
        },
        Put::Bool(truth) => Cell {
            kind: kind::BOOL,
            number: i64::from(*truth),
            ..Cell::default()
        },
        Put::Float(number) => {
            // A value says that one is no number, and not which of these.
            let number = if number.is_nan() { f64::NAN } else { *number };
            Cell {
                kind: kind::FLOAT,
                number: number.to_bits() as i64,
                ..Cell::default()
            }
        }
        Put::Bytes(bytes) => match long(bytes.len()) {
            Ok(long) => Cell {
                kind: kind::BYTES,
                long,
                word: bytes.as_ptr() as u64,
                ..Cell::default()
            },
            Err(_) => Cell {
                kind: kind::OTHER,
                ..Cell::default()
            },
        },
        Put::Str(is) => text(is, None),
        // As it is written: the field that takes it says what it is.
        Put::Said(is) | Put::Word(is) => text(
            is,
            match is.as_bytes().first() {
                Some(b'0'..=b'9' | b'-') if !is.starts_with("0x") => {
                    is.parse().ok().map(|number| (kind::INT, number))
                }
                Some(b't') if is == "true" => Some((kind::BOOL, 1)),
                Some(b'f') if is == "false" => Some((kind::BOOL, 0)),
                _ => None,
            },
        ),
        Put::List(items) => match long(items.len()) {
            Ok(long) => Cell {
                kind: kind::LIST,
                long,
                ..Cell::default()
            },
            Err(_) => Cell {
                kind: kind::OTHER,
                ..Cell::default()
            },
        },
        Put::Map(_) => Cell {
            kind: kind::MAP,
            ..Cell::default()
        },
    }
}

impl State<'_> {
    /// Looks at every value once, but for the elements of long lists that hold
    /// no others: most of these are columns, which are written with no cells.
    fn look(&mut self, host: &dyn Host) {
        let given = host.given();
        let (all, count) = (given.how_many(), given.alone());
        // There is room for all of them: they are moved no more.
        self.cells = Vec::with_capacity(all);
        let (mut lists, mut long, mut at) = (Vec::new(), 0, 0);
        while at < count {
            let is = given.get(at as u32).map_or(Cell::default(), cell);
            self.cells.resize(at, Cell::default());
            self.cells.push(is);
            if is.kind == kind::LIST {
                let held = given.held(at as u32);
                let next = (at + held.len()) as u32;
                if matches!(held, Places::Numbers(_)) {
                    self.cells[at].kind |= kind::LATE;
                // They follow it at once when they hold nothing.
                } else if held.len() >= LONG && held.get(held.len() - 1) == Some(next) {
                    self.cells[at].kind |= kind::LATE;
                    at += held.len();
                } else {
                    lists.push((at, long));
                    long += held.len();
                }
            }
            at += 1;
        }
        self.items = Vec::with_capacity(long);
        for (at, _) in &lists {
            self.items.extend(given.held(*at as u32).iter());
        }
        // They are moved no more.
        for (at, start) in lists {
            self.cells[at].word = self.items[start..].as_ptr() as u64;
        }
        // The bytes of these are given beside them.
        for at in host.spelled().into_iter().filter(|at| (*at as usize) < all) {
            self.reach(at);
            self.cells[at as usize].kind = kind::OTHER;
        }
        self.context.cells = self.cells.as_ptr();
        self.is_ready = true;
    }

    /// Has cells up to this one: those of the last long list are not there
    /// while nothing needs them.
    fn reach(&mut self, at: u32) {
        let count = self.cells.len().max(at as usize + 1);
        self.cells.resize(count, Cell::default());
    }

    /// Looks at the elements of a list that were left out.
    fn fill(&mut self, given: &Given<'_>, list: u32) {
        let items: Box<[u32]> = given.held(list).iter().collect();
        if let Some(last) = items.last() {
            self.reach(*last);
        }
        for at in &items {
            let own = &mut self.cells[*at as usize];
            // One whose bytes are given beside is told so already.
            if own.kind == 0 {
                *own = given.get(*at).map_or(Cell::default(), cell);
            }
        }
        let list = &mut self.cells[list as usize];
        (list.kind, list.word) = (kind::LIST, items.as_ptr() as u64);
        self.late.push(items);
    }

    /// The record of a structure that the reference comes to, which knows it
    /// already, and the code of its type.
    fn enter(&mut self, host: &mut dyn Host, one: &Entered) -> Option<(*mut Record, u64)> {
        if !self.is_ready {
            self.look(host);
        }
        let program = self.program;
        let code = program.ties[program.starts[one.ty] + tie::CODE];
        if code == 0 {
            return None;
        }
        let (mut by, mut place, mut index) = (null_mut(), 0, NOWHERE);
        if let Some((at, of, number)) = one.held {
            by = self.record_of(at);
            place = of as u32;
            index = match number {
                Some(number) => u32::try_from(number).ok()?,
                None => NOWHERE,
            };
        }
        let deep = u32::try_from(one.deep).ok()?;
        let window = one.stood.window as u32;
        let record = self.record(host.given(), one.ty, one.at, by)?;
        // SAFETY: it was just made, and is of a piece that is not moved.
        let made = unsafe { &mut *record };
        (made.place, made.index, made.deep) = (place, index, deep);
        made.window = window;
        made.flags |= IS_TOLD;
        self.computed(host, one.ty, one.at);
        Some((record, code))
    }

    /// The record of a structure that is written, or none.
    fn record_of(&self, at: u32) -> *mut Record {
        match self.cells.get(at as usize) {
            Some(cell) if cell.kind == kind::MAP => cell.word as *mut Record,
            _ => null_mut(),
        }
    }

    /// Makes the record of a structure: nothing when its value is no map, or
    /// has a name that its type does not have, or one twice.
    fn record(
        &mut self,
        given: &Given<'_>,
        ty: usize,
        at: u32,
        by: *mut Record,
    ) -> Option<*mut Record> {
        let rule = &self.program.writing.rules[ty];
        let Some(Put::Map(items)) = given.get(at) else {
            return None;
        };
        if self.cells.get(at as usize)?.kind != kind::MAP {
            return None;
        }
        let shape = &mut self.shapes[ty];
        let is_same = shape.len() == items.len()
            && (items.iter().zip(shape.iter()))
                .all(|((name, _), place)| rule.names[*place as usize].0 == *name);
        if !is_same {
            shape.clear();
            for (name, _) in items {
                let place = rule.names.iter().position(|(one, _)| one == name)?;
                let place = place as u32;
                if shape.contains(&place) {
                    shape.clear();
                    return None;
                }
                shape.push(place);
            }
        }
        // The parameters, the header, and four bytes for each field.
        let before = 2 * rule.body.params;
        let header = size_of::<Record>() / 8;
        let words = before + header + rule.body.places.div_ceil(2);
        if (self.pieces.last()).is_none_or(|last| last.len() - self.taken < words) {
            self.pieces.push(vec![0; words.max(RECORDS)]);
            self.taken = 0;
        }
        let piece = self.pieces.last_mut()?;
        let start = self.taken + before;
        self.taken += words;
        let here = &mut piece[start..];
        let mut has_instances = false;
        let first = rule.first_instance;
        for (place, value) in self.shapes[ty].iter().zip(given.held(at).iter()) {
            let place = rule.names[*place as usize].1;
            let cell = &self.cells[value as usize];
            if let (Some(place), true) = (place, cell.kind != 0) {
                has_instances |= place >= first;
                let word = &mut here[header + place / 2];
                // The first of two is the one that comes first in memory.
                let mut halves = word.to_ne_bytes();
                let half = 4 * (place % 2);
                halves[half..half + 4].copy_from_slice(&value.to_ne_bytes());
                *word = u64::from_ne_bytes(halves);
            }
        }
        let record = here.as_mut_ptr().cast::<Record>();
        let mut made = Record {
            tie: self.program.tie(ty),
            parent: 0,
            root: 0,
            by: by as u64,
            at,
            order: 0,
            flags: if has_instances { HAS_INSTANCES } else { 0 },
            window: 0,
            place: 0,
            index: NOWHERE,
            deep: 0,
            unused: 0,
            start: -1,
        };
        // SAFETY: a record that was made is of a piece that is not moved, and
        // only this function and the code write in it.
        let above = unsafe { by.as_ref() };
        let rules = &self.program.writing.rules;
        // The type that a record is of.
        let type_of = |one: &Record| self.type_of(one);
        match above {
            Some(above) if rules[type_of(above)].file == rule.file => {
                (made.parent, made.root) = (by as u64, above.root);
            }
            // It knows nothing of what holds it.
            _ if rule.is_first => made.root = record as u64,
            _ => {}
        }
        if let Some(chooses) = rule.chooses
            && chooses != ty
        {
            let mut next = above;
            while let Some(one) = next {
                if type_of(one) == chooses {
                    made.order = one.order;
                    break;
                }
                // SAFETY: as above.
                next = unsafe { (one.by as *const Record).as_ref() };
            }
        }
        // SAFETY: there are as many words as a record takes from there on,
        // which nothing else writes in.
        unsafe { record.write(made) };
        self.cells[at as usize].word = record as u64;
        self.records.push(record);
        Some(record)
    }

    fn type_of(&self, one: &Record) -> usize {
        // SAFETY: the tie of a record is that of a type of the program.
        unsafe { (one.tie as *const u64).add(tie::TYPE).read() as usize }
    }

    /// Tells the values that the description works out.
    fn computed(&self, host: &mut dyn Host, ty: usize, at: u32) {
        let rule = &self.program.writing.rules[ty];
        for (step, place) in self.shapes[ty].iter().enumerate() {
            if rule.names[*place as usize].1.is_none() {
                let value = host.given().held(at).get(step);
                value.into_iter().for_each(|value| host.is_computed(value));
            }
        }
    }

    /// Lets the code write in a window from a place on.
    fn resume(&mut self, host: &mut dyn Host, window: usize, at: usize) {
        let page = host.page(window);
        self.context.window = window as u64;
        self.context.long = page.long.map_or(-1, |long| long as i64);
        let base = page.base;
        let long = page.bytes.len() - base;
        (self.long, self.from) = (long, at);
        let mut limit = 0;
        if page.is_open && at <= long {
            let near = long.min(at + LOOKED_AT);
            let mut said = page.said[base + at..base + near].iter();
            let said = said.position(|mask| *mask != 0);
            limit = match said {
                Some(past) => at + past,
                None if near < long => near,
                None => {
                    // As much as there is each time. A window that is told how
                    // long it is has all of it at once when that is little, and
                    // nothing after it. A file is told how long it was found
                    // to be before, and may be longer.
                    let left = page.long.and_then(|all| all.checked_sub(long));
                    let more = match left {
                        Some(left) => long.max(LOOKED_AT).min(left),
                        None => long.max(ROOM),
                    };
                    for one in [&mut *page.bytes, &mut *page.said] {
                        if one.capacity() - one.len() < more.min(ROOM) {
                            one.reserve(more);
                        }
                    }
                    page.bytes.capacity().min(page.said.capacity()) - base
                }
            };
        }
        self.context.limit = limit as u64;
        // SAFETY: a window starts at one of these, or where they end.
        unsafe {
            self.context.bytes = page.bytes.as_mut_ptr().add(base);
            self.context.said = page.said.as_mut_ptr().add(base);
        }
        let next = host.nodes() + self.noted.len();
        self.context.noted = self.noted.as_mut_ptr();
        self.context.first = host.nodes() as u64;
        self.context.next = next as u64;
        self.context.most = (host.nodes() + self.noted.capacity()) as u64;
    }

    /// Takes back what the code wrote, up to a place in the window.
    fn pause(&mut self, host: &mut dyn Host, at: usize) {
        if let Ok(at) = usize::try_from(self.context.stands) {
            host.stand(self.context.window as usize, at);
            self.context.stands = -1;
        }
        // It writes where the window has bytes only up to one that is said.
        host.is_said(at.min(self.long).saturating_sub(self.from));
        self.from = at;
        let page = host.page(self.context.window as usize);
        if at > self.long && at <= self.context.limit as usize {
            // SAFETY: there is room for them, as `resume` saw to it, and the
            // code wrote every byte from where it was let in, which was in
            // the window, to this place.
            unsafe {
                page.bytes.set_len(page.base + at);
                page.said.set_len(page.base + at);
            }
            self.long = at;
        }
        let count = (self.context.next - self.context.first) as usize;
        // SAFETY: the code wrote each of these whole before it counted it,
        // and there is room for them.
        unsafe { self.noted.set_len(count) };
    }

    /// Hands over the fields that were written.
    fn hand_over(&mut self, host: &mut dyn Host) {
        for one in self.noted.drain(..) {
            host.note(Note {
                window: one.window as usize,
                start: one.start as usize,
                end: one.end as usize,
                field: one.field,
                holder: usize::try_from(one.node as i64).ok(),
                at: Some(one.at).filter(|at| *at != NOWHERE),
                is_free: one.is_free != 0,
            });
        }
    }

    /// Tells the reference in which windows the structures are.
    fn place(&mut self, host: &mut dyn Host) {
        for one in &self.records[self.known..] {
            // SAFETY: as in `record`.
            let one = unsafe { &**one };
            host.is_in(one.at, one.window as usize);
        }
        self.known = self.records.len();
    }

    /// Tells the reference of a structure that the code came to, and of those
    /// that hold it.
    fn tell(&mut self, host: &mut dyn Host, record: *mut Record) -> Result<(), Refused> {
        self.place(host);
        let (mut left, mut next) = (Vec::new(), record);
        // SAFETY: as in `record`.
        while let Some(one) = unsafe { next.as_mut() } {
            if one.flags & IS_TOLD != 0 {
                break;
            }
            one.flags |= IS_TOLD;
            left.push(&*one);
            next = one.by as *mut Record;
        }
        for one in left.into_iter().rev() {
            // SAFETY: as in `record`.
            let by = unsafe { &*(one.by as *const Record) };
            let index = Some(one.index).filter(|index| *index != NOWHERE);
            let held = (by.at, one.place as usize, index.map(|index| index as usize));
            let start = usize::try_from(one.start).ok();
            host.opened(one.at, held, start.map(|at| (by.window as usize, at)))?;
        }
        Ok(())
    }

    /// Where the fields of a structure of a type end, at the end of a byte or
    /// in it.
    fn end(&self, ty: usize, window: usize, at: usize) -> Stood {
        let steps = &self.program.writing.rules[ty].body.steps;
        match (steps.last(), self.ended) {
            (Some(Step::Asked(..)), Some(ended)) => ended,
            _ => Stood::whole(window, at),
        }
    }

    fn refuse(&mut self, why: Refused) -> i64 {
        self.refused = Some(why);
        REFUSED
    }

    fn has_asked(&mut self, record: *mut Record, place: usize) {
        // SAFETY: as in `record`.
        let ty = self.type_of(unsafe { &*record });
        *self.asked.entry((ty, place)).or_default() += 1;
    }
}

/// The state of the run that a context is of, and who it runs for.
///
/// # Safety
///
/// The context is the one of [`Running::structure`], which generated code
/// handed on, and no reference to either is alive.
unsafe fn of<'c>(context: *mut Context) -> (*mut State<'c>, &'c mut dyn Host) {
    // SAFETY: `structure` put both there, and they live until the code is
    // over.
    unsafe {
        let who = (*context).host.cast::<For<'c>>();
        ((*context).state.cast(), &mut *(*who).host)
    }
}

/// The rule of the type of a record.
///
/// # Safety
///
/// As [`of`], and the record is one of the run.
unsafe fn rule_of<'c>(context: *mut Context, record: i64) -> &'c Rule {
    // SAFETY: the program outlives its runs, and the state is only looked at.
    unsafe {
        let state = &*of::<'c>(context).0;
        &state.program.writing.rules[state.type_of(&*(record as *const Record))]
    }
}

fn low(pair: i64) -> usize {
    (pair & 0xffff_ffff) as usize
}

fn high(pair: i64) -> usize {
    (pair as u64 >> 32) as usize
}

/// The number of a field that holds others: nothing for the file.
fn holder(node: i64) -> Option<usize> {
    usize::try_from(node).ok()
}

// SAFETY, for each function below: generated code calls it with the context
// that it was handed, and with the numbers that `Asks` says. A record is one
// that `open` or `structure` gave it, a value is one that a record or a list
// has. It keeps nothing of the context over the call.

unsafe extern "C" fn open(context: *mut Context, ty: i64, by: i64, value: i64, place: i64) -> i64 {
    // SAFETY: above.
    let (state, host) = unsafe { of(context) };
    // SAFETY: the host is asked for nothing that runs code.
    let state = unsafe { &mut *state };
    // SAFETY: a tie of the program.
    let (code, ty) = unsafe {
        let tie = ty as *const u64;
        (tie.read(), tie.add(tie::TYPE).read() as usize)
    };
    let by = by as *mut Record;
    // SAFETY: a record, that nobody writes in.
    let (deep, window) = unsafe { ((*by).deep, (*by).window) };
    let Some(deep) = deep.checked_sub(1) else {
        return 0;
    };
    if code == 0 {
        return 0;
    }
    let Some(record) = state.record(host.given(), ty, value as u32, by) else {
        return 0;
    };
    // SAFETY: it was just made.
    let made = unsafe { &mut *record };
    (made.place, made.index) = (low(place) as u32, high(place) as u32);
    (made.deep, made.window) = (deep, window);
    state.computed(host, ty, value as u32);
    record as i64
}

/// Asks the reference for something of a structure, that is written from a
/// place on: `ask` gives where it ends.
///
/// # Safety
///
/// As the functions that generated code calls.
unsafe fn asks(
    context: *mut Context,
    record: i64,
    place: usize,
    at: i64,
    ask: impl FnOnce(&mut dyn Host, &Record, Stood) -> Result<Stood, Refused>,
) -> i64 {
    // SAFETY: above.
    let (state, host) = unsafe { of(context) };
    let record = record as *mut Record;
    // SAFETY: no reference to the state is alive after these lines, so that
    // the host may run code.
    let one = unsafe {
        let state = &mut *state;
        state.has_asked(record, place);
        state.pause(host, at as usize);
        state.hand_over(host);
        if let Err(why) = state.tell(host, record) {
            return state.refuse(why);
        }
        *record
    };
    let window = one.window as usize;
    let done = ask(host, &one, Stood::whole(window, at as usize));
    // SAFETY: the host is done.
    let state = unsafe { &mut *state };
    match done {
        Ok(stood) => {
            state.ended = Some(stood);
            // What follows starts on a whole byte.
            let at = stood.at + usize::from(stood.taken != 0);
            state.resume(host, window, at);
            at as i64
        }
        Err(why) => state.refuse(why),
    }
}

unsafe extern "C" fn asked(
    context: *mut Context,
    record: i64,
    places: i64,
    at: i64,
    node: i64,
) -> i64 {
    let places = low(places)..high(places);
    // SAFETY: above.
    unsafe {
        asks(context, record, places.start, at, |host, one, stood| {
            host.fields(one.at, places, holder(node), stood, one.deep as usize)
        })
    }
}

unsafe extern "C" fn element(
    context: *mut Context,
    record: i64,
    place: i64,
    at: i64,
    node: i64,
) -> i64 {
    let (place, index) = (low(place), high(place));
    // SAFETY: above.
    unsafe {
        asks(context, record, place, at, |host, one, stood| {
            host.element(
                one.at,
                (place, index),
                node as usize,
                stood,
                one.deep as usize,
            )
        })
    }
}

unsafe extern "C" fn instances(context: *mut Context, record: i64, at: i64, node: i64) -> i64 {
    // SAFETY: above.
    unsafe {
        let first = rule_of(context, record).first_instance;
        let state = &*of(context).0;
        let ty = state.type_of(&*(record as *const Record));
        let ended = state.end(ty, state.context.window as usize, at as usize);
        asks(context, record, first, at, |host, one, _| {
            let stood = ended;
            host.instances(one.at, holder(node), stood)?;
            Ok(stood)
        })
    }
}

/// Has a value written that holds no other, by functions that run no code.
///
/// # Safety
///
/// As the functions that generated code calls.
unsafe fn writes(
    context: *mut Context,
    (field, value): (u32, i64),
    at: i64,
    node: i64,
    write: impl FnOnce(&mut State<'_>, &mut dyn Host, Stood) -> Result<(usize, usize), Refused>,
) -> i64 {
    // SAFETY: above.
    let (state, host) = unsafe { of(context) };
    // SAFETY: what is asked for below runs no code.
    let state = unsafe { &mut *state };
    state.pause(host, at as usize);
    let window = state.context.window as usize;
    let (end, next) = match write(state, host, Stood::whole(window, at as usize)) {
        Ok(ends) => ends,
        Err(why) => return state.refuse(why),
    };
    state.noted.push(Noted {
        start: at as u64,
        end: end as u64,
        node: node as u64,
        window: window as u32,
        field,
        at: value as u32,
        is_free: 0,
    });
    state.resume(host, window, next);
    next as i64
}

unsafe extern "C" fn value(
    context: *mut Context,
    _record: i64,
    field: i64,
    value: i64,
    at: i64,
    node: i64,
) -> i64 {
    // SAFETY: above.
    unsafe {
        writes(
            context,
            (field as u32, value),
            at,
            node,
            |state, host, stood| {
                let (number, end) = host.value(field as u32, value as u32, None, stood)?;
                // It is now known which one it is.
                if let (Some(number), Some(cell)) = (number, state.cells.get_mut(value as usize)) {
                    cell.number = number;
                    cell.kind |= kind::INT;
                }
                Ok((end, end))
            },
        )
    }
}

unsafe extern "C" fn leaf(
    context: *mut Context,
    record: i64,
    number: i64,
    value: i64,
    room: i64,
    at: i64,
    node: i64,
) -> i64 {
    let (number, plain) = (low(number), high(number) as u32);
    // SAFETY: above.
    unsafe {
        let leaf = &rule_of(context, record).leaves[number];
        writes(
            context,
            (leaf.field, value),
            at,
            node,
            |state, host, stood| {
                let cell = state.cells[value as usize];
                if plain != 0 && cell.kind & plain != 0 {
                    let mut page = host.page(stood.window);
                    if page.is_open && page.base + stood.at == page.bytes.len() {
                        // SAFETY: the bytes of a value, which nothing writes
                        // while the file is made.
                        let bytes =
                            std::slice::from_raw_parts(cell.word as *const u8, cell.long as usize);
                        page.add(bytes);
                        let end = stood.at + bytes.len();
                        return Ok((end, end));
                    }
                }
                let room = usize::try_from(room).ok();
                let (_, end) = host.value(leaf.field, value as u32, room, stood)?;
                if leaf.is_whole && plain == kind::BYTES && end - stood.at <= TOLD {
                    // An expression may ask for them.
                    let page = host.page(stood.window);
                    let bytes = &page.bytes[page.base..][stood.at..end];
                    let bytes: Box<[u8]> = bytes.into();
                    if cell.kind & kind::TEXT != 0 {
                        state.cells[value as usize] = Cell {
                            kind: kind::BYTES,
                            long: bytes.len() as u32,
                            word: bytes.as_ptr() as u64,
                            number: 0,
                        };
                        state.told.push(bytes);
                    }
                }
                let stood = Stood { at: end, ..stood };
                Ok((end, host.ended(leaf, stood)?))
            },
        )
    }
}

unsafe extern "C" fn column(
    context: *mut Context,
    record: i64,
    number: i64,
    value: i64,
    at: i64,
    node: i64,
) -> i64 {
    let (number, field) = (low(number), high(number) as u32);
    // SAFETY: above.
    unsafe {
        let each = rule_of(context, record).leaves[number].field;
        writes(context, (field, value), at, node, |_, host, stood| {
            let end = host.column(each, value as u32, stood)?;
            Ok((end, end))
        })
    }
}

unsafe extern "C" fn enter(
    context: *mut Context,
    record: i64,
    number: i64,
    long: i64,
    at: i64,
) -> i64 {
    // SAFETY: above. What is asked for below runs no code.
    let (state, host) = unsafe { of(context) };
    // SAFETY: as above.
    let state = unsafe { &mut *state };
    state.pause(host, at as usize);
    // SAFETY: the record that `open` just gave, and that of what holds it.
    let holds = unsafe { state.type_of(&*((*(record as *const Record)).by as *const Record)) };
    // What undoes layers is worked out from the values, where the field
    // of the structure is: the reference is told of it first.
    let is_layered = state.program.writing.rules[holds].windows[number as usize].is_layered();
    if is_layered {
        state.hand_over(host);
        if let Err(why) = state.tell(host, record as *mut Record) {
            return state.refuse(why);
        }
    }
    // SAFETY: the same records, of which no other reference is left.
    let (one, by) = unsafe {
        let one = &mut *(record as *mut Record);
        let by = one.by as *const Record;
        (one, &*by)
    };
    let window = &state.program.writing.rules[state.type_of(by)].windows[number as usize];
    let stood = Stood::whole(state.context.window as usize, at as usize);
    match host.enter(window, one.at, usize::try_from(long).ok(), stood) {
        Ok(inner) => {
            one.window = inner as u32;
            // It was told of before it had a window of its own.
            if is_layered {
                host.is_in(one.at, inner);
            }
            state.resume(host, inner, 0);
            0
        }
        Err(why) => state.refuse(why),
    }
}

unsafe extern "C" fn leave(
    context: *mut Context,
    record: i64,
    number: i64,
    end: i64,
    at: i64,
    node: i64,
) -> i64 {
    // SAFETY: above.
    let (state, host) = unsafe { of(context) };
    let record = record as *mut Record;
    // SAFETY: no reference to the state is alive after these lines, so that
    // the host may run code.
    let (window, inner, one) = unsafe {
        let state = &mut *state;
        let one = *record;
        state.pause(host, end as usize);
        let inner = state.context.window as usize;
        if host.is_waited_for(inner) {
            state.hand_over(host);
            state.place(host);
        }
        let window = &state.program.writing.rules[state.type_of(&one)].windows[number as usize];
        (window, inner, one)
    };
    let outer = Stood::whole(one.window as usize, at as usize);
    let inner = Stood::whole(inner, end as usize);
    let left = host.leave(window, inner, outer, node as usize, one.deep as usize);
    // SAFETY: the host is done.
    let state = unsafe { &mut *state };
    match left {
        Ok((long, next)) => {
            match (node as u64).checked_sub(host.nodes() as u64) {
                Some(past) => state.noted[past as usize].end = long as u64,
                None => host.ends(node as usize, long),
            }
            state.resume(host, outer.window, next);
            next as i64
        }
        Err(why) => state.refuse(why),
    }
}

unsafe extern "C" fn order(context: *mut Context, record: i64) -> i64 {
    // SAFETY: above. What is asked for below runs no code.
    let (state, host) = unsafe { of(context) };
    // SAFETY: as above.
    let state = unsafe { &mut *state };
    let record = record as *mut Record;
    if state.tell(host, record).is_err() {
        return 0;
    }
    // SAFETY: a record.
    let one = unsafe { &mut *record };
    let order = match host.order(one.at) {
        None => return 0,
        Some(trame_core::prim::Order::Little) => 1,
        Some(trame_core::prim::Order::Big) => 2,
    };
    let chooses = state.program.writing.rules[state.type_of(one)].chooses;
    one.order = order;
    // The structures to come take it from the one that chose it.
    let mut next = one.by as *mut Record;
    // SAFETY: records.
    while let Some(above) = unsafe { next.as_mut() } {
        if Some(state.type_of(above)) == chooses {
            above.order = order;
            break;
        }
        next = above.by as *mut Record;
    }
    i64::from(order)
}

unsafe extern "C" fn same(_: *mut Context, one: i64, other: i64, long: i64) -> i64 {
    // SAFETY: the code has the addresses of as many bytes: those of a value,
    // which its cell says, and those of its own tables.
    let (one, other) = unsafe {
        let bytes = |at: i64| std::slice::from_raw_parts(at as *const u8, long as usize);
        (bytes(one), bytes(other))
    };
    i64::from(one == other)
}

unsafe extern "C" fn ascii(_: *mut Context, bytes: i64, long: i64) -> i64 {
    // SAFETY: the bytes of a value, which its cell says.
    let bytes = unsafe { std::slice::from_raw_parts(bytes as *const u8, long as usize) };
    i64::from(bytes.is_ascii())
}

unsafe extern "C" fn digits(_: *mut Context, bytes: i64, long: i64, radix: i64) -> i64 {
    // SAFETY: the bytes of a value, which its cell says.
    let text = unsafe { std::slice::from_raw_parts(bytes as *const u8, long as usize) };
    let text = std::str::from_utf8(text).ok();
    let number = text.and_then(|text| i64::from_str_radix(text, radix as u32).ok());
    number.unwrap_or(NO_DIGITS)
}

unsafe extern "C" fn more(context: *mut Context) -> i64 {
    // SAFETY: above. The host is not asked for what runs code.
    let (state, host) = unsafe { of(context) };
    // SAFETY: as above.
    let state = unsafe { &mut *state };
    let count = (state.context.next - state.context.first) as usize;
    // SAFETY: as in `pause`.
    unsafe { state.noted.set_len(count) };
    state.noted.reserve(count.max(NOTES));
    state.context.noted = state.noted.as_mut_ptr();
    state.context.most = (host.nodes() + state.noted.capacity()) as u64;
    0
}

unsafe extern "C" fn fill(context: *mut Context, list: i64) -> i64 {
    // SAFETY: above. The host is not asked for what runs code.
    let (state, host) = unsafe { of(context) };
    // SAFETY: as above. The cells are not moved.
    let state = unsafe { &mut *state };
    state.fill(host.given(), list as u32);
    0
}

unsafe extern "C" fn ends(context: *mut Context, node: i64, end: i64) -> i64 {
    // SAFETY: above.
    let (_, host) = unsafe { of(context) };
    host.ends(node as usize, end as usize);
    0
}
