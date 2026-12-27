//! What a piece of text is to be worth, and what a value is written as.

use std::borrow::Cow;
use std::fmt::{self, Write};

use super::super::given::DEEPEST;
use super::super::same::{Other, short};
use super::super::{Put, leaf, make::join};
use crate::contents::{Item, Kind, key, name_of, print};
use crate::model::Constant;

/// Something that a piece of text stands for.
#[derive(Clone, Copy, Debug)]
pub(super) enum Is<'v> {
    /// A name of a map.
    Name(&'v str),
    Text(&'v str),
    Null,
    Bool(bool),
    /// With how it is given, when that is a word in base ten.
    Number(Number, Option<&'v str>),
    List(&'v [Put]),
    Map(&'v Put, &'v [(String, Put)]),
    /// The number of a character.
    Char(u32),
    /// What no text is worth.
    Other,
}

/// A number, as a text says it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Number {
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

/// What a value is, as far as a piece takes all that are so or none.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub(super) enum Form {
    /// No value is left.
    End,
    Name,
    Text,
    Null,
    True,
    False,
    /// A whole number, zero or more.
    Whole,
    /// Another finite number.
    Finite,
    Infinite,
    Below,
    NotANumber,
    NoItem,
    Items,
    NoEntry,
    Entries,
    /// A map that is a text too: its encoding and its bytes.
    Undecoded,
    Char,
    Other,
}

/// How many there are.
pub(super) const FORMS: usize = 18;

/// A set of them.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub(super) struct Forms(u32);

impl Forms {
    pub const NONE: Forms = Forms(0);
    pub const ALL: Forms = Forms((1 << FORMS) - 1);

    pub const fn of(all: &[Form]) -> Forms {
        let (mut set, mut at) = (0, 0);
        while at < all.len() {
            set |= 1 << all[at] as u32;
            at += 1;
        }
        Forms(set)
    }

    /// The one of this number.
    pub fn one(form: usize) -> Forms {
        Forms(1 << form)
    }

    pub fn of_some<const N: usize>(all: [Option<Form>; N]) -> Forms {
        let all = all.into_iter().flatten();
        all.fold(Forms::NONE, |set, one| set.and(Forms::of(&[one])))
    }

    pub fn and(self, other: Forms) -> Forms {
        Forms(self.0 | other.0)
    }

    pub fn meets(self, other: Forms) -> bool {
        self.0 & other.0 != 0
    }
}

impl<'v> Is<'v> {
    pub fn of(value: &'v Put) -> Is<'v> {
        match value {
            Put::Int(number) => Is::Number(Number::Whole(*number), None),
            Put::Float(number) => Is::Number(Number::Float(*number), None),
            Put::Bool(is) => Is::Bool(*is),
            Put::Null => Is::Null,
            Put::Str(text) | Put::Said(text) => Is::Text(text),
            Put::Word(text) => match word(text) {
                Word::Null => Is::Null,
                Word::Truth(is) => Is::Bool(is),
                Word::Number(number, is_decimal) => {
                    Is::Number(number, is_decimal.then_some(&text[..]))
                }
                Word::Text => Is::Text(text),
            },
            Put::List(items) => Is::List(items),
            Put::Map(items) => Is::Map(value, items),
            Put::Bytes(_) => Is::Other,
        }
    }

    pub fn holds_others(&self) -> bool {
        matches!(self, Is::List(_) | Is::Map(..))
    }

    pub fn form(&self) -> Form {
        match *self {
            Is::Name(_) => Form::Name,
            Is::Text(_) => Form::Text,
            Is::Null => Form::Null,
            Is::Bool(true) => Form::True,
            Is::Bool(false) => Form::False,
            Is::Number(Number::Whole(number), _) if number >= 0 => Form::Whole,
            Is::Number(number, _) => match number.float() {
                float if float.is_nan() => Form::NotANumber,
                f64::INFINITY => Form::Infinite,
                f64::NEG_INFINITY => Form::Below,
                _ => Form::Finite,
            },
            Is::List([]) => Form::NoItem,
            Is::List(_) => Form::Items,
            Is::Map(_, []) => Form::NoEntry,
            Is::Map(value, _) if leaf::undecoded(value).is_some() => Form::Undecoded,
            Is::Map(..) => Form::Entries,
            Is::Char(_) => Form::Char,
            Is::Other => Form::Other,
        }
    }

    /// The bytes of a text.
    pub fn text(&self) -> Option<Cow<'v, [u8]>> {
        match *self {
            Is::Name(text) | Is::Text(text) => Some(text.as_bytes().into()),
            Is::Map(value, _) => leaf::undecoded(value).map(Cow::Owned),
            _ => None,
        }
    }

    pub fn is(&self, constant: &Constant) -> bool {
        match (constant, self) {
            (_, Is::Name(_)) => false,
            (Constant::Null, is) => matches!(is, Is::Null),
            (Constant::Bool(truth), Is::Bool(is)) => is == truth,
            (Constant::Str(text), is) => is.text().is_some_and(|is| *is == *text.as_bytes()),
            (Constant::Infinite { negative }, Is::Number(number, _)) => {
                let float = number.float();
                float.is_infinite() && float.is_sign_negative() == *negative
            }
            (Constant::NotANumber, Is::Number(number, _)) => number.float().is_nan(),
            _ => false,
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

/// What a word is in the core schema of YAML 1.2, which has the values of
/// JSON.
enum Word {
    Null,
    Truth(bool),
    /// And whether it is one in base ten.
    Number(Number, bool),
    Text,
}

fn word(text: &str) -> Word {
    // Most are told by how they start.
    match text.as_bytes().first() {
        None => Word::Null,
        Some(b'~' | b'n' | b'N') => match text {
            "~" | "null" | "Null" | "NULL" => Word::Null,
            _ => Word::Text,
        },
        Some(b't' | b'T' | b'f' | b'F') => match text {
            "true" | "True" | "TRUE" => Word::Truth(true),
            "false" | "False" | "FALSE" => Word::Truth(false),
            _ => Word::Text,
        },
        Some(b'0'..=b'9' | b'+' | b'-' | b'.') => number(text).unwrap_or(Word::Text),
        Some(_) => Word::Text,
    }
}

/// The number that a word is.
fn number(text: &str) -> Option<Word> {
    let word = |number| Some(Word::Number(number, false));
    let in_base = |digits: &str, base| {
        let is_digit = |one: char| one.is_digit(base);
        let is_all = !digits.is_empty() && digits.chars().all(is_digit);
        let number = is_all.then(|| i128::from_str_radix(digits, base).ok())?;
        word(Number::Whole(number?))
    };
    match text {
        ".inf" | ".Inf" | ".INF" | "+.inf" | "+.Inf" | "+.INF" => {
            return word(Number::Float(f64::INFINITY));
        }
        "-.inf" | "-.Inf" | "-.INF" => return word(Number::Float(f64::NEG_INFINITY)),
        ".nan" | ".NaN" | ".NAN" => return word(Number::Float(f64::NAN)),
        _ => {}
    }
    if let Some(digits) = text.strip_prefix("0x") {
        return in_base(digits, 16);
    }
    if let Some(digits) = text.strip_prefix("0o") {
        return in_base(digits, 8);
    }
    if !is_decimal(text) {
        return None;
    }
    let number = match text.parse() {
        Ok(number) if text != "-0" => Number::Whole(number),
        _ => Number::Float(text.parse().ok()?),
    };
    Some(Word::Number(number, true))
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

/// How many values the names of a structure have: those of a list one by one.
pub(super) fn named(items: &[(String, Put)]) -> usize {
    let count = |value: &Put| match value {
        Put::List(items) => items.len(),
        Put::Null => 0,
        _ => 1,
    };
    items.iter().map(|(_, value)| count(value)).sum()
}

/// The next value of a name that has given so many.
pub(super) fn next_of(value: &Put, done: usize) -> Option<&Put> {
    match value {
        Put::List(items) => items.get(done),
        Put::Null => None,
        value => (done == 0).then_some(value),
    }
}

/// The first character of a text.
pub(super) fn first(bytes: &[u8]) -> Option<char> {
    let some = bytes.get(..bytes.len().min(4))?.utf8_chunks().next()?;
    some.valid().chars().next()
}

/// Where the digits of a number are put.
struct Digits<'t>(&'t mut Vec<u8>);

impl fmt::Write for Digits<'_> {
    fn write_str(&mut self, text: &str) -> fmt::Result {
        self.0.extend_from_slice(text.as_bytes());
        Ok(())
    }
}

/// Writes a number in a base as it may be, the best way first: whether there
/// is a way of this rank.
pub(super) fn digits(to: &mut Vec<u8>, is: &Is<'_>, base: u32, rank: usize) -> bool {
    let start = to.len();
    match *is {
        // As a character is: in as many digits as are asked for.
        Is::Char(number) => {
            in_base(to, number.into(), base);
            let long = to.len() - start;
            let zeros = std::iter::repeat_n(b'0', rank);
            to.splice(start..start, zeros);
            rank <= 8usize.saturating_sub(long)
        }
        Is::Number(number, word) => {
            let has_first = match number {
                Number::Whole(number) if base == 10 => print::int(&mut Digits(to), number).is_ok(),
                Number::Whole(number) => match u128::try_from(number) {
                    Ok(number) => {
                        in_base(to, number, base);
                        true
                    }
                    Err(_) => false,
                },
                // As a whole number is, when it is one.
                Number::Float(number) if base == 10 && number.is_finite() => float(to, number),
                Number::Float(_) => false,
            };
            if has_first && rank == 0 {
                return true;
            }
            // As it is given, where a number has to be written so: the same
            // value makes the same text, however it is given.
            match word {
                Some(text) if base == 10 && rank == usize::from(has_first) => {
                    let is_same = to[start..] == *text.as_bytes();
                    to.truncate(start);
                    to.extend(text.as_bytes());
                    !is_same
                }
                _ => false,
            }
        }
        _ => false,
    }
}

/// How long a float may be that no other text of its length is as near to.
const SURE: usize = 15;

/// Writes a finite float in the fewest digits that give it back. Where two
/// texts are as near to it, it is the one that the standard library writes.
fn float(to: &mut Vec<u8>, number: f64) -> bool {
    let start = to.len();
    let is_written = print::float(&mut Digits(to), number).is_ok();
    if to.len() - start <= SURE {
        return is_written;
    }
    to.truncate(start);
    write!(Digits(to), "{number}").is_ok()
}

fn in_base(to: &mut Vec<u8>, mut number: u128, base: u32) {
    let start = to.len();
    loop {
        let digit = (number % u128::from(base)) as u32;
        let digit = char::from_digit(digit, base).expect("a base that a description may name");
        to.push(digit as u8);
        number /= u128::from(base);
        if number == 0 {
            break;
        }
    }
    to[start..].reverse();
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
                    None if matches!(Is::of(one), Is::Null) => {}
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
        (given, kind) => is_worth(given, kind),
    };
    match is_same {
        true => Ok(()),
        false => here(at),
    }
}

/// Whether a value that holds no other is what was read.
fn is_worth(given: &Put, read: Kind<'_>) -> bool {
    let is = Is::of(given);
    let number = match is {
        Is::Number(number, _) => Some(number),
        _ => None,
    };
    match read {
        Kind::Null => matches!(is, Is::Null),
        Kind::Bool(read) => matches!(is, Is::Bool(is) if is == read),
        // A float that is a whole number is written as one.
        Kind::Int(read) => match number {
            Some(Number::Float(given)) => given == read as f64,
            given => given == Some(Number::Whole(read)),
        },
        Kind::Float(read) => match number.map(Number::float) {
            Some(given) => given == read || given.is_nan() && read.is_nan(),
            // As it is printed.
            None => name_of(read).is_some_and(|name| given.as_text() == Some(name)),
        },
        Kind::Str(read) => is.text().is_some_and(|given| *given == *read.as_bytes()),
        Kind::Undecoded { bytes, .. } => leaf::undecoded(given).is_some_and(|given| given == bytes),
        _ => false,
    }
}
