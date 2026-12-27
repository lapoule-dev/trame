//! What the truths of a description say: that a field is there, or that an
//! element is the last. Who writes a file asks ([`crate::write`]).
//!
//! A field that is there, or not, says what its condition is, and an element
//! that is the last, or not, what `repeat-until` is. When that is not so, the
//! truth is turned round as a number is: `n > 3` holds when `n` is one of
//! those from 4 on.

use super::fits::Fits;
use super::names::name_of;
use super::turned::{Aim, FAR, Leads};
use super::*;
use crate::expr::{BinOp, UnOp};
use crate::model::Repeat;

/// How many ways there may be for several truths to hold at once.
const MANY: usize = 16;

/// What an expression is of.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Of {
    /// A field that was read.
    Read(Leaf),
    /// The one at this place of the type of a structure, which was not.
    Absent(At, usize),
}

/// An expression that says whether something is so.
pub(crate) struct Truth<'a> {
    pub of: Of,
    pub expr: &'a Expr,
    pub at: Place,
    /// Whether it says that an element is the last, and not that a field is
    /// there.
    pub is_end: bool,
    pub holds: bool,
    /// Whether it has to.
    pub wanted: bool,
    /// Whether nothing else may be why: an instance that is not there may
    /// be one that nothing asked for.
    pub must: bool,
}

/// The truths of a run, in the order of its fields.
#[derive(Default)]
pub(crate) struct Truths<'a> {
    pub all: Vec<Truth<'a>>,
    /// What the first one is of that was not worked out because no step was
    /// left ([`Values::gave_up`]): none of those after it is there either.
    pub lost: Option<Of>,
}

impl Truths<'_> {
    /// Keeps what a truth is of when the steps ran out by the time that it
    /// was asked for.
    fn lose(&mut self, of: Of, gave_up: bool) {
        if gave_up && self.lost.is_none() {
            self.lost = Some(of);
        }
    }
}

/// The operation that holds when another does not.
fn against(op: BinOp) -> Option<BinOp> {
    Some(match op {
        BinOp::Eq => BinOp::Ne,
        BinOp::Ne => BinOp::Eq,
        BinOp::Lt => BinOp::Ge,
        BinOp::Le => BinOp::Gt,
        BinOp::Gt => BinOp::Le,
        BinOp::Ge => BinOp::Lt,
        _ => return None,
    })
}

/// The one that says the same once its sides are the other way round.
fn mirrored(op: BinOp) -> BinOp {
    match op {
        BinOp::Lt => BinOp::Gt,
        BinOp::Le => BinOp::Ge,
        BinOp::Gt => BinOp::Lt,
        BinOp::Ge => BinOp::Le,
        op => op,
    }
}

/// Whether what an expression gives is a truth.
pub(super) fn is_truth(expr: &Expr) -> bool {
    match expr {
        Expr::Unary(UnOp::Not, _) => true,
        Expr::Binary(op, ..) => matches!(op, BinOp::And | BinOp::Or) || against(*op).is_some(),
        _ => false,
    }
}

impl<'a, S: Source> Values<'a, S> {
    /// The list that an expression of one of its elements stands in.
    pub(super) fn array_at(&self, at: Place) -> Result<Option<At>, EvalError> {
        let Some(place) = at.field else {
            return Ok(None);
        };
        let ty = self.ty(self.structure(at.within).ty);
        let instance = place.checked_sub(ty.seq.len());
        self.source.member(at.within, &name_of(ty, place), instance)
    }

    /// What `_` is once an element was read.
    pub(super) fn just_read(&self, at: Place) -> Evaluated {
        let ty = self.structure(at.within).ty;
        let array = at.field.map(|place| self.field(at.within, ty, place));
        match (array.transpose()?, at.index) {
            (Some(Value::Obj(array)), Some(index)) => match Handle::of(array) {
                Handle::Array(array) => self.element_of(array, index),
                _ => unsupported("`_` where no element is read"),
            },
            _ => unsupported("`_` where no element is read"),
        }
    }

    /// Whether an expression holds, when that can be worked out.
    fn truth_at(&self, expr: &'a Expr, at: Place) -> Option<bool> {
        match self.settle(|| self.whole(self.work_out(expr, at)?)).ok()? {
            Value::Bool(truth) => Some(truth),
            Value::Int(number) | Value::Enum { value: number, .. } => Some(number != 0),
            _ => None,
        }
    }

    /// An expression, with what it names is worth.
    fn with_worths(&self, expr: &'a Expr, at: Place) -> String {
        let mut names = Vec::new();
        let mut left = vec![expr];
        while let Some(one) = left.pop() {
            match one {
                Expr::Name(_) | Expr::Member(..) | Expr::Index(..) | Expr::Call(..) => {
                    names.push(one);
                }
                _ => left.extend(one.parts().into_iter().rev()),
            }
        }
        let mut worths: Vec<String> = Vec::new();
        for name in names {
            let worth = self.settle(|| self.whole(self.work_out(name, at)?));
            let Ok(
                worth @ (Value::Int(_)
                | Value::Float(_)
                | Value::Bool(_)
                | Value::Str(_)
                | Value::Enum { .. }),
            ) = worth
            else {
                continue;
            };
            let worth = format!("{name} is {}", self.show(&worth));
            if !worths.contains(&worth) {
                worths.push(worth);
            }
        }
        match worths.is_empty() {
            true => expr.to_string(),
            false => format!("{expr}, where {}", worths.join(" and ")),
        }
    }

    /// The same for an expression of a field that is written.
    pub(crate) fn told_of(&self, slot: Slot<'a>, expr: &'a Expr) -> String {
        self.with_worths(expr, slot.beside())
    }
}

impl<'a> Values<'a, Spans<'a>> {
    /// An expression that says a truth, with what it names is worth.
    pub(crate) fn told_truth(&self, expr: &'a Expr, at: Place) -> String {
        self.with_worths(expr, at)
    }

    /// The conditions of a run, and what ends its lists: those that can be
    /// worked out where they stand. One that cannot for want of steps is
    /// told ([`Truths::lost`]).
    pub(crate) fn truths(&self, reads: &Reads<'a>) -> Truths<'a> {
        let mut all = Truths::default();
        self.absent(FIRST, &mut all);
        for one in reads {
            let (index, read) = (one.index, &one.read);
            let held = read.held();
            if let (Some(expr), None) = (&held.attr.cond, held.index) {
                let is_field = held.place < self.ty(self.structure(held.by).ty).seq.len();
                let stands = self.beside_field(index, read);
                // An instance is read elsewhere than where it is asked for.
                let when = if is_field { stands.when } else { When::Unknown };
                let stands = Place { when, ..stands };
                self.truth(
                    Of::Read((index, None)),
                    expr,
                    stands,
                    (false, true),
                    &mut all,
                );
            }
            if let (true, Some(Repeat::Until(expr))) = (read.array, &held.attr.repeat) {
                self.last_of(index, held, expr, &mut all);
            }
            if one.lacks {
                self.absent(index as At + 1, &mut all);
            }
        }
        all
    }

    fn truth(
        &self,
        of: Of,
        expr: &'a Expr,
        at: Place,
        (is_end, wanted): (bool, bool),
        to: &mut Truths<'a>,
    ) {
        match self.truth_at(expr, at) {
            Some(holds) => to.all.push(Truth {
                of,
                expr,
                at,
                is_end,
                holds,
                wanted,
                must: true,
            }),
            None => to.lose(of, self.gave_up()),
        }
    }

    /// What says of each element of a list whether it is the last.
    fn last_of(&self, array: usize, held: Holding<'a>, expr: &'a Expr, to: &mut Truths<'a>) {
        let spans = self.source();
        let count = spans.count(array as At + 1);
        for nth in 0..count {
            let Some(element) = spans.element(array as At + 1, nth) else {
                return;
            };
            let index = Some(nth);
            let held = Holding { index, ..held };
            let stand = self.settle(|| self.after(spans, element, held)).ok();
            let at = Place {
                within: held.by,
                field: Some(held.place),
                index,
                added: true,
                when: When::Ended(stand),
            };
            // The numbers of a column have places past those of the run.
            let of = match (element as usize) <= spans.recorded().spans.len() {
                true => (element as usize - 1, None),
                false => (array, index),
            };
            self.truth(Of::Read(of), expr, at, (true, nth + 1 == count), to);
        }
    }

    /// The fields of a structure that have a condition and were not read.
    fn absent(&self, by: At, to: &mut Truths<'a>) {
        let ty = self.ty(self.structure(by).ty);
        let count = ty.seq.len();
        let fields = ty.seq.iter().map(Some);
        let instances = ty.instances.iter().map(|one| match &one.body {
            InstanceBody::Read { attr, .. } => Some(&**attr),
            InstanceBody::Value { .. } => None,
        });
        for (place, attr) in fields.chain(instances).enumerate() {
            let Some((attr, expr)) = attr.and_then(|attr| Some((attr, attr.cond.as_ref()?))) else {
                continue;
            };
            let instance = place.checked_sub(count);
            let found = self.source().member(by, &name_of(ty, place), instance);
            if !matches!(found, Ok(None)) {
                continue;
            }
            let at = Place {
                within: by,
                field: Some(place),
                index: None,
                added: false,
                when: When::Unknown,
            };
            let of = Of::Absent(by, place);
            // It may also be of no case.
            if let What::Switch(choice) = &attr.what
                && attr.extent.is_none()
                && !matches!(self.settle(|| self.taken(choice, at)), Ok(Some(_)))
            {
                to.lose(of, self.gave_up());
                continue;
            }
            let from = to.all.len();
            self.truth(of, expr, at, (false, false), to);
            for one in &mut to.all[from..] {
                one.must = instance.is_none();
            }
        }
    }

    /// Every way for an expression to hold, or not to, as [`Values::turn`].
    /// `is_all`: with what is so already, and could be otherwise.
    pub(crate) fn turn_truth(
        &self,
        expr: &'a Expr,
        at: Place,
        wanted: bool,
        held: &HeldBits<'_>,
        is_all: bool,
    ) -> Turned {
        let mut aim = Aim::new(held);
        aim.is_all = is_all;
        self.aim_truth(expr, at, wanted, &mut aim, FAR);
        aim.turned()
    }

    pub(super) fn aim_truth(
        &self,
        expr: &'a Expr,
        at: Place,
        wanted: bool,
        aim: &mut Aim<'_>,
        far: usize,
    ) {
        let Some(far) = far.checked_sub(1) else {
            return aim.fails(Unturned::OneWay);
        };
        let zero = |op| Fits::compared(op, 0).ok_or(Unturned::OneWay);
        // As a number, any but zero is true.
        let as_number = zero(if wanted { BinOp::Ne } else { BinOp::Eq });
        match self.leads(expr, at) {
            Leads::Leaf(..) | Leads::Digits(..) => {
                return self.aim(expr, at, as_number, aim, far);
            }
            Leads::Expr(expr, at) => return self.aim_truth(expr, at, wanted, aim, far),
            Leads::Nowhere => return,
            Leads::Computes => {}
        }
        match expr {
            Expr::Unary(UnOp::Not, inner) => self.aim_truth(inner, at, !wanted, aim, far),
            Expr::Binary(op @ (BinOp::And | BinOp::Or), left, right) => {
                let sides = [&**left, &**right];
                match (*op == BinOp::And) == wanted {
                    true => self.aim_each(sides, at, wanted, aim, far),
                    false => self.aim_one(sides, at, wanted, aim, far),
                }
            }
            Expr::Binary(op, left, right) if against(*op).is_some() => {
                let op = match wanted {
                    true => Some(*op),
                    false => against(*op),
                };
                let fits = |op: Option<BinOp>, other: &'a Expr| {
                    let other = self.scalar(other, at);
                    let fits = op
                        .zip(other)
                        .and_then(|(op, with)| Fits::compared(op, with));
                    fits.ok_or(Unturned::OneWay)
                };
                self.aim(left, at, fits(op, right), aim, far);
                self.aim(right, at, fits(op.map(mirrored), left), aim, far);
            }
            _ => self.aim(expr, at, as_number, aim, far),
        }
    }

    /// The number that an expression is, and one for a truth.
    fn scalar(&self, expr: &'a Expr, at: Place) -> Option<i128> {
        match self.settle(|| self.whole(self.work_out(expr, at)?)).ok()? {
            Value::Int(number) | Value::Enum { value: number, .. } => Some(number),
            Value::Bool(truth) => Some(i128::from(truth)),
            _ => None,
        }
    }

    /// Both sides have to be so.
    fn aim_each(
        &self,
        sides: [&'a Expr; 2],
        at: Place,
        wanted: bool,
        aim: &mut Aim<'_>,
        far: usize,
    ) {
        let mut ways: Vec<Numbers> = vec![Vec::new()];
        for side in sides {
            let is_so = self.truth_at(side, at) == Some(wanted);
            if is_so && !aim.is_all {
                continue;
            }
            let mut one = Aim::new(aim.held);
            one.is_all = aim.is_all;
            self.aim_truth(side, at, wanted, &mut one, far);
            aim.rounds |= one.rounds;
            if one.ways.is_empty() && is_so {
                continue;
            }
            if one.ways.is_empty() {
                return aim.fails(one.why);
            }
            if ways.len() * one.ways.len() > MANY {
                return aim.fails(Unturned::Several);
            }
            let both = |before: &Numbers| {
                let all = one.ways.iter().map(|way| [&before[..], &way[..]].concat());
                all.collect::<Vec<Vec<Becomes>>>()
            };
            ways = ways.iter().flat_map(both).collect();
        }
        aim.ways
            .extend(ways.into_iter().filter(|way| !way.is_empty()));
    }

    /// One side at least has to be so.
    fn aim_one(
        &self,
        sides: [&'a Expr; 2],
        at: Place,
        wanted: bool,
        aim: &mut Aim<'_>,
        far: usize,
    ) {
        let is_so = sides.map(|side| self.truth_at(side, at) == Some(wanted));
        for (side, one) in sides.into_iter().zip(is_so) {
            if one || is_so == [false, false] {
                self.aim_truth(side, at, wanted, aim, far);
            }
        }
    }
}
