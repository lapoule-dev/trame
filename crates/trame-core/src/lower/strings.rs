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
//! One byte at a place that is not a constant (`raw[n]`) is not known
//! where the field is read. It is looked at once the place is, where the
//! value is: the field keeps where its value starts and how long it is.
//!
//! What is asked of a value that another structure holds
//! (`header.name.length`) is asked of that structure, as any value of it.
//!
//! What has no answer is no match, only where Kaitai looks for it, as for
//! a division by zero: the first byte of no bytes, a string that writes no
//! number. The slot then holds what no answer is: -1 for a byte,
//! [`NOT_A_NUMBER`] for a number.
//!
//! A string that an expression makes is kept nowhere: a plan keeps no
//! string. It can only be compared with constants, and which constant it
//! is is known from what it is made of. Bytes read as text (`to_s`) are a
//! constant when they are its bytes in that encoding. A string reversed is
//! a constant when the string is that constant reversed. A string joined
//! to a constant is one when the string is the rest of it. A part of a
//! string (`substring`) is looked at where the string is read: one slot
//! for each part keeps which constant it is, among those it is compared
//! with, or 0, or -1 when the string has no such part.
//!
//! A constant that an instance names (`ack` for `[65, 67, 75]`) is that
//! constant where it is compared with what is read, and so is one made of
//! constants alone. Two values that are read are compared with each
//! other, or put in order, from where each is: the module `compared` says
//! how. Two strings that are joined, or a string with values inside, are
//! a constant when their pieces are those of the constant: the module
//! `made` says how.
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
//! - A part of a string goes from one character to another, counted as
//!   for its length. A part that the string does not have whole has no
//!   answer, and neither has one between places that are not in order.
//! - A string reversed is its characters in the other order.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use crate::encoding::Encoding;
use crate::expr::{BinOp, Expr};
use crate::model::{Attr, InstanceBody, What};
use crate::plan::build::{
    ahead, at, byte, bytes, case, check, choice, end, lit, many, not, num, opt, peek, seq, set,
    skip, slot, sub, switch_or, times,
};
use crate::plan::{ByteSet, Num, Op};

use super::bytes::{measured, text};
use super::compared::{BEGIN, BYTES, MAX_PIECES};
use super::constants::{Fixed, writings};
use super::fields::sort;
use super::names::Found;
use super::numbers::word;
use super::paths::{WHICH, anchor, chain, members, written};
use super::process::decodes;
use super::refusals::NOT_YET;
use super::scope::{It, Scope};
use super::{Cut, Lowerer};

/// What a slot holds for a string that writes no number: no string that a
/// file can hold writes it without wrapping.
const NOT_A_NUMBER: i64 = i64::MIN;

/// Through how many computed instances bytes or a string are looked for.
pub(super) const ALIASES: usize = 8;

/// What fields are asked of the bytes or the strings they read, each as a
/// type and the place of the field in it.
#[derive(Default)]
pub(super) struct Measures {
    /// What each field keeps of the value it reads.
    asked: BTreeMap<(usize, usize), BTreeSet<Measure>>,
    /// What each repeated field keeps of the element before the one it
    /// just read, among what it asks of its structures (`carried`).
    pub(super) carried: HashMap<(usize, usize), Vec<super::Asked>>,
}

impl Measures {
    pub(super) fn new() -> Measures {
        Measures::default()
    }
}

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
    /// Its characters from one place up to another, compared with the
    /// constant of this number. One slot for all the constants of a part:
    /// the number of the one it is, 0 for none, -1 for no such part.
    Part(u32, u32, i64),
    /// One more than the address of its first byte in the stream: no
    /// value that was read has 0.
    Start,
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
    Start,
}

/// Bytes or a string that an expression names, where they can be asked.
pub(super) enum Named {
    /// Written in the description.
    Fixed(Fixed),
    /// What the field at this place of the type being written reads.
    Read(usize, Of),
}

/// Which of the values that a field reads.
#[derive(Clone, Copy, PartialEq)]
pub(super) enum Of {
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
            (None, None) => self.byte_at(scope, named, index),
        }
    }

    /// One byte of bytes that are read, at a place that is worked out. It
    /// is looked at where the bytes are, once the place is known: nothing
    /// is kept of it where the field is read but where its value starts
    /// and how long it is. A place that the bytes do not have has no
    /// answer.
    fn byte_at(&mut self, scope: &mut Scope, named: Named, index: &Expr) -> Option<Num> {
        let Named::Read(place, of) = named else {
            return None;
        };
        let start = self.answer(scope, Named::Read(place, of), Asked::Start, "element")?;
        let size = self.answer(scope, Named::Read(place, of), Asked::Size, "element")?;
        // The place is worked out once.
        let mut at_place = self.num(scope, index);
        if !matches!(at_place, Num::Slot(_) | Num::Const(_)) {
            let kept = scope.borrow();
            scope.before.push(set(kept, at_place));
            at_place = slot(kept);
        }
        let kept = scope.borrow();
        let within = at_place.clone().at_least(0) & at_place.clone().below(size);
        let from = start - 1 + at_place;
        let looked = at(from.clone(), from + 1, set(kept, peek(0)));
        scope
            .before
            .push(switch_or(within, [case(0, set(kept, -1))], looked));
        scope.demand(slot(kept).is_not(-1), Vec::new());
        Some(slot(kept))
    }

    /// An operation on two values when one of them is bytes or a string,
    /// wherever it is read or written: nothing when none is known to be.
    /// A constant that an instance names is that constant. What another
    /// structure holds is refused here as what this one holds is, by what
    /// is done with it.
    pub(super) fn on_texts(
        &mut self,
        scope: &mut Scope,
        op: BinOp,
        a: &Expr,
        b: &Expr,
    ) -> Option<Num> {
        let construct: fn(&str) -> String = match op {
            BinOp::Eq | BinOp::Ne => |sort| format!("expr/{sort} compared with no constant"),
            BinOp::Lt | BinOp::Le | BinOp::Gt | BinOp::Ge => |sort| format!("expr/order of {sort}"),
            BinOp::Add => |sort| format!("expr/{sort} joined to another"),
            _ => return self.on_text(scope, op, a, b),
        };
        // A constant that is named or made, as it would be written.
        let named = |side: &Expr| match self.text_named(scope, side, ALIASES)? {
            Named::Fixed(fixed) if Fixed::of(side).is_none() => Some(literal(fixed)),
            _ => None,
        };
        // Against what is read: two constants are not compared here.
        let written = match (named(a), named(b)) {
            (Some(a), None) if Fixed::of(b).is_none() => Some((a, b.clone())),
            (None, Some(b)) if Fixed::of(a).is_none() => Some((a.clone(), b)),
            _ => None,
        };
        if let Some((a, b)) = written {
            return Some(self.num(scope, &Expr::Binary(op, Box::new(a), Box::new(b))));
        }
        if let Some(said) = self.side_by_side(scope, op, a, b) {
            return Some(said);
        }
        if let Some(said) = self.on_text(scope, op, a, b) {
            return Some(said);
        }
        let held = |side: &Expr| match side {
            Expr::Member(..) => self.text_held(scope, side),
            _ => None,
        };
        let sort = held(a).or_else(|| held(b))?;
        Some(self.bad(scope, construct(sort)))
    }

    /// Which constant a string that an expression makes is, among those it
    /// is compared with, or 0. Nothing for what is not made in a way that
    /// is known here.
    pub(super) fn which_made(&mut self, scope: &mut Scope, made: &Expr) -> Option<Num> {
        if let Some(fixed) = Fixed::of(made) {
            return Some(self.which_written(scope, &fixed));
        }
        match made {
            Expr::Call(of, name, args) => match (name.as_str(), &args[..]) {
                ("to_s", [Expr::Str(encoding)]) => {
                    let from = |text: &str| {
                        let ways = writings(text, Some(encoding))?;
                        Ok(ways.into_iter().map(Fixed::Bytes).collect())
                    };
                    Some(self.which_from(scope, of, from))
                }
                ("substring", [from, to]) => self.which_part(scope, of, [from, to]),
                _ => None,
            },
            // A method without arguments is written as a member is: of a
            // string, it is the method.
            Expr::Member(of, name) if name == "reverse" && self.is_text(scope, of) => {
                let from = |made: &str| Ok(vec![Fixed::Text(made.chars().rev().collect())]);
                Some(self.which_from(scope, of, from))
            }
            // Of what is neither bytes, a string nor a structure, it is
            // the number written as text.
            Expr::Member(of, name)
                if name == "to_s"
                    && self.text_held(scope, of).is_none()
                    && self.find(scope, of).is_none() =>
            {
                Some(self.which_number(scope, of))
            }
            // Anything else that is asked of bytes or of a string is a
            // number, not a string: said here, or what is asked would be
            // named for it.
            Expr::Member(of, name) if self.asks_text(scope, of) => {
                Some(self.bad(scope, format!("expr/method: {name}")))
            }
            Expr::Binary(BinOp::Add, a, b) => match (Fixed::of(a), Fixed::of(b)) {
                (Some(Fixed::Text(first)), _) => {
                    let rest = |made: &str| Ok(rest_of(made.strip_prefix(&first)));
                    Some(self.which_from(scope, b, rest))
                }
                (_, Some(Fixed::Text(last))) => {
                    let rest = |made: &str| Ok(rest_of(made.strip_suffix(&last)));
                    Some(self.which_from(scope, a, rest))
                }
                _ if self.is_string(scope, a) || self.is_string(scope, b) => {
                    Some(self.which_joined(scope, a, b))
                }
                _ => {
                    let sort = self.text_held(scope, a);
                    let sort = sort.or_else(|| self.text_held(scope, b))?;
                    Some(self.bad(scope, format!("expr/{sort} joined to another")))
                }
            },
            Expr::Interp(parts) => Some(self.which_filled(scope, parts)),
            _ => None,
        }
    }

    /// Which constant a number written as text is: the one that writes
    /// that number as `to_s` does, in decimal, with a `-` before a
    /// negative one and nothing else.
    fn which_number(&mut self, scope: &mut Scope, of: &Expr) -> Num {
        let unlike = |number: &i64| self.constants[*number as usize - 1].sort() != "a string";
        if scope.among.iter().any(unlike) {
            return self.unlike(scope, "a string");
        }
        let among = std::mem::take(&mut scope.among);
        let written = |number: &i64| match &self.constants[*number as usize - 1] {
            Fixed::Text(text) => {
                let value = text.parse::<i128>().ok()?;
                (value.to_string() == *text).then_some((value, *number))
            }
            Fixed::Bytes(_) => None,
        };
        let written: Vec<(i128, i64)> = among.iter().filter_map(written).collect();
        if let Some(which) = self.which_whole(scope, of, &written) {
            scope.among = among;
            return which;
        }
        // Held with a sign: it is none of the others.
        let held = |(value, number): (i128, i64)| Some((i64::try_from(value).ok()?, number));
        let written: Vec<(i64, i64)> = written.into_iter().filter_map(held).collect();
        let mut value = self.num(scope, of);
        scope.among = among;
        // The number is worked out once, whatever it is compared with.
        if written.len() > 1 && !matches!(value, Num::Slot(_) | Num::Const(_)) {
            let kept = scope.borrow();
            scope.before.push(set(kept, value));
            value = slot(kept);
        }
        let is = |(written, number): (i64, i64)| value.clone().is(written) * number;
        sum(written.into_iter().map(is).collect())
    }

    /// Whether an expression is a string: one that is read, written or
    /// made.
    fn is_text(&self, scope: &Scope, expr: &Expr) -> bool {
        match expr {
            Expr::Call(..) | Expr::Binary(BinOp::Add, ..) => true,
            Expr::Member(of, name) if name == "reverse" && self.is_text(scope, of) => true,
            _ => self.text_held(scope, expr) == Some("a string"),
        }
    }

    /// Whether an expression asks something of bytes or of a string.
    fn asks_text(&self, scope: &Scope, expr: &Expr) -> bool {
        match expr {
            Expr::Member(of, _) | Expr::Index(of, _) => self.text_held(scope, of).is_some(),
            _ => false,
        }
    }

    /// Which constant a string written in the description is: its number,
    /// when it is one that something is compared with.
    fn which_written(&mut self, scope: &mut Scope, fixed: &Fixed) -> Num {
        let unlike = |number: &i64| self.constants[*number as usize - 1].sort() != fixed.sort();
        if scope.among.iter().any(unlike) {
            return self.unlike(scope, fixed.sort());
        }
        let known = self.constants.iter().position(|known| known == fixed);
        num(known.map_or(0, |place| place as i64 + 1))
    }

    /// Which constant a made string is, from which constant what it is made
    /// of is: `from` gives, for a constant that the made string may be,
    /// what it may then be made of: nothing when it never is that constant.
    fn which_from(
        &mut self,
        scope: &mut Scope,
        of: &Expr,
        from: impl Fn(&str) -> Result<Vec<Fixed>, String>,
    ) -> Num {
        let among = std::mem::take(&mut scope.among);
        let mut pairs = Vec::new();
        let mut refused = None;
        for number in &among {
            let made = match &self.constants[*number as usize - 1] {
                Fixed::Text(text) => from(text),
                Fixed::Bytes(_) => Err("expr/a string compared with bytes".into()),
            };
            match made {
                Ok(made) => pairs.extend(made.into_iter().map(|of| (self.number_of(of), *number))),
                Err(construct) => refused = Some(construct),
            }
        }
        let which = match (refused, pairs.is_empty()) {
            (Some(construct), _) => self.bad(scope, construct),
            // It is never any of them: what it is made of is not asked.
            (None, true) => num(0),
            (None, false) => self.which(scope, of, pairs.iter().map(|(of, _)| *of).collect()),
        };
        scope.among = among;
        let is = |(of, number): (i64, i64)| which.clone().is(of) * number;
        sum(pairs.into_iter().map(is).collect())
    }

    /// Which constant a part of a string is. The string of another
    /// structure is asked of that structure, when the places are written
    /// out.
    fn which_part(&mut self, scope: &mut Scope, of: &Expr, places: [&Expr; 2]) -> Option<Num> {
        let Some(named) = self.text_named(scope, of, ALIASES) else {
            let written = places.iter().all(|place| matches!(place, Expr::Int(_)));
            let args = places.map(Clone::clone).to_vec();
            let part = |held| Expr::Call(Box::new(held), "substring".into(), args);
            let asked = |held| Expr::Member(Box::new(part(held)), WHICH.into());
            return written.then(|| self.of_held(scope, of, asked)).flatten();
        };
        let text = match &named {
            Named::Fixed(Fixed::Text(text)) => Some(text.clone()),
            Named::Fixed(Fixed::Bytes(_)) => return None,
            Named::Read(place, _) => match self.attr_at(scope.ty, *place).what {
                What::Str { .. } => None,
                _ => return None,
            },
        };
        let unlike = |number: &i64| self.constants[*number as usize - 1].sort() != "a string";
        if scope.among.iter().any(unlike) {
            return Some(self.unlike(scope, "a string"));
        }
        let places = places.map(|place| self.constant(scope.ty, place));
        let [Some(from), Some(to)] = places else {
            let construct = "expr/string: substring between places that are not constants";
            return Some(self.bad(scope, construct));
        };
        let (Ok(from), Ok(to)) = (u32::try_from(from), u32::try_from(to)) else {
            return Some(missing(scope));
        };
        if from > to {
            return Some(missing(scope));
        }
        let (place, of) = match named {
            Named::Read(place, of) => (place, of),
            Named::Fixed(_) => {
                let text = text.unwrap_or_default();
                let part = text.chars().skip(from as usize).take((to - from) as usize);
                return Some(match text.chars().count() < to as usize {
                    true => missing(scope),
                    false => self.which_written(scope, &Fixed::Text(part.collect())),
                });
            }
        };
        if let Err(early) = self.ready(scope, place, of) {
            return Some(early);
        }
        let encoding = self.written_in(scope.ty, place);
        let refused = match counted(encoding.as_deref()) {
            Ok(Counted::Bytes | Counted::Wide(Wide::Utf8)) => {
                let written = |number: &i64| match &self.constants[*number as usize - 1] {
                    Fixed::Text(text) => writings(text, encoding.as_deref()).err(),
                    Fixed::Bytes(_) => None,
                };
                scope.among.iter().find_map(written)
            }
            Ok(_) => {
                let encoding = encoding.unwrap_or_default();
                Some(format!("expr/string: substring in {encoding}"))
            }
            Err(construct) => Some(construct),
        };
        if let Some(construct) = refused {
            return Some(self.bad(scope, construct));
        }
        let mut which = num(0);
        for number in scope.among.clone() {
            which = self.asked_here(scope, place, Measure::Part(from, to, number));
        }
        scope.demand(which.clone().is_not(-1), Vec::new());
        Some(which)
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
        // A structure above, or one that is handed, is asked as one below.
        if let "_parent" | "_root" = anchor(base) {
            return Some(self.outside(scope, &asked(base.clone())));
        }
        if self.takes_whole(scope.ty, anchor(base)) {
            return Some(self.of_parameter(scope, &asked(base.clone())));
        }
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
        let (_, attr) = self.field_held(scope, expr)?;
        text(sort(&attr.what))
    }

    /// The field that an expression names in a structure that it names,
    /// when the field is read once, and the type it stands in.
    pub(super) fn field_held(&self, scope: &Scope, expr: &Expr) -> Option<(usize, &Attr)> {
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
        attr.repeat.is_none().then_some((ty, attr))
    }

    /// The bytes or the string that an expression names, when the type
    /// being written reads them or the description writes them: through
    /// `left` computed instances at most.
    pub(super) fn text_named(&self, scope: &Scope, expr: &Expr, left: usize) -> Option<Named> {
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
            // What is made of what the description writes alone.
            _ => {
                let made = self.written_by(scope, expr, &mut { MAX_PIECES });
                made.map(Named::Fixed)
            }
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
            (_, BEGIN, []) => Asked::Start,
            (_, BYTES, []) => Asked::Size,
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
        let encoding = self.written_in(scope.ty, place);
        let (measure, none) = match asked {
            Asked::Size => (Measure::Size, None),
            Asked::Start => (Measure::Start, None),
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

    /// The encoding of the string that a field reads: its own, or that of
    /// its type.
    fn written_in(&self, ty: usize, place: usize) -> Option<String> {
        match &self.attr_at(ty, place).what {
            What::Str { encoding, .. } => encoding.clone().or_else(|| self.encoding(ty)),
            _ => None,
        }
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
        let asked = self.measures.asked.entry((scope.ty, place)).or_default();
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
            (Fixed::Bytes(_), Asked::Chars | Asked::Number(_) | Asked::Start)
            | (Fixed::Text(_), _) => None,
        };
        known.map_or_else(|| missing(scope), num)
    }

    /// What works out all that the field being written is asked, at the
    /// start of a view that holds its value and nothing else. It does not
    /// move.
    fn measuring(&mut self, scope: &mut Scope) -> Vec<Op> {
        let place = scope.place();
        let Some(asked) = self.measures.asked.get(&(scope.ty, place)) else {
            return Vec::new();
        };
        let mut ops = Vec::new();
        // Each part, with the constants it is compared with.
        let mut parts: Vec<(usize, [u32; 2], Vec<i64>)> = Vec::new();
        for measure in asked {
            let kept = scope.hold(Some(&kept_as(place, *measure)));
            match (*measure, parts.last_mut()) {
                (Measure::Part(from, to, number), Some((_, part, numbers)))
                    if *part == [from, to] =>
                {
                    numbers.push(number);
                }
                (Measure::Part(from, to, number), _) => {
                    parts.push((kept, [from, to], vec![number]));
                }
                (measure, _) => ops.extend(worked_out(measure, kept)),
            }
        }
        if parts.is_empty() {
            return ops;
        }
        let encoding = self.written_in(scope.ty, place);
        let encoding = encoding.as_deref();
        let wide = matches!(counted(encoding), Ok(Counted::Wide(_)));
        for (kept, [from, to], numbers) in parts {
            // Only a constant of as many characters can be the part.
            let written = |number: i64| match &self.constants[number as usize - 1] {
                Fixed::Text(text) if text.chars().count() == (to - from) as usize => {
                    writings(text, encoding).unwrap_or_default()
                }
                _ => Vec::new(),
            };
            let numbered = |number| written(number).into_iter().map(move |way| (way, number));
            let fixed = numbers.into_iter().flat_map(numbered).collect();
            ops.push(part_is(kept, [from, to], wide, fixed));
        }
        ops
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
/// No field has such a name. A part has one name, whatever it is compared
/// with.
fn kept_as(place: usize, measure: Measure) -> String {
    match measure {
        Measure::Part(from, to, _) => format!("{place} Part({from}, {to})"),
        _ => format!("{place} {measure:?}"),
    }
}

/// A constant as a description writes it.
fn literal(fixed: Fixed) -> Expr {
    match fixed {
        Fixed::Text(text) => Expr::Str(text),
        Fixed::Bytes(bytes) => {
            Expr::Array(bytes.iter().map(|byte| Expr::Int((*byte).into())).collect())
        }
    }
}

/// What is left of a constant string, where there is something to be left
/// of.
fn rest_of(text: Option<&str>) -> Vec<Fixed> {
    text.map(|text| Fixed::Text(text.into()))
        .into_iter()
        .collect()
}

/// The sum of numbers, by halves: a plan nests a number only so deep.
pub(super) fn sum(mut terms: Vec<Num>) -> Num {
    while terms.len() > 1 {
        let pair = |pair: &[Num]| pair.iter().cloned().reduce(|a, b| a + b);
        terms = terms.chunks(2).filter_map(pair).collect();
    }
    terms.pop().unwrap_or(num(0))
}

/// What keeps in a slot which of these constants a part of a string is, at
/// the start of a view that is the string: each constant as its bytes and
/// its number. `wide` says that a character may be several bytes, as in
/// UTF-8. It does not move.
fn part_is(kept: usize, [from, to]: [u32; 2], wide: bool, fixed: Vec<(Vec<u8>, i64)>) -> Op {
    let inside = ByteSet::span(0x80, 0xbf);
    let chars = |count: u32| match wide {
        true => times(
            i64::from(count),
            seq([byte(inside.inverted()), bytes(inside)]),
        ),
        false => skip(i64::from(count)),
    };
    // What follows the part does not continue its last character.
    let whole = wide.then(|| not(byte(inside)));
    let is = |(written, number): (Vec<u8>, i64)| {
        let mut is = vec![lit(&written)];
        is.extend(whole.clone());
        is.push(set(kept, number));
        Op::Seq(is)
    };
    let mut which: Vec<Op> = fixed.into_iter().map(is).collect();
    which.push(set(kept, 0));
    let there = seq([chars(from), ahead(chars(to - from)), choice(which)]);
    ahead(choice([there, set(kept, -1)]))
}

/// How the characters of a string in this encoding are counted, or why
/// they are not.
fn counted(encoding: Option<&str>) -> Result<Counted, String> {
    let Some(name) = encoding else {
        return Err("encoding/none for a string that is measured".into());
    };
    let upper = name.to_ascii_uppercase();
    Ok(match Encoding::named(name) {
        Some(Encoding::Utf8) => Counted::Wide(Wide::Utf8),
        Some(Encoding::Utf16Le) => Counted::Wide(Wide::Utf16Le),
        Some(Encoding::Utf16Be) => Counted::Wide(Wide::Utf16Be),
        // One byte for each character, and ASCII as it is.
        Some(encoding) if encoding.is_of_one_byte() => Counted::Bytes,
        _ if matches!(upper.as_str(), "UTF-32LE" | "UTF-32BE") => Counted::Four,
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
        Measure::Start => vec![set(kept, Num::Pos + 1)],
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
        // Written by [`part_is`], with the constants it is compared with.
        Measure::Part(..) => Vec::new(),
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
