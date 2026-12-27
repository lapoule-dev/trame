//! What is known of the pieces of a text before any value is: which values
//! each may take, and how short it may be. A choice looks at the next value,
//! or at the next byte of a text, and tries the alternatives that may take it
//! and no other.

use super::super::worth::{FORMS, Form, Forms};
use super::ahead::{Ahead, First, Has, Known};
use super::costs::{self, Cost};
use super::program::{Body, Id, Inside, Often, Piece, Program, Sure, What};
use crate::model::{Constant, Meaning};
use crate::plan::ByteSet;

/// How many times what is known is worked out again at the most: past them,
/// nothing is known of how short a piece may be.
const ROUNDS: usize = 64;

/// The longest run that is written where nothing says of what.
pub(super) const LONGEST: usize = 4096;

/// What a piece may do.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct Facts {
    /// Whether it may be written and take nothing.
    pub is_idle: bool,
    /// The values that it may take.
    pub takes: Forms,
    /// The bytes that it may take from a text.
    pub eats: ByteSet,
    /// Whether it may stop all writing.
    pub stops: bool,
}

/// How short a piece may be.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Least {
    /// The fewest bytes that it is written in.
    bytes: Bound,
    /// The same past those of the text that it takes, for a text that has
    /// none of the bytes `but`.
    past: Bound,
    but: ByteSet,
    /// Whether it may take a number and write it in base ten.
    pub in_ten: bool,
    /// Whether something is always looked for after it: until then, it may
    /// be read as something else.
    pub is_open: bool,
}

/// The least of a number.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Bound {
    Unknown,
    Is(i64),
    /// It is not written at all.
    Never,
}

impl Bound {
    fn and(self, other: Bound) -> Bound {
        match (self, other) {
            (Bound::Never, _) | (_, Bound::Never) => Bound::Never,
            (Bound::Is(a), Bound::Is(b)) => a.checked_add(b).map_or(Bound::Unknown, Bound::Is),
            _ => Bound::Unknown,
        }
    }
}

impl Least {
    pub const NEVER: Least = Least {
        bytes: Bound::Never,
        past: Bound::Never,
        but: ByteSet::EMPTY,
        in_ten: false,
        is_open: false,
    };
}

/// Several alternatives, and which of them are tried for what.
pub(super) struct Choice {
    pub all: Vec<Id>,
    by: By,
    /// For each, whether one of those before it may be read where it stands.
    apart: Vec<Known>,
}

/// The alternatives that are tried, the best first.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct Tried {
    pub all: Vec<usize>,
    /// How many of them may take something. The others take nothing.
    pub taking: usize,
    /// The bytes that those which are not tried may start with, and what they
    /// cost.
    pub left: ByteSet,
    pub cost: Cost,
    /// What each that is tried costs when it is not, for a text or a number.
    pub costs: Vec<Cost>,
}

enum By {
    /// The names of a structure say it.
    Names,
    /// The form of the next value.
    Form(Vec<Tried>),
    /// The next byte of the text, or its end.
    Byte { of: Vec<usize>, all: Vec<Tried> },
}

impl Choice {
    pub fn new(all: Vec<Id>) -> Choice {
        Choice {
            by: By::Names,
            apart: all.iter().map(|_| Known::default()).collect(),
            all,
        }
    }

    /// Those for the form of this number.
    pub fn by_form(&self, form: usize) -> Option<&Tried> {
        match &self.by {
            By::Form(all) => Some(&all[form]),
            _ => None,
        }
    }

    pub fn by_byte(&self, next: Option<u8>) -> Option<&Tried> {
        match &self.by {
            By::Byte { of, all } => Some(&all[of[next.map_or(256, usize::from)]]),
            _ => None,
        }
    }

    /// Whether none of the alternatives before one reads from this byte,
    /// which that one starts with. `None`: it is written without a byte.
    pub fn is_apart(&self, program: &Program, alternative: usize, first: Option<u8>) -> bool {
        let find = || {
            let ahead = Ahead::new(program, &[], false);
            let is_apart = |before: &Id| ahead.after(Has::NoField(*before), first) == Some(true);
            match self.all[..alternative].iter().all(is_apart) {
                true => First::No,
                false => First::Maybe,
            }
        };
        self.apart[alternative].get(first, find) == First::No
    }
}

/// Works out what is known of each piece of a program.
pub(super) fn settle(program: &mut Program) {
    grow(program);
    for body in circles(program) {
        program.bodies[body].is_circle = true;
    }
    grow(program);
    let least = least(program);
    for (piece, least) in program.pieces.iter_mut().zip(&least) {
        piece.least = *least;
    }
    let mut found = Vec::new();
    let mut costs = costs::Maker::new(program);
    for at in 0..program.pieces.len() {
        let written = program.pieces[at].written;
        let What::Choice(choice) = &program.pieces[at].what else {
            continue;
        };
        found.push((at, by(program, &choice.all, written, &mut costs)));
    }
    for (at, by) in found {
        if let What::Choice(choice) = &mut program.pieces[at].what {
            choice.by = by;
        }
    }
}

/// Finds what each piece and each type may do, until nothing more is found.
fn grow(program: &mut Program) {
    let mut is_same = false;
    while !is_same {
        is_same = true;
        for at in 0..program.pieces.len() {
            let found = facts(program, &program.pieces[at]);
            let piece = &mut program.pieces[at];
            is_same &= (piece.element, piece.facts) == found;
            (piece.element, piece.facts) = found;
        }
        for at in 0..program.bodies.len() {
            let body = &program.bodies[at];
            let mut facts = in_turn(body.pieces.iter().map(|one| &program.pieces[*one].facts));
            facts.stops |= body.is_circle;
            is_same &= body.facts == facts;
            program.bodies[at].facts = facts;
        }
    }
}

/// What pieces do that are written one after the other.
fn in_turn<'f>(pieces: impl Iterator<Item = &'f Facts>) -> Facts {
    let mut all = Facts {
        is_idle: true,
        ..Facts::default()
    };
    for one in pieces {
        all.stops |= one.stops;
        if all.is_idle {
            all.takes = all.takes.and(one.takes);
            all.eats = all.eats.or(one.eats);
            all.is_idle = one.is_idle;
        }
    }
    all
}

/// What a piece does each time that it is repeated, and as a whole.
fn facts(program: &Program, piece: &Piece) -> (Facts, Facts) {
    let element = element(program, piece);
    let mut all = element;
    match &piece.often {
        Often::Once => {}
        Often::Times(times) => {
            all.is_idle = true;
            all.stops |= times.sure != Some(Sure::Number);
        }
        Often::Many(0) | Often::ToEnd => all.is_idle = true,
        Often::Many(_) => {}
        Often::Until => all.stops = true,
    }
    if piece.named.is_some() {
        // What is given under its name says it.
        let is_told = matches!(piece.often, Often::Times(_) | Often::Until);
        let all = Facts {
            is_idle: true,
            takes: Forms::ALL,
            eats: ByteSet::EMPTY.inverted(),
            stops: all.stops || is_told || matches!(piece.what, What::Unknown),
        };
        return (element, all);
    }
    if let Some(means) = piece.means {
        all = Facts {
            stops: all.stops,
            ..meant(means, piece.inside, all)
        };
    }
    if let (Some(cond), true) = (&piece.cond, piece.is_field) {
        all.is_idle = true;
        all.stops |= cond.sure != Some(Sure::Truth);
    }
    (element, all)
}

fn element(program: &Program, piece: &Piece) -> Facts {
    let idle = |is_idle| Facts {
        is_idle,
        ..Facts::default()
    };
    let is_text = piece.written == Inside::Bytes;
    match &piece.what {
        What::Lit(bytes) => Facts {
            is_idle: !is_text || bytes.is_empty(),
            eats: match bytes.first() {
                Some(first) if is_text => ByteSet::of(&[*first]),
                _ => ByteSet::EMPTY,
            },
            ..Facts::default()
        },
        What::Run(run) if is_text => Facts {
            is_idle: run.min == 0,
            eats: match run.max {
                0 => ByteSet::EMPTY,
                _ => run.set,
            },
            ..Facts::default()
        },
        What::Run(run) => Facts {
            is_idle: run.min == 0 || run.filler.is_some(),
            stops: run.min > LONGEST,
            ..Facts::default()
        },
        What::Choice(choice) => {
            let all = choice.all.iter().map(|one| &program.pieces[*one].facts);
            all.fold(Facts::default(), |all, one| Facts {
                is_idle: all.is_idle || one.is_idle,
                takes: all.takes.and(one.takes),
                eats: all.eats.or(one.eats),
                stops: all.stops || one.stops,
            })
        }
        What::Ahead(of) if piece.is_guess() => Facts {
            is_idle: true,
            stops: program.found(*of, 0, 0).is_none(),
            ..Facts::default()
        },
        What::Ahead(_) | What::Not(_) => idle(true),
        What::Type(call) => {
            let facts = program.bodies[call.body].facts;
            Facts {
                stops: facts.stops || !call.is_sure(),
                ..facts
            }
        }
        What::Unknown | What::Other => Facts {
            stops: true,
            ..Facts::default()
        },
    }
}

const TEXTS: Forms = Forms::of(&[Form::Name, Form::Text, Form::Undecoded]);

/// What a piece that is worth something takes, from what is in it.
pub(super) fn meant(means: &Meaning, inside: Inside, held: Facts) -> Facts {
    let mut all = Facts::default();
    let is_some = held.is_idle || !held.eats.is_empty();
    let takes_character = held.takes.meets(Forms::of(&[Form::Char]));
    match (inside, means) {
        (Inside::Names, _) => {}
        (Inside::Bytes, Meaning::Is(Constant::Str(text))) => {
            if let (Some(first), true) = (text.as_bytes().first(), held.is_idle) {
                all.eats = ByteSet::of(&[*first]);
            }
        }
        (Inside::Bytes, Meaning::Char) if takes_character => {
            // What a character may start with.
            all.eats = ByteSet::span(0x80, 0xc1).and_span(0xf5, 0xff).inverted();
        }
        (Inside::Bytes, _) => {}
        (Inside::Values, means) => {
            all.takes = match means {
                Meaning::Is(constant) if held.is_idle => match constant {
                    Constant::Null => Forms::of(&[Form::Null]),
                    Constant::Bool(true) => Forms::of(&[Form::True]),
                    Constant::Bool(false) => Forms::of(&[Form::False]),
                    Constant::Str(_) => Forms::of(&[Form::Text, Form::Undecoded]),
                    Constant::Infinite { negative: false } => Forms::of(&[Form::Infinite]),
                    Constant::Infinite { negative: true } => Forms::of(&[Form::Below]),
                    Constant::NotANumber => Forms::of(&[Form::NotANumber]),
                },
                Meaning::Text if is_some => TEXTS,
                Meaning::Char if takes_character => TEXTS,
                Meaning::Number { base: 10 } if is_some => Forms::of(&[
                    Form::Whole,
                    Form::Finite,
                    // Of a word: its digits.
                    Form::Infinite,
                    Form::Below,
                    Form::Char,
                ]),
                Meaning::Number { .. } if is_some => Forms::of(&[Form::Whole, Form::Char]),
                Meaning::List => {
                    let none = held.is_idle.then_some(Form::NoItem);
                    let some = (held.takes != Forms::NONE).then_some(Form::Items);
                    Forms::of_some([none, some])
                }
                Meaning::Map => {
                    let has_name = held.takes.meets(Forms::of(&[Form::Name]));
                    let none = held.is_idle.then_some(Form::NoEntry);
                    let some = has_name.then_some(Form::Entries);
                    let both = has_name.then_some(Form::Undecoded);
                    Forms::of_some([none, some, both])
                }
                _ => Forms::NONE,
            };
        }
    }
    all
}

/// The types that may read themselves, or another that does, before anything
/// is taken: what follows them never ends.
fn circles(program: &Program) -> Vec<Id> {
    // What each names before anything is taken.
    let mut named: Vec<Vec<Id>> = Vec::new();
    for body in &program.bodies {
        let mut found = Vec::new();
        named_by(program, &body.pieces, &mut found);
        named.push(found);
    }
    let mut by = vec![Vec::new(); named.len()];
    let mut left: Vec<usize> = named.iter().map(Vec::len).collect();
    for (at, all) in named.iter().enumerate() {
        all.iter().for_each(|one| by[*one].push(at));
    }
    let mut ends: Vec<Id> = (0..named.len()).filter(|at| left[*at] == 0).collect();
    while let Some(at) = ends.pop() {
        for one in &by[at] {
            left[*one] -= 1;
            if left[*one] == 0 {
                ends.push(*one);
            }
        }
    }
    (0..named.len()).filter(|at| left[*at] > 0).collect()
}

fn named_by(program: &Program, pieces: &[Id], found: &mut Vec<Id>) {
    for piece in pieces.iter().map(|one| &program.pieces[*one]) {
        // What is worth something takes a value before what is in it.
        if piece.means.is_none() && piece.named.is_none() {
            match &piece.what {
                What::Type(call) => found.push(call.body),
                What::Choice(choice) => {
                    for one in &choice.all {
                        named_by(program, &[*one], found);
                    }
                }
                _ => {}
            }
        }
        if !piece.facts.is_idle {
            return;
        }
    }
}

/// How short each piece and each type may be.
fn least(program: &Program) -> Vec<Least> {
    let mut pieces = vec![Least::NEVER; program.pieces.len()];
    let mut bodies = vec![Least::NEVER; program.bodies.len()];
    for _ in 0..ROUNDS {
        let mut is_same = true;
        for (at, piece) in program.pieces.iter().enumerate() {
            let least = least_of(program, piece, &pieces, &bodies);
            is_same &= pieces[at] == least;
            pieces[at] = least;
        }
        for (at, body) in program.bodies.iter().enumerate() {
            let least = least_in_turn(body, &pieces);
            is_same &= bodies[at] == least;
            bodies[at] = least;
        }
        if is_same {
            return pieces;
        }
    }
    let unknown = Least {
        bytes: Bound::Is(0),
        past: Bound::Unknown,
        in_ten: true,
        ..Least::NEVER
    };
    vec![unknown; pieces.len()]
}

fn least_in_turn(body: &Body, pieces: &[Least]) -> Least {
    let is_text = body.inside == Inside::Bytes;
    let mut all = Least {
        bytes: Bound::Is(0),
        past: match is_text {
            true => Bound::Is(0),
            false => Bound::Never,
        },
        ..Least::NEVER
    };
    for one in body.pieces.iter().map(|one| pieces[*one]) {
        all = Least {
            bytes: all.bytes.and(one.bytes),
            past: match is_text {
                true => all.past.and(one.past),
                // One of them takes the text.
                false => all.past.and(one.bytes).min(all.bytes.and(one.past)),
            },
            but: all.but.or(one.but),
            in_ten: all.in_ten || one.in_ten,
            is_open: one.is_open,
        };
    }
    all
}

fn least_of(program: &Program, piece: &Piece, pieces: &[Least], bodies: &[Least]) -> Least {
    let is_text = piece.written == Inside::Bytes;
    // What takes nothing but from a text.
    let alone = |bytes: usize| Least {
        bytes: Bound::Is(i64::try_from(bytes).unwrap_or(i64::MAX)),
        past: match is_text {
            true => Bound::Is(0),
            false => Bound::Never,
        },
        ..Least::NEVER
    };
    let mut least = match &piece.what {
        What::Lit(bytes) => alone(bytes.len()),
        What::Run(run) => alone(run.min),
        What::Choice(choice) => {
            let all = choice.all.iter().map(|one| pieces[*one]);
            let first = Least {
                is_open: !choice.all.is_empty(),
                ..Least::NEVER
            };
            all.fold(first, |all, one| Least {
                bytes: all.bytes.min(one.bytes),
                past: all.past.min(one.past),
                but: all.but.or(one.but),
                in_ten: all.in_ten || one.in_ten,
                is_open: all.is_open && one.is_open,
            })
        }
        What::Ahead(of) | What::Not(of) => Least {
            is_open: !piece.is_guess() && is_open(program, *of),
            ..alone(0)
        },
        What::Type(call) => bodies[call.body],
        What::Unknown | What::Other => Least {
            past: Bound::Unknown,
            ..alone(0)
        },
    };
    let min = match &piece.often {
        Often::Once => None,
        Often::Many(min) => Some(*min),
        Often::Times(_) | Often::ToEnd | Often::Until => Some(0),
    };
    if let Some(min) = min {
        let least_past = match least.past {
            Bound::Is(past) if past < 0 => Bound::Unknown,
            Bound::Is(_) => Bound::Is(0),
            Bound::Never if min == 0 => Bound::Is(0),
            past => past,
        };
        least = Least {
            bytes: match min {
                0 => Bound::Is(0),
                _ => least.bytes,
            },
            past: match is_text {
                true => least_past,
                false => least.past,
            },
            is_open: false,
            ..least
        };
    }
    if piece.named.is_some() {
        return Least {
            bytes: Bound::Is(0),
            past: Bound::Unknown,
            in_ten: true,
            is_open: false,
            ..least
        };
    }
    if let Some(means) = piece.means {
        least = least_meant(means, piece.inside, least);
    }
    if piece.cond.is_some() && piece.is_field {
        least.bytes = Bound::Is(0);
        least.is_open = false;
        if piece.inside == Inside::Bytes {
            least.past = least.past.min(Bound::Is(0));
        }
    }
    least
}

fn least_meant(means: &Meaning, inside: Inside, held: Least) -> Least {
    let less = |by: usize| held.bytes.and(Bound::Is(-(by as i64)));
    let mut but = ByteSet::EMPTY;
    let past = match (inside, means) {
        (Inside::Names, _) => Bound::Never,
        (Inside::Values, Meaning::Text) => {
            but = held.but;
            held.past
        }
        (Inside::Values, Meaning::Is(Constant::Str(text))) => less(text.len()),
        (Inside::Values, Meaning::Char) => less(char::MAX_LEN_UTF8),
        (Inside::Bytes, Meaning::Is(Constant::Str(text))) => match less(text.len()) {
            // It is not taken by a text that has no such byte.
            Bound::Is(past) if past < 0 => {
                but = ByteSet::of(&text.as_bytes()[..1.min(text.len())]);
                Bound::Never
            }
            past => past,
        },
        (Inside::Bytes, Meaning::Char) => match held.bytes {
            Bound::Is(bytes) if bytes >= char::MAX_LEN_UTF8 as i64 => less(char::MAX_LEN_UTF8),
            Bound::Is(bytes) if bytes >= 1 => {
                but = ByteSet::span(0x80, 0xff);
                less(1)
            }
            Bound::Never => Bound::Never,
            _ => Bound::Unknown,
        },
        _ => Bound::Never,
    };
    Least {
        past,
        but,
        in_ten: *means == Meaning::Number { base: 10 },
        ..held
    }
}

/// Whether reading a piece depends on what follows, whatever that is.
fn is_open(program: &Program, piece: Id) -> bool {
    let ahead = Ahead::new(program, &[], false);
    ahead.after(Has::Read(piece), None).is_none() && !ahead.was_past()
}

impl Least {
    /// The least that a value of this form is written in, `text` being its
    /// bytes when it is one.
    pub fn bytes(&self, text: Option<&[u8]>) -> usize {
        let has = |text: &[u8]| !self.but.is_empty() && text.iter().any(|one| self.but.has(*one));
        let bound = match text {
            None => self.bytes,
            Some(text) => match self.past {
                Bound::Is(past) if !has(text) => Bound::Is(past.saturating_add(text.len() as i64)),
                Bound::Never if !has(text) => Bound::Never,
                _ => self.bytes,
            },
        };
        match bound {
            Bound::Never => usize::MAX,
            Bound::Is(bytes) => usize::try_from(bytes).unwrap_or(0),
            Bound::Unknown => 0,
        }
    }
}

/// Which alternatives are tried for what comes next.
fn by(program: &Program, all: &[Id], inside: Inside, costs: &mut costs::Maker) -> By {
    let of = |at: usize| &program.pieces[all[at]];
    let (every, idle) = {
        let is_idle = |at: &usize| of(*at).facts.is_idle || of(*at).facts.stops;
        let every = 0..all.len();
        (every.clone(), every.filter(is_idle).collect::<Vec<usize>>())
    };
    match inside {
        Inside::Names => By::Names,
        Inside::Values => {
            let mut looked = STARTS;
            let forms = (0..FORMS).map(|form| {
                let is_text = TEXTS.meets(Forms::one(form));
                let holds_others = OTHERS.meets(Forms::one(form));
                let takes = Forms::one(form);
                let is_taken = |at: &usize| {
                    let facts = &of(*at).facts;
                    form != Form::End as usize && (facts.takes.meets(takes) || facts.stops)
                };
                let mut tried: Vec<usize> = every.clone().filter(is_taken).collect();
                let least = |at: usize| of(at).least;
                if !holds_others {
                    // The one that may be the best is tried first.
                    tried.sort_by_key(|at| {
                        let least = least(*at);
                        let bytes = match is_text {
                            true => least.past,
                            false => least.bytes,
                        };
                        (least.is_open, !least.in_ten, bytes, *at)
                    });
                }
                let taking = tried.len();
                let mut idle: Vec<usize> = idle.clone();
                idle.retain(|at| !tried.contains(at));
                idle.sort_by_key(|at| (least(*at).is_open, least(*at).bytes, *at));
                tried.extend(idle);
                let next = match form == Form::End as usize {
                    true => Forms::NONE,
                    false => takes,
                };
                let mut starts = |at: usize| starts_in(program, all[at], next, 0, &mut looked).0;
                let others = || every.clone().filter(|at| !tried.contains(at));
                let left = others().fold(ByteSet::EMPTY, |set, at| set.or(starts(at)));
                let cost = others().map(|at| costs.tried(all[at], next));
                let cost = cost.fold(Cost::default(), Cost::and);
                let mut of_each =
                    |at: &usize| costs.tried(all[*at], next).and(costs.before(&all[..*at]));
                Tried {
                    left,
                    cost,
                    costs: tried.iter().map(&mut of_each).collect(),
                    all: tried,
                    taking,
                }
            });
            By::Form(forms.collect())
        }
        Inside::Bytes => {
            let mut lists: Vec<Tried> = Vec::new();
            let mut numbers = Vec::with_capacity(257);
            for next in (0..=255).map(Some).chain([None]) {
                let is_taken = |at: &usize| {
                    let facts = &of(*at).facts;
                    next.is_some_and(|next| facts.eats.has(next) || facts.stops)
                };
                let mut tried: Vec<usize> = every.clone().filter(is_taken).collect();
                let taking = tried.len();
                let idle = idle.iter().filter(|at| !is_taken(at));
                tried.extend(idle);
                // The others write nothing of a text.
                let tried = Tried {
                    all: tried,
                    taking,
                    ..Tried::default()
                };
                let same = lists.iter().position(|one| *one == tried);
                numbers.push(same.unwrap_or(lists.len()));
                if same.is_none() {
                    lists.push(tried);
                }
            }
            By::Byte {
                of: numbers,
                all: lists,
            }
        }
    }
}

/// The values that hold others.
const OTHERS: Forms = Forms::of(&[
    Form::NoItem,
    Form::Items,
    Form::NoEntry,
    Form::Entries,
    Form::Undecoded,
]);

/// How many pieces what follows looks into, and one inside the other: the
/// same as where it is looked at ahead, which would end it a little later.
const STARTS: usize = 10_000;
const DEEP: usize = 64;

/// What a piece may start with, and whether it may be written without a byte.
type Starts = (ByteSet, bool);

const EVERY: Starts = (ByteSet::EMPTY.inverted(), true);

pub(super) fn starts_with(program: &Program, piece: Id) -> Starts {
    starts_in(program, piece, Forms::ALL, 0, &mut STARTS.clone())
}

/// The same when the next value is one of these. `left`: how many pieces may
/// still be looked into.
fn starts_in(program: &Program, piece: Id, forms: Forms, deep: usize, left: &mut usize) -> Starts {
    let id = piece;
    let piece = &program.pieces[id];
    if piece.inside == Inside::Names {
        return EVERY;
    }
    let mut inner = forms;
    if let (Some(means), Inside::Values) = (piece.means, piece.inside) {
        let every = Facts {
            is_idle: true,
            takes: Forms::ALL,
            ..Facts::default()
        };
        if !meant(means, piece.inside, every).takes.meets(forms) {
            return (ByteSet::EMPTY, piece.cond.is_some());
        }
        inner = Forms::ALL;
    }
    let (all, is_none) = first_of(program, id, inner, deep, left);
    let is_once = matches!(piece.often, Often::Once) && piece.cond.is_none();
    (all, is_none || !is_once)
}

fn first_of(program: &Program, piece: Id, inner: Forms, deep: usize, left: &mut usize) -> Starts {
    *left = left.saturating_sub(1);
    if deep > DEEP || *left == 0 {
        return EVERY;
    }
    let piece = &program.pieces[piece];
    if piece.written == Inside::Names {
        return EVERY;
    }
    let first = |bytes: &[u8]| match bytes.first() {
        Some(first) => (ByteSet::of(&[*first]), false),
        None => (ByteSet::EMPTY, true),
    };
    match &piece.what {
        What::Lit(bytes) => first(bytes),
        What::Run(run) if piece.written == Inside::Bytes => (run.set, run.min == 0),
        What::Run(run) if run.min == 0 => (ByteSet::EMPTY, true),
        What::Run(run) => first(run.filler.as_slice()),
        What::Ahead(_) | What::Not(_) => (ByteSet::EMPTY, true),
        What::Choice(choice) => {
            let mut found = (ByteSet::EMPTY, false);
            for one in &choice.all {
                let (all, is_none) = starts_in(program, *one, inner, deep + 1, left);
                found = (found.0.or(all), found.1 || is_none);
            }
            found
        }
        What::Type(call) => {
            let (mut found, mut forms) = (ByteSet::EMPTY, inner);
            let mut is_none = true;
            for one in &program.bodies[call.body].pieces {
                let (all, may_be_none) = starts_in(program, *one, forms, deep + 1, left);
                found = found.or(all);
                is_none = may_be_none;
                if !is_none {
                    break;
                }
                // What comes after it may be of the next value.
                if program.pieces[*one].facts.takes.meets(forms) {
                    forms = Forms::ALL;
                }
            }
            (found, is_none)
        }
        What::Unknown | What::Other => (ByteSet::EMPTY, false),
    }
}
