//! The types of a text: what each reads where it is named, composites and
//! what they are given among them.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use super::{Frame, Sort};
use crate::expr::Expr;
use crate::hash::Hash;
use crate::model::hash::Hashes;
use crate::model::tree::Tree;
use crate::model::{Attr, Library, Text, Type, What};

/// The types of a library, and the first of each description by its hash.
pub struct Types<'a> {
    pub tree: Tree<'a>,
    roots: HashMap<Hash, usize>,
}

/// A type that a composite is given, and who names it.
#[derive(Clone)]
pub struct Given<'a> {
    pub what: &'a What,
    pub by: Frame<'a>,
}

/// A type as something reads it, what it is handed, and by whom.
struct Read<'f, 'a> {
    frame: Frame<'a>,
    args: &'a [Expr],
    by: &'f Frame<'a>,
}

impl<'a> Types<'a> {
    pub fn new(library: &'a Library) -> Types<'a> {
        let tree = Tree::with_opaque(library);
        let hashes = Hashes::of(&tree);
        let roots = tree.roots().iter().map(|root| (hashes.get(*root), *root));
        let roots = roots.collect();
        Types { tree, roots }
    }

    pub fn ty(&self, ty: usize) -> &'a Type {
        self.tree.nodes()[ty].ty
    }

    /// The first type of the description that a type is of.
    fn top(&self, mut ty: usize) -> &'a Type {
        while let Some(parent) = self.tree.nodes()[ty].parent {
            ty = parent;
        }
        self.ty(ty)
    }

    /// Whether a type is of a composite that is given others.
    pub fn is_given(&self, ty: usize) -> bool {
        !self.top(ty).type_params.is_empty()
    }

    /// What is read where this is said: what a type parameter stands for is
    /// said by who gives it.
    fn said<'f>(&self, by: &'f Frame<'a>, what: &'a What) -> Option<(&'f Frame<'a>, &'a What)> {
        let (mut by, mut what) = (by, what);
        while let What::TypeParam(name) = what {
            let params = &self.top(by.ty).type_params;
            let given = by.given.get(params.iter().position(|one| one == name)?)?;
            (by, what) = (&given.by, given.what);
        }
        Some((by, what))
    }

    fn read<'f>(&self, by: &'f Frame<'a>, what: &'a What) -> Option<Read<'f, 'a>> {
        let (by, what) = self.said(by, what)?;
        let (ty, given, args) = match what {
            What::User { path, args } => {
                let ty = self.tree.find_type(by.ty, path)?;
                (ty, Arc::clone(&by.given), args)
            }
            What::Composite { hash, args, types } => {
                let given = types.iter().map(|what| Given {
                    what,
                    by: by.clone(),
                });
                (*self.roots.get(hash)?, given.collect(), args)
            }
            _ => return None,
        };
        let frame = Frame {
            given,
            ..Frame::new(ty)
        };
        (self.tree.opaque(ty).is_none()).then_some(Read { frame, args, by })
    }

    /// The type that something reads, before it is handed anything.
    pub fn of(&self, by: &Frame<'a>, what: &'a What) -> Option<Frame<'a>> {
        Some(self.read(by, what)?.frame)
    }

    /// The same, with what it is handed.
    pub fn inside(&self, by: &Frame<'a>, what: &'a What) -> Option<Frame<'a>> {
        let Read { frame, args, by } = self.read(by, what)?;
        let params = &self.ty(frame.ty).params;
        let handed = params.iter().zip(args);
        let handed = handed.map(|(param, arg)| Some((param.id.clone(), by.number(arg)?)));
        let handed: Vec<(String, i128)> = handed.collect::<Option<_>>()?;
        (handed.len() == params.len()).then_some(Frame {
            params: handed,
            ..frame
        })
    }

    /// Goes through the types that a type reads, itself first, each once for
    /// each list of types that it is given. `on` gives what each reads, or
    /// nothing to stop there. Whether it came to the end, with every type
    /// known.
    fn each(&self, from: Frame<'a>, mut on: impl FnMut(&'a Type) -> Option<Vec<&'a What>>) -> bool {
        let (mut seen, mut is_known) = (HashSet::new(), true);
        let mut left = vec![from];
        while let Some(frame) = left.pop() {
            let mut key = Vec::new();
            frame.marks(&mut key);
            if !seen.insert(key) {
                continue;
            }
            let Some(read) = on(self.ty(frame.ty)) else {
                return false;
            };
            for what in read {
                match self.of(&frame, what) {
                    Some(of) => left.push(of),
                    None => is_known = false,
                }
            }
        }
        is_known
    }

    /// Whether a type is text and nothing else.
    pub fn is_text(&self, from: Frame<'a>) -> bool {
        let mut is_text = false;
        let is_whole = self.each(from, |of| {
            if !of.instances.is_empty() {
                return None;
            }
            let mut read = Vec::new();
            let mut attrs: Vec<&'a Attr> = of.seq.iter().collect();
            while let Some(attr) = attrs.pop() {
                if attr.extent.is_some() || attr.process.is_some() || !attr.layers.is_empty() {
                    return None;
                }
                let mut what = &attr.what;
                while let What::Text(Text::Ahead(inside) | Text::Not(inside)) = what {
                    (what, is_text) = (inside, true);
                }
                match what {
                    What::Magic(_) => {}
                    What::Text(Text::Choice(all)) => attrs.extend(all),
                    What::Text(_) => is_text = true,
                    What::User { .. } | What::Composite { .. } | What::TypeParam(_) => {
                        read.push(what);
                    }
                    _ => return None,
                }
            }
            Some(read)
        });
        is_whole && is_text
    }

    /// What a type gives to who reads it.
    pub fn sort(&self, from: Frame<'a>) -> Sort {
        let mut sort = Sort::Bytes;
        self.each(from, |of| {
            let mut read = Vec::new();
            let mut attrs: Vec<&'a Attr> = of.seq.iter().collect();
            while let Some(attr) = attrs.pop() {
                if matches!(&attr.what, What::Text(Text::Ahead(_) | Text::Not(_))) {
                    continue;
                }
                match (&attr.id, &attr.means) {
                    (Some(_), _) => {
                        sort = Sort::Names;
                        return None;
                    }
                    (None, Some(_)) => {
                        sort = Sort::Value;
                        continue;
                    }
                    (None, None) => {}
                }
                match &attr.what {
                    What::Text(Text::Choice(all)) => attrs.extend(all),
                    What::User { .. } | What::Composite { .. } | What::TypeParam(_) => {
                        read.push(&attr.what);
                    }
                    _ => {}
                }
            }
            Some(read)
        });
        sort
    }
}
