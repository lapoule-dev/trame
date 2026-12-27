//! The moves: what a leaf of plain bytes may become, proposed from the
//! bytes that it covers in every file, each with an estimate of the bits it
//! would gain.
//!
//! No move knows a format. Each is an engine of proposal: it looks at the
//! views of one leaf and gives drafts, the fields that would take the place
//! of the leaf, with what the same bytes would cost then, and what the
//! description would determine of them. A move is estimated under both codes
//! of the scorer ([`Proposal::adds`]). Under the code that learns, the
//! estimate uses the coders of the scorer ([`trame_score::code`]) on the
//! views, as the scorer will on the files: the coders are exchangeable, so
//! the bits of the data are those that the scorer finds, when the candidate
//! is possible. Under the code of what the description allows, what a view
//! determines does not depend on the others, and is summed over the views.
//! The bits of the description are counted on the candidate itself
//! ([`trame_score::description_bits`]), and are paid under both.
//!
//! | Move | What the leaf becomes |
//! |---|---|
//! | prefix | the longest run of bytes that every view starts with, as `contents`, and the rest |
//! | suffix | what comes before, and the longest run that every view ends with, as `contents` |
//! | chain | some bytes, then records of a tag, a length and a body, to the end or until a tag, and the rest |
//! | case | the bodies of one tag value, as a type of their own |
//! | cut | its first bytes, there when there is room for them, and the rest |
//! | number | a `u1`, a `u2` or a `u4` |
//! | whole | the number that is the size of its stream, less a constant |
//! | bits | two fields of bits, on one byte or two, a number or bits |
//! | sized | its first bytes, as many as a field before it says, and the rest |
//! | switch | bytes read by the value of a field before it: one value apart |
//! | constant | bytes of a fixed size as `contents`, or a number or bits that have to be worth a value |
//! | one of | a number or bits that have to be one of some values |
//! | within | a number or bits that have to be between two values |
//! | rows | some bytes, then records of a fixed size to the end, each cut into constants and plain bytes |
//!
//! `whole`, `bits`, `sized` and `switch` depend on what is around the leaf,
//! the stream that holds it and the fields read before it in its sequence.
//! A number or bits that a move made is a leaf still, for the moves that
//! take one: `whole`, `bits`, and the last three. It is one no more when it
//! has to be worth something.
//!
//! Each move is a module of its own, which says what it does and what it
//! claims, behind one interface, the trait `Move`: from a leaf with its
//! views and what is around it, the drafts that it proposes, each with
//! what the bytes of the leaf would cost, whether it is a claim and of
//! which kind, the words that tell it in the ledger and in the claims,
//! and the ends of the file that the outline marks as a signature. The
//! moves are in one table, which gives each its kind and its name, and
//! which the search walks for every leaf. The ledger, the bounds of the
//! report and the outline read what the table and the drafts say, and name
//! no move.
//!
//! # A move more
//!
//! What is written:
//!
//! - a module with an `Engine`, and its line in the table (`moves!`), whose
//!   kind is the name of the module without a capital;
//! - a line of the table above, and what it claims below;
//! - its name in the tests that hold the table, and the name of each new
//!   bound in `each_bound_has_a_name_and_a_count_of_its_own` and in
//!   `tests/order.rs`;
//! - when none of the changes says what the leaf becomes (`Change`), a
//!   variant, its arm in `of_leaf` and its builder in `shape.rs`;
//! - when it writes something of the model that no move wrote, a rule for
//!   it in `shape.rs` (the expressions that it holds and the types that it
//!   reads), in `views.rs` (what is a leaf still) and in the outline. A
//!   search stops with [`NoRule`] at the first description that says
//!   something without one: it does not go on without it.
//!
//! What an engine is to know:
//!
//! - it is called on every leaf that it takes, also on what a leaf read by
//!   the value of a field is when no case is taken (`Leaf::cases`), and on
//!   a leaf that is there only when there is room for it (`Leaf::room`).
//!   The shapes refuse to put fields in the place of the first, to size a
//!   part of either or to read either by a field, and to cut a field that
//!   an expression names. What they refuse is counted
//!   ([`Proposed::refused`]) and is no error: an engine that knows it
//!   drafts nothing there;
//! - `Draft::after` and `Draft::determines` are what the scorer will
//!   pay and determine. The moves are taken in the order that they give:
//!   an estimate that is wrong hides a move without a word. The tests hold
//!   them to the scorer for every draft (`common::holds`), under both
//!   codes, and a new move is put through them;
//! - whether the description reads the leaf once in a file (`Seen::once`)
//!   is set by the walk: a `Seen` made by hand says that it does not;
//! - `drafts` returns no error, and time is not looked at while it runs:
//!   each of its loops has a bound of its own, listed by `bounds` when it
//!   can leave something out, and counted when it did.
//!
//! A move claims only what the views show. A chain is proposed only when the
//! length of its records takes two values at least, all views together:
//! nothing shows that a number which never varies is a length. A prefix, a
//! suffix or a constant is proposed only when two views at least show the
//! same bytes: with one view nothing says that its bytes are constant. And a
//! claim is proposed only when what it determines over all the views is more
//! than the bits that say it ([`Proposed::withheld`]): the gate is the same
//! for every move, and is that of the scorer, under which bytes that have no
//! structure show an evidence of `k` bits once in `2^k` at most.
//!
//! A field cut out refuses no file. A cut made in a leaf whose size the
//! description does not fix says nothing of how long the leaf is: no file
//! seen showed that it is never shorter than the cut. The field cut out is
//! written `if: _io.size - _io.pos >= k`, `k` being its size: it is there
//! when there is room for it, and absent otherwise, the rest of the leaf
//! taking what there is. A cut inside a leaf of a fixed size needs none.
//! Such a field is a leaf still. A number put on it keeps the condition,
//! and so does each part of a cut made in it, for its own size. A constant
//! found at its start has none, as every constant: it is a claim, like the
//! tag and the length of a record of a chain.
//!
//! A move is a **claim** when it says of every file something that a file
//! never seen may not have ([`Proposal::claims`]): bytes that are always the
//! same, records that walk, values that are some or in a range, and a number
//! put on a leaf whose size the description does not fix, which claims the
//! width. Every view of that leaf had as many bytes as the number, and
//! nothing in the description says so: a file where the leaf has fewer is
//! refused. A number put on bytes of a fixed size claims nothing: it reads
//! the same bytes.
//!
//! A constant at an end of the file is a claim of its own kind, a
//! **signature** ([`Kind::Signature`]): a constant that starts at the
//! first byte of the file, or that ends at its last byte, when every file
//! seen has the leaf there, two files at least are seen, and the
//! description reads the leaf once in a file: it is in the first type, or
//! in a structure that the first type reads once. It is one whichever move
//! finds it: what a leaf starts with is at the last byte of the file when
//! it is the whole of a leaf that ends there. It is proposed and verified
//! as any constant is. What tells it apart is where its bytes are, the two
//! ends of the file ([`Proposal::signed`]), and never what they are. A
//! constant anywhere else is a plain claim: so are the bytes that the
//! bodies of records all start with, wherever the bodies are in the files
//! seen.

use std::collections::BTreeMap;
use std::num::NonZero;
use std::ops::ControlFlow;

use serde::{Serialize, Serializer};
use trame_cli::batch;
use trame_core::expr::Expr;
use trame_core::model::{Attr, Library, What};
use trame_core::prim::Prim;
use trame_score::code::Whole;
use trame_score::description_bits;

use crate::claim::{Claim, Shown, Support};
use crate::outline::Signed;
use crate::shape::{self, NoRule, Parts, Place, Reach};
use crate::views::{Counts, Is, Leaf, Sums, View};
use crate::worth::Gains;

mod before;
pub mod bits;
pub mod case;
pub mod chain;
pub mod constant;
pub mod cut;
pub mod number;
pub mod oneof;
pub mod prefix;
pub mod rows;
pub mod sized;
pub mod suffix;
pub mod switch;
mod template;
pub mod whole;
pub mod within;

/// The table of the moves: one line for each, the name of its kind and the
/// module that holds it. The lines are in the order that two moves which
/// gain as much are told apart by.
///
/// It makes the kinds ([`Kind`]), with a last one that is the kind of a
/// claim and of no move, and the table that a search walks ([`MOVES`]):
/// each kind with the engine of its module. The name that a move is told
/// by, in the ledger and the claims, is that of its module.
macro_rules! moves {
    ($($(#[$about:meta])* $kind:ident => $module:ident,)+) => {
        /// Which move, and which kind of claim.
        #[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
        pub enum Kind {
            $($(#[$about])* $kind,)+
            /// No move of its own: the kind of the claim of a constant
            /// that is at an end of the file in every file seen,
            /// whichever move finds it. It is taken as a rule of the
            /// format, and not as a habit of the files seen.
            Signature,
        }

        impl Kind {
            /// The moves.
            pub const ALL: [Kind; [$(Kind::$kind),+].len()] = [$(Kind::$kind),+];

            pub fn name(self) -> &'static str {
                match self {
                    $(Kind::$kind => stringify!($module),)+
                    Kind::Signature => "signature",
                }
            }
        }

        /// The moves, each with its kind: what a search walks for every
        /// leaf.
        pub(crate) static MOVES: [(Kind, &dyn Move); Kind::ALL.len()] =
            [$((Kind::$kind, &$module::Engine)),+];
    };
}

moves! {
    /// The bytes that every view starts with, as a constant.
    Prefix => prefix,
    /// The bytes that every view ends with, as a constant.
    Suffix => suffix,
    /// Records of a tag, a length and a body.
    Chain => chain,
    /// The bytes of one value of a tag, as a type of their own.
    Case => case,
    /// The first bytes apart.
    Cut => cut,
    /// A number of one, two or four bytes.
    Number => number,
    /// The size of the stream, as a number.
    Whole => whole,
    /// Two fields of bits.
    Bits => bits,
    /// The first bytes apart, as many as a field before says.
    Sized => sized,
    /// Read by the value of a field before.
    Switch => switch,
    /// A field that is always worth the same.
    Constant => constant,
    /// A number or bits that are one of some values.
    OneOf => oneof,
    /// A number or bits that stay in a range.
    Within => within,
    /// Records of a fixed size, to the end.
    Rows => rows,
}

impl Serialize for Kind {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(self.name())
    }
}

/// A move: an engine of proposal, as a search knows it. A search knows no
/// more of a move than this, and what its drafts say ([`Draft`]).
pub(crate) trait Move: Sync {
    /// Whether the move takes a leaf that is this: plain bytes, a number
    /// or bits. Plain bytes only, unless the move says more.
    fn takes(&self, is: Is) -> bool {
        is == Is::Bytes
    }

    /// The bounds of the move: the report tells each, with the times that
    /// it was reached.
    fn bounds(&self) -> &'static [Bound] {
        &[]
    }

    /// In how many parts the work of the move on one leaf is done: one,
    /// unless the move says more. Each part of a move that has more is
    /// done apart, on a thread of its own when there is one.
    fn parts(&self) -> NonZero<usize> {
        NonZero::<usize>::MIN
    }

    /// What the move proposes for a leaf, from its views and what is
    /// around it, in one part of its work: each draft with what the leaf
    /// becomes, what its bytes would cost, whether it is a claim and of
    /// which kind, and how it is told. A bound that is reached is counted.
    fn drafts(&self, seen: &Seen, part: usize, reached: &mut Reached) -> Vec<Draft>;
}

/// A bound of the moves: what a search does not exceed, by the name that
/// it is told under, and the name of the count of the times that it was
/// reached ([`Reached`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Bound {
    pub name: &'static str,
    pub most: usize,
    pub reached: &'static str,
}

/// The longest constant that a move writes, and the longest run of bytes
/// that is told as always the same. A longer run that every view starts or
/// ends with is cut there: [`Reached`] counts, as `constant`, the
/// constants cut there, and the runs that the views of a leaf of a
/// candidate kept all show, when they are told.
pub const MAX_CONSTANT: usize = 1024;

pub(crate) const CONSTANT: Bound = Bound {
    name: "max_constant",
    most: MAX_CONSTANT,
    reached: "constant",
};

/// How deep a type that a move changes may be nested in the first type:
/// [`Reached`] counts, as `depth`, the leaves that no move was proposed
/// for, being as deep.
pub const MAX_DEPTH: usize = 8;

pub(crate) const DEPTH: Bound = Bound {
    name: "max_depth",
    most: MAX_DEPTH,
    reached: "depth",
};

/// The most bytes that a cut takes off the start of a leaf, that a chain
/// leaves before its first record, and that are left out of a leaf read by
/// the value of a field. [`Reached`] counts, as `cut`, the leaves that a
/// cut could be made further in: those are the leaves where a chain that
/// starts further in was not looked for either.
pub const MAX_CUT: usize = 8;

pub(crate) const CUT: Bound = Bound {
    name: "max_cut",
    most: MAX_CUT,
    reached: "cut",
};

/// How many values of a field are tried at one time for the bytes of a
/// leaf: a case is proposed for those that hold the most bytes, and a
/// field that a leaf may be read by is tried with those and no others.
/// [`Reached`] counts, as `values`, the times that more values held bytes.
pub const CASES_AT_ONCE: usize = 16;

pub(crate) const VALUES: Bound = Bound {
    name: "cases_at_once",
    most: CASES_AT_ONCE,
    reached: "values",
};

/// The fields before a leaf that are looked at
/// ([`crate::views::MAX_BEFORE`]): [`Reached`] counts, as `before`, the
/// leaves with more fields before them than a size or a case was looked
/// for in.
pub(crate) const BEFORE: Bound = Bound {
    name: "max_before",
    most: crate::views::MAX_BEFORE,
    reached: "before",
};

/// The bounds of the moves: those of the walk over the leaves, and those
/// of each move of the table, each once.
pub fn bounds() -> Vec<Bound> {
    let mut bounds = vec![DEPTH, BEFORE];
    for bound in MOVES.iter().flat_map(|(_, engine)| engine.bounds()) {
        if !bounds.contains(bound) {
            bounds.push(*bound);
        }
    }
    bounds
}

/// How many times each bound was reached, while proposing: by the name of
/// its count ([`Bound::reached`]).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(transparent)]
pub struct Reached(BTreeMap<&'static str, u64>);

impl Reached {
    /// No bound reached: the count of each is there, at nothing.
    pub fn none(bounds: &[Bound]) -> Reached {
        Reached(bounds.iter().map(|bound| (bound.reached, 0)).collect())
    }

    /// How many times the bound of this count was reached.
    pub fn of(&self, reached: &str) -> u64 {
        self.0.get(reached).copied().unwrap_or(0)
    }

    /// A bound is reached once more.
    pub(crate) fn at(&mut self, bound: &Bound) {
        *self.0.entry(bound.reached).or_default() += 1;
    }

    pub(crate) fn add(&mut self, other: &Reached) {
        for (reached, count) in &other.0 {
            *self.0.entry(reached).or_default() += count;
        }
    }
}

/// What a leaf would become.
pub(crate) enum Change {
    /// These fields, in its place.
    Parts(Parts),
    /// One case more, for this value of its tag.
    Case(u64),
    /// These fields in its place, whatever it is: a number, or bits.
    Fields(Vec<Attr>),
    /// Its first bytes apart, as many as an expression says. A field of
    /// plain bytes that the expression names becomes a number: its place
    /// in the sequence, and the number.
    Sized {
        size: Expr,
        number: Option<(usize, Prim)>,
    },
    /// Read by the value of a field of this name: the bytes of one value
    /// apart, the first `skip` bytes of the leaf being left out.
    Switch {
        on: String,
        value: u64,
        skip: usize,
        number: Option<(usize, Prim)>,
    },
}

/// What a move claims of every file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Says {
    /// That a field is there, or how many bytes it has: so many, or as many
    /// as a number says. It says nothing of what they are.
    There,
    /// That something is always so: bytes that are always the same,
    /// records that walk, a number that is the size of its stream.
    Always,
    /// That a value is one of some, of which `once` are those of one view
    /// alone.
    OneOf { once: usize },
    /// That a value is between two others.
    Within,
}

impl Says {
    /// What the views show of it.
    fn shown(self) -> Shown {
        match self {
            Says::There | Says::Always => Shown::Always,
            Says::OneOf { once } => Shown::OneOf { once },
            Says::Within => Shown::Within,
        }
    }

    /// Whether it says something of what the bytes are, that the gate
    /// weighs against the bits which say it.
    fn of_the_bytes(self) -> bool {
        match self {
            Says::There => false,
            Says::Always | Says::OneOf { .. } | Says::Within => true,
        }
    }
}

/// What an engine proposes for a leaf. Its move is the one whose engine
/// gave it: the table says which.
pub(crate) struct Draft {
    /// What it does, in words: the leaf is named before them, and they
    /// tell the move in the ledger of a search and in the claims.
    pub words: String,
    pub change: Change,
    /// The bits that the bytes of the leaf would take, under the code that
    /// learns.
    pub after: f64,
    /// The bits, over all the views, that the description would determine
    /// of the leaf and of the fields before it that the change speaks of,
    /// and that it does not determine of the fields before it as they are.
    /// What it determines of the leaf already ([`Leaf::determined`]) is
    /// taken off apart.
    ///
    /// What the change does to the other numbers of the sequence is not
    /// counted: a number that sizes something before the leaf has a few
    /// values fewer that fit when the fields after it take more bytes at
    /// least. The scorer counts it, and the estimate is a little less.
    pub determines: f64,
    /// What it claims of every file, that a file never seen may not have,
    /// when it does. The kind of the claim is that of the move, by the
    /// table, or [`Kind::Signature`] for one that is signed.
    pub claims: Option<Says>,
    /// Which of the fields that take the place of the leaf
    /// ([`Change::Parts`]) the claim speaks of.
    pub at: usize,
    /// The ends of the file where the constant that it claims is, when it
    /// is a signature: the change puts a constant there, or it is none.
    pub signed: Signed,
    /// For a claim that ties a number to how many bytes follow it: how
    /// surprising it is that the number does in the views, in bits, by the
    /// values that the bytes of the leaf take at any place. The scorer counts
    /// what such a number determines against bytes of any value; where most
    /// bytes are worth little, any of them is a size that fits, and nothing
    /// is shown. The gate takes the least of the two
    /// ([`Proposed::withheld`]). It stands in for a scorer that would count
    /// against the bytes as the files have them, and is to go when the
    /// scorer does.
    pub shown: Option<f64>,
}

impl Draft {
    /// A change that claims nothing and determines nothing.
    fn new(words: String, change: Change, after: f64) -> Draft {
        Draft {
            words,
            change,
            after,
            determines: 0.0,
            claims: None,
            at: 0,
            signed: Signed::default(),
            shown: None,
        }
    }

    /// The ends of the file where it puts a constant that it says is a
    /// signature. The risk of a signature is not counted: what is no
    /// constant, or claims nothing, is never one, whatever the engine says.
    fn signs(&self) -> Signed {
        let fields = match &self.change {
            Change::Parts(parts) => &parts.seq[..],
            Change::Fields(fields) => fields,
            Change::Case(_) | Change::Sized { .. } | Change::Switch { .. } => &[],
        };
        let constant = |attr: Option<&Attr>| {
            let magic = |attr: &Attr| matches!(attr.what, What::Magic(_));
            self.claims.is_some() && attr.is_some_and(magic)
        };
        Signed {
            start: self.signed.start && constant(fields.first()),
            end: self.signed.end && constant(fields.last()),
        }
    }
}

/// What a move drafts for a leaf, in one part of its work: nothing when it
/// takes no such leaf. A bound that the move counts and does not list
/// would be told without what it is: it is an error of the move.
fn drafts_of(engine: &dyn Move, seen: &Seen, part: usize, reached: &mut Reached) -> Vec<Draft> {
    if !engine.takes(seen.leaf.context.is) {
        return Vec::new();
    }
    let mut own = Reached::default();
    let drafts = engine.drafts(seen, part, &mut own);
    let listed = |count: &&str| engine.bounds().iter().any(|bound| bound.reached == *count);
    debug_assert!(
        own.0.keys().all(listed),
        "a move counts a bound that it does not list: {own:?}"
    );
    reached.add(&own);
    drafts
}

/// A candidate that a move proposes: it is not known to be possible yet.
#[derive(Clone, Debug, PartialEq)]
pub struct Proposal {
    pub kind: Kind,
    /// The leaf, and what the move does to it, in words.
    pub words: String,
    pub library: Library,
    /// The bits that it is estimated to add to what the candidate gains,
    /// under each of the two codes of the scorer: what the bytes of the leaf
    /// take less, and what the description determines more of them, each
    /// less the bits that the description grows by.
    pub adds: Gains,
    /// The place of the leaf that it changes, in the description before.
    pub place: Place,
    /// Its claim, when the move claims of every file something that a file
    /// never seen may not have: bytes that are always the same, records
    /// that walk, the width of a leaf whose size the description does not
    /// fix.
    pub claim: Option<Claim>,
    /// The ends of the file where the constant that it claims is, when it
    /// is a signature: the outline of the candidate says so there.
    pub signed: Signed,
}

impl Proposal {
    /// The kind of its claim: that of the move, or [`Kind::Signature`] for a
    /// constant at an end of the file.
    pub fn claims(&self) -> Option<Kind> {
        self.claim.as_ref().map(|claim| claim.kind)
    }

    /// The share of new files that are expected to obey its claim: all of
    /// them when it claims nothing.
    pub fn share(&self) -> f64 {
        self.claim.as_ref().map_or(1.0, |claim| claim.share)
    }
}

/// A leaf as an engine sees it.
pub(crate) struct Seen<'a, 'f> {
    pub leaf: &'a Leaf<'f>,
    pub sums: &'a Sums,
    /// How many bytes of each value its views have in all.
    pub all: Counts,
    /// Whether the description reads the leaf once in a file, and no more
    /// ([`shape::once`]): what an end of the file needs to be a signature.
    pub once: bool,
}

impl<'a, 'f> Seen<'a, 'f> {
    pub(crate) fn new(leaf: &'a Leaf<'f>, sums: &'a Sums) -> Seen<'a, 'f> {
        let mut all = Counts::default();
        for view in &leaf.views {
            all.add(&sums.all(view));
        }
        Seen {
            leaf,
            sums,
            all,
            once: false,
        }
    }
}

impl Seen<'_, '_> {
    /// Whether the description reads the leaf once in a file and every
    /// file seen has one view of it, two files at least being seen.
    fn in_every_file(&self) -> bool {
        let (leaf, files) = (self.leaf, self.sums.files());
        self.once && files >= 2 && leaf.views.len() == files && leaf.files() == files
    }

    /// Whether the leaf starts at the first byte of the file, in every file
    /// seen: a constant that it starts with is a signature.
    pub(crate) fn at_start(&self) -> bool {
        self.in_every_file() && self.leaf.views.iter().all(|view| view.start == 0)
    }

    /// Whether the leaf ends at the last byte of the file, in every file
    /// seen: a constant that it ends with is a signature.
    pub(crate) fn at_end(&self) -> bool {
        let ends = |view: &View| self.sums.len(view.file) == Some(view.start + view.bytes.len());
        self.in_every_file() && self.leaf.views.iter().all(ends)
    }

    /// How many bytes of each value the views have in a part of each.
    fn counts(&self, part: impl Fn(&[u8]) -> &[u8]) -> Counts {
        let mut counts = Counts::default();
        for view in &self.leaf.views {
            counts.add_bytes(part(view.bytes));
        }
        counts
    }

    /// What the leaf costs now: its bytes by the coder of bytes, or its
    /// values by the coder of numbers when it is a number or bits.
    pub(crate) fn now(&self) -> f64 {
        let leaf = self.leaf;
        let width = leaf.views.first().map_or(0, |view| view.bytes.len());
        match (leaf.context.is, leaf.values()) {
            (Is::Bytes, _) | (_, None) => self.all.bits(),
            (is, Some(values)) => whole_bits(values.into_iter(), is.width(width)),
        }
    }

    /// The bits of so many bytes of each view, all views together: what a
    /// description determines that fixes them, or gives them.
    pub(crate) fn bits_of(&self, bytes: usize) -> f64 {
        8.0 * bytes as f64 * self.leaf.views.len() as f64
    }

    /// What the bytes of the views cost but for these.
    pub(crate) fn bits_without(&self, counted: &Counts) -> f64 {
        let mut rest = self.all.clone();
        rest.less(counted);
        rest.bits()
    }
}

/// Bytes as they are told to people: in hexadecimal.
pub(crate) fn hex(bytes: &[u8]) -> String {
    let digits: Vec<String> = bytes.iter().map(|byte| format!("{byte:02x}")).collect();
    digits.join(" ")
}

/// A field of so many bytes in the place of a leaf, or of a part of it,
/// that keeps the condition of the leaf: it is there when there is room for
/// its own bytes, when the leaf is such a field.
fn keeps(leaf: &Leaf, attr: Attr, size: u64) -> Attr {
    match leaf.room {
        true => shape::when_room(attr, size),
        false => attr,
    }
}

/// The fields that take the place of a leaf, the last of them being what is
/// left of it after `taken` bytes: nothing when no view has more.
fn then_rest(leaf: &Leaf, mut seq: Vec<Attr>, taken: usize) -> Parts {
    let left = leaf.views.iter().any(|view| view.bytes.len() > taken);
    match &leaf.reach {
        _ if !left => {}
        Reach::Fixed(count) => {
            let left = count.saturating_sub(taken as u64);
            seq.push(keeps(leaf, shape::bytes(left), left));
        }
        Reach::ToEnd | Reach::Worked(_) => seq.push(shape::to_end()),
    }
    Parts {
        seq,
        types: Vec::new(),
    }
}

/// How many bytes two runs start with that are the same.
pub(crate) fn starts(one: &[u8], other: &[u8]) -> usize {
    one.iter().zip(other).take_while(|(a, b)| a == b).count()
}

/// How many bytes two runs end with that are the same.
pub(crate) fn ends(one: &[u8], other: &[u8]) -> usize {
    let both = one.iter().rev().zip(other.iter().rev());
    both.take_while(|(a, b)| a == b).count()
}

/// How many bytes every view shares with the first, at most
/// [`MAX_CONSTANT`]. None when there is one view only: a constant needs two
/// views, as nothing says of the bytes of one that they are always these.
pub(crate) fn shared(leaf: &Leaf, same: fn(&[u8], &[u8]) -> usize, reached: &mut Reached) -> usize {
    let [first, _, ..] = &leaf.views[..] else {
        return 0;
    };
    let least = |so_far: usize, view: &View| so_far.min(same(first.bytes, view.bytes));
    let shared = leaf.views.iter().fold(first.bytes.len(), least);
    if shared > MAX_CONSTANT {
        reached.at(&CONSTANT);
    }
    shared.min(MAX_CONSTANT)
}

/// `_io.size - _io.pos - count`: what is left of the stream, but its last
/// bytes.
pub(crate) fn all_but(count: usize) -> Expr {
    shape::less(shape::left(), count as u64)
}

/// Whether a leaf is the body of a record: bytes of a size that is worked
/// out, after a tag in their sequence.
pub(crate) fn is_body(leaf: &Leaf) -> bool {
    leaf.tag.is_some() && matches!(leaf.reach, Reach::Worked(_))
}

/// What numbers cost the coder of numbers of the scorer, one after the
/// other, when each is read from so many bits.
pub(crate) fn whole_bits(values: impl Iterator<Item = u64>, width: u32) -> f64 {
    let mut coder = Whole::new(width);
    values.map(|value| coder.take(value)).sum()
}

/// The same when the description allows so many values of the width.
fn among_bits(values: &[u64], width: u32, count: u128) -> f64 {
    let mut coder = Whole::among(width, count);
    values.iter().map(|value| coder.take(*value)).sum()
}

/// The field that a leaf is, when it is a number or bits, to say more of
/// it, and how many bits it has.
fn again(leaf: &Leaf) -> Option<(Attr, u32)> {
    let bytes = leaf.views.first()?.bytes.len();
    let field = match leaf.context.is {
        Is::Bytes => return None,
        Is::Number(prim) => shape::number(prim),
        Is::Bits { width, .. } => shape::bits(width),
    };
    Some((field, leaf.context.is.width(bytes)))
}

/// Whether numbers take two values at least.
fn varies(values: &[u64]) -> bool {
    values
        .first()
        .is_some_and(|first| values.iter().any(|value| value != first))
}

/// What the engines made of the leaves of a candidate.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Proposed {
    /// The moves, the one that would gain the most bits under the code that
    /// learns first: each is a candidate, not known to be possible. Many
    /// would lose bits.
    pub moves: Vec<Proposal>,
    /// How many moves each engine proposed: those of [`Proposed::moves`],
    /// each of which may be verified.
    pub drafted: BTreeMap<Kind, u64>,
    /// How many changes each engine drafted that the shapes refused: the
    /// place was not that of a leaf that takes the change, or an expression
    /// names the field that it would cut. They are no moves, and are not
    /// counted as proposed.
    pub refused: BTreeMap<Kind, u64>,
    /// How many more each engine would have proposed, that were withheld:
    /// claims that are not estimated to add to the evidence of the
    /// description. The gate is one for every move: over all the views,
    /// what the claim determines is not more than the bits that the
    /// description grows by to say it. It is what keeps from being said a
    /// rule that one file shows, or two. A claim that ties a number to how
    /// many bytes follow it goes through the same gate a second time, with
    /// what the bytes of the leaf do not show without it (`Draft::shown`).
    ///
    /// A claim that a field is there, or has so many bytes, says nothing of
    /// what they are: it has no such gate, and is judged by its value. So
    /// is a part that a number sizes. What the number is known to be is
    /// counted by the scorer for the first thing alone that it sizes, when
    /// nothing else is in the size: a part inside a body that is sized
    /// already is true and determines less.
    pub withheld: BTreeMap<Kind, u64>,
    pub reached: Reached,
}

/// A part of the work on one leaf: the moves that work in one part, all
/// together, or one part of a move that works in more, which is a line of
/// the table.
#[derive(Clone, Copy)]
enum Part {
    Together,
    Of(usize, usize),
}

/// The proposals of a part of the work on one leaf, in no order.
///
/// # Errors
///
/// When the description says something that a search has no rule for.
fn of_leaf(
    library: &Library,
    described: f64,
    leaf: &Leaf,
    sums: &Sums,
    part: Part,
) -> Result<Proposed, NoRule> {
    let mut proposed = Proposed::default();
    let reached = &mut proposed.reached;
    if leaf.place.types.len() >= MAX_DEPTH {
        if matches!(part, Part::Together) {
            reached.at(&DEPTH);
        }
        return Ok(proposed);
    }
    let mut seen = Seen::new(leaf, sums);
    seen.once = shape::once(library, &leaf.place);
    // The drafts of one part of a move of the table: each is of the kind
    // that the table gives the move.
    let mut drafts = Vec::new();
    let mut draft = |(kind, engine): &(Kind, &dyn Move), part: usize, reached: &mut Reached| {
        let of_move = drafts_of(*engine, &seen, part, reached);
        drafts.extend(of_move.into_iter().map(|draft| (*kind, draft)));
    };
    match part {
        Part::Together => {
            let together = |(_, engine): &&(Kind, &dyn Move)| engine.parts().get() == 1;
            for line in MOVES.iter().filter(together) {
                draft(line, 0, reached);
            }
            if leaf.context.is == Is::Bytes && leaf.context.more_before {
                reached.at(&BEFORE);
            }
        }
        Part::Of(line, part) => draft(&MOVES[line], part, reached),
    }
    let before = seen.now();
    let support = Support {
        seen: sums.files(),
        files: leaf.files(),
        views: leaf.views.len(),
    };
    for (kind, draft) in drafts {
        let place = &leaf.place;
        let signed = draft.signs();
        let before_it = library;
        let put = matches!(draft.change, Change::Parts(_));
        let library = match draft.change {
            Change::Parts(parts) => shape::put(library, place, parts),
            Change::Case(value) => shape::with_case(library, place, value),
            Change::Fields(fields) => shape::replace(library, place, fields),
            Change::Sized { size, number } => shape::with_sized(library, place, &size, number),
            Change::Switch {
                on,
                value,
                skip,
                number,
            } => shape::with_switch(library, place, &on, value, skip, number),
        }?;
        // The shapes refuse the change: there is nothing to verify.
        let Some(library) = library else {
            *proposed.refused.entry(kind).or_default() += 1;
            continue;
        };
        let grown = description_bits(&library) - described;
        let adds = Gains {
            structure: draft.determines - leaf.determined - grown,
            compression: before - draft.after - grown,
        };
        // The gate, the same for every move: what a claim determines, and
        // what the bytes of the leaf do not show without it, is more than
        // what it takes to say it.
        let gated = draft.claims.is_some_and(Says::of_the_bytes);
        let shown = draft
            .shown
            .map_or(draft.determines, |shown| shown.min(draft.determines));
        if gated && shown - leaf.determined <= grown {
            *proposed.withheld.entry(kind).or_default() += 1;
            continue;
        }
        *proposed.drafted.entry(kind).or_default() += 1;
        let words = format!("{}: {}", leaf.path, draft.words);
        let claim = |says: Says| {
            let place = match put {
                true => shape::put_at(before_it, &library, place, draft.at),
                false => Some(place.clone()),
            };
            let (kind, shown) = match signed.start || signed.end {
                true => (Kind::Signature, Shown::Rule),
                false => (kind, says.shown()),
            };
            let of_field = place.and_then(|place| Some((shape::path(&library, &place)?, place)));
            let (field, place) = of_field.ok_or_else(|| NoRule {
                what: "a claim that speaks of no field",
                at: words.clone(),
            })?;
            Ok(Claim {
                kind,
                field,
                words: words.clone(),
                files: support.files,
                views: support.views,
                determined_bits_a_file: (draft.determines - leaf.determined) / support.files as f64,
                share: shown.share(support),
                place,
            })
        };
        let claim = draft.claims.map(claim).transpose()?;
        proposed.moves.push(Proposal {
            kind,
            words,
            adds,
            place: place.clone(),
            library,
            claim,
            signed,
        });
    }
    Ok(proposed)
}

/// Every move of every leaf of a candidate.
///
/// # Errors
///
/// When the description says something that a search has no rule for
/// ([`NoRule`]): no move is proposed then, as one could be wrong.
pub fn proposals(
    library: &Library,
    leaves: &[Leaf],
    sums: &Sums,
    threads: NonZero<usize>,
) -> Result<Proposed, NoRule> {
    let described = description_bits(library);
    let mut work = Vec::new();
    for leaf in leaves.iter().filter(|leaf| !leaf.views.is_empty()) {
        work.push((leaf, Part::Together));
        for (line, (_, engine)) in MOVES.iter().enumerate() {
            let parts = match engine.takes(leaf.context.is) {
                true => engine.parts().get(),
                false => 0,
            };
            if parts > 1 {
                work.extend((0..parts).map(|part| (leaf, Part::Of(line, part))));
            }
        }
    }
    let mut all = Proposed::default();
    let mut no_rule = None;
    batch::in_order(
        work.len(),
        threads,
        |one| of_leaf(library, described, work[one].0, sums, work[one].1),
        |_, of_leaf| {
            let of_leaf = match of_leaf {
                Ok(of_leaf) => of_leaf,
                Err(why) => {
                    no_rule = Some(why);
                    return ControlFlow::Break(());
                }
            };
            all.moves.extend(of_leaf.moves);
            for (kind, count) in of_leaf.drafted {
                *all.drafted.entry(kind).or_default() += count;
            }
            for (kind, count) in of_leaf.refused {
                *all.refused.entry(kind).or_default() += count;
            }
            for (kind, count) in of_leaf.withheld {
                *all.withheld.entry(kind).or_default() += count;
            }
            all.reached.add(&of_leaf.reached);
            ControlFlow::Continue(())
        },
    );
    if let Some(why) = no_rule {
        return Err(why);
    }
    // The same files give the same order: what gains as much is told apart
    // by its move, then by its words.
    all.moves.sort_by(|one, other| {
        let by_gain = other.adds.compression.total_cmp(&one.adds.compression);
        by_gain.then_with(|| (one.kind, &one.words).cmp(&(other.kind, &other.words)))
    });
    Ok(all)
}

/// Leaves made by hand, for the tests of the moves.
#[cfg(test)]
pub(crate) mod testing {
    use trame_core::expr::Expr;
    use trame_core::prim::Prim;

    use crate::shape::{self, Place, Reach};
    use crate::views::{Before, Context, Is, Leaf, Tag, View};

    /// A number of one byte read before a leaf, and what it is worth in
    /// each view of the leaf.
    pub(crate) fn before(attr: usize, name: &str, values: &[u64]) -> Before {
        Before {
            attr,
            name: name.into(),
            is: Is::Number(Prim::from_name("u1").unwrap()),
            room: false,
            bytes: 1,
            between: 0,
            determined: 0.0,
            sizes: false,
            allowed: None,
            at: values.iter().map(|value| Some((*value, 0))).collect(),
        }
    }

    /// The body of a record, found in two files that are the same: its tag is
    /// 7, and its length 9.
    pub(crate) fn body(bytes: &[u8]) -> Leaf<'_> {
        let view = |file| View {
            file,
            start: 0,
            bytes,
            tag: Some(7),
        };
        let tag = Prim::from_name("u1").map(|prim| Tag { field: 0, prim });
        Leaf {
            path: "null::t1/f2".into(),
            place: Place {
                types: vec!["t1".into()],
                attr: 2,
            },
            reach: Reach::Worked(Expr::Name(shape::LENGTH.into())),
            room: false,
            tag,
            cases: 0,
            context: Context {
                before: vec![
                    before(0, shape::TAG, &[7, 7]),
                    before(1, shape::LENGTH, &[9, 9]),
                ],
                ..Context::default()
            },
            determined: 0.0,
            two_places: false,
            views: [0, 1].map(view).into(),
        }
    }
}

#[cfg(test)]
mod tests {
    use trame_core::model::Type;

    use super::testing::body;
    use super::*;
    use crate::shape::Place;
    use crate::views::Context;

    /// A leaf of the first type, found in these files: where each view
    /// starts, and how many bytes it has.
    fn first<'f>(files: &[&'f [u8]], views: &[(usize, usize, usize)]) -> Leaf<'f> {
        let view = |&(file, start, len): &(usize, usize, usize)| View {
            file,
            start,
            bytes: &files[file][start..start + len],
            tag: None,
        };
        Leaf {
            path: "null/f0".into(),
            place: Place {
                types: Vec::new(),
                attr: 0,
            },
            reach: Reach::ToEnd,
            room: false,
            tag: None,
            cases: 0,
            context: Context::default(),
            determined: 0.0,
            two_places: false,
            views: views.iter().map(view).collect(),
        }
    }

    #[test]
    fn a_leaf_is_at_an_end_of_the_file_when_it_is_there_in_every_file_seen() {
        let files: [&[u8]; 3] = [b"abcdef", b"abcd", b"abcdefgh"];
        let sums = Sums::of(&files);
        let ends = |leaf: &Leaf| {
            let mut seen = Seen::new(leaf, &sums);
            seen.once = true;
            (seen.at_start(), seen.at_end())
        };
        // From the first byte, to the last, and both.
        assert_eq!(
            ends(&first(&files, &[(0, 0, 2), (1, 0, 2), (2, 0, 2)])),
            (true, false)
        );
        assert_eq!(
            ends(&first(&files, &[(0, 2, 4), (1, 2, 2), (2, 2, 6)])),
            (false, true)
        );
        assert_eq!(
            ends(&first(&files, &[(0, 0, 6), (1, 0, 4), (2, 0, 8)])),
            (true, true)
        );
        // One file where it starts later, or ends sooner: neither.
        assert_eq!(
            ends(&first(&files, &[(0, 0, 2), (1, 1, 2), (2, 0, 2)])),
            (false, false)
        );
        assert_eq!(
            ends(&first(&files, &[(0, 2, 4), (1, 2, 2), (2, 2, 5)])),
            (false, false)
        );
        // A file that has no view of it: neither.
        assert_eq!(
            ends(&first(&files, &[(0, 0, 6), (2, 0, 8)])),
            (false, false)
        );
        // As many views as files, two of them in one file: neither.
        assert_eq!(
            ends(&first(&files, &[(0, 0, 6), (0, 0, 6), (2, 0, 8)])),
            (false, false)
        );
        // Nor with a view in every file, and two in one.
        let twice = [(0, 0, 6), (0, 0, 6), (1, 0, 4), (2, 0, 8)];
        assert_eq!(ends(&first(&files, &twice)), (false, false));
        // A leaf that the description may read many times in a file:
        // neither.
        let whole = first(&files, &[(0, 0, 6), (1, 0, 4), (2, 0, 8)]);
        let seen = Seen::new(&whole, &sums);
        assert_eq!((seen.at_start(), seen.at_end()), (false, false));
        // One file seen is no rule: neither. With two, both.
        let one = Sums::of(&files[..1]);
        let leaf = first(&files, &[(0, 0, 6)]);
        let mut seen = Seen::new(&leaf, &one);
        seen.once = true;
        assert_eq!((seen.at_start(), seen.at_end()), (false, false));
        let two = Sums::of(&files[..2]);
        let leaf = first(&files, &[(0, 0, 6), (1, 0, 4)]);
        let mut seen = Seen::new(&leaf, &two);
        seen.once = true;
        assert_eq!((seen.at_start(), seen.at_end()), (true, true));
    }

    #[test]
    fn the_table_has_each_move_once_under_the_name_of_its_module() {
        let kinds: Vec<Kind> = MOVES.iter().map(|(kind, _)| *kind).collect();
        assert_eq!(kinds, Kind::ALL);
        let names: Vec<&str> = Kind::ALL.iter().map(|kind| kind.name()).collect();
        let expected = [
            "prefix", "suffix", "chain", "case", "cut", "number", "whole", "bits", "sized",
            "switch", "constant", "oneof", "within", "rows",
        ];
        assert_eq!(names, expected);
        // A kind is told by its name, and the kinds are in the order of
        // the table: the signature, which is no move, after the moves.
        for kind in Kind::ALL.into_iter().chain([Kind::Signature]) {
            assert_eq!(serde_json::json!(kind), kind.name());
            assert_eq!(format!("{kind:?}").to_lowercase(), kind.name());
        }
        assert!(Kind::ALL.is_sorted() && Kind::ALL.iter().all(|kind| *kind < Kind::Signature));
        // The moves that take a leaf which is a number or bits, and the
        // parts that the work of each is done in.
        let takes = |is: Is| -> Vec<&str> {
            let takes = MOVES.iter().filter(|(_, engine)| engine.takes(is));
            takes.map(|(kind, _)| kind.name()).collect()
        };
        let of_values = ["oneof", "within"];
        let of_bytes: Vec<&str> = expected
            .into_iter()
            .filter(|name| !of_values.contains(name))
            .collect();
        assert_eq!(takes(Is::Bytes), of_bytes);
        let number = Is::Number(Prim::from_name("u1").unwrap());
        let of_number = ["whole", "bits", "constant", "oneof", "within"];
        assert_eq!(takes(number), of_number);
        assert_eq!(takes(Is::Bits { taken: 0, width: 4 }), of_number);
        let parts = |(_, engine): &(Kind, &dyn Move)| engine.parts().get();
        let parts: Vec<usize> = MOVES.iter().map(parts).collect();
        assert_eq!(parts, [1, 1, MAX_CUT + 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1]);
    }

    /// An engine that counts a bound, whichever it lists.
    struct Counts(&'static [Bound]);

    impl Move for Counts {
        fn bounds(&self) -> &'static [Bound] {
            self.0
        }

        fn drafts(&self, _seen: &Seen, _part: usize, reached: &mut Reached) -> Vec<Draft> {
            reached.at(&VALUES);
            Vec::new()
        }
    }

    #[test]
    fn a_bound_that_a_move_counts_is_one_that_it_lists() {
        let sums = Sums::of(&[b"abc", b"abc"]);
        let leaf = body(b"abc");
        let seen = Seen::new(&leaf, &sums);
        let mut reached = Reached::default();
        drafts_of(&Counts(&[CUT, VALUES]), &seen, 0, &mut reached);
        drafts_of(&Counts(&[VALUES]), &seen, 0, &mut reached);
        assert_eq!(reached.of("values"), 2);
        // Every move of the table goes through the same test, on every
        // leaf of every test.
        let unlisted = std::panic::catch_unwind(|| {
            let seen = Seen::new(&leaf, &sums);
            drafts_of(&Counts(&[CUT]), &seen, 0, &mut Reached::default());
        });
        assert!(unlisted.is_err());
        // A leaf that the move does not take counts nothing.
        let mut number = body(b"abc");
        number.context.is = Is::Number(Prim::from_name("u1").unwrap());
        let seen = Seen::new(&number, &sums);
        drafts_of(&Counts(&[VALUES]), &seen, 0, &mut reached);
        assert_eq!(reached.of("values"), 2);
    }

    #[test]
    fn a_signature_is_a_constant_that_a_change_puts_at_an_end_and_claims() {
        let both = Signed {
            start: true,
            end: true,
        };
        let draft = |seq: Vec<Attr>, claims: Option<Says>, signed: Signed| {
            let types = Vec::new();
            Draft {
                change: Change::Parts(Parts { seq, types }),
                claims,
                signed,
                ..Draft::new(String::new(), Change::Fields(Vec::new()), 0.0)
            }
        };
        let ends = |draft: Draft| {
            let signed = draft.signs();
            (signed.start, signed.end)
        };
        let (constant, rest) = (shape::constant(b"ab"), shape::to_end());
        let always = Some(Says::Always);
        let start = vec![constant.clone(), rest.clone()];
        assert_eq!(ends(draft(start.clone(), always, both)), (true, false));
        assert_eq!(
            ends(draft(vec![rest.clone(), constant.clone()], always, both)),
            (false, true)
        );
        assert_eq!(ends(draft(vec![constant], always, both)), (true, true));
        // What the engine does not say is none, nor what claims nothing,
        // nor what is no constant.
        let none = Signed::default();
        assert_eq!(ends(draft(start.clone(), always, none)), (false, false));
        assert_eq!(ends(draft(start, None, both)), (false, false));
        assert_eq!(ends(draft(vec![rest], always, both)), (false, false));
    }

    #[test]
    fn a_part_of_the_work_is_of_the_moves_that_take_the_leaf_each_once() {
        // Two records of a tag of one byte, a length of one byte and as
        // many bytes: a chain from the first byte.
        let bytes = [1u8, 2, 9, 9, 2, 3, 9, 9, 9];
        let sums = Sums::of(&[&bytes[..]; 2]);
        // The description has no such place: the shapes refuse each
        // draft, which says what was drafted, by move.
        let library = Library::alone(Type::default());
        let mut leaf = body(&bytes);
        let drafted = |leaf: &Leaf, part: Part| {
            let proposed = of_leaf(&library, 0.0, leaf, &sums, part).unwrap();
            assert!(proposed.moves.is_empty() && proposed.drafted.is_empty());
            proposed.refused
        };
        let chain = Kind::ALL.iter().position(|kind| *kind == Kind::Chain);
        let chain = chain.unwrap();
        // The moves that work in one part, together: the chain is not
        // among them.
        let together = drafted(&leaf, Part::Together);
        let kinds: Vec<Kind> = together.keys().copied().collect();
        assert_eq!(kinds, [Kind::Prefix, Kind::Case, Kind::Cut]);
        // Each part of the chain, apart: nothing but chains.
        let parts: Vec<u64> = (0..=MAX_CUT)
            .map(|from| {
                let of_part = drafted(&leaf, Part::Of(chain, from));
                assert!(of_part.keys().all(|kind| *kind == Kind::Chain));
                of_part.values().sum()
            })
            .collect();
        assert!(parts[0] >= 1, "{parts:?}");
        // All the work on the leaf: each draft once.
        let threads = NonZero::new(2).unwrap();
        let all = proposals(&library, std::slice::from_ref(&leaf), &sums, threads).unwrap();
        let mut expected = together.clone();
        expected.insert(Kind::Chain, parts.iter().sum());
        assert_eq!(all.refused, expected);
        // A leaf that is a number: the moves that take plain bytes only
        // draft nothing, whichever part of the work asks. Its views are the
        // same, and a constant is drafted.
        leaf.context.is = Is::Number(Prim::from_name("u1").unwrap());
        let constant = BTreeMap::from([(Kind::Constant, 1)]);
        assert_eq!(drafted(&leaf, Part::Together), constant);
        assert!(drafted(&leaf, Part::Of(chain, 0)).is_empty());
        let all = proposals(&library, std::slice::from_ref(&leaf), &sums, threads).unwrap();
        assert_eq!(all.refused, constant);
    }

    #[test]
    fn each_bound_has_a_name_and_a_count_of_its_own() {
        let bounds = bounds();
        let names: std::collections::BTreeSet<&str> = bounds.iter().map(|one| one.name).collect();
        let counts: std::collections::BTreeSet<&str> =
            bounds.iter().map(|one| one.reached).collect();
        assert_eq!((bounds.len(), names.len(), counts.len()), (16, 16, 16));
        // The times a bound is reached are counted under its own name, and
        // added up.
        let mut reached = Reached::none(&bounds);
        assert!(bounds.iter().all(|one| reached.of(one.reached) == 0));
        assert_eq!(serde_json::json!(reached).as_object().unwrap().len(), 16);
        reached.at(&VALUES);
        reached.at(&VALUES);
        reached.at(&DEPTH);
        let mut all = Reached::default();
        all.at(&DEPTH);
        all.add(&reached);
        all.add(&reached);
        assert_eq!(
            (all.of("values"), all.of("depth"), all.of("cases")),
            (4, 3, 0)
        );
        assert_eq!(reached.of("values"), 2);
    }

    #[test]
    fn a_leaf_as_deep_as_the_bound_is_left_as_it_is() {
        let bytes = *b"abcabc";
        let sums = Sums::of(&[&bytes[..]; 2]);
        let library = Library::alone(Type::default());
        let mut leaf = body(&bytes);
        leaf.place.types = vec!["t1".to_string(); MAX_DEPTH];
        let proposed = of_leaf(&library, 0.0, &leaf, &sums, Part::Together).unwrap();
        assert_eq!(
            (proposed.drafted.len(), proposed.reached.of("depth")),
            (0, 1)
        );
        // The shapes of chain of the same leaf do not count it again.
        let proposed = of_leaf(&library, 0.0, &leaf, &sums, Part::Of(2, 0)).unwrap();
        assert_eq!(
            (proposed.drafted.len(), proposed.reached.of("depth")),
            (0, 0)
        );
        leaf.place.types.pop();
        let proposed = of_leaf(&library, 0.0, &leaf, &sums, Part::Together).unwrap();
        assert_eq!(proposed.reached.of("depth"), 0);
        // Its moves are drafted. The description has no such place: the
        // shapes refuse each, which is counted apart, and none is a move
        // that is proposed.
        let refused = [(Kind::Prefix, 1), (Kind::Case, 1), (Kind::Cut, 5)];
        let refused = BTreeMap::from(refused);
        assert_eq!(proposed.refused, refused);
        assert_eq!((proposed.drafted.len(), proposed.moves.len()), (0, 0));
    }
}
