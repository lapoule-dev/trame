//! The types of a library in one flat list, and what a name means from
//! each of them.
//!
//! A name is looked up from the type that writes it outwards, and what a
//! type does not say (byte order, bit order, encoding) is what the nearest
//! type around it says. Nothing here recurses over nested types, which nest
//! as deep as a description says.

use super::{Endian, Enum, Library, Type};
use crate::prim::Order;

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
    library: &'a Library,
    nodes: Vec<Node<'a>>,
    /// The root type of each description.
    roots: Vec<usize>,
}

impl<'a> Tree<'a> {
    pub fn new(library: &'a Library) -> Tree<'a> {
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
        Tree {
            library,
            nodes,
            roots,
        }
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
    pub fn find_type(&self, from: usize, path: &[String]) -> Option<usize> {
        let (first, rest) = path.split_first()?;
        let named = |nodes: &[usize]| {
            let is = |&&node: &&usize| self.nodes[node].ty.id == *first;
            nodes.iter().find(is).copied()
        };
        let mut found = None;
        let mut at = Some(from);
        while let (None, Some(index)) = (found, at) {
            let node = &self.nodes[index];
            // A root is known inside itself by its own name.
            let itself = (node.parent.is_none() && node.ty.id == *first).then_some(index);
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
    pub fn find_enum(&self, from: usize, path: &[String]) -> Option<&'a Enum> {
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
        // What is around comes before what is imported.
        is("main", "b", "main::b");
        for (from, name) in [
            ("main", "x"),
            ("main", "part"),
            ("main", "a::deep"),
            ("main", "third"),
            ("other", "main"),
            // A root is known by its name inside itself only, and only a root.
            ("main::a::x", "nothing"),
            ("main::a", "deep"),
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
        same(found("main::b", "near"), &main.enums[1]);
        same(found("main", "a::near"), &a.enums[0]);
        assert!(found("main", "a::far").is_none());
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
