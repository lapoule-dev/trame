//! Which files can be read element by element, while they come.
//!
//! A capture is a header and then packets, to its end. The header and any
//! one of its packets are a file of the same format, so that the packets can
//! be read as they come and forgotten once they are read: nobody has to wait
//! for the end of the file, which may never come.
//!
//! That is so when the first type of a description ends with a field that is
//! repeated to the end of the stream, or up to an element that a condition
//! finds, as the chunks of an image; and when what an element is, and whether
//! it is the last one, depend on nothing but what is before the first of them
//! and its own bytes. Anything that may depend on something else is refused,
//! with where it is said:
//!
//! - where the stream ends, or where the element stands in it (`_io`, and what
//!   is read at a position); but that the elements may end where the stream
//!   does, `_io.eof`, is said by the stream itself once it ends;
//! - the other elements, or how many there are (the name of the field,
//!   `_index`);
//! - what follows in the stream (a text, whose runs go as far as they can).
//!
//! What is read in a window, whose size is said, is held to less: the end of
//! the window is not the end of the stream. The first type of another
//! description has its own stream there too, `_root._io` for the types of
//! that description.

use std::collections::BTreeSet;
use std::fmt;

use super::tree::Tree;
use super::{
    Attr, Endian, Extent, InstanceBody, Level, Library, Process, Quantity, Repeat, Size, Switch,
    Text, Type, What,
};
use crate::expr::{BinOp, Expr, UnOp};

/// A library whose files are read element by element.
#[derive(Clone, Debug, PartialEq)]
pub struct Elements {
    /// The field that they are the elements of: the last of the first type.
    pub field: String,
    /// The same library, but for that field: it has as many elements as there
    /// are whole ones, and what follows them is not read. Neither is the one
    /// that a condition finds to be the last, nor one for which it cannot be
    /// worked out.
    pub library: Library,
    /// The same library again when a condition finds the last element: this
    /// one reads a file whose elements are there up to that one.
    pub last: Option<Library>,
    /// Whether the elements may end where the stream does.
    pub is_to_end: bool,
}

/// Why the files of a library cannot be read element by element.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Whole {
    /// The type and the field where it is said, when it is.
    pub at: Option<String>,
    pub why: &'static str,
}

impl fmt::Display for Whole {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match &self.at {
            Some(at) => write!(f, "{at}: {}", self.why),
            None => f.write_str(self.why),
        }
    }
}

impl std::error::Error for Whole {}

const NONE: &str = "its first type does not end with a field that is repeated to the end or \
                    until a condition holds";
const END: &str = "it depends on where the stream ends";
const PLACE: &str = "it depends on where it stands in the stream";
const OTHERS: &str = "it depends on the other elements";
const NEXT: &str = "how far it goes depends on what follows it";
const BITS: &str = "it may end within a byte, where the next one starts";
const UNKNOWN: &str = "what it reads is not said by a type of the description";

/// How the files of this library are read element by element, or why they
/// cannot be.
pub fn elements(library: &Library) -> Result<Elements, Whole> {
    let none = || Whole {
        at: None,
        why: NONE,
    };
    let mut library = library.clone();
    let field = library
        .roots
        .first_mut()
        .and_then(|root| root.seq.last_mut());
    let field = field.ok_or_else(none)?;
    let id = field.id.clone().ok_or_else(none)?;
    let (until, is_to_end) = match field.repeat.replace(Repeat::ToEnd) {
        Some(Repeat::ToEnd) => (None, true),
        Some(Repeat::Until(cond)) => found(cond),
        _ => return Err(none()),
    };
    let mut last = None;
    if let Some(until) = until {
        let valid = field.valid.clone();
        let is_not = Expr::Unary(UnOp::Not, Box::new(until.clone()));
        let of = field.valid.get_or_insert_default();
        of.expr = Some(match of.expr.take() {
            Some(expr) => Expr::Binary(BinOp::And, Box::new(expr), Box::new(is_not)),
            None => is_not,
        });
        last = Some((Repeat::Until(until), valid));
    }
    stand_alone(&library, &id)?;
    let last = last.map(|(repeat, valid)| {
        let mut library = library.clone();
        let field = library.roots[0].seq.last_mut().expect("its last field");
        (field.repeat, field.valid) = (Some(repeat), valid);
        library
    });
    let field = library.roots[0].seq.last_mut().expect("its last field");
    field.repeat = Some(Repeat::Many { min: 0 });
    Ok(Elements {
        field: id,
        library,
        last,
        is_to_end,
    })
}

/// What finds the last element in the condition that a list ends by, and
/// whether the list ends where the stream does too: `_io.eof`, by itself or
/// beside something else.
fn found(cond: Expr) -> (Option<Expr>, bool) {
    let (mut until, mut is_to_end) = (None, false);
    let mut left = vec![cond];
    while let Some(cond) = left.pop() {
        match cond {
            Expr::Binary(BinOp::Or, one, other) => left.extend([*other, *one]),
            Expr::Member(of, name) if name == "eof" && *of == Expr::Name("_io".into()) => {
                is_to_end = true;
            }
            cond => {
                until = Some(match until.take() {
                    Some(until) => Expr::Binary(BinOp::Or, Box::new(until), Box::new(cond)),
                    None => cond,
                });
            }
        }
    }
    (until, is_to_end)
}

/// Whether the elements of the last field of a library, which goes to the
/// end, stand alone.
fn stand_alone(library: &Library, field: &str) -> Result<(), Whole> {
    let tree = Tree::new(library);
    let root = tree.roots()[0];
    let others = others(tree.nodes()[root].ty, field);
    let mut look = Look {
        tree: &tree,
        root,
        others,
        open: BTreeSet::from([root]),
        seen: Default::default(),
        left: Vec::new(),
    };
    // Again when one more is read in the stream than was known.
    loop {
        // Those read in a window, then those read in the stream itself.
        look.seen = [false, true].map(|_| vec![false; tree.nodes().len()]);
        look.left.push((root, true));
        while let Some((ty, is_open)) = look.left.pop() {
            if !std::mem::replace(&mut look.seen[usize::from(is_open)][ty], true) {
                look.ty(ty, is_open)?;
            }
        }
        let open = tree.roots().iter().copied();
        let open: BTreeSet<usize> = open.filter(|root| look.seen[1][*root]).collect();
        if open == look.open {
            break;
        }
        look.open = open;
    }
    // The elements start and end at a byte.
    let (last, before) = tree.nodes()[root]
        .ty
        .seq
        .split_last()
        .expect("its last field");
    let mut seen = BTreeSet::new();
    for attrs in [before, std::slice::from_ref(last)] {
        if !ends_at_byte(&tree, root, attrs, &mut seen) {
            return Err(Whole {
                at: Some(format!("{}.{field}", tree.path(root))),
                why: BITS,
            });
        }
    }
    Ok(())
}

/// The names that stand for the elements, or for something that is worked out
/// from them or from the stream: the field, and the instances of the first
/// type that ask for it.
fn others(root: &Type, field: &str) -> BTreeSet<String> {
    let mut others = BTreeSet::from([field.to_string(), "_io".to_string()]);
    loop {
        let before = others.len();
        for instance in &root.instances {
            let asks = match &instance.body {
                InstanceBody::Value { value, cond, .. } => {
                    let all = [Some(value), cond.as_ref()];
                    all.into_iter().flatten().any(|expr| names(expr, &others))
                }
                // Looked at with the type.
                InstanceBody::Read { .. } => false,
            };
            if asks {
                others.insert(instance.id.clone());
            }
        }
        if others.len() == before {
            return others;
        }
    }
}

/// Whether an expression has one of these names in it, whatever it is of.
fn names(expr: &Expr, of: &BTreeSet<String>) -> bool {
    named(expr, &mut |name, _| of.contains(name))
}

/// Whether a name of an expression, by itself or as a member of something
/// that is given too, is one that is looked for.
fn named(expr: &Expr, is: &mut dyn FnMut(&str, Option<&Expr>) -> bool) -> bool {
    let mut left = vec![expr];
    while let Some(expr) = left.pop() {
        let found = match expr {
            Expr::Name(name) => is(name, None),
            Expr::Member(of, name) | Expr::Call(of, name, _) => is(name, Some(of)),
            _ => false,
        };
        if found {
            return true;
        }
        left.extend(expr.parts());
    }
    false
}

/// Whether what these fields read in the stream ends where a byte does,
/// whatever is in it.
fn ends_at_byte(tree: &Tree, ty: usize, attrs: &[Attr], seen: &mut BTreeSet<usize>) -> bool {
    let mut bits = 0;
    for attr in attrs.iter().rev() {
        if attr.extent.is_some() {
            break;
        }
        let mut whats = vec![&attr.what];
        while let Some(what) = whats.pop() {
            match what {
                What::Bits { width, .. } if attr.repeat.is_none() && attr.cond.is_none() => {
                    bits += u64::from(*width);
                }
                What::Bits { .. } => return false,
                What::Switch(Switch { cases, .. }) => {
                    // As many bits in each case are not looked for.
                    if cases
                        .iter()
                        .any(|(_, case)| matches!(case, What::Bits { .. }))
                    {
                        return false;
                    }
                    whats.extend(cases.iter().map(|(_, case)| case));
                }
                What::User { path, .. } => {
                    let named = tree.find_type(ty, path);
                    let ends = |named: usize, seen: &mut BTreeSet<usize>| {
                        let attrs = &tree.nodes()[named].ty.seq;
                        !seen.insert(named) || ends_at_byte(tree, named, attrs, seen)
                    };
                    if named.is_some_and(|named| !ends(named, seen)) {
                        return false;
                    }
                }
                _ => {}
            }
        }
        // It may read nothing, and what is before it then ends there.
        let is_there = attr.cond.is_none() && attr.repeat.is_none();
        if is_there && !matches!(attr.what, What::Bits { .. }) {
            break;
        }
    }
    bits % 8 == 0
}

struct Look<'t, 'a> {
    tree: &'t Tree<'a>,
    root: usize,
    others: BTreeSet<String>,
    /// The first types of descriptions that are read in the stream itself.
    open: BTreeSet<usize>,
    seen: [Vec<bool>; 2],
    /// The types that are left to look at, and whether they are read in the
    /// stream itself.
    left: Vec<(usize, bool)>,
}

impl<'a> Look<'_, 'a> {
    fn ty(&mut self, ty: usize, is_open: bool) -> Result<(), Whole> {
        let of: &'a Type = self.tree.nodes()[ty].ty;
        let at = |id: Option<&str>| {
            let path = self.tree.path(ty);
            Some(match id {
                Some(id) => format!("{path}.{id}"),
                None => path,
            })
        };
        if let Some(Endian::Switch(Switch { on, cases })) = &of.endian {
            let keys = cases.iter().filter_map(|(key, _)| key.as_ref());
            for expr in keys.chain([on]) {
                self.expr(expr, ty, is_open)
                    .map_err(|why| Whole { at: at(None), why })?;
            }
        }
        let count = of.seq.len();
        for (index, attr) in of.seq.iter().enumerate() {
            let is_field = ty == self.root && index + 1 == count;
            self.attr(attr, ty, is_open, is_field)
                .map_err(|why| Whole {
                    at: at(attr.id.as_deref()),
                    why,
                })?;
        }
        for instance in &of.instances {
            let looked = match &instance.body {
                // What it is worth is asked for by its name.
                InstanceBody::Value { .. } if ty == self.root => Ok(()),
                InstanceBody::Value { value, cond, .. } => [Some(value), cond.as_ref()]
                    .into_iter()
                    .flatten()
                    .try_for_each(|expr| self.expr(expr, ty, is_open)),
                InstanceBody::Read { .. } if is_open => Err(PLACE),
                InstanceBody::Read { pos, io, attr } => [pos, io]
                    .into_iter()
                    .flatten()
                    .try_for_each(|expr| self.expr(expr, ty, false))
                    .and_then(|()| self.attr(attr, ty, false, false)),
            };
            looked.map_err(|why| Whole {
                at: at(Some(&instance.id)),
                why,
            })?;
        }
        Ok(())
    }

    fn expr(&self, expr: &Expr, ty: usize, is_open: bool) -> Result<(), &'static str> {
        let mut why = None;
        let nodes = self.tree.nodes();
        let root = self.tree.roots()[nodes[ty].file];
        named(expr, &mut |name, of| {
            why = match name {
                "_io" if of == Some(&Expr::Name("_root".into())) && !self.open.contains(&root) => {
                    None
                }
                // The stream of another structure may be the whole one.
                "_io" if is_open || of.is_some() => Some(PLACE),
                "_io" => None,
                // A name alone is one of the type that it stands in.
                name if (of.is_some() || ty == self.root) && self.others.contains(name) => {
                    Some(OTHERS)
                }
                _ => None,
            };
            why.is_some()
        });
        why.map_or(Ok(()), Err)
    }

    /// A field: the one whose elements are read, or another.
    fn attr(
        &mut self,
        attr: &'a Attr,
        ty: usize,
        is_open: bool,
        is_field: bool,
    ) -> Result<(), &'static str> {
        let mut exprs: Vec<&Expr> = Vec::new();
        let mut whats = vec![&attr.what];
        let mut attrs = vec![attr];
        let is_window = matches!(
            attr.extent,
            Some(
                Extent::Sized {
                    size: Size::Bytes(_),
                    ..
                } | Extent::Terminated(_)
            )
        );
        if is_open {
            match &attr.extent {
                Some(Extent::Sized {
                    size: Size::ToEnd, ..
                }) => return Err(END),
                Some(Extent::Terminated(end)) if !end.eos_error => return Err(END),
                _ => {}
            }
            match &attr.repeat {
                Some(Repeat::ToEnd) if !is_field => return Err(END),
                Some(Repeat::Many { .. }) => return Err(NEXT),
                _ => {}
            }
        }
        // What is read in a window is not read in the stream.
        let inside = is_open && !is_window;
        while let Some(what) = whats.pop() {
            match what {
                What::Magic(_) | What::Bytes | What::Str { .. } => {}
                What::Number(_) | What::Bits { .. } => {}
                What::User { path, args } => {
                    exprs.extend(args);
                    match self.tree.find_type(ty, path) {
                        Some(named) => self.left.push((named, inside)),
                        None if inside => return Err(UNKNOWN),
                        None => {}
                    }
                }
                What::Composite { args, types, .. } if !inside => {
                    exprs.extend(args);
                    whats.extend(types);
                }
                What::Composite { .. } | What::TypeParam(_) | What::Opaque if inside => {
                    return Err(UNKNOWN);
                }
                What::Composite { .. } | What::TypeParam(_) | What::Opaque => {}
                What::Switch(Switch { on, cases }) => {
                    exprs.push(on);
                    for (key, case) in cases {
                        exprs.extend(key);
                        whats.push(case);
                    }
                }
                What::Text(_) if inside => return Err(NEXT),
                What::Text(Text::Run { .. }) => {}
                What::Text(Text::Choice(all)) => {
                    attrs.extend(all);
                    whats.extend(all.iter().map(|one| &one.what));
                }
                What::Text(Text::Ahead(what) | Text::Not(what)) => whats.push(what),
            }
        }
        for attr in attrs {
            said(attr, &mut exprs);
        }
        for expr in exprs {
            self.expr(expr, ty, is_open)?;
            if is_field && named(expr, &mut |name, of| name == "_index" && of.is_none()) {
                return Err(OTHERS);
            }
        }
        Ok(())
    }
}

/// The expressions of a field beside those of what it holds.
fn said<'a>(attr: &'a Attr, to: &mut Vec<&'a Expr>) {
    if let Some(Extent::Sized {
        size: Size::Bytes(size),
        ..
    }) = &attr.extent
    {
        to.push(size);
    }
    match &attr.process {
        Some(Process::Xor(by) | Process::Rol(by) | Process::Ror(by)) => to.push(by),
        Some(Process::Custom { args, .. }) => to.extend(args),
        Some(Process::Zlib) | None => {}
    }
    if let Some(valid) = &attr.valid {
        let one = [&valid.eq, &valid.min, &valid.max, &valid.expr];
        to.extend(one.into_iter().flatten().chain(&valid.any_of));
    }
    if let Some(Repeat::Times(expr) | Repeat::Until(expr)) = &attr.repeat {
        to.push(expr);
    }
    to.extend(attr.cond.iter().chain(&attr.parent));
    if let Some(relation) = &attr.relation {
        for quantity in &relation.of {
            match quantity {
                Quantity::Len(region) | Quantity::Checksum { region, .. } => {
                    to.extend([&region.first, &region.last]);
                }
                Quantity::Count(field) | Quantity::Offset(field) => to.push(field),
            }
        }
        to.push(&relation.value);
    }
    for layer in &attr.layers {
        if let Level::Exact(settings) = &layer.level {
            to.extend(settings.iter().filter_map(|setting| setting.value.as_ref()));
        }
    }
}
