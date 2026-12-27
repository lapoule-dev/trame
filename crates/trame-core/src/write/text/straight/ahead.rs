//! What a text that is not all written yet would be read as.
//!
//! The printer looks at no more than so many pieces, and so deep, for one
//! thing that waits. What it looks at is counted here too, with what the next
//! byte saves here: where that is too much for it, what it makes of it is not
//! known here.

use std::cell::Cell;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicU8, Ordering};

use super::super::ahead::{DEEP, STEPS};
use super::program::{Body, Found, Id, Often, Piece, Program, Scope, Sure, What};
use crate::plan::ByteSet;

/// The same from one byte, whatever follows.
const STEPS_OF_ONE: u64 = 500;

/// What reads each piece of a program, with no more in it than that takes.
pub(super) struct Readers {
    all: Vec<Reader>,
    starts: Vec<Starts>,
    /// The one of each piece: once, and as an alternative.
    of: Vec<[Place; 2]>,
}

/// Which of them one is.
type Place = u32;

enum Reader {
    Byte(u8),
    Lit(Box<[u8]>),
    Run(Box<(ByteSet, usize, usize)>),
    Each(Box<[Place]>),
    /// The fields of a type, of which an expression names some.
    Fields(Id),
    FirstOf(Box<[Place]>),
    Ahead(Place),
    Not(Place),
    /// As many times as a piece says, or so many at least.
    Times(Id, Place),
    Many(u64, Place),
    /// When the condition of a piece holds. When it does not, a field reads
    /// nothing, and an alternative is not read.
    If(Id, Place, bool),
    /// With what a piece hands to it.
    Handed(Id, Place),
    Unknown,
}

/// The bytes that something may be read from, and whether nothing may be. With
/// any other byte it is known at once whether it reads nothing, or is not
/// there.
#[derive(Clone, Copy, Default, PartialEq, Eq)]
struct Starts {
    set: ByteSet,
    is_none: bool,
    /// Whether the first byte says all there is to know.
    is_byte: bool,
    /// How many pieces are looked at to see that it is not there from another
    /// byte, and how deep.
    steps: u32,
    deep: u32,
}

impl Starts {
    /// Nothing is known.
    const ANY: Starts = Starts {
        set: ByteSet::EMPTY.inverted(),
        is_none: true,
        is_byte: false,
        steps: 1,
        deep: 0,
    };

    /// The same as something in it, or after what is in it already.
    fn and(self, one: Starts) -> Starts {
        let most = |all: u32, most: u64| (all as u64).min(most) as u32;
        Starts {
            set: self.set.or(one.set),
            steps: most(self.steps.saturating_add(one.steps), STEPS + 1),
            deep: most(self.deep.max(one.deep.saturating_add(1)), DEEP as u64 + 1),
            ..self
        }
    }
}

impl Readers {
    pub fn new(pieces: &[Piece], bodies: &[Body]) -> Readers {
        let mut maker = Maker {
            pieces,
            bodies,
            once: vec![None; pieces.len()],
            made: vec![None; bodies.len()],
            all: Vec::new(),
        };
        let of = (0..pieces.len()).map(|id| [maker.once(id), maker.whole(id, false)]);
        let of = of.collect();
        Readers {
            starts: starts(&maker.all, pieces),
            all: maker.all,
            of,
        }
    }
}

impl Readers {
    /// Whether a piece may read no byte.
    pub fn may_be_none(&self, piece: Id) -> bool {
        self.starts[self.of[piece][Reads::Whole as usize] as usize].is_none
    }
}

/// Makes what reads the pieces.
struct Maker<'p, 'a> {
    pieces: &'p [Piece<'a>],
    bodies: &'p [Body],
    once: Vec<Option<Place>>,
    made: Vec<Option<Place>>,
    all: Vec<Reader>,
}

impl Maker<'_, '_> {
    fn add(&mut self, reader: Reader) -> Place {
        self.all.push(reader);
        (self.all.len() - 1) as Place
    }

    /// A piece as many times as it says, when its condition holds.
    fn whole(&mut self, id: Id, is_field: bool) -> Place {
        let once = self.once(id);
        let piece = &self.pieces[id];
        let all = match &piece.often {
            Often::Once => once,
            Often::Times(_) => self.add(Reader::Times(id, once)),
            Often::Many(min) => self.add(Reader::Many(*min, once)),
            Often::ToEnd | Often::Until => self.add(Reader::Unknown),
        };
        match piece.cond {
            Some(_) => self.add(Reader::If(id, all, is_field)),
            None => all,
        }
    }

    fn once(&mut self, id: Id) -> Place {
        if let Some(place) = self.once[id] {
            return place;
        }
        let reader = match &self.pieces[id].what {
            What::Lit([byte]) => Reader::Byte(*byte),
            What::Lit(bytes) => Reader::Lit((*bytes).into()),
            What::Run(run) => Reader::Run((run.set, run.min, run.max).into()),
            What::Choice(choice) => {
                let all = choice.all.iter().map(|one| self.whole(*one, false));
                Reader::FirstOf(all.collect())
            }
            What::Ahead(of) => Reader::Ahead(self.once(*of)),
            What::Not(of) => Reader::Not(self.once(*of)),
            What::Type(call) => {
                let body = self.body(call.body);
                if call.is_same {
                    self.once[id] = Some(body);
                    return body;
                }
                Reader::Handed(id, body)
            }
            What::Unknown | What::Other => Reader::Unknown,
        };
        let place = self.add(reader);
        self.once[id] = Some(place);
        place
    }

    fn body(&mut self, id: Id) -> Place {
        if let Some(place) = self.made[id] {
            return place;
        }
        // It may name itself.
        let place = self.add(Reader::Unknown);
        self.made[id] = Some(place);
        let is_asked = |id: &Id| self.pieces[*id].name.is_some_and(|name| name.is_asked);
        let pieces = &self.bodies[id].pieces;
        self.all[place as usize] = match pieces.iter().any(is_asked) {
            true => Reader::Fields(id),
            false => Reader::Each(pieces.iter().map(|id| self.whole(*id, true)).collect()),
        };
        place
    }
}

/// What each may start with, looked for until nothing more is found.
fn starts(all: &[Reader], pieces: &[Piece]) -> Vec<Starts> {
    let mut known = vec![Starts::default(); all.len()];
    let mut is_same = false;
    while !is_same {
        is_same = true;
        for (at, reader) in all.iter().enumerate() {
            let found = starts_of(reader, pieces, &known);
            is_same &= known[at] == found;
            known[at] = found;
        }
    }
    known
}

fn starts_of(reader: &Reader, pieces: &[Piece], known: &[Starts]) -> Starts {
    let of = |place: &Place| known[*place as usize];
    let one = Starts {
        steps: 1,
        ..Starts::default()
    };
    let first = |bytes: &[u8]| Starts {
        set: ByteSet::of(&bytes[..bytes.len().min(1)]),
        is_none: bytes.is_empty(),
        is_byte: bytes.len() < 2,
        ..one
    };
    match reader {
        Reader::Byte(byte) => first(&[*byte]),
        Reader::Lit(bytes) => first(bytes),
        Reader::Run(run) => Starts {
            set: run.0,
            is_none: run.1 == 0,
            is_byte: run.2 < 2 && run.1 <= run.2,
            ..one
        },
        Reader::FirstOf(places) => {
            let each = places.iter().map(of);
            let all = Starts {
                is_byte: each.clone().all(|one| one.is_byte),
                ..one
            };
            each.fold(all, |all, one| Starts {
                is_none: all.is_none || one.is_none,
                ..all.and(one)
            })
        }
        Reader::Each(places) => {
            let mut found = Starts {
                is_none: true,
                is_byte: places.len() == 1 && of(&places[0]).is_byte,
                ..one
            };
            for one in places.iter().map(of) {
                found = found.and(one);
                if !one.is_none {
                    found.is_none = false;
                    break;
                }
            }
            found
        }
        // What a byte says is there or not is known with that byte.
        Reader::Not(place) => Starts {
            set: match of(place).is_byte {
                true => ByteSet::EMPTY,
                false => of(place).set,
            },
            is_none: true,
            ..one.and(of(place))
        },
        Reader::Ahead(place) => Starts {
            is_none: of(place).is_none,
            ..one.and(of(place))
        },
        Reader::Many(min, place) => Starts {
            is_none: of(place).is_none || *min == 0,
            ..one.and(of(place))
        },
        Reader::Times(piece, place) => match &pieces[*piece].often {
            // What reads nothing may do so many times.
            Often::Times(times) if times.sure == Some(Sure::Number) && !of(place).is_none => {
                Starts {
                    is_none: true,
                    ..one.and(of(place))
                }
            }
            _ => Starts::ANY,
        },
        Reader::If(piece, place, is_field) => match &pieces[*piece].cond {
            Some(cond) if cond.sure == Some(Sure::Truth) => Starts {
                is_none: *is_field || of(place).is_none,
                ..one.and(of(place))
            },
            _ => Starts::ANY,
        },
        Reader::Handed(piece, place) => match &pieces[*piece].what {
            What::Type(call) if call.is_sure() => Starts {
                is_none: of(place).is_none,
                ..one.and(of(place))
            },
            _ => Starts::ANY,
        },
        Reader::Fields(_) | Reader::Unknown => Starts::ANY,
    }
}

/// What reading at a place gives.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Match {
    No,
    /// That depends on what is not written yet.
    Maybe,
    /// It reads up to there.
    Yes(usize),
}

/// The same from the first byte, whatever follows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub(super) enum First {
    No = 1,
    Maybe,
    /// It reads no byte.
    Nothing,
    Some,
    /// There is too much to look at.
    Past,
}

/// What reading a piece gives from each first byte, and before there is one:
/// zero until it is asked for.
#[derive(Default)]
pub(super) struct Known(OnceLock<Box<[AtomicU8]>>);

impl Known {
    pub fn get(&self, next: Option<u8>, find: impl FnOnce() -> First) -> First {
        let all = self
            .0
            .get_or_init(|| (0..257).map(|_| AtomicU8::new(0)).collect());
        let is = &all[next.map_or(256, usize::from)];
        match is.load(Ordering::Relaxed) {
            1 => First::No,
            2 => First::Maybe,
            3 => First::Nothing,
            4 => First::Some,
            5 => First::Past,
            _ => {
                let found = find();
                is.store(found as u8, Ordering::Relaxed);
                found
            }
        }
    }
}

/// How a piece is read: once, or as an alternative is, as many times as it
/// says and when its condition holds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Reads {
    Once,
    Whole,
}

/// What has to be so of the bytes at a place.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(super) enum Has {
    /// The next one is not of this run.
    NoneOf(Id),
    Read(Id),
    NotRead(Id),
    /// The same for an alternative, with what it asks for.
    NoField(Id),
    /// The same for one that is repeated: it is not read once more.
    NoMore(Id),
}

impl Has {
    /// The piece that it is about, and how that is read.
    fn of(self) -> (Id, Reads) {
        match self {
            Has::NoneOf(one) | Has::Read(one) | Has::NotRead(one) | Has::NoMore(one) => {
                (one, Reads::Once)
            }
            Has::NoField(one) => (one, Reads::Whole),
        }
    }

    pub fn piece(self) -> Id {
        self.of().0
    }

    /// Whether it is so, once it is known what the piece reads as.
    fn holds(self, first: First) -> Option<bool> {
        let is_read = match first {
            First::No => false,
            First::Maybe | First::Past => return None,
            // What reads no byte ends a repetition too.
            First::Nothing => !matches!(self, Has::NoMore(_)),
            First::Some => true,
        };
        Some(is_read == matches!(self, Has::Read(_)))
    }
}

/// What has to be so, or found, at a place.
#[derive(Clone)]
pub(super) enum Asks {
    Has(Has),
    /// This is read, and this is what is found in it.
    Found(Id, Found),
}

/// Looks at what is written of a text.
pub(super) struct Ahead<'p, 'a> {
    program: &'p Program<'a>,
    out: &'p [u8],
    /// Whether that is the whole text.
    ended: bool,
    steps: Cell<u64>,
    /// The last byte that was looked at, and one more.
    far: Cell<usize>,
    most: u64,
    /// How many more the printer looks at.
    more: Cell<u64>,
    /// Whether it looks at too many for what is looked at now, and for
    /// something that was said not to be known.
    is_past: Cell<bool>,
    was_past: Cell<bool>,
}

impl<'p, 'a> Ahead<'p, 'a> {
    pub fn new(program: &'p Program<'a>, out: &'p [u8], ended: bool) -> Ahead<'p, 'a> {
        Ahead {
            program,
            out,
            ended,
            steps: Cell::new(0),
            far: Cell::new(0),
            most: STEPS,
            more: Cell::new(0),
            is_past: Cell::new(false),
            was_past: Cell::new(false),
        }
    }

    /// Whether something was said not to be known because there is too much to
    /// look at: the printer may know it, or may not.
    pub fn was_past(&self) -> bool {
        self.was_past.get()
    }

    /// How many pieces the printer looks at for what was looked at last. None
    /// where the first byte says it.
    pub fn looked(&self) -> u64 {
        self.steps.get() + self.more.get()
    }

    /// How many bytes from there were looked at.
    pub fn long(&self, at: usize) -> usize {
        let far = self.far.get().min(self.out.len());
        far.saturating_sub(at).max(1)
    }

    fn told(&self, has: Has, first: First) -> Option<bool> {
        self.was_past
            .set(self.was_past.get() || first == First::Past);
        has.holds(first)
    }

    /// Whether something is so of what is at a place, when that is known.
    pub fn is(&self, asks: &Asks, scope: &Scope, at: usize) -> Option<bool> {
        match asks {
            Asks::Has(has) => self.holds(*has, scope, at),
            Asks::Found(piece, found) => self.finds(*piece, found, scope, at),
        }
    }

    pub fn holds(&self, has: Has, scope: &Scope, at: usize) -> Option<bool> {
        self.start();
        if let (Has::NoneOf(_), What::Run(of)) = (has, &self.program.pieces[has.piece()].what) {
            return match self.out.get(at) {
                Some(byte) => Some(!of.set.has(*byte)),
                None => self.ended.then_some(true),
            };
        }
        let (piece, reads) = has.of();
        self.told(has, self.at(piece, reads, scope, at))
    }

    /// The same from the next byte alone, or before there is one.
    pub fn after(&self, has: Has, next: Option<u8>) -> Option<bool> {
        let (piece, reads) = has.of();
        let of = &self.program.pieces[piece];
        match (has, &of.what) {
            (Has::NoneOf(_), What::Run(run)) => next.map(|byte| !run.set.has(byte)),
            _ => self.told(has, self.first(piece, reads, next)),
        }
    }

    /// What a piece reads as at a place.
    fn at(&self, piece: Id, reads: Reads, scope: &Scope, at: usize) -> First {
        let left = self.out.get(at..).unwrap_or_default();
        if !self.ended || !left.is_empty() {
            let known = self.first(piece, reads, left.first().copied());
            let is_all = left.len() < 2 && !self.ended && self.program.pieces[piece].is_fixed;
            match known {
                First::Past => {}
                First::Maybe if !is_all => {}
                known => return known,
            }
        }
        self.read(piece, reads, scope, at)
    }

    /// What a piece reads as from this byte, or before there is one, whatever
    /// is around it.
    fn first(&self, piece: Id, reads: Reads, next: Option<u8>) -> First {
        let known = &self.program.pieces[piece].known[reads as usize];
        known.get(next, || {
            let ahead = Ahead {
                most: STEPS_OF_ONE,
                ..Ahead::new(self.program, next.as_slice(), false)
            };
            ahead.read(piece, reads, &Scope::default(), 0)
        })
    }

    fn read(&self, piece: Id, reads: Reads, scope: &Scope, at: usize) -> First {
        self.start();
        match self.run(self.place(piece, reads), scope, at, 0) {
            Match::No => First::No,
            Match::Maybe if self.is_past.get() => First::Past,
            Match::Maybe => First::Maybe,
            Match::Yes(end) if end == at => First::Nothing,
            Match::Yes(_) => First::Some,
        }
    }

    fn start(&self) {
        self.steps.set(0);
        self.far.set(0);
        self.more.set(0);
        self.is_past.set(false);
    }

    fn place(&self, piece: Id, reads: Reads) -> Place {
        self.program.readers.of[piece][reads as usize]
    }

    /// Whether this is what is found there, when that is known.
    fn finds(&self, piece: Id, asked: &Found, scope: &Scope, at: usize) -> Option<bool> {
        self.start();
        let found = match self.run(self.place(piece, Reads::Once), scope, at, 0) {
            Match::No => return Some(false),
            Match::Maybe => None,
            Match::Yes(end) => self.found(piece, scope, at, end, 0),
        };
        (self.was_past).set(self.was_past.get() || found.is_none() && self.is_past.get());
        Some(found? == *asked)
    }

    /// What is found of a piece that reads from one place to another.
    fn found(&self, id: Id, scope: &Scope, at: usize, end: usize, deep: usize) -> Option<Found> {
        match &self.program.pieces[id].what {
            What::Run(_) => Some(Found::Run(end - at)),
            What::Ahead(of) => {
                let place = self.place(*of, Reads::Once);
                match self.run(place, scope, at, deep + 1) {
                    Match::Yes(end) => self.found(*of, scope, at, end, deep + 1),
                    _ => None,
                }
            }
            What::Type(call) => {
                let inside = self.program.inside(call, scope)?;
                let mut found = Vec::new();
                match self.fields(call.body, &inside, at, deep + 1, Some(&mut found)) {
                    Match::Yes(_) => Some(Found::Fields(found)),
                    _ => None,
                }
            }
            _ => Some(Found::Other),
        }
    }

    #[inline(always)]
    fn run(&self, place: Place, scope: &Scope, at: usize, deep: usize) -> Match {
        let starts = &self.program.readers.starts[place as usize];
        self.goes_to(at + 1);
        match self.out.get(at) {
            Some(next) if !starts.is_none && !starts.set.has(*next) => {
                let more = self.more.get() + u64::from(starts.steps);
                self.more.set(more);
                match deep + starts.deep as usize > DEEP || self.steps.get() + more > STEPS {
                    true => self.past(),
                    false => Match::No,
                }
            }
            _ => self.run_on(place, scope, at, deep),
        }
    }

    #[inline(always)]
    fn goes_to(&self, far: usize) {
        self.far.set(self.far.get().max(far));
    }

    #[cold]
    fn past(&self) -> Match {
        self.is_past.set(true);
        Match::Maybe
    }

    /// The same where the next byte does not say no.
    fn run_on(&self, place: Place, scope: &Scope, at: usize, deep: usize) -> Match {
        let left = self.out.get(at..).unwrap_or_default();
        let steps = self.steps.get() + 1;
        self.steps.set(steps);
        if deep > DEEP || steps > self.most || steps + self.more.get() > STEPS {
            return self.past();
        }
        let again = |place: &Place, at| self.run(*place, scope, at, deep + 1);
        match &self.program.readers.all[place as usize] {
            Reader::Byte(_) if !left.is_empty() => Match::Yes(at + 1),
            Reader::Byte(_) if self.ended => Match::No,
            Reader::Byte(_) => Match::Maybe,
            Reader::Lit(bytes) => {
                self.goes_to(at + bytes.len());
                let is_so = bytes.iter().zip(left).all(|(one, there)| one == there);
                match (is_so, left.len() >= bytes.len()) {
                    (true, true) => Match::Yes(at + bytes.len()),
                    (true, false) if !self.ended => Match::Maybe,
                    _ => Match::No,
                }
            }
            Reader::Run(run) => {
                let (set, min, max) = &**run;
                let there = &left[..left.len().min(*max)];
                let long = set.run_of(there);
                self.goes_to(at + long + 1);
                match long {
                    long if long == left.len() && long < *max && !self.ended => Match::Maybe,
                    long if long < *min => Match::No,
                    long => Match::Yes(at + long),
                }
            }
            Reader::Each(all) => {
                let mut next = at;
                for one in all {
                    match again(one, next) {
                        Match::Yes(end) => next = end,
                        other => return other,
                    }
                }
                Match::Yes(next)
            }
            Reader::Fields(body) => self.fields(*body, scope, at, deep + 1, None),
            Reader::FirstOf(all) => {
                let mut each = all.iter().map(|one| again(one, at));
                each.find(|read| *read != Match::No).unwrap_or(Match::No)
            }
            Reader::Ahead(of) => match again(of, at) {
                Match::Yes(_) => Match::Yes(at),
                other => other,
            },
            Reader::Not(of) => match again(of, at) {
                Match::Yes(_) => Match::No,
                Match::No => Match::Yes(at),
                Match::Maybe => Match::Maybe,
            },
            Reader::Times(piece, of) => {
                let Often::Times(times) = &self.program.pieces[*piece].often else {
                    return Match::Maybe;
                };
                let Some(times) = self.program.number(times, scope) else {
                    return Match::Maybe;
                };
                let mut next = at;
                for _ in 0..times {
                    match again(of, next) {
                        Match::Yes(end) => next = end,
                        other => return other,
                    }
                }
                Match::Yes(next)
            }
            Reader::Many(min, of) => {
                let (mut next, mut count) = (at, 0);
                loop {
                    match again(of, next) {
                        Match::Yes(end) if end > next => (next, count) = (end, count + 1),
                        Match::Maybe => return Match::Maybe,
                        _ if count < *min => return Match::No,
                        _ => return Match::Yes(next),
                    }
                }
            }
            Reader::If(piece, of, is_field) => {
                match self.program.holds(&self.program.pieces[*piece], scope) {
                    Some(true) => again(of, at),
                    Some(false) if *is_field => Match::Yes(at),
                    Some(false) => Match::No,
                    None => Match::Maybe,
                }
            }
            Reader::Handed(piece, of) => {
                let What::Type(call) = &self.program.pieces[*piece].what else {
                    return Match::Maybe;
                };
                match self.program.inside(call, scope) {
                    Some(inside) => self.run(*of, &inside, at, deep + 1),
                    None => Match::Maybe,
                }
            }
            Reader::Unknown => Match::Maybe,
        }
    }

    /// The fields of a type. `kept`: what is found of those that have a name
    /// is put there.
    fn fields(
        &self,
        body: Id,
        around: &Scope,
        at: usize,
        deep: usize,
        mut kept: Option<&mut Vec<(usize, Found)>>,
    ) -> Match {
        let mut next = at;
        let mut own: Option<Scope> = None;
        for id in &self.program.bodies[body].pieces {
            let scope = own.as_ref().unwrap_or(around);
            let piece = &self.program.pieces[*id];
            match self.program.holds(piece, scope) {
                Some(true) => {}
                Some(false) => continue,
                None => return Match::Maybe,
            }
            let from = next;
            match self.run(self.place(*id, Reads::Whole), scope, from, deep) {
                Match::Yes(end) => next = end,
                other => return other,
            }
            let Some(name) = piece.name.filter(|name| name.is_asked || kept.is_some()) else {
                continue;
            };
            let found = match piece.often {
                Often::Once => self.found(*id, scope, from, next, deep),
                _ => Some(Found::Other),
            };
            let Some(found) = found else {
                return Match::Maybe;
            };
            if let Some(kept) = &mut kept {
                kept.push((name.id, found.clone()));
            }
            if name.is_asked {
                let own = own.get_or_insert_with(|| around.clone());
                own.found.push((name.id, found));
            }
        }
        Match::Yes(next)
    }
}
