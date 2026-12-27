//! The moves: what a leaf of plain bytes may become, proposed from the
//! bytes that it covers in every file, each with an estimate of the bits it
//! would gain.
//!
//! No move knows a format. Each is an engine of proposal: it looks at the
//! views of one leaf and gives drafts, the fields that would take the place
//! of the leaf, with what the same bytes would cost then. The estimate uses
//! the coders of the scorer ([`trame_score::code`]) on the views, as the
//! scorer will on the files: the coders are exchangeable, so the bits of
//! the data are those that the scorer finds, when the candidate is
//! possible. The bits of the description are counted on the candidate
//! itself ([`trame_score::description_bits`]).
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
//!
//! The last four depend on what is around the leaf, the stream that holds
//! it and the fields read before it in its sequence: [`crate::more`] says
//! them, and what each claims. A number or bits that a move made is a leaf
//! still, for the moves that take one: `whole` and `bits`.
//!
//! A move claims only what the views show. A chain is proposed only when
//! the length of its records takes two values at least, all views
//! together: nothing shows that a number which never varies is a length. A
//! prefix or a suffix is proposed only when two views at least show the
//! same bytes: with one view nothing says that its bytes are constant. A
//! chain is proposed only when its walking is worth more than saying it:
//! the surprise of its walks, under a null model of bytes that have no such
//! structure, is more than the bits that the description grows by. That
//! null model is a first one, to confirm: the module of the chain says it.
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
//! same, records that walk, and a number put on a leaf whose size the
//! description does not fix, which claims the width. Every view of that
//! leaf had as many bytes as the number, and nothing in the description
//! says so: a file where the leaf has fewer is refused. A number put on
//! bytes of a fixed size claims nothing: it reads the same bytes.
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

use std::cell::OnceCell;
use std::collections::BTreeMap;
use std::num::NonZero;
use std::ops::ControlFlow;

use serde::Serialize;
use trame_cli::batch;
use trame_core::expr::Expr;
use trame_core::model::{Attr, Library};
use trame_core::prim::Prim;
use trame_score::code::Whole;
use trame_score::description_bits;

use crate::chain::chains;
use crate::more::{bits, sized, switch, whole, whole_bits};
use crate::outline::Signed;
use crate::shape::{self, NoRule, Parts, Reach};
use crate::views::{Counts, Is, Leaf, Sums, View};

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

/// The most records that a chain is walked for in one view. A view that has
/// more is of no chain: [`Reached`] counts, as `records`, the shapes of
/// chain given up there.
pub const MAX_RECORDS: usize = 1 << 16;

/// The most cases that a `switch-on` gets: [`Reached`] counts, as `cases`,
/// the leaves that got no case more, having as many.
pub const MAX_CASES: usize = 64;

/// How deep a type that a move changes may be nested in the first type:
/// [`Reached`] counts, as `depth`, the leaves that no move was proposed
/// for, being as deep.
pub const MAX_DEPTH: usize = 8;

/// The most bytes that a cut takes off the start of a leaf, that a chain
/// leaves before its first record, and that are left out of a leaf read by
/// the value of a field. [`Reached`] counts, as `cut`, the leaves that a
/// cut could be made further in: those are the leaves where a chain that
/// starts further in was not looked for either.
pub const MAX_CUT: usize = 8;

/// How many tag values are tried as the last of a chain: those that the
/// walks meet latest. [`Reached`] counts, as `stops`, the shapes of chain
/// from one offset whose walks all meet more tags.
pub const STOPS: usize = 6;

/// How many values of a field are tried at one time for the bytes of a
/// leaf: a case is proposed for those that hold the most bytes, and a
/// field that a leaf may be read by is tried with those and no others.
/// [`Reached`] counts, as `values`, the times that more values held bytes.
pub const CASES_AT_ONCE: usize = 16;

pub(crate) const CONSTANT: Bound = Bound {
    name: "max_constant",
    most: MAX_CONSTANT,
    reached: "constant",
};

pub(crate) const RECORDS: Bound = Bound {
    name: "max_records",
    most: MAX_RECORDS,
    reached: "records",
};

pub(crate) const CASES: Bound = Bound {
    name: "max_cases",
    most: MAX_CASES,
    reached: "cases",
};

pub(crate) const VALUES: Bound = Bound {
    name: "cases_at_once",
    most: CASES_AT_ONCE,
    reached: "values",
};

pub(crate) const CUT: Bound = Bound {
    name: "max_cut",
    most: MAX_CUT,
    reached: "cut",
};

pub(crate) const STOPPED: Bound = Bound {
    name: "stops",
    most: STOPS,
    reached: "stops",
};

pub(crate) const DEPTH: Bound = Bound {
    name: "max_depth",
    most: MAX_DEPTH,
    reached: "depth",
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

/// The bounds of the moves.
pub fn bounds() -> Vec<Bound> {
    use crate::more::{ROW, SIZED, SWITCHED};
    vec![
        CONSTANT, RECORDS, STOPPED, CASES, VALUES, CUT, DEPTH, ROW, SIZED, SWITCHED, BEFORE,
    ]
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

/// Which move, and which kind of claim.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Prefix,
    Suffix,
    Chain,
    Case,
    Cut,
    Number,
    /// The size of the stream, as a number ([`crate::more`]).
    Whole,
    /// Two fields of bits.
    Bits,
    /// The first bytes apart, as many as a field before says.
    Sized,
    /// Read by the value of a field before.
    Switch,
    /// No move of its own: the kind of the claim of a constant that is at
    /// an end of the file in every file seen, whichever move finds it. It
    /// is taken as a rule of the format, and not as a habit of the files
    /// seen.
    Signature,
}

impl Kind {
    /// The moves.
    pub const ALL: [Kind; 10] = [
        Kind::Prefix,
        Kind::Suffix,
        Kind::Chain,
        Kind::Case,
        Kind::Cut,
        Kind::Number,
        Kind::Whole,
        Kind::Bits,
        Kind::Sized,
        Kind::Switch,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Kind::Prefix => "prefix",
            Kind::Suffix => "suffix",
            Kind::Chain => "chain",
            Kind::Case => "case",
            Kind::Cut => "cut",
            Kind::Number => "number",
            Kind::Whole => "whole",
            Kind::Bits => "bits",
            Kind::Sized => "sized",
            Kind::Switch => "switch",
            Kind::Signature => "signature",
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

/// What an engine proposes for a leaf.
pub(crate) struct Draft {
    pub kind: Kind,
    /// What it does, in words.
    pub words: String,
    pub change: Change,
    /// The bits that the bytes of the leaf would take.
    pub after: f64,
    /// The kind of its claim, when it claims of every file something that
    /// a file never seen may not have.
    pub claims: Option<Kind>,
    /// The ends of the file where the constant that it claims is, when it
    /// is a signature.
    pub signed: Signed,
    /// For a move that is proposed only when what the views show is worth
    /// more than saying it: the surprise of what they show, in bits. The
    /// move is withheld, and is not counted as proposed, unless this is
    /// more than the bits that the description grows by
    /// ([`Proposed::withheld`]).
    pub shown: Option<f64>,
}

/// A candidate that a move proposes: it is not known to be possible yet.
#[derive(Clone, Debug, PartialEq)]
pub struct Proposal {
    pub kind: Kind,
    /// The leaf, and what the move does to it, in words.
    pub words: String,
    pub library: Library,
    /// The bits it would gain in all, data and description.
    pub estimate: f64,
    /// How many of the files seen have one view at least of the leaf that
    /// it changes.
    pub files: usize,
    /// The kind of its claim, when the move claims of every file something
    /// that a file never seen may not have: bytes that are always the same,
    /// records that walk, the width of a leaf whose size the description
    /// does not fix. It is the kind of the move, or
    /// [`Kind::Signature`] for a constant at an end of the file.
    pub claims: Option<Kind>,
    /// The ends of the file where the constant that it claims is, when it
    /// is a signature: the outline of the candidate says so there.
    pub signed: Signed,
}

/// A leaf as an engine sees it.
pub(crate) struct Seen<'a, 'f> {
    pub leaf: &'a Leaf<'f>,
    pub sums: &'a Sums,
    /// How many bytes of each value its views have in all.
    pub all: Counts,
    /// How many places of its views hold each pair of bytes, the first byte
    /// highest: counted when it is first asked for.
    pub pairs: OnceCell<Vec<u64>>,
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
        let pairs = OnceCell::new();
        Seen {
            leaf,
            sums,
            all,
            pairs,
            once: false,
        }
    }

    /// The share of the places of the views, all together, where bytes read
    /// as a tag of this width, one byte or two, are worth this value. A
    /// place is where so many bytes start in a view. One when there is no
    /// place.
    pub(crate) fn share(&self, width: usize, value: u64) -> f64 {
        let views = self.leaf.views.iter();
        let places: usize = views
            .map(|view| (view.bytes.len() + 1).saturating_sub(width))
            .sum();
        let at = usize::try_from(value).ok();
        let worth = match width {
            1 => at.and_then(|at| self.all.0.get(at).copied()),
            _ => {
                let count = || {
                    let mut pairs = vec![0u64; 1 << 16];
                    for view in &self.leaf.views {
                        for pair in view.bytes.windows(2) {
                            pairs[usize::from(pair[0]) << 8 | usize::from(pair[1])] += 1;
                        }
                    }
                    pairs
                };
                at.and_then(|at| self.pairs.get_or_init(count).get(at).copied())
            }
        };
        match places {
            0 => 1.0,
            places => worth.unwrap_or(0) as f64 / places as f64,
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

    /// The kind of the claim of a constant: a signature at an end of the
    /// file, and the kind of its move anywhere else.
    fn constant(&self, kind: Kind, signed: Signed) -> Option<Kind> {
        let at_end = signed.start || signed.end;
        Some(if at_end { Kind::Signature } else { kind })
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

/// The longest run of bytes that every view starts with, as a constant. At
/// the first byte of the file in every file seen, it is a signature. So it
/// is when it is the whole of a leaf that ends at the last byte of the
/// file in every file seen: the constant is then at that end, though it is
/// found as what the leaf starts with.
pub(crate) fn prefix(seen: &Seen, reached: &mut Reached) -> Vec<Draft> {
    let leaf = seen.leaf;
    let shared = shared(leaf, starts, reached);
    let Some(first) = leaf.views.first().filter(|_| shared > 0) else {
        return Vec::new();
    };
    let constant = &first.bytes[..shared];
    let whole = leaf.views.iter().all(|view| view.bytes.len() == shared);
    let signed = Signed {
        start: seen.at_start(),
        end: whole && seen.at_end(),
    };
    vec![Draft {
        kind: Kind::Prefix,
        words: format!("starts with the {shared} bytes {}", hex(constant)),
        change: Change::Parts(then_rest(leaf, vec![shape::constant(constant)], shared)),
        after: seen.bits_without(&seen.counts(|bytes| &bytes[..shared])),
        claims: seen.constant(Kind::Prefix, signed),
        signed,
        shown: None,
    }]
}

/// `_io.size - _io.pos - count`: what is left of the stream, but its last
/// bytes.
pub(crate) fn all_but(count: usize) -> Expr {
    shape::less(shape::left(), count as u64)
}

/// The longest run of bytes that every view ends with, as a constant, on a
/// leaf that goes to the end of its stream. What comes before it is given
/// the size that leaves it room. At the last byte of the file in every file
/// seen, it is a signature.
pub(crate) fn suffix(seen: &Seen, reached: &mut Reached) -> Vec<Draft> {
    let leaf = seen.leaf;
    if matches!(leaf.reach, Reach::Fixed(_)) {
        return Vec::new();
    }
    let shared = shared(leaf, ends, reached);
    // A leaf that is this run and no more starts with it: the prefix says
    // so.
    let more = leaf.views.iter().any(|view| view.bytes.len() > shared);
    let Some(first) = leaf.views.first().filter(|_| shared > 0 && more) else {
        return Vec::new();
    };
    let constant = &first.bytes[first.bytes.len() - shared..];
    let parts = Parts {
        seq: vec![shape::worked(all_but(shared)), shape::constant(constant)],
        types: Vec::new(),
    };
    // Something comes before it in one view at least: it is not at the
    // first byte of every file.
    let signed = Signed {
        start: false,
        end: seen.at_end(),
    };
    vec![Draft {
        kind: Kind::Suffix,
        words: format!("ends with the {shared} bytes {}", hex(constant)),
        change: Change::Parts(parts),
        after: seen.bits_without(&seen.counts(|bytes| &bytes[bytes.len() - shared..])),
        claims: seen.constant(Kind::Suffix, signed),
        signed,
        shown: None,
    }]
}

/// The first bytes of the leaf, as a leaf of their own. In a leaf whose
/// size the description does not fix, they are there when there is room
/// for them: the views all have as many, and nothing says that a leaf is
/// never shorter. [`MAX_CUT`] bytes at most.
pub(crate) fn cut(seen: &Seen, reached: &mut Reached) -> Vec<Draft> {
    let leaf = seen.leaf;
    let shortest = leaf.views.iter().map(|view| view.bytes.len()).min();
    let longest = leaf.views.iter().map(|view| view.bytes.len()).max();
    // Something is left after the cut, in one view at least.
    let room = shortest.unwrap_or(0);
    let room = room.min(longest.unwrap_or(0).saturating_sub(1));
    if room > MAX_CUT {
        reached.at(&CUT);
    }
    let most = room.min(MAX_CUT);
    let fixed = matches!(leaf.reach, Reach::Fixed(_));
    let draft = |first: usize| {
        let firsts = seen.counts(|bytes| &bytes[..first]);
        let apart = shape::bytes(first as u64);
        let apart = match fixed {
            true => keeps(leaf, apart, first as u64),
            false => shape::when_room(apart, first as u64),
        };
        Draft {
            kind: Kind::Cut,
            words: format!("its first {first} bytes apart"),
            change: Change::Parts(then_rest(leaf, vec![apart], first)),
            after: firsts.bits() + seen.bits_without(&firsts),
            claims: None,
            signed: Signed::default(),
            shown: None,
        }
    };
    (1..=most).map(draft).collect()
}

/// The number that a leaf of one, two or four bytes in every view is: of
/// the two orders, the one that costs less, and the first byte highest when
/// they cost the same. On a field that is there when there is room for it,
/// the number is there when there is room too. On a leaf whose size the
/// description does not fix, it is a claim: it claims the width.
pub(crate) fn number(seen: &Seen) -> Vec<Draft> {
    let leaf = seen.leaf;
    let width = leaf.views.first().map_or(0, |view| view.bytes.len());
    let names: &[&str] = match width {
        1 => &["u1"],
        2 => &["u2be", "u2le"],
        4 => &["u4be", "u4le"],
        _ => return Vec::new(),
    };
    if leaf.views.iter().any(|view| view.bytes.len() != width) {
        return Vec::new();
    }
    let cost = |prim: Prim| {
        let mut coder = Whole::new(8 * width as u32);
        let values = leaf.views.iter().filter_map(|view| prim.read(view.bytes));
        (prim, values.map(|value| coder.take(value)).sum::<f64>())
    };
    let costs = names
        .iter()
        .filter_map(|name| Prim::from_name(name))
        .map(cost);
    let least = costs.reduce(|best, one| match one.1 < best.1 {
        true => one,
        false => best,
    });
    let draft = |(prim, after): (Prim, f64)| Draft {
        kind: Kind::Number,
        words: format!("a number, {}", prim.name()),
        change: Change::Parts(Parts {
            seq: vec![keeps(leaf, shape::number(prim), width as u64)],
            types: Vec::new(),
        }),
        after,
        // Nothing but the views says that the leaf has so many bytes, when
        // the description does not fix its size: the number claims it.
        claims: (!matches!(leaf.reach, Reach::Fixed(_))).then_some(Kind::Number),
        signed: Signed::default(),
        shown: None,
    };
    least.map(draft).into_iter().collect()
}

/// Whether a leaf is the body of a record: bytes of a size that is worked
/// out, after a tag in their sequence.
pub(crate) fn is_body(leaf: &Leaf) -> bool {
    leaf.tag.is_some() && matches!(leaf.reach, Reach::Worked(_))
}

/// The bytes of one value more, as a type of their own: the bodies of one
/// tag value, on the body of a record that has a tag, and the bytes of one
/// value of the field that the leaf is read by, on a leaf that a move made
/// so ([`crate::more`]). One draft for each value, those that hold the most
/// bytes first, [`CASES_AT_ONCE`] at most.
pub(crate) fn case(seen: &Seen, reached: &mut Reached) -> Vec<Draft> {
    let leaf = seen.leaf;
    let body = is_body(leaf);
    // The field that the leaf is read by already. The body of a record is
    // read by its tag: so is its first case, and the others when it is.
    let read_by = leaf.context.on.and_then(|on| leaf.context.before.get(on));
    let read_by = read_by.filter(|_| leaf.cases > 0);
    let on = read_by.filter(|on| !body || on.name != shape::TAG);
    let by_tag = body && on.is_none() && (leaf.cases == 0 || read_by.is_some());
    if !by_tag && on.is_none() {
        return Vec::new();
    }
    if leaf.cases >= MAX_CASES {
        reached.at(&CASES);
        return Vec::new();
    }
    let mut held = BTreeMap::<u64, (usize, Counts)>::new();
    for (at, view) in leaf.views.iter().enumerate() {
        let value = match on {
            Some(on) => on.at.get(at).copied().flatten().map(|at| at.0),
            None => view.tag,
        };
        if let Some(value) = value {
            let (bytes, counts) = held.entry(value).or_default();
            *bytes += view.bytes.len();
            counts.add(&seen.sums.all(view));
        }
    }
    let mut values: Vec<(u64, (usize, Counts))> = held.into_iter().collect();
    values.sort_by_key(|(value, (bytes, _))| (std::cmp::Reverse(*bytes), *value));
    let words = |value: u64| match on {
        Some(on) => format!("the bytes of {} {value:#x} apart", on.name),
        None => format!("the bodies of the tag {value:#x} apart"),
    };
    let draft = |(value, (_, counts)): &(u64, (usize, Counts))| Draft {
        kind: Kind::Case,
        words: words(*value),
        change: Change::Case(*value),
        after: counts.bits() + seen.bits_without(counts),
        claims: None,
        signed: Signed::default(),
        shown: None,
    };
    if values.len() > CASES_AT_ONCE {
        reached.at(&VALUES);
    }
    values.iter().take(CASES_AT_ONCE).map(draft).collect()
}

/// What the engines made of the leaves of a candidate.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Proposed {
    /// The moves, the one that would gain the most bits in all first: each
    /// is a candidate, not known to be possible. Many would lose bits.
    pub moves: Vec<Proposal>,
    /// How many moves each engine proposed: those of [`Proposed::moves`],
    /// each of which may be verified.
    pub drafted: BTreeMap<Kind, u64>,
    /// How many changes each engine drafted that the shapes refused: the
    /// place was not that of a leaf that takes the change. They are no
    /// moves, and are not counted as proposed. None is expected: an
    /// engine drafts what the shapes take.
    pub refused: BTreeMap<Kind, u64>,
    /// How many more each engine would have proposed, that were withheld:
    /// what the views show was not worth the bits that say it
    /// ([`Draft::shown`]).
    pub withheld: BTreeMap<Kind, u64>,
    pub reached: Reached,
}

/// A part of the work on one leaf: the shapes of chain from one offset, or
/// every other move.
#[derive(Clone, Copy)]
enum Part {
    Chains(usize),
    Others,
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
        if matches!(part, Part::Others) {
            reached.at(&DEPTH);
        }
        return Ok(proposed);
    }
    let mut seen = Seen::new(leaf, sums);
    seen.once = shape::once(library, &leaf.place);
    let plain = leaf.context.is == Is::Bytes;
    let drafts = match part {
        Part::Chains(from) if plain => chains(&seen, from, reached),
        Part::Chains(_) => Vec::new(),
        Part::Others => {
            let mut drafts = Vec::new();
            if plain {
                drafts.extend(prefix(&seen, reached));
                drafts.extend(suffix(&seen, reached));
                drafts.extend(case(&seen, reached));
                drafts.extend(cut(&seen, reached));
                drafts.extend(number(&seen));
                drafts.extend(sized(&seen, reached));
                drafts.extend(switch(&seen, reached));
                if leaf.context.more_before {
                    reached.at(&BEFORE);
                }
            }
            drafts.extend(whole(&seen));
            drafts.extend(bits(&seen, reached));
            drafts
        }
    };
    let before = seen.now();
    let files = leaf.files();
    for draft in drafts {
        let place = &leaf.place;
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
            *proposed.refused.entry(draft.kind).or_default() += 1;
            continue;
        };
        let grown = description_bits(&library) - described;
        // What the views show is not worth saying.
        if draft.shown.is_some_and(|shown| shown <= grown) {
            *proposed.withheld.entry(draft.kind).or_default() += 1;
            continue;
        }
        *proposed.drafted.entry(draft.kind).or_default() += 1;
        proposed.moves.push(Proposal {
            kind: draft.kind,
            words: format!("{}: {}", leaf.path, draft.words),
            estimate: before - draft.after - grown,
            library,
            files,
            claims: draft.claims,
            signed: draft.signed,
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
        work.push((leaf, Part::Others));
        if leaf.context.is == Is::Bytes {
            work.extend((0..=MAX_CUT).map(|from| (leaf, Part::Chains(from))));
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
        let by_gain = other.estimate.total_cmp(&one.estimate);
        by_gain.then_with(|| (one.kind, &one.words).cmp(&(other.kind, &other.words)))
    });
    Ok(all)
}

#[cfg(test)]
mod tests {
    use trame_core::model::Type;

    use super::*;
    use crate::shape::Place;
    use crate::views::{Before, Context, Tag};

    /// A number of one byte read before a leaf, and what it is worth in
    /// each view of the leaf.
    fn before(attr: usize, name: &str, values: &[u64]) -> Before {
        Before {
            attr,
            name: name.into(),
            is: Is::Number(Prim::from_name("u1").unwrap()),
            room: false,
            bytes: 1,
            at: values.iter().map(|value| Some((*value, 0))).collect(),
        }
    }

    /// The body of a record, found once: its tag is 7, and its length 9.
    fn body(bytes: &[u8]) -> Leaf<'_> {
        let view = View {
            file: 0,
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
                before: vec![before(0, shape::TAG, &[7]), before(1, shape::LENGTH, &[9])],
                ..Context::default()
            },
            views: vec![view],
        }
    }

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
    fn a_leaf_with_as_many_cases_as_the_bound_gets_no_more() {
        let bytes = *b"abcabc";
        let sums = Sums::of(&[&bytes[..]]);
        let mut leaf = body(&bytes);
        let mut reached = Reached::default();
        let cases =
            |leaf: &Leaf, reached: &mut Reached| case(&Seen::new(leaf, &sums), reached).len();
        // It is read by its tag.
        leaf.context.on = Some(0);
        leaf.cases = MAX_CASES - 1;
        assert_eq!((cases(&leaf, &mut reached), reached.of("cases")), (1, 0));
        leaf.cases = MAX_CASES;
        assert_eq!((cases(&leaf, &mut reached), reached.of("cases")), (0, 1));
        // The same for a leaf that is read by another field.
        leaf.context.on = Some(1);
        assert_eq!((cases(&leaf, &mut reached), reached.of("cases")), (0, 2));
    }

    #[test]
    fn a_case_is_a_value_of_the_field_that_the_leaf_is_read_by() {
        let bytes = *b"abcabc";
        let sums = Sums::of(&[&bytes[..]]);
        let mut leaf = body(&bytes);
        let words = |leaf: &Leaf| {
            let drafts = case(&Seen::new(leaf, &sums), &mut Reached::default());
            let value = |draft: Draft| match draft.change {
                Change::Case(value) => (draft.words, value),
                _ => panic!("no case"),
            };
            drafts
                .into_iter()
                .map(value)
                .collect::<Vec<(String, u64)>>()
        };
        // The body of a record that is read by nothing yet, then by its
        // tag: a value of the tag.
        let by_tag = [("the bodies of the tag 0x7 apart".to_string(), 7)];
        assert_eq!(words(&leaf), by_tag);
        (leaf.cases, leaf.context.on) = (1, Some(0));
        assert_eq!(words(&leaf), by_tag);
        // Read by another field: a value of that field, and not of the
        // tag.
        leaf.context.on = Some(1);
        let by_field = [("the bytes of length 0x9 apart".to_string(), 9)];
        assert_eq!(words(&leaf), by_field);
        // Read by something that is no field before it: no case.
        leaf.context.on = None;
        assert_eq!(words(&leaf), []);
        leaf.context.on = Some(2);
        assert_eq!(words(&leaf), []);
        // A leaf that is no body of a record: by the field that it is read
        // by, and nothing before it is.
        (leaf.tag, leaf.context.on) = (None, Some(0));
        let by_field = [("the bytes of tag 0x7 apart".to_string(), 7)];
        assert_eq!(words(&leaf), by_field);
        leaf.cases = 0;
        assert_eq!(words(&leaf), []);
        // A view where the field was not read holds no case.
        (leaf.cases, leaf.context.before[0].at) = (1, vec![None]);
        assert_eq!(words(&leaf), []);
    }

    #[test]
    fn a_cut_that_could_be_made_further_in_than_the_bound_is_counted() {
        let sums = Sums::of(&[]);
        let cuts = |bytes: &[u8]| {
            let mut leaf = body(bytes);
            leaf.reach = Reach::ToEnd;
            let mut reached = Reached::default();
            let drafts = cut(&Seen::new(&leaf, &sums), &mut reached);
            (drafts.len(), reached.of("cut"))
        };
        // One byte is left after the last cut: no cut is left out.
        assert_eq!(cuts(&[0; 4]), (3, 0));
        assert_eq!(cuts(&[0; MAX_CUT + 1]), (MAX_CUT, 0));
        // One cut more could be made.
        assert_eq!(cuts(&[0; MAX_CUT + 2]), (MAX_CUT, 1));
        assert_eq!(cuts(&[0; 300]), (MAX_CUT, 1));
    }

    #[test]
    fn each_bound_has_a_name_and_a_count_of_its_own() {
        let bounds = bounds();
        let names: std::collections::BTreeSet<&str> = bounds.iter().map(|one| one.name).collect();
        let counts: std::collections::BTreeSet<&str> =
            bounds.iter().map(|one| one.reached).collect();
        assert_eq!((bounds.len(), names.len(), counts.len()), (11, 11, 11));
        // The times a bound is reached are counted under its own name, and
        // added up.
        let mut reached = Reached::none(&bounds);
        assert!(bounds.iter().all(|one| reached.of(one.reached) == 0));
        assert_eq!(serde_json::json!(reached).as_object().unwrap().len(), 11);
        reached.at(&CASES);
        reached.at(&CASES);
        reached.at(&DEPTH);
        let mut all = Reached::default();
        all.at(&DEPTH);
        all.add(&reached);
        all.add(&reached);
        assert_eq!(
            (all.of("cases"), all.of("depth"), all.of("values")),
            (4, 3, 0)
        );
        assert_eq!(reached.of("cases"), 2);
    }

    #[test]
    fn a_leaf_as_deep_as_the_bound_is_left_as_it_is() {
        let bytes = *b"abcabc";
        let sums = Sums::of(&[&bytes[..]]);
        let library = Library::alone(Type::default());
        let mut leaf = body(&bytes);
        leaf.place.types = vec!["t1".to_string(); MAX_DEPTH];
        let proposed = of_leaf(&library, 0.0, &leaf, &sums, Part::Others).unwrap();
        assert_eq!(
            (proposed.drafted.len(), proposed.reached.of("depth")),
            (0, 1)
        );
        // The shapes of chain of the same leaf do not count it again.
        let proposed = of_leaf(&library, 0.0, &leaf, &sums, Part::Chains(0)).unwrap();
        assert_eq!(
            (proposed.drafted.len(), proposed.reached.of("depth")),
            (0, 0)
        );
        leaf.place.types.pop();
        let proposed = of_leaf(&library, 0.0, &leaf, &sums, Part::Others).unwrap();
        assert_eq!(proposed.reached.of("depth"), 0);
        // Its moves are drafted. The description has no such place: the
        // shapes refuse each, which is counted apart, and none is a move
        // that is proposed.
        let refused = BTreeMap::from([(Kind::Case, 1), (Kind::Cut, 5)]);
        assert_eq!(proposed.refused, refused);
        assert_eq!((proposed.drafted.len(), proposed.moves.len()), (0, 0));
    }
}
