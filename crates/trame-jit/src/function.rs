//! How generated code says which function decodes and what it is handed.
//!
//! The code of a unit holds no address, and is run by other processes than
//! the one that compiled it. So a function goes by its name, and what is
//! constant in a call of it, that name included, is written among the
//! tables of the unit ([`written`]). The numbers are worked out by the code
//! and left where a rule leaves what it gives back, in the order of the
//! arguments. The host puts the two together ([`read`]) and asks for the
//! function in those the run was given.
//!
//! The writing is part of the code of a unit: a change to it raises
//! `emit::CODE`.

use trame_core::plan::{Arg, Given, one_of};

/// The kinds of arguments, as they are written.
const INT: u8 = 0;
const BOOL: u8 = 1;
const FLOAT: u8 = 2;
const STR: u8 = 3;
const BYTES: u8 = 4;

pub(crate) fn count(out: &mut Vec<u8>, count: usize) {
    out.extend_from_slice(&(count as u64).to_le_bytes());
}

pub(crate) fn chunk(out: &mut Vec<u8>, bytes: &[u8]) {
    count(out, bytes.len());
    out.extend_from_slice(bytes);
}

/// What is constant in a call: the name, how many arguments, then the kind
/// of each and, for a string or bytes, how many constants there are to
/// choose from and each of them. A number takes eight bytes, and what has a
/// length comes after it.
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

/// The name of the function and what it is handed, from what [`written`]
/// wrote and the number worked out for each argument, asked for by its
/// place. Nothing when it is not what [`written`] writes.
pub(crate) fn read(written: &[u8], number: impl Fn(usize) -> i64) -> Option<(&str, Vec<Arg<'_>>)> {
    let mut rest = written;
    let name = str::from_utf8(take_chunk(&mut rest)?).ok()?;
    let count = take_count(&mut rest)?;
    let mut args = Vec::new();
    for index in 0..count {
        let value = number(index);
        args.push(match *take(&mut rest, 1)?.first()? {
            INT => Arg::Int(value),
            BOOL => Arg::Bool(value != 0),
            FLOAT => Arg::Float(f64::from_bits(value as u64)),
            STR => Arg::Str(str::from_utf8(chosen(&mut rest, value)?).ok()?),
            BYTES => Arg::Bytes(chosen(&mut rest, value)?),
            _ => return None,
        });
    }
    rest.is_empty().then_some((name, args))
}
