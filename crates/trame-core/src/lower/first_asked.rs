//! What a computed instance says of an array of its own structure, when it
//! is asked for while that array is read.
//!
//! Kaitai works the instance out when it is first asked for, and keeps it.
//! One that says how many elements the array has, or what the last of them
//! is, is then what that was for the first element that asked, and stays so
//! for those that follow and for the rest of the file. A plan that worked it
//! out again at each element would have another value.
//!
//! A key of the array that is worked out at each element (`repeat-until`,
//! `size`, `valid`, what a type is chosen by) asks for it where it is
//! reached: a number is worked out there, once, and a slot says that it was,
//! as for an instance that depends on where the stream stands (`reached`).
//! What is read in an element is handed the instance whether it asks for it
//! or not, so which element is the first to ask is not known: that is refused
//! by name, unless the two types can share the instance (`shared`). So is one that is no number, and one whose `if` changes too:
//! where that says no, Kaitai keeps nothing. An element of the array at a
//! written place is the same whenever it is asked for, and an instance that
//! is the array itself is the one that is being read.
//!
//! The data is worked out once the file is read: it does not know what such
//! an instance was ([`kept_so_far`]), but for one that the plan records.

use std::collections::{BTreeSet, HashSet};
use std::rc::Rc;

use crate::expr::Expr;
use crate::model::{Attr, Instance, InstanceBody, Type, What};

use super::Lowerer;
use super::absent::cond_of;
use super::floats::Nature;
use super::refusals::SO_FAR;
use super::scope::Scope;
use super::shared::parts;
use super::text::held;
use super::unplaced::{Said, said};

/// The names of the computed instances of a type that change while an array
/// of it is read.
pub(super) type Changing<'a> = Rc<HashSet<&'a str>>;

/// A type, as what its own expressions name of it.
#[derive(Clone, Copy)]
struct Own<'a> {
    ty: &'a Type,
    /// Whether it is the first of its description, and names itself `_root`.
    first: bool,
}

impl<'a> Own<'a> {
    /// The computed instances that change while the array of this name is
    /// read, straight or through one another.
    fn changing(self, array: &str) -> HashSet<&'a str> {
        let mut left: Vec<(&'a str, Vec<&'a Expr>)> = Vec::new();
        let mut found = HashSet::new();
        for one in &self.ty.instances {
            if let InstanceBody::Value { value, cond, .. } = &one.body {
                let whole = self.named(value) == Some(array);
                let said = [value].into_iter().filter(|_| !whole).chain(cond);
                let said: Vec<_> = said.collect();
                match said.iter().any(|expr| self.is_so_far(expr, array)) {
                    true => _ = found.insert(&*one.id),
                    false => left.push((&one.id, said)),
                }
            }
        }
        loop {
            let known = found.len();
            left.retain(|(id, said)| {
                let names = said.iter().any(|expr| self.names_one(expr, &found));
                if names {
                    found.insert(id);
                }
                !names
            });
            if found.len() == known {
                return found;
            }
        }
    }

    /// Whether an expression depends on how far the array of this name is
    /// read.
    fn is_so_far(self, expr: &Expr, array: &str) -> bool {
        let is = |expr: &Expr| self.named(expr) == Some(array);
        let mut left = vec![expr];
        while let Some(expr) = left.pop() {
            match expr {
                Expr::Index(of, at) if is(of) => left.push(at),
                Expr::Member(of, first) if first == "first" && is(of) => {}
                _ if is(expr) => return true,
                _ => left.extend(expr.parts()),
            }
        }
        false
    }

    /// Whether an expression names one of these instances.
    fn names_one(self, expr: &Expr, among: &HashSet<&str>) -> bool {
        let mut left = vec![expr];
        while let Some(expr) = left.pop() {
            match self.named(expr) {
                Some(name) if among.contains(name) => return true,
                Some(_) => {}
                None => left.extend(expr.parts()),
            }
        }
        false
    }

    /// Those of these computed instances that an expression names, straight
    /// or through one another, by their places.
    fn all_named(self, expr: &Expr, among: &HashSet<&str>) -> BTreeSet<usize> {
        let (mut found, mut left) = (BTreeSet::new(), vec![expr]);
        while let Some(expr) = left.pop() {
            let Some(name) = self.named(expr) else {
                left.extend(expr.parts());
                continue;
            };
            let mut all = self.ty.instances.iter();
            if let Some(at) = all.position(|one| among.contains(name) && one.id == *name)
                && found.insert(at)
                && let InstanceBody::Value { value, cond, .. } = &self.ty.instances[at].body
            {
                left.extend(cond.iter().chain([value]));
            }
        }
        found
    }

    /// The name that an expression is of the type: the name alone, or that
    /// of a member of its root.
    fn named(self, expr: &Expr) -> Option<&str> {
        let root = |of: &Expr| matches!(of, Expr::Name(name) if name == "_root");
        match expr {
            Expr::Name(name) => Some(name),
            Expr::Member(of, name) if self.first && root(of) => Some(name),
            _ => None,
        }
    }
}

/// The computed instances of a type, by their places, that keep what an
/// array was when one of its keys first asked for them, or the sequence of an
/// element. `first` says that the type is the first of its description, and
/// `types` which type of the library a field reads.
pub(crate) fn kept_so_far<'t>(
    ty: &Type,
    first: bool,
    types: &dyn Fn(&What) -> Option<&'t Type>,
) -> BTreeSet<usize> {
    let own = Own { ty, first };
    let read = ty.instances.iter().filter_map(|one| match &one.body {
        InstanceBody::Read { attr, .. } => Some((&one.id, &**attr)),
        InstanceBody::Value { .. } => None,
    });
    let fields = ty
        .seq
        .iter()
        .filter_map(|attr| Some((attr.id.as_ref()?, attr)));
    let mut kept = BTreeSet::new();
    for (array, attr) in fields.chain(read).filter(|(_, attr)| attr.repeat.is_some()) {
        let each = said(attr).into_iter().filter(|&(when, _)| at_each(when));
        let mut changing = None;
        for (_, expr) in each {
            let changing = changing.get_or_insert_with(|| own.changing(array));
            kept.extend(own.all_named(expr, changing));
        }
        for (what, _) in held([&attr.what]) {
            let seq = types(what).map_or(&[][..], |ty| &ty.seq);
            for (_, expr) in seq.iter().flat_map(said) {
                let changing = changing.get_or_insert_with(|| own.changing(array));
                for name in from_inside(expr).filter(|name| changing.contains(*name)) {
                    kept.extend(own.all_named(&Expr::Name(name.into()), changing));
                }
            }
        }
    }
    kept
}

/// The members of the structure around it, or of the first, that an
/// expression names.
fn from_inside(expr: &Expr) -> impl Iterator<Item = &str> {
    let around = |of: &Expr| matches!(of, Expr::Name(name) if name == "_parent" || name == "_root");
    parts(expr).into_iter().filter_map(move |part| match part {
        Expr::Member(of, name) if around(of) => Some(name.as_str()),
        _ => None,
    })
}

/// Whether a key of an array is worked out at each element.
fn at_each(when: Said) -> bool {
    !matches!(when, Said::Cond | Said::Count)
}

impl<'a> Lowerer<'a> {
    /// A type, as its own expressions name it.
    fn own(&self, ty: usize) -> Own<'a> {
        Own {
            ty: self.nodes[ty].ty,
            first: self.nodes[ty].parent.is_none(),
        }
    }

    /// The computed instances of a type that change while the array at this
    /// place of it is read.
    fn changing(&self, ty: usize, array: usize) -> Changing<'a> {
        let mut known = self.changing.borrow_mut();
        let changing = || Rc::new(self.own(ty).changing(self.name_at(ty, array)));
        Rc::clone(known.entry((ty, array)).or_insert_with(changing))
    }

    /// Refuses the keys of an array that is about to be read which name an
    /// instance that changes with it, but for those that are worked out
    /// wherever the element is read, and name numbers: these are kept from
    /// where they are first asked for ([`Lowerer::changes_now`]).
    pub(super) fn asked_at_each(&mut self, scope: &Scope, attr: &Attr) {
        let own = self.own(scope.ty);
        let changing = self.changing(scope.ty, scope.place());
        let sure = |when| matches!(when, Said::On | Said::Size | Said::Valid | Said::Until);
        for (when, expr) in said(attr).into_iter().filter(|&(when, _)| at_each(when)) {
            let mut number = |at: usize| match &own.ty.instances[at].body {
                InstanceBody::Value { value, .. } => {
                    matches!(self.nature_in(scope.ty, value), Nature::Integer(_))
                }
                InstanceBody::Read { .. } => true,
            };
            let mut named = own.all_named(expr, &changing).into_iter();
            if !named.all(|at| sure(when) && number(at)) {
                self.refuse(scope, SO_FAR);
            }
        }
    }

    /// Whether a computed instance of the type being written changes with
    /// the array that is being read, and is asked for by one of its keys.
    pub(super) fn changes_now(&self, scope: &Scope, id: &str) -> bool {
        scope.index.is_some() && self.changing(scope.ty, scope.place()).contains(id)
    }

    /// Why one that does is not kept from where it is first asked for, when
    /// it is not: another structure asks, or its `if` says at one element
    /// what it does not at another. Kaitai keeps nothing where it says no.
    pub(super) fn not_kept_so_far(&self, scope: &Scope, one: &Instance) -> Option<&'static str> {
        let own = scope.home.is_none() && scope.again.is_none() && scope.doubt.is_none();
        let changing = self.changing(scope.ty, scope.place());
        let array = self.name_at(scope.ty, scope.place());
        let same = cond_of(one).is_none_or(|cond| {
            let ty = self.own(scope.ty);
            !ty.names_one(cond, &changing) && !ty.is_so_far(cond, array)
        });
        (!own || !same).then_some(SO_FAR)
    }

    /// Refuses a value that is handed to what an element holds, where it
    /// counts at once and names an instance that changes with the array.
    pub(super) fn handed_so_far(&mut self, scope: &Scope, value: &Expr) {
        if scope.index.is_some() && self.now(scope) {
            let changing = self.changing(scope.ty, scope.place());
            if self.own(scope.ty).names_one(value, &changing) {
                self.refuse(scope, SO_FAR);
            }
        }
    }
}
