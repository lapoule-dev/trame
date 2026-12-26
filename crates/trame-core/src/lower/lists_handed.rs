//! What a function is handed that is more than a number: bytes, a string,
//! a stream, a structure, or a list, of numbers, of those, or of other lists.
//!
//! What an expression is, Kaitai tells from the description alone, and so
//! does this module ([`Held`]): from where the function is named, through
//! the computed instances and the structures that the expression goes by.
//!
//! - A list is bytes when each item is a number of one byte: one written
//!   from 0 to 255, a `u1` or an `s1` that is read, handed or seen as one, or
//!   one of bytes. A number of bits, and what is worked out of others, is
//!   none, whatever it may be. A list seen as an array (`as<u1[]>`) is one.
//! - The items of a list are of one sort, and so are the two sides of a
//!   condition: Kaitai refuses any other. Integers beside floats are
//!   floats.
//!
//! - A stream is one where a plan may read in it (`streams`): `_io`, that of
//!   another structure, a parameter that is one, and a computed instance
//!   that is one. What says where it stands says so here (`_io.pos`), and is
//!   refused where that is.
//!
//! - A structure is one whatever its type: a field, an element of an array, a
//!   parameter, `_parent`, `_root`, and a computed instance that is one.
//!
//! A plan has no list. What it hands is a chain of records that it makes
//! ([`Op::Make`]), one for each element, each saying where the one before is:
//!
//! - The chain of a list that an expression makes is made where the
//!   function is named, each item being worked out in turn.
//! - An array that is read makes a record as each element is, and keeps where
//!   the last one is in a slot, 0 for an array that is not read: its `if`
//!   not holding. Only one that is handed does, which is known the next
//!   time everything is written. The array of another structure is asked of
//!   that structure, as its size is.
//! - A stream is a record made where the function is named: where it starts,
//!   how many bytes it has, and where it stands.
//! - A structure is its place among the fields that the run recorded
//!   ([`TREE`]), which only the rule that reads it knows, where it starts:
//!   it is asked of that rule as any other value of the structure is. The
//!   place is 0 for one that was not read. The data is put together where
//!   the function is called ([`Trees`](crate::plan::Trees)).
//! - An element of an array of structures is one of the chain of that array,
//!   counted from the last: nothing reads it again.
//!
//! What was recorded by a rule that reads ahead is dropped once it has, and
//! so is what an element that is read again recorded: no place that such a
//! rule gives back is of use. What the function is handed then is not what it
//! was the first time either. So an array of which an element would be read
//! again for a structure inside it, or for a value of a type that hands
//! structures, is written down as it is read (`noted`): each element then
//! gives its places and its values once. A rule that reads itself ahead does
//! not call the functions that it hands structures to ([`super::not_called`]).
//! A structure that is read later than it is named, and a value that such a
//! rule cannot have without calling them, are refused by name.
//!
//! While an array is read, a function is handed the elements that were read
//! before: Kaitai adds each to the array as it is read.

use std::collections::BTreeSet;

use crate::encoding::Encoding;
use crate::expr::{self, Expr};
use crate::model::{Attr, InstanceBody, Number, Repeat, Type, ValueType, What};
use crate::plan::build::{num, record, set, slot};
use crate::plan::{Each, Held, MAX_LISTS, Num, NumOp, Op};

use super::Lowerer;
use super::arrays::{Array, Pick, Stage};
use super::cases::once;
use super::casts::Cast;
use super::compared::MAX_PIECES;
use super::fields::{named_as, sort};
use super::floats::{Nature, worked};
use super::functions::LEVELS;
use super::later::IN_THE_END;
use super::names::Found;
use super::once::either;
use super::paths::{PAST_START, THERE, chain};
use super::refusals::NOT_YET;
use super::scope::Scope;
use super::sides::{computed, under};
use super::strings::Measure;
use super::text::read;
use super::unsigned::{read_unsigned, signs_apart};
use super::values::{Place, Sort, nowhere, read_in};

/// The member of what a function is handed that says where it is: for a
/// list, one that only the rule which has it knows. No description can
/// write it.
pub(super) const HANDED: &str = "where it is handed";
/// The same of a list of integers that stands beside one of floats: each is
/// handed as the nearest float.
pub(super) const AS_FLOATS: &str = "where it is handed as floats";

/// The member of a structure that is one more than its place among the
/// fields that the run recorded, or 0 when it was not read. No description
/// can write it.
pub(super) const TREE: &str = "what is read of it";

/// How many expressions are looked at to say what one is, the items of
/// lists and what computed instances stand for included.
const LOOKS: usize = 1 << 14;

/// What is refused, as the argument that it is.
const LONG: &str = "made of more expressions than are looked at";
const DEEP: &str = "a list inside more others than a plan hands";
const EITHER: &str = "bytes or a string";
const EMPTY: &str = "an empty list";
const SEVERAL: &str = "of several sorts";
/// A list whose items are something else than what a plan hands.
const UNSAID: &str = "a list of what is not said";

/// A structure whose rule would give its place back when nothing recorded is
/// at that place any more: that rule reads ahead, or reads an element again
/// of an array that is not written down.
pub(super) const DROPPED: &str = "expr/a structure that is read later or read again, handed";

/// What a function made of the data of another structure would be asked of a
/// structure that reads itself ahead, or of such an element.
const HANDS: &str = "expr/a value of what hands a structure to a function, read ahead or again";

/// What may still be looked at to say what an expression is.
struct Looks {
    /// Expressions, wherever they stand.
    left: usize,
    /// Those inside one another.
    levels: usize,
}

impl Looks {
    /// Takes this many expressions, when they are left.
    fn take(&mut self, count: usize) -> bool {
        let left = self.left.checked_sub(count);
        self.left = left.unwrap_or(0);
        left.is_some()
    }
}

/// The name under which a rule keeps where the chain of the array at a
/// place is, or that of the floats nearest to its integers. No field has
/// such a name.
fn kept_as(place: usize, floats: bool) -> String {
    format!("{place} handed{}", if floats { " as floats" } else { "" })
}

/// An integer.
const NUMBER: Held = Held {
    lists: 0,
    each: Each::Int,
};

/// A stream.
const STREAM: Held = Held {
    lists: 0,
    each: Each::Stream,
};

/// A structure.
const STRUCTURE: Held = Held {
    lists: 0,
    each: Each::Tree,
};

/// What one value or the other is, or the reason why they are nothing that
/// is handed.
fn alike(one: Held, other: Held) -> Result<Held, &'static str> {
    let each = match (one.each, other.each) {
        _ if one.lists != other.lists => return Err(SEVERAL),
        (one, other) if one == other => one,
        (Each::Int, Each::Float) | (Each::Float, Each::Int) => Each::Float,
        (Each::Bytes, Each::Str) | (Each::Str, Each::Bytes) => return Err(EITHER),
        _ => return Err(SEVERAL),
    };
    Ok(Held { each, ..one })
}

/// Whether a member of an array, of a list or of bytes is an element of it.
fn is_element(name: &str) -> bool {
    matches!(name, "first" | "last" | "min" | "max")
}

/// Whether a number is an integer of one byte, which has no byte order.
fn is_a_byte(number: Number) -> bool {
    matches!(number, Number::Exact(prim) if prim.size() == 1)
}

/// The field of a type that is read by this name, or the instance that is.
fn read_by<'a>(ty: &'a Type, name: &str) -> Option<&'a Attr> {
    let field = ty.seq.iter().find(|attr| attr.id.as_deref() == Some(name));
    field.or_else(|| {
        let instance = ty.instances.iter().find(|one| one.id == name)?;
        match &instance.body {
            InstanceBody::Read { attr, .. } => Some(attr),
            InstanceBody::Value { .. } => None,
        }
    })
}

/// The first and the second number of what is handed, from where it is and
/// how much of it there is: bytes stand one before, and a list that is
/// nowhere has less than no element.
fn numbers(of: Held, (start, size): Place) -> (Num, Num) {
    match of.lists {
        // A structure is where it is.
        0 if of.each == Each::Tree => (start, size),
        0 => (start - 1, size),
        // Every bit of a number below zero, whatever the size is.
        _ => (start.clone(), size | (num(0) - start.is(0))),
    }
}

impl Lowerer<'_> {
    /// What an expression is that a type hands, or how a refusal names it.
    pub(super) fn held_as(&mut self, ty: usize, expr: &Expr) -> Result<Held, &'static str> {
        let mut looks = Looks {
            left: LOOKS,
            levels: LEVELS,
        };
        self.looked_as(ty, expr, &mut looks)
    }

    fn looked_as(
        &mut self,
        ty: usize,
        expr: &Expr,
        looks: &mut Looks,
    ) -> Result<Held, &'static str> {
        if !looks.take(1) {
            return Err(LONG);
        }
        // It is more than the lowering goes through to work one out: the
        // number that it would be is then refused by name.
        if looks.levels == 0 {
            return Ok(NUMBER);
        }
        looks.levels -= 1;
        let found = self.look_as(ty, expr, looks);
        looks.levels += 1;
        found
    }

    fn look_as(&mut self, ty: usize, expr: &Expr, looks: &mut Looks) -> Result<Held, &'static str> {
        if self.is_one_stream(ty, expr) {
            return Ok(STREAM);
        }
        match expr {
            Expr::Ternary(_, then, other) => {
                let then = self.looked_as(ty, then, looks)?;
                return alike(then, self.looked_as(ty, other, looks)?);
            }
            _ if let Some(items) = self.listed_in(ty, expr) => {
                return self.list_as(ty, expr, &items, looks);
            }
            Expr::Name(name) if let Some((value, _)) = computed(self.nodes[ty].ty, name) => {
                return self.looked_as(ty, value, looks);
            }
            Expr::Index(of, _) => return self.one_of_as(ty, of, looks),
            Expr::Member(of, name) => match self.structure_named(ty, of) {
                Some(of) => return self.looked_as(of, &Expr::Name(name.clone()), looks),
                None if is_element(name) => return self.one_of_as(ty, of, looks),
                None => {}
            },
            _ => {}
        }
        let one = |each| Ok(Held { lists: 0, each });
        let many = |each| Ok(Held { lists: 1, each });
        let mut array = false;
        match self.sort_in_type(ty, expr) {
            Sort::Bytes => return one(Each::Bytes),
            Sort::Text => return one(Each::Str),
            Sort::Structure(_) => return Ok(STRUCTURE),
            Sort::Many(of) => match *of {
                Sort::Bytes => return many(Each::Bytes),
                Sort::Text => return many(Each::Str),
                Sort::Structure(_) => return many(Each::Tree),
                Sort::Many(_) | Sort::Other => array = true,
            },
            Sort::Other => {}
        }
        match self.nature_in(ty, expr) {
            Nature::Float => return one(Each::Float),
            Nature::Floats => return many(Each::Float),
            _ => {}
        }
        if self.is_any(ty, expr) {
            return if array {
                many(Each::Tree)
            } else {
                Ok(STRUCTURE)
            };
        }
        let condition = match array {
            true => self.condition_in(ty, expr, LEVELS),
            false => self.condition(ty, expr, LEVELS),
        };
        let each = if condition { Each::Bool } else { Each::Int };
        if array { many(each) } else { one(each) }
    }

    /// Whether a name is that of a structure of a type that is not said, or
    /// chosen as the file is read, or of an array of those.
    fn is_any(&self, ty: usize, expr: &Expr) -> bool {
        // What holds a type that several read, or the structure of that.
        let above = |name: &&str| matches!(*name, "_parent" | "_root");
        if chain(expr).is_some_and(|names| names.iter().all(above)) {
            return true;
        }
        let Expr::Name(name) = expr else {
            return false;
        };
        let ty = self.nodes[ty].ty;
        if let Some(param) = ty.params.iter().find(|param| param.id == *name) {
            let one = match &param.ty {
                Some(ValueType::Array(one)) => Some(&**one),
                one => one.as_ref(),
            };
            return matches!(one, Some(ValueType::Struct));
        }
        read_by(ty, name).is_some_and(|attr| sort(&attr.what) == Some("a structure"))
    }

    /// What the items of a list make of it.
    fn list_as(
        &mut self,
        ty: usize,
        list: &Expr,
        items: &[Expr],
        looks: &mut Looks,
    ) -> Result<Held, &'static str> {
        if !looks.take(items.len()) {
            return Err(LONG);
        }
        let bytes = match self.seen_as(ty, list) {
            Some(written) => written == "bytes",
            None if items.is_empty() => return Err(EMPTY),
            None => (items.iter()).all(|item| self.is_one_byte(ty, item, looks)),
        };
        let mut all = None;
        for item in items {
            let one = self.looked_as(ty, item, looks)?;
            all = Some(all.map_or(Ok(one), |all| alike(all, one))?);
        }
        if bytes {
            return Ok(Held {
                lists: 0,
                each: Each::Bytes,
            });
        }
        let all = match all {
            Some(all) => all,
            None => self.none_of(ty, list)?,
        };
        match all.lists {
            MAX_LISTS.. => Err(DEEP),
            lists => Ok(Held {
                lists: lists + 1,
                ..all
            }),
        }
    }

    /// What the items would be of a list that has none: only one that is
    /// seen as an array says it.
    fn none_of(&self, ty: usize, list: &Expr) -> Result<Held, &'static str> {
        let seen_as = self.seen_as(ty, list);
        let of = seen_as.and_then(|of| of.strip_suffix("[]")).ok_or(EMPTY)?;
        let each = match self.cast(ty, of) {
            Cast::Condition => Each::Bool,
            Cast::Integer { .. } => Each::Int,
            Cast::Float { .. } => Each::Float,
            Cast::Other(of) => match of.as_str() {
                "a string" => Each::Str,
                "bytes" => Each::Bytes,
                "struct" => Each::Tree,
                "io" => Each::Stream,
                _ => return Err(UNSAID),
            },
            Cast::Type(_) => Each::Tree,
            _ => return Err(UNSAID),
        };
        Ok(Held { lists: 0, each })
    }

    /// What an element is of an array, of a list or of bytes.
    fn one_of_as(&mut self, ty: usize, of: &Expr, looks: &mut Looks) -> Result<Held, &'static str> {
        match self.looked_as(ty, of, looks) {
            // Of a list that is one or another, a cast says what each item is.
            Ok(Held { lists: 0, .. }) if self.seen_as(ty, of).is_some() => {
                Ok(self.none_of(ty, of).unwrap_or(NUMBER))
            }
            Ok(Held { lists: 0, .. }) => Ok(NUMBER),
            Ok(Held { lists, each }) => Ok(Held {
                lists: lists - 1,
                each,
            }),
            Err(why) => Err(why),
        }
    }

    /// Whether an expression is a number of one byte, as the description
    /// says it.
    fn is_one_byte(&mut self, ty: usize, expr: &Expr, looks: &mut Looks) -> bool {
        self.bytes_looked(looks, |own, looks| own.look_one_byte(ty, expr, looks))
    }

    /// The same of each element, of an array, of a list or of bytes.
    fn has_one_byte_each(&mut self, ty: usize, of: &Expr, looks: &mut Looks) -> bool {
        self.bytes_looked(looks, |own, looks| own.look_one_byte_each(ty, of, looks))
    }

    /// Whether what is looked at one level further holds, which it does not
    /// once no more is looked at.
    fn bytes_looked(
        &mut self,
        looks: &mut Looks,
        holds: impl FnOnce(&mut Self, &mut Looks) -> bool,
    ) -> bool {
        if !looks.take(1) || looks.levels == 0 {
            return false;
        }
        looks.levels -= 1;
        let holds = holds(self, looks);
        looks.levels += 1;
        holds
    }

    fn look_one_byte(&mut self, ty: usize, expr: &Expr, looks: &mut Looks) -> bool {
        match expr {
            Expr::Int(value) => (0..=255).contains(value),
            Expr::Ternary(_, then, other) => {
                self.is_one_byte(ty, then, looks) && self.is_one_byte(ty, other, looks)
            }
            Expr::Cast(_, written) => matches!(written.as_str(), "u1" | "s1"),
            Expr::Name(name) => match computed(self.nodes[ty].ty, name) {
                Some((value, _)) => self.is_one_byte(ty, value, looks),
                None => self.reads_one_byte(ty, name, false),
            },
            Expr::Index(of, _) => self.has_one_byte_each(ty, of, looks),
            Expr::Member(of, name) => match self.structure_named(ty, of) {
                Some(of) => self.is_one_byte(of, &Expr::Name(name.clone()), looks),
                None => is_element(name) && self.has_one_byte_each(ty, of, looks),
            },
            _ => false,
        }
    }

    fn look_one_byte_each(&mut self, ty: usize, of: &Expr, looks: &mut Looks) -> bool {
        if self.sort_in_type(ty, of) == Sort::Bytes {
            return true;
        }
        if let Some(items) = self.listed_in(ty, of) {
            let taken = looks.take(items.len());
            return taken && items.iter().all(|item| self.is_one_byte(ty, item, looks));
        }
        match of {
            Expr::Ternary(_, then, other) => {
                self.has_one_byte_each(ty, then, looks) && self.has_one_byte_each(ty, other, looks)
            }
            Expr::Name(name) => match computed(self.nodes[ty].ty, name) {
                Some((value, _)) => self.has_one_byte_each(ty, value, looks),
                None => self.reads_one_byte(ty, name, true),
            },
            Expr::Member(of, name) => match self.structure_named(ty, of) {
                Some(of) => self.has_one_byte_each(of, &Expr::Name(name.clone()), looks),
                None => false,
            },
            _ => false,
        }
    }

    /// Whether a type reads a number of one byte by this name, or is handed
    /// one, or an array of them. One of an enum is a value of that enum.
    fn reads_one_byte(&self, ty: usize, name: &str, array: bool) -> bool {
        let ty = self.nodes[ty].ty;
        if let Some(param) = ty.params.iter().find(|param| param.id == name) {
            let one = match (&param.ty, array) {
                (Some(ValueType::Array(one)), true) => Some(&**one),
                (one, false) => one.as_ref(),
                _ => None,
            };
            let one = matches!(one, Some(ValueType::Number(number)) if is_a_byte(*number));
            return one && param.enum_name.is_none();
        }
        read_by(ty, name).is_some_and(|attr| {
            let one = matches!(&attr.what, What::Number(number) if is_a_byte(*number));
            one && attr.enum_name.is_none() && attr.repeat.is_some() == array
        })
    }

    /// The two numbers that say what a function is handed, or an element of
    /// a list: its value and nothing, or where it is.
    pub(super) fn numbers_of(&mut self, scope: &mut Scope, expr: &Expr, of: Held) -> (Num, Num) {
        match (of.lists, of.each) {
            (0, Each::Int | Each::Bool) => (self.num(scope, expr), num(0)),
            (0, Each::Float) => (self.real(scope, expr), num(0)),
            (0, Each::Stream) => (self.stream_told(scope, expr), num(0)),
            _ => {
                let place = self.placed_as(scope, expr, of);
                numbers(of, place)
            }
        }
    }

    /// Where the record is that says a stream: it is made here. The stream
    /// of a structure that was not read starts at an address that no byte
    /// has, and so does the record of what may not be worked out.
    fn stream_told(&mut self, scope: &mut Scope, io: &Expr) -> Num {
        let mut of = |member: &str| {
            let member = Expr::Member(Box::new(io.clone()), member.into());
            self.num(scope, &member)
        };
        let (past, size, pos) = (of(PAST_START), of("size"), of("pos"));
        let (at, count) = (scope.borrow(), scope.borrow());
        scope.before.push(set(at, past - 1));
        scope.attempt(record(at, (size, pos), count), [set(at, -1)]);
        slot(at)
    }

    /// Where bytes, a string or a list are that a function is handed, 0 when
    /// they are nowhere, and how many bytes or elements they are.
    fn placed_as(&mut self, scope: &mut Scope, expr: &Expr, of: Held) -> Place {
        if !self.spend(&scope.at, 1) {
            return nowhere();
        }
        if scope.depth >= expr::MAX_DEPTH {
            let construct = format!("expr/nested more than {} deep", expr::MAX_DEPTH);
            self.refuse(scope, construct);
            return nowhere();
        }
        if scope.home.is_some() {
            let stands =
                |own: &mut Self, scope: &mut Scope, expr: &Expr| own.placed_as(scope, expr, of);
            let place = self.carried_home(scope, expr, stands);
            return place.unwrap_or_else(nowhere);
        }
        scope.depth += 1;
        let place = self.standing(scope, expr, of);
        scope.depth -= 1;
        place
    }

    fn standing(&mut self, scope: &mut Scope, expr: &Expr, of: Held) -> Place {
        let stands =
            |own: &mut Self, scope: &mut Scope, expr: &Expr| own.placed_as(scope, expr, of);
        if self.is_value(scope, expr).is_some() {
            return self.place_of(scope, expr);
        }
        match expr {
            Expr::Ternary(cond, then, other) => {
                return self.place_either(scope, cond, [then, other], stands);
            }
            Expr::Name(name) if self.computed_as(scope, name).is_some() => {
                return self.place_named(scope, name, stands);
            }
            _ => {}
        }
        if let Some(items) = self.listed(scope, expr) {
            if of.lists > 0 {
                return self.chained(scope, &items, of);
            }
            return self.bytes_among(scope, &items).unwrap_or_else(|| {
                let list = "expr/bytes made of a list of more than";
                self.refuse(scope, format!("{list} {MAX_PIECES} pieces"));
                nowhere()
            });
        }
        if let Some(place) = self.place_of_item(scope, expr, stands) {
            return place;
        }
        if let Some(place) = self.item_stands(scope, expr, of) {
            return place;
        }
        if of == STRUCTURE {
            return self.tree_stands(scope, expr);
        }
        let floats = self.held_as(scope.ty, expr) != Ok(of);
        let size = Expr::Member(Box::new(expr.clone()), "size".into());
        if let Some(Found::Array(array @ Array { of: None, .. })) = self.find(scope, expr) {
            let start = self.chain_kept(scope, &array, floats);
            return (start, self.num(scope, &size));
        }
        let start = if floats { AS_FLOATS } else { HANDED };
        let start = self.num(scope, &Expr::Member(Box::new(expr.clone()), start.into()));
        let start = once(scope, start);
        // One that is not there has no size, which is no fault until it is
        // handed.
        let there = start.clone().is_not(0);
        let size = self.only_when(scope, &there, |own, scope| own.num(scope, &size));
        (start, once(scope, size))
    }

    /// Where a structure is that no list written out has: its place, or the
    /// chain of the array that it is an element of and how far it is from
    /// the end of it.
    fn tree_stands(&mut self, scope: &mut Scope, expr: &Expr) -> Place {
        let first = Expr::Int(0);
        let (array, index) = match expr {
            // It is the same data whatever it is seen as.
            Expr::Cast(of, _) => return self.placed_as(scope, of, STRUCTURE),
            Expr::Index(array, index) => (array, Some(&**index)),
            Expr::Member(array, name) if self.structure_named(scope.ty, array).is_none() => {
                match name.as_str() {
                    "first" => (array, Some(&first)),
                    "last" => (array, None),
                    _ => {
                        return (
                            self.bad(scope, format!("expr/array: {name} of structures")),
                            num(0),
                        );
                    }
                }
            }
            _ => {
                let place = Expr::Member(Box::new(expr.clone()), TREE.into());
                return (self.num(scope, &place), num(0));
            }
        };
        let of = Held {
            lists: 1,
            ..STRUCTURE
        };
        let (last, size) = self.placed_as(scope, array, of);
        let index = index.map(|index| self.num(scope, index));
        let index = index.unwrap_or(size.clone() - 1);
        let index = once(scope, index);
        let there = num(0).at_most(index.clone()) & index.clone().below(size.clone());
        let there = once(scope, there & last.clone().is_not(0));
        (last * there.clone(), (size - index) * there)
    }

    /// The place of the structure that a field of this type reads, which is
    /// of one of several types: that of the type it was read as.
    pub(super) fn chosen_place(&mut self, scope: &mut Scope, field: usize) -> Num {
        let What::Switch(choice) = &self.attr_at(scope.ty, field).what else {
            unreachable!("a field of several types");
        };
        let types = choice.cases.iter().map(|(_, what)| what);
        let types: BTreeSet<_> = types
            .filter_map(|what| self.type_of(scope.ty, what))
            .collect();
        self.changed |= self.told_apart.insert((scope.ty, field));
        let kind = slot(scope.kind(field));
        let mut place = num(0);
        for ty in types {
            if !self.spend(&scope.at, 1) {
                break;
            }
            let code = self.code(scope.ty, field, ty).expect("the type of a case");
            let one = self.kept_of(scope, field, (ty, Expr::Name(TREE.into())));
            place = once(scope, place + one * kind.clone().is(code));
        }
        place
    }

    /// The place of the structure that the rule being written reads. Asking
    /// for it is what makes the rule keep it, the next time everything is
    /// written: it is known where the rule starts.
    pub(super) fn own_place(&mut self, scope: &mut Scope) -> Num {
        let kept = (scope.ty, TREE.to_string());
        self.changed |= self.kept.insert(kept);
        slot(scope.hold(Some(&TREE.to_string())))
    }

    /// Keeps that place, in a rule that is asked for it, before all that it
    /// reads.
    pub(super) fn own_place_kept(&mut self, scope: &mut Scope, body: Op) -> Op {
        match self.kept.contains(&(scope.ty, TREE.to_string())) {
            true => {
                let kept = scope.hold(Some(&TREE.to_string()));
                Op::Seq(vec![set(kept, Num::Found + 1), body])
            }
            false => body,
        }
    }

    /// Whether a value of a type is where structures are.
    fn is_place(&mut self, ty: usize, value: &Expr) -> bool {
        match value {
            Expr::Name(name) => name == TREE,
            Expr::Member(_, name) if name == TREE => true,
            Expr::Member(of, name) if name == HANDED => self
                .held_as(ty, of)
                .is_ok_and(|held| held.each == Each::Tree),
            Expr::Member(of, name) if matches!(name.as_str(), THERE | IN_THE_END) => {
                self.is_place(ty, of)
            }
            _ => false,
        }
    }

    /// Why a value of a type cannot be had by reading that type again, when
    /// that is for what a function is handed.
    pub(super) fn not_read_for(&mut self, ty: usize, value: &Expr) -> Option<&'static str> {
        if self.is_place(ty, value) {
            return Some(DROPPED);
        }
        self.hands_structures(ty).then_some(HANDS)
    }

    /// The same for a rule that reads itself ahead: functions are not called
    /// then where nothing needs what they make ([`super::not_called`]).
    pub(super) fn not_read_ahead_for(&mut self, ty: usize, value: &Expr) -> Option<&'static str> {
        let construct = self.not_read_for(ty, value)?;
        let hands = construct == HANDS && !self.may_change(ty, value);
        (!(hands && self.gives_without_calling(ty))).then_some(construct)
    }

    /// The types of the structures that a type may read.
    pub(super) fn structures_in(&self, ty: usize) -> Vec<usize> {
        let all = read(self.nodes[ty].ty).into_iter();
        all.filter_map(|(what, _)| self.structure_of(ty, what))
            .collect()
    }

    /// Whether a type hands a structure to a function, or reads one that
    /// does, as far as was seen.
    fn hands_structures(&self, ty: usize) -> bool {
        let hand = &self.not_called.hand;
        if hand.is_empty() {
            return false;
        }
        let (mut left, mut seen) = (vec![ty], BTreeSet::from([ty]));
        while let Some(ty) = left.pop() {
            if hand.range((ty, 0)..=(ty, usize::MAX)).next().is_some() {
                return true;
            }
            let more = self.structures_in(ty).into_iter();
            left.extend(more.filter(|ty| seen.insert(*ty)));
        }
        false
    }

    /// Notes that a field of a type hands a structure to a function, or
    /// several.
    pub(super) fn hands_trees(&mut self, field: (usize, usize), of: Held) {
        if of.each == Each::Tree {
            self.changed |= self.not_called.hand.insert(field);
        }
    }

    /// Where an item of a list of lists is. Nothing for anything else.
    fn item_stands(&mut self, scope: &mut Scope, expr: &Expr, of: Held) -> Option<Place> {
        let (list, pick) = match expr {
            Expr::Index(list, at) => (list, Pick::At(at)),
            Expr::Member(list, name) if name == "first" => (list, Pick::First),
            Expr::Member(list, name) if name == "last" => (list, Pick::Last),
            _ => return None,
        };
        let place = match pick {
            Pick::At(at) => Some(at),
            Pick::First | Pick::Last => None,
        };
        let items = self.listed_for(scope, list, place)?;
        let at = match pick {
            Pick::First => Some(0),
            Pick::Last => items.len().checked_sub(1),
            Pick::At(at) => match self.constant(scope.ty, at) {
                Some(at) => usize::try_from(at).ok(),
                None => {
                    let stands = |own: &mut Self, scope: &mut Scope, expr: &Expr| {
                        own.placed_as(scope, expr, of)
                    };
                    return Some(self.place_at(scope, &items, at, stands));
                }
            },
        };
        let Some((at, item)) = at.and_then(|at| Some((at, items.get(at)?))) else {
            scope.demand(num(0), Vec::new());
            return Some(nowhere());
        };
        self.build(scope, &items, Some(at));
        Some(self.placed_as(scope, item, of))
    }

    /// Whether an item of a list is itself a list, an array or a structure.
    pub(super) fn holds_others(&mut self, scope: &Scope, item: &Expr) -> bool {
        if let Expr::Array(_) = item {
            return true;
        }
        let mut looks = Looks {
            left: LOOKS,
            levels: LEVELS,
        };
        let held = self.looked_as(scope.ty, item, &mut looks);
        self.spend(&scope.at, LOOKS - looks.left);
        match held {
            Ok(held) => held.lists > 0 || held.each == Each::Tree,
            Err(is) => matches!(is, UNSAID | DEEP),
        }
    }

    /// Whether what holds others is an element of a list, or computed by
    /// another structure: not a name of this one, nor what is read.
    fn is_made(&mut self, ty: usize, list: &Expr) -> bool {
        match list {
            Expr::Index(..) => true,
            Expr::Member(of, name) => (self.structure_named(ty, of))
                .is_none_or(|of| computed(self.nodes[of].ty, name).is_some()),
            _ => false,
        }
    }

    /// Works out what an item of a list needs that holds others
    /// ([`holds_others`](Self::holds_others)), as Kaitai does where it is
    /// named: the items of a list, only on the side that a condition
    /// chooses, and nothing of one whose `if` does not hold. What is read
    /// has nothing to be worked out, but an element of an array has to be
    /// there.
    pub(super) fn built_inside(&mut self, scope: &mut Scope, list: &Expr) {
        let built = |own: &mut Self, scope: &mut Scope, list: &Expr| {
            own.built_inside(scope, list);
            nowhere()
        };
        if !self.spend(&scope.at, 1) {
            return;
        }
        if scope.depth >= expr::MAX_DEPTH {
            let construct = format!("expr/nested more than {} deep", expr::MAX_DEPTH);
            self.refuse(scope, construct);
            return;
        }
        if scope.home.is_some() {
            self.carried_home(scope, list, built);
            return;
        }
        scope.depth += 1;
        let since = scope.busy.len();
        match list {
            Expr::Ternary(cond, then, other) => {
                self.place_either(scope, cond, [then, other], built);
            }
            Expr::Name(name) if self.computed_as(scope, name).is_some() => {
                self.place_named(scope, name, built);
            }
            _ if let Some(items) = self.listed(scope, list) => self.build(scope, &items, None),
            // Of another structure, or an element of a list of lists.
            _ if self.is_made(scope.ty, list) => match self.held_as(scope.ty, list) {
                Ok(of) if of.each != Each::Tree => {
                    self.placed_as(scope, list, of);
                }
                // Structures are where they were read: only that they are is asked.
                _ => self.elements_there(scope, list),
            },
            _ => self.elements_there(scope, list),
        }
        // The slots of one item are free for the next: a rule has few.
        scope.give_back(since, &[]);
        scope.depth -= 1;
    }

    /// Demands each element that an expression goes by, from the first: an
    /// array that has no such element is no match.
    fn elements_there(&mut self, scope: &mut Scope, expr: &Expr) {
        let Some(of) = under(expr) else {
            return;
        };
        let items = self.listed(scope, of);
        match &items {
            Some(items) => self.build(scope, items, None),
            None => self.elements_there(scope, of),
        }
        let at = match expr {
            Expr::Index(_, at) => Some(at),
            Expr::Member(_, name) if matches!(name.as_str(), "first" | "last") => None,
            _ => return,
        };
        let count = match (items, self.find(scope, of)) {
            (Some(items), _) => num(items.len() as i64),
            (None, Some(Found::Array(_))) => {
                self.num(scope, &Expr::Member(Box::new(of.clone()), "size".into()))
            }
            _ => return,
        };
        let there = match at {
            None => count.above(0),
            Some(at) => {
                let at = self.num(scope, at);
                let at = once(scope, at);
                at.clone().at_least(0) & count.above(at)
            }
        };
        scope.demand(there, Vec::new());
    }

    /// Where what a member [`HANDED`] or [`AS_FLOATS`] is asked of is, when
    /// it is the rule being written that has it: what it computes, or an
    /// array that it reads.
    pub(super) fn stands_here(
        &mut self,
        scope: &mut Scope,
        expr: &Expr,
        name: &str,
    ) -> Option<Num> {
        let here = match expr {
            Expr::Name(name) if self.computed_as(scope, name).is_some() => true,
            Expr::Ternary(..) => true,
            _ => {
                let found = self.find(scope, expr);
                self.listed(scope, expr).is_some()
                    || matches!(found, Some(Found::Array(Array { of: None, .. })))
            }
        };
        here.then(|| match self.held_as(scope.ty, expr) {
            Ok(mut of) => {
                if name == AS_FLOATS {
                    of.each = Each::Float;
                }
                self.placed_as(scope, expr, of).0
            }
            Err(is) => self.bad(scope, format!("expr/{is} handed")),
        })
    }

    /// Makes the chain of a list that an expression makes, and says where
    /// its last record is.
    fn chained(&mut self, scope: &mut Scope, items: &[Expr], of: Held) -> Place {
        let of = Held {
            lists: of.lists - 1,
            ..of
        };
        let (last, size) = (scope.borrow(), scope.borrow());
        scope.before.push(set(last, 1));
        for item in items {
            if !self.spend(&scope.at, 1) {
                break;
            }
            let since = scope.busy.len();
            let element = self.numbers_of(scope, item, of);
            scope.attempt(record(last, element, size), [set(last, 0)]);
            // The slots of one item are free for the next: a rule has few.
            scope.give_back(since, &[]);
        }
        (slot(last), num(items.len() as i64))
    }

    /// Where the chain of an array of this type is. Asking for it is what
    /// makes the array make it, the next time everything is written.
    fn chain_kept(&mut self, scope: &mut Scope, array: &Array, floats: bool) -> Num {
        let attr = self.attr_at(array.owner, array.field);
        // A round that fails has made what a round that counts would.
        if let Some(Repeat::Many { .. }) = attr.repeat {
            return self.bad(scope, "expr/an array of as many as read, handed");
        }
        let stage = match self.arrive(scope, array) {
            Some(Stage::Again) => {
                let construct = "expr/the array it is in, handed while an element is read again";
                return self.bad_again(scope, construct);
            }
            stage => stage,
        };
        // Asked for later, it is the array read to its end.
        let late = match stage {
            None => true,
            Some(Stage::Past) => false,
            Some(_) => self.in_the_end(scope),
        };
        if late {
            return match self.later(scope) {
                Some(later) => later,
                None => self.bad(scope, NOT_YET),
            };
        }
        match sort(&attr.what) {
            Some("bytes" | "a string") => {
                for measure in [Measure::Start, Measure::Size] {
                    self.asked_here(scope, array.field, measure);
                }
            }
            Some("a structure") => {
                self.given_as(scope, array.field, Expr::Name(TREE.into()));
            }
            _ => {
                let element = self.name_at(array.owner, array.field).to_string();
                self.changed |= self.kept.insert((scope.ty, element));
            }
        }
        // The slot is known before the array fills it: an element may ask.
        let kept_as = kept_as(array.field, floats);
        let last = scope.hold(Some(&kept_as));
        self.changed |= self.kept.insert((scope.ty, kept_as));
        slot(last)
    }

    /// Whether the array being read makes a chain of its elements, and the
    /// slot that says where that is.
    fn chain_here(&self, scope: &mut Scope, floats: bool) -> Option<usize> {
        let kept_as = kept_as(scope.place(), floats);
        let asked = self.kept.contains(&(scope.ty, kept_as.clone()));
        asked.then(|| scope.hold(Some(&kept_as)))
    }

    /// What says that the array to be read is there, before its first
    /// element: a chain of none.
    pub(super) fn chain_started(&mut self, scope: &mut Scope, ops: &mut Vec<Op>) {
        for floats in [false, true] {
            ops.extend(self.chain_here(scope, floats).map(|last| set(last, 1)));
        }
    }

    /// The float that is nearest to the integer that was just read into a
    /// slot.
    fn nearest_read(&mut self, scope: &mut Scope, value: usize) -> Num {
        let place = scope.place();
        let what = &self.attr_at(scope.ty, place).what;
        let float = |with| worked(with, slot(value), num(0));
        if signs_apart(what) {
            self.changed |= self.told_apart.insert((scope.ty, place));
            let unsigned = slot(scope.kind(place));
            return either(unsigned, float(NumOp::FromUnsigned), float(NumOp::FromInt));
        }
        float(match read_unsigned(what) {
            true => NumOp::FromUnsigned,
            false => NumOp::FromInt,
        })
    }

    /// What adds the element that was just read to the chain of its array,
    /// `value` being the slot of the number that it is.
    pub(super) fn chained_as_read(
        &mut self,
        scope: &mut Scope,
        value: Option<usize>,
        ops: &mut Vec<Op>,
    ) {
        if let (Some(value), Some(last)) = (value, self.chain_here(scope, true)) {
            let float = self.nearest_read(scope, value);
            let size = scope.borrow();
            ops.push(record(last, (float, num(0)), size));
        }
        let Some(last) = self.chain_here(scope, false) else {
            return;
        };
        let outer = std::mem::take(&mut scope.before);
        let place = scope.place();
        let element = match (value, named_as(&self.attr_at(scope.ty, place).what)) {
            (Some(value), _) => (slot(value), num(0)),
            (None, what) if sort(what) == Some("a structure") => {
                let kept = self.given_as(scope, place, Expr::Name(TREE.into()));
                (kept, num(0))
            }
            (None, What::Magic(fixed)) => {
                let size = fixed.len() as i64;
                (Num::Pos - size, num(size))
            }
            (None, what) => {
                let start = self.asked_here(scope, place, Measure::Start);
                let size = self.asked_here(scope, place, Measure::Size);
                let encoding = match what {
                    What::Str { encoding, .. } => {
                        let encoding = encoding.clone().or_else(|| self.encoding(scope.ty));
                        Some(read_in(encoding.as_deref()))
                    }
                    _ => None,
                };
                let (start, size) = match encoding {
                    None | Some(Ok(Encoding::Ascii | Encoding::Utf8)) => (start, size),
                    // One that is no text is nowhere, and so is the list.
                    Some(Ok(from)) => self.in_utf8_or_nowhere(scope, (start, size), from),
                    Some(Err(construct)) => {
                        self.refuse(scope, construct);
                        nowhere()
                    }
                };
                (start - 1, size)
            }
        };
        let size = scope.borrow();
        ops.append(&mut scope.before);
        ops.push(record(last, element, size));
        scope.before = outer;
    }
}
