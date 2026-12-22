//! Structures lowered to plans.
//!
//! [`lower`] writes the plan that reads what a description says: a rule for
//! each type, a field for each attribute, a slot for each number that an
//! expression names. A plan names nothing, so this is where names are
//! resolved: types and enums from the type that uses them outwards, then
//! among the descriptions it imports.
//!
//! What the plan reads is what Kaitai reads when it is handed a file: the
//! sequence of each type, then its instances read at a position, in the
//! order they are declared. A computed instance is written out where it is
//! used.
//!
//! An instance read at a position is read once each time its type is read.
//! One that an expression names is read before the field where it is first
//! named. Its position counts from the start of the stream its type is read
//! in, or of the one that `io` names: the stream of a structure above
//! (`_root._io`, `_parent._io`), or that of a structure read before it
//! (`header._io`). It is a field like another, that holds what is found
//! there ([`Field::instance`]). Two fields may cover the same bytes: nothing
//! is checked of that.
//!
//! An instance that cannot be written as a plan is left out when no
//! expression needs it, and [`Lowered::unread`] lists it. Which ones can is
//! found by trying: the plan is written with none but those that are
//! needed, then again with more of them as long as it can be written.
//!
//! A plan says where each field is, not what it is. [`Lowered::fields`] says
//! that for each field of the plan: a structure, an array, or bytes read
//! as a number, as bits, as text or as they are. A field of the
//! description is several fields of the plan when it is read in several
//! ways: an array and each of its elements, a type chosen by a value, a
//! number under a byte order that a value chooses. They have one name.
//!
//! What a plan cannot say yet is refused, by name: [`lower`] gives every
//! construct that stands in the way, with the type and the field it was
//! found in. Nothing is left out in silence.
//!
//! Values that a type takes from outside (`_parent.x`, `_root.x`, where its
//! stream starts) reach its rule as arguments, after its parameters: each
//! caller passes its own. Which values a rule needs is only known once its
//! body and the bodies it calls are written, so everything is written again
//! until nothing more is asked for.
//!
//! A value of a structure that a field holds (`header.len`) is worked out
//! by the rule of that structure where it ends, and given back to the call
//! that reads the field: the call keeps it in a slot. A rule gives back
//! what any of its callers asks for, and each call keeps what the type it
//! stands in asks of that field. `_.len` is the same of the element that a
//! repetition just read.
//!
//! A plan has no memory for the elements of an array: it keeps where the
//! array starts and how many elements it has, and an element that an
//! expression names is read again from its bytes, without its fields. When
//! every element has one size known before anything is read, its place is
//! computed. Otherwise the elements before it are read again first. Two
//! elements need no reading: the last one that was read, and the one before
//! the element being read (`entries[_index - 1]`), whose numbers are still
//! in the slots that a repetition fills. An array of another structure
//! hands where it starts and how many elements it has as any other value,
//! and what its elements take from the structure that holds it is named
//! from there. An array that is an instance read at a position is an array
//! like another, read where the instance is.
//!
//! An element outside its array is no match, only where Kaitai looks for
//! it, as for a division by zero. A value that a structure gives back or is
//! handed is worked out whether it is used or not: when it needs an element
//! that is not there, a second number says so, and whoever uses the value
//! fails then.
//!
//! The span of a bit field is the bytes that hold its bits, so two bit
//! fields may share a byte, and its number is worked out from those bytes.
//! A field that is not a bit field starts at the next whole byte, as in
//! Kaitai. Where a bit field stands depends on no value: one that is
//! repeated, under a condition or in a choice of types is refused.
//!
//! A size (`header._sizeof`, `sizeof<header>`, `_sizeof` for the type an
//! expression stands in) is a number known before anything is read, as in
//! Kaitai: that of a type every field of which is always there and has a
//! size of its own. Anything else has no such size and is refused.
//!
//! Bytes and strings are only ever compared with constants
//! (`magic == "RIFF"`, a choice of types on a string). Every constant of
//! the library has a number, from 1 on. Where a field that is compared is
//! read, the plan looks at its bytes ahead and keeps the number of the
//! constant that the value of the field is, or 0, among those it is
//! compared with; the comparison is then one of numbers. That number is
//! passed on and given back as any other. The value is what Kaitai
//! compares: the bytes without their padding, then up to their terminator.
//! A constant string is compared by its bytes in the encoding of the
//! field: ASCII, UTF-8, or UTF-16 where no terminator ends it.
//!
//! A number seen as another number (`x.as<u4>`) keeps its value, and is no
//! match when the type cannot hold it, only where Kaitai looks for it. Eight
//! bytes hold every number of a plan: `.as<u8>` and `.as<s8>` change
//! nothing, and a negative number seen as `u8` is the number of the same 64
//! bits.
//!
//! A structure seen as one of the types a field chooses from
//! (`body.as<header>.len`) is asked what a structure of that type is asked.
//! Beside the values it keeps of a choice, a rule keeps which type was read:
//! when that is another one, or nothing was read, there is no match, only
//! where Kaitai looks for the member. `_parent` may be seen as one of the
//! types that read this one: a caller of another type says that what is
//! asked of it is not there.
//!
//! What `valid` says bytes or a string must be is looked for in the bytes
//! ahead too, and no number is kept for it.
//!
//! Where the plan and Kaitai differ:
//!
//! - Numbers are 64 bits wide and wrap. An unsigned number of eight bytes
//!   above `2^63` compares as negative.
//! - Every round of a repetition takes at least one byte: a repeated
//!   element that is empty fails.
//! - A division or a remainder by zero is no match, as Kaitai stops there
//!   with an error: only where Kaitai works it out, so not in the side of a
//!   `?:`, an `and` or an `or` that it leaves alone. One that may be by zero
//!   is refused in a value that a structure gives back or is handed from
//!   above, which Kaitai works out only if it is used.
//! - A computed instance is a number whatever its `if` says.
//! - A field that was not read, under a condition that did not hold, is 0
//!   where it is named, and so is anything of a structure that was not read.
//!   Bytes or a string that were not read are equal to no constant. An
//!   array that was not read has no elements.
//! - Kaitai reads an instance when it is asked for, and a plan reads them
//!   all: a file in which an instance that nobody asks for cannot be read
//!   does not match. One under an `if` that does not hold is not read.
//! - Structures that instances put inside one another without end, as a
//!   list whose last element points back at its first, go as deep as an
//!   engine goes, which is an error.

use std::collections::{BTreeSet, HashMap};
use std::fmt;

use crate::expr::{self, BinOp, Expr, UnOp};
use crate::model::{
    Attr, Endian, Enum, Extent, Instance, InstanceBody, Library, Number, Param, Process, Repeat,
    Size, Switch, Terminator, Type, Valid, ValueType, What,
};
use crate::plan::build::{
    ahead, also, at, byte, bytes, call, call_into, case, check, choice, end, fail, field, lit,
    many, num, peek, seq, set, skip, slot, sub, switch, switch_or, times,
};
use crate::plan::{ByteSet, MAX_SLOTS, Num, NumOp, Op, Plan, Rule};
use crate::prim::{Kind, Order, Prim};

/// How many times everything is written again before giving up. Each time
/// brings at least one more value to keep or to pass on.
const PASSES: usize = 64;

/// Through how many types inside one another a size is worked out.
const SIZED: usize = 64;

/// The member of `_io` that stands for where a stream starts. No
/// description can write it.
const START: &str = "start of the stream";

/// The member of bytes or of a string that says which constant they are.
/// No description can write it.
const WHICH: &str = "which constant it is";

/// The member of an array that says where its first element starts, as a
/// position in the input. No description can write it.
const PLACE: &str = "where it starts";

/// The member of `_io` that says where a stream ends, as a position in the
/// input. No description can write it.
const END: &str = "end of the stream";

/// The member of a value that says whether every element it needs is in its
/// array: 1, or 0. No description can write it.
const THERE: &str = "whether it is there";

/// The member of a structure that is the structure itself, seen as a type:
/// this, then the type. No description can write it. Once a cast is written
/// so, it no longer matters from which type its own type was named.
const SEEN: &str = "seen as type ";

/// Through how many computed instances an array or a structure is looked
/// for.
const ALIASES: usize = 8;

/// A plan, what its fields are, and what it leaves aside.
#[derive(Clone, Debug, PartialEq)]
pub struct Lowered {
    pub plan: Plan,
    /// What each field of the plan is, in the order of [`Plan::fields`].
    pub fields: Vec<Field>,
    /// The names that integers may have: each list is the values of one
    /// enum, with the name of each.
    pub enums: Vec<Vec<(i64, String)>>,
    /// Instances read at a position that the plan does not read,
    /// `type/instance`, sorted: they cannot be written as a plan yet.
    pub unread: Vec<String>,
}

/// What a field of a plan is.
#[derive(Clone, Debug, PartialEq)]
pub struct Field {
    /// Its name in the structure that holds it.
    pub name: String,
    pub reading: Reading,
    /// The names of its values, as an index into [`Lowered::enums`].
    pub names: Option<usize>,
    /// For an instance read at a position, its place among the instances of
    /// its type. Its bytes may be anywhere in the input: they need not be
    /// among those of the structure that holds it.
    pub instance: Option<usize>,
}

/// How the bytes of a field are read.
#[derive(Clone, Debug, PartialEq)]
pub enum Reading {
    /// A structure: it holds the fields found inside it.
    Structure,
    /// A repeated field: its elements are the fields found inside it.
    Array,
    Number(crate::prim::Prim),
    /// Bits of the bytes of the field: `width` of them, after the `taken`
    /// first bits of the first byte, counted from the highest bit down
    /// when the order is big and from the lowest up when it is little.
    Bits {
        taken: u8,
        width: u8,
        order: Order,
    },
    Bytes(Cut),
    /// Text in an encoding, named as the description names it. `None`: the
    /// description names none.
    Text {
        encoding: Option<String>,
        cut: Cut,
    },
}

/// What is taken off the end of the bytes of a field to get its value:
/// first the padding, then what follows a terminator.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Cut {
    /// Bytes of this value at the end are padding.
    pub pad: Option<u8>,
    /// The value ends at the first byte of this value, which is part of it
    /// or not.
    pub terminator: Option<(u8, bool)>,
}

/// A construct that cannot be written as a plan yet.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Unsupported {
    /// The type, and the field when there is one: `png::chunk/len`.
    pub at: String,
    /// What it is, as `group/label`.
    pub construct: String,
}

impl fmt::Display for Unsupported {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}", self.at, self.construct)
    }
}

/// The plan that reads the first description of the library, or every
/// construct that cannot be written as a plan yet, sorted.
pub fn lower(library: &Library) -> Result<Lowered, Vec<Unsupported>> {
    let mut read = Instances::new();
    let mut out = Instances::new();
    let (mut lowered, mut aside) = settle(library, &read)?;
    // Each instance is kept or left out once. One that is kept may bring
    // types whose own instances are then to be tried. They are tried
    // together, and by halves where that fails.
    loop {
        let left: Vec<_> = aside.difference(&out).copied().collect();
        if left.is_empty() {
            return Ok(lowered);
        }
        let mut groups = vec![&left[..]];
        while let Some(group) = groups.pop() {
            let mut more = read.clone();
            more.extend(group);
            match settle(library, &more) {
                Ok(found) => ((lowered, aside), read) = (found, more),
                Err(_) if group.len() == 1 => out.extend(group),
                Err(_) => {
                    let (first, second) = group.split_at(group.len() / 2);
                    groups.extend([second, first]);
                }
            }
        }
    }
}

/// Instances, each as a type and its place among the instances of the type.
type Instances = BTreeSet<(usize, usize)>;

/// The plan that reads these instances and those that expressions need, with
/// the instances it leaves aside.
fn settle(library: &Library, read: &Instances) -> Result<(Lowered, Instances), Vec<Unsupported>> {
    let mut lowerer = Lowerer::new(library);
    lowerer.wanted.clone_from(read);
    let Some(&root) = lowerer.roots.first() else {
        return Err(vec![unsupported("", "library/no description")]);
    };
    for _ in 0..PASSES {
        if lowerer.pass(root) {
            return lowerer.finish();
        }
    }
    let at = &lowerer.nodes[root].path;
    Err(vec![unsupported(at, "type/values that do not settle")])
}

fn unsupported(at: &str, construct: impl Into<String>) -> Unsupported {
    Unsupported {
        at: at.to_string(),
        construct: construct.into(),
    }
}

/// Bytes or a string written in a description.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Fixed {
    Bytes(Vec<u8>),
    Text(String),
}

impl Fixed {
    /// A string, or a list of numbers that are each a byte.
    fn of(expr: &Expr) -> Option<Fixed> {
        let byte = |item: &Expr| match item {
            Expr::Int(value) => u8::try_from(*value).ok(),
            _ => None,
        };
        match expr {
            Expr::Str(text) => Some(Fixed::Text(text.clone())),
            // Nothing says what an empty list is a list of.
            Expr::Array(items) if !items.is_empty() => {
                Some(Fixed::Bytes(items.iter().map(byte).collect::<Option<_>>()?))
            }
            _ => None,
        }
    }

    /// What it is, as [`sort`] says it of a field.
    fn sort(&self) -> &'static str {
        match self {
            Fixed::Bytes(_) => "bytes",
            Fixed::Text(_) => "a string",
        }
    }
}

/// A type and the byte order it is read in when a caller decides it.
type Key = (usize, Option<Order>);

/// A value asked of a structure: the type of the structure, and the value as
/// that type writes it.
type Asked = (usize, Expr);

/// What a cast is to.
enum Cast {
    /// An integer of this many bits, signed or not.
    Integer {
        bits: u32,
        signed: bool,
    },
    Type(usize),
    NotFound,
    /// Something else, by its name.
    Other(String),
}

/// A type in the tree of the types of a library.
struct Node<'a> {
    ty: &'a Type,
    /// The type it is nested in.
    parent: Option<usize>,
    /// The description it comes from, as an index in the library.
    file: usize,
    /// `root::nested::type`
    path: String,
    /// The types nested in it.
    children: Vec<usize>,
}

/// An array that an expression names.
struct Array {
    /// The type that has it, and its place in the sequence of that type.
    owner: usize,
    field: usize,
    /// The structure that holds it, as the expression names it. `None` for
    /// the one the expression stands in.
    of: Option<Expr>,
}

/// What an expression that is not a number names.
enum Found {
    /// A structure: its type, and how it is named, as in [`Array::of`].
    Structure(usize, Option<Expr>),
    /// A structure of a type chosen among several: the type that has the
    /// field, the place of the field in it, and how the structure is named.
    Choice(usize, usize, Expr),
    Array(Array),
}

/// Which element of an array.
enum Pick<'e> {
    At(&'e Expr),
    First,
    Last,
}

/// Where the elements of an array are, seen from an expression.
#[derive(Clone, Copy, PartialEq)]
enum Stage {
    /// They are being read again: those before this one are known.
    Again,
    /// They are being read, and this one is not read yet.
    Before,
    /// They are being read, and this one was just read.
    After,
    /// They were all read.
    Past,
}

struct Lowerer<'a> {
    library: &'a Library,
    nodes: Vec<Node<'a>>,
    /// The root type of each description.
    roots: Vec<usize>,
    /// The type that `_parent` is in each type, when only one reads it.
    above: Vec<Option<usize>>,

    // What is learnt from one pass to the next.
    /// Fields whose number is kept in a slot, as a type and a name.
    kept: BTreeSet<(usize, String)>,
    /// Values each rule is given from outside, in the order of its extra
    /// arguments, each as the rule itself writes it.
    needs: HashMap<Key, Vec<Expr>>,
    /// What the rules of each type give back, each as the type itself
    /// writes it.
    gives: HashMap<usize, Vec<Expr>>,
    /// What each field is asked for of the structure it reads, as a type
    /// and the place of the field in it: in its sequence, or after it for
    /// an instance.
    asked: HashMap<(usize, usize), Vec<Asked>>,
    /// The constants that bytes and strings are compared with. The number
    /// of each is its place, from 1 on.
    constants: Vec<Fixed>,
    /// The constants each field is compared with, by their numbers, as a
    /// type and the place of the field in its sequence.
    compared: HashMap<(usize, usize), BTreeSet<i64>>,
    /// Likewise for what a type takes from outside or gives back, as the
    /// type and the value it writes.
    among: HashMap<(usize, String), BTreeSet<i64>>,
    /// Instances that are read: those asked for from the start, and those
    /// that an expression needs.
    wanted: Instances,
    /// Arrays whose first place is kept, as a type and the place of the
    /// field in it, and those whose elements are counted.
    placed: BTreeSet<(usize, usize)>,
    counted: BTreeSet<(usize, usize)>,
    /// What a type takes from outside or gives back that needs an element
    /// that may not be there, as the type and the value it writes.
    doubtful: BTreeSet<(usize, String)>,
    /// Choices of types that are seen as one of them, as a type and the
    /// place of the field in it: which type was read is kept.
    told_apart: BTreeSet<(usize, usize)>,
    changed: bool,

    // What one pass writes.
    rules: Vec<Option<Rule>>,
    index: HashMap<Key, usize>,
    queue: Vec<(Key, usize)>,
    fields: Vec<String>,
    /// What each field is, beside its name.
    shapes: Vec<Field>,
    /// The fields of the plan that a field of a type is, one for each way
    /// it is read.
    field_ids: HashMap<(usize, usize), Vec<u32>>,
    enums: Vec<Vec<(i64, String)>>,
    /// Where each enum is in that list, by its address in the library.
    enum_ids: HashMap<usize, usize>,
    refused: BTreeSet<Unsupported>,
    /// Instances that are not read.
    aside: Instances,
    /// The rules that read an element again: the rule, the rule of the
    /// element, and where that is written.
    again: BTreeSet<(usize, usize, String)>,
    /// How many casts were written that may be no match.
    casts: usize,
}

/// What `_` stands for.
enum It {
    Nothing,
    Value(Num),
    /// Something that is not a number, by its kind.
    Other(&'static str),
}

/// Where a bit field stands among the fields around it.
#[derive(Clone, Copy)]
struct Bits {
    /// Bits of its first byte that the fields before it took.
    taken: usize,
    order: Order,
    /// Whether the field before it left a byte unfinished in the other
    /// order.
    turned: bool,
    /// Whether a bit field follows: it starts where this one ends. Anything
    /// else starts at the next byte.
    followed: bool,
}

/// Where an instance is read.
struct Away {
    pos: Num,
    end: Num,
    /// What the position must be, checked first.
    good: Option<Op>,
    /// The start of its stream when it is not that of its type.
    stream: Option<Num>,
}

/// The part of a [`Scope`] that says from where names are looked up.
struct Frame {
    ty: usize,
    order: Option<Order>,
    read: usize,
    reading: Option<usize>,
    stream: Option<Num>,
    own: bool,
    added: bool,
    it: It,
    bits: Option<Bits>,
    at: String,
}

/// An element being read again.
struct Again {
    owner: usize,
    field: usize,
    of: Option<Expr>,
    /// The slot of its number, or of each value its structure gives back.
    number: Option<usize>,
    members: Vec<(Asked, usize)>,
    /// The slot that says which type was read, for a choice of types.
    kind: Option<usize>,
    /// Whether it depends on the element before it.
    chained: bool,
}

/// Where a rule is in the writing of its body.
struct Scope {
    key: Key,
    ty: usize,
    order: Option<Order>,
    /// Slots given out so far.
    slots: usize,
    /// The slot of each field whose number is kept.
    held: HashMap<String, usize>,
    /// The slot of each value that the structure of a field gave back: the
    /// place of the field, the value, the slot.
    members: Vec<(usize, Asked, usize)>,
    /// The slot that says which type a field was read as, by its place.
    kinds: HashMap<usize, usize>,
    /// The slot that says which constant each field is, by its place.
    which: HashMap<usize, usize>,
    /// The constants that the value being written may be: none unless it
    /// is [`WHICH`] of something.
    among: BTreeSet<i64>,
    /// How many fields of the sequence are read.
    read: usize,
    /// The instance being written, by its place after the sequence.
    reading: Option<usize>,
    /// The instances that are written, by their places in the type: those
    /// read at a position, and the computed ones that are kept.
    done: BTreeSet<usize>,
    /// What reads the instances that the field being written needs, before
    /// it.
    early: Vec<Op>,
    /// Where the instance about to be written is read.
    away: Option<Away>,
    /// Whether what is being written runs where the type is, before the
    /// field being written: what is put before the field finds the same
    /// position.
    ahead: bool,
    /// The start of the stream being read, when it is not that of the type.
    stream: Option<Num>,
    /// Whether the field being written is read too: its checks come after
    /// it, and may name it.
    own: bool,
    /// The field being written, when it is a bit field.
    bits: Option<Bits>,
    it: It,
    /// Inside a repetition: the slot that counts its rounds, once asked for.
    index: Option<Option<usize>>,
    /// The type and the field being written, for what is refused.
    at: String,
    /// How deep the expression being written is.
    depth: usize,
    /// Computed instances being written out.
    expanding: Vec<String>,

    /// What must run before the operation being written: elements read
    /// again for the numbers it uses.
    before: Vec<Op>,
    /// Slots that the attribute being written uses only for itself: those
    /// of the numbers it names, those that [`Scope::only`] leaves alone, and
    /// those that earlier attributes no longer use.
    busy: Vec<usize>,
    lasting: Vec<usize>,
    spare: Vec<usize>,
    /// The slot that says where each array starts, and the number of its
    /// elements, by its place.
    places: HashMap<usize, usize>,
    counts: HashMap<usize, Num>,
    /// Whether the element being written is read: what follows is written
    /// after it.
    added: bool,
    /// The element being read again.
    again: Option<Again>,
    /// While its reading is written with the names of the structure that
    /// holds it: how that structure is named here, and what `self` was.
    home: Option<(Option<Expr>, Frame)>,
    /// For a value worked out whether it is used or not: the slot that says
    /// that every element it needs is there, once it needs one.
    doubt: Option<Option<usize>>,
    /// Values handed so far, each with whether it is there.
    handed: Vec<(Expr, Num, Num)>,
}

impl Again {
    /// The slot of a value that the structure of the element gives back.
    fn member(&self, value: &Asked) -> Option<usize> {
        let known = |(of, _): &&(Asked, usize)| of == value;
        self.members.iter().find(known).map(|(_, kept)| *kept)
    }
}

impl Scope {
    fn take(&mut self) -> usize {
        self.slots += 1;
        self.slots - 1
    }

    /// The place in the type of the field being written.
    fn place(&self) -> usize {
        self.reading.unwrap_or(self.read)
    }

    /// How many fields of the sequence can be named.
    fn known(&self) -> usize {
        self.read + usize::from(self.own && self.reading.is_none())
    }

    /// The slot that keeps the number of a field.
    fn hold(&mut self, id: Option<&String>) -> usize {
        let Some(id) = id else {
            return self.take();
        };
        if let Some(&held) = self.held.get(id) {
            return held;
        }
        let held = self.take();
        self.held.insert(id.clone(), held);
        held
    }

    /// The slot that keeps a value the structure of a field gives back.
    fn member(&mut self, field: usize, value: &Asked) -> usize {
        let known = |(at, of, _): &&(usize, Asked, usize)| *at == field && of == value;
        if let Some((.., kept)) = self.members.iter().find(known) {
            return *kept;
        }
        let kept = self.take();
        self.members.push((field, value.clone(), kept));
        kept
    }

    /// The slot that says which type a field was read as.
    fn kind(&mut self, field: usize) -> usize {
        if let Some(&kept) = self.kinds.get(&field) {
            return kept;
        }
        let kept = self.take();
        self.kinds.insert(field, kept);
        kept
    }

    /// A slot for the attribute being written alone.
    fn borrow(&mut self) -> usize {
        let slot = self.spare.pop().unwrap_or_else(|| self.take());
        self.busy.push(slot);
        slot
    }

    /// The same for a slot that [`Scope::only`] must leave alone: one that
    /// lasts from one round to the next, or that says whether an element is
    /// there.
    fn borrow_for_long(&mut self) -> usize {
        let slot = self.spare.pop().unwrap_or_else(|| self.take());
        self.lasting.push(slot);
        slot
    }

    /// Lets the next attribute use the slots of the one before.
    fn release(&mut self) {
        self.spare.append(&mut self.lasting);
        self.spare.append(&mut self.busy);
        self.handed.clear();
    }

    /// Writes what must run before the next operation.
    fn flush(&mut self, ops: &mut Vec<Op>) {
        ops.append(&mut self.before);
    }

    /// Where the operations and the slots of what is written next begin,
    /// for [`Scope::only`].
    fn mark(&self) -> (usize, usize) {
        (self.before.len(), self.busy.len())
    }

    /// What was written since the mark runs only when `holds`. Its numbers
    /// are 0 otherwise.
    fn only(&mut self, (ops, slots): (usize, usize), holds: &Num) {
        let (ops, slots) = (self.before.split_off(ops), self.busy.split_off(slots));
        self.only_these(ops, &slots, holds);
        self.busy.extend(slots);
    }

    /// The same for these operations, which fill these slots.
    fn only_these(&mut self, ops: Vec<Op>, slots: &[usize], holds: &Num) {
        if !ops.is_empty() {
            let zeros = slots.iter().map(|kept| set(*kept, 0));
            let zeros = Op::Seq(zeros.collect());
            let either = switch_or(holds.clone(), [case(0, zeros)], Op::Seq(ops));
            self.before.push(either);
        }
    }

    /// Runs `then` when `there`, and is no match otherwise. For a value that
    /// may not be used, it only says that something is not there.
    fn demand(&mut self, there: Num, then: Vec<Op>) {
        if let Some(sure) = self.doubt {
            let sure = sure.unwrap_or_else(|| self.borrow_for_long());
            self.doubt = Some(Some(sure));
            let missing = set(sure, 0);
            let either = switch_or(there, [case(0, missing)], Op::Seq(then));
            self.before.push(either);
        } else {
            self.before.push(check(there));
            self.before.extend(then);
        }
    }

    /// Exchanges from where names are looked up.
    fn swap(&mut self, frame: &mut Frame) {
        std::mem::swap(&mut self.ty, &mut frame.ty);
        std::mem::swap(&mut self.order, &mut frame.order);
        std::mem::swap(&mut self.read, &mut frame.read);
        std::mem::swap(&mut self.reading, &mut frame.reading);
        std::mem::swap(&mut self.stream, &mut frame.stream);
        std::mem::swap(&mut self.own, &mut frame.own);
        std::mem::swap(&mut self.added, &mut frame.added);
        std::mem::swap(&mut self.it, &mut frame.it);
        std::mem::swap(&mut self.bits, &mut frame.bits);
        std::mem::swap(&mut self.at, &mut frame.at);
    }

    /// A number for an operation that runs in a narrower view: computed
    /// before it when it reads what is left of this one.
    fn hoisted(&mut self, value: Num, narrowed: bool, before: &mut Vec<Op>) -> Num {
        if !(narrowed && reads_left(&value)) {
            return value;
        }
        let kept = self.take();
        before.push(set(kept, value));
        slot(kept)
    }
}

impl<'a> Lowerer<'a> {
    fn new(library: &'a Library) -> Lowerer<'a> {
        let (mut nodes, mut roots) = (Vec::<Node>::new(), Vec::new());
        for (file, root) in library.roots.iter().enumerate() {
            // Types nest as deep as a description says: no recursion here.
            let mut todo = vec![(root, None::<usize>)];
            while let Some((ty, parent)) = todo.pop() {
                let index = nodes.len();
                let path = match parent {
                    Some(parent) => format!("{}::{}", nodes[parent].path, ty.id),
                    None => ty.id.clone(),
                };
                match parent {
                    Some(parent) => nodes[parent].children.push(index),
                    None => roots.push(index),
                }
                let children = Vec::new();
                nodes.push(Node {
                    ty,
                    parent,
                    file,
                    path,
                    children,
                });
                todo.extend(ty.types.iter().rev().map(|nested| (nested, Some(index))));
            }
        }
        let mut lowerer = Lowerer {
            library,
            nodes,
            roots,
            above: Vec::new(),
            kept: BTreeSet::new(),
            needs: HashMap::new(),
            gives: HashMap::new(),
            asked: HashMap::new(),
            constants: Vec::new(),
            compared: HashMap::new(),
            among: HashMap::new(),
            wanted: Instances::new(),
            placed: BTreeSet::new(),
            counted: BTreeSet::new(),
            doubtful: BTreeSet::new(),
            told_apart: BTreeSet::new(),
            changed: false,
            rules: Vec::new(),
            index: HashMap::new(),
            queue: Vec::new(),
            fields: Vec::new(),
            shapes: Vec::new(),
            field_ids: HashMap::new(),
            enums: Vec::new(),
            enum_ids: HashMap::new(),
            refused: BTreeSet::new(),
            aside: Instances::new(),
            again: BTreeSet::new(),
            casts: 0,
        };
        lowerer.above = lowerer.parents();
        lowerer
    }

    /// Writes every rule again. Says whether nothing more was asked for.
    fn pass(&mut self, root: usize) -> bool {
        self.changed = false;
        self.rules.clear();
        self.index.clear();
        self.fields.clear();
        self.shapes.clear();
        self.field_ids.clear();
        self.enums.clear();
        self.enum_ids.clear();
        self.refused.clear();
        self.aside.clear();
        self.again.clear();
        // Nobody calls the first type: nothing can be handed to it.
        if !self.nodes[root].ty.params.is_empty() {
            let at = self.nodes[root].path.clone();
            let construct = "type/parameters on the first type";
            self.refused.insert(unsupported(&at, construct));
        }
        let key = self.key(root, None);
        // A root that is given something is given where its stream starts:
        // a rule before it says so.
        let given = self.needs.get(&key).map_or(0, Vec::len);
        if given > 0 {
            self.rules.push(None);
        }
        let first = self.rule(key);
        while let Some((key, index)) = self.queue.pop() {
            self.rules[index] = Some(self.body(key));
        }
        if given > 0 {
            self.rules[0] = Some(Rule {
                name: self.nodes[root].path.clone(),
                params: 0,
                slots: 0,
                body: call(first, vec![Num::Pos; given]),
                gives: Vec::new(),
            });
        }
        !self.changed
    }

    fn finish(mut self) -> Result<(Lowered, Instances), Vec<Unsupported>> {
        self.refuse_endless();
        if !self.refused.is_empty() {
            return Err(self.refused.into_iter().collect());
        }
        let rules = self.rules.into_iter().flatten().collect();
        let fields = self.fields;
        let plan = Plan { rules, fields };
        if let Err(error) = plan.check() {
            let at = &plan.rules[error.rule].name;
            return Err(vec![unsupported(at, format!("plan/{}", error.what))]);
        }
        let named = |&(ty, index): &(usize, usize)| {
            let node: &Node = &self.nodes[ty];
            format!("{}/{}", node.path, node.ty.instances[index].id)
        };
        let mut unread: Vec<String> = self.aside.iter().map(named).collect();
        unread.sort();
        let lowered = Lowered {
            plan,
            fields: self.shapes,
            enums: self.enums,
            unread,
        };
        Ok((lowered, self.aside))
    }

    fn refuse(&mut self, scope: &Scope, construct: impl Into<String>) {
        self.refused.insert(unsupported(&scope.at, construct));
    }

    /// Refuses a construct where a number was to be written.
    fn bad(&mut self, scope: &Scope, construct: impl Into<String>) -> Num {
        self.refuse(scope, construct);
        num(0)
    }

    /// Refuses a construct where an operation was to be written.
    fn no(&mut self, scope: &Scope, construct: impl Into<String>) -> Op {
        self.refuse(scope, construct);
        fail()
    }

    // Names.

    /// The type a path names, looked up from a type outwards, then among
    /// the descriptions that its own imports.
    fn find_type(&self, from: usize, path: &[String]) -> Option<usize> {
        let (first, rest) = path.split_first()?;
        let named = |nodes: &[usize]| {
            let is = |&&node: &&usize| self.nodes[node].ty.id == *first;
            nodes.iter().find(is).copied()
        };
        let mut found = None;
        let mut at = Some(from);
        while let (None, Some(index)) = (found, at) {
            let node = &self.nodes[index];
            // A root is known inside itself by its own name.
            let itself = (node.parent.is_none() && node.ty.id == *first).then_some(index);
            found = named(&node.children).or(itself);
            at = node.parent;
        }
        let imported = || {
            let imports = self.library.imports.get(self.nodes[from].file)?;
            let roots: Vec<usize> = imports
                .iter()
                .filter_map(|&file| self.roots.get(file).copied())
                .collect();
            named(&roots)
        };
        let start = found.or_else(imported)?;
        rest.iter().try_fold(start, |ty, part| {
            let is = |&&nested: &&usize| self.nodes[nested].ty.id == *part;
            self.nodes[ty].children.iter().find(is).copied()
        })
    }

    /// The enum a path names: in the type the path leads to, or, with a
    /// bare name, in the nearest type around that has one.
    fn find_enum(&self, from: usize, path: &[String]) -> Option<&'a Enum> {
        let (name, types) = path.split_last()?;
        let named = |ty: usize| self.nodes[ty].ty.enums.iter().find(|one| one.id == *name);
        if !types.is_empty() {
            return named(self.find_type(from, types)?);
        }
        let mut at = Some(from);
        while let Some(ty) = at {
            if let Some(found) = named(ty) {
                return Some(found);
            }
            at = self.nodes[ty].parent;
        }
        None
    }

    /// A number that is known without reading anything.
    fn constant(&self, from: usize, expr: &Expr) -> Option<i64> {
        match expr {
            Expr::Int(value) => word(*value),
            Expr::Bool(value) => Some(i64::from(*value)),
            Expr::EnumLit { path, label } => {
                let values = &self.find_enum(from, path)?.values;
                word(values.iter().find(|(_, name)| name == label)?.0)
            }
            _ => None,
        }
    }

    // Sizes.

    /// How many bits the sequence of a type takes, when that is known
    /// without reading anything: every field is there and has a size of
    /// its own. `inside` is the types this one is sized for, each inside
    /// the one before: a type inside itself has no such size, nor one
    /// more than [`SIZED`] types down.
    fn bits_of_type(&self, ty: usize, inside: &mut Vec<usize>) -> Option<u64> {
        if inside.len() >= SIZED || inside.contains(&ty) {
            return None;
        }
        inside.push(ty);
        let mut fields = self.nodes[ty].ty.seq.iter();
        let total = fields.try_fold(0u64, |total, attr| {
            // What is not bits starts on a byte.
            let start = match attr.what {
                What::Bits { .. } => total,
                _ => total.next_multiple_of(8),
            };
            start.checked_add(self.bits_of_field(ty, attr, inside)?)
        });
        inside.pop();
        total
    }

    /// How many bits a field takes, all its elements together, when that
    /// is known without reading anything.
    fn bits_of_field(&self, ty: usize, attr: &Attr, inside: &mut Vec<usize>) -> Option<u64> {
        let fixed = |count: &Expr| u64::try_from(self.constant(ty, count)?).ok();
        let count = match (&attr.cond, &attr.repeat) {
            (Some(_), _) | (_, Some(Repeat::ToEnd | Repeat::Until(_))) => return None,
            (None, Some(Repeat::Many { .. })) => return None,
            (None, Some(Repeat::Times(count))) => fixed(count)?,
            (None, None) => 1,
        };
        let one = match (&attr.extent, &attr.what) {
            (Some(Extent::Sized { size, .. }), _) => match size {
                Size::Bytes(len) => fixed(len)?.checked_mul(8)?,
                Size::ToEnd => return None,
            },
            (Some(Extent::Terminated(_)), _) => return None,
            (None, What::Magic(fixed)) => 8 * fixed.len() as u64,
            (None, What::Number(Number::Exact(prim))) => 8 * prim.size() as u64,
            (None, What::Number(Number::Default { bytes, .. })) => 8 * *bytes as u64,
            (None, What::Bits { width, .. }) => u64::from(*width),
            // A structure that ends inside a byte has no size in bytes.
            (None, What::User { path, .. }) => {
                let callee = self.find_type(ty, path)?;
                let bits = self.bits_of_type(callee, inside)?;
                (bits % 8 == 0).then_some(bits)?
            }
            (None, What::Bytes | What::Str { .. } | What::Switch(_)) => return None,
            (None, What::Opaque | What::Text(_) | What::Composite { .. }) => return None,
        };
        count.checked_mul(one)
    }

    /// How many bits what an expression names takes: a field, named from
    /// the type the expression stands in or from the first type, or one of
    /// these types itself.
    fn bits_of(&self, from: usize, named: &Expr) -> Option<u64> {
        let plain = self.uncast(from, named);
        let mut names = chain(plain.as_ref().unwrap_or(named))?;
        let mut ty = from;
        if names[0] == "_root" {
            while let Some(parent) = self.nodes[ty].parent {
                ty = parent;
            }
            names.remove(0);
        }
        if names.is_empty() {
            return self.bits_of_type(ty, &mut Vec::new());
        }
        let (ty, attr) = self.field_named(ty, &names)?;
        self.bits_of_field(ty, attr, &mut Vec::new())
    }

    /// The field that names lead to from a type, each a field of the
    /// structure before it, and the type it stands in.
    fn field_named(&self, mut ty: usize, names: &[&str]) -> Option<(usize, &'a Attr)> {
        let (last, through) = names.split_last()?;
        let field = |ty: usize, name: &str| {
            let mut fields = self.nodes[ty].ty.seq.iter();
            fields.find(|attr| attr.id.as_deref() == Some(name))
        };
        let mut through = through.iter();
        while let Some(name) = through.next() {
            let mut fields = self.nodes[ty].ty.seq.iter();
            let place = fields.position(|attr| attr.id.as_deref() == Some(name))?;
            let next = through.as_slice().first().and_then(|name| seen(name));
            ty = match (next, &self.attr_at(ty, place).what) {
                (Some(cast), _) => {
                    through.next();
                    Some(cast).filter(|cast| self.reads(ty, place, *cast))?
                }
                (None, What::User { path, .. }) => self.find_type(ty, path)?,
                _ => return None,
            };
        }
        Some((ty, field(ty, last)?))
    }

    /// How many bits a type takes, by the name `sizeof` gives it: a
    /// number, bits, or a type of the description.
    fn bits_of_name(&self, from: usize, name: &str) -> Option<u64> {
        let number = |order: &str| Prim::from_name(&format!("{name}{order}"));
        if let Some(prim) = number("").or_else(|| number("le")) {
            return Some(8 * prim.size() as u64);
        }
        let digits = name.strip_prefix('b').map(|rest| {
            let order = rest.strip_suffix("le").or(rest.strip_suffix("be"));
            order.unwrap_or(rest)
        });
        if let Some(width) = digits.and_then(|digits| digits.parse::<u64>().ok()) {
            return (1..=64).contains(&width).then_some(width);
        }
        let path: Vec<String> = name.split("::").map(str::to_string).collect();
        self.bits_of_type(self.find_type(from, &path)?, &mut Vec::new())
    }

    /// A size in bytes as a number of the plan, or the refusal of what has
    /// none: `construct` says how it was asked for.
    fn sized(&mut self, scope: &Scope, bits: Option<u64>, construct: &str) -> Num {
        let bytes = bits.filter(|bits| bits % 8 == 0).map(|bits| bits / 8);
        match bytes.and_then(|bytes| i64::try_from(bytes).ok()) {
            Some(bytes) => num(bytes),
            None => self.bad(scope, format!("expr/{construct} of what has no fixed size")),
        }
    }

    // Rules.

    /// The byte order a type says, or the nearest type around it, and which
    /// of them says it.
    fn endian(&self, ty: usize) -> Option<(usize, &'a Endian)> {
        let mut at = Some(ty);
        while let Some(index) = at {
            let node = &self.nodes[index];
            if let Some(endian) = &node.ty.endian {
                return Some((index, endian));
            }
            at = node.parent;
        }
        None
    }

    /// The order bits are taken in: what a type says, or the nearest type
    /// around it, and from the highest bit of a byte when none does.
    fn bit_order(&self, ty: usize) -> Order {
        let mut at = Some(ty);
        while let Some(index) = at {
            let node = &self.nodes[index];
            if let Some(order) = node.ty.bit_endian {
                return order;
            }
            at = node.parent;
        }
        Order::Big
    }

    /// The rule of a type for a caller that reads in this order. The order
    /// of the caller only counts for a type whose order is computed by a
    /// type around it.
    fn key(&self, ty: usize, caller: Option<Order>) -> Key {
        match self.endian(ty) {
            Some((_, Endian::Fixed(order))) => (ty, Some(*order)),
            Some((by, Endian::Switch(_))) if by != ty => (ty, caller),
            _ => (ty, None),
        }
    }

    /// The index of a rule, written later if it is new.
    fn rule(&mut self, key: Key) -> usize {
        if let Some(&index) = self.index.get(&key) {
            return index;
        }
        let index = self.rules.len();
        self.rules.push(None);
        self.index.insert(key, index);
        self.queue.push((key, index));
        index
    }

    fn body(&mut self, key: Key) -> Rule {
        let (index, order) = key;
        let ty = self.nodes[index].ty;
        let path = self.nodes[index].path.clone();
        let params = ty.params.len() + self.needs.get(&key).map_or(0, Vec::len);
        let mut scope = Scope {
            key,
            ty: index,
            order,
            slots: params,
            held: HashMap::new(),
            members: Vec::new(),
            kinds: HashMap::new(),
            which: HashMap::new(),
            among: BTreeSet::new(),
            read: 0,
            reading: None,
            done: BTreeSet::new(),
            early: Vec::new(),
            away: None,
            ahead: true,
            stream: None,
            own: false,
            bits: None,
            it: It::Nothing,
            index: None,
            at: path.clone(),
            depth: 0,
            expanding: Vec::new(),
            before: Vec::new(),
            busy: Vec::new(),
            lasting: Vec::new(),
            spare: Vec::new(),
            places: HashMap::new(),
            counts: HashMap::new(),
            added: false,
            again: None,
            home: None,
            doubt: None,
            handed: Vec::new(),
        };
        let mut body = match &ty.endian {
            // The order is computed here: the sequence is written once for
            // each order, and the number chooses.
            Some(Endian::Switch(choice)) => {
                let (on, keys) = self.chosen(&mut scope, choice);
                let mut before = Vec::new();
                scope.flush(&mut before);
                let (mut cases, mut default) = (Vec::new(), None);
                // What the order depends on is read before it is known.
                let mut ops = std::mem::take(&mut scope.early);
                let done = scope.done.clone();
                for ((_, order), key) in choice.cases.iter().zip(keys) {
                    scope.order = Some(*order);
                    scope.done.clone_from(&done);
                    let body = self.seq(&mut scope, ty);
                    match key {
                        None => default = Some(Box::new(body)),
                        Some(Some(value)) => cases.push(case(value, body)),
                        Some(None) => self.refuse(&scope, "switch/case that is not a constant"),
                    }
                }
                // Which order it was is not known after it.
                scope.order = None;
                ops.append(&mut before);
                ops.push(Op::Switch { on, cases, default });
                match ops.len() {
                    1 => ops.remove(0),
                    _ => Op::Seq(ops),
                }
            }
            _ => self.seq(&mut scope, ty),
        };
        // What its callers ask of it, worked out where it ends.
        scope.ahead = false;
        scope.release();
        let gives = self.gives.get(&index).cloned().unwrap_or_default();
        let gives: Vec<Num> = gives
            .iter()
            .map(|give| {
                scope.among = self.among_of(index, give);
                self.handed(&mut scope, index, give, give)
            })
            .collect();
        if !scope.before.is_empty() {
            let mut whole = vec![body];
            scope.flush(&mut whole);
            body = Op::Seq(whole);
        }
        // It is worked out whether a caller comes to use it or not, so
        // nothing there can stand for the error of a division by zero.
        if gives.iter().any(divides) {
            self.refuse(&scope, HANDED);
        }
        guard(&mut body);
        if gives.len() > MAX_SLOTS {
            let construct = format!("type/more than {MAX_SLOTS} values given back");
            self.refuse(&scope, construct);
        }
        if scope.slots > MAX_SLOTS {
            self.refuse(&scope, format!("type/more than {MAX_SLOTS} values kept"));
        }
        let decided = matches!(self.endian(index), Some((_, Endian::Switch(_))));
        let name = match order.filter(|_| decided) {
            Some(Order::Little) => format!("{path}@le"),
            Some(Order::Big) => format!("{path}@be"),
            None => path,
        };
        Rule {
            name,
            params,
            slots: scope.slots,
            body,
            gives,
        }
    }

    fn seq(&mut self, scope: &mut Scope, ty: &'a Type) -> Op {
        let path = self.nodes[scope.ty].path.clone();
        let mut ops = Vec::new();
        // The byte that the last bit field left unfinished: how many of its
        // bits are taken, and in which order.
        let mut unfinished: Option<(usize, Order)> = None;
        for (index, attr) in ty.seq.iter().enumerate() {
            let name = match &attr.id {
                Some(id) => id.clone(),
                None => format!("_unnamed{index}"),
            };
            scope.at = format!("{path}/{name}");
            scope.read = index;
            scope.bits = None;
            if let What::Bits { width, order } = attr.what {
                let order = order.unwrap_or_else(|| self.bit_order(scope.ty));
                let (taken, before) = unfinished.unwrap_or((0, order));
                let next = ty.seq.get(index + 1).map(|next| &next.what);
                scope.bits = Some(Bits {
                    taken,
                    order,
                    turned: before != order,
                    followed: matches!(next, Some(What::Bits { .. })),
                });
                let left = (taken + usize::from(width)) % 8;
                unfinished = (left != 0).then_some((left, order));
            } else {
                unfinished = None;
            }
            scope.release();
            ops.extend(self.attr(scope, attr));
        }
        scope.bits = None;
        scope.read = ty.seq.len();
        for (index, instance) in ty.instances.iter().enumerate() {
            let InstanceBody::Read { .. } = instance.body else {
                continue;
            };
            if self.wanted.contains(&(scope.ty, index)) {
                self.reach(scope, index);
            } else if !scope.done.contains(&index) {
                self.aside.insert((scope.ty, index));
            }
        }
        ops.append(&mut scope.early);
        scope.at = path;
        Op::Seq(ops)
    }

    /// Writes what reads an instance, once, before the field being written.
    fn reach(&mut self, scope: &mut Scope, index: usize) {
        let ty = self.nodes[scope.ty].ty;
        let instance = &ty.instances[index];
        let InstanceBody::Read { pos, io, attr } = &instance.body else {
            unreachable!("only what is read is reached");
        };
        if scope.done.contains(&index) {
            return;
        }
        if scope.expanding.contains(&instance.id) {
            self.refuse(scope, "instance/defined by itself");
            return;
        }
        if self.wanted.insert((scope.ty, index)) {
            self.changed = true;
        }
        let path = &self.nodes[scope.ty].path;
        let bits = match attr.what {
            What::Bits { order, .. } => Some(Bits {
                taken: 0,
                order: order.unwrap_or_else(|| self.bit_order(scope.ty)),
                turned: false,
                followed: false,
            }),
            _ => None,
        };
        // The instance is written from the same rule, and as if nothing
        // else was being written.
        let inner = Scope {
            key: scope.key,
            ty: scope.ty,
            order: scope.order,
            slots: scope.slots,
            held: std::mem::take(&mut scope.held),
            members: std::mem::take(&mut scope.members),
            kinds: std::mem::take(&mut scope.kinds),
            which: std::mem::take(&mut scope.which),
            among: BTreeSet::new(),
            read: scope.read,
            reading: Some(ty.seq.len() + index),
            done: std::mem::take(&mut scope.done),
            early: std::mem::take(&mut scope.early),
            away: None,
            ahead: true,
            stream: None,
            own: false,
            bits,
            it: It::Nothing,
            index: None,
            at: format!("{path}/{}", instance.id),
            depth: scope.depth,
            expanding: std::mem::take(&mut scope.expanding),
            before: Vec::new(),
            busy: Vec::new(),
            lasting: Vec::new(),
            spare: std::mem::take(&mut scope.spare),
            places: std::mem::take(&mut scope.places),
            counts: std::mem::take(&mut scope.counts),
            added: false,
            again: None,
            home: None,
            doubt: None,
            handed: Vec::new(),
        };
        let outer = std::mem::replace(scope, inner);
        scope.expanding.push(instance.id.clone());
        scope.away = self.away(scope, pos.as_ref(), io.as_ref());
        if scope.away.is_some() {
            let ops = self.attr(scope, attr);
            scope.early.extend(ops);
        }
        scope.expanding.pop();
        scope.done.insert(index);
        scope.release();
        let inner = std::mem::replace(scope, outer);
        scope.slots = inner.slots;
        scope.held = inner.held;
        scope.members = inner.members;
        scope.kinds = inner.kinds;
        scope.which = inner.which;
        scope.done = inner.done;
        scope.early = inner.early;
        scope.expanding = inner.expanding;
        scope.spare = inner.spare;
        scope.places = inner.places;
        scope.counts = inner.counts;
    }

    /// Where an instance is read: its position in the stream of its type,
    /// or in the one that `io` names, up to the end of that stream.
    fn away(&mut self, scope: &mut Scope, pos: Option<&Expr>, io: Option<&Expr>) -> Option<Away> {
        let Some(pos) = pos else {
            self.refuse(scope, "instance/with no position");
            return None;
        };
        let pos = self.num(scope, pos);
        let good = match pos {
            Num::Const(0..) => None,
            _ => Some(check(pos.clone().at_least(0))),
        };
        let plain = io.and_then(|io| self.uncast(scope.ty, io));
        let Some(io) = self.other_stream(scope.ty, plain.as_ref().or(io)) else {
            return Some(Away {
                pos: self.start(scope) + pos,
                end: Num::Pos + Num::Left,
                good,
                stream: None,
            });
        };
        // A stream is named as one, or by a computed instance.
        let stands = |name: &str| {
            let mut instances = self.nodes[scope.ty].ty.instances.iter();
            instances.any(|one| one.id == name && matches!(one.body, InstanceBody::Value { .. }))
        };
        let named = match chain(io).as_deref() {
            Some([.., "_io"]) => true,
            Some([name]) => stands(name),
            _ => false,
        };
        if !named {
            self.refuse(scope, "instance/io that is not the stream of a structure");
            return None;
        }
        let of = |member: &str| Expr::Member(Box::new(io.clone()), member.into());
        let start = self.num(scope, &of(START));
        let size = self.num(scope, &of("size"));
        Some(Away {
            pos: start.clone() + pos,
            end: start.clone() + size,
            good,
            stream: Some(start),
        })
    }

    /// The stream an instance names, when it is not that of its type.
    fn other_stream<'e>(&self, ty: usize, io: Option<&'e Expr>) -> Option<&'e Expr> {
        // The stream of the first type is its own.
        let root = self.nodes[ty].parent.is_none();
        io.filter(|io| match chain(io).as_deref() {
            Some(["_io"]) => false,
            Some(["_root", "_io"]) => !root,
            _ => true,
        })
    }

    // Fields.

    /// The field of the plan that the attribute being written is when it
    /// is read this way.
    fn field(&mut self, scope: &Scope, attr: &Attr, reading: Reading) -> u32 {
        let integer = matches!(reading, Reading::Number(_) | Reading::Bits { .. });
        let names = match &attr.enum_name {
            Some(path) if integer => self.find_enum(scope.ty, path),
            _ => None,
        };
        let names = names.map(|names| {
            let next = self.enums.len();
            let known = self.enum_ids.entry(std::ptr::from_ref(names) as usize);
            let index = *known.or_insert(next);
            if index == next {
                let named = |(value, name): &(i128, String)| Some((word(*value)?, name.clone()));
                self.enums
                    .push(names.values.iter().filter_map(named).collect());
            }
            index
        });
        let name = scope.at.rsplit('/').next().unwrap_or_default().to_string();
        let after = self.nodes[scope.ty].ty.seq.len();
        let shape = Field {
            name,
            reading,
            names,
            instance: scope.reading.map(|place| place - after),
        };
        let ids = self.field_ids.entry((scope.ty, scope.place())).or_default();
        if let Some(&id) = ids.iter().find(|&&id| self.shapes[id as usize] == shape) {
            return id;
        }
        let id = self.fields.len() as u32;
        ids.push(id);
        self.fields.push(scope.at.clone());
        self.shapes.push(shape);
        id
    }

    /// The encoding of the strings of a type that do not give theirs: its
    /// own, or that of the nearest type around it that gives one.
    fn encoding(&self, ty: usize) -> Option<String> {
        let mut at = Some(ty);
        while let Some(index) = at {
            let node = &self.nodes[index];
            if node.ty.encoding.is_some() {
                return node.ty.encoding.clone();
            }
            at = node.parent;
        }
        None
    }

    fn attr(&mut self, scope: &mut Scope, attr: &'a Attr) -> Vec<Op> {
        let away = scope.away.take();
        // A repeated field is one field around those of its elements.
        let id = match attr.repeat {
            Some(_) => self.field(scope, attr, Reading::Array),
            None => 0,
        };
        if attr.parent.is_some() {
            self.refuse(scope, "attr/parent");
        }
        if let Some(relation) = &attr.relation {
            let sum = relation.is_checksum();
            self.refuse(
                scope,
                ["enrich/relation", "enrich/checksum"][usize::from(sum)],
            );
        }
        if !attr.layers.is_empty() {
            self.refuse(scope, "enrich/layer");
        }
        if let Some(process) = &attr.process {
            let name = match process {
                Process::Xor(_) => "xor",
                Process::Rol(_) => "rol",
                Process::Ror(_) => "ror",
                Process::Zlib => "zlib",
                Process::Custom { .. } => "custom",
            };
            self.refuse(scope, format!("process/{name}"));
        }
        if let Some(path) = &attr.enum_name
            && self.find_enum(scope.ty, path).is_none()
        {
            self.refuse(scope, "enum/not found");
        }
        // What the place of an instance needs.
        let (mut placed, mut first, mut ops) = (Vec::new(), Vec::new(), Vec::new());
        scope.flush(&mut placed);
        // What is said once, before the first element.
        let cond = attr.cond.as_ref().map(|cond| self.num(scope, cond));
        scope.flush(&mut first);
        scope.stream = away.as_ref().and_then(|away| away.stream.clone());
        scope.ahead = away.is_none();
        let count = match &attr.repeat {
            Some(Repeat::Times(count)) => self.num(scope, count),
            _ => num(0),
        };
        scope.flush(&mut ops);
        let counted = attr.repeat.is_some() && self.counted.contains(&(scope.ty, scope.place()));
        let counter = match counted {
            true => self.counter(scope, attr, &count),
            false => None,
        };
        if attr.repeat.is_some() && self.placed.contains(&(scope.ty, scope.place())) {
            let known = scope.places.get(&scope.place()).copied();
            let start = known.unwrap_or_else(|| scope.take());
            scope.places.insert(scope.place(), start);
            ops.push(set(start, Num::Pos));
        }

        // An instance that has the name of a field cannot be named.
        let name = match scope.reading {
            Some(place) => {
                let ty = self.nodes[scope.ty].ty;
                let id = &ty.instances[place - ty.seq.len()].id;
                Some(id).filter(|id| self.instance_at(scope.ty, id) == Some(place))
            }
            None => attr.id.as_ref(),
        };
        let named = |id: &String| self.kept.contains(&(scope.ty, id.clone()));
        let kept = name.is_some_and(named);
        let until = matches!(attr.repeat, Some(Repeat::Until(_)));
        let wanted = kept || until || attr.valid.is_some();
        let sort = sort(&attr.what);
        let value = (wanted && sort.is_none()).then(|| scope.hold(name));

        // One element, with what is checked of it.
        scope.index = attr.repeat.as_ref().map(|_| counter);
        let mut one = match text(sort) {
            Some(_) => self.recognised(scope, attr),
            None => Vec::new(),
        };
        one.extend(self.element(scope, attr, &attr.what, value));
        scope.ahead = false;
        scope.added = true;
        match (&attr.valid, value, sort) {
            (Some(valid), Some(value), _) => {
                scope.own = true;
                one.extend(self.valid(scope, attr, valid, value));
                scope.own = false;
            }
            (Some(valid), _, Some(sort)) if text(Some(sort)).is_some() => {
                if valid.min.is_some() || valid.max.is_some() {
                    self.refuse(scope, format!("valid/min or max on {sort}"));
                }
                if valid.in_enum {
                    self.refuse(scope, format!("valid/in-enum on {sort}"));
                }
                if let Some(holds) = &valid.expr {
                    (scope.own, scope.it) = (true, It::Other(sort));
                    let holds = self.num(scope, holds);
                    scope.flush(&mut one);
                    one.push(check(holds));
                    (scope.own, scope.it) = (false, It::Nothing);
                }
            }
            (Some(_), _, Some(sort)) => self.refuse(scope, format!("valid/on {sort}")),
            _ => {}
        }
        let ended = match &attr.repeat {
            Some(Repeat::Until(ended)) => {
                scope.it = match (sort, value) {
                    (Some(sort), _) => It::Other(sort),
                    (None, Some(value)) => It::Value(slot(value)),
                    (None, None) => It::Nothing,
                };
                let ended = self.num(scope, ended);
                scope.flush(&mut one);
                scope.it = It::Nothing;
                ended
            }
            _ => num(0),
        };
        scope.added = false;
        let counter = scope.index.take().flatten();
        let next = counter.map(|counter| set(counter, slot(counter) + 1));

        ops.extend(counter.map(|counter| set(counter, 0)));
        match &attr.repeat {
            None => ops.extend(one),
            Some(Repeat::Times(_)) => {
                one.extend(next);
                ops.push(field(id, times(count, Op::Seq(one))));
            }
            Some(Repeat::ToEnd) => {
                one.extend(next);
                // The round that fails at the end must not touch what is
                // known of the last element, nor count.
                if counted {
                    one.insert(0, check(Num::Left.is_not(0)));
                }
                ops.push(field(id, Op::Seq(vec![many(Op::Seq(one)), end()])));
            }
            // A flag says that the last element was read. A round that
            // starts with the flag up fails, and that ends the rounds.
            Some(Repeat::Until(_)) => {
                let flag = scope.take();
                let mut round = vec![check(slot(flag).is(0))];
                round.extend(one);
                round.push(set(flag, ended));
                round.extend(next);
                ops.push(set(flag, 0));
                ops.push(field(id, many(Op::Seq(round))));
                ops.push(check(slot(flag).is_not(0)));
            }
            Some(Repeat::Many { .. }) => ops = vec![self.no(scope, "enrich/text")],
        }
        (scope.stream, scope.ahead) = (None, true);
        if let Some(Away { pos, end, good, .. }) = away {
            let found = at(pos, end, Op::Seq(ops));
            ops = placed.into_iter().chain(good).chain([found]).collect();
        }
        if let Some(cond) = cond {
            first.push(switch_or(cond, [case(0, nothing())], Op::Seq(ops)));
            ops = first;
        }
        // What the field needs is read before it, whether it is read or not.
        let mut before = std::mem::take(&mut scope.early);
        before.append(&mut ops);
        before
    }

    /// Says how the elements of the array being written are counted: by a
    /// number that is already there, or in the slot it gives.
    fn counter(&mut self, scope: &mut Scope, attr: &Attr, count: &Num) -> Option<usize> {
        let stays = match count {
            Num::Const(_) => true,
            Num::Slot(kept) => !scope.busy.contains(kept),
            _ => false,
        };
        let times = matches!(attr.repeat, Some(Repeat::Times(_)));
        if times && stays && attr.cond.is_none() {
            scope.counts.insert(scope.place(), count.clone());
            return None;
        }
        let kept = match scope.counts.get(&scope.place()) {
            Some(Num::Slot(kept)) => *kept,
            _ => scope.take(),
        };
        scope.counts.insert(scope.place(), slot(kept));
        Some(kept)
    }

    /// One element of an attribute, as a field, with what must follow it.
    fn element(
        &mut self,
        scope: &mut Scope,
        attr: &'a Attr,
        what: &'a What,
        value: Option<usize>,
    ) -> Vec<Op> {
        match what {
            What::Magic(fixed) => {
                let id = self.field(scope, attr, Reading::Bytes(Cut::default()));
                vec![field(id, lit(fixed))]
            }
            What::Number(number) => {
                let prim = match (*number, scope.order) {
                    (Number::Exact(prim), _) => prim,
                    (number, Some(order)) => number.prim(order),
                    (_, None) => return vec![self.no(scope, "type/number with no byte order")],
                };
                let id = self.field(scope, attr, Reading::Number(prim));
                self.fitted(scope, attr, id, Vec::new(), Op::Prim { prim, into: value })
            }
            What::Bytes => self.raw(scope, attr, None),
            What::Str {
                zero_ended,
                encoding,
            } => {
                let encoding = encoding.clone().or_else(|| self.encoding(scope.ty));
                self.raw(scope, attr, Some((encoding, *zero_ended)))
            }
            What::Bits { width, .. } => self.bits(scope, attr, usize::from(*width), value),
            What::User { path, args } => {
                let id = self.field(scope, attr, Reading::Structure);
                self.user(scope, attr, id, path, args)
            }
            What::Switch(choice) => {
                let (on, keys) = self.chosen(scope, choice);
                let mut ops = Vec::new();
                scope.flush(&mut ops);
                let (mut cases, mut default) = (Vec::new(), None);
                // Which type was read is said once it is: until then it is
                // said of the element before.
                let place = scope.place();
                let kind = match &scope.again {
                    Some(again) if scope.home.is_some() => again.kind,
                    _ => {
                        let told = self.told_apart.contains(&(scope.ty, place));
                        told.then(|| scope.kind(place))
                    }
                };
                for ((_, what), key) in choice.cases.iter().zip(keys) {
                    let mut body = self.element(scope, attr, what, value);
                    let code = self.type_of(scope.ty, what);
                    let code = code.and_then(|ty| self.code(scope.ty, place, ty));
                    body.extend(kind.map(|kind| set(kind, code.unwrap_or(0))));
                    let body = Op::Seq(body);
                    match key {
                        None => default = Some(body),
                        Some(Some(key)) => cases.push(case(key, body)),
                        Some(None) => self.refuse(scope, "switch/case that is not a constant"),
                    }
                }
                // No case for the number and no default: bytes that were
                // given an extent stay bytes, and nothing is read otherwise.
                let default = default.unwrap_or_else(|| {
                    let mut body = match &attr.extent {
                        Some(_) => self.raw(scope, attr, None),
                        None => Vec::new(),
                    };
                    body.extend(kind.map(|kind| set(kind, 0)));
                    Op::Seq(body)
                });
                ops.push(switch_or(on, cases, default));
                ops
            }
            What::Opaque => vec![self.no(scope, "enrich/opaque")],
            What::Text(_) => vec![self.no(scope, "enrich/text")],
            What::Composite { .. } => vec![self.no(scope, "enrich/composite")],
        }
    }

    /// A bit field. Its span is the bytes that hold its bits, and the
    /// field after it may start in the last of them: those bytes are then
    /// read again. Its number is worked out from the bytes ahead, before
    /// they are passed.
    fn bits(
        &mut self,
        scope: &mut Scope,
        attr: &Attr,
        width: usize,
        value: Option<usize>,
    ) -> Vec<Op> {
        let Some(bits) = scope.bits else {
            return vec![self.no(scope, "bits/in a choice of types")];
        };
        let reading = Reading::Bits {
            taken: bits.taken as u8,
            width: width as u8,
            order: bits.order,
        };
        let id = self.field(scope, attr, reading);
        let reach = bits.taken + width;
        let refused = [
            (attr.repeat.is_some(), "bits/repeated"),
            (attr.cond.is_some(), "bits/under a condition"),
            (attr.extent.is_some(), "bits/with a size"),
            (bits.turned, "bits/two orders in one byte"),
            (reach > 64, "bits/over more than eight bytes"),
        ];
        for (found, construct) in refused {
            if found {
                self.refuse(scope, construct);
            }
        }
        let (whole, left) = (reach / 8, reach % 8);
        let span = field(id, skip(reach.div_ceil(8) as i64));
        let mut ops = Vec::new();
        if let Some(value) = value {
            ops.push(set(value, bit_field(bits.order, bits.taken, width)));
        }
        if left != 0 && bits.followed {
            ops.push(also(span));
            ops.extend((whole > 0).then(|| skip(whole as i64)));
        } else {
            ops.push(span);
        }
        ops
    }

    /// What is read, as a field, within the extent its attribute gives.
    fn fitted(
        &mut self,
        scope: &mut Scope,
        attr: &Attr,
        id: u32,
        mut before: Vec<Op>,
        read: Op,
    ) -> Vec<Op> {
        let inside = match &attr.extent {
            None => read,
            // A structure need not fill the bytes it is given.
            Some(Extent::Sized {
                size,
                terminator: None,
                pad_right: None,
            }) => {
                let len = self.size(scope, size);
                scope.flush(&mut before);
                sub(len, Op::Seq(vec![read, skip(Num::Left)]))
            }
            Some(Extent::Sized { .. }) => {
                self.no(scope, "attr/terminator or padding around a structure")
            }
            Some(Extent::Terminated(_)) => self.no(scope, "attr/structure up to a terminator"),
        };
        before.push(field(id, inside));
        before
    }

    fn size(&mut self, scope: &mut Scope, size: &Size) -> Num {
        match size {
            Size::Bytes(len) => self.num(scope, len),
            Size::ToEnd => Num::Left,
        }
    }

    /// Bytes or a string: a count of bytes, or a run up to a terminator.
    /// The field is the value: a terminator that is not part of it comes
    /// after the field.
    /// Bytes, or text when an encoding and whether a zero ends it are
    /// given.
    fn raw(
        &mut self,
        scope: &mut Scope,
        attr: &Attr,
        text: Option<(Option<String>, bool)>,
    ) -> Vec<Op> {
        let zero_ended = matches!(text, Some((_, true)));
        let reading = |cut: Cut| match text.clone() {
            Some((encoding, _)) => Reading::Text { encoding, cut },
            None => Reading::Bytes(cut),
        };
        let ender = match &attr.extent {
            // A terminator or a padding inside counted bytes changes the
            // value, not what is read.
            Some(extent @ Extent::Sized { size, .. }) => {
                let id = self.field(scope, attr, reading(cut(extent, zero_ended)));
                let len = self.size(scope, size);
                let mut ops = Vec::new();
                scope.flush(&mut ops);
                ops.push(field(id, skip(len)));
                return ops;
            }
            Some(Extent::Terminated(ender)) => *ender,
            None if zero_ended => Terminator::new(0),
            None => return vec![self.no(scope, "attr/bytes with no size")],
        };
        // The field stops where its value does.
        let id = self.field(scope, attr, reading(Cut::default()));
        let set = ByteSet::of(&[ender.byte]);
        let mut found = match ender.consume {
            true => byte(set),
            false => ahead(byte(set)),
        };
        if !ender.eos_error {
            found = choice([found, end()]);
        }
        let run = bytes(set.inverted());
        match (ender.include, ender.consume) {
            (false, _) => vec![field(id, run), found],
            (true, true) => vec![field(id, Op::Seq(vec![run, found]))],
            (true, false) => vec![self.no(scope, "attr/terminator kept and not consumed")],
        }
    }

    /// A type of the description: a call to its rule, with its arguments
    /// and then the values it needs from outside.
    fn user(
        &mut self,
        scope: &mut Scope,
        attr: &Attr,
        id: u32,
        path: &[String],
        args: &[Expr],
    ) -> Vec<Op> {
        let Some(callee) = self.find_type(scope.ty, path) else {
            return vec![self.no(scope, "type/not found")];
        };
        if args.len() != self.nodes[callee].ty.params.len() {
            let construct = "type/arguments that do not match its parameters";
            return vec![self.no(scope, construct)];
        }
        let key = self.key(callee, scope.order);
        let rule = self.rule(key);
        // The call runs in the view of the field when the field has one.
        let narrowed = attr.extent.is_some();
        // Whoever reads next from the same stream would start from the
        // middle of a byte.
        if !narrowed && ends_inside_a_byte(&self.nodes[callee].ty.seq) {
            self.refuse(scope, "bits/that end inside a byte of a shared stream");
        }
        let abroad = self.nodes[callee].file != self.nodes[scope.ty].file;
        if let Some((_, home)) = &scope.home {
            let reader = self.index[&scope.key];
            self.again.insert((reader, rule, home.at.clone()));
        }
        // Another type of a choice may be handed the same values: each
        // works them out.
        let handed = std::mem::take(&mut scope.handed);
        let (mut before, mut given) = (Vec::new(), Vec::new());
        for arg in args {
            let value = self.num(scope, arg);
            scope.flush(&mut before);
            given.push(scope.hoisted(value, narrowed, &mut before));
        }
        for need in self.needs.get(&key).cloned().unwrap_or_default() {
            scope.among = self.among_of(callee, &need);
            let value = match anchor(&need) {
                // Where the stream of the callee starts: here, or where
                // this one does.
                "_io" if narrowed => Num::Pos,
                "_io" => match &scope.stream {
                    Some(start) => start.clone(),
                    None => self.start(scope),
                },
                "_parent" => self.handed(scope, callee, &need, &strip(&need)),
                _ if abroad => self.bad(scope, "expr/_root of another description"),
                _ => self.handed(scope, callee, &need, &need),
            };
            scope.flush(&mut before);
            scope.among.clear();
            if divides(&value) {
                self.refuse(scope, HANDED);
            }
            given.push(scope.hoisted(value, narrowed, &mut before));
        }
        scope.handed = handed;
        // What the rule gives back, and what this field is asked for of it.
        let asked = self.asked.get(&(scope.ty, scope.place()));
        let wanted = |give: &Asked| asked.is_some_and(|asked| asked.contains(give));
        let gives = self.gives.get(&callee).map_or(&[][..], Vec::as_slice);
        let into: Vec<Option<usize>> = gives
            .iter()
            .map(|give| (callee, give.clone()))
            .map(|give| match &scope.again {
                Some(again) if scope.home.is_some() => again.member(&give),
                _ => wanted(&give).then(|| scope.member(scope.place(), &give)),
            })
            .collect();
        self.fitted(scope, attr, id, before, call_into(rule, given, into))
    }

    /// What a number must be, as checks after it.
    fn valid(&mut self, scope: &mut Scope, attr: &Attr, valid: &Valid, value: usize) -> Vec<Op> {
        let mut ops = Vec::new();
        if let Some(eq) = &valid.eq {
            let eq = self.num(scope, eq);
            scope.flush(&mut ops);
            ops.push(check(slot(value).is(eq)));
        }
        if let Some(min) = &valid.min {
            let min = self.num(scope, min);
            scope.flush(&mut ops);
            ops.push(check(slot(value).at_least(min)));
        }
        if let Some(max) = &valid.max {
            let max = self.num(scope, max);
            scope.flush(&mut ops);
            ops.push(check(slot(value).at_most(max)));
        }
        let mut any: Option<Num> = None;
        for one in &valid.any_of {
            let mark = scope.mark();
            let mut same = slot(value).is(self.num(scope, one));
            // Kaitai stops at the first that is the number.
            if let Some(any) = &any {
                let open = any.clone().is(0);
                scope.only(mark, &open);
                same = under(same, &open);
            }
            any = Some(match any {
                Some(any) => any | same,
                None => same,
            });
        }
        scope.flush(&mut ops);
        ops.extend(any.map(check));
        if let Some(holds) = &valid.expr {
            scope.it = It::Value(slot(value));
            let holds = self.num(scope, holds);
            scope.flush(&mut ops);
            ops.push(check(holds));
            scope.it = It::Nothing;
        }
        if valid.in_enum {
            let path = attr.enum_name.as_deref().unwrap_or_default();
            match self.find_enum(scope.ty, path) {
                Some(found) => {
                    let known = |(value, _): &(i128, String)| word(*value);
                    let cases: Vec<_> = found.values.iter().filter_map(known).collect();
                    let cases: Vec<_> = cases.into_iter().map(|at| case(at, nothing())).collect();
                    ops.push(switch(slot(value), cases));
                }
                None => self.refuse(scope, "valid/in-enum with no enum"),
            }
        }
        ops
    }

    // Arrays.

    /// The type that reads each type, when there is only one: what
    /// `_parent` is there.
    fn parents(&self) -> Vec<Option<usize>> {
        let mut readers = vec![BTreeSet::new(); self.nodes.len()];
        for (reader, node) in self.nodes.iter().enumerate() {
            let instances = node.ty.instances.iter();
            let read = instances.filter_map(|instance| match &instance.body {
                InstanceBody::Read { attr, .. } => Some(&**attr),
                InstanceBody::Value { .. } => None,
            });
            for attr in node.ty.seq.iter().chain(read) {
                let mut todo = vec![&attr.what];
                while let Some(what) = todo.pop() {
                    match what {
                        What::User { path, .. } => {
                            if let Some(ty) = self.find_type(reader, path) {
                                readers[ty].insert(reader);
                            }
                        }
                        What::Switch(choice) => {
                            todo.extend(choice.cases.iter().map(|(_, what)| what));
                        }
                        _ => {}
                    }
                }
            }
        }
        let only = |readers: &BTreeSet<usize>| readers.first().copied();
        let one = readers
            .iter()
            .map(|all| only(all).filter(|_| all.len() == 1));
        one.collect()
    }

    /// The first type of the description a type is in.
    fn top(&self, mut ty: usize) -> usize {
        while let Some(parent) = self.nodes[ty].parent {
            ty = parent;
        }
        ty
    }

    /// The structure or the array that an expression names.
    fn find(&self, scope: &Scope, expr: &Expr) -> Option<Found> {
        self.find_through(scope, expr, ALIASES)
    }

    fn find_through(&self, scope: &Scope, expr: &Expr, left: usize) -> Option<Found> {
        let one = |ty, of| Some(Found::Structure(ty, of));
        match expr {
            Expr::Name(name) => match name.as_str() {
                "_root" => {
                    let top = self.top(scope.ty);
                    one(top, (top != scope.ty).then(|| expr.clone()))
                }
                "_parent" => one(self.above[scope.ty]?, Some(expr.clone())),
                "_" => {
                    let read = matches!(scope.it, It::Other("a structure"));
                    let field = read.then_some(scope.place())?;
                    self.held(scope.ty, field, expr.clone())
                }
                _ => self.find_in(scope, scope.ty, None, name, left),
            },
            Expr::Index(base, index) => match self.find_through(scope, base, left)? {
                Found::Array(array) => {
                    let base = Box::new(self.array_as(&array));
                    let of = Expr::Index(base, index.clone());
                    self.held(array.owner, array.field, of)
                }
                Found::Structure(..) | Found::Choice(..) => None,
            },
            Expr::Cast(base, written) => match self.cast(scope.ty, written) {
                Cast::Type(ty) => self.find_seen(scope, base, ty, left),
                _ => None,
            },
            Expr::Member(base, name) if seen(name).is_some() => {
                self.find_seen(scope, base, seen(name)?, left)
            }
            Expr::Member(base, name) => match self.find_through(scope, base, left)? {
                Found::Array(array) => {
                    let of = named_in(Some(self.array_as(&array)), name);
                    let ends = matches!(name.as_str(), "first" | "last");
                    let found = self.held(array.owner, array.field, of);
                    found.filter(|_| ends)
                }
                Found::Choice(..) => None,
                Found::Structure(ty, of) => match name.as_str() {
                    "_root" if self.top(ty) == self.top(scope.ty) => {
                        self.find_through(scope, &Expr::Name(name.clone()), left)
                    }
                    "_root" => one(self.top(ty), Some(named_in(of, name))),
                    "_parent" => one(self.above[ty]?, Some(named_in(of, name))),
                    _ => self.find_in(scope, ty, of, name, left),
                },
            },
            _ => None,
        }
    }

    /// The structure that an expression names, seen as a type.
    fn find_seen(&self, scope: &Scope, base: &Expr, cast: usize, left: usize) -> Option<Found> {
        let as_seen = |of| Found::Structure(cast, Some(named_in(Some(of), &seen_as(cast))));
        match self.find_through(scope, base, left) {
            Some(Found::Structure(ty, of)) => (ty == cast).then_some(Found::Structure(ty, of)),
            Some(Found::Choice(owner, field, of)) => {
                self.code(owner, field, cast).map(|_| as_seen(of))
            }
            Some(Found::Array(_)) => None,
            // Several types read this one: each knows whether it is that.
            None => {
                let above = |names: Vec<&str>| {
                    names
                        .iter()
                        .all(|name| matches!(*name, "_parent" | "_root"))
                };
                let above = chain(base).is_some_and(above);
                above.then(|| as_seen(base.clone()))
            }
        }
    }

    /// The structure that a field, or an element of it, holds: `of` is how
    /// it is named.
    fn held(&self, owner: usize, field: usize, of: Expr) -> Option<Found> {
        let what = &self.attr_at(owner, field).what;
        match (sort(what), what) {
            (_, What::User { .. }) => Some(Found::Structure(self.read_by(owner, field)?, Some(of))),
            (Some("a structure"), _) => Some(Found::Choice(owner, field, of)),
            _ => None,
        }
    }

    /// The structure or the array of this name in a type. `of` is how the
    /// structure of that type is named.
    fn find_in(
        &self,
        scope: &Scope,
        owner: usize,
        of: Option<Expr>,
        name: &str,
        left: usize,
    ) -> Option<Found> {
        let ty = self.nodes[owner].ty;
        if ty.params.iter().any(|param| param.id == name) {
            return None;
        }
        let is = |attr: &Attr| attr.id.as_deref() == Some(name);
        let field = ty.seq.iter().position(is);
        if let Some(field) = field.or_else(|| self.instance_at(owner, name)) {
            if self.attr_at(owner, field).repeat.is_some() {
                return Some(Found::Array(Array { owner, field, of }));
            }
            return self.held(owner, field, named_in(of, name));
        }
        // A computed instance is what its value names.
        let instance = ty.instances.iter().find(|instance| instance.id == name)?;
        let InstanceBody::Value { value, .. } = &instance.body else {
            return None;
        };
        let left = left.checked_sub(1)?;
        match &of {
            None => self.find_through(scope, value, left),
            Some(of) => self.find_through(scope, &self.rebased(owner, of, value)?, left),
        }
    }

    /// The name of the field, or of the instance, at a place of a type.
    fn name_at(&self, ty: usize, place: usize) -> &'a str {
        let ty = self.nodes[ty].ty;
        match ty.seq.get(place) {
            Some(attr) => attr.id.as_deref().unwrap_or_default(),
            None => &ty.instances[place - ty.seq.len()].id,
        }
    }

    /// The type of the structures that a field reads, when it is one type.
    fn read_by(&self, ty: usize, field: usize) -> Option<usize> {
        self.type_of(ty, &self.attr_at(ty, field).what)
    }

    /// The type of the structure that is read, named from this type.
    fn type_of(&self, ty: usize, what: &What) -> Option<usize> {
        match what {
            What::User { path, .. } => self.find_type(ty, path),
            _ => None,
        }
    }

    // Casts.

    /// What a cast is to, by the name it gives from a type. The names of
    /// the language are what they say, whatever types there are.
    fn cast(&self, from: usize, written: &str) -> Cast {
        if written.ends_with("[]") {
            return Cast::Other("an array".into());
        }
        let number = |order: &str| Prim::from_name(&format!("{written}{order}"));
        if let Some(prim) = number("").or_else(|| number("le")) {
            let bits = 8 * prim.size() as u32;
            return match prim.kind() {
                Kind::Float => Cast::Other("a float".into()),
                kind => Cast::Integer {
                    bits,
                    signed: kind == Kind::Signed,
                },
            };
        }
        let digits = written.strip_prefix('b').map(|rest| {
            let order = rest.strip_suffix("le").or(rest.strip_suffix("be"));
            order.unwrap_or(rest)
        });
        if digits.is_some_and(|digits| digits.parse::<u64>().is_ok()) {
            return Cast::Other("bits".into());
        }
        match written {
            "str" => return Cast::Other("a string".into()),
            "bool" | "bytes" | "struct" | "io" | "any" => return Cast::Other(written.into()),
            _ => {}
        }
        let path: Vec<String> = written.split("::").map(str::to_string).collect();
        match self.find_type(from, &path) {
            Some(ty) => Cast::Type(ty),
            None => Cast::NotFound,
        }
    }

    /// Why a cast is not lowered. Nothing for one that is.
    fn not_cast(&self, from: usize, written: &str) -> Option<String> {
        match self.cast(from, written) {
            Cast::Integer { .. } | Cast::Type(_) => None,
            Cast::NotFound => Some("expr/cast to a type that is not found".into()),
            Cast::Other(name) => Some(format!("expr/cast to {name}")),
        }
    }

    /// An expression whose casts to types are written as members, along
    /// what it is a member or an element of. Nothing when there are none.
    fn uncast(&self, from: usize, expr: &Expr) -> Option<Expr> {
        let (mut steps, mut at) = (Vec::new(), expr);
        let mut found = false;
        while let Expr::Member(base, _) | Expr::Index(base, _) | Expr::Cast(base, _) = at {
            let cast = match at {
                Expr::Cast(_, written) => match self.cast(from, written) {
                    Cast::Type(ty) => Some(ty),
                    _ => None,
                },
                _ => None,
            };
            found |= cast.is_some();
            steps.push((at, cast));
            at = base;
        }
        let step = |base: Expr, (step, cast): (&Expr, Option<usize>)| {
            let base = Box::new(base);
            match (step, cast) {
                (_, Some(ty)) => Expr::Member(base, seen_as(ty)),
                (Expr::Member(_, name), _) => Expr::Member(base, name.clone()),
                (Expr::Index(_, index), _) => Expr::Index(base, index.clone()),
                (Expr::Cast(_, written), _) => Expr::Cast(base, written.clone()),
                _ => unreachable!("a step has a base"),
            }
        };
        found.then(|| steps.into_iter().rev().fold(at.clone(), step))
    }

    /// What says that a field with a choice of types was read as this one:
    /// the place of its first case with that type, from 1 on. Nothing when
    /// no case has it.
    fn code(&self, owner: usize, field: usize, ty: usize) -> Option<i64> {
        let What::Switch(choice) = &self.attr_at(owner, field).what else {
            return None;
        };
        let is = |(_, what): &(_, What)| self.type_of(owner, what) == Some(ty);
        let case = choice.cases.iter().position(is)?;
        Some(case as i64 + 1)
    }

    /// Whether a field may be read as a structure of this type.
    fn reads(&self, owner: usize, field: usize, ty: usize) -> bool {
        self.read_by(owner, field) == Some(ty) || self.code(owner, field, ty).is_some()
    }

    /// What a value asked of the structure of a field is asked of: the type
    /// of the structure, and the value as that type writes it. Nothing for a
    /// type that the field never reads.
    fn asked_of(&self, owner: usize, field: usize, value: &Expr) -> Option<Asked> {
        let Some(cast) = seen(anchor(value)) else {
            return Some((self.read_by(owner, field)?, value.clone()));
        };
        let reads = self.reads(owner, field, cast);
        reads.then(|| (cast, strip(value)))
    }

    /// A number seen as an integer of another type.
    fn number_as(&mut self, scope: &mut Scope, value: Num, bits: u32, signed: bool) -> Num {
        if bits >= 64 {
            return value;
        }
        // What the type holds starts at 0, or below it by half as much.
        let from_zero = match signed {
            true => value.clone() + (1 << (bits - 1)),
            false => value.clone(),
        };
        let fits = (from_zero >> i64::from(bits)).is(0);
        self.casts += 1;
        scope.demand(fits, Vec::new());
        value
    }

    /// An array as the expression names it.
    fn array_as(&self, array: &Array) -> Expr {
        named_in(array.of.clone(), self.name_at(array.owner, array.field))
    }

    /// An expression of a type as another type writes it, which names the
    /// structure of the first `of`. Nothing for what cannot be written.
    fn rebased(&self, owner: usize, of: &Expr, expr: &Expr) -> Option<Expr> {
        let again = |expr: &Expr| self.rebased(owner, of, expr);
        let boxed = |expr: &Expr| again(expr).map(Box::new);
        let bytes = |bits: Option<u64>| {
            let whole = bits.filter(|bits| bits % 8 == 0)?;
            Some(Expr::Int(i128::from(whole / 8)))
        };
        Some(match expr {
            Expr::Int(_) | Expr::Bool(_) | Expr::Float(_) | Expr::Str(_) => expr.clone(),
            // Enums, types and sizes are those the first type knows.
            Expr::EnumLit { .. } => Expr::Int(i128::from(self.constant(owner, expr)?)),
            Expr::SizeOf { ty, bits: false } => bytes(self.bits_of_name(owner, ty))?,
            Expr::SizeOf { ty, bits: true } => Expr::Int(i128::from(self.bits_of_name(owner, ty)?)),
            Expr::Member(base, name) if name == "_sizeof" => bytes(self.bits_of(owner, base))?,
            Expr::Name(name) => match name.as_str() {
                "_index" => expr.clone(),
                "_sizeof" => bytes(self.bits_of_type(owner, &mut Vec::new()))?,
                // The round of what is read again is not that of `of`.
                _ if mentions(of, "_index") => return None,
                _ => named_in(Some(of.clone()), name),
            },
            // What is left of the stream is the same wherever it is said:
            // an element is read again up to the end of its own stream.
            Expr::Member(..) if of_stream(expr, "eof") => expr.clone(),
            Expr::Binary(BinOp::Sub, a, b) if of_stream(a, "size") && of_stream(b, "pos") => {
                expr.clone()
            }
            Expr::Member(base, name) => Expr::Member(boxed(base)?, name.clone()),
            Expr::Index(base, index) => Expr::Index(boxed(base)?, boxed(index)?),
            Expr::Unary(op, inner) => Expr::Unary(*op, boxed(inner)?),
            Expr::Binary(op, a, b) => Expr::Binary(*op, boxed(a)?, boxed(b)?),
            Expr::Ternary(cond, a, b) => Expr::Ternary(boxed(cond)?, boxed(a)?, boxed(b)?),
            Expr::Array(items) => Expr::Array(items.iter().map(again).collect::<Option<_>>()?),
            Expr::Cast(base, written) => match self.cast(owner, written) {
                Cast::Type(ty) => Expr::Member(boxed(base)?, seen_as(ty)),
                Cast::NotFound => return None,
                _ => Expr::Cast(boxed(base)?, written.clone()),
            },
            Expr::Call(..) => return None,
        })
    }

    /// A number that a field of another place names, worked out here: for
    /// an element that is read again.
    fn at_home(&mut self, scope: &mut Scope, expr: &Expr) -> Num {
        let (of, mut frame) = scope.home.take().expect("an element read again");
        let written = match &of {
            None => Some(expr.clone()),
            Some(of) => self.rebased(scope.ty, of, expr),
        };
        scope.swap(&mut frame);
        // It runs where the element is, not before the field being written.
        let ahead = std::mem::replace(&mut scope.ahead, false);
        let value = match written {
            Some(written) => self.num(scope, &written),
            None => self.bad(scope, UNNAMED),
        };
        scope.ahead = ahead;
        scope.swap(&mut frame);
        scope.home = Some((of, frame));
        value
    }

    /// The array an expression takes an element of, which element, and what
    /// it asks of that element. The last such element of a chain.
    fn pick<'e>(
        &self,
        scope: &Scope,
        mut expr: &'e Expr,
    ) -> Option<(&'e Expr, Pick<'e>, Vec<&'e str>)> {
        let mut rest = Vec::new();
        loop {
            match expr {
                Expr::Index(base, index) => {
                    rest.reverse();
                    return Some((base, Pick::At(index), rest));
                }
                Expr::Member(base, name) => {
                    let pick = match name.as_str() {
                        "first" => Some(Pick::First),
                        "last" => Some(Pick::Last),
                        _ => None,
                    };
                    if let Some(pick) = pick
                        && let Some(Found::Array(_)) = self.find(scope, base)
                    {
                        rest.reverse();
                        return Some((base, pick, rest));
                    }
                    rest.push(name.as_str());
                    expr = base;
                }
                _ => return None,
            }
        }
    }

    /// Why something has no element that the plan can read.
    fn no_element(&self, scope: &Scope, base: &Expr) -> String {
        if let Some(sort) = self.text_of(scope, base) {
            return format!("expr/element of {sort}");
        }
        let mut named = base;
        while let Expr::Member(of, _) | Expr::Index(of, _) = named {
            if let Expr::Member(_, name) = named
                && seen(name).is_some()
                && self.find(scope, named).is_none()
            {
                return self.member_of(scope, of, name);
            }
            named = of;
        }
        let ty = self.nodes[scope.ty].ty;
        match named {
            Expr::Cast(_, written) => {
                let number = || "expr/element of a number".into();
                self.not_cast(scope.ty, written).unwrap_or_else(number)
            }
            Expr::Array(_) => "expr/element of a list written out".into(),
            Expr::Name(name) if ty.params.iter().any(|param| param.id == *name) => {
                "expr/element of a parameter".into()
            }
            _ => "expr/element of an array".into(),
        }
    }

    /// Where the elements of an array are at this point of the writing.
    fn stage(&self, scope: &Scope, array: &Array) -> Option<Stage> {
        if let Some(again) = &scope.again
            && (again.owner, again.field) == (array.owner, array.field)
            && again.of == array.of
        {
            return Some(Stage::Again);
        }
        if array.of.is_some() {
            return Some(Stage::Past);
        }
        if array.field == scope.place() && scope.index.is_some() {
            return Some(match scope.added {
                true => Stage::After,
                false => Stage::Before,
            });
        }
        let after = self.nodes[scope.ty].ty.seq.len();
        let read = match array.field.checked_sub(after) {
            Some(instance) => scope.done.contains(&instance),
            None => array.field < scope.read,
        };
        read.then_some(Stage::Past)
    }

    /// The same, once an instance that is not read yet is read before the
    /// field being written.
    fn arrive(&mut self, scope: &mut Scope, array: &Array) -> Option<Stage> {
        let after = self.nodes[scope.ty].ty.seq.len();
        if let (None, Some(instance)) = (self.stage(scope, array), array.field.checked_sub(after)) {
            self.reach(scope, instance);
        }
        self.stage(scope, array)
    }

    /// Whether an expression names the array whose element is being read
    /// again.
    fn found_again(&self, scope: &Scope, expr: &Expr) -> bool {
        scope.again.is_some()
            && match self.find(scope, expr) {
                Some(Found::Array(array)) => self.stage(scope, &array) == Some(Stage::Again),
                _ => false,
            }
    }

    /// Where an array of this type starts or how many elements it has.
    /// Asking for it is what makes the array keep it, the next time
    /// everything is written.
    fn part(&mut self, scope: &mut Scope, field: usize, name: &str) -> Num {
        let (owner, of) = (scope.ty, None);
        let Some(stage) = self.arrive(scope, &Array { owner, field, of }) else {
            return self.bad(scope, "expr/field that is not read yet");
        };
        let key = (scope.ty, field);
        if name == PLACE {
            self.changed |= self.placed.insert(key);
            return scope.places.get(&field).map_or(num(0), |kept| slot(*kept));
        }
        match stage {
            Stage::Again | Stage::Before => self.name(scope, "_index"),
            Stage::After => self.name(scope, "_index") + 1,
            Stage::Past => {
                self.changed |= self.counted.insert(key);
                scope.counts.get(&field).cloned().unwrap_or(num(0))
            }
        }
    }

    /// A number of one element of an array.
    fn element_of(&mut self, scope: &mut Scope, whole: &Expr) -> Num {
        let Some((base, pick, rest)) = self.pick(scope, whole) else {
            unreachable!("an element of an array");
        };
        let fixed = matches!(pick, Pick::First | Pick::Last)
            || matches!(pick, Pick::At(index) if matches!(index, Expr::Int(_)));
        let array = match self.find(scope, base) {
            Some(Found::Array(array)) => array,
            // The structure above may know what is not known here.
            _ if fixed && handed_whole(base) && matches!(anchor(base), "_parent" | "_root") => {
                return self.outside(scope, whole);
            }
            _ => {
                let construct = self.no_element(scope, base);
                return self.bad(scope, construct);
            }
        };
        let attr = self.attr_at(array.owner, array.field);
        // What the element is asked for, and as what it is seen.
        let cast = rest.first().and_then(|name| seen(name));
        if cast.is_some_and(|cast| !self.reads(array.owner, array.field, cast)) {
            return self.bad(scope, NEVER);
        }
        let asked = &rest[usize::from(cast.is_some())..];
        let one = cast.is_some() || matches!(attr.what, What::User { .. });
        match (sort(&attr.what), one, asked) {
            (None, _, [] | ["to_i"]) => {}
            (None, _, [WHICH]) => return self.unlike(scope, "a number"),
            (None, _, [name, ..]) => return self.bad(scope, format!("expr/method: {name}")),
            (Some(sort), true, []) => {
                return self.bad(scope, format!("expr/{sort} as a value"));
            }
            (_, true, [WHICH]) => return self.unlike(scope, "a structure"),
            (_, true, names) if past_its_stream(names) => {
                return self.bad(scope, "expr/stream of a structure, other than its size");
            }
            (_, true, _) => {}
            (Some("a structure"), ..) => {
                return self.bad(scope, "expr/field of a choice of types");
            }
            (Some(sort), ..) => return self.bad(scope, format!("expr/element that is {sort}")),
        }
        let member = (!rest.is_empty() && sort(&attr.what).is_some()).then(|| members(&rest));
        let Some(stage) = self.arrive(scope, &array) else {
            return self.bad(scope, "expr/field that is not read yet");
        };
        let before = matches!(pick, Pick::At(index) if is_before(index));
        let last = matches!(pick, Pick::Last);
        match stage {
            Stage::Again if before || last => return self.previous(scope, &array, member),
            Stage::Again => {
                let construct = "expr/element of the array it is in, other than the one before it";
                return self.bad(scope, construct);
            }
            Stage::Before if before || last => return self.latest(scope, &array, &rest),
            Stage::After | Stage::Past if last && array.of.is_none() => {
                return self.latest(scope, &array, &rest);
            }
            _ => {}
        }
        // An element that is always the same is handed as any value of the
        // structure that has the array.
        let named = self.array_as(&array);
        if fixed && array.of.is_some() && handed_whole(&named) {
            let element = match pick {
                Pick::At(index) => Expr::Index(Box::new(named.clone()), Box::new(index.clone())),
                Pick::First => Expr::Index(Box::new(named.clone()), Box::new(Expr::Int(0))),
                Pick::Last => named_in(Some(named.clone()), "last"),
            };
            let written = rest
                .iter()
                .fold(element, |base, name| named_in(Some(base), name));
            let first = anchor(&written).to_string();
            if let "_parent" | "_root" = first.as_str() {
                return self.outside(scope, &written);
            }
            let inside = strip(&written);
            if let Some(field) = self.structure(scope, &first, anchor(&inside)) {
                let after = self.nodes[scope.ty].ty.seq.len();
                if first != "_" && field >= after {
                    self.reach(scope, field - after);
                } else if first != "_" && field >= scope.read {
                    return self.bad(scope, "expr/field that is not read yet");
                }
                return self.given_as(scope, field, inside);
            }
        }
        let index = match pick {
            Pick::At(index) => index.clone(),
            Pick::First => Expr::Int(0),
            Pick::Last => {
                let size = Box::new(named_in(Some(named.clone()), "size"));
                Expr::Binary(BinOp::Sub, size, Box::new(Expr::Int(1)))
            }
        };
        // The constants the value may be are those of the value alone.
        let among = std::mem::take(&mut scope.among);
        let place = self.num(scope, &named_in(Some(named.clone()), PLACE));
        let count = self.num(scope, &named_in(Some(named), "size"));
        let mut index = self.num(scope, &index);
        if reads_here(&index) {
            let kept = scope.borrow();
            scope.before.push(set(kept, index));
            index = slot(kept);
        }
        let value = match scope.slots > MAX_SLOTS {
            // Refused where the rule ends: nothing more is worth writing.
            true => num(0),
            false => self.fetch(scope, array, [place, count, index], member, &among),
        };
        scope.among = among;
        value
    }

    /// The number of the last element that was read, or of the one before
    /// the element being read: its slot still has it.
    fn latest(&mut self, scope: &mut Scope, array: &Array, rest: &[&str]) -> Num {
        let attr = self.attr_at(array.owner, array.field);
        let name = self.name_at(array.owner, array.field);
        let value = match sort(&attr.what) {
            None => {
                self.changed |= self.kept.insert((scope.ty, name.to_string()));
                scope.held.get(name).map_or(num(0), |held| slot(*held))
            }
            _ => self.given(scope, array.field, rest),
        };
        let count = self.part(scope, array.field, "size");
        scope.demand(count.above(0), Vec::new());
        value
    }

    /// The same while the array is being read again. That there is one was
    /// checked when the array was first read.
    fn previous(&mut self, scope: &mut Scope, array: &Array, member: Option<Expr>) -> Num {
        let value = match member {
            None => scope.again.as_ref().and_then(|again| again.number),
            Some(member) => {
                self.want(scope, array, &member);
                self.is_seen(scope, array, &member);
                let asked = self.asked_of(array.owner, array.field, &member);
                asked.map(|asked| self.member_again(scope, &asked))
            }
        };
        if let Some(again) = &mut scope.again {
            again.chained = true;
        }
        value.map_or(num(0), slot)
    }

    /// The slot that takes a value of the structure being read again.
    fn member_again(&mut self, scope: &mut Scope, member: &Asked) -> usize {
        let known = scope.again.as_ref().and_then(|again| again.member(member));
        known.unwrap_or_else(|| {
            let kept = scope.borrow_for_long();
            let again = scope.again.as_mut().expect("an element read again");
            again.members.push((member.clone(), kept));
            kept
        })
    }

    /// Fails unless the element read again is of the type that a value of it
    /// sees it as.
    fn is_seen(&mut self, scope: &mut Scope, array: &Array, member: &Expr) {
        let kind = scope.again.as_ref().and_then(|again| again.kind);
        let code = seen(anchor(member)).and_then(|ty| self.code(array.owner, array.field, ty));
        if let (Some(kind), Some(code)) = (kind, code) {
            self.casts += 1;
            scope.demand(slot(kind).is(code), Vec::new());
        }
    }

    /// Makes the structures of an array give a value back, the next time
    /// everything is written.
    fn want(&mut self, scope: &Scope, array: &Array, member: &Expr) {
        let asked = self.asked_of(array.owner, array.field, member);
        let Some((callee, member)) = asked else {
            return;
        };
        let mut wanted = vec![member.clone()];
        if self.may_miss(&(callee, member.clone())) {
            wanted.push(there(member));
        }
        for value in wanted {
            self.hand_on(scope, callee, &value);
            let gives = self.gives.entry(callee).or_default();
            if !gives.contains(&value) {
                gives.push(value);
                self.changed = true;
            }
        }
    }

    /// Whether a value of a structure may need an element that is not
    /// there.
    fn may_miss(&self, (callee, member): &Asked) -> bool {
        self.doubtful.contains(&(*callee, member.to_string()))
    }

    /// Reads an element again from its bytes: the array starts at `place`
    /// and has `count` elements.
    fn fetch(
        &mut self,
        scope: &mut Scope,
        array: Array,
        [place, count, index]: [Num; 3],
        member: Option<Expr>,
        among: &BTreeSet<i64>,
    ) -> Num {
        let attr = self.attr_at(array.owner, array.field);
        if let What::Bits { .. } = attr.what {
            return self.bad(scope, "bits/repeated");
        }
        let value = scope.borrow();
        let mut members = Vec::new();
        let mut sure = None;
        let mut kind = None;
        if let Some(member) = &member {
            scope.among = among.clone();
            self.want(scope, &array, member);
            scope.among.clear();
            let asked = self.asked_of(array.owner, array.field, member);
            let (callee, inside) = asked.expect("a type that was looked for");
            if self.may_miss(&(callee, inside.clone())) {
                let kept = scope.borrow();
                members.push(((callee, there(inside.clone())), kept));
                sure = Some(kept);
            }
            members.push(((callee, inside), value));
            let code = seen(anchor(member));
            let code = code.and_then(|ty| self.code(array.owner, array.field, ty));
            kind = code.map(|code| (scope.borrow(), code));
        }
        let number = member.is_none().then_some(value);
        let again = Again {
            owner: array.owner,
            field: array.field,
            of: array.of.clone(),
            number,
            members,
            kind: kind.map(|(kind, _)| kind),
            chained: false,
        };
        // The stream an instance is read in, as it is named here.
        let ty = self.nodes[array.owner].ty;
        let instance = array.field.checked_sub(ty.seq.len());
        let io = instance.and_then(|index| match &ty.instances[index].body {
            InstanceBody::Read { io, .. } => self.other_stream(array.owner, io.as_ref()),
            InstanceBody::Value { .. } => None,
        });
        let io = match (io, &array.of) {
            (Some(io), Some(of)) => match self.rebased(array.owner, of, io) {
                Some(io) => Some(io),
                None => return self.bad(scope, UNNAMED),
            },
            (io, _) => io.cloned(),
        };
        let stream = io
            .as_ref()
            .map(|io| self.num(scope, &named_in(Some(io.clone()), START)));
        let (mut one, round, chained) = self.element_again(scope, attr, again, stream);
        let single = Attr {
            repeat: None,
            cond: None,
            ..attr.clone()
        };
        let bits = self.bits_of_field(array.owner, &single, &mut Vec::new());
        let size = bits.filter(|bits| bits % 8 == 0 && !chained);
        let size = size.and_then(|bits| i64::try_from(bits / 8).ok());
        // An element is read again up to where its stream ends. A number of
        // a known size does not ask where that is.
        let end = match (&array.of, number, size) {
            (_, Some(_), Some(size)) => place.clone() + index.clone() * size + size,
            _ if io.is_some() => self.num(scope, &named_in(io, END)),
            (None, ..) => self.num(scope, &of_io(None, END)),
            (Some(of), ..) => self.num(scope, &of_io(Some(of.clone()), END)),
        };
        let there = num(0).at_most(index.clone()) & index.clone().below(count);
        let read = match size {
            Some(size) => {
                one.splice(0..0, round.map(|round| set(round, index.clone())));
                at(place + index * size, end, Op::Seq(one))
            }
            None => {
                one.extend(round.map(|round| set(round, slot(round) + 1)));
                let mut ops: Vec<Op> = round.map(|round| set(round, 0)).into_iter().collect();
                ops.push(times(index + 1, Op::Seq(one)));
                at(place, end, Op::Seq(ops))
            }
        };
        if scope.doubt.is_some() {
            scope.before.push(set(value, 0));
        }
        // Nothing was read yet, for the first element that asks what the one
        // before it was read as.
        scope.before.extend(kind.map(|(kind, _)| set(kind, 0)));
        // Its fields were recorded when the array was read.
        scope.demand(there, vec![ahead(read)]);
        if let Some((kind, code)) = kind {
            self.casts += 1;
            scope.demand(slot(kind).is(code), Vec::new());
        }
        if let Some(sure) = sure {
            scope.demand(slot(sure), Vec::new());
        }
        slot(value)
    }

    /// What reads one element again, the slot that counts the elements when
    /// it is needed, and whether an element depends on the one before it.
    fn element_again(
        &mut self,
        scope: &mut Scope,
        attr: &'a Attr,
        again: Again,
        stream: Option<Num>,
    ) -> (Vec<Op>, Option<usize>, bool) {
        let name = self.name_at(again.owner, again.field);
        let after = self.nodes[again.owner].ty.seq.len();
        // The order of a type may be computed by one around it: it is known
        // here when the same type computes it for both.
        let by = |ty: usize| self.endian(ty).map(|(by, _)| by);
        let order = match self.endian(again.owner) {
            Some((_, Endian::Fixed(order))) => Some(*order),
            _ if by(again.owner) == by(scope.ty) => scope.order,
            _ => None,
        };
        let mut frame = Frame {
            ty: again.owner,
            order,
            read: again.field.min(after),
            reading: Some(again.field).filter(|field| *field >= after),
            stream,
            own: false,
            added: false,
            it: It::Nothing,
            bits: None,
            at: format!("{}/{name}", self.nodes[again.owner].path),
        };
        scope.swap(&mut frame);
        let (of, number) = (again.of.clone(), again.number);
        let outer_index = scope.index.replace(None);
        let outer_ops = std::mem::take(&mut scope.before);
        let outer = scope.again.replace(again);
        scope.home = Some((of, frame));
        let ops = self.element(scope, attr, &attr.what, number);
        let (_, mut frame) = scope.home.take().expect("an element read again");
        let again = std::mem::replace(&mut scope.again, outer);
        scope.before = outer_ops;
        let index = std::mem::replace(&mut scope.index, outer_index);
        scope.swap(&mut frame);
        let chained = again.is_some_and(|again| again.chained);
        (ops, index.flatten(), chained)
    }

    /// A value that a type gives back or is handed, which `key` is for that
    /// type: it is worked out whether it is used or not, so an element that
    /// is not there is said by a second number.
    fn handed(&mut self, scope: &mut Scope, ty: usize, key: &Expr, expr: &Expr) -> Num {
        let (asks, key, expr) = match (key, expr) {
            (Expr::Member(key, name), Expr::Member(expr, _)) if name == THERE => {
                (true, &**key, &**expr)
            }
            _ => (false, key, expr),
        };
        let known = scope.handed.iter().find(|(known, ..)| known == expr);
        let known = known.map(|(_, value, sure)| (value.clone(), sure.clone()));
        let (value, sure) = known.unwrap_or_else(|| {
            let outer_ops = std::mem::take(&mut scope.before);
            let outer = scope.doubt.replace(None);
            let value = self.num(scope, expr);
            let sure = std::mem::replace(&mut scope.doubt, outer).flatten();
            let ops = std::mem::replace(&mut scope.before, outer_ops);
            let sure = sure.map_or(num(1), |kept| {
                self.changed |= self.doubtful.insert((ty, key.to_string()));
                scope.before.push(set(kept, 1));
                slot(kept)
            });
            let mut guarded = Op::Seq(ops.clone());
            guard(&mut guarded);
            if guarded != Op::Seq(ops.clone()) {
                self.refuse(scope, HANDED);
            }
            scope.before.extend(ops);
            let known = (expr.clone(), value.clone(), sure.clone());
            scope.handed.push(known);
            (value, sure)
        });
        match asks {
            true => sure,
            false => value,
        }
    }

    /// Refuses an element that is read again by the rule of a structure
    /// inside that element: reading each one again would read again those
    /// inside it, and so on.
    fn refuse_endless(&mut self) {
        let called = |rule: &Option<Rule>| {
            let mut found = Vec::new();
            rule.iter().for_each(|rule| calls(&rule.body, &mut found));
            found
        };
        let called: Vec<Vec<usize>> = self.rules.iter().map(called).collect();
        for (reader, element, at) in std::mem::take(&mut self.again) {
            let (mut seen, mut todo) = (BTreeSet::new(), vec![element]);
            while let Some(rule) = todo.pop() {
                if seen.insert(rule) {
                    todo.extend(&called[rule]);
                }
            }
            if seen.contains(&reader) {
                let construct = "expr/element read again inside itself";
                self.refused.insert(unsupported(&at, construct));
            }
        }
    }

    // Bytes and strings.

    /// What a choice is made on, as a number, and the number of each case:
    /// `None` for the default, `Some(None)` for a case that is not a
    /// constant. A choice on bytes or on a string is made on which of the
    /// cases they are.
    fn chosen<T>(
        &mut self,
        scope: &mut Scope,
        choice: &Switch<T>,
    ) -> (Num, Vec<Option<Option<i64>>>) {
        let whens = || choice.cases.iter().map(|(when, _)| when.as_ref());
        if !whens().flatten().any(|when| Fixed::of(when).is_some()) {
            let on = self.num(scope, &choice.on);
            let key = |when: Option<&Expr>| when.map(|when| self.constant(scope.ty, when));
            return (on, whens().map(key).collect());
        }
        let mut key = |when| Fixed::of(when).map(|fixed| self.number_of(fixed));
        let keys: Vec<_> = whens().map(|when| when.map(&mut key)).collect();
        let among = keys.iter().copied().flatten().flatten().collect();
        (self.which(scope, &choice.on, among), keys)
    }

    /// The number of a constant: the same wherever it is compared.
    fn number_of(&mut self, fixed: Fixed) -> i64 {
        let known = self.constants.iter().position(|known| *known == fixed);
        let place = known.unwrap_or_else(|| {
            self.constants.push(fixed);
            self.constants.len() - 1
        });
        place as i64 + 1
    }

    /// Which of these constants a value is, or 0. It may also be the number
    /// of another constant that the value is compared with elsewhere.
    fn which(&mut self, scope: &mut Scope, value: &Expr, among: BTreeSet<i64>) -> Num {
        scope.among = among;
        let which = Expr::Member(Box::new(value.clone()), WHICH.into());
        let which = self.num(scope, &which);
        scope.among.clear();
        which
    }

    /// The constants that a value a type takes or gives back may be.
    fn among_of(&self, ty: usize, value: &Expr) -> BTreeSet<i64> {
        let among = self.among.get(&(ty, value.to_string()));
        among.cloned().unwrap_or_default()
    }

    /// Hands on to a type the constants that a value it takes or gives back
    /// may be.
    fn hand_on(&mut self, scope: &Scope, ty: usize, value: &Expr) {
        let known = self.among.entry((ty, value.to_string())).or_default();
        for number in &scope.among {
            if known.insert(*number) {
                self.changed = true;
            }
        }
    }

    /// The attribute at a place of a type: a field of its sequence, or an
    /// instance after them.
    fn attr_at(&self, ty: usize, place: usize) -> &'a Attr {
        let ty = self.nodes[ty].ty;
        match ty.seq.get(place) {
            Some(attr) => attr,
            None => match &ty.instances[place - ty.seq.len()].body {
                InstanceBody::Read { attr, .. } => attr,
                InstanceBody::Value { .. } => unreachable!("only what is read has a place"),
            },
        }
    }

    /// The place of an instance read at a position, by its name: nothing
    /// when a parameter or a field has that name.
    fn instance_at(&self, ty: usize, name: &str) -> Option<usize> {
        let ty = self.nodes[ty].ty;
        let index = ty.instances.iter().position(|one| one.id == name)?;
        let shadowed = ty.params.iter().any(|param| param.id == name)
            || ty.seq.iter().any(|attr| attr.id.as_deref() == Some(name));
        let read = matches!(ty.instances[index].body, InstanceBody::Read { .. });
        (read && !shadowed).then_some(ty.seq.len() + index)
    }

    /// Which constant a field of this type is, by its name, or the refusal
    /// of what cannot be compared with a constant. Nothing for a name that
    /// is not one of a field, of a parameter or of the language.
    fn which_field(&mut self, scope: &mut Scope, name: &str) -> Option<Num> {
        let ty = self.nodes[scope.ty].ty;
        let index = match name {
            "_" if !matches!(scope.it, It::Nothing) => scope.place(),
            "_index" | "_sizeof" => return Some(self.unlike(scope, "a number")),
            name if name.starts_with('_') => return Some(self.name(scope, name)),
            _ => {
                if ty.params.iter().any(|param| param.id == name) {
                    return Some(self.unlike(scope, "a parameter"));
                }
                let is = |attr: &Attr| attr.id.as_deref() == Some(name);
                let instance = self.instance_at(scope.ty, name);
                let index = ty.seq.iter().position(is).or(instance)?;
                if self.attr_at(scope.ty, index).repeat.is_some() {
                    return Some(self.unlike(scope, "an array"));
                }
                if instance.is_some() {
                    self.reach(scope, index - ty.seq.len());
                } else if index >= scope.known() {
                    return Some(self.bad(scope, "expr/field that is not read yet"));
                }
                index
            }
        };
        let sort = sort(&self.attr_at(scope.ty, index).what).unwrap_or("a number");
        let unlike = |number: &i64| self.constants[*number as usize - 1].sort() != sort;
        if scope.among.iter().any(unlike) {
            return Some(self.unlike(scope, sort));
        }
        let known = self.compared.entry((scope.ty, index)).or_default();
        for number in &scope.among {
            if known.insert(*number) {
                self.changed = true;
            }
        }
        Some(scope.which.get(&index).map_or(num(0), |kept| slot(*kept)))
    }

    /// Refuses to compare something with constants of another sort.
    fn unlike(&mut self, scope: &Scope, sort: &str) -> Num {
        let first = scope.among.first().expect("compared with a constant");
        let with = self.constants[*first as usize - 1].sort();
        self.bad(scope, format!("expr/{sort} compared with {with}"))
    }

    /// An operation on two values when one of them is bytes or a string:
    /// nothing when none is known to be, or for what is left to refuse as
    /// a number.
    fn on_text(&mut self, scope: &mut Scope, op: BinOp, a: &Expr, b: &Expr) -> Option<Num> {
        if let BinOp::Eq | BinOp::Ne = op {
            let (value, fixed) = match (Fixed::of(a), Fixed::of(b)) {
                (Some(_), Some(_)) => return None,
                (Some(fixed), None) => (b, Some(fixed)),
                (None, fixed) => (a, fixed),
            };
            if let Some(fixed) = fixed {
                let number = self.number_of(fixed);
                let which = self.which(scope, value, BTreeSet::from([number]));
                return Some(match op {
                    BinOp::Eq => which.is(number),
                    _ => which.is_not(number),
                });
            }
        }
        let sort = self.text_of(scope, a).or_else(|| self.text_of(scope, b))?;
        let construct = match op {
            BinOp::Eq | BinOp::Ne => format!("expr/{sort} compared with no constant"),
            BinOp::Lt | BinOp::Le | BinOp::Gt | BinOp::Ge => format!("expr/order of {sort}"),
            BinOp::Add => format!("expr/{sort} joined to another"),
            _ => return None,
        };
        Some(self.bad(scope, construct))
    }

    /// `bytes` or `a string` when an expression is known to be that: a
    /// constant, or a field named from the type it stands in.
    fn text_of(&self, scope: &Scope, expr: &Expr) -> Option<&'static str> {
        if let Some(fixed) = Fixed::of(expr) {
            return Some(fixed.sort());
        }
        let plain = self.uncast(scope.ty, expr);
        let expr = plain.as_ref().unwrap_or(expr);
        let names = chain(expr)?;
        if let (["_"], It::Other(sort)) = (&names[..], &scope.it) {
            return text(Some(sort));
        }
        let (_, attr) = self.field_named(scope.ty, &names)?;
        text(sort(&attr.what)).filter(|_| attr.repeat.is_none())
    }

    /// What is looked for in the bytes ahead of a field of bytes or a
    /// string: what it must be, then which constant it is.
    fn recognised(&mut self, scope: &mut Scope, attr: &Attr) -> Vec<Op> {
        let compared = self.compared.get(&(scope.ty, scope.place())).cloned();
        let checked = |valid: &Valid| valid.eq.is_some() || !valid.any_of.is_empty();
        if compared.is_none() && !attr.valid.as_ref().is_some_and(checked) {
            return Vec::new();
        }
        let sort = sort(&attr.what).unwrap_or_default();
        let zero_ended = matches!(
            attr.what,
            What::Str {
                zero_ended: true,
                ..
            }
        );
        let (len, cut) = match (&attr.what, &attr.extent) {
            (What::Magic(fixed), _) => (num(fixed.len() as i64), Cut::default()),
            (_, Some(extent @ Extent::Sized { size, .. })) => {
                (self.size(scope, size), cut(extent, zero_ended))
            }
            (_, Some(extent)) => (Num::Left, cut(extent, zero_ended)),
            // Only a zero can end it: anything else is refused where it is
            // read.
            (_, None) => {
                let ender = Extent::Terminated(Terminator::new(0));
                (Num::Left, cut(&ender, zero_ended))
            }
        };
        let mut ops = Vec::new();
        scope.flush(&mut ops);
        if let Some(valid) = &attr.valid {
            let any = Some(&valid.any_of[..]).filter(|any| !any.is_empty());
            for allowed in [valid.eq.as_ref().map(std::slice::from_ref), any] {
                let mut found = Vec::new();
                for expr in allowed.unwrap_or_default() {
                    match Fixed::of(expr).filter(|fixed| fixed.sort() == sort) {
                        Some(fixed) => found.extend(self.is_fixed(scope, attr, &cut, &fixed)),
                        None => {
                            let construct = format!("valid/on {sort} with other than a constant");
                            self.refuse(scope, construct);
                        }
                    }
                }
                ops.extend(allowed.map(|_| ahead(sub(len.clone(), choice(found)))));
            }
        }
        if let Some(compared) = compared {
            let next = scope.which.get(&scope.place()).copied();
            let kept = next.unwrap_or_else(|| scope.take());
            scope.which.insert(scope.place(), kept);
            let mut found = Vec::new();
            for number in compared {
                let fixed = self.constants[number as usize - 1].clone();
                let is = self.is_fixed(scope, attr, &cut, &fixed);
                found.extend(is.map(|is| seq([is, set(kept, number)])));
            }
            found.push(seq([skip(Num::Left), set(kept, 0)]));
            ops.push(ahead(sub(len, choice(found))));
        }
        ops
    }

    /// Matches a view that holds the bytes of a field when its value is
    /// this constant. Nothing when it never is, or when the constant is
    /// refused.
    fn is_fixed(&mut self, scope: &Scope, attr: &Attr, cut: &Cut, fixed: &Fixed) -> Option<Op> {
        let fixed = match fixed {
            Fixed::Bytes(bytes) => bytes.clone(),
            Fixed::Text(text) => {
                let own = match &attr.what {
                    What::Str { encoding, .. } => encoding.clone(),
                    _ => None,
                };
                let encoding = own.or_else(|| self.encoding(scope.ty));
                match encoded(text, encoding.as_deref(), cut.terminator.is_some()) {
                    Ok(bytes) => bytes,
                    Err(construct) => {
                        self.refuse(scope, construct);
                        return None;
                    }
                }
            }
        };
        // Where the constant holds the terminator, and what may follow the
        // constant in the bytes of the field.
        let ender = |(ender, _)| fixed.iter().position(|byte| *byte == ender);
        let at = cut.terminator.and_then(ender);
        let mut rest = Vec::new();
        // The value goes up to the padding, or to the end.
        let last = fixed.last().copied();
        if at.is_none() && (cut.pad.is_none() || last != cut.pad) {
            rest.push(match cut.pad {
                Some(pad) => seq([bytes(ByteSet::of(&[pad])), end()]),
                None => end(),
            });
        }
        match (cut.terminator, at) {
            // The value stops before a terminator.
            (Some((ender, false)), None) => {
                rest.push(seq([byte(ByteSet::of(&[ender])), skip(Num::Left)]));
            }
            // The value stops after one. A terminator that is also padding
            // is taken off, unless something else follows it.
            (Some((ender, true)), Some(at)) if at + 1 == fixed.len() => {
                let pad = ByteSet::of(&[ender]);
                rest.push(match cut.pad == Some(ender) {
                    true => seq([bytes(pad), byte(pad.inverted()), skip(Num::Left)]),
                    false => skip(Num::Left),
                });
            }
            _ => {}
        }
        (!rest.is_empty()).then(|| seq([lit(&fixed), choice(rest)]))
    }

    // Numbers.

    fn num(&mut self, scope: &mut Scope, expr: &Expr) -> Num {
        if scope.depth >= expr::MAX_DEPTH {
            let construct = format!("expr/nested more than {} deep", expr::MAX_DEPTH);
            return self.bad(scope, construct);
        }
        if let Some(plain) = self.uncast(scope.ty, expr) {
            return self.num(scope, &plain);
        }
        // A member of this structure, if it is of the type it is seen as.
        if let (Some(ty), Expr::Member(..) | Expr::Index(..)) = (seen(anchor(expr)), expr) {
            if ty != scope.ty {
                self.casts += 1;
                scope.demand(num(0), Vec::new());
                return num(0);
            }
            scope.depth += 1;
            let value = self.num(scope, &strip(expr));
            scope.depth -= 1;
            return value;
        }
        if scope.home.is_some() {
            return self.at_home(scope, expr);
        }
        scope.depth += 1;
        let value = self.value(scope, expr);
        scope.depth -= 1;
        value
    }

    fn value(&mut self, scope: &mut Scope, expr: &Expr) -> Num {
        match expr {
            Expr::Int(value) => match word(*value) {
                Some(value) => num(value),
                None => self.bad(scope, "expr/integer wider than 64 bits"),
            },
            Expr::Bool(value) => num(i64::from(*value)),
            Expr::Float(_) => self.bad(scope, "expr/float"),
            Expr::Str(_) => self.bad(scope, "expr/string"),
            Expr::Array(_) => self.bad(scope, "expr/array"),
            Expr::Name(name) => self.name(scope, name),
            Expr::EnumLit { .. } => match self.constant(scope.ty, expr) {
                Some(value) => num(value),
                None => self.bad(scope, "enum/value not found"),
            },
            Expr::Unary(op, inner) => {
                let inner = self.num(scope, inner);
                match op {
                    UnOp::Neg => num(0) - inner,
                    UnOp::BitNot => inner ^ num(-1),
                    UnOp::Not => inner.is(0),
                }
            }
            Expr::Binary(op, a, b) => match self.on_text(scope, *op, a, b) {
                Some(value) => value,
                None => self.binary(scope, *op, a, b),
            },
            // One or the other without a branch: the condition is 0 or 1.
            Expr::Ternary(cond, then, other) => {
                let cond = self.num(scope, cond);
                let refused = cond.clone().is(0);
                let mark = scope.mark();
                let then = self.num(scope, then);
                scope.only(mark, &cond);
                let mark = scope.mark();
                let other = self.num(scope, other);
                scope.only(mark, &refused);
                let then = under(then, &cond);
                let other = under(other, &refused);
                other.clone() + (then - other) * cond
            }
            Expr::Member(base, name) => self.member(scope, expr, base, name),
            Expr::Call(_, name, _) => self.bad(scope, format!("expr/method: {name}")),
            Expr::Index(..) => self.element_of(scope, expr),
            Expr::Cast(base, written) => match self.cast(scope.ty, written) {
                Cast::Integer { bits, signed } => {
                    let value = self.num(scope, base);
                    self.number_as(scope, value, bits, signed)
                }
                _ => {
                    let construct = self.not_cast(scope.ty, written);
                    self.bad(scope, construct.expect("a cast to a type is a member"))
                }
            },
            Expr::SizeOf { ty, bits: false } => {
                let bits = self.bits_of_name(scope.ty, ty);
                self.sized(scope, bits, "sizeof")
            }
            Expr::SizeOf { ty, bits: true } => match self.bits_of_name(scope.ty, ty) {
                Some(bits) => num(bits as i64),
                None => self.bad(scope, "expr/bitsizeof of what has no fixed size"),
            },
        }
    }

    fn binary(&mut self, scope: &mut Scope, op: BinOp, a: &Expr, b: &Expr) -> Num {
        // What is left of the stream, said in two parts.
        let own = scope.stream.is_none();
        if own && op == BinOp::Sub && of_stream(a, "size") && of_stream(b, "pos") {
            return Num::Left;
        }
        if matches!(op, BinOp::Div | BinOp::Rem) {
            // Rounded down, as the expression language divides: a shift
            // and a mask do that for a power of two.
            let power = self.constant(scope.ty, b).filter(|by| by.count_ones() == 1);
            let a = self.num(scope, a);
            return match (op, power) {
                (BinOp::Div, Some(by @ 1..)) => a >> i64::from(by.trailing_zeros()),
                (_, Some(by @ 1..)) => a & (by - 1),
                (BinOp::Div, _) => a / self.num(scope, b),
                _ => a % self.num(scope, b),
            };
        }
        let a = self.num(scope, a);
        let mark = scope.mark();
        let mut b = self.num(scope, b);
        // The right side is only worked out when the left leaves it open.
        let open = match op {
            BinOp::And => Some(a.clone()),
            BinOp::Or => Some(a.clone().is(0)),
            _ => None,
        };
        if let Some(open) = open {
            scope.only(mark, &open);
            b = under(b, &open);
        }
        match op {
            BinOp::Add => a + b,
            BinOp::Sub => a - b,
            BinOp::Mul => a * b,
            BinOp::Shl => a << b,
            BinOp::Shr => a >> b,
            // Conditions are 0 or 1, so these are the logic too.
            BinOp::BitAnd | BinOp::And => a & b,
            BinOp::BitOr | BinOp::Or => a | b,
            BinOp::BitXor => a ^ b,
            BinOp::Eq => a.is(b),
            BinOp::Ne => a.is_not(b),
            BinOp::Lt => a.below(b),
            BinOp::Le => a.at_most(b),
            BinOp::Gt => a.above(b),
            BinOp::Ge => a.at_least(b),
            BinOp::Div | BinOp::Rem => unreachable!("written above"),
        }
    }

    fn name(&mut self, scope: &mut Scope, name: &str) -> Num {
        let ty = self.nodes[scope.ty].ty;
        match name {
            "_" => match &scope.it {
                It::Value(value) => value.clone(),
                It::Other(kind) => {
                    let construct = format!("expr/{kind} as a value");
                    self.bad(scope, construct)
                }
                It::Nothing => self.bad(scope, "expr/_ where nothing was just read"),
            },
            "_index" => match scope.index {
                Some(Some(counter)) => slot(counter),
                Some(None) => {
                    let counter = scope.borrow_for_long();
                    scope.index = Some(Some(counter));
                    slot(counter)
                }
                None => self.bad(scope, "expr/_index outside a repetition"),
            },
            "_io" => self.bad(scope, "expr/a stream as a value"),
            "_parent" | "_root" => self.bad(scope, "expr/a structure as a value"),
            _ if seen(name).is_some() => self.bad(scope, "expr/a structure as a value"),
            "_sizeof" => {
                let bits = self.bits_of_type(scope.ty, &mut Vec::new());
                self.sized(scope, bits, "_sizeof")
            }
            _ => {
                let params = ty.params.iter();
                let fields = ty.seq.iter();
                if let Some(index) = params.clone().position(|param| param.id == name) {
                    return match counts(&ty.params[index]) {
                        true => slot(index),
                        false => self.bad(scope, "expr/parameter that is not an integer"),
                    };
                }
                if let Some(index) = fields
                    .clone()
                    .position(|attr| attr.id.as_deref() == Some(name))
                {
                    return self.read(scope, &ty.seq[index], index, name);
                }
                if let Some(place) = self.instance_at(scope.ty, name) {
                    return self.read(scope, self.attr_at(scope.ty, place), place, name);
                }
                match ty.instances.iter().find(|instance| instance.id == name) {
                    Some(instance) => self.instance(scope, instance),
                    None => self.bad(scope, "expr/name not found"),
                }
            }
        }
    }

    /// The number of a field that was read. Asking for it is what makes the
    /// field keep it, the next time everything is written.
    fn read(&mut self, scope: &mut Scope, attr: &Attr, index: usize, name: &str) -> Num {
        if attr.repeat.is_some() {
            return self.bad(scope, "expr/an array as a value");
        }
        if let Some(sort) = sort(&attr.what) {
            return self.bad(scope, format!("expr/{sort} as a value"));
        }
        let after = self.nodes[scope.ty].ty.seq.len();
        if index >= after {
            self.reach(scope, index - after);
        } else if index >= scope.known() {
            return self.bad(scope, "expr/field that is not read yet");
        }
        if self.kept.insert((scope.ty, name.to_string())) {
            self.changed = true;
        }
        scope.held.get(name).map_or(num(0), |&held| slot(held))
    }

    /// A computed instance, written out where it is used. Kaitai works it
    /// out once, when it is first asked for: one that depends on where the
    /// stream is by then is kept.
    fn instance(&mut self, scope: &mut Scope, instance: &Instance) -> Num {
        let InstanceBody::Value { value, cond, .. } = &instance.body else {
            unreachable!("an instance that is read is a field");
        };
        let is = |one: &Instance| std::ptr::eq(one, instance);
        let index = self.nodes[scope.ty].ty.instances.iter().position(is);
        if let (Some(index), Some(kept)) = (index, scope.held.get(&instance.id))
            && scope.done.contains(&index)
        {
            return slot(*kept);
        }
        if scope.expanding.contains(&instance.id) {
            return self.bad(scope, "instance/defined by itself");
        }
        scope.expanding.push(instance.id.clone());
        let (mark, casts) = (scope.mark(), self.casts);
        let mut value = self.num(scope, value);
        // Kaitai does not divide, nor look for an element, when the `if` of
        // the instance says no.
        if let Some(cond) = cond
            && (divides(&value) || scope.before.len() > mark.0)
        {
            let ops = scope.before.split_off(mark.0);
            let slots = scope.busy[mark.1..].to_vec();
            let cond = self.num(scope, cond);
            scope.only_these(ops, &slots, &cond);
            value = under(value, &cond);
        }
        scope.expanding.pop();
        let moved = || scope.before[mark.0..].iter().any(moved);
        if scope.ahead && (moves(&value) || moved()) {
            // It is kept before the field, whether it is used there or not.
            if scope.before.len() > mark.0 {
                let what = match self.casts > casts {
                    true => "cast",
                    false => "element",
                };
                let construct =
                    format!("expr/{what} in an instance that depends on where the stream is");
                return self.bad(scope, construct);
            }
            let kept = scope.hold(Some(&instance.id));
            scope.done.extend(index);
            scope.early.push(set(kept, value));
            return slot(kept);
        }
        value
    }

    fn member(&mut self, scope: &mut Scope, whole: &Expr, base: &Expr, name: &str) -> Num {
        // A size is known without reading: nothing is asked of any rule.
        if name == "_sizeof" {
            let bits = self.bits_of(scope.ty, base);
            return self.sized(scope, bits, "_sizeof");
        }
        if name == WHICH {
            match base {
                Expr::Name(name) => {
                    if let Some(which) = self.which_field(scope, name) {
                        return which;
                    }
                }
                Expr::Member(..) | Expr::Index(..) => {}
                Expr::Cast(_, written) => {
                    return match self.not_cast(scope.ty, written) {
                        Some(construct) => self.bad(scope, construct),
                        None => self.unlike(scope, "a number"),
                    };
                }
                Expr::Call(_, name, _) => {
                    return self.bad(scope, format!("expr/method: {name}"));
                }
                _ => return self.unlike(scope, "a computed value"),
            }
        }
        if name == "size" && self.found_again(scope, base) {
            return self.name(scope, "_index");
        }
        if self.pick(scope, whole).is_some() {
            return self.element_of(scope, whole);
        }
        if matches!(anchor(whole), "_parent" | "_root") {
            return self.outside(scope, whole);
        }
        if matches!(base, Expr::Name(io) if io == "_io") {
            if scope.stream.is_some() {
                return self.bad(scope, "expr/_io in what is read in another stream");
            }
            return match name {
                START => self.start(scope),
                "eof" => Num::Left.is(0),
                "pos" => Num::Pos - self.start(scope),
                "size" => Num::Pos + Num::Left - self.start(scope),
                END => Num::Pos + Num::Left,
                _ if seen(name).is_some() => self.bad(scope, NEVER),
                _ => self.bad(scope, format!("expr/stream: {name}")),
            };
        }
        // An integer, an enum or a condition as an integer: itself.
        if name == "to_i" {
            if let Some(sort) = self.text_of(scope, base) {
                let sort = sort.trim_start_matches("a ");
                return self.bad(scope, format!("expr/{sort}: to_i"));
            }
            return self.num(scope, base);
        }
        if let Some(names) = chain(whole) {
            let ty = self.nodes[scope.ty].ty;
            let (first, rest) = (names[0], &names[1..]);
            let next = rest.first().copied().unwrap_or_default();
            if let Some(field) = self.structure(scope, first, next) {
                if first != "_" && field >= ty.seq.len() {
                    self.reach(scope, field - ty.seq.len());
                } else if first != "_" && field >= scope.read {
                    return self.bad(scope, "expr/field that is not read yet");
                }
                return self.given(scope, field, rest);
            }
            // A computed instance that stands for a structure is written
            // out, as one that stands for a number is.
            let named = |id: &str| id == first;
            let shadowed = ty.params.iter().any(|param| named(&param.id))
                || ty
                    .seq
                    .iter()
                    .any(|attr| attr.id.as_deref().is_some_and(named));
            let instance = ty.instances.iter().find(|instance| named(&instance.id));
            if let (false, Some(instance)) = (shadowed, instance)
                && let InstanceBody::Value { value, .. } = &instance.body
            {
                if scope.expanding.iter().any(|id| named(id)) {
                    return self.bad(scope, "instance/defined by itself");
                }
                let member = |base, name: &&str| Expr::Member(Box::new(base), name.to_string());
                let written = rest.iter().fold(value.clone(), member);
                scope.expanding.push(instance.id.clone());
                let value = self.num(scope, &written);
                scope.expanding.pop();
                return value;
            }
        }
        if let "size" | PLACE = name
            && let Some(Found::Array(array)) = self.find(scope, base)
            && array.of.is_none()
        {
            return self.part(scope, array.field, name);
        }
        let construct = self.member_of(scope, base, name);
        self.bad(scope, construct)
    }

    /// The field that holds one structure of a known type, by the name an
    /// expression gives it: a field of the sequence, an instance read at a
    /// position, or `_` for the element a repetition just read. A choice of
    /// types is of a known type when `next`, what is asked of it, says
    /// which.
    fn structure(&self, scope: &Scope, name: &str, next: &str) -> Option<usize> {
        let ty = self.nodes[scope.ty].ty;
        let attr = |place: usize| self.attr_at(scope.ty, place);
        let one = |place: usize| match &attr(place).what {
            What::User { .. } => true,
            what => sort(what) == Some("a structure") && seen(next).is_some(),
        };
        if name == "_" {
            let read = matches!(scope.it, It::Other("a structure"));
            return (read && one(scope.place())).then_some(scope.place());
        }
        if ty.params.iter().any(|param| param.id == name) {
            return None;
        }
        let index = ty
            .seq
            .iter()
            .position(|attr| attr.id.as_deref() == Some(name))
            .or_else(|| self.instance_at(scope.ty, name))?;
        (one(index) && attr(index).repeat.is_none()).then_some(index)
    }

    /// A value of the structure a field holds, named from that structure
    /// on. Asking for it is what makes the rule of the structure give it
    /// back and the field keep it, the next time everything is written.
    fn given(&mut self, scope: &mut Scope, field: usize, names: &[&str]) -> Num {
        // The stream of a structure is the one it was read from: where that
        // stream is by now is not something the structure knew when it ended.
        if past_its_stream(names) {
            return self.bad(scope, "expr/stream of a structure, other than its size");
        }
        self.given_as(scope, field, members(names))
    }

    /// As [`Lowerer::given`], for a value as the structure writes it.
    fn given_as(&mut self, scope: &mut Scope, field: usize, value: Expr) -> Num {
        let cast = seen(anchor(&value));
        let Some(asked) = self.asked_of(scope.ty, field, &value) else {
            let construct = match cast {
                Some(_) => NEVER,
                None => "type/not found",
            };
            return self.bad(scope, construct);
        };
        if let Expr::Name(name) = &value
            && seen(name).is_some()
        {
            return self.bad(scope, "expr/a structure as a value");
        }
        if let Some(code) = cast.and_then(|ty| self.code(scope.ty, field, ty)) {
            self.changed |= self.told_apart.insert((scope.ty, field));
            self.casts += 1;
            let kind = scope.kind(field);
            scope.demand(slot(kind).is(code), Vec::new());
        }
        self.kept_of(scope, field, asked)
    }

    /// The slot of a value that the structure of a field gives back.
    fn kept_of(&mut self, scope: &mut Scope, field: usize, asked: Asked) -> Num {
        let (callee, value) = &asked;
        let gives = self.gives.entry(*callee).or_default();
        if !gives.contains(value) {
            gives.push(value.clone());
            self.changed = true;
        }
        let of_field = self.asked.entry((scope.ty, field)).or_default();
        if !of_field.contains(&asked) {
            of_field.push(asked.clone());
            self.changed = true;
        }
        self.hand_on(scope, *callee, value);
        let kept = |(at, of, _): &&(usize, Asked, usize)| *at == field && *of == asked;
        let found = match scope.members.iter().find(kept) {
            Some((.., kept)) => slot(*kept),
            // Of the element before the one being read: the call that keeps
            // it comes next.
            None if field == scope.place() && scope.index.is_some() && !scope.added => {
                slot(scope.member(field, &asked))
            }
            None => num(0),
        };
        if self.may_miss(&asked) {
            let (callee, value) = asked;
            let there = self.kept_of(scope, field, (callee, there(value)));
            scope.demand(there, Vec::new());
        }
        found
    }

    /// Why a member of something is not a number the plan can compute.
    fn member_of(&self, scope: &Scope, base: &Expr, name: &str) -> String {
        let ty = self.nodes[scope.ty].ty;
        // A structure of one type was asked what it gives: this one is of
        // a type chosen among several.
        let of = |sort: Option<&str>| match sort {
            _ if seen(name).is_some() => NEVER.to_string(),
            Some("a structure") => "expr/field of a choice of types".to_string(),
            Some("bytes") => format!("expr/bytes: {name}"),
            Some("a string") => format!("expr/string: {name}"),
            _ => format!("expr/method: {name}"),
        };
        match base {
            Expr::Name(it) if it == "_" => match scope.it {
                It::Other(sort) => of(Some(sort)),
                _ => of(None),
            },
            Expr::Name(base) => {
                if ty.params.iter().any(|param| param.id == *base) {
                    return "expr/member of a parameter".into();
                }
                let field = ty.seq.iter().find(|attr| attr.id.as_ref() == Some(base));
                let instance = self.instance_at(scope.ty, base);
                match field.or(instance.map(|place| self.attr_at(scope.ty, place))) {
                    Some(attr) if attr.repeat.is_some() && seen(name).is_none() => {
                        format!("expr/array: {name}")
                    }
                    Some(attr) => of(sort(&attr.what)),
                    None if base.starts_with('_') && seen(name).is_some() => NEVER.into(),
                    None => "expr/name not found".into(),
                }
            }
            Expr::Member(of, member) => self.member_of(scope, of, member),
            Expr::Index(..) => "expr/element of an array".into(),
            Expr::Cast(_, written) => {
                let construct = self.not_cast(scope.ty, written);
                construct.unwrap_or_else(|| of(None))
            }
            _ => of(None),
        }
    }

    /// A value of a structure above. A root is its own `_root`; any other
    /// type is given the value by whoever calls it.
    fn outside(&mut self, scope: &mut Scope, whole: &Expr) -> Num {
        match (anchor(whole), self.nodes[scope.ty].parent) {
            ("_root", None) => self.num(scope, &strip(whole)),
            ("_parent", None) => self.bad(scope, "expr/_parent of a root"),
            _ => self.need(scope, whole.clone()),
        }
    }

    /// Where the stream of this rule starts, as a position in the input.
    fn start(&mut self, scope: &mut Scope) -> Num {
        let start = of_io(None, START);
        match scope.home {
            Some(_) => self.num(scope, &start),
            None => self.need(scope, start),
        }
    }

    /// The slot of a value the rule is given. Asking for a new one is what
    /// makes callers pass it, the next time everything is written.
    fn need(&mut self, scope: &mut Scope, value: Expr) -> Num {
        self.hand_on(scope, scope.ty, &value);
        if self.doubtful.contains(&(scope.ty, value.to_string())) {
            let there = self.need(scope, there(value.clone()));
            scope.demand(there, Vec::new());
        }
        let params = self.nodes[scope.ty].ty.params.len();
        let needs = self.needs.entry(scope.key).or_default();
        if let Some(index) = needs.iter().position(|need| *need == value) {
            return slot(params + index);
        }
        needs.push(value);
        self.changed = true;
        num(0)
    }
}

fn nothing() -> Op {
    Op::Seq(Vec::new())
}

const UNNAMED: &str = "expr/element that takes what cannot be named from here";

const NEVER: &str = "expr/cast to a type that is never read there";

/// The member of a structure that is itself, seen as a type.
fn seen_as(ty: usize) -> String {
    format!("{SEEN}{ty}")
}

/// The type that such a member sees a structure as.
fn seen(name: &str) -> Option<usize> {
    name.strip_prefix(SEEN)?.parse().ok()
}

const HANDED: &str = "expr/division handed to another structure";

/// Whether a divisor may be zero: all but a constant other than zero, and
/// 1 shifted left, which keeps its bit however far it goes.
fn may_be_zero(divisor: &Num) -> bool {
    match divisor {
        Num::Const(by) => *by == 0,
        Num::Bin(NumOp::Shl, one, _) => **one != Num::Const(1),
        _ => true,
    }
}

/// Adds the divisors of a number that may be zero, each once.
fn divisors(value: &Num, found: &mut Vec<Num>) {
    let Num::Bin(op, a, b) = value else {
        return;
    };
    divisors(a, found);
    divisors(b, found);
    if matches!(op, NumOp::Div | NumOp::Rem) && may_be_zero(b) && !found.contains(b) {
        found.push(Num::clone(b));
    }
}

/// Whether working a number out may divide by zero.
fn divides(value: &Num) -> bool {
    let mut found = Vec::new();
    divisors(value, &mut found);
    !found.is_empty()
}

/// A number that Kaitai works out only when `holds`, which is 0 or 1, is 1.
/// A plan works it out all the same and then drops it: where `holds` is 0,
/// each divisor that may be zero is made odd, so that nothing fails there.
fn under(value: Num, holds: &Num) -> Num {
    let Num::Bin(op, a, b) = value else {
        return value;
    };
    let (a, mut b) = (under(*a, holds), under(*b, holds));
    if matches!(op, NumOp::Div | NumOp::Rem) && may_be_zero(&b) {
        b = b | holds.clone().is(0);
    }
    Num::Bin(op, Box::new(a), Box::new(b))
}

/// Puts before each operation a check that none of the numbers it works out
/// divides by zero: a number of a plan never fails by itself.
fn guard(op: &mut Op) {
    let mut found = Vec::new();
    match op {
        Op::Seq(items) | Op::Choice(items) => items.iter_mut().for_each(guard),
        Op::Many { body, .. }
        | Op::Ahead(body)
        | Op::Not(body)
        | Op::Also(body)
        | Op::Field { body, .. } => guard(body),
        Op::Times { count: value, body } | Op::Sub { len: value, body } => {
            divisors(value, &mut found);
            guard(body);
        }
        Op::At { pos, end, body } => {
            divisors(pos, &mut found);
            divisors(end, &mut found);
            guard(body);
        }
        Op::Switch { on, cases, default } => {
            divisors(on, &mut found);
            cases.iter_mut().for_each(|case| guard(&mut case.body));
            default.iter_mut().for_each(|body| guard(body));
        }
        Op::Call { args, .. } => args.iter().for_each(|arg| divisors(arg, &mut found)),
        Op::Skip(value) | Op::Check(value) | Op::Let { value, .. } => divisors(value, &mut found),
        Op::Lit(_) | Op::Byte(_) | Op::Run { .. } | Op::Prim { .. } | Op::End => {}
    }
    if !found.is_empty() {
        let checks = found.into_iter().map(|divisor| check(divisor.is_not(0)));
        let guarded = std::mem::replace(op, nothing());
        *op = Op::Seq(checks.chain([guarded]).collect());
    }
}

/// A whole number of the description as the 64 bits of a plan: signed, or
/// unsigned and wrapped.
fn word(value: i128) -> Option<i64> {
    let wrapped = || u64::try_from(value).ok().map(|wide| wide as i64);
    i64::try_from(value).ok().or_else(wrapped)
}

/// Whether what an attribute reads is an integer a slot can keep.
fn integer(what: &What) -> bool {
    sort(what).is_none()
}

/// What an attribute reads when that is not an integer.
fn sort(what: &What) -> Option<&'static str> {
    let float = |kind: Kind| (kind == Kind::Float).then_some("a float");
    match what {
        What::Magic(_) | What::Bytes | What::Opaque | What::Text(_) => Some("bytes"),
        What::Str { .. } => Some("a string"),
        What::Number(Number::Exact(prim)) => float(prim.kind()),
        What::Number(Number::Default { kind, .. }) => float(*kind),
        What::Bits { .. } => None,
        What::User { .. } | What::Composite { .. } => Some("a structure"),
        What::Switch(choice) => {
            let cases = &choice.cases;
            let integers = !cases.is_empty() && cases.iter().all(|(_, what)| integer(what));
            (!integers).then_some("a structure")
        }
    }
}

/// What an attribute reads when that is bytes or a string.
fn text(sort: Option<&'static str>) -> Option<&'static str> {
    sort.filter(|sort| matches!(*sort, "bytes" | "a string"))
}

/// What is taken off the end of bytes that have this extent, or of a string
/// that a zero ends when nothing else is said to.
fn cut(extent: &Extent, zero_ended: bool) -> Cut {
    let (terminator, pad) = match extent {
        Extent::Sized {
            terminator,
            pad_right,
            ..
        } => (*terminator, *pad_right),
        Extent::Terminated(ender) => (Some(*ender), None),
    };
    let zero = zero_ended.then_some((0, false));
    let ender = terminator.map(|ender| (ender.byte, ender.include));
    Cut {
        pad,
        terminator: ender.or(zero),
    }
}

/// The bytes of a constant string in the encoding of a field, or why it is
/// not compared: a decoder must give the constant for these bytes and for
/// no others.
fn encoded(text: &str, encoding: Option<&str>, ended: bool) -> Result<Vec<u8>, String> {
    let Some(name) = encoding else {
        return Err("encoding/none for a string that is compared".into());
    };
    let units = |order: fn(u16) -> [u8; 2]| text.encode_utf16().flat_map(order).collect();
    let bytes = match (name.to_ascii_uppercase().as_str(), ended) {
        ("ASCII" | "US-ASCII", _) => Some(text).filter(|text| text.is_ascii()).map(Into::into),
        ("UTF-8" | "UTF8", _) => Some(text.into()),
        ("UTF-16LE", false) => Some(units(u16::to_le_bytes)),
        ("UTF-16BE", false) => Some(units(u16::to_be_bytes)),
        // A zero that ends such a string is two bytes in Kaitai, and one
        // here.
        ("UTF-16LE" | "UTF-16BE", true) => {
            return Err(format!("encoding/{name} up to a terminator"));
        }
        _ => return Err(format!("encoding/{name}")),
    };
    // Bytes that are not text may be read as the replacement character.
    let bytes = bytes.filter(|_| !text.contains(char::REPLACEMENT_CHARACTER));
    bytes.ok_or_else(|| "encoding/cannot write a constant".into())
}

/// Whether a sequence ends inside a byte: its last fields are bit fields
/// that do not fill their last byte.
fn ends_inside_a_byte(seq: &[Attr]) -> bool {
    let left = seq.iter().fold(0, |left, attr| match attr.what {
        What::Bits { width, .. } => (left + usize::from(width)) % 8,
        _ => 0,
    });
    left != 0
}

/// The number of a bit field `width` bits wide, from the bytes ahead:
/// `taken` bits of the first of them belong to the fields before it.
///
/// Taken from the highest bit down, the bytes are one number with the first
/// byte highest, and the field is its bits below those taken. Taken from
/// the lowest bit up, the first byte is lowest, and the field is its bits
/// above those taken.
fn bit_field(order: Order, taken: usize, width: usize) -> Num {
    let bytes = (taken + width).div_ceil(8);
    let (place, down): (&dyn Fn(usize) -> usize, usize) = match order {
        Order::Big => (&|index| 8 * (bytes - 1 - index), 8 * bytes - taken - width),
        Order::Little => (&|index| 8 * index, taken),
    };
    let word = ahead_as_one(0, bytes, place);
    let word = match down {
        0 => word,
        down => word >> down as i64,
    };
    word & (u64::MAX >> (64 - width)) as i64
}

/// `count` bytes ahead, from the one `first` places ahead, each shifted to
/// its place in one number.
fn ahead_as_one(first: usize, count: usize, place: &dyn Fn(usize) -> usize) -> Num {
    if count > 1 {
        let half = count / 2;
        let rest = ahead_as_one(first + half, count - half, place);
        return ahead_as_one(first, half, place) | rest;
    }
    match place(first) {
        0 => peek(first as u32),
        up => peek(first as u32) << up as i64,
    }
}

/// Whether a parameter is an integer: a number, bits, a condition, or
/// nothing said.
fn counts(param: &Param) -> bool {
    match &param.ty {
        None | Some(ValueType::Bits(_) | ValueType::Bool) => true,
        Some(ValueType::Number(number)) => integer(&What::Number(*number)),
        Some(_) => false,
    }
}

/// A chain of members as its names, the first one first: `a.b.c`. Nothing
/// for anything else.
fn chain(expr: &Expr) -> Option<Vec<&str>> {
    let (mut names, mut expr) = (Vec::new(), expr);
    loop {
        match expr {
            Expr::Member(base, name) => {
                names.push(name.as_str());
                expr = base;
            }
            Expr::Name(name) => {
                names.push(name);
                names.reverse();
                return Some(names);
            }
            _ => return None,
        }
    }
}

/// The name a chain of members starts from.
fn anchor(expr: &Expr) -> &str {
    match expr {
        Expr::Member(base, _) | Expr::Index(base, _) => anchor(base),
        Expr::Name(name) => name,
        _ => "",
    }
}

/// A value of the structure above, as that structure writes it: `_parent.x`
/// is its `x`.
fn strip(expr: &Expr) -> Expr {
    match expr {
        Expr::Member(base, name) if matches!(**base, Expr::Name(_)) => Expr::Name(name.clone()),
        Expr::Member(base, name) => Expr::Member(Box::new(strip(base)), name.clone()),
        // Only an element with a constant for index is handed.
        Expr::Index(base, index) => Expr::Index(Box::new(strip(base)), index.clone()),
        other => other.clone(),
    }
}

/// Whether an expression is this member of the stream being read.
fn of_stream(expr: &Expr, member: &str) -> bool {
    matches!(expr, Expr::Member(base, name)
        if name == member && matches!(&**base, Expr::Name(io) if io == "_io"))
}

/// The first name, then each as a member of what comes before.
fn members(names: &[&str]) -> Expr {
    let member = |base, name: &&str| Expr::Member(Box::new(base), name.to_string());
    let first = Expr::Name(names[0].to_string());
    names[1..].iter().fold(first, member)
}

/// Whether names ask a structure for something of its stream other than
/// what stays true once the structure is read.
fn past_its_stream(names: &[&str]) -> bool {
    let stream = names.iter().position(|name| *name == "_io");
    stream.is_some_and(|at| !matches!(names[at + 1..], ["size" | START | END]))
}

/// Whether every element a value needs is there, as a value itself.
fn there(value: Expr) -> Expr {
    Expr::Member(Box::new(value), THERE.into())
}

/// This member of a structure, or this name in the one being written.
fn named_in(of: Option<Expr>, name: &str) -> Expr {
    match of {
        Some(of) => Expr::Member(Box::new(of), name.into()),
        None => Expr::Name(name.into()),
    }
}

/// Whether an array is named by names and constants alone: the structure
/// that has it can then name its elements by itself.
fn handed_whole(expr: &Expr) -> bool {
    match expr {
        Expr::Name(_) => true,
        Expr::Member(base, _) => handed_whole(base),
        Expr::Index(base, index) => matches!(**index, Expr::Int(_)) && handed_whole(base),
        _ => false,
    }
}

/// Whether an index is that of the element before the one being read.
fn is_before(index: &Expr) -> bool {
    matches!(index, Expr::Binary(BinOp::Sub, a, b)
        if matches!(&**a, Expr::Name(name) if name == "_index") && **b == Expr::Int(1))
}

/// This member of the stream of a structure.
fn of_io(of: Option<Expr>, name: &str) -> Expr {
    named_in(Some(named_in(of, "_io")), name)
}

/// Whether an expression has this name in it.
fn mentions(expr: &Expr, sought: &str) -> bool {
    let any = |items: &[Expr]| items.iter().any(|item| mentions(item, sought));
    match expr {
        Expr::Name(name) => name == sought,
        Expr::Member(base, _) | Expr::Cast(base, _) | Expr::Unary(_, base) => {
            mentions(base, sought)
        }
        Expr::Index(a, b) | Expr::Binary(_, a, b) => mentions(a, sought) || mentions(b, sought),
        Expr::Ternary(a, b, c) => [a, b, c].iter().any(|item| mentions(item, sought)),
        Expr::Call(base, _, args) => mentions(base, sought) || any(args),
        Expr::Array(items) => any(items),
        _ => false,
    }
}

/// Adds the rules that an operation calls.
fn calls(op: &Op, found: &mut Vec<usize>) {
    match op {
        Op::Seq(items) | Op::Choice(items) => items.iter().for_each(|item| calls(item, found)),
        Op::Many { body, .. }
        | Op::Times { body, .. }
        | Op::Sub { body, .. }
        | Op::At { body, .. }
        | Op::Field { body, .. }
        | Op::Ahead(body)
        | Op::Not(body)
        | Op::Also(body) => calls(body, found),
        Op::Switch { cases, default, .. } => {
            cases.iter().for_each(|case| calls(&case.body, found));
            default.iter().for_each(|body| calls(body, found));
        }
        Op::Call { rule, .. } => found.push(*rule),
        Op::Lit(_)
        | Op::Byte(_)
        | Op::Run { .. }
        | Op::Prim { .. }
        | Op::Skip(_)
        | Op::Let { .. }
        | Op::Check(_)
        | Op::End => {}
    }
}

/// Whether a number depends on where it is worked out.
fn reads_here(value: &Num) -> bool {
    match value {
        Num::Pos | Num::Left | Num::Peek(_) => true,
        Num::Bin(_, a, b) => reads_here(a) || reads_here(b),
        Num::Const(_) | Num::Slot(_) => false,
    }
}

/// Whether a number depends on how much of the view is left.
fn reads_left(value: &Num) -> bool {
    match value {
        Num::Left => true,
        Num::Bin(_, a, b) => reads_left(a) || reads_left(b),
        _ => false,
    }
}

/// Whether a number changes as the plan reads on in the same view: it
/// depends on the position, other than for where the view ends.
fn moves(value: &Num) -> bool {
    match value {
        Num::Pos | Num::Left | Num::Peek(_) => true,
        Num::Bin(NumOp::Add, a, b) if (&**a, &**b) == (&Num::Pos, &Num::Left) => false,
        Num::Bin(_, a, b) => moves(a) || moves(b),
        Num::Const(_) | Num::Slot(_) => false,
    }
}

/// Whether what an operation works out where it stands is such a number.
fn moved(op: &Op) -> bool {
    match op {
        Op::Seq(items) => items.iter().any(moved),
        Op::Ahead(body) => moved(body),
        Op::Switch { on, cases, default } => {
            moves(on)
                || cases.iter().any(|case| moved(&case.body))
                || default.iter().any(|body| moved(body))
        }
        Op::Let { value, .. } | Op::Check(value) => moves(value),
        Op::At { pos, end, .. } => moves(pos) || moves(end),
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Both numbers of a place are guarded before it is gone to, and what is
    /// read there is guarded there.
    #[test]
    fn a_division_is_guarded_where_a_plan_reads_somewhere_else() {
        let mut op = at(slot(0) / slot(1), slot(2) % slot(3), skip(num(8) / slot(4)));
        guard(&mut op);
        let inside = Op::Seq(vec![check(slot(4).is_not(0)), skip(num(8) / slot(4))]);
        let expected = Op::Seq(vec![
            check(slot(1).is_not(0)),
            check(slot(3).is_not(0)),
            at(slot(0) / slot(1), slot(2) % slot(3), inside),
        ]);
        assert_eq!(op, expected);
    }
}
