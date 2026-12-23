//! A key of `process: xor(...)` that is bytes made here, or one of two:
//! `xor([n, 3])`, `xor(n == 2 ? salt : [1, 2])`.
//!
//! What decodes with a key that is bytes of the run asks where they stand
//! and how many they are ([`Decoder::XorAt`]). Bytes that the description
//! makes of numbers stand nowhere: a plan makes a stream of them first
//! ([`Op::Make`](crate::plan::Op::Make)), before the bytes of the field
//! are decoded, and again for each element of a field that is repeated.
//!
//! A list is bytes for Kaitai when what its items are says that each fits
//! one, and its compiler takes no other for a key. What is taken here is
//! that a list of larger numbers is a key when each is a byte in the file:
//! where one is not, there is no match. One that is written and is no byte
//! is refused, and so is anything in a list but whole numbers.
//!
//! Of a key that a condition chooses, the side that is taken says where it
//! stands. The other is not made, and nothing is asked of it. Either may be
//! such a list, bytes that a field reads, here or in a structure that is
//! named, or another choice.
//!
//! As any key, it is worked out past the bytes of the field when it depends
//! on where the stream is. A side that is bytes that were not read is no
//! match, and so is one of no byte, where it is the one that is taken.

use crate::expr::Expr;
use crate::plan::build::{ahead, make, num, slot};
use crate::plan::{Decoder, MAX_PIECES, Num, Op, Piece};

use super::Lowerer;
use super::cases::once;
use super::compared::{BEGIN, BYTES};
use super::constants::Fixed;
use super::floats::Nature;
use super::instances::moved;
use super::once::either;
use super::scope::Scope;
use super::strings::ALIASES;

impl Lowerer<'_> {
    /// The decoder of a key that is made here, or chosen between two.
    /// Nothing for any other key, and for a list that is not bytes; nothing
    /// inside for one that is refused. `passes` is what passes over the
    /// bytes of the field where they stand.
    pub(super) fn made_key(
        &mut self,
        scope: &mut Scope,
        key: &Expr,
        passes: &Op,
        before: &mut Vec<Op>,
    ) -> Option<Option<Decoder>> {
        if Fixed::of(key).is_some() || !self.is_made(scope, key, ALIASES) {
            return None;
        }
        // What was put before the field for something else stays there.
        scope.flush(before);
        let (pos, len) = match self.key_at(scope, key, ALIASES) {
            Ok(place) => place,
            Err(construct) => {
                self.refuse(scope, format!("process/{construct}"));
                return Some(None);
            }
        };
        let mut ops = std::mem::take(&mut scope.before);
        // Kaitai works it out once it has read the bytes of the field.
        if ops.iter().any(moved) {
            ops.insert(0, passes.clone());
            ops = vec![ahead(Op::Seq(ops))];
        }
        before.extend(ops);
        Some(Some(Decoder::XorAt { pos, len }))
    }

    /// Whether a key is a list that is bytes, or a choice one side of which
    /// is bytes or a string.
    fn is_made(&mut self, scope: &Scope, key: &Expr, left: usize) -> bool {
        let Some((_, sides)) = self.choice(scope, key) else {
            return self.key_items(scope, key).is_some();
        };
        let Some(left) = left.checked_sub(1) else {
            return true;
        };
        let bytes = |side| self.text_held(scope, side).is_some() || self.is_made(scope, side, left);
        sides.iter().any(bytes)
    }

    /// The items of a list whose items are whole numbers, but for one that
    /// is written and is no byte, and for one of no item that is not said
    /// to be bytes.
    fn key_items(&mut self, scope: &Scope, key: &Expr) -> Option<Vec<Expr>> {
        if let Some(items) = self.list_of_bytes(scope, key) {
            return Some(items);
        }
        let items = self.listed(scope, key)?;
        let mut may_be = |item: &Expr| match self.known(scope.ty, item) {
            Some(known) => (0..=255).contains(&known),
            None => {
                self.text_held(scope, item).is_none()
                    && self.listed(scope, item).is_none()
                    && matches!(
                        self.nature_here(scope, item),
                        Nature::Integer(_) | Nature::Plain
                    )
            }
        };
        (!items.is_empty() && items.iter().all(&mut may_be)).then_some(items)
    }

    /// Where the bytes of a key start and how many they are, or why they
    /// are not known: through `left` choices at most.
    fn key_at(
        &mut self,
        scope: &mut Scope,
        key: &Expr,
        left: usize,
    ) -> Result<(Num, Num), &'static str> {
        if let Some((cond, [then, other])) = self.choice(scope, key) {
            let left = left
                .checked_sub(1)
                .ok_or("key chosen through too many choices")?;
            let cond = self.num(scope, &cond);
            let cond = once(scope, cond);
            let refused = cond.clone().is(0);
            let then = self.only_when(scope, &cond, |own, scope| own.key_at(scope, &then, left))?;
            let other = self.only_when(scope, &refused, |own, scope| {
                own.key_at(scope, &other, left)
            })?;
            return Ok((
                either(cond.clone(), then.0, other.0),
                either(cond, then.1, other.1),
            ));
        }
        if let Some(items) = self.key_items(scope, key) {
            let items: Vec<Num> = items.iter().map(|item| self.num(scope, item)).collect();
            return made_of(scope, items);
        }
        match self.text_held(scope, key) {
            Some("bytes") => {}
            Some(_) => return Err("key that is a string"),
            None => return Err("key that is bytes or something else"),
        }
        if let Some(fixed) = self.bytes_written(scope, key) {
            return made_of(
                scope,
                fixed.into_iter().map(|byte| num(byte.into())).collect(),
            );
        }
        let asked = |name: &str| Expr::Member(Box::new(key.clone()), name.into());
        let start = self.num(scope, &asked(BEGIN));
        let size = self.num(scope, &asked(BYTES));
        // One less than nothing is no place: there is no key there.
        Ok((start - 1, size))
    }
}

/// Makes bytes of numbers, and says where they are.
fn made_of(scope: &mut Scope, items: Vec<Num>) -> Result<(Num, Num), &'static str> {
    if items.is_empty() {
        return Err("key of no byte");
    }
    let mut pieces: Vec<Piece> = Vec::new();
    for item in items {
        match (item, pieces.last_mut()) {
            (Num::Const(byte), Some(Piece::Const(bytes))) => bytes.push(byte as u8),
            (Num::Const(byte), _) => pieces.push(Piece::Const(vec![byte as u8])),
            (item, _) => pieces.push(Piece::Byte(item)),
        }
    }
    if pieces.len() > MAX_PIECES {
        return Err("key of more bytes than a plan makes");
    }
    let (pos, len) = (scope.borrow(), scope.borrow());
    scope.before.push(make(pieces, [], pos, len));
    Ok((slot(pos), slot(len)))
}
