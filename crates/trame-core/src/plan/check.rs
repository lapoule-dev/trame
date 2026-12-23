//! What a plan must respect before either engine runs it.

use super::{Decoder, MAX_KEY, MAX_NESTING, MAX_SLOTS, Num, Op, Plan, Rule};
use std::fmt;

/// Why a plan cannot run.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PlanError {
    /// Index of the rule at fault.
    pub rule: usize,
    pub what: String,
}

impl fmt::Display for PlanError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "rule {}: {}", self.rule, self.what)
    }
}

impl std::error::Error for PlanError {}

impl Plan {
    /// Checks that every reference lands somewhere and that every bound
    /// holds. Both engines refuse a plan that fails here.
    pub fn check(&self) -> Result<(), PlanError> {
        let error = |rule, what: String| Err(PlanError { rule, what });
        match self.rules.first() {
            None => return error(0, "a plan needs at least one rule".into()),
            Some(first) if first.params != 0 => {
                return error(0, "the first rule takes no argument".into());
            }
            Some(_) => {}
        }
        if u32::try_from(self.fields.len()).is_err() {
            return error(0, "too many fields".into());
        }
        for (index, rule) in self.rules.iter().enumerate() {
            if rule.slots > MAX_SLOTS {
                return error(index, format!("{} slots, at most {MAX_SLOTS}", rule.slots));
            }
            if rule.params > rule.slots {
                return error(index, "more parameters than slots".into());
            }
            if let Err(what) = self.op(rule, &rule.body, 1) {
                return error(index, what);
            }
            if rule.gives.len() > MAX_SLOTS {
                let gives = rule.gives.len();
                return error(index, format!("gives {gives} numbers, at most {MAX_SLOTS}"));
            }
            // A number given back counts as one held by an operation of
            // the rule.
            if let Err(what) = rule.gives.iter().try_for_each(|give| num(rule, give, 2)) {
                return error(index, what);
            }
        }
        Ok(())
    }

    fn op(&self, rule: &Rule, op: &Op, depth: usize) -> Result<(), String> {
        if depth > MAX_NESTING {
            return Err(format!("nested more than {MAX_NESTING} deep"));
        }
        let slot = |index: usize| match index < rule.slots {
            true => Ok(()),
            false => Err(format!("slot {index} of {}", rule.slots)),
        };
        let num = |value: &Num| num(rule, value, depth + 1);
        match op {
            Op::Seq(items) | Op::Choice(items) => items
                .iter()
                .try_for_each(|item| self.op(rule, item, depth + 1)),
            Op::Many { body, .. } | Op::Ahead(body) | Op::Not(body) | Op::Also(body) => {
                self.op(rule, body, depth + 1)
            }
            Op::Times { count: value, body } | Op::Sub { len: value, body } => {
                num(value)?;
                self.op(rule, body, depth + 1)
            }
            Op::At { pos, end, body } => {
                num(pos)?;
                num(end)?;
                self.op(rule, body, depth + 1)
            }
            Op::Decode { decoder, body } => {
                decoder.nums().try_for_each(num)?;
                match decoder {
                    Decoder::XorBytes(key) if key.is_empty() || key.len() > MAX_KEY => {
                        let len = key.len();
                        Err(format!("a key of {len} bytes, from 1 to {MAX_KEY}"))
                    }
                    _ => self.op(rule, body, depth + 1),
                }
            }
            Op::Lit(_) | Op::Byte(_) | Op::Run { .. } | Op::End => Ok(()),
            Op::Prim { into, .. } => into.map_or(Ok(()), slot),
            Op::Skip(value) | Op::Check(value) => num(value),
            Op::Switch { on, cases, default } => {
                num(on)?;
                for case in cases {
                    if case.lo > case.hi {
                        return Err(format!("case from {} to {}", case.lo, case.hi));
                    }
                    self.op(rule, &case.body, depth + 1)?;
                }
                default
                    .as_ref()
                    .map_or(Ok(()), |body| self.op(rule, body, depth + 1))
            }
            Op::Call {
                rule: callee,
                args,
                into,
            } => {
                let Some(target) = self.rules.get(*callee) else {
                    return Err(format!("call to rule {callee} of {}", self.rules.len()));
                };
                if args.len() != target.params {
                    let (given, wanted) = (args.len(), target.params);
                    return Err(format!(
                        "rule {callee} called with {given} arguments, takes {wanted}"
                    ));
                }
                if into.len() != target.gives.len() {
                    let (taken, given) = (into.len(), target.gives.len());
                    return Err(format!(
                        "rule {callee} gives {given} numbers, the call has places for {taken}"
                    ));
                }
                into.iter().flatten().try_for_each(|index| slot(*index))?;
                args.iter().try_for_each(num)
            }
            Op::Field { field, body } => {
                if *field as usize >= self.fields.len() {
                    return Err(format!("field {field} of {}", self.fields.len()));
                }
                self.op(rule, body, depth + 1)
            }
            Op::Let { slot: index, value } => {
                slot(*index)?;
                num(value)
            }
        }
    }
}

fn num(rule: &Rule, value: &Num, depth: usize) -> Result<(), String> {
    if depth > MAX_NESTING {
        return Err(format!("nested more than {MAX_NESTING} deep"));
    }
    match value {
        Num::Const(_) | Num::Pos | Num::Left | Num::Peek(_) => Ok(()),
        Num::Slot(index) if *index < rule.slots => Ok(()),
        Num::Slot(index) => Err(format!("slot {index} of {}", rule.slots)),
        Num::Bin(_, a, b) => {
            num(rule, a, depth + 1)?;
            num(rule, b, depth + 1)
        }
    }
}
