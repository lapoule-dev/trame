//! Bytes and strings as values: where they are, whether they were read or
//! made.
//!
//! A plan keeps integers only. A value that is bytes or a string is two of
//! them: one more than the address of its first byte in the stream it is
//! in, or 0 for a value that is not there, and how many bytes it is. What
//! a field reads has them already ([`BEGIN`], [`BYTES`]): nothing is made
//! of it. What an expression makes is written by the plan in a stream of
//! its own ([`Op::Make`]), where the expression is used, and is asked and
//! compared there as what is read is.
//!
//! A string that is made is UTF-8. So is any string whose encoding is not
//! known where it is used, or that is used with one in another encoding:
//! it is then the text that its bytes are, written again ([`IN_UTF8`]).
//! What a field reads in ASCII or in UTF-8 is that already.
//!
//! What is made:
//!
//! - strings joined, or a string with values inside, from the pieces that
//!   are read and written;
//! - a number written in decimal (`to_s`);
//! - bytes read as text, and a string written as bytes, in an encoding
//!   (`to_s`, `to_b`): bytes that are not text there, and a character that
//!   the encoding lacks or writes in several ways, are no match;
//! - a list seen as bytes (`as<bytes>`), from its numbers: one that no byte
//!   holds is no match;
//! - a string reversed, and a part of one (`substring`), counted in
//!   characters: a part that the string does not have whole is no match.
//!
//! A value is made each time it is used, but for the two numbers that say
//! where it is, which are worked out together. One that is made in a loop
//! is made in each round. All the bytes that a run makes are bounded with
//! those that it decodes ([`plan`](crate::plan)).
//!
//! A computed instance is written out where it is named, as one that is a
//! number is. One that asks where the stream stands is worked out once, by
//! what first asks for it where that is reached
//! ([`reached`](super::reached)): its two numbers are kept, and any later
//! one finds them. One whose `if` did not hold has no value to keep, and is
//! asked again.
//!
//! Where Kaitai's documentation says nothing, this is what is taken: a
//! value that was not read, its `if` not holding, can be part of nothing
//! that is made, which is no match.

use crate::encoding::Encoding;
use crate::expr::{self, BinOp, Expr};
use crate::model::{Attr, Instance, InstanceBody, Param, ValueType, What};
use crate::plan::build::{at, case, choice, end, held, lit, make, num, seq, set, slot, switch_or};
use crate::plan::{Change, MAX_CHANGES, Num, Op, Piece};

use super::Lowerer;
use super::cases::once;
use super::casts::{Cast, seen};
use super::characters::{NOT_A_NUMBER, number};
use super::compared::{BEGIN, BYTES, MAX_PIECES};
use super::constants::{Fixed, encoded};
use super::divisions::under;
use super::fields::{named_as, nothing};
use super::instances::circular;
use super::later::IN_THE_END;
use super::once::either;
use super::paths::{WHICH, handed_whole};
use super::reached::{AS_FIRST_ASKED, WHOLE_MOVES, says_where};
use super::scope::{Handed, It, Scope};
use super::strings::{ALIASES, Asked, Named, worked_out};

/// The member of a string that is the same string in UTF-8. No description
/// can write it.
pub(super) const IN_UTF8: &str = "its text in UTF-8";

/// The encoding of a string that is made, by its name.
pub(super) const UTF8: &str = "UTF-8";

/// At how many expressions it is looked to say what one of them is, those
/// that computed instances stand for included.
pub(super) const LOOKS: usize = 2 * MAX_PIECES;

/// Where bytes or a string are: one more than the address of the first
/// byte, or 0 when they are not there, and how many bytes they are.
pub(super) type Place = (Num, Num);

/// What an expression is, as far as the description says it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Sort {
    Bytes,
    Text,
    /// A structure of this type.
    Structure(usize),
    /// An array or a list, by what its elements are.
    Many(Box<Sort>),
    /// A number, or something that nothing here says more of.
    Other,
}

/// What a value is made of, as [`Op::Make`] makes it.
#[derive(Default)]
struct Recipe {
    /// Where it is already, when nothing has to be made.
    place: Option<Place>,
    pieces: Vec<Piece>,
    changes: Vec<Change>,
}

impl Recipe {
    fn of(piece: Piece) -> Recipe {
        Recipe {
            pieces: vec![piece],
            ..Recipe::default()
        }
    }

    /// A value that is somewhere already.
    fn at(place: Place) -> Recipe {
        let piece = held(place.0.clone() - 1, place.1.clone());
        Recipe {
            place: Some(place),
            ..Recipe::of(piece)
        }
    }

    fn changed(mut self, change: Change) -> Recipe {
        self.changes.push(change);
        self.place = None;
        self
    }
}

/// A value that was made for the operation being written, and the last
/// thing that was written for it: as long as that is there, it is made.
pub(super) struct Known {
    value: Expr,
    last: (usize, Op),
    place: Place,
}

impl Known {
    /// Whether what made the value still comes before what is written next.
    fn holds(&self, scope: &Scope) -> bool {
        let (at, op) = &self.last;
        scope.before.get(*at) == Some(op)
    }
}

impl Lowerer<'_> {
    /// What an expression is where it is written.
    pub(super) fn sort_here(&self, scope: &Scope, expr: &Expr) -> Sort {
        let it = (!matches!(scope.it, It::Nothing)).then(|| scope.place());
        self.sort_in(scope.ty, it, expr, &mut { LOOKS })
    }

    /// What an expression is in a type, where nothing was just read.
    pub(super) fn sort_in_type(&self, ty: usize, expr: &Expr) -> Sort {
        self.sort_in(ty, None, expr, &mut { LOOKS })
    }

    /// Whether an expression is bytes or a string, and which.
    pub(super) fn is_value(&self, scope: &Scope, expr: &Expr) -> Option<Sort> {
        let sort = self.sort_here(scope, expr);
        matches!(sort, Sort::Bytes | Sort::Text).then_some(sort)
    }

    /// What an expression is, as a type writes it: `it` is the place of the
    /// field that `_` stands for. Nothing more is said of it once `left`
    /// expressions were looked at.
    pub(super) fn sort_in(
        &self,
        ty: usize,
        it: Option<usize>,
        expr: &Expr,
        left: &mut usize,
    ) -> Sort {
        let Some(less) = left.checked_sub(1) else {
            return Sort::Other;
        };
        *left = less;
        let one = |sort: Sort| Sort::Many(Box::new(sort));
        match expr {
            Expr::Str(_) | Expr::Interp(_) => Sort::Text,
            Expr::Array(items) => match (Fixed::of(expr), items.split_first()) {
                (Some(_), _) => Sort::Bytes,
                (None, Some((first, others))) => {
                    let first = self.sort_in(ty, it, first, left);
                    let mut alike = |item| self.sort_in(ty, it, item, left) == first;
                    let texts = matches!(first, Sort::Bytes | Sort::Text);
                    match !texts || others.iter().all(&mut alike) {
                        true => one(first),
                        false => one(Sort::Other),
                    }
                }
                (None, None) => Sort::Other,
            },
            // Only strings are joined.
            Expr::Binary(BinOp::Add, a, b) => {
                let text = self.sort_in(ty, it, a, left) == Sort::Text
                    || self.sort_in(ty, it, b, left) == Sort::Text;
                if text { Sort::Text } else { Sort::Other }
            }
            Expr::Ternary(_, then, other) => match self.sort_in(ty, it, then, left) {
                Sort::Other => self.sort_in(ty, it, other, left),
                sort => sort,
            },
            Expr::Cast(base, written) => match self.cast(ty, written) {
                Cast::Type(of) => Sort::Structure(of),
                // What it is already: a cast makes nothing of another.
                _ => match (self.sort_in(ty, it, base, left), written.as_str()) {
                    (Sort::Text, "str") => Sort::Text,
                    (Sort::Bytes, "bytes") => Sort::Bytes,
                    _ if self.seen_as_bytes(ty, expr) => Sort::Bytes,
                    _ => Sort::Other,
                },
            },
            Expr::Name(name) => match (name.as_str(), it) {
                ("_", Some(place)) => self.sort_read(ty, self.attr_at(ty, place), true),
                _ => self.sort_named(ty, name, left),
            },
            Expr::Index(array, _) => match self.sort_in(ty, it, array, left) {
                Sort::Many(one) => *one,
                _ => Sort::Other,
            },
            Expr::Member(base, name) => {
                if let Some(of) = seen(name) {
                    return Sort::Structure(of);
                }
                let base = self.sort_in(ty, it, base, left);
                match (base, name.as_str()) {
                    (base, IN_THE_END | AS_FIRST_ASKED) => base,
                    (Sort::Structure(of), name) => self.sort_named(of, name, left),
                    (Sort::Many(one), "first" | "last" | "min" | "max") => *one,
                    (Sort::Text, "reverse" | IN_UTF8) => Sort::Text,
                    (Sort::Other, "to_s") => Sort::Text,
                    _ => Sort::Other,
                }
            }
            Expr::Call(base, name, _) => match (self.sort_in(ty, it, base, left), name.as_str()) {
                (Sort::Text, "substring") => Sort::Text,
                (Sort::Text, "to_b") => Sort::Bytes,
                (Sort::Bytes | Sort::Many(_), "to_s") => Sort::Text,
                _ => Sort::Other,
            },
            _ => Sort::Other,
        }
    }

    /// What a name is in a type: a parameter before a field, a field before
    /// an instance.
    fn sort_named(&self, ty: usize, name: &str, left: &mut usize) -> Sort {
        match name {
            "_root" => return Sort::Structure(self.top(ty)),
            "_parent" => return self.above[ty].map_or(Sort::Other, Sort::Structure),
            _ => {}
        }
        let node = self.nodes[ty].ty;
        if let Some(param) = node.params.iter().find(|param| param.id == name) {
            return self.sort_handed(ty, param);
        }
        let is = |attr: &&Attr| attr.id.as_deref() == Some(name);
        if let Some(attr) = node.seq.iter().find(is) {
            return self.sort_read(ty, attr, false);
        }
        let instance = node.instances.iter().find(|one| one.id == name);
        match instance.map(|one| &one.body) {
            Some(InstanceBody::Read { attr, .. }) => self.sort_read(ty, attr, false),
            Some(InstanceBody::Value { value, .. }) => self.sort_in(ty, None, value, left),
            None => Sort::Other,
        }
    }

    /// What a field reads: `one` for a single element of it.
    fn sort_read(&self, ty: usize, attr: &Attr, one: bool) -> Sort {
        let sort = match named_as(&attr.what) {
            What::Bytes | What::Magic(_) => Sort::Bytes,
            What::Str { .. } => Sort::Text,
            what => self.type_of(ty, what).map_or(Sort::Other, Sort::Structure),
        };
        match attr.repeat.is_some() && !one {
            true => Sort::Many(Box::new(sort)),
            false => sort,
        }
    }

    /// What a parameter is, by the type that it declares, or by what it is
    /// handed when it declares none.
    pub(super) fn sort_handed(&self, ty: usize, param: &Param) -> Sort {
        let one = |of: &ValueType| match of {
            ValueType::Bytes => Sort::Bytes,
            ValueType::Str => Sort::Text,
            ValueType::User(path) => self
                .find_type(ty, path)
                .map_or(Sort::Other, Sort::Structure),
            _ => Sort::Other,
        };
        match &param.ty {
            Some(ValueType::Array(of)) => Sort::Many(Box::new(one(of))),
            Some(ValueType::Any) | None => {
                let is = |other: &Param| other.id == param.id;
                let place = self.nodes[ty].ty.params.iter().position(is);
                let known = place.and_then(|place| self.texts_handed.get(&(ty, place)));
                known.cloned().unwrap_or(Sort::Other)
            }
            Some(of) => one(of),
        }
    }

    /// Whether bytes or a string are worked out by the rule being written,
    /// and not asked of the structure that has them: what is written or
    /// made, whatever it is made of.
    pub(super) fn made_here(&self, scope: &Scope, expr: &Expr) -> bool {
        match expr {
            Expr::Name(name) => self.computed_as(scope, name).is_some(),
            Expr::Member(base, name) if name == IN_UTF8 => {
                self.read_here(scope, base).is_some() || self.made_here(scope, base)
            }
            Expr::Member(base, _) => {
                matches!(self.sort_here(scope, base), Sort::Text | Sort::Other)
                    || self.element_here(scope, expr)
            }
            Expr::Index(..) => self.element_here(scope, expr),
            Expr::Str(_)
            | Expr::Interp(_)
            | Expr::Array(_)
            | Expr::Binary(..)
            | Expr::Ternary(..)
            | Expr::Call(..) => true,
            Expr::Cast(..) => self.seen_as_bytes(scope.ty, expr),
            _ => false,
        }
    }

    /// Whether an expression is a list that it makes, seen as bytes: they
    /// are made of its items.
    fn seen_as_bytes(&self, ty: usize, expr: &Expr) -> bool {
        matches!(expr, Expr::Cast(_, written) if written == "bytes")
            && self.listed_in(ty, expr).is_some()
    }

    /// Whether an expression is the name of a computed instance that is not
    /// its value wherever it is named: that has one only where its `if`
    /// holds, or that names such an instance. What depends on where the
    /// stream is is made, and is no field nor constant by another name.
    pub(super) fn has_its_own(&self, scope: &Scope, expr: &Expr) -> bool {
        let mut expr = expr;
        for _ in 0..=ALIASES {
            let Expr::Name(name) = expr else { break };
            match self.computed_as(scope, name) {
                Some((value, None)) => expr = value,
                Some((_, Some(_))) => return true,
                None => break,
            }
        }
        false
    }

    /// Whether a name is that of a computed instance whose value is worked
    /// out from where the stream is: once, where it is first asked for.
    fn is_kept(&self, scope: &Scope, name: &str) -> bool {
        let computed = self.computed_as(scope, name);
        computed.is_some_and(|(value, cond)| says_where(value) || cond.is_some_and(says_where))
    }

    /// The field that reads bytes or a string, and the type it stands in,
    /// when an expression names one that is asked what it reads.
    pub(super) fn read_here(&self, scope: &Scope, expr: &Expr) -> Option<(usize, &Attr)> {
        if self.has_its_own(scope, expr) {
            return None;
        }
        match self.text_named(scope, expr, ALIASES) {
            Some(Named::Read(place, _)) => Some((scope.ty, self.attr_at(scope.ty, place))),
            Some(Named::Fixed(_)) => None,
            None => self.field_held(scope, expr),
        }
    }

    /// What a member asks of bytes or of a string that the rule being
    /// written makes, or a method given arguments. Nothing for anything
    /// else: what is read is asked where it is read.
    pub(super) fn of_made(
        &mut self,
        scope: &mut Scope,
        base: &Expr,
        name: &str,
        args: &[Expr],
    ) -> Option<Num> {
        let sort = self.is_value(scope, base)?;
        // An element of an array is asked no method that is given arguments:
        // it is asked where it is.
        let element = |own: &Self| own.in_an_element(scope, base) || own.is_an_element(scope, base);
        let here = self.made_here(scope, base) || (!args.is_empty() && element(self));
        if !here || self.of_a_float(scope, base) {
            return None;
        }
        // One that is named is asked as what it stands for, but where it
        // keeps what it was.
        let named = |name: &String| !self.is_kept(scope, name);
        let place_asked = matches!(name, BEGIN | BYTES);
        if !place_asked && matches!(base, Expr::Name(name) if named(name)) {
            return None;
        }
        // A list is asked its numbers without being made.
        if !place_asked && self.seen_as_bytes(scope.ty, base) {
            return None;
        }
        let asked = self.what_asks(scope, sort == Sort::Bytes, name, args)?;
        let place = self.place_of(scope, base);
        Some(self.measured_of(scope, place, asked))
    }

    /// Whether an expression is a float written as text, which is refused
    /// by what a float is asked.
    fn of_a_float(&mut self, scope: &Scope, expr: &Expr) -> bool {
        matches!(expr, Expr::Member(of, name) if name == "to_s" && self.is_float(scope, of))
    }

    /// What is asked of bytes or of a string that a computed instance
    /// names, by a method or by a place: the same asked of what the
    /// instance stands for, as `ask` writes it. Nothing for anything else.
    pub(super) fn of_what_stands(
        &mut self,
        scope: &mut Scope,
        base: &Expr,
        ask: impl Fn(Expr) -> Expr,
    ) -> Option<Num> {
        self.is_value(scope, base)?;
        let Expr::Name(name) = base else {
            return None;
        };
        if self.is_kept(scope, name) {
            return None;
        }
        let (value, cond) = self.computed_as(scope, name)?;
        let asked = ask(value.clone());
        Some(self.expanded(scope, name, &asked, cond))
    }

    /// One byte of bytes, by its place: of those that the rule being
    /// written makes, or at a place that is worked out. Nothing for
    /// anything else: whoever has the bytes says what is at a place that
    /// is written.
    pub(super) fn byte_made(&mut self, scope: &mut Scope, base: &Expr, at: &Expr) -> Option<Num> {
        // The last element is asked it where its array is read.
        let last = |base: &Expr| matches!(base, Expr::Member(_, name) if name == "last");
        let here = |this: &Self| {
            !(last(base) && this.at_written_place(scope, base))
                && (this.made_here(scope, base)
                    || this.of_a_list(scope, base)
                    || this.in_an_element(scope, base)
                    || !handed_whole(base))
        };
        if self.is_value(scope, base)? != Sort::Bytes || (matches!(at, Expr::Int(_)) && !here(self))
        {
            return None;
        }
        // Nor for a list, whose item is found without making bytes of it.
        if self.seen_as_bytes(scope.ty, base) {
            return None;
        }
        let (start, size) = self.place_of(scope, base);
        let at = self.num(scope, at);
        Some(self.byte_within(scope, (start, size), at))
    }

    /// What is asked of a value, from where it is. A string is one in
    /// UTF-8.
    fn measured_of(&mut self, scope: &mut Scope, (start, size): Place, asked: Asked) -> Num {
        let (measure, none) = match asked {
            Asked::Start => return start,
            Asked::Size => return size,
            asked => asked.measure(),
        };
        let kept = scope.borrow();
        let ops = worked_out(measure, kept, Some(Encoding::Utf8));
        let from = start.clone() - 1;
        let looked = at(from.clone(), from + size, Op::Seq(ops));
        scope.demand(start.is_not(0), vec![looked]);
        if let Some(none) = none {
            scope.demand(slot(kept).is_not(none), Vec::new());
        }
        slot(kept)
    }

    /// The number that a string writes in a radix that is not written, or
    /// that is none: both are worked out where the number is asked for. A
    /// radix that is not from 2 to 36 is no match. Nothing for a radix that
    /// the description writes: that number is kept where the string is read.
    pub(super) fn in_radix(&mut self, scope: &mut Scope, base: &Expr, radix: &Expr) -> Option<Num> {
        let written = matches!(self.constant(scope.ty, radix), Some(2..=36));
        if written || self.is_value(scope, base)? != Sort::Text || self.of_a_float(scope, base) {
            return None;
        }
        let (start, size) = self.place_of(scope, base);
        let radix = self.num(scope, radix);
        let radix = once(scope, radix);
        let is_one = radix.clone().at_least(2) & radix.clone().at_most(36);
        let kept = scope.borrow();
        let from = start.clone() - 1;
        let looked = at(
            from.clone(),
            from + size,
            number(Encoding::Utf8, kept, &radix),
        );
        scope.demand(start.is_not(0) & is_one, vec![looked]);
        scope.demand(slot(kept).is_not(NOT_A_NUMBER), Vec::new());
        Some(slot(kept))
    }

    /// Which constant a value is, among those it is compared with, or 0:
    /// looked for where the value is, once it is made. For what has no
    /// shorter way. Nothing for what is neither bytes nor a string.
    pub(super) fn which_there(&mut self, scope: &mut Scope, value: &Expr) -> Option<Num> {
        let sort = said(&self.is_value(scope, value)?);
        let unlike = |number: &i64| self.constants[*number as usize - 1].sort() != sort;
        if scope.among.iter().any(unlike) {
            return Some(self.unlike(scope, sort));
        }
        let among = std::mem::take(&mut scope.among);
        let (start, size) = self.place_of(scope, value);
        let kept = scope.borrow();
        let mut ways = Vec::new();
        for number in &among {
            let bytes = match &self.constants[*number as usize - 1] {
                Fixed::Bytes(bytes) => Ok(bytes.clone()),
                Fixed::Text(text) => encoded(text, Some(UTF8)),
            };
            match bytes {
                Ok(bytes) => ways.push(seq([lit(&bytes), end(), set(kept, *number)])),
                Err(construct) => self.refuse(scope, construct),
            }
        }
        ways.push(set(kept, 0));
        let from = start.clone() - 1;
        let looked = at(from.clone(), from + size, choice(ways));
        let none = case(0, set(kept, 0));
        scope.before.push(switch_or(start, [none], looked));
        scope.among = among;
        Some(slot(kept))
    }

    /// Which constant a computed instance is that has an `if`, none when
    /// that does not hold, or that keeps what it was. Nothing for any other
    /// name.
    pub(super) fn which_under(&mut self, scope: &mut Scope, name: &str) -> Option<Num> {
        if self.is_kept(scope, name) {
            return self.which_there(scope, &Expr::Name(name.to_string()));
        }
        let (value, cond) = self.computed_as(scope, name)?;
        let cond = cond?;
        let among = std::mem::take(&mut scope.among);
        let holds = self.its_if(scope, name, cond);
        scope.among = among;
        let holds = match holds {
            Ok(holds) => once(scope, holds),
            Err(construct) => return Some(self.bad(scope, construct)),
        };
        let which = Expr::Member(Box::new(value.clone()), WHICH.into());
        let which = self.only_when(scope, &holds, |own, scope| {
            own.expanded(scope, name, &which, None)
        });
        Some(under(which, &holds) * holds)
    }

    /// Where bytes or a string are, a string being in UTF-8 there.
    pub(super) fn place_of(&mut self, scope: &mut Scope, expr: &Expr) -> Place {
        let known = |known: &&Known| known.value == *expr && known.holds(scope);
        if let Some(known) = scope.made.iter().find(known) {
            return known.place.clone();
        }
        if let Some(place) = self.just_handed(scope, expr) {
            return place;
        }
        if !self.spend(&scope.at, 1) {
            return nowhere();
        }
        if scope.depth >= expr::MAX_DEPTH {
            let construct = format!("expr/nested more than {} deep", expr::MAX_DEPTH);
            self.refuse(scope, construct);
            return nowhere();
        }
        if scope.home.is_some() {
            let place = self.carried_home(scope, expr, Self::place_of);
            return place.unwrap_or_else(nowhere);
        }
        scope.depth += 1;
        let place = self.placed(scope, expr);
        scope.depth -= 1;
        if let Some(last) = scope.before.last() {
            let last = (scope.before.len() - 1, last.clone());
            let (value, place) = (expr.clone(), place.clone());
            scope.made.push(Known { value, last, place });
        }
        place
    }

    /// Where a value is that depends on where the stream is, when the
    /// structure being read was handed it: it is made once for all that this
    /// is handed.
    fn just_handed(&mut self, scope: &mut Scope, expr: &Expr) -> Option<Place> {
        if scope.handed.is_empty() || !self.may_wander(expr) {
            return None;
        }
        if !self.spend(&scope.at, scope.handed.len()) {
            return None;
        }
        let around = Some(scope.wanders.around());
        let (always, when) = (scope.alone.is_none(), self.when(scope));
        let part = |asked: &str| {
            let asked = member(expr, asked);
            let is = |known: &&Handed| {
                let soon = known.when <= when && (known.always || !always);
                known.around == around && soon && known.value == asked
            };
            let known = scope.handed.iter().find(is)?;
            Some((known.number.clone(), known.sure.clone()))
        };
        let ((start, sure), (size, _)) = (part(BEGIN)?, part(BYTES)?);
        if sure != num(1) {
            scope.demand(sure, Vec::new());
        }
        Some((start, size))
    }

    fn placed(&mut self, scope: &mut Scope, mut expr: &Expr) -> Place {
        while let Expr::Member(of, name) = expr
            && name == IN_UTF8
        {
            expr = of;
        }
        if matches!(expr, Expr::Member(_, name) if name == AS_FIRST_ASKED) {
            self.refuse(scope, WHOLE_MOVES);
            return nowhere();
        }
        if let Some(place) = self.place_of_item(scope, expr, Self::place_of) {
            return place;
        }
        if let Some((place, from)) = self.read_place(scope, expr) {
            let Some(from) = from else {
                return place;
            };
            // What was not read is not there either once it is recoded.
            let mark = scope.mark();
            let start = place.0.clone();
            let recoded = Recipe::at(place).changed(recoded(from, Encoding::Utf8));
            let place = self.made(scope, recoded);
            scope.only(mark, &start);
            return place;
        }
        let written = self.text_named(scope, expr, ALIASES);
        if matches!(written, Some(Named::Fixed(_))) && !self.has_its_own(scope, expr) {
            let recipe = self.recipe(scope, expr);
            return self.made(scope, recipe);
        }
        if !self.made_here(scope, expr) {
            let of = match self.sort_here(scope, expr) {
                Sort::Text => member(expr, IN_UTF8),
                _ => expr.clone(),
            };
            return self.asked_place(scope, &of);
        }
        match expr {
            Expr::Name(name) => self.place_named(scope, name, Self::place_of),
            Expr::Ternary(cond, then, other) => {
                self.place_either(scope, cond, [then, other], Self::place_of)
            }
            _ => {
                let recipe = self.recipe(scope, expr);
                self.made(scope, recipe)
            }
        }
    }

    /// Where one value or the other is, as `place` says it of each: only
    /// the one that the condition chooses is worked out.
    pub(super) fn place_either(
        &mut self,
        scope: &mut Scope,
        cond: &Expr,
        [then, other]: [&Expr; 2],
        place: impl Fn(&mut Self, &mut Scope, &Expr) -> Place,
    ) -> Place {
        let cond = self.num(scope, cond);
        let cond = once(scope, cond);
        let then = self.only_when(scope, &cond, |own, scope| place(own, scope, then));
        let refused = cond.clone().is(0);
        let other = self.only_when(scope, &refused, |own, scope| place(own, scope, other));
        let start = either(cond.clone(), then.0, other.0);
        let size = either(cond, then.1, other.1);
        (once(scope, start), once(scope, size))
    }

    /// Where the value of a computed instance is, as `place` says it of
    /// what it is computed from: nowhere when its `if` does not hold.
    pub(super) fn place_named(
        &mut self,
        scope: &mut Scope,
        name: &str,
        place: impl Fn(&mut Self, &mut Scope, &Expr) -> Place,
    ) -> Place {
        let Some((value, cond)) = self.computed_as(scope, name) else {
            return nowhere();
        };
        if let Some(construct) = circular(&scope.expanding, name) {
            self.refuse(scope, construct);
            return nowhere();
        }
        scope.expanding.push(name.to_string());
        let mark = scope.mark();
        let holds = cond.map(|cond| {
            let holds = self.num(scope, cond);
            once(scope, holds)
        });
        let place = match holds {
            None => place(self, scope, value),
            Some(holds) => {
                let (start, size) =
                    self.only_when(scope, &holds, |own, scope| place(own, scope, value));
                (once(scope, start * holds), size)
            }
        };
        scope.expanding.pop();
        match self.is_kept(scope, name) {
            true => self.kept_from_there(scope, name, place, (mark, cond.is_none())),
            false => place,
        }
    }

    /// Keeps where the value of a computed instance is that depends on where
    /// the stream is: what was written for it since `mark` runs where it is
    /// named, when nothing has given it a value yet. `always` says that it
    /// then has one: that it has no `if`.
    fn kept_from_there(
        &mut self,
        scope: &mut Scope,
        name: &str,
        place: Place,
        (mark, always): ((usize, usize), bool),
    ) -> Place {
        let part = |of: &str| format!("{name}: {of}");
        let start = scope.hold(Some(&part(BEGIN)));
        let size = scope.hold(Some(&part(BYTES)));
        let mut work = scope.before.split_off(mark.0);
        work.extend([set(size, place.1), set(start, place.0)]);
        let made = switch_or(slot(start), [case(0, Op::Seq(work))], nothing());
        scope.before.push(made);
        let is = |one: &Instance| one.id == name;
        let instances = &self.nodes[scope.ty].ty.instances;
        if let Some(index) = instances.iter().position(is) {
            if let Some(construct) = self.made_first(scope, index, always) {
                self.refuse(scope, construct);
            }
            self.asked_again(scope, index);
            if scope.tried || scope.wanders.unused() {
                self.asked_perhaps(scope, index);
            }
        }
        (slot(start), slot(size))
    }

    /// The other of the two numbers of a value that is made, where one of
    /// them was just asked: they are worked out together, and whoever is
    /// handed one is handed the other. Nothing for anything else.
    pub(super) fn beside_it(&self, scope: &Scope, asked: &Expr) -> Option<(Expr, Num)> {
        let Expr::Member(of, name) = asked else {
            return None;
        };
        let known = |known: &&Known| known.value == **of && known.holds(scope);
        let mut made = scope.made.iter().filter(known);
        let (start, size) = made.next().map(|known| known.place.clone())?;
        match name.as_str() {
            BEGIN => Some((member(of, BYTES), size)),
            BYTES => Some((member(of, BEGIN), start)),
            _ => None,
        }
    }

    /// Where a value is, as whoever has it says.
    fn asked_place(&mut self, scope: &mut Scope, of: &Expr) -> Place {
        let start = self.num(scope, &member(of, BEGIN));
        let size = self.num(scope, &member(of, BYTES));
        (start, size)
    }

    /// Where what a field reads is, or an element of an array, and the
    /// encoding to read it in where it is not UTF-8 as it stands. Nothing
    /// for what no field reads.
    fn read_place(&mut self, scope: &mut Scope, expr: &Expr) -> Option<(Place, Option<Encoding>)> {
        let Some((ty, attr)) = self.read_here(scope, expr) else {
            return self.element_place(scope, expr);
        };
        let from = match named_as(&attr.what) {
            What::Magic(fixed) => {
                let written = Recipe::of(Piece::Const(fixed.clone()));
                return Some((self.made(scope, written), None));
            }
            What::Str { encoding, .. } => {
                let encoding = encoding.clone().or_else(|| self.encoding(ty));
                match read_in(encoding.as_deref()) {
                    Ok(Encoding::Ascii | Encoding::Utf8) => None,
                    Ok(from) => Some(from),
                    Err(construct) => {
                        self.refuse(scope, construct);
                        return Some((nowhere(), None));
                    }
                }
            }
            _ => None,
        };
        Some((self.asked_place(scope, expr), from))
    }

    /// What makes bytes or a string: the pieces it is joined from, and what
    /// is changed in them. A string is in UTF-8.
    fn recipe(&mut self, scope: &mut Scope, expr: &Expr) -> Recipe {
        if !self.spend(&scope.at, 1) {
            return Recipe::default();
        }
        if self.has_its_own(scope, expr) {
            return Recipe::at(self.place_of(scope, expr));
        }
        match self.text_named(scope, expr, ALIASES) {
            Some(Named::Fixed(Fixed::Bytes(bytes))) => return Recipe::of(Piece::Const(bytes)),
            Some(Named::Fixed(Fixed::Text(text))) => {
                return Recipe::of(Piece::Const(text.into_bytes()));
            }
            _ => {}
        }
        match expr {
            Expr::Interp(parts) => {
                let mut whole = Recipe::default();
                for part in parts {
                    let part = match self.sort_here(scope, part) {
                        Sort::Text => self.recipe(scope, part),
                        _ => self.in_decimal(scope, part),
                    };
                    self.join(scope, &mut whole, part);
                }
                whole
            }
            Expr::Binary(BinOp::Add, a, b) => {
                let mut whole = Recipe::default();
                for side in [a, b] {
                    let side = self.string_made(scope, side);
                    self.join(scope, &mut whole, side);
                }
                whole
            }
            Expr::Member(of, name) if name == "reverse" => {
                let text = self.string_made(scope, of);
                self.change(scope, text, Change::Reversed)
            }
            Expr::Member(of, name) if name == "to_s" => self.in_decimal(scope, of),
            Expr::Call(of, name, args) => match (name.as_str(), &args[..]) {
                ("substring", [from, to]) => {
                    let text = self.string_made(scope, of);
                    let (from, to) = (self.num(scope, from), self.num(scope, to));
                    self.change(scope, text, Change::Between { from, to })
                }
                ("to_s", [Expr::Str(name)]) => {
                    let bytes = self.bytes_made(scope, of);
                    match read_in(Some(name)) {
                        Ok(from) => self.change(scope, bytes, recoded(from, Encoding::Utf8)),
                        Err(construct) => self.none(scope, construct),
                    }
                }
                ("to_b", [Expr::Str(name)]) => {
                    let text = self.string_made(scope, of);
                    match read_in(Some(name)) {
                        // It is that already.
                        Ok(Encoding::Utf8) => text,
                        Ok(to) => self.change(scope, text, recoded(Encoding::Utf8, to)),
                        Err(construct) => self.none(scope, construct),
                    }
                }
                ("to_s" | "to_b", [_]) => self.none(
                    scope,
                    format!("expr/{name} in an encoding that is not written"),
                ),
                _ => self.none(scope, format!("expr/method: {name}")),
            },
            Expr::Cast(..) if self.seen_as_bytes(scope.ty, expr) => self.bytes_made(scope, expr),
            _ => match self.read_place(scope, expr) {
                Some((place, from)) => {
                    let read = Recipe::at(place);
                    match from {
                        Some(from) => self.change(scope, read, recoded(from, Encoding::Utf8)),
                        None => read,
                    }
                }
                None => Recipe::at(self.place_of(scope, expr)),
            },
        }
    }

    /// What makes a string, or a refusal of what is none.
    fn string_made(&mut self, scope: &mut Scope, expr: &Expr) -> Recipe {
        match self.sort_here(scope, expr) {
            Sort::Text => self.recipe(scope, expr),
            sort => self.none(
                scope,
                format!("expr/{} where a string is taken", said(&sort)),
            ),
        }
    }

    /// What makes bytes that are then read as text: bytes, or a list of
    /// numbers that are each worked out, and no match where one is no byte.
    fn bytes_made(&mut self, scope: &mut Scope, expr: &Expr) -> Recipe {
        match self.listed(scope, expr) {
            Some(items) => self.numbered(scope, &items).unwrap_or_else(|| {
                let list = "expr/bytes made of a list of more than";
                self.none(scope, format!("{list} {MAX_PIECES} pieces"))
            }),
            None => match self.sort_here(scope, expr) {
                Sort::Bytes => self.recipe(scope, expr),
                sort => self.none(scope, format!("expr/{} where bytes are taken", said(&sort))),
            },
        }
    }

    /// What makes bytes of numbers that are each one of them. Nothing when
    /// that is in more pieces than a plan makes a value of.
    fn numbered(&mut self, scope: &mut Scope, items: &[Expr]) -> Option<Recipe> {
        let mut pieces = Vec::new();
        for item in items {
            match (self.num(scope, item), pieces.last_mut()) {
                (Num::Const(byte @ 0..=255), Some(Piece::Const(bytes))) => bytes.push(byte as u8),
                (Num::Const(byte @ 0..=255), _) => pieces.push(Piece::Const(vec![byte as u8])),
                (item, _) => pieces.push(Piece::Byte(item)),
            }
            if pieces.len() > MAX_PIECES {
                return None;
            }
        }
        Some(Recipe {
            pieces,
            ..Recipe::default()
        })
    }

    /// Makes bytes of numbers that are each one of them, and says where they
    /// are.
    pub(super) fn bytes_among(&mut self, scope: &mut Scope, items: &[Expr]) -> Option<Place> {
        let recipe = self.numbered(scope, items)?;
        Some(self.made(scope, recipe))
    }

    /// A number as `to_s` writes it.
    fn in_decimal(&mut self, scope: &mut Scope, of: &Expr) -> Recipe {
        let sort = self.sort_here(scope, of);
        if sort != Sort::Other {
            return self.none(scope, format!("expr/{} written as a number", said(&sort)));
        }
        let (value, negative) = self.number_to_write(scope, of);
        let written = |signed| Piece::Decimal {
            value: value.clone(),
            signed,
        };
        let Some(negative) = negative else {
            return Recipe::of(written(true));
        };
        if let Num::Const(negative) = negative {
            return Recipe::of(written(negative != 0));
        }
        // Read with a sign where it is below zero, and without one
        // otherwise.
        let kept = (scope.borrow(), scope.borrow());
        let make = |signed| make([written(signed)], [], kept.0, kept.1);
        let either = switch_or(negative, [case(0, make(false))], make(true));
        scope.before.push(either);
        let piece = held(slot(kept.0), slot(kept.1));
        Recipe::of(piece)
    }

    /// Joins what makes a string to what comes before it.
    fn join(&mut self, scope: &mut Scope, whole: &mut Recipe, next: Recipe) {
        let next = match next.changes.is_empty() {
            true => next,
            false => Recipe::at(self.made(scope, next)),
        };
        whole.pieces.extend(next.pieces);
        whole.place = None;
        if whole.pieces.len() > MAX_PIECES {
            let construct = format!("expr/a string joined from more than {MAX_PIECES} pieces");
            *whole = self.none(scope, construct);
        }
    }

    /// Changes what is made: in a stream of its own once there are as many
    /// changes as are made at once.
    fn change(&mut self, scope: &mut Scope, recipe: Recipe, change: Change) -> Recipe {
        let recipe = match recipe.changes.len() < MAX_CHANGES {
            true => recipe,
            false => Recipe::at(self.made(scope, recipe)),
        };
        recipe.changed(change)
    }

    /// Writes what makes a value before the operation being written, and
    /// says where it will be. What cannot be made is no match.
    fn made(&mut self, scope: &mut Scope, recipe: Recipe) -> Place {
        if let Some(place) = recipe.place {
            return place;
        }
        let (start, size) = (scope.borrow(), scope.borrow());
        let made = make(recipe.pieces, recipe.changes, start, size);
        let there = set(start, slot(start) + 1);
        scope.attempt(seq([made, there]), [set(start, 0), set(size, 0)]);
        (slot(start), slot(size))
    }

    /// Where a string is in UTF-8, or nowhere when it is no text in its
    /// encoding: for one that nobody may ask for.
    pub(super) fn in_utf8_or_nowhere(
        &mut self,
        scope: &mut Scope,
        place: Place,
        from: Encoding,
    ) -> Place {
        let (start, size) = (scope.borrow(), scope.borrow());
        let recipe = Recipe::at(place).changed(recoded(from, Encoding::Utf8));
        let made = make(recipe.pieces, recipe.changes, start, size);
        let there = set(start, slot(start) + 1);
        let none = seq([set(start, 0), set(size, 0)]);
        scope.before.push(choice([seq([made, there]), none]));
        (slot(start), slot(size))
    }

    /// Refuses a construct where a value was to be made.
    fn none(&mut self, scope: &Scope, construct: impl Into<String>) -> Recipe {
        self.refuse(scope, construct);
        Recipe::default()
    }
}

/// A value that is nowhere.
pub(super) fn nowhere() -> Place {
    (num(0), num(0))
}

/// This member of a value.
fn member(of: &Expr, name: &str) -> Expr {
    Expr::Member(Box::new(of.clone()), name.into())
}

fn recoded(from: Encoding, to: Encoding) -> Change {
    Change::Encoding { from, to }
}

/// The encoding of a string that is made or recoded, or why it is not.
pub(super) fn read_in(name: Option<&str>) -> Result<Encoding, String> {
    let name = name.ok_or("encoding/none for a string that is compared")?;
    Encoding::named(name).ok_or_else(|| format!("encoding/{name}"))
}

/// How a refusal names what an expression is.
pub(super) fn said(sort: &Sort) -> &'static str {
    match sort {
        Sort::Bytes => "bytes",
        Sort::Text => "a string",
        Sort::Structure(_) => "a structure",
        Sort::Many(_) => "an array",
        Sort::Other => "a number",
    }
}
