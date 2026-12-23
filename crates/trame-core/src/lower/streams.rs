//! Streams: the one that `io` names for an instance.
//!
//! Kaitai's guide says that a stream is had by asking a structure for its
//! `_io`, and that `io` chooses the stream an instance is read in
//! (sections 5.4 and 5.5). A plan has no stream as a value: one is where
//! its bytes start and how many they are, two numbers, so `io` is taken
//! apart where it is written. It may be:
//!
//! - the stream of a structure, however the structure is named:
//!   `_root._io`, `header._io`, `parts[0]._io`;
//! - one of two streams, by a condition (`big ? _root._io : _io`), each
//!   of them written in any of these ways: its start and its size are those
//!   of the one the condition takes;
//! - a computed instance, which stands for its value.
//!
//! Anything else is refused by name: a parameter that is a stream, which
//! nothing hands yet, or what is no stream at all. What `io` names is
//! looked for when the start of the stream is asked, and what cannot be
//! found is refused there, as in any expression: a structure whose bytes
//! are decoded has no place in the file, and is not read from outside.

use crate::expr::Expr;
use crate::model::{InstanceBody, ValueType};
use crate::plan::Num;

use super::Lowerer;
use super::paths::START;
use super::scope::Scope;

pub(super) const NOT_A_STREAM: &str = "instance/io that is not the stream of a structure";

pub(super) const HANDED_STREAM: &str = "instance/io that is a parameter";

impl Lowerer<'_> {
    /// Where the stream that `io` names starts, as an address of the
    /// input, and how many bytes it has. Nothing, and a refusal, for what
    /// is not written as a stream.
    pub(super) fn named_stream(&mut self, scope: &mut Scope, io: &Expr) -> Option<(Num, Num)> {
        if let Err(construct) = self.is_stream(scope.ty, io) {
            self.refuse(scope, construct);
            return None;
        }
        let of = |member: &str| Expr::Member(Box::new(io.clone()), member.into());
        let start = self.num(scope, &of(START));
        let size = self.num(scope, &of("size"));
        Some((start, size))
    }

    /// Whether an expression is written as a stream, or why not. What it
    /// names is looked for when its start is asked: a structure that is not
    /// found, or that has no stream, is refused there.
    fn is_stream(&self, ty: usize, io: &Expr) -> Result<(), &'static str> {
        let described = self.nodes[ty].ty;
        let handed = |name: &str| {
            let mut params = described.params.iter();
            params.any(|param| param.id == name && param.ty == Some(ValueType::Io))
        };
        // A computed instance stands for what its value is.
        let stands = |name: &str| {
            let mut instances = described.instances.iter();
            instances.any(|one| one.id == name && matches!(one.body, InstanceBody::Value { .. }))
        };
        match io {
            Expr::Ternary(_, one, other) => {
                self.is_stream(ty, one)?;
                self.is_stream(ty, other)
            }
            Expr::Member(_, name) | Expr::Name(name) if name == "_io" => Ok(()),
            Expr::Name(name) if handed(name) => Err(HANDED_STREAM),
            Expr::Name(name) if stands(name) => Ok(()),
            _ => Err(NOT_A_STREAM),
        }
    }
}

/// A member of one of two things, by a condition, as that member of each:
/// `(big ? a : b).size` is `big ? a.size : b.size`. Nothing for any other
/// expression.
pub(super) fn spread(expr: &Expr) -> Option<Expr> {
    let Expr::Member(base, name) = expr else {
        return None;
    };
    let member = |of: &Expr| Box::new(Expr::Member(Box::new(of.clone()), name.clone()));
    let either = match &**base {
        Expr::Ternary(..) => (**base).clone(),
        Expr::Member(..) => spread(base)?,
        _ => return None,
    };
    let Expr::Ternary(cond, one, other) = either else {
        return None;
    };
    Some(Expr::Ternary(cond, member(&one), member(&other)))
}
