//! Descriptions that are close to the truth of a format and are not it,
//! each made by one change.
//!
//! What scores the most has to be what is closest to the truth. A search
//! shows whether it is on the candidates that it reaches; the descriptions
//! made here show it without one, next to the truth, where a rule that is
//! wrong is seen first.
//!
//! A change is of a construct of the model, and is tried wherever the truth
//! has that construct: nothing here knows a format. It says nothing of
//! whether what it makes is possible: a length that is cut in two is a name
//! that the bytes after it lose, and the description is then none. Whoever
//! makes them reads the files with each.
//!
//! Some are as true as the truth: two fields of plain bytes made one say as
//! much of the files, in fewer words. They are made as the others are, and
//! are not told apart: what the files show is all that a score has.
//!
//! A change drops what was said of the whole field and cannot be said of a
//! piece of it: its enum, its `valid`, its relation. The first piece keeps
//! the name of the field, which the expressions that name it then read.

use std::collections::{BTreeMap, BTreeSet};
use std::ops::Range;

use trame_core::expr::{BinOp, Expr};
use trame_core::model::{Attr, Endian, Extent, Library, Number, Repeat, Size, Type, Valid, What};
use trame_core::prim::{Kind, Order, Prim};

use super::rng::{Rng, mix};
use super::say::{expr, extent};

/// What is changed of a truth.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Change {
    /// Two fields that follow one another are one: constants a longer
    /// constant, text of one encoding text, bits more bits, and anything
    /// else plain bytes.
    Joined,
    /// One field is two that follow one another. A number is cut in numbers
    /// where the pieces have the width of one.
    Cut,
    /// The boundary between two fields is one byte further, or one byte
    /// sooner; one bit, between two fields of bits. A constant is not made
    /// longer than what is known to be constant.
    Moved,
    /// A constant without its last byte, or without its first, which are
    /// plain bytes.
    Shortened,
    /// A constant is plain bytes.
    Plain,
    /// A field that varies is said to be one of the values that the files
    /// seen have there: an accident of the sample.
    Accident,
    /// A `valid` is not said.
    Unchecked,
    /// What a length sizes is bytes to the end, and so is what follows it.
    Unsized,
    /// The same of what goes up to a terminator.
    Unended,
    /// The same of what a count repeats.
    Uncounted,
    /// The same of what is repeated to the end or until something holds.
    Unrepeated,
    /// A number is read in the other order of bytes.
    Order,
    /// A number is half as wide, and the bytes left are plain; or twice as
    /// wide, with bytes of the field after it. Of numbers in a row, as many
    /// bytes are read, in twice as many numbers or in half as many.
    Width,
    /// The template of what repeats is turned by one field: its first
    /// field stands before the repetition, and each time round starts one
    /// field later.
    Turned,
}

impl Change {
    pub const ALL: [Change; 14] = [
        Change::Joined,
        Change::Cut,
        Change::Moved,
        Change::Shortened,
        Change::Plain,
        Change::Accident,
        Change::Unchecked,
        Change::Unsized,
        Change::Unended,
        Change::Uncounted,
        Change::Unrepeated,
        Change::Order,
        Change::Width,
        Change::Turned,
    ];

    /// The change in a few words, as a table has it.
    pub fn name(self) -> &'static str {
        match self {
            Change::Joined => "two fields made one",
            Change::Cut => "a field cut in two",
            Change::Moved => "a boundary moved by one",
            Change::Shortened => "a constant shortened",
            Change::Plain => "a constant as plain bytes",
            Change::Accident => "the values seen as a valid",
            Change::Unchecked => "a valid dropped",
            Change::Unsized => "a length dropped",
            Change::Unended => "a terminator dropped",
            Change::Uncounted => "a count dropped",
            Change::Unrepeated => "a repetition dropped",
            Change::Order => "the other byte order",
            Change::Width => "another width",
            Change::Turned => "a record turned by one field",
        }
    }
}

/// A description that is one change away from a truth.
#[derive(Clone, Debug, PartialEq)]
pub struct Neighbour {
    pub change: Change,
    /// The field that is changed, or the first of them, by its path in the
    /// truth as a leaf tells it.
    pub at: String,
    pub library: Library,
}

/// The most neighbours of one kind that are made of a truth. Past it, as
/// many are drawn, from [`DRAW`]: at even steps along the description, a
/// change that comes in twos, as a boundary moved each way, may be taken
/// one way only.
pub const MOST: usize = 16;

/// The seed of the neighbours that are drawn.
pub const DRAW: u64 = 0x7472_616d_6572;

/// The most values that are said to be all those of a field, and how many
/// bytes one has at most.
pub const VALUES: usize = 256;
pub const VALUE_BYTES: usize = 8;

/// What the files seen have in each field, by the path of the field: the
/// bytes of each of its leaves.
pub type Seen = BTreeMap<String, BTreeSet<Vec<u8>>>;

/// How many bytes, or bits, a field takes, when the field itself says so.
#[derive(Clone, Debug, PartialEq)]
enum Wide {
    /// So many in every file.
    Bytes(usize),
    /// As many as an expression is worth.
    Said(Expr),
    /// All that is left.
    ToEnd,
    /// So many bits.
    Bits(u8),
}

/// The order of the bytes of a number, when the description says one: a
/// number of one byte has none, nor has one whose type chooses it in each
/// file.
fn order_of(number: Number, around: Option<Order>) -> Option<Order> {
    match number {
        Number::Exact(prim) => prim.order(),
        Number::Default { bytes: 1, .. } => None,
        Number::Default { .. } => around,
    }
}

fn kind_of(number: Number) -> (Kind, usize) {
    match number {
        Number::Exact(prim) => (prim.kind(), prim.size()),
        Number::Default { kind, bytes } => (kind, bytes),
    }
}

/// A whole number of this kind, so many bytes wide and in this order, when
/// there is one. Without an order, it is said as `like` says its own.
fn whole(like: Number, bytes: usize, order: Option<Order>) -> Option<Number> {
    let (kind, _) = kind_of(like);
    let known = |prim: &&Prim| {
        let alike = (prim.kind(), prim.size()) == (kind, bytes);
        alike && (bytes == 1 || prim.order() == order)
    };
    if kind == Kind::Float {
        return None;
    }
    match (like, order) {
        (Number::Default { .. }, None) if bytes > 1 => Prim::ALL
            .iter()
            .any(|prim| (prim.kind(), prim.size()) == (kind, bytes))
            .then_some(Number::Default { kind, bytes }),
        _ => Prim::ALL.iter().find(known).copied().map(Number::Exact),
    }
}

/// A field with nothing around it but its name and its condition: one that
/// is read once, in the bytes that it says and as they are.
fn is_bare(attr: &Attr) -> bool {
    attr.repeat.is_none()
        && attr.process.is_none()
        && attr.layers.is_empty()
        && attr.joined.is_none()
        && attr.means.is_none()
}

fn wide(attr: &Attr) -> Option<Wide> {
    if !is_bare(attr) {
        return None;
    }
    match (&attr.what, &attr.extent) {
        (What::Magic(bytes), None) => Some(Wide::Bytes(bytes.len())),
        (What::Number(number), None) => Some(Wide::Bytes(kind_of(*number).1)),
        (What::Bits { width, .. }, None) => Some(Wide::Bits(*width)),
        (
            What::Bytes
            | What::Str {
                zero_ended: false, ..
            },
            Some(Extent::Sized {
                size,
                terminator: None,
                pad_right: None,
            }),
        ) => Some(match size {
            Size::ToEnd => Wide::ToEnd,
            Size::Bytes(Expr::Int(bytes)) => Wide::Bytes(usize::try_from(*bytes).ok()?),
            Size::Bytes(said) => Wide::Said(said.clone()),
        }),
        _ => None,
    }
}

/// A field that reads this, in the place of `attr`: under its condition,
/// and with a name of its own when it is not its first piece.
fn stands(attr: &Attr, what: What, wide: Wide, place: usize) -> Attr {
    let extent = match (&what, wide) {
        (What::Bytes | What::Str { .. }, Wide::Bytes(bytes)) => {
            extent(Size::Bytes(Expr::Int(bytes as i128)))
        }
        (_, Wide::Said(said)) => extent(Size::Bytes(said)),
        (_, Wide::ToEnd) => extent(Size::ToEnd),
        _ => None,
    };
    let id = attr.id.as_ref().map(|id| match place {
        0 => id.clone(),
        _ => format!("{id}_{}", place + 1),
    });
    Attr {
        id,
        extent,
        cond: attr.cond.clone(),
        ..Attr::new(what)
    }
}

/// What some bytes of a field of a known width are read as: what the field
/// was where that can be, plain bytes where it cannot.
fn piece(attr: &Attr, bytes: Range<usize>, around: Option<Order>, place: usize) -> Attr {
    let long = bytes.len();
    let what = match &attr.what {
        What::Magic(all) => match all.get(bytes) {
            Some(some) => What::Magic(some.to_vec()),
            None => What::Bytes,
        },
        What::Number(number) if kind_of(*number).1 == long => What::Number(*number),
        What::Number(number) if long < kind_of(*number).1 => {
            let part = whole(*number, long, order_of(*number, around));
            part.map_or(What::Bytes, What::Number)
        }
        text @ What::Str { .. } => text.clone(),
        _ => What::Bytes,
    };
    stands(attr, what, Wide::Bytes(long), place)
}

/// An expression and so many bytes more, or less.
fn more(said: &Expr, bytes: i128) -> Expr {
    let op = if bytes < 0 { BinOp::Sub } else { BinOp::Add };
    let by = Expr::Int(bytes.abs());
    Expr::Binary(op, Box::new(said.clone()), Box::new(by))
}

/// The two pieces of a field cut after `at` bytes, or bits.
fn cut(attr: &Attr, wide: &Wide, at: usize, around: Option<Order>) -> Option<[Attr; 2]> {
    let as_it_is = |wide: Wide, place: usize| stands(attr, attr.what.clone(), wide, place);
    match wide {
        Wide::Bytes(all) => Some([
            piece(attr, 0..at, around, 0),
            piece(attr, at..*all, around, 1),
        ]),
        Wide::Said(said) => Some([
            as_it_is(Wide::Bytes(at), 0),
            as_it_is(Wide::Said(more(said, -(at as i128))), 1),
        ]),
        Wide::ToEnd => Some([as_it_is(Wide::Bytes(at), 0), as_it_is(Wide::ToEnd, 1)]),
        Wide::Bits(all) => {
            let What::Bits { order, .. } = attr.what else {
                return None;
            };
            let some = |width: u8, place: usize| {
                stands(attr, What::Bits { width, order }, Wide::Bits(width), place)
            };
            let at = u8::try_from(at).ok()?;
            Some([some(at, 0), some(all.checked_sub(at)?, 1)])
        }
    }
}

/// Where a field is cut: everywhere in a short one, else after its first
/// byte, at half and before its last; bits at half; bytes of a length that
/// is not known, after the first.
fn cuts(wide: &Wide) -> Vec<usize> {
    match wide {
        Wide::Bytes(all @ 0..=8) => (1..*all).collect(),
        Wide::Bytes(all) => vec![1, all / 2, all - 1],
        Wide::Said(_) | Wide::ToEnd => vec![1],
        Wide::Bits(0 | 1) => Vec::new(),
        Wide::Bits(all) => vec![usize::from(*all) / 2],
    }
}

/// Two fields that follow one another as one.
fn joined(first: &Attr, next: &Attr) -> Option<Attr> {
    if first.cond != next.cond {
        return None;
    }
    let both = |one: &Expr, other: &Expr| {
        Expr::Binary(BinOp::Add, Box::new(one.clone()), Box::new(other.clone()))
    };
    let wide = match (wide(first)?, wide(next)?) {
        (Wide::Bits(one), Wide::Bits(other)) => {
            Wide::Bits(one.checked_add(other).filter(|all| *all <= 64)?)
        }
        (Wide::Bits(_), _) | (_, Wide::Bits(_)) | (Wide::ToEnd, _) => return None,
        (Wide::Bytes(one), Wide::Bytes(other)) => Wide::Bytes(one + other),
        (Wide::Bytes(bytes), Wide::Said(said)) | (Wide::Said(said), Wide::Bytes(bytes)) => {
            Wide::Said(more(&said, bytes as i128))
        }
        (Wide::Said(one), Wide::Said(other)) => Wide::Said(both(&one, &other)),
        (_, Wide::ToEnd) => Wide::ToEnd,
    };
    let what = match (&first.what, &next.what) {
        (What::Magic(one), What::Magic(other)) => What::Magic([&one[..], other].concat()),
        (What::Bits { order: one, .. }, What::Bits { order: other, .. }) => {
            let Wide::Bits(width) = wide else {
                return None;
            };
            let order = *one;
            (one == other).then_some(What::Bits { width, order })?
        }
        (text @ What::Str { .. }, other) if text == other => text.clone(),
        _ => What::Bytes,
    };
    Some(stands(first, what, wide, 0))
}

/// Two fields that follow one another with the boundary between them one
/// further, or one sooner.
fn moved(first: &Attr, next: &Attr, further: bool, around: Option<Order>) -> Option<[Attr; 2]> {
    let step = if further { 1 } else { -1 };
    // A field that is `by` longer: at its end when it is the first, at its
    // start when it is the next. Nothing when no byte of it is left, or
    // when it would be a constant of bytes that nobody said.
    let other = |attr: &Attr, by: i128, is_first: bool| -> Option<Attr> {
        let place = 0;
        match wide(attr)? {
            Wide::Bytes(all) => {
                let long = usize::try_from(all as i128 + by)
                    .ok()
                    .filter(|long| *long > 0)?;
                if by < 0 {
                    let kept = if is_first { 0..long } else { 1..all };
                    return Some(piece(attr, kept, around, place));
                }
                match &attr.what {
                    What::Magic(_) => None,
                    text @ What::Str { .. } => {
                        Some(stands(attr, text.clone(), Wide::Bytes(long), place))
                    }
                    _ => Some(stands(attr, What::Bytes, Wide::Bytes(long), place)),
                }
            }
            Wide::Said(said) => {
                let wide = Wide::Said(more(&said, by));
                Some(stands(attr, attr.what.clone(), wide, place))
            }
            Wide::ToEnd => Some(attr.clone()),
            Wide::Bits(all) => {
                let What::Bits { order, .. } = attr.what else {
                    return None;
                };
                let width = u8::try_from(i128::from(all) + by).ok();
                let width = width.filter(|width| (1..=64).contains(width))?;
                let what = What::Bits { width, order };
                Some(stands(attr, what, Wide::Bits(width), place))
            }
        }
    };
    let bits = |attr: &Attr| matches!(attr.what, What::Bits { .. });
    if first.cond != next.cond || bits(first) != bits(next) || wide(first) == Some(Wide::ToEnd) {
        return None;
    }
    // Between two constants, the byte goes from one to the other.
    if let (What::Magic(one), What::Magic(two)) = (&first.what, &next.what) {
        let all = [&one[..], two].concat();
        let at = usize::try_from(one.len() as i128 + step).ok()?;
        let (one, two) = all.split_at_checked(at)?;
        let constant = |attr: &Attr, bytes: &[u8]| {
            let long = Wide::Bytes(bytes.len());
            (!bytes.is_empty()).then(|| stands(attr, What::Magic(bytes.to_vec()), long, 0))
        };
        return Some([constant(first, one)?, constant(next, two)?]);
    }
    Some([other(first, step, true)?, other(next, -step, false)?])
}

/// A number in half as many bytes, with those left as plain bytes: it keeps
/// the bytes that say the most of a number that is small.
fn narrower(attr: &Attr, number: Number, around: Option<Order>) -> Option<Vec<Attr>> {
    let (order, (_, bytes)) = (order_of(number, around), kind_of(number));
    let half = bytes / 2;
    let less = What::Number(whole(number, half, order)?);
    if attr.repeat.is_some() {
        let mut attr = said_of_a_piece(attr, less);
        attr.repeat = match attr.repeat {
            Some(Repeat::Times(times)) => Some(Repeat::Times(Expr::Binary(
                BinOp::Mul,
                Box::new(times),
                Box::new(Expr::Int(2)),
            ))),
            to_end @ Some(Repeat::ToEnd) => to_end,
            _ => return None,
        };
        return Some(vec![attr]);
    }
    let number = stands(attr, less, Wide::Bytes(half), 0);
    let left = stands(attr, What::Bytes, Wide::Bytes(half), 1);
    Some(match order {
        Some(Order::Big) => vec![left, number],
        _ => vec![number, left],
    })
}

/// The same field, repeated as it was, that reads something else.
fn said_of_a_piece(attr: &Attr, what: What) -> Attr {
    Attr {
        what,
        enum_name: None,
        valid: None,
        relation: None,
        ..attr.clone()
    }
}

/// A number in twice as many bytes, in each order that it may have: those
/// of the field after it, of which the rest is left, or those of the next
/// number of a row.
fn wider(
    attr: &Attr,
    number: Number,
    next: Option<&Attr>,
    around: Option<Order>,
) -> Vec<(Vec<Attr>, bool)> {
    let (_, bytes) = kind_of(number);
    let orders = match order_of(number, around) {
        None if bytes == 1 => vec![Some(Order::Little), Some(Order::Big)],
        order => vec![order],
    };
    let one = |order: Option<Order>| -> Option<(Vec<Attr>, bool)> {
        let more = What::Number(whole(number, 2 * bytes, order)?);
        if attr.repeat.is_some() {
            let mut attr = said_of_a_piece(attr, more);
            attr.repeat = match attr.repeat {
                Some(Repeat::Times(Expr::Int(times))) if times % 2 == 0 => {
                    Some(Repeat::Times(Expr::Int(times / 2)))
                }
                to_end @ Some(Repeat::ToEnd) => to_end,
                _ => return None,
            };
            return Some((vec![attr], false));
        }
        let next = next.filter(|next| next.cond == attr.cond)?;
        let mut all = vec![stands(attr, more, Wide::Bytes(2 * bytes), 0)];
        match wide(next)? {
            Wide::Bytes(room) if room >= bytes => {
                (room > bytes).then(|| all.push(piece(next, bytes..room, around, 0)));
            }
            _ => return None,
        }
        Some((all, true))
    };
    orders.into_iter().filter_map(one).collect()
}

/// The value that these bytes are in a field, as a `valid` says it.
fn value(attr: &Attr, bytes: &[u8], around: Option<Order>) -> Option<Expr> {
    match &attr.what {
        What::Number(number) => {
            let (kind, width) = kind_of(*number);
            let order = order_of(*number, around);
            if kind == Kind::Float || bytes.len() != width || (width > 1 && order.is_none()) {
                return None;
            }
            let mut bytes = bytes.to_vec();
            if order == Some(Order::Little) {
                bytes.reverse();
            }
            let all = bytes
                .iter()
                .fold(0i128, |all, byte| all << 8 | i128::from(*byte));
            let negative = kind == Kind::Signed && bytes[0] >= 0x80;
            Some(Expr::Int(match negative {
                true => all - (1i128 << (8 * width)),
                false => all,
            }))
        }
        What::Bytes => Some(Expr::Array(
            bytes.iter().map(|byte| Expr::Int((*byte).into())).collect(),
        )),
        What::Str { .. } if bytes.is_ascii() => {
            Some(Expr::Str(String::from_utf8(bytes.to_vec()).ok()?))
        }
        _ => None,
    }
}

/// The field said to be one of the values that the files seen have there:
/// none when it has too many, or when they are too long to be such a thing.
fn accident(attr: &Attr, path: &str, seen: &Seen, around: Option<Order>) -> Option<Attr> {
    if attr.valid.is_some() || matches!(attr.what, What::Magic(_)) {
        return None;
    }
    let leaves = seen.get(path)?;
    // Numbers in a row are one leaf.
    let each = match &attr.what {
        What::Number(number) => kind_of(*number).1,
        _ => usize::MAX,
    };
    let mut values = BTreeSet::new();
    for leaf in leaves {
        for bytes in leaf.chunks(each.min(leaf.len().max(1))) {
            values.insert(bytes);
        }
        if leaf.is_empty() {
            values.insert(&leaf[..]);
        }
        if values.len() > VALUES {
            return None;
        }
    }
    if values.iter().any(|bytes| bytes.len() > VALUE_BYTES) {
        return None;
    }
    let mut all: Vec<Expr> = (values.into_iter())
        .map(|bytes| value(attr, bytes, around))
        .collect::<Option<_>>()?;
    let valid = match all.len() {
        0 => return None,
        1 => Valid {
            eq: all.pop(),
            ..Valid::default()
        },
        _ => Valid {
            any_of: all,
            ..Valid::default()
        },
    };
    Some(Attr {
        valid: Some(valid),
        ..attr.clone()
    })
}

/// What a field is dropped for when what says how far it goes is: bytes to
/// the end, in its place.
fn rest(attr: &Attr) -> Attr {
    stands(attr, What::Bytes, Wide::ToEnd, 0)
}

/// What says how far a field goes, that bytes to the end do without.
fn bounded(attr: &Attr) -> Option<Change> {
    match (&attr.repeat, &attr.extent, &attr.what) {
        (Some(Repeat::Times(_)), ..) => Some(Change::Uncounted),
        (Some(_), ..) => Some(Change::Unrepeated),
        (
            None,
            _,
            What::Str {
                zero_ended: true, ..
            },
        ) => Some(Change::Unended),
        (None, Some(Extent::Terminated(_)), _) => Some(Change::Unended),
        (
            None,
            Some(Extent::Sized {
                size: Size::Bytes(said),
                ..
            }),
            _,
        ) if !matches!(said, Expr::Int(_)) => Some(Change::Unsized),
        _ => None,
    }
}

/// A template turned by one field: what goes in the place of the field that
/// repeats it, and the types that this needs.
fn turned(attr: &Attr, of: &Type) -> Option<(Vec<Attr>, Vec<Type>)> {
    let [first, others @ ..] = &of.seq[..] else {
        return None;
    };
    if others.is_empty() || !of.instances.is_empty() || !of.params.is_empty() {
        return None;
    }
    let What::User { path, args } = &attr.what else {
        return None;
    };
    if !args.is_empty() || attr.extent.is_some() || attr.cond.is_some() {
        return None;
    }
    let of_type = |name: &str| {
        let mut path = path.clone();
        *path.last_mut()? = name.into();
        Some(Attr {
            what: What::User {
                path,
                args: Vec::new(),
            },
            ..attr.clone()
        })
    };
    let ty = |name: &str, seq: Vec<Attr>| Type {
        id: name.into(),
        seq,
        ..of.clone()
    };
    let name = format!("{}_turned", of.id);
    let before = Attr {
        id: first.id.as_ref().map(|id| format!("first_{id}")),
        ..first.clone()
    };
    let round = of_type(&name)?;
    match &attr.repeat {
        // The last time round ends where the file does, before its last
        // field.
        Some(Repeat::ToEnd) => {
            let more = expr("not _io.eof");
            let cond = match &first.cond {
                None => more,
                Some(cond) => Expr::Binary(BinOp::And, Box::new(cond.clone()), Box::new(more)),
            };
            let last = Attr {
                cond: Some(cond),
                ..first.clone()
            };
            let seq = [others, &[last]].concat();
            Some((vec![before, round], vec![ty(&name, seq)]))
        }
        // One time less, and what the last one has but its first field.
        Some(Repeat::Times(times)) => {
            let round = Attr {
                repeat: Some(Repeat::Times(more(times, -1))),
                ..round
            };
            let end = format!("{}_end", of.id);
            let last = Attr {
                id: attr.id.as_ref().map(|id| format!("{id}_end")),
                repeat: None,
                ..of_type(&end)?
            };
            let seq = [others, std::slice::from_ref(first)].concat();
            let types = vec![ty(&name, seq), ty(&end, others.to_vec())];
            Some((vec![before, round, last], types))
        }
        _ => None,
    }
}

/// The types of the first description of a library, each by the places that
/// lead to it: that of the description, then of each type in the one before.
fn types(library: &Library) -> Vec<Vec<usize>> {
    fn inside(ty: &Type, at: &mut Vec<usize>, all: &mut Vec<Vec<usize>>) {
        all.push(at.clone());
        for (index, inner) in ty.types.iter().enumerate() {
            at.push(index);
            inside(inner, at, all);
            at.pop();
        }
    }
    let mut all = Vec::new();
    if let Some(root) = library.roots.first() {
        inside(root, &mut vec![0], &mut all);
    }
    all
}

/// The types that lead to one, itself last.
fn leading<'a>(library: &'a Library, at: &[usize]) -> Vec<&'a Type> {
    let mut all = vec![&library.roots[at[0]]];
    for index in &at[1..] {
        all.push(&all[all.len() - 1].types[*index]);
    }
    all
}

/// The library with one of its types changed.
fn with(library: &Library, at: &[usize], change: impl FnOnce(&mut Type)) -> Library {
    let mut library = library.clone();
    let mut ty = &mut library.roots[at[0]];
    for index in &at[1..] {
        ty = &mut ty.types[*index];
    }
    change(ty);
    library
}

/// What makes the neighbours of a truth.
struct Making<'a> {
    truth: &'a Library,
    seen: &'a Seen,
    all: Vec<Neighbour>,
}

impl Making<'_> {
    /// One neighbour: `count` fields of a type from `index` on are these.
    fn put(
        &mut self,
        change: Change,
        (at, path, index): (&[usize], &str, usize),
        count: usize,
        fields: Vec<Attr>,
        types: Vec<Type>,
    ) {
        let library = with(self.truth, at, |ty| {
            ty.seq.splice(index..index + count, fields);
            ty.types.extend(types);
        });
        self.all.push(Neighbour {
            change,
            at: path.into(),
            library,
        });
    }

    /// Those made by a change of one field, or of it and the next.
    fn field(&mut self, at: &[usize], path: &str, index: usize, around: Option<Order>) {
        let leading = leading(self.truth, at);
        let holder = leading[leading.len() - 1];
        let (attr, next) = (&holder.seq[index], holder.seq.get(index + 1));
        let here = (at, path, index);
        let left = holder.seq.len() - index;
        if let Some(one) = next.and_then(|next| joined(attr, next)) {
            self.put(Change::Joined, here, 2, vec![one], Vec::new());
        }
        if let Some(wide) = wide(attr) {
            for place in cuts(&wide) {
                if let Some(two) = cut(attr, &wide, place, around) {
                    self.put(Change::Cut, here, 1, two.to_vec(), Vec::new());
                }
            }
        }
        for further in [true, false] {
            if let Some(two) = next.and_then(|next| moved(attr, next, further, around)) {
                self.put(Change::Moved, here, 2, two.to_vec(), Vec::new());
            }
        }
        if let (What::Magic(bytes), true) = (&attr.what, is_bare(attr)) {
            let (long, plain) = (bytes.len(), |long, place| {
                stands(attr, What::Bytes, Wide::Bytes(long), place)
            });
            if long > 1 {
                let kept = piece(attr, 0..long - 1, None, 0);
                self.put(
                    Change::Shortened,
                    here,
                    1,
                    vec![kept, plain(1, 1)],
                    Vec::new(),
                );
                let kept = piece(attr, 1..long, None, 0);
                self.put(
                    Change::Shortened,
                    here,
                    1,
                    vec![plain(1, 1), kept],
                    Vec::new(),
                );
            }
            self.put(Change::Plain, here, 1, vec![plain(long, 0)], Vec::new());
        }
        if let Some(one) = accident(attr, path, self.seen, around) {
            self.put(Change::Accident, here, 1, vec![one], Vec::new());
        }
        if attr.valid.is_some() {
            let one = Attr {
                valid: None,
                ..attr.clone()
            };
            self.put(Change::Unchecked, here, 1, vec![one], Vec::new());
        }
        if let Some(change) = bounded(attr) {
            self.put(change, here, left, vec![rest(attr)], Vec::new());
        }
        if let What::Number(number) = attr.what
            && let Some(order) = order_of(number, around)
        {
            let other = match order {
                Order::Little => Order::Big,
                Order::Big => Order::Little,
            };
            let (kind, bytes) = kind_of(number);
            let swapped = |prim: &&Prim| {
                (prim.kind(), prim.size(), prim.order()) == (kind, bytes, Some(other))
            };
            if let Some(prim) = Prim::ALL.iter().find(swapped) {
                let what = What::Number(Number::Exact(*prim));
                let one = Attr {
                    what,
                    ..attr.clone()
                };
                self.put(Change::Order, here, 1, vec![one], Vec::new());
            }
        }
        if let What::Number(number) = attr.what
            && attr.extent.is_none()
            && is_bare(&Attr {
                repeat: None,
                ..attr.clone()
            })
        {
            if let Some(fields) = narrower(attr, number, around) {
                self.put(Change::Width, here, 1, fields, Vec::new());
            }
            for (fields, of_next) in wider(attr, number, next, around) {
                let count = 1 + usize::from(of_next);
                self.put(Change::Width, here, count, fields, Vec::new());
            }
        }
        if let (What::User { path: of, .. }, true) = (&attr.what, attr.repeat.is_some())
            && let [name] = &of[..]
        {
            // The type is one of the types of what holds the field, or of
            // what holds that: the nearest is taken.
            let found = (0..leading.len()).rev().find_map(|deep| {
                let types = &leading[deep].types;
                Some((deep, types.iter().find(|ty| ty.id == *name)?))
            });
            if let Some((deep, ty)) = found
                && let Some((fields, types)) = turned(attr, ty)
            {
                let mut library = with(self.truth, at, |ty| {
                    ty.seq.splice(index..=index, fields);
                });
                library = with(&library, &at[..=deep], |ty| ty.types.extend(types));
                self.all.push(Neighbour {
                    change: Change::Turned,
                    at: path.into(),
                    library,
                });
            }
        }
    }
}

/// The neighbours of a truth, in the order of the changes and then of its
/// fields, [`MOST`] of each kind at most; and how many more there were. Only
/// the fields that a type of the first description reads one after the
/// other are changed: not what it reads at a position, nor a composite,
/// which is named by the hash of what it says.
///
/// `seen` is what the files seen have in each field, for the change that
/// takes it for a rule.
pub fn neighbours(truth: &Library, seen: &Seen) -> (Vec<Neighbour>, usize) {
    let mut making = Making {
        truth,
        seen,
        all: Vec::new(),
    };
    for at in types(truth) {
        let leading = leading(truth, &at);
        let names: Vec<&str> = leading.iter().map(|ty| &ty.id[..]).collect();
        let around = leading.iter().rev().find_map(|ty| ty.endian.as_ref());
        let around = match around {
            Some(Endian::Fixed(order)) => Some(*order),
            _ => None,
        };
        // A field is called as the plan calls it, whose name a leaf has.
        for (index, attr) in leading[leading.len() - 1].seq.iter().enumerate() {
            let name = attr.id.clone().unwrap_or(format!("_unnamed{index}"));
            let path = format!("{}/{name}", names.join("::"));
            making.field(&at, &path, index, around);
        }
    }
    let mut kept = Vec::new();
    let mut more = 0;
    for change in Change::ALL {
        let of: Vec<&Neighbour> = (making.all.iter())
            .filter(|one| one.change == change)
            .collect();
        let places = drawn(of.len(), MOST, mix(DRAW, change as u64));
        more += of.len() - places.len();
        kept.extend(places.into_iter().map(|place| of[place].clone()));
    }
    (kept, more)
}

/// So many places of `of` at most, each as likely as another, in their
/// order: all of them when they are no more.
fn drawn(of: usize, most: usize, seed: u64) -> Vec<usize> {
    let mut rng = Rng::new(seed);
    let mut places: Vec<usize> = (0..of).collect();
    for at in 0..most.min(of) {
        places.swap(at, at + rng.below((of - at) as u64) as usize);
    }
    places.truncate(most);
    places.sort_unstable();
    places
}
