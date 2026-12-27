//! How the structures of a description are written along their values: what
//! a code generator sees of it.
//!
//! The description is what is followed, as `make` does, and not the plan that
//! reads: a plan looks ahead, reads an element again and compares strings
//! by their bytes, and who writes has no bytes to look at. It has every
//! value, so that what an expression names is there before it is asked for.
//!
//! Each type is a [`Rule`]. Its [`Body`] is what its code depends on, and
//! nothing else: the types that it names and the fields that it writes are
//! numbered from zero in the order they first appear, as in a unit of a plan
//! ([`Unit`](crate::plan::Unit)). Two rules with the same body have the same
//! key and run the same code.
//!
//! What is not said here is left to `make`, field by field
//! ([`Step::Asked`]): nothing of a description is left out for what its code
//! cannot do.

use serde::Serialize;

use super::Undo;
use super::make::{Fields, Waiting, ender, fields_of};
use crate::computed::{Member, Table, name_of};
use crate::encoding::Encoding;
use crate::expr::{BinOp, Expr, UnOp};
use crate::hash::Hash;
use crate::lower::{Lowered, Reading, Sizes, bytes_for, trees};
use crate::model::tree::Tree;
use crate::model::{
    Attr, Endian, Enum, Extent, InstanceBody, Library, Number, Process, Repeat, Size, Terminator,
    Type, What,
};
use crate::prim::{Kind, Order, Prim};
use crate::typing::Typing;

mod numbers;
mod steps;

/// The most parts that an expression is made of, with those of the instances
/// that it names, for code to work it out.
const MOST: usize = 256;

/// How deep these expressions nest at most.
const DEEP: usize = 32;

/// How every type of a description is written, by its place in its tree
/// ([`Tree::with_opaque`]).
pub struct Writing {
    pub rules: Vec<Rule>,
    /// Whether an expression names the stream of something else than what
    /// says it: which stream each structure is in is then said.
    pub names_streams: bool,
}

/// How the structures of one type are written.
pub struct Rule {
    /// The names that lead to the type.
    pub path: String,
    /// Two rules with the same key run the same code.
    pub key: Hash,
    /// How many bytes the writing of the body takes: how much there is to
    /// compile.
    pub size: usize,
    pub body: Body,
    /// Whether code writes these structures: `make` does the others.
    pub is_code: bool,
    /// The type that each number stands for.
    pub types: Vec<usize>,
    /// The field of the plan that each number stands for.
    pub fields: Vec<u32>,
    /// What is written by a function, by its number.
    pub leaves: Vec<Leaf>,
    /// The structures that stand in bytes of their own, by their number.
    pub windows: Vec<Window>,
    /// The names that a structure may be given, each with its place when it
    /// is one of a field.
    pub names: Vec<(String, Option<usize>)>,
    /// The type that chooses the order of its bytes, when one does.
    pub chooses: Option<usize>,
    /// The place of the first of its instances: after those of its fields.
    pub first_instance: usize,
    /// The description that says it, and whether it is its first type.
    pub file: usize,
    pub is_first: bool,
}

/// A field that holds no other, or a column.
pub struct Leaf {
    /// Its field in the plan: that of an element, for a column.
    pub field: u32,
    /// What ends it, and how wide that is.
    pub(super) ender: Option<(Terminator, usize)>,
    /// Whether its value has every byte that is written before that.
    pub is_whole: bool,
}

/// Bytes that a structure is written in.
pub struct Window {
    pub(super) extent: Option<Extent>,
    pub(super) undo: Option<Undo>,
    /// Whether the field is under layers: what undoes them is worked out
    /// from the values where the window is opened.
    pub(super) is_layered: bool,
}

impl Window {
    /// Whether what undoes it is worked out from the values: who opens it
    /// is then to know the structure, and the one that holds it.
    pub fn is_layered(&self) -> bool {
        self.is_layered
    }
}

/// What the code of a type depends on.
#[derive(Debug, PartialEq, Serialize)]
pub struct Body {
    /// How many fields it has, with the instances that are read.
    pub places: usize,
    pub params: usize,
    /// How many types it names.
    pub types: usize,
    pub steps: Vec<Step>,
    /// Whether an instance of it is read.
    pub has_instances: bool,
    /// Whether an expression of the description may ask where a stream
    /// stands from elsewhere: where each field starts is then said.
    pub stands: bool,
}

#[derive(Debug, PartialEq, Serialize)]
pub enum Step {
    /// The fields of these places, up to the second, which `make` writes.
    /// What comes next starts on a whole byte.
    Asked(usize, usize),
    One(One),
    /// Bits that take whole bytes together, eight at most.
    Bits(Bits),
}

#[derive(Debug, PartialEq, Serialize)]
pub struct One {
    pub place: usize,
    pub cond: Option<Num>,
    /// The number of the field of the whole, for one that is repeated.
    pub array: Option<usize>,
    /// Whether it is a list that ends at one of its elements: it has one at
    /// least.
    pub ends_at_one: bool,
    pub item: Item,
}

#[derive(Debug, PartialEq, Serialize)]
pub enum Item {
    /// A number, and what it is when it is not given.
    Number(Order2, Absent),
    /// One that [`Rule::leaves`] tells: the room that it has, asked for
    /// where it is filled up to that.
    Leaf(usize, Plain, Room),
    /// Numbers that follow one another, which [`Rule::leaves`] tells.
    Column(usize),
    Held(Held),
    Choice(Choice),
}

/// A number, as it is when its order is known or is the first one, and as
/// it is in the other order, with the number of its field.
#[derive(Debug, PartialEq, Serialize)]
pub struct Order2 {
    pub first: (Prim, usize),
    pub other: Option<(Prim, usize)>,
}

#[derive(Debug, PartialEq, Serialize)]
pub enum Absent {
    /// Zero, which is worked out afterwards.
    Free,
    Is(Num),
    /// `make` says.
    Asked,
}

/// Whether a leaf stands as it is given.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub enum Plain {
    No,
    Bytes,
    /// A text in UTF-8.
    Text,
}

#[derive(Debug, PartialEq, Serialize)]
pub enum Room {
    /// Nothing is made of it.
    Open,
    Sized(Num),
    /// All that is left of what holds it.
    Left,
}

/// A structure.
#[derive(Debug, PartialEq, Serialize)]
pub struct Held {
    pub field: usize,
    pub ty: usize,
    /// What it is handed: nothing for what `make` works out.
    pub params: Vec<Option<Num>>,
    /// The window it stands in, by its number.
    pub window: Option<(usize, Room)>,
}

#[derive(Debug, PartialEq, Serialize)]
pub struct Choice {
    pub on: On,
    /// Each case and what it is: none for what `make` writes.
    pub cases: Vec<(Key, Option<Item>)>,
    pub other: Other,
}

/// What is taken when no case is.
#[derive(Debug, PartialEq, Serialize)]
pub enum Other {
    Item(Box<Item>),
    /// Nothing is there.
    Nothing,
    /// `make` says.
    Asked,
}

#[derive(Debug, PartialEq, Serialize)]
pub enum On {
    Number(Num),
    /// A text, given at this place, or bytes that are one in ASCII.
    Text(Way, usize, bool),
}

#[derive(Debug, PartialEq, Serialize)]
pub enum Key {
    Number(i64),
    Text(Vec<u8>),
}

#[derive(Debug, PartialEq, Serialize)]
pub struct Bits {
    pub order: Order,
    /// How many bytes they take: the last bits of the last one may be of
    /// none.
    pub bytes: usize,
    pub all: Vec<Bit>,
}

#[derive(Debug, PartialEq, Serialize)]
pub struct Bit {
    pub place: usize,
    pub field: usize,
    pub width: u8,
}

/// The way to a structure, from the one that is written.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct Way(pub Vec<Hop>);

/// From a structure to another, and the number of the type that it is of.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub enum Hop {
    Parent(usize),
    Root(usize),
    Field(usize, usize),
    Element(usize, Box<Num>, usize),
}

/// A number that is worked out from what was given. Where something of it
/// was not, or it leaves 64 bits, `make` is asked for the field.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub enum Num {
    Known(i64),
    /// The number that a field is.
    Value(Way, usize),
    /// The bit that a field is.
    Truth(Way, usize),
    Element(Way, usize, Box<Num>),
    /// How many elements a list has.
    Count(Way, usize),
    /// How many bytes were given.
    Long(Way, usize),
    Param(Way, usize),
    /// The number that a text is, in digits of a base.
    Digits(Way, usize, u32),
    /// Whether what was given is this.
    Is(Way, usize, Same),
    /// Where the field starts in its stream, and how long that is.
    At,
    Size,
    /// The number of the element.
    Index,
    Negative(Box<Num>),
    Inverted(Box<Num>),
    Not(Box<Num>),
    /// It, when it is from the first of these to the second.
    Among(Box<Num>, i64, i64),
    And(Box<[Num; 2]>),
    Or(Box<[Num; 2]>),
    If(Box<[Num; 3]>),
    /// The second, that is not known unless the first holds.
    When(Box<[Num; 2]>),
    Two(Do, Box<[Num; 2]>),
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub enum Same {
    Text(Vec<u8>),
    Bytes(Vec<u8>),
    /// Bytes, as the text that they are in ASCII.
    Ascii(Vec<u8>),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub enum Do {
    Add,
    Sub,
    Mul,
    Div,
    Rem,
    Shl,
    Shr,
    And,
    Or,
    Xor,
    Eq,
    Ne,
    Lt,
    Le,
    Gt,
    Ge,
}

/// What a part of an expression is.
#[derive(Clone, Copy, PartialEq)]
enum Is {
    Int,
    Bool,
    /// A number of the enum at this address.
    Enum(usize),
}

/// Where a structure ends: whether the next field may start in a byte that
/// bits left unfinished.
#[derive(Clone, Copy, PartialEq)]
enum Ends {
    /// After so many bits of a byte.
    After(u8),
    Unknown,
}

const WHOLE: Ends = Ends::After(0);

impl Writing {
    pub fn of(library: &Library, lowered: &Lowered) -> Writing {
        // The types that `make` gives the values of are those of what the
        // fields are read from.
        let read = trees::spoken(library);
        let library = read.as_ref().unwrap_or(library);
        let tree = Tree::with_opaque(library);
        let count = tree.nodes().len();
        let tables = (0..count).map(|ty| {
            let path = tree.path(ty);
            Table::new(tree.nodes()[ty].ty, &path, &lowered.unread)
        });
        let mut all = Making {
            tables: tables.collect(),
            fields: fields_of(library, lowered),
            typing: Typing::of(library),
            tree: &tree,
            lowered,
            sizes: Sizes::new(library),
            ragged: vec![false; count],
            left: super::text::not_by_structure(library, &tree),
            waiting: Waiting::of(&tree),
        };
        // One that ends so makes those that end with it do too.
        loop {
            let ragged: Vec<bool> = (0..count).map(|ty| all.ends(ty) != WHOLE).collect();
            if ragged == all.ragged {
                break;
            }
            all.ragged = ragged;
        }
        let stands = all.asks(|name, own| matches!(name, Some("pos" | "eof")) && !own);
        let names_streams = all.asks(|name, own| name.is_none() && !own);
        let rules = (0..count).map(|ty| all.rule(ty, stands));
        Writing {
            rules: rules.collect(),
            names_streams,
        }
    }

    /// The fields of sequences that code leaves to `make`, whatever their
    /// values, and those that it leaves in some of their cases. It leaves
    /// more where a value is not told as it expects, and the instances are
    /// always for `make` to place.
    pub fn left(&self) -> (Vec<String>, Vec<String>) {
        let (mut left, mut in_cases) = (Vec::new(), Vec::new());
        for (ty, rule) in self.rules.iter().enumerate() {
            if !rule.is_code {
                left.extend((0..rule.first_instance).map(|place| self.name(ty, place)));
                continue;
            }
            for step in &rule.body.steps {
                match step {
                    Step::Asked(from, to) => {
                        left.extend((*from..*to).map(|place| self.name(ty, place)));
                    }
                    Step::One(One {
                        place,
                        item: Item::Choice(choice),
                        ..
                    }) if choice.other == Other::Asked
                        || choice.cases.iter().any(|(_, item)| item.is_none()) =>
                    {
                        in_cases.push(self.name(ty, *place));
                    }
                    _ => {}
                }
            }
        }
        (left, in_cases)
    }

    /// The field at a place of a type, as `type/field`. The instances of a
    /// type are asked for together, and have no name of their own.
    pub fn name(&self, ty: usize, place: usize) -> String {
        let of = &self.rules[ty];
        if place >= of.first_instance {
            return format!("{}/instances", of.path);
        }
        let is = |(_, one): &&(String, Option<usize>)| *one == Some(place);
        let name = of.names.iter().find(is).map_or("", |(name, _)| name);
        format!("{}/{name}", of.path)
    }
}

struct Making<'t, 'a> {
    tree: &'t Tree<'a>,
    tables: Vec<Table>,
    fields: Fields,
    typing: Typing<'a>,
    lowered: &'a Lowered,
    sizes: Sizes<'a>,
    /// Whether the structures of each type may end in the middle of a byte.
    ragged: Vec<bool>,
    /// The types that are left to `make`: texts, which are printed, and those
    /// of composites that are given others.
    left: Vec<bool>,
    /// The instances that are written when they are asked for, by `make`: so
    /// are the structures that have one, and the fields that ask for one.
    waiting: Waiting<'a>,
}

/// A rule that is being made.
struct Draft<'m, 't, 'a> {
    of: &'m Making<'t, 'a>,
    ty: usize,
    types: Vec<usize>,
    fields: Vec<u32>,
    leaves: Vec<Leaf>,
    windows: Vec<Window>,
}

/// The place of a thing in a list, where it is added when it is not there.
fn numbered<T: PartialEq>(all: &mut Vec<T>, one: T) -> usize {
    all.iter().position(|is| *is == one).unwrap_or_else(|| {
        all.push(one);
        all.len() - 1
    })
}

impl<'a> Making<'_, 'a> {
    fn ty(&self, ty: usize) -> &'a Type {
        self.tree.nodes()[ty].ty
    }

    /// Whether an expression says something of a stream that is wanted: `is`
    /// is asked of each name that is taken of one, and of each stream
    /// itself, with whether that stream is the one that the field of the
    /// expression is read in, while it is. An instance may be worked out when
    /// something else is written.
    fn asks(&self, is: impl Fn(Option<&str>, bool) -> bool) -> bool {
        let of_stream = |expr: &Expr| match expr {
            Expr::Name(name) if name == "_io" => Some(true),
            Expr::Member(_, name) if name == "_io" => Some(false),
            _ => None,
        };
        let asks = |expr: &Expr, own: bool| {
            let mut left = vec![expr];
            while let Some(one) = left.pop() {
                let is_wanted = match one {
                    Expr::Member(base, name) => {
                        of_stream(base).is_some_and(|here| is(Some(name), here && own))
                    }
                    _ => false,
                };
                // The stream of the field itself is not another one.
                if is_wanted || of_stream(one).is_some_and(|here| is(None, here)) {
                    return true;
                }
                left.extend(one.parts());
            }
            false
        };
        // A structure is told of when the reference is asked for something of
        // it, which may be after it was written.
        let of_field = |attr: &Attr| {
            let handed = handed(attr).into_iter().any(|expr| asks(expr, false));
            handed || said(attr).into_iter().any(|expr| asks(expr, true))
        };
        self.tree.nodes().iter().any(|node| {
            let instances = node.ty.instances.iter().any(|one| match &one.body {
                InstanceBody::Value { value, cond, .. } => {
                    asks(value, false) || cond.as_ref().is_some_and(|cond| asks(cond, false))
                }
                InstanceBody::Read { pos, io, attr } => {
                    let place = pos.iter().chain(io).any(|expr| asks(expr, false));
                    place || of_field(attr)
                }
            });
            instances || node.ty.seq.iter().any(of_field)
        })
    }

    /// The type that this name is, when a description defines it.
    fn named(&self, from: usize, path: &[String]) -> Option<usize> {
        let found = self.tree.find_type(from, path)?;
        self.tree.opaque(found).is_none().then_some(found)
    }

    /// Where the structures of a type end.
    fn ends(&self, ty: usize) -> Ends {
        let seq = &self.ty(ty).seq;
        seq.iter().fold(WHOLE, |at, attr| self.after(ty, attr, at))
    }

    /// Where a field ends that starts there.
    fn after(&self, ty: usize, attr: &Attr, at: Ends) -> Ends {
        let is_there = attr.cond.is_none() && attr.repeat.is_none();
        let end = match &attr.what {
            What::Switch(choice) => {
                let mut ends = choice
                    .cases
                    .iter()
                    .map(|(_, what)| self.after_one(ty, attr, what, at));
                let first = ends.next().unwrap_or(at);
                match ends.all(|end| end == first) && (first == at || attr.extent.is_some()) {
                    true => first,
                    false => Ends::Unknown,
                }
            }
            what => self.after_one(ty, attr, what, at),
        };
        match is_there || end == at {
            true => end,
            false => Ends::Unknown,
        }
    }

    fn after_one(&self, ty: usize, attr: &Attr, what: &What, at: Ends) -> Ends {
        match what {
            What::Bits { width, .. } => match at {
                Ends::After(taken) => {
                    Ends::After(((u32::from(taken) + u32::from(*width)) % 8) as u8)
                }
                Ends::Unknown => Ends::Unknown,
            },
            What::User { path, .. } if attr.extent.is_none() && attr.process.is_none() => {
                match self.named(ty, path) {
                    Some(held) if !self.ragged[held] => at,
                    _ => Ends::Unknown,
                }
            }
            What::Composite { .. } | What::TypeParam(_) | What::Text(_) | What::Switch(_) => {
                Ends::Unknown
            }
            _ => WHOLE,
        }
    }

    fn rule(&self, ty: usize, stands: bool) -> Rule {
        let of = self.ty(ty);
        let mut names: Vec<(String, Option<usize>)> = Vec::new();
        for place in 0..of.seq.len() + of.instances.len() {
            let is_read = match place.checked_sub(of.seq.len()) {
                Some(index) => matches!(of.instances[index].body, InstanceBody::Read { .. }),
                None => true,
            };
            let name = name_of(of, place).into_owned();
            names.push((name, is_read.then_some(place)));
        }
        names.extend(of.params.iter().map(|param| (param.id.clone(), None)));
        let mut sorted: Vec<&str> = names.iter().map(|(name, _)| name.as_str()).collect();
        sorted.sort_unstable();
        let is_clear = sorted.windows(2).all(|two| two[0] != two[1]);
        let mut draft = Draft {
            of: self,
            ty,
            types: Vec::new(),
            fields: Vec::new(),
            leaves: Vec::new(),
            windows: Vec::new(),
        };
        let is_code =
            is_clear && !self.left[ty] && !self.waiting.is_of(of) && self.tree.opaque(ty).is_none();
        let steps = match is_code {
            true => draft.steps(&of.seq),
            false => Vec::new(),
        };
        let is_read = |body: &InstanceBody| matches!(body, InstanceBody::Read { .. });
        let body = Body {
            places: of.seq.len() + of.instances.len(),
            params: of.params.len(),
            types: draft.types.len(),
            steps,
            has_instances: of.instances.iter().any(|one| is_read(&one.body)),
            stands,
        };
        let written = postcard::to_allocvec(&body).expect("a body is written in memory");
        let chooses = self.tree.endian(ty);
        let chooses = chooses.filter(|(_, endian)| matches!(endian, Endian::Switch(_)));
        Rule {
            path: self.tree.path(ty),
            key: Hash::of(&[b"trame writing 2\0", &written[..]].concat()),
            size: written.len(),
            body,
            is_code,
            types: draft.types,
            fields: draft.fields,
            leaves: draft.leaves,
            windows: draft.windows,
            names,
            chooses: chooses.map(|(ty, _)| ty),
            first_instance: of.seq.len(),
            file: self.tree.nodes()[ty].file,
            is_first: self.tree.nodes()[ty].parent.is_none(),
        }
    }
}

/// What chooses the type that a field is, and what that is handed.
fn handed(attr: &Attr) -> Vec<&Expr> {
    let mut all: Vec<&Expr> = Vec::new();
    match &attr.what {
        What::User { args, .. } | What::Composite { args, .. } => all.extend(args),
        What::Switch(choice) => {
            all.push(&choice.on);
            for (key, what) in &choice.cases {
                all.extend(key);
                if let What::User { args, .. } = what {
                    all.extend(args);
                }
            }
        }
        _ => {}
    }
    all
}

/// The other expressions of a field, but for those that `make` does not look
/// at.
fn said(attr: &Attr) -> Vec<&Expr> {
    let mut all: Vec<&Expr> = attr.cond.iter().collect();
    if let Some(Repeat::Times(times)) = &attr.repeat {
        all.push(times);
    }
    if let Some(Extent::Sized {
        size: Size::Bytes(size),
        ..
    }) = &attr.extent
    {
        all.push(size);
    }
    match &attr.process {
        Some(Process::Xor(key) | Process::Rol(key) | Process::Ror(key)) => all.push(key),
        Some(Process::Custom { args, .. }) => all.extend(args),
        Some(Process::Zlib) | None => {}
    }
    all.extend(attr.valid.iter().flat_map(|valid| &valid.eq));
    all
}
