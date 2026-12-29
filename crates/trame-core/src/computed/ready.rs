//! What a description says of the fields of its files, made ready once, and
//! the fields of a file of which it is not known to be so.
//!
//! Who writes a file asks whether every size, count, position and condition
//! is what the file has ([`crate::write`]). Nearly all are, and the evaluator
//! would open every structure and look for every name to say so. Here, what
//! an expression names is found once for each type, and a file is gone along
//! with the structures around one field and nothing else: a field of which
//! nothing is said is passed over with all that it holds.
//!
//! What is worked out here is what the evaluator gives, or nothing: a number
//! past 64 bits, a text, a float, what was not read. A field of which
//! something is not so, or of which something is not worked out here, is
//! told, for the evaluator to say.

use std::collections::HashMap;
use std::ops::Range;

use super::names::{Member, Table, name_of};
use super::quick::whole;
use super::spans::{Spans, same};
use super::streams::{Decoding, taken};
use super::turned::{Met, Reads};
use super::{At, FIRST, Holding, Known, Read, Source, Values, attr_at, most_work};
use crate::contents::{bits, kept};
use crate::expr::{self, BinOp, Expr, UnOp, Value};
use crate::lower::{Cut, Reading, cut, reads_float};
use crate::model::{self, Attr, Extent, InstanceBody, Repeat, Size, ValueType, What};
use crate::plan::Span;
use crate::prim::{Kind, Prim};

/// How deep an expression nests at most, for it to be worked out here.
const DEEP: usize = 32;

/// How deep the parts that are worked out nest at most, those of what they
/// name included.
const DEEPEST: usize = 128;

/// How many structures that are not around the field that is looked at are
/// kept at most, for who names them again.
const ASIDE: usize = 1 << 10;

/// How many structures are kept at most, around one field or for it.
const MOST: usize = 1 << 16;

/// What is looked for in a file.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Looked(u8);

impl Looked {
    /// What may not be what the description says.
    pub const RULES: Looked = Looked(1);
    /// What is decoded.
    pub const KEYS: Looked = Looked(2);
    /// What has a relation.
    pub const RELATED: Looked = Looked(4);
    pub const ALL: Looked = Looked(7);
    /// A bit field: nobody looks for one, but where a stream stands after a
    /// structure that has some is not said here.
    const BITS: Looked = Looked(8);

    /// With the other.
    fn and(self, other: Looked) -> Looked {
        Looked(self.0 | other.0)
    }

    /// All of it but this.
    pub fn but(self, other: Looked) -> Looked {
        Looked(self.0 & !other.0)
    }

    /// Whether there is some of the other in it.
    pub fn has(self, other: Looked) -> bool {
        self.0 & other.0 != 0
    }
}

/// The fields of a file that were looked for, each in their order.
#[derive(Default)]
pub(crate) struct Sought<'a> {
    /// Those of which something is not known to be what is said of it.
    pub rules: Reads<'a>,
    /// Whether that is so of the first structure, which is no field.
    pub is_first: bool,
    pub keys: Reads<'a>,
    pub related: Reads<'a>,
}

/// A name, by its place among those that expressions name.
type Name = u32;

/// Names that mean the same in every type.
const PARENT: Name = 0;
const ROOT: Name = 1;
const STREAM: Name = 2;
const SIZE: Name = 3;
const LENGTH: Name = 4;
const FIRST_ONE: Name = 5;
const LAST_ONE: Name = 6;
const TO_I: Name = 7;
const POSITION: Name = 8;
const AT_END: Name = 9;
const FIXED: [&str; 10] = [
    "_parent", "_root", "_io", "size", "length", "first", "last", "to_i", "pos", "eof",
];

/// An expression, its names found.
#[derive(Debug)]
enum Node {
    Int(i64),
    Bool(bool),
    Enum(u32, i64),
    /// `_index`.
    Index,
    /// `_`.
    Element,
    /// A member of the structure that the expression stands in.
    Own(Member),
    /// What every structure has, of that one.
    Around(Name),
    /// A member of something else.
    Of(Box<Node>, Name),
    /// An element of a list.
    Nth(Box<[Node; 2]>),
    /// The number at a place of a list that is written.
    Listed(Box<[i64]>, Box<Node>),
    /// A structure seen as one of this type.
    Seen(Box<Node>, usize),
    /// A number seen as another.
    Cast(Box<Node>, Prim),
    Negative(Box<Node>),
    Inverted(Box<Node>),
    Not(Box<Node>),
    And(Box<[Node; 2]>),
    Or(Box<[Node; 2]>),
    If(Box<[Node; 3]>),
    Two(BinOp, Box<[Node; 2]>),
}

/// An expression: nothing for one that is not worked out here.
type Code = Option<Node>;

/// An enum, by the place of its name: nothing for one that is not found.
type Named = Option<u32>;

/// What a parameter makes of what it is given.
#[derive(Clone, Copy, Debug)]
struct Param {
    enum_name: Option<Named>,
    /// Whether a number that is one bit is a truth.
    is_bit: bool,
    is_float: bool,
}

/// A computed instance.
#[derive(Debug)]
struct Computed {
    cond: Option<Code>,
    value: Code,
    enum_name: Option<Named>,
}

/// A type that a field may read.
#[derive(Debug)]
struct Choice {
    ty: usize,
    /// What it is given: nothing when that is not known by its type alone.
    args: Option<Vec<Code>>,
}

/// What is said of a field, or of an instance that is read.
#[derive(Debug)]
struct Said {
    repeats: bool,
    /// Whether something said of it asks where the stream stands, and it is
    /// read there.
    follows: bool,
    cond: Option<Code>,
    count: Option<Code>,
    ends: Option<Code>,
    size: Option<Code>,
    /// Where it stands, and in which stream when it is not that of its
    /// structure.
    position: Option<Code>,
    stream: Option<Code>,
    /// Whether what is read is decoded from the bytes of the field, by a
    /// `process` or by layers, and how.
    decoding: Decoding,
    /// Whether what is read in it has a stream of its own, and what is left
    /// out of that one.
    is_stream: bool,
    cut: Option<Cut>,
    /// What `_parent` is in what is read, when it is said.
    parent: Option<Code>,
    enum_name: Option<Named>,
    is_float: bool,
    choices: Vec<Choice>,
    /// Its place among the fields of its type that are named.
    slot: Option<usize>,
    /// What may be looked for in it, and in what it holds.
    own: Looked,
    inside: Looked,
}

#[derive(Debug, Default)]
struct Type {
    members: HashMap<Name, Member>,
    params: Vec<Param>,
    computed: Vec<Option<Computed>>,
    /// Its fields and then its instances: nothing for one that is computed.
    fields: Vec<Option<Said>>,
    slots: usize,
    /// What may be looked for in it.
    holds: Looked,
    /// The fields that have a condition.
    conditional: Vec<usize>,
    /// The description that it is of, and whether it is the first one there.
    file: usize,
    is_top: bool,
}

/// What a description says of its fields.
#[derive(Debug)]
pub(super) struct Ready {
    /// The type that holds each field of the plan, and its place there.
    fields: Vec<Option<(usize, usize)>>,
    types: Vec<Type>,
}

/// What makes it ready.
struct Making<'v, 'a> {
    values: &'v Values<'a, Spans<'a>>,
    /// The names that expressions name.
    names: HashMap<&'a str, Name>,
    /// The enums, by their names.
    enums: HashMap<String, u32>,
    /// Whether an expression asked where a stream stands.
    is_where: bool,
}

impl Ready {
    /// Nothing for a description that has what is not looked at here: a type
    /// that goes by where it is used.
    pub(super) fn of<'a>(values: &Values<'a, Spans<'a>>) -> Option<Ready> {
        let lowered = values.source.lowered();
        let is_plain = |what: &What| !matches!(what, What::Composite { .. } | What::TypeParam(_));
        let nodes = values.tree.nodes();
        let attrs = |ty: usize| {
            let of = nodes[ty].ty;
            (0..of.seq.len() + of.instances.len()).filter_map(move |place| attr_at(of, place))
        };
        let mut all = (0..nodes.len()).flat_map(attrs);
        let is_known = all.all(|attr| match &attr.what {
            What::Switch(choice) => choice.cases.iter().all(|(_, what)| is_plain(what)),
            what => is_plain(what),
        });
        if !is_known {
            return None;
        }
        let holders = Known::holders(&values.tree, lowered);
        let field = |(field, holder): (&crate::lower::Field, Option<usize>)| {
            let (ty, of) = (holder?, nodes[holder?].ty);
            let place = match field.instance {
                Some(index) => of.seq.len() + index,
                None => (0..of.seq.len()).find(|place| name_of(of, *place) == field.name)?,
            };
            Some((ty, place))
        };
        let fields = lowered.fields.iter().zip(holders).map(field).collect();
        let mut making = Making {
            values,
            names: HashMap::new(),
            enums: HashMap::new(),
            is_where: false,
        };
        for name in FIXED {
            making.name(name);
        }
        let mut types: Vec<Type> = (0..nodes.len()).map(|ty| making.ty(ty)).collect();
        for (ty, one) in types.iter_mut().enumerate() {
            one.name(nodes[ty].ty, &values.table(ty), &making.names);
        }
        spread(&mut types);
        Some(Ready { fields, types })
    }
}

/// Has each field say what is looked for in the types that it reads.
fn spread(types: &mut [Type]) {
    let asks = |ty: &Type| {
        let fields = ty.fields.iter().flatten();
        fields.fold(Looked::default(), |all, one| {
            all.and(one.own).and(one.inside)
        })
    };
    // The fields that read each type.
    let mut read: Vec<Vec<(usize, usize)>> = vec![Vec::new(); types.len()];
    for (ty, one) in types.iter().enumerate() {
        for (place, said) in one.fields.iter().enumerate() {
            for choice in said.iter().flat_map(|said| &said.choices) {
                read[choice.ty].push((ty, place));
            }
        }
    }
    // Each is gone through again when it has more, so four times at most.
    let mut left: Vec<usize> = (0..types.len()).collect();
    while let Some(ty) = left.pop() {
        let more = asks(&types[ty]);
        for &(by, place) in &read[ty] {
            if let Some(said) = &mut types[by].fields[place]
                && said.inside.and(more) != said.inside
            {
                said.inside = said.inside.and(more);
                left.push(by);
            }
        }
    }
    for ty in types {
        ty.holds = asks(ty);
    }
}

impl Type {
    /// What is said of a field: nothing for an instance that is computed, and
    /// for one that the lowering has added, which the description does not
    /// name.
    fn said(&self, place: usize) -> Option<&Said> {
        self.fields.get(place)?.as_ref()
    }

    /// Gives a place to each of its fields that an expression names, or that
    /// may not be there, and finds its members by their names.
    fn name(&mut self, of: &model::Type, table: &Table, names: &HashMap<&str, Name>) {
        for (name, number) in names {
            self.members
                .extend(table.get(name).map(|member| (*number, member)));
        }
        for (place, said) in self.fields.iter_mut().enumerate() {
            let Some(said) = said else {
                continue;
            };
            if said.cond.is_some() {
                self.conditional.push(place);
            }
            let is_named = names.contains_key(&*name_of(of, place));
            if is_named || said.cond.is_some() {
                said.slot = Some(self.slots);
                self.slots += 1;
            }
        }
    }
}

impl<'a> Making<'_, 'a> {
    fn name(&mut self, name: &'a str) -> Name {
        let next = self.names.len() as Name;
        *self.names.entry(name).or_insert(next)
    }

    fn of_enum(&mut self, ty: usize, path: &[String]) -> Named {
        let found = self.values.tree.find_enum(ty, path)?;
        let name = self.values.enum_name(found);
        let next = self.enums.len() as u32;
        Some(*self.enums.entry(name).or_insert(next))
    }

    fn ty(&mut self, ty: usize) -> Type {
        let values = self.values;
        let node = &values.tree.nodes()[ty];
        let of = node.ty;
        let params = of.params.iter().map(|param| Param {
            enum_name: param.enum_name.as_ref().map(|path| self.of_enum(ty, path)),
            is_bit: param.ty == Some(ValueType::Bits(1)),
            is_float: matches!(&param.ty,
                Some(ValueType::Number(number)) if super::names::is_float(*number)),
        });
        let params = params.collect();
        let mut computed = Vec::new();
        for one in &of.instances {
            computed.push(match &one.body {
                InstanceBody::Value {
                    value,
                    cond,
                    enum_name,
                    ..
                } => Some(Computed {
                    cond: cond.as_ref().map(|cond| self.code(ty, cond)),
                    value: self.code(ty, value),
                    enum_name: enum_name.as_ref().map(|path| self.of_enum(ty, path)),
                }),
                InstanceBody::Read { .. } => None,
            });
        }
        let places = 0..of.seq.len() + of.instances.len();
        let fields = places.map(|place| {
            let attr = attr_at(of, place)?;
            let body = place.checked_sub(of.seq.len());
            let at = body.and_then(|index| match &of.instances[index].body {
                InstanceBody::Read { pos, io, .. } => Some((pos.as_ref(), io.as_ref())),
                InstanceBody::Value { .. } => None,
            });
            self.is_where = false;
            let mut said = self.said(ty, attr, at.unwrap_or_default());
            said.follows = body.is_none() && self.is_where;
            Some(said)
        });
        let fields = fields.collect();
        Type {
            params,
            computed,
            fields,
            file: node.file,
            is_top: node.parent.is_none(),
            ..Type::default()
        }
    }

    fn said(
        &mut self,
        ty: usize,
        attr: &'a Attr,
        (pos, io): (Option<&'a Expr>, Option<&'a Expr>),
    ) -> Said {
        let (mut count, mut ends, mut size) = (None, None, None);
        match &attr.repeat {
            Some(Repeat::Times(times)) => count = Some(self.code(ty, times)),
            Some(Repeat::Until(until)) => ends = Some(self.code(ty, until)),
            Some(Repeat::ToEnd | Repeat::Many { .. }) | None => {}
        }
        if let Some(Extent::Sized {
            size: Size::Bytes(bytes),
            ..
        }) = &attr.extent
        {
            size = Some(self.code(ty, bytes));
        }
        let cond = attr.cond.as_ref().map(|cond| self.code(ty, cond));
        let read = match &attr.what {
            What::Switch(choice) => choice.cases.iter().map(|(_, what)| what).collect(),
            what => vec![what],
        };
        let is_bits = |what: &&What| matches!(what, What::Bits { .. });
        let reads_bits = read.iter().any(is_bits);
        let mut choices: Vec<Choice> = Vec::new();
        for what in read {
            let Some(read) = self.values.reads(ty, what) else {
                continue;
            };
            // Which of two that read one type was taken is not looked at.
            if let Some(known) = choices.iter_mut().find(|one| one.ty == read) {
                known.args = None;
                continue;
            }
            let args = match what {
                What::User { args, .. } => &args[..],
                _ => &[],
            };
            let args = args.iter().map(|arg| self.code(ty, arg)).collect();
            choices.push(Choice {
                ty: read,
                args: Some(args),
            });
        }
        let said = [&cond, &count, &ends, &size];
        let is_said = pos.is_some() || said.iter().any(|one| one.is_some());
        let asks = |is_said: bool| {
            let all = [
                (is_said, Looked::RULES),
                (attr.is_decoded(), Looked::KEYS),
                (attr.relation.is_some(), Looked::RELATED),
                (reads_bits, Looked::BITS),
            ];
            let all = all.into_iter().filter(|(is, _)| *is);
            all.fold(Looked::default(), |all, (_, one)| all.and(one))
        };
        let own = asks(is_said);
        // Of each element of a list, only its size is said.
        let inside = match attr.repeat.is_some() {
            true => asks(size.is_some()),
            false => Looked::default(),
        };
        let decoding = Decoding::of(attr);
        let is_decoded = decoding.is_decoded;
        Said {
            repeats: attr.repeat.is_some(),
            follows: false,
            cond,
            count,
            ends,
            size,
            position: pos.map(|pos| self.code(ty, pos)),
            stream: io.map(|io| self.code(ty, io)),
            decoding,
            is_stream: attr.extent.is_some() || is_decoded,
            cut: match &attr.extent {
                Some(extent @ Extent::Sized { .. }) if !is_decoded => Some(cut(extent, false, 1)),
                _ => None,
            },
            parent: attr.parent.as_ref().map(|parent| match parent {
                Expr::Bool(_) => None,
                parent => self.code(ty, parent),
            }),
            enum_name: attr.enum_name.as_ref().map(|path| self.of_enum(ty, path)),
            is_float: reads_float(&attr.what),
            choices,
            slot: None,
            own,
            inside,
        }
    }

    fn code(&mut self, ty: usize, expr: &'a Expr) -> Code {
        self.node(ty, expr, 0)
    }

    fn node(&mut self, ty: usize, expr: &'a Expr, deep: usize) -> Option<Node> {
        let deep = Some(deep + 1).filter(|deep| *deep <= DEEP)?;
        let mut one = |expr| Some(Box::new(self.node(ty, expr, deep)?));
        Some(match expr {
            Expr::Int(number) => Node::Int(i64::try_from(*number).ok()?),
            Expr::Bool(truth) => Node::Bool(*truth),
            Expr::Name(name) => match name.as_str() {
                "_index" => Node::Index,
                "_" => Node::Element,
                "_sizeof" => return None,
                "_parent" | "_root" | "_io" => Node::Around(self.name(name)),
                name => {
                    self.name(name);
                    match self.values.table(ty).get(name)? {
                        Member::Unread => return None,
                        member => Node::Own(member),
                    }
                }
            },
            Expr::EnumLit { path, label } => {
                let found = self.values.tree.find_enum(ty, path)?;
                let (value, _) = found.values.iter().find(|(_, name)| name == label)?;
                Node::Enum(self.of_enum(ty, path)?, i64::try_from(*value).ok()?)
            }
            Expr::Unary(op, of) => match op {
                UnOp::Neg => Node::Negative(one(of)?),
                UnOp::BitNot => Node::Inverted(one(of)?),
                UnOp::Not => Node::Not(one(of)?),
            },
            Expr::Binary(op, a, b) => {
                let both = Box::new([*one(a)?, *one(b)?]);
                match op {
                    BinOp::And => Node::And(both),
                    BinOp::Or => Node::Or(both),
                    op => Node::Two(*op, both),
                }
            }
            Expr::Ternary(cond, a, b) => {
                // An integer beside a float is one.
                let is_float = |side: &Expr| {
                    let known = || self.values.known.is_float_side(ty, side);
                    expr::writes_float(side).unwrap_or_else(known)
                };
                if is_float(a) || is_float(b) {
                    return None;
                }
                let mut one = |expr| self.node(ty, expr, deep);
                Node::If(Box::new([one(cond)?, one(a)?, one(b)?]))
            }
            Expr::Member(_, name) if name == "_sizeof" => return None,
            Expr::Member(base, name) => {
                let base = one(base)?;
                let name = self.name(name);
                self.is_where |= matches!(name, POSITION | AT_END);
                Node::Of(base, name)
            }
            Expr::Index(base, index) => {
                let index = one(index)?;
                match &**base {
                    Expr::Array(items) => Node::Listed(listed(items)?, index),
                    base => Node::Nth(Box::new([*one(base)?, *index])),
                }
            }
            Expr::Cast(base, seen) => {
                let base = one(base)?;
                if let Some(prim) = super::names::number(seen) {
                    let is_held = prim.kind() != Kind::Float && prim.size() < 8;
                    return is_held.then_some(Node::Cast(base, prim));
                }
                if let "struct" | "io" | "any" = seen.as_str() {
                    return Some(*base);
                }
                let path: Vec<String> = seen.split("::").map(str::to_string).collect();
                Node::Seen(base, self.values.tree.find_type(ty, &path)?)
            }
            Expr::SizeOf { ty: name, bits } => {
                let size = self.values.size_of_name(ty, name)?;
                let size = match bits {
                    true => size,
                    false => crate::lower::bytes_for(size),
                };
                Node::Int(i64::try_from(size).ok()?)
            }
            Expr::Float(_) | Expr::Str(_) | Expr::Array(_) | Expr::Call(..) | Expr::Interp(_) => {
                return None;
            }
        })
    }
}

/// The numbers of a list that is written with nothing else.
fn listed(items: &[Expr]) -> Option<Box<[i64]>> {
    let whole = |item: &Expr| match item {
        Expr::Int(number) => i64::try_from(*number).ok(),
        _ => None,
    };
    items.iter().map(whole).collect()
}

/// A structure that is looked at: one of those around the field that is, or
/// one that an expression named. The high bit tells them apart.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Id(u32);

/// None of them.
const NOBODY: Id = Id(u32::MAX);
const IS_ASIDE: u32 = 1 << 31;

/// What an expression is worth.
#[derive(Clone, Copy, Debug)]
enum Worth {
    Int(i64),
    Bool(bool),
    Enum(u32, i64),
    Structure(Id),
    /// A repeated field, by its place in what holds it.
    List(Id, usize, At),
    Bytes(At),
    Stream(Stream),
}

/// The stream that a structure is read in: that of the structure at this
/// place, which this field of a type gives.
#[derive(Clone, Copy, Debug)]
struct Stream {
    owner: At,
    by: Option<(usize, usize)>,
}

/// What was worked out of a structure.
#[derive(Clone, Copy, Debug)]
enum Memo {
    Not,
    /// It is being worked out, or cannot be.
    Unknown,
    Known(Worth),
}

/// Where a field that is named was read: 0 for one that was not.
#[derive(Clone, Copy, Debug)]
struct Slot {
    at: At,
    /// The structure that it is, once it was looked at.
    is: Id,
}

#[derive(Clone, Copy, Debug)]
struct Frame {
    at: At,
    ty: usize,
    /// The structure that holds it, the place of its field there, and which
    /// element of that one it is.
    by: Id,
    place: usize,
    index: Option<usize>,
    root: Id,
    stream: Option<Stream>,
    /// Where its fields that are named are, and what was worked out of it.
    slots: usize,
    memos: usize,
    /// Whether the evaluator knows it: nothing when that was not asked.
    is_open: Option<bool>,
}

/// Structures, with what is known of each.
#[derive(Default)]
struct Frames {
    all: Vec<Frame>,
    slots: Vec<Slot>,
    memos: Vec<Memo>,
}

/// Where an expression stands.
#[derive(Clone, Copy)]
struct From {
    frame: Id,
    /// The field that it is of, when it is one that says how it is read.
    place: Option<usize>,
    index: Option<usize>,
    /// The element that was just read.
    element: Option<Worth>,
    /// Where the stream of the structure stands: nothing when that is not
    /// known here.
    stands: Option<u64>,
}

impl From {
    /// Where nothing is said of any field, and nobody knows when.
    fn within(frame: Id) -> From {
        From {
            frame,
            place: None,
            index: None,
            element: None,
            stands: None,
        }
    }
}

/// What is left to look at of a structure, or of a list.
struct Level {
    next: usize,
    end: usize,
    /// For a list, the place of its field and how many elements came.
    list: Option<(usize, usize)>,
}

/// Goes along a file.
struct Walk<'w, 'a> {
    values: &'w Values<'a, Spans<'a>>,
    ready: &'w Ready,
    spans: &'a [Span],
    looked: Looked,
    /// The structures around the field that is looked at, the last one the
    /// innermost, and others.
    around: Frames,
    aside: Frames,
    deep: usize,
    /// How many steps may still be taken.
    left: u64,
    found: Sought<'a>,
}

/// Why a file is not gone along: it is not one that this is ready for, or it
/// takes too many steps.
struct Lost;

impl<'a> Values<'a, Spans<'a>> {
    /// The fields of a file that are looked for: nothing when only the
    /// evaluator says which they are.
    pub(crate) fn sought(&self, looked: Looked) -> Option<Sought<'a>> {
        let ready = self.known.about().ready(|| Ready::of(self))?;
        let run = self.source.recorded();
        let mut walk = Walk {
            values: self,
            ready,
            spans: run.spans,
            looked,
            around: Frames::default(),
            aside: Frames::default(),
            deep: 0,
            left: most_work(self.source.range(FIRST).end as usize, run.spans.len()),
            found: Sought::default(),
        };
        walk.all().ok()?;
        Some(walk.found)
    }
}

impl<'a> Walk<'_, 'a> {
    fn all(&mut self) -> Result<(), Lost> {
        let first = Frame {
            at: FIRST,
            ty: 0,
            by: NOBODY,
            place: 0,
            index: None,
            root: NOBODY,
            stream: Some(Stream {
                owner: FIRST,
                by: None,
            }),
            slots: 0,
            memos: 0,
            is_open: Some(true),
        };
        self.push(first, false)?;
        self.found.is_first = self.looked.has(Looked::RULES) && !self.lacks_right(Id(0));
        let mut levels = vec![Level {
            next: 0,
            end: self.spans.len(),
            list: None,
        }];
        while let Some(level) = levels.last_mut() {
            if level.next >= level.end {
                if level.list.is_none() {
                    self.pop();
                }
                levels.pop();
                continue;
            }
            let field = level.next;
            level.next = self.spans[field].after(field, level.end);
            let (place, index) = match &mut level.list {
                Some((place, count)) => {
                    *count += 1;
                    (*place, Some(*count - 1))
                }
                None => match self.place(field)? {
                    Some(place) => (place, None),
                    None => continue,
                },
            };
            self.spend(1)?;
            levels.extend(self.field(field, place, index)?);
        }
        Ok(())
    }

    fn spend(&mut self, steps: usize) -> Result<(), Lost> {
        self.left = self.left.checked_sub(steps as u64).ok_or(Lost)?;
        Ok(())
    }

    /// The place in the innermost structure of a field that is right in it:
    /// nothing for one that is not looked at.
    fn place(&self, field: usize) -> Result<Option<usize>, Lost> {
        let ty = self.around.all[self.around.all.len() - 1].ty;
        let Some((holder, place)) = self.ready.fields[self.spans[field].field as usize] else {
            return Err(Lost);
        };
        if holder != ty {
            return Err(Lost);
        }
        let is_looked_at = |said: &Said| self.looked.has(said.own.and(said.inside));
        let said = self.ready.types[ty].said(place);
        Ok(said.is_some_and(is_looked_at).then_some(place))
    }

    /// Looks at a field, and gives what is to be looked at in it.
    fn field(
        &mut self,
        field: usize,
        place: usize,
        index: Option<usize>,
    ) -> Result<Option<Level>, Lost> {
        let by = Id(self.around.all.len() as u32 - 1);
        let frame = self.around.all[by.0 as usize];
        let ready = self.ready;
        let said = ready.types[frame.ty].said(place).ok_or(Lost)?;
        let span = self.spans[field];
        let at = field as At + 1;
        let is_list = said.repeats && index.is_none();
        let reading = self.values.source.field(at).map(|field| &field.reading);
        let is_structure = !is_list && matches!(reading, Some(Reading::Structure));
        let from = From {
            place: Some(place),
            index,
            stands: self.begins(at, said),
            ..From::within(by)
        };
        let is_looked_at = self.looked.has(Looked::RULES);
        let mut is_right = !is_looked_at || self.is_right((at, &span), said, from);
        let mut next = None;
        let mut lacks = false;
        if is_structure {
            let ty = self.type_of(at, said);
            let inside = said.inside;
            match ty {
                // One of which nothing was read, and that does not say what
                // it is.
                None if span.inside == 0 => is_right = !is_looked_at,
                None => return Err(Lost),
                Some(ty) => {
                    if self.looked.has(inside) {
                        let frame = self.structure(at, ty, (by, place, index));
                        let is = self.push(frame, false)?;
                        let is_whole = !is_looked_at || self.lacks_right(is);
                        lacks = !is_whole;
                        if span.inside == 0 {
                            self.pop();
                        } else {
                            next = Some(None);
                        }
                    }
                }
            }
        } else if matches!(reading, Some(Reading::Array)) && self.looked.has(said.inside) {
            next = Some(Some((place, 0)));
        }
        let own = [
            (Looked::RULES, !is_right || lacks),
            (Looked::KEYS, said.own.has(Looked::KEYS)),
            (Looked::RELATED, said.own.has(Looked::RELATED)),
        ];
        let is_kept = |(what, is): &(Looked, bool)| self.looked.has(*what) && *is;
        if own.iter().any(is_kept) {
            self.keep((field, place, index), is_list, is_structure, own)?;
        }
        Ok(next.map(|list| Level {
            next: field + 1,
            end: span.after(field, self.spans.len()),
            list,
        }))
    }

    /// Keeps a field, for the evaluator to look at. The structures around it
    /// are known to that one then, where it knows what they are.
    fn keep(
        &mut self,
        (field, place, index): (usize, usize, Option<usize>),
        is_list: bool,
        is_structure: bool,
        own: [(Looked, bool); 3],
    ) -> Result<(), Lost> {
        let at = field as At + 1;
        // What is looked at may be the innermost structure by now.
        let last = self.around.all.len() - 1;
        let by = last - usize::from(last > 0 && self.around.all[last].at == at);
        // Those around a field hold it, and one that holds a field is known
        // by it for what it is: the evaluator opens them without a step, but
        // where a composite is given its types. A field that is not kept
        // because the steps ran out there is not left out in silence: the
        // evaluator gave up, which who writes the file asks.
        if !self.open(by)? {
            return Ok(());
        }
        let frame = self.around.all[by];
        let attr = self.values.attr_at(frame.ty, place).ok_or(Lost)?;
        let held = Holding {
            by: frame.at,
            attr,
            place,
            index,
        };
        // One that holds nothing may take steps to be known for what it is.
        // Without them it is kept all the same, and the evaluator gave up:
        // what is said of the fields that are kept is lost from the first.
        let lacks = is_structure && self.open_one(at, held);
        let met = Met {
            index: field,
            read: Read {
                held,
                array: is_list,
            },
            holder: frame.index,
            lacks,
        };
        let found = &mut self.found;
        let to = [&mut found.rules, &mut found.keys, &mut found.related];
        for ((what, is), to) in own.into_iter().zip(to) {
            if is && self.looked.has(what) {
                to.push(met);
            }
        }
        Ok(())
    }

    fn open_one(&self, at: At, held: Holding<'a>) -> bool {
        let ty = self.values.source.type_of(at);
        self.values
            .settle(|| self.values.open(at, held, ty))
            .is_ok()
    }

    /// Has the evaluator know the structures around a field, to this one:
    /// whether it does.
    fn open(&mut self, last: usize) -> Result<bool, Lost> {
        let mut from = last;
        while self.around.all[from].is_open.is_none() {
            from -= 1;
        }
        let mut is_open = self.around.all[from].is_open == Some(true);
        for one in from + 1..=last {
            let (frame, by) = (self.around.all[one], self.around.all[one - 1]);
            if is_open {
                let attr = self.values.attr_at(by.ty, frame.place).ok_or(Lost)?;
                let held = Holding {
                    by: by.at,
                    attr,
                    place: frame.place,
                    index: frame.index,
                };
                is_open = self.open_one(frame.at, held);
            }
            if is_open && self.values.structure(frame.at).ty != frame.ty {
                return Err(Lost);
            }
            self.around.all[one].is_open = Some(is_open);
        }
        Ok(is_open)
    }

    /// The type of a structure, which its first field says.
    fn type_of(&self, at: At, said: &Said) -> Option<usize> {
        let span = self.spans[at as usize - 1];
        let choices = &said.choices;
        if span.inside == 0 {
            return match &choices[..] {
                [one] => Some(one.ty),
                _ => None,
            };
        }
        let (ty, _) = self.ready.fields[self.spans[at as usize].field as usize]?;
        choices.iter().any(|one| one.ty == ty).then_some(ty)
    }

    /// Whether what is said of a field is so, but for what it lacks.
    fn is_right(&mut self, (at, span): (At, &Span), said: &Said, from: From) -> bool {
        self.make_room();
        if let (Some(cond), None) = (&said.cond, from.index)
            && self.holds(cond, from) != Some(true)
        {
            return false;
        }
        let is_list = said.repeats && from.index.is_none();
        let spans = self.values.source();
        if said.size.is_some() || said.position.is_some() {
            // As the evaluator counts them: under what decodes them.
            let taken = match is_list {
                true => Some(span.start..span.end),
                false => taken(spans, at, said.decoding),
            };
            // Of what is decoded from nothing, only the evaluator says.
            let Some(taken) = taken else {
                return false;
            };
            if !self.is_there(taken, said, from) {
                return false;
            }
        }
        if let (Some(count), true) = (&said.count, is_list) {
            let is = self.number(count, from);
            let count = self.values.source().elements_of(at);
            if is.map(|is| is.max(0)) != i64::try_from(count).ok() {
                return false;
            }
        }
        match &said.ends {
            Some(ends) if is_list => self.is_last(at, said, ends, from),
            _ => true,
        }
    }

    /// Where the stream stands before a field is read. The byte that a
    /// structure starts in may be one that bits are left of.
    fn begins(&self, at: At, said: &Said) -> Option<u64> {
        if !said.follows || said.decoding.is_decoded {
            return None;
        }
        let sizes = self.values.sizes();
        let is_whole = !sizes.has_bits()
            || match &self.values.source().field(at)?.reading {
                Reading::Bits { .. } => false,
                Reading::Structure if !said.is_stream => {
                    sizes.starts_whole(self.type_of(at, said)?)
                }
                _ => true,
            };
        is_whole.then(|| self.spans[at as usize - 1].start)
    }

    /// Where it stands once an element was read. After what has an end that
    /// is looked for, that is not said here.
    fn ends(&self, at: At, said: &Said) -> Option<u64> {
        if !said.follows || said.decoding.is_decoded {
            return None;
        }
        let is_whole = match &self.values.source().field(at)?.reading {
            Reading::Number(_) => true,
            Reading::Structure if !said.is_stream => {
                let ty = self.type_of(at, said)?;
                !self.ready.types[ty].holds.has(Looked::BITS) && !self.values.sizes().is_moved(ty)
            }
            Reading::Structure | Reading::Bytes(_) => said.size.is_some(),
            _ => false,
        };
        is_whole.then(|| self.spans[at as usize - 1].end)
    }

    /// Whether the position and the size of what takes these bytes are so.
    fn is_there(&mut self, taken: Range<u64>, said: &Said, from: From) -> bool {
        if let (Some(position), None) = (&said.position, from.index) {
            let stream = match &said.stream {
                None => self.frame(from.frame).stream,
                Some(stream) => match self.code(stream, From::within(from.frame)) {
                    Some(Worth::Stream(stream)) => Some(stream),
                    _ => None,
                },
            };
            let Some(stream) = stream else {
                return false;
            };
            let start = self.values.source().range(stream.owner).start;
            let wanted = i128::from(taken.start) - i128::from(start);
            if self.number(position, from).map(i128::from) != Some(wanted) {
                return false;
            }
        }
        match &said.size {
            Some(size) if !said.repeats || from.index.is_some() => {
                let wanted = i64::try_from(taken.end - taken.start).ok();
                self.number(size, from).is_some_and(|is| Some(is) == wanted)
            }
            _ => true,
        }
    }

    /// Whether the last element of a list is the one that ends it.
    fn is_last(&mut self, list: At, said: &Said, ends: &Code, from: From) -> bool {
        let spans = self.values.source();
        let place = from.place.unwrap_or_default();
        let count = spans.elements_of(list);
        let column = spans.column(list);
        let mut next = list as usize;
        for nth in 0..count {
            self.make_room();
            let (element, stands) = match column {
                Some((of, bytes)) => {
                    let word = bytes
                        .get(nth * of.size()..)
                        .and_then(|bytes| of.read(bytes));
                    let past = ((nth + 1) * of.size()) as u64;
                    (
                        word.and_then(|word| named(number_of(of, word)?, said)),
                        from.stands.map(|start| start + past),
                    )
                }
                None => {
                    let field = next;
                    let Some(span) = self.spans.get(field) else {
                        return false;
                    };
                    next = span.after(field, self.spans.len());
                    let at = field as At + 1;
                    (
                        self.worth(at, (from.frame, place, Some(nth)), said),
                        self.ends(at, said),
                    )
                }
            };
            let from = From {
                index: Some(nth),
                element,
                stands,
                ..from
            };
            if self.holds(ends, from) != Some(nth + 1 == count) {
                return false;
            }
        }
        true
    }

    /// Whether the condition of each field that a structure lacks says no.
    fn lacks_right(&mut self, id: Id) -> bool {
        self.make_room();
        let ready = self.ready;
        let ty = &ready.types[self.frame(id).ty];
        let mut all = ty.conditional.iter();
        all.all(|&place| {
            let Some(said) = &ty.fields[place] else {
                return true;
            };
            if self.slot(id, said).is_some_and(|slot| slot.at != 0) {
                return true;
            }
            let from = From {
                place: Some(place),
                ..From::within(id)
            };
            said.cond
                .as_ref()
                .is_none_or(|cond| self.holds(cond, from) == Some(false))
        })
    }

    fn frames(&self, id: Id) -> (&Frames, usize) {
        match id.0 & IS_ASIDE {
            0 => (&self.around, id.0 as usize),
            _ => (&self.aside, (id.0 & !IS_ASIDE) as usize),
        }
    }

    fn frame(&self, id: Id) -> Frame {
        let (frames, at) = self.frames(id);
        frames.all[at]
    }

    fn slot(&self, id: Id, said: &Said) -> Option<Slot> {
        let (frames, at) = self.frames(id);
        Some(frames.slots[frames.all[at].slots + said.slot?])
    }

    /// Forgets the structures that are not around the field that is looked
    /// at, when there are many.
    fn make_room(&mut self) {
        if self.aside.all.len() < ASIDE {
            return;
        }
        self.aside.all.clear();
        self.aside.slots.clear();
        self.aside.memos.clear();
        let is_aside = |id: Id| id != NOBODY && id.0 & IS_ASIDE != 0;
        for slot in &mut self.around.slots {
            if is_aside(slot.is) {
                slot.is = NOBODY;
            }
        }
        for memo in &mut self.around.memos {
            if let Memo::Known(Worth::Structure(id) | Worth::List(id, ..)) = memo
                && is_aside(*id)
            {
                *memo = Memo::Not;
            }
        }
    }

    /// A structure of this type, as its field says.
    fn structure(
        &mut self,
        at: At,
        ty: usize,
        (by, place, index): (Id, usize, Option<usize>),
    ) -> Frame {
        let ready = self.ready;
        let holder = self.frame(by);
        let of = &ready.types[holder.ty];
        let said = of.said(place);
        let stream = match said {
            Some(said) if said.is_stream => Some(Stream {
                owner: at,
                by: Some((holder.ty, place)),
            }),
            Some(Said {
                stream: Some(stream),
                ..
            }) => match self.code(stream, From::within(by)) {
                Some(Worth::Stream(stream)) => Some(stream),
                _ => None,
            },
            _ => holder.stream,
        };
        Frame {
            at,
            ty,
            by,
            place,
            index,
            root: match ready.types[ty].file == of.file {
                true => holder.root,
                false => NOBODY,
            },
            stream,
            slots: 0,
            memos: 0,
            is_open: None,
        }
    }

    /// Keeps a structure, with where its fields that are named are.
    fn push(&mut self, mut frame: Frame, is_aside: bool) -> Result<Id, Lost> {
        let ready = self.ready;
        let ty = &ready.types[frame.ty];
        let (frames, aside) = match is_aside {
            true => (&mut self.aside, IS_ASIDE),
            false => (&mut self.around, 0),
        };
        if frames.all.len() >= MOST {
            return Err(Lost);
        }
        let id = Id(frames.all.len() as u32 | aside);
        // The first structure of another description is its own root.
        if frame.root == NOBODY && ty.is_top {
            frame.root = id;
        }
        frame.slots = frames.slots.len();
        frame.memos = frames.memos.len();
        frames.all.push(frame);
        let slot = Slot { at: 0, is: NOBODY };
        let slots = frame.slots + ty.slots;
        frames.slots.resize(slots, slot);
        let memos = frame.memos + ty.params.len() + ty.computed.len();
        frames.memos.resize(memos, Memo::Not);
        if ty.slots == 0 {
            return Ok(id);
        }
        let mut next = frame.at as usize;
        let end = match next.checked_sub(1) {
            Some(own) => self.spans[own].after(own, self.spans.len()),
            None => self.spans.len(),
        };
        let mut steps = 0;
        while next < end {
            let span = &self.spans[next];
            let at = next as At + 1;
            next = span.after(next, end);
            steps += 1;
            let Some((holder, place)) = ready.fields[span.field as usize] else {
                return Err(Lost);
            };
            if holder != frame.ty {
                return Err(Lost);
            }
            if let Some(Said {
                slot: Some(slot), ..
            }) = ty.said(place)
            {
                let slot = &mut frames.slots[frame.slots + slot];
                // Of two of one name, the first is named.
                if slot.at == 0 {
                    slot.at = at;
                }
            }
        }
        self.spend(steps)?;
        Ok(id)
    }

    fn pop(&mut self) {
        if let Some(frame) = self.around.all.pop() {
            self.around.slots.truncate(frame.slots);
            self.around.memos.truncate(frame.memos);
        }
    }

    /// The number that an expression is worth.
    fn number(&mut self, code: &Code, from: From) -> Option<i64> {
        match self.code(code, from)? {
            Worth::Int(number) | Worth::Enum(_, number) => Some(number),
            _ => None,
        }
    }

    /// Whether it holds: any number but zero does.
    fn holds(&mut self, code: &Code, from: From) -> Option<bool> {
        match self.code(code, from)? {
            Worth::Bool(truth) => Some(truth),
            Worth::Int(number) | Worth::Enum(_, number) => Some(number != 0),
            _ => None,
        }
    }

    fn code(&mut self, code: &Code, from: From) -> Option<Worth> {
        self.node(code.as_ref()?, from)
    }

    /// Nothing for what the evaluator is to say.
    fn node(&mut self, node: &Node, from: From) -> Option<Worth> {
        if self.deep == DEEPEST {
            return None;
        }
        self.spend(1).ok()?;
        self.deep += 1;
        let worth = self.worked_out(node, from);
        self.deep -= 1;
        worth
    }

    fn worked_out(&mut self, node: &Node, from: From) -> Option<Worth> {
        Some(match node {
            Node::Int(number) => Worth::Int(*number),
            Node::Bool(truth) => Worth::Bool(*truth),
            Node::Enum(name, number) => Worth::Enum(*name, *number),
            Node::Index => Worth::Int(from.index? as i64),
            Node::Element => from.element?,
            Node::Own(member) => self.member(from.frame, *member)?,
            Node::Around(name) => self.around(from.frame, *name)?,
            Node::Of(base, name) => {
                let base = self.node(base, from)?;
                self.of(base, *name, from)?
            }
            Node::Nth(both) => {
                let base = self.node(&both[0], from)?;
                let nth = usize::try_from(self.whole(&both[1], from)?).ok()?;
                self.element(base, nth)?
            }
            Node::Listed(items, index) => {
                let index = usize::try_from(self.whole(index, from)?).ok()?;
                Worth::Int(*items.get(index)?)
            }
            Node::Seen(base, ty) => match self.node(base, from)? {
                Worth::Structure(id) if self.frame(id).ty == *ty => Worth::Structure(id),
                _ => return None,
            },
            Node::Cast(base, prim) => {
                let number = match self.node(base, from)? {
                    Worth::Int(number) | Worth::Enum(_, number) => number,
                    Worth::Bool(truth) => i64::from(truth),
                    _ => return None,
                };
                let bits = 8 * prim.size() as u32;
                let held = match prim.kind() {
                    Kind::Signed => -1 << (bits - 1)..1 << (bits - 1),
                    _ => 0..1 << bits,
                };
                Worth::Int(Some(number).filter(|number| held.contains(number))?)
            }
            Node::Negative(of) => Worth::Int(self.whole(of, from)?.checked_neg()?),
            Node::Inverted(of) => Worth::Int(!self.whole(of, from)?),
            Node::Not(of) => Worth::Bool(!self.truth(of, from)?),
            Node::And(both) => {
                Worth::Bool(self.truth(&both[0], from)? && self.truth(&both[1], from)?)
            }
            Node::Or(both) => {
                Worth::Bool(self.truth(&both[0], from)? || self.truth(&both[1], from)?)
            }
            Node::If(parts) => match self.truth(&parts[0], from)? {
                true => self.node(&parts[1], from)?,
                false => self.node(&parts[2], from)?,
            },
            Node::Two(op, both) => {
                let (a, b) = (self.node(&both[0], from)?, self.node(&both[1], from)?);
                two(*op, a, b)?
            }
        })
    }

    fn whole(&mut self, node: &Node, from: From) -> Option<i64> {
        match self.node(node, from)? {
            Worth::Int(number) => Some(number),
            _ => None,
        }
    }

    fn truth(&mut self, node: &Node, from: From) -> Option<bool> {
        match self.node(node, from)? {
            Worth::Bool(truth) => Some(truth),
            _ => None,
        }
    }

    fn member(&mut self, id: Id, member: Member) -> Option<Worth> {
        let ready = self.ready;
        let frame = self.frame(id);
        let ty = &ready.types[frame.ty];
        let memo = match member {
            Member::Field(place) => return self.of_field(id, place),
            Member::Unread => return None,
            Member::Param(index) => index,
            Member::Value(index) => ty.params.len() + index,
        };
        let place = frame.memos + memo;
        match self.memos(id)[place] {
            Memo::Not => {}
            Memo::Unknown => return None,
            Memo::Known(worth) => return Some(worth),
        }
        self.memos(id)[place] = Memo::Unknown;
        let worth = match member {
            Member::Param(index) => self.param(frame, index),
            Member::Value(index) => self.computed(id, ty.computed[index].as_ref()),
            Member::Field(_) | Member::Unread => None,
        }?;
        self.memos(id)[place] = Memo::Known(worth);
        Some(worth)
    }

    fn memos(&mut self, id: Id) -> &mut [Memo] {
        match id.0 & IS_ASIDE {
            0 => &mut self.around.memos,
            _ => &mut self.aside.memos,
        }
    }

    fn computed(&mut self, id: Id, one: Option<&Computed>) -> Option<Worth> {
        let one = one?;
        let from = From::within(id);
        if let Some(cond) = &one.cond
            && !matches!(self.code(cond, from)?, Worth::Bool(true))
        {
            return None;
        }
        let worth = self.code(&one.value, from)?;
        of_enum(worth, one.enum_name)
    }

    /// What a parameter of a structure is given.
    fn param(&mut self, frame: Frame, index: usize) -> Option<Worth> {
        let ready = self.ready;
        let param = ready.types[frame.ty].params[index];
        let given = match frame.by {
            // Nothing holds the first structure: its values are given.
            NOBODY => match self.values.known.given_for(index)? {
                Value::Int(number) => Worth::Int(i64::try_from(*number).ok()?),
                Value::Bool(truth) => Worth::Bool(*truth),
                _ => return None,
            },
            by => {
                let holder = self.frame(by).ty;
                let said = ready.types[holder].said(frame.place)?;
                let mut choices = said.choices.iter();
                let args = choices.find(|one| one.ty == frame.ty)?.args.as_ref()?;
                // What is read apart is read before what it is given is asked.
                let stands = match said.is_stream {
                    true => None,
                    false => self.begins(frame.at, said),
                };
                let from = From {
                    place: Some(frame.place),
                    index: frame.index,
                    stands,
                    ..From::within(by)
                };
                self.code(args.get(index)?, from)?
            }
        };
        match of_enum(given, param.enum_name)? {
            Worth::Int(bit @ (0 | 1)) if param.is_bit => Some(Worth::Bool(bit == 1)),
            Worth::Int(_) if param.is_float => None,
            worth => Some(worth),
        }
    }

    /// What every structure has.
    fn around(&mut self, id: Id, name: Name) -> Option<Worth> {
        let ready = self.ready;
        let frame = self.frame(id);
        Some(match name {
            ROOT if frame.root != NOBODY => Worth::Structure(frame.root),
            STREAM => Worth::Stream(frame.stream?),
            PARENT if frame.by != NOBODY => {
                let holder = self.frame(frame.by).ty;
                if ready.types[holder].file != ready.types[frame.ty].file {
                    return None;
                }
                match &ready.types[holder].said(frame.place)?.parent {
                    None => Worth::Structure(frame.by),
                    Some(parent) => {
                        let from = From {
                            place: Some(frame.place),
                            index: frame.index,
                            ..From::within(frame.by)
                        };
                        self.code(parent, from)?
                    }
                }
            }
            _ => return None,
        })
    }

    /// A member of something.
    fn of(&mut self, base: Worth, name: Name, from: From) -> Option<Worth> {
        match (base, name) {
            (Worth::Structure(id), PARENT | ROOT | STREAM) => self.around(id, name),
            (Worth::Structure(id), _) => {
                let ready = self.ready;
                let members = &ready.types[self.frame(id).ty].members;
                self.member(id, *members.get(&name)?)
            }
            (Worth::List(by, place, at), SIZE | LENGTH) => {
                let count = self.count((by, place, at), from)?;
                Some(Worth::Int(count as i64))
            }
            (Worth::List(..), FIRST_ONE) => self.element(base, 0),
            (Worth::List(by, place, at), LAST_ONE) => {
                let count = self.count((by, place, at), from)?;
                self.element(base, count.checked_sub(1)?)
            }
            (Worth::Bytes(at), SIZE | LENGTH) => {
                Some(Worth::Int(self.values.source().bytes(at)?.len() as i64))
            }
            (Worth::Bytes(at), FIRST_ONE | LAST_ONE) => {
                let bytes = self.values.source().bytes(at)?;
                let byte = match name {
                    FIRST_ONE => bytes.first(),
                    _ => bytes.last(),
                };
                Some(Worth::Int(i64::from(*byte?)))
            }
            (Worth::Stream(stream), SIZE) => {
                let range = self.range_of(stream);
                Some(Worth::Int(i64::try_from(range.end - range.start).ok()?))
            }
            (Worth::Stream(stream), POSITION | AT_END) => {
                let own = self.frame(from.frame).stream?;
                let stands = from.stands.filter(|_| own.owner == stream.owner)?;
                let all = self.range_of(stream);
                if stands < all.start || stands > all.end {
                    return None;
                }
                Some(match name {
                    AT_END => Worth::Bool(stands == all.end),
                    _ => Worth::Int(i64::try_from(stands - all.start).ok()?),
                })
            }
            (Worth::Bool(truth), TO_I) => Some(Worth::Int(i64::from(truth))),
            (Worth::Enum(_, number), TO_I) => Some(Worth::Int(number)),
            _ => None,
        }
    }

    /// The addresses of a stream.
    fn range_of(&self, stream: Stream) -> Range<u64> {
        let spans = self.values.source();
        let all = spans.range(stream.owner);
        let said = stream
            .by
            .and_then(|(ty, place)| self.ready.types[ty].said(place)?.cut.as_ref());
        match (said, spans.between(all.start, all.end)) {
            (Some(cut), Some(bytes)) => all.start..all.start + kept(bytes, cut).len() as u64,
            _ => all,
        }
    }

    /// How many elements a list has, for who does not stand in it: it has
    /// those before the one that asks, then.
    fn count(&mut self, (by, place, at): (Id, usize, At), from: From) -> Option<usize> {
        let holder = self.frame(by).at;
        let (mut id, mut field) = (from.frame, from.place.map(|place| (place, from.index)));
        loop {
            self.spend(1).ok()?;
            let frame = self.frame(id);
            if frame.at == holder {
                if matches!(field, Some((one, Some(_))) if one == place) {
                    return None;
                }
                break;
            }
            if frame.by == NOBODY {
                break;
            }
            (id, field) = (frame.by, Some((frame.place, frame.index)));
        }
        Some(Source::count(self.values.source(), at))
    }

    fn element(&mut self, base: Worth, nth: usize) -> Option<Worth> {
        let spans = self.values.source();
        let (by, place, list) = match base {
            Worth::List(by, place, list) => (by, place, list),
            Worth::Bytes(at) => return Some(Worth::Int(i64::from(*spans.bytes(at)?.get(nth)?))),
            _ => return None,
        };
        let ready = self.ready;
        let said = ready.types[self.frame(by).ty].said(place)?;
        if let Some((of, bytes)) = spans.column(list) {
            let word = of.read(bytes.get(nth.checked_mul(of.size())?..)?)?;
            return named(number_of(of, word)?, said);
        }
        let at = Source::element(spans, list, nth)?;
        self.worth(at, (by, place, Some(nth)), said)
    }

    /// A field of a structure, when it was read.
    fn of_field(&mut self, id: Id, place: usize) -> Option<Worth> {
        let ready = self.ready;
        let said = ready.types[self.frame(id).ty].said(place)?;
        let slot = self.slot(id, said).filter(|slot| slot.at != 0)?;
        if said.repeats {
            return Some(Worth::List(id, place, slot.at));
        }
        if slot.is != NOBODY {
            return Some(Worth::Structure(slot.is));
        }
        let worth = self.worth(slot.at, (id, place, None), said)?;
        if let Worth::Structure(is) = worth {
            let (frames, at) = match id.0 & IS_ASIDE {
                0 => (&mut self.around, id.0 as usize),
                _ => (&mut self.aside, (id.0 & !IS_ASIDE) as usize),
            };
            let slots = frames.all[at].slots;
            frames.slots[slots + said.slot?].is = is;
        }
        Some(worth)
    }

    /// What was read at a place, as its field says.
    fn worth(&mut self, at: At, held: (Id, usize, Option<usize>), said: &Said) -> Option<Worth> {
        let spans = self.values.source();
        let field = spans.field(at)?;
        match &field.reading {
            Reading::Structure => {
                let ty = self.type_of(at, said)?;
                let frame = self.structure(at, ty, held);
                self.push(frame, true).ok().map(Worth::Structure)
            }
            Reading::Number(prim) => {
                let word = prim.read(spans.field_bytes(at)?)?;
                named(number_of(*prim, word)?, said)
            }
            Reading::Bits {
                taken,
                width,
                order,
            } => {
                let word = bits(spans.field_bytes(at)?, *taken, *width, *order).ok()?;
                match (width, field.names) {
                    (1, None) if !said.is_float => Some(Worth::Bool(word == 1)),
                    _ => named(i64::try_from(word).ok()?, said),
                }
            }
            Reading::Bytes(_) => Some(Worth::Bytes(at)),
            // It is one of those around it.
            Reading::Same => {
                let is = same(spans.field_bytes(at)?)?;
                let mut id = held.0;
                while self.frame(id).at != is {
                    self.spend(1).ok()?;
                    id = Some(self.frame(id).by).filter(|by| *by != NOBODY)?;
                }
                Some(Worth::Structure(id))
            }
            _ => None,
        }
    }
}

/// A number read as this word, when it is a whole one and 64 bits hold it.
fn number_of(prim: Prim, word: u64) -> Option<i64> {
    match prim.kind() {
        Kind::Float => None,
        Kind::Signed => Some(word as i64),
        Kind::Unsigned => i64::try_from(word).ok(),
    }
}

/// The number of a field, of the enum that it is said to be of.
fn named(number: i64, said: &Said) -> Option<Worth> {
    match said.is_float {
        true => None,
        false => of_enum(Worth::Int(number), said.enum_name),
    }
}

fn of_enum(worth: Worth, name: Option<Named>) -> Option<Worth> {
    match (worth, name) {
        (Worth::Int(number), Some(name)) => Some(Worth::Enum(name?, number)),
        (worth, _) => Some(worth),
    }
}

/// An operation of two values of one kind, as the evaluator does it.
fn two(op: BinOp, a: Worth, b: Worth) -> Option<Worth> {
    let (a, b) = match (a, b) {
        (Worth::Int(a), Worth::Int(b)) => (a, b),
        (Worth::Bool(a), Worth::Bool(b)) if is_compared(op) => (a.into(), b.into()),
        (Worth::Enum(one, a), Worth::Enum(other, b)) if one == other && op.is_equality() => (a, b),
        _ => return None,
    };
    let number = whole(op, a, b)?;
    Some(match is_compared(op) {
        true => Worth::Bool(number == 1),
        false => Worth::Int(number),
    })
}

fn is_compared(op: BinOp) -> bool {
    use BinOp::{Eq, Ge, Gt, Le, Lt, Ne};
    matches!(op, Eq | Ne | Lt | Le | Gt | Ge)
}
