//! What a composite is given, for the structures that stand in one: what a
//! type parameter is there, and how a plan calls the type.

use super::*;
use crate::model::Number;

impl<'a, S: Source> Values<'a, S> {
    /// What is read where a structure says that this is, and the structure
    /// whose description names it: what a type parameter stands for is said
    /// where the composite is used. Nothing when nothing gives it.
    pub(crate) fn said_by(&self, by: At, what: &'a What) -> Option<(At, &'a What)> {
        let What::TypeParam(name) = what else {
            return Some((by, what));
        };
        let (user, types) = self.given_to(by)?;
        let params = &self.ty(self.top_of(self.structure(by).ty)).type_params;
        let place = params.iter().position(|param| param == name)?;
        self.said_by(user, types.get(place)?)
    }

    /// The types that the composite around a structure is given, and the
    /// structure that gives them.
    pub(crate) fn given_to(&self, at: At) -> Option<(At, &'a [What])> {
        let mut one = at;
        loop {
            self.spend(1).ok()?;
            let held = self.structure(one).held?;
            let what = self.case(one, held).ok()??;
            let (user, what) = self.said_by(held.by, what)?;
            if let What::Composite { types, .. } = what {
                return Some((user, types));
            }
            one = user;
        }
    }

    /// The first type of the description that a type is of.
    fn top_of(&self, mut ty: usize) -> usize {
        while let Some(parent) = self.tree.nodes()[ty].parent {
            ty = parent;
        }
        ty
    }

    /// The path of the type of a structure as a plan has it: what a composite
    /// is given is in the name of its types.
    pub(crate) fn path_at(&self, at: At) -> Option<String> {
        self.path_in(at, self.structure(at).ty)
    }

    /// The same for a type of the description of a structure.
    fn path_in(&self, at: At, ty: usize) -> Option<String> {
        let path = self.tree.path(ty);
        let top = self.ty(self.top_of(ty));
        if top.type_params.is_empty() {
            return Some(path);
        }
        let (user, types) = self.given_to(at)?;
        let given = self.shown(user, types)?;
        Some(format!("{}{given}{}", top.id, path.get(top.id.len()..)?))
    }

    /// The types that a structure gives, as they are in the name of a type.
    fn shown(&self, by: At, types: &'a [What]) -> Option<String> {
        let shown = types.iter().map(|what| {
            let (by, what) = self.said_by(by, what)?;
            let args = match what {
                What::Number(Number::Exact(prim)) => return Some(prim.name().to_string()),
                What::Number(number) => {
                    return Some(number.prim(self.order_at(by)?).name().to_string());
                }
                What::User { args, .. } | What::Composite { args, .. } => args,
                _ => return None,
            };
            let ty = self.reads(self.structure(by).ty, what)?;
            let path = match what {
                What::Composite { types, .. } if !types.is_empty() => {
                    format!("{}{}", self.tree.path(ty), self.shown(by, types)?)
                }
                What::Composite { .. } => self.tree.path(ty),
                _ => self.path_in(by, ty)?,
            };
            let from = Place {
                within: by,
                field: None,
                index: None,
                added: false,
                when: When::Unknown,
            };
            let args = args.iter().map(|arg| match self.work_out(arg, from).ok()? {
                Value::Int(number) => Some(number.to_string()),
                _ => None,
            });
            match args.collect::<Option<Vec<String>>>()? {
                args if args.is_empty() => Some(path),
                args => Some(format!("{path}({})", args.join(", "))),
            }
        });
        Some(format!(
            "<{}>",
            shown.collect::<Option<Vec<_>>>()?.join(", ")
        ))
    }

    /// The parameters of a structure that are numbers, as it is handed them.
    pub(crate) fn numbers_handed(&self, at: At) -> Vec<(String, i128)> {
        let params = self.type_at(at).1.params.iter().enumerate();
        let handed = params.filter_map(|(index, param)| {
            let value = self.settle(|| self.param(at, index)).ok()?;
            match self.settle(|| self.whole(value.clone())).ok()? {
                Value::Int(number) => Some((param.id.clone(), number)),
                _ => None,
            }
        });
        handed.collect()
    }

    /// Whether a structure is one of a type that a composite was given: what
    /// is above it is then the composite.
    pub(super) fn is_given(&self, at: At, held: Holding<'a>) -> bool {
        matches!(self.case(at, held), Ok(Some(What::TypeParam(_))))
            && !matches!(self.said_at(at, held), Some((_, What::Composite { .. })))
    }

    /// What was read at a place, as [`Values::said_by`] has it.
    pub(super) fn said_at(&self, at: At, held: Holding<'a>) -> Option<(At, &'a What)> {
        self.said_by(held.by, self.case(at, held).ok()??)
    }
}
