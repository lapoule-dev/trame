//! What names lead to: a type, an enum, a field, an instance, and the
//! structure or the array that an expression names.

use std::collections::BTreeSet;

use crate::expr::Expr;
use crate::model::{Attr, Enum, InstanceBody, What};

use super::Lowerer;
use super::arrays::Array;
use super::casts::{Cast, seen};
use super::fields::sort;
use super::paths::named_in;
use super::scope::{It, Scope};

/// Through how many computed instances an array or a structure is looked
/// for.
const ALIASES: usize = 8;

/// What an expression that is not a number names.
pub(super) enum Found {
    /// A structure: its type, and how it is named, as in [`Array::of`].
    Structure(usize, Option<Expr>),
    /// A structure of a type chosen among several: the type that has the
    /// field, the place of the field in it, and how the structure is named.
    Choice(usize, usize, Expr),
    Array(Array),
}

impl<'a> Lowerer<'a> {
    /// The type a path names, looked up from a type outwards, then among
    /// the descriptions that its own imports.
    pub(super) fn find_type(&self, from: usize, path: &[String]) -> Option<usize> {
        let (first, rest) = path.split_first()?;
        let named = |nodes: &[usize]| {
            let is = |&&node: &&usize| self.nodes[node].ty.id == *first;
            nodes.iter().find(is).copied()
        };
        let mut found = None;
        let mut at = Some(from);
        while let (None, Some(index)) = (found, at) {
            let node = &self.nodes[index];
            // A root is known inside itself by its own name: read there,
            // it is the type that is read again.
            let itself = node.parent.is_none() && node.ty.id == *first;
            let itself = itself.then(|| self.inner(index));
            found = named(&node.children).or(itself);
            at = node.parent;
        }
        let imported = || {
            let imports = self.library.imports.get(self.nodes[from].file)?;
            let roots: Vec<usize> = imports
                .iter()
                .filter_map(|&file| self.roots.get(file).copied())
                .collect();
            named(&roots)
        };
        let start = found.or_else(imported)?;
        rest.iter().try_fold(start, |ty, part| {
            let is = |&&nested: &&usize| self.nodes[nested].ty.id == *part;
            self.nodes[ty].children.iter().find(is).copied()
        })
    }

    /// The enum a path names: in the type the path leads to, or, with a
    /// bare name, in the nearest type around that has one.
    pub(super) fn find_enum(&self, from: usize, path: &[String]) -> Option<&'a Enum> {
        let (name, types) = path.split_last()?;
        let named = |ty: usize| self.nodes[ty].ty.enums.iter().find(|one| one.id == *name);
        if !types.is_empty() {
            return named(self.find_type(from, types)?);
        }
        let mut at = Some(from);
        while let Some(ty) = at {
            if let Some(found) = named(ty) {
                return Some(found);
            }
            at = self.nodes[ty].parent;
        }
        None
    }

    /// The field that names lead to from a type, each a field of the
    /// structure before it, and the type it stands in.
    pub(super) fn field_named(&self, mut ty: usize, names: &[&str]) -> Option<(usize, &'a Attr)> {
        let (last, through) = names.split_last()?;
        let field = |ty: usize, name: &str| {
            let mut fields = self.nodes[ty].ty.seq.iter();
            fields.find(|attr| attr.id.as_deref() == Some(name))
        };
        let mut through = through.iter();
        while let Some(name) = through.next() {
            let mut fields = self.nodes[ty].ty.seq.iter();
            let place = fields.position(|attr| attr.id.as_deref() == Some(name))?;
            let next = through.as_slice().first().and_then(|name| seen(name));
            ty = match (next, &self.attr_at(ty, place).what) {
                (Some(cast), _) => {
                    through.next();
                    Some(cast).filter(|cast| self.reads(ty, place, *cast))?
                }
                (None, What::User { path, .. }) => self.find_type(ty, path)?,
                _ => return None,
            };
        }
        Some((ty, field(ty, last)?))
    }

    /// The type that reads each type, when there is only one: what
    /// `_parent` is there.
    pub(super) fn parents(&self) -> Vec<Option<usize>> {
        let mut readers = vec![BTreeSet::new(); self.nodes.len()];
        for (reader, node) in self.nodes.iter().enumerate() {
            // A first type that is read again reads the same types both
            // ways: the one that is read again stands for both, as the
            // more general of the two.
            if self.inner(reader) != reader && node.parent.is_none() {
                continue;
            }
            let instances = node.ty.instances.iter();
            let read = instances.filter_map(|instance| match &instance.body {
                InstanceBody::Read { attr, .. } => Some(&**attr),
                InstanceBody::Value { .. } => None,
            });
            for attr in node.ty.seq.iter().chain(read) {
                let mut todo = vec![&attr.what];
                while let Some(what) = todo.pop() {
                    match what {
                        What::User { path, .. } => {
                            if let Some(ty) = self.find_type(reader, path) {
                                readers[ty].insert(reader);
                            }
                        }
                        What::Switch(choice) => {
                            todo.extend(choice.cases.iter().map(|(_, what)| what));
                        }
                        _ => {}
                    }
                }
            }
        }
        let only = |readers: &BTreeSet<usize>| readers.first().copied();
        let one = readers
            .iter()
            .map(|all| only(all).filter(|_| all.len() == 1));
        one.collect()
    }

    /// The first type of the description a type is in.
    fn top(&self, mut ty: usize) -> usize {
        while let Some(parent) = self.nodes[ty].parent {
            ty = parent;
        }
        ty
    }

    /// The structure or the array that an expression names.
    pub(super) fn find(&self, scope: &Scope, expr: &Expr) -> Option<Found> {
        self.find_through(scope, expr, ALIASES)
    }

    pub(super) fn find_through(&self, scope: &Scope, expr: &Expr, left: usize) -> Option<Found> {
        let one = |ty, of| Some(Found::Structure(ty, of));
        match expr {
            Expr::Name(name) => match name.as_str() {
                "_root" => {
                    let top = self.top(scope.ty);
                    one(top, (top != scope.ty).then(|| expr.clone()))
                }
                "_parent" => one(self.above[scope.ty]?, Some(expr.clone())),
                "_" => {
                    let read = matches!(scope.it, It::Other("a structure"));
                    let field = read.then_some(scope.place())?;
                    self.held(scope.ty, field, expr.clone())
                }
                _ => self.find_in(scope, scope.ty, None, name, left),
            },
            Expr::Index(base, index) => match self.find_through(scope, base, left)? {
                Found::Array(array) => {
                    let base = Box::new(self.array_as(&array));
                    let of = Expr::Index(base, index.clone());
                    self.held(array.owner, array.field, of)
                }
                Found::Structure(..) | Found::Choice(..) => None,
            },
            Expr::Cast(base, written) => match self.cast(scope.ty, written) {
                Cast::Type(ty) => self.find_seen(scope, base, ty, left),
                _ => None,
            },
            Expr::Member(base, name) if seen(name).is_some() => {
                self.find_seen(scope, base, seen(name)?, left)
            }
            Expr::Member(base, name) => match self.find_through(scope, base, left)? {
                Found::Array(array) => {
                    let of = named_in(Some(self.array_as(&array)), name);
                    let ends = matches!(name.as_str(), "first" | "last");
                    let found = self.held(array.owner, array.field, of);
                    found.filter(|_| ends)
                }
                Found::Choice(..) => None,
                Found::Structure(ty, of) => match name.as_str() {
                    "_root" if self.top(ty) == self.top(scope.ty) => {
                        self.find_through(scope, &Expr::Name(name.clone()), left)
                    }
                    "_root" => one(self.top(ty), Some(named_in(of, name))),
                    "_parent" => one(self.above[ty]?, Some(named_in(of, name))),
                    _ => self.find_in(scope, ty, of, name, left),
                },
            },
            _ => None,
        }
    }

    /// The structure that a field, or an element of it, holds: `of` is how
    /// it is named.
    fn held(&self, owner: usize, field: usize, of: Expr) -> Option<Found> {
        let what = &self.attr_at(owner, field).what;
        match (sort(what), what) {
            (_, What::User { .. }) => Some(Found::Structure(self.read_by(owner, field)?, Some(of))),
            (Some("a structure"), _) => Some(Found::Choice(owner, field, of)),
            _ => None,
        }
    }

    /// The structure or the array of this name in a type. `of` is how the
    /// structure of that type is named.
    fn find_in(
        &self,
        scope: &Scope,
        owner: usize,
        of: Option<Expr>,
        name: &str,
        left: usize,
    ) -> Option<Found> {
        let ty = self.nodes[owner].ty;
        if ty.params.iter().any(|param| param.id == name) {
            return None;
        }
        let is = |attr: &Attr| attr.id.as_deref() == Some(name);
        let field = ty.seq.iter().position(is);
        if let Some(field) = field.or_else(|| self.instance_at(owner, name)) {
            if self.attr_at(owner, field).repeat.is_some() {
                return Some(Found::Array(Array { owner, field, of }));
            }
            return self.held(owner, field, named_in(of, name));
        }
        // A computed instance is what its value names.
        let instance = ty.instances.iter().find(|instance| instance.id == name)?;
        let InstanceBody::Value { value, .. } = &instance.body else {
            return None;
        };
        let left = left.checked_sub(1)?;
        match &of {
            None => self.find_through(scope, value, left),
            Some(of) => self.find_through(scope, &self.rebased(owner, of, value)?, left),
        }
    }

    /// The name of the field, or of the instance, at a place of a type.
    pub(super) fn name_at(&self, ty: usize, place: usize) -> &'a str {
        let ty = self.nodes[ty].ty;
        match ty.seq.get(place) {
            Some(attr) => attr.id.as_deref().unwrap_or_default(),
            None => &ty.instances[place - ty.seq.len()].id,
        }
    }

    /// The type of the structures that a field reads, when it is one type.
    pub(super) fn read_by(&self, ty: usize, field: usize) -> Option<usize> {
        self.type_of(ty, &self.attr_at(ty, field).what)
    }

    /// The type of the structure that is read, named from this type.
    pub(super) fn type_of(&self, ty: usize, what: &What) -> Option<usize> {
        match what {
            What::User { path, .. } => self.find_type(ty, path),
            _ => None,
        }
    }

    /// The attribute at a place of a type: a field of its sequence, or an
    /// instance after them.
    pub(super) fn attr_at(&self, ty: usize, place: usize) -> &'a Attr {
        let ty = self.nodes[ty].ty;
        match ty.seq.get(place) {
            Some(attr) => attr,
            None => match &ty.instances[place - ty.seq.len()].body {
                InstanceBody::Read { attr, .. } => attr,
                InstanceBody::Value { .. } => unreachable!("only what is read has a place"),
            },
        }
    }

    /// The place of an instance read at a position, by its name: nothing
    /// when a parameter or a field has that name.
    pub(super) fn instance_at(&self, ty: usize, name: &str) -> Option<usize> {
        let ty = self.nodes[ty].ty;
        let index = ty.instances.iter().position(|one| one.id == name)?;
        let shadowed = ty.params.iter().any(|param| param.id == name)
            || ty.seq.iter().any(|attr| attr.id.as_deref() == Some(name));
        let read = matches!(ty.instances[index].body, InstanceBody::Read { .. });
        (read && !shadowed).then_some(ty.seq.len() + index)
    }
}
