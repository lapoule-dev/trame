//! A description in indented lines, for people.
//!
//! It is not a description that a program reads: it says what a search
//! wrote, a line for each field, the fields of a type under the field that
//! reads it.

use std::fmt::Write;

use trame_core::expr::{BinOp, Expr};
use trame_core::model::{Attr, Extent, Library, Number, Repeat, Size, Type, What};

use crate::moves::hex;

/// How deep types are told one inside the other.
const DEEPEST: usize = 64;

/// The first description of a library, in lines.
pub fn outline(library: &Library) -> String {
    let mut lines = String::new();
    if let Some(first) = library.roots.first() {
        fields(first, 0, &mut lines);
    }
    lines
}

/// A value that a tag is compared with: in hexadecimal past nine.
fn value(expr: &Expr) -> String {
    match expr {
        Expr::Int(value) if *value > 9 => format!("{value:#x}"),
        expr => expr.to_string(),
    }
}

/// An expression as a search writes it, without the brackets that its
/// writing for a program puts around every operation.
fn told(expr: &Expr) -> String {
    match expr {
        Expr::Binary(BinOp::Eq, left, right) => format!("{} == {}", told(left), value(right)),
        Expr::Binary(BinOp::Sub, left, right) if !matches!(**right, Expr::Binary(..)) => {
            format!("{} - {right}", told(left))
        }
        expr => expr.to_string(),
    }
}

/// How far a field goes, and how many times it is read.
fn reach(attr: &Attr) -> String {
    let size = match &attr.extent {
        Some(Extent::Sized {
            size: Size::ToEnd, ..
        }) => " [to the end]".to_string(),
        Some(Extent::Sized {
            size: Size::Bytes(size),
            ..
        }) => format!(" [{}]", told(size)),
        Some(Extent::Terminated(_)) => " [to a terminator]".to_string(),
        None => String::new(),
    };
    let repeat = match &attr.repeat {
        Some(Repeat::ToEnd) => ", repeated to the end".to_string(),
        Some(Repeat::Until(last)) => format!(", repeated until {}", told(last)),
        Some(Repeat::Times(times)) => format!(", repeated {} times", told(times)),
        Some(Repeat::Many { .. }) => ", repeated".to_string(),
        None => String::new(),
    };
    size + &repeat
}

/// What a field reads, when it is one line.
fn leaf(what: &What) -> String {
    match what {
        What::Magic(bytes) => format!("constant {}", hex(bytes)),
        What::Bytes => "bytes".into(),
        What::Number(Number::Exact(prim)) => prim.name().into(),
        What::Number(Number::Default { bytes, .. }) => format!("a number of {bytes} bytes"),
        What::Bits { width, .. } => format!("b{width}"),
        What::Str { .. } => "text".into(),
        What::Opaque => "bytes left unexplained".into(),
        _ => "something else".into(),
    }
}

/// The lines of what a field reads that is a type, under its own line.
fn under(ty: &Type, what: &What, indent: usize, lines: &mut String) -> bool {
    let What::User { path, .. } = what else {
        return false;
    };
    let nested = path
        .first()
        .and_then(|id| ty.types.iter().find(|one| one.id == *id));
    match nested {
        Some(_) if indent >= DEEPEST => {
            let _ = writeln!(lines, "{}...", "  ".repeat(indent));
        }
        Some(nested) => fields(nested, indent, lines),
        None => {}
    }
    true
}

fn fields(ty: &Type, indent: usize, lines: &mut String) {
    let pad = "  ".repeat(indent);
    for attr in &ty.seq {
        let name = attr.id.as_deref().unwrap_or("-");
        match &attr.what {
            What::User { .. } => {
                let _ = writeln!(lines, "{pad}{name}: structure{}", reach(attr));
                under(ty, &attr.what, indent + 1, lines);
            }
            What::Switch(switch) => {
                let on = told(&switch.on);
                let _ = writeln!(lines, "{pad}{name}: by {on}{}", reach(attr));
                for (key, what) in &switch.cases {
                    let key = key.as_ref().map_or_else(|| "else".to_string(), value);
                    match what {
                        What::User { .. } => {
                            let _ = writeln!(lines, "{pad}  {key}:");
                            under(ty, what, indent + 2, lines);
                        }
                        what => {
                            let _ = writeln!(lines, "{pad}  {key}: {}", leaf(what));
                        }
                    }
                }
            }
            what => {
                let _ = writeln!(lines, "{pad}{name}: {}{}", leaf(what), reach(attr));
            }
        }
    }
}
