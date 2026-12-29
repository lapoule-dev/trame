//! What may come next at each place of the steps, and what that settles.
//!
//! Most of what rests on what follows holds of every byte that can follow: a
//! number is followed by a comma, a bracket or a space, and none of them is a
//! digit. The steps say which bytes these are, so that it is found once, and
//! nothing is left to look at when a text is written.
//!
//! **What may come next** ([`Next`]) is, at a place of the steps, the first
//! byte of the next bytes that are written, whatever the values are, and
//! whether the text may end there. What a block of steps may start with is
//! looked for until nothing more is found, as a type may be in itself. What
//! may follow a block is said by where it is used: each is made once for each
//! [`Next`] that it is used with.
//!
//! **Why a text is written the same.** Let something that has to hold of what
//! follows be settled: it holds of each byte that may come next, whatever is
//! after that byte, and of the end of the text when it may be there. It is
//! then left out of what is due. What is due is asked for in five ways, and
//! the answer is the same with it and without it:
//!
//! - when bytes are written, the first of them may come next, so that it holds
//!   and nothing is made of it;
//! - when an alternative that starts with a byte is chosen for what is before
//!   it, and when the alternatives that are not tried are looked at, the bytes
//!   that are asked about are among those that may come next: what a choice
//!   may start with has those of the alternatives that it leaves out;
//! - at the end of the text, by what was said of the end;
//! - when alternatives are compared, by whether one is in doubt until more is
//!   written: what puts in doubt is not settled where an alternative that is
//!   compared may end before the next byte.
//!
//! In two places it was not known here whether what was due would hold, and
//! the printer was asked: a text that a piece reads in part, of which the
//! printer writes no more than that part, whose first byte is one that the
//! piece reads; and what is written for a character, which is not written
//! otherwise when all that rests on it holds.
//!
//! **Why no more is written than the printer writes.** The printer looks at
//! what waits each time that it puts bytes, whether it is settled or not. So
//! it is counted as before: how many pieces that takes is a step
//! ([`Step::Settled`]), and what is counted of all of them when the next bytes
//! are written is what would be counted of each. Only where these bytes are
//! the next step is there nothing to count, as nothing is tried in between.

use super::ahead::Ahead;
use super::choices::Tried;
use super::own::{Own, Rest};
use super::program::{Often, Program, Scope, What};
use super::steps::{Alternative, Block, Named, Past, Pick, Step, Steps, Text, Unit, Units};
use crate::plan::ByteSet;

/// For how many of what may come next a block is made. Past them, all may.
const PLACES: usize = 8;

/// What may come next at a place.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct Next {
    /// The first byte of what is written next.
    pub set: ByteSet,
    /// Whether the text may end here.
    pub is_end: bool,
    /// Whether an alternative that is compared with others may end before the
    /// next byte.
    pub is_compared: bool,
}

impl Next {
    /// Nothing is known.
    pub const ANY: Next = Next {
        set: ByteSet::EMPTY.inverted(),
        is_end: true,
        is_compared: true,
    };

    /// The end of a text.
    const END: Next = Next {
        set: ByteSet::EMPTY,
        is_end: true,
        is_compared: false,
    };

    /// The same before something that may start so.
    fn before(self, first: First) -> Next {
        match first.may_be_none {
            true => Next {
                set: self.set.or(first.set),
                ..self
            },
            false => Next {
                set: first.set,
                ..Next::default()
            },
        }
    }

    fn compared(self, is_compared: bool) -> Next {
        Next {
            is_compared: self.is_compared || is_compared,
            ..self
        }
    }
}

/// The first bytes that something may write, and whether it may write none.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct First {
    set: ByteSet,
    may_be_none: bool,
}

impl First {
    const NOTHING: First = First {
        set: ByteSet::EMPTY,
        may_be_none: true,
    };
    const ANY: First = First {
        set: ByteSet::EMPTY.inverted(),
        may_be_none: true,
    };

    fn of(bytes: &[u8]) -> First {
        First {
            set: ByteSet::of(&bytes[..bytes.len().min(1)]),
            may_be_none: bytes.is_empty(),
        }
    }

    /// One or the other.
    fn or(self, other: First) -> First {
        First {
            set: self.set.or(other.set),
            may_be_none: self.may_be_none || other.may_be_none,
        }
    }

    /// One and then the other.
    fn then(self, other: First) -> First {
        match self.may_be_none {
            true => First {
                set: self.set.or(other.set),
                ..other
            },
            false => self,
        }
    }
}

/// The steps again, each block for what may come next where it is used, and
/// without what that settles.
pub(super) fn settled(program: &Program, steps: &Steps) -> Steps {
    let firsts = firsts(program, steps);
    let mut maker = Maker {
        program,
        rests: steps.rests.iter().map(|rest| holds(program, rest)).collect(),
        blocks: vec![Vec::new(); steps.blocks.len()],
        picks: vec![Vec::new(); steps.picks.len()],
        texts: vec![Vec::new(); steps.texts.len()],
        left: Vec::new(),
        made: Steps {
            rests: steps.rests.clone(),
            most: steps.most,
            ..Steps::default()
        },
        firsts,
        steps,
    };
    maker.made.start = maker.block(steps.start, Next::END);
    while let Some((of, next, block)) = maker.left.pop() {
        maker.made.blocks[block] = maker.steps_of(&steps.blocks[of], next);
    }
    maker.made
}

/// What each block may start with, looked for until nothing more is found.
fn firsts(program: &Program, steps: &Steps) -> Vec<First> {
    let mut known = vec![First::default(); steps.blocks.len()];
    let mut is_same = false;
    while !is_same {
        is_same = true;
        for at in (0..known.len()).rev() {
            let each = steps.blocks[at].iter().rev();
            let first = each.fold(First::NOTHING, |after, step| {
                first(program, steps, step, &known).then(after)
            });
            is_same &= known[at] == first;
            known[at] = first;
        }
    }
    known
}

/// The first bytes that a step may write.
fn first(program: &Program, steps: &Steps, step: &Step, known: &[First]) -> First {
    match step {
        Step::Put(bytes) => First::of(bytes),
        Step::Rest(_) | Step::Past(_) | Step::Settled(_) | Step::Must(_) => First::NOTHING,
        Step::Times(_, one) => First::NOTHING.or(match one {
            Ok(bytes) => First::of(bytes),
            Err(block) => known[*block],
        }),
        Step::If(_, block) | Step::Many(_, block) => First::NOTHING.or(known[*block]),
        Step::Same(_, block)
        | Step::Handed(_, block)
        | Step::Alone(_, block)
        | Step::Meant(_, block) => known[*block],
        // Where no length does, all that may follow is asked about.
        Step::Guess(..) => First::ANY,
        Step::Pick(pick) => of_pick(&steps.picks[*pick], known),
        Step::Least(byte, block, pick) => {
            let least = First::of(&[*byte]).or(known[*block]);
            least.or(of_pick(&steps.picks[*pick], known))
        }
        Step::Text(_, text) => of_text(program, &steps.texts[*text], known),
        Step::Named(piece, how) => {
            let all = match how {
                Named::Value(block) | Named::Names(block) => known[*block],
                Named::Bytes(text) => of_text(program, &steps.texts[*text], known),
            };
            // A constant is written when it is not given too.
            let constant = match &program.pieces[*piece].what {
                What::Lit(bytes) => First::of(bytes),
                _ => First::NOTHING,
            };
            all.or(constant).or(First::NOTHING)
        }
        // Nothing is written after it.
        Step::Unsure => First::default(),
    }
}

/// The same for all the alternatives of a choice, those that are not tried
/// with them.
fn of_pick(pick: &Pick, known: &[First]) -> First {
    let all = pick.all.iter().map(|one| known[one.block]);
    let left = pick.lists.iter().map(|tried| First {
        set: tried.left,
        may_be_none: false,
    });
    all.chain(left).fold(First::default(), First::or)
}

fn of_text(program: &Program, text: &Text, known: &[First]) -> First {
    match text {
        Text::Own(own) => First {
            set: program.pieces[own.piece].element.eats,
            may_be_none: true,
        },
        Text::Units(units) => {
            let own = First {
                set: units.set,
                may_be_none: true,
            };
            own.or(of_others(units, known))
        }
        Text::Unsure => First::default(),
    }
}

/// What is written of a text where a byte does not stay as it is.
fn of_others(units: &Units, known: &[First]) -> First {
    let each = units.all.iter().map(|unit| match unit {
        Unit::Fixed(bytes) => First::of(bytes),
        Unit::Char(block, _) => known[*block],
        Unit::None | Unit::Own { .. } | Unit::Unsure => First::default(),
    });
    each.fold(First::default(), First::or)
}

/// The bytes that something holds of, whatever is after them, and whether it
/// does at the end of a text.
fn holds(program: &Program, rest: &Rest) -> (ByteSet, bool) {
    let ahead = Ahead::new(program, &[], false);
    let has = |byte: &u8| ahead.after(rest.has, Some(*byte)) == Some(true);
    let all: Vec<u8> = (0..=255).filter(has).collect();
    let ended = Ahead::new(program, &[], true);
    let is_fixed = program.pieces[rest.has.piece()].is_fixed;
    let holds = || ended.holds(rest.has, &Scope::default(), 0) == Some(true);
    (ByteSet::of(&all), is_fixed && holds())
}

impl Next {
    /// Whether something is settled that holds of these bytes, and of the end
    /// or not.
    fn settles_with(&self, rest: &Rest, (bytes, holds_at_end): (ByteSet, bool)) -> bool {
        self.set.or(bytes) == bytes
            && (holds_at_end || !self.is_end)
            && !(rest.doubt && self.is_compared)
    }

    pub fn settles(&self, program: &Program, rest: &Rest) -> bool {
        self.settles_with(rest, holds(program, rest))
    }
}

struct Maker<'p, 'a> {
    program: &'p Program<'a>,
    steps: &'p Steps,
    firsts: Vec<First>,
    /// Which bytes each of those that rest on what follows holds of.
    rests: Vec<(ByteSet, bool)>,
    /// What was made of each block, choice and text, for what comes next.
    blocks: Vec<Places>,
    picks: Vec<Places>,
    texts: Vec<Places>,
    /// The blocks that are to be made.
    left: Vec<(Block, Next, Block)>,
    made: Steps,
}

/// The number of what was made for each of what may come next.
type Places = Vec<(Next, usize)>;

/// What is looked for in them, and whether it is there already.
fn place(places: &mut Places, next: Next, new: usize) -> (Next, usize, bool) {
    let next = match places.len() < PLACES || places.iter().any(|(one, _)| *one == next) {
        true => next,
        false => Next::ANY,
    };
    match places.iter().find(|(one, _)| *one == next) {
        Some((_, known)) => (next, *known, true),
        None => {
            places.push((next, new));
            (next, new, false)
        }
    }
}

impl Maker<'_, '_> {
    /// The block that is made of another one, where this may come next.
    fn block(&mut self, of: Block, next: Next) -> Block {
        let new = self.made.blocks.len();
        let (next, block, is_known) = place(&mut self.blocks[of], next, new);
        if !is_known {
            self.made.blocks.push(Vec::new());
            self.left.push((of, next, block));
        }
        block
    }

    fn pick(&mut self, of: usize, next: Next) -> usize {
        let new = self.made.picks.len();
        let (next, made, is_known) = place(&mut self.picks[of], next, new);
        if !is_known {
            let steps = self.steps;
            let pick = &steps.picks[of];
            let all = pick.all.iter().enumerate().map(|(at, one)| {
                let is_among = |tried: &&Tried| tried.all.contains(&at);
                let mut lists = pick.lists.iter().filter(is_among);
                let is_compared = lists.any(|tried| tried.all.len() > 1);
                Alternative {
                    block: self.block(one.block, next.compared(is_compared)),
                    ..*one
                }
            });
            let all = all.collect();
            self.made.picks.push(Pick {
                all,
                lists: pick.lists.clone(),
                ..*pick
            });
        }
        made
    }

    fn text(&mut self, of: usize, next: Next) -> usize {
        let new = self.made.texts.len();
        let (next, made, is_known) = place(&mut self.texts[of], next, new);
        if !is_known {
            let steps = self.steps;
            let text = match &steps.texts[of] {
                Text::Own(own) => Text::Own(Own::new(own.piece, next)),
                Text::Units(units) => Text::Units(self.units(units, next).into()),
                Text::Unsure => Text::Unsure,
            };
            self.made.texts.push(text);
        }
        made
    }

    fn units(&mut self, units: &Units, next: Next) -> Units {
        let others = of_others(units, &self.firsts);
        // Another run follows one only where something is between them.
        let between = First {
            set: match others.may_be_none {
                true => others.set.or(units.set),
                false => others.set,
            },
            may_be_none: true,
        };
        let after_run = next.before(between);
        let after_char = next.before(First {
            set: others.set.or(units.set),
            may_be_none: true,
        });
        let settled = |past: Past, next: Next| match past {
            Past::Rest(rest) if next.settles(self.program, &rest) => {
                Past::Settled(rest.reads(self.program))
            }
            past => past,
        };
        let past_run = units.past_run.map(|past| settled(past, after_run));
        let no_more = settled(units.no_more, next);
        let all = units.all.iter().map(|unit| match unit {
            // It is one of several alternatives.
            Unit::Char(block, before) => {
                let block = self.block(*block, after_char.compared(true));
                Unit::Char(block, before.clone())
            }
            unit => unit.clone(),
        });
        Units {
            all: all.collect(),
            past_run,
            no_more,
            ..*units
        }
    }

    /// The steps of a block that this may follow.
    fn steps_of(&mut self, steps: &[Step], mut next: Next) -> Vec<Step> {
        // The last one first.
        let mut made: Vec<Step> = Vec::with_capacity(steps.len());
        for step in steps.iter().rev() {
            let first = first(self.program, self.steps, step, &self.firsts);
            match step {
                Step::Rest(rest) | Step::Past(rest)
                    if next.settles_with(&self.steps.rests[*rest], self.rests[*rest]) =>
                {
                    let reads = self.steps.rests[*rest].reads(self.program);
                    match made.last_mut() {
                        Some(Step::Put(_)) => {}
                        Some(Step::Settled(all)) => *all = all.saturating_add(reads),
                        _ => made.push(Step::Settled(reads)),
                    }
                }
                step => {
                    let step = self.step(step, first, next);
                    made.push(step);
                }
            }
            next = next.before(first);
        }
        made.reverse();
        made
    }

    /// A step with the blocks that it names, `next` coming after it.
    fn step(&mut self, step: &Step, first: First, next: Next) -> Step {
        // What is written several times follows itself.
        let again = next.before(First {
            may_be_none: true,
            ..first
        });
        match step {
            Step::Times(piece, Err(block)) => Step::Times(*piece, Err(self.block(*block, again))),
            Step::Many(piece, block) => Step::Many(*piece, self.block(*block, again)),
            Step::If(piece, block) => Step::If(*piece, self.block(*block, next)),
            Step::Same(piece, block) => Step::Same(*piece, self.block(*block, next)),
            Step::Handed(piece, block) => Step::Handed(*piece, self.block(*block, next)),
            Step::Alone(piece, block) => Step::Alone(*piece, self.block(*block, next)),
            Step::Guess(piece, block) => Step::Guess(*piece, self.block(*block, next)),
            Step::Meant(piece, block) => Step::Meant(*piece, self.block(*block, next)),
            Step::Pick(pick) => Step::Pick(self.pick(*pick, next)),
            Step::Least(byte, block, pick) => {
                let block = self.block(*block, next);
                Step::Least(*byte, block, self.pick(*pick, next))
            }
            Step::Text(piece, text) => Step::Text(*piece, self.text(*text, next)),
            Step::Named(piece, how) => {
                let next = match self.program.pieces[*piece].often {
                    Often::Once => next,
                    _ => again,
                };
                let how = match how {
                    Named::Value(block) => Named::Value(self.block(*block, next)),
                    Named::Names(block) => Named::Names(self.block(*block, next)),
                    Named::Bytes(text) => Named::Bytes(self.text(*text, next)),
                };
                Step::Named(*piece, how)
            }
            Step::Put(_)
            | Step::Rest(_)
            | Step::Past(_)
            | Step::Settled(_)
            | Step::Must(_)
            | Step::Times(_, Ok(_))
            | Step::Unsure => step.clone(),
        }
    }
}
