//! The plan that checks a file and still says which instances were left
//! out of it.
//!
//! Checking records no field ([`Plan::bare`]). An instance that could not
//! be read leaves a field that covers no byte, and where it is in the data
//! is told by the fields that hold it. So the plan that checks keeps those:
//! the marks, the structures and the arrays that may hold one, and every
//! element of such an array, since an element is told by its number. All
//! the other fields are taken away, as in a bare plan. A description
//! none of whose instances may be left out is checked by its bare plan.
//!
//! An instance is also left out where reading it passes a bound of the run
//! ([`Op::Tried`]): how deep it goes, how many steps it takes. No field
//! takes a step, and a field is one level of nesting. So one that is taken
//! away inside what is tried leaves its level there: both plans then leave
//! the same instances out of the same file. Everywhere else this plan is
//! less deep than the one that records every field, and so reads files that
//! nest deeper.

use trame_core::lower::{Lowered, Reading};
use trame_core::plan::{Case, Op, Plan, Rule};

/// The plan of a description with only the fields that say which
/// instances were left out, and where.
pub(crate) fn marks(lowered: &Lowered) -> Plan {
    let plan = &lowered.plan;
    let keeps = Keeps::of(lowered);
    if !keeps.holds.contains(&true) {
        return plan.bare();
    }
    let kept = |(index, rule): (usize, &Rule)| Rule {
        body: keeps.kept(&rule.body, (false, keeps.tried[index])),
        ..rule.clone()
    };
    Plan {
        rules: plan.rules.iter().enumerate().map(kept).collect(),
        // The numbers of the fields are those of the plan they come from.
        fields: plan.fields.clone(),
    }
}

/// Which fields a plan that checks keeps.
struct Keeps<'a> {
    lowered: &'a Lowered,
    /// For each rule, whether a mark may be found while it runs.
    holds: Vec<bool>,
    /// For each rule, whether it may run inside what is tried.
    tried: Vec<bool>,
}

impl Keeps<'_> {
    fn of(lowered: &Lowered) -> Keeps<'_> {
        let rules = &lowered.plan.rules;
        let mut keeps = Keeps {
            lowered,
            holds: vec![false; rules.len()],
            tried: vec![false; rules.len()],
        };
        let mut left = Vec::new();
        for rule in rules {
            called(&rule.body, false, &mut left);
        }
        while let Some(rule) = left.pop() {
            if !std::mem::replace(&mut keeps.tried[rule], true) {
                called(&rules[rule].body, true, &mut left);
            }
        }
        // A rule holds a mark when a rule it calls does: said again until
        // nothing changes, once for each rule at most.
        for _ in 0..rules.len() {
            let holds: Vec<bool> = rules.iter().map(|rule| keeps.holds(&rule.body)).collect();
            if holds == keeps.holds {
                break;
            }
            keeps.holds = holds;
        }
        keeps
    }

    fn reading(&self, field: u32) -> Option<&Reading> {
        let field = self.lowered.fields.get(field as usize);
        field.map(|field| &field.reading)
    }

    fn is_mark(&self, field: u32) -> bool {
        matches!(self.reading(field), Some(Reading::LeftOut(_)))
    }

    /// Whether a mark may be found while this runs.
    fn holds(&self, op: &Op) -> bool {
        let any = |items: &[Op]| items.iter().any(|item| self.holds(item));
        match op {
            Op::Field { field, body } => self.is_mark(*field) || self.holds(body),
            Op::Call { rule, .. } => self.holds.get(*rule).copied().unwrap_or(false),
            Op::Seq(items) | Op::Choice(items) => any(items),
            Op::Tried { ways, past } => any(ways) || any(&past[..]),
            Op::Many { body, .. }
            | Op::Times { body, .. }
            | Op::Sub { body, .. }
            | Op::Ahead(body)
            | Op::Not(body)
            | Op::Also(body)
            | Op::At { body, .. }
            | Op::Open { body, .. }
            | Op::Decode { body, .. } => self.holds(body),
            Op::Switch { cases, default, .. } => {
                cases.iter().any(|case| self.holds(&case.body))
                    || default.as_ref().is_some_and(|body| self.holds(body))
            }
            Op::Lit(_)
            | Op::Byte(_)
            | Op::Run { .. }
            | Op::Prim { .. }
            | Op::Skip(_)
            | Op::Let { .. }
            | Op::Make { .. }
            | Op::Again { .. }
            | Op::Check(_)
            | Op::End => false,
        }
    }

    /// The operation with only the fields that are kept. `numbered`: it
    /// stands in an array, where every field is an element and is kept for
    /// its number. `tried`: it may run inside what is tried.
    fn kept(&self, op: &Op, (numbered, tried): (bool, bool)) -> Op {
        let inside = (numbered, tried);
        let all = |items: &[Op]| items.iter().map(|item| self.kept(item, inside)).collect();
        let boxed = |body: &Op| Box::new(self.kept(body, inside));
        match op {
            Op::Field { field, body } => {
                if !(numbered || self.is_mark(*field) || self.holds(body)) {
                    let body = self.kept(body, (false, tried));
                    return match tried {
                        true => Op::Seq(vec![body]),
                        false => body,
                    };
                }
                let array = matches!(self.reading(*field), Some(Reading::Array));
                Op::Field {
                    field: *field,
                    body: Box::new(self.kept(body, (array, tried))),
                }
            }
            Op::Seq(items) => Op::Seq(all(items)),
            Op::Choice(items) => Op::Choice(all(items)),
            Op::Tried { ways, past } => {
                let kept = |item: &Op| self.kept(item, (numbered, true));
                Op::Tried {
                    ways: ways.iter().map(kept).collect(),
                    past: Box::new(past.each_ref().map(kept)),
                }
            }
            Op::Many { min, body } => Op::Many {
                min: *min,
                body: boxed(body),
            },
            Op::Times { count, body } => Op::Times {
                count: count.clone(),
                body: boxed(body),
            },
            Op::Sub { len, body } => Op::Sub {
                len: len.clone(),
                body: boxed(body),
            },
            Op::Switch { on, cases, default } => {
                let kept = |case: &Case| Case {
                    body: self.kept(&case.body, inside),
                    ..case.clone()
                };
                Op::Switch {
                    on: on.clone(),
                    cases: cases.iter().map(kept).collect(),
                    default: default.as_deref().map(boxed),
                }
            }
            Op::Ahead(body) => Op::Ahead(boxed(body)),
            Op::Not(body) => Op::Not(boxed(body)),
            Op::Also(body) => Op::Also(boxed(body)),
            Op::At { pos, end, body } => Op::At {
                pos: pos.clone(),
                end: end.clone(),
                body: boxed(body),
            },
            Op::Decode { decoder, body } => Op::Decode {
                decoder: decoder.clone(),
                body: boxed(body),
            },
            Op::Open {
                rule,
                numbers,
                body,
            } => Op::Open {
                rule: *rule,
                numbers: numbers.clone(),
                body: boxed(body),
            },
            // Named one by one: an operation added later that holds others
            // must say here what it becomes.
            Op::Lit(_)
            | Op::Byte(_)
            | Op::Run { .. }
            | Op::Prim { .. }
            | Op::Skip(_)
            | Op::Call { .. }
            | Op::Let { .. }
            | Op::Make { .. }
            | Op::Again { .. }
            | Op::Check(_)
            | Op::End => op.clone(),
        }
    }
}

/// The rules that are called inside what is tried: all that an operation
/// calls, when it is itself `tried`.
fn called(op: &Op, tried: bool, found: &mut Vec<usize>) {
    match op {
        Op::Call { rule, .. } => found.extend(tried.then_some(*rule)),
        Op::Seq(items) | Op::Choice(items) => {
            items.iter().for_each(|item| called(item, tried, found));
        }
        Op::Tried { ways, past } => {
            (ways.iter().chain(&past[..])).for_each(|item| called(item, true, found));
        }
        Op::Many { body, .. }
        | Op::Times { body, .. }
        | Op::Sub { body, .. }
        | Op::Ahead(body)
        | Op::Not(body)
        | Op::Also(body)
        | Op::At { body, .. }
        | Op::Open { body, .. }
        | Op::Field { body, .. }
        | Op::Decode { body, .. } => called(body, tried, found),
        Op::Switch { cases, default, .. } => {
            cases
                .iter()
                .for_each(|case| called(&case.body, tried, found));
            default.iter().for_each(|body| called(body, tried, found));
        }
        Op::Lit(_)
        | Op::Byte(_)
        | Op::Run { .. }
        | Op::Prim { .. }
        | Op::Skip(_)
        | Op::Let { .. }
        | Op::Make { .. }
        | Op::Again { .. }
        | Op::Check(_)
        | Op::End => {}
    }
}
