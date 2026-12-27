//! The steps that write a text, made from its description once: what can be
//! worked out before any value is known is worked out here.
//!
//! What means nothing is there as the bytes that it is, and bytes that follow
//! each other are one step. What has to hold of what follows is left out when
//! it always does. A choice says for each form of value which alternatives
//! may write it, the one that may be the shortest first. A text that is
//! written as it is has a table that reads it, and one with escapes has a
//! table of what stands for each byte.

use super::super::worth::{FORMS, Forms};
use super::super::{LEVELS, Sort, TYPES};
use super::ahead::{Ahead, Has};
use super::choices::{Choice, Facts, LONGEST, Tried, starts_with};
use super::costs::Cost;
use super::follow::{self, Next};
use super::own::{Own, Rest};
use super::program::{Id, Inside, Often, Program, Scope, Start, What};
use crate::model::{Constant, Meaning};
use crate::plan::ByteSet;

/// How many steps a type is, and how many bytes they put, to be copied where
/// it is named.
const SHORT: (usize, usize) = (24, 64);

/// How many choices are looked into, one inside the other, for what is
/// written for a byte. This ends a type that is in itself: of others, no more
/// than half as many are written at once, since each is two pieces deep where
/// it is looked at ahead.
const DEEP: usize = 64;

/// Steps, by their number.
pub(super) type Block = usize;

/// The steps of a text, and what they name by its number.
#[derive(Default)]
pub(super) struct Steps {
    pub blocks: Vec<Vec<Step>>,
    pub picks: Vec<Pick>,
    /// What has to hold of what follows.
    pub rests: Vec<Rest>,
    pub texts: Vec<Text>,
    pub start: Block,
    /// How many types that are named by their number may be written one
    /// inside the other.
    pub most: usize,
}

#[derive(Clone)]
pub(super) enum Step {
    Put(Box<[u8]>),
    /// Something that has to hold of what follows, by its number.
    Rest(usize),
    /// The same for what was written in a choice that is over.
    Past(usize),
    /// The same where the next byte settles it, whichever it is: how many
    /// pieces the printer looks at for it.
    Settled(u64),
    /// The same steps, or the same bytes, as many times as a piece says.
    Times(Id, Result<Box<[u8]>, Block>),
    /// When the condition of a piece holds.
    If(Id, Block),
    /// The condition of a piece has to hold.
    Must(Id),
    /// The type of a piece, with what is around who names it, with what it is
    /// handed, or with nothing.
    Same(Id, Block),
    Handed(Id, Block),
    Alone(Id, Block),
    Guess(Id, Block),
    Pick(usize),
    /// The same where nothing is taken, and one alternative is the best that
    /// starts with this byte: its steps, when what is before lets that byte
    /// follow.
    Least(u8, Block, usize),
    /// The next value, and what is written of it.
    Meant(Id, Block),
    /// The same for one that is written as a text.
    Text(Id, usize),
    Many(Id, Block),
    /// What is given by its name in a structure, each one that is left when
    /// it is repeated.
    Named(Id, Named),
    /// This cannot be written so.
    Unsure,
}

/// How a value is written that has a name in a structure.
#[derive(Clone, Copy)]
pub(super) enum Named {
    Value(Block),
    Names(Block),
    Bytes(usize),
}

/// A choice.
pub(super) struct Pick {
    pub piece: Id,
    pub all: Vec<Alternative>,
    /// Which are tried for each form of value.
    pub of: [u8; FORMS],
    pub lists: Vec<Tried>,
    /// Whether it is made in a structure, whose values have names.
    pub is_named: bool,
}

impl Pick {
    /// Whether none of the alternatives before one reads from this byte,
    /// which that one starts with.
    pub fn is_apart(&self, program: &Program, at: usize, first: Option<u8>) -> bool {
        match &program.pieces[self.piece].what {
            What::Choice(choice) => choice.is_apart(program, at, first),
            _ => false,
        }
    }
}

pub(super) struct Alternative {
    pub piece: Id,
    pub block: Block,
    /// Whether none of those before it is ever read where it stands.
    pub is_apart: bool,
    /// What it costs to be gone into.
    pub cost: Cost,
}

/// How the bytes of a text are written.
pub(super) enum Text {
    /// As they are, by this piece.
    Own(Own),
    Units(Box<Units>),
    Unsure,
}

/// A text written one part after the other: bytes that stay as they are, and
/// what stands for the others.
pub(super) struct Units {
    pub min: u64,
    /// The bytes that stay as they are.
    pub set: ByteSet,
    pub of: [u16; 256],
    pub all: Vec<Unit>,
    /// What rests on what follows a run, and all of them.
    pub past_run: Option<Past>,
    pub no_more: Past,
}

/// What has to hold of what follows, or how many pieces the printer looks at
/// for it when the next byte settles it.
#[derive(Clone, Copy, PartialEq)]
pub(super) enum Past {
    Rest(Rest),
    Settled(u64),
}

#[derive(Clone, PartialEq)]
pub(super) enum Unit {
    None,
    /// The byte as it is, by this run of these, with those that follow.
    Own {
        run: Id,
        set: ByteSet,
    },
    Fixed(Box<[u8]>),
    /// A character, which has to be read as none of these.
    Char(Block, Vec<Id>),
    Unsure,
}

/// Makes the steps of a program.
struct Maker<'p, 'a> {
    program: &'p Program<'a>,
    made: Steps,
    known: Vec<Option<Block>>,
    making: Vec<bool>,
    circles: Vec<bool>,
    /// Whether what each type writes of a text is that text, once it is known.
    owns: Vec<Option<bool>>,
    /// The steps of each piece that means a character.
    chars: Vec<Option<Block>>,
}

impl Steps {
    pub fn new(program: &Program) -> Steps {
        follow::settled(program, &Steps::all(program))
    }

    /// The steps with all that rests on what follows.
    fn all(program: &Program) -> Steps {
        let count = program.bodies.len();
        let mut maker = Maker {
            program,
            made: Steps::default(),
            known: vec![None; count],
            making: vec![false; count],
            circles: vec![false; count],
            owns: vec![None; count],
            chars: vec![None; program.pieces.len()],
        };
        let start = match program.start {
            Start::Body(body) => maker.body(body),
            Start::Piece(piece) => {
                let steps = maker.steps(&[piece]);
                maker.block(steps)
            }
        };
        maker.made.most = maker.most();
        maker.made.start = start;
        maker.made
    }
}

/// How many types are one inside the other, and how many types and choices.
#[derive(Clone, Copy, Default)]
struct Deep {
    types: usize,
    levels: usize,
}

impl Deep {
    /// The most of each.
    fn max(self, other: Deep) -> Deep {
        Deep {
            types: self.types.max(other.types),
            levels: self.levels.max(other.levels),
        }
    }
}

fn is_short(steps: &[Step]) -> bool {
    let bytes = steps.iter().map(|step| match step {
        Step::Put(bytes) => bytes.len(),
        _ => 0,
    });
    steps.len() <= SHORT.0 && bytes.sum::<usize>() <= SHORT.1
}

impl Maker<'_, '_> {
    fn ahead<'o>(&'o self, out: &'o [u8]) -> Ahead<'o, 'o> {
        Ahead::new(self.program, out, false)
    }

    fn block(&mut self, steps: Vec<Step>) -> Block {
        self.made.blocks.push(steps);
        self.made.blocks.len() - 1
    }

    /// The steps of a type.
    fn body(&mut self, body: Id) -> Block {
        if let Some(block) = self.known[body] {
            self.circles[body] |= self.making[body];
            return block;
        }
        let block = self.block(Vec::new());
        self.known[body] = Some(block);
        self.making[body] = true;
        let steps = self.steps(&self.program.bodies[body].pieces);
        self.making[body] = false;
        self.made.blocks[block] = steps;
        block
    }

    /// How many types may be written one inside the other of those that are
    /// named by their number, with all that is copied in each: no more than
    /// the printer writes.
    fn most(&self) -> usize {
        let count = self.program.bodies.len();
        let mut known = vec![None; count];
        let mut deepest = match self.program.start {
            Start::Body(_) => Deep::default(),
            Start::Piece(piece) => self.deep_in(piece, &mut known),
        };
        for body in 0..count {
            deepest = deepest.max(self.deep(body, &mut known));
        }
        (TYPES / (deepest.types + 1)).min(LEVELS / (deepest.levels + 1))
    }

    /// How many types are inside one another in a type, until one that may be
    /// in itself.
    fn deep(&self, body: Id, known: &mut [Option<Deep>]) -> Deep {
        if let Some(deep) = known[body] {
            return deep;
        }
        known[body] = Some(Deep::default());
        let mut deepest = Deep::default();
        for piece in &self.program.bodies[body].pieces {
            deepest = deepest.max(self.deep_in(*piece, known));
        }
        let deep = Deep {
            types: deepest.types + 1,
            levels: deepest.levels + 1,
        };
        known[body] = Some(deep);
        deep
    }

    fn deep_in(&self, piece: Id, known: &mut [Option<Deep>]) -> Deep {
        match &self.program.pieces[piece].what {
            What::Choice(choice) => {
                let mut deepest = Deep::default();
                for one in &choice.all {
                    deepest = deepest.max(self.deep_in(*one, known));
                }
                Deep {
                    levels: deepest.levels + 1,
                    ..deepest
                }
            }
            What::Type(call) if !self.circles[call.body] => self.deep(call.body, known),
            _ => Deep::default(),
        }
    }

    /// The steps of pieces that follow each other.
    fn steps(&mut self, pieces: &[Id]) -> Vec<Step> {
        let mut steps = Vec::new();
        for (at, id) in pieces.iter().enumerate() {
            let piece = &self.program.pieces[*id];
            if piece.is_guess() {
                if piece.inside == Inside::Names {
                    steps.push(Step::Unsure);
                    return steps;
                }
                let then = self.steps(&pieces[at + 1..]);
                let then = self.block(then);
                steps.push(Step::Guess(*id, then));
                return steps;
            }
            self.settle(&mut steps, *id);
            if piece.cond.is_some() {
                let then = self.piece(*id);
                let then = self.block(then);
                steps.push(Step::If(*id, then));
            } else {
                let then = self.piece(*id);
                then.into_iter()
                    .for_each(|step| self.push(&mut steps, step));
            }
        }
        steps
    }

    /// Leaves out what always holds of what this piece starts with.
    fn settle(&self, steps: &mut Vec<Step>, next: Id) {
        if !matches!(steps.last(), Some(Step::Rest(_) | Step::Past(_))) {
            return;
        }
        let (starts, is_none) = starts_with(self.program, next);
        if is_none {
            return;
        }
        let ahead = self.ahead(&[]);
        let mut at = steps.len();
        while let Some(Step::Rest(rest) | Step::Past(rest)) = at.checked_sub(1).map(|at| &steps[at])
        {
            at -= 1;
            let holds = |byte: &u8| ahead.after(self.made.rests[*rest].has, Some(*byte));
            let mut all = (0..=255).filter(|byte| starts.has(*byte));
            if all.all(|byte| holds(&byte) == Some(true)) {
                steps.remove(at);
            }
        }
    }

    /// Adds a step: bytes to those before them, once what rests on them is
    /// looked at.
    fn push(&self, steps: &mut Vec<Step>, step: Step) {
        let Step::Put(bytes) = &step else {
            return steps.push(step);
        };
        if bytes.is_empty() {
            return;
        }
        let mut at = steps.len();
        while let Some(Step::Rest(rest) | Step::Past(rest)) = at.checked_sub(1).map(|at| &steps[at])
        {
            at -= 1;
            let has = self.made.rests[*rest].has;
            if self.ahead(bytes).holds(has, &Scope::default(), 0) == Some(true) {
                steps.remove(at);
            }
        }
        match steps.last_mut() {
            Some(Step::Put(before)) => *before = [&before[..], bytes].concat().into(),
            _ => steps.push(step),
        }
    }

    /// Something that has to hold of what follows, unless it always does.
    fn rest(&mut self, has: Has, doubt: bool) -> Option<Step> {
        let ahead = self.ahead(&[]);
        match ahead.after(has, None) {
            Some(true) => None,
            None if !ahead.was_past() => Some(Step::Rest(self.number(has, doubt))),
            _ => Some(Step::Unsure),
        }
    }

    /// What is repeated is not read once more.
    fn no_more(&mut self, id: Id) -> Step {
        Step::Rest(self.number(Has::NoMore(id), false))
    }

    fn number(&mut self, has: Has, doubt: bool) -> usize {
        let rest = Rest { has, doubt };
        let rests = &mut self.made.rests;
        let known = rests.iter().position(|one| *one == rest);
        known.unwrap_or_else(|| {
            rests.push(rest);
            rests.len() - 1
        })
    }

    /// The steps of a piece, whatever its condition is.
    fn piece(&mut self, id: Id) -> Vec<Step> {
        let piece = &self.program.pieces[id];
        if let Some(sort) = piece.named {
            let named = self.named(id, sort);
            let is_repeated = matches!(&named, Step::Named(..)) && !matches!(piece.often, Often::Once);
            let no_more = is_repeated.then(|| self.no_more(id));
            return [named].into_iter().chain(no_more).collect();
        }
        let is_known = match piece.inside {
            Inside::Values => true,
            Inside::Names => piece.means.is_none() && matches!(piece.often, Often::Once),
            Inside::Bytes => false,
        };
        if !is_known {
            return vec![Step::Unsure];
        }
        self.worth(id)
    }

    /// The step of a field that has a name in a structure.
    fn named(&mut self, id: Id, sort: Sort) -> Step {
        let piece = &self.program.pieces[id];
        let is_once = match piece.often {
            Often::Once => true,
            Often::Many(_) | Often::ToEnd => false,
            Often::Times(_) | Often::Until => return Step::Unsure,
        };
        if piece.name.is_some_and(|name| name.is_asked) {
            return Step::Unsure;
        }
        let how = match (sort, piece.means) {
            (Sort::Bytes, _) if !is_once || !self.is_own(id, false) => return Step::Unsure,
            (Sort::Bytes, _) => {
                self.made.texts.push(Text::Own(Own::new(id, Next::ANY)));
                Named::Bytes(self.made.texts.len() - 1)
            }
            // A text that is repeated is read once each time.
            (_, Some(Meaning::Text | Meaning::Number { .. })) if !is_once => return Step::Unsure,
            (Sort::Value, _) => {
                let steps = match is_once {
                    true => self.worth(id),
                    false => {
                        let steps = self.once(id);
                        match piece.means {
                            Some(_) => vec![Step::Meant(id, self.block(steps))],
                            None => steps,
                        }
                    }
                };
                Named::Value(self.block(steps))
            }
            (Sort::Names, _) => {
                let steps = self.once(id);
                Named::Names(self.block(steps))
            }
        };
        Step::Named(id, how)
    }

    /// The steps of a piece for what it is worth.
    fn worth(&mut self, id: Id) -> Vec<Step> {
        match self.program.pieces[id].means {
            None => self.often(id),
            Some(Meaning::Text | Meaning::Number { .. }) => {
                let text = self.text(id);
                self.made.texts.push(text);
                vec![Step::Text(id, self.made.texts.len() - 1)]
            }
            Some(_) => {
                let steps = self.often(id);
                vec![Step::Meant(id, self.block(steps))]
            }
        }
    }

    fn often(&mut self, id: Id) -> Vec<Step> {
        let piece = &self.program.pieces[id];
        match &piece.often {
            Often::Once => self.once(id),
            Often::Times(_) => {
                let one = match &piece.always {
                    Some(bytes) => Ok(bytes[..].into()),
                    None => {
                        let steps = self.once(id);
                        Err(self.block(steps))
                    }
                };
                vec![Step::Times(id, one)]
            }
            Often::Many(_) | Often::ToEnd if !piece.element.stops => {
                let steps = self.once(id);
                let block = self.block(steps);
                vec![Step::Many(id, block), self.no_more(id)]
            }
            _ => vec![Step::Unsure],
        }
    }

    fn once(&mut self, id: Id) -> Vec<Step> {
        let program = self.program;
        let piece = &program.pieces[id];
        let mut steps = Vec::new();
        match &piece.what {
            What::Lit(bytes) => self.push(&mut steps, Step::Put((*bytes).into())),
            What::Run(run) => {
                let is_asked = piece.name.is_some_and(|name| name.is_asked);
                let bytes = match run.filler {
                    _ if is_asked || run.min > LONGEST => return vec![Step::Unsure],
                    Some(byte) => vec![byte; run.min],
                    None if run.min == 0 => Vec::new(),
                    None => return vec![Step::Unsure],
                };
                self.push(&mut steps, Step::Put(bytes.into()));
                if run.min < run.max {
                    steps.extend(self.rest(Has::NoneOf(id), false));
                }
            }
            What::Ahead(of) => steps.extend(self.rest(Has::Read(*of), true)),
            What::Not(of) => steps.extend(self.rest(Has::NotRead(*of), true)),
            What::Choice(choice) => return self.choice(id, choice),
            What::Type(call) => {
                let block = self.body(call.body);
                let is_alone = call.is_closed();
                let is_short = is_short(&self.made.blocks[block]);
                let is_here = call.is_same || is_alone && !self.has_names(call.body);
                if is_here && is_short && !self.making[call.body] && !self.circles[call.body] {
                    return self.made.blocks[block].clone();
                }
                steps.push(match call.is_same {
                    true => Step::Same(id, block),
                    false if is_alone => Step::Alone(id, block),
                    false => Step::Handed(id, block),
                });
            }
            What::Unknown | What::Other => steps.push(Step::Unsure),
        }
        steps
    }

    /// Whether something in a type goes by what is around it.
    fn has_names(&self, body: Id) -> bool {
        let pieces = &self.program.bodies[body].pieces;
        !(pieces.iter()).all(|one| self.program.pieces[*one].is_fixed)
            || pieces
                .iter()
                .any(|one| self.program.pieces[*one].name.is_some())
    }

    fn choice(&mut self, id: Id, choice: &Choice) -> Vec<Step> {
        let program = self.program;
        let all = choice.all.iter().enumerate().map(|(at, piece)| {
            let mut steps = Vec::new();
            if program.pieces[*piece].cond.is_some() {
                steps.push(Step::Must(*piece));
            }
            for step in self.piece(*piece) {
                self.push(&mut steps, step);
            }
            Alternative {
                piece: *piece,
                block: self.block(steps),
                is_apart: self.is_apart(choice, at),
                cost: program.costs.alternative(*piece, &choice.all[..at]),
            }
        });
        let all: Vec<Alternative> = all.collect();
        let pieces = || choice.all.iter().map(|one| &program.pieces[*one].facts);
        let takes = |facts: &Facts| facts.stops || facts.takes != Forms::NONE;
        let least = match pieces().any(takes) {
            true => None,
            false => self.idle(choice, &all),
        };
        if let Some((steps, true)) = least {
            return steps;
        }
        let mut pick = Pick {
            piece: id,
            all,
            of: [0; FORMS],
            lists: Vec::new(),
            is_named: program.pieces[id].written == Inside::Names,
        };
        if pick.is_named {
            // Its values are looked for by their names.
            let all: Vec<usize> = (0..pick.all.len()).collect();
            let taking = pick.all.len();
            pick.lists.push(Tried {
                costs: vec![Cost::ALL; all.len()],
                all,
                taking,
                ..Tried::default()
            });
            self.made.picks.push(pick);
            return vec![Step::Pick(self.made.picks.len() - 1)];
        }
        for (form, of) in pick.of.iter_mut().enumerate() {
            let Some(tried) = choice.by_form(form) else {
                return vec![Step::Unsure];
            };
            let same = pick.lists.iter().position(|one| one == tried);
            *of = same.unwrap_or(pick.lists.len()) as u8;
            if same.is_none() {
                pick.lists.push(tried.clone());
            }
        }
        self.made.picks.push(pick);
        let pick = self.made.picks.len() - 1;
        let first = least.as_ref().and_then(|(steps, _)| match &steps[..] {
            [Step::Put(bytes), ..] => bytes.first().copied(),
            _ => None,
        });
        vec![match (first, least) {
            (Some(first), Some((steps, _))) => Step::Least(first, self.block(steps), pick),
            _ => Step::Pick(pick),
        }]
    }

    /// Whether none of the alternatives before one is ever read where it
    /// starts.
    fn is_apart(&self, choice: &Choice, at: usize) -> bool {
        let (starts, is_none) = starts_with(self.program, choice.all[at]);
        let mut all = (0..=255).filter(|byte| starts.has(*byte));
        at == 0 || !is_none && all.all(|byte| choice.is_apart(self.program, at, Some(byte)))
    }

    /// The best alternative of a choice of which none takes anything, when it
    /// is the best whatever follows, and whether it is so whatever is before.
    fn idle(&mut self, choice: &Choice, all: &[Alternative]) -> Option<(Vec<Step>, bool)> {
        let mut best: Option<((bool, usize), Vec<Step>)> = None;
        for (at, one) in all.iter().enumerate() {
            let mut steps = self.made.blocks[one.block].clone();
            let (bytes, rests) = match steps.split_first() {
                Some((Step::Put(bytes), rests)) => (bytes.to_vec(), rests),
                _ => (Vec::new(), &steps[..]),
            };
            let mut doubt = false;
            for step in rests {
                let (Step::Rest(rest) | Step::Past(rest)) = step else {
                    return None;
                };
                doubt |= self.made.rests[*rest].doubt;
            }
            let mut is_wrong = false;
            for before in &choice.all[..at] {
                let has = Has::NoField(*before);
                match self.ahead(&bytes).holds(has, &Scope::default(), 0) {
                    Some(is) => is_wrong |= !is,
                    None if bytes.is_empty() => steps.extend(self.rest(has, false)),
                    None => return None,
                }
            }
            let rank = (doubt, bytes.len());
            if !is_wrong && best.as_ref().is_none_or(|(best, _)| rank < *best) {
                best = Some((rank, steps));
            }
        }
        best.map(|((_, long), mut steps)| {
            for step in &mut steps {
                if let Step::Rest(rest) = step {
                    *step = Step::Past(*rest);
                }
            }
            (steps, long == 0 || all.len() == 1)
        })
    }

    /// How a text is written, or a number once its digits are known.
    fn text(&mut self, id: Id) -> Text {
        if self.is_own(id, false) {
            return Text::Own(Own::new(id, Next::ANY));
        }
        let piece = &self.program.pieces[id];
        let min = match &piece.often {
            Often::Many(min) => *min,
            Often::ToEnd => 0,
            _ => return Text::Unsure,
        };
        let What::Choice(choice) = &piece.what else {
            return Text::Unsure;
        };
        if !piece.is_fixed {
            return Text::Unsure;
        }
        let mut units = Units {
            min,
            set: ByteSet::EMPTY,
            of: [0; 256],
            all: vec![Unit::None],
            past_run: None,
            no_more: Past::Rest(Rest {
                has: Has::NoMore(id),
                doubt: false,
            }),
        };
        for byte in 0..=255 {
            let unit = self.unit(choice, byte, &mut Vec::new(), 0);
            if let Unit::Own { run, set } = unit {
                let rest = Past::Rest(Rest {
                    has: Has::NoneOf(run),
                    doubt: false,
                });
                if units.past_run.is_some_and(|before| before != rest) {
                    return Text::Unsure;
                }
                (units.set, units.past_run) = (set, Some(rest));
            }
            let known = units.all.iter().position(|one| *one == unit);
            units.of[usize::from(byte)] = known.unwrap_or(units.all.len()) as u16;
            if known.is_none() {
                units.all.push(unit);
            }
        }
        Text::Units(units.into())
    }

    /// What is written for this byte of a text. `before`: what it has not to
    /// be read as. `deep`: how many choices this one is in.
    fn unit(&mut self, choice: &Choice, byte: u8, before: &mut Vec<Id>, deep: usize) -> Unit {
        let tried = match choice.by_byte(Some(byte)) {
            Some(tried) if tried.taking > 0 => tried,
            Some(_) => return Unit::None,
            None => return Unit::Unsure,
        };
        let at = tried.all[0];
        let id = choice.all[at];
        let is_first = before.is_empty();
        before.extend(&choice.all[..at]);
        let piece = &self.program.pieces[id];
        if piece.cond.is_some() || !matches!(piece.often, Often::Once) {
            return Unit::Unsure;
        }
        match (&piece.what, piece.means) {
            (What::Run(run), None) if is_first && run.min <= 1 && run.max == usize::MAX => {
                let ahead = self.ahead(&[]);
                let is_not = |one: &Id| ahead.after(Has::NoField(*one), Some(byte));
                match before.iter().all(|one| is_not(one) == Some(true)) {
                    true => Unit::Own {
                        run: id,
                        set: run.set,
                    },
                    false => Unit::Unsure,
                }
            }
            (What::Type(call), None) => match self.program.bodies[call.body].pieces[..] {
                [one] => match &self.program.pieces[one] {
                    of if !of.is_alone() => Unit::Unsure,
                    of => match &of.what {
                        What::Choice(choice) if deep < DEEP => {
                            self.unit(choice, byte, before, deep + 1)
                        }
                        _ => Unit::Unsure,
                    },
                },
                _ => Unit::Unsure,
            },
            (_, Some(Meaning::Is(Constant::Str(text)))) if text.as_bytes() == [byte] => {
                let steps = self.often(id);
                let [Step::Put(bytes)] = &steps[..] else {
                    return Unit::Unsure;
                };
                let ahead = self.ahead(bytes);
                let is_not = |one: &Id| ahead.holds(Has::NoField(*one), &Scope::default(), 0);
                match before.iter().all(|one| is_not(one) == Some(true)) {
                    true => Unit::Fixed(bytes.clone()),
                    false => Unit::Unsure,
                }
            }
            (_, Some(Meaning::Char)) => {
                // The same for each byte that a character may start with.
                let block = self.chars[id].unwrap_or_else(|| {
                    let steps = self.often(id);
                    self.block(steps)
                });
                self.chars[id] = Some(block);
                Unit::Char(block, before.clone())
            }
            _ => Unit::Unsure,
        }
    }

    /// Whether what a piece writes of a text is that text, and says all of
    /// what rests on it.
    fn is_own(&mut self, id: Id, is_inside: bool) -> bool {
        let program = self.program;
        let piece = &program.pieces[id];
        let is_plain = piece.is_fixed
            && !piece.element.stops
            && piece.cond.is_none()
            && !(is_inside && piece.named.is_some())
            && !(is_inside && piece.means.is_some());
        is_plain
            && !matches!(piece.often, Often::Until)
            && match &piece.what {
                What::Lit(_) | What::Run(_) | What::Not(_) => true,
                What::Ahead(_) => !piece.is_guess(),
                What::Choice(choice) => choice.all.iter().all(|one| self.is_own(*one, true)),
                What::Type(call) => self.is_own_type(call.body),
                What::Unknown | What::Other => false,
            }
    }

    fn is_own_type(&mut self, id: Id) -> bool {
        if let Some(is) = self.owns[id] {
            return is;
        }
        let body = &self.program.bodies[id];
        // One that is in itself takes something each time.
        let is = !body.is_circle
            && !self.is_nested(id)
            && body.pieces.iter().all(|one| self.is_own(*one, true));
        self.owns[id] = Some(is);
        is
    }

    /// Whether a type may be somewhere in itself.
    fn is_nested(&self, body: Id) -> bool {
        let mut seen = vec![false; self.program.bodies.len()];
        let mut left = self.program.bodies[body].pieces.clone();
        while let Some(piece) = left.pop() {
            match &self.program.pieces[piece].what {
                What::Choice(choice) => left.extend(&choice.all),
                What::Type(call) if call.body == body => return true,
                What::Type(call) if !seen[call.body] => {
                    seen[call.body] = true;
                    left.extend(&self.program.bodies[call.body].pieces);
                }
                _ => {}
            }
        }
        false
    }
}
