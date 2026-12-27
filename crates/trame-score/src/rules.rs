//! What the scorer does with each thing that a description says: a rule, an
//! argument that it says nothing to the decoder, or no score at all.
//!
//! A description that says something for which nothing is written here has
//! no score: [`Unscored`] names what, and the field where it stands. It is
//! not an impossible description ([`Impossible`](crate::Impossible)), and
//! it is not a bad score: the scorer stops, and so does a search.
//!
//! The decoder runs the description as a reader does. What a reader has
//! when it evaluates an expression, the decoder has too: the values decoded
//! before, the length of the file, which is paid first, and where it is in
//! it. An expression that the run evaluates before it reads what depends on
//! it is therefore **known**: nothing is paid for it.
//!
//! # What a type says
//!
//! | What is said | What is done | Why |
//! |---|---|---|
//! | its name, the names of its fields, `doc` | nothing | a name says nothing of the bytes |
//! | evidence | nothing | it is about the search, not about the bytes |
//! | an enum, and its name on a field | nothing | it names values, and the run refuses none for it |
//! | imports, `ks-opaque-types` | nothing | they say where types are found |
//! | a type that nothing reaches from the first | nothing | no run reads it |
//! | byte order, bit order | rule | they are how a number is read: its value is paid, [`code::Whole`](crate::code::Whole) |
//! | a byte order that a value chooses | rule | known: the run chose it from values decoded before |
//! | a parameter, and its type | rule | known: the structure above handed it |
//! | a type parameter | rule | the type handed says what is read |
//!
//! # What a field says
//!
//! | What is said | What is done | Why |
//! |---|---|---|
//! | `contents` | rule: free | the run refuses other bytes |
//! | `contents` as a case of a `switch-on` | **no score** | the plan has one field for all the cases that are bytes, and nothing says which case a leaf is |
//! | a number, of bytes or of bits, a float | rule | paid by the coder of its field for its width; a float is the pattern of its bits, and every pattern is one that the run takes |
//! | bytes of a size, or to the end of the stream | rule | the size is known, and so is the end: each byte is paid by the coder of the field |
//! | a structure, a composite | rule | its fields pay; what it does not read of its size is paid as the bytes that no leaf paid |
//! | `switch-on` and its cases | rule | known: the decoder takes the case that the run took |
//! | `if` | rule | known |
//! | `repeat: expr`, `repeat: eos`, `repeat: until` | rule | the count is known, the end of the stream is, and the condition is one of the element decoded |
//! | `parent` | rule | known |
//! | `valid` that is an equality with what is known when the field is read | rule: free | the run refuses another value: see below |
//! | bytes that nothing explains (`-opaque`) | rule | it says that nothing is said: bytes |
//! | `valid` that is an equality with anything else, or of a float | **no score** | |
//! | `valid`: `min`, `max`, `any-of`, `expr`, `in-enum` | **no score** | |
//! | `valid` on a structure, on a `switch-on`, on numbers read in a row | **no score** | |
//! | text (`type: str`, `strz`), in any encoding | **no score** | |
//! | a terminator, a size with a terminator, a size with padding | **no score** | |
//! | `repeat` as many as are there | **no score** | |
//! | `process`, layers, joined streams | **no score** | |
//! | a relation: a length, a count, an offset, a checksum | **no score** | |
//! | pieces of text: a run, a choice, what is ahead, what is not there | **no score** | |
//! | a meaning | **no score** | |
//! | a type that the description does not define | **no score** | |
//!
//! # What an instance says
//!
//! | What is said | What is done | Why |
//! |---|---|---|
//! | a value, and its condition | rule: nothing | known: it is worked out from what was decoded |
//! | an instance that is read: `pos`, `io` | **no score** | |
//!
//! # A value that an equality gives
//!
//! A field whose `valid` is an equality is free when the decoder can work
//! the value out before it reads the field, and when the value is its
//! bytes: a whole number, bits, or bytes of a size. The expression is then
//! made of literals, of the fields read before it in the same sequence, of
//! `_io.size`, of `_io.pos`, which is where the run is when it checks the
//! value, after the field, and of arithmetic on them: the nodes `Int`,
//! `Float`, `Str`, `Bool`, `EnumLit`, `Name`, `Member`, `Array`, `Unary`
//! and `Binary`. With any other node (`Ternary`, `Call`, `Index`, `Cast`,
//! `SizeOf`, `Interp`), or another name, there is no score.
//!
//! A float is not its value: `0.0` and `-0.0` are equal and are two
//! patterns of bits.
//!
//! # An expression anywhere else
//!
//! In a size, a count, the condition of a repeat, `if`, `switch-on` and
//! its cases, the byte order that a value chooses, the value of an instance
//! and its condition, a parameter handed and `parent`, every node is known
//! as the run evaluates it, and nothing is paid for it.

use std::collections::{HashMap, HashSet};
use std::fmt;

use serde::Serialize;
use trame_core::expr::Expr;
use trame_core::lower::{Lowered, Reading};
use trame_core::model::deps::Deps;
use trame_core::model::tree::Tree;
use trame_core::model::{
    Attr, Codec, Coding, Endian, Extent, InstanceBody, Library, Number, Process, Quantity, Repeat,
    Size, Text, Type, ValueType, What,
};
use trame_core::prim::Kind as NumberKind;

use crate::Impossible;

/// Why a description has no score whatever the files: it says something
/// that the scorer has no rule for.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Unscored {
    /// What has no rule.
    pub construct: String,
    /// Where it stands: the type and the field, `first::nested/name`, or
    /// the type alone.
    pub at: String,
}

impl fmt::Display for Unscored {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let Unscored { construct, at } = self;
        write!(f, "the scorer has no rule for {construct}, in {at}")
    }
}

impl std::error::Error for Unscored {}

/// Why a description has no score on files.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub enum NoScore {
    /// It says something that the scorer has no rule for: so it is
    /// whatever the files.
    Unscored(Unscored),
    /// It is not possible on the files seen.
    Impossible(Impossible),
}

impl fmt::Display for NoScore {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            NoScore::Unscored(why) => why.fmt(f),
            NoScore::Impossible(why) => why.fmt(f),
        }
    }
}

impl std::error::Error for NoScore {}

impl From<Unscored> for NoScore {
    fn from(why: Unscored) -> NoScore {
        NoScore::Unscored(why)
    }
}

impl From<Impossible> for NoScore {
    fn from(why: Impossible) -> NoScore {
        NoScore::Impossible(why)
    }
}

impl NoScore {
    /// Why the description is not possible on the files, when that is why
    /// it has no score.
    pub fn impossible(&self) -> Option<&Impossible> {
        match self {
            NoScore::Impossible(why) => Some(why),
            NoScore::Unscored(_) => None,
        }
    }

    /// What the scorer has no rule for, when that is why there is no score.
    pub fn unscored(&self) -> Option<&Unscored> {
        match self {
            NoScore::Unscored(why) => Some(why),
            NoScore::Impossible(_) => None,
        }
    }
}

fn no(construct: impl Into<String>, at: &str) -> Unscored {
    Unscored {
        construct: construct.into(),
        at: at.to_string(),
    }
}

/// What a field of a plan pays.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Pay {
    /// What it reads, by the coder of its field.
    Read,
    /// Nothing: the description fixes its bytes, or gives its value.
    Fixed,
}

/// What a description says, once every thing it says has a rule.
pub(crate) struct Said<'a> {
    /// The attributes, by the path of their fields in a plan:
    /// `first::nested/name`.
    places: HashMap<String, &'a Attr>,
    /// The instances that are computed, by the same path.
    computed: HashSet<String>,
}

/// Whether everything that a description says has a rule. It reads no file.
pub fn ruled(library: &Library) -> Result<(), Unscored> {
    let said = Said::of(library)?;
    match trame_cli::Parser::new(library, trame_cli::Engine::Reference) {
        Ok(parser) => said.rules(parser.lowered()).map(drop),
        // A description without a parser is not possible, and that is said
        // when it is scored.
        Err(_) => Ok(()),
    }
}

/// What each field of the plan of a description pays.
pub(crate) fn rules(library: &Library, lowered: &Lowered) -> Result<Vec<Pay>, Unscored> {
    Said::of(library)?.rules(lowered)
}

/// The name of a node of an expression.
fn node(expr: &Expr) -> &'static str {
    match expr {
        Expr::Int(_) => "an integer",
        Expr::Float(_) => "a float",
        Expr::Str(_) => "a text",
        Expr::Bool(_) => "a truth",
        Expr::Name(_) => "a name",
        Expr::EnumLit { .. } => "a label of an enum",
        Expr::Array(_) => "a list",
        Expr::Unary(..) => "an operator on one value",
        Expr::Binary(..) => "an operator on two values",
        Expr::Ternary(..) => "a choice (`?:`)",
        Expr::Member(..) => "a name after a dot",
        Expr::Call(..) => "a method",
        Expr::Index(..) => "an element of a list",
        Expr::Cast(..) => "a cast",
        Expr::SizeOf { .. } => "the size of a type",
        Expr::Interp(_) => "a text with values in it",
    }
}

/// The path of a field without what its type was handed: the composite
/// `list<u4be>/count` is the field `list/count`.
fn plain(path: &str) -> String {
    let mut depth = 0usize;
    let mut out = String::with_capacity(path.len());
    for letter in path.chars() {
        match letter {
            '<' => depth += 1,
            '>' => depth = depth.saturating_sub(1),
            letter if depth == 0 => out.push(letter),
            _ => {}
        }
    }
    out
}

impl<'a> Said<'a> {
    pub(crate) fn of(library: &'a Library) -> Result<Said<'a>, Unscored> {
        let tree = Tree::new(library);
        let mut said = Said {
            places: HashMap::new(),
            computed: HashSet::new(),
        };
        let Some(&first) = tree.roots().first() else {
            return Ok(said);
        };
        // The types that a run may read: the first, and those it reaches.
        let mut read = Deps::of(&tree).reachable(first);
        if !read.contains(&first) {
            read.push(first);
        }
        for ty in read {
            said.ty(tree.nodes()[ty].ty, &tree.path(ty))?;
        }
        Ok(said)
    }

    fn ty(&mut self, ty: &'a Type, at: &str) -> Result<(), Unscored> {
        match &ty.endian {
            // How a number is read, which its reading holds.
            None | Some(Endian::Fixed(_)) => {}
            // Known: the run chose it.
            Some(Endian::Switch(_)) => {}
        }
        for param in &ty.params {
            match &param.ty {
                None => {}
                // What is handed is known, whatever it is.
                Some(
                    ValueType::Number(_)
                    | ValueType::Bits(_)
                    | ValueType::Bool
                    | ValueType::Str
                    | ValueType::Bytes
                    | ValueType::Struct
                    | ValueType::Io
                    | ValueType::Any
                    | ValueType::User(_)
                    | ValueType::Array(_),
                ) => {}
            }
        }
        for (place, attr) in ty.seq.iter().enumerate() {
            let name = match &attr.id {
                Some(id) => id.clone(),
                None => format!("_unnamed{place}"),
            };
            let path = format!("{at}/{name}");
            let before = &ty.seq[..place];
            self.attr(attr, before, &path)?;
            self.places.insert(path, attr);
        }
        for instance in &ty.instances {
            let path = format!("{at}/{}", instance.id);
            match &instance.body {
                // Known: worked out from what was decoded.
                InstanceBody::Value { .. } => {
                    self.computed.insert(path);
                }
                InstanceBody::Read { pos, io, .. } => {
                    let how = match (pos, io) {
                        (_, Some(_)) => "an instance that is read in a stream (`io`)",
                        (Some(_), None) => "an instance that is read at a position (`pos`)",
                        (None, None) => "an instance that is read",
                    };
                    return Err(no(how, &path));
                }
            }
        }
        Ok(())
    }

    fn attr(&self, attr: &'a Attr, before: &[Attr], at: &str) -> Result<(), Unscored> {
        self.what(&attr.what, false, at)?;
        match &attr.extent {
            None => {}
            Some(Extent::Sized {
                size,
                terminator,
                pad_right,
            }) => {
                match size {
                    // Known, and so is the end of the stream.
                    Size::Bytes(_) | Size::ToEnd => {}
                }
                if terminator.is_some() {
                    return Err(no("a size with a terminator", at));
                }
                if pad_right.is_some() {
                    return Err(no("a size with padding (`pad-right`)", at));
                }
            }
            Some(Extent::Terminated(_)) => return Err(no("a terminator", at)),
        }
        match &attr.process {
            None => {}
            Some(Process::Xor(_)) => return Err(no("`process: xor`", at)),
            Some(Process::Rol(_)) => return Err(no("`process: rol`", at)),
            Some(Process::Ror(_)) => return Err(no("`process: ror`", at)),
            Some(Process::Zlib) => return Err(no("`process: zlib`", at)),
            Some(Process::Custom { name, .. }) => {
                return Err(no(format!("`process: {name}`"), at));
            }
        }
        if let Some(valid) = &attr.valid {
            if valid.min.is_some() {
                return Err(no("`valid/min`", at));
            }
            if valid.max.is_some() {
                return Err(no("`valid/max`", at));
            }
            if !valid.any_of.is_empty() {
                return Err(no("`valid/any-of`", at));
            }
            if valid.expr.is_some() {
                return Err(no("`valid/expr`", at));
            }
            if valid.in_enum {
                return Err(no("`valid/in-enum`", at));
            }
            match &attr.what {
                What::Magic(_) | What::Bytes | What::Number(_) | What::Bits { .. } => {}
                What::Str { .. } | What::Text(_) => return Err(no("`valid` on text", at)),
                What::User { .. } | What::Composite { .. } | What::TypeParam(_) => {
                    return Err(no("`valid` on a structure", at));
                }
                What::Switch(_) => return Err(no("`valid` on a `switch-on`", at)),
                What::Opaque => return Err(no("`valid` on bytes that nothing explains", at)),
            }
            if let Some(equal) = &valid.eq {
                given(equal, before, at)?;
            }
        }
        match &attr.repeat {
            None => {}
            // Known: a count, the end of the stream, and a condition on the
            // element that was decoded.
            Some(Repeat::Times(_) | Repeat::ToEnd | Repeat::Until(_)) => {}
            Some(Repeat::Many { .. }) => {
                return Err(no("a repeat of as many as are there", at));
            }
        }
        if let Some(relation) = &attr.relation {
            let what = match relation.of.first() {
                None => "a relation",
                Some(Quantity::Len(_)) => "a relation: a length",
                Some(Quantity::Count(_)) => "a relation: a count",
                Some(Quantity::Offset(_)) => "a relation: an offset",
                Some(Quantity::Checksum { .. }) => "a relation: a checksum",
            };
            return Err(no(what, at));
        }
        if let Some(layer) = attr.layers.first() {
            let codec = |codec: &Codec| match codec {
                Codec::Base64(_) => "base64",
                Codec::Hex => "hex",
                Codec::Zlib => "zlib",
                Codec::Gzip => "gzip",
                Codec::Deflate => "deflate",
                Codec::Lz4 => "lz4",
                Codec::Lz4Block => "lz4 in blocks",
                Codec::Zstd => "zstd",
                Codec::Snappy => "snappy",
                Codec::Json => "JSON",
                Codec::Yaml => "YAML",
            };
            let what = match &layer.codec {
                Coding::Fixed(one) => format!("a layer: {}", codec(one)),
                Coding::Switch(_) => "a layer that a value chooses".to_string(),
            };
            return Err(no(what, at));
        }
        if attr.joined.is_some() {
            return Err(no("joined streams", at));
        }
        if attr.means.is_some() {
            return Err(no("a meaning", at));
        }
        // `if`, `parent`: known. The name, the name of an enum and evidence
        // say nothing of the bytes.
        Ok(())
    }

    /// What a field is. `case`: it is one case of a `switch-on`.
    fn what(&self, what: &'a What, case: bool, at: &str) -> Result<(), Unscored> {
        match what {
            What::Magic(_) if case => Err(no("`contents` as a case of a `switch-on`", at)),
            What::Magic(_) | What::Bytes | What::Bits { .. } | What::Opaque => Ok(()),
            What::Number(Number::Exact(_) | Number::Default { .. }) => Ok(()),
            What::Str { .. } => Err(no("text (`type: str`)", at)),
            // Its arguments are known. The type is one that is read, and is
            // looked at as such.
            What::User { .. } | What::TypeParam(_) => Ok(()),
            What::Composite { types, .. } => {
                types.iter().try_for_each(|one| self.what(one, case, at))
            }
            What::Switch(switch) => {
                let mut cases = switch.cases.iter();
                cases.try_for_each(|(_, one)| self.what(one, true, at))
            }
            What::Text(Text::Run { .. }) => Err(no("text: a run of bytes of a set", at)),
            What::Text(Text::Choice(_)) => Err(no("text: a choice", at)),
            What::Text(Text::Ahead(_)) => Err(no("text: what is ahead", at)),
            What::Text(Text::Not(_)) => Err(no("text: what is not there", at)),
        }
    }

    /// What each field of a plan pays.
    pub(crate) fn rules(&self, lowered: &Lowered) -> Result<Vec<Pay>, Unscored> {
        let paths = lowered.plan.fields.iter();
        let fields = paths.zip(&lowered.fields);
        fields
            .map(|(path, field)| self.pay(path, &field.reading))
            .collect()
    }

    fn pay(&self, path: &str, reading: &Reading) -> Result<Pay, Unscored> {
        let plain = plain(path);
        let place = self.places.get(&plain);
        let unknown = || no("a field that nothing of the description is found for", path);
        let attr = match reading {
            // They hold what others pay, or have no bytes.
            Reading::Structure | Reading::Array => {
                return place.map(|_| Pay::Read).ok_or_else(unknown);
            }
            Reading::Worth(_) => {
                let known = self.computed.contains(&plain);
                return known.then_some(Pay::Read).ok_or_else(unknown);
            }
            Reading::LeftOut(_) | Reading::Same => {
                return Err(no("an instance that is read", path));
            }
            Reading::Opaque | Reading::Found => {
                return Err(no("a type that the description does not define", path));
            }
            Reading::Text { .. } => return Err(no("text", path)),
            Reading::Means(_) => return Err(no("a meaning", path)),
            Reading::Number(_)
            | Reading::Bits { .. }
            | Reading::Column { .. }
            | Reading::Bytes(_) => *place.ok_or_else(unknown)?,
        };
        let equal = attr.valid.as_ref().and_then(|valid| valid.eq.as_ref());
        match reading {
            Reading::Bytes(_) if matches!(attr.what, What::Magic(_)) => Ok(Pay::Fixed),
            Reading::Number(of) if equal.is_some() => match of.kind() {
                NumberKind::Unsigned | NumberKind::Signed => Ok(Pay::Fixed),
                NumberKind::Float => Err(no("`valid/eq` on a float", path)),
            },
            Reading::Column { .. } if attr.valid.is_some() => {
                Err(no("`valid` on numbers read in a row", path))
            }
            _ if equal.is_some() => Ok(Pay::Fixed),
            _ => Ok(Pay::Read),
        }
    }
}

/// Whether the decoder knows what the expression of a `valid/eq` is worth
/// before it reads the field: it is made of literals, of the fields read
/// before it in the same sequence, of the size of the stream and of the
/// place in it, and of arithmetic on them.
fn given(expr: &Expr, before: &[Attr], at: &str) -> Result<(), Unscored> {
    let not = || Err(no(format!("`valid/eq` with {}", node(expr)), at));
    match expr {
        Expr::Int(_) | Expr::Float(_) | Expr::Str(_) | Expr::Bool(_) | Expr::EnumLit { .. } => {
            Ok(())
        }
        Expr::Name(name) => match before.iter().any(|attr| attr.id.as_ref() == Some(name)) {
            true => Ok(()),
            false => Err(no(
                "`valid/eq` with a name that is not a field read before it in its sequence",
                at,
            )),
        },
        Expr::Member(of, name) => {
            let io = matches!(&**of, Expr::Name(io) if io == "_io");
            match io && (name == "size" || name == "pos") {
                true => Ok(()),
                false => not(),
            }
        }
        Expr::Array(_) | Expr::Unary(..) | Expr::Binary(..) => {
            let mut parts = expr.parts().into_iter();
            parts.try_for_each(|part| given(part, before, at))
        }
        Expr::Ternary(..)
        | Expr::Call(..)
        | Expr::Index(..)
        | Expr::Cast(..)
        | Expr::SizeOf { .. }
        | Expr::Interp(_) => not(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_a_type_was_handed_is_not_in_the_path_of_its_fields() {
        assert_eq!(plain("list<u4be>/count"), "list/count");
        assert_eq!(plain("a<b<c>, d(0)>::e<f>/g"), "a::e/g");
        assert_eq!(plain("first::nested/name"), "first::nested/name");
    }

    #[test]
    fn what_has_no_rule_is_told_with_where_it_stands() {
        let why = no("a terminator", "first::nested/name");
        assert_eq!(
            why.to_string(),
            "the scorer has no rule for a terminator, in first::nested/name"
        );
    }
}
