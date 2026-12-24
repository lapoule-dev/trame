//! Numbers of all sorts lowered: with a sign and without, of up to 64 bits,
//! and floats. What an expression drawn at random is worth in a plan is what
//! it is worth here, where integers are worked out in 128 bits and floats as
//! the processor does.

use std::cell::Cell;
use std::rc::Rc;

use trame_testing::drawn::{Choices, drawn};
use trame_testing::lowering::{library, made, shown};
use trame_testing::tag;

/// The first number that 64 bits do not hold with a sign.
const HALF: i128 = 1 << 63;

/// What the fields are read from, and what happened as an expression was
/// worked out from it.
#[derive(Debug, Default)]
struct Read {
    fields: [u64; 11],
    /// A number that has no part of eight bytes without a sign has wrapped at
    /// 64 bits, or one does not fit in 128: the plan has another number.
    wraps: Cell<bool>,
    /// Something is a number that 64 bits do not hold either way: a plan may
    /// have no match for it.
    past: Cell<bool>,
}

/// The fields and their types, those of eight bytes without a sign first,
/// floats after the others. The last three are for what an expression is
/// worth, and no expression names them.
const FIELDS: [(&str, &str); 11] = [
    ("a", "u8"),
    ("b", "u8"),
    ("f", "b64le"),
    ("c", "s8"),
    ("d", "u4"),
    ("e", "s1"),
    ("r", "f8"),
    ("s", "f4"),
    ("k", "s8"),
    ("l", "u8"),
    ("m", "f8"),
];

impl Read {
    fn field(&self, at: usize) -> Num {
        let bits = self.fields[at];
        match FIELDS[at].1 {
            "u8" | "b64le" => Num::Int(bits.into()),
            "s8" => Num::Int((bits as i64).into()),
            "u4" => Num::Int((bits as u32).into()),
            "s1" => Num::Int((bits as i8).into()),
            "f8" => Num::Real(f64::from_bits(bits)),
            _ => Num::Real((f64::from_bits(bits) as f32).into()),
        }
    }

    fn input(&self) -> Vec<u8> {
        let one = |at: usize| match (FIELDS[at].1, self.field(at)) {
            ("u4", Num::Int(value)) => value.to_le_bytes()[..4].to_vec(),
            ("s1", Num::Int(value)) => value.to_le_bytes()[..1].to_vec(),
            (_, Num::Int(value)) => value.to_le_bytes()[..8].to_vec(),
            ("f8", Num::Real(real)) => real.to_le_bytes().to_vec(),
            (_, Num::Real(real)) => (real as f32).to_le_bytes().to_vec(),
        };
        (0..FIELDS.len()).flat_map(one).collect()
    }
}

#[derive(Clone, Copy, Debug)]
enum Num {
    Int(i128),
    Real(f64),
}

impl Num {
    fn real(self) -> f64 {
        match self {
            Num::Int(value) => value as f64,
            Num::Real(real) => real,
        }
    }

    fn is(self, other: Num) -> bool {
        match (self, other) {
            (Num::Int(a), Num::Int(b)) => a == b,
            (a, b) => a.real() == b.real(),
        }
    }

    fn int(self) -> i128 {
        match self {
            Num::Int(value) => value,
            Num::Real(real) => panic!("{real} is no integer"),
        }
    }
}

/// What is worked out from what was read: nothing when Kaitai would stop.
type Worth<T> = Rc<dyn Fn(&Read) -> Option<T>>;

/// An expression, and its value.
#[derive(Clone)]
struct One {
    text: String,
    real: bool,
    /// A number of eight bytes without a sign may have a part in it.
    wide: bool,
    worth: Worth<Num>,
}

impl One {
    fn is(
        text: String,
        real: bool,
        wide: bool,
        worth: impl Fn(&Read) -> Option<Num> + 'static,
    ) -> One {
        One {
            text,
            real,
            wide,
            worth: Rc::new(worth),
        }
    }

    /// An integer worked out from others, where 128 bits hold it.
    fn int(
        text: String,
        wide: bool,
        worth: impl Fn(&Read) -> Option<Option<i128>> + 'static,
    ) -> One {
        One::is(text, false, wide, move |read| {
            let value = worth(read)?;
            let value = value.unwrap_or_else(|| {
                read.wraps.set(true);
                0
            });
            read.wraps
                .set(read.wraps.get() || !wide && !(-HALF..HALF).contains(&value));
            read.past
                .set(read.past.get() || !(-HALF..2 * HALF).contains(&value));
            Some(Num::Int(value))
        })
    }
}

/// The expressions of a description: the names that they may use, and what
/// they put before one.
struct Names {
    of: &'static str,
    instances: Vec<One>,
}

impl Names {
    fn number(&self, c: &mut Choices, depth: usize) -> One {
        let kind = if depth == 0 { 0 } else { c.below(16) };
        if kind < 3 {
            return self.leaf(c);
        }
        let depth = depth - 1;
        let a = self.number(c, depth);
        match kind {
            3 if c.one_in(2) => {
                let ty = c.pick(&["f4", "f8"]);
                One::is(format!("({}).as<{ty}>", a.text), true, false, move |read| {
                    Some(Num::Real(match ((a.worth)(read)?, ty) {
                        (Num::Int(value), "f4") => (value as f32).into(),
                        (Num::Real(real), "f4") => (real as f32).into(),
                        (value, _) => value.real(),
                    }))
                })
            }
            // What the type holds of a float that is cut.
            3 | 4 if a.real => {
                let (ty, from, to) = c.pick(&[
                    (".to_i", -HALF, HALF),
                    (".as<u8>", -HALF, 2 * HALF),
                    (".as<b3>", -HALF, 2 * HALF),
                    (".as<s8>", -HALF, HALF),
                    (".as<u4>", 0, 1 << 32),
                    (".as<s4>", -1 << 31, 1 << 31),
                    (".as<u2>", 0, 1 << 16),
                    (".as<s2be>", -1 << 15, 1 << 15),
                    (".as<u1>", 0, 1 << 8),
                    (".as<s1>", -1 << 7, 1 << 7),
                ]);
                let (text, wide) = (format!("({}){ty}", a.text), to > HALF);
                One::is(text, false, wide, move |read| {
                    let whole = (a.worth)(read)?.real().trunc();
                    let held = whole.is_finite() && (from..to).contains(&(whole as i128));
                    let bits = held.then_some(whole as i128)?;
                    Some(Num::Int(if wide { (bits as u64).into() } else { bits }))
                })
            }
            3 | 4 => {
                let ty = c.pick(&["u8", "s8", "u4", "s4", "s1"]);
                One::int(format!("({}).as<{ty}>", a.text), ty == "u8", move |read| {
                    let value = (a.worth)(read)?.int();
                    // Eight bytes keep the 64 bits, a narrower type the number.
                    Some(Some(match ty {
                        "u8" => (value as u64).into(),
                        "s8" => (value as i64).into(),
                        "u4" => u32::try_from(value).ok()?.into(),
                        "s4" => i32::try_from(value).ok()?.into(),
                        _ => i8::try_from(value).ok()?.into(),
                    }))
                })
            }
            // Beside a number that is written, it is another one.
            5 | 6 if !a.text.starts_with(|first: char| first.is_ascii_digit()) => {
                let not = kind == 6 && !a.real;
                let text = format!("({}({}))", if not { '~' } else { '-' }, a.text);
                match a.real {
                    true => One::is(text, true, false, move |read| {
                        Some(Num::Real(-(a.worth)(read)?.real()))
                    }),
                    false => One::int(text, a.wide, move |read| {
                        let value = (a.worth)(read)?.int();
                        Some(if not {
                            Some(!value)
                        } else {
                            value.checked_neg()
                        })
                    }),
                }
            }
            7 | 8 => {
                let (cond, b) = (self.condition(c, depth.min(1)), self.number(c, depth));
                let real = a.real || b.real;
                let text = format!("({} ? {} : {})", cond.0, a.text, b.text);
                One::is(text, real, a.wide || b.wide, move |read| {
                    let side = if (cond.1)(read)? { &a } else { &b };
                    let value = (side.worth)(read)?;
                    Some(if real { Num::Real(value.real()) } else { value })
                })
            }
            9 | 10 if !a.real => {
                // By less than 64: what more does is another matter.
                let (by, wide) = match c.one_in(2) {
                    true => (
                        One::is(format!("({}b & 63)", self.of), false, true, |read| {
                            Some(Num::Int(read.field(1).int() & 63))
                        }),
                        true,
                    ),
                    false => (written(c.pick(&["0", "1", "7", "32", "62", "63"])), a.wide),
                };
                let left = kind == 9;
                let text = format!(
                    "({} {} {})",
                    a.text,
                    if left { "<<" } else { ">>" },
                    by.text
                );
                One::int(text, wide, move |read| {
                    let (value, by) = ((a.worth)(read)?.int(), (by.worth)(read)?.int());
                    Some(if left {
                        value.checked_mul(1 << by)
                    } else {
                        Some(value >> by)
                    })
                })
            }
            _ => {
                let b = self.number(c, depth);
                let op = c.pick(&['+', '-', '*', '/', '-', '/']);
                if a.real || b.real {
                    let text = format!("({} {op} {})", a.text, b.text);
                    return One::is(text, true, false, move |read| {
                        let (a, b) = ((a.worth)(read)?.real(), (b.worth)(read)?.real());
                        Some(Num::Real(match op {
                            '+' => a + b,
                            '-' => a - b,
                            '*' => a * b,
                            _ => a / b,
                        }))
                    });
                }
                let op = if kind == 11 {
                    c.pick(&['%', '&', '|', '^'])
                } else {
                    op
                };
                let text = format!("({} {op} {})", a.text, b.text);
                One::int(text, a.wide || b.wide, move |read| {
                    let (a, b) = ((a.worth)(read)?.int(), (b.worth)(read)?.int());
                    let below = |a: i128, b: i128| a % b != 0 && (a < 0) != (b < 0);
                    Some(match op {
                        '+' => a.checked_add(b),
                        '-' => a.checked_sub(b),
                        '*' => a.checked_mul(b),
                        '&' => Some(a & b),
                        '|' => Some(a | b),
                        '^' => Some(a ^ b),
                        _ if b == 0 => return None,
                        // Rounded down.
                        '/' => Some(a / b - i128::from(below(a, b))),
                        _ => Some(a % b + if below(a, b) { b } else { 0 }),
                    })
                })
            }
        }
    }

    fn leaf(&self, c: &mut Choices) -> One {
        if !self.instances.is_empty() && c.one_in(2) {
            let at = c.below(self.instances.len());
            return One {
                text: format!("{}i{at}", self.of),
                ..self.instances[at].clone()
            };
        }
        if c.one_in(4) {
            return written(c.pick(&[
                "0",
                "1",
                "2",
                "3",
                "10",
                "255",
                "4294967296",
                "1099511627776",
                "9223372036854775807",
                "9223372036854775808",
                "9223372036854775809",
                "18446744073709551615",
                "0.5",
                "1.5",
                "0.1",
                "2.0",
                "1.0e300",
            ]));
        }
        let at = c.pick(&[0, 0, 1, 2, 3, 4, 5, 6, 6, 7]);
        let text = format!("{}{}", self.of, FIELDS[at].0);
        One::is(text, at > 5, at < 3, move |read| Some(read.field(at)))
    }

    /// A condition, and whether it holds: the right side of `and` and of `or`
    /// is not worked out when the left one decides.
    fn condition(&self, c: &mut Choices, depth: usize) -> (String, Worth<bool>) {
        if depth > 1 && c.one_in(5) {
            let ((a, holds), (b, other)) =
                (self.condition(c, depth - 1), self.condition(c, depth - 1));
            let and = c.one_in(2);
            let text = format!("(({a}) {} ({b}))", if and { "and" } else { "or" });
            let worth = move |read: &Read| {
                if holds(read)? == and {
                    other(read)
                } else {
                    Some(!and)
                }
            };
            return (text, Rc::new(worth));
        }
        let (a, b) = (self.number(c, depth), self.number(c, depth));
        let op = c.pick(&["==", "!=", "<", "<=", ">", ">="]);
        let text = format!("{} {op} {}", a.text, b.text);
        let worth = move |read: &Read| {
            let order = match ((a.worth)(read)?, (b.worth)(read)?) {
                (Num::Int(a), Num::Int(b)) => Some(a.cmp(&b)),
                (a, b) => a.real().partial_cmp(&b.real()),
            };
            // What is no number is in no order.
            Some(order.map_or(op == "!=", |order| match op {
                "==" => order.is_eq(),
                "!=" => order.is_ne(),
                "<" => order.is_lt(),
                "<=" => order.is_le(),
                ">" => order.is_gt(),
                _ => order.is_ge(),
            }))
        };
        (text, Rc::new(worth))
    }
}

/// A number as it is written.
fn written(text: &'static str) -> One {
    match text.parse::<i128>() {
        Ok(value) => One::is(text.into(), false, value >= HALF, move |_| {
            Some(Num::Int(value))
        }),
        Err(_) => One::is(text.into(), true, false, move |_| {
            Some(Num::Real(text.parse().unwrap()))
        }),
    }
}

/// What is read: 64 bits that are often near an edge of what they hold, and
/// often the same as another field, and floats that are often no number.
fn read(c: &mut Choices) -> Read {
    let word = |c: &mut Choices| match c.below(4) {
        0 => c.below(9) as u64,
        1 => (c.below(1 << 32) as u64) << 32 | c.below(1 << 32) as u64,
        _ => c
            .pick(&[
                0,
                10,
                1 << 32,
                1 << 53,
                (1 << 60) + (1 << 36),
                1 << 62,
                1 << 63,
                u64::MAX / 3,
            ])
            .wrapping_add(c.below(5) as u64)
            .wrapping_sub(2),
    };
    let near = word(c);
    let mut fields = [0; 11].map(|_: u64| if c.one_in(4) { near } else { word(c) });
    for at in [6, 7] {
        let reals = [
            0.0,
            0.5,
            1.5,
            -2.5,
            0.1,
            -0.0,
            9e18,
            -9.3e18,
            f64::MAX,
            f64::INFINITY,
            f64::NEG_INFINITY,
            f64::NAN,
            5e-324,
            // Between two floats of four bytes, and past the last.
            1.0 + 2f64.powi(-24),
            1.0 + 3.0 * 2f64.powi(-24),
            1.0 + 2f64.powi(-24) + 2f64.powi(-52),
            f64::from(f32::MAX) + 2f64.powi(103),
            2f64.powi(-150),
            // At the end of what an integer holds.
            127.9,
            255.9,
            -128.0,
            65_535.5,
            2f64.powi(31),
            2f64.powi(63) - 1024.0,
            2f64.powi(64),
        ];
        fields[at] = match c.below(4) {
            0 => (near as i64 as f64).to_bits(),
            1 => fields[at],
            _ => c.pick(&reals).to_bits(),
        };
    }
    Read {
        fields,
        ..Read::default()
    }
}

/// Where a condition is asked, as what is put before each name in it, and
/// the description: `x` has one byte when it holds, and two otherwise.
const PLACES: [(&str, &str); 5] = [
    // Of the fields before it, and of computed instances beside them.
    ("", "seq: [FIELDS, SAID], instances: {INSTANCES}"),
    // Of those of a structure.
    (
        "p.",
        "seq: [{id: p, type: part}, SAID], types: {part: {seq: [FIELDS], instances: {INSTANCES}}}",
    ),
    // Of those of the structure it is in.
    (
        "_parent.",
        "seq: [FIELDS, {id: p, type: part}], instances: {INSTANCES}, types: {part: {seq: [SAID]}}",
    ),
    // Of what a structure is handed, and of its instances.
    (
        "",
        "seq: [FIELDS, {id: p, type: 'part(a, b, f, c, d, e, r, s, k, l, m)'}], types: {part: {params: [FIELDS], seq: [SAID], instances: {INSTANCES}}}",
    ),
    // Each instance depends on where the stream is.
    ("", "seq: [FIELDS, SAID], instances: {INSTANCES}"),
];

/// Holds that a condition is worth in a plan what it is worth here, on many
/// numbers.
fn worth_the_same(cases: u32, places: &[usize]) {
    let [right, none, past, skipped, refusals] = [const { Cell::new(0_u32) }; 5];
    let more = |count: &Cell<u32>| count.set(count.get() + 1);
    drawn(cases, 700, |c| {
        let place = c.pick(places);
        let (moving, count) = (place == 4, c.pick(&[2, 1, 0]));
        let mut names = Names {
            of: "",
            instances: Vec::new(),
        };
        for _ in 0..count {
            let depth = 1 + c.below(2);
            names.instances.push(names.number(c, depth));
        }
        let instance = |(at, one): (usize, &One)| {
            let more = if moving && !one.real {
                " + (_io.pos - 73)"
            } else {
                ""
            };
            format!("i{at}: {{value: '({}){more}'}}", one.text)
        };
        let instances: Vec<String> = names.instances.iter().enumerate().map(instance).collect();
        let (of, source) = PLACES[place];
        names.of = of;
        let depth = 1 + c.below(3);
        // A condition, or that an expression is what a field tells.
        let told = c.one_in(2).then(|| names.number(c, depth));
        let at = match &told {
            Some(one) if one.real => 10,
            _ => 8 + c.below(2),
        };
        let (cond, holds) = match &told {
            Some(one) => {
                let worth = one.worth.clone();
                let holds = move |read: &Read| Some(worth(read)?.is(read.field(at)));
                let text = format!("{} == {of}{}", one.text, FIELDS[at].0);
                (text, Rc::new(holds) as Worth<bool>)
            }
            None => names.condition(c, depth),
        };
        let source = source
            .replace(
                "FIELDS",
                &FIELDS
                    .map(|(id, ty)| format!("{{id: {id}, type: {ty}}}"))
                    .join(", "),
            )
            .replace("INSTANCES", &instances.join(", "))
            .replace("SAID", &format!("{{id: x, size: '({cond}) ? 1 : 2'}}"));
        let source = format!("{{meta: {{id: t, endian: le}}, {source}}}\n");
        let lowered = match made(&library(&source)) {
            Ok(lowered) => lowered,
            Err(refused) => {
                // A constant that 64 bits hold neither way, or too much to
                // keep; and a check in what is kept before anything asks for
                // it.
                let known = |one: &String| {
                    one.ends_with(": type/more than 32 values kept")
                        || one.ends_with(": expr/integer wider than 64 bits")
                        || moving && one.contains(" that depends on where the stream is")
                };
                assert!(refused.iter().all(known), "{refused:?}\n{source}");
                return more(&refusals);
            }
        };
        for _ in 0..16 {
            let mut read = read(c);
            if let Some(value) = told.as_ref().and_then(|one| (one.worth)(&read)) {
                let bits = match value {
                    Num::Int(value) => value as u64,
                    Num::Real(real) => real.to_bits(),
                };
                read.fields[at] = bits.wrapping_add(c.one_in(4).into());
            }
            let wanted = holds(&read);
            let found = shown(&lowered, &read.input());
            let wanted = match wanted {
                _ if read.wraps.get() => return more(&skipped),
                None => "no match",
                Some(true) => "1",
                Some(false) => "2",
            };
            // What is kept is worked out whether it is used or not.
            let kept = || {
                moving
                    && names
                        .instances
                        .iter()
                        .any(|one| (one.worth)(&read).is_none())
            };
            if found == "no match" && wanted != found && (read.past.get() || kept()) {
                more(&past);
                continue;
            }
            assert_eq!(found, wanted, "{source}{cond}\n{read:?}");
            more(if wanted == "no match" { &none } else { &right });
        }
    });
    let counts = [&right, &none, &past, &skipped, &refusals].map(Cell::get);
    println!("right, none, past, skipped, refused: {counts:?}");
    assert!(
        right.get() > 5 * cases
            && none.get() > cases / 4
            && past.get() < right.get() / 5
            && refusals.get() < cases / 2,
        "{counts:?} of {cases}"
    );
}

#[tag(drawn)]
#[test]
fn an_expression_is_worth_what_its_numbers_make_or_there_is_no_match() {
    worth_the_same(400, &[0]);
}

#[tag(drawn)]
#[test]
fn so_is_one_that_is_asked_of_another_structure() {
    worth_the_same(400, &[1, 2, 3, 4]);
}
