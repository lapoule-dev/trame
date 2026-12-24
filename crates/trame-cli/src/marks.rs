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
//! A field is one level of nesting, and a file is read as deep as the
//! bound on depth lets it. What tries an instance stands, in the plan of
//! the description, where a failure that was caught is forgotten: that is
//! for the explanation of a file that does not match, which this plan
//! never gives, and it is taken away here. A list through instances
//! under a condition is then checked as deep as a bare plan checks it.

use trame_core::lower::{Lowered, Reading};
use trame_core::plan::{Case, Num, Op, Plan, Rule};

/// The plan of a description with only the fields that say which
/// instances were left out, and where.
pub(crate) fn marks(lowered: &Lowered) -> Plan {
    let plan = &lowered.plan;
    let keeps = Keeps::of(lowered);
    if !keeps.holds.contains(&true) {
        return plan.bare();
    }
    let kept = |rule: &Rule| Rule {
        body: keeps.kept(&rule.body, false),
        ..rule.clone()
    };
    Plan {
        rules: plan.rules.iter().map(kept).collect(),
        // The numbers of the fields are those of the plan they come from.
        fields: plan.fields.clone(),
    }
}

/// Which fields a plan that checks keeps.
struct Keeps<'a> {
    lowered: &'a Lowered,
    /// For each rule, whether a mark may be found while it runs.
    holds: Vec<bool>,
}

impl Keeps<'_> {
    fn of(lowered: &Lowered) -> Keeps<'_> {
        let rules = &lowered.plan.rules;
        let mut keeps = Keeps {
            lowered,
            holds: vec![false; rules.len()],
        };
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
    /// its number.
    fn kept(&self, op: &Op, numbered: bool) -> Op {
        let all = |items: &[Op]| items.iter().map(|item| self.kept(item, numbered)).collect();
        let boxed = |body: &Op| Box::new(self.kept(body, numbered));
        match op {
            Op::Field { field, body } => {
                if !(numbered || self.is_mark(*field) || self.holds(body)) {
                    return self.kept(body, false);
                }
                let array = matches!(self.reading(*field), Some(Reading::Array));
                Op::Field {
                    field: *field,
                    body: Box::new(self.kept(body, array)),
                }
            }
            Op::Seq(items) => Op::Seq(all(items)),
            Op::Choice(items) => Op::Choice(all(items)),
            Op::Tried { ways, past } => Op::Tried {
                ways: all(ways),
                past: Box::new(past.each_ref().map(|item| self.kept(item, numbered))),
            },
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
                    body: self.kept(&case.body, numbered),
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
            Op::At { pos, end, body } => {
                let body = self.kept(body, numbered);
                // The same place and the same end, around what does not
                // move: nothing but what an explanation forgets there.
                let here = *pos == Num::Pos && *end == Num::Pos + Num::Left;
                if here && matches!(body, Op::Choice(_)) && still(&body) {
                    return body;
                }
                Op::At {
                    pos: pos.clone(),
                    end: end.clone(),
                    body: Box::new(body),
                }
            }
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

/// Whether an operation surely leaves the plan where it was in the input.
fn still(op: &Op) -> bool {
    match op {
        Op::Seq(items) | Op::Choice(items) => items.iter().all(still),
        Op::Tried { ways, past } => ways.iter().chain(&past[..]).all(still),
        Op::Switch { cases, default, .. } => {
            cases.iter().all(|case| still(&case.body)) && default.as_deref().is_none_or(still)
        }
        Op::Field { body, .. } | Op::Open { body, .. } => still(body),
        Op::At { .. }
        | Op::Ahead(_)
        | Op::Let { .. }
        | Op::Make { .. }
        | Op::Again { .. }
        | Op::Check(_) => true,
        // Whatever may move, and what is not looked into.
        Op::Lit(_)
        | Op::Byte(_)
        | Op::Run { .. }
        | Op::Prim { .. }
        | Op::Skip(_)
        | Op::Many { .. }
        | Op::Times { .. }
        | Op::Sub { .. }
        | Op::Decode { .. }
        | Op::Not(_)
        | Op::Also(_)
        | Op::Call { .. }
        | Op::End => false,
    }
}
