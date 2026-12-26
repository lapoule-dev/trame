//! The types of a library in one flat list, and what a name means from
//! each of them.
//!
//! A name is looked up from the type that writes it outwards, and what a
//! type does not say (byte order, bit order, encoding) is what the nearest
//! type around it says. Nothing here recurses over nested types, which nest
//! as deep as a description says.
//!
//! # The work of a lookup
//!
//! The types nested in one type are kept sorted by name, and so are the
//! descriptions that one description imports. A name is found among them
//! by halving: it is compared with two names more, at most, than their
//! number has bits, and not with each of them. A lookup does that for each
//! type on the way outwards, once for the imports, and once for each
//! further name of the path. So it grows with how deep the type is nested,
//! which the stored form bounds ([`super::store::MAX_TYPE_DEPTH`]), and
//! with how long the path is written, and hardly with how many types stand
//! beside each other. A path of several names may have to be looked up
//! from other types, when its first way in leads nowhere: from each once,
//! and from [`MAX_LOOKED_FROM`] at most.
//!
//! Sorting is done once, when the tree is made, by the standard stable
//! sort: for `n` types beside each other it compares in proportion to
//! `n log n`. Both counts are given for the tests of the work
//! ([`Tree::new_counted`], [`Tree::find_type_counted`]).

use std::cell::Cell;
use std::collections::{BTreeMap, HashSet};
use std::sync::Arc;

use super::{Attr, Endian, Enum, InstanceBody, Library, Path, Type, ValueType, What};
use crate::prim::Order;

/// The names of a path, and whether they are looked up from the first type
/// of the description: they are when an empty name stands before them, as in
/// `::a::b`.
pub(crate) fn from_top(path: &[String]) -> (bool, &[String]) {
    match path {
        [top, names @ ..] if top.is_empty() && !names.is_empty() => (true, names),
        names => (false, names),
    }
}

/// From how many types a path is looked up, beside once for each of its
/// names: what is not found from so many names nothing. It is far more than
/// a description needs, whose types nest a few deep and whose paths have a
/// few names.
pub const MAX_LOOKED_FROM: usize = 1 << 10;

/// What the names of a path lead to, as Kaitai looks for it: the first name
/// from a type outwards, and each further one from the type found so far,
/// outwards too. When that leads nowhere, the name before it is looked for
/// further out, and so on back to the first.
///
/// `parent` is the type around a type, and `inside` the one of a name
/// nested in it. From a type with nothing around it, `beyond` is the one of
/// a name that no type of the description has. `last` is what the last
/// name is in a type.
pub(crate) fn look_up<T>(
    from: usize,
    names: &[String],
    parent: impl Fn(usize) -> Option<usize>,
    inside: impl Fn(usize, &str) -> Option<usize>,
    beyond: impl Fn(usize, &str) -> Option<usize>,
    last: impl Fn(usize, &str) -> Option<T>,
) -> Option<T> {
    // Types, each with how many names led to it, and whether what is nested
    // in it was looked at: the last is the next one to look from.
    let mut todo = vec![(from, 0, false)];
    // Those that led nowhere, or are being looked from, but for the types
    // around the first: each of these comes once.
    let mut seen = HashSet::new();
    while let Some((ty, done, inwards)) = todo.pop() {
        let name = names.get(done)?;
        if inwards {
            match parent(ty) {
                Some(around) => todo.push((around, done, false)),
                None if done + 1 == names.len() => {}
                None => todo.extend(beyond(ty, name).map(|found| (found, done + 1, false))),
            }
            continue;
        }
        if done > 0 && !seen.insert((ty, done)) {
            continue;
        }
        if seen.len() > names.len() + MAX_LOOKED_FROM {
            return None;
        }
        todo.push((ty, done, true));
        if done + 1 < names.len() {
            todo.extend(inside(ty, name).map(|found| (found, done + 1, false)));
        } else if let Some(found) = last(ty, name) {
            return Some(found);
        }
    }
    None
}

/// A type in the list.
#[derive(Clone, Debug)]
pub struct Node<'a> {
    pub ty: &'a Type,
    /// The type it is nested in.
    pub parent: Option<usize>,
    /// The description it comes from, as an index in the library.
    pub file: usize,
    /// The types nested in it.
    pub children: Vec<usize>,
}

/// Every type of a library, each description after the one before it and
/// each type before those nested in it.
#[derive(Clone, Debug)]
pub struct Tree<'a> {
    nodes: Vec<Node<'a>>,
    /// The root type of each description.
    roots: Vec<usize>,
    names: Arc<Names>,
}

/// What the names of a library lead to, by the places of its types in a tree:
/// the same for every tree of it that is made in the same way.
#[derive(Clone, Debug)]
pub struct Names {
    /// For each type, the types nested in it, sorted by name. Those of one
    /// name stay in the order they are written in.
    nested: Vec<Vec<usize>>,
    /// For each description, the root types of those it imports, sorted by
    /// name. Those of one name stay in the order they are imported in.
    imported: Vec<Vec<usize>>,
    /// The root types of the descriptions that the first one brings in,
    /// sorted likewise, and whether each description is one of them.
    loaded: Vec<usize>,
    is_loaded: Vec<bool>,
    /// The types that stand for those that descriptions name and do not
    /// define, by the whole name as it is written: see
    /// [`Tree::with_opaque`].
    opaque: BTreeMap<Path, usize>,
}

/// What stands in a tree for a type that nothing defines: it says nothing.
static OPAQUE: Type = Type {
    id: String::new(),
    endian: None,
    bit_endian: None,
    encoding: None,
    imports: Vec::new(),
    params: Vec::new(),
    type_params: Vec::new(),
    seq: Vec::new(),
    instances: Vec::new(),
    types: Vec::new(),
    enums: Vec::new(),
    opaque_types: false,
    evidence: None,
};

/// The node of one of those.
const NOT_DEFINED: Node<'static> = Node {
    ty: &OPAQUE,
    parent: None,
    file: 0,
    children: Vec::new(),
};

/// The types of a library, and the first of each description.
fn listed(library: &Library) -> (Vec<Node<'_>>, Vec<usize>) {
    let (mut nodes, mut roots) = (Vec::<Node>::new(), Vec::new());
    for (file, root) in library.roots.iter().enumerate() {
        let mut todo = vec![(root, None::<usize>)];
        while let Some((ty, parent)) = todo.pop() {
            let index = nodes.len();
            match parent {
                Some(parent) => nodes[parent].children.push(index),
                None => roots.push(index),
            }
            let children = Vec::new();
            nodes.push(Node {
                ty,
                parent,
                file,
                children,
            });
            todo.extend(ty.types.iter().rev().map(|nested| (nested, Some(index))));
        }
    }
    (nodes, roots)
}

impl<'a> Tree<'a> {
    pub fn new(library: &'a Library) -> Tree<'a> {
        Tree::new_counted(library).0
    }

    /// The same, and how many times two names were compared to sort the
    /// types by name: the work of making the tree that grows faster than
    /// the library, given for the tests of that work.
    pub fn new_counted(library: &'a Library) -> (Tree<'a>, usize) {
        let (nodes, roots) = listed(library);
        let mut steps = 0;
        // A stable sort: the first written of one name stays the first.
        let mut sorted = |mut types: Vec<usize>| {
            types.sort_by(|&a, &b| {
                steps += 1;
                nodes[a].ty.id.cmp(&nodes[b].ty.id)
            });
            types
        };
        let nested = nodes
            .iter()
            .map(|node| sorted(node.children.clone()))
            .collect();
        // An import that is no description of the library is passed over.
        let imports = |file: usize| library.imports.get(file).into_iter().flatten();
        let root = |&file: &usize| roots.get(file).copied();
        let imported = (0..roots.len())
            .map(|file| sorted(imports(file).filter_map(root).collect()))
            .collect();
        // One that is alone knows itself, and nothing more.
        let mut loaded = library.loaded();
        if loaded.len() == 1 {
            loaded.clear();
        }
        let is_loaded = (0..roots.len()).map(|file| loaded.binary_search(&file).is_ok());
        let is_loaded = is_loaded.collect();
        let loaded = sorted(loaded.iter().filter_map(root).collect());
        let names = Arc::new(Names {
            nested,
            imported,
            loaded,
            is_loaded,
            opaque: BTreeMap::new(),
        });
        let tree = Tree {
            nodes,
            roots,
            names,
        };
        (tree, steps)
    }

    /// The same, with one type more, after all the others, for each name
    /// that leads to no type where a field reads it or a parameter is of
    /// it, in a description that says it may name such types
    /// ([`Type::opaque_types`]), in the order of the names. A name leads
    /// there only when it leads nowhere else: a type that a description
    /// defines or imports comes first, as in Kaitai. The same name is the
    /// same type wherever it is written.
    pub fn with_opaque(library: &'a Library) -> Tree<'a> {
        let mut tree = Tree::new(library);
        let not_defined = tree.not_defined();
        let names = Arc::make_mut(&mut tree.names);
        for name in not_defined {
            names.opaque.insert(name, tree.nodes.len());
            names.nested.push(Vec::new());
            tree.nodes.push(NOT_DEFINED);
        }
        tree
    }

    /// The names of this one, to make others of the same library with.
    pub fn names(&self) -> &Arc<Names> {
        &self.names
    }

    /// The tree of a library that these names are from: nothing is sorted or
    /// looked up again.
    pub fn with_names(library: &'a Library, names: &Arc<Names>) -> Tree<'a> {
        let (mut nodes, roots) = listed(library);
        nodes.extend(names.opaque.values().map(|_| NOT_DEFINED));
        let names = Arc::clone(names);
        Tree {
            nodes,
            roots,
            names,
        }
    }

    /// The names that [`Tree::with_opaque`] has a type for, in its order,
    /// from a tree made without.
    pub fn not_defined(&self) -> Vec<Path> {
        let mut found = Vec::new();
        for (ty, node) in self.nodes.iter().enumerate() {
            if !self.may_be_opaque(ty) {
                continue;
            }
            let read = node.ty.instances.iter().filter_map(|one| match &one.body {
                InstanceBody::Read { attr, .. } => Some(&**attr),
                InstanceBody::Value { .. } => None,
            });
            let mut names: Vec<&Path> = Vec::new();
            node.ty
                .seq
                .iter()
                .chain(read)
                .for_each(|attr| types_of(attr, &mut names));
            for param in &node.ty.params {
                let mut value = param.ty.as_ref();
                while let Some(ValueType::Array(item)) = value {
                    value = Some(item);
                }
                if let Some(ValueType::User(name)) = value {
                    names.push(name);
                }
            }
            let not = |name: &&Path| self.find_type(ty, name).is_none();
            found.extend(names.into_iter().filter(not).cloned());
        }
        found.sort();
        found.dedup();
        found
    }

    /// Whether the description that a type comes from says that it may name
    /// types which nothing defines.
    pub fn may_be_opaque(&self, ty: usize) -> bool {
        let root = self.roots.get(self.nodes[ty].file);
        root.is_some_and(|&root| self.nodes[root].ty.opaque_types)
    }

    /// The name of the type that nothing defines and that this one stands
    /// for, when it is one of those.
    pub fn opaque(&self, ty: usize) -> Option<&Path> {
        // They come after all the others, in the order of the names.
        let opaque = &self.names.opaque;
        let first = self.nodes.len() - opaque.len();
        opaque.keys().nth(ty.checked_sub(first)?)
    }

    pub fn nodes(&self) -> &[Node<'a>] {
        &self.nodes
    }

    /// The root type of each description, in the order of the library.
    pub fn roots(&self) -> &[usize] {
        &self.roots
    }

    /// The name of a type from its root: `root::nested::type`.
    pub fn path(&self, ty: usize) -> String {
        if let Some(name) = self.opaque(ty) {
            return name.join("::");
        }
        let mut ids = Vec::new();
        let mut at = Some(ty);
        while let Some(index) = at {
            ids.push(self.nodes[index].ty.id.as_str());
            at = self.nodes[index].parent;
        }
        ids.reverse();
        ids.join("::")
    }

    /// The type a path names, looked up from a type outwards, then among
    /// the descriptions that its own imports.
    ///
    /// A name is that of a type nested in the type it is looked up from, or
    /// else in the nearest type around that has one of that name. The first
    /// type of a description is known by its own name in all of the
    /// description, after the types nested in it. A name that nothing
    /// around has is that of the first type of a description that the
    /// description of the type imports, or else of any that is read with
    /// it: see [`Library::loaded`]. Each further name is looked up in
    /// the same way from the type found so far, outwards too; when that
    /// leads nowhere, the name before it is looked up further out: see
    /// [`look_up`]. Of two types of one name beside each other, it is the
    /// first written; of two descriptions imported, the first imported.
    ///
    /// A path that starts with an empty name (`::a::b`) is looked up from
    /// the first type of the description, whichever type writes it.
    pub fn find_type(&self, from: usize, path: &[String]) -> Option<usize> {
        self.find_type_counted(from, path).0
    }

    /// The same, and how many times two names were compared to find it:
    /// the work of the lookup, given for the tests of that work.
    pub fn find_type_counted(&self, from: usize, path: &[String]) -> (Option<usize>, usize) {
        let mut steps = 0;
        let found = self.find(from, path, &mut steps);
        let opaque = || {
            self.names
                .opaque
                .get(path)
                .filter(|_| self.may_be_opaque(from))
        };
        (found.or_else(|| opaque().copied()), steps)
    }

    fn find(&self, from: usize, path: &[String], steps: &mut usize) -> Option<usize> {
        let steps = Cell::from_mut(steps);
        let inside = |ty: usize, name: &str| self.named(&self.names.nested[ty], name, steps);
        let beyond = |ty: usize, name: &str| self.beyond(ty, name, steps);
        self.look(from, path, inside, beyond, |ty, name| {
            let around = || self.nodes[ty].parent.is_none().then(|| beyond(ty, name));
            inside(ty, name).or_else(|| around()?)
        })
    }

    fn look<T>(
        &self,
        from: usize,
        path: &[String],
        inside: impl Fn(usize, &str) -> Option<usize>,
        beyond: impl Fn(usize, &str) -> Option<usize>,
        last: impl Fn(usize, &str) -> Option<T>,
    ) -> Option<T> {
        let (top, names) = from_top(path);
        let from = match top {
            true => *self.roots.get(self.nodes[from].file)?,
            false => from,
        };
        let parent = |ty: usize| self.nodes[ty].parent;
        look_up(from, names, parent, inside, beyond, last)
    }

    /// What a name is that no type of a description has, from its first
    /// type: its own name, which is known inside itself, or else that of a
    /// description it imports, or that is read with it.
    fn beyond(&self, top: usize, name: &str, steps: &Cell<usize>) -> Option<usize> {
        let node = &self.nodes[top];
        steps.set(steps.get() + 1);
        match node.ty.id == name {
            true => Some(top),
            false => {
                let own = self.named(&self.names.imported[node.file], name, steps);
                let others = || self.named(&self.names.loaded, name, steps);
                own.or_else(|| self.names.is_loaded[node.file].then(others)?)
            }
        }
    }

    /// The first written of the types of a name, among types sorted by
    /// name as the tree keeps them.
    fn named(&self, sorted: &[usize], name: &str, steps: &Cell<usize>) -> Option<usize> {
        let id = |ty: usize| self.nodes[ty].ty.id.as_str();
        let at = sorted.partition_point(|&ty| {
            steps.set(steps.get() + 1);
            id(ty) < name
        });
        let found = *sorted.get(at)?;
        steps.set(steps.get() + 1);
        (id(found) == name).then_some(found)
    }

    /// The enum a path names: its last name is that of an enum, which is
    /// looked for outwards as each type before it is.
    pub fn find_enum(&self, from: usize, path: &[String]) -> Option<&'a Enum> {
        let steps = Cell::new(0);
        let inside = |ty: usize, name: &str| self.named(&self.names.nested[ty], name, &steps);
        let beyond = |ty: usize, name: &str| self.beyond(ty, name, &steps);
        self.look(from, path, inside, beyond, |ty, name| {
            self.nodes[ty].ty.enums.iter().find(|one| one.id == name)
        })
    }

    /// Which type parameter a name is, from a type: one of those the first
    /// type of its description declares. The types of the description are
    /// not looked at.
    pub fn type_param(&self, from: usize, name: &str) -> Option<usize> {
        let root = *self.roots.get(self.nodes[from].file)?;
        let mut declared = self.nodes[root].ty.type_params.iter();
        declared.position(|one| one == name)
    }

    /// The byte order a type says, or the nearest type around it, and which
    /// of them says it.
    pub fn endian(&self, ty: usize) -> Option<(usize, &'a Endian)> {
        self.nearest(ty, |ty| ty.endian.as_ref())
    }

    /// The order bits are taken in: what a type says, or the nearest type
    /// around it, and from the highest bit of a byte when none does.
    pub fn bit_order(&self, ty: usize) -> Order {
        let said = self.nearest(ty, |ty| ty.bit_endian.as_ref());
        said.map_or(Order::Big, |(_, order)| *order)
    }

    /// The encoding of the strings of a type that do not give theirs: its
    /// own, or that of the nearest type around it that gives one.
    pub fn encoding(&self, ty: usize) -> Option<&'a str> {
        let said = self.nearest(ty, |ty| ty.encoding.as_deref());
        said.map(|(_, encoding)| encoding)
    }

    /// What the nearest type says, from this one outwards, and which it is.
    fn nearest<T: ?Sized>(
        &self,
        ty: usize,
        says: impl Fn(&'a Type) -> Option<&'a T>,
    ) -> Option<(usize, &'a T)> {
        let mut at = Some(ty);
        while let Some(index) = at {
            let node = &self.nodes[index];
            if let Some(said) = says(node.ty) {
                return Some((index, said));
            }
            at = node.parent;
        }
        None
    }
}

/// The names of the types that a field reads: one, or each of those that a
/// value chooses from.
fn types_of<'n>(attr: &'n Attr, names: &mut Vec<&'n Path>) {
    let mut one = |what: &'n What| {
        if let What::User { path, .. } = what {
            names.push(path);
        }
    };
    match &attr.what {
        What::Switch(choice) => choice.cases.iter().for_each(|(_, what)| one(what)),
        what => one(what),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn named(id: &str, types: Vec<Type>) -> Type {
        Type {
            id: id.into(),
            types,
            ..Type::default()
        }
    }

    fn holding(mut ty: Type, enums: &[&str]) -> Type {
        ty.enums = enums
            .iter()
            .map(|id| Enum {
                id: id.to_string(),
                values: Vec::new(),
            })
            .collect();
        ty
    }

    fn path(written: &str) -> Vec<String> {
        written.split("::").map(str::to_string).collect()
    }

    /// `main` imports `other`, which imports nothing.
    fn library() -> Library {
        let a = named("a", vec![named("x", vec![]), named("twin", vec![])]);
        let b = named("b", vec![named("deep", vec![])]);
        let main = named(
            "main",
            vec![holding(a, &["near"]), b, named("twin", vec![])],
        );
        let other = named("other", vec![named("part", vec![]), named("b", vec![])]);
        let third = named("third", vec![]);
        Library {
            roots: vec![holding(main, &["far", "near"]), other, third],
            imports: vec![vec![1, 9], vec![], vec![]],
        }
    }

    fn at(tree: &Tree, written: &str) -> usize {
        let found = (0..tree.nodes().len()).find(|&ty| tree.path(ty) == written);
        found.expect("no such type")
    }

    #[test]
    fn types_are_listed_description_by_description_parents_first() {
        let library = library();
        let tree = Tree::new(&library);
        let paths: Vec<String> = (0..tree.nodes().len()).map(|ty| tree.path(ty)).collect();
        let expected = [
            "main",
            "main::a",
            "main::a::x",
            "main::a::twin",
            "main::b",
            "main::b::deep",
            "main::twin",
            "other",
            "other::part",
            "other::b",
            "third",
        ];
        assert_eq!(paths, expected);
        assert_eq!(tree.roots(), [0, 7, 10]);
        let node = &tree.nodes()[4];
        assert_eq!((node.parent, node.file), (Some(0), 0));
        assert_eq!(node.children, [5]);
        assert_eq!(tree.nodes()[0].children, [1, 4, 6]);
        assert_eq!(tree.nodes()[8].file, 1);
    }

    #[test]
    fn a_type_is_looked_up_outwards_then_among_the_imports() {
        let library = library();
        let tree = Tree::new(&library);
        let found = |from: &str, name: &str| {
            let found = tree.find_type(at(&tree, from), &path(name));
            found.map(|ty| tree.path(ty))
        };
        let is = |from, name, expected: &str| {
            assert_eq!(
                found(from, name).as_deref(),
                Some(expected),
                "{from} {name}"
            );
        };
        is("main::a::x", "twin", "main::a::twin");
        is("main::b", "twin", "main::twin");
        is("main::a::x", "x", "main::a::x");
        is("main::b::deep", "main", "main");
        is("main", "a::x", "main::a::x");
        is("main::b", "a::twin", "main::a::twin");
        is("main::a", "other", "other");
        is("main::a", "other::part", "other::part");
        // `other` imports nothing, and is read with `main`.
        is("other::part", "main", "main");
        is("other::part", "main::b::deep", "main::b::deep");
        // What is around comes before what is imported.
        is("main", "b", "main::b");
        // From the first type of the description, wherever the name is.
        is("main::a::x", "::twin", "main::twin");
        is("main::a::x", "::main", "main");
        is("main::b", "::a::x", "main::a::x");
        is("main::a", "::other::part", "other::part");
        is("other::part", "::b", "other::b");
        for (from, name) in [
            ("main", "x"),
            ("main", "part"),
            ("main", "a::deep"),
            ("main", "third"),
            ("third", "main"),
            ("third", "other"),
            // A root is known by its name inside itself only, and only a root.
            ("main::a::x", "nothing"),
            ("main::a", "deep"),
            ("main::a", "::x"),
            ("main::a", "::::twin"),
            ("main::a", ""),
        ] {
            assert_eq!(found(from, name), None, "{from} {name}");
        }
        assert_eq!(tree.find_type(0, &[]), None);
    }

    #[test]
    fn an_enum_is_the_nearest_one_or_that_of_the_type_named() {
        let library = library();
        let tree = Tree::new(&library);
        let main = &library.roots[0];
        let a = &main.types[0];
        let found = |from: &str, name: &str| tree.find_enum(at(&tree, from), &path(name));
        let same = |found: Option<&Enum>, expected: &Enum| {
            assert!(found.is_some_and(|found| std::ptr::eq(found, expected)));
        };
        same(found("main::a::x", "near"), &a.enums[0]);
        same(found("main::a::x", "far"), &main.enums[0]);
        same(found("main::b", "::a::near"), &a.enums[0]);
        same(found("main::b", "near"), &main.enums[1]);
        same(found("main", "a::near"), &a.enums[0]);
        // Outwards from the type that the names before it lead to.
        same(found("main", "a::far"), &main.enums[0]);
        same(found("main::b::deep", "a::x::near"), &a.enums[0]);
        same(found("main", "b::near"), &main.enums[1]);
        assert!(found("other::part", "far").is_none());
        assert!(found("main", "nowhere::near").is_none());
        assert!(found("main", "missing").is_none());
        assert!(tree.find_enum(0, &[]).is_none());
    }

    #[test]
    fn what_a_type_does_not_say_is_what_the_nearest_around_it_says() {
        let mut inner = named("inner", vec![named("leaf", vec![])]);
        inner.endian = Some(Endian::Fixed(Order::Little));
        inner.bit_endian = Some(Order::Little);
        inner.encoding = Some("ASCII".into());
        let mut root = named("root", vec![inner, named("plain", vec![])]);
        root.encoding = Some("UTF-8".into());
        let library = Library::alone(root);
        let tree = Tree::new(&library);
        let said = |name: &str| {
            let ty = at(&tree, name);
            let endian = tree.endian(ty).map(|(by, order)| (tree.path(by), order));
            (endian, tree.bit_order(ty), tree.encoding(ty))
        };
        let little = Endian::Fixed(Order::Little);
        let inner = (
            Some(("root::inner".to_string(), &little)),
            Order::Little,
            Some("ASCII"),
        );
        assert_eq!(said("root::inner"), inner);
        assert_eq!(said("root::inner::leaf"), inner);
        assert_eq!(said("root::plain"), (None, Order::Big, Some("UTF-8")));
        let bare = Library::alone(named("bare", vec![]));
        assert_eq!(Tree::new(&bare).encoding(0), None);
    }
}
