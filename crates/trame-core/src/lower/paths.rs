//! Expressions taken as names: chains of members, the members that no
//! description can write, and an expression of a type as another type writes
//! it.

use crate::expr::{BinOp, Expr};

use super::Lowerer;
use super::casts::{Cast, seen_as};
use super::names::Found;
use super::scope::Scope;
use super::sizes::bytes_for;

/// The member of `_io` that stands for where a stream starts. No
/// description can write it.
pub(super) const START: &str = "start of the stream";

/// The member of `_io` that stands for one more than that: 0, which it never
/// is, for the stream of a structure that was not read. No description can
/// write it.
pub(super) const PAST_START: &str = "one past the start of the stream";

/// The member of bytes or of a string that says which constant they are.
/// No description can write it.
pub(super) const WHICH: &str = "which constant it is";

/// The member of an array that says where its first element starts, as a
/// position in the input. No description can write it.
pub(super) const PLACE: &str = "where it starts";

/// The member of `_io` that says where a stream ends, as a position in the
/// input. No description can write it.
pub(super) const END: &str = "end of the stream";

/// The member of a value that says whether every element it needs is in its
/// array: 1, or 0. No description can write it.
pub(super) const THERE: &str = "whether it is there";

impl Lowerer<'_> {
    /// An expression of a type as another type writes it, which names the
    /// structure of the first `of`. Nothing for what cannot be written.
    pub(super) fn rebased(
        &self,
        scope: &Scope,
        owner: usize,
        of: &Expr,
        expr: &Expr,
    ) -> Option<Expr> {
        let again = |expr: &Expr| self.rebased(scope, owner, of, expr);
        let boxed = |expr: &Expr| again(expr).map(Box::new);
        let bytes = |bits: Option<u64>| Some(Expr::Int(i128::from(bytes_for(bits?))));
        Some(match expr {
            Expr::Int(_) | Expr::Bool(_) | Expr::Float(_) | Expr::Str(_) => expr.clone(),
            // Enums, types and sizes are those the first type knows.
            Expr::EnumLit { .. } => Expr::Int(self.known(owner, expr)?),
            Expr::SizeOf { ty, bits: false } => bytes(self.bits_of_name(owner, ty))?,
            Expr::SizeOf { ty, bits: true } => Expr::Int(i128::from(self.bits_of_name(owner, ty)?)),
            Expr::Member(base, name) if name == "_sizeof" => {
                bytes(self.bits_of(owner, None, base))?
            }
            Expr::Name(name) => match name.as_str() {
                "_index" => expr.clone(),
                "_root" if self.one_root(scope, of) => expr.clone(),
                "_sizeof" => bytes(self.bits_of_type(owner))?,
                // The round of what is read again is not that of `of`.
                _ if mentions(of, "_index") => return None,
                _ => named_in(Some(of.clone()), name),
            },
            // What is left of the stream is the same wherever it is said:
            // an element is read again up to the end of its own stream.
            Expr::Member(..) if of_stream(expr, "eof") => expr.clone(),
            Expr::Binary(BinOp::Sub, a, b) if of_stream(a, "size") && of_stream(b, "pos") => {
                expr.clone()
            }
            Expr::Member(base, name) => Expr::Member(boxed(base)?, name.clone()),
            Expr::Index(base, index) => Expr::Index(boxed(base)?, boxed(index)?),
            Expr::Unary(op, inner) => Expr::Unary(*op, boxed(inner)?),
            Expr::Binary(op, a, b) => Expr::Binary(*op, boxed(a)?, boxed(b)?),
            Expr::Ternary(cond, a, b) => Expr::Ternary(boxed(cond)?, boxed(a)?, boxed(b)?),
            Expr::Array(items) => Expr::Array(items.iter().map(again).collect::<Option<_>>()?),
            Expr::Cast(base, written) => match self.cast(owner, written) {
                Cast::Type(ty) => Expr::Member(boxed(base)?, seen_as(ty)),
                Cast::NotFound => return None,
                _ => Expr::Cast(boxed(base)?, written.clone()),
            },
            Expr::Call(base, name, args) => {
                let args = args.iter().map(again).collect::<Option<_>>()?;
                Expr::Call(boxed(base)?, name.clone(), args)
            }
            Expr::Interp(parts) => Expr::Interp(parts.iter().map(again).collect::<Option<_>>()?),
        })
    }
}

impl Lowerer<'_> {
    /// Whether the first structure above the one that `of` names is the one
    /// above whoever names it: every structure on the way is of the
    /// description that names it. A value of it has then one name, however
    /// far around the value is asked from.
    fn one_root(&self, scope: &Scope, of: &Expr) -> bool {
        let mut at = of;
        loop {
            let ty = match self.find(scope, at) {
                Some(Found::Structure(ty, _) | Found::Choice(ty, ..)) => ty,
                Some(Found::Array(array)) => array.owner,
                None => return false,
            };
            if self.top(ty) != self.top(scope.ty) {
                return false;
            }
            match at {
                Expr::Name(_) => return true,
                Expr::Member(base, _) | Expr::Index(base, _) | Expr::Cast(base, _) => at = base,
                _ => return false,
            }
        }
    }
}

/// A chain of members as its names, the first one first: `a.b.c`. Nothing
/// for anything else.
pub(super) fn chain(expr: &Expr) -> Option<Vec<&str>> {
    let (mut names, mut expr) = (Vec::new(), expr);
    loop {
        match expr {
            Expr::Member(base, name) => {
                names.push(name.as_str());
                expr = base;
            }
            Expr::Name(name) => {
                names.push(name);
                names.reverse();
                return Some(names);
            }
            _ => return None,
        }
    }
}

/// The name a chain of members starts from. A method is one of them when
/// its arguments are written out: whoever has the value can then be asked
/// for it.
pub(super) fn anchor(expr: &Expr) -> &str {
    match expr {
        Expr::Member(base, _) | Expr::Index(base, _) => anchor(base),
        Expr::Call(base, _, args) if args.iter().all(written) => anchor(base),
        Expr::Name(name) => name,
        _ => "",
    }
}

/// A value of the structure above, as that structure writes it: `_parent.x`
/// is its `x`.
pub(super) fn strip(expr: &Expr) -> Expr {
    match expr {
        Expr::Member(base, name) if matches!(**base, Expr::Name(_)) => Expr::Name(name.clone()),
        Expr::Member(base, name) => Expr::Member(Box::new(strip(base)), name.clone()),
        // The place is a constant, or one that whoever hands the element
        // has written.
        Expr::Index(base, index) => Expr::Index(Box::new(strip(base)), index.clone()),
        Expr::Call(base, name, args) => {
            Expr::Call(Box::new(strip(base)), name.clone(), args.clone())
        }
        other => other.clone(),
    }
}

/// Whether an argument is written out: it is the same wherever it is said.
pub(super) fn written(arg: &Expr) -> bool {
    matches!(arg, Expr::Int(_) | Expr::Str(_))
}

/// Whether an expression is this member of the stream being read.
pub(super) fn of_stream(expr: &Expr, member: &str) -> bool {
    matches!(expr, Expr::Member(base, name)
        if name == member && matches!(&**base, Expr::Name(io) if io == "_io"))
}

/// The first name, then each as a member of what comes before.
pub(super) fn members(names: &[&str]) -> Expr {
    let member = |base, name: &&str| Expr::Member(Box::new(base), name.to_string());
    let first = Expr::Name(names[0].to_string());
    names[1..].iter().fold(first, member)
}

/// Whether names ask a structure for something of its stream other than
/// what stays true once the structure is read.
pub(super) fn past_its_stream(names: &[&str]) -> bool {
    let stream = names.iter().position(|name| *name == "_io");
    stream.is_some_and(|at| !matches!(names[at + 1..], ["size" | START | PAST_START | END]))
}

/// Whether every element a value needs is there, as a value itself.
pub(super) fn there(value: Expr) -> Expr {
    Expr::Member(Box::new(value), THERE.into())
}

/// This member of a structure, or this name in the one being written.
pub(super) fn named_in(of: Option<Expr>, name: &str) -> Expr {
    match of {
        Some(of) => Expr::Member(Box::new(of), name.into()),
        None => Expr::Name(name.into()),
    }
}

/// Whether an array is named by names and constants alone: the structure
/// that has it can then name its elements by itself.
pub(super) fn handed_whole(expr: &Expr) -> bool {
    match expr {
        Expr::Name(_) => true,
        Expr::Member(base, _) => handed_whole(base),
        Expr::Index(base, index) => matches!(**index, Expr::Int(_)) && handed_whole(base),
        _ => false,
    }
}

/// This member of the stream of a structure.
pub(super) fn of_io(of: Option<Expr>, name: &str) -> Expr {
    named_in(Some(named_in(of, "_io")), name)
}

/// Whether an expression has this name in it.
pub(super) fn mentions(expr: &Expr, sought: &str) -> bool {
    let any = |items: &[Expr]| items.iter().any(|item| mentions(item, sought));
    match expr {
        Expr::Name(name) => name == sought,
        Expr::Member(base, _) | Expr::Cast(base, _) | Expr::Unary(_, base) => {
            mentions(base, sought)
        }
        Expr::Index(a, b) | Expr::Binary(_, a, b) => mentions(a, sought) || mentions(b, sought),
        Expr::Ternary(a, b, c) => [a, b, c].iter().any(|item| mentions(item, sought)),
        Expr::Call(base, _, args) => mentions(base, sought) || any(args),
        Expr::Array(items) => any(items),
        _ => false,
    }
}
