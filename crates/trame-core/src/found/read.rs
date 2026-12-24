//! Reading a value: what it is, what it holds, and all of it in order.

use super::{MAX_NESTED, tag};

/// A value, among the bytes that hold it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Item<'f> {
    names: &'f [u8],
    /// From its first byte on: what follows it may be there too.
    value: &'f [u8],
}

/// What a value is.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Kind<'f> {
    Null,
    Bool(bool),
    Int(i128),
    Float(f64),
    /// A float of four bytes.
    Single(f32),
    Text(&'f str),
    Bytes(&'f [u8]),
    List(Held<'f>),
    Structure(Held<'f>),
    /// A number with its name, as a value of an enum.
    Named {
        name: &'f str,
        value: i128,
    },
    /// Text that is not decoded, and the encoding it is said to be in.
    Undecoded {
        encoding: Option<&'f str>,
        bytes: &'f [u8],
    },
    /// A structure that stands elsewhere in what holds this one: the names
    /// that lead to it, joined by `/`.
    Path(&'f str),
}

/// What a list or a structure holds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Held<'f> {
    names: &'f [u8],
    values: &'f [u8],
}

/// A part of a value.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Event<'f> {
    /// The name of the member that comes next.
    Key(&'f str),
    /// A value. For a list or a structure, what it holds comes after, then
    /// [`Event::Close`].
    Value(Kind<'f>),
    /// The end of the list or of the structure that began last.
    Close,
}

/// The parts of a value, in order.
#[derive(Clone, Debug)]
pub struct Events<'f> {
    names: &'f [u8],
    /// The value, until it was given.
    first: Option<&'f [u8]>,
    /// What is left of each list and structure that is not closed.
    open: Vec<Open<'f>>,
}

#[derive(Clone, Copy, Debug)]
struct Open<'f> {
    left: &'f [u8],
    next: Next,
}

/// What comes next in what holds others.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Next {
    /// An element.
    Element,
    /// The name of a member.
    Key,
    /// The value of the member whose name was given.
    Member,
}

fn take<'f>(bytes: &mut &'f [u8], len: usize) -> Option<&'f [u8]> {
    let (taken, rest) = bytes.split_at_checked(len)?;
    *bytes = rest;
    Some(taken)
}

fn word<const N: usize>(bytes: &mut &[u8]) -> Option<[u8; N]> {
    take(bytes, N)?.try_into().ok()
}

/// A number as `count` writes it, and no other way.
fn count(bytes: &mut &[u8]) -> Option<u128> {
    let mut value = 0u128;
    for at in 0..u128::BITS.div_ceil(7) {
        let [byte] = word(bytes)?;
        let (low, shift) = (u128::from(byte & 0x7f), 7 * at);
        let placed = low << shift;
        if placed >> shift != low || (low == 0 && byte == 0 && at > 0) {
            return None;
        }
        value |= placed;
        if byte & 0x80 == 0 {
            return Some(value);
        }
    }
    None
}

fn signed(bytes: &mut &[u8]) -> Option<i128> {
    let value = count(bytes)?;
    Some((value >> 1) as i128 ^ -((value & 1) as i128))
}

fn chunk<'f>(bytes: &mut &'f [u8]) -> Option<&'f [u8]> {
    let len = usize::try_from(count(bytes)?).ok()?;
    take(bytes, len)
}

fn text<'f>(bytes: &mut &'f [u8]) -> Option<&'f str> {
    str::from_utf8(chunk(bytes)?).ok()
}

/// The name that stands at this place among the names.
fn name(names: &[u8], at: u128) -> Option<&str> {
    text(&mut names.get(usize::try_from(at).ok()?..)?)
}

/// What the value at the start of these bytes is: they are left with what
/// follows it, what it holds included in none of that.
fn kind<'f>(names: &'f [u8], bytes: &mut &'f [u8]) -> Option<Kind<'f>> {
    let held = |bytes: &mut &'f [u8]| {
        let len = usize::try_from(u64::from_le_bytes(word(bytes)?)).ok()?;
        let values = take(bytes, len)?;
        Some(Held { names, values })
    };
    Some(match u8::from_le_bytes(word(bytes)?) {
        tag::NULL => Kind::Null,
        tag::FALSE => Kind::Bool(false),
        tag::TRUE => Kind::Bool(true),
        tag::INT => Kind::Int(signed(bytes)?),
        tag::FLOAT => Kind::Float(f64::from_bits(u64::from_le_bytes(word(bytes)?))),
        tag::SINGLE => Kind::Single(f32::from_bits(u32::from_le_bytes(word(bytes)?))),
        tag::TEXT => Kind::Text(text(bytes)?),
        tag::BYTES => Kind::Bytes(chunk(bytes)?),
        tag::LIST => Kind::List(held(bytes)?),
        tag::STRUCTURE => Kind::Structure(held(bytes)?),
        tag::NAMED => Kind::Named {
            name: name(names, count(bytes)?)?,
            value: signed(bytes)?,
        },
        tag::UNDECODED => Kind::Undecoded {
            encoding: match count(bytes)?.checked_sub(1) {
                Some(at) => Some(name(names, at)?),
                None => None,
            },
            bytes: chunk(bytes)?,
        },
        tag::PATH => Kind::Path(text(bytes)?),
        _ => return None,
    })
}

impl<'f> Item<'f> {
    pub(super) fn new(names: &'f [u8], value: &'f [u8]) -> Item<'f> {
        Item { names, value }
    }

    /// The value that these bytes are, all of them, when
    /// [`Found::write`](super::Found::write) gives them for one that nests
    /// [`MAX_NESTED`] deep at most.
    pub fn of(mut bytes: &'f [u8]) -> Option<Item<'f>> {
        let len = usize::try_from(u64::from_le_bytes(word(&mut bytes)?)).ok()?;
        let names = take(&mut bytes, len)?;
        let item = Item::new(names, bytes);
        let mut after = bytes;
        kind(names, &mut after)?;
        let mut events = item.events();
        while events.step()?.is_some() {
            if events.open.len() > MAX_NESTED {
                return None;
            }
        }
        after.is_empty().then_some(item)
    }

    pub fn kind(self) -> Kind<'f> {
        // What was not written here was refused when it was read.
        kind(self.names, &mut { self.value }).unwrap_or(Kind::Null)
    }

    /// Where its first byte is in the memory of the process.
    pub(super) fn address(self) -> usize {
        self.value.as_ptr() as usize
    }

    /// The first member of this name, of a structure that has one.
    pub fn member(self, name: &str) -> Option<Item<'f>> {
        match self.kind() {
            Kind::Structure(held) => {
                let mut members = held.members();
                members.find_map(|(known, value)| (known == name).then_some(value))
            }
            _ => None,
        }
    }

    /// The value that these names lead to, each a member of the one before.
    pub fn at(self, path: &[String]) -> Option<Item<'f>> {
        path.iter().try_fold(self, |item, name| item.member(name))
    }

    /// The 64 bits, with a sign, of a whole number, with a name or not, and
    /// of a boolean, 0 or 1: nothing for any other value, and for a number
    /// that they do not hold.
    pub fn word(self) -> Option<i64> {
        match self.kind() {
            Kind::Int(value) | Kind::Named { value, .. } => i64::try_from(value).ok(),
            Kind::Bool(value) => Some(value.into()),
            _ => None,
        }
    }

    /// The number that these names lead to, as an expression asks for one:
    /// each is a member of what the one before leads to, or its `size`,
    /// `length`, `first`, `last`, `min`, `max` or `to_i` where that means
    /// something. It is what [`Item::word`] says of it.
    pub fn number(self, path: &[String]) -> Option<i64> {
        let Some((last, before)) = path.split_last() else {
            return self.word();
        };
        let on = (before.iter()).try_fold(self, |item, name| item.part(name))?;
        let count = |count: usize| i64::try_from(count).ok();
        match (on.kind(), last.as_str()) {
            (Kind::List(held), "size" | "length") => count(held.elements().count()),
            (Kind::Bytes(bytes), "size" | "length") => count(bytes.len()),
            (Kind::Bytes(bytes), "first") => bytes.first().copied().map(i64::from),
            (Kind::Bytes(bytes), "last") => bytes.last().copied().map(i64::from),
            (Kind::Bytes(bytes), "min") => bytes.iter().min().copied().map(i64::from),
            (Kind::Bytes(bytes), "max") => bytes.iter().max().copied().map(i64::from),
            (Kind::List(held), "min" | "max") => {
                let words: Option<Vec<i64>> = held.elements().map(Item::word).collect();
                let words = words?.into_iter();
                if last == "min" {
                    words.min()
                } else {
                    words.max()
                }
            }
            (Kind::Text(text), "length") => count(text.chars().count()),
            (Kind::Named { .. } | Kind::Bool(_), "to_i") => on.word(),
            _ => on.part(last)?.word(),
        }
    }

    /// The value that a name leads to in it: a member, or an end of a list.
    fn part(self, name: &str) -> Option<Item<'f>> {
        match (self.kind(), name) {
            (Kind::List(held), "first") => held.elements().next(),
            (Kind::List(held), "last") => held.elements().last(),
            _ => self.member(name),
        }
    }

    /// Whether it holds the way to a structure ([`Kind::Path`]).
    pub(crate) fn names_a_place(self) -> bool {
        let is = |event: Event| matches!(event, Event::Value(Kind::Path(_)));
        self.events().any(is)
    }

    /// Its parts, in order.
    pub fn events(self) -> Events<'f> {
        Events {
            names: self.names,
            first: Some(self.value),
            open: Vec::new(),
        }
    }
}

impl<'f> Held<'f> {
    /// The elements of a list.
    pub fn elements(self) -> impl Iterator<Item = Item<'f>> {
        let Held { names, mut values } = self;
        std::iter::from_fn(move || {
            let value = Item::new(names, values);
            kind(names, &mut values)?;
            Some(value)
        })
    }

    /// The members of a structure, each with its name.
    pub fn members(self) -> impl Iterator<Item = (&'f str, Item<'f>)> {
        let Held { names, mut values } = self;
        std::iter::from_fn(move || {
            let known = name(names, count(&mut values)?)?;
            let value = Item::new(names, values);
            kind(names, &mut values)?;
            Some((known, value))
        })
    }
}

impl<'f> Events<'f> {
    /// The next part, `Some(None)` after the last, and nothing where the
    /// bytes are no value.
    fn step(&mut self) -> Option<Option<Event<'f>>> {
        let value = match self.first.take() {
            Some(mut first) => kind(self.names, &mut first)?,
            None => {
                let Some(open) = self.open.last_mut() else {
                    return Some(None);
                };
                if open.next != Next::Member && open.left.is_empty() {
                    self.open.pop();
                    return Some(Some(Event::Close));
                }
                if open.next == Next::Key {
                    open.next = Next::Member;
                    let known = name(self.names, count(&mut open.left)?)?;
                    return Some(Some(Event::Key(known)));
                }
                if open.next == Next::Member {
                    open.next = Next::Key;
                }
                kind(self.names, &mut open.left)?
            }
        };
        let (held, next) = match value {
            Kind::List(held) => (held, Next::Element),
            Kind::Structure(held) => (held, Next::Key),
            _ => return Some(Some(Event::Value(value))),
        };
        self.open.push(Open {
            left: held.values,
            next,
        });
        Some(Some(Event::Value(value)))
    }
}

impl<'f> Iterator for Events<'f> {
    type Item = Event<'f>;

    fn next(&mut self) -> Option<Event<'f>> {
        self.step().flatten()
    }
}
