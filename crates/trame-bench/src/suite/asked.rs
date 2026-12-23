//! The question asked of the engines: whether two values of the first
//! structure are equal.
//!
//! An engine works a computed value out only where it is used, so the
//! description is lowered again with something that uses it: a field of no
//! byte when the two sides are equal, and of a negative length, which is no
//! match, when they are not. The bytes then match when the answer is yes.
//!
//! The question is for the first structure alone, and it must not change
//! what the description says. There are two places for the field, and
//! [`ways`] gives them in the order they are tried:
//!
//! - **Around the description** ([`around`]). The description is left as it
//!   is, and one more reads it: the first structure, then the field, where
//!   every name of the question is written as a member of that structure
//!   ([`from_outside`]). Read so, the first type is what it was: `_root` is
//!   its outermost structure, which has no parent, a type has the name and
//!   the size it had, and a cast is to the type that is read.
//! - **At the end of the first type** ([`within`]), when the lowering
//!   refuses the first way. A value that a structure gives to another is
//!   worked out whether it is used or not, and the lowering refuses there
//!   what it takes where the value is used, as a division that may be by
//!   zero. One more field changes the type: its size is no longer known
//!   before it is read, which the lowering then refuses to give, and every
//!   structure of the type reads the field, each asking of itself. So this
//!   way is left out when the first type is read again, by itself or by a
//!   description it imports.

use trame_core::expr::{BinOp, Expr};
use trame_core::model::deps::Deps;
use trame_core::model::tree::Tree;
use trame_core::model::{Attr, Extent, Library, Size, Type, What};
use trame_core::prim::Prim;

/// The field of the description around that holds the first structure. No
/// description can write it, so no name of a specification is this one.
const FIRST: &str = "the first";

/// What the description around is called, after the first. No description
/// can write it either: it is the name of no type.
const ASKED: &str = ", asked";

/// The libraries that read the first description and match only when the
/// two values are equal in its first structure, in the order they are to
/// be tried: the next one is for when the lowering refuses the one before.
pub fn ways(library: &Library, actual: Expr, expected: Expr) -> Vec<Library> {
    let equal = Expr::Binary(BinOp::Eq, Box::new(actual), Box::new(expected));
    let tree = Tree::new(library);
    let mut ways = vec![around(library, from_outside(&tree, &equal))];
    if !Deps::of(&tree).reachable(0).contains(&0) {
        ways.push(within(library, equal));
    }
    ways
}

/// A field of no byte when this holds, and of a negative length when it
/// does not.
fn check(holds: Expr) -> Attr {
    let (yes, no) = (Expr::Int(0), Expr::Int(-1));
    let size = Expr::Ternary(Box::new(holds), Box::new(yes), Box::new(no));
    let mut field = Attr::new(What::Bytes);
    field.extent = Some(Extent::Sized {
        size: Size::Bytes(size),
        terminator: None,
        pad_right: None,
    });
    field
}

/// The description with the question at the end of its first type.
fn within(library: &Library, holds: Expr) -> Library {
    let mut asked = library.clone();
    asked.roots[0].seq.push(check(holds));
    asked
}

/// The description as it is, read by one more that comes first: that one
/// reads the first structure and asks. `holds` is written from there.
fn around(library: &Library, holds: Expr) -> Library {
    let first = &library.roots[0];
    let it = Attr {
        id: Some(FIRST.into()),
        ..Attr::new(What::User {
            path: vec![first.id.clone()],
            args: Vec::new(),
        })
    };
    let asks = Type {
        id: format!("{}{ASKED}", first.id),
        seq: vec![it, check(holds)],
        ..Type::default()
    };
    let moved = |imports: &Vec<usize>| imports.iter().map(|file| file + 1).collect::<Vec<_>>();
    // What the first description names, the one around names too: the
    // first, then what it imports.
    let mut known = vec![1];
    known.extend(library.imports.first().map(moved).unwrap_or_default());
    let mut asked = Library {
        roots: vec![asks],
        imports: vec![known],
    };
    asked.roots.extend(library.roots.iter().cloned());
    asked.imports.extend(library.imports.iter().map(moved));
    asked
}

/// An expression of the first structure, as the description around writes
/// it. A name is a member of the first structure, `_root` and `_parent` as
/// any other: what they are there is for that structure to say. `_io`
/// stays: the first structure is read from the stream of the description
/// around, which it leaves where its own sequence ends. An enum or a type
/// is named from the root of its description, as the first type found it:
/// around, a bare name would be looked for elsewhere.
///
/// It goes as deep as the expression, which is as deep as the parser of
/// expressions reads and no deeper.
fn from_outside(tree: &Tree, expr: &Expr) -> Expr {
    let again = |expr: &Expr| from_outside(tree, expr);
    let boxed = |expr: &Expr| Box::new(again(expr));
    let all = |list: &[Expr]| list.iter().map(again).collect::<Vec<_>>();
    let first = Expr::Name(FIRST.into());
    match expr {
        Expr::Int(_) | Expr::Float(_) | Expr::Str(_) | Expr::Bool(_) => expr.clone(),
        Expr::Name(name) if name == "_io" => expr.clone(),
        Expr::Name(name) => Expr::Member(Box::new(first), name.clone()),
        Expr::EnumLit { path, label } => Expr::EnumLit {
            path: whole_enum(tree, path).unwrap_or_else(|| path.clone()),
            label: label.clone(),
        },
        Expr::Array(items) => Expr::Array(all(items)),
        Expr::Unary(op, inner) => Expr::Unary(*op, boxed(inner)),
        Expr::Binary(op, a, b) => Expr::Binary(*op, boxed(a), boxed(b)),
        Expr::Ternary(cond, a, b) => Expr::Ternary(boxed(cond), boxed(a), boxed(b)),
        Expr::Member(base, name) => Expr::Member(boxed(base), name.clone()),
        Expr::Call(base, name, args) => Expr::Call(boxed(base), name.clone(), all(args)),
        Expr::Index(base, index) => Expr::Index(boxed(base), boxed(index)),
        Expr::Cast(base, ty) => Expr::Cast(boxed(base), whole_type(tree, ty)),
        Expr::SizeOf { ty, bits } => Expr::SizeOf {
            ty: whole_type(tree, ty),
            bits: *bits,
        },
        Expr::Interp(parts) => Expr::Interp(all(parts)),
    }
}

/// The name of a type from the root of its description, when the first
/// type finds a type of this name. Any other name stays: one of the
/// language, which is what it says whatever types there are, or of nothing.
fn whole_type(tree: &Tree, written: &str) -> String {
    let path: Vec<String> = written.split("::").map(str::to_string).collect();
    match tree.find_type(0, &path) {
        Some(found) if !of_the_language(written) => tree.path(found),
        _ => written.to_string(),
    }
}

/// Whether a cast names something of the language: a number, bits, an
/// array, or one of its words.
fn of_the_language(written: &str) -> bool {
    let number = |order: &str| Prim::from_name(&format!("{written}{order}")).is_some();
    let bits = written.strip_prefix('b').is_some_and(|rest| {
        let order = rest.strip_suffix("le").or(rest.strip_suffix("be"));
        order.unwrap_or(rest).parse::<u64>().is_ok()
    });
    let word = matches!(written, "str" | "bool" | "bytes" | "struct" | "io" | "any");
    number("") || number("le") || bits || word || written.ends_with("[]")
}

/// The name of an enum from the root of its description, when the first
/// type finds an enum of this name.
fn whole_enum(tree: &Tree, path: &[String]) -> Option<Vec<String>> {
    let (name, types) = path.split_last()?;
    // A bare name is an enum of the first type: nothing is around it.
    let holder = match types {
        [] => 0,
        types => tree.find_type(0, types)?,
    };
    let enums = &tree.nodes()[holder].ty.enums;
    enums.iter().find(|one| one.id == *name)?;
    let mut whole: Vec<String> = tree.path(holder).split("::").map(str::to_string).collect();
    whole.push(name.clone());
    Some(whole)
}
