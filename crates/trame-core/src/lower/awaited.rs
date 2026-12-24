//! Values that a structure computes from a field read after it.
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
//! and any other. So it is made of constants, of parameters and of fields
//! of sequences that hold one value, and of computed instances that are
//! made of the same. An array may be asked for while it is read, a stream
//! moves, an instance is read where it is first asked for: what is made of
//! these stays refused, by the name of the field that is not read yet.
//!
//! What the structure is not asked for any more is not checked either. So
//! it is one that is read each time what holds it is: neither an element
//! nor under an `if`. And one of the fields its value is made of stands
//! after it in the structure that holds both: where that field was read, the
//! structure was.
//!
//! This is tried where a description, or an instance that its data alone
//! asks for, is refused for a field that is not read yet, and what was
//! refused is said if it does not lift it.

use crate::expr::{Expr, MAX_DEPTH};
use crate::model::{Attr, InstanceBody, ValueType, What};

use super::casts::Cast;
use super::paths::{chain, members};
use super::simpler::rewritten;
use super::{Lowerer, Rewritten, Source};

/// How many parts of expressions may be looked at, all together: a value
/// made of others that are made of others grows with each.
const MAX_PARTS: usize = 1 << 16;

/// How a structure is named from the type that asks: as names, none for the
/// one that asks.
type Names<'n> = Vec<&'n str>;

/// A structure that is asked for a value.
struct Asked<'n> {
    /// Who asks, and the type of the structure.
    from: usize,
    ty: usize,
    of: Names<'n>,
    /// Whether each structure on the way to it has what holds it for parent.
    inside_its_parent: bool,
    /// What holds the first field of `of`, the type of that, and the place
    /// of the field there.
    held: (Names<'n>, usize, usize),
}

/// The library with each such value written where it is asked for, when
/// there is one.
pub(super) fn written_out(source: Source) -> Option<Rewritten> {
    let mut left = MAX_PARTS;
    let write =
        |known: &Lowerer, ty, expr: &mut Expr| known.write_out(ty, expr, MAX_DEPTH, &mut left);
    let written = rewritten(source, asks_a_member, |_| false, write);
    written.filter(|_| left > 0)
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
fn take(left: &mut usize) -> Option<()> {
    *left = left.checked_sub(1)?;
    Some(())
}

impl<'a> Lowerer<'a> {
    /// Writes out the values that an expression of a type asks for, as far
    /// down as `depth`. Says whether there was one.
    fn write_out(&self, ty: usize, expr: &mut Expr, depth: usize, left: &mut usize) -> bool {
        let Some(depth) = depth.checked_sub(1) else {
            return false;
        };
        if take(left).is_none() {
            return false;
        }
        if let Some((mut value, true)) = self.value_asked(ty, expr, depth, left) {
            // It may ask the structure for another in turn.
            self.write_out(ty, &mut value, depth, left);
            *expr = value;
            return true;
        }
        let mut any = false;
        for part in expr.parts_mut() {
            any |= self.write_out(ty, part, depth, left);
        }
        any
    }

    /// The value that an expression asks a structure for, as whoever asks
    /// writes it, and whether a field it is made of comes after the
    /// structure.
    fn value_asked(
        &self,
        from: usize,
        expr: &Expr,
        depth: usize,
        left: &mut usize,
    ) -> Option<(Expr, bool)> {
        let Expr::Member(base, name) = expr else {
            return None;
        };
        let names = chain(base)?;
        let (holder, fields) = self.named_from(from, &names)?;
        let above = &names[..names.len() - fields.len()];
        let first = self.field_place(holder, fields.first()?)?;
        let (mut ty, mut inside_its_parent) = (holder, true);
        for field in fields {
            let attr = &self.nodes[ty].ty.seq[self.field_place(ty, field)?];
            if attr.cond.is_some() || attr.repeat.is_some() {
                return None;
            }
            inside_its_parent &= attr.parent.is_none();
            ty = self.type_of(ty, &attr.what)?;
        }
        let asked = Asked {
            from,
            ty,
            of: names.clone(),
            inside_its_parent,
            held: (self.by_root(from, above), holder, first),
        };
        self.value_of(&asked, name, depth, left)
    }

    /// The value of a computed instance of the structure.
    fn value_of(
        &self,
        asked: &Asked,
        name: &str,
        depth: usize,
        left: &mut usize,
    ) -> Option<(Expr, bool)> {
        let mut instances = self.nodes[asked.ty].ty.instances.iter();
        match &instances.find(|instance| instance.id == name)?.body {
            InstanceBody::Value {
                value, cond: None, ..
            } => self.as_asked(asked, value, depth, left),
            _ => None,
        }
    }

    /// An expression of the structure as whoever asks writes it, and whether
    /// it is made of a field that comes after the structure. Nothing for one
    /// that is not to be written out.
    fn as_asked(
        &self,
        asked: &Asked,
        expr: &Expr,
        depth: usize,
        left: &mut usize,
    ) -> Option<(Expr, bool)> {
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
            Expr::EnumLit { .. } => return Some((Expr::Int(self.known(asked.ty, expr)?), false)),
            Expr::Cast(_, written) => match self.cast(asked.ty, written) {
                Cast::Type(_) | Cast::NotFound => return None,
                _ => {}
            },
            _ => {}
        }
        let (mut written, mut comes_after) = (expr.clone(), false);
        for part in written.parts_mut() {
            let (value, after) = self.as_asked(asked, part, depth, left)?;
            *part = value;
            comes_after |= after;
        }
        Some((written, comes_after))
    }

    /// The same for names that lead to one value: a parameter, a field of a
    /// sequence, or a computed instance.
    fn leaf(
        &self,
        asked: &Asked,
        names: &[&str],
        depth: usize,
        left: &mut usize,
    ) -> Option<(Expr, bool)> {
        let (mut ty, rest) = self.named_from(asked.ty, names)?;
        let (above, (last, through)) = (&names[..names.len() - rest.len()], rest.split_last()?);
        let of = self.by_root(asked.from, &self.seen_from(asked, above)?);
        let owner = ty;
        for name in through {
            let attr = &self.nodes[ty].ty.seq[self.field_place(ty, name)?];
            if attr.repeat.is_some() {
                return None;
            }
            ty = self.type_of(ty, &attr.what)?;
        }
        let mut comes_after = false;
        if let Some(place) = self.field_place(ty, last) {
            if !holds_one_value(&self.nodes[ty].ty.seq[place]) {
                return None;
            }
        } else if let Some(param) = self.nodes[ty].ty.params.iter().find(|one| one.id == **last) {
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
            // One of its own alone: what it is made of is then known as
            // this structure names it.
            if !names[..names.len() - 1].is_empty() {
                return None;
            }
            comes_after = self.value_of(asked, last, depth, left)?.1;
        }
        let (held, holder, place) = &asked.held;
        if *held == of && *holder == owner {
            comes_after |= self.field_place(owner, rest[0])? > *place;
        }
        let of = of.into_iter().chain(rest.iter().copied());
        Some((members(&of.collect::<Vec<_>>()), comes_after))
    }

    /// What `_root` and `_parent`, one after the other, name from the
    /// structure, as whoever asks names it.
    fn seen_from<'n>(&self, asked: &Asked<'n>, above: &[&'n str]) -> Option<Names<'n>> {
        let mut of = asked.of.clone();
        let mut ty = asked.ty;
        for name in above {
            if *name == "_root" {
                // It is one structure for all those of a description.
                let top = self.top(ty);
                let of_one = self.of_one_description(asked.from, &of);
                if !of_one || self.top(asked.from) != top {
                    return None;
                }
                (of, ty) = (vec!["_root"], top);
                continue;
            }
            match of.last() {
                Some(&"_root" | &"_parent") | None => of.push("_parent"),
                Some(_) if !asked.inside_its_parent => return None,
                Some(_) => drop(of.pop()),
            }
            ty = self.above[ty]?;
        }
        Some(of)
    }

    /// Whether every structure that names go through is of the description
    /// of the first.
    fn of_one_description(&self, from: usize, names: &[&str]) -> bool {
        let top = self.top(from);
        (1..=names.len()).all(|many| {
            let Some((mut ty, fields)) = self.named_from(from, &names[..many]) else {
                return false;
            };
            for field in fields {
                let place = self.field_place(ty, field);
                let next = place.and_then(|at| self.type_of(ty, &self.nodes[ty].ty.seq[at].what));
                let Some(next) = next else {
                    return false;
                };
                ty = next;
            }
            self.top(ty) == top
        })
    }

    /// Names of `_root` and `_parent` alone, with `_root` for the first
    /// structure however it is named, where the first is one and no other.
    fn by_root<'n>(&self, from: usize, above: &[&'n str]) -> Names<'n> {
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

/// Whether what a field reads is one value, that nothing changes later.
fn holds_one_value(attr: &Attr) -> bool {
    let value = matches!(
        attr.what,
        What::Magic(_) | What::Bytes | What::Str { .. } | What::Number(_) | What::Bits { .. }
    );
    value && attr.repeat.is_none()
}
