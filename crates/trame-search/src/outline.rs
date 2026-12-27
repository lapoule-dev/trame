//! A description in indented lines, for people.
//!
//! It is not a description that a program reads: it says what a search
//! wrote, a line for each field, the fields of a type under the field that
//! reads it, with what its value has to be: `always 4`, `one of 1, 6, 17`,
//! `within 20 to 1500`. The outline of a candidate that is kept says more:
//! after a field that it makes a claim of, how many files and views show
//! it ([`Claim`]); after a leaf, what its views all show in the files seen,
//! which the description does not claim ([`crate::Always`]); and of a constant at an end of the file that it is
//! a signature, when the candidate claims it as one ([`Signed`]).

use std::fmt::Write;

use trame_core::expr::{BinOp, Expr};
use trame_core::model::{Attr, Extent, Library, Number, Repeat, Size, Type, What};

use crate::always::Always;
use crate::claim::Claim;
use crate::moves::hex;
use crate::shape::{Allowed, a_name, allowed, binary, has_room, literal, structure_of};

/// How deep types are told one inside the other.
const DEEPEST: usize = 64;

/// The ends of the file where a candidate claims a signature: a constant
/// that every file seen starts with at its first byte, or ends with at its
/// last.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Signed {
    pub start: bool,
    pub end: bool,
}

/// The first description of a library, in lines.
pub fn outline(library: &Library) -> String {
    outline_with(library, &[], &[], Signed::default())
}

/// The same, with what a candidate says beside its description: how many
/// files and views show each claim, and what the views of its leaves all
/// show, each at the end of the line of its field, and
/// `signature` in the place of `constant` for the constant that is read
/// first or last, when the candidate claims it as one.
pub fn outline_with(
    library: &Library,
    claims: &[Claim],
    always: &[Always],
    signed: Signed,
) -> String {
    let mut lines = String::new();
    if let Some(first) = library.roots.first() {
        let start = signed.start.then(|| edge(first, |seq| seq.first()));
        let end = signed.end.then(|| edge(first, |seq| seq.last()));
        let told = Told {
            claims,
            always,
            signatures: [start.flatten(), end.flatten()],
            types: first.id.clone(),
        };
        fields(first, 0, &told, &mut lines);
    }
    lines
}

/// The constant that a description reads first, or last, when a constant
/// is what it reads there: the first field of the first type, or of the
/// type that this field reads once, and so on.
fn edge<'a>(first: &'a Type, of: fn(&'a [Attr]) -> Option<&'a Attr>) -> Option<&'a Attr> {
    let mut ty = first;
    for _ in 0..DEEPEST {
        let attr = of(&ty.seq)?;
        match &attr.what {
            What::Magic(_) => return Some(attr),
            What::User { path, .. } if attr.repeat.is_none() => {
                let id = path.first()?;
                ty = ty.types.iter().find(|one| one.id == *id)?;
            }
            // A structure that is read many times, and what is neither a
            // constant nor one structure, is at no end of the file.
            What::User { .. }
            | What::Bytes
            | What::Str { .. }
            | What::Number(_)
            | What::Bits { .. }
            | What::Composite { .. }
            | What::TypeParam(_)
            | What::Switch(_)
            | What::Opaque
            | What::Text(_) => return None,
        }
    }
    None
}

/// What is told beside the description, and where the fields being told
/// are: the types that hold them, `first::nested`.
struct Told<'a> {
    claims: &'a [Claim],
    always: &'a [Always],
    /// The constants that are signatures: at the start, and at the end.
    signatures: [Option<&'a Attr>; 2],
    types: String,
}

impl Told<'_> {
    fn path(&self, attr: &Attr) -> String {
        format!("{}/{}", self.types, attr.id.as_deref().unwrap_or_default())
    }

    /// What the views of a leaf all show, in words: nothing for a field
    /// that is no such leaf.
    fn of(&self, attr: &Attr) -> String {
        let path = self.path(attr);
        let always = self.always.iter().find(|one| one.path == path);
        always.map(Always::words).unwrap_or_default()
    }

    /// How many files and views show what is claimed of a field, by the
    /// last claim that speaks of it: what the field is now was said by it.
    /// Nothing for a field that nothing is claimed of.
    fn support(&self, attr: &Attr) -> String {
        let path = self.path(attr);
        let claim = self.claims.iter().rev().find(|one| one.field == path);
        claim.map_or_else(String::new, |claim| {
            format!(
                " ({}, {})",
                many(claim.files, "file"),
                many(claim.views, "view")
            )
        })
    }

    /// What a constant is called: a signature, when it is one.
    fn constant(&self, attr: &Attr) -> &'static str {
        let signatures = self.signatures.iter().flatten();
        match signatures.into_iter().any(|one| std::ptr::eq(*one, attr)) {
            true => "signature",
            false => "constant",
        }
    }
}

/// So many things, in words.
fn many(count: usize, of: &str) -> String {
    match count {
        1 => format!("1 {of}"),
        _ => format!("{count} {of}s"),
    }
}

/// A value that a tag is compared with: in hexadecimal past nine.
fn value(expr: &Expr) -> String {
    match literal(expr) {
        Some(value) if value > 9 => format!("{value:#x}"),
        Some(_) | None => expr.to_string(),
    }
}

/// An expression as a search writes it, without the brackets that its
/// writing for a program puts around every operation. An expression that
/// a search does not write is told as a program reads it.
pub(crate) fn told(expr: &Expr) -> String {
    match binary(expr) {
        Some((BinOp::Eq, left, right)) => format!("{} == {}", told(left), value(right)),
        Some((BinOp::Sub, left, right)) if binary(right).is_none() => {
            format!("{} - {right}", told(left))
        }
        // What is left of a size, less a part that is worked out.
        Some((BinOp::Sub, left, right)) => {
            format!("{} - ({})", told(left), told(right))
        }
        // So many times a field.
        Some((BinOp::Mul, left, right)) if literal(left).is_some() && a_name(right).is_some() => {
            format!("{left} * {right}")
        }
        Some((
            BinOp::Mul
            | BinOp::Add
            | BinOp::Div
            | BinOp::Rem
            | BinOp::Shl
            | BinOp::Shr
            | BinOp::BitAnd
            | BinOp::BitOr
            | BinOp::BitXor
            | BinOp::Ne
            | BinOp::Lt
            | BinOp::Le
            | BinOp::Gt
            | BinOp::Ge
            | BinOp::And
            | BinOp::Or,
            _,
            _,
        ))
        | None => expr.to_string(),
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
        What::Bits { width, .. } => format!("{width} bits"),
        What::Str { .. } => "text".into(),
        What::Opaque => "bytes left unexplained".into(),
        // What a search does not write, and what takes more than a line.
        What::User { .. } => "structure".into(),
        What::Switch(_) => "by a value".into(),
        What::Composite { .. } => "a composite".into(),
        What::TypeParam(_) => "a type that the use gives".into(),
        What::Text(_) => "text of a syntax".into(),
    }
}

/// The lines of what a field reads that is a type, under its own line.
fn under(ty: &Type, what: &What, indent: usize, told: &Told, lines: &mut String) -> bool {
    let Some(path) = structure_of(what) else {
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
                claims: told.claims,
                always: told.always,
                signatures: told.signatures,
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
        let support = told.support(attr);
        match &attr.what {
            What::User { .. } => {
                let _ = writeln!(lines, "{pad}{name}: structure{}{support}", reach(attr));
                under(ty, &attr.what, indent + 1, told, lines);
            }
            What::Switch(switch) => {
                let on = self::told(&switch.on);
                let _ = writeln!(lines, "{pad}{name}: by {on}{}{support}", reach(attr));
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
                        what @ (What::Magic(_)
                        | What::Str { .. }
                        | What::Number(_)
                        | What::Bits { .. }
                        | What::Composite { .. }
                        | What::TypeParam(_)
                        | What::Switch(_)
                        | What::Opaque
                        | What::Text(_)) => {
                            let _ = writeln!(lines, "{pad}  {key}: {}", leaf(what));
                        }
                    }
                }
            }
            What::Bytes => {
                let (reach, of) = (reach(attr), told.of(attr));
                let _ = writeln!(lines, "{pad}{name}: bytes{reach}{support}{of}");
            }
            What::Magic(bytes) => {
                let constant = told.constant(attr);
                let _ = writeln!(lines, "{pad}{name}: {constant} {}{support}", hex(bytes));
            }
            what @ (What::Str { .. }
            | What::Number(_)
            | What::Bits { .. }
            | What::Composite { .. }
            | What::TypeParam(_)
            | What::Opaque
            | What::Text(_)) => {
                let (leaf, reach, given) = (leaf(what), reach(attr), given(attr));
                let of = told.of(attr);
                let _ = writeln!(lines, "{pad}{name}: {leaf}{reach}{given}{support}{of}");
            }
        }
    }
}

/// What a field has to be worth, in words: one of some values, a value
/// between two others, the size of its stream, less a constant or plus one,
/// or an expression.
fn given(attr: &Attr) -> String {
    match allowed(attr) {
        Some(Allowed::Listed(values)) => {
            let values: Vec<String> = values.iter().map(u64::to_string).collect();
            return format!(", one of {}", values.join(", "));
        }
        Some(Allowed::Within(least, most)) => return format!(", within {least} to {most}"),
        None => {}
    }
    let Some(equal) = attr.valid.as_ref().and_then(|valid| valid.eq.as_ref()) else {
        return String::new();
    };
    let size = crate::shape::size();
    if *equal == size {
        return ", the size of its stream".into();
    }
    match binary(equal).filter(|(_, all, _)| **all == size) {
        Some((BinOp::Sub, _, less)) => format!(", the size of its stream less {less}"),
        Some((BinOp::Add, _, more)) => format!(", the size of its stream plus {more}"),
        Some((
            BinOp::Mul
            | BinOp::Div
            | BinOp::Rem
            | BinOp::Shl
            | BinOp::Shr
            | BinOp::BitAnd
            | BinOp::BitOr
            | BinOp::BitXor
            | BinOp::Eq
            | BinOp::Ne
            | BinOp::Lt
            | BinOp::Le
            | BinOp::Gt
            | BinOp::Ge
            | BinOp::And
            | BinOp::Or,
            _,
            _,
        ))
        | None => format!(", always {}", told(equal)),
    }
}

#[cfg(test)]
mod tests {
    use trame_core::expr::parse;
    use trame_core::model::Switch;
    use trame_core::prim::Prim;

    use super::*;
    use crate::moves::Kind;
    use crate::shape::{self, Parts, bytes, constant, to_end, when_room};

    #[test]
    fn a_constant_at_an_end_is_called_a_signature_when_it_is_claimed_as_one() {
        // A constant, bytes, a constant, bytes that are a structure of
        // their own, which ends with a constant.
        let inner = Parts {
            seq: vec![to_end(), constant(b"yz")],
            types: Vec::new(),
        };
        let last = Attr {
            what: shape::user("t3"),
            ..to_end()
        };
        let parts = Parts {
            seq: vec![constant(b"ab"), bytes(2), constant(b"mn"), last],
            types: vec![shape::ty("t3", inner)],
        };
        let mut library = Library::alone(shape::ty("null", parts));
        shape::name(&mut library).unwrap();
        let lines = |start: &str, end: &str| {
            let lines = [
                &format!("f0: {start} 61 62"),
                "f1: bytes [2]",
                "f2: constant 6d 6e",
                "f3: structure [to the end]",
                "  f0: bytes [to the end]",
                &format!("  f1: {end} 79 7a"),
                "",
            ];
            lines.join("\n")
        };
        let said = |start: bool, end: bool| outline_with(&library, &[], &[], Signed { start, end });
        assert_eq!(said(false, false), lines("constant", "constant"));
        assert_eq!(said(true, false), lines("signature", "constant"));
        assert_eq!(said(false, true), lines("constant", "signature"));
        assert_eq!(said(true, true), lines("signature", "signature"));
        assert_eq!(outline(&library), lines("constant", "constant"));
        // A structure that is read many times has no end of the file.
        let Some(root) = library.roots.first_mut() else {
            panic!("no type");
        };
        root.seq[3].repeat = Some(Repeat::ToEnd);
        let many = outline_with(
            &library,
            &[],
            &[],
            Signed {
                start: true,
                end: true,
            },
        );
        assert!(
            many.contains("f0: signature 61 62\n") && many.contains("  f1: constant 79 7a\n"),
            "{many}"
        );
    }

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
        shape::name(&mut library).unwrap();
        let always = |path: &str, bytes: Option<&str>, starts: Option<&str>| Always {
            path: path.into(),
            views: 2,
            files: 2,
            bytes: bytes.map(str::to_string),
            starts_with: starts.map(str::to_string),
            ends_with: None,
            worth: None,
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
        let said = outline_with(&library, &[], &told, Signed::default());
        assert_eq!(said, lines.join("\n"));
        // The constant is no signature, whatever the candidate claims: it
        // is not what the description reads first, nor last.
        let both = Signed {
            start: true,
            end: true,
        };
        assert_eq!(outline_with(&library, &[], &told, both), said);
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

    #[test]
    fn each_thing_that_a_field_reads_has_its_words() {
        use trame_core::hash::Hash;
        use trame_core::model::Text;
        use trame_core::prim::{Kind, Prim};
        let one = Prim::from_name("u1").unwrap();
        let read_by = What::Switch(Switch {
            on: Expr::Int(0),
            cases: Vec::new(),
        });
        let composite = What::Composite {
            hash: Hash::of(b"composite"),
            args: Vec::new(),
            types: Vec::new(),
        };
        let text = What::Str {
            encoding: None,
            zero_ended: false,
        };
        let default = Number::Default {
            kind: Kind::Unsigned,
            bytes: 2,
        };
        let bits = What::Bits {
            width: 3,
            order: None,
        };
        let all = [
            (What::Magic(b"ab".to_vec()), "constant 61 62"),
            (What::Bytes, "bytes"),
            (text, "text"),
            (What::Number(Number::Exact(one)), "u1"),
            (What::Number(default), "a number of 2 bytes"),
            (bits, "3 bits"),
            (shape::user("t"), "structure"),
            (composite, "a composite"),
            (What::TypeParam("t".into()), "a type that the use gives"),
            (read_by, "by a value"),
            (What::Opaque, "bytes left unexplained"),
            (
                What::Text(Text::Ahead(Box::new(What::Bytes))),
                "text of a syntax",
            ),
        ];
        for (what, words) in all {
            assert_eq!(leaf(&what), words);
        }
    }

    #[test]
    fn what_a_field_has_to_be_worth_is_told_with_what_shows_it() {
        // Bits, two numbers, records of a tag and of bytes, and a constant.
        let u1 = || shape::number(Prim::from_name("u1").unwrap());
        let record = Parts {
            seq: vec![shape::one_of(u1(), &[1, 6, 17]), bytes(4)],
            types: Vec::new(),
        };
        let records = Attr {
            what: shape::user("t"),
            repeat: Some(Repeat::ToEnd),
            ..Attr::new(What::Bytes)
        };
        let u2 = shape::number(Prim::from_name("u2be").unwrap());
        let parts = Parts {
            seq: vec![
                shape::given(shape::bits(4), Expr::Int(4)),
                shape::bits(4),
                shape::within(u2, 20, 1500),
                records,
                constant(b"ab"),
            ],
            types: vec![shape::ty("t", record)],
        };
        let mut library = Library::alone(shape::ty("null", parts));
        shape::name(&mut library).unwrap();
        let claim = |field: &str, files: usize, views: usize| Claim {
            kind: Kind::Constant,
            field: field.into(),
            words: String::new(),
            files,
            views,
            determined_bits_a_file: 0.0,
            share: 1.0,
            place: shape::Place::default(),
        };
        // Two claims of one field: the last is what the field is now.
        let claims = [
            claim("null/f0", 48, 48),
            claim("null/f2", 7, 7),
            claim("null/f2", 1, 1),
            claim("null/f3", 48, 50),
            claim("null::t3/f0", 40, 812),
            claim("null/f4", 47, 47),
        ];
        let lines = [
            "f0: 4 bits, always 4 (48 files, 48 views)",
            "f1: 4 bits",
            "f2: u2be, within 20 to 1500 (1 file, 1 view)",
            "f3: structure, repeated to the end (48 files, 50 views)",
            "  f0: u1, one of 1, 6, 17 (40 files, 812 views)",
            "  f1: bytes [4]",
            "f4: constant 61 62 (47 files, 47 views)",
            "",
        ];
        let said = outline_with(&library, &claims, &[], Signed::default());
        assert_eq!(said, lines.join("\n"));
        // Of the description alone, the words and not what shows them.
        let plain: Vec<&str> = lines
            .iter()
            .map(|line| line.split_once(" (").map_or(*line, |(words, _)| words))
            .collect();
        assert_eq!(outline(&library), plain.join("\n"));
    }
}
