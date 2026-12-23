//! Text: what a type lacks to follow a syntax ([`Text`]), and as many of a
//! field as read ([`crate::model::Repeat::Many`]).
//!
//! Each is an operation that a plan has, and means there what the model
//! says:
//!
//! - a run is the longest run of its class. One that has a most takes that
//!   many bytes when the class goes that far, and the longest run when it
//!   does not;
//! - a choice tries its alternatives in order. An alternative whose `if`
//!   does not hold fails as one that does not read, and the next is tried;
//! - what is read ahead and what must not be there leave the plan where it
//!   was, and no field found there is kept;
//! - as many as read is a loop that ends at the first round that fails or
//!   does not move forward, and fails under its least count.
//!
//! What fails leaves the position and the fields as they were. Slots are
//! not put back: a number kept by an alternative that then failed stays.
//! Nothing names what an alternative holds, so no expression sees it.
//!
//! Two numbers come out of text. `spaces.length` is how many bytes a run
//! took, for a field of the sequence that is a run, read ahead or not: it
//! is kept in a slot when an expression asks. `next.spaces.length`, where
//! `next` reads a type ahead, is a value of that structure, given back by
//! its rule as for any field that holds a structure.
//!
//! A repetition that the check of the model knows never to move forward is
//! refused by name. Where only the bytes decide, the round that does not
//! move ends the loop.

use std::collections::BTreeSet;

use crate::expr::Expr;
use crate::model::check::{Fault, Wrong, faults};
use crate::model::deps::Place;
use crate::model::store::MAX_TEXT_DEPTH;
use crate::model::tree::Tree;
use crate::model::{Attr, Process, Text, What};
use crate::plan::build::{ahead, byte, check, choice, field, not, num, set, slot, sub};
use crate::plan::{ByteSet, Num, Op};

use super::fields::nothing;
use super::paths::{chain, members, past_its_stream, there};
use super::scope::Scope;
use super::{Asked, Cut, Lowerer, Reading};

/// A count that a plan cannot hold.
const COUNT: &str = "text/count of more than 32 bits";

/// What the lowering keeps for text, from one field to the next.
#[derive(Default)]
pub(super) struct Texts {
    /// How many texts are being written, one inside the other.
    depth: usize,
    /// The slots that take the length of the run about to be written: where
    /// it starts, and how long it is.
    measure: Option<(usize, usize)>,
    /// The repetitions that never move forward, each as a type and the
    /// place of the field in it. `None` until one is asked for.
    still: Option<BTreeSet<(usize, usize)>>,
}

/// The name under which the length of a run is kept, beside the names of
/// the fields whose number is kept: no field has a name with a point.
fn length_of(field: &str) -> String {
    format!("{field}.length")
}

/// What a field holds once what it reads ahead is taken off, and whether
/// anything was.
fn ahead_of(mut what: &What) -> (&What, bool) {
    let mut ahead = false;
    while let What::Text(Text::Ahead(held)) = what {
        (what, ahead) = (held, true);
    }
    (what, ahead)
}

/// One operation for several.
fn one(mut ops: Vec<Op>) -> Op {
    match ops.len() {
        1 => ops.remove(0),
        _ => Op::Seq(ops),
    }
}

impl<'a> Lowerer<'a> {
    /// A piece of text, in the field that `attr` is.
    pub(super) fn text(&mut self, scope: &mut Scope, attr: &'a Attr, text: &'a Text) -> Vec<Op> {
        if self.texts.depth == MAX_TEXT_DEPTH {
            let construct = format!("text/nested more than {MAX_TEXT_DEPTH} deep");
            return vec![self.no(scope, construct)];
        }
        // Nothing says what the value of a text is compared with.
        if attr.valid.is_some() {
            self.refuse(scope, "valid/on text");
        }
        if attr.extent.is_some() {
            self.refuse(scope, "text/in bytes that are counted or ended");
        }
        let place = (scope.ty, scope.place());
        let own = std::ptr::eq(attr, self.attr_at(scope.ty, scope.place()));
        let whole = matches!(&attr.what, What::Text(whole) if std::ptr::eq(whole, text));
        if own && whole {
            if self.compared.contains_key(&place) {
                self.refuse(scope, "expr/text compared with a constant");
            }
            self.texts.measure = self.measured(scope, attr);
        }
        self.texts.depth += 1;
        let ops = match text {
            Text::Run {
                set: class,
                min,
                max,
            } => {
                let cut = Cut::default();
                let encoding = self.encoding(scope.ty).or_else(|| Some("UTF-8".into()));
                let id = self.field(scope, attr, Reading::Text { encoding, cut });
                let read = field(id, self.run_of(scope, *class, *min, *max));
                match self.texts.measure.take() {
                    Some((start, length)) => vec![
                        set(start, Num::Pos),
                        read,
                        set(length, Num::Pos - slot(start)),
                    ],
                    None => vec![read],
                }
            }
            Text::Choice(alternatives) => {
                let mut found = Vec::new();
                for alternative in alternatives {
                    found.push(self.alternative(scope, attr, alternative));
                }
                vec![choice(found)]
            }
            Text::Ahead(held) => vec![ahead(one(self.element(scope, attr, held, None)))],
            Text::Not(held) => vec![not(one(self.element(scope, attr, held, None)))],
        };
        self.texts.depth -= 1;
        ops
    }

    /// The slots for the length of the run that a field of the sequence
    /// is, when an expression asks for it.
    fn measured(&mut self, scope: &mut Scope, attr: &Attr) -> Option<(usize, usize)> {
        let name = length_of(attr.id.as_ref()?);
        let run = matches!(ahead_of(&attr.what).0, What::Text(Text::Run { .. }));
        let asked = run && attr.repeat.is_none() && self.kept.contains(&(scope.ty, name.clone()));
        asked.then(|| (scope.borrow(), scope.hold(Some(&name))))
    }

    /// The longest run of a class, `most` bytes at most, `least` at least.
    fn run_of(&mut self, scope: &Scope, set: ByteSet, least: u64, most: Option<u64>) -> Op {
        let Ok(least) = u32::try_from(least) else {
            return self.no(scope, COUNT);
        };
        let Ok(most) = most.map(u32::try_from).transpose() else {
            return self.no(scope, COUNT);
        };
        match most {
            None => Op::Run { set, min: least },
            Some(most) if most < least => self.no(scope, "text/run whose most is under its least"),
            Some(0) => nothing(),
            Some(1) if least == 1 => byte(set),
            Some(most) => {
                // That many bytes of the class, when they are there.
                let all = sub(i64::from(most), Op::Run { set, min: most });
                match least == most {
                    true => all,
                    false => choice([all, Op::Run { set, min: least }]),
                }
            }
        }
    }

    /// One alternative of a choice: what it reads, when its `if` holds. One
    /// that has a name is a field of its own, held by the field of the
    /// choice.
    fn alternative(&mut self, scope: &mut Scope, holder: &'a Attr, alternative: &'a Attr) -> Op {
        if alternative.repeat.is_some() {
            self.refuse(scope, "text/alternative that is repeated");
        }
        if alternative.valid.is_some() {
            self.refuse(scope, "valid/on an alternative");
        }
        if alternative.parent.is_some() {
            self.refuse(scope, "attr/parent");
        }
        if let Some(relation) = &alternative.relation {
            let sum = usize::from(relation.is_checksum());
            self.refuse(scope, ["enrich/relation", "enrich/checksum"][sum]);
        }
        if !alternative.layers.is_empty() {
            self.refuse(scope, "enrich/layer");
        }
        if let Some(process) = &alternative.process {
            let name = match process {
                Process::Xor(_) => "xor",
                Process::Rol(_) => "rol",
                Process::Ror(_) => "ror",
                Process::Zlib => "zlib",
                Process::Custom { .. } => "custom",
            };
            self.refuse(scope, format!("process/{name}"));
        }
        let mut ops = Vec::new();
        if let Some(cond) = &alternative.cond {
            let holds = self.num(scope, cond);
            scope.flush(&mut ops);
            ops.push(check(holds));
        }
        match &alternative.id {
            None => ops.extend(self.element(scope, alternative, &alternative.what, None)),
            Some(id) => {
                let holds = self.field(scope, holder, Reading::Structure);
                let path = &self.nodes[scope.ty].path;
                let outer = std::mem::replace(&mut scope.at, format!("{path}/{id}"));
                let read = self.element(scope, alternative, &alternative.what, None);
                scope.at = outer;
                ops.push(field(holds, one(read)));
            }
        }
        one(ops)
    }

    /// As many rounds as read and move forward, `least` at least, as the
    /// field `id`. `next` counts a round, where rounds are counted, and
    /// `value` is the slot that keeps the number of an element.
    pub(super) fn many(
        &mut self,
        scope: &mut Scope,
        (id, least): (u32, u64),
        mut round: Vec<Op>,
        (next, value): (Option<Op>, Option<usize>),
    ) -> Vec<Op> {
        if self.still(scope.ty, scope.place()) {
            let construct = "text/as many as read of what never moves forward";
            return vec![self.no(scope, construct)];
        }
        let Ok(min) = u32::try_from(least) else {
            return vec![self.no(scope, COUNT)];
        };
        // A round that does not move forward is not one: it must not count.
        if let Some(next) = next {
            let start = scope.borrow_for_long();
            round.insert(0, set(start, Num::Pos));
            round.push(check(Num::Pos.is_not(slot(start))));
            round.push(next);
        }
        // Nor may it, or a round that fails, say anything of the last
        // element. Slots are not put back: what a round keeps for later is
        // set aside before it, and taken again after the last.
        let place = scope.place();
        let given = |(at, _, kept): &(usize, Asked, usize)| (*at == place).then_some(*kept);
        let kinds = [scope.kinds.get(&place), scope.which.get(&place)];
        let kept = value
            .into_iter()
            .chain(kinds.into_iter().flatten().copied());
        let kept: Vec<usize> = kept.chain(scope.members.iter().filter_map(given)).collect();
        let mut after = Vec::new();
        for kept in kept {
            let aside = scope.borrow_for_long();
            round.insert(0, set(aside, slot(kept)));
            after.push(set(kept, slot(aside)));
        }
        let body = Box::new(one(round));
        after.insert(0, field(id, Op::Many { min, body }));
        after
    }

    /// Whether the check of the model says that the field at this place is
    /// repeated and never moves forward.
    fn still(&mut self, ty: usize, place: usize) -> bool {
        let library = self.library;
        let nodes = &self.nodes;
        let still = self.texts.still.get_or_insert_with(|| {
            let found = faults(&Tree::new(library));
            let place = |fault: &Fault| {
                let after = nodes[fault.ty].ty.seq.len();
                match fault.place? {
                    Place::Seq(index) => Some((fault.ty, index)),
                    Place::Instance(index) => Some((fault.ty, after + index)),
                    Place::Endian | Place::Param(_) => None,
                }
            };
            let still =
                |fault: &&Fault| fault.wrong == Wrong::NeverMoves && fault.inside.is_empty();
            found.iter().filter(still).filter_map(place).collect()
        });
        still.contains(&(ty, place))
    }

    /// A number that text gives: how long a run is, or a value of a
    /// structure that is read ahead. Nothing for anything else.
    pub(super) fn of_text(&mut self, scope: &mut Scope, whole: &Expr) -> Option<Num> {
        let names = chain(whole)?;
        let (first, rest) = names.split_first()?;
        let ty = self.nodes[scope.ty].ty;
        if ty.params.iter().any(|param| param.id == *first) {
            return None;
        }
        let named = |attr: &Attr| attr.id.as_deref() == Some(*first);
        let field = ty.seq.iter().position(named)?;
        let attr = &ty.seq[field];
        if attr.repeat.is_some() {
            return None;
        }
        let unread = "expr/field that is not read yet";
        match (ahead_of(&attr.what), rest) {
            ((What::Text(Text::Run { .. }), _), ["length"]) => {
                if field >= scope.known() {
                    return Some(self.bad(scope, unread));
                }
                // A run that is passed over has no length to give.
                if attr.cond.is_some() {
                    return Some(self.bad(scope, "expr/length of text that has an if"));
                }
                let name = length_of(first);
                self.changed |= self.kept.insert((scope.ty, name.clone()));
                Some(scope.held.get(&name).map_or(num(0), |&held| slot(held)))
            }
            ((What::User { path, .. }, true), [_, ..]) => {
                if field >= scope.read {
                    return Some(self.bad(scope, unread));
                }
                if past_its_stream(rest) {
                    let construct = "expr/stream of a structure, other than its size";
                    return Some(self.bad(scope, construct));
                }
                let Some(callee) = self.find_type(scope.ty, path) else {
                    return Some(self.bad(scope, "type/not found"));
                };
                Some(self.given_ahead(scope, field, (callee, members(rest))))
            }
            _ => None,
        }
    }

    /// The slot of a value that a structure read ahead gives back. Asking
    /// for it is what makes the rule of the structure give it and the field
    /// keep it, the next time everything is written.
    fn given_ahead(&mut self, scope: &mut Scope, field: usize, asked: Asked) -> Num {
        let (callee, value) = &asked;
        let gives = self.gives.entry(*callee).or_default();
        if !gives.contains(value) {
            gives.push(value.clone());
            self.changed = true;
        }
        let of_field = self.asked.entry((scope.ty, field)).or_default();
        if !of_field.contains(&asked) {
            of_field.push(asked.clone());
            self.changed = true;
        }
        self.hand_on(scope, *callee, value);
        let kept = |(at, of, _): &&(usize, Asked, usize)| *at == field && *of == asked;
        let found = scope.members.iter().find(kept);
        let found = found.map_or(num(0), |(.., kept)| slot(*kept));
        if self.may_miss(&asked) {
            let (callee, value) = asked;
            let there = self.given_ahead(scope, field, (callee, there(value)));
            scope.demand(there, Vec::new());
        }
        found
    }
}
