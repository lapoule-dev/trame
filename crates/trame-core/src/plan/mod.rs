//! Plans: the form in which a structure runs.
//!
//! A plan is a small parsing program: rules made of operations over the
//! bytes of a view. It says how to recognise a layout and which byte ranges
//! are fields. Nothing in it is looked up by name: there are only slots,
//! numbers and rule indices. Structures of the language are lowered to
//! plans, and so are syntaxes such as JSON.
//!
//! Two engines run a plan and must agree on every input: [`run`], in plain
//! Rust, which is the reference, and the machine code that `trame-jit`
//! generates.
//!
//! What both engines implement:
//!
//! - An operation **matches**, moving the position forward, or **fails**.
//!   [`Op::Choice`], [`Op::Many`], [`Op::Ahead`] and [`Op::Not`] catch a
//!   failure: they put the position and the list of spans back as they
//!   were. Slots are not put back.
//! - A **view** is the range of bytes an operation may read. [`Op::Sub`]
//!   narrows it for its body. [`Op::At`] gives its body another one: it is
//!   the one operation that reads outside the view it is in.
//! - A **stream** is bytes that stand one after the other: the input, each
//!   buffer that [`Op::Decode`] fills with the bytes of its view once
//!   decoded, and each that [`Op::Make`] fills. A position is an
//!   **address**, and no two bytes of a run have the same: the input has
//!   the addresses from 0 to its length, the end included, and each stream
//!   starts one past the end of what came before it, in the order the run
//!   comes to them. So a span says by itself which stream its field is in,
//!   and a place of one stream is never taken for a place of another. A run
//!   keeps every stream it decoded or made, those of what failed later
//!   included: [`Parsed::streams`].
//! - **[`Op::At`] reads in any stream of the run**: the input, or one that
//!   was decoded or made before, whichever is being read where the
//!   operation stands. Its two addresses say which: the one they are both of, the end
//!   of the stream included. It fails when there is none, or when they are
//!   not in order: a view is never of two streams. The stream they are of
//!   is the one being read in its body, for all that it holds and all that
//!   it calls, and the run is back where it was once the body matched or
//!   failed. Going from one stream to another takes no step.
//! - **Bytes and strings are values as two numbers**: an address and a
//!   length, whether they were read, decoded or made. [`Op::Make`] makes
//!   bytes while the run goes on: it joins pieces, which are constant bytes,
//!   bytes of the run wherever they stand, one byte that is a number and
//!   numbers written in decimal ([`Piece`]); then it changes the whole, as
//!   often as it says: from an encoding to another, its characters in the
//!   other order, some of its characters ([`Change`]). The result is a new
//!   stream, and two slots take its address and its length. It reads
//!   nothing of its view and does not move. When there is nothing to do,
//!   as for one piece that is bytes of the run, the stream is made all the
//!   same. A made stream was decoded from no bytes: [`Stream::is_made`].
//! - Numbers are signed, 64 bits wide, and wrap. A length that is negative
//!   or larger than what is left of the view fails.
//! - A float is such a number: the 64 bits of a float of eight bytes. The
//!   operations of floats, [`NumOp::FAdd`] and those after it, read their
//!   numbers so, and what is not a number has one writing, [`NAN`]. A
//!   primitive that is a float of four bytes is kept as its 32 bits, as it
//!   is read: [`NumOp::FromSingle`] makes it a float of eight.
//! - A [`Op::Field`] records a span when it is entered, so spans come in the
//!   order of a walk from the root, parents first. Each says how many of
//!   the spans after it are inside it: the list is a tree.
//! - Spans may share bytes: [`Op::Also`] reads bytes that what follows it
//!   reads again, and keeps the fields found both times.
//! - A span inside another is a field found while the other was read: with
//!   [`Op::At`] its bytes may be anywhere else.
//! - A rule that matches gives numbers back to the rule that called it:
//!   [`Rule::gives`], worked out where the rule ends. The call keeps those
//!   it has a slot for.
//! - Rules may call each other, themselves included. Operations may nest
//!   [`MAX_DEPTH`] deep at run time, counting through calls: a call that
//!   would let its rule go deeper is an error, not a failure. A rule that
//!   keeps many numbers, or whose numbers nest deep, counts for deeper
//!   than its operations nest: [`Rule::depth`].
//! - A run takes **steps**, and gives up with an error when it is to take
//!   more than its bound: that of its caller, or [`most_steps`]. One step
//!   is a rule entered, the first one included; a round of [`Op::Many`] or
//!   [`Op::Times`] begun, the round that ends an `Op::Many` included; and
//!   each [`RUN_STEP`] whole bytes that one [`Op::Run`] goes over. What was
//!   tried and given up stays counted. A call is refused for its depth
//!   before it is counted. No operation is evaluated more than once for a
//!   rule entered or a round begun: so the steps bound the time of a run,
//!   and the fields it records, whatever the plan and the input.
//! - **Decoding costs steps as a run of bytes does**: one for the stream,
//!   one for each [`RUN_STEP`] whole bytes it reads and one for each it
//!   writes. What a codec writes is not known before it is written, so
//!   it is paid for before: a codec is given room for what the steps left
//!   can pay and no more, and a stream that does not fit there ends the run
//!   as a run of bytes too long does. A codec that fails has cost the room
//!   it was given, whatever it wrote, and is first given little:
//!   [`RUN_STEP`] bytes for each byte it reads and [`RUN_STEP`] steps'
//!   worth more. One that is shown to need more is decoded again with
//!   [`RUN_STEP`] times that room, as often as it takes and never with
//!   more than the streams may still hold: so what a failure costs is in
//!   proportion to what was written before it. A run that cannot pay for
//!   a failure gives up.
//! - **A function that is not in the plan** decodes as a codec does
//!   ([`Decoder::Function`]), over all the bytes of the view, and costs as
//!   any decoder does: what it gives is counted once it gave it, against
//!   the steps left and what the streams may still hold. One that says
//!   that the bytes are not what it reads fails, and costs what it read.
//!   One that was not given to the engine, and one that panics, end the
//!   run with an error, [`Error::Function`]: a choice does not go on past
//!   it, since it says nothing of the bytes. What it is handed that stands
//!   in the run ([`Given::Held`]) is looked for before: that costs a step
//!   for each element of a list and one for each [`RUN_STEP`] whole bytes
//!   of a string, and fails where it does not stand there.
//! - **A type that is not in the plan** is read by a function as well
//!   ([`Decoder::Type`]). It is shown the bytes of the view and says how
//!   many it read: the operation moves past those, and the stream is what
//!   it found. That costs a step, one for each [`RUN_STEP`] whole bytes it
//!   read and one for each it found, and as many again for each name that
//!   the plan asks for. What it looks at and does not read is its own
//!   affair, as the time it takes is: one that takes longer than its bytes
//!   say takes the steps for it itself ([`Reader::read_within`]). What it
//!   found is held among the streams, and counts there. One that fails, one
//!   that was not given and one that panics are as those that decode. One
//!   that gives up, or that found what nests more than
//!   [`MAX_NESTED`](crate::found::MAX_NESTED) deep, ends the run with an
//!   error too.
//! - **Making bytes costs steps as decoding does**: one for the stream,
//!   one for each [`RUN_STEP`] whole bytes that are joined, all pieces
//!   together, and one for each [`RUN_STEP`] whole bytes that each change
//!   gives. Bytes are paid for as those of a decoder that says how much it
//!   gives: before a piece is copied, and once a change gave them, which
//!   are a few times what it was given at most. What does not fit ends the
//!   run, for either bound, though only the result is held once the
//!   operation is over. It fails, with a reason ([`Unmade`]), where a piece
//!   is not bytes of the run or not a byte, where bytes are not text in
//!   the encoding they are read in, where an encoding cannot write a text,
//!   and where a text has not the characters asked for. It has then cost
//!   what was joined and changed before.
//! - The streams of a run hold so many bytes at most, all together: the
//!   bound of its caller, or [`most_decoded`]. A stream that would pass it
//!   ends the run with an error, [`Error::TooMuchDecoded`]. When a stream
//!   fits neither bound, the run is said to give up for the one it met
//!   first: its steps when they pay for less than the streams may hold.
//! - Streams nest as operations do: a stream decoded inside another is one
//!   more operation deep, so [`MAX_DEPTH`] bounds them.
//! - **[`Op::Tried`] goes on past a bound of the run.** It is a choice, and
//!   it stands around what a file can do without. Where one of its ways
//!   would pass a bound ([`Bound`]), all that this way did is put back as
//!   when it fails, and the operation there is for that bound is run in
//!   place of the ways. The innermost one around what was refused does: a
//!   call that would go too deep is given up where the least is lost.
//!   Nothing else catches a bound: past any other operation it ends the
//!   run.
//! - **What is tried has steps of its own**, as many as the run was given
//!   for the rest, and may decode as much as the rest may: an `Op::Tried`
//!   turns from the ones to the others for what is in it, and those inside
//!   another share what that one has. So what is tried takes nothing from
//!   what is not, however much it asks for, and a run takes at most twice
//!   what it was given. Once there is no step left for what is tried, each
//!   thing tried that asks for one is given up for that. A run inside
//!   another ([`Ready::run_inside`]) has one count for all it does: that of
//!   what asked for it.
//! - **What is being read may be asked for again.** A rule whose body is an
//!   [`Op::Open`] says what it reads for as long as it reads it, and an
//!   [`Op::Again`] says whether the same is being read around it. It is the
//!   same when the rule is the same, it starts at the same address in a view
//!   that ends at the same address, and the numbers that go with it are
//!   equal: an address is of one stream, so the bytes are the same ones and
//!   are read the same way. What is found is said by how many fields had
//!   been found when it started, which tells it from all the others. So a
//!   plan can stop where what it reads comes back on itself, where it would
//!   go on to the depth of a run.
//! - A run keeps a list of what is being read, one entry for each `Op::Open`
//!   that it is in. That is fewer than the rules being run, so
//!   [`MAX_DEPTH`] bounds it. An `Op::Again` goes through it from the
//!   innermost out: it takes one step, and one for each [`RUN_STEP`] entries
//!   it looks at. An `Op::Open` takes none and is no level of depth. A plan
//!   that has neither keeps no list and does nothing for it.
//!
//! Where an input does not match, [`run_explained`] says how far the
//! reference engine went and what stopped it there.

mod bound;
pub mod build;
mod check;
mod explain;
mod function;
pub mod known;
mod make;
mod moves;
mod reader;
mod run;
mod same;
mod stream;
#[cfg(test)]
mod tests;
mod unit;

pub use bound::Bound;
pub use check::PlanError;
pub use explain::{Reason, Step, Stopped, TRIES, Try, run_explained, run_explained_with};
pub use function::{
    Arg, Broken, Called, Each, Function, Functions, Given, Handed, Held, MAX_ARGS, MAX_LISTS,
    SoFar, Trees, Unhanded, one_of,
};
pub use make::{Change, MAX_CHANGES, MAX_PIECES, Make, Part, Piece, Turn, Unmade};
pub use reader::{Left, MOST_MADE, NotRead, Reader};
pub use run::{
    Error, MAX_FIELDS, Parsed, RUN_STEP, Ready, Recorded, Span, Work, most_steps, run, run_bounded,
    run_counted, run_with,
};
pub use same::{Opened, Same};
pub(crate) use stream::stream_at;
pub use stream::{
    Around, Codec, Decoder, How, MAX_KEY, Over, Stream, Streams, Typed, Undecoded, bytes_at,
    most_decoded,
};
pub use unit::Unit;

use crate::prim::Prim;
use std::fmt;

/// Slots a rule may use, parameters included, and numbers it may give back.
///
/// A rule is run with as many slots as it says ([`Rule::slots`]), by both
/// engines, so what this bound lets through costs nothing to a rule that
/// keeps little. A rule that keeps many counts for deeper ([`Rule::depth`]):
/// what a run holds stays bounded by its depth, whatever its rules keep.
pub const MAX_SLOTS: usize = 256;

/// The slots that one level of depth pays for: a rule that keeps more
/// counts one level deeper for each this many more ([`Rule::depth`]).
///
/// It is also how many slots the reference engine keeps on its stack for
/// a rule: one with more has them outside it.
pub const LEVEL_SLOTS: usize = 16;

/// How deep operations and numbers may nest inside one rule.
///
/// Whatever goes through a plan without running it recurses that deep: its
/// check, what works out its units, what compiles it. For a rule nested
/// this deep, all of that was measured to need 758 KiB of stack in a debug
/// build (750 are not enough).
///
/// An expression of the language nests `expr::MAX_DEPTH` deep at most, a
/// quarter of this, and each of its levels is written as a few levels of
/// numbers.
pub const MAX_NESTING: usize = 256;

/// How deep the numbers of a rule may stand, as the check counts them,
/// before they count in its depth ([`Rule::depth`]).
///
/// The reference engine recurses once per level of a number, as it does
/// per level of operations, and a number that stands deeper counts for the
/// levels it takes the stack of. Under the deepest calls, the deepest
/// numbers that count for nothing were measured to bring what
/// [`MAX_DEPTH`] says a run needs to 1732 KiB in a debug build (1724 are
/// not enough) and 367 KiB in a release build.
pub const SHALLOW: usize = 32;

/// How deep operations may nest at run time, counting through calls.
///
/// A call is refused when the rule it calls would pass this bound at its
/// deepest ([`Rule::depth`]), whether or not the input leads there.
///
/// The reference engine recurses once per level. What takes the most stack
/// is a rule that only calls another: at this depth such rules were measured
/// to need 1708 KiB in a debug build (1700 are not enough) and 359 KiB in a
/// release build, so the 2 MiB of an ordinary thread are enough. A rule
/// that keeps many numbers counts for as many levels as it takes the stack
/// of: the deepest run of such rules was measured to need less.
pub const MAX_DEPTH: usize = 1024;

/// A parsing program. Rule 0 is where it starts.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Plan {
    pub rules: Vec<Rule>,
    /// Names of the fields that spans refer to.
    pub fields: Vec<String>,
}

/// One rule: a body, with slots to keep numbers in.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Rule {
    pub name: String,
    /// The first `params` slots receive the arguments of a call.
    pub params: usize,
    /// Number of slots, parameters included: [`MAX_SLOTS`] at most. The
    /// others start at zero.
    pub slots: usize,
    pub body: Op,
    /// What the rule gives back when it matches, worked out where it ends:
    /// [`MAX_SLOTS`] numbers at most.
    pub gives: Vec<Num>,
}

impl Rule {
    /// How many levels of depth the slots of this rule count for: one for
    /// each [`LEVEL_SLOTS`] of them past the first [`LEVEL_SLOTS`].
    pub fn levels(&self) -> usize {
        levels(self.slots)
    }

    /// How deep this rule goes at run time, for [`MAX_DEPTH`]: the levels
    /// its slots count for, then as deep as its operations nest, or as its
    /// numbers stand past [`SHALLOW`] where that is deeper.
    ///
    /// A level of depth is what a run holds for it. An engine keeps the
    /// slots of every rule being run: a rule with many holds what several
    /// levels of rules with few do, and counts as they would. Its
    /// operations stand below those levels, so what it calls is deeper by
    /// as many. A number that nests deep is recursed into as operations
    /// are, and counts as they would.
    ///
    /// A rule with [`LEVEL_SLOTS`] slots at most, whose numbers stand
    /// [`SHALLOW`] deep at most, goes as deep as its operations nest.
    ///
    /// Call it on checked plans only, as [`Op::nesting`]. The check works
    /// out the same for each rule as it goes: a run asks it there.
    pub fn depth(&self) -> usize {
        // A number given back counts as one held by an operation of the
        // rule: the check says so.
        let given = self.gives.iter().map(|give| 1 + give.nesting()).max();
        let numbers = self.body.numbers(1).max(given.unwrap_or(0));
        depth(self.slots, self.body.nesting(), numbers)
    }
}

/// The levels of depth that so many slots count for: [`Rule::levels`].
fn levels(slots: usize) -> usize {
    slots.saturating_sub(1) / LEVEL_SLOTS
}

/// [`Rule::depth`], for a rule with so many slots whose operations nest
/// `operations` deep and whose deepest number stands `numbers` deep.
fn depth(slots: usize, operations: usize, numbers: usize) -> usize {
    levels(slots) + operations.max(numbers.saturating_sub(SHALLOW - 1))
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Op {
    /// Each operation after the other.
    Seq(Vec<Op>),
    /// The first alternative that matches.
    Choice(Vec<Op>),
    /// The body as many times as it matches and moves forward, at least
    /// `min` times.
    Many { min: u32, body: Box<Op> },
    /// The body exactly `count` times. A round may read nothing: it is a
    /// step as any other. A negative count fails, and so does, before any
    /// round, one larger than what is left of the view when the body cannot
    /// match without taking a byte ([`Op::moves`]).
    Times { count: Num, body: Box<Op> },
    /// These exact bytes.
    Lit(Vec<u8>),
    /// One byte of the set.
    Byte(ByteSet),
    /// The longest run of bytes of the set, at least `min` long.
    Run { set: ByteSet, min: u32 },
    /// A primitive. Its word is kept in a slot when `into` is given.
    Prim { prim: Prim, into: Option<usize> },
    /// That many bytes, whatever they are.
    Skip(Num),
    /// The body must match exactly the next `len` bytes, which are its view.
    Sub { len: Num, body: Box<Op> },
    /// The body of the first case whose range holds the number.
    Switch {
        on: Num,
        cases: Vec<Case>,
        default: Option<Box<Op>>,
    },
    /// Matches where the body matches, without moving.
    Ahead(Box<Op>),
    /// Matches where the body fails, without moving.
    Not(Box<Op>),
    /// Matches where the body matches, without moving, and keeps the fields
    /// the body found: what follows reads the same bytes again.
    Also(Box<Op>),
    /// Matches where the body matches somewhere else: from `pos`, in a view
    /// that ends at `end`, both addresses of one stream of the run, whether
    /// or not it is the one being read. Does not move, and keeps the fields
    /// the body found. Past `end` nothing is left, as at `end`: a body that
    /// reads nothing matches there. Fails unless both are in that stream
    /// then, its end included.
    At { pos: Num, end: Num, body: Box<Op> },
    /// The bytes left in the view, decoded, are a stream of their own, and
    /// the body must match exactly that stream: it is its view. Moves to
    /// the end of the view, or past the bytes that were read when it is a
    /// type that they hold ([`Decoder::Type`]). Fails when the bytes cannot
    /// be decoded.
    Decode { decoder: Decoder, body: Box<Op> },
    /// Makes bytes, which are a stream of their own, and sets two slots:
    /// `pos` to the address of the first, then `len` to how many there are.
    /// Does not move. Fails when they cannot be made ([`Unmade`]), and sets
    /// neither.
    Make {
        make: Box<Make>,
        pos: usize,
        len: usize,
    },
    /// Another rule, with its arguments. `into` has a place for each number
    /// the rule gives back: the slot that takes it, or nothing.
    Call {
        rule: usize,
        args: Vec<Num>,
        into: Vec<Option<usize>>,
    },
    /// The bytes the body covers are a field.
    Field { field: u32, body: Box<Op> },
    /// Sets a slot.
    Let { slot: usize, value: Num },
    /// Fails when the number is zero.
    Check(Num),
    /// The end of the view.
    End,
    /// The first of these ways that matches, as [`Op::Choice`], and where
    /// one of them would pass a bound of the run, the operation that
    /// `past` has for that bound in place of them all ([`Bound::of`]). What
    /// is in it has steps and room for decoded bytes of its own.
    Tried { ways: Vec<Op>, past: Box<[Op; 4]> },
    /// The body, which reads what `rule` does where it stands with these
    /// numbers: an [`Op::Again`] in it finds that this is being read. It is
    /// the whole body of a rule, and nowhere else. `rule` is that rule, or
    /// another one that reads the same.
    Open {
        rule: usize,
        numbers: Vec<Num>,
        body: Box<Op>,
    },
    /// Matches, and does not move, when what `rule` would read here with
    /// these numbers is being read: how many fields had been found when that
    /// started goes to the slot `into`. Fails when it is not.
    Again {
        rule: usize,
        numbers: Vec<Num>,
        into: usize,
    },
}

impl Op {
    /// How deep operations nest in this one, itself included.
    ///
    /// Call it on checked plans only: it recurses as deep as the answer.
    pub fn nesting(&self) -> usize {
        let deepest = |items: &[Op]| items.iter().map(Op::nesting).max().unwrap_or(0);
        if let Op::Open { body, .. } = self {
            // Nothing is held for it but an entry of a list.
            return body.nesting();
        }
        1 + match self {
            Op::Seq(items) | Op::Choice(items) => deepest(items),
            Op::Many { body, .. } | Op::Times { body, .. } | Op::Sub { body, .. } => body.nesting(),
            Op::Ahead(body) | Op::Not(body) | Op::Also(body) => body.nesting(),
            Op::Field { body, .. } | Op::At { body, .. } => body.nesting(),
            Op::Decode { body, .. } => body.nesting(),
            Op::Tried { ways, past } => deepest(ways).max(deepest(&past[..])),
            Op::Switch { cases, default, .. } => {
                let of_cases = cases
                    .iter()
                    .map(|case| case.body.nesting())
                    .max()
                    .unwrap_or(0);
                of_cases.max(default.as_ref().map_or(0, |body| body.nesting()))
            }
            _ => 0,
        }
    }
}

impl Op {
    /// How deep the deepest number stands in this operation, which stands
    /// `depth` deep itself, as the check counts: a number is one level
    /// below the operation that holds it. 0 when it holds no number.
    fn numbers(&self, depth: usize) -> usize {
        let num = |value: &Num| depth + value.nesting();
        let inside = |body: &Op| body.numbers(depth + 1);
        let deepest = |found: Option<usize>| found.unwrap_or(0);
        match self {
            Op::Seq(items) | Op::Choice(items) => deepest(items.iter().map(inside).max()),
            Op::Many { body, .. }
            | Op::Ahead(body)
            | Op::Not(body)
            | Op::Also(body)
            | Op::Field { body, .. } => inside(body),
            Op::Times { count: value, body } | Op::Sub { len: value, body } => {
                num(value).max(inside(body))
            }
            Op::At { pos, end, body } => num(pos).max(num(end)).max(inside(body)),
            Op::Decode { decoder, body } => {
                deepest(decoder.nums().map(num).max()).max(inside(body))
            }
            Op::Switch { on, cases, default } => {
                let of_cases = cases.iter().map(|case| inside(&case.body)).max();
                let default = default.as_deref().map_or(0, inside);
                num(on).max(deepest(of_cases)).max(default)
            }
            Op::Tried { ways, past } => deepest(ways.iter().chain(&past[..]).map(inside).max()),
            Op::Call { args, .. } => deepest(args.iter().map(num).max()),
            Op::Again { numbers, .. } => deepest(numbers.iter().map(num).max()),
            Op::Open { numbers, body, .. } => {
                deepest(numbers.iter().map(num).max()).max(body.numbers(depth))
            }
            Op::Let { value, .. } | Op::Skip(value) | Op::Check(value) => num(value),
            Op::Make { make, .. } => deepest(make.nums().map(num).max()),
            // Named one by one: an operation added later that holds a
            // number must say so here.
            Op::Lit(_) | Op::Byte(_) | Op::Run { .. } | Op::Prim { .. } | Op::End => 0,
        }
    }
}

impl Num {
    /// How deep numbers nest in this one, itself included.
    ///
    /// Call it on numbers of checked plans only: it recurses as deep as
    /// the answer.
    pub fn nesting(&self) -> usize {
        match self {
            Num::Bin(_, a, b) => 1 + a.nesting().max(b.nesting()),
            Num::Const(_) | Num::Slot(_) | Num::Pos | Num::Left | Num::Peek(_) | Num::Found => 1,
        }
    }
}

/// One branch of a [`Op::Switch`]: taken when `lo <= number <= hi`.
impl Plan {
    /// The same plan without its fields: it matches the same inputs up to
    /// the same place and records nothing, however long the input. For
    /// whoever asks only whether an input matches.
    ///
    /// A field is one level of nesting, so a plan without them stays
    /// within the bounds the plan was within.
    pub fn bare(&self) -> Plan {
        let bare = |rule: &Rule| Rule {
            body: rule.body.bare(),
            ..rule.clone()
        };
        Plan {
            rules: self.rules.iter().map(bare).collect(),
            fields: Vec::new(),
        }
    }
}

impl Op {
    /// The operation with what is inside each field in place of the field.
    fn bare(&self) -> Op {
        let all = |items: &[Op]| items.iter().map(Op::bare).collect();
        let boxed = |body: &Op| Box::new(body.bare());
        match self {
            Op::Field { body, .. } => body.bare(),
            Op::Seq(items) => Op::Seq(all(items)),
            Op::Choice(items) => Op::Choice(all(items)),
            Op::Many { min, body } => Op::Many {
                min: *min,
                body: boxed(body),
            },
            Op::Times { count, body } => Op::Times {
                count: count.clone(),
                body: boxed(body),
            },
            Op::Sub { len, body } => Op::Sub {
                len: len.clone(),
                body: boxed(body),
            },
            Op::Switch { on, cases, default } => {
                let bare = |case: &Case| Case {
                    body: case.body.bare(),
                    ..case.clone()
                };
                Op::Switch {
                    on: on.clone(),
                    cases: cases.iter().map(bare).collect(),
                    default: default.as_deref().map(boxed),
                }
            }
            Op::Ahead(body) => Op::Ahead(boxed(body)),
            Op::Not(body) => Op::Not(boxed(body)),
            Op::Also(body) => Op::Also(boxed(body)),
            Op::At { pos, end, body } => Op::At {
                pos: pos.clone(),
                end: end.clone(),
                body: boxed(body),
            },
            Op::Decode { decoder, body } => Op::Decode {
                decoder: decoder.clone(),
                body: boxed(body),
            },
            Op::Tried { ways, past } => Op::Tried {
                ways: all(ways),
                past: Box::new(past.each_ref().map(Op::bare)),
            },
            Op::Open {
                rule,
                numbers,
                body,
            } => Op::Open {
                rule: *rule,
                numbers: numbers.clone(),
                body: boxed(body),
            },
            // Named one by one: an operation added later that holds others
            // must say here what it becomes.
            Op::Lit(_)
            | Op::Byte(_)
            | Op::Run { .. }
            | Op::Prim { .. }
            | Op::Skip(_)
            | Op::Call { .. }
            | Op::Let { .. }
            | Op::Make { .. }
            | Op::Again { .. }
            | Op::Check(_)
            | Op::End => self.clone(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Case {
    pub lo: i64,
    pub hi: i64,
    pub body: Op,
}

/// A number computed while parsing.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Num {
    Const(i64),
    Slot(usize),
    /// The position: an address in the stream being read. Only
    /// differences of positions mean something to a structure.
    Pos,
    /// Bytes left in the view.
    Left,
    /// The byte that many places ahead, or -1 past the end of the view.
    Peek(u32),
    /// How many fields the run has recorded so far ([`Parsed::spans`]):
    /// where a rule starts, the place of the structure that it reads, one
    /// more than that of its field in the list, and 0 for the first one,
    /// which no field is. It says nothing in a plan whose fields were taken
    /// away ([`Plan::bare`]).
    Found,
    Bin(NumOp, Box<Num>, Box<Num>),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NumOp {
    Add,
    Sub,
    Mul,
    And,
    Or,
    Xor,
    /// Shifts use the low six bits of their right operand.
    Shl,
    /// Arithmetic shift.
    Shr,
    /// Comparisons give 1 or 0.
    Eq,
    Ne,
    Lt,
    Le,
    /// The quotient rounded down, as the expression language divides:
    /// `-7 / 2` is -4. By zero it is 0; the lowest number by -1 wraps to
    /// itself.
    Div,
    /// What [`NumOp::Div`] leaves: 0 or of the sign of the divisor, so that
    /// `a` is the quotient times `b` and this. By zero it is 0, and so is
    /// the lowest number by -1.
    Rem,
    /// The sum of two floats. A float is a number as any other: the 64
    /// bits of a float of eight bytes (IEEE 754). Nothing in a plan says
    /// which numbers are floats: an operation of floats reads its numbers
    /// as floats, whatever wrote them.
    ///
    /// The four operations give the float nearest to the exact result, of
    /// two as near the one whose last bit is 0, or an infinity. What is
    /// not a number has one writing, [`NAN`], whatever the operands were.
    FAdd,
    FSub,
    FMul,
    /// The quotient of two floats. It never fails: by zero it is an
    /// infinity, or [`NAN`] when both are zero.
    FDiv,
    /// Comparisons of floats give 1 or 0. The zeros of both signs are
    /// equal. What is not a number is equal to nothing, itself included,
    /// and neither below nor above anything.
    FEq,
    /// 1 when [`NumOp::FEq`] is 0: so it is for what is not a number.
    FNe,
    FLt,
    FLe,
    /// The float nearest to an integer, of two as near the one whose last
    /// bit is 0: every integer up to `2^53` either side of zero is itself.
    ///
    /// This and the two below take one number, as does
    /// [`NumOp::FromUnsigned`]. The second is not looked at, and a checked
    /// plan writes it as the constant 0, so that each has one writing.
    FromInt,
    /// A float of four bytes as one of eight: the same number, exactly.
    /// Its bits are the low 32 of the number, as a primitive is read; the
    /// others are not looked at. What is not a number becomes [`NAN`].
    FromSingle,
    /// The integer a float is once what follows its point is cut off,
    /// toward zero. Beyond what 64 bits hold it is the lowest or the
    /// highest number they hold, and 0 for what is not a number.
    ToInt,
    /// The operations that see the 64 bits as a number without a sign,
    /// from 0 to `2^64 - 1`. Nothing in a plan says which numbers are read
    /// so: the operation does. [`NumOp::Add`], [`NumOp::Sub`],
    /// [`NumOp::Mul`], [`NumOp::Shl`], the operations on bits and the two
    /// equalities have none of their own: their 64 bits are the same
    /// either way.
    ///
    /// These two compare, and give 1 or 0.
    ULt,
    ULe,
    /// The quotient, cut. By zero it is 0.
    UDiv,
    /// What [`NumOp::UDiv`] leaves. By zero it is 0.
    URem,
    /// The shift that brings zeros in, by the low six bits of its right
    /// operand.
    UShr,
    /// The 64 bits that a product has above those of [`NumOp::Mul`].
    UMulHigh,
    /// The float nearest to a number without a sign, as
    /// [`NumOp::FromInt`] for one with a sign. It takes one number.
    FromUnsigned,
    /// What is left of a float once another is taken from it a whole
    /// number of times, rounded down as [`NumOp::Rem`] rounds:
    /// [`float_remainder`]. It never fails: by zero it is [`NAN`].
    FRem,
}

/// The bits of what is not a number, wherever an operation of floats gives
/// it: positive, quiet, with nothing else set. Two machines do not write
/// the same one for 0 by 0, nor carry the same one through an operation,
/// so an engine that kept theirs would not give the same bits everywhere.
pub const NAN: i64 = 0x7ff8_0000_0000_0000;

/// What is left of `a` once `b` is taken from it a whole number of times,
/// the number rounded down: 0 or of the sign of `b`, as [`NumOp::Rem`] is
/// for integers. The one definition of [`NumOp::FRem`], for both engines
/// and for the expression language.
///
/// It is the remainder of the quotient cut toward zero, which a float holds
/// exactly, with `b` added when it has not the sign of `b`. That sum is
/// rounded to the nearest float, so what 1 leaves of a number just below
/// zero is 1; an infinity of the other sign leaves itself. When nothing is
/// left, it is the zero of the sign of `b`. By zero, or of an infinity, it
/// is not a number.
pub fn float_remainder(a: f64, b: f64) -> f64 {
    let left = a % b;
    if left == 0.0 {
        left.copysign(b)
    } else if left.is_sign_negative() != b.is_sign_negative() {
        left + b
    } else {
        left
    }
}

impl NumOp {
    /// Whether the operation takes one number: its second is the constant
    /// 0 in a checked plan.
    pub const fn takes_one(self) -> bool {
        matches!(
            self,
            NumOp::FromInt | NumOp::FromSingle | NumOp::ToInt | NumOp::FromUnsigned
        )
    }

    /// The one definition of the arithmetic. Generated code must match it.
    pub fn apply(self, a: i64, b: i64) -> i64 {
        match self {
            NumOp::Add => a.wrapping_add(b),
            NumOp::Sub => a.wrapping_sub(b),
            NumOp::Mul => a.wrapping_mul(b),
            NumOp::And => a & b,
            NumOp::Or => a | b,
            NumOp::Xor => a ^ b,
            NumOp::Shl => a.wrapping_shl(b as u32),
            NumOp::Shr => a.wrapping_shr(b as u32),
            NumOp::Eq => i64::from(a == b),
            NumOp::Ne => i64::from(a != b),
            NumOp::Lt => i64::from(a < b),
            NumOp::Le => i64::from(a <= b),
            NumOp::Div | NumOp::Rem if b == 0 => 0,
            NumOp::Div | NumOp::Rem => {
                // Cut toward zero first, then moved down when what is left
                // has not the sign of the divisor.
                let (q, r) = (a.wrapping_div(b), a.wrapping_rem(b));
                let down = r != 0 && (r < 0) != (b < 0);
                match self {
                    NumOp::Div => q - i64::from(down),
                    _ if down => r + b,
                    _ => r,
                }
            }
            NumOp::FAdd | NumOp::FSub | NumOp::FMul | NumOp::FDiv => self.float(a, b),
            NumOp::FRem => self.float(a, b),
            NumOp::FEq | NumOp::FNe | NumOp::FLt | NumOp::FLe => self.float(a, b),
            NumOp::FromInt | NumOp::FromSingle | NumOp::ToInt => self.float(a, b),
            NumOp::ULt | NumOp::ULe | NumOp::UDiv | NumOp::URem => self.unsigned(a, b),
            NumOp::UShr | NumOp::UMulHigh | NumOp::FromUnsigned => self.unsigned(a, b),
        }
    }

    /// The operations of numbers without a sign. Out of line, as those of
    /// floats are.
    #[inline(never)]
    fn unsigned(self, a: i64, b: i64) -> i64 {
        let (x, y) = (a as u64, b as u64);
        match self {
            NumOp::ULt => i64::from(x < y),
            NumOp::ULe => i64::from(x <= y),
            NumOp::UDiv => x.checked_div(y).unwrap_or(0) as i64,
            NumOp::URem => x.checked_rem(y).unwrap_or(0) as i64,
            NumOp::UShr => x.wrapping_shr(b as u32) as i64,
            NumOp::UMulHigh => ((u128::from(x) * u128::from(y)) >> 64) as i64,
            // Never what is not a number.
            NumOp::FromUnsigned => (x as f64).to_bits() as i64,
            _ => unreachable!("an operation of numbers with a sign, or of floats"),
        }
    }

    /// The operations of floats. Out of line: what works out integers is
    /// what it was before a plan had floats.
    ///
    /// The four operations and the comparisons are those of the machine,
    /// which follow IEEE 754 for all that is a number; a result that is
    /// not one, the remainder included, is written as [`NAN`] here, and
    /// nowhere else.
    #[inline(never)]
    fn float(self, a: i64, b: i64) -> i64 {
        let (x, y) = (f64::from_bits(a as u64), f64::from_bits(b as u64));
        let bits = |value: f64| match value.is_nan() {
            true => NAN,
            false => value.to_bits() as i64,
        };
        match self {
            NumOp::FAdd => bits(x + y),
            NumOp::FSub => bits(x - y),
            NumOp::FMul => bits(x * y),
            NumOp::FDiv => bits(x / y),
            NumOp::FRem => bits(float_remainder(x, y)),
            NumOp::FEq => i64::from(x == y),
            NumOp::FNe => i64::from(x != y),
            NumOp::FLt => i64::from(x < y),
            NumOp::FLe => i64::from(x <= y),
            NumOp::FromInt => bits(a as f64),
            NumOp::FromSingle => bits(f64::from(f32::from_bits(a as u32))),
            // A cast of the language: toward zero, held within 64 bits,
            // and 0 for what is not a number.
            NumOp::ToInt => x as i64,
            _ => unreachable!("an operation of integers"),
        }
    }
}

/// A set of byte values.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub struct ByteSet([u64; 4]);

impl ByteSet {
    pub const EMPTY: ByteSet = ByteSet([0; 4]);

    /// The bytes listed.
    pub const fn of(bytes: &[u8]) -> ByteSet {
        ByteSet::EMPTY.and_bytes(bytes)
    }

    /// The bytes from `lo` to `hi`, both included.
    pub const fn span(lo: u8, hi: u8) -> ByteSet {
        ByteSet::EMPTY.and_span(lo, hi)
    }

    /// This set, with the bytes listed.
    pub const fn and_bytes(mut self, bytes: &[u8]) -> ByteSet {
        let mut i = 0;
        while i < bytes.len() {
            self.0[(bytes[i] >> 6) as usize] |= 1 << (bytes[i] & 63);
            i += 1;
        }
        self
    }

    /// This set, with the bytes from `lo` to `hi`, both included.
    pub const fn and_span(mut self, lo: u8, hi: u8) -> ByteSet {
        let mut b = lo as usize;
        while b <= hi as usize {
            self.0[b >> 6] |= 1 << (b & 63);
            b += 1;
        }
        self
    }

    /// Every byte that is not in this set.
    pub const fn inverted(self) -> ByteSet {
        ByteSet([!self.0[0], !self.0[1], !self.0[2], !self.0[3]])
    }

    pub const fn has(self, byte: u8) -> bool {
        self.0[(byte >> 6) as usize] >> (byte & 63) & 1 == 1
    }

    /// Number of bytes in the set.
    pub const fn len(self) -> u32 {
        self.0[0].count_ones()
            + self.0[1].count_ones()
            + self.0[2].count_ones()
            + self.0[3].count_ones()
    }

    pub const fn is_empty(self) -> bool {
        self.len() == 0
    }

    /// The first and last byte, when the set is one unbroken range.
    pub fn as_span(self) -> Option<(u8, u8)> {
        let lo = (0..=255).find(|&b| self.has(b))?;
        let hi = (0..=255).rev().find(|&b| self.has(b))?;
        (u32::from(hi - lo) + 1 == self.len()).then_some((lo, hi))
    }

    /// One entry per byte value: 1 when it is in the set.
    pub fn table(self) -> [u8; 256] {
        std::array::from_fn(|b| u8::from(self.has(b as u8)))
    }
}

impl fmt::Debug for ByteSet {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut spans = Vec::new();
        let mut b = 0usize;
        while b < 256 {
            if self.has(b as u8) {
                let lo = b;
                while b < 256 && self.has(b as u8) {
                    b += 1;
                }
                spans.push(if lo == b - 1 {
                    format!("{lo:02x}")
                } else {
                    format!("{lo:02x}-{:02x}", b - 1)
                });
            } else {
                b += 1;
            }
        }
        write!(f, "[{}]", spans.join(" "))
    }
}
