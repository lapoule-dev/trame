//! Arrays: where one starts, how many elements it has, and its elements.
//!
//! A plan has no memory for the elements of an array. One that an expression
//! names is found in the slots that a repetition has just filled, or is read
//! again from its bytes, from the place where the array starts: at once
//! when every element takes as many bytes, and after those before it
//! otherwise.

use std::collections::BTreeSet;

use crate::expr::{BinOp, Expr};
use crate::model::{Attr, Endian, InstanceBody, Repeat, What};
use crate::plan::build::{ahead, at, num, set, slot, times};
use crate::plan::{Num, Op};

use super::bits::in_bits;
use super::casts::seen;
use super::fields::sort;
use super::floats::widened;
use super::handed_arrays::Handed;
use super::names::Found;
use super::numbers::reads_here;
use super::params::MOVING;
use super::paths::{
    END, PLACE, START, WHICH, anchor, handed_whole, members, named_in, of_io, past_its_stream,
    strip, there,
};
use super::refusals::{AGAIN_INSIDE, NEVER, NOT_YET, UNNAMED};
use super::rules::MAX_KEPT;
use super::scope::{Frame, It, Scope};
use super::skipped::SKIPPED;
use super::unplaced::said;
use super::unsigned::{HIGH, high_beside, is_high, signs_apart};
use super::wandering::ELSEWHERE;
use super::{Asked, Lowerer};

/// How many elements may be read again to read one again, itself included.
///
/// What an element is asked for may ask for others, and where it is may be
/// said by others: each is written where it is asked for, and a structure
/// that takes two elements of an array whose elements take two of another
/// reads twice as many at each step. The slots of the numbers of those
/// inside are used again, so the bound on what a rule keeps
/// ([`MAX_KEPT`]) does not stop them. This one lets through what that one
/// would if each had a slot of its own.
pub const MAX_AGAIN: usize = 32;

const _: () = assert!(MAX_AGAIN >= MAX_KEPT);

/// An array that an expression names.
#[derive(Clone)]
pub(super) struct Array {
    /// The type that has it, and its place in the sequence of that type.
    pub(super) owner: usize,
    pub(super) field: usize,
    /// The structure that holds it, as the expression names it. `None` for
    /// the one the expression stands in.
    pub(super) of: Option<Expr>,
    /// How it is named where it is one that the type is handed.
    pub(super) handed: Option<Handed>,
}

/// Which element of an array.
pub(super) enum Pick<'e> {
    At(&'e Expr),
    First,
    Last,
}

impl Pick<'_> {
    /// The place of the element in the array that is named so.
    pub(super) fn index(&self, array: &Expr) -> Expr {
        match self {
            Pick::At(index) => (*index).clone(),
            Pick::First => Expr::Int(0),
            Pick::Last => {
                let size = Box::new(named_in(Some(array.clone()), "size"));
                Expr::Binary(BinOp::Sub, size, Box::new(Expr::Int(1)))
            }
        }
    }
}

/// Where the elements of an array are, seen from an expression.
#[derive(Clone, Copy, PartialEq)]
pub(super) enum Stage {
    /// They are being read again: those before this one are known.
    Again,
    /// They are being read, and this one is not read yet.
    Before,
    /// They are being read, and this one was just read.
    After,
    /// They were all read.
    Past,
}

/// An element being read again.
pub(super) struct Again {
    pub(super) owner: usize,
    pub(super) field: usize,
    pub(super) of: Option<Expr>,
    /// The slot of its number, or of each value its structure gives back.
    pub(super) number: Option<usize>,
    pub(super) members: Vec<(Asked, usize)>,
    /// The slots of where it starts, one more than the address, and of how
    /// many bytes it is, when it is bytes or a string.
    pub(super) held: Option<[usize; 2]>,
    /// The slot that says which type was read, for a choice of types.
    pub(super) kind: Option<usize>,
    /// The size of the stream of the type that has the array, where it is
    /// read in another and what it is read with asks for that.
    pub(super) whole: Option<Num>,
    /// Whether it depends on the element before it.
    pub(super) chained: bool,
    /// The types that its reading is written to call so far.
    pub(super) called: Vec<usize>,
    /// Whether one of them was asked for more of the element before once it
    /// was written: it does not give that.
    pub(super) missed: bool,
}

impl Again {
    /// The slot of a value that the structure of the element gives back.
    pub(super) fn member(&self, value: &Asked) -> Option<usize> {
        let known = |(of, _): &&(Asked, usize)| of == value;
        self.members.iter().find(known).map(|(_, kept)| *kept)
    }
}

impl<'a> Lowerer<'a> {
    /// Says how the elements of the array being written are counted: by a
    /// number that is already there, or in the slot it gives.
    pub(super) fn counter(&mut self, scope: &mut Scope, attr: &Attr, count: &Num) -> Option<usize> {
        let stays = match count {
            Num::Const(_) => true,
            Num::Slot(kept) => !scope.busy.contains(kept),
            _ => false,
        };
        let times = matches!(attr.repeat, Some(Repeat::Times(_)));
        if times && stays && attr.cond.is_none() {
            scope.counts.insert(scope.place(), count.clone());
            return None;
        }
        let kept = match scope.counts.get(&scope.place()) {
            Some(Num::Slot(kept)) => *kept,
            _ => scope.take(),
        };
        scope.counts.insert(scope.place(), slot(kept));
        Some(kept)
    }

    /// An array as the expression names it.
    pub(super) fn array_as(&self, array: &Array) -> Expr {
        match &array.handed {
            Some(handed) => handed.named.clone(),
            None => named_in(array.of.clone(), self.name_at(array.owner, array.field)),
        }
    }

    /// A number that a field of another place names, worked out here: for
    /// an element that is read again.
    pub(super) fn at_home(&mut self, scope: &mut Scope, expr: &Expr) -> Num {
        let value = self.carried_home(scope, expr, |lowerer, scope, expr| lowerer.num(scope, expr));
        value.unwrap_or(num(0))
    }

    /// What `with` makes of an expression, once it is written as the type
    /// that reads the element again writes it and names are looked up
    /// there. What that type cannot write is refused, and gives nothing.
    pub(super) fn carried_home<T>(
        &mut self,
        scope: &mut Scope,
        expr: &Expr,
        with: impl FnOnce(&mut Self, &mut Scope, &Expr) -> T,
    ) -> Option<T> {
        let (of, mut frame) = scope.home.take().expect("an element read again");
        let owner = scope.ty;
        scope.swap(&mut frame);
        let written = match &of {
            None => Some(expr.clone()),
            Some(of) => self.rebased(scope, owner, of, expr),
        };
        // It runs where the element is, not before the field being written.
        let ahead = std::mem::replace(&mut scope.ahead, false);
        let value = match written {
            Some(written) => Some(with(self, scope, &written)),
            None => {
                self.bad_again(scope, UNNAMED);
                None
            }
        };
        scope.ahead = ahead;
        scope.swap(&mut frame);
        scope.home = Some((of, frame));
        value
    }

    /// The array an expression takes an element of, which element, and what
    /// it asks of that element. The last such element of a chain.
    pub(super) fn pick<'e>(
        &self,
        scope: &Scope,
        mut expr: &'e Expr,
    ) -> Option<(&'e Expr, Pick<'e>, Vec<&'e str>)> {
        let mut rest = Vec::new();
        loop {
            match expr {
                Expr::Index(base, index) => {
                    rest.reverse();
                    return Some((base, Pick::At(index), rest));
                }
                Expr::Member(base, name) => {
                    let pick = match name.as_str() {
                        "first" => Some(Pick::First),
                        "last" => Some(Pick::Last),
                        _ => None,
                    };
                    if let Some(pick) = pick
                        && let Some(Found::Array(_)) = self.find(scope, base)
                    {
                        rest.reverse();
                        return Some((base, pick, rest));
                    }
                    rest.push(name.as_str());
                    expr = base;
                }
                _ => return None,
            }
        }
    }

    /// Where the elements of an array are at this point of the writing.
    pub(super) fn stage(&self, scope: &Scope, array: &Array) -> Option<Stage> {
        if let Some(again) = &scope.again
            && (again.owner, again.field) == (array.owner, array.field)
            && again.of == array.of
        {
            return Some(Stage::Again);
        }
        if array.of.is_some() {
            return Some(Stage::Past);
        }
        if array.field == scope.place() && scope.index.is_some() {
            return Some(match scope.added {
                true => Stage::After,
                false => Stage::Before,
            });
        }
        let after = self.nodes[scope.ty].ty.seq.len();
        let read = match array.field.checked_sub(after) {
            // One that the run says when it is read is by whoever arrives.
            Some(instance) => scope.done.contains(&instance) || scope.is_once(instance),
            None => array.field < scope.read,
        };
        read.then_some(Stage::Past)
    }

    /// The same, once an instance that is not read yet is read before the
    /// field being written.
    pub(super) fn arrive(&mut self, scope: &mut Scope, array: &Array) -> Option<Stage> {
        let after = self.nodes[scope.ty].ty.seq.len();
        let known = self.stage(scope, array);
        if let (None | Some(Stage::Past), None, Some(instance)) =
            (known, &array.of, array.field.checked_sub(after))
        {
            self.reach(scope, instance);
        }
        self.stage(scope, array)
    }

    /// Whether an expression names the array whose element is being read
    /// again.
    pub(super) fn found_again(&self, scope: &Scope, expr: &Expr) -> bool {
        scope.again.is_some()
            && match self.find(scope, expr) {
                Some(Found::Array(array)) => self.stage(scope, &array) == Some(Stage::Again),
                _ => false,
            }
    }

    /// Where an array of this type starts or how many elements it has.
    /// Asking for it is what makes the array keep it, the next time
    /// everything is written.
    pub(super) fn part(&mut self, scope: &mut Scope, field: usize, name: &str) -> Num {
        let owner = scope.ty;
        let here = Array {
            owner,
            field,
            of: None,
            handed: None,
        };
        let Some(stage) = self.arrive(scope, &here) else {
            return match self.later(scope) {
                Some(later) => later,
                None => self.bad(scope, NOT_YET),
            };
        };
        let key = (scope.ty, field);
        if name == PLACE {
            self.changed |= self.placed.insert(key);
            return scope.places.get(&field).map_or(num(0), |kept| slot(*kept));
        }
        // Asked for later, it is how many there are in the end, not so far.
        if let Stage::Before | Stage::After = stage
            && self.in_the_end(scope)
        {
            return self.count_in_the_end(scope, field);
        }
        if stage != Stage::Past {
            self.is_so_far(scope);
        }
        match stage {
            _ if self.skips(owner, field) => self.taken(scope, field),
            Stage::Again | Stage::Before => self.name(scope, "_index"),
            Stage::After => self.name(scope, "_index") + 1,
            Stage::Past => {
                self.changed |= self.counted.insert(key);
                scope.counts.get(&field).cloned().unwrap_or(num(0))
            }
        }
    }

    /// How many elements the array being read has in the end, for a rule
    /// that asks for it later: the count it is read with when that is
    /// said before the first element, and what the run ahead finds
    /// otherwise.
    fn count_in_the_end(&mut self, scope: &mut Scope, field: usize) -> Num {
        let attr = self.attr_at(scope.ty, field);
        let said = match (&attr.repeat, &attr.cond) {
            (Some(Repeat::Times(count)), None) if !self.skips(scope.ty, field) => Some(count),
            _ => None,
        };
        // The count is worked out again: the same, unless it depends on
        // where it is worked out.
        let around = self.looking();
        let count = said.map(|count| self.num(scope, count));
        let late = self.found_late(around);
        match count {
            Some(count) if !late && !reads_here(&count) => count,
            _ => self.later(scope).unwrap_or(num(0)),
        }
    }

    /// A number of one element of an array.
    pub(super) fn element_of(&mut self, scope: &mut Scope, whole: &Expr) -> Num {
        let Some((base, pick, mut rest)) = self.pick(scope, whole) else {
            unreachable!("an element of an array");
        };
        // A list that an expression makes is no array that is read.
        let place = match pick {
            Pick::At(index) => Some(index),
            Pick::First | Pick::Last => None,
        };
        if let Some(items) = self.listed_for(scope, base, place) {
            return self.element_listed(scope, &items, &pick, &rest);
        }
        let fixed = matches!(pick, Pick::First | Pick::Last)
            || matches!(pick, Pick::At(index) if matches!(index, Expr::Int(_)));
        let array = match self.find(scope, base) {
            Some(Found::Array(array)) => array,
            // The structure above may know what is not known here.
            _ if fixed && handed_whole(base) && matches!(anchor(base), "_parent" | "_root") => {
                return self.outside(scope, whole);
            }
            _ if handed_whole(base)
                && self.takes_whole(scope.ty, anchor(base))
                && place.is_none_or(|at| self.is_known_outside(scope.ty, at)) =>
            {
                return self.of_parameter(scope, whole);
            }
            _ => {
                if let Some(value) = self.of_named_choice(scope, whole) {
                    return value;
                }
                // So may a structure that a field holds.
                let held = (fixed && handed_whole(base)).then(|| self.held_by(scope, whole));
                if let Some(value) = held.flatten() {
                    return value;
                }
                if let Some(array) = self.array_handed(scope, base, &pick) {
                    array
                } else if let Some(value) = self.inside_element(scope, whole) {
                    return value;
                } else {
                    let construct = self.no_element(scope, base);
                    return self.bad(scope, construct);
                }
            }
        };
        let attr = self.attr_at(array.owner, array.field);
        // What the element is asked for, and as what it is seen.
        let cast = rest.first().and_then(|name| seen(name));
        if cast.is_some_and(|cast| !self.reads(array.owner, array.field, cast)) {
            return self.bad(scope, NEVER);
        }
        let asked = &rest[usize::from(cast.is_some())..];
        let structure = self.type_of(array.owner, &attr.what).is_some();
        let one = cast.is_some() || structure || matches!(attr.what, What::User { .. });
        let mut of_holder = None;
        // Whether it is asked for what a number has above its 64 low bits.
        let high = asked == [HIGH] && signs_apart(&attr.what);
        match (self.not_kept(scope, &attr.what), one, asked) {
            (None, _, [] | ["to_i"]) => {}
            _ if high => {}
            (None, _, [WHICH]) => return self.unlike(scope, "a number"),
            (None, _, [name, ..]) => return self.bad(scope, format!("expr/method: {name}")),
            (Some(sort), true, []) => {
                return self.bad(scope, format!("expr/{sort} as a value"));
            }
            (_, true, [WHICH]) => return self.unlike(scope, "a structure"),
            (_, true, names) if past_its_stream(names) => {
                match self.where_one_stands(&array, &rest) {
                    Ok(Some(names)) => rest = names,
                    Ok(None) => of_holder = rest.last().copied(),
                    Err(construct) => return self.bad(scope, construct),
                }
            }
            (_, true, _) => {}
            (Some("a structure"), ..) => {
                return self.bad(scope, "expr/field of a choice of types");
            }
            (Some("bytes" | "a string"), _, [WHICH]) => {
                return self.which_element(scope, &array, &pick);
            }
            (Some(sort), ..) => return self.bad(scope, format!("expr/element that is {sort}")),
        }
        let member =
            (high || !rest.is_empty() && sort(&attr.what).is_some()).then(|| members(&rest));
        let Some(stage) = self.arrive(scope, &array) else {
            return match self.later(scope) {
                Some(later) => later,
                None => self.bad(scope, NOT_YET),
            };
        };
        // Asked for later, an element is one of the array read to its end.
        if let Stage::Before | Stage::After = stage
            && self.in_the_end(scope)
        {
            return self.later(scope).unwrap_or(num(0));
        }
        if let Some(name) = of_holder {
            if array.handed.is_some() {
                return self.bad(scope, MOVING);
            }
            return self.stream_of_one(scope, &array, &pick, name);
        }
        // The round before is not the element before where it may add none.
        let skips = self.skips(array.owner, array.field);
        let before = !skips && matches!(pick, Pick::At(index) if is_before(index));
        let last = matches!(pick, Pick::Last);
        // The number that is kept of the element that was read last is
        // looked at where it is taken.
        let latest = array.of.is_none()
            && match stage {
                Stage::Again => false,
                Stage::Before => before || last,
                Stage::After | Stage::Past => last,
            };
        let so = |own: &mut Self, scope: &mut Scope| match &member {
            Some(member) if !latest => own.is_element_so(scope, &array, member),
            _ => true,
        };
        match stage {
            Stage::Again if before || last => {
                if last {
                    self.is_so_far(scope);
                }
                return self.previous(scope, &array, member);
            }
            Stage::Again => {
                let construct = "expr/element of the array it is in, other than the one before it";
                return self.bad_again(scope, construct);
            }
            Stage::Before if before || last => return self.latest(scope, &array, &rest),
            Stage::After | Stage::Past if last && array.of.is_none() => {
                return self.latest(scope, &array, &rest);
            }
            Stage::After if before && self.carries(&array, &rest) => {
                return self.before_it(scope, &array, &rest);
            }
            _ => {}
        }
        if let Some(value) = self.handed_element(scope, &array, &pick, &rest) {
            return value;
        }
        if !so(self, scope) {
            return self.bad(scope, ELSEWHERE);
        }
        self.again_at(scope, array, &pick, (member, None))
    }

    /// Reads an element of an array again, and what is asked of it: a
    /// member of the structure that it is, or its number, or where the
    /// bytes or the string that it is start, how many bytes these are
    /// being kept in the slot `size`.
    pub(super) fn again_at(
        &mut self,
        scope: &mut Scope,
        array: Array,
        pick: &Pick,
        (member, size): (Option<Expr>, Option<usize>),
    ) -> Num {
        if self.is_noted(&array) {
            return self.in_notes(scope, &array, pick, (member, size));
        }
        if array.handed.is_some() {
            let (at, construct) = (
                scope.at.clone(),
                self.no_element(scope, &self.array_as(&array)),
            );
            for one in array.all() {
                self.refuse_again(&at, &construct, one);
            }
            return num(0);
        }
        if self.skips(array.owner, array.field) {
            let at = scope.at.clone();
            self.refuse_again(&at, SKIPPED, (array.owner, array.field));
            return num(0);
        }
        let named = self.array_as(&array);
        let index = pick.index(&named);
        // Refused as soon as it is one too many: nothing more is worth
        // writing.
        let around = scope.within;
        if around >= MAX_AGAIN {
            self.noted_if_any(&array);
            let construct = format!("expr/more than {MAX_AGAIN} elements read again for one");
            return self.bad(scope, construct);
        }
        scope.within += 1;
        // The constants the value may be are those of the value alone.
        let among = std::mem::take(&mut scope.among);
        let since = scope.busy.len();
        let place = self.num(scope, &named_in(Some(named.clone()), PLACE));
        let many = named_in(Some(named), "size");
        let count = self.bounding(scope, |lowerer, scope| lowerer.num(scope, &many));
        let mut index = self.num(scope, &index);
        if reads_here(&index) {
            let kept = scope.borrow();
            scope.before.push(set(kept, index));
            index = slot(kept);
        }
        let value = match scope.slots > MAX_KEPT {
            // Refused where the rule ends: nothing more is worth writing.
            true => {
                self.noted_if_any(&array);
                num(0)
            }
            false => self.fetch(scope, array, [place, count, index], (member, size), &among),
        };
        // Where the element is and which one it is are only for reading it:
        // a rule has few slots.
        scope.give_back(since, &[&value]);
        // What was read for this one is counted for the one around it.
        if around == 0 {
            scope.within = 0;
        }
        scope.among = among;
        value
    }

    /// Where the stream of an element stands that is read from the stream of
    /// the structure that holds the array: where that one is. The element
    /// must be there.
    fn stream_of_one(&mut self, scope: &mut Scope, array: &Array, pick: &Pick, name: &str) -> Num {
        if scope.doubt.is_some() {
            return self.bad(scope, MOVING);
        }
        let named = self.array_as(array);
        let among = std::mem::take(&mut scope.among);
        let index = self.num(scope, &pick.index(&named));
        let count = self.num(scope, &named_in(Some(named), "size"));
        scope.demand(index.clone().at_least(0) & count.above(index), Vec::new());
        scope.among = among;
        self.num(scope, &of_io(array.of.clone(), name))
    }

    /// An element that is always the same, of the array of another
    /// structure, and what is asked of it: it is handed as any value of the
    /// structure that has the array. Nothing for an element that is not
    /// named so.
    pub(super) fn handed_element(
        &mut self,
        scope: &mut Scope,
        array: &Array,
        pick: &Pick,
        rest: &[&str],
    ) -> Option<Num> {
        let element = self.element_as(array, pick)?;
        let written = rest
            .iter()
            .fold(element, |base, name| named_in(Some(base), name));
        if let "_parent" | "_root" = anchor(&written) {
            return Some(self.outside(scope, &written));
        }
        self.held_by(scope, &written)
    }

    /// An element that is always the same, of the array of another
    /// structure, as that structure may be asked for it. Nothing for any
    /// other.
    fn element_as(&self, array: &Array, pick: &Pick) -> Option<Expr> {
        // The elements of an array of this type are not named for another.
        array.of.as_ref()?;
        let named = self.array_as(array);
        let element = match pick {
            Pick::At(index) => Expr::Index(Box::new(named), Box::new((*index).clone())),
            Pick::First => Expr::Index(Box::new(named), Box::new(Expr::Int(0))),
            Pick::Last => named_in(Some(named), "last"),
        };
        // One at a place that is written, of an array named by names and
        // such places alone.
        handed_whole(&element).then_some(element)
    }

    /// Whether the structure that has an array hands this element of it.
    pub(super) fn is_handed(&self, scope: &Scope, array: &Array, pick: &Pick) -> bool {
        self.element_as(array, pick).is_some_and(|element| {
            matches!(anchor(&element), "_parent" | "_root")
                || self.holder(scope, &element).is_some()
        })
    }

    /// The field that holds one structure, for a value named through such
    /// a field, and the value as that structure writes it. Nothing for a
    /// value that is not named so.
    pub(super) fn holder(&self, scope: &Scope, written: &Expr) -> Option<(usize, Expr)> {
        let inside = strip(written);
        // A name alone is no structure that anything is asked of.
        if inside == *written {
            return None;
        }
        let field = self.structure(scope, anchor(written), anchor(&inside))?;
        Some((field, inside))
    }

    /// A value named through a field that holds one structure, asked of
    /// that structure. Nothing for a value that is not named so.
    pub(super) fn held_by(&mut self, scope: &mut Scope, written: &Expr) -> Option<Num> {
        let (field, inside) = self.holder(scope, written)?;
        let first = anchor(written);
        let after = self.nodes[scope.ty].ty.seq.len();
        if first != "_" && field >= after {
            self.reach(scope, field - after);
        } else if first != "_" && field >= scope.read {
            return Some(match self.later(scope) {
                Some(later) => later,
                None => self.bad(scope, NOT_YET),
            });
        }
        Some(self.given_as(scope, field, inside))
    }

    /// The number of the last element that was read, or of the one before
    /// the element being read: its slot still has it.
    fn latest(&mut self, scope: &mut Scope, array: &Array, rest: &[&str]) -> Num {
        let attr = self.attr_at(array.owner, array.field);
        let name = self.name_at(array.owner, array.field);
        let value = match self.not_kept(scope, &attr.what) {
            None => {
                self.changed |= self.kept.insert((scope.ty, name.to_string()));
                let value = scope.held.get(name).map_or(num(0), |held| slot(*held));
                match rest {
                    [HIGH] => self.high_of_read(scope, array.field, &value),
                    _ => value,
                }
            }
            _ => self.given(scope, array.field, rest),
        };
        let count = self.part(scope, array.field, "size");
        scope.demand(count.above(0), Vec::new());
        value
    }

    /// The same while the array is being read again. That there is one was
    /// checked when the array was first read.
    pub(super) fn previous(
        &mut self,
        scope: &mut Scope,
        array: &Array,
        member: Option<Expr>,
    ) -> Num {
        if let Some(again) = &mut scope.again
            && let (Some(number), Some(kind)) = (again.number, again.kind)
            && member.as_ref().is_some_and(is_high)
        {
            again.chained = true;
            return high_beside(&slot(number), slot(kind));
        }
        let value = match member {
            None => scope.again.as_ref().and_then(|again| again.number),
            Some(member) => {
                self.want(scope, array, &member);
                self.is_seen(scope, array, &member);
                let asked = self.asked_of(array.owner, array.field, &member);
                asked.map(|asked| self.member_again(scope, &asked))
            }
        };
        if let Some(again) = &mut scope.again {
            again.chained = true;
        }
        value.map_or(num(0), slot)
    }

    /// The slot that takes a value of the structure being read again.
    fn member_again(&mut self, scope: &mut Scope, member: &Asked) -> usize {
        let known = scope.again.as_ref().and_then(|again| again.member(member));
        known.unwrap_or_else(|| {
            let kept = scope.borrow_for_long();
            let again = scope.again.as_mut().expect("an element read again");
            again.members.push((member.clone(), kept));
            again.missed |= again.called.contains(&member.0);
            kept
        })
    }

    /// Makes the structures of an array give a value back, the next time
    /// everything is written.
    fn want(&mut self, scope: &Scope, array: &Array, member: &Expr) {
        let asked = self.asked_of(array.owner, array.field, member);
        let Some((callee, member)) = asked else {
            return;
        };
        let mut wanted = vec![member.clone()];
        if self.may_miss(&(callee, member.clone())) {
            wanted.push(there(member));
        }
        for value in wanted {
            self.hand_on(scope, callee, &value);
            self.gives_again(scope, callee, &value);
        }
    }

    /// Reads an element again from its bytes: the array starts at `place`
    /// and has `count` elements.
    fn fetch(
        &mut self,
        scope: &mut Scope,
        array: Array,
        [place, count, index]: [Num; 3],
        (member, size): (Option<Expr>, Option<usize>),
        among: &BTreeSet<i64>,
    ) -> Num {
        let attr = self.attr_at(array.owner, array.field);
        let high = member.as_ref().is_some_and(is_high);
        let member = member.filter(|_| !high);
        // Bits are found in the bytes that hold them, by their place.
        if let (What::Bits { .. }, None) = (&attr.what, &member) {
            return self.bit_again(scope, &array, [place, count, index]);
        }
        let value = scope.borrow();
        let held = size.map(|size| [value, size]);
        let mut members = Vec::new();
        let mut sure = None;
        let mut kind = None;
        if let Some(member) = &member {
            scope.among = among.clone();
            self.want(scope, &array, member);
            scope.among.clear();
            let asked = self.asked_of(array.owner, array.field, member);
            let Some((callee, inside)) = asked else {
                return self.bad(scope, "type/not found");
            };
            // Each element is then written down as it is read, once.
            if let Some(construct) = self.not_read_for(callee, &inside) {
                self.refuse_again(&scope.at, construct, (array.owner, array.field));
                return num(0);
            }
            if self.may_miss(&(callee, inside.clone())) {
                let kept = scope.borrow();
                members.push(((callee, there(inside.clone())), kept));
                sure = Some(kept);
            }
            members.push(((callee, inside), value));
            let code = seen(anchor(member));
            let code = code.and_then(|ty| self.code(array.owner, array.field, ty));
            kind = code.map(|code| (scope.borrow(), code));
        }
        let number = (member.is_none() && held.is_none()).then_some(value);
        // Whether a number has a sign is kept beside it, where that may be.
        let sign = number.filter(|_| signs_apart(&attr.what));
        let sign = sign.map(|_| scope.borrow());
        let mut again = Again {
            owner: array.owner,
            field: array.field,
            of: array.of.clone(),
            number,
            members,
            held,
            kind: kind.map(|(kind, _)| kind).or(sign),
            whole: None,
            chained: false,
            called: Vec::new(),
            missed: false,
        };
        // The stream an instance is read in, as it is named here.
        let ty = self.nodes[array.owner].ty;
        let instance = array.field.checked_sub(ty.seq.len());
        let io = instance.and_then(|index| match &ty.instances[index].body {
            InstanceBody::Read { io, .. } => self.other_stream(array.owner, io.as_ref()),
            InstanceBody::Value { .. } => None,
        });
        let io = match (io, &array.of) {
            (Some(io), Some(of)) => match self.rebased(scope, array.owner, of, io) {
                Some(io) => Some(io),
                None => {
                    self.refuse_again(&scope.at, UNNAMED, (array.owner, array.field));
                    return num(0);
                }
            },
            (io, _) => io.cloned(),
        };
        let stream = io
            .as_ref()
            .map(|io| self.num(scope, &named_in(Some(io.clone()), START)));
        // `_io` is still the stream of the type there, and how long that is
        // does not change.
        // The array of another structure asks that one.
        if let (Some(_), None) = (&stream, &array.of)
            && said(attr).iter().any(|(_, part)| asks_how_long(part))
        {
            let whole = self.num(scope, &of_io(None, "size"));
            let kept = scope.borrow_for_long();
            scope.before.push(set(kept, whole));
            again.whole = Some(slot(kept));
        }
        let (mut one, round, chained) = self.element_again(scope, attr, again, stream);
        let steady = match chained {
            true => None,
            false => steady(&one, round),
        };
        one.extend(widened(&attr.what, number));
        // Bytes that are written have nothing to work out as they are read.
        if let (Some([start, size]), What::Magic(fixed)) = (held, &attr.what) {
            one.insert(0, set(start, Num::Pos + 1));
            one.push(set(size, fixed.len() as i64));
        }
        let single = Attr {
            repeat: None,
            cond: None,
            ..attr.clone()
        };
        let bits = self.bits_taken(array.owner, &single);
        let size = bits.filter(|bits| bits % 8 == 0 && !chained);
        let size = size.and_then(|bits| i64::try_from(bits / 8).ok());
        // Such a field is a stream of its own: nothing in it can tell where
        // the one around it ends.
        let apart = size.is_none() && steady.is_some();
        let size = size.map(num).or(steady);
        // An element is read again up to where its stream ends. A number of
        // a known size does not ask where that is.
        let number = number.or(held.map(|[start, _]| start));
        let end = match (&array.of, number, &size) {
            (_, number, Some(size)) if apart || number.is_some() => {
                place.clone() + index.clone() * size.clone() + size.clone()
            }
            _ if io.is_some() => self.num(scope, &named_in(io, END)),
            (None, ..) => self.num(scope, &of_io(None, END)),
            (Some(of), ..) => self.num(scope, &of_io(Some(of.clone()), END)),
        };
        // One of an instance that may have been left out is there if the
        // instance is.
        let read = instance.filter(|_| array.of.is_none());
        let read = read.and_then(|index| self.may_be_left(scope, index));
        let certain = read.is_none() && self.always_there(&array, attr, &index);
        let there = num(0).at_most(index.clone()) & index.clone().below(count);
        let there = match read {
            Some(read) => there & read,
            None => there,
        };
        let read = match size {
            Some(size) => {
                one.splice(0..0, round.map(|round| set(round, index.clone())));
                at(place + index * size, end, Op::Seq(one))
            }
            None => {
                one.extend(round.map(|round| set(round, slot(round) + 1)));
                let mut ops: Vec<Op> = round.map(|round| set(round, 0)).into_iter().collect();
                ops.push(times(index + 1, Op::Seq(one)));
                at(place, end, Op::Seq(ops))
            }
        };
        if scope.doubt.is_some() {
            scope.before.push(set(value, 0));
        }
        // Nothing was read yet, for the first element that asks what the one
        // before it was read as.
        let told = kind.map(|(kind, _)| kind).or(sign);
        scope.before.extend(told.map(|kind| set(kind, 0)));
        // Its fields were recorded when the array was read. Nothing asks for
        // them here: what hands a structure to a function is not read again.
        let read = ahead(read.bare());
        match certain {
            true => scope.before.push(read),
            false => scope.demand(there, vec![read]),
        }
        if let Some((kind, code)) = kind {
            self.casts += 1;
            scope.demand(slot(kind).is(code), Vec::new());
        }
        if let Some(sure) = sure {
            scope.demand(slot(sure), Vec::new());
        }
        if let Some(sign) = sign.filter(|_| high) {
            scope
                .before
                .push(set(value, high_beside(&slot(value), slot(sign))));
        }
        slot(value)
    }

    /// Whether the description says by itself that an element is there: an
    /// array of this structure with no condition, a number of elements that
    /// is a constant, and a place below it. Nothing keeps then whether the
    /// element is there: a rule has few slots. While the array is being
    /// read, no element is named by a constant.
    fn always_there(&self, array: &Array, attr: &Attr, index: &Num) -> bool {
        let said = match (&attr.repeat, &attr.cond, &array.of) {
            (Some(Repeat::Times(said)), None, None) => self.constant(array.owner, said),
            _ => None,
        };
        match (index, said) {
            (Num::Const(index), Some(said)) => (0..said).contains(index),
            _ => false,
        }
    }

    /// What reads one element again, the slot that counts the elements when
    /// it is needed, and whether an element depends on the one before it.
    ///
    /// A type may be written before another of the same choice, or a value
    /// of its own, asks it for more of the element before: it is then
    /// written again, now that this is known. Each time adds a value to
    /// those asked, which are values that the types give back.
    fn element_again(
        &mut self,
        scope: &mut Scope,
        attr: &'a Attr,
        mut again: Again,
        stream: Option<Num>,
    ) -> (Vec<Op>, Option<usize>, bool) {
        let (within, since) = (scope.within, scope.busy.len());
        loop {
            let (ops, round, mut written) =
                self.element_written(scope, attr, again, stream.clone());
            if !std::mem::take(&mut written.missed) {
                return (ops, round, written.chained);
            }
            written.called.clear();
            again = written;
            scope.within = within;
            scope.give_back(since, &[]);
        }
    }

    /// The same with what is asked of the element before as far as it is
    /// known, and what is known of it then.
    fn element_written(
        &mut self,
        scope: &mut Scope,
        attr: &'a Attr,
        again: Again,
        stream: Option<Num>,
    ) -> (Vec<Op>, Option<usize>, Again) {
        let name = self.name_at(again.owner, again.field);
        let after = self.nodes[again.owner].ty.seq.len();
        // The order of a type may be computed by one around it: it is known
        // here when the same type computes it for both.
        let by = |ty: usize| self.endian(ty).map(|(by, _)| by);
        let order = match self.endian(again.owner) {
            Some((_, Endian::Fixed(order))) => Some(*order),
            _ if by(again.owner) == by(scope.ty) => scope.order,
            _ => None,
        };
        let mut frame = Frame {
            ty: again.owner,
            order,
            read: again.field.min(after),
            reading: Some(again.field).filter(|field| *field >= after),
            stream,
            own: false,
            added: false,
            it: It::Nothing,
            bits: None,
            at: format!("{}/{name}", self.nodes[again.owner].path),
        };
        // A choice that has bits is read again as it was read, when each of
        // its types takes whole bytes.
        self.whole_again(scope, (again.owner, again.field), attr);
        if in_bits(&attr.what) {
            frame.bits = self.alone(again.owner, attr);
        }
        scope.swap(&mut frame);
        // An element starts at a whole byte, and its rounds are its own.
        let taken = std::mem::replace(&mut scope.taken, num(0));
        let (past, step) = (scope.past, scope.step);
        (scope.past, scope.step) = (false, 0);
        let (of, number) = (again.of.clone(), again.number);
        let outer_index = scope.index.replace(None);
        let outer_ops = std::mem::take(&mut scope.before);
        let outer = scope.again.replace(again);
        scope.home = Some((of, frame));
        let ops = self.element(scope, attr, &attr.what, number);
        let (_, mut frame) = scope.home.take().expect("an element read again");
        let again = std::mem::replace(&mut scope.again, outer);
        scope.before = outer_ops;
        let index = std::mem::replace(&mut scope.index, outer_index);
        (scope.taken, scope.past, scope.step) = (taken, past, step);
        scope.swap(&mut frame);
        let again = again.expect("an element read again");
        (ops, index.flatten(), again)
    }

    /// Refuses an element that is read again by the rule of a structure
    /// inside that element: reading each one again would read again those
    /// inside it, and so on.
    pub(super) fn refuse_endless(&mut self) {
        for again in self.endless() {
            self.refuse_again(&again.at, AGAIN_INSIDE, again.array);
        }
        self.again.clear();
    }
}

/// The size of every element of an array, when what reads one is only a
/// field of counted bytes, and nothing in the count changes from one element
/// to the next: `round` is the slot that counts them. The field takes that
/// many bytes, whatever is read in them.
fn steady(one: &[Op], round: Option<usize>) -> Option<Num> {
    let [Op::Field { body, .. }] = one else {
        return None;
    };
    let Op::Sub { len, .. } = &**body else {
        return None;
    };
    let mut left = vec![len];
    while let Some(part) = left.pop() {
        match part {
            Num::Pos | Num::Left | Num::Peek(_) | Num::Found => return None,
            Num::Slot(kept) if Some(*kept) == round => return None,
            Num::Const(_) | Num::Slot(_) => {}
            Num::Bin(_, a, b) => left.extend([&**a, &**b]),
        }
    }
    Some(len.clone())
}

/// Whether an expression asks how long the stream of its type is.
fn asks_how_long(expr: &Expr) -> bool {
    *expr == of_io(None, "size") || expr.parts().into_iter().any(asks_how_long)
}

/// Whether an index is that of the element before the one being read.
pub(super) fn is_before(index: &Expr) -> bool {
    matches!(index, Expr::Binary(BinOp::Sub, a, b)
        if matches!(&**a, Expr::Name(name) if name == "_index") && **b == Expr::Int(1))
}
