//! A text that stays as it is when it is written: whether the piece that
//! writes it reads it so.
//!
//! What rests on what follows is looked at in the text itself, which is all
//! there. What rests on what follows the text is given with the answer.

use std::collections::HashMap;
use std::sync::OnceLock;

use super::ahead::{Ahead, Has};
use super::choices::Choice;
use super::follow::Next;
use super::program::{Id, Often, Program, Run, Scope, What};
use crate::plan::ByteSet;

/// Something that has to hold of what follows, and whether what goes with
/// it is in doubt until then.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Rest {
    pub has: Has,
    pub doubt: bool,
}

impl Rest {
    /// How many pieces are looked at to see it from a byte.
    pub fn reads(&self, program: &Program) -> u64 {
        program.costs.reads[self.has.piece()]
    }
}

/// The same for a place in a text that stays as it is.
#[derive(Clone, Copy, Debug)]
pub(super) struct Owed {
    pub rest: Rest,
    pub at: usize,
    /// Whether another alternative of a choice in that text may do.
    pub is_inside: bool,
}

/// How a text is read by the piece that writes it as it is.
pub(super) struct Own {
    pub piece: Id,
    /// What may come after the text.
    next: Next,
    machine: OnceLock<Option<Machine>>,
}

impl Own {
    pub fn new(piece: Id, next: Next) -> Own {
        Own {
            piece,
            next,
            machine: OnceLock::new(),
        }
    }

    /// Whether a text is read whole, when that is not too long to tell. What
    /// it owes to what follows is added.
    pub fn reads(&self, program: &Program, text: &[u8], owed: &mut Vec<Owed>) -> Read {
        if let Some(end) = self.states(program).and_then(|states| states.end(text)) {
            owed.extend(end.owed.iter().map(|(rest, is_inside)| Owed {
                rest: *rest,
                at: text.len(),
                is_inside: *is_inside,
            }));
            // The next byte says all that it looks at: that is counted with
            // what it costs to write a byte.
            return Read {
                is_read: Some(true),
                looked: 0,
                settled: end.settled,
            };
        }
        let ahead = Ahead::new(program, text, false);
        let mut reader = Reader {
            program,
            ahead: &ahead,
            text,
            owed,
            alone: Scope::default(),
            left: PIECES * (text.len() + 16),
            looked: 0,
        };
        let end = reader.piece(self.piece, 0, false);
        let is_read = (reader.left > 0).then_some(end == Some(text.len()));
        Read {
            is_read,
            looked: reader.looked,
            settled: 0,
        }
    }

    /// The states that it goes through, when there are few enough.
    pub fn states(&self, program: &Program) -> Option<&Machine> {
        let machine = || Machine::new(program, self.piece, &self.next);
        self.machine.get_or_init(machine).as_ref()
    }
}

/// How a text is read by a piece.
pub(super) struct Read {
    pub is_read: Option<bool>,
    /// How many pieces the printer looks at ahead in it if it writes each byte
    /// once.
    pub looked: u64,
    /// How many it looks at after it for what the next byte settles.
    pub settled: u64,
}

/// How many states a machine has at the most, and how many steps are taken
/// for one byte.
const STATES: usize = 250;
const STEPS: usize = 500;

/// How many pieces read a byte at the most, where it is not a machine.
const PIECES: usize = 64;

/// How often a run is counted.
const COUNTED: usize = 32;

/// The states that a piece goes through as it reads the bytes of a text,
/// where each byte says what comes. Where one does not, the text is read
/// piece by piece.
pub(super) struct Machine {
    /// For each state and byte, the next state.
    next: Vec<[u8; 256]>,
    /// What each state owes when the text ends there, when it may.
    ends: Vec<Option<End>>,
}

/// What a text owes to what follows it.
pub(super) struct End {
    owed: Vec<(Rest, bool)>,
    /// How many pieces are looked at for the rest of it, which the next byte
    /// settles.
    settled: u64,
}

/// No state: another way of reading may do.
const NONE: u8 = u8::MAX;

/// What is left to read.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Left {
    Piece(Id, bool),
    Once(Id, bool),
    /// So many more times at least.
    Many(Id, u64, bool),
    /// The bytes of a literal after so many.
    Lit(Id, usize),
    /// A run that has so many bytes.
    Run(Id, usize, bool),
}

/// The state of a reader, the next thing to read last, and whether another
/// alternative of a choice might have been taken.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
struct State {
    left: Vec<Left>,
    is_open: bool,
}

enum After {
    /// The byte is read.
    State(State),
    /// Nothing is left to read, and this is owed.
    End(Vec<(Rest, bool)>),
}

impl Machine {
    fn new(program: &Program, piece: Id, following: &Next) -> Option<Machine> {
        let (class, classes) = classes(program, piece);
        let first = State {
            left: vec![Left::Piece(piece, false)],
            is_open: false,
        };
        let mut known = HashMap::from([(first.clone(), 0)]);
        let mut states = vec![first];
        let mut machine = Machine {
            next: Vec::new(),
            ends: Vec::new(),
        };
        let mut at = 0;
        while let Some(state) = states.get(at).cloned() {
            at += 1;
            let mut by_class = Vec::with_capacity(classes.len());
            for byte in &classes {
                let next = match after(program, state.clone(), Some(*byte)) {
                    Some(After::State(next)) => match known.get(&next) {
                        Some(next) => *next,
                        None if states.len() == STATES => return None,
                        None => {
                            let number = states.len() as u8;
                            known.insert(next.clone(), number);
                            states.push(next);
                            number
                        }
                    },
                    _ => NONE,
                };
                by_class.push(next);
            }
            let next = class.map(|class| by_class[usize::from(class)]);
            machine.next.push(next);
            machine.ends.push(match after(program, state, None) {
                Some(After::End(owed)) => {
                    let is_settled = |(rest, _): &_| following.settles(program, rest);
                    let (settled, owed): (Vec<_>, _) = owed.into_iter().partition(is_settled);
                    let reads = settled.iter().map(|(rest, _)| rest.reads(program));
                    Some(End {
                        owed,
                        settled: reads.fold(0, u64::saturating_add),
                    })
                }
                _ => None,
            });
        }
        Some(machine)
    }

    /// What a text owes that ends there, when its bytes say that it may.
    pub fn end(&self, text: &[u8]) -> Option<&End> {
        let mut state = 0;
        for byte in text {
            state = self.next.get(usize::from(state))?[usize::from(*byte)];
        }
        self.ends.get(usize::from(state))?.as_ref()
    }
}

/// The bytes that nothing in a piece tells apart, and one of each class.
fn classes(program: &Program, piece: Id) -> ([u8; 256], Vec<u8>) {
    let mut sets: Vec<ByteSet> = Vec::new();
    let mut seen = vec![false; program.pieces.len()];
    let mut left = vec![piece];
    while let Some(piece) = left.pop() {
        if std::mem::replace(&mut seen[piece], true) {
            continue;
        }
        match &program.pieces[piece].what {
            What::Lit(bytes) => sets.extend(bytes.iter().map(|byte| ByteSet::of(&[*byte]))),
            What::Run(run) => sets.push(run.set),
            What::Ahead(of) | What::Not(of) => left.push(*of),
            What::Choice(choice) => left.extend(&choice.all),
            What::Type(call) => left.extend(&program.bodies[call.body].pieces),
            What::Unknown | What::Other => {}
        }
    }
    let mut class = [0; 256];
    let mut count = 1;
    for set in sets {
        // Each class is cut in two: those of the set and the others.
        let mut cut: HashMap<(u8, bool), u8> = HashMap::new();
        for byte in 0..=255 {
            let is = &mut class[usize::from(byte)];
            let next = cut.len() as u8;
            *is = *cut.entry((*is, set.has(byte))).or_insert(next);
        }
        count = cut.len();
    }
    let first = |of: usize| class.iter().position(|one| usize::from(*one) == of);
    let one = (0..count).map(|of| first(of).expect("a byte of it") as u8);
    let one = one.collect();
    (class, one)
}

/// What a state becomes with the next byte of a text, or at its end. `None`
/// when that byte does not say it.
fn after(program: &Program, state: State, next: Option<u8>) -> Option<After> {
    let ahead = Ahead::new(program, &[], false);
    let mut going = Going {
        program,
        ahead: &ahead,
        next,
        state,
        owed: Vec::new(),
        steps: STEPS,
    };
    let is_read = going.go()?;
    let Going { state, owed, .. } = going;
    if is_read {
        return Some(After::State(state));
    }
    let doubts = owed.iter().any(|(rest, _)| rest.doubt);
    (next.is_none() && !(doubts && state.is_open)).then_some(After::End(owed))
}

struct Going<'p, 'a> {
    program: &'p Program<'a>,
    ahead: &'p Ahead<'p, 'a>,
    next: Option<u8>,
    state: State,
    owed: Vec<(Rest, bool)>,
    steps: usize,
}

impl Going<'_, '_> {
    /// Goes on until the next byte is read, or until nothing is left:
    /// whether it is read.
    fn go(&mut self) -> Option<bool> {
        let program = self.program;
        while let Some(left) = self.state.left.pop() {
            self.steps = self.steps.checked_sub(1)?;
            let stack = &mut self.state.left;
            match left {
                Left::Piece(id, is_inside) => match program.pieces[id].often {
                    Often::Once => stack.push(Left::Once(id, is_inside)),
                    Often::Many(min) => stack.push(Left::Many(id, min, is_inside)),
                    Often::ToEnd => stack.push(Left::Many(id, 0, is_inside)),
                    Often::Times(_) | Often::Until => return None,
                },
                Left::Many(id, min, is_inside) => {
                    let eats = &program.pieces[id].element.eats;
                    if min == 0 && !self.next.is_some_and(|next| eats.has(next)) {
                        self.wait(Has::NoMore(id), false, is_inside)?;
                    } else {
                        stack.push(Left::Many(id, min.saturating_sub(1), is_inside));
                        stack.push(Left::Once(id, is_inside));
                    }
                }
                Left::Lit(id, at) => {
                    let What::Lit(bytes) = &program.pieces[id].what else {
                        return None;
                    };
                    match bytes.get(at) {
                        None => {}
                        Some(byte) if Some(*byte) == self.next => {
                            stack.push(Left::Lit(id, at + 1));
                            return Some(true);
                        }
                        Some(_) => return None,
                    }
                }
                Left::Run(id, long, is_inside) => {
                    let What::Run(run) = &program.pieces[id].what else {
                        return None;
                    };
                    // Past what is asked for, one more says nothing.
                    let counted = match run.max {
                        usize::MAX => run.min,
                        max => max,
                    };
                    if counted > COUNTED {
                        return None;
                    }
                    if long < run.max && self.next.is_some_and(|next| run.set.has(next)) {
                        stack.push(Left::Run(id, counted.min(long + 1), is_inside));
                        return Some(true);
                    }
                    if long < run.min {
                        return None;
                    }
                    if long < run.max {
                        self.wait(Has::NoneOf(id), false, is_inside)?;
                    }
                }
                Left::Once(id, is_inside) => match &program.pieces[id].what {
                    What::Lit(_) => stack.push(Left::Lit(id, 0)),
                    What::Run(_) => stack.push(Left::Run(id, 0, is_inside)),
                    What::Ahead(of) => self.wait(Has::Read(*of), true, is_inside)?,
                    What::Not(of) => self.wait(Has::NotRead(*of), true, is_inside)?,
                    What::Type(call) => {
                        let pieces = program.bodies[call.body].pieces.iter().rev();
                        stack.extend(pieces.map(|one| Left::Piece(*one, is_inside)));
                    }
                    What::Choice(choice) => self.choice(choice)?,
                    What::Unknown | What::Other => return None,
                },
            }
        }
        Some(false)
    }

    fn choice(&mut self, choice: &Choice) -> Option<()> {
        let tried = choice.by_byte(self.next)?;
        if tried.taking > 0 {
            let one = tried.all[0];
            for before in &choice.all[..one] {
                if self.ahead.after(Has::NoField(*before), self.next) != Some(true) {
                    return None;
                }
            }
            self.state.is_open |= tried.all.len() > 1;
            self.state.left.push(Left::Piece(choice.all[one], true));
            return Some(());
        }
        // None takes anything: the first that leaves no doubt is the best.
        let mut best: Option<(bool, Vec<(Rest, bool)>)> = None;
        for one in &tried.all {
            let mut going = Going {
                program: self.program,
                ahead: self.ahead,
                next: self.next,
                state: State {
                    left: vec![Left::Piece(choice.all[*one], true)],
                    is_open: false,
                },
                owed: Vec::new(),
                steps: self.steps,
            };
            let is_read = going.go()?;
            self.steps = going.steps;
            if is_read {
                return None;
            }
            for before in &choice.all[..*one] {
                going.wait(Has::NoField(*before), false, true)?;
            }
            let doubt = going.owed.iter().any(|(rest, _)| rest.doubt);
            if best.as_ref().is_none_or(|(best, _)| !doubt && *best) {
                best = Some((doubt, going.owed));
            }
        }
        self.owed.extend(best?.1);
        Some(())
    }

    /// Something that has to hold of what follows: `None` when it does not,
    /// or when the next byte does not say it.
    fn wait(&mut self, has: Has, doubt: bool, is_inside: bool) -> Option<()> {
        match self.ahead.after(has, self.next) {
            Some(is) => is.then_some(()),
            None if self.next.is_some() || self.ahead.was_past() => None,
            None => {
                self.owed.push((Rest { has, doubt }, is_inside));
                Some(())
            }
        }
    }
}

/// A text that is read piece by piece.
struct Reader<'o, 'p, 'a> {
    program: &'p Program<'a>,
    ahead: &'o Ahead<'o, 'a>,
    text: &'o [u8],
    owed: &'o mut Vec<Owed>,
    alone: Scope,
    /// How many pieces may still be looked at.
    left: usize,
    /// How many the printer looks at ahead.
    looked: u64,
}

impl Reader<'_, '_, '_> {
    /// Where a piece that is read from this place ends. `is_inside`: whether
    /// it is in a choice.
    fn piece(&mut self, id: Id, at: usize, is_inside: bool) -> Option<usize> {
        let piece = &self.program.pieces[id];
        let min = match &piece.often {
            Often::Once => return self.once(id, at, is_inside),
            Often::Times(times) => {
                let times = self.program.number(times, &self.alone)?;
                let mut end = at;
                for _ in 0..times {
                    let next = self.once(id, end, is_inside)?;
                    // What reads nothing once does so each time.
                    if next == end {
                        break;
                    }
                    end = next;
                }
                return Some(end);
            }
            Often::Many(min) => *min,
            Often::ToEnd | Often::Until => 0,
        };
        let (mut end, mut count) = (at, 0);
        loop {
            let is_enough = count >= min;
            let next = self.text.get(end);
            if is_enough && !next.is_some_and(|next| piece.element.eats.has(*next)) {
                break;
            }
            let owed = self.owed.len();
            match self.once(id, end, is_inside) {
                Some(next) if next > end || !is_enough => (end, count) = (next, count + 1),
                _ if is_enough => {
                    self.owed.truncate(owed);
                    break;
                }
                _ => return None,
            }
        }
        self.wait(Has::NoMore(id), end, false, is_inside)?;
        Some(end)
    }

    fn once(&mut self, id: Id, at: usize, is_inside: bool) -> Option<usize> {
        self.left = self.left.saturating_sub(1);
        if self.left == 0 {
            return None;
        }
        let piece = &self.program.pieces[id];
        let left = &self.text[at..];
        match &piece.what {
            What::Lit(bytes) => left.starts_with(bytes).then_some(at + bytes.len()),
            What::Run(run) => self.run(id, run, at, is_inside),
            What::Ahead(of) => {
                self.wait(Has::Read(*of), at, true, is_inside)?;
                Some(at)
            }
            What::Not(of) => {
                self.wait(Has::NotRead(*of), at, true, is_inside)?;
                Some(at)
            }
            What::Type(call) => {
                let mut end = at;
                for piece in &self.program.bodies[call.body].pieces {
                    end = self.piece(*piece, end, is_inside)?;
                }
                Some(end)
            }
            What::Choice(choice) => self.choice(choice, at),
            What::Unknown | What::Other => None,
        }
    }

    fn run(&mut self, id: Id, run: &Run, at: usize, is_inside: bool) -> Option<usize> {
        let left = &self.text[at..];
        let left = &left[..left.len().min(run.max)];
        let long = run.set.run_of(left);
        if long < run.min {
            return None;
        }
        if long < run.max && at + long == self.text.len() {
            self.wait(Has::NoneOf(id), at + long, false, is_inside)?;
        }
        Some(at + long)
    }

    fn choice(&mut self, choice: &Choice, at: usize) -> Option<usize> {
        let next = self.text.get(at).copied();
        let tried = choice.by_byte(next)?;
        let start = self.owed.len();
        let mut best: Option<((bool, bool), usize, Vec<Owed>)> = None;
        for alternative in tried.all.iter().copied() {
            let end = self.piece(choice.all[alternative], at, true);
            let end = end.filter(|end| {
                let first = next.filter(|_| *end > at);
                choice.is_apart(self.program, alternative, first)
                    || (choice.all[..alternative].iter()).all(|before| {
                        let has = Has::NoField(*before);
                        self.wait(has, at, first.is_some(), true).is_some()
                    })
            });
            if let Some(end) = end {
                let is_idle = end == at && next.is_some();
                let is_doubtful = self.owed[start..].iter().any(|owed| owed.rest.doubt);
                if !is_idle && !is_doubtful {
                    return Some(end);
                }
                let rank = (is_idle, is_doubtful);
                if best.as_ref().is_none_or(|(best, ..)| rank < *best) {
                    best = Some((rank, end, self.owed[start..].to_vec()));
                }
            }
            self.owed.truncate(start);
        }
        let (_, end, owed) = best?;
        self.owed.extend(owed);
        Some(end)
    }

    /// Something that has to hold of what follows a place: `None` when it
    /// does not.
    fn wait(&mut self, has: Has, at: usize, doubt: bool, is_inside: bool) -> Option<()> {
        let is = self.ahead.holds(has, &self.alone, at);
        // It looks again with each byte more, until it is known.
        let times = self.ahead.long(at) as u64;
        let looked = self.ahead.looked().saturating_mul(times);
        self.looked = self.looked.saturating_add(looked);
        match is {
            Some(is) => is.then_some(()),
            None if self.ahead.was_past() => {
                // It is not to be told.
                self.left = 0;
                None
            }
            None => {
                let rest = Rest { has, doubt };
                self.owed.push(Owed {
                    rest,
                    at,
                    is_inside,
                });
                Some(())
            }
        }
    }
}
