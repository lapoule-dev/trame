//! What a piece of text is to be worth, and what a value is written as.

use std::rc::Rc;

use super::super::given::DEEPEST;
use super::super::same::{Other, short};
use super::super::{Put, leaf, make::join};
use crate::contents::{Item, Kind, key, name_of};
use crate::model::Constant;

/// Something that a piece of text stands for.
#[derive(Clone, Debug)]
pub(super) enum Is<'v> {
    /// A name of a map.
    Name(&'v str),
    Value(&'v Put),
    /// The number of a character.
    Number(u32),
}

impl Is<'_> {
    pub fn holds_others(&self) -> bool {
        matches!(self, Is::Value(Put::List(_) | Put::Map(_)))
    }
}

/// A number, as a text says it.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Number {
    Whole(i128),
    Float(f64),
}

impl Number {
    fn float(self) -> f64 {
        match self {
            Number::Whole(number) => number as f64,
            Number::Float(number) => number,
        }
    }
}

/// How many values and bytes there are.
pub(super) fn count(data: &Put) -> u64 {
    let of = |all: usize| all as u64 + 1;
    match data {
        Put::List(items) => 1 + items.iter().map(count).sum::<u64>(),
        Put::Map(items) => {
            let one = |(name, value): &(String, Put)| of(name.len()) + count(value);
            1 + items.iter().map(one).sum::<u64>()
        }
        Put::Str(text) | Put::Said(text) | Put::Word(text) => of(text.len()),
        Put::Bytes(bytes) => of(bytes.len()),
        Put::Int(_) | Put::Float(_) | Put::Bool(_) | Put::Null => 32,
    }
}

/// The number that a word is in the core schema of YAML 1.2, which has those
/// of JSON.
fn number(text: &str) -> Option<Number> {
    let in_base = |digits: &str, base| {
        let is_digit = |one: char| one.is_digit(base);
        let is_all = !digits.is_empty() && digits.chars().all(is_digit);
        is_all.then(|| i128::from_str_radix(digits, base).ok())?
    };
    match text {
        ".inf" | ".Inf" | ".INF" | "+.inf" | "+.Inf" | "+.INF" => {
            return Some(Number::Float(f64::INFINITY));
        }
        "-.inf" | "-.Inf" | "-.INF" => return Some(Number::Float(f64::NEG_INFINITY)),
        ".nan" | ".NaN" | ".NAN" => return Some(Number::Float(f64::NAN)),
        _ => {}
    }
    if let Some(digits) = text.strip_prefix("0x") {
        return in_base(digits, 16).map(Number::Whole);
    }
    if let Some(digits) = text.strip_prefix("0o") {
        return in_base(digits, 8).map(Number::Whole);
    }
    if !is_decimal(text) {
        return None;
    }
    match text.parse() {
        Ok(number) if text != "-0" => Some(Number::Whole(number)),
        _ => text.parse().ok().map(Number::Float),
    }
}

/// Whether a text is a number in base ten.
fn is_decimal(text: &str) -> bool {
    let digits = |text: &str| text.bytes().all(|byte| byte.is_ascii_digit());
    let text = text.strip_prefix(['+', '-']).unwrap_or(text);
    let (number, power) = match text.split_once(['e', 'E']) {
        Some((number, power)) => (number, Some(power)),
        None => (text, None),
    };
    let is_power = power.is_none_or(|power| {
        let power = power.strip_prefix(['+', '-']).unwrap_or(power);
        !power.is_empty() && digits(power)
    });
    let (whole, part) = number.split_once('.').unwrap_or((number, ""));
    is_power && !(whole.is_empty() && part.is_empty()) && digits(whole) && digits(part)
}

/// The truth that a word is there.
fn truth(text: &str) -> Option<bool> {
    match text {
        "true" | "True" | "TRUE" => Some(true),
        "false" | "False" | "FALSE" => Some(false),
        _ => None,
    }
}

fn number_of(value: &Put) -> Option<Number> {
    match value {
        Put::Int(number) => Some(Number::Whole(*number)),
        Put::Float(number) => Some(Number::Float(*number)),
        Put::Word(text) => number(text),
        _ => None,
    }
}

fn truth_of(value: &Put) -> Option<bool> {
    match value {
        Put::Bool(is) => Some(*is),
        Put::Word(text) => truth(text),
        _ => None,
    }
}

fn is_null(value: &Put) -> bool {
    match value {
        Put::Null => true,
        Put::Word(text) => matches!(&text[..], "" | "~" | "null" | "Null" | "NULL"),
        _ => false,
    }
}

/// The bytes of a value that is a text.
fn text_of(value: &Put) -> Option<Vec<u8>> {
    match value {
        Put::Str(text) | Put::Said(text) => Some(text.clone().into()),
        Put::Word(text) => {
            let is_other =
                is_null(value) || truth_of(value).is_some() || number_of(value).is_some();
            (!is_other).then(|| text.clone().into())
        }
        Put::Map(_) => leaf::undecoded(value),
        _ => None,
    }
}

pub(super) fn text(is: &Is<'_>) -> Option<Vec<u8>> {
    match is {
        Is::Name(name) => Some((*name).into()),
        Is::Value(value) => text_of(value),
        Is::Number(_) => None,
    }
}

/// The first character of a text.
pub(super) fn first(bytes: &[u8]) -> Option<char> {
    let some = bytes.get(..bytes.len().min(4))?.utf8_chunks().next()?;
    some.valid().chars().next()
}

pub(super) fn is(is: &Is<'_>, constant: &Constant) -> bool {
    let Is::Value(value) = is else {
        return false;
    };
    match constant {
        Constant::Null => is_null(value),
        Constant::Bool(truth) => truth_of(value) == Some(*truth),
        Constant::Str(text) => text_of(value).is_some_and(|is| is == text.as_bytes()),
        Constant::Infinite { negative } => {
            let float = number_of(value).map(Number::float);
            float.is_some_and(|float| float.is_infinite() && float.is_sign_negative() == *negative)
        }
        Constant::NotANumber => number_of(value).is_some_and(|number| number.float().is_nan()),
    }
}

pub(super) fn items<'v>(is: &Is<'v>) -> Option<Rc<[Is<'v>]>> {
    match is {
        Is::Value(Put::List(items)) => Some(items.iter().map(Is::Value).collect()),
        _ => None,
    }
}

pub(super) fn pairs<'v>(is: &Is<'v>) -> Option<Rc<[Is<'v>]>> {
    match is {
        Is::Value(Put::Map(items)) => {
            let pair = |(name, value): &'v (String, Put)| [Is::Name(name), Is::Value(value)];
            Some(items.iter().flat_map(pair).collect())
        }
        _ => None,
    }
}

/// The names of a structure, each with its values: those of a list one by
/// one.
pub(super) type Named<'v> = Rc<[(&'v str, Vec<Is<'v>>)]>;

pub(super) fn names(value: &Put) -> Option<Named<'_>> {
    let Put::Map(items) = value else {
        return None;
    };
    let all = items.iter().map(|(name, value)| {
        let values = match value {
            Put::List(items) => items.iter().map(Is::Value).collect(),
            Put::Null => Vec::new(),
            value => vec![Is::Value(value)],
        };
        (&name[..], values)
    });
    Some(all.collect())
}

/// How a number may be written in a base, the best first.
pub(super) fn digits(is: &Is<'_>, base: u32) -> Vec<Vec<u8>> {
    match is {
        // As a character is: in as many digits as are asked for.
        Is::Number(number) => {
            let digits = in_base((*number).into(), base);
            let pad = |long: usize| {
                let mut all = vec![b'0'; long.saturating_sub(digits.len())];
                all.extend(&digits);
                all
            };
            (digits.len()..=digits.len().max(8)).map(pad).collect()
        }
        Is::Name(_) => Vec::new(),
        Is::Value(value) => {
            let Some(number) = number_of(value) else {
                return Vec::new();
            };
            let mut all = Vec::new();
            match number {
                Number::Whole(number) if base == 10 => all.push(number.to_string().into()),
                Number::Whole(number) => {
                    all.extend(u128::try_from(number).ok().map(|one| in_base(one, base)));
                }
                Number::Float(number) if base == 10 && number.is_finite() => {
                    // As a whole number is, when it is one.
                    all.push(number.to_string().into());
                }
                Number::Float(_) => {}
            }
            // As it is given, where a number has to be written so: the same
            // value makes the same text, however it is given.
            if let (Put::Word(text), 10) = (value, base)
                && is_decimal(text)
            {
                all.push(text.clone().into_bytes());
            }
            all.dedup();
            all
        }
    }
}

fn in_base(mut number: u128, base: u32) -> Vec<u8> {
    let mut digits = Vec::new();
    loop {
        let digit = (number % u128::from(base)) as u32;
        let digit = char::from_digit(digit, base).expect("a base that a description may name");
        digits.push(digit as u8);
        number /= u128::from(base);
        if number == 0 {
            digits.reverse();
            return digits;
        }
    }
}

/// The values as they are printed, where a float that is not finite is a text.
pub fn printed(value: &Put) -> Put {
    match value {
        Put::Float(number) => match name_of(*number) {
            Some(name) => Put::Str(name.into()),
            None => value.clone(),
        },
        Put::List(items) => Put::List(items.iter().map(printed).collect()),
        Put::Map(items) => {
            let items = items.iter();
            Put::Map(
                items
                    .map(|(name, one)| (name.clone(), printed(one)))
                    .collect(),
            )
        }
        value => value.clone(),
    }
}

/// The first value of a text, once it is read, that is not the one that it
/// was made from. Nothing is worked out in a text: each has to be there, as
/// what it is, a text no number and a number no text.
pub(in crate::write) fn other(given: &Put, read: Item<'_>) -> Option<Box<Other>> {
    differs(given, read, &mut Vec::new()).err()
}

/// What leads from a value to one in it.
enum Step<'v> {
    Element(usize),
    Name(&'v str),
}

fn path(at: &[Step]) -> String {
    at.iter().fold(String::new(), |path, step| match step {
        Step::Element(index) => format!("{path}[{index}]"),
        Step::Name(name) => join(&path, name),
    })
}

/// `at` is what leads here. A path is written for a value that differs, and
/// for no other.
fn differs<'v>(given: &'v Put, read: Item<'_>, at: &mut Vec<Step<'v>>) -> Result<(), Box<Other>> {
    let differ = |path, given, is| Err(Box::new(Other { path, given, is }));
    let here = |at: &[Step]| differ(path(at), short(given), short(&Put::from(read)));
    if at.len() > DEEPEST {
        return here(at);
    }
    let is_same = match (given, read.kind()) {
        (Put::List(items), Kind::List(list)) if items.len() == list.len() => {
            for (index, (one, item)) in items.iter().zip(list).enumerate() {
                at.push(Step::Element(index));
                differs(one, item, at)?;
                at.pop();
            }
            return Ok(());
        }
        (Put::Map(items), Kind::Map(all)) => {
            // What is null may be a field that is not there.
            let mut left = all.map(|(name, item)| (key(name.kind()), item)).peekable();
            for (name, one) in items {
                let next = left.next_if(|(is, _)| is == name);
                at.push(Step::Name(name));
                match next {
                    Some((_, item)) => differs(one, item, at)?,
                    None if is_null(one) => {}
                    None => return differ(path(at), short(one), "nothing".into()),
                }
                at.pop();
            }
            return match left.next() {
                Some((name, item)) => {
                    let path = join(&path(at), &name);
                    differ(path, "nothing".into(), short(&Put::from(item)))
                }
                None => Ok(()),
            };
        }
        (_, Kind::Null) => is_null(given),
        (_, Kind::Bool(is)) => truth_of(given) == Some(is),
        // A float that is a whole number is written as one.
        (_, Kind::Int(is)) => match number_of(given) {
            Some(Number::Float(given)) => given == is as f64,
            given => given == Some(Number::Whole(is)),
        },
        (_, Kind::Float(is)) => match number_of(given).map(Number::float) {
            Some(given) => given == is || given.is_nan() && is.is_nan(),
            // As it is printed.
            None => name_of(is).is_some_and(|name| given.as_text() == Some(name)),
        },
        (_, Kind::Str(is)) => text_of(given).is_some_and(|given| given == is.as_bytes()),
        (_, Kind::Undecoded { bytes, .. }) => {
            leaf::undecoded(given).is_some_and(|given| given == bytes)
        }
        _ => false,
    };
    match is_same {
        true => Ok(()),
        false => here(at),
    }
}
