//! Streams: the one that `io` names for an instance, and the stream of a
//! type where one of its instances is read in another.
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
//! - a computed instance, which stands for its value;
//! - a parameter that is a stream: whoever hands it says where it starts
//!   and how many bytes it has (`params`).
//!
//! Anything else is refused by name: it is no stream at all. What `io`
//! names is looked for when the start of the stream is asked, and what
//! cannot be found is refused there, as in any expression.
//!
//! The stream of a structure whose bytes are decoded (`process`) is named
//! as any other, from outside it as from inside. Where it starts is an
//! address, and no two bytes of a run have the same one, whatever stream
//! they are in: the two numbers say the stream by themselves, and a plan
//! reads in any stream of the run (`Op::At`). An element that is read
//! again to find where its stream starts (`parts[i]._io`) is decoded again:
//! what is read there is read in that copy.
//!
//! Inside an instance that is read in another stream, `_io` is still the
//! stream of the structure that has the instance, not the one `io` names:
//! Kaitai's test suite says so (`instance_io_user_earlier`, where a size
//! written `_io.pos != 0x0e ? 4 : 0` is 0 for the one structure whose own
//! stream stands at 14). A plan is in the other stream by then, so what is
//! asked of the stream of the type is worked out before it goes there, and
//! kept. Its position is where it stands when the instance is read: before
//! the field that first names the instance, or after the sequence.
//!
//! The suite says it of a size. It is taken here for every key that is
//! worked out in the other stream: the arguments of a type, the number of
//! times, a terminator. An element of an instance that is read again, to
//! find a value an expression names, is read in the other stream with
//! nothing kept: what it asks of the stream of its type is refused.

use crate::expr::Expr;
use crate::model::{InstanceBody, ValueType};
use crate::plan::Num;
use crate::plan::build::{set, slot};

use super::Lowerer;
use super::numbers::reads_here;
use super::paths::START;
use super::scope::Scope;
use super::sides::computed;

pub(super) const NOT_A_STREAM: &str = "instance/io that is not the stream of a structure";

pub(super) const ELSEWHERE: &str = "expr/_io in what is read in another stream";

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
    pub(super) fn is_stream(&self, ty: usize, io: &Expr) -> Result<(), &'static str> {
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
            Expr::Name(name) if handed(name) || stands(name) => Ok(()),
            _ => Err(NOT_A_STREAM),
        }
    }

    /// Whether an expression is a stream, as what a function is handed: what
    /// a computed instance stands for is looked at. Of the two sides of a
    /// condition both are, and what is not found is none.
    pub(super) fn is_one_stream(&self, ty: usize, expr: &Expr) -> bool {
        // Each instance is looked at once. One that stands for itself is
        // refused where it is worked out.
        let described = self.nodes[ty].ty;
        let (mut left, mut seen) = (vec![expr], Vec::new());
        while let Some(expr) = left.pop() {
            match expr {
                Expr::Ternary(_, one, other) => left.extend([&**one, other]),
                Expr::Member(_, name) if name == "_io" => {}
                Expr::Name(name) if name == "_io" => {}
                Expr::Name(name) => {
                    if let Some(param) = described.params.iter().find(|one| one.id == *name) {
                        if param.ty != Some(ValueType::Io) {
                            return false;
                        }
                        continue;
                    }
                    match computed(described, name) {
                        Some(_) if seen.contains(&name) => continue,
                        Some((value, _)) => left.push(value),
                        None => return false,
                    }
                    seen.push(name);
                }
                _ => return false,
            }
        }
        true
    }

    /// A member of the stream of the type, asked where another stream is
    /// being read: worked out where the type stands, before the plan goes
    /// to the other stream, and kept when it depends on that place.
    /// Nothing where the stream being read is that of the type.
    pub(super) fn elsewhere(
        &mut self,
        scope: &mut Scope,
        whole: &Expr,
        base: &Expr,
        name: &str,
    ) -> Option<Num> {
        // An element that is read again is read where it is, in the stream
        // of its array: in that of its type, what is asked of it is worked
        // out there. In another, nothing says where its own one stood, and
        // how long it is was worked out before.
        if let Some(again) = &scope.again {
            let whole = again.whole.clone().filter(|_| name == "size");
            let lost = self.again_elsewhere(scope);
            return lost.then(|| whole.unwrap_or_else(|| self.bad(scope, ELSEWHERE)));
        }
        scope.stream.as_ref()?;
        let stream = scope.stream.take();
        // It is worked out before the plan goes to the other stream.
        let ahead = scope.ahead;
        scope.ahead |= scope.is_over();
        let value = self.member(scope, whole, base, name);
        (scope.stream, scope.ahead) = (stream, ahead);
        if !reads_here(&value) {
            return Some(value);
        }
        let kept = scope.borrow_for_long();
        scope.first([set(kept, value)]);
        Some(slot(kept))
    }

    /// Whether what is being written is an element read again of an array
    /// that is an instance read in another stream.
    fn again_elsewhere(&self, scope: &Scope) -> bool {
        let Some(again) = scope.again.as_ref() else {
            return false;
        };
        let ty = self.nodes[again.owner].ty;
        let instance = again.field.checked_sub(ty.seq.len());
        let io = instance.and_then(|index| match &ty.instances[index].body {
            InstanceBody::Read { io, .. } => io.as_ref(),
            InstanceBody::Value { .. } => None,
        });
        self.other_stream(again.owner, io).is_some()
    }
}
