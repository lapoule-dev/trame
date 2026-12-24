//! Bytes and strings compared with each other, or put in order.
//!
//! A plan keeps integers only, and no bytes. What it keeps of a value that
//! is read is where the value is: one more than the address of its first
//! byte in the stream, 0 for a value that was not read, and how many bytes
//! it is. Those are two things asked of the field that reads the value,
//! as its size is (`strings`): two slots, kept where the field is read,
//! and handed or given back between structures as any number.
//!
//! Two values are compared where the comparison is written, by a loop
//! that walks along one of them and looks at the byte of the other at the
//! same place, up to the first place where they differ or where one of
//! them ends. A slot then says how the first stands to the second: before
//! it, the same, or after it. Bytes are in the order that Kaitai's suite
//! gives them: byte by byte, each from 0 to 255, and a value that another
//! starts with comes before it. The loop takes a step of the run for each
//! byte that the two values share, and two slots that the next field may
//! use again. A value that an expression makes is compared once it is made,
//! as one that is read (`values`).
//!
//! One side may be written in the description, or be a string joined from
//! pieces that are written or read: its byte at a place is then found in
//! the piece that holds the place. The side that is walked along is one
//! value that is read, or that is made for it when each side is joined
//! from several. Two sides that are both written are compared here,
//! and nothing is read for them. A side has [`MAX_PIECES`] pieces at most,
//! through the computed instances that name them: past that it is
//! refused, and no more of it is looked at.
//!
//! Strings are compared by their bytes, so only where the bytes say what
//! the characters do. Two strings are the same when their bytes are, in
//! one encoding that writes a text in one way. They are in the order of
//! their bytes in ASCII, in UTF-8, in ISO-8859-1 and in UTF-32BE, where a
//! character that comes after another is written with bytes that do. In
//! any other encoding where a byte is a character, they are in the order
//! of the characters of the first bytes that differ, which a table gives.
//! A string that is written is compared as its bytes in the encoding of
//! what is read. Anything else is compared in UTF-8, in which the plan
//! writes again what is read in another encoding: strings in two
//! encodings, or in one that writes a character in two ways or that says
//! no order; an order in an encoding where one character is several bytes
//! that do not say it. Bytes that are not text in their encoding are then
//! no match.
//!
//! The two values may be in two streams: bytes that are decoded
//! (`process`), or that are read in decoded bytes, are in a stream of
//! their own. An address says which stream it is of, and a plan reads in
//! any stream of the run ([`Op::At`]), so nothing else is kept of a value.
//!
//! Where Kaitai's documentation says nothing, this is what is taken:
//!
//! - A value that was not read, its `if` not holding, is the same as no
//!   value, itself included, and neither before nor after any: only `!=`
//!   holds of it.
//! - Strings are ordered by their characters, each by its number in
//!   Unicode. The suite orders two strings of one code page by their
//!   characters and not by their bytes, and says no more.
//! - Bytes are compared as they stand, whether they are text in the
//!   encoding of their field or not. In the order of a code page, a byte
//!   that is no character there stands where the character of its own
//!   number does.

use std::cmp::Ordering;

use crate::encoding::Encoding;
use crate::expr::{BinOp, Expr};
use crate::model::{Attr, InstanceBody, What};
use crate::plan::build::{
    at, case, check, choice, fail, many, num, peek, seq, set, skip, slot, switch, switch_or,
};
use crate::plan::{Num, Op};

use super::Lowerer;
use super::constants::{Fixed, encoded};
use super::scope::Scope;
use super::strings::{ALIASES, Named};
use super::values::{Sort, UTF8, read_in};

/// The member of bytes or of a string that says where their value starts:
/// one more than its address in the stream, or 0 when it was not read. No
/// description can write it.
pub(super) const BEGIN: &str = "where its value starts";

/// The member of bytes or of a string that says how many bytes their
/// value is. No description can write it.
pub(super) const BYTES: &str = "how many bytes its value is";

/// What the slot of a comparison holds: the first value comes before the
/// second, is the same, or comes after it. 0 when one of them was not
/// read.
const BEFORE: i64 = 1;
const SAME: i64 = 2;
const AFTER: i64 = 4;

/// How many pieces a side of a comparison is joined from, at most.
pub const MAX_PIECES: usize = 64;

/// A piece of a side of a comparison, as the description says it.
enum Said<'e> {
    /// Written in the description.
    Fixed(Fixed),
    /// What a field reads, as the expression names it: for a string, the
    /// encoding of the field.
    Read {
        named: &'e Expr,
        text: Option<Option<String>>,
    },
    /// What an expression makes, or what whoever has it says where it is:
    /// a string is in UTF-8 there (`values`).
    Made { value: &'e Expr, text: bool },
}

/// How the strings of a comparison are compared.
enum By {
    /// By their bytes as they stand, in the encoding that all of them are
    /// in, or by the order of the characters of a code page.
    Bytes(Option<String>, Option<Encoding>),
    /// By their bytes in UTF-8, in which those that are in another
    /// encoding are written again.
    Utf8,
}

/// A piece as the loop finds it: bytes that are known here, or where a
/// value starts and how many bytes it is.
enum Piece {
    Fixed(Vec<u8>),
    Read(Num, Num),
}

impl<'a> Lowerer<'a> {
    /// Two values compared or put in order when both are bytes or both
    /// are strings, wherever each is read or written. Nothing for
    /// anything else, and for a value compared with a constant that the
    /// description writes there: which constant a value is is kept where
    /// it is read, without a loop.
    pub(super) fn side_by_side(
        &mut self,
        scope: &mut Scope,
        op: BinOp,
        a: &Expr,
        b: &Expr,
    ) -> Option<Num> {
        let asked = match op {
            BinOp::Eq | BinOp::Ne => SAME,
            BinOp::Lt => BEFORE,
            BinOp::Le => BEFORE | SAME,
            BinOp::Gt => AFTER,
            BinOp::Ge => AFTER | SAME,
            _ => return None,
        };
        let (mut first, mut second) = (Vec::new(), Vec::new());
        self.said(scope, a, ALIASES, &mut first)?;
        self.said(scope, b, ALIASES, &mut second)?;
        if first.len().max(second.len()) > MAX_PIECES {
            let construct = format!("expr/a string joined from more than {MAX_PIECES} pieces");
            return Some(self.bad(scope, construct));
        }
        if asked == SAME && written(&first) != written(&second) {
            return None;
        }
        let how = self.how_they_stand(scope, [(a, &first), (b, &second)], asked != SAME);
        let how = match how {
            Ok(how) => how,
            Err(construct) => return Some(self.bad(scope, construct)),
        };
        let held = how & asked;
        Some(match op {
            BinOp::Ne => held.is(0),
            _ => held.is_not(0),
        })
    }

    /// Whether an expression is bytes or a string, read, written or
    /// joined.
    pub(super) fn bytes_or_string(&self, scope: &Scope, expr: &Expr) -> bool {
        self.said(scope, expr, ALIASES, &mut Vec::new()).is_some()
    }

    /// The pieces that bytes or a string are made of, added to `into`.
    /// Nothing for what is neither: a number, an array, a structure, or
    /// what is named through more than `left` computed instances. Once
    /// there are more than [`MAX_PIECES`], no other is looked for.
    fn said<'e>(
        &self,
        scope: &Scope,
        expr: &'e Expr,
        left: usize,
        into: &mut Vec<Said<'e>>,
    ) -> Option<()>
    where
        'a: 'e,
    {
        if into.len() > MAX_PIECES {
            return Some(());
        }
        let read = |ty: usize, attr: &Attr| {
            let text = match &attr.what {
                What::Magic(fixed) => return Some(Said::Fixed(Fixed::Bytes(fixed.clone()))),
                What::Bytes => None,
                What::Str { encoding, .. } => Some(encoding.clone().or_else(|| self.encoding(ty))),
                _ => return None,
            };
            Some(Said::Read { named: expr, text })
        };
        if self.has_an_if(scope, expr) {
            return self.made_whole(scope, expr, into);
        }
        match self.text_named(scope, expr, ALIASES) {
            Some(Named::Fixed(fixed)) => {
                into.push(Said::Fixed(fixed));
                return Some(());
            }
            Some(Named::Read(place, _)) => {
                into.push(read(scope.ty, self.attr_at(scope.ty, place))?);
                return Some(());
            }
            None => {}
        }
        match expr {
            // Only strings are joined.
            Expr::Binary(BinOp::Add, a, b) => {
                let from = into.len();
                self.said(scope, a, left, into)?;
                self.said(scope, b, left, into)?;
                into[from..].iter().all(is_text).then_some(())
            }
            // A computed instance is what its value is.
            Expr::Name(name) => {
                let ty = self.nodes[scope.ty].ty;
                let shadowed = ty.params.iter().any(|param| param.id == *name)
                    || ty.seq.iter().any(|attr| attr.id.as_ref() == Some(name));
                let instance = ty.instances.iter().find(|one| one.id == *name)?;
                let InstanceBody::Value { value, .. } = &instance.body else {
                    return None;
                };
                if shadowed {
                    return self.made_whole(scope, expr, into);
                }
                let from = into.len();
                self.said(scope, value, left.checked_sub(1)?, into)?;
                // What is made is made once, for the instance.
                let made = |said: &Said| matches!(said, Said::Made { .. });
                if into[from..].iter().any(made) {
                    into.truncate(from);
                    return self.made_whole(scope, expr, into);
                }
                Some(())
            }
            _ => match self.field_held(scope, expr) {
                Some((ty, attr)) => {
                    into.push(read(ty, attr)?);
                    Some(())
                }
                None => self.made_whole(scope, expr, into),
            },
        }
    }

    /// A value that is made, or that another structure has, as one piece.
    /// Nothing for what is neither bytes nor a string.
    fn made_whole<'e>(
        &self,
        scope: &Scope,
        value: &'e Expr,
        into: &mut Vec<Said<'e>>,
    ) -> Option<()> {
        let text = self.is_value(scope, value)? == Sort::Text;
        into.push(Said::Made { value, text });
        Some(())
    }

    /// How a first side stands to a second, each with its pieces: the
    /// number that says it, or why it is not known. `ordered` says that
    /// more is asked than whether they are the same.
    fn how_they_stand(
        &mut self,
        scope: &mut Scope,
        [(one, first), (other, second)]: [(&Expr, &[Said]); 2],
        ordered: bool,
    ) -> Result<Num, String> {
        let sort = |side: &[Said]| match side.first().is_some_and(is_text) {
            true => "a string",
            false => "bytes",
        };
        let kind = sort(first);
        if kind != sort(second) {
            return Err(format!("expr/{kind} compared with {}", sort(second)));
        }
        // One side is walked along: one that is in several pieces is made
        // whole when no side is in one.
        let made = |value| {
            [Said::Made {
                value,
                text: kind == "a string",
            }]
        };
        let (made_first, made_second) = (made(one), made(other));
        let (first, second) = match (written(first), written(second)) {
            (true, true) => (first, second),
            _ if in_one_piece(first) || in_one_piece(second) => (first, second),
            (true, false) => (first, &made_second[..]),
            (false, _) => (&made_first[..], second),
        };
        let by = by(first.iter().chain(second), ordered)?;
        let first = self.found(scope, first, &by)?;
        let second = self.found(scope, second, &by)?;
        let page = match by {
            By::Bytes(_, page) => page,
            By::Utf8 => None,
        };
        Ok(match (&first[..], &second[..]) {
            // Nothing is read: it is known here.
            ([] | [Piece::Fixed(_)], [] | [Piece::Fixed(_)]) => {
                num(match whole(&first).cmp(whole(&second)) {
                    Ordering::Less => BEFORE,
                    Ordering::Equal => SAME,
                    Ordering::Greater => AFTER,
                })
            }
            ([Piece::Read(start, size)], other) => {
                let walked = (start.clone(), size.clone());
                walk(scope, walked, other, [BEFORE, AFTER], page)
            }
            (other, [Piece::Read(start, size)]) => {
                let walked = (start.clone(), size.clone());
                walk(scope, walked, other, [AFTER, BEFORE], page)
            }
            _ => unreachable!("one side is in one piece"),
        })
    }

    /// The pieces of a side as the loop finds them: what is written as its
    /// bytes, in the encoding of what is read, and what is read as where
    /// it is. Pieces that are written one after the other are one, and one
    /// of no byte is none.
    fn found(&mut self, scope: &mut Scope, side: &[Said], by: &By) -> Result<Vec<Piece>, String> {
        let mut pieces: Vec<Piece> = Vec::new();
        for said in side {
            let bytes = match (said, by) {
                (Said::Made { value, .. }, _) | (Said::Read { named: value, .. }, By::Utf8) => {
                    let (start, size) = self.place_of(scope, value);
                    pieces.push(Piece::Read(start, size));
                    continue;
                }
                (Said::Read { named, .. }, _) => {
                    let asked = |name: &str| Expr::Member(Box::new((*named).clone()), name.into());
                    let start = self.num(scope, &asked(BEGIN));
                    let size = self.num(scope, &asked(BYTES));
                    pieces.push(Piece::Read(start, size));
                    continue;
                }
                (Said::Fixed(Fixed::Bytes(bytes)), _) => bytes.clone(),
                // Among strings that are all written, the order of their
                // characters is that of their bytes in UTF-8.
                (Said::Fixed(Fixed::Text(text)), By::Bytes(None, _)) => text.clone().into_bytes(),
                (Said::Fixed(Fixed::Text(text)), By::Bytes(encoding, _)) => {
                    encoded(text, encoding.as_deref())?
                }
                (Said::Fixed(Fixed::Text(text)), By::Utf8) => encoded(text, Some(UTF8))?,
            };
            match pieces.last_mut() {
                Some(Piece::Fixed(before)) => before.extend(bytes),
                _ if bytes.is_empty() => {}
                _ => pieces.push(Piece::Fixed(bytes)),
            }
        }
        Ok(pieces)
    }
}

/// How the pieces of two sides are compared, or why they are not: by their
/// bytes in the one encoding of what is read, when these say it, and what
/// is written has bytes there; in UTF-8 otherwise.
fn by<'e>(pieces: impl Iterator<Item = &'e Said<'e>>, ordered: bool) -> Result<By, String> {
    let (mut encodings, mut texts) = (Vec::new(), Vec::new());
    for piece in pieces {
        match piece {
            Said::Read { text, .. } => encodings.extend(text.clone()),
            Said::Made { text: true, .. } => encodings.push(Some(UTF8.into())),
            Said::Fixed(Fixed::Text(text)) => texts.push(text),
            Said::Made { .. } | Said::Fixed(Fixed::Bytes(_)) => {}
        }
    }
    let Some(first) = encodings.first() else {
        return Ok(By::Bytes(None, None));
    };
    let name = first.as_deref();
    let same = encodings.iter().all(|other| alike(name, other.as_deref()));
    let stand = same.then(|| by_bytes(name, ordered));
    if let Some(Some(page)) = stand
        && texts.iter().all(|text| encoded(text, name).is_ok())
    {
        return Ok(By::Bytes(first.clone(), page));
    }
    for encoding in &encodings {
        read_in(encoding.as_deref())?;
    }
    Ok(By::Utf8)
}

/// Whether nothing of a side is read.
fn written(side: &[Said]) -> bool {
    side.iter().all(|said| matches!(said, Said::Fixed(_)))
}

/// Whether a side is one value that is read or made, with nothing written
/// around it.
fn in_one_piece(side: &[Said]) -> bool {
    let empty = |fixed: &Fixed| match fixed {
        Fixed::Bytes(bytes) => bytes.is_empty(),
        Fixed::Text(text) => text.is_empty(),
    };
    let read = side.iter().filter(|said| !matches!(said, Said::Fixed(_)));
    read.count() == 1
        && side.iter().all(|said| match said {
            Said::Fixed(fixed) => empty(fixed),
            _ => true,
        })
}

/// Whether a piece is one of a string.
fn is_text(said: &Said) -> bool {
    match said {
        Said::Fixed(fixed) => matches!(fixed, Fixed::Text(_)),
        Said::Read { text, .. } => text.is_some(),
        Said::Made { text, .. } => *text,
    }
}

/// The bytes of a side that is written, which is one piece at most.
fn whole(side: &[Piece]) -> &[u8] {
    match side {
        [Piece::Fixed(bytes)] => bytes,
        _ => &[],
    }
}

/// Whether two encodings are one: the same name, or two names of one.
fn alike(one: Option<&str>, other: Option<&str>) -> bool {
    match (one, other) {
        (Some(one), Some(other)) => {
            let named = Encoding::named(one);
            one.eq_ignore_ascii_case(other) || (named.is_some() && named == Encoding::named(other))
        }
        (one, other) => one == other,
    }
}

/// Whether the bytes of strings in this encoding say whether the strings
/// are the same, or in which order they are when `ordered`: nothing when
/// they do not. The order is that of the bytes, or the one that the table
/// of a code page gives to its bytes.
fn by_bytes(encoding: Option<&str>, ordered: bool) -> Option<Option<Encoding>> {
    let encoding = Encoding::named(encoding?)?;
    match (encoding, ordered) {
        (Encoding::Ascii | Encoding::Utf8 | Encoding::Latin1 | Encoding::Utf32Be, _) => Some(None),
        (page, _) if page.is_of_one_byte() => Some(ordered.then_some(page)),
        (_, true) => None,
        (once, false) => once.writes_once().then_some(None),
    }
}

/// What keeps in a slot the character that a byte is in a code page, as
/// its number in Unicode: the lower half is ASCII.
fn character(page: Encoding, byte: Num, kept: usize) -> Op {
    let high = (0x80..=0xff_u8).map(|high| {
        let text = page.decode(&[high]);
        let character = text.and_then(|text| text.chars().next());
        let number = character.map_or(i64::from(high), |character| character as i64);
        case(i64::from(high), set(kept, number))
    });
    switch_or(byte.clone(), high.collect::<Vec<_>>(), set(kept, byte))
}

/// What works out how a value that is read stands to the pieces of
/// another side, and the slot that says it: `walked` is where the value
/// starts and how many bytes it is, and `[before, after]` what the slot
/// holds when it comes before the other side or after it. The order is
/// that of bytes, or that of the characters of a code page. It runs
/// before the operation being written, and does not move.
fn walk(
    scope: &mut Scope,
    walked: (Num, Num),
    other: &[Piece],
    [before, after]: [i64; 2],
    page: Option<Encoding>,
) -> Num {
    let (start, size) = walked;
    let (byte, how) = (scope.borrow(), scope.borrow());
    // How far along the value the loop is.
    let base = start.clone() - 1;
    let along = || Num::Pos - base.clone();
    // The byte of the other side at that place, kept in a slot: no match
    // when it has none there.
    let mut read = start.is_not(0);
    let mut from: Option<Num> = None;
    let mut ways = Vec::new();
    for piece in other {
        let within = match &from {
            Some(from) => along() - from.clone(),
            None => along(),
        };
        let len = match piece {
            Piece::Fixed(bytes) => {
                let is = |(byte_at, at): (&u8, i64)| case(at, set(byte, i64::from(*byte_at)));
                let cases: Vec<_> = bytes.iter().zip(0..).map(is).collect();
                ways.push(switch(within, cases));
                num(bytes.len() as i64)
            }
            Piece::Read(start, size) => {
                read = read & start.clone().is_not(0);
                let there = start.clone() - 1 + within.clone();
                let look = at(there.clone(), there + 1, set(byte, peek(0)));
                ways.push(seq([check(within.below(size.clone())), look]));
                size.clone()
            }
        };
        from = Some(match from {
            Some(from) => from + len,
            None => len,
        });
    }
    let other_size = from.unwrap_or(num(0));
    let there = match ways.len() {
        0 => fail(),
        1 => ways.remove(0),
        _ => choice(ways),
    };
    let same = check(peek(0).is(slot(byte)));
    let round = seq([check(Num::Left.is_not(0)), there, same, skip(1)]);
    // Where the loop stops: the value ended, with the other side or
    // before it, or it goes on, past the other side or with another byte.
    let ended = num(before) + along().is(other_size.clone()) * (SAME - before);
    let (mine, mut differs) = match page {
        None => (peek(0), Vec::new()),
        Some(page) => {
            let characters = [(peek(0), how), (slot(byte), byte)];
            let kept = characters.map(|(byte, kept)| character(page, byte, kept));
            (slot(how), kept.into())
        }
    };
    let less = along().is_not(other_size) & mine.below(slot(byte));
    differs.push(set(how, num(after) + less * (before - after)));
    let stopped = switch_or(Num::Left, [case(0, set(how, ended))], Op::Seq(differs));
    let walked = at(base.clone(), base + size, seq([many(round), stopped]));
    scope
        .before
        .push(switch_or(read, [case(0, set(how, 0))], walked));
    slot(how)
}
