//! What a search writes of a description: the fields it puts in the place
//! of a leaf, where a leaf is in the model, and the names it gives.
//!
//! The names say where a thing is and nothing else: a field is `f` and its
//! place in its type, a type is `t` and the place of the field that reads
//! it, with the value of its case when it is one. The two fields that
//! expressions name keep their names: `tag` and `length`. So two searches
//! that come to the same description by other ways write the same library,
//! and it is known to have been seen.

use trame_core::expr::{BinOp, Expr};
use trame_core::model::{Attr, Extent, Library, Number, Repeat, Size, Switch, Type, Valid, What};
use trame_core::prim::Prim;

/// The name of the field of a record that says what the record is.
pub(crate) const TAG: &str = "tag";
/// The name of the field of a record that says how long it is.
pub(crate) const LENGTH: &str = "length";

/// Where a leaf is in a description.
#[derive(Clone, Debug, PartialEq, Eq)]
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

/// How many bytes a field takes, when the description fixes them: bytes of
/// a size that is written as a number, or a number.
fn fixed(attr: &Attr) -> Option<u64> {
    let sized = match &attr.extent {
        Some(Extent::Sized { size, .. }) => Some(size),
        _ => None,
    };
    match (&attr.what, sized) {
        (What::Bytes, Some(Size::Bytes(Expr::Int(count)))) => u64::try_from(*count).ok(),
        (What::Number(Number::Exact(prim)), None) => Some(prim.size() as u64),
        _ => None,
    }
}

/// Whether a field is there when there is room for it and absent
/// otherwise: its condition is that the stream has as many bytes left as
/// the field takes.
pub(crate) fn has_room(attr: &Attr) -> bool {
    // Bits are read from one byte or two: the first field of bits made of
    // a field keeps its condition.
    let bits = matches!(attr.what, What::Bits { .. }) && attr.extent.is_none();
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

/// The type at a place, to read it.
pub(crate) fn type_at<'a>(library: &'a Library, types: &[String]) -> Option<&'a Type> {
    let mut ty = library.roots.first()?;
    for id in types {
        ty = ty.types.iter().find(|one| one.id == *id)?;
    }
    Some(ty)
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
        let reads = |attr: &&Attr| match &attr.what {
            What::User { path, .. } => path.first() == Some(id),
            _ => false,
        };
        let mut fields = ty.seq.iter().filter(reads);
        let (Some(field), None) = (fields.next(), fields.next()) else {
            return false;
        };
        let nested = ty.types.iter().find(|one| one.id == *id);
        match nested {
            Some(nested) if field.repeat.is_none() && field.cond.is_none() => ty = nested,
            _ => return false,
        }
    }
    true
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
        _ => false,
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
        _ => return None,
    };
    (plain && untouched).then(|| match size {
        Size::ToEnd => Reach::ToEnd,
        Size::Bytes(Expr::Int(count)) if *count >= 0 => {
            Reach::Fixed(u64::try_from(*count).unwrap_or(u64::MAX))
        }
        Size::Bytes(size) => Reach::Worked(size.clone()),
    })
}

/// The description with these fields in the place of a leaf. A leaf whose
/// size is worked out, or that is what a `switch-on` reads when no case is
/// taken, keeps its place: the fields are those of a type of their own,
/// read there. Nothing when the place is that of no leaf.
pub(crate) fn put(library: &Library, place: &Place, parts: Parts) -> Option<Library> {
    let mut library = library.clone();
    let ty = type_at_mut(&mut library, &place.types)?;
    let attr = ty.seq.get(place.attr)?;
    let in_place = matches!(reach(attr)?, Reach::ToEnd | Reach::Fixed(_));
    if in_place && attr.what == What::Bytes {
        ty.seq.splice(place.attr..=place.attr, parts.seq);
        ty.types.extend(parts.types);
    } else {
        let new = format!("new{}", ty.types.len());
        match &mut ty.seq[place.attr].what {
            What::Switch(switch) => {
                let default = switch.cases.iter_mut().find(|(key, _)| key.is_none())?;
                default.1 = user(&new);
            }
            what => *what = user(&new),
        }
        ty.types.push(self::ty(&new, parts));
    }
    name(&mut library);
    Some(library)
}

/// The description with these fields in the place of one: a number or
/// bits in the place of a leaf, in its sequence. The first keeps the
/// condition of the field. One field in the place of one is the same
/// field, which keeps its name: the expressions that name it name it
/// still. They keep nothing else of it. The field is plain bytes, a number
/// or bits: bytes that are read by a field are more than the leaf that
/// their other values are.
pub(crate) fn replace(library: &Library, place: &Place, mut fields: Vec<Attr>) -> Option<Library> {
    let mut library = library.clone();
    let ty = type_at_mut(&mut library, &place.types)?;
    let attr = ty.seq.get(place.attr)?;
    let leaf = matches!(attr.what, What::Bytes | What::Number(_) | What::Bits { .. });
    let alone = fields.len() == 1;
    let first = fields.first_mut().filter(|_| leaf)?;
    first.cond = attr.cond.clone();
    first.id = attr.id.clone().filter(|_| alone);
    ty.seq.splice(place.attr..=place.attr, fields);
    name(&mut library);
    Some(library)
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
/// read before. What is left is the size of the leaf less the expression.
/// A field of plain bytes that the expression names becomes the number
/// that it is read as.
pub(crate) fn with_sized(
    library: &Library,
    place: &Place,
    size: &Expr,
    number: Option<(usize, Prim)>,
) -> Option<Library> {
    let mut library = library.clone();
    let ty = type_at_mut(&mut library, &place.types)?;
    let attr = ty.seq.get(place.attr)?;
    let less = |all: Expr| Expr::Binary(BinOp::Sub, Box::new(all), Box::new(size.clone()));
    let rest = match reach(attr).filter(|_| attr.what == What::Bytes && attr.cond.is_none())? {
        Reach::ToEnd => to_end(),
        Reach::Fixed(count) => worked(less(Expr::Int(i128::from(count)))),
        Reach::Worked(all) => worked(less(all)),
    };
    ty.seq
        .splice(place.attr..=place.attr, [worked(size.clone()), rest]);
    number_at(ty, number)?;
    name(&mut library);
    Some(library)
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
) -> Option<Library> {
    let mut library = library.clone();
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
        (_, 0) => None,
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
    number_at(ty, number)?;
    name(&mut library);
    Some(library)
}

/// The description with one case more where a leaf is: the bytes that are
/// read there when the tag of the record is worth `value` are a type of
/// their own, which is bytes to the end.
pub(crate) fn with_case(library: &Library, place: &Place, value: u64) -> Option<Library> {
    let mut library = library.clone();
    let ty = type_at_mut(&mut library, &place.types)?;
    let new = format!("new{}", ty.types.len());
    let case = (Some(Expr::Int(i128::from(value))), user(&new));
    match &mut ty.seq.get_mut(place.attr)?.what {
        What::Switch(switch) => {
            // The cases are in the order of their values, whatever the
            // order they were found in.
            let after = |(key, _): &(Option<Expr>, What)| match key {
                Some(Expr::Int(other)) => *other > i128::from(value),
                _ => true,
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
        _ => return None,
    }
    let parts = Parts {
        seq: vec![to_end()],
        types: Vec::new(),
    };
    ty.types.push(self::ty(&new, parts));
    name(&mut library);
    Some(library)
}

/// How many cases the `switch-on` of a field has, that of no case aside.
pub(crate) fn cases(attr: &Attr) -> usize {
    match &attr.what {
        What::Switch(switch) => switch.cases.iter().filter(|(key, _)| key.is_some()).count(),
        _ => 0,
    }
}

/// Gives every field and every type of the first description the name that
/// says where it is.
pub(crate) fn name(library: &mut Library) {
    if let Some(first) = library.roots.first_mut() {
        name_type(first);
    }
}

/// Gives the names of an expression the names that their fields took: all
/// at once, so that a name that one field left and another took is not
/// mistaken.
fn rename(expr: &mut Expr, fields: &[(String, String)]) {
    match expr {
        Expr::Name(name) => {
            if let Some((_, new)) = fields.iter().find(|(old, _)| old == name) {
                *name = new.clone();
            }
        }
        Expr::Unary(_, inner) => rename(inner, fields),
        Expr::Binary(_, left, right) => {
            rename(left, fields);
            rename(right, fields);
        }
        _ => {}
    }
}

fn name_type(ty: &mut Type) {
    let mut renamed: Vec<(String, String)> = Vec::new();
    // The fields that change their name: an expression of the sequence
    // that names one follows it.
    let mut fields: Vec<(String, String)> = Vec::new();
    for (place, attr) in ty.seq.iter_mut().enumerate() {
        let keeps = matches!(attr.id.as_deref(), Some(TAG | LENGTH));
        if !keeps {
            let new = format!("f{place}");
            if let Some(old) = attr.id.replace(new.clone())
                && old != new
            {
                fields.push((old, new));
            }
        }
        let mut rename = |what: &mut What, new: String| {
            if let What::User { path, .. } = what
                && let [id] = &mut path[..]
            {
                renamed.push((std::mem::replace(id, new.clone()), new));
            }
        };
        match &mut attr.what {
            What::Switch(switch) => {
                for (key, what) in &mut switch.cases {
                    let case = match key {
                        Some(Expr::Int(value)) => format!("t{place}_{value}"),
                        _ => format!("t{place}_else"),
                    };
                    rename(what, case);
                }
            }
            what => rename(what, format!("t{place}")),
        }
    }
    for attr in &mut ty.seq {
        if let Some(Extent::Sized {
            size: Size::Bytes(size),
            ..
        }) = &mut attr.extent
        {
            rename(size, &fields);
        }
        if let What::Switch(switch) = &mut attr.what {
            rename(&mut switch.on, &fields);
        }
    }
    // Each type takes the name of the field that reads it, whatever the
    // names that the others had.
    let old: Vec<String> = ty.types.iter().map(|one| one.id.clone()).collect();
    for (nested, old) in ty.types.iter_mut().zip(old) {
        if let Some((_, new)) = renamed.iter().find(|(was, _)| *was == old) {
            nested.id = new.clone();
        }
        name_type(nested);
    }
    ty.types.sort_by(|one, other| one.id.cmp(&other.id));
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
        let records = Attr {
            repeat: Some(match self.until {
                Some(tag) => Repeat::Until(tag_is(tag)),
                None => Repeat::ToEnd,
            }),
            ..Attr::new(user("record"))
        };
        Parts {
            seq: vec![records],
            types: vec![ty("record", record)],
        }
    }
}

#[cfg(test)]
mod tests {
    use trame_core::expr::parse;

    use super::*;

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
        let two = replace(&chain, &length, vec![bits(3), bits(13)]).unwrap();
        assert_eq!(ids(&two), [TAG, "f1", "f2", "f3"]);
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
}
