//! Instances that the lowering adds to a type, to read something again or
//! from elsewhere, and where a field starts, which they are read by.
//!
//! No description can write their names, and they are in no data: what goes
//! through the fields of a run passes over them, and over what they hold. A
//! function may be handed one all the same. What it computes is then worked
//! out as for the field that it stands for, which its name says.

use crate::expr::Expr;
use crate::model::{Attr, Endian, Extent, InstanceBody, Number, Process, Size, What};
use crate::plan::Num;
use crate::plan::build::slot;

use super::Lowerer;
use super::paths::named_in;
use super::refusals::NOT_YET;
use super::scope::Scope;

/// What the names of these instances start with.
const ADDED: &str = " ";

/// The member of a field that says where it starts in the stream of the
/// structure that has it. No description can write it.
pub(super) const STARTS: &str = "where it starts in its stream";

/// The name of the instance of a type that reads again what these names lead
/// to from there.
pub(super) fn added(names: &Expr) -> String {
    format!("{ADDED}{names}")
}

/// The names that lead to what an instance of this name reads again. Nothing
/// for one that a description has.
pub(crate) fn stands_for(name: &str) -> Option<Vec<&str>> {
    Some(name.strip_prefix(ADDED)?.split('.').collect())
}

/// Whether a name is that of such an instance.
pub(crate) fn is_added(name: &str) -> bool {
    name.starts_with(ADDED)
}

/// Has an expression name what it does from a structure that `holder`
/// leads to. Nothing where it names something else than a member of that.
fn named_from(holder: &Expr, expr: &mut Expr) -> Option<()> {
    let mut left = vec![expr];
    while let Some(expr) = left.pop() {
        match expr {
            Expr::Name(name) if name == "_root" => {}
            Expr::Name(name) if name == "_parent" || !name.starts_with('_') => {
                *expr = named_in(Some(holder.clone()), name);
            }
            // Names of types and of enums are looked up from where they are
            // written.
            Expr::Name(_) | Expr::Cast(..) | Expr::EnumLit { .. } | Expr::SizeOf { .. } => {
                return None;
            }
            _ => left.extend(expr.parts_mut()),
        }
    }
    Some(())
}

impl Lowerer<'_> {
    /// Where a field or an instance starts, when that is what is asked of
    /// it: known once it is read, and nothing it is made of changes.
    pub(super) fn starts_of(&mut self, scope: &mut Scope, of: &str, name: &str) -> Option<Num> {
        if name != STARTS {
            return None;
        }
        let this = self.nodes[scope.ty].ty;
        let named = |attr: &Attr| attr.id.as_deref() == Some(of);
        let field = this.seq.iter().position(named);
        let field = field.or_else(|| self.instance_at(scope.ty, of))?;
        // One that is added there was asked for by a field, which reads it.
        if field < this.seq.len() && field >= scope.known() {
            let later = self.later(scope);
            return Some(later.unwrap_or_else(|| self.bad(scope, NOT_YET)));
        }
        self.changed |= self.placed.insert((scope.ty, field));
        let start = match scope.places.get(&field) {
            Some(start) => *start,
            None => return Some(Num::Const(0)),
        };
        Some(slot(start) - self.start(scope))
    }

    /// Whether a field starts with a whole byte, whatever reads its type.
    pub(super) fn is_at_a_byte(&self, ty: usize, field: usize) -> bool {
        let apart = self.readers_of(ty, false).is_empty();
        let entered = !(apart || self.starts_whole(ty));
        !(entered && self.has_bits() || self.begun_before(ty, field))
    }

    /// What a field of a type reads, as another type would write it that
    /// names the first by `holder`. Nothing for a field that is not read the
    /// same from there: one that is repeated, decoded or checked, or that
    /// says something of its stream, or that leaves unsaid what is not the
    /// same around both types.
    pub(super) fn written_from(
        &self,
        field: (usize, &Attr),
        by: usize,
        holder: &Expr,
    ) -> Option<Attr> {
        let (ty, attr) = field;
        let checked = attr.valid.is_some();
        if attr.repeat.is_some() || attr.is_decoded() || attr.parent.is_some() || checked {
            return None;
        }
        let mut read = Attr {
            id: None,
            ..attr.clone()
        };
        let mut exprs: Vec<&mut Expr> = read.cond.iter_mut().collect();
        if let Some(Extent::Sized {
            size: Size::Bytes(size),
            ..
        }) = &mut read.extent
        {
            exprs.push(size);
        }
        let same = match &mut read.what {
            What::User { path, args } => {
                let of = self.find_type(ty, path)?;
                exprs.extend(args);
                read.parent = Some(holder.clone());
                self.find_type(by, path) == Some(of) && !self.is_told_its_order(of)
            }
            What::Number(Number::Default { .. }) => {
                let order = |ty| match self.endian(ty) {
                    Some((_, Endian::Fixed(order))) => Some(*order),
                    _ => None,
                };
                order(ty).is_some() && order(ty) == order(by)
            }
            What::Str { encoding: None, .. } => self.encoding(ty) == self.encoding(by),
            What::Number(Number::Exact(_)) | What::Bytes | What::Opaque | What::Str { .. } => true,
            _ => false,
        };
        for expr in exprs {
            named_from(holder, expr)?;
        }
        same.then_some(read)
    }

    /// Whether the order of the bytes of a type is that of whoever reads it.
    fn is_told_its_order(&self, ty: usize) -> bool {
        matches!(self.endian(ty), Some((by, Endian::Switch(_))) if by != ty)
    }

    /// Whether a type calls a function: to decode bytes, or as one that
    /// nothing defines.
    pub(super) fn calls_a_function(&self, ty: usize) -> bool {
        let this = self.nodes[ty].ty;
        let placed = this.instances.iter().filter_map(|one| match &one.body {
            InstanceBody::Read { attr, .. } => Some(&**attr),
            InstanceBody::Value { .. } => None,
        });
        let calls = |attr: &Attr| matches!(attr.process, Some(Process::Custom { .. }));
        self.is_opaque(ty) || this.seq.iter().chain(placed).any(calls)
    }
}
