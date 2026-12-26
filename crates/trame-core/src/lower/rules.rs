//! Rules: the one of each type, for each byte order it is read in, its body,
//! and the sequence of fields in it.

use std::collections::{BTreeSet, HashMap};

use crate::model::{Endian, InstanceBody, Type};
use crate::plan::build::case;
use crate::plan::{MAX_SLOTS, Num, Op, Rule};

/// Numbers a rule that the lowering writes may keep, parameters included,
/// and numbers it may give back.
///
/// A plan may say more ([`MAX_SLOTS`]), and both engines run it. The
/// lowering stops here because an instance that is left out for the numbers
/// it needs is worked on until the bound is met, and each number that a
/// rule takes is handed wherever the rule is called. That work has a bound
/// of its own ([`MAX_WORK`](super::MAX_WORK)), and this one was tried
/// again under it. No description of Kaitai's gallery meets this one: with
/// 64, and with the bound of a plan, they are lowered to the same plans in
/// the same time. The one that keeps the most is `ml/gguf`, with 30
/// numbers in a rule. It goes up when a description is found that a higher
/// bound reads.
pub const MAX_KEPT: usize = 32;

const _: () = assert!(MAX_KEPT <= MAX_SLOTS);
use crate::prim::Order;

use super::bits::Entered;
use super::divisions::guard;
use super::scope::{It, Scope};
use super::wandering::Where;
use super::{Key, Lowerer};

impl<'a> Lowerer<'a> {
    /// The byte order a type says, or the nearest type around it, and which
    /// of them says it.
    pub(super) fn endian(&self, ty: usize) -> Option<(usize, &'a Endian)> {
        let mut at = Some(ty);
        while let Some(index) = at {
            let node = &self.nodes[index];
            if let Some(endian) = &node.ty.endian {
                return Some((index, endian));
            }
            at = node.parent;
        }
        None
    }

    /// The rule of a type for a caller that reads in this order. The order
    /// of the caller only counts for a type whose order is computed by a
    /// type around it.
    pub(super) fn key(&self, ty: usize, caller: Option<Order>, entered: Entered) -> Key {
        let order = match self.endian(ty) {
            Some((_, Endian::Fixed(order))) => Some(*order),
            Some((by, Endian::Switch(_))) if by != ty => caller,
            _ => None,
        };
        (ty, order, entered)
    }

    /// The index of a rule, written later if it is new.
    pub(super) fn rule(&mut self, key: Key) -> usize {
        if let Some(&index) = self.index.get(&key) {
            return index;
        }
        let index = self.rules.len();
        self.rules.push(None);
        self.index.insert(key, index);
        self.queue.push((key, index));
        index
    }

    pub(super) fn body(&mut self, key: Key) -> Rule {
        let (index, order, entered) = key;
        let ty = self.nodes[index].ty;
        let path = self.nodes[index].path.clone();
        self.spend(&path, 1);
        let params = ty.params.len() + self.needs.get(&key).map_or(0, Vec::len);
        let mut scope = Scope {
            key,
            ty: index,
            order,
            slots: params,
            held: HashMap::new(),
            members: Vec::new(),
            kinds: HashMap::new(),
            which: HashMap::new(),
            among: BTreeSet::new(),
            read: 0,
            reading: None,
            done: BTreeSet::new(),
            early: Vec::new(),
            needed: None,
            leaving: false,
            perhaps: false,
            tried: false,
            unsettled: HashMap::new(),
            left: BTreeSet::new(),
            flags: HashMap::new(),
            away: None,
            resumes: None,
            ahead: true,
            stream: None,
            own: false,
            bits: None,
            shared: [None; 4],
            taken: Num::Const(0),
            past: false,
            moved: false,
            ends: false,
            calling: false,
            it: It::Nothing,
            index: None,
            step: 0,
            at: path.clone(),
            depth: 0,
            expanding: Vec::new(),
            before: Vec::new(),
            busy: Vec::new(),
            lasting: Vec::new(),
            spare: Vec::new(),
            given_back: Vec::new(),
            rested: 0,
            places: HashMap::new(),
            counts: HashMap::new(),
            added: false,
            within: 0,
            again: None,
            home: None,
            doubt: None,
            handed: Vec::new(),
            made: Vec::new(),
            alone: None,
            worked: HashMap::new(),
            wanders: Where::default(),
        };
        self.enter(&mut scope, entered);
        let told = self.told_first(&mut scope, key);
        let mut body = match &ty.endian {
            // The order is computed here: the sequence is written once for
            // each order, and the number chooses.
            Some(Endian::Switch(choice)) => {
                let (on, keys) = self.chosen(&mut scope, choice);
                let mut before = Vec::new();
                scope.flush(&mut before);
                let (mut cases, mut default) = (Vec::new(), None);
                // What the order depends on is read before it is known.
                let mut ops = std::mem::take(&mut scope.early);
                let done = scope.done.clone();
                for ((_, order), key) in choice.cases.iter().zip(keys) {
                    scope.order = Some(*order);
                    scope.done.clone_from(&done);
                    let body = self.seq(&mut scope, ty);
                    match key {
                        None => default = Some(Box::new(body)),
                        Some(value) => cases.push(case(value, body)),
                    }
                }
                // Which order it was is not known after it.
                scope.order = None;
                ops.append(&mut before);
                ops.push(Op::Switch { on, cases, default });
                match ops.len() {
                    1 => ops.remove(0),
                    _ => Op::Seq(ops),
                }
            }
            _ => self.seq(&mut scope, ty),
        };
        // What its callers ask of it, worked out where it ends.
        scope.ahead = false;
        scope.release();
        self.worths(&mut scope);
        let gives = self.gives.get(&index).cloned().unwrap_or_default();
        let gives: Vec<Num> = gives
            .iter()
            .map(|give| {
                scope.among = self.among_of(index, give);
                self.giving(&mut scope, give)
            })
            .collect();
        if !scope.before.is_empty() {
            // No level more than the sequence takes.
            let mut whole = match body {
                Op::Seq(ops) => ops,
                op => vec![op],
            };
            scope.flush(&mut whole);
            body = Op::Seq(whole);
        }
        if !told.is_empty() {
            body = Op::Seq(told.into_iter().chain([body]).collect());
        }
        body = self.own_place_kept(&mut scope, body);
        body = self.ahead_first(&mut scope, params, body);
        guard(&mut body);
        if gives.len() > MAX_KEPT {
            let construct = format!("type/more than {MAX_KEPT} values given back");
            self.refuse(&scope, construct);
        }
        if scope.slots > MAX_KEPT {
            self.refuse(&scope, format!("type/more than {MAX_KEPT} values kept"));
        }
        let decided = matches!(self.endian(index), Some((_, Endian::Switch(_))));
        let name = match order.filter(|_| decided) {
            Some(Order::Little) => format!("{path}@le"),
            Some(Order::Big) => format!("{path}@be"),
            None => path,
        };
        let name = match entered {
            Some(taken) => format!("{name}@{}", taken.first()),
            None => name,
        };
        let name = self.named_again(index, name);
        let rule = Rule {
            name,
            params,
            slots: scope.slots,
            body,
            gives,
        };
        self.held_to_what_it_was(index, &rule);
        rule
    }

    fn seq(&mut self, scope: &mut Scope, ty: &'a Type) -> Op {
        let path = self.nodes[scope.ty].path.clone();
        let mut ops = Vec::new();
        scope.is_begun();
        ops.extend(self.shared_before(scope));
        // Where each field stands in a byte.
        let stands = self.stands(scope.ty, scope.key.2);
        for (index, attr) in ty.seq.iter().enumerate() {
            let name = match &attr.id {
                Some(id) => id.clone(),
                None => format!("_unnamed{index}"),
            };
            scope.at = format!("{path}/{name}");
            scope.read = index;
            if !self.spend(&scope.at, 1) {
                break;
            }
            ops.extend(self.stand(scope, attr, stands[index]));
            scope.release();
            ops.extend(self.piece(scope, attr));
        }
        // How many bits the last field left taken stays said: a caller
        // may ask.
        scope.bits = None;
        scope.read = ty.seq.len();
        if let Some(index) = self.read_for_the_next(scope) {
            self.read_at(scope, index, true);
        }
        scope.is_read();
        self.left_by_run(scope);
        for (index, instance) in ty.instances.iter().enumerate() {
            let InstanceBody::Read { .. } = instance.body else {
                continue;
            };
            // Nothing asked for it where the sequence was read: a file in
            // which it cannot be read does without it.
            // A first type that is read again reads the same instances
            // both ways.
            let one = (self.first_of(scope.ty), index);
            if self.wanted.contains(&one) {
                for before in self.read_before(scope, index) {
                    self.read_at(scope, before, false);
                }
                self.read_at(scope, index, false);
            } else if !scope.done.contains(&index) {
                self.aside.insert(one);
            }
        }
        ops.append(&mut scope.early);
        scope.at = path;
        Op::Seq(ops)
    }
}
