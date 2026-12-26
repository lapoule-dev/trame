//! Values that a structure computes from what it is not handed in time.
//!
//! ```text
//! seq: [{id: x, type: p}, {id: m, type: u1}, {id: z, type: u1, if: x.v == 1}]
//! types: {p: {instances: {v: {value: _root.m}}}}
//! ```
//!
//! A structure is handed what it needs from outside when it is read, and
//! gives back what is asked of it: `m` is not read when `x` is, and `v`
//! cannot be given back. Kaitai works `v` out when `z` asks for it. So does
//! a plan here: what `v` says is written where it is asked for, as whoever
//! asks names it, `_root.m == 1`.
//!
//! That is the same value as long as nothing it is made of changes between
//! the first time it is asked for, which is the value that Kaitai keeps,
//! and any other. What was read does not, once it was: a field that is one
//! value or a structure, and a parameter. Nor does what an instance of
//! another structure gives, which that structure keeps: it is asked for it
//! at the same time. An array does while it is read, and is named only
//! where it is known to be whole, or not to be read yet: there is no match
//! where that is reached. A stream moves: where it stands stays
//! refused, by the name of the field that is not read yet.
//!
//! What the structure is not asked for any more is asked otherwise:
//!
//! - Where it is an element, `x.last` or `x[2]`, that the array has it, and
//!   where it is read under an `if`, itself or one around it, that this one
//!   holds. The value is then the element of a list of one, at a place that
//!   the list has when the structure is there: `[_root.m][x.size > 0 ? 0 :
//!   1]`. There is no match where it is asked for and is not.
//! - Where the instance has an `if`, that it holds. The value is then that of
//!   an instance of whoever asks, under the same condition, that no
//!   description can name ([`put`]): what is not there is so in the same way.
//!
//! And the structure was read. Where a field that the value is made of comes
//! after it in the structure that holds both, it was as soon as that field
//! is. Anywhere else it has to be known from where whoever asks is read
//! ([`Lowerer::comes_after`]). A value that is made of nothing after the
//! structure is written out too, where it is made of anything outside it:
//! another structure of the type may be read before what it needs, and would
//! have to be handed it as well.
//!
//! This is tried where a description, or an instance that its data alone
//! asks for, is refused for a field that is not read yet, and what was
//! refused is said if it does not lift it.

use std::collections::BTreeSet;

use crate::expr::{BinOp, Expr, MAX_DEPTH};
use crate::model::{Attr, Instance, InstanceBody, Type, ValueType, What};

use crate::typing::IS_READ;

use super::casts::Cast;
use super::given::each_placed;
use super::paths::{chain, members};
use super::simpler::rewritten;
use super::text::{held, read};
use super::{Lowerer, Rewritten, Source};

/// How many parts of expressions may be looked at, all together: a value
/// made of others that are made of others grows with each.
pub(super) const MAX_PARTS: usize = 1 << 16;

/// Who asks for a value: a type, and the field of its sequence that does.
/// Nothing for an instance.
#[derive(Clone, Copy)]
struct Asker {
    ty: usize,
    field: Option<usize>,
}

/// One of the fields that lead to a structure.
struct Step<'a> {
    /// The type that has it, and its place there.
    holder: usize,
    place: usize,
    attr: &'a Attr,
    /// What names it, and the element of it when it is an array.
    named: Expr,
    /// The array that it is an element of, and which one it is. Nothing of
    /// that is known when it is one of both ends.
    element: Option<(Expr, Option<Expr>)>,
}

/// How whoever asks names a structure: from the structure around it that
/// `above` says, as `_root` and `_parent`, by each of these fields.
struct Way<'a, 'n> {
    asker: Asker,
    above: Vec<&'n str>,
    steps: Vec<Step<'a>>,
}

/// A structure that is asked for a value: the one that these many steps of a
/// way lead to, or one around it.
struct Asked<'w, 'a, 'n> {
    way: &'w Way<'a, 'n>,
    ty: usize,
    above: Vec<&'n str>,
    steps: usize,
}

/// A value as whoever asks for it writes it.
struct Written {
    value: Expr,
    /// What the instance is under.
    cond: Option<Expr>,
    /// Whether it is made of a field that comes after the structure, and of
    /// anything outside it.
    late: bool,
    outside: bool,
}

/// The library with each such value written where it is asked for, when
/// there is one.
pub(super) fn written_out(source: Source) -> Option<Rewritten> {
    let mut left = MAX_PARTS;
    let written = rewritten(source, asks_a_member, |known, ty, one| {
        let mut added = Vec::new();
        let mut any = false;
        each_placed(one, &mut |field, expr| {
            let asker = Asker { ty, field };
            any |= known.write_out(asker, expr, MAX_DEPTH, &mut left, &mut added);
        });
        put(one, added);
        any
    });
    written.filter(|_| left > 0)
}

/// Adds computed instances to a type, each with its condition.
fn put(ty: &mut Type, added: Vec<(Expr, Expr)>) {
    for (at, (value, cond)) in added.into_iter().enumerate() {
        ty.instances.push(Instance {
            id: put_as(at),
            body: InstanceBody::Value {
                value,
                enum_name: None,
                cond: Some(cond),
                evidence: None,
            },
        });
    }
}

/// The name of one of the instances that are added to a type. No description
/// can write it.
fn put_as(at: usize) -> String {
    format!("value {at} of another structure")
}

fn asks_a_member(expr: &Expr) -> bool {
    let mut left = vec![expr];
    while let Some(part) = left.pop() {
        if matches!(part, Expr::Member(..)) {
            return true;
        }
        left.extend(part.parts());
    }
    false
}

/// Takes one from what is left. Nothing when nothing is.
pub(super) fn take(left: &mut usize) -> Option<()> {
    *left = left.checked_sub(1)?;
    Some(())
}

fn both(op: BinOp, one: Expr, other: Expr) -> Expr {
    Expr::Binary(op, Box::new(one), Box::new(other))
}

/// All of these hold, in this order. Nothing for none.
fn all(conds: Vec<Expr>) -> Option<Expr> {
    let and = |one, other| both(BinOp::And, one, other);
    conds.into_iter().reduce(and)
}

/// Whether an expression names what only the field that writes it knows: the
/// element just read, or its place.
fn is_of_an_element(expr: &Expr) -> bool {
    let own = matches!(expr, Expr::Name(name) if name == "_" || name == "_index");
    own || expr.parts().into_iter().any(is_of_an_element)
}

impl<'a> Lowerer<'a> {
    /// Writes out the values that an expression asks for, as far down as
    /// `depth`. Says whether there was one. Those that need a condition are
    /// added to `added`, with it.
    fn write_out(
        &self,
        asker: Asker,
        expr: &mut Expr,
        depth: usize,
        left: &mut usize,
        added: &mut Vec<(Expr, Expr)>,
    ) -> bool {
        let Some(depth) = depth.checked_sub(1) else {
            return false;
        };
        if take(left).is_none() {
            return false;
        }
        if let Some(Written {
            mut value, cond, ..
        }) = self.value_asked(asker, expr, depth, left)
        {
            // An instance has no element.
            let named = cond
                .as_ref()
                .map(|cond| [cond, &value].map(is_of_an_element));
            if named.is_none_or(|of_one| of_one == [false; 2]) {
                // It may ask a structure for another in turn.
                self.write_out(asker, &mut value, depth, left, added);
                *expr = match cond {
                    None => value,
                    Some(mut cond) => {
                        self.write_out(asker, &mut cond, depth, left, added);
                        let one = (value, cond);
                        let known = added.iter().position(|known| *known == one);
                        let at = known.unwrap_or(added.len());
                        if known.is_none() {
                            added.push(one);
                        }
                        Expr::Name(put_as(at))
                    }
                };
                return true;
            }
        }
        let mut any = false;
        for part in expr.parts_mut() {
            any |= self.write_out(asker, part, depth, left, added);
        }
        any
    }

    /// The value that an expression asks a structure for, when it is one to
    /// write out: as whoever asks writes it.
    fn value_asked(
        &self,
        asker: Asker,
        expr: &Expr,
        depth: usize,
        left: &mut usize,
    ) -> Option<Written> {
        let Expr::Member(base, name) = expr else {
            return None;
        };
        let (way, ty) = self.way(asker, base)?;
        let asked = |ty, steps| Asked {
            way: &way,
            ty,
            above: way.above.clone(),
            steps,
        };
        let mut written = self.value_of(&asked(ty, way.steps.len()), name, depth, left)?;
        let first = way.steps.first()?;
        let after = self.comes_after(asker, &way.above, first.holder, first.place);
        if !(written.late || written.outside && after) {
            return None;
        }
        let mut there = Vec::new();
        // An array says how many elements it has: it has to be read for that.
        if !after && first.element.is_none() {
            // An instance is asked for at any time, before the structure is
            // read too. The value need not name any of it.
            let own =
                asker.field.is_none() && self.is_itself_named(asker, &way.above, first.holder);
            let field = own.then(|| self.nodes[first.holder].ty.seq[first.place].id.clone())??;
            there.push(Expr::Member(Box::new(Expr::Name(field)), IS_READ.into()));
        }
        // From the outermost in, and each before which element it is.
        for (at, step) in way.steps.iter().enumerate() {
            if let Some(cond) = &step.attr.cond {
                there.push(self.as_asked(&asked(step.holder, at), cond, depth, left)?.0);
            }
            there.extend(step.element.iter().flat_map(has));
        }
        if let Some(there) = all(there) {
            written.value = where_it_is(written.value, &there);
            written.cond = written.cond.map(|cond| where_it_is(cond, &there));
        }
        Some(written)
    }

    /// How an expression names a structure that fields lead to, and the type
    /// of it.
    fn way<'n>(&self, asker: Asker, expr: &'n Expr) -> Option<(Way<'a, 'n>, usize)> {
        enum Link<'n> {
            Named(&'n str),
            At(&'n Expr),
        }
        let (mut links, mut expr) = (Vec::new(), expr);
        loop {
            match expr {
                Expr::Member(base, name) => {
                    links.push(Link::Named(name));
                    expr = base;
                }
                Expr::Index(base, at) => {
                    links.push(Link::At(at));
                    expr = base;
                }
                Expr::Name(name) => {
                    links.push(Link::Named(name));
                    break;
                }
                _ => return None,
            }
        }
        let mut links = links.into_iter().rev().peekable();
        let mut above = Vec::new();
        while let Some(Link::Named(name @ ("_root" | "_parent"))) = links.peek() {
            above.push(*name);
            links.next();
        }
        let (mut ty, _) = self.named_from(asker.ty, &above)?;
        let above = self.by_root(asker.ty, &above);
        let mut named = (!above.is_empty()).then(|| members(&above));
        let mut steps = Vec::new();
        while let Some(link) = links.next() {
            let Link::Named(name) = link else {
                return None;
            };
            let place = self.field_place(ty, name)?;
            let attr = &self.nodes[ty].ty.seq[place];
            if may_read_nothing(&attr.what) {
                return None;
            }
            let field = member(named.take(), name);
            let (this, element) = match &attr.repeat {
                None => (field, None),
                Some(_) => match links.next()? {
                    Link::Named(end @ ("first" | "last")) => {
                        (member(Some(field.clone()), end), Some((field, None)))
                    }
                    Link::Named(_) => return None,
                    Link::At(at) => {
                        let this = Expr::Index(Box::new(field.clone()), Box::new(at.clone()));
                        (this, Some((field, Some(at.clone()))))
                    }
                },
            };
            named = Some(this.clone());
            steps.push(Step {
                holder: ty,
                place,
                attr,
                named: this,
                element,
            });
            ty = self.type_of(ty, &attr.what)?;
        }
        let way = Way {
            asker,
            above,
            steps,
        };
        Some((way, ty))
    }

    /// The value of a computed instance of the structure.
    fn value_of(
        &self,
        asked: &Asked<'_, 'a, '_>,
        name: &str,
        depth: usize,
        left: &mut usize,
    ) -> Option<Written> {
        let mut instances = self.nodes[asked.ty].ty.instances.iter();
        let InstanceBody::Value { value, cond, .. } =
            &instances.find(|instance| instance.id == name)?.body
        else {
            return None;
        };
        let (value, mut late, mut outside) = self.as_asked(asked, value, depth, left)?;
        let mut under = None;
        if let Some(cond) = cond {
            let (cond, after, out) = self.as_asked(asked, cond, depth, left)?;
            under = Some(cond);
            (late, outside) = (late | after, outside | out);
        }
        Some(Written {
            value,
            cond: under,
            late,
            outside,
        })
    }

    /// An expression of the structure as whoever asks writes it, whether it
    /// is made of a field that comes after the structure, and of anything
    /// outside it. Nothing for one that is not to be written out.
    fn as_asked(
        &self,
        asked: &Asked<'_, 'a, '_>,
        expr: &Expr,
        depth: usize,
        left: &mut usize,
    ) -> Option<(Expr, bool, bool)> {
        let depth = depth.checked_sub(1)?;
        take(left)?;
        if let Some(names) = chain(expr)
            && let Some(found) = self.leaf(asked, &names, depth, left)
        {
            return Some(found);
        }
        match expr {
            Expr::Name(_) | Expr::SizeOf { .. } => return None,
            // Enums and types are those that the structure knows.
            Expr::EnumLit { .. } => {
                return Some((Expr::Int(self.known(asked.ty, expr)?), false, false));
            }
            Expr::Cast(_, written) => match self.cast(asked.ty, written) {
                Cast::Type(_) | Cast::NotFound => return None,
                _ => {}
            },
            _ => {}
        }
        let (mut written, mut late, mut outside) = (expr.clone(), false, false);
        for part in written.parts_mut() {
            let (value, after, out) = self.as_asked(asked, part, depth, left)?;
            *part = value;
            (late, outside) = (late | after, outside | out);
        }
        Some((written, late, outside))
    }

    /// The same for names that lead to something that was read or handed, or
    /// to an instance.
    fn leaf(
        &self,
        asked: &Asked<'_, 'a, '_>,
        names: &[&str],
        depth: usize,
        left: &mut usize,
    ) -> Option<(Expr, bool, bool)> {
        let way = asked.way;
        let (owner, rest) = self.named_from(asked.ty, names)?;
        let (last, through) = rest.split_last()?;
        let around = self.seen_from(asked, &names[..names.len() - rest.len()], owner)?;
        let mut ty = owner;
        for name in through {
            let attr = &self.nodes[ty].ty.seq[self.field_place(ty, name)?];
            if attr.repeat.is_some() {
                return None;
            }
            ty = self.type_of(ty, &attr.what)?;
        }
        let (mut late, mut outside) = (false, around.steps < way.steps.len());
        let node = self.nodes[ty].ty;
        if let Some(place) = self.field_place(ty, last) {
            let array = node.seq[place].repeat.is_some();
            let first = if through.is_empty() {
                place
            } else {
                self.field_place(owner, rest[0])?
            };
            if array && !self.is_not_being_read(&around, first) {
                return None;
            }
        } else if let Some(param) = node.params.iter().find(|one| one.id == **last) {
            let kept = matches!(
                param.ty,
                None | Some(
                    ValueType::Number(_)
                        | ValueType::Bits(_)
                        | ValueType::Bool
                        | ValueType::Str
                        | ValueType::Bytes
                )
            );
            if !kept {
                return None;
            }
        } else {
            // The structure that has it keeps it. What it is made of may
            // come after the one that is asked.
            node.instances.iter().find(|one| one.id == **last)?;
            if through.is_empty()
                && let Some(value) = self.value_of(&around, last, depth, left)
            {
                (late, outside) = (value.late, outside | value.outside);
            }
        }
        // Of the structure that holds a step of the way, a later field.
        if let Some(step) = way.steps.get(around.steps)
            && around.above == way.above
            && self.is_held_by(step, owner)
        {
            late |= self
                .field_place(owner, rest[0])
                .is_some_and(|at| at > step.place);
        }
        let of = match around.steps.checked_sub(1) {
            Some(last) => Some(way.steps[last].named.clone()),
            None => (!around.above.is_empty()).then(|| members(&around.above)),
        };
        let value = rest.iter().fold(of, |of, name| Some(member(of, name)));
        Some((value?, late, outside))
    }

    /// The structure that `_root` and `_parent`, one after the other, name
    /// from the one that is asked, which is of the type `ty`.
    fn seen_from<'w, 'n>(
        &self,
        asked: &Asked<'w, 'a, 'n>,
        names: &[&str],
        ty: usize,
    ) -> Option<Asked<'w, 'a, 'n>> {
        let way = asked.way;
        let (mut above, mut steps, mut is) = (asked.above.clone(), asked.steps, asked.ty);
        for name in names {
            if *name == "_root" {
                // It is one structure for all those of a description.
                let top = self.top(is);
                let of_one = |ty: usize| self.top(ty) == top;
                let named = (0..=above.len()).all(|many| {
                    let found = self.named_from(way.asker.ty, &above[..many]);
                    found.is_some_and(|(ty, _)| of_one(ty))
                });
                if !named || !way.steps[..steps].iter().all(|step| of_one(step.holder)) {
                    return None;
                }
                (above, steps, is) = (vec!["_root"], 0, top);
                continue;
            }
            is = self.above[is]?;
            match steps.checked_sub(1) {
                None => above.push("_parent"),
                Some(fewer) => {
                    let step = &way.steps[fewer];
                    // One whose parent is said is not in what holds it.
                    if step.attr.parent.is_some() || !self.is_held_by(step, is) {
                        return None;
                    }
                    (is, steps) = (step.holder, fewer);
                }
            }
        }
        if steps == 0 {
            above = self.by_root(way.asker.ty, &above);
        }
        Some(Asked {
            way,
            ty,
            above,
            steps,
        })
    }

    /// Whether a type is the one that holds a step, or that one as it is read
    /// inside itself.
    fn is_held_by(&self, step: &Step, ty: usize) -> bool {
        [step.holder, self.inner(step.holder)].contains(&ty)
    }

    /// Whether an array that is in the field `place` of a structure, or in
    /// what it reads, is read to its end where the value is asked for, or not
    /// at all: a field that comes before it is no match where it reaches it.
    fn is_not_being_read(&self, of: &Asked, place: usize) -> bool {
        let way = of.way;
        let after = |above: &[&str], holder, place| {
            let own = self.is_itself_named(way.asker, above, holder);
            own && way.asker.field.is_some_and(|field| field < place)
                || self.comes_after(way.asker, above, holder, place)
        };
        match way.steps.first().filter(|_| of.steps > 0) {
            // It is in what the way goes through.
            Some(step) => after(&way.above, step.holder, step.place),
            None => after(&of.above, of.ty, place),
        }
    }

    /// Whether the structure that these names lead to is the one that asks.
    /// The first type names itself `_root` too, where it is one structure.
    fn is_itself_named(&self, asker: Asker, above: &[&str], holder: usize) -> bool {
        above.is_empty() || asker.ty == holder && above == ["_root"]
    }

    /// Whether what a field of a structure around whoever asks reads is read
    /// to its end by then: whoever asks is a field after it, or is in none
    /// of what the structure reads until then. Its instances may be read at
    /// any time.
    fn comes_after(&self, asker: Asker, above: &[&str], holder: usize, place: usize) -> bool {
        if self.is_itself_named(asker, above, holder) {
            return asker.ty == holder && asker.field.is_some_and(|field| field > place);
        }
        let ty = self.nodes[holder].ty;
        let instances = ty.instances.iter().filter_map(|one| match &one.body {
            InstanceBody::Read { attr, .. } => Some(&**attr),
            InstanceBody::Value { .. } => None,
        });
        let fields = ty.seq[..=place].iter().chain(instances);
        let mut left: Vec<(usize, &What)> = fields.map(|attr| (holder, &attr.what)).collect();
        let mut seen = BTreeSet::new();
        while let Some((from, what)) = left.pop() {
            for (what, _) in held([what]) {
                let new = self.structure_of(from, what).filter(|ty| seen.insert(*ty));
                if let Some(ty) = new {
                    left.extend(
                        read(self.nodes[ty].ty)
                            .into_iter()
                            .map(|(what, _)| (ty, what)),
                    );
                }
            }
        }
        !seen.contains(&asker.ty)
    }

    /// Names of `_root` and `_parent` alone, with `_root` for the first
    /// structure however it is named, where the first is one and no other.
    fn by_root<'n>(&self, from: usize, above: &[&'n str]) -> Vec<&'n str> {
        let top = self.top(from);
        let first = |(ty, rest): (usize, &[&str])| ty == top && rest.is_empty();
        let names = self.named_from(from, above).is_some_and(first);
        if names && self.inner(top) == top {
            return vec!["_root"];
        }
        above.to_vec()
    }

    /// The place of a field in the sequence of a type.
    fn field_place(&self, ty: usize, name: &str) -> Option<usize> {
        let mut fields = self.nodes[ty].ty.seq.iter();
        fields.position(|attr| attr.id.as_deref() == Some(name))
    }
}

/// A name of a structure, or one that whoever asks has itself.
fn member(of: Option<Expr>, name: &str) -> Expr {
    match of {
        Some(of) => Expr::Member(Box::new(of), name.into()),
        None => Expr::Name(name.into()),
    }
}

/// Whether a choice of types may read none of them.
fn may_read_nothing(what: &What) -> bool {
    match what {
        What::Switch(choice) => choice.cases.iter().all(|(key, _)| key.is_some()),
        _ => false,
    }
}

/// A value where this holds, and nothing at all where it does not: no match.
pub(super) fn where_it_is(value: Expr, there: &Expr) -> Expr {
    let place = [there.clone(), Expr::Int(0), Expr::Int(1)].map(Box::new);
    let [there, first, none] = place;
    let place = Box::new(Expr::Ternary(there, first, none));
    Expr::Index(Box::new(Expr::Array(vec![value])), place)
}

/// What such an expression says: the condition, and the value.
pub(super) fn said_there(expr: &Expr) -> Option<(&Expr, &Expr)> {
    let Expr::Index(list, place) = expr else {
        return None;
    };
    let (Expr::Array(items), Expr::Ternary(there, first, none)) = (&**list, &**place) else {
        return None;
    };
    let [value] = &items[..] else { return None };
    let places = (&**first, &**none) == (&Expr::Int(0), &Expr::Int(1));
    places.then_some((there, value))
}

/// What has to hold for an array to have an element: this one, or any.
fn has((array, at): &(Expr, Option<Expr>)) -> Vec<Expr> {
    let size = member(Some(array.clone()), "size");
    match at {
        None => vec![both(BinOp::Gt, size, Expr::Int(0))],
        Some(at) => vec![
            both(BinOp::Ge, at.clone(), Expr::Int(0)),
            both(BinOp::Lt, at.clone(), size),
        ],
    }
}
