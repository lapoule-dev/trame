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
//! use again.
//!
//! One side may be written in the description, or be a string joined from
//! pieces that are written or read: its byte at a place is then found in
//! the piece that holds the place. The side that is walked along is one
//! value that is read. Two sides that are both written are compared here,
//! and nothing is read for them. A side has [`MAX_PIECES`] pieces at most,
//! through the computed instances that name them: past that it is
//! refused, and no more of it is looked at.
//!
//! Strings are compared by their bytes, so only where the bytes say what
//! the characters do. Two strings are the same when their bytes are, in
//! one encoding that writes a text in one way. They are in the order of
//! their bytes in ASCII, in UTF-8 and in ISO-8859-1, where a character
//! that comes after another is written with bytes that do. In a code page
//! where a byte is a character, they are in the order of the characters
//! of the first bytes that differ, which a table gives. A string that is
//! written is compared as its bytes in the encoding of what is read.
//! Anything else is refused by name: strings in two encodings, an order
//! in an encoding where one character is several bytes that do not say
//! it.
//!
//! An address means something in one stream only. Bytes that are decoded
//! (`process`) are in a stream of their own, which is gone once they are
//! read: where they are is not kept, and a structure read in decoded
//! bytes neither takes an address from outside nor gives one back
//! (`process`).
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
use super::process::decodes;
use super::scope::Scope;
use super::strings::{ALIASES, Named};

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
        decoded: bool,
    },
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
        let written = |side: &[Said]| side.iter().all(|said| matches!(said, Said::Fixed(_)));
        if asked == SAME && written(&first) != written(&second) {
            return None;
        }
        let how = match self.how_they_stand(scope, &first, &second, asked != SAME) {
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
            let decoded = decodes(attr);
            Some(Said::Read {
                named: expr,
                text,
                decoded,
            })
        };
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
                match &instance.body {
                    InstanceBody::Value { value, .. } if !shadowed => {
                        self.said(scope, value, left.checked_sub(1)?, into)
                    }
                    _ => None,
                }
            }
            _ => {
                let (ty, attr) = self.field_held(scope, expr)?;
                into.push(read(ty, attr)?);
                Some(())
            }
        }
    }

    /// How a first side stands to a second: the number that says it, or
    /// why it is not known. `ordered` says that more is asked than whether
    /// they are the same.
    fn how_they_stand(
        &mut self,
        scope: &mut Scope,
        first: &[Said],
        second: &[Said],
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
        // Decoded bytes are not where their field is read.
        let decoded = |said: &Said| matches!(said, Said::Read { decoded: true, .. });
        if first.iter().chain(second).any(decoded) {
            return Err("process/decoded bytes: compared".into());
        }
        // The strings that are read are in one encoding, in which what is
        // written is compared too.
        let read = |said: &Said| match said {
            Said::Read { text, .. } => text.clone(),
            Said::Fixed(_) => None,
        };
        let mut encodings = first.iter().chain(second).filter_map(read);
        let encoding = encodings.next();
        let page = match &encoding {
            Some(encoding) => {
                if encodings.any(|other| !alike(encoding.as_deref(), other.as_deref())) {
                    return Err("encoding/two for strings compared with each other".into());
                }
                by_bytes(encoding.as_deref(), ordered)?
            }
            None => None,
        };
        let encoding = encoding.flatten();
        let first = self.found(scope, first, encoding.as_deref())?;
        let second = self.found(scope, second, encoding.as_deref())?;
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
            _ => return Err(format!("expr/{kind} joined to another")),
        })
    }

    /// The pieces of a side as the loop finds them: what is written as its
    /// bytes, in `encoding` when a string is read, and what is read as
    /// where it is. Pieces that are written one after the other are one,
    /// and one of no byte is none.
    fn found(
        &mut self,
        scope: &mut Scope,
        side: &[Said],
        encoding: Option<&str>,
    ) -> Result<Vec<Piece>, String> {
        let mut pieces: Vec<Piece> = Vec::new();
        for said in side {
            let bytes = match (said, encoding) {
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
                (Said::Fixed(Fixed::Text(text)), None) => text.clone().into_bytes(),
                (Said::Fixed(Fixed::Text(text)), Some(_)) => encoded(text, encoding)?,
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

/// Whether a piece is one of a string.
fn is_text(said: &Said) -> bool {
    match said {
        Said::Fixed(fixed) => matches!(fixed, Fixed::Text(_)),
        Said::Read { text, .. } => text.is_some(),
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
/// are the same, or in which order they are when `ordered`: why not
/// otherwise. The order is that of the bytes, or the one that the table
/// of a code page gives to its bytes.
fn by_bytes(encoding: Option<&str>, ordered: bool) -> Result<Option<Encoding>, String> {
    let Some(name) = encoding else {
        return Err("encoding/none for a string that is compared".into());
    };
    let Some(encoding) = Encoding::named(name) else {
        return Err(format!("encoding/{name}"));
    };
    match (encoding, ordered) {
        (Encoding::Ascii | Encoding::Utf8 | Encoding::Latin1, _) => Ok(None),
        (Encoding::Ibm437 | Encoding::Windows1251 | Encoding::Windows1252, true) => {
            Ok(Some(encoding))
        }
        (Encoding::Utf16Le | Encoding::Utf16Be | Encoding::ShiftJis, true) => {
            Err(format!("encoding/{name} for strings put in order"))
        }
        // Code page 932 writes some characters in more than one way.
        (Encoding::ShiftJis, false) => Err(format!(
            "encoding/{name} for strings compared with each other"
        )),
        (_, false) => Ok(None),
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
