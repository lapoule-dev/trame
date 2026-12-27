//! Plans drawn at random: what holds of every plan is held of these.
//!
//! [`plan`] draws one that passes its check, with every kind of operation
//! and of number, [`plan_of`] one with the kinds that are asked for, and
//! [`input`] bytes that it often reads. What they decode
//! and read that is not in the plan is in [`functions`].

use trame_core::encoding::Encoding;
use trame_core::found::Found;
use trame_core::hash::Hash;
use trame_core::plan::build::*;
use trame_core::plan::{
    Arg, ByteSet, Case, Change, Codec, Decoder, Each, Functions, Given, Held, MAX_SLOTS, NAN,
    NO_LAYER, Num, NumOp, Op, Piece, Plan, Rule,
};
use trame_core::prim::Prim;

use crate::drawn::Choices;

/// Bytes that inputs and plans are both drawn from, so that they often meet.
pub const LETTERS: &[u8] = b"ab01 \n\x00\xff";

/// The field of what is read past a bound, and that of what comes back to
/// what is being read. The others are 0, 1 and 2.
pub const PAST: u32 = 3;
pub const AGAIN: u32 = 4;

/// Every operation of numbers, those of integers first.
pub const NUM_OPS: [NumOp; 33] = {
    use NumOp::*;
    [
        Add,
        Sub,
        Mul,
        And,
        Or,
        Xor,
        Eq,
        Ne,
        Lt,
        Le,
        Shl,
        Shr,
        Div,
        Rem,
        ULt,
        ULe,
        UDiv,
        URem,
        UShr,
        UMulHigh,
        FromInt,
        FromUnsigned,
        FromSingle,
        ToInt,
        FAdd,
        FSub,
        FMul,
        FDiv,
        FRem,
        FEq,
        FNe,
        FLt,
        FLe,
    ]
};

/// At most 40 bytes. Half of the inputs repeat theirs: runs long enough to
/// be read sixteen bytes at a time.
pub fn input(c: &mut Choices) -> Vec<u8> {
    let len = c.pick(&[0, 1, 2, 3, 4, 6, 8, 9, 12, 17, 20, 33, 40]);
    let stretched = c.one_in(2);
    let mut input: Vec<u8> = Vec::with_capacity(len);
    for _ in 0..len {
        let byte = match input.last() {
            Some(last) if stretched && !c.one_in(8) => *last,
            _ => c.pick(LETTERS),
        };
        input.push(byte);
    }
    input
}

/// 64 bits: an edge of integers or of floats, a small number or a float of
/// a few digits, and now and then any.
pub fn word(c: &mut Choices) -> i64 {
    const EDGES: [i64; 14] = [
        0,
        1,
        -1,
        i64::MIN,
        i64::MAX,
        i64::MIN + 1,
        63,
        64,
        65,
        255,
        1 << 32,
        (1 << 53) + 1,
        0x3f80_0000,
        0x7fc0_0000,
    ];
    const FLOATS: [f64; 13] = [
        1.0,
        -0.0,
        0.5,
        -1.5,
        2.5,
        9_007_199_254_740_993.0,
        9_223_372_036_854_775_808.0,
        1e300,
        f64::MIN_POSITIVE,
        5e-324,
        f64::MAX,
        f64::INFINITY,
        f64::NEG_INFINITY,
    ];
    match c.below(8) {
        0 | 1 => c.below(17) as i64,
        2 => c.pick(&EDGES),
        3 => -(c.below(17) as i64),
        4 => c.pick(&FLOATS).to_bits() as i64,
        5 => ((c.below(4001) as f64 - 2000.0) / 16.0).to_bits() as i64,
        6 => NAN,
        _ => (c.below(1 << 32) as i64) << 32 | c.below(1 << 32) as i64,
    }
}

/// A number over so many slots, whose operations nest `depth` deep at most.
pub fn number(c: &mut Choices, depth: usize, slots: usize) -> Num {
    if depth == 0 || c.one_in(5) {
        return match c.below(3) {
            0 => num(word(c)),
            _ if slots == 0 => num(word(c)),
            _ => slot(c.below(slots)),
        };
    }
    let first = number(c, depth - 1, slots);
    // One in two is of floats: they are as often worked out as integers.
    let op = match c.one_in(2) {
        true => c.pick(&NUM_OPS[20..]),
        false => c.pick(&NUM_OPS),
    };
    let second = match op.takes_one() {
        true => num(0),
        false => number(c, depth - 1, slots),
    };
    Num::Bin(op, Box::new(first), Box::new(second))
}

/// What the plans drawn decode with, and read types with. The function
/// `nowhere` and the type of that name are not among them.
pub fn functions() -> Functions {
    let one = |args: &[Arg<'_>]| match *args {
        [Arg::Int(by)] => Ok(by),
        _ => Err("it takes one number".to_string()),
    };
    Functions::new()
        .with("shift", move |args| {
            let by = one(args)? as u8;
            Ok(Box::new(move |bytes: &[u8]| match bytes.first() {
                Some(b'\n') => Err("it starts with a new line".into()),
                _ => Ok(bytes.iter().map(|byte| byte.wrapping_add(by)).collect()),
            }))
        })
        // What it was handed, as text, then the bytes.
        .with("handed", |args| {
            let handed = format!("{args:?} ").into_bytes();
            Ok(Box::new(move |bytes: &[u8]| {
                Ok([&handed[..], bytes].concat())
            }))
        })
        .with("zeros", move |args| {
            let count = one(args)? as usize;
            Ok(Box::new(move |_: &[u8]| Ok(vec![0; count])))
        })
        // As many bytes as the first says, with what it was handed.
        .with_type("run", |args| {
            let handed = format!("{args:?}");
            Ok(Box::new(move |bytes: &[u8]| {
                let len = usize::from(*bytes.first().ok_or("no byte says how many")? & 7);
                let held = bytes.get(1..1 + len).ok_or("they are not all there")?;
                let odd = Found::bool(held.iter().filter(|byte| **byte & 1 == 1).count() % 2 == 1);
                let found = Found::structure([
                    ("len", Found::int(len as i64)),
                    ("in", Found::structure([("odd", odd)])),
                    ("bytes", Found::bytes(held)),
                    ("handed", Found::text(&handed)),
                ]);
                Ok((1 + len, found))
            }))
        })
        .with_type("greedy", |_| {
            Ok(Box::new(|bytes: &[u8]| {
                Ok((bytes.len() + 1, Found::null()))
            }))
        })
}

/// The kinds of operation that hold others or name a rule, the simplest
/// first.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Kind {
    Seq,
    Field,
    Choice,
    Sub,
    Call,
    Switch,
    Times,
    While,
    Many,
    Ahead,
    Not,
    Also,
    At,
    Decode,
    Make,
    Function,
    Type,
    Tried,
    Again,
}

const KINDS: [Kind; 19] = {
    use Kind::*;
    [
        Seq, Field, Choice, Sub, Call, Switch, Times, While, Many, Ahead, Not, Also, At, Decode,
        Make, Function, Type, Tried, Again,
    ]
};

/// A plan that passes its check. It is made of a few kinds of operations,
/// so that those that change one another often meet.
pub fn plan(c: &mut Choices) -> Plan {
    plan_of(c, &[Kind::Seq, Kind::Field])
}

/// The same, with these kinds of operations among them.
pub fn plan_of(c: &mut Choices, always: &[Kind]) -> Plan {
    let mut kinds = always.to_vec();
    kinds.extend((0..c.below(8)).map(|_| c.pick(&KINDS)));
    let count = 1 + c.below(3);
    // One rule in four gives numbers back.
    let shape = |c: &mut Choices, rule| Shape {
        params: if rule == 0 { 0 } else { c.below(4) },
        gives: if c.one_in(4) { 1 + c.below(2) } else { 0 },
        opens: kinds.contains(&Kind::Again) && !c.one_in(5),
    };
    let shapes: Vec<Shape> = (0..count).map(|rule| shape(c, rule)).collect();
    let rule = |index: usize| {
        let Shape {
            params,
            gives,
            opens,
        } = shapes[index];
        // Now and then more than an engine keeps by themselves.
        let slots = match c.one_in(6) {
            true => c.pick(&[17, 18, 33, 100, MAX_SLOTS]),
            false => params + c.below(7),
        };
        let mut draw = Draw {
            c: &mut *c,
            kinds: &kinds,
            shapes: &shapes,
            slots,
        };
        // The first thing it does may be on what it was at the start.
        let ops = (0..1 + draw.c.below(3)).map(|_| draw.op(4));
        let mut body = Op::Seq(ops.collect());
        if opens {
            // Now and then it says that it reads what another rule does.
            let read = match draw.c.one_in(8) {
                true => draw.c.below(count),
                false => index,
            };
            let with: Vec<Num> = (0..params).map(slot).collect();
            body = open(read, with, body);
        }
        Rule {
            name: format!("r{index}"),
            params,
            slots,
            body,
            gives: (0..gives).map(|_| draw.num(2)).collect(),
        }
    };
    Plan {
        rules: (0..count).map(rule).collect(),
        fields: ["a", "b", "c", "past", "again"].map(String::from).into(),
    }
}

/// So many plans, which are the same whatever is asked of [`crate::drawn`]:
/// for what is kept of them from one version to the next.
pub fn fixed(count: u64) -> Vec<Plan> {
    let choice = |plan: u64, at: u64| {
        let hash = Hash::of(&[plan.to_le_bytes(), at.to_le_bytes()].concat());
        let digits = hash.to_string();
        let four = |at: usize| u32::from_str_radix(&digits[at..at + 8], 16).unwrap();
        (0..64).step_by(8).map(four).collect::<Vec<u32>>()
    };
    let choices = |of: u64| (0..50).flat_map(|at| choice(of, at)).collect();
    (0..count)
        .map(|of| plan(&mut Choices::of(choices(of))))
        .collect()
}

/// What the calls of a rule are to know of it.
#[derive(Clone, Copy)]
struct Shape {
    params: usize,
    gives: usize,
    opens: bool,
}

/// Draws operations: every index points somewhere.
struct Draw<'a> {
    c: &'a mut Choices,
    kinds: &'a [Kind],
    shapes: &'a [Shape],
    /// The slots of the rule being drawn.
    slots: usize,
}

impl Draw<'_> {
    fn letters(&mut self, len: usize) -> Vec<u8> {
        (0..len).map(|_| self.c.pick(LETTERS)).collect()
    }

    fn set(&mut self) -> ByteSet {
        let (a, b) = (self.c.pick(LETTERS), self.c.pick(LETTERS));
        let set = match self.c.below(7) {
            0 => ByteSet::of(&[a]),
            1 => ByteSet::of(&[a, b, b'0']),
            2 => ByteSet::span(a.min(b), a.max(b)),
            3 => ByteSet::span(b'0', b'9').and_span(b'a', b'z'),
            4 => ByteSet::of(&[a]).and_bytes(b" \n").and_span(0x80, 0xff),
            5 => ByteSet::EMPTY,
            _ => ByteSet::EMPTY.inverted(),
        };
        match self.c.one_in(3) {
            true => set.inverted(),
            false => set,
        }
    }

    /// One of the first slots, or of the last when there are many.
    fn slot(&mut self) -> Option<usize> {
        let last = self.slots.checked_sub(1)?;
        let slot = self.c.below(self.slots.min(8));
        Some(if slot < 4 { slot } else { last + 4 - slot }.min(last))
    }

    /// Two slots beside each other, which share none with another pair.
    fn pair(&mut self) -> Option<(usize, usize)> {
        let pairs = self.slots / 2;
        let first = (pairs > 0).then(|| 2 * self.c.below(pairs.min(4)))?;
        Some((first, first + 1))
    }

    fn num(&mut self, budget: usize) -> Num {
        if budget > 0 && self.c.one_in(3) {
            let first = self.num(budget - 1);
            // Integers three times in four: few floats say where to read.
            let op = match self.c.one_in(4) {
                true => self.c.pick(&NUM_OPS),
                false => self.c.pick(&NUM_OPS[..14]),
            };
            let second = match op.takes_one() {
                true => num(0),
                false => self.num(budget - 1),
            };
            return Num::Bin(op, Box::new(first), Box::new(second));
        }
        match self.c.below(9) {
            0 | 1 => num(self.c.below(6) as i64 - 1),
            2 => num(word(self.c)),
            3 => Num::Pos,
            4 => Num::Left,
            5 => peek(self.c.pick(&[0, 0, 1, 2, 5, u32::MAX])),
            6 => found(),
            _ => self.slot().map_or(Num::Left, slot),
        }
    }

    /// Two addresses: most often of a view there is, near the start of the
    /// input, near where the run is, or where it was when two slots were
    /// set; sometimes any two numbers.
    fn place(&mut self) -> (Num, Num) {
        let here = Num::Pos + Num::Left;
        match self.c.below(8) {
            0 | 1 => (num(self.c.below(5) as i64), here),
            2 => (Num::Pos - num(self.c.below(3) as i64), here),
            3..=5 => match self.pair() {
                Some((pos, end)) => (slot(pos), slot(end)),
                None => (num(0), here),
            },
            // A stream, if one starts there.
            6 => {
                let from = 1 + self.c.below(40) as i64;
                (num(from), num(from + self.c.below(4) as i64))
            }
            _ => (self.num(1), self.num(1)),
        }
    }

    /// Keeps where the run is and where its view ends, for a place to be
    /// read from there.
    fn keeping(&mut self) -> Op {
        let Some((pos, end)) = self.pair() else {
            return nothing();
        };
        seq([set(pos, Num::Pos), set(end, Num::Pos + Num::Left)])
    }

    fn some_field(&mut self, body: Op) -> Op {
        field(self.c.below(3) as u32, body)
    }

    fn several(&mut self, budget: usize) -> Vec<Op> {
        (0..self.c.below(4)).map(|_| self.op(budget)).collect()
    }

    fn op(&mut self, budget: usize) -> Op {
        if budget == 0 || self.c.below(3) == 0 {
            return self.leaf();
        }
        let inner = budget - 1;
        match self.c.pick(self.kinds) {
            Kind::Seq => Op::Seq(self.several(inner)),
            Kind::Field => {
                let body = self.op(inner);
                self.some_field(body)
            }
            Kind::Choice => Op::Choice(self.several(inner)),
            Kind::Sub => sub(self.num(1), self.op(inner)),
            Kind::Call | Kind::Again => self.call(),
            Kind::Switch => self.switch(inner),
            Kind::Times => times(self.num(1), self.op(inner)),
            Kind::While => as_long_as(self.num(1), self.op(inner)),
            Kind::Many => Op::Many {
                min: self.c.below(3) as u32,
                body: Box::new(self.op(inner)),
            },
            Kind::Ahead => ahead(self.op(inner)),
            Kind::Not => not(self.op(inner)),
            Kind::Also => also(self.op(inner)),
            Kind::At => {
                let (pos, end) = self.place();
                let read = match self.c.one_in(2) {
                    true => self.some_field(skip(Num::Left)),
                    false => self.op(inner),
                };
                at(pos, end, read)
            }
            Kind::Decode => {
                let decoder = self.decoder();
                self.decoded(decoder, inner)
            }
            Kind::Function => {
                let decoder = self.function();
                self.decoded(decoder, inner)
            }
            Kind::Type => self.typed(),
            Kind::Make => self.make(inner),
            Kind::Tried => self.tried(inner),
        }
    }

    fn switch(&mut self, inner: usize) -> Op {
        let on = self.num(1);
        let case = |draw: &mut Self| {
            let of = |draw: &mut Self| match draw.c.one_in(3) {
                true => draw.c.below(260) as i64 - 2,
                false => i64::from(draw.c.pick(LETTERS)),
            };
            let (a, b) = (of(draw), of(draw));
            let hi = match draw.c.one_in(2) {
                true => a.max(b),
                false => a.min(b),
            };
            Case {
                lo: a.min(b),
                hi,
                body: draw.op(inner),
            }
        };
        Op::Switch {
            on,
            cases: (0..self.c.below(4)).map(|_| case(self)).collect(),
            default: (self.c.one_in(2)).then(|| Box::new(self.op(inner))),
        }
    }

    /// Most often a key that leaves letters letters, and a decoder that
    /// takes any bytes.
    fn decoder(&mut self) -> Decoder {
        match self.c.below(11) {
            0 | 1 => Decoder::Xor(num(self.c.below(2) as i64)),
            2 => Decoder::Rotate(num(8 * self.c.below(2) as i64)),
            3 => Decoder::XorBytes(vec![0, 1]),
            4 => {
                let len = 1 + self.c.below(3);
                Decoder::XorBytes(self.letters(len))
            }
            5 => Decoder::XorAt {
                pos: num(self.c.below(4) as i64),
                len: num(1 + self.c.below(2) as i64),
            },
            6 => Decoder::XorAt {
                pos: self.num(1),
                len: self.num(1),
            },
            7 => Decoder::Xor(self.num(1)),
            8 => Decoder::Rotate(self.num(1)),
            9 => Decoder::Layer(num(self.c.below(Codec::ALL.len() + 2) as i64 + NO_LAYER)),
            _ => Decoder::Codec(self.c.pick(&Codec::ALL)),
        }
    }

    fn given(&mut self) -> Given {
        let on = self.num(1);
        match self.c.below(6) {
            0 => Given::Int(on),
            1 => Given::Bool(on),
            2 => Given::Float(on),
            3 => Given::Str {
                on,
                of: ["a", "", "\u{e9}"].map(String::from).into(),
            },
            4 => Given::Bytes {
                on,
                of: vec![b"b".to_vec(), Vec::new()],
            },
            _ => {
                let each = self.c.pick(&[Each::Bytes, Each::Str]);
                let (at, end) = self.place();
                Given::Held {
                    of: Held { lists: 0, each },
                    len: end - at.clone(),
                    at,
                }
            }
        }
    }

    fn function(&mut self) -> Decoder {
        let (name, args) = match self.c.below(20) {
            0..=8 => ("shift", vec![Given::Int(num(self.c.below(2) as i64))]),
            9..=17 => {
                let args = (0..self.c.below(4)).map(|_| self.given()).collect();
                ("handed", args)
            }
            18 => ("zeros", vec![Given::Int(self.num(1) & 63)]),
            _ => ("nowhere", Vec::new()),
        };
        Decoder::Function {
            name: name.into(),
            args,
        }
    }

    /// The body is to use up the stream: most often something skips what it
    /// leaves, and a field holds it all.
    fn decoded(&mut self, decoder: Decoder, inner: usize) -> Op {
        let before = self.keeping();
        let body = match self.c.one_in(3) {
            true => seq([self.keeping(), self.op(inner)]),
            false => self.op(inner),
        };
        let body = match self.c.below(5) {
            0 => body,
            1 => seq([body, skip(Num::Left)]),
            _ => self.some_field(seq([body, skip(Num::Left)])),
        };
        seq([before, decode(decoder, body)])
    }

    fn typed(&mut self) -> Op {
        let name = match self.c.below(20) {
            19 => "nowhere",
            18 => "greedy",
            _ => "run",
        };
        let args = [self.given(), self.given()];
        let path = self.c.pick(&["len", "in.odd", "bytes"]);
        let path = path.split('.').map(String::from).collect();
        let asked = self.pair().map(|(is, number)| (path, [is, number]));
        typed(name, args, asked, skip(Num::Left))
    }

    /// A call, which often asks first whether what it would read is being
    /// read.
    fn call(&mut self) -> Op {
        let rule = self.c.below(self.shapes.len());
        let shape = self.shapes[rule];
        let args: Vec<Num> = (0..shape.params).map(|_| self.num(1)).collect();
        let kept = |draw: &mut Self| draw.c.one_in(2).then(|| draw.slot()).flatten();
        let into: Vec<Option<usize>> = (0..shape.gives).map(|_| kept(self)).collect();
        let mut read = call_into(rule, args.clone(), into);
        // A call is where a run goes deep.
        if self.kinds.contains(&Kind::Tried) && self.c.one_in(2) {
            read = tried([read], self.past(0));
        }
        match self.slot() {
            Some(into) if shape.opens && !self.c.one_in(5) => {
                // What is found shows in how far it moves.
                let told = field(AGAIN, skip(slot(into) & self.c.below(4) as i64));
                choice([seq([again(rule, args, into), told]), read])
            }
            _ => read,
        }
    }

    fn past(&mut self, inner: usize) -> [Op; 4] {
        std::array::from_fn(|_| match self.c.below(8) {
            0..=4 => field(PAST, nothing()),
            5 => field(PAST, skip(self.c.below(3) as i64)),
            6 => fail(),
            _ => self.op(inner),
        })
    }

    fn tried(&mut self, inner: usize) -> Op {
        let ways = (0..1 + self.c.below(2)).map(|_| self.op(inner));
        let ways: Vec<Op> = ways.collect();
        tried(ways, self.past(inner))
    }

    /// Bytes that are made, most often of what is there, then read.
    fn make(&mut self, inner: usize) -> Op {
        let Some((pos, len)) = self.pair() else {
            return self.leaf();
        };
        let mut pieces: Vec<Piece> = (0..self.c.below(5)).map(|_| self.piece()).collect();
        // A list of parts of the input, then what each of them is.
        let mut listed = Vec::new();
        if self.c.one_in(3) {
            let count = self.c.below(4);
            listed.push(set(pos, 1));
            for _ in 0..count {
                let part = (num(self.near(6)), num(self.near(3)));
                listed.push(record(pos, part, len));
            }
            let count = match self.c.one_in(8) {
                true => self.near(4),
                false => count as i64,
            };
            pieces.push(each_of(pos, count));
        }
        let changes: Vec<Change> = (0..self.c.below(4).saturating_sub(1))
            .map(|_| self.change())
            .collect();
        listed.push(make(pieces, changes, pos, len));
        let made = seq(listed);
        let end = slot(pos) + slot(len);
        let read = self.op(inner);
        let read = self.some_field(seq([read, skip(Num::Left)]));
        let made = seq([made, at(slot(pos), end, read)]);
        // One that can not be made is left out, or ends what it is in.
        match self.c.one_in(4) {
            true => made,
            false => choice([made, nothing()]),
        }
    }

    /// Most often a place there is, sometimes any number.
    fn near(&mut self, most: usize) -> i64 {
        match self.c.one_in(16) {
            true => self.c.pick(&[-1, i64::MIN, i64::MAX, 1 << 40]),
            false => self.c.below(most + 1) as i64,
        }
    }

    fn piece(&mut self) -> Piece {
        match self.c.below(8) {
            0 => {
                let len = self.c.below(20);
                Piece::Const(self.letters(len))
            }
            1 => Piece::Const("\u{65e5}\u{44f}tr\u{e2}me".into()),
            2 | 3 => {
                let from = self.near(6);
                held(from, self.near(4))
            }
            4 => {
                let (pos, end) = self.place();
                held(pos.clone(), end - pos)
            }
            5 => Piece::Byte(num(self.near(0x7f))),
            6 => decimal(num(self.near(1000)) * self.near(1000)),
            _ => Piece::Decimal {
                value: self.num(1),
                signed: false,
            },
        }
    }

    fn change(&mut self) -> Change {
        let encodings: Vec<Encoding> = Encoding::all().collect();
        let (from, to) = match self.c.below(5) {
            0 => return Change::Reversed,
            1 | 2 => {
                let from = self.near(3);
                let to = from.wrapping_add(self.near(4));
                return Change::Between {
                    from: num(from),
                    to: num(to),
                };
            }
            3 => (Encoding::Utf8, self.c.pick(&encodings)),
            _ => (self.c.pick(&encodings), Encoding::Utf8),
        };
        Change::Encoding { from, to }
    }

    fn leaf(&mut self) -> Op {
        match self.c.below(12) {
            0 => {
                let len = self.c.pick(&[0, 1, 1, 2, 3, 4, 5, 7, 8, 9, 12, 16, 17]);
                Op::Lit(self.letters(len))
            }
            1 => byte(self.set()),
            2 => Op::Run {
                set: self.set(),
                min: self.c.below(3) as u32,
            },
            3 => skip(self.num(1)),
            4 => prim(self.c.pick(Prim::ALL)),
            5 => check(self.num(2)),
            6 => end(),
            7 => self.keeping(),
            8 => worth(self.c.below(3) as u32, self.num(2)),
            9 | 10 => {
                let prim = self.c.pick(Prim::ALL);
                Op::Prim {
                    prim,
                    into: self.slot(),
                }
            }
            _ => match self.slot() {
                Some(slot) => set(slot, self.num(2)),
                None => nothing(),
            },
        }
    }
}

/// What reads nothing.
fn nothing() -> Op {
    seq([])
}

/// Every operation of this one, what it holds first, handed to `change`.
pub fn each(op: &mut Op, change: &mut dyn FnMut(&mut Op)) {
    op.parts_mut().for_each(|part| each(part, change));
    change(op);
}

/// Whether a plan does something else past a bound of the run: one that does
/// is not ended by it.
pub fn goes_on(plan: &Plan) -> bool {
    let goes = |op: &Op| matches!(op, Op::Tried { .. });
    plan.rules.iter().any(|rule| rule.body.holds(&goes))
}
