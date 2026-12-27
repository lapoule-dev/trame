//! The types of a text: what each reads where it is named, composites and
//! what they are given among them.

use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex, OnceLock, PoisonError};

use super::straight::Straight;
use super::{Frame, Of, Put, Sort, constant};
use crate::expr::Expr;
use crate::hash::Hash;
use crate::model::hash::Hashes;
use crate::model::tree::Tree;
use crate::model::{Attr, Library, Text, Type, What};

/// The types of a library, and the first of each description by its hash.
pub struct Types<'a> {
    pub tree: Tree<'a>,
    roots: HashMap<Hash, usize>,
    /// What writes each text straight on, once it is made. Without it, the
    /// printer writes them all.
    made: Option<Mutex<HashMap<Made, Option<Arc<Straight<'a>>>>>>,
    fields: OnceLock<Arc<Fields>>,
}

/// The names of the fields of a description, each with what those that are
/// always the same are.
pub(in crate::write) type Fields = HashMap<String, Vec<Put>>;

/// What a text is of: its type, with what that is given, the field or none,
/// whether it is worth something, and whether what it is handed is known.
type Made = (Vec<(usize, usize)>, Option<usize>, bool, bool);

/// A type that a composite is given, and who names it.
#[derive(Clone)]
pub struct Given<'a> {
    pub what: &'a What,
    pub by: Frame<'a>,
}

/// A type as something reads it, what it is handed, and by whom.
pub struct Reads<'f, 'a> {
    pub frame: Frame<'a>,
    pub args: &'a [Expr],
    /// Who hands it that. It is not who reads it when a composite was given
    /// the type: which of those that it is given, then which of those that
    /// who gave it is given.
    pub who: &'f Frame<'a>,
    pub by: Vec<usize>,
    /// How many types are given with it, when it is a composite.
    pub gives: Option<usize>,
}

impl<'a> Types<'a> {
    pub fn new(library: &'a Library) -> Types<'a> {
        let tree = Tree::with_opaque(library);
        let hashes = Hashes::of(&tree);
        let roots = tree.roots().iter().map(|root| (hashes.get(*root), *root));
        let roots = roots.collect();
        Types {
            tree,
            roots,
            made: Some(Mutex::default()),
            fields: OnceLock::new(),
        }
    }

    /// The same, whose texts the printer writes alone.
    pub fn printed(self) -> Types<'a> {
        Types { made: None, ..self }
    }

    /// The fields of the description, looked for when they are first asked
    /// for.
    pub(in crate::write) fn fields(&self) -> &Arc<Fields> {
        self.fields.get_or_init(|| {
            let mut fields = Fields::new();
            let seqs = self.tree.nodes().iter().map(|node| &node.ty.seq);
            let mut left: Vec<&Attr> = seqs.flatten().collect();
            while let Some(attr) = left.pop() {
                if let Some(id) = &attr.id {
                    let is = fields.entry(id.clone()).or_default();
                    is.extend(constant(attr).map(|constant| constant.put()));
                }
                if let What::Text(Text::Choice(all)) = &attr.what {
                    left.extend(all);
                }
            }
            Arc::new(fields)
        })
    }

    /// What writes a text straight on, made when it is first asked for.
    pub(super) fn straight(&self, of: &Of<'a>, is_worth: bool) -> Option<Arc<Straight<'a>>> {
        let (Of::Type(frame) | Of::Field(frame, _)) = of;
        let field = match of {
            Of::Type(_) => None,
            Of::Field(_, attr) => Some(std::ptr::from_ref(*attr) as usize),
        };
        let mut marks = Vec::new();
        frame.marks(&mut marks);
        let key = (marks, field, is_worth, self.has_all_params(frame));
        let made = self.made.as_ref()?;
        // What was made is whole, whoever left it.
        let mut made = made.lock().unwrap_or_else(PoisonError::into_inner);
        let make = || Straight::new(self, of, is_worth).map(Arc::new);
        made.entry(key).or_insert_with(make).clone()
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

    /// Whether a type is handed all that it asks for, and so is who gives
    /// it what it is given.
    pub fn has_all_params(&self, frame: &Frame<'a>) -> bool {
        let params = &self.ty(frame.ty).params;
        let has = |id: &str| frame.params.iter().any(|(one, _)| one == id);
        params.iter().all(|param| has(&param.id))
            && (frame.given.iter()).all(|given| self.has_all_params(&given.by))
    }

    /// What is read where this is said: what a type parameter stands for is
    /// said by who gives it.
    pub fn reads<'f>(&self, by: &'f Frame<'a>, what: &'a What) -> Option<Reads<'f, 'a>> {
        let (mut who, mut what, mut by) = (by, what, Vec::new());
        while let What::TypeParam(name) = what {
            let params = &self.top(who.ty).type_params;
            let place = params.iter().position(|one| one == name)?;
            let given = who.given.get(place)?;
            by.push(place);
            (who, what) = (&given.by, given.what);
        }
        let (ty, given, args, gives) = match what {
            What::User { path, args } => {
                let ty = self.tree.find_type(who.ty, path)?;
                (ty, Arc::clone(&who.given), args, None)
            }
            What::Composite { hash, args, types } => {
                let given = types.iter().map(|what| Given {
                    what,
                    by: who.clone(),
                });
                let ty = *self.roots.get(hash)?;
                (ty, given.collect(), args, Some(types.len()))
            }
            _ => return None,
        };
        let frame = Frame {
            given,
            ..Frame::new(ty)
        };
        (self.tree.opaque(ty).is_none()).then_some(Reads {
            frame,
            args,
            who,
            by,
            gives,
        })
    }

    /// The type that something reads, before it is handed anything.
    pub fn of(&self, by: &Frame<'a>, what: &'a What) -> Option<Frame<'a>> {
        Some(self.reads(by, what)?.frame)
    }

    /// The same, with what it is handed.
    pub fn inside(&self, by: &Frame<'a>, what: &'a What) -> Option<Frame<'a>> {
        let Reads {
            frame, args, who, ..
        } = self.reads(by, what)?;
        let params = &self.ty(frame.ty).params;
        let handed = params.iter().zip(args);
        let handed = handed.map(|(param, arg)| Some((param.id.clone(), who.number(arg)?)));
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
