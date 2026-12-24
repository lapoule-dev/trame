//! What `_parent` is in a type: the structure that reads it, or what the
//! `parent` key of the field that reads it says.
//!
//! A field that reads a structure may name the parent of that structure:
//! another structure than the one that reads (`parent: _parent`, the
//! parent of the reader), or none (`parent: false`). A type reaches what
//! is above it through the values its callers hand it, so the key changes
//! what a caller hands and nothing else: the value as the structure it
//! names has it, or, with no parent, the word that the value is not
//! there. A structure with no parent is read as any other as long as it
//! asks nothing of its parent: where it uses a value of it there is no
//! match, as Kaitai fails there.
//!
//! The key also says of which types the parent of a type may be. Numbers
//! need no such thing, each caller working out its own. An array or a
//! structure of the parent is named only when the parent is of one type.
//!
//! The key is followed where a field reads a type by its name. In text and
//! in the use of a composite, where the parent of what is read is said
//! otherwise, it stays refused.

use std::collections::BTreeSet;

use crate::expr::Expr;
use crate::model::{Attr, What};
use crate::plan::Num;
use crate::plan::build::num;

use super::Lowerer;
use super::paths::{THERE, strip};
use super::scope::Scope;

/// The types the parent of a type may be of: nothing when they are not all
/// known.
type Above = Option<BTreeSet<usize>>;

/// Whether a field reads otherwise than a type by its name, alone or as a
/// case of a choice of types: text, or the use of a composite.
pub(super) fn otherwise(what: &What) -> bool {
    let other = |what: &What| {
        let text = matches!(what, What::Text(_));
        text || matches!(what, What::Composite { .. } | What::TypeParam(_))
    };
    match what {
        What::Switch(choice) => choice.cases.iter().any(|(_, what)| other(what)),
        what => other(what),
    }
}

impl Lowerer<'_> {
    /// The type that `_parent` is in each type, when it is of one type: the
    /// type that reads it, or the one that the `parent` key names where it
    /// is read.
    pub(super) fn parents(&self) -> Vec<Option<usize>> {
        let mut above: Vec<Above> = vec![Some(BTreeSet::new()); self.nodes.len()];
        // A key may name the parent of the reader, which another key
        // names: types are added until none is new.
        loop {
            let before = above.clone();
            for reader in 0..self.nodes.len() {
                // A first type that is read again reads the same types
                // both ways: the one that is read again stands for both,
                // as the more general of the two.
                if self.inner(reader) != reader && self.nodes[reader].parent.is_none() {
                    continue;
                }
                for attr in self.read_in(reader) {
                    let parents = match &attr.parent {
                        None => Some(BTreeSet::from([reader])),
                        Some(Expr::Bool(false)) => Some(BTreeSet::new()),
                        Some(named) => self.types_named(&above, reader, named),
                    };
                    for path in Self::types_of(attr) {
                        let Some(ty) = self.find_type(reader, path) else {
                            continue;
                        };
                        above[ty] = match (above[ty].take(), &parents) {
                            (Some(known), Some(more)) => Some(&known | more),
                            _ => None,
                        };
                    }
                }
            }
            if above == before {
                break;
            }
        }
        let only = |types: Above| {
            let types = types?;
            types.first().copied().filter(|_| types.len() == 1)
        };
        above.into_iter().map(only).collect()
    }

    /// The types of the structures that an expression may name in a type:
    /// nothing when it is not known. `above` is what is known so far of
    /// the parent of each type.
    fn types_named(&self, above: &[Above], ty: usize, expr: &Expr) -> Above {
        match expr {
            Expr::Name(name) => match name.as_str() {
                "_parent" => above[ty].clone(),
                "_root" => Some(BTreeSet::from([self.top(ty)])),
                name => {
                    let is = |attr: &Attr| attr.id.as_deref() == Some(name);
                    let field = self.nodes[ty].ty.seq.iter().position(is);
                    let place = field.or_else(|| self.instance_at(ty, name))?;
                    let types = Self::types_of(self.attr_at(ty, place));
                    let read = types.iter().map(|path| self.find_type(ty, path));
                    read.collect()
                }
            },
            Expr::Member(base, name) => {
                let name = Expr::Name(name.clone());
                let bases = self.types_named(above, ty, base)?;
                let named = bases
                    .iter()
                    .map(|base| self.types_named(above, *base, &name));
                let named: Option<Vec<BTreeSet<usize>>> = named.collect();
                Some(named?.into_iter().flatten().collect())
            }
            _ => None,
        }
    }

    /// A value that a type asks of its parent, as the field that reads the
    /// type hands it: `need` is the value as the type writes it.
    pub(super) fn of_parent(
        &mut self,
        scope: &mut Scope,
        attr: &Attr,
        callee: usize,
        need: &Expr,
    ) -> Num {
        match &attr.parent {
            // The structure that reads: `_parent.x` is its `x`.
            None => self.handed(scope, callee, need, &strip(need)),
            // No parent: nothing of it is there, which is said to whoever
            // uses the value.
            Some(Expr::Bool(false)) => {
                if !matches!(need, Expr::Member(_, name) if name == THERE) {
                    self.changed |= self.doubtful.insert((callee, need.to_string()));
                }
                num(0)
            }
            Some(parent) => self.handed(scope, callee, need, &put(parent, need)),
        }
    }
}

/// A value of the structure above, as the structure that reads writes it
/// when the parent is what `parent` names there: `_parent.x` is the `x` of
/// that.
pub(super) fn put(parent: &Expr, need: &Expr) -> Expr {
    match need {
        Expr::Member(base, name) => Expr::Member(Box::new(put(parent, base)), name.clone()),
        // Only an element with a constant for index is handed.
        Expr::Index(base, index) => Expr::Index(Box::new(put(parent, base)), index.clone()),
        Expr::Call(base, name, args) => {
            Expr::Call(Box::new(put(parent, base)), name.clone(), args.clone())
        }
        _ => parent.clone(),
    }
}
