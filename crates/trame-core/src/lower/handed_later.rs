//! Structures that a function is handed, read after the one that hands
//! them.
//!
//! ```text
//! seq: [{id: k, type: kid}, {id: z, type: sub}]
//! types: {kid: {instances: {x: {pos: 0, size: 1, process: f(_root.z)}}}}
//! ```
//!
//! Kaitai reads `x` when something asks for it, once everything is read, and
//! has `z` by then. A plan reads `x` with the `kid` that has it. What this one
//! needs of `z` comes from a run ahead ([`super::later`]), which gives
//! numbers: what it recorded is dropped, and a function is handed a structure
//! by where it is recorded.
//!
//! Where `z` starts is a number ([`STARTS`]). So the type that hands `z` reads
//! it again, from there, by an instance that is in no data ([`added`]), and
//! hands that one. It is the same structure: it is read from the same bytes,
//! with the same arguments, and the same one holds it.
//!
//! That is for a field that reads one structure of one type, which its holder
//! reads once, from bytes of the file. It calls no function, which would be
//! called once more than it is by Kaitai; so it does not hold what hands it,
//! which would be read again in it without end. And it computes nothing from
//! what is around it, which is not read yet when it is handed. Any other stays
//! refused by name.
//!
//! This is tried where a description, or an instance that its data alone asks
//! for, is refused for such a structure.

use std::collections::{BTreeMap, HashSet};

use crate::expr::Expr;
use crate::model::{Attr, Instance, InstanceBody, Process, Type, What};

use super::added::{STARTS, added};
use super::paths::{chain, members, named_in};
use super::simpler::rewritten;
use super::{Lowerer, Rewritten, Source};

/// The library with each such structure read again by what hands it. Nothing
/// where there is none.
pub(super) fn read_again(source: Source) -> Option<Rewritten> {
    let mut known = Lowerer::new(source);
    known.who_asks();
    rewritten(source, |_| true, |_, ty, one| known.reads_again(ty, one))
}

/// What the function of a field is handed, each item of a list that is written
/// out, and each side of a condition.
fn handed(attr: &mut Attr) -> Vec<&mut Expr> {
    let mut left: Vec<&mut Expr> = match &mut attr.process {
        Some(Process::Custom { args, .. }) => args.iter_mut().collect(),
        _ => Vec::new(),
    };
    let mut found = Vec::new();
    while let Some(expr) = left.pop() {
        match expr {
            Expr::Array(items) => left.extend(items),
            Expr::Ternary(_, then, other) => left.extend([&mut **then, &mut **other]),
            _ => found.push(expr),
        }
    }
    found
}

impl Lowerer<'_> {
    /// Has a type read again what it hands, with the instances that do.
    /// Whether there is one.
    fn reads_again(&self, ty: usize, one: &mut Type) -> bool {
        let mut read = BTreeMap::new();
        let placed = one
            .instances
            .iter_mut()
            .filter_map(|one| match &mut one.body {
                InstanceBody::Read { attr, .. } => Some(&mut **attr),
                InstanceBody::Value { .. } => None,
            });
        for expr in one.seq.iter_mut().chain(placed).flat_map(handed) {
            let Some(body) = self.as_read_again(ty, expr) else {
                continue;
            };
            let id = added(expr);
            *expr = Expr::Name(id.clone());
            read.insert(id, body);
        }
        let any = !read.is_empty();
        let read = read.into_iter().map(|(id, body)| Instance { id, body });
        one.instances.extend(read);
        any
    }

    /// What reads again the structure that an expression of a type names.
    fn as_read_again(&self, ty: usize, expr: &Expr) -> Option<InstanceBody> {
        let names = chain(expr)?;
        let (id, above) = names.split_last()?;
        if above.is_empty() {
            return None;
        }
        let (holder, _) = (self.named_from(ty, above)).filter(|(_, rest)| rest.is_empty())?;
        let above = members(above);
        let seq = &self.nodes[holder].ty.seq;
        let place = seq.iter().position(|attr| attr.id.as_deref() == Some(id))?;
        let attr = &seq[place];
        if !matches!(attr.what, What::User { .. }) {
            return None;
        }
        let asks = self.known_asks()?;
        let sized = attr.extent.is_some();
        let inside = asks.below(holder, false, |other| other == place);
        if !self.is_at_a_byte(holder, place)
            || inside.iter().any(|of| self.calls_a_function(*of))
            || !inside
                .iter()
                .all(|of| self.computes_within(*of, &inside, sized))
        {
            return None;
        }
        let read = self.written_from((holder, attr), ty, &above)?;
        Some(InstanceBody::Read {
            pos: Some(named_in(Some(expr.clone()), STARTS)),
            io: Some(named_in(Some(above), "_io")),
            attr: Box::new(read),
        })
    }

    /// Whether what a type computes is of structures of these types alone.
    /// With `sized`, they are in a stream that ends when they are read: its
    /// size is then known.
    fn computes_within(&self, ty: usize, inside: &HashSet<usize>, sized: bool) -> bool {
        let given = |name: &str| {
            let mut params = inside.iter().flat_map(|of| &self.nodes[*of].ty.params);
            params.any(|param| param.id == name)
        };
        let mut left: Vec<&Expr> = Vec::new();
        for one in &self.nodes[ty].ty.instances {
            if let InstanceBody::Value { value, cond, .. } = &one.body {
                left.extend(cond.iter().chain([value]));
            }
        }
        // The structures around it that are read with it too.
        let read_too = |names: &[&str]| {
            names.iter().all(|name| *name == "_parent")
                && (self.named_from(ty, names)).is_some_and(|(of, _)| inside.contains(&of))
        };
        while let Some(expr) = left.pop() {
            let within = match expr {
                Expr::Member(io, name) if name == "size" && sized => match &**io {
                    Expr::Name(io) if io == "_io" => continue,
                    Expr::Member(of, io) if io == "_io" => {
                        left.push(of);
                        continue;
                    }
                    _ => true,
                },
                Expr::Name(name) | Expr::Member(_, name) => match name.as_str() {
                    "_root" | "_io" => false,
                    "_parent" => chain(expr).is_some_and(|names| read_too(&names)),
                    name => !given(name),
                },
                _ => true,
            };
            if !within {
                return false;
            }
            left.extend(expr.parts());
        }
        true
    }
}
