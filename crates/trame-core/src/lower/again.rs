//! Instances that read what is being read.
//!
//! Kaitai reads an instance when it is asked for, so a structure may hold
//! itself: a directory whose first entry is that directory, a list whose
//! last node is its first. A plan reads them all, and would go round until
//! a bound of the run. So an instance that is tried first asks whether what
//! it would read is being read around it ([`Op::Again`]): then it reads
//! nothing, and is given in the data as the way to that structure
//! ([`Reading::Same`]).
//!
//! Two structures are the same when they are of one type, read in one byte
//! order from the same place of the same stream, in a view of the same size,
//! and handed the same values. What a type is handed is its arguments and
//! what it asks of the structures above it: a `_parent` it asks nothing of
//! does not tell two structures apart.
//!
//! - Only an instance that leads back to the rule it is in asks, and only
//!   the rules it asks for say what they read ([`Op::Open`]). The rules that
//!   lead back to one another are known from their calls: a plan where none
//!   does is written as it was.
//! - The outermost structure is read by a rule of its own (`roots`). It says
//!   that it reads what the other rule of its type would, where nothing it
//!   would be handed needs more than where its stream is. Where it does,
//!   the two are not known to be the same: the structure is read once more,
//!   and what is in that one is found.
//! - A value that the plan itself asks of such an instance is asked of the
//!   structure that is being read. That one is not read to its end, and the
//!   plan keeps nothing of it that can be reached from here: it is read
//!   ahead for its values alone (`later`), without the instances that no
//!   value needs. The types on the way are told so.
//! - An instance that is repeated does not ask. Where an element ends is not
//!   known until it is read, so the elements after one that is being read
//!   would have no place. Nor does one in decoded bytes: decoding again makes
//!   a stream of its own.

use std::collections::BTreeSet;

use crate::expr::Expr;
use crate::model::hash::components;
use crate::plan::build::{ahead, at, call_into, check, fail, field, make, num, set, skip, slot};
use crate::plan::{Case, MAX_SLOTS, Num, Op, Piece, Rule};

use super::fields::nothing;
use super::later::{AHEAD, is_told};
use super::paths::{START, anchor, of_io, strip};
use super::rules::MAX_KEPT;
use super::text::each;
use super::tighten::calls;
use super::{Field, Key, Lowerer, Reading};

/// How many bytes the number of a structure is written on.
const WIDTH: u8 = 4;

/// A rule that keeps as much as it may has room for what is found.
const _: () = assert!(MAX_KEPT + 2 <= MAX_SLOTS);

/// Which rules lead back to which.
pub(super) struct Rounds {
    /// The group of each rule: those that lead to one another.
    group: Vec<usize>,
    /// The rule that each one is the same as, itself most often.
    reads: Vec<usize>,
    /// For each rule, which of what it is handed says that it is read for
    /// its values alone.
    told: Vec<Option<usize>>,
}

impl Rounds {
    /// Whether an instance of the rule `from` that calls `to` may come back
    /// on what is being read.
    fn may_come_back(&self, from: usize, to: usize) -> bool {
        self.group[self.reads[from]] == self.group[to]
    }

    /// What a rule is handed that counts for what it reads.
    fn numbers(&self, rule: usize, args: &[Num]) -> Vec<Num> {
        let counts = |at: &usize| Some(*at) != self.told[rule];
        (0..args.len())
            .filter(counts)
            .map(|at| args[at].clone())
            .collect()
    }
}

/// What an instance asks before it reads.
struct Asked {
    op: Op,
    /// The rules that it asks for: one, or one for each type that a value
    /// chooses from.
    rules: BTreeSet<usize>,
    /// Whether something is asked of the structure that is found.
    values: bool,
}

/// Where a rule puts what is found: two slots of its own.
#[derive(Clone, Copy)]
struct Kept {
    found: usize,
    bytes: usize,
}

impl Lowerer<'_> {
    /// Has the types told, the next time everything is written, that are
    /// read for their values alone where an instance finds one being read.
    pub(super) fn tell_those_found(&mut self) {
        let rounds = self.rounds();
        let mut told = BTreeSet::new();
        for (index, rule) in self.rules.iter_mut().enumerate() {
            let Some(rule) = rule else { continue };
            each(&mut rule.body, &mut |op| {
                let Op::Choice(ways) = op else { return };
                if !tried(&self.shapes, ways) {
                    return;
                }
                let kept = Kept { found: 0, bytes: 0 };
                if let Some(asked) = asked(&self.shapes, &rounds, index, kept, &ways[0])
                    && asked.values
                {
                    told.extend(asked.rules.iter().map(|&rule| rounds.group[rule]));
                }
            });
        }
        let between = |rule: usize| told.contains(&rounds.group[rule]);
        let types = self.index.iter().filter(|(_, rule)| between(**rule));
        let types: Vec<usize> = types.map(|(key, _)| key.0).collect();
        for ty in types {
            self.tell(ty);
        }
    }

    /// Has the instances that may come back on what is being read ask for it
    /// first.
    pub(super) fn ask_what_is_read(&mut self) {
        let rounds = self.rounds();
        let mut asked_for = BTreeSet::new();
        let mut same = vec![None; self.shapes.len()];
        let mut rules = std::mem::take(&mut self.rules);
        for (index, rule) in rules.iter_mut().enumerate() {
            let Some(rule) = rule else { continue };
            let kept = Kept {
                found: rule.slots,
                bytes: rule.slots + 1,
            };
            each(&mut rule.body, &mut |op| {
                let Op::Choice(ways) = op else { return };
                if !tried(&self.shapes, ways) {
                    return;
                }
                let Some(mut asked) = asked(&self.shapes, &rounds, index, kept, &ways[0]) else {
                    return;
                };
                let told = |rule: &usize| rounds.told[*rule].is_some();
                if asked.values && !asked.rules.iter().all(told) {
                    return;
                }
                each(&mut asked.op, &mut |op| {
                    if let Op::Field { field, .. } = op {
                        *field = *same[*field as usize].get_or_insert_with(|| self.same_as(*field));
                    }
                });
                // Where it would have ended is not known, as for one that is
                // left out.
                let unknown = ways.last().into_iter().flat_map(nowhere);
                let mut all: Vec<Op> = std::iter::once(asked.op).chain(unknown).collect();
                if asked.values {
                    // What is found may not be what the instance must be:
                    // it is then no match, and is not read either.
                    all.insert(0, set(kept.found, -1));
                    let read = std::mem::replace(&mut ways[0], nothing());
                    ways[0] = Op::Seq(vec![check(slot(kept.found).is(-1)), read]);
                }
                ways.insert(0, Op::Seq(all));
                asked_for.extend(asked.rules);
                rule.slots = kept.bytes + 1;
            });
        }
        for (key, &index) in &self.index {
            let Some(rule) = &mut rules[index] else {
                continue;
            };
            let read = rounds.reads[index];
            let (read, numbers) = match asked_for.contains(&index) {
                true => {
                    let params: Vec<Num> = (0..rule.params).map(slot).collect();
                    (index, Some(rounds.numbers(index, &params)))
                }
                false if read != index && asked_for.contains(&read) => {
                    (read, self.handed_as_again(*key))
                }
                false => continue,
            };
            let Some(numbers) = numbers else { continue };
            rule.body = Op::Open {
                rule: read,
                numbers,
                body: Box::new(std::mem::replace(&mut rule.body, nothing())),
            };
        }
        self.rules = rules;
    }

    /// Which rules lead back to which, as they are written.
    fn rounds(&self) -> Rounds {
        let called = |rule: &Option<Rule>| {
            let mut found = Vec::new();
            if let Some(rule) = rule {
                calls(&rule.body, &mut |rule| found.push(rule));
            }
            found
        };
        let calls: Vec<Vec<usize>> = self.rules.iter().map(called).collect();
        let mut group = vec![0; calls.len()];
        for (number, members) in components(&calls).into_iter().enumerate() {
            members.into_iter().for_each(|rule| group[rule] = number);
        }
        let mut reads: Vec<usize> = (0..calls.len()).collect();
        for (key, &rule) in &self.index {
            if let Some(again) = self.again_of(*key)
                && self.handed_as_again(*key).is_some()
            {
                reads[rule] = again;
            }
        }
        Rounds {
            group,
            reads,
            told: self.told_slots(),
        }
    }

    /// The key of a first type as it is read again from inside its
    /// description, for that of its outermost structure.
    fn key_again(&self, key: Key) -> Option<Key> {
        let again = self.inner(key.0);
        (again != key.0).then_some((again, key.1, key.2))
    }

    fn again_of(&self, key: Key) -> Option<usize> {
        self.index.get(&self.key_again(key)?).copied()
    }

    /// What the rule of an outermost structure would be handed if it was
    /// read again where it stands, but whether it is read for its values
    /// alone: what counts for it to be the same. Nothing when the rule does
    /// not know all of it where it starts.
    fn handed_as_again(&self, key: Key) -> Option<Vec<Num>> {
        let again = self.key_again(key)?;
        let params = self.nodes[key.0].ty.params.len();
        // The first type of a library may be given values for its
        // parameters: it then has none of its own.
        if self.nodes[again.0].ty.params.len() != params {
            return None;
        }
        let own = self.needs.get(&key).map_or(&[][..], Vec::as_slice);
        let own = |need: &Expr| own.iter().position(|one| one == need);
        let own = |need: &Expr| own(need).map(|at| slot(params + at));
        let handed = |need| {
            // A root is its own `_root`.
            let need = match anchor(need) {
                "_root" => &strip(need),
                _ => need,
            };
            // Its view is all of its stream, so it knows how long that is
            // from where it starts.
            match *need == of_io(None, "size") {
                true => Some(Num::Pos + Num::Left - own(&of_io(None, START))?),
                false => own(need),
            }
        };
        let needs = self.needs.get(&again).map_or(&[][..], Vec::as_slice);
        let needs = needs.iter().filter(|need| !is_told(need));
        let given: Option<Vec<Num>> = needs.map(handed).collect();
        Some((0..params).map(slot).chain(given?).collect())
    }

    /// The field of the way to a structure, for the field that the structure
    /// would be.
    fn same_as(&mut self, field: u32) -> u32 {
        let id = self.fields.len() as u32;
        self.fields.push(self.fields[field as usize].clone());
        let mut shape = self.shapes[field as usize].clone();
        shape.reading = Reading::Same;
        self.shapes.push(shape);
        id
    }
}

/// Whether these ways are those of an instance that is tried: the last ones
/// say that it was left out.
fn tried(shapes: &[Field], ways: &[Op]) -> bool {
    let mark = |op: &Op| match op {
        Op::Field { field, .. } => {
            let shape = shapes.get(*field as usize);
            shape.is_some_and(|shape| matches!(shape.reading, Reading::LeftOut(_)))
        }
        _ => false,
    };
    ways.len() > 1
        && ways.last().is_some_and(|way| match way {
            Op::Seq(items) => items.iter().any(mark),
            op => mark(op),
        })
}

/// What an instance left out says of where it ended, if it says it.
fn nowhere(way: &Op) -> Option<Op> {
    let Op::Seq(items) = way else { return None };
    let unknown = |op: &&Op| matches!(op, Op::Let { value, .. } if *value == num(-1));
    items.iter().find(unknown).cloned()
}

/// The same operation as one that reads an instance, asking whether what it
/// would read is being read. Nothing when it cannot be: it calls no rule
/// that leads back to the one it is in, or it does more than that.
fn asked(shapes: &[Field], rounds: &Rounds, from: usize, kept: Kept, op: &Op) -> Option<Asked> {
    let again = |op: &Op| asked(shapes, rounds, from, kept, op);
    let with = |asked: Asked, op: Op| Some(Asked { op, ..asked });
    match op {
        Op::Call { rule, args, into } if rounds.may_come_back(from, *rule) => {
            let found = Op::Again {
                rule: *rule,
                numbers: rounds.numbers(*rule, args),
                into: kept.found,
            };
            let values = into.iter().any(Option::is_some);
            let op = match rounds.told[*rule] {
                Some(told) if values => {
                    let mut args = args.clone();
                    args[told] = num(AHEAD);
                    Op::Seq(vec![found, ahead(call_into(*rule, args, into.clone()))])
                }
                _ => found,
            };
            let rules = BTreeSet::from([*rule]);
            Some(Asked { op, rules, values })
        }
        Op::Seq(items) => {
            let found = items.iter().enumerate();
            let (place, asked) = found
                .into_iter()
                .find_map(|(at, op)| Some((at, again(op)?)))?;
            let mut items = items.clone();
            let others = items.iter().enumerate().filter(|(at, _)| *at != place);
            if !others.into_iter().all(|(_, op)| quiet(op)) {
                return None;
            }
            items[place] = asked.op.clone();
            with(asked, Op::Seq(items))
        }
        Op::Field { field: id, body } => {
            let held = shapes.get(*id as usize)?;
            if held.reading != Reading::Structure {
                return None;
            }
            let asked = again(body)?;
            let op = Op::Seq(vec![asked.op.clone(), told(*id, kept)]);
            with(asked, op)
        }
        Op::Sub { len, body } => {
            // What is found takes no byte: what reads the instance skips
            // those that it leaves, and so does this.
            let asked = again(body)?;
            let (len, body) = (len.clone(), Box::new(asked.op.clone()));
            with(asked, Op::Sub { len, body })
        }
        Op::At { pos, end, body } => {
            let asked = again(body)?;
            let op = at(pos.clone(), end.clone(), asked.op.clone());
            with(asked, op)
        }
        Op::Switch { on, cases, default } => {
            let (mut rules, mut values) = (BTreeSet::new(), false);
            let mut each = |op: &Op| match again(op) {
                Some(asked) => {
                    rules.extend(asked.rules);
                    values |= asked.values;
                    asked.op
                }
                None => fail(),
            };
            let cases = cases
                .iter()
                .map(|case| Case {
                    body: each(&case.body),
                    ..case.clone()
                })
                .collect();
            let default = default.as_deref().map(|op| Box::new(each(op)));
            let on = on.clone();
            let op = Op::Switch { on, cases, default };
            (!rules.is_empty()).then_some(Asked { op, rules, values })
        }
        _ => None,
    }
}

/// Whether an operation surely leaves no field: what stands beside a call is
/// run both when what it reads is asked for and when it is read.
fn quiet(op: &Op) -> bool {
    match op {
        Op::Field { .. } | Op::Call { .. } | Op::Open { .. } | Op::Again { .. } => false,
        Op::Seq(items) | Op::Choice(items) => items.iter().all(quiet),
        Op::Tried { ways, past } => ways.iter().chain(&past[..]).all(quiet),
        Op::Switch { cases, default, .. } => {
            cases.iter().all(|case| quiet(&case.body)) && default.as_deref().is_none_or(quiet)
        }
        Op::Many { body, .. }
        | Op::Times { body, .. }
        | Op::Sub { body, .. }
        | Op::At { body, .. }
        | Op::Decode { body, .. }
        | Op::Also(body) => quiet(body),
        // Whatever is found there is not kept.
        Op::Ahead(_) | Op::Not(_) => true,
        Op::Lit(_)
        | Op::Byte(_)
        | Op::Run { .. }
        | Op::Prim { .. }
        | Op::Skip(_)
        | Op::Make { .. }
        | Op::Let { .. }
        | Op::Check(_)
        | Op::End => true,
    }
}

/// Says which structure was found: a field of bytes that are its number.
fn told(id: u32, kept: Kept) -> Op {
    let byte = |at: u8| {
        let shifted = slot(kept.found) >> i64::from(8 * at);
        Piece::Byte(shifted & 0xff)
    };
    let bytes: Vec<Piece> = (0..WIDTH).map(byte).collect();
    let (start, width) = (slot(kept.bytes), i64::from(WIDTH));
    Op::Seq(vec![
        make(bytes, [], kept.bytes, kept.found),
        at(start.clone(), start + width, field(id, skip(width))),
    ])
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::plan::build::{
        again, also, call, case, choice, decode, many, not, open, seq, sub, switch, switch_or,
        times, tried,
    };
    use crate::plan::{Case, Decoder};

    #[test]
    fn an_operation_that_may_leave_a_field_is_known_wherever_it_is() {
        let quiet_ones = [
            set(0, 1),
            check(1),
            skip(1),
            nothing(),
            ahead(field(0, nothing())),
            not(call(0, [])),
            make([Piece::Byte(num(1))], [], 0, 1),
        ];
        assert!(quiet_ones.iter().all(quiet));
        let four = |op: &Op| [op.clone(), nothing(), nothing(), nothing()];
        let holding: [fn(Op) -> Op; 9] = [
            |op| seq([nothing(), op]),
            |op| choice([fail(), op]),
            many,
            |op| times(2, op),
            |op| sub(1, op),
            |op| at(0, 1, op),
            |op| decode(Decoder::Rotate(num(1)), op),
            also,
            |op| tried([fail(), op], [(); 4].map(|_| nothing())),
        ];
        let loud = [
            field(0, nothing()),
            call(0, []),
            again(0, [], 0),
            open(0, [], nothing()),
        ];
        for op in &loud {
            assert!(!quiet(op), "{op:?}");
            for hold in holding {
                let op = hold(op.clone());
                assert!(!quiet(&op), "{op:?}");
            }
            for op in [
                switch(0, [case(1, op.clone())]),
                switch_or(0, [case(1, nothing())], op.clone()),
                tried([nothing()], four(op)),
            ] {
                assert!(!quiet(&op), "{op:?}");
            }
        }
        for hold in holding {
            assert!(quiet(&hold(skip(1))));
        }
        let cases: Vec<Case> = vec![case(1, skip(1))];
        assert!(quiet(&switch(0, cases.clone())));
        assert!(quiet(&switch_or(0, cases, skip(2))));
    }

    #[test]
    fn a_call_beside_what_leaves_a_field_is_not_asked_for() {
        // One rule, which leads back to itself.
        let rounds = Rounds {
            group: vec![0],
            reads: vec![0],
            told: vec![None],
        };
        let kept = Kept { found: 1, bytes: 2 };
        let asks = |op: &Op| asked(&[], &rounds, 0, kept, op).map(|asked| asked.op);
        let me = || call(0, []);
        assert_eq!(asks(&me()), Some(again(0, [], 1)));
        assert_eq!(
            asks(&seq([skip(1), me()])),
            Some(seq([skip(1), again(0, [], 1)]))
        );
        assert_eq!(asks(&seq([field(0, skip(1)), me()])), None);
        assert_eq!(asks(&seq([me(), me()])), None);
        assert_eq!(asks(&seq([skip(1), skip(1)])), None);
        assert_eq!(asks(&times(2, me())), None);
    }
}
