//! Which copy of a type is read, where a cast names the type.
//!
//! A type that is handed values of several sorts is written once for each
//! ([`any`](super::any)), and a cast to it is one to the copy that is read.
//! Where the file says which, by the case that a choice takes, what is asked
//! of the structure is asked of each copy that a case reads:
//! `x.as<piece>.len` is `x is piece ? x.as<piece>.len : x.as<piece<str>>.len`.
//! The first name is that of an instance written beside the choice, made of
//! what the choice is made on.
//!
//! These stay refused by name:
//!
//! - a structure that is handed on or compared, of which nothing is asked
//!   there,
//! - an element of an array whose choice depends on the place of each,
//! - a choice made on what may be another value when it is asked again: where
//!   a stream stands, how many elements an array has while it is read, an
//!   instance under an `if`.

use std::collections::BTreeMap;

use crate::expr::{BinOp, Expr};
use crate::model::{Attr, Instance, InstanceBody, Switch, Type, What};
use crate::typing::{Kind, Scope};

use super::any::{At, Known, Taker};

/// How many parts are written at most for the casts of a library: each copy
/// has all that is asked of the structure, and a place may hold others.
pub(super) const MAX_WRITTEN: usize = 1 << 14;

/// How many names and members are followed from one to what it is made of.
const THROUGH: usize = 16;

/// What is between a structure and a copy in the name of what says that it
/// is that copy. No description can write it.
const IS: &str = " is ";

/// Whether an instance is one of those that are added here.
pub(super) fn is_added(id: &str) -> bool {
    id.contains(IS)
}

/// The copies that a structure may be, each with what says that it is, and
/// how many expressions are around the cast, each asking something of the one
/// inside.
struct Ways {
    each: Vec<(Expr, String)>,
    around: usize,
}

/// The instances that are added to each type, by name.
type Added = BTreeMap<usize, BTreeMap<String, Expr>>;

/// The casts of a library, and what is written for them.
pub(super) struct Casts<'k, 'a> {
    known: &'k Known<'a>,
    takers: &'k BTreeMap<At, Taker>,
    /// The instances that say which copy is read, by the type that has them.
    added: Added,
    /// How many more parts may be written.
    left: usize,
}

impl<'k, 'a> Casts<'k, 'a> {
    pub(super) fn new(known: &'k Known<'a>, takers: &'k BTreeMap<At, Taker>) -> Self {
        Casts {
            known,
            takers,
            added: BTreeMap::new(),
            left: MAX_WRITTEN,
        }
    }

    /// The instances to write in a type, once all its casts are.
    pub(super) fn added(&mut self, ty: usize) -> impl Iterator<Item = Instance> {
        let added = self.added.get(&ty).cloned().unwrap_or_default();
        added.into_iter().map(|(id, value)| Instance {
            id,
            body: InstanceBody::Value {
                value,
                enum_name: None,
                cond: None,
                evidence: None,
            },
        })
    }

    /// Names the copy that is read where a cast names the type that it is a
    /// copy of, at any place of an expression of a type.
    pub(super) fn casts(&mut self, from: usize, expr: &mut Expr) {
        if let Some(ways) = self.cast(from, expr) {
            self.choose(expr, &ways);
        }
    }

    /// The same of an expression that something may be asked of. Several
    /// copies are given back where the file says which one it is: what is
    /// asked is then asked of each.
    fn cast(&mut self, from: usize, expr: &mut Expr) -> Option<Ways> {
        let asks = matches!(
            expr,
            Expr::Member(..) | Expr::Index(..) | Expr::Cast(..) | Expr::Call(..)
        );
        let mut parts = expr.parts_mut().into_iter();
        let first = parts.next()?;
        let mut inside = self.cast(from, first);
        if !asks && let Some(ways) = inside.take() {
            self.choose(first, &ways);
        }
        for part in parts {
            self.casts(from, part);
        }
        if let Expr::Cast(base, written) = expr
            && let Some((at, taker)) = self.known.cast_to(self.takers, from, written)
        {
            if let Some(ways) = inside {
                self.choose(base, &ways);
            }
            // `simpler` took out a cast of an array to what it is.
            let kind = self.known.typing.kind(&Scope::of(from), base);
            let mut each = match kind {
                Ok(Kind::Struct(read)) => {
                    let read = self.known.is_one_of(at, taker, read);
                    read.map(|one| (Expr::Bool(true), one))
                        .into_iter()
                        .collect()
                }
                _ if written.ends_with("[]") => Vec::new(),
                _ => (self.ways(from, base, (at, taker), THROUGH)).unwrap_or_default(),
            };
            if each.len() > 1 {
                return Some(Ways { each, around: 0 });
            }
            name(written, each.pop().map(|(_, one)| one).as_deref());
            return None;
        }
        inside.map(|ways| Ways {
            around: ways.around + 1,
            ..ways
        })
    }

    /// Writes what is asked of a structure for each of the copies that it
    /// may be. Where nothing is, or where that is too long, no copy is named.
    fn choose(&mut self, expr: &mut Expr, ways: &Ways) {
        let of = |name: Option<&str>| {
            let mut side = expr.clone();
            let mut cast = &mut side;
            for _ in 0..ways.around {
                cast = cast.parts_mut().swap_remove(0);
            }
            if let Expr::Cast(_, written) = cast {
                self::name(written, name);
            }
            side
        };
        let size = parts(expr) + ways.each.iter().map(|(is, _)| parts(is)).max().unwrap_or(0);
        let written = match (ways.each.split_last(), size * ways.each.len()) {
            (Some(((_, last), others)), size) if ways.around > 0 && self.spend(size).is_some() => {
                let other = of(Some(last));
                others.iter().rev().fold(other, |other, (is, one)| {
                    Expr::Ternary(is.clone().into(), of(Some(one)).into(), other.into())
                })
            }
            _ => of(None),
        };
        *expr = written;
    }

    /// The copies of a type that a structure may be, each with what says
    /// that it is, from the type that names the structure: the cases of the
    /// choice that reads it. Nothing when that is not known.
    fn ways(
        &mut self,
        from: usize,
        structure: &Expr,
        copy_of: (&At, &Taker),
        left: usize,
    ) -> Option<Vec<(Expr, String)>> {
        let left = left.checked_sub(1)?;
        let known = self.known;
        let kind = |of: &Expr| known.typing.kind(&Scope::of(from), of).ok();
        let (mut base, mut elements) = (structure, false);
        match base {
            Expr::Index(array, _) => (base, elements) = (array, true),
            Expr::Member(array, name)
                if matches!(&**name, "first" | "last")
                    && matches!(kind(array), Some(Kind::List(_))) =>
            {
                (base, elements) = (array, true);
            }
            _ => {}
        }
        let (owner, id, around) = match base {
            Expr::Cast(of, any) if any == "struct" && !elements => {
                return self.ways(from, of, copy_of, left);
            }
            Expr::Name(id) => (from, id, None),
            Expr::Member(of, id) => match kind(of)? {
                Kind::Struct(owner) => (owner, id, Some(of)),
                _ => return None,
            },
            _ => return None,
        };
        let node = known.typing.tree().nodes()[owner].ty;
        let asked = |copy: &str| format!("{id}{IS}{copy}");
        let new = |added: &Added, copy: &str| {
            let here = added.get(&owner);
            here.is_none_or(|here| !here.contains_key(&asked(copy)))
        };
        let copies: Vec<(Option<Expr>, String)> = match made(node, id)? {
            Made::Read(attr) => {
                let What::Switch(choice) = &attr.what else {
                    return None;
                };
                let steady = known.is_steady(owner, &choice.on, THROUGH);
                let read = steady.then(|| self.cases(owner, choice, copy_of))?;
                let mut copies: Vec<&String> =
                    read.iter().filter_map(|(_, one)| one.into()).collect();
                copies.sort();
                copies.dedup();
                let mut each = Vec::new();
                for &copy in &copies {
                    let is = (copies.len() > 1 && new(&self.added, copy))
                        .then(|| is_taken(&choice.on, &read, copy));
                    self.spend(is.as_ref().map_or(0, parts))?;
                    each.push((is, copy.clone()));
                }
                each
            }
            Made::Value(value) if !elements => {
                let each = self.ways(owner, value, copy_of, left)?;
                each.into_iter()
                    .map(|(is, copy)| (Some(is), copy))
                    .collect()
            }
            _ => return None,
        };
        let several = copies.len() > 1;
        let ask = |(is, copy): (Option<Expr>, String)| {
            let asked = asked(&copy);
            let member = match around {
                Some(of) => Expr::Member(of.clone(), asked.clone()),
                None => Expr::Name(asked.clone()),
            };
            if let Some(is) = is.filter(|_| several) {
                self.added.entry(owner).or_default().insert(asked, is);
            }
            (member, copy)
        };
        Some(copies.into_iter().map(ask).collect())
    }

    /// The cases of a choice, each with its key and with the copy of a type
    /// that it reads, if it is one.
    fn cases<'c>(
        &self,
        owner: usize,
        choice: &'c Switch<What>,
        (at, taker): (&At, &Taker),
    ) -> Vec<(Option<&'c Expr>, Option<String>)> {
        let copy = |what: &What| match what {
            What::User { path, .. } => {
                let read = self.known.typing.tree().find_type(owner, path)?;
                self.known.is_one_of(at, taker, read)
            }
            _ => None,
        };
        let cases = choice.cases.iter();
        cases
            .map(|(key, what)| (key.as_ref(), copy(what)))
            .collect()
    }

    /// Counts what is written. Nothing when it is too much.
    fn spend(&mut self, parts: usize) -> Option<()> {
        self.left = self.left.checked_sub(parts)?;
        Some(())
    }
}

/// What says that a choice reads this copy: the first case with its key
/// does, or the one without where there is none.
fn is_taken(on: &Expr, cases: &[(Option<&Expr>, Option<String>)], copy: &str) -> Expr {
    let this = |read: &Option<String>| Expr::Bool(read.as_deref() == Some(copy));
    let other = cases.iter().find(|(key, _)| key.is_none());
    let other = other.map_or(Expr::Bool(false), |(_, read)| this(read));
    let keys = cases.iter().filter_map(|(key, read)| Some(((*key)?, read)));
    keys.rev().fold(other, |other, (key, read)| {
        let is = Expr::Binary(BinOp::Eq, on.clone().into(), key.clone().into());
        Expr::Ternary(is.into(), this(read).into(), other.into())
    })
}

impl Known<'_> {
    /// Whether an expression of a type is the same whenever it is asked for,
    /// once a field that asked for it is read.
    fn is_steady(&self, ty: usize, expr: &Expr, left: usize) -> bool {
        let Some(left) = left.checked_sub(1) else {
            return false;
        };
        let node = self.typing.tree().nodes()[ty].ty;
        let steady = |of: &Expr| self.is_steady(ty, of, left);
        match expr {
            Expr::Name(name) if node.params.iter().any(|param| param.id == *name) => true,
            Expr::Name(name) => match made(node, name) {
                Some(Made::Read(attr)) => {
                    let once = match &attr.what {
                        What::Switch(choice) => self.is_steady(ty, &choice.on, left),
                        _ => true,
                    };
                    let in_order = node.seq.iter().any(|field| std::ptr::eq(field, attr));
                    in_order || once && attr.cond.is_none()
                }
                Some(Made::Value(value)) => self.is_steady(ty, value, left),
                None => false,
            },
            Expr::Member(of, name) => match self.typing.kind(&Scope::of(ty), of) {
                Ok(Kind::Struct(owner)) => {
                    let around =
                        matches!(&**of, Expr::Name(of) if of == "_parent" || of == "_root");
                    (around || steady(of)) && self.is_steady(owner, &Expr::Name(name.clone()), left)
                }
                Ok(
                    Kind::Int | Kind::Float | Kind::Bool | Kind::Enum(_) | Kind::Str | Kind::Bytes,
                ) => steady(of),
                _ => false,
            },
            _ => expr.parts().into_iter().all(steady),
        }
    }
}

/// What a name of a type is, when it is no parameter.
enum Made<'m> {
    Read(&'m Attr),
    /// It always has this value.
    Value(&'m Expr),
}

fn made<'m>(node: &'m Type, name: &str) -> Option<Made<'m>> {
    if node.params.iter().any(|param| param.id == name) {
        return None;
    }
    if let Some(attr) = node
        .seq
        .iter()
        .find(|attr| attr.id.as_deref() == Some(name))
    {
        return Some(Made::Read(attr));
    }
    match &node.instances.iter().find(|one| one.id == name)?.body {
        InstanceBody::Read { attr, .. } => Some(Made::Read(attr)),
        InstanceBody::Value {
            value, cond: None, ..
        } => Some(Made::Value(value)),
        InstanceBody::Value { .. } => None,
    }
}

/// Writes the name of a copy where a cast names the type that it is one of.
/// Without one nothing has the name that is written, and `not_cast` refuses
/// it.
fn name(written: &mut String, copy: Option<&str>) {
    let (one, array) = match written.strip_suffix("[]") {
        Some(one) => (one, "[]"),
        None => (&written[..], ""),
    };
    let (path, last) = match one.rsplit_once("::") {
        Some((path, last)) => (format!("{path}::"), last),
        None => (String::new(), one),
    };
    let copy = copy.map_or_else(|| format!("{last}<>"), str::to_string);
    *written = format!("{path}{copy}{array}");
}

/// How many parts an expression has, itself included.
fn parts(expr: &Expr) -> usize {
    let (mut count, mut left) = (0, vec![expr]);
    while let Some(part) = left.pop() {
        count += 1;
        left.extend(part.parts());
    }
    count
}
