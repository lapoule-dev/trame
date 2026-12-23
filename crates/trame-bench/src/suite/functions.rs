//! The functions that descriptions of the suite name in `process` and do
//! not define. Each language Kaitai writes parsers in has its own beside
//! its specifications; these are written from what the specifications
//! expect, and give trame's parsers what those of Kaitai are given.

use trame_cli::{Arg, Function, Functions};

/// A function made of what it does to all the bytes.
fn made(decode: impl Fn(&[u8]) -> Vec<u8> + 'static) -> Result<Box<dyn Function>, String> {
    Ok(Box::new(move |bytes: &[u8]| Ok(decode(bytes))))
}

/// Puts `_` before the bytes and after them.
fn around(bytes: &[u8]) -> Vec<u8> {
    [b"_", bytes, b"_"].concat()
}

/// What a function says of arguments it does not take: they are told apart
/// as Kaitai tells them, so another sort of argument is a fault here.
fn other(args: &[Arg]) -> Result<Box<dyn Function>, String> {
    Err(format!("handed {args:?}"))
}

/// All of them, by the names the descriptions give them:
///
/// - `my_custom_fx(key, up, bytes)` adds the key to each byte, or takes it
///   away when `up` is false. What it does with its bytes, no specification
///   says: nothing.
/// - `nested.deeply.custom_fx(key)` and `custom_fx_no_args` put `_` around
///   the bytes. What the first does with its key, no specification says.
pub fn functions() -> Functions {
    Functions::new()
        .with("my_custom_fx", |args| match *args {
            [Arg::Int(key), Arg::Bool(up), Arg::Bytes(_)] => {
                let key = key as u8;
                let by = if up { key } else { key.wrapping_neg() };
                made(move |bytes| bytes.iter().map(|byte| byte.wrapping_add(by)).collect())
            }
            _ => other(args),
        })
        .with("nested.deeply.custom_fx", |args| match args {
            [Arg::Int(_)] => made(around),
            _ => other(args),
        })
        .with("custom_fx_no_args", |args| match args {
            [] => made(around),
            _ => other(args),
        })
}
