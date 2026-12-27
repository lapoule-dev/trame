//! Libraries drawn at random, with everything that the model can say: some
//! mean nothing, and are for what holds of those too.

use trame_core::expr::{BinOp, Expr, UnOp};
use trame_core::hash::Hash;
use trame_core::model::{
    Algorithm, Alphabet, Attr, Codec, Constant, Endian, Enum, Evidence, Extent, Instance,
    InstanceBody, Joined, Knob, Layer, Level, Library, Meaning, Number, Own, Param, Process,
    Quantity, Region, Relation, Repeat, Setting, Size, Switch, Terminator, Text, Type, Valid,
    ValueType, What,
};
use trame_core::plan::ByteSet;
use trame_core::prim::{Order, Prim};

use crate::drawn::Choices;

/// Few names for each thing, so that one is often that of something.
const TYPES: [&str; 4] = ["t", "u", "v", "file"];
const FIELDS: [&str; 5] = ["a", "b", "len", "data", "p"];
const ENUMS: [&str; 2] = ["e", "f"];
const LABELS: [&str; 3] = ["one", "two", "not"];
const ORDERS: [Order; 2] = [Order::Little, Order::Big];

/// A library: one description most often, or up to three that import one
/// another, the later ones composites that the first may use by their hash.
pub fn library(c: &mut Choices) -> Library {
    let mut library = Library::default();
    let mut draw = Draw {
        c,
        composites: Vec::new(),
    };
    let others = [0, 0, 1, 2][draw.c.below(4)];
    for _ in 0..others {
        let mut composite = draw.root();
        if draw.c.one_in(2) {
            composite.type_params = vec!["of".into()];
        }
        let hash = library.define(composite);
        draw.composites.push(hash);
    }
    let first = draw.root();
    library.roots.insert(0, first);
    library.imports = (0..=others)
        .map(|_| match draw.c.one_in(3) {
            true => vec![draw.c.below(others + 1)],
            false => Vec::new(),
        })
        .collect();
    library
}

/// Draws the parts of a library.
struct Draw<'a> {
    c: &'a mut Choices,
    composites: Vec<Hash>,
}

impl Draw<'_> {
    /// This, one time in so many.
    fn seldom<T>(&mut self, once_in: usize, what: impl FnOnce(&mut Self) -> T) -> Option<T> {
        self.c.one_in(once_in).then(|| what(self))
    }

    fn list<T>(&mut self, most: usize, mut what: impl FnMut(&mut Self) -> T) -> Vec<T> {
        (0..self.c.below(most + 1)).map(|_| what(self)).collect()
    }

    fn name(&mut self, among: &[&'static str]) -> String {
        self.c.pick(among).into()
    }

    /// A path of one name, or of two.
    fn path(&mut self, among: &[&'static str]) -> Vec<String> {
        let mut path = Vec::new();
        if self.c.one_in(5) {
            path.push(self.name(&TYPES));
        }
        path.push(self.name(among));
        path
    }

    fn root(&mut self) -> Type {
        Type {
            id: "file".into(),
            opaque_types: self.c.one_in(8),
            imports: self.list(1, |draw| draw.name(&["common", "dir/other"])),
            type_params: self.seldom(12, |_| "of".into()).into_iter().collect(),
            ..self.ty(2)
        }
    }

    /// A type that holds others, so many levels of them at most.
    fn ty(&mut self, levels: usize) -> Type {
        let nested = if levels == 0 { 0 } else { 2 };
        Type {
            id: self.name(&TYPES),
            endian: self.seldom(2, Self::endian),
            bit_endian: self.seldom(4, |draw| draw.c.pick(&ORDERS)),
            encoding: self.seldom(2, Self::encoding),
            imports: Vec::new(),
            params: self.list(1, Self::param),
            type_params: Vec::new(),
            seq: self.list(4, |draw| draw.attr(2)),
            instances: self.list(1, Self::instance),
            types: self.list(nested, |draw| draw.ty(levels - 1)),
            enums: self.list(1, Self::names),
            opaque_types: false,
            evidence: self.evidence(),
        }
    }

    fn encoding(&mut self) -> String {
        self.name(&["UTF-8", "ASCII", "UTF-16LE", "SJIS", "none"])
    }

    fn endian(&mut self) -> Endian {
        match self.c.one_in(5) {
            false => Endian::Fixed(self.c.pick(&ORDERS)),
            true => Endian::Switch(self.switch(|draw| draw.c.pick(&ORDERS))),
        }
    }

    fn switch<T>(&mut self, mut case: impl FnMut(&mut Self) -> T) -> Switch<T> {
        let on = self.expr(1);
        let mut cases = self.list(2, |draw| (Some(draw.expr(0)), case(draw)));
        if self.c.one_in(2) {
            cases.push((None, case(self)));
        }
        Switch { on, cases }
    }

    fn evidence(&mut self) -> Option<Evidence> {
        self.seldom(12, |draw| Evidence {
            support: draw.c.below(9) as u64,
            cost: draw.c.pick(&[0, 1, Evidence::BIT, u64::MAX]),
            trials: draw.c.below(3) as u64,
            confidence: draw.seldom(2, |draw| draw.c.pick(&[0, 1, Evidence::CERTAIN])),
        })
    }

    fn param(&mut self) -> Param {
        Param {
            id: "p".into(),
            ty: self.seldom(2, |draw| draw.value_type(2)),
            enum_name: self.seldom(6, |draw| draw.path(&ENUMS)),
        }
    }

    fn value_type(&mut self, levels: usize) -> ValueType {
        match self.c.below(12) {
            0..=2 => ValueType::Number(self.number()),
            3 => ValueType::Bits(self.c.pick(&[1, 3, 64])),
            4 => ValueType::Bool,
            5 => ValueType::Str,
            6 => ValueType::Bytes,
            7 => ValueType::Struct,
            8 => ValueType::Io,
            9 => ValueType::Any,
            10 if levels > 0 => ValueType::Array(Box::new(self.value_type(levels - 1))),
            _ => ValueType::User(self.path(&TYPES)),
        }
    }

    fn number(&mut self) -> Number {
        let prim = self.c.pick(Prim::ALL);
        match prim.order() {
            Some(_) if !self.c.one_in(4) => Number::Default {
                kind: prim.kind(),
                bytes: prim.size(),
            },
            _ => Number::Exact(prim),
        }
    }

    fn attr(&mut self, levels: usize) -> Attr {
        let what = self.what(levels);
        // Bytes that nothing says the end of are refused.
        let bounded = matches!(what, What::Bytes | What::Opaque);
        let bounded = bounded || matches!(&what, What::Str { zero_ended, .. } if !zero_ended);
        let mut attr = Attr {
            id: match self.c.one_in(5) {
                true => None,
                false => Some(self.name(&FIELDS)),
            },
            extent: match bounded {
                true => Some(self.extent()),
                false => self.seldom(8, Self::extent),
            },
            process: self.seldom(12, Self::process),
            enum_name: match what {
                What::Number(_) => self.seldom(4, |draw| draw.path(&ENUMS)),
                _ => None,
            },
            valid: self.seldom(6, Self::valid),
            repeat: self.seldom(4, Self::repeat),
            cond: self.seldom(5, |draw| draw.condition()),
            parent: self.seldom(25, |draw| draw.expr(1)),
            relation: self.seldom(10, Self::relation),
            layers: Vec::new(),
            means: self.seldom(20, Self::means),
            evidence: self.evidence(),
            ..Attr::new(what)
        };
        if self.c.one_in(10) {
            attr.layers = self.list(2, Self::layer);
            attr.extent = Some(self.extent());
        }
        attr
    }

    fn what(&mut self, levels: usize) -> What {
        match self.c.below(24) {
            0..=6 => What::Number(self.number()),
            7 => What::Magic(
                self.c
                    .pick(&[&b"a"[..], b"", b"PK\x03\x04", b"\0\xff"])
                    .into(),
            ),
            8 | 9 => What::Bytes,
            10 | 11 => What::Str {
                encoding: self.seldom(2, Self::encoding),
                zero_ended: self.c.one_in(2),
            },
            12 | 13 => What::Bits {
                width: self.c.pick(&[1, 3, 8, 13, 64]),
                order: self.seldom(3, |draw| draw.c.pick(&ORDERS)),
            },
            14..=17 => What::User {
                path: self.path(&TYPES),
                args: self.args(),
            },
            18 if !self.composites.is_empty() => self.composite(levels),
            19 if levels > 0 => What::Switch(self.switch(|draw| match draw.what(levels - 1) {
                // A case is never itself a switch.
                What::Switch(_) => What::Bytes,
                other => other,
            })),
            20 if self.c.one_in(4) => What::TypeParam("of".into()),
            21 if levels > 0 => What::Text(self.text(levels - 1)),
            22 => What::Opaque,
            _ => What::Number(Number::Exact(Prim::U8)),
        }
    }

    fn args(&mut self) -> Vec<Expr> {
        self.seldom(4, |draw| draw.expr(1)).into_iter().collect()
    }

    fn composite(&mut self, levels: usize) -> What {
        let hash = self.c.pick(&self.composites.clone());
        let given = |draw: &mut Self| match levels {
            0 => What::Number(draw.number()),
            _ => draw.what(levels - 1),
        };
        What::Composite {
            hash,
            args: self.args(),
            types: self.list(1, given),
        }
    }

    fn set(&mut self) -> ByteSet {
        let set = self.c.pick(&[
            ByteSet::of(b"a"),
            ByteSet::span(b'0', b'9'),
            ByteSet::of(b" \n"),
            ByteSet::EMPTY,
        ]);
        match self.c.one_in(4) {
            true => set.inverted(),
            false => set,
        }
    }

    fn text(&mut self, levels: usize) -> Text {
        match self.c.below(5) {
            0 | 1 => Text::Run {
                set: self.set(),
                min: self.c.below(3) as u64,
                max: self.seldom(3, |draw| draw.c.pick(&[2, 5, 0, u64::MAX])),
            },
            2 => Text::Choice(self.list(3, |draw| draw.attr(levels))),
            3 => Text::Ahead(Box::new(self.what(levels))),
            _ => Text::Not(Box::new(self.what(levels))),
        }
    }

    fn terminator(&mut self) -> Terminator {
        Terminator {
            byte: self.c.pick(&[0, b'a', b'\n', 0xff]),
            include: self.c.one_in(3),
            consume: !self.c.one_in(3),
            eos_error: !self.c.one_in(3),
        }
    }

    fn extent(&mut self) -> Extent {
        match self.c.one_in(4) {
            true => Extent::Terminated(self.terminator()),
            false => Extent::Sized {
                size: match self.c.one_in(4) {
                    true => Size::ToEnd,
                    false => Size::Bytes(self.expr(1)),
                },
                terminator: self.seldom(6, Self::terminator),
                pad_right: self.seldom(6, |draw| draw.c.pick(&[0, b' '])),
            },
        }
    }

    fn process(&mut self) -> Process {
        match self.c.below(5) {
            0 => Process::Xor(self.expr(1)),
            1 => Process::Rol(self.expr(1)),
            2 => Process::Ror(self.expr(1)),
            3 => Process::Zlib,
            _ => Process::Custom {
                name: self.name(&["shift", "my.name"]),
                args: self.args(),
            },
        }
    }

    fn valid(&mut self) -> Valid {
        match self.c.below(5) {
            0 => Valid {
                eq: Some(self.expr(0)),
                ..Valid::default()
            },
            1 => Valid {
                min: self.seldom(2, |draw| draw.expr(0)),
                max: self.seldom(2, |draw| draw.expr(0)),
                ..Valid::default()
            },
            2 => Valid {
                any_of: self.list(3, |draw| draw.expr(0)),
                ..Valid::default()
            },
            3 => Valid {
                expr: Some(self.condition()),
                ..Valid::default()
            },
            _ => Valid {
                in_enum: true,
                ..Valid::default()
            },
        }
    }

    fn repeat(&mut self) -> Repeat {
        match self.c.below(4) {
            0 => Repeat::Times(self.expr(1)),
            1 => Repeat::ToEnd,
            2 => Repeat::Until(self.condition()),
            _ => Repeat::Many {
                min: self.c.below(3) as u64,
            },
        }
    }

    fn field(&mut self) -> Expr {
        let name = Expr::Name(self.name(&FIELDS));
        match self.c.below(6) {
            0 => Expr::Member(Box::new(Expr::Name("_parent".into())), "a".into()),
            1 => Expr::Index(Box::new(name), Box::new(Expr::Int(self.c.below(3) as i128))),
            _ => name,
        }
    }

    fn relation(&mut self) -> Relation {
        let region = |draw: &mut Self| {
            let first = draw.field();
            let last = match draw.c.one_in(2) {
                true => draw.field(),
                false => first.clone(),
            };
            Region {
                decoded: draw.c.one_in(4).then(|| draw.codec()),
                ..Region::between(first, last)
            }
        };
        let quantity = |draw: &mut Self| match draw.c.below(4) {
            0 => Quantity::Len(region(draw)),
            1 => Quantity::Count(draw.field()),
            2 => Quantity::Offset(draw.field()),
            _ => Quantity::Checksum {
                algorithm: draw.c.pick(&Algorithm::ALL).0,
                region: region(draw),
                own: draw.c.one_in(3).then(|| match draw.c.one_in(2) {
                    true => Own::LeftOut,
                    false => Own::Byte(draw.c.below(256) as u8),
                }),
            },
        };
        let measured = trame_core::model::enrich::measured(self.c.below(2));
        Relation {
            of: self.list(2, quantity),
            value: match self.c.one_in(3) {
                true => self.expr(1),
                false => measured,
            },
            cond: self.c.one_in(4).then(|| self.expr(1)),
            base: self.c.one_in(4).then(|| 2 + self.c.below(35) as u32),
            evidence: self.evidence(),
        }
    }

    fn codec(&mut self) -> Codec {
        const CODECS: [Codec; 12] = [
            Codec::Zlib,
            Codec::Hex,
            Codec::Base64(Alphabet::Standard),
            Codec::Base64(Alphabet::Url),
            Codec::Gzip,
            Codec::Deflate,
            Codec::Lz4,
            Codec::Lz4Block,
            Codec::Zstd,
            Codec::Snappy,
            Codec::Json,
            Codec::Yaml,
        ];
        self.c.pick(&CODECS)
    }

    fn layer(&mut self) -> Layer {
        const KNOBS: [Knob; 8] = [
            Knob::Effort,
            Knob::Upper,
            Knob::Padding,
            Knob::LineWidth,
            Knob::LineEnd,
            Knob::Window,
            Knob::Memory,
            Knob::Strategy,
        ];
        Layer {
            codec: match self.c.one_in(4) {
                false => self.codec().into(),
                true => (self.switch(|draw| draw.seldom(3, Self::codec))).into(),
            },
            level: match self.c.below(4) {
                0 => Level::Frozen,
                1 => Level::Tree,
                _ => Level::Exact(self.list(2, |draw| Setting {
                    knob: draw.c.pick(&KNOBS),
                    value: draw.seldom(2, |draw| draw.expr(0)),
                })),
            },
            evidence: self.evidence(),
        }
    }

    fn means(&mut self) -> Meaning {
        match self.c.below(10) {
            0 => Meaning::Number {
                base: self.c.pick(&[10, 2, 16, 36, 1]),
            },
            1 => Meaning::Text,
            2 => Meaning::Char,
            3 => Meaning::List,
            4 => Meaning::Map,
            5 => Meaning::Is(Constant::Null),
            6 => Meaning::Is(Constant::Bool(self.c.one_in(2))),
            7 => Meaning::Is(Constant::Str(self.name(&["\n", "", "\u{e9}"]))),
            8 => Meaning::Is(Constant::NotANumber),
            _ => Meaning::Is(Constant::Infinite {
                negative: self.c.one_in(2),
            }),
        }
    }

    fn instance(&mut self) -> Instance {
        let body = match self.c.one_in(2) {
            true => InstanceBody::Value {
                value: self.expr(2),
                enum_name: self.seldom(6, |draw| draw.path(&ENUMS)),
                cond: self.seldom(4, |draw| draw.condition()),
                evidence: self.evidence(),
            },
            false => InstanceBody::Read {
                pos: self.seldom(2, |draw| draw.expr(1)),
                io: self.seldom(5, |draw| match draw.c.below(3) {
                    0 => Expr::Name("_io".into()),
                    1 => of(Expr::Name("_root".into()), "_io"),
                    _ => draw.expr(0),
                }),
                attr: Box::new(Attr {
                    id: None,
                    joined: self.seldom(8, |draw| Joined {
                        of: draw.expr(1),
                        each: draw.expr(1),
                        cond: draw.seldom(2, |draw| draw.condition()),
                    }),
                    ..self.attr(1)
                }),
            },
        };
        Instance {
            id: self.name(&["i", "b", "data"]),
            body,
        }
    }

    fn names(&mut self) -> Enum {
        let value = |draw: &mut Self| {
            let value = draw.c.pick(&[0, 1, 2, -1, i128::from(u64::MAX)]);
            (value, draw.name(&LABELS))
        };
        Enum {
            id: self.name(&ENUMS),
            values: self.list(3, value),
        }
    }

    /// Something true or not, most often.
    fn condition(&mut self) -> Expr {
        let (a, b) = (self.expr(1), self.expr(0));
        let op = self.c.pick(&[BinOp::Eq, BinOp::Ne, BinOp::Lt, BinOp::Gt]);
        Expr::Binary(op, Box::new(a), Box::new(b))
    }

    /// A number most often, small most often.
    fn expr(&mut self, levels: usize) -> Expr {
        if levels == 0 || self.c.one_in(2) {
            return match self.c.below(12) {
                0..=3 => Expr::Int(self.c.below(5) as i128),
                4..=7 => self.field(),
                8 => Expr::Name(self.name(&["_", "_index", "_io", "p"])),
                9 => of(
                    Expr::Name("_io".into()),
                    self.c.pick(&["pos", "size", "eof"]),
                ),
                10 => Expr::Bool(self.c.one_in(2)),
                _ => self.other(),
            };
        }
        const OPS: [BinOp; 8] = [
            BinOp::Add,
            BinOp::Sub,
            BinOp::Mul,
            BinOp::Div,
            BinOp::BitAnd,
            BinOp::Shl,
            BinOp::Eq,
            BinOp::And,
        ];
        let [a, b, d] = [(); 3].map(|()| Box::new(self.expr(levels - 1)));
        match self.c.below(8) {
            0..=4 => Expr::Binary(self.c.pick(&OPS), a, b),
            // A number below zero is one number.
            5 => match (self.c.pick(&[UnOp::Neg, UnOp::Not]), *a) {
                (UnOp::Neg, Expr::Int(number)) => Expr::Int(-number),
                (UnOp::Neg, Expr::Float(number)) => Expr::Float(-number),
                (op, a) => Expr::Unary(op, Box::new(a)),
            },
            6 => Expr::Ternary(a, b, d),
            _ => of(*a, self.c.pick(&["to_i", "length", "size", "first"])),
        }
    }

    /// What is no whole number.
    fn other(&mut self) -> Expr {
        match self.c.below(5) {
            0 => Expr::Str(self.name(&["a", "", "\"\\\n"])),
            1 => Expr::Float(self.c.pick(&[0.5, -0.0, 1e300])),
            2 => Expr::Array(vec![Expr::Int(1), self.field()]),
            3 => Expr::SizeOf {
                ty: self.name(&TYPES),
                bits: self.c.one_in(2),
            },
            _ => Expr::EnumLit {
                path: vec!["e".into()],
                label: self.name(&LABELS),
            },
        }
    }
}

/// A member of what an expression gives.
fn of(expr: Expr, member: &str) -> Expr {
    Expr::Member(Box::new(expr), member.into())
}
