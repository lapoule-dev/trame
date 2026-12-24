//! What names lead to: a type, an enum, a field, an instance, and the
//! structure or the array that an expression names.

use crate::expr::Expr;
use crate::model::tree::{from_top, look_up};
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
    /// the descriptions that its own imports: see [`look_up`]. A path that
    /// starts with an empty name is looked up from the first type of the
    /// description.
    pub(super) fn find_type(&self, from: usize, path: &[String]) -> Option<usize> {
        let found = self.look(from, path, |ty, name| {
            let around = || {
                self.nodes[ty]
                    .parent
                    .is_none()
                    .then(|| self.beyond(ty, name))
            };
            self.inside(ty, name).or_else(|| around()?)
        });
        found.or_else(|| self.not_defined(from, path))
    }

    /// The type that stands for one that this names and that nothing
    /// defines, where the description says that it may name such types.
    fn not_defined(&self, from: usize, path: &[String]) -> Option<usize> {
        let opaque = *self.opaque.get(path)?;
        let file = self.library.roots.get(self.nodes[from].file)?;
        file.opaque_types.then_some(opaque)
    }

    /// The enum a path names: its last name is that of an enum, which is
    /// looked for outwards as each type before it is.
    pub(super) fn find_enum(&self, from: usize, path: &[String]) -> Option<&'a Enum> {
        self.look(from, path, |ty, name| {
            self.nodes[ty].ty.enums.iter().find(|one| one.id == name)
        })
    }

    fn look<T>(
        &self,
        from: usize,
        path: &[String],
        last: impl Fn(usize, &str) -> Option<T>,
    ) -> Option<T> {
        let (top, names) = from_top(path);
        let from = if top { self.top(from) } else { from };
        let parent = |ty: usize| self.nodes[ty].parent;
        let inside = |ty: usize, name: &str| self.inside(ty, name);
        let beyond = |ty: usize, name: &str| self.beyond(ty, name);
        look_up(from, names, parent, inside, beyond, last)
    }

    /// The type of a name nested in a type.
    fn inside(&self, ty: usize, name: &str) -> Option<usize> {
        let mut nested = self.nodes[ty].children.iter().copied();
        nested.find(|&nested| self.nodes[nested].ty.id == name)
    }

    /// What a name is that no type of a description has, from its first
    /// type. A root is known inside itself by its own name: read there, it
    /// is the type that is read again. Any other name is that of a
    /// description that is imported, or that is read with it.
    fn beyond(&self, top: usize, name: &str) -> Option<usize> {
        let node = &self.nodes[top];
        if node.ty.id == name {
            return Some(self.inner(top));
        }
        let imports = self.library.imports.get(node.file).into_iter().flatten();
        let others = match self.loaded.binary_search(&node.file) {
            Ok(_) => &self.loaded[..],
            Err(_) => &[],
        };
        let known = imports.chain(others);
        let mut roots = known.filter_map(|&file| self.roots.get(file));
        roots.find(|&&root| self.nodes[root].ty.id == name).copied()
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
                (None, what) => self.type_of(ty, what)?,
            };
        }
        Some((ty, field(ty, last)?))
    }

    /// The first type of the description a type is in.
    pub(super) fn top(&self, mut ty: usize) -> usize {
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
        match (self.read_by(owner, field), what) {
            (Some(ty), _) => Some(Found::Structure(ty, Some(of))),
            (None, What::User { .. }) => None,
            _ => (sort(what) == Some("a structure")).then_some(Found::Choice(owner, field, of)),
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
                let handed = None;
                return Some(Found::Array(Array {
                    owner,
                    field,
                    of,
                    handed,
                }));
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
            Some(of) => self.find_through(scope, &self.rebased(scope, owner, of, value)?, left),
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

    /// The type of the structure that is read, named from this type: that
    /// of a choice whose types are all the same one, whatever they are
    /// handed.
    pub(super) fn type_of(&self, ty: usize, what: &What) -> Option<usize> {
        match what {
            What::User { path, .. } => self.find_type(ty, path),
            What::Switch(choice) => {
                let mut all = choice.cases.iter().map(|(_, what)| self.type_of(ty, what));
                let first = all.next()??;
                all.all(|next| next == Some(first)).then_some(first)
            }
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
