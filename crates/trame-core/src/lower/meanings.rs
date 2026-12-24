//! What the pieces of a text mean, once everything is written: what each
//! structure holds, found from the operations of the plan.
//!
//! A piece that has a meaning ([`Meaning`]) is a value, and it has a name
//! only when the structure gives it one. So a structure of text may hold
//! names, or values without a name. The names are its members, and one that
//! may come several times is a list ([`Gathered::lists`]). One value without
//! a name is what the structure is ([`Gathered::value`]). Anything else says
//! nothing: values beside names, several values that nothing says are a
//! list, or one that may be missing. It is refused, by name, and so is a
//! meaning whose pieces are not what it needs: a map that is not written
//! two by two, a character that no number gives.
//!
//! What a rule may leave in the structure around it is worked out for each,
//! from the rules it calls, again until nothing changes: a set of counts of
//! values without a name (none, one, more by twos, more and odd), what kinds
//! they are, and each name with whether it may come several times. Each of
//! these only grows, so it ends; each look at a rule is counted among the
//! steps of the lowering.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use crate::model::{Constant, Meaning};
use crate::plan::{Op, Rule};

use super::{Lowerer, Reading, unsupported};

/// How a structure of a text is given, where its fields alone do not say
/// it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Gathered {
    /// It holds one value, without a name, and is that value.
    pub value: bool,
    /// The names that may come several times in it, sorted: each is the list
    /// of what has that name there, where the first one comes, and is not
    /// there when none does.
    pub lists: Vec<String>,
}

/// How many values without a name: a set of these.
mod count {
    pub const NONE: u8 = 1;
    pub const ONE: u8 = 2;
    pub const EVEN: u8 = 4;
    pub const ODD: u8 = 8;
    const EACH: [u8; 4] = [NONE, ONE, EVEN, ODD];

    /// So many, then so many more.
    pub fn then(first: u8, more: u8) -> u8 {
        let odd = |of: u8| of & (ONE | ODD) != 0;
        let both = |one: u8, two: u8| match (one, two) {
            (NONE, other) | (other, NONE) => other,
            _ if odd(one) == odd(two) => EVEN,
            _ => ODD,
        };
        let of = |set: u8| EACH.into_iter().filter(move |each| set & each != 0);
        of(first).fold(0, |all, one| {
            of(more).fold(all, |all, two| all | both(one, two))
        })
    }

    /// So many, any number of times.
    pub fn often(once: u8) -> u8 {
        let mut all = NONE;
        loop {
            let more = all | then(all, once);
            if more == all {
                return all;
            }
            all = more;
        }
    }
}

/// What the values without a name are: a set of these.
mod kind {
    /// Text that something stands for, whatever it is written as.
    pub const TEXT: u8 = 1;
    pub const CHAR: u8 = 2;
    pub const NUMBER: u8 = 4;
    pub const OTHER: u8 = 8;
}

/// What may be left in the structure around.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct Held {
    /// How many values without a name; empty for what never reads.
    values: u8,
    kinds: u8,
    /// The names, each with whether it may come several times.
    names: BTreeMap<u32, bool>,
}

impl Held {
    fn nothing() -> Held {
        Held {
            values: count::NONE,
            ..Held::default()
        }
    }

    /// This, then that.
    fn then(&mut self, more: &Held) {
        self.values = count::then(self.values, more.values);
        self.kinds |= more.kinds;
        for (&name, &several) in &more.names {
            let known = self.names.get(&name);
            let several = several || known.is_some();
            self.names.insert(name, several);
        }
    }

    /// This or that.
    fn or(&mut self, other: &Held) {
        self.values |= other.values;
        self.kinds |= other.kinds;
        for (&name, &several) in &other.names {
            *self.names.entry(name).or_insert(several) |= several;
        }
    }

    /// This, any number of times.
    fn often(&mut self) {
        self.values = count::often(self.values);
        self.names.values_mut().for_each(|several| *several = true);
    }
}

/// The name that stands for the instances of a structure.
const INSTANCE: u32 = u32::MAX;

/// What is known so far.
struct Known<'a> {
    /// Of each field, its name among the names, none when it has none.
    names: Vec<Option<u32>>,
    readings: Vec<&'a Reading>,
    /// What each rule leaves.
    rules: Vec<Held>,
    /// What each field holds.
    fields: Vec<Held>,
    /// How many operations were looked at.
    looked: usize,
}

impl Known<'_> {
    fn held(&mut self, op: &Op) -> Held {
        self.looked += 1;
        let mut held = Held::nothing();
        match op {
            Op::Seq(items) => items.iter().for_each(|item| {
                let more = self.held(item);
                self.looked += more.names.len();
                held.then(&more);
            }),
            Op::Choice(items) => {
                held = Held::default();
                items.iter().for_each(|item| held.or(&self.held(item)));
            }
            Op::Tried { ways, past } => {
                held = Held::default();
                (ways.iter().chain(&past[..])).for_each(|item| held.or(&self.held(item)));
            }
            Op::Switch { cases, default, .. } => {
                held = Held::default();
                cases
                    .iter()
                    .for_each(|case| held.or(&self.held(&case.body)));
                if let Some(default) = default {
                    held.or(&self.held(default));
                }
            }
            Op::Many { body, .. } | Op::Times { body, .. } => {
                held = self.held(body);
                held.often();
            }
            Op::Sub { body, .. }
            | Op::Open { body, .. }
            | Op::Also(body)
            | Op::At { body, .. }
            | Op::Decode { body, .. } => {
                held = self.held(body);
            }
            // Nothing that is read ahead is kept.
            Op::Ahead(_) | Op::Not(_) => {}
            Op::Call { rule, .. } => {
                held = self.rules.get(*rule).cloned().unwrap_or_default();
                self.looked += held.names.len();
            }
            Op::Field { field, body } => {
                let inside = self.held(body);
                let field = *field as usize;
                self.fields[field].or(&inside);
                match (self.names[field], self.readings[field]) {
                    (_, Reading::LeftOut(_)) => {}
                    (Some(name), _) => {
                        held.names.insert(name, false);
                    }
                    (None, reading) => {
                        held.values = count::ONE;
                        held.kinds = match reading {
                            Reading::Means(Meaning::Is(Constant::Str(_))) => kind::TEXT,
                            Reading::Means(Meaning::Char) => kind::CHAR,
                            Reading::Means(Meaning::Number { .. }) => kind::NUMBER,
                            _ => kind::OTHER,
                        };
                    }
                }
            }
            Op::Lit(_)
            | Op::Byte(_)
            | Op::Run { .. }
            | Op::Prim { .. }
            | Op::Skip(_)
            | Op::Make { .. }
            | Op::Let { .. }
            | Op::Again { .. }
            | Op::Check(_)
            | Op::End => {}
        }
        held
    }
}

/// The rules that a rule calls.
fn calls(op: &Op, found: &mut BTreeSet<usize>) {
    match op {
        Op::Seq(items) | Op::Choice(items) => items.iter().for_each(|item| calls(item, found)),
        Op::Switch { cases, default, .. } => {
            cases.iter().for_each(|case| calls(&case.body, found));
            if let Some(default) = default {
                calls(default, found);
            }
        }
        Op::Many { body, .. } | Op::Times { body, .. } | Op::Sub { body, .. } => calls(body, found),
        Op::Also(body) | Op::Field { body, .. } => calls(body, found),
        Op::At { body, .. } | Op::Decode { body, .. } => calls(body, found),
        Op::Call { rule, .. } => {
            found.insert(*rule);
        }
        _ => {}
    }
}

/// Why what a field holds cannot be given as its reading says, if it
/// cannot.
fn wrong(reading: &Reading, held: &Held) -> Option<&'static str> {
    let only = |kinds: u8| held.kinds & !kinds == 0;
    let counted = |counts: u8| held.values & !counts == 0;
    match reading {
        Reading::Structure if held.names.is_empty() => {
            let one = held.values == count::ONE;
            (!one && !counted(count::NONE)).then_some("text/values without a name")
        }
        Reading::Structure => {
            (!counted(count::NONE)).then_some("text/value without a name beside a name")
        }
        Reading::Means(_) if !held.names.is_empty() => {
            Some("text/name inside a piece that has a meaning")
        }
        Reading::Means(Meaning::List) => None,
        Reading::Means(Meaning::Map) => {
            let pairs = counted(count::NONE | count::EVEN);
            (!pairs).then_some("text/map whose pieces are not two by two")
        }
        Reading::Means(Meaning::Text) => {
            let text = only(kind::TEXT | kind::CHAR);
            (!text).then_some("text/value that is no text inside a text")
        }
        Reading::Means(Meaning::Char) => {
            let number = held.values == count::ONE && only(kind::NUMBER);
            (!number).then_some("text/character that is not one number")
        }
        Reading::Means(Meaning::Is(_) | Meaning::Number { .. }) => {
            (!counted(count::NONE)).then_some("text/value inside a constant or a number")
        }
        _ => None,
    }
}

impl Lowerer<'_> {
    /// How the structures of a text are given, the first one as `None` and
    /// the others as the fields they are. What cannot be is refused.
    pub(super) fn gather(&mut self) -> BTreeMap<Option<u32>, Gathered> {
        if !self.has_text() {
            return BTreeMap::new();
        }
        let mut numbers = HashMap::new();
        let mut names = Vec::new();
        for shape in &self.shapes {
            let next = numbers.len() as u32;
            let number = || *numbers.entry(shape.name.as_str()).or_insert(next);
            names.push((!shape.name.is_empty()).then(number));
        }
        let rules: Vec<&Rule> = self.rules.iter().flatten().collect();
        let mut known = Known {
            names,
            readings: self.shapes.iter().map(|shape| &shape.reading).collect(),
            rules: vec![Held::default(); rules.len()],
            fields: vec![Held::default(); self.shapes.len()],
            looked: 0,
        };
        // An instance is a name of its structure, the computed ones too,
        // which no operation says.
        let has = |ty: usize| !self.nodes[ty].ty.instances.is_empty();
        let with: BTreeSet<usize> = self
            .index
            .iter()
            .filter(|(key, _)| has(key.0))
            .map(|(_, &rule)| rule)
            .collect();
        let mut callers = vec![Vec::new(); rules.len()];
        for (caller, rule) in rules.iter().enumerate() {
            let mut called = BTreeSet::new();
            calls(&rule.body, &mut called);
            called
                .into_iter()
                .for_each(|rule| callers[rule].push(caller));
        }
        let mut left: Vec<usize> = (0..rules.len()).collect();
        let mut waits = vec![true; rules.len()];
        while let Some(rule) = left.pop()
            && known.looked <= self.left
        {
            waits[rule] = false;
            let mut held = known.held(&rules[rule].body);
            if with.contains(&rule) {
                held.names.insert(INSTANCE, false);
            }
            held.or(&known.rules[rule]);
            if held == known.rules[rule] {
                continue;
            }
            known.rules[rule] = held;
            for &caller in &callers[rule] {
                if !std::mem::replace(&mut waits[caller], true) {
                    left.push(caller);
                }
            }
        }
        let mut called = vec![""; numbers.len()];
        numbers
            .iter()
            .for_each(|(name, &number)| called[number as usize] = name);
        let given = |held: &Held| {
            let several = held.names.iter().filter(|(_, several)| **several);
            let name =
                |(&name, _): (&u32, _)| called.get(name as usize).map(|name| name.to_string());
            let mut lists: Vec<String> = several.filter_map(name).collect();
            lists.sort();
            let value = held.names.is_empty() && held.values == count::ONE;
            let gathered = Gathered { value, lists };
            (gathered != Gathered::default()).then_some(gathered)
        };
        let first = known
            .rules
            .first()
            .and_then(given)
            .map(|first| (None, first));
        let mut gathered: BTreeMap<_, _> = first.into_iter().collect();
        let mut refused = Vec::new();
        let first = known.rules.first().map(|held| (&Reading::Structure, held));
        if let Some(why) = first.and_then(|(reading, held)| wrong(reading, held)) {
            refused.push(unsupported(&rules[0].name, why));
        }
        for (field, held) in known.fields.iter().enumerate() {
            let reading = known.readings[field];
            if let Some(why) = wrong(reading, held) {
                refused.push(unsupported(&self.fields[field], why));
            }
            if let (Reading::Structure, Some(given)) = (reading, given(held)) {
                gathered.insert(Some(field as u32), given);
            }
        }
        let looked = known.looked;
        let at = self.nodes[self.roots[0]].path.clone();
        self.spend(&at, looked);
        self.refused.extend(refused);
        gathered
    }
}
