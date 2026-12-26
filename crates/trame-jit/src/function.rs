//! How generated code says which function decodes and what it is handed.
//!
//! The code of a unit holds no address, and is run by other processes than
//! the one that compiled it. So a function goes by its name, and what is
//! constant in a call of it, that name included, is written among the
//! tables of the unit ([`written`]). The numbers are worked out by the code
//! and left where a rule leaves what it gives back, in the order of the
//! arguments, and two numbers more follow them: how deep the run is there,
//! and the first field that is read in what the function gives.
//! The host puts the two together ([`read`]) and asks for the function in
//! those the run was given.
//!
//! A type that is not in the plan is said so too ([`written_type`]), with the
//! members that are asked for.
//!
//! The writing is part of the code of a unit: a change to it raises
//! `emit::CODE`.

use trame_core::plan::{Arg, Each, Given, Handed, Held, one_of};

/// The kinds of arguments, as they are written.
const INT: u8 = 0;
const BOOL: u8 = 1;
const FLOAT: u8 = 2;
const STR: u8 = 3;
const BYTES: u8 = 4;
const HELD: u8 = 5;

pub(crate) fn count(out: &mut Vec<u8>, count: usize) {
    out.extend_from_slice(&(count as u64).to_le_bytes());
}

pub(crate) fn chunk(out: &mut Vec<u8>, bytes: &[u8]) {
    count(out, bytes.len());
    out.extend_from_slice(bytes);
}

/// What is constant in a call: the name, how many arguments, then the kind
/// of each and, for a string or bytes, how many constants there are to
/// choose from and each of them. What stands in the run says instead in how
/// many lists it is and what is in them, a byte for each. A number takes
/// eight bytes, and what has a length comes after it.
pub(crate) fn written(name: &str, args: &[Given]) -> Vec<u8> {
    let mut out = Vec::new();
    chunk(&mut out, name.as_bytes());
    count(&mut out, args.len());
    for arg in args {
        match arg {
            Given::Int(_) => out.push(INT),
            Given::Bool(_) => out.push(BOOL),
            Given::Float(_) => out.push(FLOAT),
            Given::Str { of, .. } => {
                out.push(STR);
                count(&mut out, of.len());
                of.iter().for_each(|one| chunk(&mut out, one.as_bytes()));
            }
            Given::Bytes { of, .. } => {
                out.push(BYTES);
                count(&mut out, of.len());
                of.iter().for_each(|one| chunk(&mut out, one));
            }
            Given::Held { of, .. } => out.extend([HELD, of.lists, of.each as u8]),
        }
    }
    out
}

pub(crate) fn take<'a>(rest: &mut &'a [u8], len: usize) -> Option<&'a [u8]> {
    let (taken, after) = rest.split_at_checked(len)?;
    *rest = after;
    Some(taken)
}

pub(crate) fn take_count(rest: &mut &[u8]) -> Option<usize> {
    let count = u64::from_le_bytes(take(rest, 8)?.try_into().ok()?);
    usize::try_from(count).ok()
}

pub(crate) fn take_chunk<'a>(rest: &mut &'a [u8]) -> Option<&'a [u8]> {
    let len = take_count(rest)?;
    take(rest, len)
}

/// The constant that a number chooses among those written next.
fn chosen<'a>(rest: &mut &'a [u8], value: i64) -> Option<&'a [u8]> {
    let count = take_count(rest)?;
    let place = one_of(value, count);
    let mut found = None;
    for index in 0..count {
        let one = take_chunk(rest)?;
        if index == place {
            found = Some(one);
        }
    }
    found
}

/// What is constant in the reading of a type: what [`written`] says of a
/// function, then how many members are asked for and, for each, how many
/// names lead to it and each of them.
pub(crate) fn written_type(name: &str, args: &[Given], asked: &[Vec<String>]) -> Vec<u8> {
    let mut out = written(name, args);
    count(&mut out, asked.len());
    for path in asked {
        count(&mut out, path.len());
        path.iter()
            .for_each(|name| chunk(&mut out, name.as_bytes()));
    }
    out
}

/// The number that stands for no field.
pub(crate) const NO_FIELD: i64 = -1;

/// Where a run calls a function.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Where {
    /// How deep the run is there.
    pub(crate) depth: i64,
    /// The first field that is read in what the function gives.
    pub(crate) called_for: Option<u32>,
}

impl Where {
    /// From the number at this place and the one after it.
    fn read(number: impl Fn(usize) -> i64, place: usize) -> Where {
        Where {
            depth: number(place),
            called_for: u32::try_from(number(place + 1)).ok(),
        }
    }
}

/// The name of the function, what it is handed and where it is called, from
/// what [`written`] wrote and the numbers that were worked out, each asked
/// for once, by its place and in order. Nothing when it is not what
/// [`written`] writes.
pub(crate) fn read(
    written: &[u8],
    number: impl Fn(usize) -> i64,
) -> Option<(&str, Vec<Handed<'_>>, Where)> {
    let mut rest = written;
    let (name, args, after) = take_called(&mut rest, &number)?;
    rest.is_empty()
        .then(|| (name, args, Where::read(&number, after)))
}

/// The same for what [`written_type`] wrote.
pub(crate) fn read_type(written: &[u8], number: impl Fn(usize) -> i64) -> Option<Type<'_>> {
    let mut rest = written;
    let (name, args, after) = take_called(&mut rest, &number)?;
    let mut asked = Vec::new();
    for _ in 0..take_count(&mut rest)? {
        let mut path = Vec::new();
        for _ in 0..take_count(&mut rest)? {
            path.push(str::from_utf8(take_chunk(&mut rest)?).ok()?.to_string());
        }
        asked.push(path);
    }
    rest.is_empty().then(|| Type {
        name,
        args,
        asked,
        at: Where::read(&number, after),
    })
}

/// A type that is not in the plan, as generated code says it.
pub(crate) struct Type<'a> {
    pub(crate) name: &'a str,
    /// What its reader is handed.
    pub(crate) args: Vec<Handed<'a>>,
    /// The members asked for.
    pub(crate) asked: Vec<Vec<String>>,
    pub(crate) at: Where,
}

/// A name, what goes with it, and how many numbers were asked for.
fn take_called<'a>(
    rest: &mut &'a [u8],
    number: impl Fn(usize) -> i64,
) -> Option<(&'a str, Vec<Handed<'a>>, usize)> {
    let name = str::from_utf8(take_chunk(rest)?).ok()?;
    let count = take_count(rest)?;
    let mut asked = 0;
    let mut next = || {
        asked += 1;
        number(asked - 1)
    };
    let mut args = Vec::new();
    for _ in 0..count {
        args.push(Handed::Known(match *take(rest, 1)?.first()? {
            INT => Arg::Int(next()),
            BOOL => Arg::Bool(next() != 0),
            FLOAT => Arg::Float(f64::from_bits(next() as u64)),
            STR => Arg::Str(str::from_utf8(chosen(rest, next())?).ok()?),
            BYTES => Arg::Bytes(chosen(rest, next())?),
            HELD => {
                let &[lists, each] = take(rest, 2)?.first_chunk()?;
                let each = *Each::ALL.get(usize::from(each))?;
                args.push(Handed::Held {
                    of: Held { lists, each },
                    at: next(),
                    len: next(),
                });
                continue;
            }
            _ => return None,
        }));
    }
    Some((name, args, asked))
}
