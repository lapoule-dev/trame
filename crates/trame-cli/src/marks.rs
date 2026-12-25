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
use trame_core::plan::{Op, Plan, Rule};

/// The plan of a description with only the fields that say which
/// instances were left out, and where.
pub(crate) fn marks(lowered: &Lowered) -> Plan {
    let plan = &lowered.plan;
    let keeps = Keeps::of(lowered);
    if !keeps.holds.contains(&true) {
        return plan.bare();
    }
    let kept = |(index, rule): (usize, &Rule)| Rule {
        body: keeps.kept(rule.body.clone(), (false, keeps.tried[index])),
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
        op.holds(&|op| match op {
            Op::Field { field, .. } => self.is_mark(*field),
            Op::Call { rule, .. } => self.holds.get(*rule).copied().unwrap_or(false),
            _ => false,
        })
    }

    /// The operation with only the fields that are kept. `numbered`: it
    /// stands in an array, where every field is an element and is kept for
    /// its number. `tried`: it may run inside what is tried.
    fn kept(&self, mut op: Op, (numbered, tried): (bool, bool)) -> Op {
        let mut inside = (numbered, tried);
        match &op {
            // It is a field, and takes no level.
            Op::Worth { .. } => return Op::Seq(Vec::new()),
            Op::Field { field, .. } => {
                if !(numbered || self.holds(&op)) {
                    let Op::Field { body, .. } = op else {
                        unreachable!("a field");
                    };
                    let body = self.kept(*body, (false, tried));
                    return match tried {
                        true => Op::Seq(vec![body]),
                        false => body,
                    };
                }
                inside.0 = matches!(self.reading(*field), Some(Reading::Array));
            }
            Op::Tried { .. } => inside.1 = true,
            _ => {}
        }
        op.parts_mut()
            .for_each(|part| part.take_with(|part| self.kept(part, inside)));
        op
    }
}

/// The rules that are called inside what is tried: all that an operation
/// calls, when it is itself `tried`.
fn called(op: &Op, tried: bool, found: &mut Vec<usize>) {
    let tried = match op {
        Op::Call { rule, .. } => return found.extend(tried.then_some(*rule)),
        Op::Tried { .. } => true,
        _ => tried,
    };
    op.parts().for_each(|part| called(part, tried, found));
}
