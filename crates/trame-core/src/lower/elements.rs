//! Elements that are bytes or strings, as values: where one is, whichever
//! element it is.
//!
//! An element of an array that is read is where its bytes are. Nothing
//! keeps where each one starts, so it is read again, as an element that is
//! a number is (`arrays`), and says where it starts and how many bytes it
//! is. The last one read says it already, as a field does.
//!
//! The least and the greatest element are kept as the array is read: two
//! slots for each that is asked for, moved to each element that is better
//! than what they held. Strings whose bytes do not say their order are
//! compared once they are written again in UTF-8, each of them: one that
//! is not text in its encoding leaves the array with neither.
//!
//! The elements of a list that an expression writes are the values that
//! are written there. Kaitai builds a list before it asks anything of it:
//! every value of it is made, and one that cannot be is no match, whichever
//! is asked for.
//!
//! An element of one of two arrays is that element of the one that is
//! chosen.

use crate::encoding::Encoding;
use crate::expr::Expr;
use crate::model::{Repeat, What};
use crate::plan::build::{case, num, set, slot, switch_or};
use crate::plan::{Num, Op};

use super::Lowerer;
use super::array_values::Extreme;
use super::arrays::{Array, Pick, Stage, is_before};
use super::cases::once;
use super::compared::{AFTER, BEFORE, BEGIN, BYTES, Piece, by_bytes, walk};
use super::constants::Fixed;
use super::fields::{named_as, sort};
use super::names::Found;
use super::refusals::NOT_YET;
use super::scope::Scope;
use super::sides::spread;
use super::strings::{ALIASES, Measure, Named, literal};
use super::values::{IN_UTF8, Place, Sort, nowhere, read_in};

/// Which element of an array or of a list.
enum One<'e> {
    /// By its place.
    Picked(Pick<'e>),
    /// By its order.
    Kept(Extreme),
}

impl<'e> One<'e> {
    /// The place that is written for it, or worked out.
    fn place(&self) -> Option<&'e Expr> {
        match self {
            One::Picked(Pick::At(index)) => Some(index),
            _ => None,
        }
    }
}

/// The names under which a rule keeps where the least or the greatest
/// element of an array starts and how many bytes it is. No field has such
/// a name.
fn kept_as(extreme: Extreme, place: usize) -> [String; 2] {
    let kept = extreme.kept_as(place);
    [format!("{kept} starts"), format!("{kept} size")]
}

/// The array or the list that an expression takes one element of, and which
/// one.
fn taken(expr: &Expr) -> Option<(&Expr, One<'_>)> {
    match expr {
        Expr::Index(base, index) => Some((base, One::Picked(Pick::At(index)))),
        Expr::Member(base, name) => {
            let one = match name.as_str() {
                "first" => One::Picked(Pick::First),
                "last" => One::Picked(Pick::Last),
                name => One::Kept(Extreme::asked_by(name)?),
            };
            Some((base, one))
        }
        _ => None,
    }
}

impl Lowerer<'_> {
    /// The same, when its elements are bytes or strings.
    fn taken_of_texts<'e>(&self, scope: &Scope, expr: &'e Expr) -> Option<(&'e Expr, One<'e>)> {
        let found = taken(expr)?;
        let Sort::Many(one) = self.sort_here(scope, found.0) else {
            return None;
        };
        matches!(*one, Sort::Bytes | Sort::Text).then_some(found)
    }

    /// Whether an expression is an element that is bytes or a string, and
    /// that the rule being written finds by itself. One of an array that is
    /// named in no way that is known here is asked of whoever has it.
    pub(super) fn element_here(&self, scope: &Scope, expr: &Expr) -> bool {
        let Some((base, one)) = self.taken_of_texts(scope, expr) else {
            return false;
        };
        if spread(expr).is_some() {
            return true;
        }
        // One that is written at a written place is found by its name.
        if self.listed_for(scope, base, one.place()).is_some() {
            return !self.always_same(scope, &one);
        }
        match (self.find(scope, base), one) {
            (Some(Found::Array(_)), One::Picked(_)) => true,
            (None, One::Picked(pick)) => self.array_handed(scope, base, &pick).is_some(),
            // The least of another array is known to the rule that reads it.
            (Some(Found::Array(array)), One::Kept(_)) => array.of.is_none(),
            _ => false,
        }
    }

    /// Whether an expression is an element of a list that the rule being
    /// written makes.
    pub(super) fn of_a_list(&self, scope: &Scope, expr: &Expr) -> bool {
        taken(expr).is_some_and(|(base, one)| self.listed_for(scope, base, one.place()).is_some())
    }

    /// Whether an expression is an element that is bytes or a string,
    /// whoever has the list or the array.
    pub(super) fn is_an_element(&self, scope: &Scope, expr: &Expr) -> bool {
        self.taken_of_texts(scope, expr).is_some()
    }

    /// Whether a value is one of an element that is a structure.
    pub(super) fn in_an_element(&self, scope: &Scope, expr: &Expr) -> bool {
        let Expr::Member(of, _) = expr else {
            return false;
        };
        let mut of = of;
        loop {
            of = match &**of {
                Expr::Index(..) => return true,
                Expr::Member(array, name) if matches!(name.as_str(), "first" | "last") => {
                    match self.sort_here(scope, array) {
                        Sort::Many(_) => return true,
                        _ => array,
                    }
                }
                Expr::Member(of, _) => of,
                _ => return false,
            };
        }
    }

    /// Whether such an element is one that the array which reads it is asked
    /// for: at a place that is written, the first or the last.
    pub(super) fn at_written_place(&self, scope: &Scope, expr: &Expr) -> bool {
        let Some((base, One::Picked(pick))) = self.taken_of_texts(scope, expr) else {
            return false;
        };
        let Some(Found::Array(array)) = self.find(scope, base) else {
            return false;
        };
        // Whoever has the array may not be asked for it.
        if array.of.is_some() && !self.is_handed(scope, &array, &pick) {
            return false;
        }
        match pick {
            Pick::At(index) => matches!(index, Expr::Int(_)),
            Pick::First => true,
            // Where the next one is read, the field knows that one.
            Pick::Last => self.stage(scope, &array) != Some(Stage::Before),
        }
    }

    /// Whether which element is taken is known as the description is read.
    fn always_same(&self, scope: &Scope, one: &One) -> bool {
        match one {
            One::Picked(Pick::At(index)) => self.constant(scope.ty, index).is_some(),
            One::Picked(Pick::First | Pick::Last) => true,
            One::Kept(_) => false,
        }
    }

    /// Where an element that is bytes or a string is, and the encoding to
    /// read it in where it is not UTF-8 as it stands. Nothing for anything
    /// else, and for one that whoever has it is asked for.
    pub(super) fn element_place(
        &mut self,
        scope: &mut Scope,
        expr: &Expr,
    ) -> Option<(Place, Option<Encoding>)> {
        if !self.element_here(scope, expr) {
            return None;
        }
        let (base, one) = self.taken_of_texts(scope, expr)?;
        if let Some(either) = spread(expr) {
            return Some((self.place_of(scope, &either), None));
        }
        if let Some(items) = self.listed_for(scope, base, one.place()) {
            return Some((self.place_listed(scope, &items, &one), None));
        }
        let array = match (&one, self.find(scope, base)) {
            (_, Some(Found::Array(array))) => array,
            (One::Picked(pick), None) => self.array_handed(scope, base, pick)?,
            _ => return None,
        };
        let attr = self.attr_at(array.owner, array.field);
        let from = match named_as(&attr.what) {
            What::Str { encoding, .. } => {
                let encoding = encoding.clone().or_else(|| self.encoding(array.owner));
                match read_in(encoding.as_deref()) {
                    Ok(from) => Some(from),
                    Err(construct) => {
                        self.refuse(scope, construct);
                        return Some((nowhere(), None));
                    }
                }
            }
            _ => None,
        };
        // The structure that has the array finds one that is always the
        // same, and says where it is in UTF-8.
        if let One::Picked(pick) = &one {
            let text = from.is_some().then_some(IN_UTF8);
            let asked = |name| text.into_iter().chain([name]).collect::<Vec<_>>();
            let start = self.handed_element(scope, &array, pick, &asked(BEGIN));
            let size = self.handed_element(scope, &array, pick, &asked(BYTES));
            if let (Some(start), Some(size)) = (start, size) {
                return Some(((start, size), None));
            }
        }
        let recoded = from.filter(|from| !matches!(from, Encoding::Ascii | Encoding::Utf8));
        Some(match (&one, &attr.what) {
            (One::Picked(pick), _) => (self.place_read(scope, &array, pick), recoded),
            // They are all the same.
            (One::Kept(_), What::Magic(_)) => {
                (self.place_read(scope, &array, &Pick::First), recoded)
            }
            (One::Kept(extreme), _) => {
                let place = self.place_kept(scope, &array, *extreme);
                (
                    place,
                    recoded.filter(|from| in_order(Some(*from)).is_some()),
                )
            }
        })
    }

    /// Where an element of an array that is read is, as it stands there.
    fn place_read(&mut self, scope: &mut Scope, array: &Array, pick: &Pick) -> Place {
        let attr = self.attr_at(array.owner, array.field);
        let kind = sort(&attr.what).unwrap_or_default();
        let late = |value: Num| (value.clone(), value);
        match self.arrive(scope, array) {
            None => {
                return late(match self.later(scope) {
                    Some(later) => later,
                    None => self.bad(scope, NOT_YET),
                });
            }
            Some(Stage::Again) => {
                let construct = format!(
                    "expr/element that is {kind} of the array it is in, \
                     while an element is read again"
                );
                return late(self.bad_again(scope, construct));
            }
            // The slots of the field have it still.
            Some(Stage::Before) if matches!(pick, Pick::At(index) if is_before(index)) => {
                let count = self.part(scope, array.field, "size");
                scope.demand(count.above(0), Vec::new());
                return (
                    self.asked_here(scope, array.field, Measure::Start),
                    self.asked_here(scope, array.field, Measure::Size),
                );
            }
            Some(_) => {}
        }
        let size = scope.borrow();
        let start = self.again_at(scope, array.clone(), pick, (None, Some(size)));
        (start, slot(size))
    }

    /// Where the least or the greatest element of an array of this type
    /// is, as the array keeps it: in UTF-8 when the bytes of its strings do
    /// not say their order. Asking for it is what makes the array keep it,
    /// the next time everything is written.
    fn place_kept(&mut self, scope: &mut Scope, array: &Array, extreme: Extreme) -> Place {
        let attr = self.attr_at(array.owner, array.field);
        let refused = |this: &mut Self, construct: String| {
            this.refuse(scope, construct);
            nowhere()
        };
        // A round that fails has set what a round that counts would.
        if let Some(Repeat::Many { .. }) = attr.repeat {
            let name = extreme.name();
            return refused(self, format!("expr/array: {name} of as many as read"));
        }
        if self.stage(scope, array) == Some(Stage::Again) {
            self.bad_again(scope, extreme.while_again());
            return nowhere();
        }
        if self.arrive(scope, array).is_none() {
            let late = match self.later(scope) {
                Some(later) => later,
                None => self.bad(scope, NOT_YET),
            };
            return (late.clone(), late);
        }
        let kept = kept_as(extreme, array.field).map(|kept_as| {
            // The slot is known before the array fills it.
            let kept = scope.hold(Some(&kept_as));
            self.changed |= self.kept.insert((scope.ty, kept_as));
            slot(kept)
        });
        for measure in [Measure::Start, Measure::Size] {
            self.asked_here(scope, array.field, measure);
        }
        // An array with no element has neither, and neither has one with an
        // element that is no text.
        let [start, size] = kept;
        scope.demand(start.clone().is_not(0), Vec::new());
        (start, size)
    }

    /// What keeps where the least and the greatest of the array being read
    /// are, once an element of it is read. It is added to `ops`: nothing
    /// for an array that is asked for none of them.
    pub(super) fn extremes_of_texts(&mut self, scope: &mut Scope, ops: &mut Vec<Op>) {
        let place = scope.place();
        for extreme in [Extreme::Least, Extreme::Greatest] {
            let names = kept_as(extreme, place);
            if !self.kept.contains(&(scope.ty, names[0].clone())) {
                continue;
            }
            let outer = std::mem::take(&mut scope.before);
            let [best_at, best_size] = names.map(|name| scope.hold(Some(&name)));
            let here = [Measure::Start, Measure::Size]
                .map(|measure| self.asked_here(scope, place, measure));
            let [start, size] = here;
            let encoding = match named_as(&self.attr_at(scope.ty, place).what) {
                What::Str { encoding, .. } => {
                    let encoding = encoding.clone().or_else(|| self.encoding(scope.ty));
                    encoding.as_deref().and_then(Encoding::named)
                }
                _ => None,
            };
            let page = in_order(encoding);
            let (start, size) = match (page, encoding) {
                (None, Some(from)) => self.in_utf8_or_nowhere(scope, (start, size), from),
                _ => (start, size),
            };
            ops.append(&mut scope.before);
            // The first element is both, whatever the slots held.
            let index = self.name(scope, "_index");
            let first = [set(best_at, start.clone()), set(best_size, size.clone())];
            let best = [Piece::Read(slot(best_at), slot(best_size))];
            let walked = (start.clone(), size.clone());
            let how = walk(scope, walked, &best, [BEFORE, AFTER], page.flatten());
            let better = once(scope, how.is(wanted(extreme)));
            scope.before.push(moved(best_size, size, &better));
            scope.before.push(moved(best_at, start.clone(), &better));
            // Nowhere once one of them is.
            if page.is_none() {
                scope
                    .before
                    .push(set(best_at, slot(best_at) * start.is_not(0)));
            }
            let moves = Op::Seq(std::mem::replace(&mut scope.before, outer));
            ops.push(switch_or(index, [case(0, Op::Seq(first.into()))], moves));
        }
    }

    /// The constant that an expression is, whoever writes it.
    pub(super) fn fixed(&self, scope: &Scope, expr: &Expr) -> Option<Fixed> {
        match self.text_named(scope, expr, ALIASES) {
            Some(Named::Fixed(fixed)) if !self.has_its_own(scope, expr) => Some(fixed),
            _ => None,
        }
    }

    /// Where an element of a list is that an expression writes.
    fn place_listed(&mut self, scope: &mut Scope, items: &[Expr], one: &One) -> Place {
        match one {
            One::Picked(Pick::At(index)) => self.place_at(scope, items, index, Self::place_of),
            One::Kept(extreme) => self.extreme_of(scope, items, *extreme),
            One::Picked(Pick::First | Pick::Last) => unreachable!("one that is always the same"),
        }
    }

    /// Where the item of a list is that is at a place which is worked out,
    /// as `stands` says it of each.
    pub(super) fn place_at(
        &mut self,
        scope: &mut Scope,
        items: &[Expr],
        index: &Expr,
        stands: impl Fn(&mut Self, &mut Scope, &Expr) -> Place,
    ) -> Place {
        let at = self.num(scope, index);
        let at = once(scope, at);
        let within = at.clone().at_least(0) & at.clone().below(items.len() as i64);
        scope.demand(within, Vec::new());
        let is = |_: &mut Scope, place: usize, _: &Place, _: &Place| at.clone().is(place as i64);
        self.one_of(scope, items, stands, is)
    }

    /// Where the least or the greatest value of a list is.
    fn extreme_of(&mut self, scope: &mut Scope, items: &[Expr], extreme: Extreme) -> Place {
        let written = items.iter().map(|item| self.fixed(scope, item));
        if let Some(mut written) = written.collect::<Option<Vec<Fixed>>>() {
            // The order of characters is that of their bytes in UTF-8.
            let bytes = |fixed: &Fixed| match fixed {
                Fixed::Bytes(bytes) => bytes.clone(),
                Fixed::Text(text) => text.clone().into_bytes(),
            };
            written.sort_by_key(bytes);
            let found = match extreme {
                Extreme::Least => written.swap_remove(0),
                Extreme::Greatest => written.remove(written.len() - 1),
            };
            return self.place_of(scope, &literal(found));
        }
        self.one_of(scope, items, Self::place_of, |scope, place, one, best| {
            // What is not there comes neither before nor after another.
            scope.demand(one.0.clone().is_not(0), Vec::new());
            if place == 0 {
                return num(1);
            }
            let best = [Piece::Read(best.0.clone(), best.1.clone())];
            let how = walk(scope, one.clone(), &best, [BEFORE, AFTER], None);
            how.is(wanted(extreme))
        })
    }

    /// Where the last value of a list is that `is` holds of: it is told the
    /// place of each in the list, where it is, and where the one before it
    /// is that it held of. Each value that has to be made is made.
    fn one_of(
        &mut self,
        scope: &mut Scope,
        items: &[Expr],
        stands: impl Fn(&mut Self, &mut Scope, &Expr) -> Place,
        mut is: impl FnMut(&mut Scope, usize, &Place, &Place) -> Num,
    ) -> Place {
        let (start, size) = (scope.borrow(), scope.borrow());
        scope.before.extend([set(start, 0), set(size, 0)]);
        let found = (slot(start), slot(size));
        for (place, item) in items.iter().enumerate() {
            let since = scope.busy.len();
            let one = stands(self, scope, item);
            let held = is(scope, place, &one, &found);
            let held = once(scope, held);
            scope.before.push(moved(size, one.1, &held));
            scope.before.push(moved(start, one.0, &held));
            // The slots of one value are free for the next: a rule has few.
            scope.give_back(since, &[]);
        }
        found
    }
}

/// How the one that is asked for stands to any other.
fn wanted(extreme: Extreme) -> i64 {
    match extreme {
        Extreme::Least => BEFORE,
        Extreme::Greatest => AFTER,
    }
}

/// Moves what a slot holds to a number when this holds.
fn moved(kept: usize, to: Num, held: &Num) -> Op {
    set(kept, slot(kept) + (to - slot(kept)) * held.clone())
}

/// How the order of strings is told by their bytes: by the table of a code
/// page or by the bytes alone, as that of what is no string. Nothing when
/// the bytes do not say it.
fn in_order(encoding: Option<Encoding>) -> Option<Option<Encoding>> {
    encoding.map_or(Some(None), |encoding| by_bytes(encoding, true))
}
