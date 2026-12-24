//! Numbers of eight bytes without a sign lowered: what an expression makes
//! of `2^63` and more, written as a plan and read by the reference engine.
//!
//! What is expected of an expression drawn at random is what the evaluator
//! of the language says, which works integers out in 128 bits.

use trame_core::expr::{BinOp, Env, EvalError, Expr, UnOp, Value, eval};
use trame_core::json::json;
use trame_core::lower::{Lowered, Unsupported, lower};
use trame_core::model::Library;
use trame_core::plan;
use trame_ksy::import::import;

/// The first number that 64 bits do not hold with a sign.
const HALF: i128 = 1 << 63;

fn library(source: &str) -> Library {
    Library::alone(import(source).unwrap_or_else(|error| panic!("{error:?}\n{source}")))
}

fn lowered(source: &str) -> Lowered {
    lower(&library(source)).unwrap_or_else(|refused| {
        let refused: Vec<String> = refused.iter().map(|one| one.to_string()).collect();
        panic!("{refused:?}\n{source}")
    })
}

/// How many bytes of an input a description takes: nothing when it does
/// not match.
fn taken(lowered: &Lowered, input: &[u8]) -> Option<usize> {
    let parsed = plan::run(&lowered.plan, input).unwrap();
    parsed.map(|parsed| parsed.end)
}

/// What the fields are read from.
#[derive(Clone, Copy, Debug)]
struct Read {
    a: u64,
    b: u64,
    c: i64,
    d: u32,
    e: i8,
    f: u64,
}

/// Two numbers without a sign, others with one, and 64 bits.
const FIELDS: [(&str, &str); 6] = [
    ("a", "u8"),
    ("b", "u8"),
    ("c", "s8"),
    ("d", "u4"),
    ("e", "s1"),
    ("f", "b64"),
];
const LEN: usize = 37;

impl Read {
    fn bytes(&self) -> Vec<u8> {
        [
            &self.a.to_le_bytes()[..],
            &self.b.to_le_bytes(),
            &self.c.to_le_bytes(),
            &self.d.to_le_bytes(),
            &self.e.to_le_bytes(),
            &self.f.to_be_bytes(),
        ]
        .concat()
    }

    fn input(&self) -> Vec<u8> {
        [self.bytes(), vec![0; 4]].concat()
    }
}

/// What was read, with the computed instances that are named beside it:
/// `i0`, then `i1`.
struct Reading<'a> {
    fields: Read,
    instances: &'a [Expr],
}

impl Reading<'_> {
    fn instance(&self, name: &str) -> Option<&Expr> {
        self.instances
            .get(name.strip_prefix('i')?.parse::<usize>().ok()?)
    }

    /// Whether each of them has a value.
    fn all_there(&self) -> bool {
        self.instances.iter().all(|one| eval(one, self).is_ok())
    }
}

impl Env for Reading<'_> {
    fn name(&self, name: &str) -> Result<Value, EvalError> {
        if let Some(value) = self.instance(name) {
            return eval(value, self);
        }
        Ok(Value::Int(match name {
            "a" => self.fields.a.into(),
            "b" => self.fields.b.into(),
            "c" => self.fields.c.into(),
            "d" => self.fields.d.into(),
            "e" => self.fields.e.into(),
            "f" => self.fields.f.into(),
            _ => return Err(EvalError::UnknownName(name.into())),
        }))
    }

    fn cast(&self, value: Value, ty: &str) -> Result<Value, EvalError> {
        let Value::Int(value) = value else {
            return Ok(value);
        };
        // Eight bytes keep the 64 bits, a narrower type the number.
        let seen = match ty {
            "u8" => i128::from(value as u64),
            "s8" => i128::from(value as i64),
            "u4" if u32::try_from(value).is_ok() => value,
            "s4" if i32::try_from(value).is_ok() => value,
            "s1" if i8::try_from(value).is_ok() => value,
            _ => return Err(EvalError::Invalid(ty.into())),
        };
        Ok(Value::Int(seen))
    }
}

/// Where a condition is asked, and where the numbers it is of are.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Asked {
    /// Of the fields before it, and of computed instances beside them.
    Here,
    /// The same, each instance depending on where the stream is.
    Moving,
    /// Of the fields and the instances of a structure.
    Inside,
    /// Of those of the structure it is in.
    Above,
    /// Of what a structure is handed, and of its instances.
    Handed,
}

/// The same with each name asked of another structure.
fn of(expr: &Expr, whose: &str) -> Expr {
    let same = |expr: &Expr| Box::new(of(expr, whose));
    match expr {
        Expr::Name(name) => Expr::Member(Box::new(Expr::Name(whose.into())), name.clone()),
        Expr::Unary(op, a) => Expr::Unary(*op, same(a)),
        Expr::Binary(op, a, b) => Expr::Binary(*op, same(a), same(b)),
        Expr::Ternary(a, b, c) => Expr::Ternary(same(a), same(b), same(c)),
        Expr::Cast(a, ty) => Expr::Cast(same(a), ty.clone()),
        other => other.clone(),
    }
}

/// The fields, then bytes: one when a condition holds, and two otherwise.
fn saying(asked: Asked, instances: &[Expr], cond: &Expr) -> String {
    let seq = |fields: &str, pad: &str| format!("{pad}seq:\n{fields}");
    let fields = |pad: &str| -> String {
        let field = |(id, ty): &(&str, &str)| format!("{pad}  - id: {id}\n{pad}    type: {ty}\n");
        FIELDS.iter().map(field).collect()
    };
    let computed = |pad: &str| -> String {
        // The stream is there when `said` asks.
        let more = match asked {
            Asked::Moving => format!(" + (_io.pos - {LEN})"),
            _ => String::new(),
        };
        let one = |(at, value): (usize, &Expr)| {
            format!("{pad}  i{at}:\n{pad}    value: '({value}){more}'\n")
        };
        let all: String = instances.iter().enumerate().map(one).collect();
        match all.is_empty() {
            true => all,
            false => format!("{pad}instances:\n{all}"),
        }
    };
    let said = |whose: &str, pad: &str| {
        let cond = match whose {
            "" => cond.clone(),
            whose => of(cond, whose),
        };
        format!("{pad}  - id: said\n{pad}    size: '({cond}) ? 1 : 2'\n")
    };
    let head = "meta:\n  id: t\n  endian: le\n";
    match asked {
        Asked::Here | Asked::Moving => format!(
            "{head}{}{}",
            seq(&(fields("") + &said("", "")), ""),
            computed("")
        ),
        Asked::Inside => format!(
            "{head}{}types:\n  part:\n{}{}",
            seq(
                &("  - id: x\n    type: part\n".to_string() + &said("x", "")),
                ""
            ),
            seq(&fields("    "), "    "),
            computed("    ")
        ),
        Asked::Above => format!(
            "{head}{}{}types:\n  part:\n{}",
            seq(&(fields("") + "  - id: x\n    type: part\n"), ""),
            computed(""),
            seq(&said("_parent", "    "), "    ")
        ),
        Asked::Handed => {
            let param = |(id, ty): &(&str, &str)| format!("      - id: {id}\n        type: {ty}\n");
            let params: String = FIELDS.iter().map(param).collect();
            format!(
                "{head}{}types:\n  part:\n    params:\n{params}{}{}",
                seq(
                    &(fields("") + "  - id: x\n    type: part(a, b, c, d, e, f)\n"),
                    ""
                ),
                seq(&said("", "    "), "    "),
                computed("    ")
            )
        }
    }
}

/// Whether a condition holds: nothing when there is no match.
fn said(lowered: &Lowered, read: &Read) -> Option<bool> {
    Some(match taken(lowered, &read.input())? - LEN {
        1 => true,
        2 => false,
        other => panic!("{other} bytes"),
    })
}

struct Drawn {
    state: u64,
    /// The computed instances that may be named.
    names: Vec<String>,
}

impl Drawn {
    fn next(&mut self) -> u64 {
        self.state ^= self.state << 13;
        self.state ^= self.state >> 7;
        self.state ^= self.state << 17;
        self.state.wrapping_mul(0x2545_f491_4f6c_dd1d) >> 16
    }

    fn below(&mut self, bound: usize) -> usize {
        self.next() as usize % bound
    }

    fn of<T: Copy>(&mut self, items: &[T]) -> T {
        items[self.below(items.len())]
    }

    /// 64 bits that are often near an edge of what they hold, with a sign
    /// or without.
    fn word(&mut self) -> u64 {
        const EDGES: [u64; 8] = [
            0,
            10,
            1 << 32,
            (1 << 53) + 1,
            1 << 62,
            1 << 63,
            u64::MAX / 3,
            u64::MAX,
        ];
        match self.below(5) {
            0 => self.next() << 16 | self.next(),
            1 => self.next() % 9,
            _ => self
                .of(&EDGES)
                .wrapping_add(self.next() % 5)
                .wrapping_sub(2),
        }
    }

    fn read(&mut self) -> Read {
        let near = self.word();
        Read {
            a: self.word(),
            b: match self.below(4) {
                0 => near,
                1 => self.next() % 5,
                _ => self.word(),
            },
            c: match self.below(3) {
                0 => near as i64,
                1 => (self.next() % 9) as i64 - 4,
                _ => self.word() as i64,
            },
            d: self.word() as u32,
            e: self.word() as i8,
            f: match self.below(3) {
                0 => near,
                _ => self.word(),
            },
        }
    }

    /// An integer: a field, a constant, or what is worked out from others.
    fn number(&mut self, depth: usize) -> Expr {
        const CONSTANTS: [i128; 12] = [
            0,
            1,
            2,
            3,
            10,
            255,
            1 << 32,
            HALF - 1,
            HALF,
            HALF + 1,
            2 * HALF - 1,
            1 << 40,
        ];
        let boxed = |expr: Expr| Box::new(expr);
        if depth == 0 || self.below(6) == 0 {
            if !self.names.is_empty() && self.below(2) == 0 {
                let which = self.below(self.names.len());
                return Expr::Name(self.names[which].clone());
            }
            return match self.below(9) {
                0..=2 => Expr::Name("a".into()),
                3 | 4 => Expr::Name("b".into()),
                5 => Expr::Name(self.of(&["c", "d", "e"]).into()),
                6 => Expr::Name("f".into()),
                _ => Expr::Int(self.of(&CONSTANTS)),
            };
        }
        let depth = depth - 1;
        let op = match self.below(14) {
            0 | 1 => BinOp::Add,
            2..=4 => BinOp::Sub,
            5 => BinOp::Mul,
            6 | 7 => BinOp::Div,
            8 => BinOp::Rem,
            9 => return self.shift(depth),
            10 => self.of(&[BinOp::BitAnd, BinOp::BitOr, BinOp::BitXor]),
            11 => {
                let op = self.of(&[UnOp::Neg, UnOp::BitNot]);
                return Expr::Unary(op, boxed(self.number(depth)));
            }
            12 => {
                let ty = self.of(&["u8", "s8", "u4", "s4", "s1"]);
                return Expr::Cast(boxed(self.number(depth)), ty.into());
            }
            _ => {
                let cond = self.condition(depth.min(1));
                let (then, other) = (self.number(depth), self.number(depth));
                return Expr::Ternary(boxed(cond), boxed(then), boxed(other));
            }
        };
        let (a, b) = (self.number(depth), self.number(depth));
        Expr::Binary(op, boxed(a), boxed(b))
    }

    /// A shift by less than 64: what more does is not of this file.
    fn shift(&mut self, depth: usize) -> Expr {
        let op = self.of(&[BinOp::Shl, BinOp::Shr, BinOp::Shr]);
        let by = match self.below(2) {
            0 => Expr::Int(self.of(&[0, 1, 7, 32, 62, 63])),
            _ => Expr::Binary(
                BinOp::BitAnd,
                Box::new(Expr::Name(self.of(&["b", "d"]).into())),
                Box::new(Expr::Int(63)),
            ),
        };
        Expr::Binary(op, Box::new(self.number(depth)), Box::new(by))
    }

    fn condition(&mut self, depth: usize) -> Expr {
        let op = self.of(&[
            BinOp::Eq,
            BinOp::Ne,
            BinOp::Lt,
            BinOp::Le,
            BinOp::Gt,
            BinOp::Ge,
        ]);
        let (a, b) = (self.number(depth), self.number(depth));
        Expr::Binary(op, Box::new(a), Box::new(b))
    }
}

/// What is known of a value that the evaluator works out, beside it.
#[derive(Clone, Copy, Default)]
struct Judged {
    /// A number of eight bytes without a sign has a part in it.
    wide: bool,
    /// One that has none has wrapped at 64 bits: the plan then has another
    /// number, as it always did.
    wraps: bool,
    /// Something in it is a number that 64 bits do not hold either way.
    past: bool,
}

/// Judges an expression, following what the evaluator works out of it.
fn judge(expr: &Expr, read: &Reading) -> Judged {
    let value = match eval(expr, read) {
        Ok(Value::Int(value)) => Some(value),
        _ => None,
    };
    let with = |parts: &[Judged]| Judged {
        wide: parts.iter().any(|one| one.wide),
        wraps: parts.iter().any(|one| one.wraps),
        past: parts.iter().any(|one| one.past),
    };
    let mut judged = match expr {
        Expr::Name(name) => match read.instance(name) {
            Some(value) => judge(value, read),
            None => Judged {
                wide: matches!(name.as_str(), "a" | "b" | "f"),
                ..Judged::default()
            },
        },
        Expr::Int(value) => Judged {
            wide: *value >= HALF,
            ..Judged::default()
        },
        Expr::Unary(op, of) => match (op, &**of) {
            // Read as one number, which has a sign.
            (UnOp::Neg, Expr::Int(value)) => Judged {
                wide: *value > HALF,
                ..Judged::default()
            },
            _ => judge(of, read),
        },
        Expr::Binary(_, a, b) => with(&[judge(a, read), judge(b, read)]),
        Expr::Ternary(cond, then, other) => {
            let holds = eval(cond, read) == Ok(Value::Bool(true));
            let side = judge(if holds { then } else { other }, read);
            let (then, other) = (may_be_wide(then, read), may_be_wide(other, read));
            let cond = Judged {
                wide: then || other,
                ..judge(cond, read)
            };
            with(&[cond, side])
        }
        Expr::Cast(of, ty) => Judged {
            wide: ty == "u8",
            ..judge(of, read)
        },
        other => panic!("{other:?}"),
    };
    if let Some(value) = value {
        judged.wraps |= !judged.wide && !(-HALF..HALF).contains(&value);
        judged.past |= !(-HALF..2 * HALF).contains(&value);
    }
    judged
}

/// Whether a number of eight bytes without a sign has a part in an
/// expression, whatever it is worth.
fn may_be_wide(expr: &Expr, read: &Reading) -> bool {
    let wide = |expr: &Expr| may_be_wide(expr, read);
    match expr {
        Expr::Name(name) => match read.instance(name) {
            Some(value) => wide(value),
            None => matches!(name.as_str(), "a" | "b" | "f"),
        },
        Expr::Int(value) => *value >= HALF,
        Expr::Unary(UnOp::Neg, of) if matches!(**of, Expr::Int(_)) => {
            matches!(**of, Expr::Int(value) if value > HALF)
        }
        Expr::Unary(_, of) => wide(of),
        Expr::Binary(_, a, b) | Expr::Ternary(_, a, b) => wide(a) || wide(b),
        Expr::Cast(_, ty) => ty == "u8",
        other => panic!("{other:?}"),
    }
}

/// Compares conditions drawn at random with what the evaluator says of
/// them, each on many numbers.
fn compared(asked: Asked, instances: usize, seed: u64, cases: usize) {
    let mut drawn = Drawn {
        state: seed,
        names: Vec::new(),
    };
    let (mut right, mut none, mut past, mut wrapped) = (0, 0, 0, 0);
    let mut refusals = 0;
    for case in 0..cases {
        drawn.names.clear();
        let mut written = Vec::new();
        for at in 0..instances {
            let depth = 1 + drawn.below(2);
            written.push(drawn.number(depth));
            drawn.names.push(format!("i{at}"));
        }
        let cond = drawn.condition(1 + case % 3);
        let source = saying(asked, &written, &cond);
        let plan = match lower(&library(&source)) {
            Ok(plan) => plan,
            Err(refused) => {
                // A constant that 64 bits hold neither way, in a sum, or
                // too much of it to keep.
                let known = [
                    "type/more than 32 values kept",
                    "expr/integer wider than 64 bits",
                    // A check in what is kept before anything asks for it.
                    "expr/number with a sign or without, that depends on where the stream is",
                    "expr/cast in an instance that depends on where the stream is",
                ];
                let known = &known[..if asked == Asked::Moving { 4 } else { 2 }];
                let known = |one: &Unsupported| known.contains(&one.construct.as_str());
                assert!(refused.iter().all(known), "{refused:?}\n{source}");
                refusals += 1;
                continue;
            }
        };
        for _ in 0..24 {
            let read = Reading {
                fields: drawn.read(),
                instances: &written,
            };
            let judged = judge(&cond, &read);
            if judged.wraps {
                wrapped += 1;
                continue;
            }
            let found = said(&plan, &read.fields);
            let what = || format!("{source}{cond}\n{:?}", read.fields);
            match eval(&cond, &read) {
                Ok(Value::Bool(wanted)) => match found {
                    None if judged.past => past += 1,
                    // What is kept is worked out whether it is used or not.
                    None if asked == Asked::Moving && !read.all_there() => none += 1,
                    found => {
                        assert_eq!(found, Some(wanted), "{}", what());
                        right += 1;
                    }
                },
                // The evaluator is past what 128 bits hold: a plan may
                // still need no more than the low ones.
                Err(EvalError::Overflow) => {}
                Err(_) => {
                    assert_eq!(found, None, "{}", what());
                    none += 1;
                }
                other => panic!("{other:?}"),
            }
        }
    }
    eprintln!(
        "{asked:?}: {right} right, {none} without an answer, {past} past, \
         {wrapped} wrapped, {refusals} refused"
    );
    // What is kept from where the stream is may hold no check.
    let (least, most) = match asked {
        Asked::Moving => (9, 2),
        _ => (11, 5),
    };
    assert!(right > least * cases, "{right} of {cases}");
    assert!(past * 5 < right, "{past} of {right}");
    assert!(refusals * most < cases, "{refusals} of {cases}");
}

#[test]
fn an_expression_is_worth_what_the_evaluator_says_or_there_is_no_match() {
    compared(Asked::Here, 0, 0x5af3_107a_4000_1337, 3000);
}

#[test]
fn so_is_one_of_computed_instances() {
    compared(Asked::Here, 2, 0x1b87_3593_cc9e_2d51, 1500);
}

#[test]
fn so_is_one_of_instances_that_depend_on_where_the_stream_is() {
    compared(Asked::Moving, 2, 0x3c6e_f372_fe94_f82b, 1500);
}

#[test]
fn so_is_one_of_what_a_structure_gives_back() {
    compared(Asked::Inside, 2, 0x7f4a_7c15_9e37_79b9, 1500);
}

#[test]
fn so_is_one_of_what_is_above() {
    compared(Asked::Above, 2, 0x2127_599b_f432_5c37, 1500);
}

#[test]
fn so_is_one_of_what_a_structure_is_handed() {
    compared(Asked::Handed, 2, 0x64b5_720b_4b82_4f21, 1500);
}

/// What a description takes of its input, and its data: nothing when it
/// does not match.
fn read(source: &str, input: &[u8]) -> Option<(usize, String)> {
    let lowered = lowered(source);
    let parsed = plan::run(&lowered.plan, input).unwrap()?;
    let data = json(&lowered, &parsed, input).unwrap();
    Some((parsed.end, data))
}

/// Whether a condition holds after these fields: nothing when there is no
/// match. `rest` is what follows the sequence.
fn asked(fields: &str, rest: &str, cond: &str, input: &[u8]) -> Option<bool> {
    let source = format!(
        "meta:\n  id: t\n  endian: le\nseq:\n{fields}  - id: said\n    \
         size: '({cond}) ? 1 : 2'\n{rest}"
    );
    let input = [input, &[0; 2]].concat();
    let (end, _) = read(&source, &input)?;
    Some(end + 1 == input.len())
}

/// The same of one field `a` of this type, on these eight bytes.
fn of_one(ty: &str, cond: &str, value: u64) -> Option<bool> {
    let field = format!("  - id: a\n    type: {ty}\n");
    asked(&field, "", cond, &value.to_le_bytes())
}

/// What a refused description is refused for.
fn refused(source: &str) -> Vec<String> {
    let refused = lower(&library(source)).expect_err(source);
    let mut refused: Vec<String> = refused.into_iter().map(|one| one.construct).collect();
    refused.dedup();
    refused
}

const TOP: u64 = 1 << 63;

#[test]
fn a_number_of_eight_bytes_is_compared_divided_and_written_as_what_it_is() {
    for cond in [
        "a > 5",
        "5 < a",
        "a >= 18446744073709551615",
        "a == 18446744073709551615",
        "a == 0xffff_ffff_ffff_ffff",
        "a != -1",
        "a > 9223372036854775807",
        "a > 9223372036854775808",
        "a / 2 == 9223372036854775807",
        "a / 10 == 1844674407370955161",
        "a % 10 == 5",
        "a % 16 == 15",
        "a >> 1 == 9223372036854775807",
        "a >> 63 == 1",
        "a / 18446744073709551615 == 1",
        "a % 18446744073709551615 == 0",
        "a.to_s == '18446744073709551615'",
        "a.to_s != '-1'",
        "a.to_i > 5",
        "a * 1.0 > 1.8e19",
        "a.as<s8> == -1",
        "a.as<s8> < 0",
        "a.as<s8>.as<u8> == a",
        "-a < 0",
        "-a == -18446744073709551615",
        "~a == -18446744073709551616",
        "0 - a < 0 - 5",
        "a + 1 > a",
        "a + a > a",
        "(a + 1) / 2 == 9223372036854775808 or a + 1 > 5",
        "(a > 5 ? a : 0) > 5",
        "(false ? -1 : a) > 5",
        "a - 1 > 5",
        "a == '18446744073709551615'.to_i",
        "a == 'ffffffffffffffff'.to_i(16)",
        "'18446744073709551615'.to_i > 5",
        "not (a < 5)",
        "a > 5 and a / 2 > 5",
    ] {
        let cond = cond.replace('\'', "\"");
        assert_eq!(of_one("u8", &cond, u64::MAX), Some(true), "{cond}");
        assert_eq!(of_one("b64le", &cond, u64::MAX), Some(true), "{cond}");
    }
    // The same 64 bits, read with a sign.
    for cond in [
        "a < 5",
        "a == -1",
        "a / 2 == -1",
        "a % 10 == 9",
        "a >> 1 == -1",
        "a.to_s == '-1'",
        "a != 18446744073709551615",
        "a < 18446744073709551615",
        "a.as<u8> == 18446744073709551615",
        "a.as<u8> > 5",
        "a.as<u8> / 2 == 9223372036854775807",
        "a * 1.0 == -1.0",
        "a - 1 < 0",
    ] {
        let cond = cond.replace('\'', "\"");
        assert_eq!(of_one("s8", &cond, u64::MAX), Some(true), "{cond}");
    }
}

#[test]
fn an_answer_that_64_bits_do_not_hold_is_no_match_where_it_is_looked_at() {
    // A sum past 2^64 is compared as what it is, and no match where it is
    // divided, or made a float.
    assert_eq!(
        of_one("u8", "a + 1 == 18446744073709551616", u64::MAX),
        Some(true)
    );
    assert_eq!(of_one("u8", "a + 1 == 0", u64::MAX), Some(false));
    assert_eq!(of_one("u8", "(a + 1) / 3 == 0", u64::MAX), None);
    assert_eq!(of_one("u8", "(a + 1) % 3 == 0", u64::MAX), None);
    assert_eq!(of_one("u8", "(a + 1) * 1.0 == 0.0", u64::MAX), None);
    assert_eq!(of_one("u8", "(a + 1) / 3 > 5", 17), Some(true));
    assert_eq!(of_one("u8", "(a + 1) % 7 == 4", 17), Some(true));
    assert_eq!(of_one("u8", "(a + 1) * 1.0 == 18.0", 17), Some(true));
    assert_eq!(of_one("u8", "(a - 20) * 1.0 == -3.0", 17), Some(true));
    assert_eq!(
        of_one("u8", "(a - 20) * 1.0 > 9.0e18", TOP + 30),
        Some(true)
    );
    // A product that 128 bits do not hold either: no match, and not the
    // number that is left of it, which would be below zero.
    assert_eq!(of_one("u8", "a * a > 5", TOP), Some(true));
    assert_eq!(of_one("u8", "a * a > 5", u64::MAX), None);
    assert_eq!(of_one("u8", "a * a < 5", u64::MAX), None);
    assert_eq!(of_one("u8", "a * a & 0xff == 1", u64::MAX), Some(true));
    assert_eq!(of_one("u8", "a * -a < 5", TOP), Some(true));
    assert_eq!(of_one("u8", "a * -a < 5", u64::MAX), None);
    // A narrower type does not hold it, as for any other number.
    assert_eq!(of_one("u8", "a.as<u4> == 0", TOP), None);
    assert_eq!(of_one("u8", "a.as<s1> == -1", u64::MAX), None);
    assert_eq!(of_one("u8", "a.as<s1> == 127", 127), Some(true));
    assert_eq!(of_one("u8", "a.as<s1> == 127", 128), None);
    // Only where Kaitai looks for it.
    let lazy = "a < 100 ? a.as<s1> == 5 : a > 100";
    assert_eq!(of_one("u8", lazy, TOP), Some(true));
    assert_eq!(of_one("u8", lazy, 5), Some(true));
    let lazy = "a == 0 or 100 / a == 0";
    assert_eq!(of_one("u8", lazy, 0), Some(true));
    assert_eq!(of_one("u8", lazy, TOP), Some(true));
    assert_eq!(of_one("u8", "100 / a == 0", 0), None);
    // And there even when the sign of the other number is enough to tell.
    for cond in [
        "-2 < 100 / a",
        "-2 != 100 % a",
        "100 / a >= -1",
        "a / a > -5",
    ] {
        assert_eq!(of_one("u8", cond, 0), None, "{cond}");
        assert_eq!(of_one("u8", cond, 7), Some(true), "{cond}");
    }
}

#[test]
fn a_number_is_no_longer_than_what_is_left_nor_a_place_before_the_start() {
    // A size, a count and a place of 2^63 and more are past the end.
    let input = |value: u64| [&value.to_le_bytes()[..], b"abcdefgh"].concat();
    let sized = "meta:\n  id: t\n  endian: le\nseq:\n  - id: a\n    type: u8\n  - id: x\n";
    for (more, two) in [
        ("    size: a\n", Some(10)),
        ("    size: a - 1 + 1\n", Some(10)),
        (
            "    type: u1\n    repeat: expr\n    repeat-expr: a\n",
            Some(10),
        ),
        (
            "    type: skipped(a)\ntypes:\n  skipped:\n    params:\n      - id: n\n        \
          type: u8\n    seq:\n      - id: y\n        size: n\n",
            Some(10),
        ),
    ] {
        let source = format!("{sized}{more}");
        let end = |value| read(&source, &input(value)).map(|(end, _)| end);
        assert_eq!(end(2), two, "{source}");
        for value in [9, TOP - 1, TOP, TOP + 2, u64::MAX - 1, u64::MAX] {
            assert_eq!(end(value), None, "{value}\n{source}");
        }
    }
    let placed = "meta:\n  id: t\n  endian: le\nseq:\n  - id: a\n    type: u8\n\
                  instances:\n  x:\n    pos: a\n    type: u1\n";
    let data = |value| read(placed, &input(value)).unwrap().1;
    assert_eq!(data(9), r#"{"a":9,"x":98}"#);
    for value in [16, TOP - 1, TOP, TOP + 9, u64::MAX] {
        assert_eq!(data(value), format!(r#"{{"a":{value}}}"#), "{value}");
    }
}

#[test]
fn what_a_field_must_be_is_compared_as_what_it_reads() {
    let valid = |ty: &str, valid: &str, value: u64| {
        let source = format!(
            "meta:\n  id: t\n  endian: le\nseq:\n  - id: a\n    type: {ty}\n    valid:{valid}\n"
        );
        read(&source, &value.to_le_bytes()).is_some()
    };
    for ty in ["u8", "b64le"] {
        // Said as it is written, and no other number of the same 64 bits.
        assert!(valid(ty, " 18446744073709551615", u64::MAX));
        assert!(valid(ty, " 9223372036854775808", TOP));
        assert!(!valid(ty, " -1", u64::MAX));
        assert!(valid(ty, "\n      min: 5", u64::MAX));
        assert!(valid(ty, "\n      min: 5", 5));
        assert!(!valid(ty, "\n      min: 5", 4));
        assert!(valid(ty, "\n      min: -5", u64::MAX));
        assert!(valid(ty, "\n      min: -5", 0));
        assert!(!valid(ty, "\n      max: 5", u64::MAX));
        assert!(valid(ty, "\n      max: 5", 5));
        assert!(!valid(ty, "\n      max: -5", 0));
        assert!(!valid(ty, "\n      max: 9223372036854775808", TOP + 1));
        assert!(valid(ty, "\n      max: 9223372036854775808", TOP));
        assert!(valid(ty, "\n      min: 9223372036854775808", TOP));
        assert!(!valid(ty, "\n      min: 9223372036854775808", TOP - 1));
        let any = "\n      any-of: [3, 9223372036854775808, -1]";
        assert!(valid(ty, any, 3));
        assert!(valid(ty, any, TOP));
        assert!(!valid(ty, any, u64::MAX));
        assert!(valid(ty, "\n      expr: _ > 5", u64::MAX));
        assert!(!valid(ty, "\n      expr: _ < 5", u64::MAX));
    }
    // With a sign, what is 2^63 and more is above everything.
    assert!(!valid("s8", " 18446744073709551615", u64::MAX));
    assert!(valid("s8", " -1", u64::MAX));
    assert!(valid("s8", "\n      max: 9223372036854775808", u64::MAX));
    assert!(valid("s8", "\n      max: 9223372036854775808", TOP - 1));
    assert!(!valid("s8", "\n      min: 9223372036854775808", TOP - 1));
    assert!(!valid("s8", "\n      min: 9223372036854775808", TOP));
    assert!(!valid(
        "s8",
        "\n      any-of: [18446744073709551615]",
        u64::MAX
    ));
    // By a number that is read.
    let two = |ty: &str, other: &str, valid: &str, a: u64, b: u64| {
        let source = format!(
            "meta:\n  id: t\n  endian: le\nseq:\n  - id: a\n    type: {ty}\n  - id: b\n    \
             type: {other}\n    valid:\n      {valid}: a\n"
        );
        read(&source, &[a.to_le_bytes(), b.to_le_bytes()].concat()).is_some()
    };
    assert!(two("u8", "u8", "max", TOP, 5) && !two("u8", "u8", "min", TOP, 5));
    assert!(two("u8", "u8", "min", 5, TOP) && !two("u8", "u8", "max", 5, TOP));
    assert!(two("u8", "s8", "max", TOP, TOP) && !two("u8", "s8", "min", TOP, TOP));
    assert!(two("s8", "u8", "min", TOP, TOP) && !two("s8", "u8", "eq", TOP, TOP));
    assert!(two("s8", "u8", "eq", 7, 7) && !two("s8", "s8", "max", TOP, 7));
}

#[test]
fn a_number_with_a_name_is_one_that_the_field_reads() {
    let source = |ty: &str| {
        format!(
            "meta:\n  id: t\n  endian: le\nseq:\n  - id: a\n    type: {ty}\n    enum: e\n    \
             valid:\n      in-enum: true\nenums:\n  e:\n    -1: minus\n    5: five\n    \
             9223372036854775808: top\n    18446744073709551615: all\n"
        )
    };
    let data = |ty: &str, value: u64| {
        let read = read(&source(ty), &value.to_le_bytes())?;
        Some(read.1)
    };
    let said =
        |name: &str, value: &str| Some(format!(r#"{{"a":{{"name":"{name}","value":{value}}}}}"#));
    for ty in ["u8", "b64le"] {
        assert_eq!(data(ty, u64::MAX), said("all", "18446744073709551615"));
        assert_eq!(data(ty, TOP), said("top", "9223372036854775808"));
        assert_eq!(data(ty, 5), said("five", "5"));
        assert_eq!(data(ty, TOP + 1), None);
    }
    assert_eq!(data("s8", u64::MAX), said("minus", "-1"));
    assert_eq!(data("s8", 5), said("five", "5"));
    assert_eq!(data("s8", TOP), None);
    // Both in one description, each with the names of what it reads.
    let both = "meta:\n  id: t\n  endian: le\nseq:\n  - id: a\n    type: u8\n    enum: e\n  \
                - id: b\n    type: s8\n    enum: e\nenums:\n  e:\n    -1: minus\n    \
                18446744073709551615: all\n";
    assert_eq!(
        read(both, &[0xff; 16]).unwrap().1,
        r#"{"a":{"name":"all","value":18446744073709551615},"b":{"name":"minus","value":-1}}"#
    );
    // Compared with a name, as with its number.
    let named = |ty: &str, name: &str| {
        let fields = format!("  - id: a\n    type: {ty}\n    enum: e\n");
        let rest = "enums:\n  e:\n    -1: minus\n    18446744073709551615: all\n";
        asked(&fields, rest, &format!("a == e::{name}"), &[0xff; 8])
    };
    assert_eq!(named("u8", "all"), Some(true));
    assert_eq!(named("u8", "minus"), Some(false));
    assert_eq!(named("s8", "all"), Some(false));
    assert_eq!(named("s8", "minus"), Some(true));
}

#[test]
fn a_choice_is_made_between_the_numbers_that_are_written() {
    let source = |on: &str, field: &str| {
        format!(
            "meta:\n  id: t\n  endian: le\nseq:\n  - id: a\n    type: {field}\n  - id: x\n    \
             type:\n      switch-on: '{on}'\n      cases:\n        -1: s1\n        5: u2\n        \
             9223372036854775808: u4\n        18446744073709551615: u8\n        _: b8\n"
        )
    };
    let taken = |on: &str, field: &str, value: u64| {
        let input = [&value.to_le_bytes()[..], &[0xff; 8]].concat();
        let (end, data) = read(&source(on, field), &input).unwrap();
        (end - 8, data.ends_with("\"x\":-1}"))
    };
    for on in ["a", "a + 0", "a - 1 + 1", "(true ? a : a - 1)"] {
        assert_eq!(taken(on, "u8", 5), (2, false), "{on}");
        assert_eq!(taken(on, "u8", TOP), (4, false), "{on}");
        assert_eq!(taken(on, "u8", u64::MAX), (8, false), "{on}");
        assert_eq!(taken(on, "u8", 6), (1, false), "{on}");
        assert_eq!(taken(on, "u8", 0), (1, false), "{on}");
        // With a sign, the same 64 bits are -1, and those of 2^63 are
        // none of these.
        assert_eq!(taken(on, "s8", u64::MAX), (1, true), "{on}");
        assert_eq!(taken(on, "s8", TOP), (1, false), "{on}");
        assert_eq!(taken(on, "s8", 5), (2, false), "{on}");
    }
}

#[test]
fn the_first_of_two_cases_that_are_the_same_is_the_one() {
    let source = "meta:\n  id: t\n  endian: le\nseq:\n  - id: a\n    type: u8\n  - id: x\n    \
                  type:\n      switch-on: a\n      cases:\n        -1: u4\n        \
                  e::all: u1\n        18446744073709551615: u2\nenums:\n  e:\n    \
                  18446744073709551615: all\n";
    assert_eq!(read(source, &[0xff; 16]).unwrap().0, 8 + 1);
}

#[test]
fn what_an_element_is_handed_is_the_same_when_it_is_read_again() {
    // The element at a place that is read is read again by the first type,
    // which has neither the enum nor the fields of the holder: `k` says
    // here whether `a` has a sign, and `z` there is another choice.
    let source = |given: &str| {
        format!(
            "meta:\n  id: t\n  endian: le\nseq:\n  - id: k\n    type: u1\n  - id: z\n    \
             type:\n      switch-on: k\n      cases:\n        1: s8\n        2: u8\n  \
             - id: x\n    type: holder(k)\n  - id: n\n    type: u1\n  - id: said\n    \
             size: 'x.parts[n].past ? 1 : 2'\ntypes:\n  holder:\n    params:\n      - id: k\n        \
             type: u1\n    seq:\n      - id: a\n        type:\n          switch-on: k\n          \
             cases:\n            1: u8\n            2: s8\n      - id: parts\n        \
             type: 'part({given})'\n        repeat: expr\n        repeat-expr: 2\n    \
             instances:\n      less:\n        value: a - 9\n    enums:\n      e:\n        \
             18446744073709551615: all\n  part:\n    params:\n      - id: p\n        \
             type: u8\n    seq:\n      - id: v\n        type: u1\n    instances:\n      \
             past:\n        value: p > v\n"
        )
    };
    let of = |given: &str, kind: u8, value: u64| {
        let all = [
            &[kind][..],
            &[0xff; 8],
            &value.to_le_bytes(),
            &[7, 9, 1, 0, 0],
        ]
        .concat();
        read(&source(given), &all).map(|(end, _)| end == 1 + 8 + 8 + 3 + 1)
    };
    for (given, without, with) in [
        ("e::all", Some(true), Some(true)),
        ("e::all > 9 ? 50 : 0", Some(true), Some(true)),
        ("a > 9 ? 50 : 0", Some(true), Some(false)),
        ("a", Some(true), None),
        ("a / 2 > 9 ? 50 : 0", Some(true), Some(false)),
        ("a - 9", Some(true), None),
        ("less > 0 ? 50 : 0", Some(true), Some(false)),
        ("less", Some(true), None),
        ("less + 1", Some(true), None),
    ] {
        assert_eq!(of(given, 1, u64::MAX), without, "{given}");
        assert_eq!(of(given, 2, u64::MAX), with, "{given}");
        // The same number either way: 2^62.
        assert_eq!(of(given, 1, 1 << 62), Some(true), "{given}");
        assert_eq!(of(given, 2, 1 << 62), Some(true), "{given}");
    }
}

#[test]
fn a_type_chosen_by_a_value_may_have_a_sign_or_none() {
    // Which was read is known where the number is compared.
    let choice = "  - id: k\n    type: u1\n  - id: a\n    type:\n      switch-on: k\n      \
                  cases:\n        1: u8\n        2: s8\n        3: u1\n";
    let of = |kind: u8, cond: &str| {
        let len = if kind == 3 { 1 } else { 8 };
        let input = [&[kind][..], &[0xff; 8][..len]].concat();
        let rest = "instances:\n  half:\n    value: a / 2\n  more:\n    value: a\n";
        asked(choice, rest, cond, &input)
    };
    for a in ["a", "more"] {
        let with = |cond: &str| cond.replace('a', a);
        assert_eq!(of(1, &with("a > 5")), Some(true), "{a}");
        assert_eq!(of(2, &with("a > 5")), Some(false), "{a}");
        assert_eq!(of(3, &with("a > 5")), Some(true), "{a}");
        assert_eq!(of(1, &with("a == -1")), Some(false), "{a}");
        assert_eq!(of(2, &with("a == -1")), Some(true), "{a}");
        assert_eq!(of(1, &with("a == 18446744073709551615")), Some(true), "{a}");
        assert_eq!(
            of(2, &with("a == 18446744073709551615")),
            Some(false),
            "{a}"
        );
        assert_eq!(of(3, &with("a == 255")), Some(true), "{a}");
    }
    assert_eq!(of(1, "half == 9223372036854775807"), Some(true));
    assert_eq!(of(2, "half == -1"), Some(true));
    assert_eq!(of(3, "half == 127"), Some(true));
    assert_eq!(of(1, "a.to_s == \"18446744073709551615\""), Some(true));
    assert_eq!(of(2, "a.to_s == \"-1\""), Some(true));
    // A choice that no case is of reads nothing, which is 0.
    let nothing = asked(choice, "", "a == 0", &[9]);
    assert_eq!(nothing, Some(true));
    // What such a field must be.
    let valid = |kind: u8, valid: &str| {
        let source = format!("meta:\n  id: t\n  endian: le\nseq:\n{choice}    valid:{valid}\n");
        read(&source, &[&[kind][..], &[0xff; 8]].concat()).is_some()
    };
    assert!(valid(1, " 18446744073709551615") && !valid(2, " 18446744073709551615"));
    assert!(!valid(1, " -1") && valid(2, " -1"));
    assert!(valid(1, "\n      min: 5") && !valid(2, "\n      min: 5"));
    assert!(valid(2, "\n      max: 5") && !valid(1, "\n      max: 5"));
    // By the numbers that have a name.
    let named = |kind: u8, value: u64| {
        let source = format!(
            "meta:\n  id: t\n  endian: le\nseq:\n{choice}    valid:\n      \
             in-enum: true\nenums:\n  e:\n    -1: minus\n    5: five\n    \
             9223372036854775808: top\n"
        );
        // No description gives an enum to a choice, and a structure can.
        let mut library = library(&source);
        library.roots[0].seq[1].enum_name = Some(vec!["e".into()]);
        let lowered = lower(&library).unwrap();
        let input = [&[kind][..], &value.to_le_bytes()].concat();
        plan::run(&lowered.plan, &input).unwrap().is_some()
    };
    assert!(named(1, 5) && named(2, 5) && named(3, 5));
    assert!(!named(1, u64::MAX) && named(2, u64::MAX));
    assert!(named(1, TOP) && !named(2, TOP));
    assert!(!named(1, 6) && !named(2, 6));
    // Which kind each element of an array was is kept where it matters.
    let array = "meta:\n  id: t\n  endian: le\nseq:\n  - id: k\n    type: u1\n  - id: a\n    \
                 type:\n      switch-on: k\n      cases:\n        1: u8\n        2: s8\n    \
                 repeat: expr\n    repeat-expr: 2\n  - id: x\n    size: 'a.max > 5 ? 1 : 2'\n";
    for asked in ["a.max", "a[1]", "a.last"] {
        let source = array.replace("a.max", asked);
        for (kind, size) in [(1, 1), (2, 2)] {
            let input = [&[kind][..], &[0xff; 16], &[0; 2]].concat();
            let taken = read(&source, &input).unwrap().0;
            assert_eq!(taken, 17 + size, "{asked} of {kind}");
        }
    }
    // Its number is known all the same where that does not matter.
    let source = array.replace("a.max > 5 ? 1 : 2", "a[1] & 3");
    let input = [&[1][..], &[7; 16], &[0; 3]].concat();
    assert_eq!(read(&source, &input).unwrap().0, 17 + 3);
}

#[test]
fn an_element_an_extreme_and_a_last_one_are_numbers_without_a_sign() {
    let fields = "  - id: a\n    type: u8\n    repeat: expr\n    repeat-expr: 3\n  - id: n\n    \
                  type: u1\n";
    let of = |cond: &str, all: [u64; 3], n: u8| {
        let all: Vec<u8> = all.iter().flat_map(|one| one.to_le_bytes()).collect();
        asked(fields, "", cond, &[&all[..], &[n]].concat())
    };
    let all = [5, u64::MAX, TOP];
    for cond in [
        "a.min == 5",
        "a.max == 18446744073709551615",
        "a.max > a.min",
        "a.last > 5",
        "a.last == 9223372036854775808",
        "a.first < a.last",
        "a[1] > a[2]",
        "a[1] / 2 == 9223372036854775807",
        "a[n] > 5",
        "a[n] == 18446744073709551615",
        "a[n] - a[0] > 5",
        "a[0] - a[n] < 0",
    ] {
        assert_eq!(of(cond, all, 1), Some(true), "{cond}");
    }
    assert_eq!(of("a[n] > 5", all, 3), None);
    // Of numbers written one by one, with a sign or not.
    for cond in [
        "[5, 18446744073709551615].max == 18446744073709551615",
        "[5, 18446744073709551615].min == 5",
        "[a[0], a[1], -3].max > 5",
        "[a[0], a[1], -3].min == -3",
        "[a[1], a[2]].max == a[1]",
        "[a[1], a[2]].min == a[2]",
        "[a[0] - a[1], a[0]].min < 0",
        "[a[0] - a[1], a[0]].max == 5",
        "[a[0], a[1]][n] > 5",
        "[a[1], a[0]][n] == 5",
        "[a[0], a[0] - a[1]][n] < 0",
    ] {
        assert_eq!(of(cond, all, 1), Some(true), "{cond}");
    }
}

#[test]
fn a_repetition_ends_at_a_number_without_a_sign() {
    let until = |until: &str, all: &[u64]| {
        let source = format!(
            "meta:\n  id: t\n  endian: le\nseq:\n  - id: a\n    type: u8\n    repeat: until\n    \
             repeat-until: {until}\n"
        );
        let input: Vec<u8> = all.iter().flat_map(|one| one.to_le_bytes()).collect();
        read(&source, &input).map(|(end, _)| end / 8)
    };
    let all = [5, 9, TOP + 3, 2, u64::MAX];
    assert_eq!(until("_ > 100", &all), Some(3));
    assert_eq!(until("_ < 5", &all), Some(4));
    assert_eq!(until("_ == 0xffff_ffff_ffff_ffff", &all), Some(5));
    assert_eq!(until("_ == -1", &all), None);
    assert_eq!(until("_ / 2 > 100", &all), Some(3));
    assert_eq!(until("_ > 100 and _index > 2", &all), Some(5));
}

#[test]
fn a_parameter_holds_what_its_type_holds() {
    // The number read, handed to a parameter of this type.
    let of = |field: &str, param: &str, cond: &str, value: u64| {
        let fields = format!("  - id: a\n    type: {field}\n  - id: x\n    type: part(a)\n");
        let param = match param {
            "" => String::new(),
            param => format!("        type: {param}\n"),
        };
        let rest = format!(
            "types:\n  part:\n    params:\n      - id: p\n{param}    seq:\n      - id: y\n        \
             size: '({cond}) ? 1 : 2'\n"
        );
        let source = format!("meta:\n  id: t\n  endian: le\nseq:\n{fields}{rest}");
        let input = [&value.to_le_bytes()[..], &[0; 2]].concat();
        read(&source, &input).map(|(end, _)| end == 9)
    };
    for param in ["u8", "b64"] {
        assert_eq!(of("u8", param, "p > 5", u64::MAX), Some(true));
        assert_eq!(of("u8", param, "p / 2 > 5", u64::MAX), Some(true));
        assert_eq!(of("s8", param, "p == 5", 5), Some(true));
        // A negative number is none of its numbers.
        assert_eq!(of("s8", param, "p > 5", u64::MAX), None);
    }
    // A number with a sign, or of a type that is not said, does not hold
    // 2^63 and more.
    for param in ["s8", ""] {
        assert_eq!(of("u8", param, "p > 5", 6), Some(true));
        assert_eq!(of("s8", param, "p < 5", u64::MAX), Some(true));
        assert_eq!(of("u8", param, "p > 5", TOP), None);
        assert_eq!(of("u8", param, "p > 5", TOP - 1), Some(true));
    }
    // Written as a constant.
    let constant = |param: &str, arg: &str| {
        let source = format!(
            "meta:\n  id: t\nseq:\n  - id: x\n    type: part({arg})\ntypes:\n  part:\n    \
             params:\n      - id: p\n        type: {param}\n    seq:\n      - id: y\n        \
             size: 'p > 5 ? 1 : 2'\n"
        );
        read(&source, &[0; 2]).map(|(end, _)| end)
    };
    assert_eq!(constant("u8", "18446744073709551615"), Some(1));
    assert_eq!(constant("u8", "-1"), None);
    assert_eq!(constant("s8", "-1"), Some(2));
    assert_eq!(constant("s8", "18446744073709551615"), None);
}

#[test]
fn a_structure_gives_back_a_number_without_a_sign() {
    let rest = "types:\n  part:\n    seq:\n      - id: v\n        type: u8\n      - id: w\n        \
                type: s8\n    instances:\n      half:\n        value: v / 2\n      less:\n        \
                value: w - v\n      far:\n        value: v - w\n      when:\n        \
                value: v % 10\n        if: v > 5\n";
    let of = |cond: &str, v: u64, w: i64| {
        let input = [v.to_le_bytes(), w.to_le_bytes()].concat();
        asked("  - id: x\n    type: part\n", rest, cond, &input)
    };
    for cond in [
        "x.v > 5",
        "x.v / 2 == x.half",
        "x.half == 9223372036854775807",
        "x.less < 0",
        "x.less == -18446744073709551617",
        "x.far > 0",
        "x.far > x.v",
        "x.far == 18446744073709551617",
        "x.when == 5",
        "x.w < x.v",
        "x.v != x.w + 1",
    ] {
        assert_eq!(of(cond, u64::MAX, -2), Some(true), "{cond}");
    }
    // A number that 64 bits do not hold is not divided.
    assert_eq!(of("x.far / 3 > 0", u64::MAX, -2), None);
    assert_eq!(of("x.far / 3 == 3", 7, -2), Some(true));
    // In an array of structures, and as many as one says.
    let many = "  - id: xs\n    type: part\n    repeat: expr\n    repeat-expr: 2\n  - id: n\n    \
                type: u1\n";
    let of = |cond: &str, all: [u64; 4], n: u8| {
        let all: Vec<u8> = all.iter().flat_map(|one| one.to_le_bytes()).collect();
        asked(many, rest, cond, &[&all[..], &[n]].concat())
    };
    let all = [5, 1, u64::MAX, TOP];
    for cond in [
        "xs[1].v > 5",
        "xs[n].v > 5",
        "xs[n].less < 0",
        "xs[n].far > 5",
        "xs[n].far == 27670116110564327423",
        "xs.last.far > xs.first.far",
        "xs.last.v > xs.first.v",
        "xs[0].less == -4",
        "xs[n].half > 5",
    ] {
        assert_eq!(of(cond, all, 1), Some(true), "{cond}");
    }
}

#[test]
fn what_is_above_may_have_a_sign_in_one_structure_and_none_in_another() {
    // `n` is another number in each structure that holds a part.
    let source = |cond: &str| {
        format!(
            "meta:\n  id: t\n  endian: le\nseq:\n  - id: k\n    type: u1\n  - id: x\n    \
             type:\n      switch-on: k\n      cases:\n        1: one\n        2: two\ntypes:\n  \
             one:\n    seq:\n      - id: n\n        type: u8\n      - id: y\n        \
             type: part\n  two:\n    seq:\n      - id: n\n        type: s8\n      - id: y\n        \
             type: part\n  part:\n    seq:\n      - id: said\n        \
             size: '({cond}) ? 1 : 2'\n"
        )
    };
    let of = |cond: &str, kind: u8, n: u64| {
        let input = [&[kind][..], &n.to_le_bytes(), &[0; 2]].concat();
        read(&source(cond), &input).map(|(end, _)| end == 10)
    };
    for (cond, without, with) in [
        ("_parent.n > 5", true, false),
        ("_parent.n == -1", false, true),
        ("_parent.n == 18446744073709551615", true, false),
        ("_parent.n / 2 > 5", true, false),
        ("_parent.n % 10 == 5", true, false),
        ("_parent.n - 1 < 0", false, true),
    ] {
        assert_eq!(of(cond, 1, u64::MAX), Some(without), "{cond}");
        assert_eq!(of(cond, 2, u64::MAX), Some(with), "{cond}");
        // Where they are the same number, so is the answer.
        assert_eq!(of(cond, 1, 25), of(cond, 2, 25), "{cond}");
    }
}

/// Where a file ends that is `a`, `b` and what an instance of them says the
/// size of, the instance being kept from where the stream is after both.
fn from_where_it_is(value: &str, size: &str, a: u64, b: u8) -> Option<usize> {
    let source = format!(
        "meta:\n  id: t\n  endian: le\nseq:\n  - id: a\n    type: u8\n  - id: b\n    \
         type: u1\n  - id: said\n    size: '{size}'\ninstances:\n  n:\n    value: '{value}'\n"
    );
    let input = [&a.to_le_bytes()[..], &[b], &[0; 8]].concat();
    read(&source, &input).map(|(end, _)| end - 9)
}

#[test]
fn an_instance_that_depends_on_where_the_stream_is_divides_a_number_without_a_sign() {
    // The stream is at 9 when the size is asked for.
    let high = u64::MAX - 5;
    let cases = [
        ("(a - _io.pos) / 4", high, (high - 9) / 4),
        ("(a - _io.pos) / b", high, (high - 9) / 3),
        ("(a - _io.pos) % 7", high, (high - 9) % 7),
        ("(a - _io.pos) >> 3", high, (high - 9) >> 3),
        ("a / (_io.pos - 6)", high, high / 3),
        ("a / _io.pos", 100, 11),
        (
            "(a > 9 ? (a - _io.pos) / 4 : b) + _io.pos",
            high,
            (high - 9) / 4 + 9,
        ),
        ("(b > 9 ? (a - _io.pos) / 4 : b) + _io.pos", high, 12),
    ];
    for (value, a, wanted) in cases {
        let is = format!("n == {wanted} ? 1 : 2");
        assert_eq!(from_where_it_is(value, &is, a, 3), Some(1), "{value}");
        let of = Some((wanted & 7) as usize);
        assert_eq!(from_where_it_is(value, "n & 7", a, 3), of, "{value}");
    }
    // A check would be made whether the value is used or not, so there is
    // none: what needs one is refused.
    let of = |value: &str| {
        refused(&format!(
            "meta:\n  id: t\n  endian: le\nseq:\n  - id: a\n    type: u8\n  - id: r\n    \
             type: u8\n    repeat: expr\n    repeat-expr: 2\n  - id: said\n    size: 'n & 1'\n\
             instances:\n  n:\n    value: '{value}'\n"
        ))
    };
    let sign = "expr/number with a sign or without, that depends on where the stream is";
    assert_eq!(of("a * a / 3 - _io.pos"), [sign]);
    assert_eq!(of("(a > 5 ? a * a / 3 : 0) - _io.pos"), [sign]);
    let element = "expr/element in an instance that depends on where the stream is";
    assert_eq!(of("r[0] / 3 - _io.pos"), [element]);
    // Nor is it said there that a value which is handed is missing: that is
    // said beside the value, from what comes later.
    let handed = |value: &str, size: &str| {
        refused(&format!(
            "meta:\n  id: t\n  endian: le\nseq:\n  - id: a\n    type: u8\n  - id: x\n    \
             type: part\ninstances:\n  n:\n    value: '{value}'\ntypes:\n  part:\n    seq:\n      \
             - id: said\n        size: '{size}'\n"
        ))
    };
    assert_eq!(handed("a * a / 3 - _io.pos", "_parent.n & 1"), [sign]);
    assert_eq!(handed("a * a - _io.pos", "_parent.n > 5 ? 1 : 2"), [sign]);
    // Before the start of the stream, the difference is negative.
    assert_eq!(
        from_where_it_is("(a - _io.pos) / 4", "n == -2 ? 1 : 2", 3, 3),
        Some(1)
    );
}

#[test]
fn whether_a_number_is_there_is_not_forgotten_by_one_worked_out_after_it() {
    // `by` may be zero, so whether `cut` is there is said beside it when it
    // is handed. What `far` is worked out through does not take the place
    // of that.
    let source = "meta:\n  id: t\n  endian: le\nseq:\n  - id: a\n    type: u8\n  - id: b\n    \
                  type: u8\n  - id: c\n    type: s8\n  - id: x\n    type: part\ninstances:\n  \
                  far:\n    value: b - a + c / 9223372036854775809\n  cut:\n    \
                  value: b / (255 & far)\ntypes:\n  part:\n    seq:\n      - id: said\n        \
                  size: '_parent.cut == 0 ? 1 : 2'\n";
    let of = |a: u64, b: u64, c: i64| {
        let input = [a.to_le_bytes(), b.to_le_bytes(), c.to_le_bytes()].concat();
        read(source, &[&input[..], &[0; 2]].concat()).map(|(end, _)| end == 25)
    };
    assert_eq!(of(4_611_686_018_427_387_902, 3, 0), Some(true));
    assert_eq!(of(2, 9, 0), Some(false));
    // The divisor is zero.
    assert_eq!(of(9, 9, 0), None);
    assert_eq!(of(8, 9, -1), None);
}

#[test]
fn a_structure_that_is_handed_is_asked_for_numbers_without_a_sign() {
    let rest = "types:\n  head:\n    seq:\n      - id: v\n        type: u8\n    instances:\n      \
                less:\n        value: v - 9223372036854775808\n  part:\n    params:\n      \
                - id: h\n        type: head\n    seq:\n      - id: said\n        \
                size: '(COND) ? 1 : 2'\n";
    let of = |cond: &str, value: u64| {
        let source = format!(
            "meta:\n  id: t\n  endian: le\nseq:\n  - id: h\n    type: head\n  - id: x\n    \
             type: part(h)\n{}",
            rest.replace("COND", cond)
        );
        let input = [&value.to_le_bytes()[..], &[0; 2]].concat();
        read(&source, &input).map(|(end, _)| end == 9)
    };
    assert_eq!(of("h.v > 5", u64::MAX), Some(true));
    assert_eq!(of("h.v / 2 == 9223372036854775807", u64::MAX), Some(true));
    assert_eq!(of("h.less == 9223372036854775807", u64::MAX), Some(true));
    assert_eq!(of("h.less < 0", 5), Some(true));
    assert_eq!(of("h.less < 0", TOP), Some(false));
}

#[test]
fn a_structure_that_is_not_the_one_a_parameter_says_gives_what_it_holds() {
    // The parameter says one type, and is handed a structure of another
    // whose field of that name has a sign.
    let source = |handed: &str| {
        format!(
            "meta:\n  id: t\n  endian: le\nseq:\n  - id: a\n    type: one\n  - id: b\n    \
             type: two\n  - id: x\n    type: part({handed})\ntypes:\n  one:\n    seq:\n      \
             - id: v\n        type: u8\n  two:\n    seq:\n      - id: v\n        type: s8\n  \
             part:\n    params:\n      - id: h\n        type: one\n    seq:\n      \
             - id: said\n        size: 'h.v > 5 ? 1 : 2'\n"
        )
    };
    let of = |handed: &str, a: u64, b: u64| {
        let input = [&a.to_le_bytes()[..], &b.to_le_bytes(), &[0; 2]].concat();
        read(&source(handed), &input).map(|(end, _)| end == 17)
    };
    assert_eq!(of("a", u64::MAX, 0), Some(true));
    assert_eq!(of("b", 0, 7), Some(true));
    // -1 is not more than 5, and is no number of eight bytes without a
    // sign: no match, and not 2^64 - 1.
    assert_eq!(of("b", 0, u64::MAX), None);
}

#[test]
fn an_instance_is_a_number_without_a_sign_wherever_it_is_worked_out() {
    // Read at a place, and asked before the sequence is.
    let placed = "meta:\n  id: t\n  endian: le\nseq:\n  - id: x\n    size: 'v > 5 ? 1 : 2'\n\
                  instances:\n  v:\n    pos: 2\n    type: u8\n";
    let of = |value: u64| {
        let input = [&[0; 2][..], &value.to_le_bytes()].concat();
        read(placed, &input).map(|(end, _)| end)
    };
    assert_eq!((of(u64::MAX), of(TOP), of(5)), (Some(1), Some(1), Some(2)));
    // One that depends on where the stream is when it is first asked for:
    // it is what it was then, whoever asks for it later.
    let source = |of: &str, first: &str, last: &str| {
        format!(
            "meta:\n  id: t\n  endian: le\nseq:\n  - id: a\n    type: {of}\n  - id: x\n    \
             size: '({first}) ? 1 : 2'\n  - id: y\n    size: '({last}) ? 1 : 2'\n\
             instances:\n  more:\n    value: a - _io.pos\n  under:\n    value: more - 1\n"
        )
    };
    let of = |ty: &str, first: &str, last: &str, value: u64| {
        let input = [&value.to_le_bytes()[..], &[0; 4]].concat();
        let (_, data) = read(&source(ty, first, last), &input)?;
        // How many bytes each took, by its digits.
        let taken = |name: &str| {
            let from = data.find(&format!("\"{name}\":\"")).unwrap() + 5;
            data[from..].find('"').unwrap() / 2
        };
        Some((taken("x"), taken("y")))
    };
    let ways = [
        ("more > 0", "more < 0"),
        ("more > 0", "more == a - 8 and more != a - 9"),
        ("more + 1 > 1", "more / 2 > 3"),
        ("under >= 0", "under + 1 == more"),
    ];
    for (first, last) in ways {
        for (value, wanted) in [(u64::MAX, 2), (TOP, 2), (100, 2), (7, 1), (0, 1)] {
            let below = last == "more < 0";
            let both = of("u8", first, last, value);
            let (x, y) = both.unwrap_or_else(|| panic!("{first} {last} {value}"));
            assert_eq!(x, 3 - wanted, "{first} of {value}");
            let same = if below { wanted } else { 1 };
            if last != "more / 2 > 3" {
                assert_eq!(y, same, "{last} of {value}");
            }
        }
    }
    let half = of("u8", "more > 0", "more / 2 > 3", u64::MAX);
    assert_eq!(half, Some((1, 1)));
    // The same with a sign, as it always was.
    assert_eq!(of("s8", "more > 0", "more < 0", 100), Some((1, 2)));
    assert_eq!(of("s8", "more > 0", "more < 0", u64::MAX), Some((2, 1)));
}

#[test]
fn an_element_read_as_one_of_two_types_ends_a_repetition() {
    let source = "meta:\n  id: t\n  endian: le\nseq:\n  - id: k\n    type: u1\n  - id: a\n    \
                  type:\n      switch-on: k\n      cases:\n        1: u8\n        2: s8\n    \
                  repeat: until\n    repeat-until: _ > 5 or _ == -2\n";
    let of = |kind: u8| {
        let all = [3, u64::MAX, u64::MAX - 1, 7]
            .map(u64::to_le_bytes)
            .concat();
        read(source, &[&[kind][..], &all].concat()).map(|(end, _)| end / 8)
    };
    // 2^64 - 1 is more than 5, and -1 is not.
    assert_eq!((of(1), of(2)), (Some(2), Some(3)));
}

#[test]
fn a_key_a_turn_and_a_text_are_made_of_all_the_64_bits() {
    // The low eight bits of a key, whatever is above them.
    let source = "meta:\n  id: t\n  endian: le\nseq:\n  - id: a\n    type: u8\n  - id: x\n    \
                  size: 2\n    process: xor(a & 0xff)\n  - id: y\n    size: 2\n    \
                  process: rol(a % 8)\n";
    let input = [&(TOP + 0x21).to_le_bytes()[..], b"abcd"].concat();
    let (_, data) = read(source, &input).unwrap();
    assert_eq!(data, r#"{"a":9223372036854775841,"x":"4043","y":"c6c8"}"#);
    // Written inside a string, and joined to one.
    for cond in [
        "f\"n={a}.\" == \"n=9223372036854775808.\"",
        "\"n=\" + a.to_s == \"n=9223372036854775808\"",
        "f\"{a - 1}\" == \"9223372036854775807\"",
        "f\"{a + a}\" == \"18446744073709551616\"",
        "(0 - a).to_s == \"-9223372036854775808\"",
    ] {
        assert_eq!(of_one("u8", cond, TOP), Some(true), "{cond}");
    }
    assert_eq!(
        of_one("u8", "a.to_s == \"-9223372036854775808\"", TOP),
        Some(false)
    );
}

#[test]
fn a_description_without_such_a_number_is_written_as_it_was() {
    let operations = |source: &str| {
        let plan = format!("{:?}", lowered(source).plan);
        let new = [
            "ULt",
            "ULe",
            "UDiv",
            "URem",
            "UShr",
            "UMulHigh",
            "FromUnsigned",
        ];
        new.into_iter().filter(|op| plan.contains(op)).count()
    };
    let source = |ty: &str| {
        format!(
            "meta:\n  id: t\n  endian: le\nseq:\n  - id: a\n    type: {ty}\n  - id: b\n    \
             type: {ty}\n    valid:\n      min: a\n  - id: c\n    size: '(a > b and a / (b + 1) \
             % 3 >> 1 < 9) ? 1 : (a * 1.5 > 3 ? 2 : 3)'\n  - id: d\n    type:\n      \
             switch-on: a - b\n      cases:\n        1: u1\n        -1: s1\n"
        )
    };
    for ty in ["u1", "u4", "s8", "b63"] {
        assert_eq!(operations(&source(ty)), 0, "{ty}");
    }
    assert!(operations(&source("u8")) > 4);
    // Nor is one that has such a field, where nothing looks at it as a
    // whole.
    let sized = "meta:\n  id: t\n  endian: le\nseq:\n  - id: a\n    type: u8\n  - id: b\n    \
                 type: u4\n  - id: c\n    size: a + b\n  - id: d\n    \
                 size: '(a == 5 and b > 3 and a & 1 == 1) ? 1 : 2'\n";
    assert_eq!(operations(sized), 0);
    // Where no number of eight bytes without a sign has a part, a product
    // wraps as it did; one of its numbers seen as such makes it whole.
    let fields = "  - id: a\n    type: u4\n  - id: b\n    type: u4\n  - id: c\n    type: u8\n";
    let of = |cond: &str| asked(fields, "", cond, &[0xff; 16]);
    assert_eq!(of("a * b > 1"), Some(false));
    assert_eq!(of("a.as<u8> * b > 1"), Some(true));
    assert_eq!(of("a.as<u8> * b == 18446744065119617025"), Some(true));
}
