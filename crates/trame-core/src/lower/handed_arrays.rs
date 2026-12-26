//! An element of an array that a type is handed, at a place that only that
//! type works out, where no description says how many elements there are.
//!
//! ```text
//! seq: [{id: x, type: u1, repeat: expr, repeat-expr: n}, {id: y, type: pa(x)}]
//! types:
//!   pa: {params: [{id: p, type: "u1[]"}], seq: [{id: a, type: u1}, {id: b, size: "p[a]"}]}
//! ```
//!
//! Whoever hands the array does not know the place, and there is no telling
//! how many elements to hand instead (`far_lists`). The array is written down
//! as it is read (`noted`), and the type is handed where the last record is:
//! it goes back from there to the element it wants.
//!
//! What a record says and where is known of an array of the description. So
//! the arrays that are handed for the parameter are looked for, wherever the
//! type is read and through the types that hand a parameter on. There may be
//! several, whose elements are of one type: they write down the same, in the
//! same order. An element is refused where a list that an expression makes is
//! handed too, and where the elements are not of one type: the type is then
//! written once for each kind of list, when that is known (`any`).

use std::collections::BTreeSet;

use crate::expr::Expr;
use crate::model::{Repeat, What};

use super::Lowerer;
use super::arrays::{Array, Pick};
use super::fields::sort;
use super::names::Found;
use super::paths::{anchor, handed_whole};
use super::scope::Scope;
use super::sides::computed;
use super::text::read;
use super::values::Sort;

/// How many expressions are looked at to say which arrays are handed.
const LOOKS: usize = 256;

/// What an array is that a type is handed.
#[derive(Clone)]
pub(super) struct Handed {
    /// What the type names it.
    pub(super) named: Expr,
    /// The other arrays that are handed under this name, each a type and the
    /// place of the field in it.
    others: Vec<(usize, usize)>,
}

/// What is looked at to say which arrays are handed.
struct Looks {
    /// How many expressions may still be.
    left: usize,
    /// The parameters that were, each a type and its place there.
    params: BTreeSet<(usize, usize)>,
    /// The arrays, as [`Handed`] has them.
    found: BTreeSet<(usize, usize)>,
}

impl Looks {
    fn new() -> Looks {
        Looks {
            left: LOOKS,
            params: BTreeSet::new(),
            found: BTreeSet::new(),
        }
    }
}

/// A kind of list: an element is found in the same way in all that are of one.
#[derive(Clone, PartialEq)]
pub(super) enum KindOfList {
    /// An array that is read, by what says how its elements are written
    /// down. Those of structures are of one kind, whatever their types: a
    /// structure is asked by the name of one type.
    Read(String),
    /// Any other, by how many elements it has.
    Of(usize),
}

impl Array {
    /// The array and, of one that is handed, the others that are handed in
    /// its place.
    pub(super) fn all(&self) -> Vec<(usize, usize)> {
        let others = self.handed.iter().flat_map(|handed| &handed.others);
        let first = (self.owner, self.field);
        [first].into_iter().chain(others.copied()).collect()
    }
}

impl Lowerer<'_> {
    /// The array that an expression takes an element of: one that is read,
    /// or one that the type is handed.
    pub(super) fn array_of(&self, scope: &Scope, base: &Expr, pick: &Pick) -> Option<Array> {
        match self.find(scope, base) {
            Some(Found::Array(array)) => Some(array),
            Some(_) => None,
            None => self.array_handed(scope, base, pick),
        }
    }

    /// An array that the type being written is handed and takes an element
    /// of, at a place that it works out. At any other, whoever hands the
    /// array is asked for the element.
    pub(super) fn array_handed(&self, scope: &Scope, base: &Expr, pick: &Pick) -> Option<Array> {
        let Pick::At(at) = pick else {
            return None;
        };
        if self.takes_whole(scope.ty, anchor(base)) && self.is_known_outside(scope.ty, at) {
            return None;
        }
        if !handed_whole(base) {
            return self.array_in_one(scope, base);
        }
        let mut looks = Looks::new();
        self.arrays_named(scope.ty, base, &mut looks)?;
        let mut all = looks.found.into_iter();
        let (owner, field) = all.next()?;
        let others: Vec<(usize, usize)> = all.collect();
        let alike = |other: &(usize, usize)| self.are_alike((owner, field), *other);
        others.iter().all(alike).then(|| Array {
            owner,
            field,
            of: Some(base.clone()),
            handed: Some(Handed {
                named: base.clone(),
                others,
            }),
        })
    }

    /// What kind of list an expression of a type is. Nothing when it is not
    /// known, or may be several.
    pub(super) fn kind_of_list(&self, ty: usize, expr: &Expr) -> Option<KindOfList> {
        let mut looks = Looks::new();
        if self.arrays_named(ty, expr, &mut looks).is_none() {
            return self.count_of_list(ty, expr).map(KindOfList::Of);
        }
        let kind = |(ty, field): (usize, usize)| {
            let what = &self.attr_at(ty, field).what;
            match sort(what) {
                Some("a structure") => String::new(),
                _ => format!("{what:?} {:?}", self.encoding(ty)),
            }
        };
        let mut kinds: BTreeSet<String> = looks.found.into_iter().map(kind).collect();
        let one = kinds.pop_first()?;
        kinds.is_empty().then_some(KindOfList::Read(one))
    }

    /// An array that an element of such an array has: that structure is asked
    /// where it is, as for one of an array that is read.
    fn array_in_one(&self, scope: &Scope, base: &Expr) -> Option<Array> {
        let Expr::Member(of, name) = base else {
            return None;
        };
        let Sort::Structure(owner) = self.sort_here(scope, of) else {
            return None;
        };
        let node = self.nodes[owner].ty;
        if node.params.iter().any(|param| param.id == *name) {
            return None;
        }
        let mut fields = node.seq.iter();
        let field = fields.position(|attr| attr.id.as_ref() == Some(name));
        let field = field.or_else(|| self.instance_at(owner, name))?;
        self.attr_at(owner, field).repeat.as_ref()?;
        Some(Array {
            owner,
            field,
            of: Some(Expr::clone(of)),
            handed: None,
        })
    }

    /// Finds the arrays that an expression of a type may name. Nothing when it
    /// may be anything else.
    fn arrays_named(&self, ty: usize, expr: &Expr, looks: &mut Looks) -> Option<()> {
        looks.left = looks.left.checked_sub(1)?;
        match expr {
            Expr::Ternary(_, one, other) => {
                self.arrays_named(ty, one, looks)?;
                self.arrays_named(ty, other, looks)
            }
            Expr::Name(name) => {
                let node = self.nodes[ty].ty;
                if let Some(place) = node.params.iter().position(|param| param.id == *name) {
                    return self.arrays_argued((ty, place), looks);
                }
                if let Some((value, _)) = computed(node, name) {
                    return self.arrays_named(ty, value, looks);
                }
                let mut fields = node.seq.iter();
                let field = fields.position(|attr| attr.id.as_ref() == Some(name));
                let field = field.or_else(|| self.instance_at(ty, name))?;
                let whole = matches!(
                    self.attr_at(ty, field).repeat,
                    Some(Repeat::Times(_) | Repeat::ToEnd | Repeat::Until(_))
                );
                whole.then(|| {
                    looks.found.insert((ty, field));
                })
            }
            Expr::Member(of, name) => match self.sort_in(ty, None, of, &mut { LOOKS }) {
                Sort::Structure(of) => self.arrays_named(of, &Expr::Name(name.clone()), looks),
                _ => None,
            },
            _ => None,
        }
    }

    /// The same of a parameter, by its place: what each field hands for it
    /// that reads the type. A type may hand a parameter on to itself, and one
    /// that nobody reads hands nothing.
    fn arrays_argued(&self, (ty, place): (usize, usize), looks: &mut Looks) -> Option<()> {
        if !looks.params.insert((ty, place)) {
            return Some(());
        }
        for (caller, node) in self.nodes.iter().enumerate() {
            for (what, _) in read(node.ty) {
                let What::User { args, .. } = what else {
                    continue;
                };
                if self.structure_of(caller, what) == Some(ty) {
                    self.arrays_named(caller, args.get(place)?, looks)?;
                }
            }
        }
        Some(())
    }

    /// Whether the elements of two arrays are written down in the same way.
    fn are_alike(&self, one: (usize, usize), other: (usize, usize)) -> bool {
        let [(a, one), (b, other)] = [one, other].map(|(ty, field)| {
            let what = &self.attr_at(ty, field).what;
            (ty, what)
        });
        match (self.type_of(a, one), self.type_of(b, other)) {
            (Some(one), Some(other)) => one == other,
            // The types of a choice are named in the type that has it.
            (None, None) => {
                let several = sort(one) == Some("a structure");
                one == other && !several && self.encoding(a) == self.encoding(b)
            }
            _ => false,
        }
    }
}
