//! An element of a list that the rule being written does not have: one that
//! another structure computes (`header.sizes[kind]`), one inside an element
//! of an array (`blocks[1].sizes[0]`), or one that a type is handed
//! (`sizes[kind]`, where `sizes` is a parameter).
//!
//! A plan has no list. Whoever has one is asked for one number of it, by an
//! expression, and no more than that expression says which one:
//!
//! - An element at a place that is written is asked for as any value of the
//!   structure that computes the list. A structure that is an element of an
//!   array gives it when it is read again, as it gives its fields.
//! - Which one an element is that is at a place worked out here, only the
//!   rule that works the place out can tell. How many elements the list has
//!   is known from the description: each of them is asked for, and the one
//!   at that place is taken here, as of a list that is written here. That is
//!   a number handed over for each element, but for those that the
//!   description writes out, which are the same wherever they are read.
//! - Of a list that a type is handed, a place may be a number that whoever
//!   hands the list has as well: one of `_root` or of `_parent`, another
//!   parameter, and what is worked out of those. The element is then taken
//!   there, whatever the list is, and is one number that is handed. At any
//!   other place, each element is asked for as above: how many there are is
//!   known when every field that hands a list says it.
//!
//! What no description says is how many elements an array has that is read to
//! the end of a stream or as many times as a field says: the type which is
//! handed it goes through what is written down of it (`handed_arrays`).

use crate::expr::Expr;
use crate::model::{Attr, Repeat, What};
use crate::plan::Num;
use crate::plan::build::num;

use super::Lowerer;
use super::arrays::{Array, Pick, Stage, is_before};
use super::casts::seen;
use super::fields::sort;
use super::names::Found;
use super::params::undeclared;
use super::parents::put;
use super::paths::{anchor, chain, mentions, named_in, past_its_stream, strip};
use super::refusals::NEVER;
use super::rules::MAX_KEPT;
use super::scope::{It, Scope};
use super::sides::computed;
use super::text::read;
use super::values::Sort;

/// How many expressions are looked at to say how many elements a list has.
const LOOKS: usize = 256;

/// The elements of a list, as the type that writes them does.
type Items = (usize, Vec<Expr>);

/// Whether an element is the same whoever writes it.
fn is_literal(item: &Expr) -> bool {
    matches!(
        item,
        Expr::Int(_) | Expr::Float(_) | Expr::Bool(_) | Expr::Str(_)
    )
}

impl Lowerer<'_> {
    /// The elements of a list that an expression makes, or that whoever has
    /// it is asked for, each by its place, when `at` is one that is worked
    /// out. Nothing for an array that is read, for a list of a number of
    /// elements that is not known, and for one of more than a rule keeps.
    pub(super) fn listed_for(
        &self,
        scope: &Scope,
        list: &Expr,
        at: Option<&Expr>,
    ) -> Option<Vec<Expr>> {
        if let Some(items) = self.listed(scope, list) {
            return Some(items);
        }
        let at = at.filter(|at| !matches!(at, Expr::Int(_)))?;
        if self.takes_whole(scope.ty, anchor(list)) && self.is_known_outside(scope.ty, at)
            || matches!(self.find(scope, list), Some(Found::Array(_)))
        {
            return None;
        }
        let it = (!matches!(scope.it, It::Nothing)).then(|| scope.place());
        let asked = |place: usize| {
            let place = Expr::Int(place as i128);
            Expr::Index(Box::new(list.clone()), Box::new(place))
        };
        let items: Vec<Expr> = match self.items_in((scope.ty, it), list, &mut { LOOKS }) {
            Some((_, items)) => (items.into_iter().enumerate())
                .map(|(place, item)| match is_literal(&item) {
                    true => item,
                    false => asked(place),
                })
                .collect(),
            None => {
                let count = self.count_in((scope.ty, it), list, &mut { LOOKS })?;
                (0..count.min(MAX_KEPT + 1)).map(asked).collect()
            }
        };
        let handed = items.iter().filter(|item| !is_literal(item)).count();
        (handed <= MAX_KEPT).then_some(items)
    }

    /// The elements of a list that an expression names in a type, wherever
    /// it is computed: `it` is the place of the field that `_` stands for.
    fn items_in(
        &self,
        (ty, it): (usize, Option<usize>),
        list: &Expr,
        left: &mut usize,
    ) -> Option<Items> {
        *left = left.checked_sub(1)?;
        if let Some(items) = self.listed_in(ty, list) {
            return Some((ty, items));
        }
        match list {
            Expr::Name(name) => {
                let (value, _) = computed(self.nodes[ty].ty, name)?;
                self.items_in((ty, None), value, left)
            }
            Expr::Index(of, at) => {
                let Expr::Int(at) = **at else {
                    return None;
                };
                let (ty, mut items) = self.items_in((ty, it), of, left)?;
                let at = usize::try_from(at).ok().filter(|at| *at < items.len())?;
                self.items_in((ty, None), &items.swap_remove(at), left)
            }
            Expr::Member(of, name) => match self.sort_in(ty, it, of, &mut { LOOKS }) {
                Sort::Structure(of) => self.items_in((of, None), &Expr::Name(name.clone()), left),
                _ => {
                    let (ty, mut items) = self.items_in((ty, it), of, left)?;
                    let item = match name.as_str() {
                        "first" if !items.is_empty() => items.swap_remove(0),
                        "last" => items.pop()?,
                        _ => return None,
                    };
                    self.items_in((ty, None), &item, left)
                }
            },
            _ => None,
        }
    }

    /// How many elements a list or an array has, when the description says
    /// it.
    fn count_in(
        &self,
        (ty, it): (usize, Option<usize>),
        list: &Expr,
        left: &mut usize,
    ) -> Option<usize> {
        *left = left.checked_sub(1)?;
        if let Some((_, items)) = self.items_in((ty, it), list, left) {
            return Some(items.len());
        }
        match list {
            Expr::Ternary(_, one, other) => {
                let one = self.count_in((ty, it), one, left)?;
                let other = self.count_in((ty, it), other, left)?;
                (one == other).then_some(one)
            }
            Expr::Name(name) => {
                let node = self.nodes[ty].ty;
                if let Some(place) = node.params.iter().position(|param| param.id == *name) {
                    return self.lists_handed.get(&(ty, place)).copied();
                }
                if let Some((value, _)) = computed(node, name) {
                    return self.count_in((ty, None), value, left);
                }
                let is = |attr: &Attr| attr.id.as_ref() == Some(name);
                let field = node.seq.iter().position(is);
                let field = field.or_else(|| self.instance_at(ty, name))?;
                match &self.attr_at(ty, field).repeat {
                    Some(Repeat::Times(count)) => {
                        usize::try_from(self.constant(ty, count)?.max(0)).ok()
                    }
                    _ => None,
                }
            }
            Expr::Member(of, name) => match self.sort_in(ty, it, of, &mut { LOOKS }) {
                Sort::Structure(of) => self.count_in((of, None), &Expr::Name(name.clone()), left),
                _ => None,
            },
            _ => None,
        }
    }

    /// The same of one that a type names, outside of any field.
    pub(super) fn count_of_list(&self, ty: usize, list: &Expr) -> Option<usize> {
        self.count_in((ty, None), list, &mut { LOOKS })
    }

    /// Looks how many elements the lists have that types are handed: when
    /// each field that hands one for a parameter says it, and all of them say
    /// the same. It is known of what a type hands on once it is known of
    /// what the type is handed.
    pub(super) fn count_handed(&mut self) {
        let mut calls = Vec::new();
        for (caller, node) in self.nodes.iter().enumerate() {
            for (what, _) in read(node.ty) {
                if let What::User { args, .. } = what
                    && let Some(callee) = self.structure_of(caller, what)
                {
                    calls.push((caller, callee, args));
                }
            }
        }
        for _ in 0..super::PASSES {
            let mut found = std::collections::BTreeMap::new();
            for (caller, callee, args) in &calls {
                let params = self.nodes[*callee].ty.params.iter();
                for (place, (param, arg)) in params.zip(*args).enumerate() {
                    let key = (*callee, place);
                    let is_list = matches!(self.sort_handed(*callee, param), Sort::Many(_))
                        || undeclared(param);
                    if !is_list || self.lists_handed.contains_key(&key) {
                        continue;
                    }
                    let count = self.count_in((*caller, None), arg, &mut { LOOKS });
                    let known = found.entry(key).or_insert(count);
                    *known = known.filter(|known| count == Some(*known));
                }
            }
            let known = found
                .into_iter()
                .filter_map(|(key, count)| Some((key, count?)));
            let before = self.lists_handed.len();
            self.lists_handed.extend(known);
            if self.lists_handed.len() == before {
                break;
            }
        }
    }

    /// Whether a number that a type works out is one that whoever reads the
    /// type has as well, before it is read.
    pub(super) fn is_known_outside(&self, ty: usize, value: &Expr) -> bool {
        let outside = |of: &Expr| self.is_known_outside(ty, of);
        match value {
            Expr::Int(_) | Expr::Bool(_) => true,
            Expr::Name(name) => {
                let mut params = self.nodes[ty].ty.params.iter();
                params.any(|param| param.id == *name) && !self.takes_whole(ty, name)
            }
            Expr::Member(of, name) => match chain(value).as_deref() {
                Some(["_root" | "_parent", names @ ..]) => {
                    !names.iter().any(|name| matches!(*name, "_io" | "_index"))
                }
                _ => name == "to_i" && outside(of),
            },
            Expr::Unary(_, of) => outside(of),
            Expr::Binary(_, a, b) => outside(a) && outside(b),
            Expr::Ternary(cond, a, b) => [cond, a, b].into_iter().all(|of| outside(of)),
            _ => false,
        }
    }

    /// Whether a type asks for an element of what it is handed at a place
    /// that is one of `_root`, which is another one for the field that reads
    /// the type in another description.
    pub(super) fn asks_another_root(&self, scope: &Scope, callee: usize, need: &Expr) -> bool {
        self.nodes[callee].file != self.nodes[scope.ty].file && mentions(need, "_root")
    }

    /// Such a number as a field writes it that reads the type `callee`,
    /// hands it `args` and gives it this `parent`.
    pub(super) fn as_reader(
        &self,
        (callee, args): (usize, &[Expr]),
        parent: Option<&Expr>,
        value: &Expr,
    ) -> Expr {
        let mut value = value.clone();
        let params = &self.nodes[callee].ty.params;
        value.put(&|part| match part {
            Expr::Name(name) => {
                let place = params.iter().position(|param| param.id == *name)?;
                args.get(place).cloned()
            }
            Expr::Member(..) => match anchor(part) {
                "_parent" => Some(parent.map_or_else(|| strip(part), |of| put(of, part))),
                "_root" => Some(part.clone()),
                _ => None,
            },
            _ => None,
        });
        value
    }

    /// What is asked of a list, or of what else is inside an element of an
    /// array: `blocks[1].sizes[0]`. The element gives it as it gives a field
    /// of it. Nothing for anything else.
    pub(super) fn inside_element(&mut self, scope: &mut Scope, whole: &Expr) -> Option<Num> {
        let (array, pick, inside) = self.element_around(scope, whole)?;
        if seen(anchor(&inside)).is_some_and(|cast| !self.reads(array.owner, array.field, cast)) {
            return Some(self.bad(scope, NEVER));
        }
        let Some(stage) = self.arrive(scope, &array) else {
            return Some(self.not_yet(scope));
        };
        // Asked for later, an element is one of the array read to its end.
        if let Stage::Before | Stage::After = stage
            && self.in_the_end(scope)
        {
            return Some(self.later(scope).unwrap_or(num(0)));
        }
        let last = matches!(pick, Pick::Last);
        let before = last || matches!(pick, Pick::At(index) if is_before(index));
        Some(match stage {
            Stage::Again if before => self.previous(scope, &array, Some(inside)),
            Stage::Again => {
                let construct = "expr/element of the array it is in, other than the one before it";
                self.bad(scope, construct)
            }
            Stage::Before if before => self.latest_of(scope, array.field, inside),
            _ if last && array.of.is_none() => self.latest_of(scope, array.field, inside),
            _ => self.again_at(scope, array, &pick, (Some(inside), None)),
        })
    }

    /// The array that an expression takes an element of, when the element is
    /// a structure and more is asked of what is in it than members: which
    /// one, and what is asked of it, as its type writes it.
    fn element_around<'e>(
        &self,
        scope: &Scope,
        whole: &'e Expr,
    ) -> Option<(Array, Pick<'e>, Expr)> {
        // What is asked, from the last.
        enum Step<'e> {
            Member(&'e str),
            At(&'e Expr),
        }
        let (mut steps, mut expr) = (Vec::new(), whole);
        let (array, pick) = loop {
            let (of, pick, step) = match expr {
                Expr::Index(of, at) => (of, Some(Pick::At(at)), Step::At(at)),
                Expr::Member(of, name) => {
                    let pick = match name.as_str() {
                        "first" => Some(Pick::First),
                        "last" => Some(Pick::Last),
                        _ => None,
                    };
                    (of, pick, Step::Member(name))
                }
                _ => return None,
            };
            if let Some(pick) = pick
                && let Some(array) = self.array_of(scope, of, &pick)
            {
                break (array, pick);
            }
            // Whoever is asked works out no place of this rule.
            if let Step::At(at) = step
                && !matches!(at, Expr::Int(_))
            {
                return None;
            }
            steps.push(step);
            expr = of;
        };
        let what = &self.attr_at(array.owner, array.field).what;
        let Some(Step::Member(first)) = steps.pop() else {
            return None;
        };
        if !(sort(what) == Some("a structure")
            && (seen(first).is_some() || self.type_of(array.owner, what).is_some()))
        {
            return None;
        }
        let names: Vec<&str> = (steps.iter().rev())
            .filter_map(|step| match step {
                Step::Member(name) => Some(*name),
                Step::At(_) => None,
            })
            .collect();
        if past_its_stream(&names) {
            return None;
        }
        let inside = steps
            .iter()
            .rev()
            .fold(Expr::Name(first.into()), |of, step| match step {
                Step::Member(name) => named_in(Some(of), name),
                Step::At(at) => Expr::Index(Box::new(of), Box::new(Expr::clone(at))),
            });
        Some((array, pick, inside))
    }

    /// What is asked of the last element that was read, or of the one before
    /// the element being read.
    fn latest_of(&mut self, scope: &mut Scope, field: usize, inside: Expr) -> Num {
        let value = self.given_as(scope, field, inside);
        let count = self.part(scope, field, "size");
        scope.demand(count.above(0), Vec::new());
        value
    }
}
