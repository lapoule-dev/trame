//! Types that are handed values of any type.
//!
//! A parameter may be of type `any`. Kaitai lets nothing be done with one
//! but to see it as a type (`p.as<u1>`) and to hand it on: in one use of the
//! type that has the parameter, it is what is handed to it there. So such a
//! type is written once for each list of sorts that it is handed, before
//! anything is lowered, with what the sorts are in the place of `any`: a
//! number, a condition, bytes, a string, a structure, a stream, or an array
//! of them. It is from then on a type like any other.
//!
//! The first list that is found is that of the type itself: one that is
//! handed the same everywhere is still one type. For every other list a copy
//! of the type stands beside it, with the types nested in it, and what hands
//! it that list reads the copy. The copy is named by its list, `piece<str>`,
//! which no description can write.
//!
//! What a type is handed it may hand on. What it hands is known once its own
//! list is, so the library is gone through again as long as a list is found.
//! A type that hands itself its parameter in a list (`next([p])`) is handed
//! something new each time: a library has no more than [`MAX_COPIES`]
//! copies, and a call that would need one more is refused by name. It is gone
//! through [`MAX_PASSES`] times at most: a value that is handed on through
//! more types than that is still of any type there, and refused as one.
//!
//! A cast to a type that has copies (`body.as<piece>`) is to the one that is
//! read there. Where that is not known before a file is read, it is refused
//! by name.
//!
//! An argument may be of a sort that only the file says, as a choice between
//! a number and a structure is. It is then handed whole, as a structure is:
//! what the type asks of it is asked where it is handed (see `params`), and
//! a member of one of the types of the choice is found there. As a number it
//! is refused by name.
//!
//! A type that is handed arrays (`u1[]`) is written once for each kind of
//! list in the same way ([`by_list`]), where an element of one is refused
//! for being handed both an array that is read and a list that an expression
//! makes, arrays of several sorts, or lists of several sizes. An element of
//! `piece<list 2>` is then found as where there is no other.
//!
//! A composite is named by the hash of what it is, which a list would
//! change: a library that has one is left as it is.

use std::collections::BTreeMap;

use crate::expr::Expr;
use crate::model::tree::{Node, Tree};
use crate::model::{Attr, InstanceBody, Library, Number, Param, Path, Type, ValueType, What};
use crate::prim::Prim;
use crate::typing::{Kind, Scope, Typing};

use super::floats::Nature;
use super::given::{each, name_of};
use super::handed_arrays::KindOfList;
use super::simpler::to_copy;
use super::text::read;
use super::{Lowerer, Rewritten, Source};

/// How many copies a library may have of its types that are handed values of
/// any type.
pub const MAX_COPIES: usize = 64;

/// How many times a library is gone through to find what its types are
/// handed. Each time costs as much as the library is long.
pub const MAX_PASSES: usize = 128;

/// What the number of a copy that is written for a kind of list is after.
const LIST: &str = "<list ";

/// Where a type is: its description, then the place of each type among those
/// nested in the one around it. A type that is added comes after the others,
/// so this is the same afterwards.
type At = (usize, Vec<usize>);

/// What a type is written once for each list of.
#[derive(Clone, Copy, PartialEq)]
enum By {
    /// The sorts of what its parameters of any type are handed.
    Sort,
    /// The kinds of list that its parameters which are arrays are handed.
    List,
}

impl By {
    /// Whether a type is written for what this parameter is handed.
    fn takes(self, param: &Param) -> bool {
        match self {
            By::Sort => open(param),
            By::List => matches!(param.ty, Some(ValueType::Array(_))),
        }
    }
}

/// What is known of a value that a type is handed.
#[derive(Clone, PartialEq)]
enum Handed {
    Sort(ValueType),
    List(KindOfList),
}

/// A type that is handed values of any type, or arrays.
struct Taker {
    /// As it is while nothing is known of what it is handed.
    open: Type,
    /// The lists of what it is handed, each with the name of the type that
    /// is written for it: the type itself for the first.
    lists: Vec<(Vec<Handed>, String)>,
}

/// Why a name of a type, or of one in a cast, leads nowhere, when it is one
/// of those that are written here.
pub(super) fn no_copy(name: &str) -> Option<String> {
    match name.trim_end_matches("[]") {
        name if name.ends_with("<>") => {
            Some("expr/cast to a type that is handed values of several sorts".into())
        }
        name if name.ends_with('>') => Some(format!(
            "type/more than {MAX_COPIES} copies of types that are handed values of any type"
        )),
        _ => None,
    }
}

/// A name in a type, without what tells it from those that are written for
/// other lists.
pub(super) fn as_one(name: &str) -> String {
    let mut parts = name.split(LIST);
    let first = parts.next().unwrap_or_default().to_string();
    let after = parts.filter_map(|part| part.split_once('>'));
    after.fold(first, |name, (_, after)| name + after)
}

/// Whether a parameter says nothing of what it is handed.
fn open(param: &Param) -> bool {
    param.ty == Some(ValueType::Any) && param.enum_name.is_none()
}

/// The library with a type for each list of what a type with a parameter of
/// any type is handed. Nothing when none is handed anything. Each time the
/// library is gone through takes a step of `work` for each type and for each
/// field: it stops there when they are out.
pub(super) fn settled(source: Source, work: &mut usize) -> Option<Rewritten> {
    written_by(By::Sort, source, work)
}

/// The same for each kind of list of what a type with a parameter that is an
/// array is handed. Nothing when each is handed one kind.
pub(super) fn by_list(source: Source, work: &mut usize) -> Option<Rewritten> {
    written_by(By::List, source, work)
}

fn written_by(by: By, source: Source, work: &mut usize) -> Option<Rewritten> {
    let types = to_copy(source)?;
    let composite = |(what, _): &(&What, bool)| matches!(what, What::Composite { .. });
    let takes = |(ty, _): &(&Type, _)| ty.params.iter().any(|param| by.takes(param));
    if !types.iter().any(takes) || types.iter().any(|(ty, _)| read(ty).iter().any(composite)) {
        return None;
    }
    let mut written = Rewritten::of(source);
    let mut takers: BTreeMap<At, Taker> = BTreeMap::new();
    let mut copies = 0;
    let mut last = false;
    for _ in 0..MAX_PASSES {
        let before = written.clone();
        let known = Known::of(before.source(), last);
        let steps = |node: &Node| 1 + read(node.ty).len();
        let steps = known.typing.tree().nodes().iter().map(steps).sum();
        let Some(left) = work.checked_sub(steps) else {
            break;
        };
        *work = left;
        let mut found = Found {
            by,
            known,
            takers: &mut takers,
            copies: &mut copies,
            new: Vec::new(),
        };
        written.each_type(&mut |place, ty| {
            each_call(ty, &mut |path, args| {
                if let Some(name) = found.reads(place.unwrap_or(0), path, args) {
                    *path.last_mut().expect("a type that is found has a name") = name;
                }
            });
        });
        let new = found.new;
        if new.is_empty() {
            if last {
                break;
            }
            // What is of any sort by now is so whatever is handed.
            last = true;
        }
        for (at, list) in new {
            write(&mut written.library, &at, &takers[&at], &list);
        }
    }
    let copied = |taker: &Taker| taker.lists.len() > 1;
    if takers.is_empty() || by == By::List && !takers.values().any(copied) {
        return None;
    }
    if takers.values().any(copied) {
        let before = written.clone();
        let known = Known::of(before.source(), last);
        written.each_type(&mut |place, ty| {
            each(ty, &mut |expr| {
                known.casts(&takers, place.unwrap_or(0), expr)
            });
        });
    }
    Some(written)
}

/// What is known of a library before a file is read.
struct Known<'a> {
    source: Source<'a>,
    typing: Typing<'a>,
    /// Where each type is, in the order of the tree.
    places: Vec<At>,
    /// Which numbers a value may be is asked of the lowering.
    lowerer: Option<Lowerer<'a>>,
    /// Whether what is of any sort is handed whole.
    whole: bool,
}

impl<'a> Known<'a> {
    fn of(source: Source<'a>, whole: bool) -> Known<'a> {
        let typing = Typing::of(source.library);
        let places = places(typing.tree());
        Known {
            source,
            typing,
            places,
            lowerer: None,
            whole,
        }
    }

    /// What a value is that a type hands, as a parameter would declare it.
    /// Nothing when that is not known before a file is read.
    fn sort(&mut self, from: usize, value: &Expr) -> Option<ValueType> {
        let mut kind = self.typing.kind(&Scope::of(from), value).ok()?;
        let mut lists = 0;
        while let Kind::List(of) = kind {
            (kind, lists) = (*of, lists + 1);
        }
        let number = |prim| ValueType::Number(Number::Exact(prim));
        let one = match kind {
            Kind::Int | Kind::Enum(_) => number(self.integer(from, value)),
            Kind::Numbers => {
                lists += 1;
                number(self.integer(from, value))
            }
            Kind::Float => number(Prim::F64Le),
            Kind::Bool => ValueType::Bool,
            Kind::Str => ValueType::Str,
            Kind::Bytes => ValueType::Bytes,
            Kind::Struct(_) | Kind::AnyStruct => ValueType::Struct,
            Kind::Stream => ValueType::Io,
            Kind::Any if self.whole && lists == 0 && !self.waits(from) => ValueType::Struct,
            Kind::Any | Kind::Unknown | Kind::List(_) => return None,
        };
        let array = |of: ValueType, _| ValueType::Array(of.into());
        Some((0..lists).fold(one, array))
    }

    /// What is known of a value that a type hands.
    fn handed(&mut self, by: By, from: usize, value: &Expr) -> Option<Handed> {
        if by == By::Sort {
            return self.sort(from, value).map(Handed::Sort);
        }
        let source = self.source;
        let lowerer = self.lowerer.get_or_insert_with(|| Lowerer::new(source));
        lowerer.kind_of_list(from, value).map(Handed::List)
    }

    /// Whether nothing is known of what a type is handed: nothing reads it.
    fn waits(&self, ty: usize) -> bool {
        self.typing.tree().nodes()[ty].ty.params.iter().any(open)
    }

    /// The numbers of eight bytes that hold a whole number, or those of an
    /// array: with a sign, unless some that it may be are past them.
    fn integer(&mut self, from: usize, value: &Expr) -> Prim {
        let source = self.source;
        let lowerer = self.lowerer.get_or_insert_with(|| Lowerer::new(source));
        match lowerer.nature_in(from, value) {
            Nature::Integer(span) | Nature::Integers(span) if !span.signed() => Prim::U64Le,
            _ => Prim::S64Le,
        }
    }

    /// Names the copy that is read where a cast names the type that it is a
    /// copy of, at any place of an expression.
    fn casts(&self, takers: &BTreeMap<At, Taker>, from: usize, expr: &mut Expr) {
        let mut left = vec![expr];
        while let Some(expr) = left.pop() {
            if let Expr::Cast(base, written) = expr {
                let (one, array) = match written.strip_suffix("[]") {
                    Some(one) => (one, "[]"),
                    None => (&written[..], ""),
                };
                let mut path: Vec<String> = one.split("::").map(str::to_string).collect();
                let ty = self.typing.tree().find_type(from, &path);
                let at = ty.map(|ty| &self.places[ty]);
                if let Some(at) = at
                    && let Some(taker) = takers.get(at)
                    && taker.lists.len() > 1
                {
                    // `simpler` took out a cast of an array to what it is.
                    let named = match self.typing.kind(&Scope::of(from), base) {
                        Ok(Kind::Struct(read)) => self.is_one_of(at, taker, read),
                        _ => None,
                    };
                    // Which is read is not known: nothing has this name, and
                    // `not_cast` refuses it.
                    let name = named.unwrap_or_else(|| format!("{}<>", taker.open.id));
                    *path.last_mut().expect("a name") = name;
                    *written = path.join("::") + array;
                }
            }
            left.extend(expr.parts_mut());
        }
    }

    /// The name of a type when it is the one that is handed values of any
    /// type, or one of its copies.
    fn is_one_of(&self, at: &At, taker: &Taker, ty: usize) -> Option<String> {
        let (file, inside) = &self.places[ty];
        let beside = match (inside.split_last(), at.1.split_last()) {
            (Some((_, around)), Some((_, other))) => *file == at.0 && around == other,
            (None, None) => true,
            _ => false,
        };
        let id = &self.typing.tree().nodes()[ty].ty.id;
        let mut names = taker.lists.iter().map(|(_, name)| name);
        (beside && names.any(|name| name == id)).then(|| id.clone())
    }
}

/// Where each type of a tree is, in its order.
fn places(tree: &Tree) -> Vec<At> {
    let nodes = tree.nodes();
    let mut nested = vec![0; nodes.len()];
    let mut places: Vec<At> = Vec::with_capacity(nodes.len());
    for node in nodes {
        let inside = match node.parent {
            Some(parent) => {
                let place = nested[parent];
                nested[parent] += 1;
                [&places[parent].1[..], &[place]].concat()
            }
            None => Vec::new(),
        };
        places.push((node.file, inside));
    }
    places
}

/// What is found when a library is gone through.
struct Found<'a, 'f> {
    by: By,
    known: Known<'a>,
    takers: &'f mut BTreeMap<At, Taker>,
    copies: &'f mut usize,
    /// The lists found this time, each with the type that is handed it.
    new: Vec<(At, Vec<Handed>)>,
}

impl Found<'_, '_> {
    /// The name of the type that is written for what a call hands. Nothing
    /// for a type that says what it takes, and for a list that is not known.
    fn reads(&mut self, from: usize, path: &[String], args: &[Expr]) -> Option<String> {
        let tree = self.known.typing.tree();
        let callee = tree.find_type(from, path)?;
        let (ty, at) = (tree.nodes()[callee].ty, self.known.places[callee].clone());
        let params = self.takers.get(&at).map_or(ty, |taker| &taker.open);
        let params = &params.params;
        let by = self.by;
        if params.len() != args.len() || !params.iter().any(|param| by.takes(param)) {
            return None;
        }
        let handed = params.iter().zip(args).filter(|(param, _)| by.takes(param));
        let known = &mut self.known;
        let list = handed.map(|(_, arg)| known.handed(by, from, arg));
        let list: Vec<Handed> = list.collect::<Option<_>>()?;
        let taker = self.takers.entry(at.clone()).or_insert_with(|| Taker {
            open: ty.clone(),
            lists: Vec::new(),
        });
        if let Some((_, name)) = taker.lists.iter().find(|(known, _)| *known == list) {
            return Some(name.clone());
        }
        let own = taker.lists.is_empty();
        let name = match own {
            true => ty.id.clone(),
            false if by == By::List => {
                format!("{}{LIST}{}>", taker.open.id, taker.lists.len() + 1)
            }
            false => format!("{}<{}>", taker.open.id, said(&list)),
        };
        // Past the bound no type has the name, and `user` refuses it.
        if own || *self.copies < MAX_COPIES {
            *self.copies += usize::from(!own);
            taker.lists.push((list.clone(), name.clone()));
            self.new.push((at, list));
        }
        Some(name)
    }
}

/// The sorts of what a type is handed, as the name of a copy says them.
fn said(list: &[Handed]) -> String {
    let one = |handed: &Handed| match handed {
        Handed::Sort(ty) => Some(name_of(Some(ty))),
        _ => None,
    };
    list.iter().filter_map(one).collect::<Vec<_>>().join(", ")
}

/// Goes through the types that a type reads, in the order they are written
/// in, each with what it is handed.
fn each_call(ty: &mut Type, on: &mut dyn FnMut(&mut Path, &[Expr])) {
    let read = |body| match body {
        &mut InstanceBody::Read { ref mut attr, .. } => Some(&mut **attr),
        InstanceBody::Value { .. } => None,
    };
    let placed = ty.instances.iter_mut().map(|one| &mut one.body);
    let fields = ty.seq.iter_mut().chain(placed.filter_map(read));
    let mut left: Vec<&mut What> = fields.map(|attr: &mut Attr| &mut attr.what).collect();
    left.reverse();
    while let Some(what) = left.pop() {
        match what {
            What::User { path, args } => on(path, args),
            What::Switch(choice) => {
                left.extend(choice.cases.iter_mut().map(|(_, what)| what).rev());
            }
            _ => {}
        }
    }
}

/// Writes the type of a list: the type that is there, or a copy beside it.
fn write(library: &mut Library, (file, inside): &At, taker: &Taker, list: &[Handed]) {
    let declare = |ty: &mut Type| {
        let params = ty.params.iter_mut().filter(|param| open(param));
        for (param, handed) in params.zip(list) {
            if let Handed::Sort(ty) = handed {
                param.ty = Some(ty.clone());
            }
        }
    };
    let mut around = &mut library.roots[*file];
    if taker.lists[0].0 == list {
        for &place in inside {
            around = &mut around.types[place];
        }
        return declare(around);
    }
    let of_list = taker.lists.iter().find(|(known, _)| known == list);
    let mut copy = taker.open.clone();
    copy.id = of_list.expect("a list that was found").1.clone();
    declare(&mut copy);
    let Some((_, outer)) = inside.split_last() else {
        // Those that import the description import its copy, which finds what
        // the description does, itself included.
        library.imports.resize(library.roots.len(), Vec::new());
        let new = library.roots.len();
        library.roots.push(copy);
        for imports in &mut library.imports {
            if imports.contains(file) {
                imports.push(new);
            }
        }
        let own = library.imports[*file].iter().chain([file]);
        let own = own.copied().collect();
        library.imports.push(own);
        return;
    };
    for &place in outer {
        around = &mut around.types[place];
    }
    around.types.push(copy);
}
