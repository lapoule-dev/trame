//! Units: a rule as a code generator sees it.
//!
//! The code of a rule depends on its body and on nothing else of its plan:
//! not on where the rule stands, not on which rules it calls, not on which
//! fields it records. So a rule is compiled as a [`Unit`]: its body, with
//! the rules it calls and the fields it records numbered from zero in the
//! order they first appear. Two rules with the same unit run the same code,
//! in one plan or in two, and a rule that is already compiled is not
//! compiled again.
//!
//! One thing of its plan is part of a unit: whether the plan has other
//! streams than the input ([`Op::Decode`], [`Op::Make`]), for a rule that
//! holds an [`Op::At`]. Where there is one stream, the code of a place looks
//! for no other; where there may be more, it does. Those are two codes, so they are two units,
//! written with two tags. A rule without a place is the same unit in both.
//!
//! The key of a unit is the hash of a fixed writing of it, below. Changing
//! that writing changes every key: caches then start again from nothing.

use super::{ByteSet, Change, Decoder, Given, Make, Num, NumOp, Op, Piece, Plan, Rule};
use crate::hash::Hash;
use std::collections::HashMap;

/// What a rule is to a code generator.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Unit {
    /// Two rules with the same key run the same code.
    pub key: Hash,
    /// The rule each call number stands for, in this rule's plan.
    pub calls: Vec<usize>,
    /// The field each field number stands for, in this rule's plan.
    pub fields: Vec<u32>,
    /// How many bytes the writing of the unit takes: how much there is to
    /// compile.
    pub size: usize,
    /// Whether an [`Op::At`] of the rule may go to another stream than the
    /// one being read: the rule holds one, and its plan has some. It is part
    /// of the key.
    pub crosses: bool,
}

impl Plan {
    /// Each rule as the unit it is in this plan, in the order of the rules.
    ///
    /// Call it on checked plans only: it recurses as deep as rules nest.
    pub fn units(&self) -> Vec<Unit> {
        let streams = self.rules.iter().any(|rule| rule.body.has_streams());
        let units = self.rules.iter().map(|rule| rule.written(streams));
        units.collect()
    }
}

impl Op {
    /// Whether this operation adds a stream to the run, by decoding or by
    /// making bytes, or one that it holds does. What the rules it calls do
    /// is not looked at.
    ///
    /// Call it on checked plans only: it recurses as deep as it nests.
    fn has_streams(&self) -> bool {
        self.holds(&|op| matches!(op, Op::Decode { .. } | Op::Make { .. }))
    }
}

impl Rule {
    /// This rule as a unit of a plan that reads its input alone. What it is
    /// in its own plan is for the plan to say: [`Plan::units`].
    ///
    /// Call it on checked plans only: it recurses as deep as the rule nests.
    pub fn unit(&self) -> Unit {
        self.written(false)
    }

    /// This rule as a unit of a plan that has other streams than the input,
    /// or has none.
    fn written(&self, streams: bool) -> Unit {
        let mut writing = Writing {
            streams,
            ..Writing::default()
        };
        writing.bytes(b"trame unit 1\n");
        writing.count(self.params);
        writing.count(self.slots);
        writing.op(&self.body);
        // What came after the first writing is written only where it is
        // used: a rule that gives nothing back keeps its key.
        if !self.gives.is_empty() {
            writing.tag(20);
            writing.count(self.gives.len());
            self.gives.iter().for_each(|give| writing.num(give));
        }
        Unit {
            key: Hash::of(&writing.out),
            calls: writing.calls.in_order,
            fields: writing.fields.in_order,
            size: writing.out.len(),
            crosses: writing.crosses,
        }
    }
}

/// Numbers handed out in the order things first appear.
struct Numbered<T> {
    in_order: Vec<T>,
    numbers: HashMap<T, usize>,
}

impl<T> Default for Numbered<T> {
    fn default() -> Self {
        Numbered {
            in_order: Vec::new(),
            numbers: HashMap::new(),
        }
    }
}

impl<T: Copy + Eq + std::hash::Hash> Numbered<T> {
    fn number(&mut self, item: T) -> usize {
        *self.numbers.entry(item).or_insert_with(|| {
            self.in_order.push(item);
            self.in_order.len() - 1
        })
    }
}

/// A unit being written: one byte says what comes, numbers take eight
/// bytes, and whatever has a length is preceded by it. No two units are
/// written the same way.
#[derive(Default)]
struct Writing {
    out: Vec<u8>,
    calls: Numbered<usize>,
    fields: Numbered<u32>,
    /// Whether the plan has other streams than the input, and whether that
    /// made a difference.
    streams: bool,
    crosses: bool,
}

impl Writing {
    fn tag(&mut self, tag: u8) {
        self.out.push(tag);
    }

    fn word(&mut self, word: u64) {
        self.out.extend_from_slice(&word.to_le_bytes());
    }

    fn count(&mut self, count: usize) {
        self.word(count as u64);
    }

    fn bytes(&mut self, bytes: &[u8]) {
        self.count(bytes.len());
        self.out.extend_from_slice(bytes);
    }

    fn set(&mut self, set: &ByteSet) {
        set.0.iter().for_each(|word| self.word(*word));
    }

    fn ops(&mut self, items: &[Op]) {
        self.count(items.len());
        items.iter().for_each(|item| self.op(item));
    }

    fn op(&mut self, op: &Op) {
        match op {
            Op::Seq(items) => {
                self.tag(0);
                self.ops(items);
            }
            Op::Choice(items) => {
                self.tag(1);
                self.ops(items);
            }
            Op::Many { min, body } => {
                self.tag(2);
                self.word(u64::from(*min));
                self.op(body);
            }
            Op::Times { count, body } => {
                self.tag(3);
                self.num(count);
                self.op(body);
            }
            Op::Lit(literal) => {
                self.tag(4);
                self.bytes(literal);
            }
            Op::Byte(set) => {
                self.tag(5);
                self.set(set);
            }
            Op::Run { set, min } => {
                self.tag(6);
                self.set(set);
                self.word(u64::from(*min));
            }
            Op::Prim { prim, into } => {
                self.tag(7);
                self.bytes(prim.name().as_bytes());
                match into {
                    None => self.tag(0),
                    Some(slot) => {
                        self.tag(1);
                        self.count(*slot);
                    }
                }
            }
            Op::Skip(len) => {
                self.tag(8);
                self.num(len);
            }
            Op::Sub { len, body } => {
                self.tag(9);
                self.num(len);
                self.op(body);
            }
            Op::Switch { on, cases, default } => {
                self.tag(10);
                self.num(on);
                self.count(cases.len());
                for case in cases {
                    self.word(case.lo as u64);
                    self.word(case.hi as u64);
                    self.op(&case.body);
                }
                match default {
                    None => self.tag(0),
                    Some(body) => {
                        self.tag(1);
                        self.op(body);
                    }
                }
            }
            Op::Ahead(body) => {
                self.tag(11);
                self.op(body);
            }
            Op::Not(body) => {
                self.tag(12);
                self.op(body);
            }
            Op::Call { rule, args, into } => {
                self.tag(if into.is_empty() { 13 } else { 19 });
                let number = self.calls.number(*rule);
                self.count(number);
                self.count(args.len());
                args.iter().for_each(|arg| self.num(arg));
                if !into.is_empty() {
                    self.count(into.len());
                    // Nothing is 0, and a slot is one more than its index.
                    into.iter()
                        .for_each(|slot| self.count(slot.map_or(0, |slot| slot + 1)));
                }
            }
            Op::Field { field, body } => {
                self.tag(14);
                let number = self.fields.number(*field);
                self.count(number);
                self.op(body);
            }
            Op::Worth { field, value } => {
                self.tag(29);
                let number = self.fields.number(*field);
                self.count(number);
                self.num(value);
            }
            Op::Let { slot, value } => {
                self.tag(15);
                self.count(*slot);
                self.num(value);
            }
            Op::Check(value) => {
                self.tag(16);
                self.num(value);
            }
            Op::End => self.tag(17),
            Op::Also(body) => {
                self.tag(18);
                self.op(body);
            }
            Op::At { pos, end, body } => {
                self.tag(if self.streams { 24 } else { 21 });
                self.crosses |= self.streams;
                self.num(pos);
                self.num(end);
                self.op(body);
            }
            Op::Decode { decoder, body } => {
                self.tag(22);
                match decoder {
                    Decoder::Xor(key) => {
                        self.tag(0);
                        self.num(key);
                    }
                    Decoder::XorBytes(key) => {
                        self.tag(1);
                        self.bytes(key);
                    }
                    Decoder::XorAt { pos, len } => {
                        self.tag(2);
                        self.num(pos);
                        self.num(len);
                    }
                    Decoder::Rotate(by) => {
                        self.tag(3);
                        self.num(by);
                    }
                    // A codec is its number, which does not change.
                    Decoder::Codec(codec) => {
                        self.tag(4);
                        self.tag(*codec as u8);
                    }
                    // A function is its name: what it does is not known.
                    Decoder::Function { name, args } => {
                        self.tag(5);
                        self.bytes(name.as_bytes());
                        self.count(args.len());
                        args.iter().for_each(|arg| self.given(arg));
                    }
                    Decoder::Layer(number) => {
                        self.tag(7);
                        self.num(number);
                    }
                    // So is a type that is not in the plan.
                    Decoder::Type { name, args, asked } => {
                        self.tag(6);
                        self.bytes(name.as_bytes());
                        self.count(args.len());
                        args.iter().for_each(|arg| self.given(arg));
                        self.count(asked.len());
                        for path in asked {
                            self.count(path.len());
                            path.iter().for_each(|name| self.bytes(name.as_bytes()));
                        }
                    }
                }
                self.op(body);
            }
            Op::Make { make, pos, len } => {
                self.tag(23);
                self.make(make);
                self.count(*pos);
                self.count(*len);
            }
            Op::Tried { ways, past } => {
                self.tag(25);
                self.ops(ways);
                self.ops(&past[..]);
            }
            Op::Open {
                rule,
                numbers,
                body,
            } => {
                self.tag(26);
                self.same(*rule, numbers);
                self.op(body);
            }
            Op::Again {
                rule,
                numbers,
                into,
            } => {
                self.tag(27);
                self.same(*rule, numbers);
                self.count(*into);
            }
            Op::While { more, body } => {
                self.tag(28);
                self.num(more);
                self.op(body);
            }
        }
    }

    /// What is being read, or asked for: its rule is numbered as one that is
    /// called.
    fn same(&mut self, rule: usize, numbers: &[Num]) {
        let number = self.calls.number(rule);
        self.count(number);
        self.count(numbers.len());
        numbers.iter().for_each(|number| self.num(number));
    }

    fn make(&mut self, make: &Make) {
        self.count(make.pieces.len());
        for piece in &make.pieces {
            match piece {
                Piece::Const(bytes) => {
                    self.tag(0);
                    self.bytes(bytes);
                }
                Piece::At { pos, len } => {
                    self.tag(1);
                    self.num(pos);
                    self.num(len);
                }
                Piece::Byte(value) => {
                    self.tag(2);
                    self.num(value);
                }
                Piece::Word(value) => {
                    self.tag(5);
                    self.num(value);
                }
                Piece::Decimal { value, signed } => {
                    self.tag(if *signed { 3 } else { 4 });
                    self.num(value);
                }
                Piece::Each { last, count } => {
                    self.tag(6);
                    self.num(last);
                    self.num(count);
                }
            }
        }
        self.count(make.changes.len());
        for change in &make.changes {
            match change {
                // An encoding is its name, which does not change.
                Change::Encoding { from, to } => {
                    self.tag(0);
                    self.bytes(from.name().as_bytes());
                    self.bytes(to.name().as_bytes());
                }
                Change::Reversed => self.tag(1),
                Change::Between { from, to } => {
                    self.tag(2);
                    self.num(from);
                    self.num(to);
                }
            }
        }
    }

    fn given(&mut self, given: &Given) {
        match given {
            Given::Int(_) => self.tag(0),
            Given::Bool(_) => self.tag(1),
            Given::Float(_) => self.tag(2),
            Given::Str { of, .. } => {
                self.tag(3);
                self.count(of.len());
                of.iter().for_each(|one| self.bytes(one.as_bytes()));
            }
            Given::Bytes { of, .. } => {
                self.tag(4);
                self.count(of.len());
                of.iter().for_each(|one| self.bytes(one));
            }
            Given::Held { of, .. } => {
                self.tag(5);
                self.tag(of.lists);
                self.tag(of.each as u8);
            }
        }
        given.nums().for_each(|value| self.num(value));
    }

    fn num(&mut self, value: &Num) {
        match value {
            Num::Const(constant) => {
                self.tag(0);
                self.word(*constant as u64);
            }
            Num::Slot(slot) => {
                self.tag(1);
                self.count(*slot);
            }
            Num::Pos => self.tag(2),
            Num::Left => self.tag(3),
            Num::Peek(ahead) => {
                self.tag(4);
                self.word(u64::from(*ahead));
            }
            Num::Bin(op, a, b) => {
                self.tag(5);
                self.tag(match op {
                    NumOp::Add => 0,
                    NumOp::Sub => 1,
                    NumOp::Mul => 2,
                    NumOp::And => 3,
                    NumOp::Or => 4,
                    NumOp::Xor => 5,
                    NumOp::Shl => 6,
                    NumOp::Shr => 7,
                    NumOp::Eq => 8,
                    NumOp::Ne => 9,
                    NumOp::Lt => 10,
                    NumOp::Le => 11,
                    NumOp::Div => 12,
                    NumOp::Rem => 13,
                    NumOp::FAdd => 14,
                    NumOp::FSub => 15,
                    NumOp::FMul => 16,
                    NumOp::FDiv => 17,
                    NumOp::FEq => 18,
                    NumOp::FNe => 19,
                    NumOp::FLt => 20,
                    NumOp::FLe => 21,
                    NumOp::FromInt => 22,
                    NumOp::FromSingle => 23,
                    NumOp::ToInt => 24,
                    NumOp::ULt => 25,
                    NumOp::ULe => 26,
                    NumOp::UDiv => 27,
                    NumOp::URem => 28,
                    NumOp::UShr => 29,
                    NumOp::UMulHigh => 30,
                    NumOp::FromUnsigned => 31,
                    NumOp::FRem => 32,
                });
                self.num(a);
                self.num(b);
            }
            Num::Found => self.tag(6),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::build::*;
    use super::super::{ByteSet, Codec, Decoder, Num, NumOp, Op, Rule, known};
    use crate::hash::Hash;
    use crate::prim::Prim;

    fn rule(params: usize, slots: usize, body: Op) -> Rule {
        Rule {
            name: String::new(),
            params,
            slots,
            body,
            gives: Vec::new(),
        }
    }

    #[test]
    fn a_unit_numbers_what_its_rule_calls_and_records_as_they_first_appear() {
        let body = |a: usize, b: usize, x: u32, y: u32| {
            seq([
                call(a, []),
                field(x, call(b, [num(1)])),
                field(y, end()),
                call(a, []),
                field(x, end()),
            ])
        };
        let here = rule(0, 1, body(4, 2, 7, 3)).unit();
        assert_eq!(
            (&here.calls[..], &here.fields[..]),
            (&[4, 2][..], &[7, 3][..])
        );
        // Elsewhere, under another name, calling and recording other things:
        // the same unit.
        let mut there = rule(0, 1, body(0, 9, 0, 1));
        there.name = "elsewhere".into();
        let there = there.unit();
        assert_eq!(there.key, here.key);
        assert_eq!(
            (&there.calls[..], &there.fields[..]),
            (&[0, 9][..], &[0, 1][..])
        );
        // One rule called where two were, one field where two were: another.
        assert_ne!(rule(0, 1, body(4, 4, 7, 3)).unit().key, here.key);
        assert_ne!(rule(0, 1, body(4, 2, 7, 7)).unit().key, here.key);
    }

    /// Bodies that all mean something different.
    fn different_bodies() -> Vec<Op> {
        let (a, b) = (ByteSet::of(b"ab"), ByteSet::of(b"ab\xff"));
        let bin = |op, x: i64, y: i64| check(Num::Bin(op, Box::new(num(x)), Box::new(num(y))));
        let mut bodies = vec![
            seq([]),
            choice([]),
            seq([end()]),
            choice([end()]),
            seq([seq([])]),
            seq([seq([]), seq([])]),
            seq([seq([seq([])])]),
            many(end()),
            many1(end()),
            many(seq([])),
            times(num(2), end()),
            times(num(3), end()),
            times(num(2), seq([])),
            lit(b""),
            lit(b"a"),
            lit(b"b"),
            lit(b"ab"),
            seq([lit(b"a"), lit(b"b")]),
            byte(a),
            byte(b),
            byte(a.inverted()),
            bytes(a),
            bytes(b),
            bytes1(a),
            prim(Prim::U8),
            prim(Prim::U16Le),
            prim(Prim::U16Be),
            keep(Prim::U8, 0),
            keep(Prim::U8, 1),
            skip(num(1)),
            skip(num(2)),
            sub(num(1), end()),
            sub(num(2), end()),
            sub(num(1), seq([])),
            switch(num(1), []),
            switch(num(2), []),
            switch(num(1), [case(1, end())]),
            switch(num(1), [case(1, seq([]))]),
            switch(num(1), [cases(1, 2, end())]),
            switch(num(1), [cases(0, 1, end())]),
            switch(num(1), [case(1, end()), case(1, end())]),
            switch_or(num(1), [], end()),
            switch_or(num(1), [], seq([])),
            switch_or(num(1), [case(1, end())], end()),
            ahead(end()),
            ahead(seq([])),
            not(end()),
            not(seq([])),
            call(0, []),
            call(0, [num(1)]),
            call(0, [num(2)]),
            call(0, [num(1), num(1)]),
            seq([call(0, []), call(0, [])]),
            seq([call(0, []), call(1, [])]),
            field(0, end()),
            field(0, seq([])),
            seq([field(0, end()), field(0, end())]),
            seq([field(0, end()), field(1, end())]),
            set(0, num(1)),
            set(1, num(1)),
            set(0, num(2)),
            end(),
            check(num(0)),
            check(num(-1)),
            check(slot(0)),
            check(slot(1)),
            check(Num::Pos),
            check(Num::Left),
            check(peek(0)),
            check(peek(1)),
            check(num(1) + num(2) + num(3)),
            check(num(1) + (num(2) + num(3))),
        ];
        use NumOp::*;
        for op in [Add, Sub, Mul, And, Or, Xor, Shl, Shr, Eq, Ne, Lt, Le] {
            bodies.push(bin(op, 1, 2));
        }
        bodies.push(bin(Add, 2, 1));
        // Operations added since the writing was frozen come last.
        bodies.extend([also(end()), also(seq([]))]);
        bodies.extend([
            call_into(0, [], [None]),
            call_into(0, [], [Some(0)]),
            call_into(0, [], [Some(1)]),
            call_into(0, [], [None, None]),
            call_into(0, [], [None, Some(0)]),
            call_into(0, [num(1)], [None]),
        ]);
        bodies.extend([
            at(0, 1, end()),
            at(1, 1, end()),
            at(0, 2, end()),
            at(0, 1, seq([])),
        ]);
        let coded = |codec| decode(Decoder::Codec(codec), end());
        bodies.extend([
            decode(Decoder::Xor(num(1)), end()),
            decode(Decoder::Xor(num(2)), end()),
            decode(Decoder::Xor(num(1)), seq([])),
            decode(Decoder::XorBytes(vec![1]), end()),
            decode(Decoder::XorBytes(vec![1, 2]), end()),
            decode(Decoder::Rotate(num(1)), end()),
            coded(Codec::Zlib),
            coded(Codec::Gzip),
        ]);
        let key = |pos: i64, len: i64| Decoder::XorAt {
            pos: num(pos),
            len: num(len),
        };
        bodies.extend([decode(key(1, 2), end()), decode(key(2, 1), end())]);
        bodies
    }

    fn bodies_with_a_layer() -> Vec<Op> {
        let layer = |number: Num| decode(Decoder::Layer(number), end());
        vec![layer(num(1)), layer(num(2)), layer(slot(0))]
    }

    fn bodies_that_join_a_list() -> Vec<Op> {
        let joined = |last: usize, count: i64| make([each_of(last, count)], [], 0, 1);
        vec![joined(0, 1), joined(1, 0), joined(1, 1)]
    }

    /// Bodies that go on past a bound: the same ways, then the same things
    /// past the same bounds, then one more here or there.
    fn bodies_that_try() -> Vec<Op> {
        let past = |at: usize, op: Op| {
            let mut past = [end(), end(), end(), end()];
            past[at] = op;
            past
        };
        vec![
            tried([], past(0, end())),
            tried([end()], past(0, end())),
            tried([end(), end()], past(0, end())),
            tried([seq([])], past(0, end())),
            tried([end()], past(0, seq([]))),
            tried([end()], past(1, seq([]))),
            tried([end()], past(2, seq([]))),
            tried([end()], past(3, seq([]))),
        ]
    }

    /// Bodies that say what they read, or ask for it. Each names the rules
    /// it does by a number of its own, as a call does.
    fn bodies_that_come_back() -> Vec<Op> {
        vec![
            open(0, [], end()),
            open(0, [], seq([])),
            open(0, [num(1)], end()),
            open(0, [num(2)], end()),
            open(0, [num(1), num(1)], end()),
            again(0, [], 0),
            again(0, [], 1),
            again(0, [num(1)], 0),
            again(0, [num(2)], 0),
            again(0, [num(1), num(1)], 0),
            seq([again(0, [], 0), again(0, [], 0)]),
            seq([again(0, [], 0), again(1, [], 0)]),
            seq([call(0, []), again(1, [], 0)]),
            open(0, [], seq([again(0, [], 0)])),
            open(0, [], seq([again(1, [], 0)])),
        ]
    }

    /// Bodies that record numbers.
    fn bodies_that_are_worth() -> Vec<Op> {
        vec![
            worth(0, num(1)),
            worth(0, num(2)),
            worth(0, slot(1)),
            seq([worth(0, num(1)), worth(0, num(1))]),
            seq([worth(0, num(1)), worth(1, num(1))]),
        ]
    }

    #[test]
    fn rules_that_differ_have_different_keys() {
        let mut rules: Vec<Rule> = (different_bodies().into_iter())
            .chain(bodies_that_try())
            .chain(bodies_that_come_back())
            .chain(bodies_that_are_worth())
            .chain(bodies_with_a_layer())
            .chain(bodies_that_join_a_list())
            .map(|body| rule(0, 4, body))
            .collect();
        rules.extend([rule(0, 3, end()), rule(1, 4, end()), rule(1, 3, end())]);
        let of = |value: Num| rule(0, 4, check(value));
        rules.extend([of(num(1) / 2), of(num(1) % 2), of(num(2) / 1)]);
        // What a rule gives back is part of it.
        let giving = |gives: &[Num]| Rule {
            gives: gives.to_vec(),
            ..rule(0, 3, end())
        };
        rules.extend([&[num(1)][..], &[num(2)], &[num(1), num(1)], &[slot(0)]].map(giving));
        for plan in [known::json(), known::jpeg(), known::png()] {
            rules.extend(plan.rules);
        }
        let keys: Vec<Hash> = rules.iter().map(|rule| rule.unit().key).collect();
        for (i, first) in rules.iter().enumerate() {
            for (j, second) in rules.iter().enumerate().skip(i + 1) {
                assert_ne!(keys[i], keys[j], "{first:?}\n{second:?}");
            }
        }
    }

    /// In the YAML plan a mapping and a sequence are the same loop over
    /// entries of one indentation: they differ by the rule they call for an
    /// entry and by the field they record, which a unit does not hold.
    #[test]
    fn rules_of_one_shape_are_one_unit() {
        let yaml = known::yaml();
        let unit = |name: &str| {
            let found = yaml.rules.iter().find(|rule| rule.name == name);
            found.unwrap().unit()
        };
        let (map, seq) = (unit("map"), unit("seq"));
        assert_eq!(map.key, seq.key);
        assert_ne!((map.calls, map.fields), (seq.calls, seq.fields));
        let mut keys: Vec<Hash> = yaml.rules.iter().map(|rule| rule.unit().key).collect();
        keys.sort();
        keys.dedup();
        assert_eq!(keys.len(), yaml.rules.len() - 1);
    }

    /// A key names code in caches that outlive a process: the writing behind
    /// it changes only on purpose, with its version.
    #[test]
    fn the_writing_of_a_unit_is_frozen() {
        // What was written before an operation was added is written as it
        // was: a new operation only adds keys.
        let mut bodies = different_bodies();
        let mut added = bodies.split_off(bodies.len() - 22);
        let everything = rule(1, 4, seq(bodies.clone()));
        assert_eq!(
            everything.unit().key.to_string(),
            "07f0cb948803d427091a5074bfe3fd9c4955b629b81306d752900693f0806c7d"
        );
        // With `Op::Also`.
        let mut calls = added.split_off(2);
        let mut elsewhere = calls.split_off(6);
        let decoded = elsewhere.split_off(4);
        bodies.extend(added);
        assert_eq!(
            rule(1, 4, seq(bodies.clone())).unit().key.to_string(),
            "414d01c7d14f4091337951d8e26d2bb041581d5e9b00f9af0e8263835f0194ea"
        );
        // With calls that keep what a rule gives back, and a rule that gives.
        bodies.extend(calls);
        let giving = Rule {
            gives: vec![num(1), slot(0)],
            ..rule(1, 4, seq(bodies.clone()))
        };
        assert_eq!(
            giving.unit().key.to_string(),
            "23dfa52e2eba660166ffde07161debb8d2f34bd877bcc805720e6e4a806efedf"
        );
        // With `Op::At`.
        bodies.extend(elsewhere);
        assert_eq!(
            rule(1, 4, seq(bodies.clone())).unit().key.to_string(),
            "6814ba08eb5e12af718ebf05afa91837110ff28f1f9598233e151645502cc077"
        );
        // With `Op::Decode`.
        bodies.extend(decoded);
        assert_eq!(
            rule(1, 4, seq(bodies)).unit().key.to_string(),
            "5df3a445c2fcef8238d2034067793057fe3f139504339851642962664544a2fa"
        );
        // With divisions and remainders.
        let divided = seq([check(num(1) / 2), check(num(1) % 2)]);
        assert_eq!(
            rule(0, 0, divided).unit().key.to_string(),
            "8ccb4f8708c166b9c54f3b5c8e6c0e7ccb6b6fa8c7ec13bbcae602ed6cca538d"
        );
        // With `Op::Tried`.
        assert_eq!(
            rule(0, 0, seq(bodies_that_try())).unit().key.to_string(),
            "c41074598969f25d451feed87f5db36ccf738b6b0206663edbaf61362852ebbb"
        );
        // With `Op::Open` and `Op::Again`: of these, a rule has the first
        // around all of it.
        let mut bodies = bodies_that_come_back();
        let around = bodies.remove(4);
        let inside = bodies.into_iter().map(|op| match op {
            Op::Open { body, .. } => *body,
            op => op,
        });
        let Op::Open {
            rule: read,
            numbers,
            ..
        } = around
        else {
            unreachable!("it says what it reads");
        };
        let whole = open(read, numbers, seq(inside.collect::<Vec<Op>>()));
        assert_eq!(
            rule(0, 0, whole).unit().key.to_string(),
            "c3de4fa6606a61fed68a97334d6811b939f5dbe725f79b8d98e3aed89100f769"
        );
        // With `Op::Worth`.
        assert_eq!(
            rule(0, 4, seq(bodies_that_are_worth()))
                .unit()
                .key
                .to_string(),
            "8ea6100c421513c59b9edb1a8557c3312dc51666b0611bcda836ec59dabd8fc9"
        );
        // With `Decoder::Layer`.
        assert_eq!(
            rule(0, 1, seq(bodies_with_a_layer()))
                .unit()
                .key
                .to_string(),
            "73e483d5420c273a9d9004f68c6932a13a06d4b20c97b9aee116767fea9ebf52"
        );
        // With `Piece::Each`.
        assert_eq!(
            rule(0, 2, seq(bodies_that_join_a_list()))
                .unit()
                .key
                .to_string(),
            "732af27f7412bfdb89edb122111a76581211e2ef57bc9d56dde98e26a0de3626"
        );
        // The size of a unit is that of its writing. The prefix and the two
        // counts of the rule take 37 bytes; an empty sequence 9 more, its tag
        // and its length; three literal bytes 12, with theirs.
        assert_eq!(everything.unit().size, 1751);
        assert_eq!(rule(0, 0, seq([])).unit().size, 37 + 9);
        assert_eq!(rule(0, 0, lit(b"abc")).unit().size, 37 + 12);
    }
}
