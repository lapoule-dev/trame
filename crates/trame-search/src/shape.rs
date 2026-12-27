//! What a search writes of a description: the fields it puts in the place
//! of a leaf, where a leaf is in the model, and the names it gives.
//!
//! The names say where a thing is and nothing else: a field is `f` and its
//! place in its type, a type is `t` and the place of the field that reads
//! it, with the value of its case when it is one. The two fields that
//! expressions name keep their names: `tag` and `length`. So two searches
//! that come to the same description by other ways write the same library,
//! and it is known to have been seen.
//!
//! A field changes its name when a move puts fields before it, and every
//! expression that names it follows ([`name`]): in every place where an
//! expression stands in a field, and through every kind of expression.
//! What has **no rule** here is an error, and never left as it is
//! ([`NoRule`]): a name inside it would name another field afterwards,
//! without a word. A search writes none of these, and stops on one.

use std::fmt;

use trame_core::expr::{BinOp, Expr};
use trame_core::model::{
    Attr, Endian, Extent, Library, Number, Process, Repeat, Size, Switch, Type, Valid, What,
};
use trame_core::prim::Prim;

/// The name of the field of a record that says what the record is.
pub(crate) const TAG: &str = "tag";
/// The name of the field of a record that says how long it is.
pub(crate) const LENGTH: &str = "length";

/// What a description says that a search has no rule for, and where: a
/// search stops on it and returns it, as nothing here may be left as it is
/// without a rule that says so.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NoRule {
    /// What it is, in words.
    pub what: &'static str,
    /// Where it stands: a type, `first::nested`, or one of its fields,
    /// `first::nested/name`.
    pub at: String,
}

impl fmt::Display for NoRule {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "the search has no rule for {}, in {}",
            self.what, self.at
        )
    }
}

impl std::error::Error for NoRule {}

/// A description that a move built, nothing when the shapes refuse the
/// change, or what the description says that has no rule.
pub(crate) type Shaped = Result<Option<Library>, NoRule>;

/// Where a leaf is in a description.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Place {
    /// The types that hold it, by their names, below the first type.
    pub types: Vec<String>,
    /// The place of its field among those of its type.
    pub attr: usize,
}

/// How far a leaf of plain bytes goes.
#[derive(Clone, Debug, PartialEq)]
pub enum Reach {
    /// To the end of its stream.
    ToEnd,
    /// So many bytes, each time it is there.
    Fixed(u64),
    /// As many as an expression says.
    Worked(Expr),
}

/// Fields that take the place of a leaf, and the types that they read.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Parts {
    pub seq: Vec<Attr>,
    pub types: Vec<Type>,
}

fn sized(what: What, size: Size) -> Attr {
    let extent = Extent::Sized {
        size,
        terminator: None,
        pad_right: None,
    };
    Attr {
        extent: Some(extent),
        ..Attr::new(what)
    }
}

/// Bytes to the end of the stream.
pub(crate) fn to_end() -> Attr {
    sized(What::Bytes, Size::ToEnd)
}

/// So many bytes.
pub(crate) fn bytes(count: u64) -> Attr {
    worked(Expr::Int(i128::from(count)))
}

/// As many bytes as an expression says.
pub(crate) fn worked(size: Expr) -> Attr {
    sized(What::Bytes, Size::Bytes(size))
}

/// These bytes and no others.
pub(crate) fn constant(bytes: &[u8]) -> Attr {
    Attr::new(What::Magic(bytes.to_vec()))
}

/// A number.
pub(crate) fn number(prim: Prim) -> Attr {
    Attr::new(What::Number(Number::Exact(prim)))
}

/// So many bits, the first of a byte highest.
pub(crate) fn bits(width: u8) -> Attr {
    Attr::new(What::Bits { width, order: None })
}

/// A field that has to be worth an expression: the run refuses a file
/// where it is not.
pub(crate) fn given(attr: Attr, equal: Expr) -> Attr {
    let valid = Valid {
        eq: Some(equal),
        ..Valid::default()
    };
    Attr {
        valid: Some(valid),
        ..attr
    }
}

/// A field that has to be one of some values.
pub(crate) fn one_of(attr: Attr, values: &[u64]) -> Attr {
    let any_of = values.iter().map(|value| Expr::Int(i128::from(*value)));
    let valid = Valid {
        any_of: any_of.collect(),
        ..Valid::default()
    };
    Attr {
        valid: Some(valid),
        ..attr
    }
}

/// A field that has to be worth `least` at least and `most` at most.
pub(crate) fn within(attr: Attr, least: u64, most: u64) -> Attr {
    let bound = |value: u64| Some(Expr::Int(i128::from(value)));
    let valid = Valid {
        min: bound(least),
        max: bound(most),
        ..Valid::default()
    };
    Attr {
        valid: Some(valid),
        ..attr
    }
}

/// The values that a field may be worth, when it has to be one of some:
/// those of [`one_of`], or those of [`within`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Allowed {
    Listed(Vec<u64>),
    Within(u64, u64),
}

impl Allowed {
    /// How many values there are.
    pub(crate) fn count(&self) -> u128 {
        self.between(0, u64::MAX)
    }

    /// How many are from `least` to `most`.
    pub(crate) fn between(&self, least: u64, most: u64) -> u128 {
        match self {
            Allowed::Listed(values) => {
                let fits = |value: &&u64| (least..=most).contains(value);
                values.iter().filter(fits).count() as u128
            }
            Allowed::Within(low, high) => {
                let (least, most) = (least.max(*low), most.min(*high));
                let more = most.checked_sub(least);
                more.map_or(0, |more| u128::from(more) + 1)
            }
        }
    }
}

/// What a move said that a field has to be one of, when one did.
pub(crate) fn allowed(attr: &Attr) -> Option<Allowed> {
    let value = |bound: &Expr| literal(bound).and_then(|value| u64::try_from(value).ok());
    let valid = attr.valid.as_ref()?;
    match (&valid.min, &valid.max) {
        (Some(least), Some(most)) => Some(Allowed::Within(value(least)?, value(most)?)),
        _ if valid.any_of.is_empty() => None,
        _ => {
            let listed: Option<Vec<u64>> = valid.any_of.iter().map(value).collect();
            Some(Allowed::Listed(listed?))
        }
    }
}

/// `_io.size`: how many bytes the stream has.
pub(crate) fn size() -> Expr {
    Expr::Member(Box::new(Expr::Name("_io".into())), "size".into())
}

/// A field with a name.
pub(crate) fn named(id: &str, attr: Attr) -> Attr {
    Attr {
        id: Some(id.into()),
        ..attr
    }
}

/// The structure of a type nested in the type that the field is in.
pub(crate) fn user(id: &str) -> What {
    What::User {
        path: vec![id.into()],
        args: Vec::new(),
    }
}

/// A type that reads these fields, with the types that they read.
pub(crate) fn ty(id: &str, parts: Parts) -> Type {
    Type {
        id: id.into(),
        seq: parts.seq,
        types: parts.types,
        ..Type::default()
    }
}

/// `left - right`, or `left` when nothing is taken off.
pub(crate) fn less(left: Expr, right: u64) -> Expr {
    match right {
        0 => left,
        right => Expr::Binary(
            BinOp::Sub,
            Box::new(left),
            Box::new(Expr::Int(i128::from(right))),
        ),
    }
}

/// `_io.size - _io.pos`: what is left of the stream.
pub(crate) fn left() -> Expr {
    let io = |name: &str| Expr::Member(Box::new(Expr::Name("_io".into())), name.into());
    Expr::Binary(BinOp::Sub, Box::new(io("size")), Box::new(io("pos")))
}

/// Whether an expression is what is left of the stream, less a number that
/// is written or nothing: a field that starts so many bytes further has as
/// many bytes less by the same expression.
fn is_counted_from_here(size: &Expr) -> bool {
    let left = left();
    match size {
        Expr::Binary(BinOp::Sub, all, less) if literal(less).is_some() => **all == left,
        size => *size == left,
    }
}

/// `_io.size - _io.pos >= count`: the stream has so many bytes left.
pub(crate) fn room(count: u64) -> Expr {
    let count = Expr::Int(i128::from(count));
    Expr::Binary(BinOp::Ge, Box::new(left()), Box::new(count))
}

/// A field of so many bytes that is there when there is room for it, and
/// absent when the stream has fewer bytes left.
pub(crate) fn when_room(attr: Attr, count: u64) -> Attr {
    Attr {
        cond: Some(room(count)),
        ..attr
    }
}

/// The whole number that an expression is, when it is one written as it
/// is: every other expression is worked out, and is none.
pub(crate) fn literal(expr: &Expr) -> Option<i128> {
    match expr {
        Expr::Int(value) => Some(*value),
        Expr::Float(_)
        | Expr::Str(_)
        | Expr::Bool(_)
        | Expr::Name(_)
        | Expr::EnumLit { .. }
        | Expr::Array(_)
        | Expr::Unary(..)
        | Expr::Binary(..)
        | Expr::Ternary(..)
        | Expr::Member(..)
        | Expr::Call(..)
        | Expr::Index(..)
        | Expr::Cast(..)
        | Expr::SizeOf { .. }
        | Expr::Interp(_) => None,
    }
}

/// The name that an expression is, when it is one name and no more.
pub(crate) fn a_name(expr: &Expr) -> Option<&str> {
    match expr {
        Expr::Name(name) => Some(name),
        Expr::Int(_)
        | Expr::Float(_)
        | Expr::Str(_)
        | Expr::Bool(_)
        | Expr::EnumLit { .. }
        | Expr::Array(_)
        | Expr::Unary(..)
        | Expr::Binary(..)
        | Expr::Ternary(..)
        | Expr::Member(..)
        | Expr::Call(..)
        | Expr::Index(..)
        | Expr::Cast(..)
        | Expr::SizeOf { .. }
        | Expr::Interp(_) => None,
    }
}

/// The two sides of an operation, with what it is, when an expression is
/// one of two sides.
pub(crate) fn binary(expr: &Expr) -> Option<(BinOp, &Expr, &Expr)> {
    match expr {
        Expr::Binary(op, left, right) => Some((*op, left, right)),
        Expr::Int(_)
        | Expr::Float(_)
        | Expr::Str(_)
        | Expr::Bool(_)
        | Expr::Name(_)
        | Expr::EnumLit { .. }
        | Expr::Array(_)
        | Expr::Unary(..)
        | Expr::Ternary(..)
        | Expr::Member(..)
        | Expr::Call(..)
        | Expr::Index(..)
        | Expr::Cast(..)
        | Expr::SizeOf { .. }
        | Expr::Interp(_) => None,
    }
}

/// What an expression is a member of, and the name of the member, when it
/// is one: `of.name`.
pub(crate) fn member(expr: &Expr) -> Option<(&Expr, &str)> {
    match expr {
        Expr::Member(of, name) => Some((of, name)),
        Expr::Int(_)
        | Expr::Float(_)
        | Expr::Str(_)
        | Expr::Bool(_)
        | Expr::Name(_)
        | Expr::EnumLit { .. }
        | Expr::Array(_)
        | Expr::Unary(..)
        | Expr::Binary(..)
        | Expr::Ternary(..)
        | Expr::Call(..)
        | Expr::Index(..)
        | Expr::Cast(..)
        | Expr::SizeOf { .. }
        | Expr::Interp(_) => None,
    }
}

/// Whether a field reads bits.
pub(crate) fn is_bits(what: &What) -> bool {
    match what {
        What::Bits { .. } => true,
        What::Magic(_)
        | What::Bytes
        | What::Str { .. }
        | What::Number(_)
        | What::User { .. }
        | What::Composite { .. }
        | What::TypeParam(_)
        | What::Switch(_)
        | What::Opaque
        | What::Text(_) => false,
    }
}

/// The whole number without a sign that a field reads, when it reads one
/// whose order is written.
pub(crate) fn unsigned(what: &What) -> Option<Prim> {
    match what {
        What::Number(Number::Exact(prim)) => {
            (prim.kind() == trame_core::prim::Kind::Unsigned).then_some(*prim)
        }
        What::Number(Number::Default { .. })
        | What::Magic(_)
        | What::Bytes
        | What::Str { .. }
        | What::Bits { .. }
        | What::User { .. }
        | What::Composite { .. }
        | What::TypeParam(_)
        | What::Switch(_)
        | What::Opaque
        | What::Text(_) => None,
    }
}

/// How many bytes a field takes, when the description fixes them: bytes of
/// a size that is written as a number, or a number.
fn fixed(attr: &Attr) -> Option<u64> {
    let size = match &attr.extent {
        Some(Extent::Sized { size, .. }) => Some(size),
        Some(Extent::Terminated(_)) | None => None,
    };
    match (&attr.what, size) {
        (What::Bytes, Some(Size::Bytes(count))) => u64::try_from(literal(count)?).ok(),
        (What::Bytes, Some(Size::ToEnd) | None) => None,
        (What::Number(Number::Exact(prim)), None) => Some(prim.size() as u64),
        (What::Number(Number::Exact(_)), Some(_)) => None,
        (What::Number(Number::Default { .. }), _) => None,
        (
            What::Magic(_)
            | What::Str { .. }
            | What::Bits { .. }
            | What::User { .. }
            | What::Composite { .. }
            | What::TypeParam(_)
            | What::Switch(_)
            | What::Opaque
            | What::Text(_),
            _,
        ) => None,
    }
}

/// Whether a field is there when there is room for it and absent
/// otherwise: its condition is that the stream has as many bytes left as
/// the field takes.
pub(crate) fn has_room(attr: &Attr) -> bool {
    // Bits are read from one byte or two: the first field of bits made of
    // a field keeps its condition.
    let bits = is_bits(&attr.what) && attr.extent.is_none();
    let of_bits = bits && [1, 2].iter().any(|bytes| attr.cond == Some(room(*bytes)));
    attr.cond.is_some() && (attr.cond == fixed(attr).map(room) || of_bits)
}

/// `_.tag == value`: what the last record of a chain is.
pub(crate) fn tag_is(value: u64) -> Expr {
    let tag = Expr::Member(Box::new(Expr::Name("_".into())), TAG.into());
    Expr::Binary(
        BinOp::Eq,
        Box::new(tag),
        Box::new(Expr::Int(i128::from(value))),
    )
}

/// Where a search starts: one field of bytes to the end of the file, named
/// as a search names. It is the null of the scorer, with these names.
pub(crate) fn start() -> Library {
    let field = Parts {
        seq: vec![named("f0", to_end())],
        types: Vec::new(),
    };
    Library::alone(ty("null", field))
}

/// The type at a place, to read it.
pub(crate) fn type_at<'a>(library: &'a Library, types: &[String]) -> Option<&'a Type> {
    let mut ty = library.roots.first()?;
    for id in types {
        ty = ty.types.iter().find(|one| one.id == *id)?;
    }
    Some(ty)
}

/// The path of the field of a place: `first::nested/name`.
pub(crate) fn path(library: &Library, place: &Place) -> Option<String> {
    let first = &library.roots.first()?.id;
    let name = type_at(library, &place.types)?.seq.get(place.attr)?;
    let types: Vec<&str> = std::iter::once(first)
        .chain(&place.types)
        .map(String::as_str)
        .collect();
    Some(format!("{}/{}", types.join("::"), name.id.as_deref()?))
}

/// The structures that a field reads, by their names: the one that it
/// always reads, or that of each case of what it is read by, with the case.
fn structures(attr: &Attr) -> Vec<(Option<&Expr>, &str)> {
    let named = |what| structure_of(what)?.first().map(String::as_str);
    match switch_of(&attr.what) {
        Some(switch) => {
            let cases = switch.cases.iter();
            let read = cases.filter_map(|(key, what)| Some((key.as_ref(), named(what)?)));
            read.collect()
        }
        None => named(&attr.what).map(|id| (None, id)).into_iter().collect(),
    }
}

/// The place of a field in the description that a move made, when the
/// leaf of a place became other fields there: what comes after the leaf in
/// its sequence is as many places further as there are fields more, and
/// the types that these fields read take their names. The leaf itself is
/// the first of the fields that take its place.
pub(crate) fn follow(
    before: &Library,
    after: &Library,
    leaf: &Place,
    field: &Place,
) -> Option<Place> {
    let count = |library| type_at(library, &leaf.types).map(|ty| ty.seq.len());
    let (was, now) = (count(before)?, count(after)?);
    let moved = |types: &[String], attr: usize| match types == leaf.types && attr > leaf.attr {
        true => (attr + now).checked_sub(was),
        false => Some(attr),
    };
    let mut types: Vec<String> = Vec::new();
    for (depth, id) in field.types.iter().enumerate() {
        // The field that reads this type, and in which case.
        let holder = &field.types[..depth];
        let mut seq = type_at(before, holder)?.seq.iter().enumerate();
        let (at, case) = seq.find_map(|(at, attr)| {
            let mut read = structures(attr).into_iter();
            read.find(|(_, ty)| ty == id).map(|(case, _)| (at, case))
        })?;
        let attr = type_at(after, &types)?.seq.get(moved(holder, at)?)?;
        let mut read = structures(attr).into_iter();
        let (_, id) = read.find(|(of, _)| *of == case)?;
        types.push(id.to_string());
    }
    let attr = moved(&field.types, field.attr)?;
    Some(Place { types, attr })
}

/// Whether a description reads the field of a place once in a file, and
/// no more: its type is the first, or what one field reads that is neither
/// repeated, nor there on a condition, nor a case of a `switch-on`, in a
/// type that is read once.
pub(crate) fn once(library: &Library, place: &Place) -> bool {
    let Some(mut ty) = library.roots.first() else {
        return false;
    };
    for id in &place.types {
        let reads =
            |attr: &&Attr| structure_of(&attr.what).is_some_and(|path| path.first() == Some(id));
        let mut fields = ty.seq.iter().filter(reads);
        let (Some(field), None) = (fields.next(), fields.next()) else {
            return false;
        };
        let nested = ty.types.iter().find(|one| one.id == *id);
        match nested {
            Some(nested) if field.repeat.is_none() && field.cond.is_none() => ty = nested,
            Some(_) | None => return false,
        }
    }
    true
}

/// The name of the structure that a field reads, as it is written, when a
/// structure is what it reads: a field read by the value of another reads
/// no one structure.
pub(crate) fn structure_of(what: &What) -> Option<&[String]> {
    match what {
        What::User { path, .. } => Some(path),
        What::Magic(_)
        | What::Bytes
        | What::Str { .. }
        | What::Number(_)
        | What::Bits { .. }
        | What::Composite { .. }
        | What::TypeParam(_)
        | What::Switch(_)
        | What::Opaque
        | What::Text(_) => None,
    }
}

/// The `switch-on` of a field that is read by the value of another.
pub(crate) fn switch_of(what: &What) -> Option<&Switch<What>> {
    match what {
        What::Switch(switch) => Some(switch),
        What::Magic(_)
        | What::Bytes
        | What::Str { .. }
        | What::Number(_)
        | What::Bits { .. }
        | What::User { .. }
        | What::Composite { .. }
        | What::TypeParam(_)
        | What::Opaque
        | What::Text(_) => None,
    }
}

/// The type at a place, to change it.
fn type_at_mut<'a>(library: &'a mut Library, types: &[String]) -> Option<&'a mut Type> {
    let mut ty = library.roots.first_mut()?;
    for id in types {
        ty = ty.types.iter_mut().find(|one| one.id == *id)?;
    }
    Some(ty)
}

/// How far the leaf of plain bytes that a field is goes: the field itself,
/// or what its `switch-on` reads when no case is taken. Nothing for a field
/// that is no such leaf, or that a search does not change: one that is
/// repeated, has a condition, is cut at a terminator or is decoded. The one
/// condition that a leaf may have is that of a field cut out: bytes that
/// are there when there is room for them ([`has_room`]).
pub(crate) fn reach(attr: &Attr) -> Option<Reach> {
    let plain = match &attr.what {
        What::Bytes => true,
        What::Switch(switch) => switch.default() == Some(&What::Bytes),
        What::Magic(_)
        | What::Str { .. }
        | What::Number(_)
        | What::Bits { .. }
        | What::User { .. }
        | What::Composite { .. }
        | What::TypeParam(_)
        | What::Opaque
        | What::Text(_) => false,
    };
    let there = attr.cond.is_none() || has_room(attr);
    let untouched = attr.repeat.is_none()
        && there
        && attr.process.is_none()
        && attr.layers.is_empty()
        && attr.valid.is_none();
    let size = match &attr.extent {
        Some(Extent::Sized {
            size,
            terminator: None,
            pad_right: None,
        }) => size,
        Some(Extent::Sized { .. } | Extent::Terminated(_)) | None => return None,
    };
    (plain && untouched).then(|| match size {
        Size::ToEnd => Reach::ToEnd,
        Size::Bytes(size) => match literal(size) {
            Some(count) if count >= 0 => Reach::Fixed(u64::try_from(count).unwrap_or(u64::MAX)),
            Some(_) | None => Reach::Worked(size.clone()),
        },
    })
}

/// Whether the fields that take the place of a leaf are in its sequence, or
/// those of a type of their own. Nothing for a field that is no leaf.
fn in_sequence(attr: &Attr) -> Option<bool> {
    let sequence = matches!(reach(attr)?, Reach::ToEnd | Reach::Fixed(_));
    Some(sequence && attr.what == What::Bytes)
}

/// Where one of the fields is that [`put`] put in the place of a leaf, in
/// the description that it gave: the first is 0.
pub(crate) fn put_at(before: &Library, after: &Library, leaf: &Place, at: usize) -> Option<Place> {
    let field = |library| type_at(library, &leaf.types)?.seq.get(leaf.attr);
    let (types, first) = match in_sequence(field(before)?)? {
        true => (leaf.types.clone(), leaf.attr),
        false => {
            // The type that is read there now, or when no case is taken.
            let read = structures(field(after)?);
            let (_, new) = read.into_iter().find(|(case, _)| case.is_none())?;
            let types = leaf.types.iter().cloned().chain([new.to_string()]);
            (types.collect(), 0)
        }
    };
    let attr = first + at;
    Some(Place { types, attr })
}

/// The description with these fields in the place of a leaf. A leaf whose
/// size is worked out, or that is what a `switch-on` reads when no case is
/// taken, keeps its place: the fields are those of a type of their own,
/// read there. Nothing when the place is that of no leaf.
pub(crate) fn put(library: &Library, place: &Place, parts: Parts) -> Shaped {
    if is_named(library, place)? {
        return Ok(None);
    }
    let mut library = library.clone();
    let changed = (|| {
        let ty = type_at_mut(&mut library, &place.types)?;
        let attr = ty.seq.get(place.attr)?;
        if in_sequence(attr)? {
            ty.seq.splice(place.attr..=place.attr, parts.seq);
            ty.types.extend(parts.types);
        } else {
            let new = format!("new{}", ty.types.len());
            match &mut ty.seq[place.attr].what {
                What::Switch(switch) => {
                    let default = switch.cases.iter_mut().find(|(key, _)| key.is_none())?;
                    default.1 = user(&new);
                }
                what @ What::Bytes => *what = user(&new),
                // A leaf is plain bytes, or what a `switch-on` reads when
                // no case is taken: the place is that of no leaf.
                What::Magic(_)
                | What::Str { .. }
                | What::Number(_)
                | What::Bits { .. }
                | What::User { .. }
                | What::Composite { .. }
                | What::TypeParam(_)
                | What::Opaque
                | What::Text(_) => return None,
            }
            ty.types.push(self::ty(&new, parts));
        }
        Some(())
    })();
    shaped(library, changed)
}

/// A description that was changed, with the names that say where its
/// fields are now: nothing when the change was refused.
fn shaped(mut library: Library, changed: Option<()>) -> Shaped {
    match changed {
        Some(()) => name(&mut library).map(|()| Some(library)),
        None => Ok(None),
    }
}

/// The description with these fields in the place of one: a number or
/// bits in the place of a leaf, in its sequence. The first keeps the
/// condition of the field. One field in the place of one is the same
/// field, which keeps its name: the expressions that name it name it
/// still. Several are not, and are refused in the place of a field that an
/// expression names ([`is_named`]). They keep nothing else of it. The field is plain bytes, a number or bits:
/// bytes that are read by a field are more than the leaf that their other
/// values are.
pub(crate) fn replace(library: &Library, place: &Place, mut fields: Vec<Attr>) -> Shaped {
    if fields.len() > 1 && is_named(library, place)? {
        return Ok(None);
    }
    let mut library = library.clone();
    let changed = (|| {
        let ty = type_at_mut(&mut library, &place.types)?;
        let attr = ty.seq.get(place.attr)?;
        let leaf = match &attr.what {
            What::Bytes | What::Number(_) | What::Bits { .. } => true,
            What::Magic(_)
            | What::Str { .. }
            | What::User { .. }
            | What::Composite { .. }
            | What::TypeParam(_)
            | What::Switch(_)
            | What::Opaque
            | What::Text(_) => false,
        };
        let alone = fields.len() == 1;
        let first = fields.first_mut().filter(|_| leaf)?;
        first.cond = attr.cond.clone();
        first.id = attr.id.clone().filter(|_| alone);
        ty.seq.splice(place.attr..=place.attr, fields);
        Some(())
    })();
    shaped(library, changed)
}

/// Makes a number of a field of plain bytes that is read before a leaf, of
/// as many bytes as the number: it keeps its name and its condition.
fn number_at(ty: &mut Type, number: Option<(usize, Prim)>) -> Option<()> {
    let Some((at, prim)) = number else {
        return Some(());
    };
    let attr = ty.seq.get_mut(at)?;
    let as_many = reach(attr)? == Reach::Fixed(prim.size() as u64);
    (as_many && attr.what == What::Bytes).then_some(())?;
    attr.what = What::Number(Number::Exact(prim));
    attr.extent = None;
    Some(())
}

/// The description with the first bytes of a leaf of plain bytes as a leaf
/// of their own, as many as an expression says: the two are in the place
/// of the leaf, in its sequence, where the expression can name the fields
/// read before. What is left is the size of the leaf less the expression,
/// or the size of the leaf as it is when that is counted from where the
/// field starts (`_io.size - _io.pos - 4`): it starts later by as much.
/// A field of plain bytes that the expression names becomes the number
/// that it is read as.
pub(crate) fn with_sized(
    library: &Library,
    place: &Place,
    size: &Expr,
    number: Option<(usize, Prim)>,
) -> Shaped {
    if is_named(library, place)? {
        return Ok(None);
    }
    let mut library = library.clone();
    let changed = (|| {
        let ty = type_at_mut(&mut library, &place.types)?;
        let attr = ty.seq.get(place.attr)?;
        let less = |all: Expr| Expr::Binary(BinOp::Sub, Box::new(all), Box::new(size.clone()));
        let rest = match reach(attr).filter(|_| attr.what == What::Bytes && attr.cond.is_none())? {
            Reach::ToEnd => to_end(),
            Reach::Fixed(count) => worked(less(Expr::Int(i128::from(count)))),
            Reach::Worked(all) if is_counted_from_here(&all) => worked(all),
            // Of any other size that speaks of the stream, nothing says
            // what it is worth further on.
            Reach::Worked(all) if names(&all, "_io") => return None,
            Reach::Worked(all) => worked(less(all)),
        };
        ty.seq
            .splice(place.attr..=place.attr, [worked(size.clone()), rest]);
        number_at(ty, number)
    })();
    shaped(library, changed)
}

/// The description with a leaf of plain bytes read by the value of a field
/// of its sequence: the bytes that are read there when the field is worth
/// `value` are a type of their own, which is bytes to the end, and the
/// others stay plain bytes. The first `skip` bytes of the leaf are left
/// out, as a leaf of their own before it: there when there is room for
/// them, in a leaf that goes to the end of its stream. A field of plain
/// bytes that the leaf is read by becomes the number that it is read as.
pub(crate) fn with_switch(
    library: &Library,
    place: &Place,
    on: &str,
    value: u64,
    skip: usize,
    number: Option<(usize, Prim)>,
) -> Shaped {
    if is_named(library, place)? {
        return Ok(None);
    }
    let mut library = library.clone();
    let changed = (|| {
        let ty = type_at_mut(&mut library, &place.types)?;
        let new = format!("new{}", ty.types.len());
        let attr = ty.seq.get_mut(place.attr)?;
        let reach = reach(attr).filter(|_| attr.what == What::Bytes && attr.cond.is_none())?;
        let case = (Some(Expr::Int(i128::from(value))), user(&new));
        attr.what = What::Switch(Switch {
            on: Expr::Name(on.into()),
            cases: vec![case, (None, What::Bytes)],
        });
        let skipped = match (reach, skip as u64) {
            (Reach::ToEnd | Reach::Fixed(_) | Reach::Worked(_), 0) => None,
            (Reach::ToEnd, skip) => Some(when_room(bytes(skip), skip)),
            (Reach::Fixed(count), skip) => {
                let size = Expr::Int(i128::from(count.checked_sub(skip)?));
                attr.extent = worked(size).extent;
                Some(bytes(skip))
            }
            (Reach::Worked(_), _) => return None,
        };
        let parts = Parts {
            seq: vec![to_end()],
            types: Vec::new(),
        };
        ty.types.push(self::ty(&new, parts));
        if let Some(skipped) = skipped {
            ty.seq.insert(place.attr, skipped);
        }
        number_at(ty, number)
    })();
    shaped(library, changed)
}

/// The description with one case more where a leaf is: the bytes that are
/// read there when the tag of the record is worth `value` are a type of
/// their own, which is bytes to the end.
pub(crate) fn with_case(library: &Library, place: &Place, value: u64) -> Shaped {
    if is_named(library, place)? {
        return Ok(None);
    }
    let mut library = library.clone();
    let changed = (|| {
        let ty = type_at_mut(&mut library, &place.types)?;
        let new = format!("new{}", ty.types.len());
        let case = (Some(Expr::Int(i128::from(value))), user(&new));
        match &mut ty.seq.get_mut(place.attr)?.what {
            What::Switch(switch) => {
                // The cases are in the order of their values, whatever the
                // order they were found in: before the first that is worth
                // more. A case that is no whole number has no order here,
                // and no name: the names say so ([`name`]).
                let after = |(key, _): &(Option<Expr>, What)| match key.as_ref().map(literal) {
                    Some(Some(other)) => other > i128::from(value),
                    Some(None) | None => true,
                };
                let place = switch.cases.iter().position(after)?;
                switch.cases.insert(place, case);
            }
            what @ What::Bytes => {
                *what = What::Switch(Switch {
                    on: Expr::Name(TAG.into()),
                    cases: vec![case, (None, What::Bytes)],
                });
            }
            What::Magic(_)
            | What::Str { .. }
            | What::Number(_)
            | What::Bits { .. }
            | What::User { .. }
            | What::Composite { .. }
            | What::TypeParam(_)
            | What::Opaque
            | What::Text(_) => return None,
        }
        let parts = Parts {
            seq: vec![to_end()],
            types: Vec::new(),
        };
        ty.types.push(self::ty(&new, parts));
        Some(())
    })();
    shaped(library, changed)
}

/// How many bytes a field takes at least in the stream of its sequence, as
/// the scorer counts them to know what is left for a part that a number
/// sizes ([`trame_score::fit`]): fixed bytes, a constant and a number their
/// length, and nothing what may be absent, what is repeated, and bytes of
/// any other size. Bits share the bytes of those before them.
pub(crate) fn least(attr: &Attr) -> u64 {
    if attr.cond.is_some() || attr.repeat.is_some() {
        return 0;
    }
    match (&attr.extent, &attr.what) {
        (
            Some(Extent::Sized {
                size: Size::Bytes(size),
                ..
            }),
            _,
        ) => literal(size).map_or(0, |size| u64::try_from(size).unwrap_or(0)),
        (Some(Extent::Sized { .. } | Extent::Terminated(_)), _) => 0,
        (None, What::Number(number)) => number.size() as u64,
        (None, What::Magic(bytes)) => bytes.len() as u64,
        (
            None,
            What::Bytes
            | What::Str { .. }
            | What::Bits { .. }
            | What::User { .. }
            | What::Composite { .. }
            | What::TypeParam(_)
            | What::Switch(_)
            | What::Opaque
            | What::Text(_),
        ) => 0,
    }
}

/// How many cases the `switch-on` of a field has, that of no case aside.
pub(crate) fn cases(attr: &Attr) -> usize {
    let keyed =
        |switch: &Switch<What>| switch.cases.iter().filter(|(key, _)| key.is_some()).count();
    switch_of(&attr.what).map_or(0, keyed)
}

/// Gives every field and every type of the first description the name that
/// says where it is, and to every expression the names that its fields
/// took.
///
/// # Errors
///
/// When the description says something that this has no rule for
/// ([`NoRule`]): it is left half named, and is not to be used.
pub(crate) fn name(library: &mut Library) -> Result<(), NoRule> {
    match library.roots.first_mut() {
        Some(first) => {
            let at = first.id.clone();
            name_type(first, &at)
        }
        None => Ok(()),
    }
}

/// Hands each name that an expression is made of to `on`: the names of the
/// fields of the sequence that the expression stands in are among them,
/// with `_`, `_io` and the like. It goes through every kind of expression.
///
/// Three have no rule, as what they name is not of that sequence, and
/// follows other names: a member of anything but a stream, which may be a
/// field of another structure, unless it is one of the two names that a
/// field keeps wherever it is ([`TAG`], [`LENGTH`]); a cast to a type; the
/// size of a type. A call names a method, which is no field.
fn each_name(expr: &mut Expr, on: &mut dyn FnMut(&mut String)) -> Result<(), &'static str> {
    let mut todo = vec![expr];
    while let Some(expr) = todo.pop() {
        match expr {
            Expr::Int(_) | Expr::Float(_) | Expr::Str(_) | Expr::Bool(_) => {}
            // The name of an enum and of one of its values: no field.
            Expr::EnumLit { .. } => {}
            Expr::Name(name) => on(name),
            Expr::Member(of, name) => {
                let stream = a_name(of) == Some("_io");
                if !stream && !matches!(name.as_str(), TAG | LENGTH) {
                    return Err("a member of what is no stream in an expression");
                }
                todo.push(of);
            }
            Expr::Cast(..) => return Err("a cast to a type in an expression"),
            Expr::SizeOf { .. } => return Err("the size of a type in an expression"),
            Expr::Array(_)
            | Expr::Interp(_)
            | Expr::Unary(..)
            | Expr::Binary(..)
            | Expr::Ternary(..)
            | Expr::Index(..)
            | Expr::Call(..) => todo.extend(expr.parts_mut()),
        }
    }
    Ok(())
}

/// The expressions of what a field reads: the arguments of a structure,
/// and what a `switch-on` is chosen by, with its keys and what its cases
/// read.
fn what_exprs<'a>(
    what: &'a mut What,
    case: bool,
    all: &mut Vec<&'a mut Expr>,
) -> Result<(), &'static str> {
    match what {
        What::Magic(_)
        | What::Bytes
        | What::Str { .. }
        | What::Number(_)
        | What::Bits { .. }
        | What::Opaque => {}
        What::User { path: _, args } => all.extend(args),
        What::Switch(_) if case => return Err("a `switch-on` in a case"),
        What::Switch(switch) => {
            all.push(&mut switch.on);
            for (key, what) in &mut switch.cases {
                all.extend(key);
                what_exprs(what, true, all)?;
            }
        }
        What::Composite { .. } => return Err("a composite"),
        What::TypeParam(_) => return Err("a type that the use gives"),
        What::Text(_) => return Err("text of a syntax"),
    }
    Ok(())
}

/// Every expression of a field, wherever one may stand in it: what its
/// size is, what it is read by and the keys of its cases, how many times
/// it is read or until what, what it has to be worth, when it is there,
/// the arguments of its structure and of its `process`, and what `_parent`
/// is inside it. Each names the fields of the sequence of the field.
///
/// What the model says besides, which a search does not write, has no rule:
/// a relation, a layer, bytes that are joined, what a text means.
fn exprs_mut(attr: &mut Attr) -> Result<Vec<&mut Expr>, &'static str> {
    let Attr {
        id: _,
        what,
        extent,
        process,
        enum_name: _,
        valid,
        repeat,
        cond,
        parent,
        relation,
        layers,
        joined,
        means,
        evidence: _,
    } = attr;
    let mut all = Vec::new();
    what_exprs(what, false, &mut all)?;
    match extent {
        Some(Extent::Sized {
            size: Size::Bytes(size),
            terminator: _,
            pad_right: _,
        }) => all.push(size),
        Some(Extent::Sized {
            size: Size::ToEnd, ..
        })
        | Some(Extent::Terminated(_))
        | None => {}
    }
    match process {
        Some(Process::Xor(by) | Process::Rol(by) | Process::Ror(by)) => all.push(by),
        Some(Process::Custom { name: _, args }) => all.extend(args),
        Some(Process::Zlib) | None => {}
    }
    if let Some(valid) = valid {
        let Valid {
            eq,
            min,
            max,
            any_of,
            expr,
            in_enum: _,
        } = valid;
        all.extend(eq);
        all.extend(min);
        all.extend(max);
        all.extend(any_of);
        all.extend(expr);
    }
    match repeat {
        Some(Repeat::Times(by) | Repeat::Until(by)) => all.push(by),
        Some(Repeat::ToEnd | Repeat::Many { min: _ }) | None => {}
    }
    all.extend(cond);
    all.extend(parent);
    match () {
        () if relation.is_some() => Err("a relation"),
        () if !layers.is_empty() => Err("a layer"),
        () if joined.is_some() => Err("bytes that are joined"),
        () if means.is_some() => Err("what a text means"),
        () => Ok(all),
    }
}

/// The names that the expressions of the sequence of a type are made of:
/// those of its fields that an expression names are among them. They are
/// read from a copy of the sequence, so that the places where an
/// expression stands are those where a name is changed, and no others.
fn named_in(ty: &Type, at: &str) -> Result<Vec<String>, NoRule> {
    let mut names = Vec::new();
    for mut attr in ty.seq.iter().cloned() {
        let field = field_at(at, &attr);
        let no_rule = |what: &'static str| NoRule {
            what,
            at: field.clone(),
        };
        for expr in exprs_mut(&mut attr).map_err(no_rule)? {
            each_name(expr, &mut |name| names.push(name.clone())).map_err(no_rule)?;
        }
    }
    Ok(names)
}

/// Whether an expression names a field of its sequence.
pub(crate) fn names(expr: &Expr, id: &str) -> bool {
    a_name(expr) == Some(id) || expr.parts().into_iter().any(|part| names(part, id))
}

/// Whether an expression names the field of a place: one of its sequence,
/// or what stops the repeat of the field that reads its type, in the type
/// above. No other names it: what does has no rule ([`name`]).
///
/// Such a field stays one number or one field of bits where it is: every
/// other change of it is refused, in the functions that make the changes,
/// whichever move drafts one. Fields that took its place would have other
/// names, and the expression would go on naming what is no more there, or
/// what has the name now.
fn is_named(library: &Library, place: &Place) -> Result<bool, NoRule> {
    let Some(ty) = type_at(library, &place.types) else {
        return Ok(false);
    };
    let Some(id) = ty.seq.get(place.attr).and_then(|attr| attr.id.as_ref()) else {
        return Ok(false);
    };
    let first = library.roots.first().map(|ty| &ty.id);
    let types: Vec<&str> = first
        .into_iter()
        .chain(&place.types)
        .map(String::as_str)
        .collect();
    Ok(named_in(ty, &types.join("::"))?.contains(id) || stops(library, place, id))
}

/// Whether the type of a place is read until one of its fields is worth
/// something: the field that reads it, in the type above, is repeated
/// until an expression that names `_.id`.
fn stops(library: &Library, place: &Place, id: &str) -> bool {
    fn within(expr: &Expr, id: &str) -> bool {
        let last = |(of, name): (&Expr, &str)| name == id && a_name(of) == Some("_");
        member(expr).is_some_and(last) || expr.parts().into_iter().any(|part| within(part, id))
    }
    let Some((this, above)) = place.types.split_last() else {
        return false;
    };
    let reads =
        |attr: &&Attr| structure_of(&attr.what).is_some_and(|path| path.last() == Some(this));
    let until = |attr: &Attr| match &attr.repeat {
        Some(Repeat::Until(until)) => within(until, id),
        Some(Repeat::Times(_) | Repeat::ToEnd | Repeat::Many { .. }) | None => false,
    };
    type_at(library, above).is_some_and(|ty| ty.seq.iter().filter(reads).any(until))
}

/// Where a field is: `first::nested/name`.
fn field_at(at: &str, attr: &Attr) -> String {
    format!("{at}/{}", attr.id.as_deref().unwrap_or("-"))
}

fn name_type(ty: &mut Type, at: &str) -> Result<(), NoRule> {
    let Type {
        id: _,
        endian,
        bit_endian: _,
        encoding: _,
        imports: _,
        params,
        type_params: _,
        seq,
        instances,
        types,
        enums: _,
        opaque_types: _,
        evidence: _,
    } = ty;
    // What a type says besides its sequence that an expression names, or
    // that holds one: a search writes none, and no name follows them.
    let chosen = match endian {
        Some(Endian::Switch(_)) => true,
        Some(Endian::Fixed(_)) | None => false,
    };
    let besides = match () {
        () if !instances.is_empty() => Some("an instance"),
        () if !params.is_empty() => Some("a parameter"),
        () if chosen => Some("a byte order chosen by a value"),
        () => None,
    };
    if let Some(what) = besides {
        return Err(NoRule {
            what,
            at: at.into(),
        });
    }
    let mut renamed: Vec<(String, String)> = Vec::new();
    // The fields that change their name: an expression of the sequence
    // that names one follows it.
    let mut fields: Vec<(String, String)> = Vec::new();
    for (place, attr) in seq.iter_mut().enumerate() {
        let keeps = matches!(attr.id.as_deref(), Some(TAG | LENGTH));
        if !keeps {
            let new = format!("f{place}");
            if let Some(old) = attr.id.replace(new.clone())
                && old != new
            {
                fields.push((old, new));
            }
        }
        let field = field_at(at, attr);
        let no_rule = |what: &'static str| NoRule {
            what,
            at: field.clone(),
        };
        // The type that a field reads takes the name of the field.
        let mut retype = |what: &mut What, new: String| match what {
            What::User { path, args: _ } => match &mut path[..] {
                [id] => {
                    renamed.push((std::mem::replace(id, new.clone()), new));
                    Ok(())
                }
                _ => Err(no_rule("a type named from another type")),
            },
            // No type is read here, or one that has no rule: what has
            // none is told with the expressions, below.
            What::Magic(_)
            | What::Bytes
            | What::Str { .. }
            | What::Number(_)
            | What::Bits { .. }
            | What::Switch(_)
            | What::Composite { .. }
            | What::TypeParam(_)
            | What::Opaque
            | What::Text(_) => Ok(()),
        };
        match &mut attr.what {
            What::Switch(switch) => {
                for (key, what) in &mut switch.cases {
                    let case = match key.as_ref().map(literal) {
                        Some(Some(value)) => format!("t{place}_{value}"),
                        Some(None) => return Err(no_rule("a case that is no whole number")),
                        None => format!("t{place}_else"),
                    };
                    retype(what, case)?;
                }
            }
            what @ (What::Magic(_)
            | What::Bytes
            | What::Str { .. }
            | What::Number(_)
            | What::Bits { .. }
            | What::User { .. }
            | What::Composite { .. }
            | What::TypeParam(_)
            | What::Opaque
            | What::Text(_)) => retype(what, format!("t{place}"))?,
        }
    }
    // All at once, so that a name that one field left and another took is
    // not mistaken.
    let follow = |name: &mut String| {
        if let Some((_, new)) = fields.iter().find(|(old, _)| old == name) {
            *name = new.clone();
        }
    };
    for attr in seq.iter_mut() {
        let field = field_at(at, attr);
        let no_rule = |what: &'static str| NoRule {
            what,
            at: field.clone(),
        };
        for expr in exprs_mut(attr).map_err(no_rule)? {
            each_name(expr, &mut { follow }).map_err(no_rule)?;
        }
    }
    // Each type takes the name of the field that reads it, whatever the
    // names that the others had.
    let old: Vec<String> = types.iter().map(|one| one.id.clone()).collect();
    for (nested, old) in types.iter_mut().zip(old) {
        if let Some((_, new)) = renamed.iter().find(|(was, _)| *was == old) {
            nested.id = new.clone();
        }
        let at = format!("{at}::{}", nested.id);
        name_type(nested, &at)?;
    }
    types.sort_by(|one, other| one.id.cmp(&other.id));
    Ok(())
}

/// A chain of records: the field that reads them, and their type.
pub(crate) struct Chain {
    /// How many bytes the tag of a record takes: none, one or two.
    pub tag: usize,
    /// What its length is read as.
    pub length: Prim,
    /// How many bytes its length counts that are not of its body.
    pub counted: u64,
    /// The tag of the last record, or none when they go to the end.
    pub until: Option<u64>,
}

impl Chain {
    /// The number that a tag of so many bytes is read as: the first byte
    /// highest.
    pub fn tag_prim(&self) -> Option<Prim> {
        match self.tag {
            0 => None,
            1 => Prim::from_name("u1"),
            _ => Prim::from_name("u2be"),
        }
    }

    /// The field that reads the records, and the type of one.
    pub fn parts(&self) -> Parts {
        let mut seq = Vec::new();
        if let Some(prim) = self.tag_prim() {
            seq.push(named(TAG, number(prim)));
        }
        seq.push(named(LENGTH, number(self.length)));
        seq.push(worked(less(Expr::Name(LENGTH.into()), self.counted)));
        let record = Parts {
            seq,
            types: Vec::new(),
        };
        let until = |tag: u64| Repeat::Until(tag_is(tag));
        records(record, self.until.map_or(Repeat::ToEnd, until))
    }
}

/// The field that reads records of these fields, one after the other, and
/// the type of one.
pub(crate) fn records(record: Parts, repeat: Repeat) -> Parts {
    let records = Attr {
        repeat: Some(repeat),
        ..Attr::new(user("record"))
    };
    Parts {
        seq: vec![records],
        types: vec![ty("record", record)],
    }
}

#[cfg(test)]
mod tests {
    use trame_core::expr::parse;

    use super::*;

    // The shapes, on descriptions that say nothing without a rule.

    fn name(library: &mut Library) {
        super::name(library).expect("a rule");
    }

    fn put(library: &Library, place: &Place, parts: Parts) -> Option<Library> {
        super::put(library, place, parts).expect("a rule")
    }

    fn replace(library: &Library, place: &Place, fields: Vec<Attr>) -> Option<Library> {
        super::replace(library, place, fields).expect("a rule")
    }

    fn with_sized(
        library: &Library,
        place: &Place,
        size: &Expr,
        number: Option<(usize, Prim)>,
    ) -> Option<Library> {
        super::with_sized(library, place, size, number).expect("a rule")
    }

    fn with_switch(
        library: &Library,
        place: &Place,
        on: &str,
        value: u64,
        skip: usize,
        number: Option<(usize, Prim)>,
    ) -> Option<Library> {
        super::with_switch(library, place, on, value, skip, number).expect("a rule")
    }

    fn with_case(library: &Library, place: &Place, value: u64) -> Option<Library> {
        super::with_case(library, place, value).expect("a rule")
    }

    #[test]
    fn the_expressions_written_here_are_those_that_are_read() {
        assert_eq!(tag_is(216), parse("_.tag == 216").unwrap());
        assert_eq!(
            less(Expr::Name(LENGTH.into()), 2),
            parse("length - 2").unwrap()
        );
        assert_eq!(less(Expr::Name(LENGTH.into()), 0), parse("length").unwrap());
        let all_but = crate::moves::all_but(3);
        assert_eq!(all_but, parse("_io.size - _io.pos - 3").unwrap());
        assert_eq!(room(8), parse("_io.size - _io.pos >= 8").unwrap());
    }

    #[test]
    fn a_field_is_read_once_when_no_type_above_it_is_read_many_times() {
        // The first type reads a structure once, one many times, one when
        // there is room, one twice, and one as the case of a tag.
        let structure = |id: &str| Attr {
            what: user(id),
            ..bytes(4)
        };
        let leaf = || Parts {
            seq: vec![to_end()],
            types: Vec::new(),
        };
        let inner = Parts {
            seq: vec![structure("deep")],
            types: vec![ty("deep", leaf())],
        };
        let many = Attr {
            repeat: Some(Repeat::ToEnd),
            ..structure("many")
        };
        let case = Attr {
            what: What::Switch(Switch {
                on: Expr::Name(TAG.into()),
                cases: vec![(Some(Expr::Int(1)), user("case")), (None, What::Bytes)],
            }),
            ..to_end()
        };
        let seq = vec![
            structure("once"),
            many,
            when_room(structure("room"), 4),
            structure("twice"),
            structure("twice"),
            case,
        ];
        let ids = ["once", "many", "room", "twice", "case"];
        let mut types: Vec<Type> = ids[1..].iter().map(|id| ty(id, leaf())).collect();
        types.push(ty("once", inner));
        let library = Library::alone(ty("null", Parts { seq, types }));
        let once = |types: &[&str]| {
            let types = types.iter().map(|id| id.to_string()).collect();
            super::once(&library, &Place { types, attr: 0 })
        };
        assert!(once(&[]));
        assert!(once(&["once"]));
        assert!(once(&["once", "deep"]));
        for id in &ids[1..] {
            assert!(!once(&[id]), "{id}");
        }
        // A type that the description does not have.
        assert!(!once(&["none"]));
        assert!(!once(&["once", "none"]));
        assert!(!super::once(
            &Library::default(),
            &Place {
                types: Vec::new(),
                attr: 0
            }
        ));
    }

    /// A description of these fields, named by their places.
    fn of(seq: Vec<Attr>) -> Library {
        let parts = Parts {
            seq,
            types: Vec::new(),
        };
        let mut library = Library::alone(ty("null", parts));
        name(&mut library);
        library
    }

    fn at(attr: usize) -> Place {
        Place {
            types: Vec::new(),
            attr,
        }
    }

    #[test]
    fn fields_that_take_the_place_of_one_keep_its_condition_on_the_first() {
        let library = of(vec![when_room(bytes(2), 2), to_end()]);
        let two = replace(&library, &at(0), vec![bits(3), bits(13)]).unwrap();
        let cond = Some(room(2));
        assert_eq!(two, of(vec![Attr { cond, ..bits(3) }, bits(13), to_end()]));
        // Bits that are there when there is room for their bytes are a
        // field of that kind still, whatever a field of bits is cut again.
        let first = &two.roots[0].seq[0];
        assert!(has_room(first) && !has_room(&two.roots[0].seq[1]));
        assert!(has_room(&when_room(bits(3), 1)) && !has_room(&when_room(bits(3), 3)));
        // No field there, and no field to put: nothing.
        assert_eq!(replace(&library, &at(2), vec![bits(8)]), None);
        assert_eq!(replace(&library, &at(0), Vec::new()), None);
        // Bytes that are read by a field are not one leaf: nothing.
        let read_by = Attr {
            what: What::Switch(Switch {
                on: Expr::Name("f0".into()),
                cases: vec![(None, What::Bytes)],
            }),
            ..bytes(2)
        };
        let switched = of(vec![bytes(1), read_by]);
        assert_eq!(replace(&switched, &at(1), vec![bits(16)]), None);
        assert!(replace(&switched, &at(0), vec![bits(8)]).is_some());
        // A number that has to be worth something.
        let size = given(number(Prim::from_name("u2be").unwrap()), size());
        let whole = replace(&library, &at(0), vec![size.clone()]).unwrap();
        let valid = whole.roots[0].seq[0].valid.as_ref().unwrap();
        assert_eq!(valid.eq, Some(parse("_io.size").unwrap()));
        assert_eq!(whole.roots[0].seq[0].cond, Some(room(2)));
        // One field in the place of one keeps its name, which a size
        // names: two fields are others, named by their places.
        let record = Chain {
            tag: 1,
            length: Prim::from_name("u2be").unwrap(),
            counted: 2,
            until: None,
        };
        let mut chain = Library::alone(ty("null", record.parts()));
        name(&mut chain);
        let length = Place {
            types: vec!["t0".into()],
            attr: 1,
        };
        let ids = |library: &Library| {
            let seq = &library.roots[0].types[0].seq;
            let ids = seq.iter().map(|attr| attr.id.clone().unwrap_or_default());
            ids.collect::<Vec<String>>()
        };
        assert_eq!(ids(&chain), [TAG, LENGTH, "f2"]);
        let whole = replace(&chain, &length, vec![size]).unwrap();
        assert_eq!(ids(&whole), [TAG, LENGTH, "f2"]);
        assert_eq!(replace(&chain, &length, vec![bits(3), bits(13)]), None);
        // Nothing names the tag of a chain that goes to the end.
        let tag = Place {
            types: vec!["t0".into()],
            attr: 0,
        };
        let two = replace(&chain, &tag, vec![bits(3), bits(5)]).unwrap();
        assert_eq!(ids(&two), ["f0", "f1", LENGTH, "f3"]);
    }

    #[test]
    fn a_field_that_an_expression_names_is_changed_by_one_field_in_its_place_only() {
        let one = Prim::from_name("u1").unwrap();
        // Bytes that the size of the next names: every change of them that
        // would put another field there, or that would make a structure of
        // them, is refused.
        let library = |size: &str| {
            let sized = worked(parse(size).unwrap());
            of(vec![number(one), bytes(2), sized, to_end()])
        };
        let changes = |library: &Library| {
            let parts = || Parts {
                seq: vec![bytes(1), bytes(1)],
                types: Vec::new(),
            };
            let size = parse("f0").unwrap();
            [
                replace(library, &at(1), vec![bits(8), bits(8)]),
                put(library, &at(1), parts()),
                with_sized(library, &at(1), &size, None),
                with_switch(library, &at(1), "f0", 3, 0, None),
                with_switch(library, &at(1), "f0", 3, 1, None),
                super::with_case(library, &at(1), 3).unwrap(),
            ]
        };
        for changed in changes(&library("f1 + 1")) {
            assert_eq!(changed, None);
        }
        // Named by nothing, each is made.
        for changed in changes(&library("f0 + 1")) {
            assert!(changed.is_some());
        }
        // One number in its place is the same field.
        let two = number(Prim::from_name("u2be").unwrap());
        assert!(replace(&library("f1 + 1"), &at(1), vec![two]).is_some());
        // The tag that stops the records is named in the type above.
        let record = |until: Option<u64>| Chain {
            tag: 1,
            length: Prim::from_name("u2be").unwrap(),
            counted: 2,
            until,
        };
        let tag = Place {
            types: vec!["t0".into()],
            attr: 0,
        };
        for (until, cut) in [(None, true), (Some(7), false)] {
            let mut chain = Library::alone(ty("null", record(until).parts()));
            name(&mut chain);
            let two = replace(&chain, &tag, vec![bits(3), bits(5)]);
            assert_eq!(two.is_some(), cut, "{until:?}");
        }
    }

    #[test]
    fn a_part_sized_by_a_field_leaves_what_the_leaf_had_more() {
        let one = Prim::from_name("u1").unwrap();
        let size = parse("4 * f0 - 1").unwrap();
        let rest = |text: &str| worked(parse(text).unwrap());
        // Of bytes to the end, of bytes of a fixed size, and of bytes of
        // a size that is worked out.
        let leaves = [
            (to_end(), to_end()),
            (bytes(40), rest("40 - (4 * f0 - 1)")),
            (rest("f0 + 9"), rest("f0 + 9 - (4 * f0 - 1)")),
            // What is left of the stream from where a field starts is less
            // by as much where the rest starts, by the same words.
            (
                rest("_io.size - _io.pos - 4"),
                rest("_io.size - _io.pos - 4"),
            ),
            (rest("_io.size - _io.pos"), rest("_io.size - _io.pos")),
        ];
        for (leaf, left) in leaves {
            let library = of(vec![bytes(1), leaf]);
            let sized = with_sized(&library, &at(1), &size, Some((0, one))).unwrap();
            // The field that the size names becomes a number.
            let expected = of(vec![number(one), worked(size.clone()), left]);
            assert_eq!(sized, expected);
        }
        // A field that is a number already stays as it is.
        let library = of(vec![number(one), to_end()]);
        let sized = with_sized(&library, &at(1), &size, None).unwrap();
        assert_eq!(sized, of(vec![number(one), worked(size.clone()), to_end()]));
        // A field that is there when there is room keeps its condition.
        let library = of(vec![when_room(bytes(1), 1), to_end()]);
        let sized = with_sized(&library, &at(1), &size, Some((0, one))).unwrap();
        assert_eq!(
            sized.roots[0].seq[0],
            named("f0", when_room(number(one), 1))
        );
        // Not of a leaf that has a condition, of what is no plain bytes,
        // nor by a field that is no bytes of a fixed size.
        let library = of(vec![
            bytes(1),
            when_room(bytes(8), 8),
            number(one),
            to_end(),
        ]);
        assert_eq!(with_sized(&library, &at(1), &size, None), None);
        assert_eq!(with_sized(&library, &at(2), &size, None), None);
        assert_eq!(with_sized(&library, &at(3), &size, Some((2, one))), None);
        assert_eq!(with_sized(&library, &at(3), &size, Some((9, one))), None);
        // Nor by bytes that are not as many as the number.
        let two = Prim::from_name("u2be").unwrap();
        assert_eq!(with_sized(&library, &at(3), &size, Some((0, two))), None);
        assert!(with_sized(&library, &at(3), &size, Some((0, one))).is_some());
        assert_eq!(with_sized(&library, &at(9), &size, None), None);
        // Nor of a leaf whose size speaks of the stream in another way.
        for all in ["_io.size - 4", "2 * (_io.size - _io.pos)"] {
            let library = of(vec![number(one), rest(all)]);
            assert_eq!(with_sized(&library, &at(1), &size, None), None);
        }
    }

    #[test]
    fn bytes_read_by_a_field_are_a_type_for_one_value_and_plain_for_the_others() {
        let one = Prim::from_name("u1").unwrap();
        // The leaf read by the first field: the bytes of the value 7 are
        // a type that is named after the place of the leaf.
        let switched = |leaf: Attr| {
            let cases = vec![(Some(Expr::Int(7)), user("case")), (None, What::Bytes)];
            let on = Expr::Name("f0".into());
            Attr {
                what: What::Switch(Switch { on, cases }),
                ..leaf
            }
        };
        let expected = |seq: Vec<Attr>, case_at: usize| {
            let mut library = of(seq);
            let id = format!("t{case_at}_7");
            let What::Switch(switch) = &mut library.roots[0].seq[case_at].what else {
                panic!("no switch");
            };
            switch.cases[0].1 = user(&id);
            let case = Parts {
                seq: vec![named("f0", to_end())],
                types: Vec::new(),
            };
            library.roots[0].types.push(ty(&id, case));
            library
        };
        // Bytes to the end.
        let library = of(vec![bytes(1), to_end()]);
        let made = with_switch(&library, &at(1), "f0", 7, 0, Some((0, one))).unwrap();
        assert_eq!(made, expected(vec![number(one), switched(to_end())], 1));
        // Their first three bytes left out: there when there is room.
        let made = with_switch(&library, &at(1), "f0", 7, 3, Some((0, one))).unwrap();
        let seq = vec![number(one), when_room(bytes(3), 3), switched(to_end())];
        assert_eq!(made, expected(seq, 2));
        // Bytes of a fixed size, and their first three left out: what is
        // left is read by the field.
        let library = of(vec![number(one), bytes(10)]);
        let made = with_switch(&library, &at(1), "f0", 7, 0, None).unwrap();
        assert_eq!(made, expected(vec![number(one), switched(bytes(10))], 1));
        let made = with_switch(&library, &at(1), "f0", 7, 3, None).unwrap();
        let seq = vec![number(one), bytes(3), switched(bytes(7))];
        assert_eq!(made, expected(seq, 2));
        assert_eq!(with_switch(&library, &at(1), "f0", 7, 11, None), None);
        // Bytes of a size that is worked out: whole, or not at all.
        let size = worked(parse("f0 + 2").unwrap());
        let library = of(vec![number(one), size.clone()]);
        let made = with_switch(&library, &at(1), "f0", 7, 0, None).unwrap();
        assert_eq!(made, expected(vec![number(one), switched(size)], 1));
        assert_eq!(with_switch(&library, &at(1), "f0", 7, 1, None), None);
        // Not of a leaf that has a condition, nor of a number.
        let library = of(vec![number(one), when_room(bytes(8), 8), to_end()]);
        assert_eq!(with_switch(&library, &at(1), "f0", 7, 0, None), None);
        assert_eq!(with_switch(&library, &at(0), "f0", 7, 0, None), None);
        assert_eq!(
            with_switch(&library, &at(2), "f0", 7, 0, Some((1, one))),
            None
        );
    }

    #[test]
    fn an_expression_follows_the_fields_that_it_names() {
        let one = Prim::from_name("u1").unwrap();
        // A size that names two fields, and bytes read by one of them.
        let size = worked(parse("-f1 + 2 * f2").unwrap());
        let on = Expr::Name("f2".into());
        let read_by = |on: Expr| Attr {
            what: What::Switch(Switch {
                on,
                cases: vec![(None, What::Bytes)],
            }),
            ..to_end()
        };
        let seq = vec![bytes(4), number(one), number(one), size, read_by(on)];
        let mut library = of(seq);
        // A field more before them: each takes the name that another
        // had, and the expressions name the same fields as before.
        library.roots[0].seq.insert(0, bytes(1));
        name(&mut library);
        let size = worked(parse("-f2 + 2 * f3").unwrap());
        let on = Expr::Name("f3".into());
        let seq = vec![
            bytes(1),
            bytes(4),
            number(one),
            number(one),
            size,
            read_by(on),
        ];
        assert_eq!(library, of(seq));
        // A field fewer.
        library.roots[0].seq.remove(0);
        library.roots[0].seq.remove(0);
        name(&mut library);
        let size = worked(parse("-f0 + 2 * f1").unwrap());
        let on = Expr::Name("f1".into());
        assert_eq!(
            library,
            of(vec![number(one), number(one), size, read_by(on)])
        );
    }

    #[test]
    fn a_field_has_room_when_its_condition_is_that_of_its_own_size() {
        let (eight, four) = (when_room(bytes(8), 8), Prim::from_name("u4be").unwrap());
        assert!(has_room(&eight) && has_room(&when_room(number(four), 4)));
        // It is a leaf still, of as many bytes.
        assert_eq!(reach(&eight), Some(Reach::Fixed(8)));
        // No condition, the room of another size, another condition, a
        // size that is not fixed: none of these is such a field.
        assert!(!has_room(&bytes(8)));
        for other in [
            when_room(bytes(8), 7),
            when_room(number(four), 2),
            when_room(to_end(), 0),
            when_room(worked(Expr::Name(LENGTH.into())), 8),
            Attr {
                cond: Some(tag_is(8)),
                ..bytes(8)
            },
        ] {
            assert!(!has_room(&other), "{other:?}");
            assert_eq!(reach(&other), None, "{other:?}");
        }
    }

    #[test]
    fn a_name_says_where_a_thing_is() {
        let chain = Chain {
            tag: 1,
            length: Prim::from_name("u2be").unwrap(),
            counted: 2,
            until: Some(9),
        };
        let mut seq = vec![bytes(3)];
        seq.extend(chain.parts().seq);
        seq.push(to_end());
        let mut library = Library::alone(ty(
            "null",
            Parts {
                seq,
                types: chain.parts().types,
            },
        ));
        name(&mut library);
        let first = &library.roots[0];
        let ids: Vec<_> = first
            .seq
            .iter()
            .map(|attr| attr.id.as_deref().unwrap())
            .collect();
        assert_eq!(ids, ["f0", "f1", "f2"]);
        assert_eq!(first.seq[1].what, user("t1"));
        let record = &first.types[0];
        let ids: Vec<_> = record
            .seq
            .iter()
            .map(|attr| attr.id.as_deref().unwrap())
            .collect();
        assert_eq!(
            (record.id.as_str(), ids),
            ("t1", vec!["tag", "length", "f2"])
        );
        // One case more on the body, and one field more before the records:
        // every name follows.
        let body = Place {
            types: vec!["t1".into()],
            attr: 2,
        };
        let library = with_case(&library, &body, 7).unwrap();
        let library = with_case(&library, &body, 9).unwrap();
        let library = with_case(&library, &body, 8).unwrap();
        let start = Place {
            types: Vec::new(),
            attr: 0,
        };
        let parts = Parts {
            seq: vec![bytes(1), bytes(1)],
            types: Vec::new(),
        };
        let library = put(&library, &start, parts).unwrap();
        let first = &library.roots[0];
        assert_eq!(first.seq[2].what, user("t2"));
        let record = &first.types[0];
        assert_eq!(
            (record.id.as_str(), record.types[0].id.as_str()),
            ("t2", "t2_7")
        );
        // The cases are in the order of their values.
        let ids: Vec<_> = record.types.iter().map(|ty| ty.id.as_str()).collect();
        assert_eq!(ids, ["t2_7", "t2_8", "t2_9"]);
        let What::Switch(switch) = &record.seq[2].what else {
            panic!("{:?}", record.seq[2]);
        };
        let whats: Vec<_> = switch.cases.iter().map(|(_, what)| what.clone()).collect();
        assert_eq!(
            whats,
            [user("t2_7"), user("t2_8"), user("t2_9"), What::Bytes]
        );
        assert_eq!(cases(&record.seq[2]), 3);
    }

    #[test]
    fn what_is_no_leaf_of_plain_bytes_has_no_reach() {
        assert_eq!(reach(&to_end()), Some(Reach::ToEnd));
        assert_eq!(reach(&bytes(4)), Some(Reach::Fixed(4)));
        let size = Expr::Name(LENGTH.into());
        assert_eq!(reach(&worked(size.clone())), Some(Reach::Worked(size)));
        assert_eq!(reach(&constant(b"ab")), None);
        let repeated = Attr {
            repeat: Some(Repeat::ToEnd),
            ..bytes(2)
        };
        assert_eq!(reach(&repeated), None);
        let null = Library::alone(ty(
            "null",
            Parts {
                seq: vec![constant(b"ab")],
                types: Vec::new(),
            },
        ));
        let place = Place {
            types: Vec::new(),
            attr: 0,
        };
        assert_eq!(put(&null, &place, Parts::default()), None);
        assert_eq!(with_case(&null, &place, 1), None);
    }

    /// Fields that say one name, one for each place of a field where an
    /// expression may stand.
    fn naming(it: &str) -> Vec<Attr> {
        let it = || Expr::Name(it.into());
        let structure = |args: Vec<Expr>| What::User {
            path: vec!["x".into()],
            args,
        };
        let read_by = |on: Expr, case: What| {
            What::Switch(Switch {
                on,
                cases: vec![(Some(Expr::Int(1)), case), (None, What::Bytes)],
            })
        };
        let with = |process: Process| Attr {
            process: Some(process),
            ..bytes(1)
        };
        let valid = Valid {
            eq: Some(it()),
            min: Some(it()),
            max: Some(it()),
            any_of: vec![it(), it()],
            expr: Some(it()),
            in_enum: false,
        };
        let custom = Process::Custom {
            name: "p".into(),
            args: vec![it(), it()],
        };
        vec![
            // Its size, and what it is read by.
            worked(it()),
            Attr {
                what: read_by(it(), What::Bytes),
                ..to_end()
            },
            // The arguments of its structure, in a case too.
            Attr::new(structure(vec![it(), it()])),
            Attr {
                what: read_by(Expr::Int(0), structure(vec![it()])),
                ..to_end()
            },
            // Those of what is undone on its bytes.
            with(Process::Xor(it())),
            with(Process::Rol(it())),
            with(Process::Ror(it())),
            with(custom),
            // What it has to be worth.
            Attr {
                valid: Some(valid),
                ..bytes(1)
            },
            // How many times it is read, and until what.
            Attr {
                repeat: Some(Repeat::Times(it())),
                ..bytes(1)
            },
            Attr {
                repeat: Some(Repeat::Until(it())),
                ..bytes(1)
            },
            // When it is there, and what `_parent` is inside it.
            Attr {
                cond: Some(it()),
                ..bytes(1)
            },
            Attr {
                parent: Some(it()),
                ..bytes(1)
            },
        ]
    }

    /// A description of a first field of this name, then of these.
    fn after(first: &str, rest: Vec<Attr>) -> Library {
        let one = Prim::from_name("u1").unwrap();
        let mut seq = vec![named(first, number(one))];
        seq.extend(rest);
        let parts = Parts {
            seq,
            types: Vec::new(),
        };
        Library::alone(ty("null", parts))
    }

    #[test]
    fn a_name_is_followed_in_every_place_where_an_expression_stands() {
        // The first field has a name that is not that of its place, and
        // every expression says it.
        let mut library = after("old", naming("old"));
        name(&mut library);
        // The same, written with the name of its place: nothing to follow.
        let mut expected = after("f0", naming("f0"));
        name(&mut expected);
        assert_eq!(library, expected);
        assert_eq!(expected.roots[0].seq[0].id.as_deref(), Some("f0"));
        // The names that the expressions are made of are read in the same
        // places: twenty times the field.
        let names = named_in(&library.roots[0], "null").unwrap();
        assert_eq!(names, vec!["f0"; 20]);
    }

    #[test]
    fn a_name_is_followed_through_every_kind_of_expression() {
        use trame_core::expr::UnOp;
        let every = |it: &str| {
            let it = || Box::new(Expr::Name(it.into()));
            let stream = Box::new(Expr::Name("_io".into()));
            let text = Expr::Interp(vec![Expr::Str("a".into()), *it()]);
            let label = Expr::EnumLit {
                path: vec!["e".into()],
                label: "v".into(),
            };
            Expr::Array(vec![
                Expr::Int(1),
                Expr::Float(1.5),
                Expr::Str("old".into()),
                Expr::Bool(true),
                label,
                Expr::Unary(UnOp::Neg, it()),
                Expr::Binary(BinOp::Add, Box::new(Expr::Int(1)), it()),
                Expr::Ternary(it(), it(), it()),
                Expr::Index(it(), it()),
                Expr::Call(it(), "to_s".into(), vec![*it()]),
                // A member of a stream, and the two names that are kept.
                Expr::Member(stream, "size".into()),
                Expr::Member(it(), TAG.into()),
                Expr::Member(Box::new(text), LENGTH.into()),
            ])
        };
        let mut library = after("old", vec![worked(every("old"))]);
        name(&mut library);
        let mut expected = after("f0", vec![worked(every("f0"))]);
        name(&mut expected);
        // A text that is the old name is no name: it stays.
        assert_eq!(library, expected);
        let names = named_in(&library.roots[0], "null").unwrap();
        let fields = names.iter().filter(|name| *name == "f0").count();
        assert_eq!((fields, names.len()), (11, 12), "{names:?}");
    }

    #[test]
    fn what_a_search_has_no_rule_for_is_an_error_and_says_where() {
        use trame_core::expr::UnOp;
        use trame_core::hash::Hash;
        use trame_core::model::{
            Codec, Instance, InstanceBody, Joined, Layer, Level, Meaning, Param, Quantity, Region,
            Relation, Text,
        };
        let it = || Box::new(Expr::Name("f0".into()));
        let cast = || Expr::Cast(it(), "u1".into());
        let deep = Expr::Binary(
            BinOp::Add,
            Box::new(Expr::Int(1)),
            Box::new(Expr::Unary(UnOp::Neg, Box::new(cast()))),
        );
        let size_of = Expr::SizeOf {
            ty: "t".into(),
            bits: false,
        };
        let composite = What::Composite {
            hash: Hash::of(b"composite"),
            args: Vec::new(),
            types: Vec::new(),
        };
        let read_by = |key: Expr, case: What| Attr {
            what: What::Switch(Switch {
                on: Expr::Name("f0".into()),
                cases: vec![(Some(key), case), (None, What::Bytes)],
            }),
            ..to_end()
        };
        let inner = What::Switch(Switch {
            on: Expr::Int(0),
            cases: vec![(None, What::Bytes)],
        });
        let joined = Joined {
            of: Expr::Name("f0".into()),
            each: Expr::Name("_".into()),
            cond: None,
        };
        let far = What::User {
            path: vec!["a".into(), "b".into()],
            args: Vec::new(),
        };
        let fields: Vec<(Attr, &str)> = vec![
            // In an expression, at any depth.
            (worked(cast()), "a cast to a type in an expression"),
            (worked(deep), "a cast to a type in an expression"),
            (worked(size_of), "the size of a type in an expression"),
            (
                worked(Expr::Member(it(), "other".into())),
                "a member of what is no stream in an expression",
            ),
            // What a field reads.
            (Attr::new(composite), "a composite"),
            (
                Attr::new(What::TypeParam("t".into())),
                "a type that the use gives",
            ),
            (
                Attr::new(What::Text(Text::Ahead(Box::new(What::Bytes)))),
                "text of a syntax",
            ),
            (read_by(Expr::Int(1), inner), "a `switch-on` in a case"),
            (
                read_by(Expr::Name("f0".into()), What::Bytes),
                "a case that is no whole number",
            ),
            (Attr::new(far), "a type named from another type"),
            // What a field says besides.
            (
                Attr {
                    relation: Some(Relation::is(Quantity::Len(Region::field("f0")))),
                    ..bytes(1)
                },
                "a relation",
            ),
            (
                Attr {
                    layers: vec![Layer::new(Codec::Hex, Level::Frozen)],
                    ..bytes(1)
                },
                "a layer",
            ),
            (
                Attr {
                    joined: Some(joined),
                    ..bytes(1)
                },
                "bytes that are joined",
            ),
            (
                Attr {
                    means: Some(Meaning::Number { base: 10 }),
                    ..bytes(1)
                },
                "what a text means",
            ),
        ];
        for (attr, what) in fields {
            let mut library = after("f0", vec![named("f1", attr)]);
            let no_rule = NoRule {
                what,
                at: "null/f1".into(),
            };
            // The names are not read either, in the views.
            assert_eq!(named_in(&library.roots[0], "null").err(), {
                let renaming = [
                    "a case that is no whole number",
                    "a type named from another type",
                ];
                (!renaming.contains(&what)).then(|| no_rule.clone())
            });
            assert_eq!(super::name(&mut library), Err(no_rule));
        }
        // What a type says besides its sequence.
        let instance = Instance {
            id: "i".into(),
            body: InstanceBody::Value {
                value: Expr::Int(1),
                enum_name: None,
                cond: None,
                evidence: None,
            },
        };
        let param = Param {
            id: "p".into(),
            ty: None,
            enum_name: None,
        };
        let chosen = Endian::Switch(Switch {
            on: Expr::Int(1),
            cases: Vec::new(),
        });
        let types: Vec<(Type, &str)> = vec![
            (
                Type {
                    instances: vec![instance],
                    ..Type::default()
                },
                "an instance",
            ),
            (
                Type {
                    params: vec![param],
                    ..Type::default()
                },
                "a parameter",
            ),
            (
                Type {
                    endian: Some(chosen),
                    ..Type::default()
                },
                "a byte order chosen by a value",
            ),
        ];
        for (more, what) in types {
            // In the first type, and in one that a field reads.
            let mut library = after("f0", vec![to_end()]);
            let first = library.roots[0].clone();
            library.roots[0] = Type {
                id: first.id.clone(),
                seq: first.seq.clone(),
                ..more.clone()
            };
            let at = "null".to_string();
            assert_eq!(super::name(&mut library), Err(NoRule { what, at }));
            let nested = Type {
                id: "x".into(),
                seq: vec![to_end()],
                ..more
            };
            let mut library = after("f0", vec![Attr::new(user("x"))]);
            library.roots[0].types.push(nested);
            let at = "null::t1".to_string();
            assert_eq!(super::name(&mut library), Err(NoRule { what, at }));
        }
        let no_rule = NoRule {
            what: "a relation",
            at: "null::t1/f0".into(),
        };
        assert_eq!(
            no_rule.to_string(),
            "the search has no rule for a relation, in null::t1/f0"
        );
        // A byte order that is written is no choice.
        let mut library = after("f0", vec![to_end()]);
        library.roots[0].endian = Some(Endian::Fixed(trame_core::prim::Order::Big));
        assert_eq!(super::name(&mut library), Ok(()));
    }

    #[test]
    fn a_change_of_what_has_no_rule_is_an_error_and_a_change_refused_is_none() {
        let one = Prim::from_name("u1").unwrap();
        let cast = Expr::Cast(Box::new(Expr::Name("f0".into())), "u1".into());
        let mut library = after("f0", vec![bytes(8), worked(cast)]);
        library.roots[0].seq[0] = named("f0", bytes(1));
        library.roots[0].seq[1].id = Some("f1".into());
        library.roots[0].seq[2].id = Some("f2".into());
        let no_rule = Err(NoRule {
            what: "a cast to a type in an expression",
            at: "null/f2".into(),
        });
        let size = Expr::Name("f0".into());
        let parts = || Parts {
            seq: vec![bytes(2), bytes(6)],
            types: Vec::new(),
        };
        // Each change looks for what names the field, or names the
        // description again: it sees the cast.
        assert_eq!(super::put(&library, &at(1), parts()), no_rule);
        assert_eq!(super::replace(&library, &at(0), vec![bits(8)]), no_rule);
        let number = Some((0, one));
        assert_eq!(super::with_sized(&library, &at(1), &size, number), no_rule);
        let switched = super::with_switch(&library, &at(1), "f0", 7, 0, number);
        assert_eq!(switched, no_rule);
        assert_eq!(super::with_case(&library, &at(1), 7), no_rule);
        // A change that is refused is refused before any name: nothing.
        assert_eq!(super::put(&library, &at(9), parts()), Ok(None));
        assert_eq!(super::replace(&library, &at(9), vec![bits(8)]), Ok(None));
        assert_eq!(super::with_sized(&library, &at(9), &size, None), Ok(None));
        let switched = super::with_switch(&library, &at(9), "f0", 7, 0, None);
        assert_eq!(switched, Ok(None));
        assert_eq!(super::with_case(&library, &at(9), 7), Ok(None));
    }

    #[test]
    fn a_field_is_followed_when_a_leaf_before_it_becomes_several() {
        // Each field that is followed has a size of its own. The first type
        // reads records, whose body is read by the value of another field,
        // in a type of its own when it is 5.
        let case = Parts {
            seq: vec![bytes(19), to_end()],
            types: Vec::new(),
        };
        let tag = Attr {
            what: What::Number(Number::Exact(Prim::from_name("u1").unwrap())),
            ..named("tag", bytes(1))
        };
        let body = Attr {
            what: What::Switch(Switch {
                on: Expr::Name("tag".into()),
                cases: vec![(Some(Expr::Int(5)), user("case")), (None, What::Bytes)],
            }),
            ..worked(Expr::Int(30))
        };
        let record = Parts {
            seq: vec![
                bytes(17),
                Attr {
                    extent: None,
                    ..tag
                },
                body,
                to_end(),
            ],
            types: vec![ty("case", case)],
        };
        let records = Attr {
            what: user("record"),
            ..bytes(60)
        };
        let first = Parts {
            seq: vec![bytes(11), worked(left()), records, bytes(13), to_end()],
            types: vec![ty("record", record)],
        };
        let mut library = Library::alone(ty("null", first));
        name(&mut library);
        let at = |types: &[&str], attr: usize| Place {
            types: types.iter().map(|id| id.to_string()).collect(),
            attr,
        };
        let fields = [
            (at(&[], 0), 11),
            (at(&[], 3), 13),
            (at(&["t2"], 0), 17),
            (at(&["t2", "t2_5"], 0), 19),
        ];
        let size = |library: &Library, place: &Place| {
            let field = type_at(library, &place.types).unwrap().seq.get(place.attr);
            fixed(field.unwrap()).unwrap()
        };
        assert!(
            fields
                .iter()
                .all(|(of, count)| size(&library, of) == *count)
        );
        let parts = || Parts {
            seq: vec![bytes(1), bytes(2), to_end()],
            types: Vec::new(),
        };
        let leaves = [
            at(&[], 0),
            at(&[], 1),
            at(&[], 4),
            at(&["t2"], 0),
            at(&["t2"], 2),
            at(&["t2"], 3),
            at(&["t2", "t2_5"], 1),
        ];
        for leaf in &leaves {
            let sized = |attr: &Attr| reach(attr) == Some(Reach::Worked(Expr::Int(30)));
            let of = &type_at(&library, &leaf.types).unwrap().seq[leaf.attr];
            let changed = [
                put(&library, leaf, parts()),
                with_sized(&library, leaf, &Expr::Int(1), None),
                sized(of).then(|| with_case(&library, leaf, 3)).flatten(),
                sized(of).then(|| with_case(&library, leaf, 9)).flatten(),
            ];
            assert!(changed[0].is_some());
            for after in changed.iter().flatten() {
                for (field, count) in fields.iter().filter(|(field, _)| field != leaf) {
                    let now = follow(&library, after, leaf, field).expect("the field");
                    assert_eq!(size(after, &now), *count, "{leaf:?} {field:?}");
                }
            }
            // Where the second of the fields that were put is.
            let after = changed[0].as_ref().unwrap();
            let second = put_at(&library, after, leaf, 1).expect("the field");
            assert_eq!(size(after, &second), 2, "{leaf:?}");
        }
        // The fields after the leaf are two places further, and the type
        // that one of them reads has another name.
        let after = put(&library, &at(&[], 0), parts()).unwrap();
        let of = |field: &Place| follow(&library, &after, &at(&[], 0), field);
        assert_eq!(of(&at(&[], 3)), Some(at(&[], 5)));
        assert_eq!(of(&at(&["t2", "t2_5"], 0)), Some(at(&["t4", "t2_5"], 0)));
        let path = |place: &Place| super::path(&after, place);
        assert_eq!(
            path(&at(&["t4", "t2_5"], 0)).as_deref(),
            Some("null::t4::t2_5/f0")
        );
        // A field that is in no type of the description, and one of a type
        // that has fewer: nothing, and not another field.
        assert_eq!(of(&at(&["t9"], 0)), None);
        assert_eq!(path(&at(&[], 9)), None);
        assert_eq!(path(&at(&["t9"], 0)), None);
    }

    #[test]
    fn the_start_is_the_null_of_the_scorer_with_the_names_of_a_search() {
        let mut null = trame_score::null();
        name(&mut null);
        assert_eq!(start(), null);
        assert_eq!(start().roots[0].seq[0].id.as_deref(), Some("f0"));
    }
}
