//! How much the printer looks at for what is not tried here, or not as it
//! does it, so that what it would not end is not written here without it.
//!
//! The printer tries the alternatives of each choice, whatever the value is,
//! and stops where they are too many for the value. An alternative that is
//! left out here costs it all the same: what it looks at before it has to
//! take a value that it cannot take. So each choice that is made here counts
//! for the alternatives that are not tried too, and each piece that is gone
//! into for the pieces in it.

use std::collections::HashMap;

use super::super::worth::{FORMS, Form, Forms};
use super::choices::{Facts, meant};
use super::program::{Id, Inside, Often, Program, What};
use crate::model::Meaning;

/// In how many ways a number may be written, and how many digits it may have
/// where they are one piece each.
const WAYS: u64 = 9;
const DIGITS: u64 = 40;

/// How many pieces.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct Cost {
    /// By the greatest number that a type is handed: how long what is indented
    /// may be, and how many lengths are tried.
    by: [u64; 3],
    /// More of them for each byte of the text that is written.
    each: u64,
}

impl Cost {
    const NONE: Cost = Cost::of(0);
    const ONE: Cost = Cost::of(1);
    /// So much that the printer may not end.
    pub const ALL: Cost = Cost {
        by: [u64::MAX; 3],
        each: u64::MAX,
    };

    pub const fn of(pieces: u64) -> Cost {
        Cost {
            by: [pieces, 0, 0],
            each: 0,
        }
    }

    pub fn and(self, other: Cost) -> Cost {
        Cost {
            by: std::array::from_fn(|at| self.by[at].saturating_add(other.by[at])),
            each: self.each.saturating_add(other.each),
        }
    }

    /// The most of each.
    fn or(self, other: Cost) -> Cost {
        Cost {
            by: std::array::from_fn(|at| self.by[at].max(other.by[at])),
            each: self.each.max(other.each),
        }
    }

    /// So many times, `by` for each of the number and `more`.
    fn times(self, by: u64, more: u64) -> Cost {
        let Cost {
            by: [a, b, c],
            each,
        } = self;
        if by > 0 && (c > 0 || each > 0) {
            return Cost::ALL;
        }
        let of = |same: u64, less: u64| {
            let less = less.saturating_mul(by);
            same.saturating_mul(more).saturating_add(less)
        };
        Cost {
            by: [of(a, 0), of(b, a), of(c, b)],
            each: each.saturating_mul(more),
        }
    }

    /// Where the number is `by` for each of another one and `more`.
    fn within(self, by: u64, more: u64) -> Cost {
        let Cost {
            by: [a, b, c],
            each,
        } = self;
        let squared = Cost::of(c).times(by, more).times(by, more);
        let all = Cost::of(a).and(Cost::of(b).times(by, more)).and(squared);
        Cost { each, ..all }
    }

    /// The same whatever a type is handed and however long a text is, when it
    /// is: that is so of most.
    #[inline]
    pub fn alone(self) -> Option<u64> {
        let [alone, b, c] = self.by;
        (b | c | self.each == 0).then_some(alone)
    }

    /// For a type that is handed no more than this, and for a text of so many
    /// bytes.
    pub fn at(self, most: u64, long: usize) -> u64 {
        let [a, b, c] = self.by;
        let more = c.saturating_mul(most).saturating_add(b);
        let each = self.each.saturating_mul(long as u64);
        let all = more.saturating_mul(most).saturating_add(a);
        all.saturating_add(each)
    }
}

/// What each piece costs.
#[derive(Default)]
pub(super) struct Costs {
    /// To see whether it is there, from a byte.
    pub reads: Vec<u64>,
    /// To go into it, but for the choices in it that a value is for: each of
    /// these counts when it is made.
    pub own: Vec<Cost>,
    pub bodies: Vec<Cost>,
    /// To write a byte of a text in it.
    pub each: Vec<u64>,
    /// To try it once more where nothing in it takes the next value.
    pub past: Vec<Cost>,
}

impl Costs {
    /// `program`: once it is known what its pieces take.
    pub fn new(program: &Program) -> Costs {
        let mut maker = Maker::new(program);
        let is_many = |id: &Id| matches!(program.pieces[*id].often, Often::Many(_));
        let all = 0..program.pieces.len();
        let past = all.clone().map(|id| match is_many(&id) {
            true => maker.past(id),
            false => Cost::NONE,
        });
        let past = past.collect();
        Costs {
            past,
            reads: all.clone().map(|id| maker.read(id)).collect(),
            each: all.clone().map(|id| maker.text_in(id)).collect(),
            bodies: (0..program.bodies.len())
                .map(|id| maker.own_type(id))
                .collect(),
            own: all.map(|id| maker.own(id)).collect(),
        }
    }

    /// What it costs to go into a piece of a choice, which is not to be read
    /// as any of these.
    pub fn alternative(&self, piece: Id, before: &[Id]) -> Cost {
        let asked = |all: u64, id: &Id| all.saturating_add(self.reads[*id].saturating_mul(2));
        self.own[piece].and(Cost::of(before.iter().fold(0, asked)))
    }
}

pub(super) struct Maker<'p, 'a> {
    program: &'p Program<'a>,
    reads: Vec<Option<u64>>,
    read_types: Vec<Option<u64>>,
    texts: Vec<Option<u64>>,
    owns: Vec<Option<Cost>>,
    own_types: Vec<Option<Cost>>,
    pieces: HashMap<(Id, Forms), Cost>,
    bodies: HashMap<(Id, Forms), Cost>,
}

impl<'p, 'a> Maker<'p, 'a> {
    pub fn new(program: &'p Program<'a>) -> Maker<'p, 'a> {
        let (pieces, bodies) = (program.pieces.len(), program.bodies.len());
        Maker {
            program,
            reads: vec![None; pieces],
            read_types: vec![None; bodies],
            texts: vec![None; pieces],
            owns: vec![None; pieces],
            own_types: vec![None; bodies],
            pieces: HashMap::new(),
            bodies: HashMap::new(),
        }
    }

    fn read(&mut self, id: Id) -> u64 {
        if let Some(known) = self.reads[id] {
            return known;
        }
        // What is in itself takes a byte before.
        self.reads[id] = Some(1);
        let program = self.program;
        let read = match &program.pieces[id].what {
            What::Choice(choice) => self.read_all(&choice.all),
            What::Ahead(of) | What::Not(of) => self.read_all(&[*of]),
            What::Type(call) => match self.read_types[call.body] {
                Some(known) => known,
                None => {
                    self.read_types[call.body] = Some(1);
                    let read = self.read_in_turn(&program.bodies[call.body].pieces);
                    self.read_types[call.body] = Some(read);
                    read
                }
            },
            _ => 1,
        };
        self.reads[id] = Some(read);
        read
    }

    fn read_all(&mut self, pieces: &[Id]) -> u64 {
        let one = |all: u64, id: &Id| all.saturating_add(self.read(*id));
        pieces.iter().fold(1, one)
    }

    /// The same for pieces that follow each other: most are not there from
    /// their first byte.
    fn read_in_turn(&mut self, pieces: &[Id]) -> u64 {
        let may_be_none = |id: &&Id| self.program.readers.may_be_none(**id);
        let long = pieces.iter().take_while(may_be_none).count();
        self.read_all(&pieces[..pieces.len().min(long + 1)])
    }

    /// The same for something that is asked of what follows: it is looked at
    /// where it is, and again when there is more.
    fn asked(&mut self, id: Id) -> Cost {
        Cost::of(self.read(id).saturating_mul(2))
    }

    /// The same for those that an alternative is not to be read as.
    pub fn before(&mut self, all: &[Id]) -> Cost {
        (all.iter()).fold(Cost::NONE, |sum, id| sum.and(self.asked(*id)))
    }

    /// What it costs to try a piece for a value of one of these forms, which
    /// it does not take, or which is a text or a number that it does.
    pub fn tried(&mut self, id: Id, forms: Forms) -> Cost {
        if let Some(known) = self.pieces.get(&(id, forms)) {
            return *known;
        }
        self.pieces.insert((id, forms), Cost::ALL);
        let piece = &self.program.pieces[id];
        let every = Facts {
            is_idle: true,
            takes: Forms::ALL,
            ..Facts::default()
        };
        let once = match (piece.inside, piece.means) {
            (Inside::Names, _) => Cost::ALL,
            (Inside::Bytes, _) => Cost::of(self.text(id)),
            (Inside::Values, None) => self.tried_in(id, forms),
            (Inside::Values, Some(means)) => match means {
                _ if !meant(means, piece.inside, every).takes.meets(forms) => Cost::NONE,
                Meaning::Is(_) => self.tried_in(id, Forms::NONE),
                Meaning::Text => {
                    let each = self.text_in(id);
                    Cost {
                        each,
                        ..Cost::of(each)
                    }
                }
                Meaning::Number { .. } => Cost::of(self.number(id)),
                Meaning::List | Meaning::Map if !piece.facts.takes.meets(forms) => {
                    self.tried_in(id, Forms::NONE)
                }
                Meaning::List | Meaning::Map | Meaning::Char => Cost::ALL,
            },
        };
        let all = match &piece.often {
            Often::Once => once,
            Often::Times(times) => self.times(once, times.most()),
            // It is tried once more, and then alone.
            Often::Many(min) => {
                let asked = self.asked(id);
                once.times(0, min.saturating_add(2)).and(asked)
            }
            Often::ToEnd | Often::Until => once.times(0, 2),
        };
        let all = all.and(Cost::ONE);
        self.pieces.insert((id, forms), all);
        all
    }

    fn times(&self, once: Cost, most: Option<(u64, u64)>) -> Cost {
        most.map_or(Cost::ALL, |(by, more)| once.and(Cost::ONE).times(by, more))
    }

    fn tried_in(&mut self, id: Id, forms: Forms) -> Cost {
        let program = self.program;
        match &program.pieces[id].what {
            What::Lit(_) | What::Run(_) | What::Unknown | What::Other => Cost::ONE,
            What::Ahead(of) | What::Not(of) => self.asked(*of),
            What::Choice(choice) => {
                let all = choice.all.iter().map(|one| self.tried(*one, forms));
                let all = all.fold(Cost::ONE, Cost::and);
                all.and(self.before(&choice.all))
            }
            What::Type(call) => {
                let body = self.tried_type(call.body, forms);
                match call.most() {
                    Some((by, more)) => body.within(by, more),
                    None => Cost::ALL,
                }
            }
        }
    }

    fn tried_type(&mut self, body: Id, forms: Forms) -> Cost {
        if let Some(known) = self.bodies.get(&(body, forms)) {
            return *known;
        }
        self.bodies.insert((body, forms), Cost::ALL);
        let program = self.program;
        let mut each = Vec::new();
        let mut next = forms;
        for id in &program.bodies[body].pieces {
            let facts = &program.pieces[*id].facts;
            each.push((*id, self.tried(*id, next)));
            match facts.takes.meets(next) {
                // What comes next is not known.
                true => next = Forms::ALL,
                false if !facts.is_idle => break,
                false => {}
            }
        }
        let mut all = Cost::NONE;
        for (id, cost) in each.into_iter().rev() {
            all = all.and(cost);
            if program.pieces[id].is_guess() {
                // What follows is tried for each length.
                all = all.times(1, 3);
            }
        }
        let all = all.and(Cost::ONE);
        self.bodies.insert((body, forms), all);
        all
    }

    fn past(&mut self, id: Id) -> Cost {
        let program = self.program;
        let takes = program.pieces[id].element.takes;
        let left = (0..FORMS).map(Forms::one).filter(|form| !form.meets(takes));
        let left: Vec<Forms> = left.collect();
        let all = left.into_iter().map(|form| self.tried(id, form));
        all.fold(Cost::NONE, Cost::or)
    }

    /// What it costs to write what is in a piece for a byte of a text.
    fn text_in(&mut self, id: Id) -> u64 {
        let program = self.program;
        match &program.pieces[id].what {
            What::Lit(_) | What::Run(_) | What::Unknown | What::Other => 1,
            What::Ahead(of) | What::Not(of) => self.asked(*of).at(0, 0),
            What::Choice(choice) => {
                let before = self.before(&choice.all).at(0, 0);
                let one = |all: u64, id: &Id| all.saturating_add(self.text(*id));
                choice.all.iter().fold(before, one)
            }
            What::Type(call) => {
                let one = |all: u64, id: &Id| all.saturating_add(self.text(*id));
                program.bodies[call.body].pieces.iter().fold(1, one)
            }
        }
    }

    fn text(&mut self, id: Id) -> u64 {
        if let Some(known) = self.texts[id] {
            return known;
        }
        // What is in itself takes a byte before.
        self.texts[id] = Some(1);
        let piece = &self.program.pieces[id];
        let once = match piece.means {
            None | Some(Meaning::Text) => self.text_in(id),
            Some(Meaning::Number { .. }) => self.number(id),
            Some(Meaning::Char) => self.tried_in(id, Forms::of(&[Form::Char])).at(0, 1),
            Some(_) => self.tried_in(id, Forms::NONE).at(0, 1),
        };
        let all = match &piece.often {
            Often::Times(times) => self.times(Cost::of(once), times.most()).at(0, 0),
            Often::Many(_) => once
                .saturating_mul(2)
                .saturating_add(self.asked(id).at(0, 0)),
            _ => once,
        };
        let all = all.saturating_add(1);
        self.texts[id] = Some(all);
        all
    }

    fn number(&mut self, id: Id) -> u64 {
        let digits = match self.program.pieces[id].often {
            Often::Once => 1,
            _ => DIGITS,
        };
        self.text_in(id).saturating_mul(WAYS * digits)
    }

    fn own(&mut self, id: Id) -> Cost {
        if let Some(known) = self.owns[id] {
            return known;
        }
        // It counts when it is gone into again.
        self.owns[id] = Some(Cost::NONE);
        let program = self.program;
        let piece = &program.pieces[id];
        let once = match &piece.what {
            _ if matches!(piece.means, Some(Meaning::Text)) => Cost::of(self.text_in(id)),
            _ if matches!(piece.means, Some(Meaning::Number { .. })) => Cost::of(self.number(id)),
            _ if piece.written == Inside::Bytes => Cost::of(self.text_in(id)),
            What::Choice(choice) => {
                let mut all = choice.all.iter().map(|one| &program.pieces[*one].facts);
                match all.any(|facts| facts.stops || facts.takes != Forms::NONE) {
                    true => Cost::ONE,
                    false => self.tried_in(id, Forms::NONE),
                }
            }
            What::Type(call) => match (self.own_type(call.body), call.most()) {
                (body, Some((by, more))) => body.within(by, more),
                (_, None) => Cost::ALL,
            },
            _ => self.tried_in(id, Forms::NONE),
        };
        let all = match &piece.often {
            Often::Times(times) => self.times(once, times.most()),
            Often::Many(_) => once.and(self.asked(id)),
            _ => once,
        };
        let all = all.and(Cost::ONE);
        self.owns[id] = Some(all);
        all
    }

    fn own_type(&mut self, body: Id) -> Cost {
        if let Some(known) = self.own_types[body] {
            return known;
        }
        self.own_types[body] = Some(Cost::NONE);
        let program = self.program;
        let mut all = Cost::ONE;
        for id in program.bodies[body].pieces.iter().rev() {
            all = all.and(self.own(*id));
        }
        self.own_types[body] = Some(all);
        all
    }
}
