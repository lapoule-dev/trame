//! What a computed instance says of an array of its own structure, when it
//! is asked for while that array is read.
//!
//! Kaitai works the instance out when it is first asked for, and keeps it.
//! One that says how many elements the array has, or what the last of them
//! is, is then what that was for the first element that asked, and stays so
//! for those that follow and for the rest of the file. A plan would work it
//! out again at each element: another value. Which element is the first to
//! ask is for the file to say, so it is refused by name.
//!
//! Who asks is a key of the array that is worked out at each element, or
//! what is read in an element, which is handed the instance. An element of
//! the array at a written place is the same whenever it is asked for, and an
//! instance that is the array itself is the one that is being read.

use std::collections::HashSet;
use std::rc::Rc;

use crate::expr::Expr;
use crate::model::{Attr, InstanceBody};

use super::Lowerer;
use super::refusals::SO_FAR;
use super::scope::Scope;
use super::unplaced::{Said, said};

/// The names of the computed instances of a type that change while an array
/// of it is read.
pub(super) type Changing<'a> = Rc<HashSet<&'a str>>;

impl<'a> Lowerer<'a> {
    /// Refuses the keys of an array that is about to be read which name an
    /// instance that changes with it.
    pub(super) fn asked_at_each(&mut self, scope: &Scope, attr: &Attr) {
        let each = said(attr).into_iter();
        let each = each.filter(|(said, _)| !matches!(said, Said::Cond | Said::Count));
        self.asked_so_far(scope, each.map(|(_, expr)| expr).collect());
    }

    /// The same of a value that is handed to what an element holds, where it
    /// counts at once.
    pub(super) fn handed_so_far(&mut self, scope: &Scope, value: &Expr) {
        if scope.index.is_some() && self.now(scope) {
            self.asked_so_far(scope, vec![value]);
        }
    }

    fn asked_so_far(&mut self, scope: &Scope, exprs: Vec<&Expr>) {
        let changing = self.changing(scope.ty, scope.place());
        if !changing.is_empty()
            && exprs
                .iter()
                .any(|expr| self.names_one(scope.ty, expr, &changing))
        {
            self.refuse(scope, SO_FAR);
        }
    }

    /// The computed instances of a type that change while the array at this
    /// place of it is read, straight or through one another.
    fn changing(&self, ty: usize, array: usize) -> Changing<'a> {
        if let Some(known) = self.changing.borrow().get(&(ty, array)) {
            return Rc::clone(known);
        }
        let name = self.name_at(ty, array);
        let mut left: Vec<(&'a str, Vec<&'a Expr>)> = Vec::new();
        let mut found = HashSet::new();
        for one in &self.nodes[ty].ty.instances {
            if let InstanceBody::Value { value, cond, .. } = &one.body {
                let whole = self.names_own(ty, value) == Some(name);
                let said = [value].into_iter().filter(|_| !whole).chain(cond);
                let said: Vec<_> = said.collect();
                match said.iter().any(|expr| self.is_so_far_in(ty, expr, name)) {
                    true => _ = found.insert(&*one.id),
                    false => left.push((&one.id, said)),
                }
            }
        }
        loop {
            let known = found.len();
            left.retain(|(id, said)| {
                let names = said.iter().any(|expr| self.names_one(ty, expr, &found));
                if names {
                    found.insert(id);
                }
                !names
            });
            if found.len() == known {
                break;
            }
        }
        let found = Rc::new(found);
        let mut known = self.changing.borrow_mut();
        known.insert((ty, array), Rc::clone(&found));
        found
    }

    /// Whether an expression of a type depends on how far the array of this
    /// name is read.
    fn is_so_far_in(&self, ty: usize, expr: &Expr, array: &str) -> bool {
        let is = |expr: &Expr| self.names_own(ty, expr) == Some(array);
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

    /// Whether an expression of a type names one of these instances of it.
    fn names_one(&self, ty: usize, expr: &Expr, among: &HashSet<&str>) -> bool {
        let mut left = vec![expr];
        while let Some(expr) = left.pop() {
            match self.names_own(ty, expr) {
                Some(name) if among.contains(name) => return true,
                Some(_) => {}
                None => left.extend(expr.parts()),
            }
        }
        false
    }

    /// The name that an expression is of the type that writes it: the name
    /// alone, or that of a member of its root when it is the first type.
    fn names_own<'e>(&self, ty: usize, expr: &'e Expr) -> Option<&'e str> {
        match expr {
            Expr::Name(name) => Some(name),
            Expr::Member(of, name) if self.is_itself(ty, of) => Some(name),
            _ => None,
        }
    }
}
