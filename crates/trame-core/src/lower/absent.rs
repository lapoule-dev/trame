//! Instances whose `if` says no, where something is made of them.
//!
//! ```text
//! seq: [{id: a, type: u1}, {id: b, type: u1, if: j != 2}]
//! instances: {j: {value: 2, if: a == 1}}
//! ```
//!
//! An instance whose `if` says no is nothing in Kaitai, which is a value as
//! another where two values are compared: nothing is equal to nothing, and
//! to no value. It is a condition that does not hold. Nothing can be worked
//! out from it, not even whether it is less than a number: Kaitai stops
//! there. It is handed to a type as any value is, and the parameter is
//! nothing then; so is a computed instance that stands for one that is.
//!
//! A number of a plan is always a number. So whether there is one is asked
//! beside it, before anything is lowered: each type that has such an instance
//! is given another, computed, that says whether that one is something
//! ([`known`]), and a parameter that may be nothing has another beside it.
//! What is asked of the instance is then written with both:
//!
//! - `j == 2` as `j == 2 and` that there is `j`, and `j == k` as both or
//!   none;
//! - `if: j`, `not j`, `j and x` as a condition that holds where there is `j`;
//! - `j + 1` as made of the element of a list of one, at a place that the
//!   list has when there is `j`: there is no match where there is none;
//! - a choice of types on `j` as one on a number that no case has.
//!
//! Nothing is written where the condition is known to hold: `size: len`
//! under `if: has_len`, where `len` has the same one. Bytes and strings are
//! equal to nothing already where they are not there, and what is asked of
//! a member or of an element is no match (see `under_if`).
//!
//! An instance that is read and whose choice takes no case is nothing too.
//!
//! A field of the sequence is another matter: Kaitai's languages do not
//! agree on what one that was not read is, and it is 0 here.

use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::rc::Rc;

use crate::expr::{BinOp, Expr, MAX_DEPTH, UnOp};
use crate::model::{
    Attr, Endian, Extent, Instance, InstanceBody, Param, Process, Repeat, Size, Switch, Type,
    Valid, ValueType, What,
};
use crate::typing::{Kind, Scope, Typing};

use super::awaited::{MAX_PARTS, where_it_is};
use super::reached::{asked_anew, names_one};
use super::simpler::to_copy;
use super::{Rewritten, Source};

/// What is refused of an instance that may be nothing: a list that has it,
/// a choice that looks for it, and what no type says how it takes.
pub(super) const UNSAID: &str = "expr/instance that may be nothing, where a plan needs a value";

/// What is refused of an expression that takes more to write than all of
/// them may.
pub(super) const TOO_LONG: &str = "expr/instances that may be nothing, in too many parts";

/// How many conditions are gone through to know that one holds, each that
/// another one says.
const THROUGH: usize = 8;

/// How many conditions are known to hold in one place, about, and how many
/// parts one of them may have.
const MOST: usize = 64;

/// The name of what says whether an instance or a parameter is something. No
/// description can write it.
fn known(id: &str) -> String {
    format!("whether there is {id}")
}

/// The instance or the parameter that such a name is about.
pub(super) fn about(id: &str) -> Option<&str> {
    id.strip_prefix("whether there is ")
}

/// Whether an instance or a parameter is one of those that are added here.
pub(super) fn is_added(id: &str) -> bool {
    about(id).is_some()
}

/// Whether a parameter of a type may be handed nothing.
pub(super) fn may_be_nothing(ty: &Type, param: &str) -> bool {
    ty.params.iter().any(|one| about(&one.id) == Some(param))
}

/// A name of a type, or of any that has it.
type Named = (Option<usize>, String);

/// Where an expression stands, and what holds there: conditions as they are
/// written here.
#[derive(Clone)]
struct At<'a> {
    scope: Scope<'a>,
    holds: Vec<Expr>,
}

/// What says of each instance or parameter that it is something.
type Whether = HashMap<(usize, String), Option<Rc<Expr>>>;

/// What stands for a name of a type, when that is known: an instance or a
/// parameter, with its own type.
type Made<'a> = (Option<usize>, (usize, &'a str));

struct Absent<'a> {
    typing: Typing<'a>,
    /// The instances and the parameters that may be nothing.
    may: HashSet<(usize, String)>,
    /// Their names.
    names: HashSet<String>,
    /// The instances that may be nothing now and something later.
    anew: HashSet<String>,
    /// Where each type is read: by which type, and with what.
    uses: HashMap<usize, Vec<(usize, Vec<Expr>)>>,
    /// Those of which something asks whether they are.
    asked: RefCell<BTreeSet<Named>>,
    /// What says of each that it is something, once it was asked, and those
    /// for which it is being written.
    whether: RefCell<Whether>,
    writing: RefCell<Vec<(usize, String)>>,
    /// How much more may be written.
    left: Cell<usize>,
}

/// The library with what is made of such instances written so. Nothing when
/// there is none.
pub(super) fn written_out(source: Source) -> Option<Rewritten> {
    let conditional = |ty: &Type| ty.instances.iter().any(may_say_no);
    if !to_copy(source)?.iter().any(|(ty, _)| conditional(ty)) {
        return None;
    }
    let absent = Absent::of(source);
    let mut written = Rewritten::of(source);
    let root = absent.typing.tree().roots().first().copied().unwrap_or(0);
    let mut any = false;
    written.each_type(&mut |place, ty| {
        any |= absent.write(place.unwrap_or(root), ty);
    });
    if !any {
        return None;
    }
    // What says whether there is one may ask for another in turn.
    let mut added: BTreeMap<usize, BTreeMap<String, Expr>> = BTreeMap::new();
    let mut done = BTreeSet::new();
    loop {
        let asked: Vec<Named> = absent.asked.borrow().difference(&done).cloned().collect();
        if asked.is_empty() {
            break;
        }
        for (ty, name) in asked {
            for ty in absent.having(ty, &name) {
                if let Some(value) = absent.whether(ty, &name) {
                    let here = added.entry(ty).or_default();
                    here.insert(known(&name), Expr::clone(&value));
                }
            }
            done.insert((ty, name));
        }
    }
    written.each_type(&mut |place, ty| {
        let here = added.get(&place.unwrap_or(root));
        for (id, value) in here.into_iter().flatten() {
            ty.instances.push(Instance {
                id: id.clone(),
                body: InstanceBody::Value {
                    value: value.clone(),
                    enum_name: None,
                    cond: None,
                    evidence: None,
                },
            });
        }
    });
    Some(written)
}

/// Whether an instance may be nothing: its `if` may say no, or its choice may
/// take no case.
fn may_say_no(instance: &Instance) -> bool {
    cond_of(instance).is_some() || choice_of(instance).is_some()
}

/// The choice of an instance that is read, when it may take no case: what has
/// a size is bytes then, and an array is there with no element.
fn choice_of(instance: &Instance) -> Option<&Switch<What>> {
    let InstanceBody::Read { attr, .. } = &instance.body else {
        return None;
    };
    match &attr.what {
        What::Switch(choice) if attr.extent.is_none() && attr.repeat.is_none() => {
            let any_other = choice.cases.iter().any(|(key, _)| key.is_none());
            (!any_other).then_some(choice)
        }
        _ => None,
    }
}

/// The condition of an instance, when it may say no.
pub(super) fn cond_of(instance: &Instance) -> Option<&Expr> {
    let cond = match &instance.body {
        InstanceBody::Value { cond, .. } => cond,
        InstanceBody::Read { attr, .. } => &attr.cond,
    };
    cond.as_ref().filter(|cond| **cond != Expr::Bool(true))
}

fn and(one: Expr, other: Expr) -> Expr {
    match (one, other) {
        (Expr::Bool(true), other) => other,
        (one, Expr::Bool(true)) => one,
        (one, other) => two(BinOp::And, one, other),
    }
}

fn two(op: BinOp, one: Expr, other: Expr) -> Expr {
    Expr::Binary(op, one.into(), other.into())
}

fn not(expr: Expr) -> Expr {
    Expr::Unary(UnOp::Not, expr.into())
}

/// A value where all of these hold, and no match elsewhere.
fn where_all(value: Expr, conds: Vec<Expr>) -> Expr {
    match conds.into_iter().reduce(and) {
        Some(all) => where_it_is(value, &all),
        None => value,
    }
}

/// Whether a condition is short enough to be known to hold: they are looked
/// at for each other.
fn is_short(cond: &Expr) -> bool {
    let (mut parts, mut left) = (0, vec![cond]);
    while let Some(part) = left.pop() {
        parts += 1;
        if parts > MOST {
            return false;
        }
        left.extend(part.parts());
    }
    true
}

/// The conditions that all hold where this one does.
fn each_of(cond: &Expr) -> Vec<Expr> {
    let (mut found, mut left) = (Vec::new(), vec![(cond, true)]);
    while let Some((one, holds)) = left.pop() {
        match (one, holds) {
            (Expr::Binary(BinOp::And | BinOp::BitAnd, a, b), true)
            | (Expr::Binary(BinOp::Or | BinOp::BitOr, a, b), false) => {
                left.extend([(&**a, holds), (&**b, holds)]);
            }
            (Expr::Unary(UnOp::Not, one), holds) => left.push((one, !holds)),
            (Expr::Binary(op @ (BinOp::Eq | BinOp::Ne), a, b), false) => {
                let other = match op {
                    BinOp::Eq => BinOp::Ne,
                    _ => BinOp::Eq,
                };
                found.push(Expr::Binary(other, a.clone(), b.clone()));
            }
            (one, true) => found.push(one.clone()),
            (one, false) => found.push(not(one.clone())),
        }
    }
    found
}

/// Whether a condition holds where another one does, as far as both say
/// something of one value: one that is some constant is no other.
fn implies(one: &Expr, other: &Expr) -> bool {
    if one == other {
        return true;
    }
    let (Expr::Binary(op, of, is), Expr::Binary(asked, about, with)) = (one, other) else {
        return false;
    };
    of == about
        && match (op, asked, &**is, &**with) {
            (BinOp::Eq, BinOp::Ne, Expr::Int(is), Expr::Int(with)) => is != with,
            (BinOp::Ge, BinOp::Ge, Expr::Int(is), Expr::Int(with)) => is >= with,
            (
                BinOp::Eq,
                BinOp::Ne,
                Expr::EnumLit { path, label },
                Expr::EnumLit {
                    path: of,
                    label: with,
                },
            ) => path == of && label != with,
            _ => false,
        }
}

/// The names that an expression is the value of, in one case or another:
/// each with the structure that is asked for it, if one is.
fn stands_for(expr: &Expr) -> Vec<&Expr> {
    let (mut found, mut left) = (Vec::new(), vec![expr]);
    while let Some(part) = left.pop() {
        match part {
            _ if item_of(part).is_some() => left.extend(item_of(part)),
            Expr::Name(_) | Expr::Member(..) => found.push(part),
            Expr::Ternary(_, one, other) => left.extend([&**one, &**other]),
            Expr::Binary(BinOp::And | BinOp::Or, one, other) => {
                left.extend([&**one, &**other]);
            }
            Expr::Cast(base, _) => left.push(base),
            Expr::Index(list, _) => {
                if let Expr::Array(items) = &**list {
                    left.extend(items);
                }
            }
            _ => {}
        }
    }
    found
}

/// The element that an expression is, of a list that is written out and at
/// a place that is too: that list may be such an element.
fn item_of(expr: &Expr) -> Option<&Expr> {
    let items = |list| match (list, item_of(list)) {
        (Expr::Array(items), _) | (_, Some(Expr::Array(items))) => Some(items),
        _ => None,
    };
    match expr {
        Expr::Index(list, at) => match **at {
            Expr::Int(at) => items(list)?.get(usize::try_from(at).ok()?),
            _ => None,
        },
        Expr::Member(list, name) if name == "first" => items(list)?.first(),
        Expr::Member(list, name) if name == "last" => items(list)?.last(),
        _ => None,
    }
}

impl<'a> Absent<'a> {
    fn of(source: Source<'a>) -> Absent<'a> {
        let typing = Typing::of(source.library);
        let mut absent = Absent {
            anew: asked_anew(typing.tree().nodes().iter().map(|node| node.ty)),
            typing,
            may: HashSet::new(),
            names: HashSet::new(),
            uses: HashMap::new(),
            asked: RefCell::default(),
            whether: RefCell::default(),
            writing: RefCell::default(),
            left: Cell::new(MAX_PARTS),
        };
        // What stands for each name: a computed instance, or a parameter
        // that is handed it.
        let mut made: HashMap<&str, Vec<Made>> = HashMap::new();
        let mut found: Vec<(usize, &str)> = Vec::new();
        let mut handed: HashMap<usize, Vec<(usize, Vec<Expr>)>> = HashMap::new();
        for (ty, node) in absent.typing.tree().nodes().iter().enumerate() {
            let at = Scope::of(ty);
            for one in &node.ty.instances {
                let shadowed = absent.is_first(ty, &one.id);
                if shadowed {
                    continue;
                }
                if may_say_no(one) {
                    found.push((ty, &one.id));
                }
                if let InstanceBody::Value { value, .. } = &one.body {
                    for name in stands_for(value) {
                        if let Some((of, name)) = absent.named(&at, name) {
                            made.entry(name).or_default().push((of, (ty, &one.id)));
                        }
                    }
                }
            }
            for attr in attrs(node.ty) {
                let under = attr.cond.iter().flat_map(each_of).collect();
                for (path, args, under) in uses(&attr.what, under) {
                    let Some(callee) = absent.callee(ty, path, args) else {
                        continue;
                    };
                    handed.entry(callee).or_default().push((ty, args.to_vec()));
                    let params = &absent.typing.tree().nodes()[callee].ty.params;
                    for (param, arg) in params.iter().zip(args) {
                        for name in stands_for(arg) {
                            if let Some((of, name)) = absent.named(&at, name)
                                && !absent.is_there_under(ty, arg, &under)
                            {
                                made.entry(name)
                                    .or_default()
                                    .push((of, (callee, &param.id)));
                            }
                        }
                    }
                }
            }
        }
        absent.uses = handed;
        while let Some((ty, name)) = found.pop() {
            if !absent.may.insert((ty, name.to_string())) {
                continue;
            }
            absent.names.insert(name.to_string());
            let by = made.get(name).into_iter().flatten();
            let by = by.filter(|(of, _)| of.is_none_or(|of| of == ty));
            found.extend(by.map(|(_, by)| *by));
        }
        absent
    }

    /// Whether an expression says something of a stream, which goes on, or
    /// of what is there or not by where that stands.
    fn goes_on(&self, expr: &Expr) -> bool {
        let of_a_stream = matches!(expr, Expr::Name(name) | Expr::Member(_, name) if name == "_io");
        of_a_stream
            || names_one(expr, &self.anew)
            || expr.parts().into_iter().any(|part| self.goes_on(part))
    }

    /// Whether an expression is an instance of the type that has its value
    /// where these hold, as the description writes them.
    fn is_there_under(&self, ty: usize, expr: &Expr, under: &[Expr]) -> bool {
        let Expr::Name(id) = expr else { return false };
        let mut instances = self.typing.tree().nodes()[ty].ty.instances.iter();
        let Some(one) = instances.find(|one| one.id == *id) else {
            return false;
        };
        // It stands for nothing else that has an `if`.
        let alone = match &one.body {
            InstanceBody::Value { value, .. } => stands_for(value)
                .iter()
                .all(|of| matches!(of, Expr::Name(id) if self.is_first(ty, id))),
            InstanceBody::Read { .. } => true,
        };
        let says = |cond: Expr| under.iter().any(|one| implies(one, &cond));
        alone
            && choice_of(one).is_none()
            && cond_of(one)
                .is_some_and(|cond| !self.goes_on(cond) && each_of(cond).into_iter().all(says))
    }

    /// Whether a parameter or a field has the name of an instance.
    fn is_first(&self, ty: usize, name: &str) -> bool {
        let ty = self.typing.tree().nodes()[ty].ty;
        ty.params.iter().any(|one| one.id == name)
            || ty.seq.iter().any(|one| one.id.as_deref() == Some(name))
    }

    /// The type that a use hands these to, when it takes as many. The first
    /// type of all is handed its own from outside.
    fn callee(&self, from: usize, path: &[String], args: &[Expr]) -> Option<usize> {
        let tree = self.typing.tree();
        let callee = tree.find_type(from, path)?;
        let takes = tree.nodes()[callee].ty.params.len();
        (takes == args.len() && tree.roots().first() != Some(&callee)).then_some(callee)
    }

    /// The type that has what a name names, when it is known, and the name.
    fn named<'e>(&self, at: &Scope<'a>, expr: &'e Expr) -> Option<Named2<'e>> {
        match expr {
            Expr::Name(name) if !name.starts_with('_') => Some((Some(at.ty), name)),
            Expr::Member(base, name) if !name.starts_with('_') => {
                match self.typing.kind(at, base) {
                    Ok(Kind::Struct(ty)) => Some((Some(ty), name)),
                    Ok(Kind::AnyStruct | Kind::Unknown) => Some((None, name)),
                    _ => None,
                }
            }
            _ => None,
        }
    }

    /// An expression of a type as another one writes it, which names a
    /// structure of the first so. Nothing where an enum has not the same name
    /// for both.
    fn seen_outside(&self, of: &Expr, (ty, expr): (usize, &Expr), by: usize) -> Option<Expr> {
        let tree = self.typing.tree();
        let mut left = vec![expr];
        while let Some(part) = left.pop() {
            match part {
                Expr::EnumLit { path, .. } => {
                    let [here, there] = [ty, by].map(|ty| tree.find_enum(ty, path));
                    let same = here.zip(there).is_some_and(|(a, b)| std::ptr::eq(a, b));
                    same.then_some(())?;
                }
                Expr::SizeOf { .. } | Expr::Cast(..) => return None,
                _ => {}
            }
            left.extend(part.parts());
        }
        let mut expr = expr.clone();
        expr.put(&|part| match part {
            Expr::Name(name) => Some(Expr::Member(of.clone().into(), name.clone())),
            _ => None,
        });
        Some(expr)
    }

    /// The types that have such a name, when they are these.
    fn having(&self, ty: Option<usize>, name: &str) -> Vec<usize> {
        let nodes = self.typing.tree().nodes();
        let has = |ty: &usize| {
            self.is_first(*ty, name) || nodes[*ty].ty.instances.iter().any(|one| one.id == name)
        };
        match ty {
            Some(ty) => vec![ty],
            None => (0..nodes.len()).filter(has).collect(),
        }
    }

    /// Whether what a name names may be nothing.
    fn may_be(&self, (ty, name): Named2) -> bool {
        match ty {
            Some(ty) => self.may.contains(&(ty, name.to_string())),
            None => self.names.contains(name),
        }
    }

    /// What says that this instance of a type is something. Nothing for a
    /// parameter that may be nothing: another one says it.
    fn whether(&self, ty: usize, name: &str) -> Option<Rc<Expr>> {
        let this = (ty, name.to_string());
        if let Some(said) = self.whether.borrow().get(&this) {
            return said.clone();
        }
        self.writing.borrow_mut().push(this.clone());
        let said = self.said_of(ty, name).map(Rc::new);
        self.writing.borrow_mut().pop();
        self.whether.borrow_mut().insert(this, said.clone());
        said
    }

    fn said_of(&self, ty: usize, name: &str) -> Option<Expr> {
        if !self.may.contains(&(ty, name.to_string())) {
            return Some(Expr::Bool(true));
        }
        let node = self.typing.tree().nodes()[ty].ty;
        if node.params.iter().any(|one| one.id == name) {
            return None;
        }
        let one = node.instances.iter().find(|one| one.id == name)?;
        let at = At {
            scope: Scope::of(ty),
            holds: Vec::new(),
        };
        let cond = cond_of(one).map_or(Expr::Bool(true), |cond| self.truth(&at, cond));
        let value = match &one.body {
            InstanceBody::Value { value, .. } => self.there(&self.under(&at, &cond), value),
            InstanceBody::Read { .. } => {
                choice_of(one).map(|choice| self.any_case(&self.under(&at, &cond), choice))
            }
        };
        Some(and(cond, value.unwrap_or(Expr::Bool(true))))
    }

    /// What says that a choice takes one of its cases. One that goes on takes
    /// another at another time, and Kaitai asks again where it took none.
    fn any_case(&self, at: &At<'a>, choice: &Switch<What>) -> Expr {
        if self.goes_on(&choice.on) {
            return Expr::Name(UNSAID.into());
        }
        let is = |key: &Expr| self.truth(at, &two(BinOp::Eq, choice.on.clone(), key.clone()));
        let keys = choice.cases.iter().filter_map(|(key, _)| key.as_ref());
        let any = keys.map(is).reduce(|one, other| two(BinOp::Or, one, other));
        self.counted(any.unwrap_or(Expr::Bool(false)))
    }

    /// What was written, when there is as much left to write: it is counted
    /// again in what it is part of.
    fn counted(&self, written: Expr) -> Expr {
        let mut left = self.left.get();
        let mut parts = vec![&written];
        while let Some(part) = parts.pop() {
            let Some(less) = left.checked_sub(1) else {
                self.left.set(0);
                return Expr::Name(TOO_LONG.into());
            };
            left = less;
            parts.extend(part.parts());
        }
        self.left.set(left);
        written
    }

    /// Whether an expression is something, as a condition. Nothing for one
    /// that always is.
    fn there(&self, at: &At<'a>, expr: &Expr) -> Option<Expr> {
        let there = self.counted(self.there_or_not(at, expr)?);
        (!self.known_to_hold(at, &there, THROUGH)).then_some(there)
    }

    fn there_or_not(&self, at: &At<'a>, expr: &Expr) -> Option<Expr> {
        let named = |of| self.named(&at.scope, of);
        let mut names = stands_for(expr).into_iter().filter_map(named);
        if !self.may_ask(expr) || !names.any(|name| self.may_be(name)) {
            return None;
        }
        if self.left.get() == 0 {
            return Some(Expr::Name(TOO_LONG.into()));
        }
        let or = |there: Option<Expr>| there.unwrap_or(Expr::Bool(true));
        if let Some(item) = item_of(expr) {
            return self.there(at, item);
        }
        match expr {
            Expr::Name(id) | Expr::Member(_, id) => {
                let (ty, name) = self.named(&at.scope, expr)?;
                self.asked.borrow_mut().insert((ty, name.to_string()));
                Some(match expr {
                    Expr::Member(base, _) => Expr::Member(self.plain(at, base).into(), known(id)),
                    _ => Expr::Name(known(id)),
                })
            }
            Expr::Cast(base, _) => self.there(at, base),
            // Of a list that is written out: the one that is at the place.
            Expr::Index(list, index) => {
                let Expr::Array(items) = &**list else {
                    return None;
                };
                let there = items.iter().map(|item| or(self.there(at, item)));
                let there: Vec<Expr> = there.collect();
                let any = there.iter().any(|one| *one != Expr::Bool(true));
                let of = Expr::Array(there).into();
                any.then(|| Expr::Index(of, self.whole(at, index).into()))
            }
            Expr::Ternary(cond, one, other) => {
                let cond = self.truth(at, cond);
                let one = self.there(&self.under(at, &cond), one);
                let other = self.there(&self.under(at, &not(cond.clone())), other);
                match (one, other) {
                    (None, None) => None,
                    (one, other) => {
                        let [one, other] = [one, other].map(|there| or(there).into());
                        Some(Expr::Ternary(cond.into(), one, other))
                    }
                }
            }
            // The first one, where it decides, and else the other.
            Expr::Binary(op @ (BinOp::And | BinOp::Or), one, other) => {
                let first = self.there(at, one).filter(|_| *op == BinOp::And);
                let (decided, open) = match (op, self.truth(at, one)) {
                    (BinOp::And, one) => (not(one.clone()), one),
                    (_, one) => (one.clone(), not(one)),
                };
                let then = self.there(&self.under(at, &open), other);
                let then = then.map(|then| two(BinOp::Or, decided, then));
                (first.is_some() || then.is_some()).then(|| and(or(first), or(then)))
            }
            _ => None,
        }
    }

    /// Whether what holds where an expression stands says that this does.
    fn known_to_hold(&self, at: &At<'a>, cond: &Expr, left: usize) -> bool {
        if *cond == Expr::Bool(true) || at.holds.iter().any(|one| implies(one, cond)) {
            return true;
        }
        let Some(left) = left.checked_sub(1).filter(|_| is_short(cond)) else {
            return false;
        };
        let all = each_of(cond);
        if all.first() != Some(cond) {
            return all.iter().all(|one| self.known_to_hold(at, one, left));
        }
        // What says that there is an instance is its condition, as far as a
        // few are followed: one may ask for another, or for itself.
        let said = |ty: usize, id: &str| {
            let writing = self.writing.borrow();
            let known = writing.len() < THROUGH && !writing.contains(&(ty, id.to_string()));
            drop(writing);
            known
                .then(|| self.whether(ty, id))?
                .filter(|said| is_short(said))
        };
        let whether = match cond {
            Expr::Name(id) => about(id)
                .and_then(|id| said(at.scope.ty, id))
                .map(|said| Expr::clone(&said)),
            Expr::Member(base, id) => {
                about(id).and_then(|id| match self.typing.kind(&at.scope, base) {
                    Ok(Kind::Struct(ty)) => {
                        self.seen_outside(base, (ty, &*said(ty, id)?), at.scope.ty)
                    }
                    _ => None,
                })
            }
            _ => None,
        };
        whether.is_some_and(|whether| {
            !self.goes_on(&whether) && self.known_to_hold(at, &whether, left)
        })
    }

    /// The same place, where this holds too, and what it says by the
    /// instances that it names.
    fn under(&self, at: &At<'a>, cond: &Expr) -> At<'a> {
        let mut at = at.clone();
        if !is_short(cond) {
            return at;
        }
        let mut left: Vec<(Expr, usize)> = each_of(cond).into_iter().map(|one| (one, 0)).collect();
        while let Some((one, deep)) = left.pop() {
            if self.goes_on(&one) || at.holds.len() > MOST {
                continue;
            }
            if deep < THROUGH {
                let said = self.said_by(&at.scope, &one);
                left.extend(said.iter().flat_map(each_of).map(|one| (one, deep + 1)));
            }
            at.holds.push(one);
        }
        at
    }

    /// What a condition says by its name, or that it does not: the value of
    /// an instance, or what a parameter is handed by the one place that
    /// reads the type.
    fn said_by(&self, at: &Scope<'a>, cond: &Expr) -> Option<Expr> {
        let (named, holds) = match cond {
            Expr::Unary(UnOp::Not, one) => (&**one, false),
            one => (one, true),
        };
        let (ty, name) = self.named(at, named)?;
        let ty = ty?;
        let node = self.typing.tree().nodes()[ty].ty;
        let one = node.instances.iter().find(|one| one.id == name);
        let said = match one.filter(|_| !self.is_first(ty, name)) {
            Some(Instance {
                body:
                    InstanceBody::Value {
                        value, cond: None, ..
                    },
                ..
            }) => match named {
                Expr::Member(base, _) => self.seen_outside(base, (ty, value), at.ty)?,
                _ => value.clone(),
            },
            Some(_) => return None,
            None => {
                let place = node.params.iter().position(|one| one.id == name)?;
                let [(by, args)] = &self.uses.get(&ty)?[..] else {
                    return None;
                };
                let above = Expr::Name("_parent".into());
                let is = self.typing.kind(&Scope::of(ty), &above);
                let known = matches!(named, Expr::Name(_))
                    && matches!(is, Ok(Kind::Struct(is)) if is == *by);
                match args.get(place)? {
                    arg @ Expr::Name(_) if known => self.seen_outside(&above, (*by, arg), ty)?,
                    _ => return None,
                }
            }
        };
        Some(match holds {
            true => said,
            false => not(said),
        })
    }

    /// An expression whose value is only used where it is something.
    fn plain(&self, at: &At<'a>, expr: &Expr) -> Expr {
        let mut asked = Vec::new();
        let value = self.made(at, expr, &mut asked);
        where_all(value, asked)
    }

    /// The same, as it is where all of these hold: that there is each part
    /// that something is made of.
    fn made(&self, at: &At<'a>, expr: &Expr, asked: &mut Vec<Expr>) -> Expr {
        if !self.may_ask(expr) {
            return expr.clone();
        }
        if self.left.get() == 0 {
            return Expr::Name(TOO_LONG.into());
        }
        if let Some(item) = item_of(expr) {
            return self.made(at, item, asked);
        }
        let mut part = |expr: &Expr| self.part(at, expr, asked).into();
        let made = match expr {
            Expr::Binary(op @ (BinOp::And | BinOp::Or), one, other) => {
                let one = self.truth(at, one);
                let open = match op {
                    BinOp::And => one.clone(),
                    _ => not(one.clone()),
                };
                let other = self.truth(&self.under(at, &open), other);
                two(*op, one, other)
            }
            Expr::Binary(op @ (BinOp::Eq | BinOp::Ne), one, other) => {
                self.compared(at, *op, [one, other], asked)
            }
            Expr::Binary(op, one, other) => Expr::Binary(*op, part(one), part(other)),
            Expr::Unary(UnOp::Not, of) => not(self.truth(at, of)),
            Expr::Unary(op, of) => Expr::Unary(*op, part(of)),
            Expr::Ternary(cond, one, other) => {
                let cond = self.truth(at, cond);
                let one = self.plain(&self.under(at, &cond), one);
                let other = self.plain(&self.under(at, &not(cond.clone())), other);
                Expr::Ternary(cond.into(), one.into(), other.into())
            }
            Expr::Index(list, index) => {
                let index = part(index);
                Expr::Index(self.items(at, list, asked).into(), index)
            }
            Expr::Member(list, name)
                if matches!(**list, Expr::Array(_)) && matches!(&**name, "size" | "length") =>
            {
                Expr::Member(self.items(at, list, asked).into(), name.clone())
            }
            // The size of a type asks nothing of what is read.
            Expr::Member(_, name) if name == "_sizeof" => expr.clone(),
            Expr::Member(base, name) => Expr::Member(part(base), name.clone()),
            Expr::Cast(base, name) => Expr::Cast(self.made(at, base, asked).into(), name.clone()),
            Expr::Call(base, name, args) => {
                let base = part(base);
                let args = args.iter().map(|arg| *part(arg)).collect();
                Expr::Call(base, name.clone(), args)
            }
            Expr::Interp(parts) => Expr::Interp(parts.iter().map(|one| *part(one)).collect()),
            Expr::Array(items) => Expr::Array(
                items
                    .iter()
                    .map(|item| match self.says_so(at, item) {
                        true => self.made(at, item, asked),
                        false => self.known_value(at, item),
                    })
                    .collect(),
            ),
            _ => expr.clone(),
        };
        self.counted(made)
    }

    /// What something is made of: it must be there. A structure, a list and
    /// a stream are asked for something, which says so.
    fn part(&self, at: &At<'a>, expr: &Expr, asked: &mut Vec<Expr>) -> Expr {
        let value = self.made(at, expr, asked);
        let there = self.there(at, expr).filter(|there| !asked.contains(there));
        asked.extend(there.filter(|_| {
            !matches!(
                self.typing.kind(&at.scope, expr),
                Ok(Kind::Struct(_) | Kind::AnyStruct | Kind::Stream | Kind::List(_))
            )
        }));
        value
    }

    /// A list that is asked for one of its elements, or for how many there
    /// are: one that is written out may have some that are nothing.
    fn items(&self, at: &At<'a>, list: &Expr, asked: &mut Vec<Expr>) -> Expr {
        match list {
            Expr::Array(items) => {
                let items = items.iter().map(|item| self.made(at, item, asked));
                Expr::Array(items.collect())
            }
            _ => self.made(at, list, asked),
        }
    }

    /// Whether an expression names something that may be nothing, as far as
    /// names say. One that nests too deep is left as it is, and refused for
    /// that.
    fn may_ask(&self, expr: &Expr) -> bool {
        let (mut any, mut left) = (false, vec![(expr, 1)]);
        while let Some((part, depth)) = left.pop() {
            if depth > MAX_DEPTH {
                return false;
            }
            any |= matches!(part, Expr::Name(name) | Expr::Member(_, name)
                if self.names.contains(name));
            left.extend(part.parts().into_iter().map(|part| (part, depth + 1)));
        }
        any
    }

    /// Two values compared: `op` says whether they are equal, or not.
    fn compared(
        &self,
        at: &At<'a>,
        op: BinOp,
        [one, other]: [&Expr; 2],
        asked: &mut Vec<Expr>,
    ) -> Expr {
        let there = [one, other].map(|side| self.there(at, side));
        let sides = [one, other].map(|side| self.made(at, side, asked));
        // Bytes, strings and lists that are not there are equal to nothing.
        let listed = || {
            let is = self.typing.kind(&at.scope, one);
            matches!(
                is,
                Ok(Kind::Str | Kind::Bytes | Kind::Numbers | Kind::List(_))
            )
        };
        // So is a number that is read elsewhere: it is 0 then.
        let is_told = self.is_read(at, one) && self.is_not_zero(at, other)
            || self.is_read(at, other) && self.is_not_zero(at, one);
        // One that is asked for again is asked whether it is there each time.
        let anew = [one, other].iter().any(|side| self.goes_on(side));
        let [one, other] = sides;
        // All of it is worked out, whether one of them is something or not.
        match (there, op) {
            ([None, None], op) => two(op, one, other),
            ([Some(first), Some(then)], op) => {
                let same = two(BinOp::Eq, one, other);
                let same = two(BinOp::BitOr, not(first.clone()), same);
                let same = two(BinOp::BitAnd, two(BinOp::Eq, first, then), same);
                match op {
                    BinOp::Eq => same,
                    _ => not(same),
                }
            }
            (_, op) if !anew && (listed() || is_told) => two(op, one, other),
            ([Some(there), None] | [None, Some(there)], BinOp::Eq) => {
                two(BinOp::BitAnd, there, two(BinOp::Eq, one, other))
            }
            ([Some(there), None] | [None, Some(there)], op) => {
                two(BinOp::BitOr, not(there), two(op, one, other))
            }
        }
    }

    /// Whether a name is that of an instance that is read.
    fn is_read(&self, at: &At<'a>, expr: &Expr) -> bool {
        let Some((Some(ty), name)) = self.named(&at.scope, expr) else {
            return false;
        };
        let mut instances = self.typing.tree().nodes()[ty].ty.instances.iter();
        let one = instances.find(|one| one.id == name);
        let read = one.is_some_and(|one| matches!(one.body, InstanceBody::Read { .. }));
        read && !self.is_first(ty, name)
    }

    /// Whether an expression is a constant that is not 0.
    fn is_not_zero(&self, at: &At<'a>, expr: &Expr) -> bool {
        self.constant(at.scope.ty, expr).is_some_and(|is| is != 0)
    }

    /// The number that a constant is.
    fn constant(&self, ty: usize, expr: &Expr) -> Option<i128> {
        match expr {
            Expr::Int(is) => Some(*is),
            Expr::Bool(is) => Some(i128::from(*is)),
            Expr::EnumLit { path, label } => {
                let mut values = self.typing.tree().find_enum(ty, path)?.values.iter();
                Some(values.find(|(_, name)| name == label)?.0)
            }
            _ => None,
        }
    }

    /// An expression that is a condition: nothing is one that does not hold.
    fn truth(&self, at: &At<'a>, expr: &Expr) -> Expr {
        match expr {
            Expr::Ternary(cond, one, other) if self.may_ask(expr) => {
                let cond = self.truth(at, cond);
                let one = self.truth(&self.under(at, &cond), one);
                let other = self.truth(&self.under(at, &not(cond.clone())), other);
                Expr::Ternary(cond.into(), one.into(), other.into())
            }
            Expr::Name(_) | Expr::Member(..) | Expr::Cast(..) | Expr::Index(..) => {
                match self.there(at, expr) {
                    Some(there) => two(BinOp::And, there, self.plain(at, expr)),
                    None => self.plain(at, expr),
                }
            }
            _ => self.plain(at, expr),
        }
    }

    /// An expression from which something else is made: there is no match
    /// where it is nothing.
    fn whole(&self, at: &At<'a>, expr: &Expr) -> Expr {
        let mut asked = Vec::new();
        let value = self.part(at, expr, &mut asked);
        where_all(value, asked)
    }
}

type Named2<'e> = (Option<usize>, &'e str);

/// The fields of a type, those of its sequence and those read elsewhere.
fn attrs(ty: &Type) -> impl Iterator<Item = &Attr> {
    let instances = ty.instances.iter().filter_map(|one| match &one.body {
        InstanceBody::Read { attr, .. } => Some(&**attr),
        InstanceBody::Value { .. } => None,
    });
    ty.seq.iter().chain(instances)
}

/// The types that a field may read, each with what it is handed, and what
/// holds there.
fn uses(what: &What, under: Vec<Expr>) -> Vec<(&[String], &[Expr], Vec<Expr>)> {
    let (mut found, mut left) = (Vec::new(), vec![(what, under)]);
    while let Some((what, under)) = left.pop() {
        match what {
            What::User { path, args } => found.push((&path[..], &args[..], under)),
            What::Switch(choice) => {
                for (key, what) in &choice.cases {
                    let mut under = under.clone();
                    under.extend(taken(choice, key.as_ref()));
                    left.push((what, under));
                }
            }
            _ => {}
        }
    }
    found
}

/// What holds where a choice takes this case: it is this key, and no other
/// where it is the one that is left.
fn taken<T>(choice: &Switch<T>, key: Option<&Expr>) -> Vec<Expr> {
    let is = |op, key: &Expr| two(op, choice.on.clone(), key.clone());
    match key {
        Some(key) => vec![is(BinOp::Eq, key)],
        None => {
            let keys = choice.cases.iter().filter_map(|(key, _)| key.as_ref());
            keys.map(|key| is(BinOp::Ne, key)).collect()
        }
    }
}

impl<'a> Absent<'a> {
    /// Writes what a type says. Says whether it is written another way.
    fn write(&self, place: usize, ty: &mut Type) -> bool {
        let was = ty.clone();
        let at = At {
            scope: Scope::of(place),
            holds: Vec::new(),
        };
        if let Some(Endian::Switch(choice)) = &mut ty.endian {
            self.choice(&at, choice);
        }
        let elements: Vec<Kind> = attrs(self.typing.tree().nodes()[place].ty)
            .map(|attr| match self.typing.field(place, attr) {
                Kind::List(one) if attr.repeat.is_some() => *one,
                one => one,
            })
            .collect();
        let mut elements = elements.into_iter();
        for attr in &mut ty.seq {
            self.attr(&at, attr, elements.next());
        }
        for instance in &mut ty.instances {
            match &mut instance.body {
                InstanceBody::Value { value, cond, .. } => {
                    let mut at = at.clone();
                    if let Some(cond) = cond {
                        *cond = self.truth(&at, cond);
                        at = self.under(&at, cond);
                    }
                    *value = self.plain(&at, value);
                }
                InstanceBody::Read { pos, io, attr } => {
                    let cond = attr.cond.as_ref().map(|cond| self.truth(&at, cond));
                    let inside = cond.map_or(at.clone(), |cond| self.under(&at, &cond));
                    if let Some(pos) = pos {
                        *pos = self.whole(&inside, pos);
                    }
                    if let Some(io) = io {
                        *io = self.plain(&inside, io);
                    }
                    self.attr(&at, attr, elements.next());
                }
            }
        }
        // After the others: each keeps its place.
        let may = |one: &&Param| self.may.contains(&(place, one.id.clone()));
        let more = ty.params.iter().filter(may).map(|one| Param {
            id: known(&one.id),
            ty: Some(ValueType::Bool),
            enum_name: None,
        });
        let more: Vec<Param> = more.collect();
        ty.params.extend(more);
        *ty != was
    }

    fn attr(&self, at: &At<'a>, attr: &mut Attr, element: Option<Kind<'a>>) {
        let mut at = at.clone();
        if let Some(cond) = &mut attr.cond {
            *cond = self.truth(&at, cond);
            at = self.under(&at, cond);
        }
        let read = At {
            scope: Scope {
                element,
                ..at.scope.clone()
            },
            holds: at.holds.clone(),
        };
        let whole = |expr: &mut Expr| *expr = self.whole(&at, expr);
        self.content(&at, &mut attr.what);
        if let Some(Extent::Sized {
            size: Size::Bytes(size),
            ..
        }) = &mut attr.extent
        {
            whole(size);
        }
        match &mut attr.process {
            Some(Process::Xor(by) | Process::Rol(by) | Process::Ror(by)) => whole(by),
            Some(Process::Custom { args, .. }) => args.iter_mut().for_each(whole),
            Some(Process::Zlib) | None => {}
        }
        match &mut attr.repeat {
            Some(Repeat::Times(times)) => whole(times),
            Some(Repeat::Until(until)) => *until = self.truth(&read, until),
            Some(Repeat::ToEnd | Repeat::Many { .. }) | None => {}
        }
        if let Some(valid) = &mut attr.valid {
            self.valid(&read, valid);
        }
        if let Some(parent) = &mut attr.parent {
            *parent = self.plain(&at, parent);
        }
    }

    /// What a value must be. It is none of those that are nothing.
    fn valid(&self, at: &At<'a>, valid: &mut Valid) {
        let bounds = [&mut valid.eq, &mut valid.min, &mut valid.max];
        for bound in bounds.into_iter().flatten() {
            *bound = self.whole(at, bound);
        }
        if let Some(expr) = &mut valid.expr {
            *expr = self.truth(at, expr);
        }
        let may = valid.any_of.iter().any(|one| self.there(at, one).is_some());
        if may && valid.expr.is_none() {
            let read = Expr::Name("_".into());
            let mut each = std::mem::take(&mut valid.any_of)
                .into_iter()
                .map(|one| self.plain(at, &two(BinOp::Eq, read.clone(), one)));
            let first = each.next();
            valid.expr = first.map(|first| each.fold(first, |all, one| two(BinOp::Or, all, one)));
        } else {
            for one in &mut valid.any_of {
                *one = self.known_value(at, one);
            }
        }
    }

    /// Whether what an expression is says by itself that it is not there: a
    /// structure, a string, bytes and a list are nowhere then.
    fn says_so(&self, at: &At<'a>, expr: &Expr) -> bool {
        matches!(
            self.typing.kind(&at.scope, expr),
            Ok(Kind::Struct(_) | Kind::AnyStruct | Kind::Stream)
                | Ok(Kind::Str | Kind::Bytes | Kind::Numbers | Kind::List(_))
        )
    }

    /// A value that must be something where it is written.
    fn known_value(&self, at: &At<'a>, expr: &Expr) -> Expr {
        match self.there(at, expr) {
            Some(_) => Expr::Name(UNSAID.into()),
            None => self.plain(at, expr),
        }
    }

    fn content(&self, at: &At<'a>, what: &mut What) {
        let mut todo = vec![(what, at.clone())];
        while let Some((what, at)) = todo.pop() {
            match what {
                What::User { path, args } => self.args(&at, path, args),
                What::Switch(choice) => {
                    let keys = choice.cases.iter().map(|(key, _)| key.as_ref());
                    let taken: Vec<Vec<Expr>> = keys.map(|key| taken(choice, key)).collect();
                    self.choice(&at, choice);
                    for ((_, what), taken) in choice.cases.iter_mut().zip(taken) {
                        let under = taken
                            .iter()
                            .fold(at.clone(), |at, one| self.under(&at, one));
                        todo.push((what, under));
                    }
                }
                _ => {}
            }
        }
    }

    /// What a type is handed, and whether each that may be nothing is
    /// something.
    fn args(&self, at: &At<'a>, path: &[String], args: &mut Vec<Expr>) {
        let Some(callee) = self.callee(at.scope.ty, path, args) else {
            for arg in args {
                *arg = match self.says_so(at, arg) {
                    true => self.plain(at, arg),
                    false => self.whole(at, arg),
                };
            }
            return;
        };
        let params = &self.typing.tree().nodes()[callee].ty.params;
        let mut whether = Vec::new();
        for (param, arg) in params.iter().zip(&mut *args) {
            if self.may.contains(&(callee, param.id.clone())) {
                whether.push(self.there(at, arg).unwrap_or(Expr::Bool(true)));
            }
            *arg = self.plain(at, arg);
        }
        args.extend(whether);
    }

    /// A choice made on a value: nothing is no case of it.
    fn choice<T>(&self, at: &At<'a>, choice: &mut Switch<T>) {
        let there = self.there(at, &choice.on);
        for (key, _) in &mut choice.cases {
            if let Some(key) = key {
                *key = self.known_value(at, key);
            }
        }
        let is = self.typing.kind(&at.scope, &choice.on);
        let on = self.plain(at, &choice.on);
        choice.on = match there {
            None => on,
            Some(_) if matches!(is, Ok(Kind::Str | Kind::Bytes)) => on,
            Some(there) => match self.no_case(at.scope.ty, choice) {
                Some(none) => Expr::Ternary(there.into(), on.into(), Expr::Int(none).into()),
                None => Expr::Name(UNSAID.into()),
            },
        };
    }

    /// A number that no case is, when the cases are all constants.
    fn no_case<T>(&self, ty: usize, choice: &Switch<T>) -> Option<i128> {
        let keys = choice.cases.iter().filter_map(|(key, _)| key.as_ref());
        let known: Vec<i128> = keys
            .map(|key| self.constant(ty, key))
            .collect::<Option<_>>()?;
        (0..).find(|one| !known.contains(one))
    }
}
