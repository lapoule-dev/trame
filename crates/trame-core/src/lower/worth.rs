//! The computed instances that the plan works out itself.
//!
//! ```text
//! seq: [{id: low, type: u1}, {id: high, type: u1}]
//! instances: {both: {value: low | high << 8}}
//! ```
//!
//! What a description computes is worked out once a file is read, from the
//! fields that were found ([`crate::computed`]). A number that is made of the
//! fields of its own structure is worked out where that structure ends
//! instead, by the same code as what a plan decides with, and is recorded
//! beside them ([`Op::Worth`], [`Reading::Worth`]).
//!
//! It is the number that the description says, or none is recorded:
//!
//! - where it may not be there, under an `if` or for an element past the end
//!   of an array, a second number says whether it is, as for a value that a
//!   type gives back ([`Lowerer::handed`]);
//! - one that is made of a field or of an instance under an `if`, or of an
//!   instance that is read elsewhere, is left to what works out the others;
//! - one that 64 bits do not hold with a sign, by what the fields may be, is
//!   left to what works out the others, and so is one of which a part is
//!   refused.
//!
//! Nothing of what is read changes for it. The plan is written without these
//! numbers first, then with them, and each rule is held to what it was: one
//! that keeps more numbers than it may ([`MAX_KEPT`]), or that nests in itself
//! and goes deeper ([`Rule::depth`]), has none of its own. Where that takes
//! more steps than a try may ([`MAX_TRY`]), the plan has none at all.

use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use crate::computed::{Computes, Member, Number, computes};
use crate::expr::Expr;
use crate::model::hash::components;
use crate::model::{Enum, InstanceBody, Type};
use crate::plan::build::{case, num, set, slot, switch_or};
use crate::plan::{Num, Op, Rule};

use super::absent::{is_added, may_be_nothing};
use super::fields::nothing;
use super::paths::there;
use super::rules::MAX_KEPT;
use super::scope::Scope;
use super::which_copy;
use super::{Aside, Chosen, Instances, Lowered, Lowerer, MAX_TRY, Source, Worth, settled};

impl<'a> Computes<'a> for Lowerer<'a> {
    fn ty(&self, ty: usize) -> &'a Type {
        self.nodes[ty].ty
    }

    fn find_enum(&self, from: usize, path: &[String]) -> Option<&'a Enum> {
        Lowerer::find_enum(self, from, path)
    }

    /// The plan keeps one from where it is first asked for.
    fn is_settled(&self, _: usize, _: usize) -> bool {
        true
    }

    /// Nothing for what may not be there: a field or an instance under an
    /// `if`, a parameter that is handed one, and what is read elsewhere, which may be left out of a file. What
    /// is read by the number of one takes it for 0 where it is not there, and
    /// there is then no number to give.
    fn member(&self, ty: usize, name: &str) -> Option<Member> {
        let node = self.nodes[ty].ty;
        if let Some(index) = node.params.iter().position(|one| one.id == name) {
            return (!may_be_nothing(node, name)).then_some(Member::Param(index));
        }
        let named = |id: Option<&String>| id.is_some_and(|id| id == name);
        if let Some(place) = node.seq.iter().position(|one| named(one.id.as_ref())) {
            let always = node.seq[place].cond.is_none();
            return always.then_some(Member::Field(place));
        }
        let index = node.instances.iter().position(|one| one.id == name)?;
        match node.instances[index].body {
            InstanceBody::Value { cond: None, .. } => Some(Member::Value(index)),
            _ => None,
        }
    }
}

/// The computed instances of a type that are numbers made of its own fields,
/// each after those that it names.
type Computed<'a> = Rc<Vec<(usize, Number<'a>)>>;

/// What is known of the numbers that the plan records, from one pass to the
/// next. Where nothing is, none is recorded.
#[derive(Default)]
pub(super) struct Known<'a> {
    /// How deep each rule that nests in itself goes where no number is
    /// recorded, by its name. Nothing where none is to be recorded.
    depths: Option<Rc<HashMap<String, usize>>>,
    /// Those that are left to what works out the others, from the start.
    without: Instances,
    /// Those of each type.
    computed: HashMap<usize, Computed<'a>>,
    /// Those that could not be recorded.
    unsaid: Instances,
    /// The types whose rules took more than they did.
    over: HashSet<usize>,
    /// The fields of the plan that they are, in this pass.
    pub(super) ids: HashMap<(usize, usize), u32>,
}

impl Known<'_> {
    /// The same, when all else is to be learnt again.
    pub(super) fn again(&self) -> Self {
        Known {
            depths: self.depths.clone(),
            without: self.without.clone(),
            ..Known::default()
        }
    }

    /// Whether no rule takes more than it did.
    pub(super) fn fit(&self) -> bool {
        self.over.is_empty()
    }
}

/// The same plan with the numbers that it may record. Each of its rules is
/// held to what it was: where one keeps too many numbers or goes deeper, all
/// is written again with less, and the plan is the one that was given where
/// that is not enough.
pub(super) fn recorded(
    source: Source,
    chosen: &Chosen,
    (lowered, aside): (Lowered, Aside),
) -> (Lowered, Aside) {
    let rules: Vec<&Rule> = lowered.plan.rules.iter().collect();
    let depths = Some(Rc::new(depths(&rules)));
    let mut without = Instances::new();
    for _ in 0..2 {
        let known = Known {
            depths: depths.clone(),
            without: std::mem::take(&mut without),
            ..Known::default()
        };
        let Ok((mut lowerer, spoilt)) = settled(source, chosen, &mut { MAX_TRY }, known) else {
            break;
        };
        if lowerer.worths.fit() {
            return lowerer.finish(spoilt).unwrap_or((lowered, aside));
        }
        without = lowerer.worths_too_many();
    }
    (lowered, aside)
}

/// How deep each of the rules that nest in themselves goes, by its name.
fn depths(rules: &[&Rule]) -> HashMap<String, usize> {
    let calls = |rule: &&Rule| {
        let mut calls = Vec::new();
        rule.body.each(&mut |op| {
            if let Op::Call { rule, .. } = op {
                calls.push(*rule);
            }
        });
        calls
    };
    let calls: Vec<Vec<usize>> = rules.iter().map(calls).collect();
    let nests = |part: &Vec<usize>| part.len() > 1 || calls[part[0]].contains(&part[0]);
    let nested = components(&calls).into_iter().filter(nests).flatten();
    nested
        .map(|rule| (rules[rule].name.clone(), rules[rule].depth()))
        .collect()
}

impl<'a> Lowerer<'a> {
    /// Has the numbers recorded the next time everything is written, but
    /// for these, and each rule held to what it is now.
    pub(super) fn records_from_here(&mut self, without: Instances) {
        let rules: Vec<&Rule> = self.rules.iter().flatten().collect();
        self.worths.depths = Some(Rc::new(depths(&rules)));
        self.worths.without = without;
    }

    fn computed_by(&mut self, ty: usize) -> Computed<'a> {
        if let Some(known) = self.worths.computed.get(&ty) {
            return Rc::clone(known);
        }
        let mut found = computes(self, ty);
        let instances = &self.nodes[ty].ty.instances;
        found.retain(|(index, _)| {
            let id = &instances[*index].id;
            !is_added(id) && !which_copy::is_added(id)
        });
        let found = Rc::new(found);
        self.worths.computed.insert(ty, Rc::clone(&found));
        found
    }

    /// Works out and records the computed instances of the structure whose
    /// sequence was just written: this one.
    pub(super) fn worths(&mut self, scope: &mut Scope) {
        if self.worths.depths.is_none() {
            return;
        }
        let ty = scope.ty;
        let computed = self.computed_by(ty);
        // What a later one names is kept: it is worked out once.
        let instances = &self.nodes[ty].ty.instances;
        let mut named = HashSet::new();
        for (index, _) in computed.iter() {
            if let InstanceBody::Value { value, cond, .. } = &instances[*index].body {
                let mut left: Vec<&Expr> = [value].into_iter().chain(cond).collect();
                while let Some(part) = left.pop() {
                    left.extend(part.parts());
                    if let Expr::Name(name) = part {
                        named.insert(name.as_str());
                    }
                }
            }
        }
        for &(index, kind) in computed.iter() {
            let this = (ty, index);
            if self.worths.without.contains(&this) || self.worths.unsaid.contains(&this) {
                continue;
            }
            let id = instances[index].id.as_str();
            // What it needs may be refused: it is then not asked for again.
            let refused = std::mem::take(&mut self.refused);
            let slots = scope.slots;
            let recorded = self.records(scope, (index, kind), named.contains(id));
            let fits = scope.slots <= MAX_KEPT && self.refused.is_empty();
            if !(recorded && fits) {
                // Its slots are not among those that the rule takes: all is
                // written again without it.
                scope.slots = slots;
                self.worths.unsaid.insert(this);
                self.changed = true;
            }
            self.refused = refused;
        }
    }

    /// Notes the type of a rule that takes more than where nothing is
    /// recorded: it would be refused, or would nest less in itself.
    pub(super) fn held_to_what_it_was(&mut self, ty: usize, rule: &Rule) {
        let Some(depths) = &self.worths.depths else {
            return;
        };
        let was = depths.get(&rule.name);
        if rule.slots > MAX_KEPT || was.is_some_and(|was| rule.depth() > *was) {
            self.worths.over.insert(ty);
        }
    }

    /// Those of the types whose rules take more than they did.
    pub(super) fn worths_too_many(&mut self) -> Instances {
        let mut without = Instances::new();
        for ty in std::mem::take(&mut self.worths.over) {
            let computed = self.computed_by(ty);
            without.extend(computed.iter().map(|(index, _)| (ty, *index)));
        }
        without
    }

    /// Records one of them. Says whether it could.
    fn records(
        &mut self,
        scope: &mut Scope,
        (index, kind): (usize, Number<'a>),
        named: bool,
    ) -> bool {
        let ty = scope.ty;
        let id = &self.nodes[ty].ty.instances[index].id;
        let of = Expr::Name(id.clone());
        let (worth, names) = match kind {
            Number::Int => (Worth::Int, None),
            Number::Enum(names) => (Worth::Int, Some(names)),
            Number::Bool => (Worth::Bool, None),
            Number::Float => (Worth::Float, None),
        };
        if worth == Worth::Int && !self.span(scope, &of).signed() {
            return false;
        }
        let there = match &self.nodes[ty].ty.instances[index].body {
            InstanceBody::Value {
                cond: Some(cond), ..
            } => {
                let holds = self.handed(scope, ty, cond, cond);
                Some(both(self.is_there(scope, cond), holds))
            }
            _ => None,
        };
        let mut value = self.handed(scope, ty, &of, &of);
        let found = self.is_there(scope, &of);
        let there = there.map_or(found.clone(), |there| both(there, found));
        if named && !matches!(value, Num::Slot(_) | Num::Const(_)) {
            let kept = scope.borrow_for_long();
            scope.before.push(set(kept, value));
            value = slot(kept);
        }
        scope.worked.insert(index, (there.clone(), value.clone()));
        let field = self.field_of_worth((ty, index), worth, names);
        let record = Op::Worth { field, value };
        scope.before.push(match there {
            Num::Const(1) => record,
            there => switch_or(there, [case(0, nothing())], record),
        });
        true
    }

    /// Whether all that a value needs is there, once it is worked out.
    fn is_there(&mut self, scope: &mut Scope, value: &Expr) -> Num {
        let there = there(value.clone());
        self.handed(scope, scope.ty, &there, &there)
    }

    /// An instance that was worked out for those that follow it, and what it
    /// is.
    pub(super) fn worked(&mut self, scope: &mut Scope, index: usize) -> Option<Num> {
        let (there, value) = scope.worked.get(&index).cloned()?;
        if there != num(1) {
            scope.demand(there, Vec::new());
        }
        Some(value)
    }
}

/// Whether both of these hold, each 0 or 1.
fn both(one: Num, other: Num) -> Num {
    match (one, other) {
        (Num::Const(1), other) => other,
        (one, Num::Const(1)) => one,
        (one, other) => one & other,
    }
}
