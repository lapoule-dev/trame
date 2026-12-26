//! A description in indented lines, for people.
//!
//! It is not a description that a program reads: it says what a search
//! wrote, a line for each field, the fields of a type under the field that
//! reads it. The outline of a candidate that is kept says more: after a
//! leaf of plain bytes, what its views all show in the files seen, which
//! the description does not claim ([`crate::Always`]).

use std::fmt::Write;

use trame_core::expr::{BinOp, Expr};
use trame_core::model::{Attr, Extent, Library, Number, Repeat, Size, Type, What};

use crate::always::Always;
use crate::moves::hex;
use crate::shape::has_room;

/// How deep types are told one inside the other.
const DEEPEST: usize = 64;

/// The first description of a library, in lines.
pub fn outline(library: &Library) -> String {
    outline_with(library, &[])
}

/// The same, with what the views of its leaves of plain bytes all show:
/// each is told at the end of the line of its leaf.
pub fn outline_with(library: &Library, always: &[Always]) -> String {
    let mut lines = String::new();
    if let Some(first) = library.roots.first() {
        let told = Told {
            always,
            types: first.id.clone(),
        };
        fields(first, 0, &told, &mut lines);
    }
    lines
}

/// What is told beside the description, and where the fields being told
/// are: the types that hold them, `first::nested`.
struct Told<'a> {
    always: &'a [Always],
    types: String,
}

impl Told<'_> {
    /// What the views of a leaf all show, in words: nothing for a field
    /// that is no such leaf.
    fn of(&self, attr: &Attr) -> String {
        let name = attr.id.as_deref().unwrap_or_default();
        let path = format!("{}/{name}", self.types);
        let always = self.always.iter().find(|one| one.path == path);
        always.map(Always::words).unwrap_or_default()
    }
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

/// How far a field goes, how many times it is read, and when it is there.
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
    let cond = match &attr.cond {
        Some(_) if has_room(attr) => ", when there is room".to_string(),
        Some(cond) => format!(", if {}", told(cond)),
        None => String::new(),
    };
    size + &repeat + &cond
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
fn under(ty: &Type, what: &What, indent: usize, told: &Told, lines: &mut String) -> bool {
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
        Some(nested) => {
            let told = Told {
                always: told.always,
                types: format!("{}::{}", told.types, nested.id),
            };
            fields(nested, indent, &told, lines);
        }
        None => {}
    }
    true
}

fn fields(ty: &Type, indent: usize, told: &Told, lines: &mut String) {
    let pad = "  ".repeat(indent);
    for attr in &ty.seq {
        let name = attr.id.as_deref().unwrap_or("-");
        match &attr.what {
            What::User { .. } => {
                let _ = writeln!(lines, "{pad}{name}: structure{}", reach(attr));
                under(ty, &attr.what, indent + 1, told, lines);
            }
            What::Switch(switch) => {
                let on = self::told(&switch.on);
                let _ = writeln!(lines, "{pad}{name}: by {on}{}", reach(attr));
                for (key, what) in &switch.cases {
                    let key = key.as_ref().map_or_else(|| "else".to_string(), value);
                    match what {
                        What::User { .. } => {
                            let _ = writeln!(lines, "{pad}  {key}:");
                            under(ty, what, indent + 2, told, lines);
                        }
                        // The leaf of the field is what it reads when no
                        // case is taken.
                        What::Bytes => {
                            let _ = writeln!(lines, "{pad}  {key}: bytes{}", told.of(attr));
                        }
                        what => {
                            let _ = writeln!(lines, "{pad}  {key}: {}", leaf(what));
                        }
                    }
                }
            }
            What::Bytes => {
                let _ = writeln!(lines, "{pad}{name}: bytes{}{}", reach(attr), told.of(attr));
            }
            what => {
                let _ = writeln!(lines, "{pad}{name}: {}{}", leaf(what), reach(attr));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use trame_core::expr::parse;
    use trame_core::model::Switch;

    use super::*;
    use crate::shape::{self, Parts, bytes, constant, to_end, when_room};

    #[test]
    fn what_the_views_of_a_leaf_all_show_is_told_on_its_line() {
        // Bytes of a size, a constant, a body that depends on a tag, and
        // bytes to the end.
        let case = (Some(Expr::Int(7)), shape::user("t2_7"));
        let body = Attr {
            what: What::Switch(Switch {
                on: Expr::Name("tag".into()),
                cases: vec![case, (None, What::Bytes)],
            }),
            ..to_end()
        };
        let inner = Parts {
            seq: vec![bytes(2), to_end()],
            types: Vec::new(),
        };
        let parts = Parts {
            seq: vec![when_room(bytes(3), 3), constant(b"ab"), body],
            types: vec![shape::ty("t2_7", inner)],
        };
        let mut library = Library::alone(shape::ty("null", parts));
        shape::name(&mut library);
        let always = |path: &str, bytes: Option<&str>, starts: Option<&str>| Always {
            path: path.into(),
            views: 2,
            files: 2,
            bytes: bytes.map(str::to_string),
            starts_with: starts.map(str::to_string),
            ends_with: None,
        };
        let told = [
            always("null/f0", Some("01 02 03"), None),
            always("null/f2", None, Some("ff")),
            always("null::t2_7/f1", None, Some("ee")),
            // A field that is no leaf of plain bytes, and one that is in
            // no type of the description: nothing is told of them.
            always("null/f1", Some("61 62"), None),
            always("other/f0", Some("00"), None),
            always("null::t2_7::t0/f0", Some("00"), None),
        ];
        let lines = [
            "f0: bytes [3], when there is room, always 01 02 03",
            "f1: constant 61 62",
            "f2: by tag [to the end]",
            "  7:",
            "    f0: bytes [2]",
            "    f1: bytes [to the end], always starts with ee",
            "  else: bytes, always starts with ff",
            "",
        ];
        assert_eq!(outline_with(&library, &told), lines.join("\n"));
        // Without them, the outline is that of the description alone.
        let plain = lines.join("\n").replace(", always 01 02 03", "");
        let plain = plain.replace(", always starts with ee", "");
        assert_eq!(
            outline(&library),
            plain.replace(", always starts with ff", "")
        );
    }

    #[test]
    fn a_condition_is_told_in_words_when_it_is_room_and_as_it_is_written_otherwise() {
        let room = when_room(bytes(8), 8);
        assert_eq!(reach(&room), " [8], when there is room");
        let other = Attr {
            cond: parse("_io.size - _io.pos >= 7").ok(),
            ..bytes(8)
        };
        assert_eq!(reach(&other), " [8], if ((_io.size - _io.pos) >= 7)");
        assert_eq!(reach(&bytes(8)), " [8]");
    }
}
