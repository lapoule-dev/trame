//! Which instances of its type a value asks for, and from where.
//!
//! Kaitai works a value out from the first name to the last, and each
//! instance the first time it is named: for its place where the stream
//! stands, and for what it is read with from its own bytes, where the stream
//! has gone by then. What says where the stream stands is another number
//! there. A structure that is read in an instance may name the others of the
//! type too, through the structures above it.

use std::collections::{BTreeMap, BTreeSet};

use crate::expr::{BinOp, Expr};
use crate::model::{Extent, InstanceBody, Size, Valid};

use super::Lowerer;
use super::paths::{anchor, chain};
use super::wandering::{is_where, written_with};

/// How a value asks for an instance of its type.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Reached {
    /// Whether the stream is still where it is for the value: it is not
    /// for what another instance is read with, nor for a structure that is
    /// read there.
    pub(super) here: bool,
    /// Whether it does whatever the file says.
    pub(super) sure: bool,
}

impl Reached {
    pub(super) const SURELY: Reached = Reached {
        here: true,
        sure: true,
    };

    fn and(self, here: bool, sure: bool) -> Reached {
        Reached {
            here: self.here && here,
            sure: self.sure && sure,
        }
    }
}

/// What a value says of a structure above, by the names that lead to it: where
/// its stream stands, or an instance of it that may.
type Above = BTreeSet<(Vec<String>, Option<String>)>;

fn owned(names: &[&str]) -> Vec<String> {
    names.iter().map(|name| name.to_string()).collect()
}

/// Whether names lead to a structure above, and to nothing in it.
fn all_above(names: &[&str]) -> bool {
    let mut names = names.iter();
    names.all(|name| matches!(*name, "_parent" | "_root"))
}

/// What working a value out goes through.
enum Step<'e> {
    Value(&'e Expr),
    /// What is read in an instance, once its place is known.
    Inside(usize),
}

impl Lowerer<'_> {
    /// The instances of its type that working a value out asks for, in turn,
    /// each with how, and the streams of structures above that these and the
    /// value say the place of. `inside` are those that read structures which
    /// may ask for this one of the type. Counts what it goes through.
    pub(super) fn reached_by(
        &self,
        ty: usize,
        value: &Expr,
        (wanted, inside): (usize, &BTreeSet<usize>),
        steps: &mut usize,
    ) -> (BTreeMap<usize, Reached>, Above) {
        let this = self.nodes[ty].ty;
        let (mut found, mut above) = (BTreeMap::new(), BTreeSet::new());
        // What is worked out next comes last.
        let mut left = vec![(Step::Value(value), Reached::SURELY)];
        while let Some((step, how)) = left.pop() {
            *steps += 1;
            let expr = match step {
                Step::Value(expr) => expr,
                Step::Inside(index) => {
                    if inside.contains(&index) {
                        found.entry(wanted).or_insert(how.and(false, false));
                    }
                    continue;
                }
            };
            match expr {
                Expr::Member(of, name) if is_where(of, name) => match chain(of).as_deref() {
                    Some([names @ .., _]) if all_above(names) => {
                        let named = Some(owned(names)).filter(|names| !names.is_empty());
                        above.extend(named.map(|names| (names, None)));
                    }
                    // The structure that has the stream is asked for.
                    _ => left.push((Step::Value(of), how)),
                },
                Expr::Name(_) | Expr::Member(..)
                    if let Some((name, same)) = self.own_name(ty, expr)
                        && let Some(index) = self.instance_named(ty, name) =>
                {
                    let how = how.and(true, same);
                    // One that may be asked for before is looked at again.
                    match found.get(&index) {
                        Some(known) if known.here && !known.sure && !(how.here && !how.sure) => {}
                        Some(_) => continue,
                        None => {}
                    }
                    found.insert(index, how);
                    let one = &this.instances[index];
                    let (cond, first) = match &one.body {
                        InstanceBody::Value { value, cond, .. } => (cond, vec![value]),
                        InstanceBody::Read { pos, io, attr } => {
                            let size = match &attr.extent {
                                Some(Extent::Sized { size, .. }) => match size {
                                    Size::Bytes(size) => Some(size),
                                    Size::ToEnd => None,
                                },
                                _ => None,
                            };
                            // Whoever asks for it whatever the file says
                            // has none where it is not checked.
                            let once = attr.valid.iter().filter(|_| attr.repeat.is_none());
                            let checks = once.flat_map(|valid| {
                                let Valid {
                                    eq, min, max, expr, ..
                                } = valid;
                                [eq, min, max, expr].into_iter().flatten()
                            });
                            let first = pos.iter().chain(io).chain(size).chain(checks);
                            (&attr.cond, first.collect())
                        }
                    };
                    let mut parts = written_with(one);
                    let is = |cond: &&Expr, part: &Expr| std::ptr::eq(*cond, part);
                    parts.sort_by_key(|(part, _)| !cond.iter().any(|cond| is(&cond, part)));
                    left.push((Step::Inside(index), how));
                    left.extend(parts.into_iter().rev().map(|(part, there)| {
                        let sure = match cond {
                            Some(cond) => is(&cond, part),
                            None => first.iter().any(|one| is(one, part)),
                        };
                        (Step::Value(part), how.and(there, sure))
                    }));
                }
                // One of a structure above may say it too.
                Expr::Member(of, name)
                    if self.wandering.names.contains(name)
                        && let Some(names) = chain(of).filter(|names| all_above(names)) =>
                {
                    above.insert((owned(&names), Some(name.clone())));
                }
                Expr::Binary(BinOp::And | BinOp::Or, one, other) => {
                    let less = how.and(true, false);
                    left.extend([(Step::Value(other), less), (Step::Value(one), how)]);
                }
                Expr::Ternary(cond, one, other) => {
                    let less = how.and(true, false);
                    left.extend([one, other].map(|one| (Step::Value(one), less)));
                    left.push((Step::Value(cond), how));
                }
                _ => {
                    let parts = expr.parts().into_iter().rev();
                    left.extend(parts.map(|part| (Step::Value(part), how)));
                }
            }
        }
        (found, above)
    }

    /// How an instance of a type asks for this one of it, when it does:
    /// `inside` is as for [`Lowerer::reached_by`].
    pub(super) fn reaches(
        &self,
        ty: usize,
        from: usize,
        (wanted, inside): (usize, &BTreeSet<usize>),
        steps: &mut usize,
    ) -> Option<Reached> {
        let name = Expr::Name(self.nodes[ty].ty.instances[from].id.clone());
        let (found, _) = self.reached_by(ty, &name, (wanted, inside), steps);
        found.get(&wanted).copied()
    }

    /// The name of a value of the type itself, that it writes plainly or by
    /// a way through the structures above it (`_root.a.x` in `a`), and
    /// whether that is one of the same structure for sure.
    fn own_name<'e>(&self, ty: usize, value: &'e Expr) -> Option<(&'e str, bool)> {
        let (of, name) = match value {
            Expr::Name(name) => return Some((name, true)),
            Expr::Member(of, name) => (of, name),
            _ => return None,
        };
        let from_above = matches!(anchor(of), "_parent" | "_root");
        match self.led_to(ty, of) {
            _ if !from_above => None,
            Some(led) if led != ty => None,
            led => Some((name, led.is_some() && self.is_read_once(ty))),
        }
    }

    /// The type of the structure that names lead to by the structures above
    /// a type: nothing when that is not known.
    fn led_to(&self, ty: usize, named: &Expr) -> Option<usize> {
        match named {
            Expr::Name(name) if name == "_parent" => self.above[ty],
            Expr::Name(name) if name == "_root" => Some(self.top(ty)),
            Expr::Member(of, name) if name == "_parent" => self.above[self.led_to(ty, of)?],
            Expr::Member(of, name) => {
                self.struct_named(self.led_to(ty, of)?, &Expr::Name(name.clone()))
            }
            _ => None,
        }
    }

    /// The same for the names alone.
    pub(super) fn structure_above(&self, ty: usize, names: &[String]) -> Option<usize> {
        names.iter().try_fold(ty, |ty, name| match name.as_str() {
            "_root" => Some(self.top(ty)),
            _ => self.above[ty],
        })
    }

    /// The type of the structure that an expression of a type names, inside
    /// it or around it.
    pub(super) fn structure_at(&self, ty: usize, named: &Expr) -> Option<usize> {
        let inside = self.struct_named(ty, named);
        inside.or_else(|| self.led_to(ty, named))
    }

    /// Whether there is one structure of a type at most: one field reads it,
    /// once, and the same is so of each type that is around it.
    pub(super) fn is_read_once(&self, ty: usize) -> bool {
        let (mut ty, mut seen) = (ty, BTreeSet::new());
        while seen.insert(ty) {
            match self.readers_of(ty, true).as_slice() {
                [] => return true,
                [(reader, field)] if self.attr_at(*reader, *field).repeat.is_none() => ty = *reader,
                _ => return false,
            }
        }
        false
    }
}
