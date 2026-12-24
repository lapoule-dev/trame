//! The rules of a text, written again so that they cost less to run.
//!
//! A syntax is described by many small types: a value, a member, a member
//! after a comma, an escape. Each is a rule, and a rule is a call; and what
//! comes next is one of several, each tried in turn. A plan written by hand
//! has neither: it writes the small rules where they are read, and looks at
//! the next byte to know which alternative is the one. This does both, for
//! the rules of the types that are text, once everything is written:
//!
//! - a rule that is read in one place, or that is small, is written where it
//!   is read, with slots of its own there. One that reads itself, by
//!   whatever way, stays a rule at some point of that way, and so does one
//!   that decodes or makes bytes, or that hands them to a function;
//! - a choice whose alternatives do not start with the same bytes becomes a
//!   switch on the next byte, or on the one after when all start alike.
//!   What each alternative may start with is worked out from its
//!   operations; where nothing is known of it, it is tried for every byte.
//!
//! The plan reads the same files and finds the same fields. It takes fewer
//! steps and nests less deep, so a file that nests can go deeper before it
//! is an error. The work has a bound of its own ([`MOST`]): what is past it
//! is left as it was written.

use std::collections::{BTreeMap, BTreeSet};

use crate::plan::build::{byte, choice, set, switch_or};
use crate::plan::{ByteSet, Case, LEVEL_SLOTS, Num, Op, Rule};

use super::Lowerer;
use super::text::each;

/// How many operations are looked at, at most, to tighten one plan.
const MOST: usize = 1 << 20;

/// How many operations may be written again for a rule that is read in
/// several places.
const AGAIN: usize = 64;

/// How many operations a rule may have for another to be written in it, and
/// how deep they may nest.
const LARGE: usize = 1 << 10;
const DEEP: usize = 64;

/// How many cases a choice may become.
const CASES: usize = 16;

impl Lowerer<'_> {
    /// Tightens the rules of the types that are text.
    pub(super) fn tighten(&mut self) {
        let mut text = vec![false; self.rules.len()];
        for (key, &rule) in &self.index {
            text[rule] = self.is_of_text(key.0);
        }
        if !text.contains(&true) {
            return;
        }
        let rules = std::mem::take(&mut self.rules);
        let rules = tightened(rules.into_iter().flatten().collect(), &text);
        self.rules = rules.into_iter().map(Some).collect();
    }
}

/// These rules, of which those of text are written again. The first is still
/// the first, and those that nothing reads any more are gone.
fn tightened(mut rules: Vec<Rule>, text: &[bool]) -> Vec<Rule> {
    let mut looked = 0;
    inline(&mut rules, text, &mut looked);
    let mut look = Look::new(&rules, looked);
    for (rule, _) in rules.iter_mut().zip(text).filter(|(_, text)| **text) {
        each(&mut rule.body, &mut |op| look.switched(op));
        each(&mut rule.body, &mut flat);
    }
    reached(rules)
}

/// How many operations there are in one, itself included.
fn size(op: &Op) -> usize {
    1 + match op {
        Op::Seq(items) | Op::Choice(items) => items.iter().map(size).sum(),
        Op::Many { body, .. } | Op::Times { body, .. } | Op::Sub { body, .. } => size(body),
        Op::Ahead(body) | Op::Not(body) | Op::Also(body) => size(body),
        Op::Field { body, .. } | Op::At { body, .. } | Op::Decode { body, .. } => size(body),
        Op::Open { body, .. } => size(body),
        Op::Switch { cases, default, .. } => {
            let cases: usize = cases.iter().map(|case| size(&case.body)).sum();
            cases + default.as_deref().map_or(0, size)
        }
        Op::Tried { ways, past } => ways.iter().chain(&past[..]).map(size).sum(),
        _ => 0,
    }
}

/// Calls `on` for each call in an operation.
pub(super) fn calls(op: &Op, on: &mut impl FnMut(usize)) {
    match op {
        Op::Seq(items) | Op::Choice(items) => items.iter().for_each(|item| calls(item, on)),
        Op::Many { body, .. } | Op::Times { body, .. } | Op::Sub { body, .. } => calls(body, on),
        Op::Ahead(body) | Op::Not(body) | Op::Also(body) => calls(body, on),
        Op::Field { body, .. } | Op::At { body, .. } | Op::Decode { body, .. } => calls(body, on),
        Op::Switch { cases, default, .. } => {
            cases.iter().for_each(|case| calls(&case.body, on));
            if let Some(default) = default {
                calls(default, on);
            }
        }
        Op::Tried { ways, past } => {
            (ways.iter().chain(&past[..])).for_each(|item| calls(item, on));
        }
        Op::Open { rule, body, .. } => {
            on(*rule);
            calls(body, on);
        }
        Op::Call { rule, .. } | Op::Again { rule, .. } => on(*rule),
        _ => {}
    }
}

/// Whether an operation holds one that reads or gives other bytes than those
/// of the text. An instance of a type of text may, and a type that a
/// function reads does. A rule that says what it reads stays a rule, as they
/// do.
fn decodes(op: &Op) -> bool {
    match op {
        Op::Decode { .. } | Op::Make { .. } | Op::Open { .. } => true,
        Op::Seq(items) | Op::Choice(items) => items.iter().any(decodes),
        Op::Many { body, .. } | Op::Times { body, .. } | Op::Sub { body, .. } => decodes(body),
        Op::Ahead(body) | Op::Not(body) | Op::Also(body) => decodes(body),
        Op::Field { body, .. } | Op::At { body, .. } => decodes(body),
        Op::Switch { cases, default, .. } => {
            let default = default.as_deref().is_some_and(decodes);
            default || cases.iter().any(|case| decodes(&case.body))
        }
        Op::Tried { ways, past } => ways.iter().chain(&past[..]).any(decodes),
        _ => false,
    }
}

/// Writes rules where they are read: the smallest first, as long as one can
/// be. One that cannot be once never can again: what reads it only grows.
fn inline(rules: &mut [Rule], text: &[bool], looked: &mut usize) {
    let mut sizes: Vec<usize> = rules.iter().map(|rule| size(&rule.body)).collect();
    let mut deep: Vec<usize> = rules.iter().map(|rule| rule.body.nesting()).collect();
    *looked += sizes.iter().sum::<usize>();
    // Who calls each, with how many calls it has of it.
    let mut callers = vec![BTreeMap::<usize, usize>::new(); rules.len()];
    for (caller, rule) in rules.iter().enumerate() {
        let on = &mut |called: usize| *callers[called].entry(caller).or_default() += 1;
        calls(&rule.body, on);
    }
    let mut left: BTreeSet<(usize, usize)> = (1..rules.len())
        .filter(|&rule| text[rule] && !decodes(&rules[rule].body))
        .map(|rule| (sizes[rule], rule))
        .collect();
    while let Some((_, next)) = left.pop_first()
        && *looked <= MOST
    {
        let by = std::mem::take(&mut callers[next]);
        let times: usize = by.values().sum();
        let small = sizes[next] * times.saturating_sub(1) <= AGAIN;
        let fits = |(&caller, times): (&usize, &usize)| {
            text[caller]
                && caller != next
                && rules[caller].slots + times * rules[next].slots <= LEVEL_SLOTS
                && sizes[caller] + times * sizes[next] <= LARGE
                && deep[caller] + deep[next] <= DEEP
        };
        if by.is_empty() || !small || !by.iter().all(fits) {
            callers[next] = by;
            continue;
        }
        // Nothing calls it any more: what it calls is called where it is
        // written.
        let called = Rule {
            body: std::mem::replace(&mut rules[next].body, Op::End),
            ..rules[next].clone()
        };
        calls(&called.body, &mut |rule| {
            callers[rule].remove(&next);
            for (&caller, times) in &by {
                *callers[rule].entry(caller).or_default() += times;
            }
        });
        for caller in by.into_keys() {
            let rule = &mut rules[caller];
            let mut slots = rule.slots;
            let mut write = |op: &mut Op| {
                if let Op::Call { rule, args, into } = op
                    && *rule == next
                {
                    *op = written(&called, slots, args, into);
                    slots += called.slots;
                }
            };
            each(&mut rule.body, &mut write);
            rule.slots = slots;
            let known = left.remove(&(sizes[caller], caller));
            sizes[caller] = size(&rule.body);
            deep[caller] = rule.body.nesting();
            if known {
                left.insert((sizes[caller], caller));
            }
            *looked += sizes[caller];
        }
    }
}

/// What a rule does, written where it is called, with the slots from
/// `first` on as its own.
fn written(rule: &Rule, first: usize, args: &[Num], into: &[Option<usize>]) -> Op {
    let mut ops = Vec::new();
    for slot in 0..rule.slots {
        let given = args.get(slot).cloned();
        ops.push(set(first + slot, given.unwrap_or(Num::Const(0))));
    }
    let mut body = rule.body.clone();
    each(&mut body, &mut |op| moved(op, first));
    match body {
        Op::Seq(items) => ops.extend(items),
        body => ops.push(body),
    }
    for (give, into) in rule.gives.iter().zip(into) {
        let mut give = give.clone();
        number(&mut give, first);
        ops.extend(into.map(|into| set(into, give)));
    }
    match ops.len() {
        1 => ops.remove(0),
        _ => Op::Seq(ops),
    }
}

/// Operations in a row that are in a row, as one row.
fn flat(op: &mut Op) {
    if let Op::Seq(items) = op {
        let mut all = Vec::new();
        for item in std::mem::take(items) {
            match item {
                Op::Seq(inside) => all.extend(inside),
                item => all.push(item),
            }
        }
        *op = match all.len() {
            1 => all.remove(0),
            _ => Op::Seq(all),
        };
    }
}

/// Counts the slots of one operation from `first` on.
fn moved(op: &mut Op, first: usize) {
    match op {
        Op::Times { count: num, .. }
        | Op::Skip(num)
        | Op::Sub { len: num, .. }
        | Op::Switch { on: num, .. }
        | Op::Check(num) => number(num, first),
        Op::At { pos, end, .. } => {
            number(pos, first);
            number(end, first);
        }
        Op::Prim { into, .. } => *into = into.map(|slot| slot + first),
        Op::Let { slot, value } => {
            *slot += first;
            number(value, first);
        }
        Op::Call { args, into, .. } => {
            args.iter_mut().for_each(|arg| number(arg, first));
            into.iter_mut().flatten().for_each(|slot| *slot += first);
        }
        Op::Again { numbers, into, .. } => {
            numbers.iter_mut().for_each(|value| number(value, first));
            *into += first;
        }
        // A rule that has one is never moved.
        Op::Decode { .. }
        | Op::Open { .. }
        | Op::Make { .. }
        | Op::Seq(_)
        | Op::Choice(_)
        | Op::Tried { .. }
        | Op::Many { .. }
        | Op::Lit(_)
        | Op::Byte(_)
        | Op::Run { .. }
        | Op::Ahead(_)
        | Op::Not(_)
        | Op::Also(_)
        | Op::Field { .. }
        | Op::End => {}
    }
}

fn number(num: &mut Num, first: usize) {
    match num {
        Num::Slot(slot) => *slot += first,
        Num::Bin(_, a, b) => {
            number(a, first);
            number(b, first);
        }
        Num::Const(_) | Num::Pos | Num::Left | Num::Peek(_) | Num::Found => {}
    }
}

/// The rules that the first one reaches, in their order.
fn reached(mut rules: Vec<Rule>) -> Vec<Rule> {
    let mut now = vec![None; rules.len()];
    let mut left = vec![0];
    while let Some(rule) = left.pop() {
        if now[rule].is_none() {
            now[rule] = Some(0);
            calls(&rules[rule].body, &mut |called| left.push(called));
        }
    }
    for (next, place) in now.iter_mut().flatten().enumerate() {
        *place = next;
    }
    let mut at = 0;
    rules.retain(|_| (now[at].is_some(), at += 1).0);
    for rule in &mut rules {
        each(&mut rule.body, &mut |op| {
            if let Op::Call { rule, .. } | Op::Open { rule, .. } | Op::Again { rule, .. } = op {
                *rule = now[*rule].unwrap_or_default();
            }
        });
    }
    rules
}

/// How many bytes ahead are looked at.
const AHEAD: usize = 2;

/// What is known of the bytes that something reads first.
#[derive(Clone, Copy)]
struct Start {
    /// What each of the first bytes may be, when it is there.
    sets: [ByteSet; AHEAD],
    /// How many bytes it needs to be there.
    needs: usize,
    /// How far it has moved, as long as that is one number.
    at: Option<usize>,
}

const ANY: ByteSet = ByteSet::EMPTY.inverted();

impl Start {
    const NOTHING: Start = Start {
        sets: [ANY; AHEAD],
        needs: 0,
        at: Some(0),
    };

    /// What is known of what was not looked at.
    const UNKNOWN: Start = Start {
        at: None,
        ..Start::NOTHING
    };

    /// This, then what starts as `next` does.
    fn then(&mut self, next: Start) {
        let Some(at) = self.at else { return };
        for ahead in 0..next.needs {
            self.seen(at + ahead, next.sets[ahead]);
        }
        self.at = next.at.map(|moved| at + moved);
    }

    /// The next byte is one of a set.
    fn one(&mut self, set: ByteSet) {
        if let Some(at) = self.at {
            self.seen(at, set);
            self.at = Some(at + 1);
        }
    }

    fn seen(&mut self, at: usize, set: ByteSet) {
        if let Some(known) = self.sets.get_mut(at) {
            *known = both(*known, set);
            self.needs = self.needs.max(at + 1);
        }
    }

    /// Whether nothing more can be learnt.
    fn known(&self) -> bool {
        self.at.is_none_or(|at| at >= AHEAD)
    }

    /// This or that.
    fn or(self, other: Start) -> Start {
        let set = |at: usize| match at < self.needs.min(other.needs) {
            true => either(self.sets[at], other.sets[at]),
            false => ANY,
        };
        Start {
            sets: std::array::from_fn(set),
            needs: self.needs.min(other.needs),
            at: self.at.filter(|_| self.at == other.at),
        }
    }
}

fn both(one: ByteSet, two: ByteSet) -> ByteSet {
    either(one.inverted(), two.inverted()).inverted()
}

fn either(one: ByteSet, two: ByteSet) -> ByteSet {
    let bytes: Vec<u8> = (0..=255).filter(|&byte| two.has(byte)).collect();
    one.and_bytes(&bytes)
}

/// How many ways through an operation are followed apart.
const WAYS: usize = 8;

/// How many times what the rules start with is worked out again from what
/// the rules they call were found to start with: so many calls, one in the
/// other, are seen through.
const ROUNDS: usize = 3;

/// What looks for the bytes that operations start with.
struct Look {
    /// What each rule starts with, whatever it is given.
    rules: Vec<Start>,
    looked: usize,
}

impl Look {
    fn new(rules: &[Rule], looked: usize) -> Look {
        let unknown = vec![Start::UNKNOWN; rules.len()];
        let mut look = Look {
            rules: unknown,
            looked,
        };
        for _ in 0..ROUNDS {
            let first = |rule: &Rule| {
                let ways = look.starts(&rule.body, Start::NOTHING);
                ways.into_iter().reduce(Start::or).unwrap_or(Start::UNKNOWN)
            };
            look.rules = rules.iter().map(first).collect();
        }
        look
    }

    /// What an operation says of the bytes it starts with, after `start`: one
    /// for each way through its choices.
    fn starts(&mut self, op: &Op, mut start: Start) -> Vec<Start> {
        self.looked += 1;
        if start.known() || self.looked > MOST {
            start.at = None;
            return vec![start];
        }
        match op {
            Op::Seq(items) => {
                let mut ways = vec![start];
                for item in items {
                    if ways.iter().all(Start::known) {
                        break;
                    }
                    let more = |way: Start| self.starts(item, way);
                    ways = few(ways.into_iter().flat_map(more).collect());
                }
                return ways;
            }
            Op::Choice(items) => {
                let ways = items.iter().flat_map(|item| self.starts(item, start));
                return few(ways.collect());
            }
            Op::Switch { cases, default, .. } => {
                let bodies = cases.iter().map(|case| &case.body);
                let bodies = bodies.chain(default.as_deref());
                let ways = bodies.flat_map(|body| self.starts(body, start));
                return few(ways.collect());
            }
            Op::Field { body, .. } => return self.starts(body, start),
            Op::Many { min, body } if *min > 0 => {
                let mut ways = self.starts(body, start);
                ways.iter_mut().for_each(|way| way.at = None);
                return ways;
            }
            Op::Sub { len, body } => {
                let mut ways = self.starts(body, start);
                let after = match (len, start.at) {
                    (Num::Const(len), Some(from)) => {
                        usize::try_from(*len).ok().map(|len| from + len)
                    }
                    _ => None,
                };
                ways.iter_mut().for_each(|way| way.at = after);
                return ways;
            }
            Op::Ahead(body) => {
                let mut ways = self.starts(body, start);
                ways.iter_mut().for_each(|way| way.at = start.at);
                return ways;
            }
            Op::Lit(bytes) => bytes
                .iter()
                .for_each(|&byte| start.one(ByteSet::of(&[byte]))),
            Op::Byte(set) => start.one(*set),
            Op::Run { set, min } => {
                (0..AHEAD.min(*min as usize)).for_each(|_| start.one(*set));
                start.at = None;
            }
            Op::Not(body) => {
                // Where one byte must not be, it is another or none.
                if let (Op::Byte(set), Some(at)) = (&**body, start.at)
                    && let Some(known) = start.sets.get_mut(at)
                {
                    *known = both(*known, set.inverted());
                }
            }
            Op::Let { .. } | Op::Check(_) | Op::Make { .. } | Op::Again { .. } => {}
            Op::Open { body, .. } => return self.starts(body, start),
            Op::Call { rule, .. } => start.then(self.rules[*rule]),
            Op::Many { .. }
            | Op::Prim { .. }
            | Op::Skip(_)
            | Op::Times { .. }
            | Op::Also(_)
            | Op::At { .. }
            | Op::Decode { .. }
            | Op::Tried { .. }
            | Op::End => start.at = None,
        }
        vec![start]
    }

    /// A choice as a switch on a byte ahead, when that says more than trying.
    fn switched(&mut self, op: &mut Op) {
        let Op::Choice(items) = op else { return };
        let mut all = Vec::new();
        for item in items.iter() {
            let ways = self.starts(item, Start::NOTHING);
            all.extend(ways.into_iter().reduce(Start::or));
        }
        if self.looked > MOST || all.len() != items.len() || items.len() < 2 {
            return;
        }
        let needs = all.iter().map(|start| start.needs).min().unwrap_or(0);
        let found = (0..needs).find_map(|at| by_byte(items, &all, at));
        if let Some(found) = found {
            *op = found;
        }
    }
}

/// These ways, as one when they are many.
fn few(ways: Vec<Start>) -> Vec<Start> {
    match ways.len() > WAYS {
        true => ways.into_iter().reduce(Start::or).into_iter().collect(),
        false => ways,
    }
}

fn by_byte(items: &[Op], all: &[Start], at: usize) -> Option<Op> {
    // The alternatives that may start with each byte, byte after byte: the
    // same ones for all the bytes of a range.
    let mut ranges: Vec<(u8, u8, Vec<usize>)> = Vec::new();
    for byte in 0..=255u8 {
        let may = |&item: &usize| all[item].sets[at].has(byte);
        let may: Vec<usize> = (0..items.len()).filter(may).collect();
        match ranges.last_mut() {
            Some((_, last, known)) if *known == may => *last = byte,
            _ => ranges.push((byte, byte, may)),
        }
    }
    let most = ranges.iter().map(|(.., may)| may.len()).max()?;
    if most == items.len() {
        return None;
    }
    // Bytes that start nothing: they fail, and say what may start there.
    // An alternative that says it itself as soon, or that starts in too
    // many ranges to be written in each, is tried instead.
    let count = |of: &Vec<usize>| ranges.iter().filter(|(.., may)| may == of).count();
    let some = ranges.iter().filter(|(.., may)| !may.is_empty());
    let (_, _, widest) = some.clone().max_by_key(|(.., may)| count(may))?;
    let one = |may: &Vec<usize>| {
        let mut taken: Vec<Op> = may.iter().map(|&item| items[item].clone()).collect();
        match taken.len() {
            1 => taken.remove(0),
            _ => choice(taken),
        }
    };
    let plain = |may: &Vec<usize>| matches!(may[..], [item] if matches!(items[item], Op::Run { .. } | Op::Byte(_)));
    let rest = (count(widest) > 3 || plain(widest)).then_some(widest);
    let cases: Vec<Case> = some
        .filter(|(.., may)| Some(may) != rest)
        .map(|(lo, hi, may)| Case {
            lo: i64::from(*lo),
            hi: i64::from(*hi),
            body: one(may),
        })
        .collect();
    if cases.len() > CASES {
        return None;
    }
    let default = match rest {
        Some(rest) => one(rest),
        None => {
            let set = |at: usize| all.iter().map(|start| start.sets[at]).reduce(either);
            let sets: Option<Vec<ByteSet>> = (0..=at).map(set).collect();
            let mut bytes: Vec<Op> = sets?.into_iter().map(byte).collect();
            match bytes.len() {
                1 => bytes.remove(0),
                _ => Op::Seq(bytes),
            }
        }
    };
    Some(switch_or(Num::Peek(at as u32), cases, default))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::plan::build::{
        ahead, call_into, check, decimal, decode, end, field, lit, make, many, not, num, seq, slot,
        sub,
    };
    use crate::plan::{Decoder, Error, Plan, run_bounded};

    /// Numbers that follow from a seed.
    struct Rng(u64);

    impl Rng {
        fn below(&mut self, bound: usize) -> usize {
            self.0 ^= self.0 << 13;
            self.0 ^= self.0 >> 7;
            self.0 ^= self.0 << 17;
            (self.0 >> 11) as usize % bound
        }
    }

    const FIELDS: usize = 4;
    const SLOTS: usize = 2;

    /// A set of `a`, `b` and `c`, never empty.
    fn some_bytes(rng: &mut Rng) -> ByteSet {
        let which = 1 + rng.below(7);
        let bytes = (0..3u8).filter(|bit| which >> bit & 1 == 1);
        ByteSet::of(&bytes.map(|bit| b'a' + bit).collect::<Vec<u8>>())
    }

    /// An operation that text is made of, in one of `rules` rules.
    fn some_op(rng: &mut Rng, rules: usize, deep: usize) -> Op {
        let several = |rng: &mut Rng, least: usize| -> Vec<Op> {
            let count = least + rng.below(3);
            (0..count).map(|_| some_op(rng, rules, deep - 1)).collect()
        };
        if deep == 0 || rng.below(4) == 0 {
            return match rng.below(6) {
                0 => Op::Lit(
                    (0..rng.below(3))
                        .map(|_| b'a' + rng.below(3) as u8)
                        .collect(),
                ),
                1 => Op::Byte(some_bytes(rng)),
                2 => Op::Run {
                    set: some_bytes(rng),
                    min: rng.below(3) as u32,
                },
                3 => set(rng.below(SLOTS), slot(rng.below(SLOTS)) + 1),
                4 => check(slot(rng.below(SLOTS)).below(2)),
                _ => end(),
            };
        }
        match rng.below(10) {
            0..=2 => Op::Seq(several(rng, 0)),
            3 => choice(several(rng, 1)),
            // Alternatives that each start with a byte, or two, or are a
            // rule.
            4 | 5 => {
                let start = |rng: &mut Rng, op: Op| {
                    let first = Op::Byte(some_bytes(rng));
                    match rng.below(4) {
                        0 => seq([field(0, first), op]),
                        1 => seq([lit(b"a"), first, op]),
                        2 => seq([ahead(first), op]),
                        _ => call_into(1 + rng.below(rules - 1), [num(0)], [None]),
                    }
                };
                let all = several(rng, 2);
                choice(
                    all.into_iter()
                        .map(|op| start(rng, op))
                        .collect::<Vec<Op>>(),
                )
            }
            6 => {
                let body = some_op(rng, rules, deep - 1);
                let count = num(rng.below(3) as i64);
                match rng.below(6) {
                    0 => ahead(body),
                    1 => not(body),
                    2 => Op::Many {
                        min: rng.below(2) as u32,
                        body: Box::new(body),
                    },
                    3 => Op::Times {
                        count,
                        body: Box::new(body),
                    },
                    4 => Op::Sub {
                        len: count,
                        body: Box::new(body),
                    },
                    _ => many(body),
                }
            }
            7 => field(rng.below(FIELDS) as u32, some_op(rng, rules, deep - 1)),
            _ => {
                // What reads itself takes a byte first, most often.
                let args = [slot(rng.below(SLOTS))];
                let into = rng.below(SLOTS);
                let into = [(rng.below(2) == 0).then_some(into)];
                let call = call_into(1 + rng.below(rules - 1), args, into);
                match rng.below(3) {
                    0 => call,
                    _ => seq([Op::Byte(some_bytes(rng)), call]),
                }
            }
        }
    }

    fn some_plan(rng: &mut Rng) -> Plan {
        let count = 2 + rng.below(4);
        let rules = (0..count).map(|at| Rule {
            name: format!("rule {at}"),
            params: usize::from(at > 0),
            slots: SLOTS,
            body: match rng.below(2) {
                0 => some_op(rng, count, 3),
                _ => seq([Op::Byte(some_bytes(rng)), some_op(rng, count, 2)]),
            },
            gives: match at {
                0 => Vec::new(),
                _ => vec![slot(rng.below(SLOTS)) + 1],
            },
        });
        Plan {
            rules: rules.collect(),
            fields: (0..FIELDS).map(|field| format!("field {field}")).collect(),
        }
    }

    /// Every text of `a`, `b` and `c` up to five long, and one with a byte
    /// that no plan has.
    fn inputs() -> Vec<Vec<u8>> {
        let mut all = vec![Vec::new()];
        let mut from = 0;
        for _ in 0..5 {
            let to = all.len();
            for at in from..to {
                for byte in b"abc" {
                    let mut more: Vec<u8> = all[at].clone();
                    more.push(*byte);
                    all.push(more);
                }
            }
            from = to;
        }
        all.push(b"ab\xffc".to_vec());
        all
    }

    /// Seed 1, 1000 plans on 365 texts: each reads the same, and finds the
    /// same fields, as before it was written again.
    #[test]
    fn a_plan_written_again_reads_the_same() {
        let (mut rng, inputs) = (Rng(1), inputs());
        let (mut matched, mut not, mut fewer, mut switches) = (0, 0, 0, 0);
        for _ in 0..1000 {
            let plan = some_plan(&mut rng);
            assert_eq!(plan.check(), Ok(()));
            // At times one of them is not of a text.
            let text: Vec<bool> = plan.rules.iter().map(|_| rng.below(8) > 0).collect();
            let again = Plan {
                rules: tightened(plan.rules.clone(), &text),
                fields: plan.fields.clone(),
            };
            assert_eq!(again.check(), Ok(()), "{plan:?}");
            fewer += usize::from(again.rules.len() < plan.rules.len());
            for rule in &again.rules {
                let on = |op: &Op| matches!(op, Op::Switch { .. });
                let mut body = rule.body.clone();
                each(&mut body, &mut |op| switches += usize::from(on(op)));
            }
            for input in &inputs {
                // One that nests or goes on without end is stopped, at
                // another place at times.
                let (Ok(before), ..) = run_bounded(&plan, input, 10_000) else {
                    continue;
                };
                let (after, ..) = run_bounded(&again, input, 100_000);
                assert!(
                    after.as_ref() == Ok(&before),
                    "{input:?}\n{plan:?}\n{again:?}\n{before:?}\n{after:?}"
                );
                match before {
                    Some(_) => matched += 1,
                    None => not += 1,
                }
            }
        }
        assert_eq!(
            (matched, not, fewer, switches),
            (163_480, 196_140, 920, 309)
        );
    }

    /// A plan of these bodies, none of which has a slot.
    fn plan_of(bodies: impl IntoIterator<Item = Op>) -> Plan {
        let rules = bodies.into_iter().enumerate().map(|(at, body)| Rule {
            name: format!("rule {at}"),
            params: 0,
            slots: 0,
            body,
            gives: Vec::new(),
        });
        Plan {
            rules: rules.collect(),
            fields: Vec::new(),
        }
    }

    fn all_tightened(plan: &Plan) -> Plan {
        let again = Plan {
            rules: tightened(plan.rules.clone(), &vec![true; plan.rules.len()]),
            fields: Vec::new(),
        };
        assert_eq!(again.check(), Ok(()));
        again
    }

    /// Its numbers would have to be moved with it, and are not.
    #[test]
    fn a_rule_that_decodes_or_makes_bytes_stays_one() {
        let key = decode(Decoder::Xor(slot(0)), lit(b"ab"));
        let digits = seq([
            make([decimal(slot(0))], [], 1, 2),
            check(slot(2).is(1)),
            lit(b"."),
        ]);
        let of_one = |body: Op| Rule {
            name: "one".into(),
            params: 1,
            slots: 3,
            body: Op::Seq(vec![body]),
            gives: Vec::new(),
        };
        let first = Rule {
            params: 0,
            slots: 1,
            body: seq([
                set(0, num(9)),
                sub(num(2), call_into(1, [num(0x20)], [])),
                call_into(2, [num(7)], []),
                call_into(3, [num(7)], []),
            ]),
            ..of_one(end())
        };
        let cased = choice([lit(b"!"), key]);
        let rules = vec![first, of_one(cased), of_one(digits), of_one(lit(b"-"))];
        let plan = Plan {
            rules,
            fields: Vec::new(),
        };
        assert_eq!(plan.check(), Ok(()));
        let again = all_tightened(&plan);
        // The last one is written where it is read.
        assert_eq!(again.rules.len(), 3);
        for (input, matches) in [("AB.-", true), ("ab.-", false), ("AB-", false)] {
            for plan in [&plan, &again] {
                let read = run_bounded(plan, input.as_bytes(), 100).0.unwrap();
                assert_eq!(read.is_some(), matches, "{input}");
            }
        }
    }

    /// Its slots start again each time it is read, it is given what it is
    /// called with, and what it gives is given.
    #[test]
    fn what_a_rule_keeps_is_its_own_where_it_is_written() {
        // Counts the bytes in a slot of the first rule, which another slot
        // of its own would count wrong were it the same one, or kept.
        let count = seq([
            many(call_into(1, [slot(0)], [Some(0)])),
            check(slot(0).is(3)),
        ]);
        let one = seq([
            check(slot(1).is(0)),
            lit(b"a"),
            set(1, 7),
            set(0, slot(0) + 1),
        ]);
        let plan = Plan {
            rules: vec![
                Rule {
                    name: "count".into(),
                    params: 0,
                    slots: 1,
                    body: count,
                    gives: Vec::new(),
                },
                Rule {
                    name: "one".into(),
                    params: 1,
                    slots: 2,
                    body: one,
                    gives: vec![slot(0)],
                },
            ],
            fields: Vec::new(),
        };
        let again = all_tightened(&plan);
        assert_eq!((plan.rules.len(), again.rules.len()), (2, 1));
        for (input, reads) in [("aa", false), ("aaa", true), ("aaaa", false)] {
            for plan in [&plan, &again] {
                let read = run_bounded(plan, input.as_bytes(), 1000).0.unwrap();
                assert_eq!(read.is_some(), reads, "{input}");
            }
        }
    }

    #[test]
    fn what_is_written_again_has_a_bound() {
        let call = |rule| call_into(rule, [], []);
        // Each rule reads the next one twice: written out, 2^40 bytes.
        let twice = (1..=40).map(|next| seq([call(next), call(next)]));
        let twice = plan_of(twice.chain([lit(b"a")]));
        let again = all_tightened(&twice);
        let sizes: Vec<usize> = again.rules.iter().map(|rule| size(&rule.body)).collect();
        assert_eq!((sizes.len(), sizes.iter().sum::<usize>()), (8, 264));
        // Three rules that each read 900 small ones: a rule is looked at
        // each time one is written in it, and that ends before the last.
        let wide = |rule: usize| Op::Seq((0..900).map(|at| call(4 + rule * 900 + at)).collect());
        let wide = [seq([call(1), call(2), call(3)]), wide(0), wide(1), wide(2)];
        let wide = plan_of(wide.into_iter().chain((0..2700).map(|_| lit(b"a"))));
        assert_eq!(all_tightened(&wide).rules.len(), 1546);
        // One rule that reads 500 others once, and would hold all of them.
        let one = Op::Seq((1..=500).map(call).collect());
        let three = || seq([lit(b"a"), lit(b"b"), lit(b"c")]);
        let one = plan_of([one].into_iter().chain((0..500).map(|_| three())));
        let again = all_tightened(&one);
        assert_eq!(again.rules.len(), 327);
        assert!(size(&again.rules[0].body) <= LARGE);
        // A line of rules, longer than a rule may nest.
        let long = (1..5000).map(|next| seq([lit(b"a"), call(next)]));
        let long = plan_of(long.chain([end()]));
        let again = all_tightened(&long);
        assert_eq!(again.rules.len(), 81);
        // Few enough to be run, and too many operations for one rule.
        let some = (1..900).map(|next| seq([lit(b"a"), call(next)]));
        let some = plan_of(some.chain([end()]));
        let again = all_tightened(&some);
        assert_eq!(again.rules.len(), 15);
        assert!(again.rules.iter().all(|rule| size(&rule.body) <= LARGE));
        assert!(again.rules.iter().all(|rule| rule.body.nesting() <= DEEP));
        let input = [b'a'; 899];
        let read = |plan: &Plan| run_bounded(plan, &input, 100_000).0;
        assert_eq!(read(&some), Err(Error::TooDeep));
        assert_eq!(
            read(&again).map(|read| read.map(|read| read.end)),
            Ok(Some(899))
        );
    }
}
