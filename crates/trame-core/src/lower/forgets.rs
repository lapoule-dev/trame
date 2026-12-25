//! The byte that a stream forgets when an instance is read elsewhere.
//!
//! Kaitai keeps with a stream the bits left of the byte that the last bit
//! field took from. It goes to where an instance is when an expression first
//! names it, then back: the stream then forgets those bits, and what is read
//! next starts at the next byte.
//!
//! ```text
//! seq: [{id: x, type: b3}, {id: z, type: b5, if: far == 5}]
//! instances: {far: {pos: 4, type: u1}}
//! ```
//!
//! A plan reads the instance before the field that names it, and no plan
//! moves the bits: where one is named says it. A slot keeps whether the
//! instance was asked for, and where it is for the first time, and that is
//! reached, the byte begun is passed ([`Lowerer::asks_from_a_byte`]). So
//! how many bits are taken there is no longer known, and the slot that says
//! it (`bits`) is told.
//!
//! That is done of what a field of the sequence asks of the instances of its
//! own type: before it reads anything, in its `if`, its count and what it
//! chooses a type by, and once it has, in its `valid` and its `repeat-until`
//! ([`Moves`]). It is done too of what a structure asks of the instances of
//! those above it in the stream: whether something asked before is told from
//! one to the other ([`super::asked_before`]). Anywhere else where a byte may
//! be begun, asking is refused: in what a type is handed, in what is worked
//! out whether it is used or not, for one that another instance may have asked
//! for before, for one in another stream and for one that depends on where the
//! stream is.

use std::cell::{OnceCell, RefCell};
use std::collections::{BTreeSet, HashMap, HashSet};
use std::rc::Rc;

use crate::expr::Expr;
use crate::model::{Attr, Endian, InstanceBody, Type};
use crate::plan::build::{case, set, skip, slot, switch_or};
use crate::plan::{Num, Op};

use super::asked_before::{One, Sites};
use super::bits::Taken;
use super::fields::nothing;
use super::scope::Scope;
use super::unplaced::{Said, said};
use super::{Key, Lowerer};

pub(super) const BEFORE: &str = "bits/before an instance that an expression needs";

/// When a field may ask for an instance that is read elsewhere.
#[derive(Clone, Copy, Default)]
pub(super) struct Moves {
    /// Before it reads anything.
    before: bool,
    /// Before each element, to choose its type.
    each: bool,
    /// Once it has read something: an element, when it is repeated.
    after: bool,
}

impl Moves {
    /// The bits that may be taken where a field starts to read, from those
    /// that the fields before it left.
    pub(super) fn first(self, taken: Taken) -> Taken {
        forgotten(self.before || self.each, taken)
    }

    /// The same where an element starts, from those that the one before it
    /// left.
    pub(super) fn next(self, taken: Taken) -> Taken {
        forgotten(self.each, taken)
    }

    /// The same once it is read and checked, from those that it left.
    pub(super) fn last(self, taken: Taken) -> Taken {
        forgotten(self.after, taken)
    }

    /// Whether each element may leave another place in its byte than the
    /// bits that it takes do.
    pub(super) fn between(self) -> bool {
        self.after
    }
}

/// The bits that may be taken once something is asked for, when it may be an
/// instance that is read elsewhere.
fn forgotten(asked: bool, taken: Taken) -> Taken {
    match asked && taken.inside() {
        true => taken.or(Taken::NONE),
        false => taken,
    }
}

/// What is known of a library, once for all, and of its fields.
#[derive(Default)]
pub(super) struct Known {
    /// Whether it has bit fields and instances that are read at a position.
    any: OnceCell<bool>,
    /// The names that are written as members of anything: what may be asked
    /// for from another structure.
    members: OnceCell<HashSet<String>>,
    /// For each type, one of those that are read in the same stream: the
    /// same for all of them.
    streams: OnceCell<Vec<usize>>,
    /// When a field asks, by where it is in memory: only for the fields of a
    /// sequence, which stay there.
    moves: RefCell<HashMap<*const Attr, Moves>>,
    /// The instances that a rule may ask for where a byte is begun.
    asked: RefCell<HashMap<Key, Rc<BTreeSet<usize>>>>,
    /// What the types ask for while their sequences are read.
    pub(super) sites: OnceCell<Sites>,
    /// The instances of which it is told from one structure to another
    /// whether something asked for them.
    pub(super) followed: BTreeSet<One>,
    /// The arrays, each by its type and its place there, of which an element
    /// may start past a byte that was not finished: none is found by how
    /// many bits those before it have.
    pub(super) broken: BTreeSet<(usize, usize)>,
}

/// The name under which a rule keeps whether something asked for an
/// instance. No field has such a name.
pub(super) fn asked_as(id: &str) -> String {
    format!("{id} was asked for")
}

impl Lowerer<'_> {
    /// Whether a type may ask for an instance that is read elsewhere while a
    /// byte is begun: whether the library has both.
    fn may_forget(&self) -> bool {
        *self.forgets.any.get_or_init(|| {
            let mut instances = self.nodes.iter().flat_map(|node| &node.ty.instances);
            instances.any(|one| elsewhere(&one.body)) && self.has_bits()
        })
    }

    /// The instances of a type that these expressions of it may ask for and
    /// that are read at a position.
    fn placed_in(&self, ty: usize, exprs: Vec<&Expr>) -> BTreeSet<usize> {
        let node = self.nodes[ty].ty;
        let (mut found, mut known, mut left) = (BTreeSet::new(), BTreeSet::new(), exprs);
        while let Some(expr) = left.pop() {
            left.extend(expr.parts());
            let name = match expr {
                Expr::Name(name) => name,
                Expr::Member(of, name) if self.is_itself(ty, of) => name,
                _ => continue,
            };
            let handed = node.params.iter().any(|param| param.id == *name);
            let index = node.instances.iter().position(|one| one.id == *name);
            let Some(index) = index.filter(|index| !handed && known.insert(*index)) else {
                continue;
            };
            match &node.instances[index].body {
                InstanceBody::Value { value, cond, .. } => {
                    left.extend([value].into_iter().chain(cond));
                }
                body if elsewhere(body) => _ = found.insert(index),
                InstanceBody::Read { .. } => {}
            }
        }
        found
    }

    /// Whether an expression is the type that writes it, as its root.
    pub(super) fn is_itself(&self, ty: usize, expr: &Expr) -> bool {
        self.nodes[ty].parent.is_none() && matches!(expr, Expr::Name(name) if name == "_root")
    }

    /// The instances of its type that a field may ask for: before it reads
    /// anything, before each element, and once it has read one.
    fn may_ask(&self, ty: usize, attr: &Attr) -> [BTreeSet<usize>; 3] {
        let instances = &self.nodes[ty].ty.instances;
        if !instances.iter().any(|one| elsewhere(&one.body)) {
            return Default::default();
        }
        [
            &[Said::Cond, Said::Count][..],
            &[Said::On],
            &[Said::Until, Said::Valid],
        ]
        .map(|when| {
            let said = said(attr)
                .into_iter()
                .filter(|(said, _)| when.contains(said));
            self.placed_in(ty, said.map(|(_, expr)| expr).collect())
        })
    }

    /// When a field of the sequence of a type may ask for such an instance.
    /// Never for one of its instances: nothing goes on from the bits that
    /// they leave.
    pub(super) fn moves(&self, ty: usize, attr: &Attr) -> Moves {
        if !self.may_forget() {
            return Moves::default();
        }
        let at = std::ptr::from_ref(attr);
        if let Some(known) = self.forgets.moves.borrow().get(&at) {
            return *known;
        }
        let mut seq = self.nodes[ty].ty.seq.iter();
        if !seq.any(|one| std::ptr::eq(one, attr)) {
            return Moves::default();
        }
        let [before, each, after] = [
            &[Said::Cond, Said::Count][..],
            &[Said::On],
            &[Said::Until, Said::Valid],
        ]
        .map(|when| self.asks_placed(ty, attr, when));
        let moves = Moves {
            before,
            each,
            after,
        };
        self.forgets.moves.borrow_mut().insert(at, moves);
        moves
    }

    /// The instances of its type that a rule may ask for where a byte is
    /// begun: where one is first asked for matters for these alone.
    fn asked_in_a_byte(&self, key: Key) -> Rc<BTreeSet<usize>> {
        if let Some(known) = self.forgets.asked.borrow().get(&key) {
            return known.clone();
        }
        let seq = &self.nodes[key.0].ty.seq;
        let each = seq.iter().zip(self.stands(key.0, key.2));
        let asked = each.flat_map(|(attr, bits)| {
            let [before, each, after] = self.may_ask(key.0, attr);
            let (starts, ends) = (bits.before.inside(), bits.after.inside());
            let kept = [(before, starts), (each, starts || ends), (after, ends)];
            let kept = kept.into_iter().filter(|(_, inside)| *inside);
            kept.flat_map(|(asked, _)| asked)
        });
        let asked: Rc<BTreeSet<usize>> = Rc::new(asked.collect());
        self.forgets.asked.borrow_mut().insert(key, asked.clone());
        asked
    }

    /// Says that what is being written names an instance of its type that is
    /// read at a position: `before` when it was read already, whatever the
    /// file says. Where nothing asked for it and a byte is begun, that byte
    /// is passed.
    pub(super) fn asks_from_a_byte(&mut self, scope: &mut Scope, index: usize, before: bool) {
        // Nothing goes on from the bits left once the sequence is read, and
        // an element that is read again was read before.
        let (ty, one) = (self.nodes[scope.ty].ty, (scope.ty, index));
        // Whoever is handed one that is followed says when it asks for it.
        let followed = self.follows(one);
        if followed && scope.doubt.is_some() {
            return;
        }
        if scope.read >= ty.seq.len() || scope.again.is_some() || !self.may_forget() {
            return;
        }
        let InstanceBody::Read {
            pos: pos @ Some(_),
            io,
            attr,
        } = &ty.instances[index].body
        else {
            // It goes nowhere.
            return;
        };
        let begun = scope.taken != Num::Const(0);
        let known = followed || self.asked_in_a_byte(scope.key).contains(&index);
        let another = self.other_stream(scope.ty, (pos.as_ref(), io.as_ref()));
        let another = another.is_some();
        if !(begun || known) || before && another {
            return;
        }
        let id = &ty.instances[index].id;
        let others = known && self.members().contains(id) && !self.follow(one);
        // Where it is asked for has to be known, and that it is the first
        // time or not.
        let sure = known && scope.reading.is_none() && scope.doubt.is_none() && !others;
        let here = match &scope.taken {
            Num::Slot(_) => {
                !scope.calling && !another && attr.cond.is_none() && !self.wanders(scope.ty, index)
            }
            _ => !begun,
        };
        if !(sure && here) {
            self.refuse(scope, BEFORE);
            return;
        }
        self.asks_followed(scope, one, begun);
    }

    /// Says that something asks for an instance here. The first time that
    /// something does, the byte that is begun is passed when the stream
    /// `forgets` it.
    pub(super) fn asks_followed(&mut self, scope: &mut Scope, one: One, forgets: bool) {
        let asked = self.asked_already(scope, one);
        let mut first = vec![set(asked, 1)];
        if forgets {
            scope.moved = true;
            self.ends_known(scope);
            first.push(scope.forget_byte());
            if scope.index.is_some() {
                let array = (scope.ty, scope.place());
                self.changed |= self.forgets.broken.insert(array);
            }
        }
        let first = switch_or(slot(asked), [case(0, Op::Seq(first))], nothing());
        scope.before.push(first);
    }

    /// Refuses a field that asks whether its stream ends and for an instance
    /// that has it forget a byte: a stream does not end where bits are left,
    /// and which of the two is asked first is not followed.
    pub(super) fn ends_known(&mut self, scope: &Scope) {
        if scope.moved && scope.ends {
            self.refuse(scope, BEFORE);
        }
    }

    /// Whether what a field says in one of these ways may ask for an instance
    /// that a structure of its stream reads at a position.
    fn asks_placed(&self, ty: usize, attr: &Attr, when: &[Said]) -> bool {
        let said = said(attr).into_iter();
        let exprs = said.filter(|(said, _)| when.contains(said));
        let asked = self.asked_in(ty, exprs.map(|(_, expr)| expr).collect());
        let mut others = asked.above.union(&asked.lost);
        !asked.own.is_empty() || others.any(|one| self.may_share(ty, one.0))
    }

    /// Looks at what a field asks for of the other structures of its stream
    /// where a byte is begun: whether something asked for it before has to be
    /// told from one to the other ([`asked_before`](super::asked_before)). It
    /// is refused where that cannot be.
    pub(super) fn asks_no_other(&mut self, scope: &Scope, attr: &Attr, [starts, ends]: [bool; 2]) {
        if !(starts || ends) || !self.may_forget() {
            return;
        }
        for (when, expr) in said(attr) {
            let begun = match when {
                Said::Cond | Said::Count | Said::Args => starts,
                Said::On => starts || ends,
                Said::Until | Said::Valid => ends,
                Said::Size | Said::Later => false,
            };
            if !begun {
                continue;
            }
            let asked = self.asked_in(scope.ty, vec![expr]);
            let shares = |one: &&One| self.may_share(scope.ty, one.0);
            let mut lost = asked.lost.iter().any(|one| shares(&one));
            let above: Vec<One> = asked.above.iter().filter(shares).copied().collect();
            for one in above {
                lost |= !self.follow(one);
            }
            if lost {
                self.refuse(scope, BEFORE);
                return;
            }
        }
    }

    /// For each type, one of those that may be read in the same stream: the
    /// same for all of them.
    pub(super) fn streams_shared(&self) -> &[usize] {
        self.forgets.streams.get_or_init(|| self.same_stream())
    }

    /// The same, found once. An instance that names its stream is taken to
    /// be read in that of its type.
    fn same_stream(&self) -> Vec<usize> {
        let mut one: Vec<usize> = (0..self.nodes.len()).collect();
        fn first(one: &mut [usize], mut ty: usize) -> usize {
            while one[ty] != ty {
                one[ty] = one[one[ty]];
                ty = one[ty];
            }
            ty
        }
        for (ty, node) in self.nodes.iter().enumerate() {
            let read = node.ty.instances.iter().filter_map(|one| match &one.body {
                InstanceBody::Read { attr, .. } => Some(&**attr),
                InstanceBody::Value { .. } => None,
            });
            let shared = node.ty.seq.iter().chain(read);
            for attr in shared.filter(|attr| attr.extent.is_none()) {
                for path in Self::types_of(attr) {
                    if let Some(callee) = self.find_type(ty, path) {
                        let (a, b) = (first(&mut one, ty), first(&mut one, callee));
                        one[a] = b;
                    }
                }
            }
        }
        (0..one.len()).map(|ty| first(&mut one, ty)).collect()
    }

    /// The names that the types of the library write as members of anything.
    /// What a type names of itself is not one.
    fn members(&self) -> &HashSet<String> {
        self.forgets.members.get_or_init(|| {
            let mut found = HashSet::new();
            for (ty, node) in self.nodes.iter().enumerate() {
                let mut left = written(node.ty);
                while let Some(expr) = left.pop() {
                    left.extend(expr.parts());
                    if let Expr::Member(base, name) = expr
                        && !self.is_itself(ty, base)
                    {
                        found.insert(name.clone());
                    }
                }
            }
            found
        })
    }
}

/// Whether an instance is read at a position.
pub(super) fn elsewhere(body: &InstanceBody) -> bool {
    matches!(body, InstanceBody::Read { pos: Some(_), .. })
}

/// The expressions of a type, but for those of the types inside it.
pub(super) fn written(ty: &Type) -> Vec<&Expr> {
    let mut all = Vec::new();
    if let Some(Endian::Switch(choice)) = &ty.endian {
        all.push(&choice.on);
        all.extend(choice.cases.iter().filter_map(|(key, _)| key.as_ref()));
    }
    for instance in &ty.instances {
        match &instance.body {
            InstanceBody::Value { value, cond, .. } => all.extend([value].into_iter().chain(cond)),
            InstanceBody::Read { pos, io, attr } => {
                all.extend(pos.iter().chain(io));
                all.extend(said(attr).into_iter().map(|(_, expr)| expr));
            }
        }
    }
    let fields = ty.seq.iter().flat_map(said);
    all.extend(fields.map(|(_, expr)| expr));
    all
}

impl Scope {
    /// Passes the byte that is begun, when one is: no bit of it is taken any
    /// more.
    fn forget_byte(&mut self) -> Op {
        let count = self.count_slot();
        let mut ops = vec![set(count, 0)];
        // The field that follows starts at a whole byte: the plan is there.
        if !self.past {
            ops.insert(0, skip(1));
        }
        switch_or(slot(count), [case(0, nothing())], Op::Seq(ops))
    }
}
