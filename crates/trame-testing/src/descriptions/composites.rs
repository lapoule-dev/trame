//! The structures of a description, used as composites.
//!
//! A Kaitai description has no way to say a composite, so none is drawn in
//! one. But a structure that takes nothing from those around it is the same
//! as one: it is taken out of the description, defined in the library, and
//! used by its hash. What is read is the same, and so is what is written.

use trame_core::hash::Hash;
use trame_core::model::deps::{Deps, Target, Via};
use trame_core::model::tree::Tree;
use trame_core::model::{InstanceBody, Library, Type, What};

use crate::lowering::made;

/// What holds the place of what a composite is given.
const GIVEN: &str = "of";

/// The same description, in which each structure that can be a composite is
/// one, those that use others too: with how many there are. The first number
/// that such a structure reads is given to it, as a type is, when it can be.
///
/// A plan does not say all that a description may ask of a composite, such
/// as what one of its fields is worth: a structure that would have more
/// refused as one stays what it was.
pub fn composed(mut library: Library) -> (Library, usize) {
    let unread = |library: &Library| Some(made(library).ok()?.unread.len());
    let Some(before) = unread(&library) else {
        return (library, 0);
    };
    let (mut count, mut left) = (0, Vec::new());
    while let Some(name) = lone(&library, &left) {
        let ways = [true, false].map(|gives| with(&library, &name, gives));
        let is_taken = |library: &Library| unread(library) == Some(before);
        match ways.into_iter().find(is_taken) {
            Some(one) => (library, count) = (one, count + 1),
            None => left.push(name),
        }
    }
    (library, count)
}

/// A type of the description that names no type and no enum, takes nothing
/// from those around it but what its numbers and texts are by default, and
/// that no expression names.
fn lone(library: &Library, left: &[String]) -> Option<String> {
    let tree = Tree::new(library);
    let deps = Deps::of(&tree);
    let is_named = |ty: usize| {
        let mut refs = (0..tree.nodes().len()).flat_map(|of| deps.refs(of));
        let uses = [Via::Field, Via::Instance, Via::Case];
        refs.any(|one| one.target == Target::Type(ty) && !uses.contains(&one.via))
    };
    let is_lone = |ty: &usize| {
        let outside = deps.outside(*ty);
        let mut refs = deps.refs(*ty).iter();
        !(outside.parent || outside.root)
            && refs.all(|one| one.via == Via::Composite)
            && !is_named(*ty)
            && !left.contains(&tree.nodes()[*ty].ty.id)
    };
    let nested = &tree.nodes()[tree.roots()[0]].children;
    let ty = nested.iter().copied().find(is_lone)?;
    Some(tree.nodes()[ty].ty.id.clone())
}

/// The library with this type as a composite, which `gives` its first
/// number to it or not.
fn with(library: &Library, name: &str, gives: bool) -> Library {
    let mut library = library.clone();
    let root = &mut library.roots[0];
    let at = root.types.iter().position(|ty| ty.id == name);
    let mut ty = root.types.remove(at.expect("it is there"));
    // It takes nothing from around it: it says these itself.
    ty.endian = ty.endian.or_else(|| root.endian.clone());
    ty.bit_endian = ty.bit_endian.or(root.bit_endian);
    ty.encoding = ty.encoding.or_else(|| root.encoding.clone());
    let mut read = ty.seq.iter_mut().map(|attr| &mut attr.what);
    let number = read.find(|what| gives && matches!(what, What::Number(_)));
    let given = number.map(|what| std::mem::replace(what, What::TypeParam(GIVEN.into())));
    ty.type_params = given.iter().map(|_| GIVEN.into()).collect();
    let types: Vec<What> = given.into_iter().collect();
    let hash = library.define(ty);
    used(&mut library.roots[0], name, hash, &types);
    library
}

/// Has a type and those nested in it use a composite where they used the
/// type of this name.
fn used(ty: &mut Type, name: &str, hash: Hash, types: &[What]) {
    let read = ty
        .instances
        .iter_mut()
        .filter_map(|one| match &mut one.body {
            InstanceBody::Read { attr, .. } => Some(&mut attr.what),
            _ => None,
        });
    let all = ty.seq.iter_mut().map(|attr| &mut attr.what).chain(read);
    for what in all {
        let cases: Vec<&mut What> = match what {
            What::Switch(chosen) => chosen.cases.iter_mut().map(|(_, case)| case).collect(),
            one => vec![one],
        };
        for what in cases {
            if let What::User { path, args } = what
                && path.len() == 1
                && path[0] == name
            {
                let (args, types) = (std::mem::take(args), types.to_vec());
                *what = What::Composite { hash, args, types };
            }
        }
    }
    for nested in &mut ty.types {
        used(nested, name, hash, types);
    }
}
