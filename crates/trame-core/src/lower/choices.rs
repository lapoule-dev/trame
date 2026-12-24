//! Choices of types: what the choice is made on, and which type was read.

use crate::expr::Expr;
use crate::model::{Switch, What};
use crate::plan::Num;
use crate::plan::build::{num, slot};

use super::Lowerer;
use super::arrays::Array;
use super::casts::seen;
use super::constants::Fixed;
use super::paths::anchor;
use super::scope::Scope;

impl Lowerer<'_> {
    /// What says that a field with a choice of types was read as this one:
    /// the place of its first case with that type, from 1 on. Nothing when
    /// no case has it.
    pub(super) fn code(&self, owner: usize, field: usize, ty: usize) -> Option<i64> {
        let What::Switch(choice) = &self.attr_at(owner, field).what else {
            return None;
        };
        let is = |(_, what): &(_, What)| self.type_of(owner, what) == Some(ty);
        let case = choice.cases.iter().position(is)?;
        Some(case as i64 + 1)
    }

    /// Whether a field may be read as a structure of this type.
    pub(super) fn reads(&self, owner: usize, field: usize, ty: usize) -> bool {
        self.read_by(owner, field) == Some(ty) || self.code(owner, field, ty).is_some()
    }

    /// Fails unless the element read again is of the type that a value of it
    /// sees it as.
    pub(super) fn is_seen(&mut self, scope: &mut Scope, array: &Array, member: &Expr) {
        let kind = scope.again.as_ref().and_then(|again| again.kind);
        let code = seen(anchor(member)).and_then(|ty| self.code(array.owner, array.field, ty));
        if let (Some(kind), Some(code)) = (kind, code) {
            self.casts += 1;
            scope.demand(slot(kind).is(code), Vec::new());
        }
    }

    /// What a choice is made on, as a number, and the number of each case,
    /// `None` for the default. A choice on bytes or on a string is made on
    /// which of the cases they are: with no case but the default, on
    /// nothing, and they are not looked at. One that is made on a float, or
    /// has a case that is not a constant, is in `cases`.
    pub(super) fn chosen<T>(
        &mut self,
        scope: &mut Scope,
        choice: &Switch<T>,
    ) -> (Num, Vec<Option<i64>>) {
        let whens = || choice.cases.iter().map(|(when, _)| when.as_ref());
        if whens().flatten().next().is_none() && self.bytes_or_string(scope, &choice.on) {
            return (num(0), whens().map(|_| None).collect());
        }
        let all: Vec<Option<&Expr>> = whens().collect();
        if let Some(chosen) = self.chosen_in_turn(scope, &choice.on, &all) {
            return chosen;
        }
        if !whens().flatten().any(|when| Fixed::of(when).is_some()) {
            let known = |when: Option<&Expr>| self.known(scope.ty, when?);
            let among: Vec<Option<i128>> = whens().map(known).collect();
            if let Some(on) = self.chosen_wide(scope, &choice.on, &among) {
                // Made on which of the cases it is.
                let key = |place: usize| among[place].map(|_| place as i64 + 1);
                return (on, (0..among.len()).map(key).collect());
            }
            let on = self.num(scope, &choice.on);
            let key = |when: Option<&Expr>| self.constant(scope.ty, when?);
            return (on, whens().map(key).collect());
        }
        let mut key = |when: &Expr| Fixed::of(when).map(|fixed| self.number_of(fixed));
        let keys: Vec<_> = whens().map(|when| when.and_then(&mut key)).collect();
        let among = keys.iter().copied().flatten().collect();
        (self.which(scope, &choice.on, among), keys)
    }
}
