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
//! (`_root._io`, `_parent._io`), that of a structure read before it
//! (`header._io`), or one of two by a condition. In its other keys `_io`
//! is still the stream of its type. With no position it is read where its
//! stream stands when it is first asked for, and the stream is left at its
//! end: before the field that asks for it, or after the sequence, when one
//! of the two is known (see `unplaced`). It is a field like another, that
//! holds what is found there ([`Field::instance`]). Two fields may cover
//! the same bytes: nothing is checked of that.
//!
//! Kaitai reads an instance when it is asked for. One that an expression
//! names where the sequence is read, or in an instance that is itself
//! asked for, must be there: a file in which it cannot be read does not
//! match. Any other is tried, and so is one that is named where nothing may
//! reach it, as in the side of a `?:` that is not taken (see `reached`): a
//! file in which it cannot be read is without it and matches all the same. The plan then finds, where the instance
//! would be, a field that covers no byte ([`Reading::LeftOut`]), which
//! says why as far as a plan can tell: what says where the instance is
//! could not be worked out, its position is not in its stream, or what is
//! there could not be read. [`Lowered::left_out`] lists them for a file.
//! An instance is left out whole, with all that was read of it. Whoever
//! names an instance that was left out is not there either: another
//! instance is left out too, and a field of the sequence is no match. A
//! rule keeps whether an instance was read only where something asks.
//!
//! One that nothing the file needs asks for is left out too where reading it
//! passes a bound of the run: it nests too deep, takes too many steps or
//! decodes too much (see `endless`). A file is an error for a bound only
//! when what it needs passes it.
//!
//! An instance that cannot be written as a plan is left out of every file
//! when no expression needs it, and [`Lowered::unread`] lists it. Which
//! ones can is found by trying: the plan is written with none but those
//! that are needed, then again with more of them as long as it can be
//! written. For each one that is left unread, [`Lowered::why_unread`]
//! keeps what was refused when it was added, alone, to those that are
//! read.
//!
//! The work of all this has a bound, counted in steps as the plan is
//! written (`work`): [`MAX_TRY`] for one try, [`MAX_WORK`] for a lowering.
//! A try that would pass it is refused as `work/more than ... steps`, as
//! one is that meets a construct no plan can say. A description can ask
//! in a few lines for a plan that takes a power of their number to write:
//! it is then refused by name, or its instance left unread, and not
//! worked on for as long as that takes.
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
//! until nothing more is asked for. What a type asks of a parameter that
//! is a structure, a stream or an array is taken the same way: see
//! `params`.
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
//! every element has one size known before anything is read, or is given a
//! size that no element changes, its place is computed. Otherwise the
//! elements before it are read again first. Two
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
//! A structure is handed what it asks for when it is read. What only its
//! instances ask for, and nothing names where sequences are read, Kaitai
//! works out once everything is read: a field that comes after the
//! structure, or the whole of the array it is in. The structure that
//! hands such a value reads itself ahead for it first, and an element
//! that is read again for another is read for what it gives alone: see
//! `later`.
//!
//! The span of a bit field is the bytes that hold its bits, so two bit
//! fields may share a byte, and its number is worked out from those bytes:
//! nine of them for 64 bits that do not start a byte. Kaitai keeps with a
//! stream the bits left of the byte that the last bit field took from: the
//! next bit field goes on from them, and what is read from whole bytes
//! drops them, only when it is read. How many bits of a byte the fields
//! before a bit field took is known here as long as no value decides it.
//! After a condition, a choice of types or a repetition it may be one of
//! several counts: a slot then says which, and the bit field is written
//! once for each. Until a byte is finished the plan stays at its start;
//! `_io.pos` is then after it and `_io.eof` does not hold, as in Kaitai.
//! The bits left go on from one structure to another in one stream: a type
//! that may start with them has a rule for each count of bits taken where
//! it starts, and gives back how many it left when a value decides it.
//!
//! Every round of a loop of a plan moves forward, and a bit field may not:
//! bit fields that are repeated are read several to a round, as many as it
//! takes to come back to the same place in a byte. Those that do not make
//! a round are written one by one, each after a check that it is there.
//! A repeated choice of types that has bit fields, and a structure that
//! starts or ends inside a byte, are read one to a round, and the slot says
//! from one round to the next how many bits are taken. An element of
//! repeated bits that an expression names is found in the bytes of the
//! array, by its place.
//!
//! A size (`header._sizeof`, `sizeof<header>`, `_sizeof` for the type an
//! expression stands in) is a number known before anything is read, as in
//! Kaitai: that of a type every field of which has a size of its own, each
//! counted whatever its `if` says. Anything else has no such size and is
//! refused.
//!
//! Bytes and strings are compared with constants
//! (`magic == "RIFF"`, a choice of types on a string). Every constant of
//! the library has a number, from 1 on. Where a field that is compared is
//! read, the plan looks at its bytes ahead and keeps the number of the
//! constant that the value of the field is, or 0, among those it is
//! compared with; the comparison is then one of numbers. That number is
//! passed on and given back as any other. The value is what Kaitai
//! compares: the bytes up to their terminator, or without their padding
//! when no terminator is found. A constant string is compared by its bytes
//! in the encoding of the field: by each of the ways in which it is written
//! there, [`MAX_WRITINGS`] at most ([`crate::encoding`]).
//!
//! What else is asked of bytes or of a string is an integer: how long they
//! are, one of their bytes, the least or the greatest, the number that a
//! string writes. The module `strings` says how each is worked out where
//! the field is read, and what is refused. A string that an expression
//! makes (bytes read as text, a part of a string, a string reversed or
//! joined to a constant) is compared with constants as well: the same
//! module says from what. What else is asked of one, or of bytes that an
//! expression makes, is asked once the plan has made it, in a stream of
//! its own: the module `values` says how.
//!
//! A terminator is one byte, wherever it stands. The zero that ends a
//! string in UTF-16 or in UTF-32 is a whole code unit, two bytes or four,
//! as in Kaitai: it is looked for from the start of the string at every
//! multiple of that width, so the zero byte of a character is not one.
//!
//! A structure read up to a terminator, or in counted bytes that a
//! terminator or padding cuts, is read in the bytes of that value: they
//! are its stream, and it need not fill them.
//!
//! A field whose bytes are decoded before they are read (`process`) is
//! found in a stream of its own, once its bytes are found as those of any
//! field: the module `process` says how each is decoded, when Kaitai works
//! out what depends on the position, and what is refused. A function that
//! the description names and does not define is called by its name: the
//! module `functions` says what it is handed.
//!
//! A number seen as another number (`x.as<u4>`) keeps its value, and is no
//! match when the type cannot hold it, only where Kaitai looks for it. Eight
//! bytes hold every number of a plan: `.as<u8>` and `.as<s8>` keep the 64
//! bits and change how they are read, so a negative number seen as `u8` is
//! the number of the same 64 bits.
//!
//! A number of eight bytes without a sign (`u8`, `b64`) is compared,
//! divided and written as what it is, `2^63` and more included, and so is
//! what an expression makes of it: the module `unsigned` says how, from
//! what an expression may be worth.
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
//! ahead too, and no number is kept for it. What it says with a value that
//! is no constant is compared with the field once that is read.
//!
//! Nobody hands the first type its parameters: a description whose first
//! type has some is refused, by that name ([`NEEDS_VALUES`]), until each is
//! given a value from outside ([`Given`]). The value is then a constant of
//! the plan ([`lower_given`]).
//!
//! Text is what Kaitai cannot say (`text`): the longest run of a class of
//! bytes, the first alternative that reads, what is read ahead or must not
//! be there, and as many of a field as read. Each is an operation of a
//! plan. What fails leaves the position and the fields as they were, and
//! the next alternative or the end of the rounds follows. A round that
//! reads and does not move forward ends the rounds as one that fails does,
//! and is not counted: what is known of the last element is what the last
//! round that counts left. An alternative that has a name is a field of
//! that name, inside the field of its choice. Nothing read ahead is a
//! field. The length of a run (`spaces.length`) is a number, and so is a
//! value of a structure that is read ahead (`next.spaces.length`).
//!
//! In a type that is text, a piece without a name is no field of the plan,
//! and what it holds that has a name is a field of the structure around
//! it. A type is text when its sequence reads nothing but text, fixed
//! bytes and types that are text, and text is found in it or in a type it
//! names: nothing that Kaitai's grammar says is one. A field that holds no
//! name at all is read as text, not as a structure ([`Reading::Text`]).
//! A piece that the description says the worth of ([`Meaning`]) is one
//! field, with a name or without, whatever it is made of
//! ([`Reading::Means`]). So is a type that a function reads, of which
//! nothing says what it holds ([`Reading::Opaque`]). How a structure of text
//! is given then is worked out once everything is written
//! ([`Lowered::gathered`]): see `meanings`.
//!
//! A composite is a description used by its hash, which may be given
//! types as well as values (`composite`). Each distinct list of types that
//! a composite is given is a use: its types are written again as types of
//! their own, named after the composite and what it is given
//! (`list<u4be>`), with their rules and their fields. The same composite
//! given the same types is one use wherever it is written, and its rules
//! are called again. What is given is settled where the use is written,
//! before anything is read: a number with the byte order of the type that
//! writes the use, a type by what its name means there, with arguments
//! that are constants, another composite as the use it is, a type
//! parameter as what the use around was itself given. A composite takes
//! nothing else from the structure around it: `_parent` is refused in its
//! first type, and it starts at a whole byte. In a type that is given,
//! `_parent` is the use that reads it. Every use is found before the
//! first rule is written: composites are given to one another no more
//! than [`MAX_GIVEN_DEPTH`] deep in a field, a library has no more than
//! [`MAX_USES`] uses, and what is past either is refused by name. No
//! expression names what a composite holds yet, nor its size.
//!
//! Where the plan and Kaitai differ:
//!
//! - Numbers are 64 bits wide and wrap. What is worked out from a number
//!   of eight bytes without a sign is looked at in 128 bits, and is no
//!   match where it is divided, or made a float, and 64 bits do not hold
//!   it. A result that no such number has a part in is a number with a
//!   sign: the product of two of four bytes compares as negative from
//!   `2^63` on.
//! - Rounds without end are an error, where Kaitai goes on for ever: an
//!   element that is empty, and leaves the condition that ends them as it is.
//! - A division or a remainder by zero is no match, as Kaitai stops there
//!   with an error: only where Kaitai works it out, so not in the side of a
//!   `?:`, an `and` or an `or` that it leaves alone. In a value that a
//!   structure gives back or is handed from above, which Kaitai works out
//!   only if it is used, a second number says that the divisor was zero,
//!   and whoever uses the value fails then.
//! - An instance whose `if` says no is nothing: it is equal to no value, a
//!   condition that does not hold, and what is made of it is no match (see
//!   `absent`). It is asked for again the next time, as Kaitai keeps nothing
//!   of it.
//! - A field that was not read, under a condition that did not hold, is 0
//!   where it is named. Bytes or a string that were not read are equal to no
//!   constant. An array that was not read has no elements. What is made of a
//!   member of a structure that was not read is no match (see `absent`); the
//!   structure can be handed to another one all the same.
//! - Kaitai reads an instance when it is asked for, and a plan tries them
//!   all: a file is read no further for it, and what cannot be read is
//!   left out. One under an `if` that does not hold is not read.
//! - An instance that depends on where the stream is when it is first asked
//!   for has the value it has in Kaitai, or is refused by name: where it is
//!   read and a field that may not reach it names it first, for the fields
//!   that follow (see `reached`), and where another structure asks for it
//!   once the stream moved (see `wandering`).
//! - A value handed to a structure, or given back by one, is worked out
//!   whether it is used or not. Where it names an instance that was left
//!   out, it is whoever uses it that is not there.
//! - Once a byte that bit fields left unfinished is passed, a plan does
//!   not know that bits were left. Kaitai does until the next read, and
//!   says until then that its stream is not at its end. A structure, an
//!   element of a repeated field or a field that always reads whole
//!   bytes, when it asks for `_io.eof` before it reads anything, is told
//!   yes where Kaitai says no, if that byte was the last of the stream.
//! - Kaitai goes to an instance when an expression first names it, and its
//!   stream then forgets the byte it had not finished. A plan reads the
//!   instance before the field that names it, and passes that byte where
//!   the instance is first named and reached (see `forgets`). Whether
//!   another structure named it before is told from one to the other (see
//!   `asked_before`). Where that is not known, the description is refused.
//! - A structure that an instance puts inside itself, as a list whose last
//!   element points back at its first, is read once: the instance is the
//!   structure that is being read ([`Reading::Same`]), found by its type,
//!   its place, its size and what it is handed (see `again`). Kaitai reads
//!   it again each time it is asked for, and finds the same.

mod absent;
mod added;
mod again;
mod any;
mod array_values;
mod arrays;
mod asked_before;
mod asked_next;
mod at_last;
mod awaited;
mod bits;
mod by_run;
mod bytes;
mod carried;
mod cases;
mod casts;
mod characters;
mod choices;
mod columns;
mod compared;
mod composites;
mod constants;
mod divisions;
mod elements;
mod endless;
mod far_lists;
mod fields;
mod first_asked;
mod float_lists;
mod floats;
mod forgets;
mod functions;
mod given;
mod handed_arrays;
mod handed_later;
mod holders;
mod in_turn;
mod index_of;
mod instances;
mod items;
mod joined;
mod keys;
mod later;
mod left_first;
mod left_out;
mod lists;
mod lists_compared;
mod lists_handed;
mod made;
mod meanings;
mod moved;
mod names;
mod not_called;
mod noted;
mod numbers;
mod of_each_type;
mod once;
mod opaque;
mod order;
mod params;
mod parents;
mod passed_over;
mod paths;
mod process;
mod reached;
mod reached_by;
mod read_inside;
mod refusals;
mod roots;
mod rules;
mod same_stream;
mod scope;
mod shared;
mod shifts;
mod sides;
mod simpler;
mod sized;
mod sizes;
mod skipped;
mod stands_inside;
pub mod stored;
mod streams;
mod streams_around;
mod strings;
mod structures;
mod text;
mod tighten;
pub(crate) mod trees;
mod turns;
mod under_if;
mod unplaced;
mod unsigned;
mod until;
mod valid;
mod values;
mod wandering;
mod went_on;
mod which_copy;
mod work;
mod worth;

use crate::encoding::Charset;
use serde::{Deserialize, Serialize};
use std::cell::{OnceCell, RefCell};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::fmt;

pub use any::{MAX_COPIES, MAX_PASSES};
pub use arrays::MAX_AGAIN;
pub(crate) use bytes::{cut, ender_width};
pub use compared::MAX_PIECES;
pub use composites::{MAX_GIVEN_DEPTH, MAX_USES};
pub use constants::MAX_WRITINGS;
pub(crate) use first_asked::kept_so_far;
pub(crate) use floats::reads_float;
pub use given::{Given, Misfit, Unfit, Value};
pub use made::MAX_CUTS;
pub use meanings::Gathered;
pub use params::MAX_NAMES;
pub(crate) use reached::{asked_anew, names_one, says_where};
pub use rules::MAX_KEPT;
pub use shared::MAX_SHARED;
pub(crate) use sizes::{OfTypes, Sizes, bytes_for};
pub use work::{MAX_TRY, MAX_WORK};

use crate::expr::Expr;
use crate::model::tree::Tree;
use crate::model::{Library, Meaning, Path, Type};
use crate::plan::build::call_into;
use crate::plan::{Plan, Rule};
use crate::prim::Order;

pub(crate) use added::{is_added, stands_for};
use constants::Fixed;
use lists_handed::DROPPED;
use refusals::{NOT_YET, OF_A_PARAMETER, SO_FAR};
use simpler::simpler;
use work::out_of_work;

pub use left_out::{LeftOut, Unexplained};

/// How many times everything is written again before giving up. Each time
/// brings at least one more value to keep or to pass on.
const PASSES: usize = 64;

/// A plan, what its fields are, and what it leaves aside.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Lowered {
    pub plan: Plan,
    /// What each field of the plan is, in the order of [`Plan::fields`].
    pub fields: Vec<Field>,
    /// The names that integers may have: each list is the values of one
    /// enum, with the name of each.
    pub enums: Vec<Vec<(i64, String)>>,
    /// Instances read at a position that the plan does not read,
    /// `type/instance`, sorted: they cannot be written as a plan yet. They
    /// are in the data of no file. Those that one file is without are
    /// another thing: see [`Lowered::left_out`].
    pub unread: Vec<String>,
    /// Why each instance of `unread` is not read, in the same order: every
    /// construct that was refused when the plan was written with the
    /// instances read so far and that one more. A refusal is found where
    /// its construct is, which need not be in the instance: in a type
    /// that the instance reads, or in a rule that has one value too many
    /// to keep once the instance is read with the others. An instance set
    /// aside because it needs another one that cannot be written has the
    /// refusals of that other, found in that other.
    pub why_unread: Vec<Vec<Unsupported>>,
    /// The structures of text whose fields are not given one by one, each
    /// as the field that it is, or `None` for the first.
    pub gathered: BTreeMap<Option<u32>, Gathered>,
}

/// What a field of a plan is.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Field {
    /// Its name in the structure that holds it. It is empty for a piece of
    /// text that has none and is worth something ([`Reading::Means`]).
    pub name: String,
    pub reading: Reading,
    /// The names of its values, as an index into [`Lowered::enums`].
    pub names: Option<usize>,
    /// For an instance, its place among those of its type. The bytes of one
    /// that is read at a position may be anywhere in the input: they need
    /// not be among those of the structure that holds it.
    pub instance: Option<usize>,
    /// Whether its bytes are said to be explained by nothing
    /// ([`What::Opaque`]): see [`Lowered::unexplained`].
    pub unexplained: bool,
}

/// How the bytes of a field are read.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Reading {
    /// A structure: it holds the fields found inside it.
    Structure,
    /// A repeated field: its elements are the fields found inside it.
    Array,
    /// An array of numbers of one type, found as one field, however many there
    /// are: they follow one another in its bytes. `each` is what each would be
    /// as a field of its own, which no run finds.
    Column {
        of: crate::prim::Prim,
        each: u32,
    },
    /// What a function read of a type that the description names and does
    /// not define. It holds one field, [`Reading::Found`]: what it is.
    Opaque,
    /// What was found of a type that the description does not define: its
    /// bytes are those of a [`Found`](crate::found::Found), as
    /// [`Item::of`](crate::found::Item::of) reads them. It is only in a
    /// field that is [`Reading::Opaque`], and is no field of the data by
    /// itself.
    Found,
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
        encoding: Option<Charset>,
        cut: Cut,
    },
    /// Text that is worth what the description says: the fields found
    /// inside it are the pieces of a text that stand for something else,
    /// or the values of a list or of a map.
    Means(Meaning),
    /// An instance that would read a structure that is being read around it:
    /// it is that structure, and reads nothing. Its bytes were made and are
    /// the number of the structure, on four bytes, the lowest first: the
    /// place of its field among those of the run, from 1 on, or 0 for the
    /// first structure. In the data it is the way to that structure, as a
    /// computed instance that names one is.
    Same,
    /// No bytes: a computed instance that the plan itself works out
    /// ([`Op::Worth`](crate::plan::Op::Worth)). Its span starts at the number
    /// that it is. Where there is none, only the description says what the
    /// instance is worth.
    Worth(Worth),
    /// No bytes: the mark that an instance read at a position was left
    /// out of this file, and why. It holds nothing and is not in the data.
    LeftOut(Missing),
}

/// What the 64 bits of a number that a plan works out are.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Worth {
    /// An integer with a sign.
    Int,
    /// A float of eight bytes.
    Float,
    /// A truth: no when it is zero.
    Bool,
}

/// Why an instance read at a position is not in the data of a file.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Missing {
    /// Where it is, or whether it is read, could not be worked out: what
    /// says so needs something that is not there.
    Unplaced,
    /// Its position is not in its stream.
    Outside,
    /// Its position is in its stream, and what is there could not be read
    /// as the description says: bytes that are not those it must be, a
    /// length past the end, a structure that does not match, or a length
    /// that could not be worked out.
    NoMatch,
    /// Reading it goes deeper than a run does
    /// ([`MAX_DEPTH`](crate::plan::MAX_DEPTH)).
    TooDeep,
    /// Reading it takes more steps than there are for all that is tried in
    /// the file, or came after what took them.
    TooLong,
    /// Reading it decodes or makes more bytes than there is room for, for
    /// all that is tried in the file.
    TooMuch,
    /// What reads a type that the description does not define gave up: it
    /// met a bound of its own. Or a function is handed a structure that
    /// computes something from what is not read yet.
    GaveUp,
}

/// What is taken off the end of the bytes of a field to get its value. The
/// terminator is looked for first, as Kaitai does: the value ends at the
/// first one. The padding is taken off only when there is none.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Cut {
    /// Bytes of this value at the end are padding, when no terminator ends
    /// the value.
    pub pad: Option<u8>,
    /// The value ends at the first terminator.
    pub terminator: Option<Ender>,
}

/// A terminator inside the bytes of a field.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Ender {
    /// The byte it is made of.
    pub byte: u8,
    /// How many of them make it: one, or as many as a code unit has for
    /// the zero that ends a string in UTF-16 or in UTF-32. It is looked
    /// for at every multiple of that many bytes from the start of the
    /// field.
    pub width: u8,
    /// Whether it is part of the value.
    pub included: bool,
}

/// A construct that cannot be written as a plan yet.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct Unsupported {
    /// The type, and the field when there is one: `png::chunk/len`.
    pub at: String,
    /// What it is, as `group/label`.
    pub construct: String,
}

/// The construct of a first type that has parameters: a plan of it needs a
/// value for each ([`Given`]), and [`lower`] has none. It is no construct
/// that a plan cannot say.
pub const NEEDS_VALUES: &str = "type/parameters on the first type";

impl fmt::Display for Unsupported {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}", self.at, self.construct)
    }
}

/// The plan that reads the first description of the library, or every
/// construct that cannot be written as a plan yet, sorted.
pub fn lower(library: &Library) -> Result<Lowered, Vec<Unsupported>> {
    lower_counted(library).0
}

/// What [`lower`] gives, with the steps it took, all its tries together:
/// [`MAX_WORK`] at most. Writing the plan again with the numbers that it
/// records is not among them: it takes those of two tries at most.
pub fn lower_counted(library: &Library) -> (Result<Lowered, Vec<Unsupported>>, usize) {
    // The steps that the tries may still take, all together.
    let mut work = MAX_WORK;
    let again = None;
    let lowered = lower_within(Source { library, again }, &mut work);
    (lowered, MAX_WORK - work)
}

/// As [`lower`], for a library whose first type has a value for each of its
/// parameters.
pub fn lower_given(given: &Given) -> Result<Lowered, Vec<Unsupported>> {
    let source = Source {
        library: given.library(),
        again: given.again(),
    };
    lower_within(source, &mut { MAX_WORK })
}

/// What is lowered.
#[derive(Clone, Copy)]
struct Source<'a> {
    library: &'a Library,
    /// The first type as its own description reads it again, when that is
    /// not the type the library has: see `given`.
    again: Option<&'a Type>,
}

/// What is lowered in the place of what was given, its types written another
/// way.
#[derive(Clone)]
struct Rewritten {
    library: Library,
    again: Option<Type>,
}

impl Rewritten {
    /// The same, to be written another way.
    fn of(source: Source) -> Rewritten {
        Rewritten {
            library: source.library.clone(),
            again: source.again.cloned(),
        }
    }

    fn source(&self) -> Source<'_> {
        Source {
            library: &self.library,
            again: self.again.as_ref(),
        }
    }

    /// Goes through the types, each with its place in the order that the
    /// lowering and the tree of a library give them. The first type of all as
    /// its own description reads it again has none.
    fn each_type(&mut self, on: &mut dyn FnMut(Option<usize>, &mut Type)) {
        let mut place = 0;
        for root in &mut self.library.roots {
            let mut todo = vec![root];
            while let Some(ty) = todo.pop() {
                on(Some(place), ty);
                place += 1;
                todo.extend(ty.types.iter_mut().rev());
            }
        }
        if let Some(again) = &mut self.again {
            on(None, again);
        }
    }
}

/// [`lower`], within these steps: they are left with as many fewer.
fn lower_within(source: Source, work: &mut usize) -> Result<Lowered, Vec<Unsupported>> {
    // What is said of the trees of syntaxes is read by what answers it.
    let spoken = trees::spoken_in(source)?;
    let source = spoken.as_ref().map_or(source, Rewritten::source);
    let written = simpler(source);
    let source = written.as_ref().map_or(source, Rewritten::source);
    let handed = any::settled(source, work);
    let source = handed.as_ref().map_or(source, Rewritten::source);
    // More is known of a parameter that is no longer of any type.
    let written = handed.as_ref().and_then(|_| simpler(source));
    let source = written.as_ref().map_or(source, Rewritten::source);
    let named = streams_around::named_from_within(source);
    let source = named.as_ref().map_or(source, Rewritten::source);
    let absent = absent::written_out(source);
    let source = absent.as_ref().map_or(source, Rewritten::source);
    let as_it_is = tried(source, work);
    let refused = match &as_it_is {
        Ok(lowered) => lowered.why_unread.concat(),
        Err(refused) => refused.clone(),
    };
    if !refused.iter().any(|one| one.construct == OF_A_PARAMETER) {
        return as_it_is;
    }
    // A type that is handed several kinds of list may be read as several.
    let apart = any::by_list(source, work).and_then(|one| tried(one.source(), work).ok());
    let unread = |lowered: &Lowered| {
        let named = lowered.unread.iter().map(|name| any::as_one(name));
        named.collect::<BTreeSet<_>>().len()
    };
    match (apart, &as_it_is) {
        (Some(apart), Ok(lowered)) if unread(&apart) >= unread(lowered) => as_it_is,
        (Some(apart), _) => Ok(apart),
        (None, _) => as_it_is,
    }
}

/// The plan of a library that is written as it is to be read, within these
/// steps.
fn tried(source: Source, work: &mut usize) -> Result<Lowered, Vec<Unsupported>> {
    if let Some((lowered, steps)) = at_once(source) {
        *work = work.saturating_sub(steps);
        return Ok(lowered);
    }
    let mut chosen = Chosen::default();
    // The instances that are left out, each with what was refused when it
    // was added alone to those that are read.
    let mut out: BTreeMap<(usize, usize), Vec<Unsupported>> = BTreeMap::new();
    // What is refused for a field that is not read yet, when a structure that
    // computes a value from it is read, may be read when the value is asked
    // for: the library with such values written there, made once.
    let awaited = OnceCell::new();
    // So may a structure that a function is handed before it is read, by who
    // hands it, and an instance that another structure asks for, in that one.
    // The same of one that depends on when what is read asks for it first.
    let (handed_later, read_inside) = (OnceCell::new(), OnceCell::new());
    let shared = OnceCell::new();
    type Made = OnceCell<Option<Rewritten>>;
    type Way<'a> = (&'a [&'a str], &'a Made, fn(Source) -> Option<Rewritten>);
    let ways: [Way; 4] = [
        (&[NOT_YET], &awaited, awaited::written_out),
        (
            &[SO_FAR, wandering::ELSEWHERE],
            &shared,
            shared::written_out,
        ),
        (&[DROPPED], &handed_later, handed_later::read_again),
        (
            &[unplaced::ELSEWHERE],
            &read_inside,
            read_inside::read_inside,
        ),
    ];
    let written_out = |refused: &[Unsupported]| {
        ways.iter().find_map(|(constructs, made, write)| {
            let mut refused = refused.iter();
            let any = refused.any(|one| constructs.contains(&&*one.construct));
            let written = any.then(|| made.get_or_init(|| write(source)))?;
            written.as_ref().map(Rewritten::source)
        })
    };
    let mut now = source;
    let first = settle(now, &chosen, work).or_else(|refused| {
        now = written_out(&refused).ok_or_else(|| refused.clone())?;
        settle(now, &chosen, work).map_err(|_| refused)
    });
    let (mut lowered, mut aside) = first?;
    // Each instance is kept or left out once. One that is kept may bring
    // types whose own instances are then to be tried. They are tried
    // together, and by halves where that fails.
    loop {
        let untried = |one: &&(usize, usize)| !out.contains_key(*one);
        let left: Vec<_> = aside.names.keys().filter(untried).copied().collect();
        if left.is_empty() && !aside.spoilt.is_empty() {
            // Everything is tried again without them, but for what is known
            // not to be read.
            chosen.read.clear();
            chosen.barred.append(&mut aside.spoilt);
            (lowered, aside) = settle(now, &chosen, work)?;
            continue;
        }
        if left.is_empty() {
            (lowered, aside) = worth::recorded(now, &chosen, (lowered, aside));
            // What is left unread, sorted by name, each with its refusals.
            let why = |(one, name)| (name, out.remove(&one).unwrap_or_default());
            let names = aside.names.into_iter();
            let mut unread: Vec<(String, Vec<Unsupported>)> = names.map(why).collect();
            unread.sort();
            (lowered.unread, lowered.why_unread) = unread.into_iter().unzip();
            return Ok(lowered);
        }
        let mut groups = vec![&left[..]];
        while let Some(group) = groups.pop() {
            let mut more = chosen.clone();
            more.read.extend(group);
            match settle(now, &more, work) {
                Ok(found) => ((lowered, aside), chosen) = (found, more),
                Err(refused) if group.len() == 1 => {
                    let other = written_out(&refused);
                    let found =
                        other.and_then(|other| Some((other, settle(other, &more, work).ok()?)));
                    match found {
                        Some((other, found)) => {
                            (now, (lowered, aside), chosen) = (other, found, more)
                        }
                        None => drop(out.insert(group[0], refused)),
                    }
                }
                Err(_) => {
                    let (first, second) = group.split_at(group.len() / 2);
                    groups.extend([second, first]);
                }
            }
        }
    }
}

/// The plan that reads every instance, when nothing is refused, with the
/// steps that all that is in it took to learn: most descriptions are written
/// in this one try, where those that leave an instance out take several. A
/// try that is refused here is one more than they are given.
fn at_once(source: Source) -> Option<(Lowered, usize)> {
    let mut without = Instances::new();
    let mut steps = 0;
    for _ in 0..2 {
        let mut lowerer = reading_all(source)?;
        steps = MAX_TRY - lowerer.left;
        // What was learnt holds: only the numbers are to be added.
        lowerer.records_from_here(without);
        if lowerer.reads_all() && lowerer.worths.fit() {
            return Some((whole(lowerer)?, steps));
        }
        without = lowerer.worths_too_many();
    }
    Some((whole(reading_all(source)?)?, steps))
}

/// Every rule as it is once all is learnt, with every instance that is met.
fn reading_all(source: Source) -> Option<Lowerer> {
    let mut lowerer = Lowerer::new(source);
    lowerer.left = MAX_TRY;
    lowerer.reads_all().then_some(lowerer)
}

/// The plan of these rules, when it leaves nothing out.
fn whole(mut lowerer: Lowerer) -> Option<Lowered> {
    lowerer.look_over();
    let spoilt = lowerer.spoilt();
    if lowerer.is_stopped() {
        return None;
    }
    let (lowered, aside) = lowerer.finish(spoilt).ok()?;
    let all = aside.names.is_empty() && aside.spoilt.is_empty();
    all.then_some(lowered)
}

/// Instances, each as a type and its place among the instances of the type.
type Instances = BTreeSet<(usize, usize)>;

/// Instances that are not to be read, each with what it is refused as.
type Barred = BTreeMap<(usize, usize), &'static str>;

/// What a try is asked for.
#[derive(Clone, Default)]
struct Chosen {
    /// The instances that it reads beside those that expressions need.
    read: Instances,
    /// Those that it does not read once everything is.
    barred: Barred,
}

/// The instances that a plan leaves aside.
struct Aside {
    /// Each with its name: `type/instance`.
    names: BTreeMap<(usize, usize), String>,
    /// Those that it does not, and that are not where it reads them when one
    /// that it does is left out for good.
    spoilt: Barred,
}

/// The plan that reads these instances and those that expressions need, with
/// the instances it leaves aside. Its `unread` is empty: [`lower`] writes it
/// once every instance was tried.
///
/// It is one try: it takes [`MAX_TRY`] steps at most, or what is left of
/// `work` when that is less, and `work` is left with as many fewer.
fn settle(
    source: Source,
    chosen: &Chosen,
    work: &mut usize,
) -> Result<(Lowered, Aside), Vec<Unsupported>> {
    let (lowerer, spoilt) = settled(source, chosen, work, worth::Known::default())?;
    lowerer.finish(spoilt)
}

/// The same, before it is known whether something is refused, with the
/// instances that are spoilt ([`Aside`]). The plan records the numbers that
/// these say.
fn settled<'a>(
    source: Source<'a>,
    chosen: &Chosen,
    work: &mut usize,
    worths: worth::Known<'a>,
) -> Result<(Lowerer<'a>, Barred), Vec<Unsupported>> {
    let granted = MAX_TRY.min(*work);
    if granted == 0 {
        let at = source.library.roots.first().map_or("", |root| &root.id);
        return Err(vec![out_of_work(at, granted)]);
    }
    let mut lowerer = Lowerer::new(source);
    lowerer.worths = worths;
    let Some(&root) = lowerer.roots.first() else {
        return Err(vec![unsupported("", "library/no description")]);
    };
    lowerer.left = granted;
    let mut settled = lowerer.passes(root, chosen);
    // What is refused may be lifted by writing the elements of some arrays
    // down: all is then learnt again, with those written down. Each time adds
    // one array at least, within the steps of the try.
    while settled
        && !lowerer.is_stopped()
        && let Some(arrays) = lowerer.written_otherwise()
    {
        let (left, worths) = (lowerer.left, lowerer.worths.again());
        lowerer = Lowerer::new(source);
        (lowerer.left, lowerer.worths) = (left, worths);
        lowerer.write_down(arrays);
        settled = lowerer.passes(root, chosen);
    }
    let spoilt = lowerer.spoilt();
    *work -= granted - lowerer.left;
    if let Some(at) = &lowerer.stopped {
        return Err(vec![out_of_work(at, granted)]);
    }
    if settled {
        return Ok((lowerer, spoilt));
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

/// A type, the byte order it is read in when a caller decides it, and the
/// place in a byte it is read from when that is not a whole one.
type Key = (usize, Option<Order>, bits::Entered);

/// A value asked of a structure: the type of the structure, and the value as
/// that type writes it.
type Asked = (usize, Expr);

/// A rule that reads an element of an array again: that rule, the rule of
/// the element, the array, as a type and the place of the field in it, and
/// where that is written.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord)]
struct ReadAgain {
    reader: usize,
    element: usize,
    array: (usize, usize),
    at: String,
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

struct Lowerer<'a> {
    library: &'a Library,
    nodes: Vec<Node<'a>>,
    /// The root type of each description.
    roots: Vec<usize>,
    /// The descriptions that the first one brings in: each knows them all.
    loaded: Vec<usize>,
    /// The same as it is read from inside its description, when it is.
    inside: Vec<Option<usize>>,
    /// The type that `_parent` is in each type, when it is of one type.
    above: Vec<Option<usize>>,
    /// How many places read each type: see `holders`.
    readers: Vec<usize>,
    /// The types that stand for those that descriptions name and do not
    /// define, by the whole name: see `opaque`.
    opaque: BTreeMap<Path, usize>,
    /// What the parameters are that declare no type, by the type that has
    /// them and their place in it: those that are handed bytes or a string.
    texts_handed: BTreeMap<(usize, usize), values::Sort>,
    /// How many elements the lists have that types are handed, by the type
    /// and the place of the parameter, when that is known.
    lists_handed: BTreeMap<(usize, usize), usize>,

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
    /// What each field is asked of the bytes or the string it reads.
    measures: strings::Measures,
    /// Instances that are read: those asked for from the start, and those
    /// that an expression needs.
    wanted: Instances,
    /// Instances that a file may be without, and of which something asks
    /// whether they were read: a slot says so.
    flagged: Instances,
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
    /// The instances that depend on where a stream is, and what asks for
    /// them from another structure.
    wandering: wandering::Wandering,
    /// The instances that may be nothing now and something later, by their
    /// names ([`reached::asked_anew`]).
    anew: HashSet<String>,
    /// The instances that are read when the run first asks for them.
    by_run: by_run::ByRun,
    /// What fields ask of the structures they read, right where these end.
    at_last: at_last::AtLast,
    /// The fields that hand structures to functions, and where these are not
    /// called.
    not_called: not_called::NotCalled,
    /// Where instances go to places of streams that others ask about.
    gone_to: stands_inside::Inside,
    changed: bool,
    /// The steps this try may still take, and where it stood when it had
    /// none left: see `work`.
    left: usize,
    stopped: Option<String>,
    /// How many numbers the expressions inside the one being written were
    /// written as, so far.
    written: usize,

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
    /// Where each enum is in that list, by its address in the library, and
    /// by whether the numbers it names are of eight bytes without a sign
    /// where its names are not the same for these.
    enum_ids: HashMap<(usize, bool), usize>,
    refused: BTreeSet<Unsupported>,
    /// Instances that are not read.
    aside: Instances,
    /// What is known of those that are read once everything is.
    late: left_first::Late,
    /// The rules that read an element again: see [`ReadAgain`].
    again: BTreeSet<ReadAgain>,
    /// How many casts were written that may be no match.
    casts: usize,
    /// What is kept while text is written.
    texts: text::Texts,
    /// The composites of the library, and their uses.
    composites: composites::Composites,
    /// What is asked for later than it is handed.
    later: later::Later,
    /// What is known of the arrays whose elements are written down.
    noted: noted::Noted,
    /// What is known of floats.
    floats: floats::Floats,
    /// What is known of numbers of eight bytes without a sign.
    unsigned: unsigned::Unsigned,
    /// What is known of the instances with no position.
    unplaced: unplaced::Unplaced<'a>,
    /// The types whose stream may not be that of a structure above.
    others: OnceCell<same_stream::Others>,
    /// What is known of how types start and end in a byte.
    bits: bits::Known,
    /// What is known of the instances that have a stream forget a byte.
    forgets: forgets::Known,
    /// The computed instances that change while an array of their type is
    /// read, by the type and the place of the array.
    changing: RefCell<HashMap<(usize, usize), first_asked::Changing<'a>>>,
    /// What is known of the numbers that the plan records.
    worths: worth::Known<'a>,
    /// How the structures of text are given: see `meanings`.
    gathered: BTreeMap<Option<u32>, Gathered>,
}

impl<'a> Lowerer<'a> {
    fn new(source: Source<'a>) -> Lowerer<'a> {
        let library = source.library;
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
        // Then the types that nothing defines, in the places that
        // [`Tree::with_opaque`] gives them.
        let mut opaque = BTreeMap::new();
        if library.roots.iter().any(|root| root.opaque_types) {
            let tree = Tree::with_opaque(library);
            for at in nodes.len()..tree.nodes().len() {
                let name = tree.opaque(at).expect("after those that are defined");
                nodes.push(Node {
                    ty: tree.nodes()[at].ty,
                    parent: None,
                    file: 0,
                    path: name.join("::"),
                    children: Vec::new(),
                });
                opaque.insert(name.clone(), at);
            }
        }
        let wandering = wandering::Wandering::of(&nodes);
        let anew = reached::asked_anew(nodes.iter().map(|node| node.ty));
        let mut lowerer = Lowerer {
            library,
            nodes,
            roots,
            opaque,
            loaded: library.loaded(),
            inside: Vec::new(),
            above: Vec::new(),
            readers: Vec::new(),
            texts_handed: BTreeMap::new(),
            lists_handed: BTreeMap::new(),
            kept: BTreeSet::new(),
            needs: HashMap::new(),
            gives: HashMap::new(),
            asked: HashMap::new(),
            constants: Vec::new(),
            compared: HashMap::new(),
            among: HashMap::new(),
            measures: strings::Measures::new(),
            wanted: Instances::new(),
            flagged: Instances::new(),
            placed: BTreeSet::new(),
            counted: BTreeSet::new(),
            doubtful: BTreeSet::new(),
            told_apart: BTreeSet::new(),
            anew,
            wandering,
            by_run: by_run::ByRun::new(),
            at_last: at_last::AtLast::default(),
            not_called: not_called::NotCalled::default(),
            gone_to: stands_inside::Inside::default(),
            changed: false,
            left: MAX_TRY,
            stopped: None,
            written: 0,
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
            late: left_first::Late::default(),
            again: BTreeSet::new(),
            casts: 0,
            texts: text::Texts::default(),
            composites: composites::Composites::default(),
            later: later::Later::default(),
            noted: noted::Noted::default(),
            floats: floats::Floats::default(),
            unsigned: unsigned::Unsigned::default(),
            unplaced: unplaced::Unplaced::default(),
            others: OnceCell::new(),
            bits: bits::Known::default(),
            forgets: forgets::Known::default(),
            changing: RefCell::default(),
            worths: worth::Known::default(),
            gathered: BTreeMap::new(),
        };
        // The types of every use of a composite are types like the others
        // from here on.
        lowerer.find_uses();
        lowerer.read_again(source.again);
        lowerer.above = lowerer.parents();
        lowerer.read_otherwise();
        lowerer.count_readers();
        lowerer.find_handed();
        lowerer.count_handed();
        lowerer
    }

    /// Writes every rule, with these instances, until nothing more is asked
    /// for. Says whether it came to that.
    fn passes(&mut self, root: usize, chosen: &Chosen) -> bool {
        self.wanted.clone_from(&chosen.read);
        self.late.barred.clone_from(&chosen.barred);
        let settled = (0..PASSES).any(|_| self.pass(root) || self.is_stopped());
        if settled && !self.is_stopped() {
            self.look_over();
        }
        settled
    }

    /// Writes every rule, with every instance that is met, until nothing
    /// more is asked for. Says whether it came to that with nothing refused.
    fn reads_all(&mut self) -> bool {
        let Some(&root) = self.roots.first() else {
            return false;
        };
        let settled = (0..PASSES).any(|_| {
            let settled = self.pass(root);
            let before = self.wanted.len();
            self.wanted.extend(&self.aside);
            settled && self.wanted.len() == before || self.is_stopped()
        });
        settled && !self.is_stopped() && self.refused.is_empty()
    }

    /// Writes every rule again. Says whether nothing more was asked for.
    fn pass(&mut self, root: usize) -> bool {
        self.changed = false;
        self.rules.clear();
        self.index.clear();
        self.fields.clear();
        self.shapes.clear();
        self.field_ids.clear();
        self.worths.ids.clear();
        self.enums.clear();
        self.enum_ids.clear();
        self.refused.clear();
        self.aside.clear();
        self.again.clear();
        self.later.again();
        self.noted.again();
        self.written_again();
        // Nobody calls the first type: nothing hands it what it takes.
        if !self.nodes[root].ty.params.is_empty() {
            let at = self.nodes[root].path.clone();
            self.refused.insert(unsupported(&at, NEEDS_VALUES));
        }
        let key = self.key(root, None, None);
        // A root that is given something is given where its stream starts:
        // a rule before it says so.
        let given = self.needs.get(&key).map_or(0, Vec::len);
        if given > 0 {
            self.rules.push(None);
        }
        let first = self.rule(key);
        while let Some((key, index)) = self.queue.pop() {
            self.rules[index] = Some(self.body(key));
            // A try that met its bound writes no more: it is given up.
            if self.is_stopped() {
                self.queue.clear();
                return false;
            }
        }
        if given > 0 {
            // What the first type gives back, it gives to itself.
            let gives = self.rules[first]
                .as_ref()
                .map_or(0, |rule| rule.gives.len());
            self.rules[0] = Some(Rule {
                name: self.nodes[root].path.clone(),
                params: 0,
                slots: 0,
                body: call_into(first, self.first_handed(key), vec![None; gives]),
                gives: Vec::new(),
            });
        }
        self.tell_between();
        self.tell_ahead();
        self.changed |= self.asked_otherwise(!self.changed);
        if !self.changed {
            self.tell_those_found();
        }
        !self.changed
    }

    /// What is said and refused once every rule is written.
    fn look_over(&mut self) {
        self.refuse_endless();
        self.refuse_ahead_inside();
        self.refuse_moving_notes();
        if self.refused.is_empty() {
            self.settle_text();
            self.gathered = self.gather();
            self.ask_what_is_read();
            self.leave_past_bounds();
            if self.refused.is_empty() && !self.is_stopped() {
                self.tighten();
                self.columns();
            }
        }
    }

    fn finish(self, spoilt: Barred) -> Result<(Lowered, Aside), Vec<Unsupported>> {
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
        let names = self.aside.iter().map(|one| (*one, named(one))).collect();
        let aside = Aside { names, spoilt };
        let lowered = Lowered {
            plan,
            fields: self.shapes,
            enums: self.enums,
            unread: Vec::new(),
            why_unread: Vec::new(),
            gathered: self.gathered,
        };
        Ok((lowered, aside))
    }
}
