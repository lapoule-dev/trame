//! The computed instances that are numbers, worked out with no name looked
//! for.
//!
//! What an expression names is found once for all the structures of a type,
//! and what each part of it is, an integer, a float or a truth, is known
//! then: a structure has its numbers from its fields in one go. They are the
//! numbers of [`crate::expr`] and no others: what is not said here, and what
//! does not go through for a structure, a number past 64 bits, a division by
//! zero or a field that was not read, is left to it.

use std::cell::Cell;

use super::names::Member;
use super::{At, Known, Source, Spans, Values, attr_at};
use crate::contents::bits;
use crate::expr::{BinOp, Expr, UnOp, Value};
use crate::lower::{Lowered, Reading};
use crate::model::{Attr, Enum, InstanceBody, Type, ValueType, What};
use crate::plan::float_remainder;
use crate::prim::{self, Prim};

/// The most parts that the expressions of a type are made of, for them to be
/// worked out here. It bounds what each structure takes.
const MOST: usize = 1 << 12;

/// How deep these expressions nest at most.
const DEEP: usize = 32;

/// What a number is. All are held in 64 bits.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    Int,
    Float,
    /// 0 or 1.
    Bool,
    /// A number of the enum at this address.
    Enum(usize),
}

/// What an instance is worth.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Quick {
    /// Only the evaluator says.
    Unknown,
    /// Its `if` does not hold.
    Nothing,
    Int(i64),
    Float(f64),
    Bool(bool),
    /// The number that the run recorded in this field.
    Recorded {
        field: u32,
        number: u64,
    },
}

/// An expression, over the fields that a structure holds.
#[derive(Debug)]
enum Node {
    Known(i64),
    /// The number that this field is.
    Field(usize, Kind),
    /// An element of this field.
    Element(usize, Kind, Box<Node>),
    /// How many elements this field has, or how many bytes it keeps.
    Count(usize),
    Bytes(usize),
    /// What was worked out before, at this place.
    Before(usize),
    /// The parameter at this place, as the evaluator gives it.
    Param(usize, Kind),
    /// The byte at a place of this field.
    Byte(usize, Box<Node>),
    /// The number at a place of a list that is written.
    Listed(Box<[i64]>, Box<Node>),
    /// An integer as the nearest float.
    ToFloat(Box<Node>),
    Negative(Box<Node>),
    NegativeFloat(Box<Node>),
    /// Each bit the other one, and the other truth.
    Inverted(Box<Node>),
    Not(Box<Node>),
    And(Box<Node>, Box<Node>),
    Or(Box<Node>, Box<Node>),
    If(Box<[Node; 3]>),
    Ints(BinOp, Box<[Node; 2]>),
    Floats(BinOp, Box<[Node; 2]>),
}

#[derive(Debug)]
struct One {
    /// Its place among the instances of its type: nothing for a parameter.
    index: Option<usize>,
    cond: Option<Node>,
    value: Node,
    kind: Kind,
}

/// How the instances of a type that are numbers are worked out.
#[derive(Debug, Default)]
pub(super) struct Numbers {
    /// Those that are, each after those that it names.
    all: Vec<One>,
    /// For each field of the plan from `first` on, the place of the field
    /// that it is among those that are named, and one more.
    first: usize,
    fields: Vec<u32>,
    named: usize,
    /// How many parts they are made of.
    pub(super) steps: usize,
    /// Whether they are all that the type computes, from its own fields and
    /// nothing else.
    pub(super) alone: bool,
}

/// The types of a library, for who looks at what they compute.
pub(crate) trait Computes<'a> {
    fn ty(&self, ty: usize) -> &'a Type;
    fn find_enum(&self, from: usize, path: &[String]) -> Option<&'a Enum>;
    /// What a name is in a type.
    fn member(&self, ty: usize, name: &str) -> Option<Member>;
    /// Whether a computed instance of a type is the same whenever it is
    /// asked for.
    fn is_settled(&self, ty: usize, index: usize) -> bool;
}

impl<'a> Computes<'a> for Values<'a, Spans<'a>> {
    fn ty(&self, ty: usize) -> &'a Type {
        Values::ty(self, ty)
    }

    fn find_enum(&self, from: usize, path: &[String]) -> Option<&'a Enum> {
        self.tree.find_enum(from, path)
    }

    /// What is made of one that may be there later than it was asked for is
    /// left to what works the others out.
    fn member(&self, ty: usize, name: &str) -> Option<Member> {
        self.table(ty)
            .get(name)
            .filter(|_| !self.known.comes_later(name))
    }

    fn is_settled(&self, ty: usize, index: usize) -> bool {
        !self.known.is_so_far(ty, index)
    }
}

/// What a computed instance that is a number is.
#[derive(Clone, Copy)]
pub(crate) enum Number<'a> {
    Int,
    Float,
    Bool,
    /// A number of this enum.
    Enum(&'a Enum),
}

/// The computed instances of a type that are numbers made of what it reads
/// and is handed, each after those that it names: by its place among the
/// instances of the type.
pub(crate) fn computes<'a>(of: &dyn Computes<'a>, ty: usize) -> Vec<(usize, Number<'a>)> {
    let making = Making::all(of, ty);
    let number = |kind| match kind {
        Kind::Int => Some(Number::Int),
        Kind::Float => Some(Number::Float),
        Kind::Bool => Some(Number::Bool),
        Kind::Enum(at) => {
            let mut enums = making.enums.iter();
            Some(Number::Enum(enums.find(|one| address(one) == at)?))
        }
    };
    let found = making.done.iter();
    found
        .filter_map(|one| Some((one.index?, number(one.kind)?)))
        .collect()
}

fn address(of: &Enum) -> usize {
    std::ptr::from_ref(of) as usize
}

/// What finds how the instances of a type are worked out.
struct Making<'v, 'a> {
    of: &'v dyn Computes<'a>,
    ty: usize,
    /// The enums that are named.
    enums: Vec<&'a Enum>,
    /// The places of the fields that are named.
    fields: Vec<usize>,
    /// What each instance of the type became: nothing while it is looked
    /// at, or its place among those that are done.
    seen: Vec<Option<Option<usize>>>,
    /// The parameters that are named, with their places among those.
    params: Vec<(usize, usize)>,
    done: Vec<One>,
    steps: Cell<usize>,
}

impl Numbers {
    pub(super) fn of<'a>(values: &Values<'a, Spans<'a>>, ty: usize) -> Numbers {
        let making = Making::all(values, ty);
        let mut alone = true;
        for (index, one) in values.ty(ty).instances.iter().enumerate() {
            let named = |place: usize| matches!(making.done[place].kind, Kind::Enum(_));
            let known = making.seen[index]
                .flatten()
                .is_some_and(|place| !named(place));
            alone &= known || matches!(one.body, InstanceBody::Read { .. });
        }
        alone &= making.params.is_empty();
        let Making { fields, done, .. } = making;
        let steps = making.steps.get();
        let (known, lowered) = (&values.known, values.source.lowered());
        let mut numbers = Numbers {
            all: done,
            named: fields.len(),
            steps,
            alone,
            ..Numbers::default()
        };
        for (at, place) in fields.into_iter().enumerate() {
            let name = super::names::name_of(values.ty(ty), place);
            let instance = place.checked_sub(values.ty(ty).seq.len());
            numbers.name(known, lowered, at, (ty, &name, instance));
        }
        numbers
    }

    /// Finds the fields of the plan that are the one of this name.
    fn name(
        &mut self,
        known: &Known,
        lowered: &Lowered,
        at: usize,
        (ty, name, instance): (usize, &str, Option<usize>),
    ) {
        for (field, one) in lowered.fields.iter().enumerate() {
            let here = known.holder(field).is_none_or(|holder| holder == ty);
            if !here || one.name != name || one.instance != instance {
                continue;
            }
            if self.fields.is_empty() {
                self.first = field;
            }
            if field < self.first {
                let before = std::iter::repeat_n(0, self.first - field);
                self.fields.splice(0..0, before);
                self.first = field;
            }
            let place = field - self.first;
            self.fields.resize(self.fields.len().max(place + 1), 0);
            self.fields[place] = at as u32 + 1;
        }
    }

    pub(super) fn is_empty(&self) -> bool {
        self.all.is_empty()
    }

    /// The place among those that are named of a field of the plan.
    fn named(&self, field: u32) -> Option<usize> {
        let at = self.fields.get((field as usize).checked_sub(self.first)?)?;
        (*at as usize).checked_sub(1)
    }
}

impl<'v, 'a> Making<'v, 'a> {
    /// All the instances of a type.
    fn all(of: &'v dyn Computes<'a>, ty: usize) -> Making<'v, 'a> {
        let count = of.ty(ty).instances.len();
        let mut making = Making {
            of,
            ty,
            enums: Vec::new(),
            fields: Vec::new(),
            seen: vec![None; count],
            params: Vec::new(),
            done: Vec::new(),
            steps: Cell::new(0),
        };
        for index in 0..count {
            making.instance(index, 1);
        }
        making
    }

    /// The place among those that are done of an instance, when it is a
    /// number.
    fn instance(&mut self, index: usize, deep: usize) -> Option<usize> {
        if let Some(known) = self.seen[index] {
            return known;
        }
        // One that needs itself is not worked out here.
        self.seen[index] = Some(None);
        if !self.of.is_settled(self.ty, index) {
            return None;
        }
        let InstanceBody::Value {
            value,
            cond,
            enum_name,
            ..
        } = &self.of.ty(self.ty).instances[index].body
        else {
            return None;
        };
        let cond = match cond {
            Some(cond) => Some(self.of(cond, Kind::Bool, deep)?),
            None => None,
        };
        let (value, mut kind) = self.node(value, deep)?;
        if let (Some(path), Kind::Int) = (enum_name, kind) {
            kind = self.of_enum(path)?;
        }
        self.done.push(One {
            index: Some(index),
            cond,
            value,
            kind,
        });
        self.seen[index] = Some(Some(self.done.len() - 1));
        self.seen[index]?
    }

    /// The same expression, when it is of this kind.
    fn of(&mut self, expr: &'a Expr, kind: Kind, deep: usize) -> Option<Node> {
        let (node, found) = self.node(expr, deep)?;
        (found == kind).then_some(node)
    }

    fn node(&mut self, expr: &'a Expr, deep: usize) -> Option<(Node, Kind)> {
        self.steps.set(self.steps.get() + 1);
        if deep > DEEP || self.steps.get() > MOST {
            return None;
        }
        let deep = deep + 1;
        Some(match expr {
            Expr::Int(number) => (Node::Known(i64::try_from(*number).ok()?), Kind::Int),
            Expr::Float(number) => (Node::Known(number.to_bits() as i64), Kind::Float),
            Expr::Bool(truth) => (Node::Known(i64::from(*truth)), Kind::Bool),
            Expr::Name(name) => match self.member(name)? {
                Member::Value(index) => {
                    let place = self.instance(index, deep)?;
                    (Node::Before(place), self.done[place].kind)
                }
                Member::Field(place) => {
                    let attr = self.attr(place, false)?;
                    let kind = self.kind(attr)?;
                    (Node::Field(self.field(place), kind), kind)
                }
                Member::Param(index) => {
                    let place = self.param(index)?;
                    (Node::Before(place), self.done[place].kind)
                }
                Member::Unread => return None,
            },
            Expr::EnumLit { path, label } => {
                let found = self.of.find_enum(self.ty, path)?;
                let (value, _) = found.values.iter().find(|(_, name)| name == label)?;
                let value = Node::Known(i64::try_from(*value).ok()?);
                (value, Kind::Enum(address(found)))
            }
            Expr::Unary(op, of) => {
                let (node, kind) = self.node(of, deep)?;
                let node = Box::new(node);
                let node = match (op, kind) {
                    (UnOp::Neg, Kind::Int) => Node::Negative(node),
                    (UnOp::Neg, Kind::Float) => Node::NegativeFloat(node),
                    (UnOp::BitNot, Kind::Int) => Node::Inverted(node),
                    (UnOp::Not, Kind::Bool) => Node::Not(node),
                    _ => return None,
                };
                (node, kind)
            }
            Expr::Binary(op @ (BinOp::And | BinOp::Or), a, b) => {
                let a = Box::new(self.of(a, Kind::Bool, deep)?);
                let b = Box::new(self.of(b, Kind::Bool, deep)?);
                let node = match op {
                    BinOp::And => Node::And(a, b),
                    _ => Node::Or(a, b),
                };
                (node, Kind::Bool)
            }
            Expr::Binary(op, a, b) => {
                let (a, b) = (self.node(a, deep)?, self.node(b, deep)?);
                binary(*op, a, b)?
            }
            Expr::Ternary(cond, a, b) => {
                let cond = self.of(cond, Kind::Bool, deep)?;
                let (a, b, kind) = alike(self.node(a, deep)?, self.node(b, deep)?)?;
                (Node::If(Box::new([cond, a, b])), kind)
            }
            Expr::Member(base, name) => match (&**base, name.as_str()) {
                (Expr::Name(base), "size" | "length") => {
                    let Member::Field(place) = self.member(base)? else {
                        return None;
                    };
                    let attr = attr_at(self.of.ty(self.ty), place)?;
                    let field = self.field(place);
                    match (&attr.repeat, &attr.what) {
                        (Some(_), _) => (Node::Count(field), Kind::Int),
                        (None, What::Bytes) => (Node::Bytes(field), Kind::Int),
                        _ => return None,
                    }
                }
                (base, "to_i") => match self.node(base, deep)? {
                    (node, Kind::Enum(_) | Kind::Bool) => (node, Kind::Int),
                    _ => return None,
                },
                _ => return None,
            },
            Expr::Index(base, index) => {
                let index = Box::new(self.of(index, Kind::Int, deep)?);
                match &**base {
                    Expr::Name(base) => {
                        let Member::Field(place) = self.member(base)? else {
                            return None;
                        };
                        if let Some(attr) = self.attr(place, false)
                            && attr.what == What::Bytes
                        {
                            return Some((Node::Byte(self.field(place), index), Kind::Int));
                        }
                        let attr = self.attr(place, true)?;
                        let kind = self.kind(attr)?;
                        (Node::Element(self.field(place), kind, index), kind)
                    }
                    Expr::Array(items) => {
                        let (items, kind) = listed(items)?;
                        (Node::Listed(items, index), kind)
                    }
                    _ => return None,
                }
            }
            _ => return None,
        })
    }

    /// The place among those that are done of a parameter, when it is a
    /// number.
    fn param(&mut self, index: usize) -> Option<usize> {
        let known = self.params.iter().find(|(one, _)| *one == index);
        if let Some((_, place)) = known {
            return Some(*place);
        }
        let param = &self.of.ty(self.ty).params[index];
        let kind = match param.ty.as_ref()? {
            ValueType::Number(number) if super::names::is_float(*number) => Kind::Float,
            ValueType::Bits(1) | ValueType::Bool => Kind::Bool,
            ValueType::Number(_) | ValueType::Bits(_) => Kind::Int,
            _ => return None,
        };
        let kind = match (&param.enum_name, kind) {
            (Some(path), Kind::Int) => self.of_enum(path)?,
            (Some(_), _) => return None,
            (None, kind) => kind,
        };
        self.done.push(One {
            index: None,
            cond: None,
            value: Node::Param(index, kind),
            kind,
        });
        self.params.push((index, self.done.len() - 1));
        Some(self.done.len() - 1)
    }

    /// What a name is in the type, when it is one of its members.
    fn member(&self, name: &str) -> Option<Member> {
        match name {
            "_index" | "_io" | "_sizeof" | "_parent" | "_root" => None,
            _ => self.of.member(self.ty, name),
        }
    }

    /// The field at a place, when it is one value or, `repeated`, a list of
    /// some.
    fn attr(&self, place: usize, repeated: bool) -> Option<&'a Attr> {
        let attr = attr_at(self.of.ty(self.ty), place)?;
        (attr.repeat.is_some() == repeated).then_some(attr)
    }

    /// The place among those that are named of the field at this one.
    fn field(&mut self, place: usize) -> usize {
        let known = self.fields.iter().position(|one| *one == place);
        known.unwrap_or_else(|| {
            self.fields.push(place);
            self.fields.len() - 1
        })
    }

    /// What the number that a field reads is.
    fn kind(&mut self, attr: &Attr) -> Option<Kind> {
        let kind = match &attr.what {
            What::Bits { width: 1, .. } if attr.enum_name.is_none() => Kind::Bool,
            What::Bits { .. } => Kind::Int,
            // One of four bytes is told apart from one of eight: what works
            // out the others gives it.
            What::Number(number) if super::names::is_float(*number) => match number.size() {
                8 => Kind::Float,
                _ => return None,
            },
            What::Number(_) => Kind::Int,
            _ => return None,
        };
        match &attr.enum_name {
            Some(path) => self.of_enum(path),
            None => Some(kind),
        }
    }

    fn of_enum(&mut self, path: &[String]) -> Option<Kind> {
        let found = self.of.find_enum(self.ty, path)?;
        self.enums.push(found);
        Some(Kind::Enum(address(found)))
    }
}

/// Two numbers as one kind: an integer beside a float is one.
fn alike(a: (Node, Kind), b: (Node, Kind)) -> Option<(Node, Node, Kind)> {
    let float = |node| Node::ToFloat(Box::new(node));
    Some(match (a, b) {
        ((a, one), (b, other)) if one == other => (a, b, one),
        ((a, Kind::Int), (b, Kind::Float)) => (float(a), b, Kind::Float),
        ((a, Kind::Float), (b, Kind::Int)) => (a, float(b), Kind::Float),
        _ => return None,
    })
}

fn binary(op: BinOp, a: (Node, Kind), b: (Node, Kind)) -> Option<(Node, Kind)> {
    use BinOp::*;
    let (a, b, kind) = alike(a, b)?;
    let both = Box::new([a, b]);
    Some(match (op, kind) {
        (Eq | Ne, Kind::Float) => (Node::Floats(op, both), Kind::Bool),
        (Eq | Ne, _) => (Node::Ints(op, both), Kind::Bool),
        (Lt | Le | Gt | Ge, Kind::Float) => (Node::Floats(op, both), Kind::Bool),
        (Lt | Le | Gt | Ge, Kind::Int | Kind::Bool) => (Node::Ints(op, both), Kind::Bool),
        (Add | Sub | Mul | Div | Rem, Kind::Float) => (Node::Floats(op, both), Kind::Float),
        (_, Kind::Int) => (Node::Ints(op, both), Kind::Int),
        _ => return None,
    })
}

/// The numbers of a list that is written with nothing else.
fn listed(items: &[Expr]) -> Option<(Box<[i64]>, Kind)> {
    let whole = |item: &Expr| match item {
        Expr::Int(number) => i64::try_from(*number).ok(),
        _ => None,
    };
    let float = |item: &Expr| match item {
        Expr::Float(number) => Some(number.to_bits() as i64),
        _ => None,
    };
    let wholes = items.iter().map(whole).collect::<Option<_>>();
    match wholes {
        Some(wholes) => Some((wholes, Kind::Int)),
        None => Some((items.iter().map(float).collect::<Option<_>>()?, Kind::Float)),
    }
}

/// One structure, and what of it was worked out.
struct Running<'r, 'a> {
    values: &'r Values<'a, Spans<'a>>,
    spans: &'r Spans<'a>,
    at: At,
    /// The fields that are named.
    fields: &'r [Place],
    before: &'r [Option<i64>],
}

/// Where a field that is named is.
#[derive(Clone, Default)]
struct Place {
    /// 0 for one that was not read.
    at: At,
    /// How many elements it has, once that was asked for.
    count: Cell<Option<usize>>,
}

/// What is used again from one structure to the next.
#[derive(Default)]
pub(crate) struct Scratch {
    fields: Vec<Place>,
    before: Vec<Option<i64>>,
}

impl Numbers {
    /// What the instances of the structure at a place are worth, by their
    /// places among those of its type.
    pub(super) fn run<'a>(
        &self,
        values: &Values<'a, Spans<'a>>,
        structure: At,
        scratch: &mut Scratch,
        to: &mut [Quick],
    ) {
        let spans = &values.source;
        let Scratch { fields, before } = scratch;
        fields.clear();
        fields.resize(self.named, Place::default());
        before.clear();
        for (at, span) in spans.of_structure(structure) {
            if let Some(place) = self.named(span.field) {
                fields[place].at = at;
            }
        }
        for one in &self.all {
            let running = Running {
                values,
                spans,
                at: structure,
                fields,
                before,
            };
            let holds = match &one.cond {
                Some(cond) => running.number(cond),
                None => Some(1),
            };
            let value = match holds {
                Some(1) => running.number(&one.value),
                _ => None,
            };
            if let Some(index) = one.index {
                to[index] = match (holds, value, one.kind) {
                    (Some(0), ..) => Quick::Nothing,
                    // A name is given by what knows the enum.
                    (_, None, _) | (_, _, Kind::Enum(_)) => Quick::Unknown,
                    (_, Some(value), Kind::Float) => Quick::Float(f64::from_bits(value as u64)),
                    (_, Some(value), Kind::Bool) => Quick::Bool(value == 1),
                    (_, Some(value), Kind::Int) => Quick::Int(value),
                };
            }
            before.push(value);
        }
    }
}

impl Running<'_, '_> {
    /// Where a field that is named is, when it was read.
    fn at(&self, field: usize) -> Option<At> {
        Some(self.fields[field].at).filter(|at| *at != 0)
    }

    /// `None` for what the evaluator is to say.
    fn number(&self, node: &Node) -> Option<i64> {
        Some(match node {
            Node::Known(number) => *number,
            Node::Field(field, kind) => self.read(self.at(*field)?, *kind)?,
            Node::Element(field, kind, index) => {
                let index = usize::try_from(self.number(index)?).ok()?;
                let array = self.at(*field)?;
                match self.spans.column(array) {
                    Some((prim, bytes)) => {
                        let from = bytes.get(index.checked_mul(prim.size())?..)?;
                        of_kind(prim, prim.read(from)?, *kind)?
                    }
                    None => self.read(self.spans.leaf(array, index)?, *kind)?,
                }
            }
            Node::Count(field) => self.count(*field)? as i64,
            Node::Bytes(field) => self.bytes(*field)?.len() as i64,
            Node::Byte(field, index) => {
                let index = usize::try_from(self.number(index)?).ok()?;
                i64::from(*self.bytes(*field)?.get(index)?)
            }
            Node::Before(place) => self.before[*place]?,
            Node::Param(index, kind) => self.param(*index, *kind)?,
            Node::Listed(items, index) => *items.get(usize::try_from(self.number(index)?).ok()?)?,
            Node::ToFloat(of) => (self.number(of)? as f64).to_bits() as i64,
            Node::Negative(of) => self.number(of)?.checked_neg()?,
            Node::NegativeFloat(of) => (-self.float(of)?).to_bits() as i64,
            Node::Inverted(of) => !self.number(of)?,
            Node::Not(of) => 1 - self.number(of)?,
            Node::And(a, b) => match self.number(a)? {
                0 => 0,
                _ => self.number(b)?,
            },
            Node::Or(a, b) => match self.number(a)? {
                0 => self.number(b)?,
                _ => 1,
            },
            Node::If(parts) => {
                let [cond, a, b] = &**parts;
                match self.number(cond)? {
                    0 => self.number(b)?,
                    _ => self.number(a)?,
                }
            }
            Node::Ints(op, both) => whole(*op, self.number(&both[0])?, self.number(&both[1])?)?,
            Node::Floats(op, both) => floating(*op, self.float(&both[0])?, self.float(&both[1])?),
        })
    }

    fn float(&self, node: &Node) -> Option<f64> {
        self.number(node).map(|bits| f64::from_bits(bits as u64))
    }

    /// How many elements a field has. It is asked for in several terms of
    /// one expression, most often of an array of a few.
    fn count(&self, field: usize) -> Option<usize> {
        let (at, count) = (self.at(field)?, &self.fields[field].count);
        if count.get().is_none() {
            count.set(Some(self.spans.elements_of(at)));
        }
        count.get()
    }

    fn bytes(&self, field: usize) -> Option<&[u8]> {
        self.spans.bytes(self.at(field)?)
    }

    /// A parameter, when it is of this kind.
    fn param(&self, index: usize, kind: Kind) -> Option<i64> {
        let value = self.values.settle(|| self.values.param(self.at, index));
        match (value.ok()?, kind) {
            (Value::Int(number), Kind::Int) => i64::try_from(number).ok(),
            (Value::Float(number), Kind::Float) => Some(number.to_bits() as i64),
            (Value::Bool(truth), Kind::Bool) => Some(i64::from(truth)),
            (Value::Enum { value, .. }, Kind::Enum(_)) => i64::try_from(value).ok(),
            _ => None,
        }
    }

    /// The number at a place, when it is one of this kind.
    fn read(&self, at: At, kind: Kind) -> Option<i64> {
        let field = self.spans.field(at)?;
        let bytes = self.spans.field_bytes(at)?;
        match &field.reading {
            Reading::Number(prim) => of_kind(*prim, prim.read(bytes)?, kind),
            Reading::Bits {
                taken,
                width,
                order,
            } => {
                let word = bits(bytes, *taken, *width, *order).ok()?;
                let truth = *width == 1 && field.names.is_none();
                let same = truth == (kind == Kind::Bool) && kind != Kind::Float;
                i64::try_from(word).ok().filter(|_| same)
            }
            _ => None,
        }
    }
}

/// What a number of this type is worth, read as this word, when it is one of
/// this kind.
fn of_kind(prim: Prim, word: u64, kind: Kind) -> Option<i64> {
    match (prim.kind(), kind) {
        (prim::Kind::Float, Kind::Float) if prim.size() == 8 => Some(word as i64),
        (prim::Kind::Signed, Kind::Int | Kind::Enum(_)) => Some(word as i64),
        (prim::Kind::Unsigned, Kind::Int | Kind::Enum(_)) => i64::try_from(word).ok(),
        _ => None,
    }
}

/// An operation of integers, as the evaluator does it, when 64 bits hold
/// what it gives.
pub(super) fn whole(op: BinOp, a: i64, b: i64) -> Option<i64> {
    Some(match op {
        BinOp::Add => a.checked_add(b)?,
        BinOp::Sub => a.checked_sub(b)?,
        BinOp::Mul => a.checked_mul(b)?,
        // Rounded down.
        BinOp::Div => a.checked_div(b)? - i64::from(a % b != 0 && (a < 0) != (b < 0)),
        BinOp::Rem => match a.checked_rem(b)? {
            left if left != 0 && (left < 0) != (b < 0) => left + b,
            left => left,
        },
        BinOp::Shl => a.checked_mul(
            1i64.checked_shl(u32::try_from(b).ok()?)
                .filter(|by| *by > 0)?,
        )?,
        BinOp::Shr => a >> u32::try_from(b).ok()?.min(63),
        BinOp::BitAnd => a & b,
        BinOp::BitOr => a | b,
        BinOp::BitXor => a ^ b,
        BinOp::Eq => i64::from(a == b),
        BinOp::Ne => i64::from(a != b),
        BinOp::Lt => i64::from(a < b),
        BinOp::Le => i64::from(a <= b),
        BinOp::Gt => i64::from(a > b),
        BinOp::Ge => i64::from(a >= b),
        BinOp::And | BinOp::Or => return None,
    })
}

/// The same of floats, for the operations that they have.
fn floating(op: BinOp, a: f64, b: f64) -> i64 {
    let float = match op {
        BinOp::Add => a + b,
        BinOp::Sub => a - b,
        BinOp::Mul => a * b,
        BinOp::Div => a / b,
        BinOp::Rem => float_remainder(a, b),
        BinOp::Eq => return i64::from(a == b),
        BinOp::Ne => return i64::from(a != b),
        BinOp::Lt => return i64::from(a < b),
        BinOp::Le => return i64::from(a <= b),
        BinOp::Gt => return i64::from(a > b),
        _ => return i64::from(a >= b),
    };
    float.to_bits() as i64
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use super::*;
    use crate::expr::{Env, EvalError, eval, parse};
    use crate::lower::{Given, lower_given};
    use crate::model::{Instance, Library, Number, Param, Repeat, Type};
    use crate::plan::run;
    use crate::prim::Prim;

    struct Nothing;

    impl Env for Nothing {
        fn name(&self, name: &str) -> Result<Value, EvalError> {
            Err(EvalError::UnknownName(name.into()))
        }
    }

    const OPS: [BinOp; 16] = [
        BinOp::Add,
        BinOp::Sub,
        BinOp::Mul,
        BinOp::Div,
        BinOp::Rem,
        BinOp::Shl,
        BinOp::Shr,
        BinOp::BitAnd,
        BinOp::BitOr,
        BinOp::BitXor,
        BinOp::Eq,
        BinOp::Ne,
        BinOp::Lt,
        BinOp::Le,
        BinOp::Gt,
        BinOp::Ge,
    ];

    #[test]
    fn an_operation_gives_what_the_evaluator_does_or_leaves_it() {
        let edges = [0, 1, 2, 3, 7, 31, 32, 62, 63, 64, 65, 200, i64::MAX - 1];
        let edges: Vec<i64> = edges
            .into_iter()
            .flat_map(|one| [one, -one, !one])
            .collect();
        let mut left = 0;
        for (op, &a, &b) in OPS
            .iter()
            .flat_map(|op| edges.iter().map(move |a| (op, a)))
            .flat_map(|(op, a)| edges.iter().map(move |b| (op, a, b)))
        {
            let [one, other] = [a, b].map(|of| Box::new(Expr::Int(of.into())));
            let expected = eval(&Expr::Binary(*op, one, other), &Nothing);
            let fits = match expected {
                Ok(Value::Int(number)) => i64::try_from(number).ok(),
                Ok(Value::Bool(truth)) => Some(i64::from(truth)),
                _ => None,
            };
            let found = whole(*op, a, b);
            left += usize::from(found != fits);
            assert!(
                found.is_none() || found == fits,
                "{op:?} {a} {b}: {found:?}"
            );
        }
        // Nothing shifted past the bits there are, and the product that is
        // the lowest number.
        assert!(left < 200, "{left}");
    }

    #[test]
    fn an_operation_of_floats_gives_what_the_evaluator_does() {
        let edges = [0.0, 0.5, 1.0, 3.0, 1e300, f64::INFINITY, f64::NAN];
        let edges = edges.into_iter().flat_map(|one| [one, -one]);
        let edges: Vec<f64> = edges.collect();
        let bits = [BinOp::Shl, BinOp::Shr, BinOp::BitAnd, BinOp::BitOr];
        for op in OPS
            .into_iter()
            .filter(|op| !bits.contains(op) && *op != BinOp::BitXor)
        {
            for (&a, &b) in edges.iter().flat_map(|a| edges.iter().map(move |b| (a, b))) {
                let [one, other] = [a, b].map(|of| Box::new(Expr::Float(of)));
                let expected = match eval(&Expr::Binary(op, one, other), &Nothing) {
                    Ok(Value::Float(number)) => number.to_bits() as i64,
                    Ok(Value::Bool(truth)) => i64::from(truth),
                    other => panic!("{other:?}"),
                };
                let found = floating(op, a, b);
                let nan = |bits: i64| f64::from_bits(bits as u64).is_nan();
                assert!(
                    found == expected || nan(found) && nan(expected),
                    "{op:?} {a} {b}"
                );
            }
        }
    }

    /// The type that the expressions below are of, with one instance that is
    /// worth this.
    fn of(value: &str) -> Library {
        let field = |id: &str, what: What| Attr {
            id: Some(id.into()),
            ..Attr::new(what)
        };
        let number = |prim| What::Number(Number::Exact(prim));
        let list = Attr {
            repeat: Some(Repeat::Times(Expr::Int(3))),
            ..field("list", number(Prim::U8))
        };
        let instance = |id: &str, value: &str| Instance {
            id: id.into(),
            body: InstanceBody::Value {
                value: parse(value).unwrap(),
                enum_name: None,
                cond: None,
                evidence: None,
            },
        };
        Library::alone(Type {
            id: "t".into(),
            params: vec![Param {
                id: "given".into(),
                ty: Some(ValueType::Number(Number::Exact(Prim::U8))),
                enum_name: None,
            }],
            seq: vec![
                field("n", number(Prim::U8)),
                field("half", number(Prim::F64Le)),
                list,
            ],
            instances: vec![instance("this", value), instance("other", "n + 1")],
            ..Type::default()
        })
    }

    /// What this and one more than the first field are worth, in so many
    /// steps, and whether the type computes nothing else.
    fn quickly(value: &str, steps: u64) -> ([Quick; 2], bool) {
        let mut input = vec![7];
        input.extend(2.5f64.to_le_bytes());
        input.extend([1, 2, 3]);
        let library = of(value);
        let given = Given::of(&library, &[("given".into(), "5".into())]).unwrap();
        let lowered = lower_given(&given).unwrap();
        let parsed = run(&lowered.plan, &input).unwrap().unwrap();
        let known = Known::of(&library, &lowered).unwrap();
        let known = Arc::new(known.given(given.values().to_vec()));
        let spans = Spans::new(&lowered, &parsed, &input, Arc::clone(&known));
        let values = Values::new(&library, known, spans, &[], steps);
        let mut found = Vec::new();
        values.quickly(0, 0, &mut Scratch::default(), &mut found);
        let alone = Numbers::of(&values, 0).alone;
        (found.try_into().expect("two instances"), alone)
    }

    #[test]
    fn a_type_is_alone_when_its_own_fields_say_all_that_it_computes() {
        for (value, alone) in [
            ("n * 2 + 1", true),
            ("n / 0", true),
            ("n.to_s", false),
            ("given", false),
        ] {
            assert_eq!(quickly(value, 1000).1, alone, "{value}");
        }
    }

    #[test]
    fn nothing_is_worked_out_past_the_steps_there_are() {
        assert_eq!(quickly("n * 2 + 1", 8).0, [Quick::Int(15), Quick::Int(8)]);
        assert_eq!(quickly("n * 2 + 1", 7).0, [Quick::Unknown; 2]);
    }

    #[test]
    fn numbers_are_worked_out_and_the_rest_is_left() {
        for (value, expected) in [
            ("n * 2 + 1", Quick::Int(15)),
            ("-n / 2 % 3 ^ ~list[2]", Quick::Int(-2)),
            ("list.size + list.length", Quick::Int(6)),
            ("[10, 20, 30][list[1] - 1]", Quick::Int(20)),
            ("[0.5, 1.5][1]", Quick::Float(1.5)),
            ("-half * 2", Quick::Float(-5.0)),
            ("n > 3 ? n : half", Quick::Float(7.0)),
            ("n > 3 and not (half < 2) or n / 0 == 1", Quick::Bool(true)),
            ("(n == 7).to_i", Quick::Int(1)),
            ("other * 2", Quick::Int(16)),
            ("given * n", Quick::Int(35)),
            // What is no number, or not one that is said here.
            ("n.to_s", Quick::Unknown),
            ("list", Quick::Unknown),
            ("[1, 2.5][0]", Quick::Unknown),
            ("n == half.to_i", Quick::Unknown),
            ("_io.size", Quick::Unknown),
            // What fails, or does not hold in 64 bits.
            ("n / 0", Quick::Unknown),
            ("list[3]", Quick::Unknown),
            ("n << 61", Quick::Unknown),
            ("this + 1", Quick::Unknown),
        ] {
            assert_eq!(quickly(value, 1000).0, [expected, Quick::Int(8)], "{value}");
        }
    }
}
