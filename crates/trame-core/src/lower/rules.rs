//! Rules: the one of each type, for each byte order it is read in, its body,
//! and the sequence of fields in it.

use std::collections::{BTreeSet, HashMap};

use crate::model::{Endian, InstanceBody, Type, What};
use crate::plan::build::case;
use crate::plan::{MAX_SLOTS, Num, Op, Rule};
use crate::prim::Order;

use super::bits::Bits;
use super::divisions::{divides, guard};
use super::refusals::HANDED;
use super::scope::{It, Scope};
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
    pub(super) fn key(&self, ty: usize, caller: Option<Order>) -> Key {
        match self.endian(ty) {
            Some((_, Endian::Fixed(order))) => (ty, Some(*order)),
            Some((by, Endian::Switch(_))) if by != ty => (ty, caller),
            _ => (ty, None),
        }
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
        let (index, order) = key;
        let ty = self.nodes[index].ty;
        let path = self.nodes[index].path.clone();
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
            away: None,
            ahead: true,
            stream: None,
            own: false,
            bits: None,
            it: It::Nothing,
            index: None,
            at: path.clone(),
            depth: 0,
            expanding: Vec::new(),
            before: Vec::new(),
            busy: Vec::new(),
            lasting: Vec::new(),
            spare: Vec::new(),
            places: HashMap::new(),
            counts: HashMap::new(),
            added: false,
            again: None,
            home: None,
            doubt: None,
            handed: Vec::new(),
        };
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
                        Some(Some(value)) => cases.push(case(value, body)),
                        Some(None) => self.refuse(&scope, "switch/case that is not a constant"),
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
        let gives = self.gives.get(&index).cloned().unwrap_or_default();
        let gives: Vec<Num> = gives
            .iter()
            .map(|give| {
                scope.among = self.among_of(index, give);
                self.handed(&mut scope, index, give, give)
            })
            .collect();
        if !scope.before.is_empty() {
            let mut whole = vec![body];
            scope.flush(&mut whole);
            body = Op::Seq(whole);
        }
        // It is worked out whether a caller comes to use it or not, so
        // nothing there can stand for the error of a division by zero.
        if gives.iter().any(divides) {
            self.refuse(&scope, HANDED);
        }
        guard(&mut body);
        if gives.len() > MAX_SLOTS {
            let construct = format!("type/more than {MAX_SLOTS} values given back");
            self.refuse(&scope, construct);
        }
        if scope.slots > MAX_SLOTS {
            self.refuse(&scope, format!("type/more than {MAX_SLOTS} values kept"));
        }
        let decided = matches!(self.endian(index), Some((_, Endian::Switch(_))));
        let name = match order.filter(|_| decided) {
            Some(Order::Little) => format!("{path}@le"),
            Some(Order::Big) => format!("{path}@be"),
            None => path,
        };
        Rule {
            name,
            params,
            slots: scope.slots,
            body,
            gives,
        }
    }

    fn seq(&mut self, scope: &mut Scope, ty: &'a Type) -> Op {
        let path = self.nodes[scope.ty].path.clone();
        let mut ops = Vec::new();
        // The byte that the last bit field left unfinished: how many of its
        // bits are taken, and in which order.
        let mut unfinished: Option<(usize, Order)> = None;
        for (index, attr) in ty.seq.iter().enumerate() {
            let name = match &attr.id {
                Some(id) => id.clone(),
                None => format!("_unnamed{index}"),
            };
            scope.at = format!("{path}/{name}");
            scope.read = index;
            scope.bits = None;
            if let What::Bits { width, order } = attr.what {
                let order = order.unwrap_or_else(|| self.bit_order(scope.ty));
                let (taken, before) = unfinished.unwrap_or((0, order));
                let next = ty.seq.get(index + 1).map(|next| &next.what);
                scope.bits = Some(Bits {
                    taken,
                    order,
                    turned: before != order,
                    followed: matches!(next, Some(What::Bits { .. })),
                });
                let left = (taken + usize::from(width)) % 8;
                unfinished = (left != 0).then_some((left, order));
            } else {
                unfinished = None;
            }
            scope.release();
            ops.extend(self.attr(scope, attr));
        }
        scope.bits = None;
        scope.read = ty.seq.len();
        for (index, instance) in ty.instances.iter().enumerate() {
            let InstanceBody::Read { .. } = instance.body else {
                continue;
            };
            if self.wanted.contains(&(scope.ty, index)) {
                self.reach(scope, index);
            } else if !scope.done.contains(&index) {
                self.aside.insert((scope.ty, index));
            }
        }
        ops.append(&mut scope.early);
        scope.at = path;
        Op::Seq(ops)
    }
}
