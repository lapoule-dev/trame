//! Composites: a description that is used by its content hash, and given
//! types as well as values ([`What::Composite`], [`What::TypeParam`]).
//!
//! A composite that is given types is written once for each distinct list
//! of types it is given: a use. A use is the types of the composite again,
//! as types of their own, so everything that is kept for a type, its rules
//! and its fields among it, is kept for a use. The same composite given the
//! same types is one use, wherever it is written: its rules are written
//! once and called again. A composite that takes no type is its own only
//! use.
//!
//! What is given is settled where the use is written, before anything is
//! read: names, byte order and arguments are those of the type that writes
//! it. A number is given with its byte order, a type of the description by
//! what its name leads to there, another composite as the use it is, and a
//! type parameter as what the use around was itself given. An argument of
//! a type that is given must be a constant: nothing carries a value from
//! where the use is written to where the type is read.
//!
//! A composite takes nothing else from the structure around a use. The
//! first type of a description has no `_parent`, used by its hash or not,
//! and a number that says no byte order has none there. A use starts at a
//! whole byte, as bytes do: the bits that the fields before it left of a
//! byte are passed. What it leaves of its last byte is treated as for a
//! type that a field names. In a type that is given, `_parent` is the use
//! that reads it, as long as nothing else reads that type.
//!
//! A field that holds a composite, or what a type parameter stands for, is
//! a structure in the data, or the number that was given. A use is text
//! when its types read nothing but text, as any type: it depends on what
//! the use is given.
//!
//! No expression names what such a field holds yet (`list.count`), nor its
//! size, nor the number that a type parameter reads: each is refused by
//! name, the first under the name that a choice of types has.
//!
//! Every use is found before the first rule is written, each from the type
//! that writes it, those of a use among them. Composites are named by
//! their hash, so none holds itself and this ends; two bounds keep it
//! short. Composites are given to one another no more than
//! [`MAX_GIVEN_DEPTH`] deep in a field, and a library has no more than
//! [`MAX_USES`] uses, which a few composites that each use the next twice
//! would otherwise pass. Beyond either, the use is refused by name.

use std::collections::HashMap;

use crate::expr::Expr;
use crate::hash::Hash;
use crate::model::hash::Hashes;
use crate::model::store::MAX_TYPE_ARG_DEPTH;
use crate::model::tree::Tree;
use crate::model::{Attr, Endian, Number, Type, What};
use crate::plan::Op;
use crate::prim::Prim;

use super::numbers::word;
use super::scope::Scope;
use super::text::read;
use super::{Lowerer, Node, Reading};

/// How deep composites may be given to one another in a field, the one
/// that the field holds being the first: what the stored form of a library
/// holds.
pub const MAX_GIVEN_DEPTH: usize = MAX_TYPE_ARG_DEPTH;

/// How many uses of composites a library may have, those that take no type
/// aside.
pub const MAX_USES: usize = 1024;

/// What a use cannot be, by name.
type Refused = String;

/// What a use gives for a type parameter, as it is read.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
enum Given {
    Number(Prim),
    /// A type by its place among the types, with its arguments: a type of
    /// the description that writes the use, or the first type of a use.
    Type(usize, Vec<i128>),
}

/// The composites of a library and their uses.
#[derive(Default)]
pub(super) struct Composites {
    /// The first type of each description, by its hash.
    roots: HashMap<Hash, usize>,
    /// The first type of each use, by the composite and what it is given.
    uses: HashMap<(usize, Vec<Given>), usize>,
    /// What each use is given, by its first type.
    given: HashMap<usize, Vec<Given>>,
    /// The type that each type of a use is a copy of.
    origin: HashMap<usize, usize>,
}

impl<'a> Lowerer<'a> {
    /// Finds every use of a composite, and makes the types of each.
    pub(super) fn find_uses(&mut self) {
        let composite = |(what, _): &(&What, bool)| matches!(what, What::Composite { .. });
        let uses = |node: &Node| read(node.ty).iter().any(composite);
        if !self.nodes.iter().any(uses) {
            return;
        }
        let tree = Tree::new(self.library);
        let hashes = Hashes::of(&tree);
        let roots = self.roots.iter();
        self.composites.roots = roots.map(|&root| (hashes.get(root), root)).collect();
        // The types of a use come after those that were there: each is
        // looked at in its turn, for the uses that it writes itself.
        let mut next = 0;
        while next < self.nodes.len() {
            let ty: &'a Type = self.nodes[next].ty;
            for (what, _) in read(ty) {
                self.make(next, what, 0);
            }
            next += 1;
        }
    }

    /// Makes the use that a type writes, after those that it is given.
    /// Nothing is made of a use that cannot be: it is refused where it is
    /// read.
    fn make(&mut self, from: usize, what: &'a What, depth: usize) {
        let What::Composite { hash, types, .. } = what else {
            return;
        };
        if depth == MAX_GIVEN_DEPTH {
            return;
        }
        for given in types {
            self.make(from, given, depth + 1);
        }
        let Some(&root) = self.composites.roots.get(hash) else {
            return;
        };
        if types.is_empty() || types.len() != self.nodes[root].ty.type_params.len() {
            return;
        }
        let given = types.iter().map(|what| self.settled(from, what, depth));
        let Ok(given) = given.collect::<Result<Vec<Given>, Refused>>() else {
            return;
        };
        let key = (root, given);
        if self.composites.uses.len() == MAX_USES || self.composites.uses.contains_key(&key) {
            return;
        }
        let made = self.copy(root, &key.1);
        self.composites.given.insert(made, key.1.clone());
        self.composites.uses.insert(key, made);
    }

    /// The first type of the description, or of the use, that a type is in.
    fn top_of(&self, mut ty: usize) -> usize {
        while let Some(parent) = self.nodes[ty].parent {
            ty = parent;
        }
        ty
    }

    /// The type that a type of a use is a copy of, or the type itself.
    pub(super) fn origin(&self, ty: usize) -> usize {
        self.composites.origin.get(&ty).copied().unwrap_or(ty)
    }

    /// The first type of the use of a composite that a type writes: the
    /// composite itself when it takes no type.
    fn use_at(
        &self,
        from: usize,
        hash: Hash,
        types: &[What],
        depth: usize,
    ) -> Result<usize, Refused> {
        let Some(&root) = self.composites.roots.get(&hash) else {
            return Err("composite/not found".into());
        };
        if types.len() != self.nodes[root].ty.type_params.len() {
            return Err("composite/types that do not match its type parameters".into());
        }
        if types.is_empty() {
            return Ok(root);
        }
        let given = types.iter().map(|what| self.settled(from, what, depth));
        let given = given.collect::<Result<Vec<Given>, Refused>>()?;
        // Every use was made before anything was read, up to the bound.
        let made = self.composites.uses.get(&(root, given));
        made.copied()
            .ok_or_else(|| format!("composite/more than {MAX_USES} uses"))
    }

    /// What a type gives a composite, as the composite will read it.
    fn settled(&self, from: usize, what: &What, depth: usize) -> Result<Given, Refused> {
        let constants = |args: &[Expr]| {
            // One that 64 bits hold, with a sign or without.
            let held = |arg| self.known(from, arg).filter(|value| word(*value).is_some());
            let all: Option<Vec<i128>> = args.iter().map(held).collect();
            all.ok_or("composite/type given with an argument that is not a constant")
        };
        match what {
            What::Number(Number::Exact(prim)) => Ok(Given::Number(*prim)),
            What::Number(number) => match self.endian(from) {
                Some((_, Endian::Fixed(order))) => Ok(Given::Number(number.prim(*order))),
                Some((_, Endian::Switch(_))) => {
                    Err("composite/number given under a byte order that a value chooses".into())
                }
                None => Err("type/number with no byte order".into()),
            },
            What::User { path, args } => match self.find_type(from, path) {
                Some(ty) => Ok(Given::Type(ty, constants(args)?)),
                None => Err("type/not found".into()),
            },
            What::Composite { hash, args, types } => {
                if depth + 1 == MAX_GIVEN_DEPTH {
                    return Err(format!("composite/given more than {MAX_GIVEN_DEPTH} deep"));
                }
                let made = self.use_at(from, *hash, types, depth + 1)?;
                Ok(Given::Type(made, constants(args)?))
            }
            What::TypeParam(name) => {
                let top = self.top_of(from);
                let declared = &self.nodes[top].ty.type_params;
                let index = declared.iter().position(|declared| declared == name);
                let given = self.composites.given.get(&top);
                match (index, given) {
                    (None, _) => Err("composite/type parameter that is not declared".into()),
                    (_, None) => Err("composite/type parameter that nothing gives".into()),
                    (Some(index), Some(given)) => Ok(given[index].clone()),
                }
            }
            _ => Err("composite/given what cannot be given".into()),
        }
    }

    /// The types of a composite again, for a use: the place of the first.
    fn copy(&mut self, root: usize, given: &[Given]) -> usize {
        let shown: Vec<String> = given.iter().map(|given| self.shown(given)).collect();
        let made = self.nodes.len();
        // Types nest as deep as a description says: no recursion here.
        let mut left = vec![(root, None::<usize>)];
        while let Some((from, parent)) = left.pop() {
            let index = self.nodes.len();
            let ty = self.nodes[from].ty;
            let path = match parent {
                Some(parent) => format!("{}::{}", self.nodes[parent].path, ty.id),
                None => format!("{}<{}>", ty.id, shown.join(", ")),
            };
            if let Some(parent) = parent {
                self.nodes[parent].children.push(index);
            }
            let children = Vec::new();
            let file = self.nodes[from].file;
            self.composites.origin.insert(index, self.origin(from));
            self.nodes.push(Node {
                ty,
                parent,
                file,
                path,
                children,
            });
            let nested = self.nodes[from].children.iter().rev();
            left.extend(nested.map(|&nested| (nested, Some(index))));
        }
        made
    }

    /// What is given, as the name of a use says it.
    fn shown(&self, given: &Given) -> String {
        match given {
            Given::Number(prim) => prim.name().to_string(),
            Given::Type(ty, args) if args.is_empty() => self.nodes[*ty].path.clone(),
            Given::Type(ty, args) => {
                let args: Vec<String> = args.iter().map(|arg| arg.to_string()).collect();
                format!("{}({})", self.nodes[*ty].path, args.join(", "))
            }
        }
    }

    /// The type of the structure that a field reads, named from this type:
    /// a type by its name, the use of a composite, or the type that a use
    /// gives for a type parameter.
    pub(super) fn structure_of(&self, from: usize, what: &What) -> Option<usize> {
        match what {
            What::User { path, .. } => self.find_type(from, path),
            What::Composite { hash, types, .. } => self.use_at(from, *hash, types, 0).ok(),
            What::TypeParam(_) => match self.settled(from, what, 0) {
                Ok(Given::Type(ty, _)) => Some(ty),
                _ => None,
            },
            _ => None,
        }
    }

    /// A field that holds a composite, or what the use gives for a type
    /// parameter: a call to the rule of the use or of the type given, or
    /// the number given. It is the field `id` when it is a structure.
    pub(super) fn of_use(
        &mut self,
        scope: &mut Scope,
        attr: &Attr,
        what: &What,
        id: Option<u32>,
    ) -> Vec<Op> {
        let structure = |lowerer: &mut Self, scope: &Scope| {
            id.unwrap_or_else(|| lowerer.field(scope, attr, Reading::Structure))
        };
        let found = match what {
            What::Composite { hash, args, types } => {
                let made = self.use_at(scope.ty, *hash, types, 0);
                made.map(|made| (made, args.clone()))
            }
            _ => match self.settled(scope.ty, what, 0) {
                Ok(Given::Number(prim)) => {
                    let id = self.field(scope, attr, Reading::Number(prim));
                    let read = Op::Prim { prim, into: None };
                    return self.fitted(scope, attr, id, Vec::new(), read);
                }
                Ok(Given::Type(ty, args)) => {
                    let args = args.iter().map(|&arg| Expr::Int(arg));
                    Ok((ty, args.collect()))
                }
                Err(construct) => Err(construct),
            },
        };
        match found {
            Ok((callee, args)) => {
                let id = structure(self, scope);
                self.called(scope, attr, id, callee, &args)
            }
            Err(construct) => vec![self.no(scope, construct)],
        }
    }
}
