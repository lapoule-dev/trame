//! The bytes that are the key of `process: xor(...)`: written, read, handed
//! or made (`values`), a list of numbers, or one of two of all these:
//! `xor([n, 3])`, `xor(n == 2 ? salt : [1, 2])`.
//!
//! A key that the description writes is in the plan. Any other stands
//! somewhere in the run, and what decodes with it asks where it stands and
//! how many bytes it is ([`Decoder::XorAt`]). A list of numbers stands
//! nowhere: it is made as any value is, before the bytes of the field are
//! decoded, and again for each element of a field that is repeated.
//!
//! A list is bytes for Kaitai when what its items are says that each fits
//! one, and its compiler takes no other for a key. What is taken here is
//! that a list of larger numbers is a key when each is a byte in the file:
//! where one is not, there is no match. One that is written and is no byte
//! is refused, and so is anything in a list but whole numbers.
//!
//! Of a key that a condition chooses, the side that is taken says where it
//! stands. The other is not made, and nothing is asked of it.
//!
//! As any key, it is worked out past the bytes of the field when it depends
//! on where the stream is. A side that is bytes that were not read is no
//! match, and so is one of no byte, where it is the one that is taken.

use crate::expr::Expr;
use crate::plan::{Decoder, MAX_KEY, Num};

use super::Lowerer;
use super::cases::once;
use super::constants::Fixed;
use super::floats::Nature;
use super::once::either;
use super::scope::Scope;
use super::strings::ALIASES;
use super::values::Sort;

impl Lowerer<'_> {
    /// The decoder of a key that is bytes. Nothing for a key that is a
    /// number; nothing inside for one that is refused.
    pub(super) fn bytes_of(&mut self, scope: &mut Scope, key: &Expr) -> Option<Option<Decoder>> {
        let found = match Fixed::of(key) {
            Some(Fixed::Bytes(bytes)) => match bytes.len() <= MAX_KEY {
                true => Ok(Decoder::XorBytes(bytes)),
                false => Err("key of more bytes than a plan holds"),
            },
            _ if !self.is_key(scope, key, ALIASES) => return None,
            _ => self
                .key_at(scope, key, ALIASES)
                .map(|(pos, len)| Decoder::XorAt { pos, len }),
        };
        if let Err(construct) = &found {
            self.refuse(scope, format!("process/{construct}"));
        }
        Some(found.ok())
    }

    /// Whether a key is bytes, a string or a list, or a choice one side of
    /// which is.
    fn is_key(&mut self, scope: &Scope, key: &Expr, left: usize) -> bool {
        let Some((_, sides)) = self.choice(scope, key) else {
            return matches!(key, Expr::Array(_))
                || self.is_value(scope, key).is_some()
                || self.key_items(scope, key).is_some();
        };
        let Some(left) = left.checked_sub(1) else {
            return true;
        };
        sides.iter().any(|side| self.is_key(scope, side, left))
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
        let (start, size) = match (self.key_items(scope, key), self.is_value(scope, key)) {
            (Some(items), _) if items.is_empty() => return Err("key of no byte"),
            (Some(items), _) => self
                .bytes_among(scope, &items)
                .ok_or("key of more bytes than a plan makes")?,
            (None, Some(Sort::Bytes)) => self.place_of(scope, key),
            (None, Some(_)) => return Err("key that is a string"),
            (None, None) => match key {
                Expr::Array(items) if items.is_empty() => return Err("key of no byte"),
                Expr::Array(_) => return Err("key that is a list of other than bytes"),
                _ => return Err("key that is bytes or something else"),
            },
        };
        // One less than nothing is no place: there is no key there.
        Ok((start - 1, size))
    }
}
