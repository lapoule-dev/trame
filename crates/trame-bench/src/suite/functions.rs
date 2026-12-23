//! The functions that descriptions of the suite name in `process` and do
//! not define. Each language Kaitai writes parsers in has its own beside
//! its specifications; these are written from what the specifications
//! expect, and give trame's parsers what those of Kaitai are given.
//!
//! The types that descriptions name and do not define are others of the
//! suite, which Kaitai writes parsers of apart: they are read by those of
//! trame.

use trame_cli::{Arg, Engine, Function, Functions, Parser};
use trame_core::model::Library;
use trame_core::model::tree::Tree;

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

/// All of them, and what reads each type that a description names and does
/// not define: the parser, for this engine, of the description that `find`
/// gives for its name, which is given the same. A type for which there is
/// none, or that is asked for to read itself, is left out.
pub fn with_types(
    library: &Library,
    engine: Engine,
    find: &dyn Fn(&str) -> Option<Library>,
) -> Functions {
    typed(library, engine, find, &mut Vec::new())
}

/// `asking` holds the names that led to this description.
fn typed(
    library: &Library,
    engine: Engine,
    find: &dyn Fn(&str) -> Option<Library>,
    asking: &mut Vec<String>,
) -> Functions {
    let mut given = functions();
    let defined = Tree::new(library).nodes().len();
    let tree = Tree::with_opaque(library);
    for at in defined..tree.nodes().len() {
        let name = tree.path(at);
        if asking.contains(&name) {
            continue;
        }
        let Some(other) = find(&name) else { continue };
        asking.push(name.clone());
        let inside = typed(&other, engine, find, asking);
        asking.pop();
        if let Ok(read) = Parser::type_of(&other, engine, &inside) {
            given = given.with_type(&name, read);
        }
    }
    given
}
