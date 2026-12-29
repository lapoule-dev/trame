//! What the scorer does with each thing that a description says: a rule, an
//! argument that it says nothing to the decoder, or no score at all.
//!
//! A description that says something for which nothing is written here has
//! no score: [`Unscored`] names what, and the field where it stands. It is
//! not an impossible description ([`Impossible`](crate::Impossible)), and
//! it is not a bad score: the scorer stops, and so does a search.
//!
//! The decoder runs the description as a reader does. What a reader has
//! when it evaluates an expression, the decoder has too: the values decoded
//! before, the length of the file, which is paid first, and where it is in
//! it. An expression that the run evaluates before it reads what depends on
//! it is therefore **known**: nothing is paid for it.
//!
//! # What a type says
//!
//! | What is said | What is done | Why |
//! |---|---|---|
//! | its name, the names of its fields, `doc` | nothing | a name says nothing of the bytes |
//! | evidence | nothing | it is about the search, not about the bytes |
//! | an enum, and its name on a field | nothing | it names values, and the run refuses none for it |
//! | imports, `ks-opaque-types` | nothing | they say where types are found |
//! | a type that nothing reaches from the first | nothing | no run reads it |
//! | byte order, bit order | rule | they are how a number is read: its value is paid, [`code::Whole`](crate::code::Whole) |
//! | a byte order that a value chooses | rule | known: the run chose it from values decoded before |
//! | a parameter, and its type | rule | known: the structure above handed it |
//! | a type parameter | rule | the type handed says what is read |
//! | a type that reads itself, a type read from several places | rule | its fields are paid each time they are read, by the same coders |
//!
//! # What a field says
//!
//! | What is said | What is done | Why |
//! |---|---|---|
//! | `contents` | rule: free | the run refuses other bytes |
//! | `contents` as a case of a `switch-on` | **no score** | the plan has one field for all the cases that are bytes, and nothing says which case a leaf is |
//! | a number, of bytes or of bits, a float | rule | paid by the coder of its field for its width; a float is the pattern of its bits, and every pattern is one that the run takes |
//! | bytes of a size, or to the end of the stream | rule | the size is known, and so is the end: each byte is paid by the coder of the field |
//! | a structure, a composite | rule | its fields pay; what it does not read of its size is paid as the bytes that no leaf paid |
//! | `switch-on` and its cases | rule | known: the decoder takes the case that the run took |
//! | `if` | rule | known |
//! | `repeat: expr`, `repeat: eos`, `repeat: until` | rule | the count is known, the end of the stream is, and the condition is one of the element decoded |
//! | `parent` | rule | known |
//! | `valid` that is an equality with what is known when the field is read | rule: free | the run refuses another value: see below |
//! | bytes that nothing explains (`-opaque`) | rule | it says that nothing is said: bytes |
//! | `valid`: `min`, `max`, `any-of`, `in-enum`, of a whole number or of bits, with constants | rule: one of the values allowed | the run refuses another value: see below |
//! | `valid` that is an equality with anything else, or of a float | **no score** | |
//! | `valid`: `min`, `max`, `any-of` that are not constants, or of a float, of bytes | **no score** | |
//! | `valid`: `expr` | **no score** | |
//! | `valid` on a structure, on a `switch-on`, on numbers read in a row | **no score** | |
//! | text (`type: str`) of a size, in any encoding | rule | paid as bytes: no run refuses bytes that are not in the encoding, so it determines nothing |
//! | bytes or text of a size with a terminator, or with padding | rule | paid as bytes: where the value ends in its bytes refuses none of them |
//! | a structure of a size with a terminator, or with padding | rule: what may come next | its bytes say where it ends, and so what is in it: see below |
//! | a terminator, `strz` | rule: what may come next | see below |
//! | `repeat` as many as are there | rule: what may come next | see below |
//! | `process`, layers, joined streams | **no score** | |
//! | a relation: a length, a count, an offset, a checksum | **no score** | |
//! | pieces of text: a constant, a run of bytes of a set, a choice, what is ahead, what is not there | rule: what may come next | see below |
//! | a meaning | rule | it says what the bytes are worth, and the run refuses none for it |
//! | a type that the description does not define | **no score** | |
//!
//! # What an instance says
//!
//! | What is said | What is done | Why |
//! |---|---|---|
//! | a value, and its condition | rule: nothing | known: it is worked out from what was decoded |
//! | an instance that is read: `pos`, `io` | **no score** | |
//!
//! # A value that an equality gives
//!
//! A field whose `valid` is an equality is free when the decoder can work
//! the value out before it reads the field, and when the value is its
//! bytes: a whole number, bits, or bytes of a size. The expression is then
//! made of literals, of the fields read before it in the same sequence, of
//! `_io.size`, of `_io.pos`, which is where the run is when it checks the
//! value, after the field, and of arithmetic on them: the nodes `Int`,
//! `Float`, `Str`, `Bool`, `EnumLit`, `Name`, `Member`, `Array`, `Unary`
//! and `Binary`. With any other node (`Ternary`, `Call`, `Index`, `Cast`,
//! `SizeOf`, `Interp`), or another name, there is no score.
//!
//! A float is not its value: `0.0` and `-0.0` are equal and are two
//! patterns of bits.
//!
//! # A value that is one of some
//!
//! A `valid` with `min`, `max`, `any-of` or `in-enum` says which values of
//! its type a whole number or bits may take: those from `min` to `max`,
//! that are in the list, and that the enum names, all at once. The run
//! refuses a file where the field is worth anything else, so the decoder,
//! which has the description, has the set, and the value is one of its
//! `K` values:
//!
//! - under the code of what the description allows, it costs `log2 K`
//!   bits, whatever its width: the `K` values share one, and nothing is
//!   given away. One value allowed costs nothing;
//! - under the code that learns, the coder of the field learns among the
//!   `K` values ([`code::Whole::among`](crate::code::Whole::among)): a
//!   value never seen costs `log2 K` where it cost its width, and the
//!   values that may come still add up to one. A claim of a set or of a
//!   range gives away nothing more than the first code already holds.
//!
//! `K` is counted in the type of the field: a bound outside it changes
//! nothing. The bounds and the values of the list are constants: an
//! expression that names something has no score here, since nothing of the
//! core gives what it is worth where the run checks it. A float has no
//! score either (its value is not its bits), nor bytes and text.
//!
//! # Text, repetitions and terminators
//!
//! Where a text ends, which alternative it takes, how often a piece of it
//! comes back and where a terminator stands are not known before the bytes
//! are read: the bytes say it. Nothing is paid for them apart. What is paid
//! is each byte that the run looks at, among those **that may come next**
//! there ([`crate::next`]): those with which the run goes on. A description
//! that says one of these things is run byte by byte, and:
//!
//! - under the code of what the description allows, the byte costs the
//!   logarithm of how many may come. A constant costs nothing; a byte of a
//!   run costs the logarithm of how many its set has, with those that may
//!   follow the run; the first byte of a choice that of how many bytes its
//!   alternatives start with;
//! - under the code that learns, it is paid by the coder of the place where
//!   the run stands, among those that may come
//!   ([`code::Among`](crate::code::Among));
//! - a leaf costs its bytes, and a byte that no leaf has, as a separator or
//!   a terminator, is explained when some byte may not come there;
//! - bytes that the run steps over without a look, of a size or to the end
//!   of the stream, are paid as they are anywhere, and so are the numbers
//!   and the bits of a field that nothing may give up for another
//!   ([`crate::next`]).
//!
//! A size, or the end of a stream, that is found out by reading is known to
//! nothing that counts before it is paid. A structure in bytes that a
//! terminator ends, or of which padding is taken off, has in it as many
//! elements, `_io.size` and lengths that fit as the bytes that are left to
//! it allow, and the decoder learns how many these are from the bytes
//! themselves. The run looks for the end first: it asks for each byte up to
//! it, any of 256, and what is in the structure is then read from bytes
//! that are known. What they are refused for is seen at the last byte only,
//! so such a structure determines little.
//!
//! Such a description that also has something that the run byte by byte
//! lacks (bytes that are decoded, or that an expression makes) has no
//! score.
//!
//! An alternative that has a name is a field, and what is said there is a
//! [`Construction`](crate::Construction). One that has none, or a name that
//! another has too, is told apart by nothing in a plan: what it says is
//! counted in the whole description, and in no construction.
//!
//! # An expression anywhere else
//!
//! In a size, a count, the condition of a repeat, `if`, `switch-on` and
//! its cases, the byte order that a value chooses, the value of an instance
//! and its condition, a parameter handed and `parent`, every node is known
//! as the run evaluates it, and nothing is paid for it.

use std::collections::{HashMap, HashSet};
use std::fmt;

use serde::Serialize;
use trame_core::expr::{Env, EvalError, Expr, Value, eval};
use trame_core::lower::{Lowered, Reading};
use trame_core::model::deps::Deps;
use trame_core::model::tree::Tree;
use trame_core::model::{
    Attr, Codec, Coding, Endian, Extent, InstanceBody, Library, Number, Process, Quantity, Repeat,
    Size, Text, Type, Valid, ValueType, What,
};
use trame_core::prim::Kind as NumberKind;

use crate::Impossible;
use crate::fit::{Fit, Hold, Sizes};
use crate::next::lacking;

/// Why a description has no score whatever the files: it says something
/// that the scorer has no rule for.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Unscored {
    /// What has no rule.
    pub construct: String,
    /// Where it stands: the type and the field, `first::nested/name`, or
    /// the type alone.
    pub at: String,
    /// Whether no rule is written for it, or one is and is wrong.
    pub lack: Lack,
}

/// Why something stops the scorer.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Lack {
    /// The description says it, and nothing is written for it: what is to
    /// be expected of a scorer that is not finished, whatever the files.
    Rule,
    /// The scorer is wrong about it: what it counts for the description is
    /// not what a run does. It is a fault to report, and depends on the
    /// files.
    Fault,
}

impl fmt::Display for Unscored {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let Unscored {
            construct,
            at,
            lack,
        } = self;
        match lack {
            Lack::Rule => write!(f, "the scorer has no rule for {construct}, in {at}"),
            Lack::Fault => write!(f, "an error of the scorer: {construct}, in {at}"),
        }
    }
}

impl std::error::Error for Unscored {}

/// Why a description has no score on files.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub enum NoScore {
    /// It says something that the scorer has no rule for: so it is
    /// whatever the files.
    Unscored(Unscored),
    /// It is not possible on the files seen.
    Impossible(Impossible),
}

impl fmt::Display for NoScore {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            NoScore::Unscored(why) => why.fmt(f),
            NoScore::Impossible(why) => why.fmt(f),
        }
    }
}

impl std::error::Error for NoScore {}

impl From<Unscored> for NoScore {
    fn from(why: Unscored) -> NoScore {
        NoScore::Unscored(why)
    }
}

impl From<Impossible> for NoScore {
    fn from(why: Impossible) -> NoScore {
        NoScore::Impossible(why)
    }
}

impl NoScore {
    /// Why the description is not possible on the files, when that is why
    /// it has no score.
    pub fn impossible(&self) -> Option<&Impossible> {
        match self {
            NoScore::Impossible(why) => Some(why),
            NoScore::Unscored(_) => None,
        }
    }

    /// What the scorer has no rule for, or is wrong about ([`Lack`]), when
    /// that is why there is no score.
    pub fn unscored(&self) -> Option<&Unscored> {
        match self {
            NoScore::Unscored(why) => Some(why),
            NoScore::Impossible(_) => None,
        }
    }

    /// Whether the engine, or the run that tells which bytes may come, gave
    /// up on a file ([`Why::GaveUp`](crate::Why::GaveUp)): the description
    /// may be possible, and what it says of the file is not known.
    pub fn gave_up(&self) -> bool {
        match self {
            NoScore::Unscored(_) => false,
            NoScore::Impossible(why) => why.gave_up(),
        }
    }
}

pub(crate) fn no(construct: impl Into<String>, at: &str) -> Unscored {
    Unscored {
        construct: construct.into(),
        at: at.to_string(),
        lack: Lack::Rule,
    }
}

/// An error of the scorer.
pub(crate) fn wrong(construct: impl Into<String>, at: &str) -> Unscored {
    Unscored {
        lack: Lack::Fault,
        ..no(construct, at)
    }
}

/// What a field of a plan pays.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Pay {
    /// What it reads, by the coder of its field.
    Read,
    /// Nothing: the description fixes its bytes, or gives its value.
    Fixed,
    /// A value that is one of so many that the description allows, by the
    /// coder of its field among them.
    Among(u128),
}

/// The values that a `valid` allows, beside those of the type.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Allowed {
    pub(crate) least: Option<i128>,
    pub(crate) most: Option<i128>,
    /// The values of `any-of`, and those that an enum names.
    pub(crate) listed: Option<Vec<i128>>,
    pub(crate) named: Option<Vec<i128>>,
}

impl Allowed {
    /// Whether a value is allowed.
    pub(crate) fn has(&self, value: i128) -> bool {
        let within = |values: &Option<Vec<i128>>| match values {
            None => true,
            Some(values) => values.contains(&value),
        };
        self.least.is_none_or(|least| value >= least)
            && self.most.is_none_or(|most| value <= most)
            && within(&self.listed)
            && within(&self.named)
    }

    /// How many values from `low` to `high`, which are those of a type, are
    /// allowed.
    pub(crate) fn count(&self, low: i128, high: i128) -> u128 {
        let runs = self.runs(low, high).into_iter();
        runs.map(|(first, last)| last.abs_diff(first) + 1).sum()
    }

    /// The values from `low` to `high` that are allowed: those that follow
    /// one another from the first to the last, for each run of them.
    pub(crate) fn runs(&self, low: i128, high: i128) -> Vec<(i128, i128)> {
        let low = self.least.map_or(low, |least| least.max(low));
        let high = self.most.map_or(high, |most| most.min(high));
        if low > high {
            return Vec::new();
        }
        let within = |values: &[i128], other: Option<&Vec<i128>>| {
            let mut kept: Vec<i128> = values.to_vec();
            kept.retain(|value| (low..=high).contains(value));
            kept.retain(|value| other.is_none_or(|other| other.contains(value)));
            kept.sort_unstable();
            let mut runs: Vec<(i128, i128)> = Vec::new();
            for value in kept {
                match runs.last_mut() {
                    Some((_, last)) if value - *last <= 1 => *last = value,
                    _ => runs.push((value, value)),
                }
            }
            runs
        };
        match (&self.listed, &self.named) {
            (None, None) => vec![(low, high)],
            (Some(listed), named) => within(listed, named.as_ref()),
            (None, Some(named)) => within(named, None),
        }
    }
}

/// An environment that names nothing: what an expression is worth when it
/// is a constant.
struct Constant;

impl Env for Constant {
    fn name(&self, name: &str) -> Result<Value, EvalError> {
        Err(EvalError::UnknownName(name.to_string()))
    }
}

/// The whole number that a constant is.
fn constant(expr: &Expr, of: &str, at: &str) -> Result<i128, Unscored> {
    match eval(expr, &Constant) {
        Ok(Value::Int(value)) => Ok(value),
        Ok(_) => Err(no(format!("{of} that is not a whole number"), at)),
        Err(_) => Err(no(format!("{of} that is not a constant"), at)),
    }
}

/// Something that a description says of the bytes of a field, and that it
/// would read the same files without, and more.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Says {
    /// What the bytes are (`contents`).
    Contents,
    /// Which values are allowed (`valid`).
    Valid,
}

impl Says {
    pub(crate) fn name(self) -> &'static str {
        match self {
            Says::Contents => "contents",
            Says::Valid => "valid",
        }
    }
}

/// Where a description says something of the bytes of a field.
#[derive(Clone, Debug)]
pub(crate) struct Stated<'a> {
    pub says: Says,
    /// The type that holds the field, as the tree of the library numbers
    /// it, the place of the field in its sequence, and for an alternative
    /// of a text, its place among those of the field, and so on inwards.
    pub ty: usize,
    pub place: Vec<usize>,
    pub attr: &'a Attr,
}

/// What a description says, once every thing it says has a rule.
pub(crate) struct Said<'a> {
    /// The attributes, by the path of their fields in a plan:
    /// `first::nested/name`. None for a path that several have, as the
    /// alternatives without a name of a text have that of its field.
    places: HashMap<String, Option<&'a Attr>>,
    /// The paths of the alternatives of a text, and of the fields that
    /// choose: what is read there may be given up for the next one.
    chosen: HashSet<String>,
    /// The instances that are computed, by the same path.
    computed: HashSet<String>,
    /// The values that a `valid` allows, by the same path.
    allowed: HashMap<String, Allowed>,
    /// What is said of the bytes of a field, with the path of the field: in
    /// the order of the types, then of their fields.
    pub(crate) stated: Vec<(String, Stated<'a>)>,
    /// The whole numbers that size a field after them, by the same path
    /// ([`crate::fit`]).
    fits: HashMap<String, Fit>,
    /// The fields that are read in bytes of their own, by the same path.
    own: HashSet<String>,
    /// The fields that are repeated to the end of their stream, by the
    /// same path, with the bytes that one element takes at least.
    to_end: HashMap<String, u64>,
    /// Whether something is said that takes what may come next at each byte
    /// ([`crate::next`]): text, a terminator, a repeat of as many as are
    /// there.
    asks: bool,
}

/// What the fields of the plan of a description pay, and what each is to
/// the bytes that are left where it is read.
pub(crate) struct Ruled {
    pub pay: Vec<Pay>,
    /// For a whole number that sizes a field after it, what it sizes.
    pub fits: Vec<Option<Fit>>,
    /// For a field that is one of the values that a `valid` allows, which
    /// they are.
    pub allowed: Vec<Option<Allowed>>,
    pub holds: Vec<Hold>,
    /// Whether something is said that takes what may come next at each byte
    /// ([`crate::next`]).
    pub asks: bool,
    /// The fields that may be given up for another: a number is then read
    /// byte by byte.
    pub chosen: Vec<bool>,
}

/// Whether everything that a description says has a rule. It reads no file.
pub fn ruled(library: &Library) -> Result<(), Unscored> {
    let said = Said::of(library)?;
    match trame_cli::Parser::new(library, trame_cli::Engine::Reference) {
        Ok(parser) => said.rules(parser.lowered()).map(drop),
        // A description without a parser is not possible, and that is said
        // when it is scored.
        Err(_) => Ok(()),
    }
}

/// What each field of the plan of a description pays.
pub(crate) fn rules(library: &Library, lowered: &Lowered) -> Result<Ruled, Unscored> {
    Said::of(library)?.rules(lowered)
}

/// The first form of a `valid` that says which values are allowed, by its
/// name.
fn set_of(valid: &Valid) -> Option<&'static str> {
    match valid {
        _ if valid.min.is_some() => Some("`valid/min`"),
        _ if valid.max.is_some() => Some("`valid/max`"),
        _ if !valid.any_of.is_empty() => Some("`valid/any-of`"),
        _ if valid.in_enum => Some("`valid/in-enum`"),
        _ => None,
    }
}

/// The values that the `valid` of a field allows, when it says so.
fn allowed(tree: &Tree, ty: usize, attr: &Attr, at: &str) -> Result<Option<Allowed>, Unscored> {
    let Some(valid) = &attr.valid else {
        return Ok(None);
    };
    if set_of(valid).is_none() {
        return Ok(None);
    }
    let bound = |bound: &Option<Expr>, of: &str| match bound {
        None => Ok(None),
        Some(bound) => constant(bound, of, at).map(Some),
    };
    let listed = valid.any_of.iter();
    let listed: Result<Vec<i128>, Unscored> = listed
        .map(|one| constant(one, "`valid/any-of`", at))
        .collect();
    let named = match (valid.in_enum, &attr.enum_name) {
        (false, _) => None,
        (true, None) => return Err(no("`valid/in-enum` without an enum", at)),
        (true, Some(name)) => {
            let found = tree.find_enum(ty, name);
            let found =
                found.ok_or_else(|| no("`valid/in-enum` of an enum that is not found", at))?;
            Some(found.values.iter().map(|(value, _)| *value).collect())
        }
    };
    Ok(Some(Allowed {
        least: bound(&valid.min, "`valid/min`")?,
        most: bound(&valid.max, "`valid/max`")?,
        listed: (!valid.any_of.is_empty()).then_some(listed?),
        named,
    }))
}

/// The name of a node of an expression.
fn node(expr: &Expr) -> &'static str {
    match expr {
        Expr::Int(_) => "an integer",
        Expr::Float(_) => "a float",
        Expr::Str(_) => "a text",
        Expr::Bool(_) => "a truth",
        Expr::Name(_) => "a name",
        Expr::EnumLit { .. } => "a label of an enum",
        Expr::Array(_) => "a list",
        Expr::Unary(..) => "an operator on one value",
        Expr::Binary(..) => "an operator on two values",
        Expr::Ternary(..) => "a choice (`?:`)",
        Expr::Member(..) => "a name after a dot",
        Expr::Call(..) => "a method",
        Expr::Index(..) => "an element of a list",
        Expr::Cast(..) => "a cast",
        Expr::SizeOf { .. } => "the size of a type",
        Expr::Interp(_) => "a text with values in it",
    }
}

/// The path of a field without what its type was handed: the composite
/// `list<u4be>/count` is the field `list/count`.
fn plain(path: &str) -> String {
    let mut depth = 0usize;
    let mut out = String::with_capacity(path.len());
    for letter in path.chars() {
        match letter {
            '<' => depth += 1,
            '>' => depth = depth.saturating_sub(1),
            letter if depth == 0 => out.push(letter),
            _ => {}
        }
    }
    out
}

/// Whether an attribute says something that takes what may come next at
/// each byte: how far it goes is then told by the bytes themselves.
fn asks(attr: &Attr) -> bool {
    // Whether how many bytes it is read in says something of them. Bytes
    // and text are what they are, wherever they end.
    fn counts(what: &What) -> bool {
        match what {
            What::Bytes | What::Str { .. } | What::Opaque => false,
            What::Switch(switch) => switch.cases.iter().any(|(_, one)| counts(one)),
            What::Magic(_)
            | What::Number(_)
            | What::Bits { .. }
            | What::User { .. }
            | What::Composite { .. }
            | What::TypeParam(_)
            | What::Text(_) => true,
        }
    }
    let cut = match &attr.extent {
        None => false,
        Some(Extent::Terminated(_)) => true,
        Some(Extent::Sized {
            terminator,
            pad_right,
            ..
        }) => (terminator.is_some() || pad_right.is_some()) && counts(&attr.what),
    };
    fn what(one: &What) -> bool {
        match one {
            What::Text(_) => true,
            What::Str { zero_ended, .. } => *zero_ended,
            What::Composite { types, .. } => types.iter().any(what),
            What::Switch(switch) => switch.cases.iter().any(|(_, one)| what(one)),
            What::Number(_)
            | What::Bits { .. }
            | What::Magic(_)
            | What::Bytes
            | What::User { .. }
            | What::TypeParam(_)
            | What::Opaque => false,
        }
    }
    what(&attr.what) || cut || matches!(attr.repeat, Some(Repeat::Many { .. }))
}

impl<'a> Said<'a> {
    pub(crate) fn of(library: &'a Library) -> Result<Said<'a>, Unscored> {
        // First: what follows calls itself as deep as an expression goes.
        crate::deep::within(library)?;
        let tree = Tree::new(library);
        let mut said = Said {
            places: HashMap::new(),
            chosen: HashSet::new(),
            computed: HashSet::new(),
            allowed: HashMap::new(),
            stated: Vec::new(),
            fits: HashMap::new(),
            own: HashSet::new(),
            to_end: HashMap::new(),
            asks: false,
        };
        let Some(&first) = tree.roots().first() else {
            return Ok(said);
        };
        // The types that a run may read: the first, and those it reaches.
        let deps = Deps::of(&tree);
        let sizes = Sizes::of(&tree, &deps);
        let mut read = deps.reachable(first);
        if !read.contains(&first) {
            read.push(first);
        }
        for ty in read {
            said.ty(&tree, &sizes, ty)?;
        }
        Ok(said)
    }

    fn ty(&mut self, tree: &Tree<'a>, sizes: &Sizes, index: usize) -> Result<(), Unscored> {
        let ty: &'a Type = tree.nodes()[index].ty;
        let at = &tree.path(index);
        match &ty.endian {
            // How a number is read, which its reading holds.
            None | Some(Endian::Fixed(_)) => {}
            // Known: the run chose it.
            Some(Endian::Switch(_)) => {}
        }
        for param in &ty.params {
            match &param.ty {
                None => {}
                // What is handed is known, whatever it is.
                Some(
                    ValueType::Number(_)
                    | ValueType::Bits(_)
                    | ValueType::Bool
                    | ValueType::Str
                    | ValueType::Bytes
                    | ValueType::Struct
                    | ValueType::Io
                    | ValueType::Any
                    | ValueType::User(_)
                    | ValueType::Array(_),
                ) => {}
            }
        }
        for (place, attr) in ty.seq.iter().enumerate() {
            let name = match &attr.id {
                Some(id) => id.clone(),
                None => format!("_unnamed{place}"),
            };
            let path = format!("{at}/{name}");
            let stated = Stated {
                says: Says::Valid,
                ty: index,
                place: vec![place],
                attr,
            };
            self.field(tree, stated, &ty.seq[..place], &path)?;
            if let Some(fit) = Fit::of(sizes, index, place) {
                self.fits.insert(path.clone(), fit);
            }
            let layered = attr.process.is_some() || !attr.layers.is_empty();
            if attr.extent.is_some() || layered || attr.joined.is_some() {
                self.own.insert(path.clone());
            }
            if attr.repeat == Some(Repeat::ToEnd) {
                self.to_end.insert(path.clone(), sizes.round(index, attr));
            }
        }
        for instance in &ty.instances {
            let path = format!("{at}/{}", instance.id);
            match &instance.body {
                // Known: worked out from what was decoded.
                InstanceBody::Value { .. } => {
                    self.computed.insert(path);
                }
                InstanceBody::Read { pos, io, .. } => {
                    let how = match (pos, io) {
                        (_, Some(_)) => "an instance that is read in a stream (`io`)",
                        (Some(_), None) => "an instance that is read at a position (`pos`)",
                        (None, None) => "an instance that is read",
                    };
                    return Err(no(how, &path));
                }
            }
        }
        Ok(())
    }

    /// A field of a sequence or an alternative of a text, whose path is
    /// `path`: what is said there, then in the alternatives that it holds.
    fn field(
        &mut self,
        tree: &Tree<'a>,
        here: Stated<'a>,
        before: &'a [Attr],
        path: &str,
    ) -> Result<(), Unscored> {
        let attr = here.attr;
        self.attr(attr, before, path)?;
        self.asks |= asks(attr);
        // The path of another: nothing is said of what it is.
        let alone = !self.places.contains_key(path);
        self.places.insert(path.to_string(), alone.then_some(attr));
        if let Some(allowed) = allowed(tree, here.ty, attr, path)? {
            self.allowed.insert(path.to_string(), allowed);
        }
        let said = [
            (matches!(attr.what, What::Magic(_)), Says::Contents),
            (attr.valid.is_some(), Says::Valid),
        ];
        for (_, says) in said.into_iter().filter(|(said, _)| *said) {
            let stated = Stated {
                says,
                ..here.clone()
            };
            self.stated.push((path.to_string(), stated));
        }
        let What::Text(Text::Choice(alternatives)) = &attr.what else {
            return Ok(());
        };
        self.chosen.insert(path.to_string());
        let holder = path.rsplit_once('/').map_or(path, |(holder, _)| holder);
        for (place, alternative) in alternatives.iter().enumerate() {
            let path = match &alternative.id {
                Some(id) => format!("{holder}/{id}"),
                None => path.to_string(),
            };
            self.chosen.insert(path.clone());
            let mut stated = here.clone();
            stated.place.push(place);
            stated.attr = alternative;
            self.field(tree, stated, before, &path)?;
        }
        Ok(())
    }

    fn attr(&self, attr: &'a Attr, before: &[Attr], at: &str) -> Result<(), Unscored> {
        self.what(&attr.what, before, false, at)?;
        match &attr.extent {
            None => {}
            // The size is known, and so is the end of the stream. Where the
            // value ends in its bytes refuses none of them, and is found
            // out by the run where something counts on it.
            Some(Extent::Sized {
                size: Size::Bytes(_) | Size::ToEnd,
                terminator: _,
                pad_right: _,
            }) => {}
            Some(Extent::Terminated(_)) => {}
        }
        match &attr.process {
            None => {}
            Some(Process::Xor(_)) => return Err(no("`process: xor`", at)),
            Some(Process::Rol(_)) => return Err(no("`process: rol`", at)),
            Some(Process::Ror(_)) => return Err(no("`process: ror`", at)),
            Some(Process::Zlib) => return Err(no("`process: zlib`", at)),
            Some(Process::Custom { name, .. }) => {
                return Err(no(format!("`process: {name}`"), at));
            }
        }
        if let Some(valid) = &attr.valid {
            if valid.expr.is_some() {
                return Err(no("`valid/expr`", at));
            }
            match &attr.what {
                What::Number(_) | What::Bits { .. } => {}
                What::Magic(_) | What::Bytes => {
                    if let Some(form) = set_of(valid) {
                        return Err(no(format!("{form} on bytes"), at));
                    }
                }
                What::Str { .. } | What::Text(_) => return Err(no("`valid` on text", at)),
                What::User { .. } | What::Composite { .. } | What::TypeParam(_) => {
                    return Err(no("`valid` on a structure", at));
                }
                What::Switch(_) => return Err(no("`valid` on a `switch-on`", at)),
                What::Opaque => return Err(no("`valid` on bytes that nothing explains", at)),
            }
            if let Some(equal) = &valid.eq {
                given(equal, before, at)?;
            }
        }
        match &attr.repeat {
            None => {}
            // Known: a count, the end of the stream, and a condition on the
            // element that was decoded.
            Some(Repeat::Times(_) | Repeat::ToEnd | Repeat::Until(_) | Repeat::Many { .. }) => {}
        }
        if let Some(relation) = &attr.relation {
            let what = match relation.of.first() {
                None => "a relation",
                Some(Quantity::Len(_)) => "a relation: a length",
                Some(Quantity::Count(_)) => "a relation: a count",
                Some(Quantity::Offset(_)) => "a relation: an offset",
                Some(Quantity::Checksum { .. }) => "a relation: a checksum",
            };
            return Err(no(what, at));
        }
        if let Some(layer) = attr.layers.first() {
            let codec = |codec: &Codec| match codec {
                Codec::Base64(_) => "base64",
                Codec::Hex => "hex",
                Codec::Zlib => "zlib",
                Codec::Gzip => "gzip",
                Codec::Deflate => "deflate",
                Codec::Lz4 => "lz4",
                Codec::Lz4Block => "lz4 in blocks",
                Codec::Zstd => "zstd",
                Codec::Snappy => "snappy",
                Codec::Json => "JSON",
                Codec::Yaml => "YAML",
            };
            let what = match &layer.codec {
                Coding::Fixed(one) => format!("a layer: {}", codec(one)),
                Coding::Switch(_) => "a layer that a value chooses".to_string(),
            };
            return Err(no(what, at));
        }
        if attr.joined.is_some() {
            return Err(no("joined streams", at));
        }
        // `if`, `parent`: known. The name, the name of an enum, a meaning and
        // evidence say nothing of the bytes.
        Ok(())
    }

    /// What a field is. `case`: it is one case of a `switch-on`.
    fn what(&self, what: &'a What, before: &[Attr], case: bool, at: &str) -> Result<(), Unscored> {
        match what {
            What::Magic(_) if case => Err(no("`contents` as a case of a `switch-on`", at)),
            What::Magic(_) | What::Bytes | What::Bits { .. } | What::Opaque => Ok(()),
            What::Number(Number::Exact(_) | Number::Default { .. }) => Ok(()),
            What::Str { .. } => Ok(()),
            // Its arguments are known. The type is one that is read, and is
            // looked at as such.
            What::User { .. } | What::TypeParam(_) => Ok(()),
            What::Composite { types, .. } => {
                let mut types = types.iter();
                types.try_for_each(|one| self.what(one, before, case, at))
            }
            What::Switch(switch) => {
                let mut cases = switch.cases.iter();
                cases.try_for_each(|(_, one)| self.what(one, before, true, at))
            }
            What::Text(Text::Run { .. }) => Ok(()),
            What::Text(Text::Choice(alternatives)) => {
                let mut alternatives = alternatives.iter();
                alternatives.try_for_each(|one| self.attr(one, before, at))
            }
            What::Text(Text::Ahead(one) | Text::Not(one)) => self.what(one, before, case, at),
        }
    }

    /// What each field of a plan pays.
    pub(crate) fn rules(&self, lowered: &Lowered) -> Result<Ruled, Unscored> {
        let paths = lowered.plan.fields.iter();
        let fields = paths.zip(&lowered.fields);
        let mut ruled = Ruled {
            pay: Vec::new(),
            fits: Vec::new(),
            allowed: Vec::new(),
            holds: Vec::new(),
            asks: self.asks,
            chosen: Vec::new(),
        };
        if let Some((what, rule)) = lacking(&lowered.plan).filter(|_| self.asks) {
            return Err(no(format!("{what} with text"), rule));
        }
        for (path, field) in fields {
            let pay = self.pay(path, &field.reading)?;
            let plain = plain(path);
            let whole = matches!(field.reading, Reading::Number(_) | Reading::Bits { .. });
            let fit = self.fits.get(&plain).filter(|_| whole);
            let allowed = || self.allowed.get(&plain).cloned();
            let allowed = allowed().filter(|_| matches!(pay, Pay::Among(_)));
            ruled
                .fits
                .push(fit.map(|fit| fit.clone().allowing(allowed.clone())));
            ruled.allowed.push(allowed);
            ruled.holds.push(match field.reading {
                Reading::Structure if self.own.contains(&plain) => Hold::Own,
                Reading::Array => self
                    .to_end
                    .get(&plain)
                    .map_or(Hold::Same, |least| Hold::ToEnd(*least)),
                _ => Hold::Same,
            });
            ruled.chosen.push(self.chosen.contains(&plain));
            ruled.pay.push(pay);
        }
        Ok(ruled)
    }

    /// The fields of a plan that one thing said is about, and what each
    /// would pay were it not said: none where the plan does not tell the
    /// field from another.
    pub(crate) fn without(
        &self,
        lowered: &Lowered,
        at: &str,
        says: Says,
    ) -> Result<Vec<(usize, Pay)>, Unscored> {
        let paths = lowered.plan.fields.iter();
        let fields = paths.zip(&lowered.fields).enumerate();
        let told = matches!(self.places.get(at), Some(Some(_)));
        let its = fields.filter(|(_, (path, _))| told && plain(path) == at);
        its.map(|(index, (path, field))| {
            let pay = self.pay_as(path, &field.reading, Some(says))?;
            Ok((index, pay))
        })
        .collect()
    }

    fn pay(&self, path: &str, reading: &Reading) -> Result<Pay, Unscored> {
        self.pay_as(path, reading, None)
    }

    /// What a field of a plan pays, or would pay were one thing not said
    /// of it.
    fn pay_as(
        &self,
        path: &str,
        reading: &Reading,
        without: Option<Says>,
    ) -> Result<Pay, Unscored> {
        let plain = plain(path);
        let place = self.places.get(&plain);
        let unknown = || no("a field that nothing of the description is found for", path);
        let attr = match reading {
            // They hold what others pay, or have no bytes.
            Reading::Structure | Reading::Array => {
                return place.map(|_| Pay::Read).ok_or_else(unknown);
            }
            Reading::Worth(_) => {
                let known = self.computed.contains(&plain);
                return known.then_some(Pay::Read).ok_or_else(unknown);
            }
            Reading::LeftOut(_) | Reading::Same => {
                return Err(no("an instance that is read", path));
            }
            Reading::Opaque | Reading::Found => {
                return Err(no("a type that the description does not define", path));
            }
            Reading::Number(_)
            | Reading::Bits { .. }
            | Reading::Column { .. }
            | Reading::Text { .. }
            | Reading::Means(_)
            | Reading::Bytes(_) => match place.ok_or_else(unknown)? {
                Some(attr) => attr,
                None => return Ok(Pay::Read),
            },
        };
        let constant = matches!(attr.what, What::Magic(_)) && without != Some(Says::Contents);
        let valid = attr.valid.as_ref();
        let valid = valid.filter(|_| without != Some(Says::Valid));
        let allowed = self.allowed.get(&plain);
        let allowed = allowed.filter(|_| without != Some(Says::Valid));
        let equal = valid.and_then(|valid| valid.eq.as_ref());
        match reading {
            Reading::Bytes(_) | Reading::Text { .. } if constant => Ok(Pay::Fixed),
            Reading::Number(of) if equal.is_some() => match of.kind() {
                NumberKind::Unsigned | NumberKind::Signed => Ok(Pay::Fixed),
                NumberKind::Float => Err(no("`valid/eq` on a float", path)),
            },
            Reading::Number(of) => match (allowed, of.kind()) {
                (None, _) => Ok(Pay::Read),
                (Some(_), NumberKind::Float) => {
                    let form = valid.and_then(set_of).unwrap_or("`valid`");
                    Err(no(format!("{form} on a float"), path))
                }
                (Some(allowed), kind) => {
                    // The values of the type: a whole number of so many
                    // bits, signed or not.
                    let bits = 8 * of.size() as u32;
                    let (low, high) = match kind {
                        NumberKind::Signed => (-(1i128 << (bits - 1)), (1i128 << (bits - 1)) - 1),
                        _ => (0, (1i128 << bits) - 1),
                    };
                    Ok(Pay::Among(allowed.count(low, high)))
                }
            },
            Reading::Bits { width, .. } if equal.is_none() => match allowed {
                None => Ok(Pay::Read),
                Some(allowed) => {
                    let high = (1i128 << u32::from(*width).min(64)) - 1;
                    Ok(Pay::Among(allowed.count(0, high)))
                }
            },
            Reading::Column { .. } if valid.is_some() => {
                Err(no("`valid` on numbers read in a row", path))
            }
            _ if equal.is_some() => Ok(Pay::Fixed),
            _ => Ok(Pay::Read),
        }
    }
}

/// Whether the decoder knows what the expression of a `valid/eq` is worth
/// before it reads the field: it is made of literals, of the fields read
/// before it in the same sequence, of the size of the stream and of the
/// place in it, and of arithmetic on them.
fn given(expr: &Expr, before: &[Attr], at: &str) -> Result<(), Unscored> {
    let not = || Err(no(format!("`valid/eq` with {}", node(expr)), at));
    match expr {
        Expr::Int(_) | Expr::Float(_) | Expr::Str(_) | Expr::Bool(_) | Expr::EnumLit { .. } => {
            Ok(())
        }
        Expr::Name(name) => match before.iter().any(|attr| attr.id.as_ref() == Some(name)) {
            true => Ok(()),
            false => Err(no(
                "`valid/eq` with a name that is not a field read before it in its sequence",
                at,
            )),
        },
        Expr::Member(of, name) => {
            let io = matches!(&**of, Expr::Name(io) if io == "_io");
            match io && (name == "size" || name == "pos") {
                true => Ok(()),
                false => not(),
            }
        }
        Expr::Array(_) | Expr::Unary(..) | Expr::Binary(..) => {
            let mut parts = expr.parts().into_iter();
            parts.try_for_each(|part| given(part, before, at))
        }
        Expr::Ternary(..)
        | Expr::Call(..)
        | Expr::Index(..)
        | Expr::Cast(..)
        | Expr::SizeOf { .. }
        | Expr::Interp(_) => not(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_a_type_was_handed_is_not_in_the_path_of_its_fields() {
        assert_eq!(plain("list<u4be>/count"), "list/count");
        assert_eq!(plain("a<b<c>, d(0)>::e<f>/g"), "a::e/g");
        assert_eq!(plain("first::nested/name"), "first::nested/name");
    }

    #[test]
    fn the_values_that_are_allowed_are_runs_of_those_that_follow_one_another() {
        let mut allowed = Allowed {
            listed: Some(vec![9, 2, 1, 2, -1, 300, 0]),
            ..Allowed::default()
        };
        assert_eq!(allowed.runs(0, 255), [(0, 2), (9, 9)]);
        assert_eq!(allowed.count(0, 255), 4);
        assert_eq!(allowed.runs(-128, 127), [(-1, 2), (9, 9)]);
        allowed.named = Some(vec![1, 9, 10]);
        assert_eq!(allowed.runs(0, 255), [(1, 1), (9, 9)]);
        allowed.listed = None;
        (allowed.least, allowed.most) = (Some(2), Some(9));
        assert_eq!(allowed.runs(0, 255), [(9, 9)]);
        allowed.named = None;
        assert_eq!(allowed.runs(0, 255), [(2, 9)]);
        assert_eq!(allowed.runs(10, 255), []);
        assert_eq!(allowed.count(10, 255), 0);
    }

    #[test]
    fn what_has_no_rule_is_told_with_where_it_stands() {
        let why = no("a terminator", "first::nested/name");
        assert_eq!(
            why.to_string(),
            "the scorer has no rule for a terminator, in first::nested/name"
        );
    }
}
