//! The first type of a description when it is read again from inside that
//! description: what `_root` is there.
//!
//! For Kaitai `_root` is the outermost structure of a file: a first type
//! that reads itself, as the node of a list, is handed the root it was
//! read under and is not a root again. A plan says it with two rules for
//! that type. The rule of the outermost structure is its own root. The
//! other is written as the rule of a type nested in the first one, with
//! the same content: `_root` and `_parent` are handed to it by whoever
//! reads it, its stream need not be that of the root, and what it reads in
//! its turn is read the same way.
//!
//! Read from another description, a first type is the outermost structure
//! of its own: an import starts a root, as in Kaitai.
//!
//! The parameters of the first type of a library are given from outside to
//! the outermost structure alone (`given`). The other rule is that of the
//! type as it is declared: whoever reads it hands it its parameters.

use crate::model::{Attr, InstanceBody, Type, What};

use super::{Lowerer, Node};

impl<'a> Lowerer<'a> {
    /// The fields of a type that are read: those of its sequence, then its
    /// instances read at a position.
    pub(super) fn read_in(&self, ty: usize) -> impl Iterator<Item = &'a Attr> + use<'a> {
        let ty = self.nodes[ty].ty;
        let read = ty.instances.iter().filter_map(|one| match &one.body {
            InstanceBody::Read { attr, .. } => Some(&**attr),
            InstanceBody::Value { .. } => None,
        });
        ty.seq.iter().chain(read)
    }

    /// The types that a field reads, as it names them: one, or each of
    /// those a value chooses from.
    pub(super) fn types_of(attr: &'a Attr) -> Vec<&'a [String]> {
        match &attr.what {
            What::User { path, .. } => vec![path],
            What::Switch(choice) => {
                let cases = choice.cases.iter();
                let named = cases.filter_map(|(_, what)| match what {
                    What::User { path, .. } => Some(&path[..]),
                    _ => None,
                });
                named.collect()
            }
            _ => Vec::new(),
        }
    }

    /// Gives each description whose first type is read from inside it the
    /// type as it is read there: a type of its own, nested in the first.
    /// `declared` is the first type of the library as it is read there,
    /// when it is not written as the outermost one is.
    pub(super) fn read_again(&mut self, declared: Option<&'a Type>) {
        self.inside = vec![None; self.roots.len()];
        for file in 0..self.roots.len() {
            let root = self.roots[file];
            let reads = |reader: usize| {
                let mut paths = self.read_in(reader).flat_map(Self::types_of);
                paths.any(|path| self.find_type(reader, path) == Some(root))
            };
            let within = |reader: &usize| self.nodes[*reader].file == file;
            if !(0..self.nodes.len()).filter(within).any(reads) {
                continue;
            }
            let first = &self.nodes[root];
            let again = Node {
                ty: declared.filter(|_| file == 0).unwrap_or(first.ty),
                parent: Some(root),
                file,
                path: first.path.clone(),
                children: first.children.clone(),
            };
            self.inside[file] = Some(self.nodes.len());
            self.nodes.push(again);
        }
    }

    /// A first type as a description names it from inside: the type that
    /// is read there when the description reads its first type again.
    /// The first type of a use of a composite is another type: it reads
    /// itself as the use it is.
    pub(super) fn inner(&self, root: usize) -> usize {
        let file = self.nodes[root].file;
        let first = self.roots.get(file) == Some(&root);
        let again = self.inside.get(file).copied().flatten();
        again.filter(|_| first).unwrap_or(root)
    }

    /// The type of the description that a type of the lowering stands for:
    /// itself, or the first type for the one that is read again.
    pub(super) fn first_of(&self, ty: usize) -> usize {
        let node = &self.nodes[ty];
        let again = self.inside.get(node.file).copied().flatten() == Some(ty);
        node.parent.filter(|_| again).unwrap_or(ty)
    }

    /// The name of the rule of a type: that of a first type as it is read
    /// again says so, the two rules of a type being two rules of a plan.
    pub(super) fn named_again(&self, ty: usize, name: String) -> String {
        match self.first_of(ty) == ty {
            true => name,
            false => format!("{name}@again"),
        }
    }

    /// Whether two types of the lowering are one type of the description.
    pub(super) fn alike(&self, a: usize, b: usize) -> bool {
        self.first_of(a) == self.first_of(b)
    }
}
