//! What a plan must respect before either engine runs it.

use super::{
    Decoder, Each, Given, MAX_ARGS, MAX_CHANGES, MAX_KEY, MAX_LISTS, MAX_NESTING, MAX_PIECES,
    MAX_SLOTS, Num, Op, Plan, Rule,
};
use std::cell::Cell;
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

/// How deep the check went in one rule.
#[derive(Default)]
struct Reach {
    /// The deepest operation.
    operations: Cell<usize>,
    /// The deepest number.
    numbers: Cell<usize>,
}

fn deeper(reach: &Cell<usize>, depth: usize) {
    reach.set(reach.get().max(depth));
}

impl Plan {
    /// Checks that every reference lands somewhere and that every bound
    /// holds. Both engines refuse a plan that fails here.
    pub fn check(&self) -> Result<(), PlanError> {
        self.depths().map(drop)
    }

    /// Checks the plan as [`Plan::check`], and gives how deep each rule
    /// goes ([`Rule::depth`]). The check goes through every operation and
    /// every number: a run that asks here does not go through them again.
    pub(super) fn depths(&self) -> Result<Vec<usize>, PlanError> {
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
        let mut depths = Vec::with_capacity(self.rules.len());
        for (index, rule) in self.rules.iter().enumerate() {
            if rule.slots > MAX_SLOTS {
                return error(index, format!("{} slots, at most {MAX_SLOTS}", rule.slots));
            }
            if rule.params > rule.slots {
                return error(index, "more parameters than slots".into());
            }
            let reach = Reach::default();
            let body = match &rule.body {
                Op::Open {
                    rule: read,
                    numbers,
                    body,
                } => {
                    if let Err(what) = self.same(rule, (*read, numbers), 2, &reach) {
                        return error(index, what);
                    }
                    body
                }
                body => body,
            };
            if let Err(what) = self.op(rule, body, 1, &reach) {
                return error(index, what);
            }
            if rule.gives.len() > MAX_SLOTS {
                let gives = rule.gives.len();
                return error(index, format!("gives {gives} numbers, at most {MAX_SLOTS}"));
            }
            // A number given back counts as one held by an operation of
            // the rule.
            let given = |give| num(rule, give, 2, &reach);
            if let Err(what) = rule.gives.iter().try_for_each(given) {
                return error(index, what);
            }
            let (operations, numbers) = (reach.operations.get(), reach.numbers.get());
            depths.push(super::depth(rule.slots, operations, numbers));
        }
        Ok(depths)
    }

    /// Checks what an [`Op::Open`] or an [`Op::Again`] says is read, whose
    /// numbers stand so deep. They are handed as the arguments of a rule
    /// are.
    fn same(
        &self,
        rule: &Rule,
        (read, numbers): (usize, &[Num]),
        depth: usize,
        reach: &Reach,
    ) -> Result<(), String> {
        if read >= self.rules.len() {
            return Err(format!("what rule {read} of {} reads", self.rules.len()));
        }
        if numbers.len() > MAX_SLOTS {
            let count = numbers.len();
            return Err(format!("read with {count} numbers, at most {MAX_SLOTS}"));
        }
        (numbers.iter()).try_for_each(|value| num(rule, value, depth, reach))
    }

    fn has(&self, field: u32) -> Result<(), String> {
        match (field as usize) < self.fields.len() {
            true => Ok(()),
            false => Err(format!("field {field} of {}", self.fields.len())),
        }
    }

    fn op(&self, rule: &Rule, op: &Op, depth: usize, reach: &Reach) -> Result<(), String> {
        if depth > MAX_NESTING {
            return Err(format!("nested more than {MAX_NESTING} deep"));
        }
        deeper(&reach.operations, depth);
        let slot = |index: usize| match index < rule.slots {
            true => Ok(()),
            false => Err(format!("slot {index} of {}", rule.slots)),
        };
        let num = |value: &Num| num(rule, value, depth + 1, reach);
        match op {
            Op::Seq(items) | Op::Choice(items) => items
                .iter()
                .try_for_each(|item| self.op(rule, item, depth + 1, reach)),
            Op::Tried { ways, past } => (ways.iter().chain(&past[..]))
                .try_for_each(|item| self.op(rule, item, depth + 1, reach)),
            Op::Many { body, .. } | Op::Ahead(body) | Op::Not(body) | Op::Also(body) => {
                self.op(rule, body, depth + 1, reach)
            }
            Op::Times { count: value, body }
            | Op::While { more: value, body }
            | Op::Sub { len: value, body } => {
                num(value)?;
                self.op(rule, body, depth + 1, reach)
            }
            Op::At { pos, end, body } => {
                num(pos)?;
                num(end)?;
                self.op(rule, body, depth + 1, reach)
            }
            Op::Decode { decoder, body } => {
                decoder.nums().try_for_each(num)?;
                decodes(decoder)?;
                self.op(rule, body, depth + 1, reach)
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
                    self.op(rule, &case.body, depth + 1, reach)?;
                }
                default
                    .as_ref()
                    .map_or(Ok(()), |body| self.op(rule, body, depth + 1, reach))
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
                self.has(*field)?;
                self.op(rule, body, depth + 1, reach)
            }
            Op::Worth { field, value } => {
                self.has(*field)?;
                num(value)
            }
            Op::Let { slot: index, value } => {
                slot(*index)?;
                num(value)
            }
            Op::Make { make, pos, len } => {
                let (pieces, changes) = (make.pieces.len(), make.changes.len());
                if pieces > MAX_PIECES {
                    return Err(format!("made of {pieces} pieces, at most {MAX_PIECES}"));
                }
                if changes > MAX_CHANGES {
                    return Err(format!("changed {changes} times, at most {MAX_CHANGES}"));
                }
                slot(*pos)?;
                slot(*len)?;
                make.nums().try_for_each(num)
            }
            Op::Again {
                rule: read,
                numbers,
                into,
            } => {
                slot(*into)?;
                self.same(rule, (*read, numbers), depth + 1, reach)
            }
            Op::Open { .. } => Err("what is read is said inside a rule".into()),
        }
    }
}

/// Checks what a decoder holds beside its numbers.
fn decodes(decoder: &Decoder) -> Result<(), String> {
    match decoder {
        Decoder::XorBytes(key) if key.is_empty() || key.len() > MAX_KEY => {
            let len = key.len();
            Err(format!("a key of {len} bytes, from 1 to {MAX_KEY}"))
        }
        Decoder::Function { name, .. } if name.is_empty() => Err("a function with no name".into()),
        Decoder::Type { name, .. } if name.is_empty() => Err("a type with no name".into()),
        Decoder::Type { name, asked, .. } if asked.len() > MAX_SLOTS => {
            let count = asked.len();
            Err(format!(
                "the type `{name}` asked for {count} members, at most {MAX_SLOTS}"
            ))
        }
        Decoder::Function { name, args } => handed("function", name, args),
        Decoder::Type { name, args, .. } => handed("type", name, args),
        _ => Ok(()),
    }
}

/// Checks what a function, or what reads a type, is handed beside numbers.
fn handed(what: &str, name: &str, args: &[Given]) -> Result<(), String> {
    match args.len() {
        given if given > MAX_ARGS => Err(format!(
            "the {what} `{name}` handed {given} arguments, at most {MAX_ARGS}"
        )),
        _ => {
            let none = |arg: &Given| match arg {
                Given::Str { of, .. } => of.is_empty(),
                Given::Bytes { of, .. } => of.is_empty(),
                _ => false,
            };
            // A number stands at no address, and lists are looked in as
            // deep as they hold one another.
            let not_held = |arg: &Given| match arg {
                Given::Held { of, .. } => match of.lists {
                    0 => !matches!(of.each, Each::Str | Each::Bytes | Each::Stream | Each::Tree),
                    lists => lists > MAX_LISTS,
                },
                _ => false,
            };
            if let Some(place) = args.iter().position(not_held) {
                return Err(format!(
                    "argument {place} of the {what} `{name}` is nothing that a run holds"
                ));
            }
            match args.iter().position(none) {
                Some(place) => Err(format!(
                    "argument {place} of the {what} `{name}` is one of no constant"
                )),
                None => Ok(()),
            }
        }
    }
}

fn num(rule: &Rule, value: &Num, depth: usize, reach: &Reach) -> Result<(), String> {
    if depth > MAX_NESTING {
        return Err(format!("nested more than {MAX_NESTING} deep"));
    }
    deeper(&reach.numbers, depth);
    match value {
        Num::Const(_) | Num::Pos | Num::Left | Num::Peek(_) | Num::Found => Ok(()),
        Num::Slot(index) if *index < rule.slots => Ok(()),
        Num::Slot(index) => Err(format!("slot {index} of {}", rule.slots)),
        Num::Bin(op, _, b) if op.takes_one() && **b != Num::Const(0) => {
            Err(format!("{op:?} of two numbers, it takes one"))
        }
        Num::Bin(_, a, b) => {
            num(rule, a, depth + 1, reach)?;
            num(rule, b, depth + 1, reach)
        }
    }
}
