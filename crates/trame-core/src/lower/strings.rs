//! What bytes and strings are asked for, beside which constant they are.
//!
//! A plan keeps integers only. What an expression asks of bytes or of a
//! string is an integer: how long they are, one of their bytes, the least
//! or the greatest of them, the number that a string writes. It is worked
//! out once, where the field that holds the value is read, in a view that
//! is the value and nothing else, and kept in a slot: one slot for each
//! thing asked of a field. Asking is what makes the field keep it, the
//! next time everything is written.
//!
//! The value is what Kaitai holds: the bytes up to their terminator, or
//! without their padding. Bytes that a description writes (`contents`, a
//! list of bytes, a string) are asked nothing: the answer is known here.
//!
//! What is asked of a value that another structure holds
//! (`header.name.length`) is asked of that structure, as any value of it.
//!
//! What has no answer is no match, only where Kaitai looks for it, as for
//! a division by zero: the first byte of no bytes, a string that writes no
//! number. The slot then holds what no answer is: -1 for a byte,
//! [`NOT_A_NUMBER`] for a number.
//!
//! Where Kaitai's documentation says nothing, this is what is taken:
//!
//! - The length of a string is how many characters it has. In UTF-8 that
//!   is the bytes that do not continue a character, in UTF-16 the code
//!   units that are not the second half of a pair, in UTF-32 a quarter of
//!   the bytes, whether the bytes are well formed or not.
//! - A string writes a number when it is a sign or none, `-` or `+`, then
//!   digits of the radix and nothing else: no space, no separator, and at
//!   least one digit. Letters are digits in either case. A number too
//!   large for 64 bits wraps, as numbers of a plan do.

use std::collections::{BTreeMap, BTreeSet};

use crate::expr::Expr;
use crate::model::{Attr, InstanceBody, What};
use crate::plan::build::{
    ahead, at, byte, bytes, check, choice, end, lit, many, num, opt, peek, seq, set, skip, slot,
    sub,
};
use crate::plan::{ByteSet, Num, Op};

use super::bytes::{measured, text};
use super::constants::Fixed;
use super::fields::sort;
use super::names::Found;
use super::numbers::word;
use super::paths::{chain, members};
use super::process::decodes;
use super::refusals::NOT_YET;
use super::scope::{It, Scope};
use super::{Cut, Lowerer};

/// What a slot holds for a string that writes no number: no string that a
/// file can hold writes it without wrapping.
const NOT_A_NUMBER: i64 = i64::MIN;

/// Through how many computed instances bytes or a string are looked for.
const ALIASES: usize = 8;

/// What each field is asked of the bytes or the string it reads, as a type
/// and the place of the field in it.
pub(super) type Measures = BTreeMap<(usize, usize), BTreeSet<Measure>>;

/// What a field keeps of the bytes or the string it reads.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Measure {
    /// How many bytes the value is.
    Size,
    /// How many characters it is, where a character may be several bytes.
    Chars(Wide),
    /// Its byte at this place, or -1 when it has none there.
    At(u32),
    /// Its last byte, the least and the greatest: -1 when it has no byte.
    Last,
    Min,
    Max,
    /// The integer it writes in this radix, or [`NOT_A_NUMBER`].
    Number(u8),
}

/// An encoding in which a character may be several bytes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Wide {
    Utf8,
    /// The byte of a code unit that says what half of a pair it is comes
    /// last, or first.
    Utf16Le,
    Utf16Be,
}

/// How the characters of a string are counted in its bytes.
enum Counted {
    /// Each byte is a character.
    Bytes,
    Wide(Wide),
    /// Four bytes are a character.
    Four,
}

/// What an expression asks of bytes or of a string.
#[derive(Clone, Copy)]
enum Asked {
    Size,
    At(u32),
    Last,
    Min,
    Max,
    Chars,
    Number(u8),
}

/// Bytes or a string that an expression names, where they can be asked.
enum Named {
    /// Written in the description.
    Fixed(Fixed),
    /// What the field at this place of the type being written reads.
    Read(usize, Of),
}

/// Which of the values that a field reads.
#[derive(Clone, Copy, PartialEq)]
enum Of {
    /// The one value of a field that is not repeated.
    Field,
    /// The one that was just read: `_`.
    It,
    /// The last one read of a repeated field.
    Last,
}

impl Lowerer<'_> {
    /// What a member asks of bytes or of a string that the type being
    /// written reads, or that the description writes. Nothing for anything
    /// else: a value of another structure is asked of that structure.
    pub(super) fn member_of_text(
        &mut self,
        scope: &mut Scope,
        base: &Expr,
        name: &str,
    ) -> Option<Num> {
        let named = self.text_named(scope, base, ALIASES)?;
        self.asked_by(scope, named, name, &[])
    }

    /// The same for a method that is given arguments. Where another
    /// structure holds the value, the arguments must be written out: that
    /// structure works out what is asked as it is written.
    pub(super) fn call_on_text(
        &mut self,
        scope: &mut Scope,
        base: &Expr,
        name: &str,
        args: &[Expr],
    ) -> Option<Num> {
        if let Some(named) = self.text_named(scope, base, ALIASES) {
            return self.asked_by(scope, named, name, args);
        }
        let written = |arg: &Expr| matches!(arg, Expr::Int(_) | Expr::Str(_));
        if !args.iter().all(written) {
            return None;
        }
        let asked = |held| Expr::Call(Box::new(held), name.to_string(), args.to_vec());
        self.of_held(scope, base, asked)
    }

    /// One byte of bytes, by its place. Nothing for what is not bytes that
    /// can be asked: an element of an array is found another way.
    pub(super) fn byte_of(&mut self, scope: &mut Scope, base: &Expr, index: &Expr) -> Option<Num> {
        let Some(named) = self.text_named(scope, base, ALIASES) else {
            // Only an element with a constant for index is handed.
            let fixed =
                matches!(index, Expr::Int(_)) && self.text_held(scope, base) == Some("bytes");
            let asked = |held| Expr::Index(Box::new(held), Box::new(index.clone()));
            return fixed.then(|| self.of_held(scope, base, asked)).flatten();
        };
        let fixed = match &named {
            Named::Fixed(Fixed::Bytes(fixed)) => Some(fixed.clone()),
            Named::Fixed(Fixed::Text(_)) => return None,
            Named::Read(place, _) => match &self.attr_at(scope.ty, *place).what {
                What::Magic(fixed) => Some(fixed.clone()),
                What::Bytes => None,
                _ => return None,
            },
        };
        let at = self.constant(scope.ty, index);
        match (fixed, at) {
            // Bytes that are written are a list written out.
            (Some(fixed), None) => {
                if let Named::Read(place, of) = named
                    && let Err(early) = self.ready(scope, place, of)
                {
                    return Some(early);
                }
                let items: Vec<Expr> = fixed.iter().map(|item| Expr::Int((*item).into())).collect();
                Some(self.written_out(scope, &items, index))
            }
            (_, Some(at)) => match u32::try_from(at) {
                Ok(at) => self.answer(scope, named, Asked::At(at), "element"),
                Err(_) => Some(missing(scope)),
            },
            (None, None) => {
                let construct = "expr/element of bytes at a place that is not a constant";
                Some(self.bad(scope, construct))
            }
        }
    }

    /// What is asked of a value that the structure of a field holds: that
    /// structure works it out, and `asked` writes it of the value as the
    /// structure names it. Nothing when no field of this type holds one
    /// structure that the value is named from.
    fn of_held(
        &mut self,
        scope: &mut Scope,
        base: &Expr,
        asked: impl FnOnce(Expr) -> Expr,
    ) -> Option<Num> {
        let names = chain(base)?;
        let (first, rest) = names.split_first()?;
        let field = self.structure(scope, first, rest.first()?)?;
        let after = self.nodes[scope.ty].ty.seq.len();
        if *first != "_" && field >= after {
            self.reach(scope, field - after);
        } else if *first != "_" && field >= scope.known() {
            return Some(self.not_yet(scope));
        }
        Some(self.given_as(scope, field, asked(members(rest))))
    }

    /// A field that is not read yet: asked for later, or refused.
    fn not_yet(&mut self, scope: &Scope) -> Num {
        match self.later(scope) {
            Some(later) => later,
            None => self.bad(scope, NOT_YET),
        }
    }

    /// `bytes` or `a string` when an expression names that, in this
    /// structure or in one that it names.
    pub(super) fn text_held(&self, scope: &Scope, expr: &Expr) -> Option<&'static str> {
        if let Some(sort) = self.text_of(scope, expr) {
            return Some(sort);
        }
        match self.text_named(scope, expr, ALIASES) {
            Some(Named::Fixed(fixed)) => return Some(fixed.sort()),
            Some(Named::Read(place, _)) => {
                return text(sort(&self.attr_at(scope.ty, place).what));
            }
            None => {}
        }
        let Expr::Member(base, name) = expr else {
            return None;
        };
        let Some(Found::Structure(ty, _)) = self.find(scope, base) else {
            return None;
        };
        let holder = self.nodes[ty].ty;
        if holder.params.iter().any(|param| param.id == *name) {
            return None;
        }
        let named = |attr: &Attr| attr.id.as_deref() == Some(name);
        let field = holder.seq.iter().position(named);
        let attr = self.attr_at(ty, field.or_else(|| self.instance_at(ty, name))?);
        text(sort(&attr.what)).filter(|_| attr.repeat.is_none())
    }

    /// The bytes or the string that an expression names, when the type
    /// being written reads them or the description writes them: through
    /// `left` computed instances at most.
    fn text_named(&self, scope: &Scope, expr: &Expr, left: usize) -> Option<Named> {
        if let Some(fixed) = Fixed::of(expr) {
            return Some(Named::Fixed(fixed));
        }
        let ty = self.nodes[scope.ty].ty;
        let given = |name: &str| ty.params.iter().any(|param| param.id == name);
        let place = |name: &str| {
            let named = |attr: &Attr| attr.id.as_deref() == Some(name);
            let field = ty.seq.iter().position(named);
            field.or_else(|| self.instance_at(scope.ty, name))
        };
        // Bytes as they stand, a string, or bytes that are written.
        let read = |place: usize, of: Of| {
            let attr = self.attr_at(scope.ty, place);
            let held = matches!(attr.what, What::Bytes | What::Str { .. } | What::Magic(_));
            let one = of == Of::It || attr.repeat.is_some() == (of == Of::Last);
            (held && one).then_some(Named::Read(place, of))
        };
        match expr {
            Expr::Name(name) if name == "_" => match scope.it {
                It::Other(_) => read(scope.place(), Of::It),
                _ => None,
            },
            Expr::Name(name) if given(name) => None,
            Expr::Name(name) => match place(name) {
                Some(place) => read(place, Of::Field),
                // A computed instance is what its value names.
                None => {
                    let instance = ty.instances.iter().find(|one| one.id == *name)?;
                    let InstanceBody::Value { value, .. } = &instance.body else {
                        return None;
                    };
                    self.text_named(scope, value, left.checked_sub(1)?)
                }
            },
            // The slots of a repeated field hold what its last element
            // was. Not while its elements are read again.
            Expr::Member(array, name) if name == "last" && scope.again.is_none() => {
                match &**array {
                    Expr::Name(array) if !given(array) => read(place(array)?, Of::Last),
                    _ => None,
                }
            }
            _ => None,
        }
    }

    /// What a method asks of bytes or of a string. Nothing for what is not
    /// asked of them that way.
    fn asked_by(
        &mut self,
        scope: &mut Scope,
        named: Named,
        name: &str,
        args: &[Expr],
    ) -> Option<Num> {
        let is_bytes = match &named {
            Named::Fixed(fixed) => matches!(fixed, Fixed::Bytes(_)),
            Named::Read(place, _) => {
                !matches!(self.attr_at(scope.ty, *place).what, What::Str { .. })
            }
        };
        let asked = match (is_bytes, name, args) {
            (true, "size" | "length", []) => Asked::Size,
            (true, "first", []) => Asked::At(0),
            (true, "last", []) => Asked::Last,
            (true, "min", []) => Asked::Min,
            (true, "max", []) => Asked::Max,
            (false, "length", []) => Asked::Chars,
            (false, "to_i", []) => Asked::Number(10),
            (false, "to_i", [radix]) => match self.constant(scope.ty, radix) {
                Some(radix @ 2..=36) => Asked::Number(radix as u8),
                _ => {
                    let construct =
                        "expr/string: to_i in a radix that is not a constant from 2 to 36";
                    return Some(self.bad(scope, construct));
                }
            },
            _ => return None,
        };
        self.answer(scope, named, asked, name)
    }

    /// The answer to what is asked of bytes or of a string: known here for
    /// what is written, kept where the field is read otherwise. `name` is
    /// how the description asks.
    fn answer(&mut self, scope: &mut Scope, named: Named, asked: Asked, name: &str) -> Option<Num> {
        let (place, of) = match named {
            Named::Fixed(fixed) => return Some(self.folded(scope, &fixed, asked)),
            Named::Read(place, of) => (place, of),
        };
        if let Err(early) = self.ready(scope, place, of) {
            return Some(early);
        }
        let attr = self.attr_at(scope.ty, place);
        if let What::Magic(fixed) = &attr.what {
            return Some(self.folded(scope, &Fixed::Bytes(fixed.clone()), asked));
        }
        // What is asked is asked of the bytes once decoded, and those are
        // not where the field is read.
        if decodes(attr) {
            return Some(self.bad(scope, format!("process/decoded bytes: {name}")));
        }
        let encoding = match &attr.what {
            What::Str { encoding, .. } => encoding.clone().or_else(|| self.encoding(scope.ty)),
            _ => None,
        };
        let (measure, none) = match asked {
            Asked::Size => (Measure::Size, None),
            Asked::At(at) => (Measure::At(at), Some(-1)),
            Asked::Last => (Measure::Last, Some(-1)),
            Asked::Min => (Measure::Min, Some(-1)),
            Asked::Max => (Measure::Max, Some(-1)),
            Asked::Chars => match counted(encoding.as_deref()) {
                Ok(Counted::Bytes) => (Measure::Size, None),
                Ok(Counted::Wide(wide)) => (Measure::Chars(wide), None),
                Ok(Counted::Four) => {
                    return Some(self.asked_here(scope, place, Measure::Size) >> 2);
                }
                Err(construct) => return Some(self.bad(scope, construct)),
            },
            // The digits and the sign are the bytes they are in ASCII.
            Asked::Number(radix) => match counted(encoding.as_deref()) {
                Ok(Counted::Bytes | Counted::Wide(Wide::Utf8)) => {
                    (Measure::Number(radix), Some(NOT_A_NUMBER))
                }
                Ok(_) => {
                    let encoding = encoding.unwrap_or_default();
                    return Some(self.bad(scope, format!("expr/string: to_i in {encoding}")));
                }
                Err(construct) => return Some(self.bad(scope, construct)),
            },
        };
        let value = self.asked_here(scope, place, measure);
        if let Some(none) = none {
            scope.demand(value.clone().is_not(none), Vec::new());
        }
        Some(value)
    }

    /// Says that what a field reads is there to be asked, or gives what
    /// stands for the answer when it is not: a field that is not read yet.
    /// An instance is read first, and the last element of an array is one
    /// only where the array has an element.
    fn ready(&mut self, scope: &mut Scope, place: usize, of: Of) -> Result<(), Num> {
        let after = self.nodes[scope.ty].ty.seq.len();
        match of {
            Of::It => {}
            Of::Field if place >= after => self.reach(scope, place - after),
            Of::Field if place >= scope.known() => return Err(self.not_yet(scope)),
            Of::Field => {}
            Of::Last => {
                let count = self.part(scope, place, "size");
                scope.demand(count.above(0), Vec::new());
            }
        }
        Ok(())
    }

    /// The slot that keeps what a field is asked. Asking is what makes the
    /// field keep it, the next time everything is written.
    fn asked_here(&mut self, scope: &Scope, place: usize, measure: Measure) -> Num {
        let asked = self.measures.entry((scope.ty, place)).or_default();
        self.changed |= asked.insert(measure);
        let kept = scope.held.get(&kept_as(place, measure));
        kept.map_or(num(0), |&kept| slot(kept))
    }

    /// What is asked of bytes or of a string that a description writes.
    fn folded(&mut self, scope: &mut Scope, fixed: &Fixed, asked: Asked) -> Num {
        let known = match (fixed, asked) {
            (Fixed::Bytes(fixed), Asked::Size) => Some(fixed.len() as i64),
            (Fixed::Bytes(fixed), Asked::At(at)) => fixed.get(at as usize).map(|at| (*at).into()),
            (Fixed::Bytes(fixed), Asked::Last) => fixed.last().map(|last| (*last).into()),
            (Fixed::Bytes(fixed), Asked::Min) => fixed.iter().min().map(|min| (*min).into()),
            (Fixed::Bytes(fixed), Asked::Max) => fixed.iter().max().map(|max| (*max).into()),
            (Fixed::Text(text), Asked::Chars) => Some(text.chars().count() as i64),
            (Fixed::Text(text), Asked::Number(radix)) => {
                match i128::from_str_radix(text, radix.into()).map(word) {
                    Ok(Some(number)) => Some(number),
                    Ok(None) => return self.bad(scope, "expr/integer wider than 64 bits"),
                    Err(_) => None,
                }
            }
            (Fixed::Bytes(_), Asked::Chars | Asked::Number(_)) | (Fixed::Text(_), _) => None,
        };
        known.map_or_else(|| missing(scope), num)
    }

    /// What works out all that the field being written is asked, at the
    /// start of a view that holds its value and nothing else. It does not
    /// move.
    fn measuring(&mut self, scope: &mut Scope) -> Vec<Op> {
        let place = scope.place();
        let asked = self.measures.get(&(scope.ty, place));
        let asked = asked.into_iter().flatten().copied();
        let one = |measure| worked_out(measure, scope.hold(Some(&kept_as(place, measure))));
        asked.flat_map(one).collect()
    }

    /// What passes over the bytes of a field that has so many, and works
    /// out on the way what is asked of their value: `cut` says what is
    /// taken off their end.
    pub(super) fn counted_bytes(&mut self, scope: &mut Scope, len: Num, cut: &Cut) -> Op {
        let mut inside = self.measuring(scope);
        if inside.is_empty() {
            return skip(len);
        }
        inside.push(skip(Num::Left));
        if *cut == Cut::default() {
            return sub(len, Op::Seq(inside));
        }
        // Where the value ends is found first.
        let end = scope.borrow();
        let value = sub(slot(end) - Num::Pos, Op::Seq(inside));
        let found = ahead(measured(cut, end));
        sub(len, seq([found, ahead(value), skip(Num::Left)]))
    }

    /// The same for a field that stops where its value does, which `read`
    /// reads.
    pub(super) fn ended_bytes(&mut self, scope: &mut Scope, read: Op) -> Vec<Op> {
        let inside = self.measuring(scope);
        if inside.is_empty() {
            return vec![read];
        }
        let start = scope.borrow();
        let asked = at(slot(start), Num::Pos, Op::Seq(inside));
        vec![set(start, Num::Pos), read, asked]
    }
}

/// No answer: no match, where Kaitai looks for one.
fn missing(scope: &mut Scope) -> Num {
    scope.demand(num(0), Vec::new());
    num(0)
}

/// The name under which a rule keeps what the field at a place is asked.
/// No field has such a name.
fn kept_as(place: usize, measure: Measure) -> String {
    format!("{place} {measure:?}")
}

/// How the characters of a string in this encoding are counted, or why
/// they are not.
fn counted(encoding: Option<&str>) -> Result<Counted, String> {
    let Some(name) = encoding else {
        return Err("encoding/none for a string that is measured".into());
    };
    let upper = name.to_ascii_uppercase();
    // One byte for each character, and ASCII as it is.
    let prefixed = |prefix: &&str| upper.starts_with(*prefix);
    let single = matches!(
        upper.as_str(),
        "ASCII" | "US-ASCII" | "LATIN1" | "CP437" | "IBM437" | "CP866" | "IBM866" | "KOI8-R"
    ) || ["ISO-8859-", "WINDOWS-125", "CP125"].iter().any(prefixed);
    Ok(match upper.as_str() {
        "UTF-8" | "UTF8" => Counted::Wide(Wide::Utf8),
        "UTF-16LE" => Counted::Wide(Wide::Utf16Le),
        "UTF-16BE" => Counted::Wide(Wide::Utf16Be),
        "UTF-32LE" | "UTF-32BE" => Counted::Four,
        _ if single => Counted::Bytes,
        _ => return Err(format!("encoding/{name} for a string that is measured")),
    })
}

/// The bytes that are digits in a radix: letters in either case past 9.
fn digits(radix: u8) -> ByteSet {
    let figures = ByteSet::span(b'0', b'0' + radix.min(10) - 1);
    match radix.checked_sub(11) {
        Some(letters) => figures
            .and_span(b'a', b'a' + letters)
            .and_span(b'A', b'A' + letters),
        None => figures,
    }
}

/// What works out one thing asked of a value and keeps it in a slot, at
/// the start of a view that is the value. It does not move.
fn worked_out(measure: Measure, kept: usize) -> Vec<Op> {
    let held = || slot(kept);
    // Each byte in turn, as long as there is one.
    let each = |with: Op| ahead(many(seq([check(Num::Left.is_not(0)), with, skip(1)])));
    match measure {
        Measure::Size => vec![set(kept, Num::Left)],
        Measure::At(at) => vec![set(kept, peek(at))],
        Measure::Last => {
            let before = (Num::Left - 1) * Num::Left.is_not(0);
            vec![ahead(seq([skip(before), set(kept, peek(0))]))]
        }
        Measure::Min | Measure::Max => {
            let better = match measure {
                Measure::Min => peek(0).below(held()),
                _ => peek(0).above(held()),
            };
            let one = set(kept, held() + (peek(0) - held()) * better);
            vec![set(kept, peek(0)), each(one)]
        }
        Measure::Chars(Wide::Utf8) => {
            let inside = ByteSet::span(0x80, 0xbf);
            let next = set(kept, held() + 1);
            let one = seq([bytes(inside), byte(inside.inverted()), next]);
            vec![set(kept, 0), ahead(many(one))]
        }
        Measure::Chars(wide) => {
            let high = u32::from(wide == Wide::Utf16Le);
            let second = (peek(high) & 0xfc).is(0xdc);
            let next = set(kept, held() + second.is(0));
            let one = seq([check(Num::Left.at_least(2)), next, skip(2)]);
            vec![set(kept, 0), ahead(many(one))]
        }
        Measure::Number(radix) => {
            let digit = digits(radix);
            // A letter is worth 25 more than the digit that has its five
            // low bits.
            let worth = match radix > 10 {
                true => (peek(0) & 31) + (peek(0) >> 6) * 25 - 16,
                false => peek(0) - i64::from(b'0'),
            };
            let more = set(kept, held() * i64::from(radix) + worth);
            let one = seq([ahead(byte(digit)), more, skip(1)]);
            let number = || seq([set(kept, 0), ahead(byte(digit)), many(one.clone()), end()]);
            let below = seq([lit(b"-"), number(), set(kept, num(0) - held())]);
            let above = seq([opt(lit(b"+")), number()]);
            vec![ahead(choice([below, above, set(kept, NOT_A_NUMBER)]))]
        }
    }
}
