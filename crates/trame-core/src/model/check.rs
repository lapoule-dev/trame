//! What cannot mean anything in the enrichments of a library
//! ([`super::enrich`]): a relation over a field that is not there, a region
//! that ends before it starts, a setting its codec does not have. A library
//! with none is one an engine may be asked to read.
//!
//! It is a check of the structure alone: no file is read. What depends on a
//! value of the file is not said to be wrong, and what Kaitai's grammar says
//! by itself is not looked at, but for how deep it nests and for what is
//! repeated to the end of the stream without moving forward.
//!
//! # How a field is named
//!
//! What a relation measures is named by an expression of one of these forms,
//! and is followed through them:
//!
//! - `data`: a field of the sequence, or an instance that is read;
//! - `entries[i]`: an element of a repeated field, `i` any expression;
//! - `_parent.data`: the same in the type around, `_parent._parent.data` in
//!   the one around that. When several types read the type, the name must
//!   mean something in each;
//! - `_root.data`: the same in the first type of the description;
//! - `_root._parent.data`: the same in the type around that first type, as
//!   `_parent.data` is when the first type writes it. The first type of the
//!   library has none around it;
//! - `header.size`: a field of the type another field reads, when that is
//!   one type or one composite, and not a list;
//! - `body.as<local_file>.header`: the same where a switch says which type
//!   is read, by the one that is written;
//! - `_io`, `_parent._io`, `_root._io`, for an end of a region: the stream
//!   that a type is read from.
//!
//! Any other form is a fault of its own, [`Wrong::NotFollowed`]: a field of
//! what a switch holds and that no type is written of, or of a text,
//! `_parent` where a use of the type sets it (`parent`). The id of an alternative is no name of a field
//! of the type.
//!
//! # Types given to composites
//!
//! What is given for a type parameter must read by itself, whatever the
//! field that holds it says: a type of the library, a composite, a number,
//! or a type parameter of the composite that gives it on. Bytes, an opaque
//! region and a string are not given, since only a field says how far they
//! go; nor is anything else a field can say itself (fixed bytes, bits, a
//! switch, text). Each is given as a type of one field that holds it.
//!
//! What is given is read by a field of the composite. So a type given may
//! not use `_parent` past itself, any more than a composite may, and a
//! number given takes its byte order where the use is written, which must
//! say one.
//!
//! In a composite, nothing is known of what a type parameter stands for: no
//! field is followed through it, and it is not said to be a whole number, to
//! always read, or never to move forward. That a use gives bytes where the
//! composite puts a syntax is seen when the composite reads them itself, not
//! when it gives them on to another.
//!
//! # What bounds it
//!
//! Text in one field, types given to composites, and expressions may nest as
//! deep as the stored form keeps them ([`MAX_TEXT_DEPTH`],
//! [`MAX_TYPE_ARG_DEPTH`], [`MAX_DEPTH`]). That is looked at first,
//! and nothing recurses to do it. A library that nests deeper has these
//! faults and no other listed. Nothing recurses over the types.
//!
//! What is known of the types without a file, that one always reads or
//! never moves forward, is worked out in steps: one for each thing found to
//! hold, of a type, of its sequence, or of a choice or a switch in it. Each
//! is found once, so there are no more steps than the sequences hold,
//! however the types read each other and in whatever order they are
//! written. The check takes that many at most, or fewer when its caller
//! says so ([`faults_bounded`]). Where they are not enough it gives up: the
//! library has [`Wrong::TooManySteps`] and no other fault listed.

use std::collections::{BTreeSet, HashMap, HashSet, VecDeque};

use super::deps::{Deps, Missing, Place, Target, Via};
use super::store::{MAX_TEXT_DEPTH, MAX_TYPE_ARG_DEPTH};
use super::tree::Tree;
use super::{
    Algorithm, Alphabet, Attr, Codec, Coding, Endian, Evidence, Extent, Instance, InstanceBody,
    Joined, Knob, Layer, Level, Number, Process, Quantity, Region, Relation, Repeat, Size, Switch,
    Text, Type, What,
};
use crate::expr::{Env, EvalError, Expr, MAX_DEPTH, Value, eval};
use crate::hash::Hash;
use crate::prim::Kind;

/// Something that cannot mean anything, and where it is written.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Fault {
    /// The type that writes it, by its index in the tree.
    pub ty: usize,
    /// Where in the type; `None` for the type itself.
    pub place: Option<Place>,
    /// Where in the field, from the outside inwards; empty for the field
    /// itself.
    pub inside: Vec<Step>,
    pub wrong: Wrong,
}

/// One step into a field.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    /// The case of a switch at an index.
    Case(usize),
    /// The alternative of a [`Text::Choice`] at an index.
    Alternative(usize),
    /// What a [`Text::Ahead`] or a [`Text::Not`] holds.
    Held,
    /// What a composite is given for the type parameter at an index.
    Given(usize),
    /// The relation, and the value it gives.
    Relation,
    /// The thing at an index among those a relation measures.
    Measured(usize),
    /// The layer at an index.
    Layer(usize),
    /// The setting at an index in a layer.
    Setting(usize),
}

/// What is wrong.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Wrong {
    /// It nests deeper than the stored form keeps: a text in too many
    /// others, a composite given to too many others, a switch in a case of a
    /// switch, or an expression.
    TooDeep,
    /// What is known of the types was not worked out in the steps the check
    /// may take ([`faults_bounded`]). It is said of a type that was being
    /// looked at, and no other fault is listed.
    TooManySteps,

    /// No field, instance or parameter has this name, or what is named is
    /// an element before the first.
    NoField(String),
    /// A field is named in a way that is not followed.
    NotFollowed,
    /// `_parent` in a type that is read with nothing around it: the first
    /// of the library, or one that no type reads. `_root._parent` is that
    /// of the first type of the description, wherever it is written.
    NoParent,
    /// What is measured is a parameter or a computed instance, which takes
    /// no bytes.
    NotRead(String),
    /// The elements of a field that is not repeated: one is picked, or they
    /// are counted.
    NotRepeated(String),
    /// `_index` where neither the field nor one that holds it is repeated.
    NoIndex,
    /// `_[i]` where `i` is not written as a number, or where nothing is
    /// measured at that index.
    NotMeasured,
    /// `_` where it stands for nothing: it is only used as `_[i]`, in the
    /// value of a relation.
    Underscore,
    /// The value of a relation uses the field it is the value of.
    OwnValue,
    /// A relation on a field that does not hold what it gives: a whole
    /// number, digits when it says their base, the bytes of a digest when it
    /// measures one.
    NotWhole,
    /// A base that no digits have: under 2 or over 36.
    NoDigits,
    /// A region whose first field comes after its last.
    Backwards,
    /// A region whose two ends do not follow each other in one run of
    /// bytes: one is read at a position of its own, they are named from two
    /// types, or a layer or a `process` stands between them.
    Apart,
    /// A region or an offset that starts or ends inside a byte, between two
    /// bit fields.
    MidByte,
    /// A checksum over a region that holds the field of the checksum, which
    /// does not say what the field counts for. Only a file says whether a
    /// stream (`_io`) holds it.
    HoldsItself,

    /// The bytes of several elements read as one stream by what has no place
    /// among them: anything but an instance, one with no position, or one
    /// that names another stream.
    JoinedNowhere,

    /// Bytes nothing says the end of: an opaque region, the bytes under a
    /// layer or among those that are joined, bytes or a string in a text.
    NoExtent,

    /// A run whose maximum is under its minimum.
    RunBounds,
    /// A text that never reads: a run of no byte at all, or not what always
    /// reads.
    NeverReads,
    /// A choice with no alternative.
    NoAlternative,
    /// An alternative never reached: one before it reads wherever it would.
    NeverReached,
    /// As many as there are, or up to the end of the stream, of what never
    /// moves forward.
    NeverMoves,

    /// A setting the codec does not have.
    ForeignSetting(Knob),
    /// A setting given twice in one layer.
    SettingTwice(Knob),
    /// A setting whose value is written and is not one the codec takes.
    SettingValue(Knob),
    /// A lossless tree kept by a codec that gives bytes.
    NoTree,
    /// Bytes read where a syntax gives a tree: by what the field holds, by
    /// the type it reads there, or by a layer over the tree.
    BytesOfTree,
    /// A syntax among the codecs that a value chooses from: what is read
    /// there would be a tree, or bytes.
    ChosenTree,

    /// No description of the library has this hash.
    UnknownComposite(Hash),
    /// A composite given more or fewer arguments than it takes.
    Arguments { given: usize, wanted: usize },
    /// A composite given more or fewer types than it has type parameters. A
    /// type used by its name is given none, so it may not have any.
    TypeArguments { given: usize, wanted: usize },
    /// A type parameter that the first type of the description does not
    /// declare.
    NoTypeParam(String),
    /// Two type parameters of one name: the second is never what it names.
    TypeParamTwice(String),
    /// Type parameters on a type inside another, which is no composite:
    /// nothing can give them.
    NotAComposite,
    /// Something that cannot be given for a type parameter.
    NotGivable,
    /// A composite that takes something from around its use other than its
    /// arguments, or a type or a number given that does.
    Takes(Taken),

    /// A confidence above [`Evidence::CERTAIN`].
    Confidence,
}

/// What a composite takes from around a use, and must not.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Taken {
    /// `_parent`, past the composite itself: `_root._parent` in its
    /// description is.
    Parent,
    /// The byte order of a number, which nothing in the composite says.
    ByteOrder,
    /// The encoding of a string, likewise.
    Encoding,
}

/// Every enrichment of a library that cannot mean anything.
///
/// They come type by type as the tree lists them; in a type, what is said of
/// the type itself, then the byte order, the sequence and the instances; in
/// a field, what is said of it, then of what it holds. What is said of one
/// field comes in the order [`Attr`] writes it: what it holds, how far it
/// goes, its repetition, its relation, its layers, its evidence. For each
/// expression only the first fault is listed.
pub fn faults(tree: &Tree) -> Vec<Fault> {
    faults_bounded(tree, usize::MAX)
}

/// The same, taking `steps` at most to work out what is known of the types:
/// one for each thing found to hold, of a type, of its sequence, or of a
/// choice or a switch in it. A library that needs more has
/// [`Wrong::TooManySteps`] and no other fault listed.
///
/// No library needs more steps than its sequences hold, and the check takes
/// no more whatever it is allowed: [`faults`] allows any number.
pub fn faults_bounded(tree: &Tree, steps: usize) -> Vec<Fault> {
    let entries: Vec<Vec<Entry>> = tree.nodes().iter().map(|node| entries(node.ty)).collect();
    let deep = too_deep(&entries);
    if !deep.is_empty() {
        return deep;
    }
    let mut checker = match Checker::new(tree, &entries, steps) {
        Ok(checker) => checker,
        Err(ty) => {
            return vec![Fault {
                ty,
                place: None,
                inside: Vec::new(),
                wrong: Wrong::TooManySteps,
            }];
        }
    };
    for (ty, node) in tree.nodes().iter().enumerate() {
        checker.ty = ty;
        checker.type_params(node.ty, node.parent.is_some());
        if doubtful(&node.ty.evidence) {
            checker.add(None, Vec::new(), Wrong::Confidence);
        }
        for entry in &entries[ty] {
            if doubtful(entry.evidence) {
                checker.add(Some(entry.place), Vec::new(), Wrong::Confidence);
            }
            for piece in &entry.pieces {
                checker.piece(entry.place, piece);
            }
        }
    }
    checker.faults
}

// What a codec can be told.

/// The values of a setting.
#[derive(Clone, Copy)]
enum Values {
    Flag,
    /// At least one byte.
    Bytes,
    /// A whole number between two, both included.
    Between(i128, i128),
}

const BASE64: [Codec; 2] = [
    Codec::Base64(Alphabet::Standard),
    Codec::Base64(Alphabet::Url),
];
const DIGITS: [Codec; 3] = [BASE64[0], BASE64[1], Codec::Hex];
const DEFLATE: [Codec; 3] = [Codec::Zlib, Codec::Gzip, Codec::Deflate];

/// What each codec can be told, and the values it takes. The bounds are
/// those of zlib, of the reference encoder of LZ4 and of that of zstd. A
/// window of 256 bytes is one that only the header of zlib can state.
const SETTINGS: &[(&[Codec], Knob, Values)] = &[
    (&BASE64, Knob::Padding, Values::Flag),
    (
        &DIGITS,
        Knob::LineWidth,
        Values::Between(0, i64::MAX as i128),
    ),
    (&DIGITS, Knob::LineEnd, Values::Bytes),
    (&[Codec::Hex], Knob::Upper, Values::Flag),
    (&DEFLATE, Knob::Effort, Values::Between(0, 9)),
    (&DEFLATE, Knob::Memory, Values::Between(1, 9)),
    (&DEFLATE, Knob::Strategy, Values::Between(0, 4)),
    (&[Codec::Zlib], Knob::Window, Values::Between(8, 15)),
    (
        &[Codec::Gzip, Codec::Deflate],
        Knob::Window,
        Values::Between(9, 15),
    ),
    (
        &[Codec::Lz4],
        Knob::Effort,
        Values::Between(i32::MIN as i128, 12),
    ),
    (&[Codec::Zstd], Knob::Effort, Values::Between(-131_072, 22)),
    (&[Codec::Zstd], Knob::Window, Values::Between(10, 31)),
];

fn values(codec: Codec, knob: Knob) -> Option<Values> {
    let is = |(codecs, one, _): &&(&[Codec], Knob, Values)| *one == knob && codecs.contains(&codec);
    SETTINGS.iter().find(is).map(|(_, _, values)| *values)
}

impl Values {
    fn has(self, value: &Value) -> bool {
        match (self, value) {
            (Values::Flag, Value::Bool(_)) => true,
            (Values::Bytes, Value::Str(end)) => !end.is_empty(),
            (Values::Bytes, Value::Array(end)) => !end.is_empty(),
            (Values::Between(lo, hi), Value::Int(value)) => (lo..=hi).contains(value),
            _ => false,
        }
    }
}

/// Whether a layer gives a tree, and not bytes: a syntax does, and none of
/// those that a value chooses from may be one.
fn is_syntax(layer: &Layer) -> bool {
    matches!(layer.codec, Coding::Fixed(codec) if codec.of_bytes().is_none())
}

// What a type says, place by place.

/// What stands at one place of a type.
struct Entry<'a> {
    place: Place,
    /// The expressions that are not those of a field.
    exprs: Vec<&'a Expr>,
    /// The evidence for a computed instance.
    evidence: &'a Option<Evidence>,
    /// The field, then what it holds, each before what it holds in turn.
    pieces: Vec<Piece<'a>>,
}

/// A field, a case, an alternative, what a text holds, or what a composite
/// is given.
#[derive(Clone)]
struct Piece<'a> {
    inside: Vec<Step>,
    what: &'a What,
    /// The field or the alternative, when it is one.
    attr: Option<&'a Attr>,
    /// The alternatives before it, when it is one.
    before: &'a [Attr],
    /// Whether something says how far its bytes go.
    bounded: bool,
    /// Whether it reads the tree of a syntax.
    of_tree: bool,
    /// Whether what it reads is given another `_parent`.
    parent_set: bool,
    /// Whether it is repeated, or stands in a field that is.
    repeated: bool,
    /// The composite it is given to, and for which type parameter, when it
    /// is.
    given: Option<(Hash, usize)>,
}

impl<'a> Piece<'a> {
    fn field(attr: &'a Attr) -> Piece<'a> {
        Piece {
            inside: Vec::new(),
            what: &attr.what,
            attr: Some(attr),
            before: &[],
            bounded: attr.extent.is_some() || !attr.layers.is_empty(),
            of_tree: attr.layers.last().is_some_and(is_syntax),
            parent_set: attr.parent.is_some(),
            repeated: attr.repeat.is_some(),
            given: None,
        }
    }

    fn step(&self, step: Step) -> Vec<Step> {
        let mut inside = self.inside.clone();
        inside.push(step);
        inside
    }

    /// What it holds, in order.
    fn below(&self) -> Vec<Piece<'a>> {
        match self.what {
            What::Switch(Switch { cases, .. }) => {
                let case = |(index, (_, what)): (usize, &'a (_, What))| Piece {
                    inside: self.step(Step::Case(index)),
                    what,
                    attr: None,
                    before: &[],
                    given: None,
                    ..self.clone()
                };
                cases.iter().enumerate().map(case).collect()
            }
            What::Text(Text::Choice(alternatives)) => {
                let one = |(index, attr): (usize, &'a Attr)| {
                    let piece = Piece::field(attr);
                    Piece {
                        inside: self.step(Step::Alternative(index)),
                        before: &alternatives[..index],
                        parent_set: self.parent_set || piece.parent_set,
                        repeated: self.repeated || piece.repeated,
                        ..piece
                    }
                };
                alternatives.iter().enumerate().map(one).collect()
            }
            What::Text(Text::Ahead(what) | Text::Not(what)) => vec![Piece {
                inside: self.step(Step::Held),
                what,
                attr: None,
                before: &[],
                bounded: false,
                of_tree: false,
                parent_set: self.parent_set,
                repeated: self.repeated,
                given: None,
            }],
            // A field of the composite reads it, and is what `_parent` is
            // there.
            What::Composite { hash, types, .. } => {
                let one = |(index, what): (usize, &'a What)| Piece {
                    inside: self.step(Step::Given(index)),
                    what,
                    attr: None,
                    before: &[],
                    bounded: true,
                    of_tree: false,
                    parent_set: true,
                    repeated: self.repeated,
                    given: Some((*hash, index)),
                };
                types.iter().enumerate().map(one).collect()
            }
            _ => Vec::new(),
        }
    }

    /// How many texts it is held by.
    fn texts(&self) -> usize {
        let text = |step: &&Step| matches!(step, Step::Alternative(_) | Step::Held);
        self.inside.iter().filter(text).count()
    }

    /// How many composites it is given to, one inside the other.
    fn composites(&self) -> usize {
        let given = |step: &&Step| matches!(step, Step::Given(_));
        self.inside.iter().filter(given).count()
    }

    fn too_deep(&self) -> bool {
        match self.what {
            What::Text(_) => self.texts() == MAX_TEXT_DEPTH,
            What::Composite { types, .. } => {
                !types.is_empty() && self.composites() == MAX_TYPE_ARG_DEPTH
            }
            What::Switch(_) => matches!(self.inside.last(), Some(Step::Case(_))),
            _ => false,
        }
    }

    /// The expressions it writes, but for those of what it holds.
    fn exprs(&self) -> Vec<&'a Expr> {
        let mut found = Vec::new();
        match self.what {
            What::User { args, .. } | What::Composite { args, .. } => found.extend(args),
            What::Switch(Switch { on, cases }) => {
                found.push(on);
                found.extend(cases.iter().filter_map(|(key, _)| key.as_ref()));
            }
            _ => {}
        }
        if let Some(attr) = self.attr {
            around(attr, &mut found);
        }
        found
    }
}

/// The expressions a field writes beside what it holds.
fn around<'a>(attr: &'a Attr, found: &mut Vec<&'a Expr>) {
    if let Some(Extent::Sized {
        size: Size::Bytes(size),
        ..
    }) = &attr.extent
    {
        found.push(size);
    }
    match &attr.process {
        Some(Process::Xor(by) | Process::Rol(by) | Process::Ror(by)) => found.push(by),
        Some(Process::Custom { args, .. }) => found.extend(args),
        Some(Process::Zlib) | None => {}
    }
    if let Some(valid) = &attr.valid {
        found.extend(
            [&valid.eq, &valid.min, &valid.max, &valid.expr]
                .into_iter()
                .flatten(),
        );
        found.extend(&valid.any_of);
    }
    match &attr.repeat {
        Some(Repeat::Times(expr) | Repeat::Until(expr)) => found.push(expr),
        Some(Repeat::ToEnd | Repeat::Many { .. }) | None => {}
    }
    found.extend([&attr.cond, &attr.parent].into_iter().flatten());
    if let Some(relation) = &attr.relation {
        for quantity in &relation.of {
            match quantity {
                Quantity::Len(region) | Quantity::Checksum { region, .. } => {
                    found.extend([&region.first, &region.last]);
                }
                Quantity::Count(field) | Quantity::Offset(field) => found.push(field),
            }
        }
        found.push(&relation.value);
        found.extend(&relation.cond);
    }
    found.extend(attr.layers.iter().flat_map(Layer::exprs));
    found.extend(attr.joined.iter().flat_map(Joined::exprs));
}

/// A field and all it holds. Text holds text, and composites are given
/// composites, as deep as it is written, so what is left to read is kept in
/// a list, last first; what is too deep is listed, and not what it holds.
fn pieces(attr: &Attr) -> Vec<Piece<'_>> {
    let mut found = Vec::new();
    let mut left = vec![Piece::field(attr)];
    while let Some(piece) = left.pop() {
        if !piece.too_deep() {
            left.extend(piece.below().into_iter().rev());
        }
        found.push(piece);
    }
    found
}

fn entries(ty: &Type) -> Vec<Entry<'_>> {
    let at = |place, exprs, pieces| Entry {
        place,
        exprs,
        evidence: &None,
        pieces,
    };
    let mut found = Vec::new();
    if let Some(Endian::Switch(Switch { on, cases })) = &ty.endian {
        let keys = cases.iter().filter_map(|(key, _)| key.as_ref());
        let exprs = std::iter::once(on).chain(keys).collect();
        found.push(at(Place::Endian, exprs, Vec::new()));
    }
    for (index, attr) in ty.seq.iter().enumerate() {
        found.push(at(Place::Seq(index), Vec::new(), pieces(attr)));
    }
    for (index, instance) in ty.instances.iter().enumerate() {
        let place = Place::Instance(index);
        found.push(match &instance.body {
            InstanceBody::Value {
                value,
                enum_name: _,
                cond,
                evidence,
            } => Entry {
                evidence,
                ..at(place, [value].into_iter().chain(cond).collect(), Vec::new())
            },
            InstanceBody::Read { pos, io, attr } => {
                at(place, pos.iter().chain(io).collect(), pieces(attr))
            }
        });
    }
    found
}

/// What nests deeper than the rest of the check may recurse, and than the
/// stored form keeps.
fn too_deep(entries: &[Vec<Entry>]) -> Vec<Fault> {
    let mut faults = Vec::new();
    for (ty, entries) in entries.iter().enumerate() {
        for entry in entries {
            let mut add = |inside: &[Step]| {
                faults.push(Fault {
                    ty,
                    place: Some(entry.place),
                    inside: inside.to_vec(),
                    wrong: Wrong::TooDeep,
                });
            };
            if entry.exprs.iter().any(|expr| nests_too_deep(expr)) {
                add(&[]);
            }
            for piece in &entry.pieces {
                if piece.too_deep() || piece.exprs().into_iter().any(nests_too_deep) {
                    add(&piece.inside);
                }
            }
        }
    }
    faults
}

/// Every expression that a type writes, but for those of the types inside it.
/// Nothing when something in it nests deeper than the stored form keeps: a
/// copy of it might run out of stack.
pub(crate) fn expressions(ty: &Type) -> Option<Vec<&Expr>> {
    let entries = [entries(ty)];
    if !too_deep(&entries).is_empty() {
        return None;
    }
    let mut found = Vec::new();
    for entry in entries.into_iter().flatten() {
        found.extend(entry.exprs);
        found.extend(entry.pieces.iter().flat_map(Piece::exprs));
    }
    Some(found)
}

// Expressions.

fn nests_too_deep(expr: &Expr) -> bool {
    let mut left = vec![(expr, 1)];
    while let Some((expr, depth)) = left.pop() {
        if depth > MAX_DEPTH {
            return true;
        }
        left.extend(expr.parts().into_iter().map(|part| (part, depth + 1)));
    }
    false
}

/// The value of an expression that needs nothing of the file.
fn constant(expr: &Expr) -> Option<Value> {
    struct Nothing;
    impl Env for Nothing {
        fn name(&self, name: &str) -> Result<Value, EvalError> {
            Err(EvalError::UnknownName(name.into()))
        }
    }
    eval(expr, &Nothing).ok()
}

fn whole_constant(expr: &Expr) -> Option<i128> {
    match constant(expr) {
        Some(Value::Int(value)) => Some(value),
        _ => None,
    }
}

/// Where a name is looked up from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Base {
    /// So many types outwards: 0 is the type itself.
    Up(usize),
    /// So many types outwards from the first type of the description: 0 is
    /// `_root`, 1 is `_root._parent`.
    Root(usize),
}

/// `_parent`, `_parent._parent`, `_root`, `_root._parent` and the like.
fn base(expr: &Expr) -> Option<Base> {
    let (from, name) = match expr {
        Expr::Name(name) => (Base::Up(0), name),
        Expr::Member(inner, name) => (base(inner)?, name),
        _ => return None,
    };
    match (name.as_str(), from) {
        ("_root", _) => Some(Base::Root(0)),
        ("_parent", Base::Up(up)) => Some(Base::Up(up + 1)),
        ("_parent", Base::Root(up)) => Some(Base::Root(up + 1)),
        _ => None,
    }
}

/// How many types outwards an expression goes at most: from the type that
/// writes it, and from the first type of its description.
fn reaches_up(expr: &Expr) -> (usize, usize) {
    let (mut most, mut from_first, mut left) = (0, 0, vec![expr]);
    while let Some(expr) = left.pop() {
        match base(expr) {
            Some(Base::Up(up)) => most = most.max(up),
            Some(Base::Root(up)) => from_first = from_first.max(up),
            None => {}
        }
        left.extend(expr.parts());
    }
    (most, from_first)
}

/// A name of the language, which no field has.
fn of_the_language(name: &str) -> bool {
    name.starts_with('_')
}

/// A field as an expression names it: names one inside the other.
struct Named<'e> {
    base: Base,
    names: Vec<Picked<'e>>,
}

/// A name on the way to a field.
struct Picked<'e> {
    name: &'e str,
    /// The element picked, when one is.
    element: Option<&'e Expr>,
    /// The type that it is seen as, when one is written.
    seen: Option<&'e str>,
}

fn named(expr: &Expr) -> Option<Named<'_>> {
    let (mut names, mut index, mut at) = (Vec::new(), None, expr);
    let mut cast: Option<&str> = None;
    let base = loop {
        match at {
            Expr::Cast(inner, ty) if index.is_none() && cast.is_none() && !names.is_empty() => {
                cast = Some(ty);
                at = inner;
            }
            Expr::Index(inner, element) if index.is_none() => {
                index = Some(&**element);
                at = inner;
            }
            Expr::Member(inner, name) if !of_the_language(name) => {
                names.push(Picked {
                    name,
                    element: index.take(),
                    seen: cast.take(),
                });
                at = inner;
            }
            Expr::Name(name) if !of_the_language(name) => {
                names.push(Picked {
                    name,
                    element: index.take(),
                    seen: cast.take(),
                });
                break Base::Up(0);
            }
            _ => break base(at)?,
        }
    };
    names.reverse();
    (index.is_none() && cast.is_none() && !names.is_empty()).then_some(Named { base, names })
}

/// What a name is in a type.
enum Found<'a> {
    Read(Place, &'a Attr),
    /// A parameter or a computed instance.
    Given,
}

fn find<'a>(ty: &'a Type, name: &str) -> Option<Found<'a>> {
    let field = |attr: &Attr| attr.id.as_deref() == Some(name);
    if let Some(at) = ty.seq.iter().position(field) {
        return Some(Found::Read(Place::Seq(at), &ty.seq[at]));
    }
    if let Some(at) = ty.instances.iter().position(|one| one.id == name) {
        return Some(match &ty.instances[at].body {
            InstanceBody::Read { attr, .. } => Found::Read(Place::Instance(at), attr),
            InstanceBody::Value { .. } => Found::Given,
        });
    }
    let given = ty.params.iter().any(|param| param.id == name);
    given.then_some(Found::Given)
}

/// A field met on the way to the one that is named, which is the last.
struct Spot<'a, 'e> {
    /// The type the field stands in.
    ty: usize,
    place: Place,
    attr: &'a Attr,
    element: Option<&'e Expr>,
}

/// The way to a field.
type Way<'a, 'e> = Vec<Spot<'a, 'e>>;

/// Whether two fields come one after the other, or one holds the other, in
/// one run of bytes.
fn follow_each_other(first: &[Spot], last: &[Spot]) -> Result<(), Wrong> {
    // Where the two ways part: at the end of the shorter one, if not before.
    let mut parted = first.len().min(last.len()) - 1;
    for (at, (a, b)) in first.iter().zip(last).enumerate() {
        let after = match (a.place, b.place) {
            (a_place, b_place) if a_place == b_place => {
                if a.element == b.element {
                    continue;
                }
                let number = |spot: &Spot| spot.element.and_then(whole_constant);
                matches!((number(a), number(b)), (Some(a), Some(b)) if a > b)
            }
            (Place::Seq(a), Place::Seq(b)) => a > b,
            _ => return Err(Wrong::Apart),
        };
        if after {
            return Err(Wrong::Backwards);
        }
        parted = at;
        break;
    }
    let decoded = |spot: &Spot| spot.attr.is_decoded();
    let through = |way: &[Spot]| way[parted..way.len() - 1].iter().any(decoded);
    match through(first) || through(last) {
        true => Err(Wrong::Apart),
        false => Ok(()),
    }
}

/// Whether an end of a region is a stream: `_io`, `_root._io`.
fn is_stream(expr: &Expr) -> Option<Base> {
    match expr {
        Expr::Name(name) if name == "_io" => Some(Base::Up(0)),
        Expr::Member(of, name) if name == "_io" => base(of),
        _ => None,
    }
}

/// Whether the field of a sequence at an index takes bits of the byte that
/// those before it started. It is not said when a field before may be absent
/// or is repeated: how many bits it takes is then not known.
fn shares_a_byte(ty: &Type, at: usize) -> bool {
    let width = |attr: &Attr| match attr.what {
        What::Bits { width, .. } => Some(usize::from(width)),
        _ => None,
    };
    if ty.seq.get(at).and_then(width).is_none() {
        return false;
    }
    let mut taken = 0;
    for attr in ty.seq[..at].iter().rev() {
        let Some(width) = width(attr) else { break };
        if attr.cond.is_some() || attr.repeat.is_some() {
            return false;
        }
        taken += width;
    }
    taken % 8 != 0
}

/// Whether what the field holds is read as a whole number.
fn is_whole(what: &What) -> bool {
    match what {
        What::Number(Number::Exact(prim)) => prim.kind() != Kind::Float,
        What::Number(Number::Default { kind, .. }) => *kind != Kind::Float,
        What::Bits { .. } => true,
        What::Switch(Switch { cases, .. }) => {
            !cases.is_empty() && cases.iter().all(|(_, case)| is_whole(case))
        }
        _ => false,
    }
}

/// Whether every case of what a field holds is one of these.
fn is_all(what: &What, one: fn(&What) -> bool) -> bool {
    match what {
        What::Switch(Switch { cases, .. }) => {
            !cases.is_empty() && cases.iter().all(|(_, case)| one(case))
        }
        what => one(what),
    }
}

/// Whether a field holds what a relation gives.
fn may_be_worth(what: &What, relation: &Relation) -> bool {
    if relation.base.is_some() {
        return is_all(what, |what| matches!(what, What::Str { .. }));
    }
    let digests = relation.of.is_empty() || relation.algorithms().any(Algorithm::is_digest);
    is_whole(what) || digests && is_all(what, |what| matches!(what, What::Bytes))
}

fn doubtful(evidence: &Option<Evidence>) -> bool {
    let confidence = evidence.and_then(|evidence| evidence.confidence);
    confidence.is_some_and(|confidence| confidence > Evidence::CERTAIN)
}

// How text reads.

/// Whether something holds, when that follows from what holds of types.
enum Is {
    Known(bool),
    /// What is asked at this index holds: see [`Reads::always_of`].
    Asked(usize),
    All(Vec<Is>),
    Any(Vec<Is>),
}

impl Is {
    /// Whether it holds, given what is asked at each index.
    fn given(&self, asked: &[bool]) -> bool {
        match self {
            Is::Known(is) => *is,
            Is::Asked(at) => asked[*at],
            Is::All(of) => of.iter().all(|one| one.given(asked)),
            Is::Any(of) => of.iter().any(|one| one.given(asked)),
        }
    }
}

/// Something that holds once enough of what it is made of does.
struct Part {
    /// How many more of them must hold: none once it holds.
    wants: usize,
    /// The part it is one of; none for what is asked.
    of: Option<usize>,
    /// The index of what is asked that it is a part of.
    asked: usize,
}

/// One more of what a part is made of holds.
fn tell(parts: &mut [Part], found: &mut Vec<usize>, part: usize) {
    let wants = &mut parts[part].wants;
    if *wants > 0 {
        *wants -= 1;
        if *wants == 0 {
            found.push(part);
        }
    }
}

/// Whether each thing asked holds, when each is made of the others: the
/// least that holds. What is asked in a circle, and that nothing else
/// settles, does not hold. The order in which they are asked changes
/// nothing.
///
/// A part is found to hold once at most: [`tell`] finds it when the last
/// thing it wants holds, and counts nothing more for it. A step takes one
/// part found and tells those that want it, each of which wants it in one
/// place. So there are no more steps than parts, the parts are what is
/// asked and each [`Is::All`] and [`Is::Any`] in it, and all the steps
/// together tell no more than is written there. The loop is over that many
/// steps, and ends whatever a step does.
///
/// `steps` is how many the caller allows. `Err` with the index of something
/// asked, when a part of it was found to hold and could not be told of in
/// the steps allowed: with as many steps as there are parts, that is a
/// fault of this code and not of what is asked.
fn settle(asked: &[Is], steps: usize) -> Result<Vec<bool>, usize> {
    // What is asked comes first, each at its index.
    let whole = |asked| Part {
        wants: 1,
        of: None,
        asked,
    };
    let mut parts: Vec<Part> = (0..asked.len()).map(whole).collect();
    // The parts that want each thing asked.
    let mut waiting = vec![Vec::new(); asked.len()];
    // The parts found to hold that nothing was told of yet.
    let mut found = Vec::new();
    let mut left: Vec<(&Is, usize)> = asked.iter().zip(0..).collect();
    while let Some((is, of)) = left.pop() {
        let (made_of, wants) = match is {
            Is::Known(true) => {
                tell(&mut parts, &mut found, of);
                continue;
            }
            Is::Known(false) => continue,
            Is::Asked(at) => {
                waiting[*at].push(of);
                continue;
            }
            Is::All(made_of) => (made_of, made_of.len()),
            Is::Any(made_of) => (made_of, 1),
        };
        let part = parts.len();
        parts.push(Part {
            wants,
            of: Some(of),
            asked: parts[of].asked,
        });
        if wants == 0 {
            found.push(part);
        }
        left.extend(made_of.iter().map(|one| (one, part)));
    }
    for _ in 0..parts.len().min(steps) {
        let Some(part) = found.pop() else { break };
        match parts[part].of {
            Some(of) => tell(&mut parts, &mut found, of),
            None => {
                for &one in &waiting[part] {
                    tell(&mut parts, &mut found, one);
                }
            }
        }
    }
    match found.last() {
        Some(&part) => Err(parts[part].asked),
        None => Ok(parts[..asked.len()]
            .iter()
            .map(|part| part.wants == 0)
            .collect()),
    }
}

/// What is known of the types without a file: that they always read, that
/// they never move forward. What is not known is said to be false.
struct Reads<'r, 'a> {
    tree: &'r Tree<'a>,
    /// The type each composite in use is.
    composites: HashMap<Hash, usize>,
    /// For each type, whether it always reads, then whether it never moves
    /// forward.
    known: Vec<bool>,
}

impl<'r, 'a> Reads<'r, 'a> {
    /// `Err` with a type when it takes more than `steps`.
    fn of(
        tree: &'r Tree<'a>,
        composites: HashMap<Hash, usize>,
        steps: usize,
    ) -> Result<Self, usize> {
        let mut reads = Reads {
            tree,
            composites,
            known: Vec::new(),
        };
        // A type does what every field of its sequence does. What it says of
        // itself through itself, or through types that read each other, is
        // not known.
        let mut asked = Vec::new();
        for (ty, node) in tree.nodes().iter().enumerate() {
            let seq = &node.ty.seq;
            asked.push(Is::All(
                seq.iter().map(|attr| reads.always(ty, attr)).collect(),
            ));
            asked.push(Is::All(
                seq.iter().map(|attr| reads.still(ty, attr)).collect(),
            ));
        }
        reads.known = settle(&asked, steps).map_err(|asked| asked / 2)?;
        Ok(reads)
    }

    /// That the type at an index always reads, as it is asked.
    fn always_of(ty: usize) -> Is {
        Is::Asked(2 * ty)
    }

    /// That the type at an index never moves forward, as it is asked.
    fn still_of(ty: usize) -> Is {
        Is::Asked(2 * ty + 1)
    }

    /// Whether something holds, with what is known of the types.
    fn holds(&self, is: Is) -> bool {
        is.given(&self.known)
    }

    fn target(&self, from: usize, what: &What) -> Option<usize> {
        match what {
            What::User { path, .. } => self.tree.find_type(from, path),
            What::Composite { hash, .. } => self.composites.get(hash).copied(),
            _ => None,
        }
    }

    /// Whether a field that is there reads whatever the bytes are.
    fn always(&self, ty: usize, attr: &Attr) -> Is {
        match &attr.repeat {
            None => {}
            Some(Repeat::Many { min }) => return Is::Known(*min == 0),
            Some(Repeat::Times(times)) => return Is::Known(whole_constant(times) == Some(0)),
            Some(Repeat::ToEnd | Repeat::Until(_)) => return Is::Known(false),
        }
        if attr.valid.is_some() || attr.is_decoded() {
            return Is::Known(false);
        }
        match &attr.extent {
            None => self.always_reads(ty, &attr.what),
            Some(Extent::Sized {
                size: Size::ToEnd,
                terminator: None,
                ..
            }) => Is::Known(matches!(attr.what, What::Bytes | What::Opaque)),
            Some(_) => Is::Known(false),
        }
    }

    fn always_reads(&self, ty: usize, what: &What) -> Is {
        match what {
            What::Magic(bytes) => Is::Known(bytes.is_empty()),
            What::Text(Text::Run { min, .. }) => Is::Known(*min == 0),
            What::Text(Text::Ahead(what)) => self.always_reads(ty, what),
            What::Text(Text::Choice(alternatives)) => {
                let taken = |one| self.always_taken(ty, one);
                Is::Any(alternatives.iter().map(taken).collect())
            }
            What::User { .. } | What::Composite { .. } => {
                let target = self.target(ty, what);
                target.map_or(Is::Known(false), Self::always_of)
            }
            _ => Is::Known(false),
        }
    }

    /// Whether an alternative reads whenever it is reached.
    fn always_taken(&self, ty: usize, one: &Attr) -> Is {
        match one.cond {
            None => self.always(ty, one),
            Some(_) => Is::Known(false),
        }
    }

    /// Whether a field takes no byte, whatever the bytes are.
    fn still(&self, ty: usize, attr: &Attr) -> Is {
        match &attr.extent {
            None => self.stays(ty, &attr.what),
            Some(Extent::Sized {
                size: Size::Bytes(size),
                ..
            }) => Is::Known(whole_constant(size) == Some(0)),
            Some(_) => Is::Known(false),
        }
    }

    fn stays(&self, ty: usize, what: &What) -> Is {
        match what {
            What::Magic(bytes) => Is::Known(bytes.is_empty()),
            What::Text(Text::Run { set, max, .. }) => Is::Known(set.is_empty() || *max == Some(0)),
            What::Text(Text::Ahead(_) | Text::Not(_)) => Is::Known(true),
            What::Text(Text::Choice(alternatives)) => {
                Is::All(alternatives.iter().map(|one| self.still(ty, one)).collect())
            }
            What::Switch(Switch { cases, .. }) => {
                Is::All(cases.iter().map(|(_, case)| self.stays(ty, case)).collect())
            }
            What::User { .. } | What::Composite { .. } => {
                let target = self.target(ty, what);
                target.map_or(Is::Known(false), Self::still_of)
            }
            _ => Is::Known(false),
        }
    }
}

/// The bytes an alternative requires, when it reads wherever they are.
fn literal(one: &Attr) -> Option<&[u8]> {
    match &one.what {
        What::Magic(bytes)
            if one.extent.is_none()
                && one.process.is_none()
                && one.valid.is_none()
                && one.repeat.is_none()
                && one.layers.is_empty() =>
        {
            Some(bytes)
        }
        _ => None,
    }
}

/// Whether two alternatives read alike, but for the condition they are
/// under.
fn alike(a: &Attr, b: &Attr) -> bool {
    a.what == b.what
        && a.extent == b.extent
        && a.process == b.process
        && a.enum_name == b.enum_name
        && a.valid == b.valid
        && a.repeat == b.repeat
        && a.parent == b.parent
        && a.relation == b.relation
        && a.layers == b.layers
        && a.joined == b.joined
}

// The check.

/// A type read by a field of another.
struct Use {
    by: usize,
    place: Place,
    to: usize,
    /// Whether the type is given another `_parent` than the one that reads
    /// it.
    parent_set: bool,
    /// Whether it is an element of a field that is repeated.
    repeated: bool,
}

/// The field an enrichment stands on.
#[derive(Clone, Copy)]
struct Here<'a> {
    place: Place,
    attr: &'a Attr,
    /// Whether it has an `_index`.
    repeated: bool,
}

struct Checker<'r, 'a> {
    tree: &'r Tree<'a>,
    entries: &'r [Vec<Entry<'a>>],
    reads: Reads<'r, 'a>,
    uses: Vec<Use>,
    /// Where in `uses` each type reads another.
    reading: Vec<Vec<usize>>,
    /// Where in `uses` each type is read.
    read_by: Vec<Vec<usize>>,
    /// The type parameters that a description reads as the tree of a
    /// syntax, in a field of its own: the description, by its index in the
    /// library, and the index of the type parameter.
    under_a_tree: HashSet<(usize, usize)>,
    /// What each composite met so far takes.
    taken: HashMap<usize, Vec<Taken>>,
    /// The type looked at.
    ty: usize,
    faults: Vec<Fault>,
}

/// The type each composite in use is, as [`Deps`] found it: it lists those
/// of a type in the order of the pieces of its fields.
fn composites(deps: &Deps, entries: &[Vec<Entry>]) -> HashMap<Hash, usize> {
    let lost = |one: &&Missing| one.via == Via::Composite;
    let lost = deps.missing().iter().filter(lost).flat_map(|one| &one.name);
    let lost: HashSet<&String> = lost.collect();
    let mut found = HashMap::new();
    for (ty, entries) in entries.iter().enumerate() {
        let used = entries.iter().flat_map(|entry| &entry.pieces);
        let used = used.filter_map(|piece| match piece.what {
            What::Composite { hash, .. } => Some(*hash),
            _ => None,
        });
        let known = used.filter(|hash| !lost.contains(&hash.to_string()));
        let targets = deps.refs(ty).iter().filter(|one| one.via == Via::Composite);
        for (hash, one) in known.zip(targets) {
            if let Target::Type(target) = one.target {
                found.insert(hash, target);
            }
        }
    }
    found
}

impl<'r, 'a> Checker<'r, 'a> {
    /// `Err` with a type when what is known of the types takes more than
    /// `steps`.
    fn new(tree: &'r Tree<'a>, entries: &'r [Vec<Entry<'a>>], steps: usize) -> Result<Self, usize> {
        let deps = Deps::of(tree);
        let reads = Reads::of(tree, composites(&deps, entries), steps)?;
        let mut uses = Vec::new();
        let mut reading = vec![Vec::new(); entries.len()];
        let mut read_by = vec![Vec::new(); entries.len()];
        let mut under_a_tree = HashSet::new();
        for (by, entries) in entries.iter().enumerate() {
            for entry in entries {
                for piece in &entry.pieces {
                    if let What::TypeParam(name) = piece.what
                        && piece.of_tree
                        && let Some(index) = tree.type_param(by, name)
                    {
                        under_a_tree.insert((tree.nodes()[by].file, index));
                    }
                    let Some(to) = reads.target(by, piece.what) else {
                        continue;
                    };
                    reading[by].push(uses.len());
                    read_by[to].push(uses.len());
                    uses.push(Use {
                        by,
                        place: entry.place,
                        to,
                        parent_set: piece.parent_set,
                        repeated: piece.repeated,
                    });
                }
            }
        }
        Ok(Checker {
            tree,
            entries,
            reads,
            uses,
            reading,
            read_by,
            under_a_tree,
            taken: HashMap::new(),
            ty: 0,
            faults: Vec::new(),
        })
    }

    fn node(&self, ty: usize) -> &'a Type {
        self.tree.nodes()[ty].ty
    }

    fn add(&mut self, place: Option<Place>, inside: Vec<Step>, wrong: Wrong) {
        self.faults.push(Fault {
            ty: self.ty,
            place,
            inside,
            wrong,
        });
    }

    fn type_params(&mut self, ty: &Type, inside: bool) {
        let names = &ty.type_params;
        if inside && !names.is_empty() {
            self.add(None, Vec::new(), Wrong::NotAComposite);
        }
        for (index, name) in names.iter().enumerate() {
            if names[..index].contains(name) {
                self.add(None, Vec::new(), Wrong::TypeParamTwice(name.clone()));
            }
        }
    }

    fn piece(&mut self, place: Place, piece: &Piece<'a>) {
        let mut wrong = Vec::new();
        self.what(piece, &mut wrong);
        for one in wrong {
            self.add(Some(place), piece.inside.clone(), one);
        }
        let Some(attr) = piece.attr else { return };
        let here = Here {
            place,
            attr,
            repeated: piece.repeated,
        };
        let endless = matches!(attr.repeat, Some(Repeat::Many { .. } | Repeat::ToEnd));
        if endless && self.reads.holds(self.reads.still(self.ty, attr)) {
            self.add(Some(place), piece.inside.clone(), Wrong::NeverMoves);
        }
        if let Some(relation) = &attr.relation {
            self.relation(here, piece, relation);
        }
        if attr.joined.is_some() && !(piece.inside.is_empty() && self.has_a_place(place)) {
            self.add(Some(place), piece.inside.clone(), Wrong::JoinedNowhere);
        }
        if attr.extent.is_none() && !attr.layers.is_empty() {
            self.add(Some(place), piece.step(Step::Layer(0)), Wrong::NoExtent);
        } else if attr.extent.is_none() && attr.joined.is_some() {
            self.add(Some(place), piece.inside.clone(), Wrong::NoExtent);
        }
        for (index, layer) in attr.layers.iter().enumerate() {
            let inside = piece.step(Step::Layer(index));
            if index > 0 && is_syntax(&attr.layers[index - 1]) {
                self.add(Some(place), inside.clone(), Wrong::BytesOfTree);
            }
            self.layer(here, inside, layer);
        }
        if doubtful(&attr.evidence) {
            self.add(Some(place), piece.inside.clone(), Wrong::Confidence);
        }
    }

    /// Whether what is read there is an instance that has a position and
    /// names no stream.
    fn has_a_place(&self, place: Place) -> bool {
        let Place::Instance(index) = place else {
            return false;
        };
        let body = &self.node(self.ty).instances[index].body;
        matches!(
            body,
            InstanceBody::Read {
                pos: Some(_),
                io: None,
                ..
            }
        )
    }

    /// What is wrong with what a field holds, but for what is held in turn.
    fn what(&mut self, piece: &Piece<'a>, wrong: &mut Vec<Wrong>) {
        if let Some(one) = piece.attr
            && piece
                .before
                .iter()
                .any(|before| self.reads_first(before, one))
        {
            wrong.push(Wrong::NeverReached);
        }
        let bytes = match piece.what {
            What::Opaque => true,
            What::Bytes
            | What::Str {
                zero_ended: false, ..
            } => piece.texts() > 0,
            _ => false,
        };
        if bytes && !piece.bounded {
            wrong.push(Wrong::NoExtent);
        }
        match piece.what {
            What::Text(Text::Run { set, min, max }) => {
                if max.is_some_and(|max| max < *min) {
                    wrong.push(Wrong::RunBounds);
                } else if set.is_empty() && *min > 0 {
                    wrong.push(Wrong::NeverReads);
                }
            }
            What::Text(Text::Choice(alternatives)) if alternatives.is_empty() => {
                wrong.push(Wrong::NoAlternative);
            }
            What::Text(Text::Not(held))
                if self.reads.holds(self.reads.always_reads(self.ty, held)) =>
            {
                wrong.push(Wrong::NeverReads);
            }
            What::Composite { hash, args, types } => {
                self.composite(*hash, args.len(), types.len(), wrong);
            }
            What::User { .. } => {
                let target = self.reads.target(self.ty, piece.what);
                let wanted = target.map_or(0, |ty| self.node(ty).type_params.len());
                if wanted > 0 {
                    wrong.push(Wrong::TypeArguments { given: 0, wanted });
                }
            }
            What::TypeParam(name) if self.tree.type_param(self.ty, name).is_none() => {
                wrong.push(Wrong::NoTypeParam(name.clone()));
            }
            _ => {}
        }
        if let Some((to, index)) = piece.given {
            self.given(piece.what, to, index, wrong);
        }
        if piece.of_tree && self.reads_bytes(piece.what) {
            wrong.push(Wrong::BytesOfTree);
        }
    }

    /// Whether an alternative before another reads wherever that one would.
    fn reads_first(&self, before: &Attr, one: &Attr) -> bool {
        let starts = matches!((literal(before), literal(one)),
            (Some(start), Some(bytes)) if bytes.starts_with(start));
        let alike = before.cond.is_none() && (starts || alike(before, one));
        alike || self.reads.holds(self.reads.always_taken(self.ty, before))
    }

    // Layers.

    fn layer(&mut self, here: Here<'a>, inside: Vec<Step>, layer: &'a Layer) {
        let place = Some(here.place);
        let mut codecs = layer.codec.codecs();
        if layer.codec.choice().is_some() && codecs.any(|codec| codec.of_bytes().is_none()) {
            self.add(place, inside.clone(), Wrong::ChosenTree);
        }
        let settings = match &layer.level {
            Level::Exact(settings) => settings.as_slice(),
            Level::Tree if !is_syntax(layer) => {
                self.add(place, inside.clone(), Wrong::NoTree);
                &[]
            }
            Level::Tree | Level::Frozen => &[],
        };
        for (index, setting) in settings.iter().enumerate() {
            let knob = setting.knob;
            let mut wrong = Vec::new();
            // Those of a codec that is chosen are for the ones that take them.
            let values = || layer.codec.codecs().filter_map(|codec| values(codec, knob));
            if values().next().is_none() {
                wrong.push(Wrong::ForeignSetting(knob));
            }
            if settings[..index].iter().any(|before| before.knob == knob) {
                wrong.push(Wrong::SettingTwice(knob));
            }
            if let Some(value) = &setting.value {
                wrong.extend(self.expression(here, value, None).err());
                let written = constant(value);
                if written.is_some_and(|value| values().any(|values| !values.has(&value))) {
                    wrong.push(Wrong::SettingValue(knob));
                }
            }
            for one in wrong {
                let mut inside = inside.clone();
                inside.push(Step::Setting(index));
                self.add(place, inside, one);
            }
        }
        if doubtful(&layer.evidence) {
            self.add(place, inside, Wrong::Confidence);
        }
    }

    /// Whether what stands under a syntax reads bytes there. A type does
    /// when it has a sequence, or an instance that names no other stream. A
    /// type that is not in the library is not looked at, and the cases of a
    /// switch are looked at in their turn.
    fn reads_bytes(&self, what: &What) -> bool {
        match what {
            What::Switch(_) => false,
            What::User { .. } | What::Composite { .. } => {
                let Some(ty) = self.reads.target(self.ty, what) else {
                    return false;
                };
                let ty = self.node(ty);
                let here = |one: &Instance| matches!(one.body, InstanceBody::Read { io: None, .. });
                !ty.seq.is_empty() || ty.instances.iter().any(here)
            }
            // Looked at where it is given.
            What::TypeParam(_) => false,
            _ => true,
        }
    }

    // Composites.

    fn composite(&mut self, hash: Hash, given: usize, types: usize, wrong: &mut Vec<Wrong>) {
        let Some(&root) = self.reads.composites.get(&hash) else {
            wrong.push(Wrong::UnknownComposite(hash));
            return;
        };
        let wanted = self.node(root).params.len();
        if given != wanted {
            wrong.push(Wrong::Arguments { given, wanted });
        }
        let wanted = self.node(root).type_params.len();
        if types != wanted {
            let given = types;
            wrong.push(Wrong::TypeArguments { given, wanted });
        }
        self.taken(root, wrong);
    }

    /// What is given to a composite for the type parameter at an index. A
    /// composite that is given is looked at as any other use of it.
    fn given(&mut self, what: &What, to: Hash, index: usize, wrong: &mut Vec<Wrong>) {
        match what {
            What::User { .. } => {
                if let Some(ty) = self.reads.target(self.ty, what) {
                    self.taken(ty, wrong);
                }
            }
            What::Number(Number::Default { bytes, .. }) => {
                if *bytes > 1 && self.tree.endian(self.ty).is_none() {
                    wrong.push(Wrong::Takes(Taken::ByteOrder));
                }
            }
            What::Number(_) | What::Composite { .. } | What::TypeParam(_) => {}
            _ => return wrong.push(Wrong::NotGivable),
        }
        if self.reads_bytes(what) && self.puts_under_a_tree(to, index) {
            wrong.push(Wrong::BytesOfTree);
        }
    }

    /// Whether a composite reads its type parameter at an index as the tree
    /// of a syntax, in a field of its own. The fields of every description
    /// were looked at once for it, when the check started.
    fn puts_under_a_tree(&self, composite: Hash, index: usize) -> bool {
        let root = self.reads.composites.get(&composite);
        let file = root.map(|&root| self.tree.nodes()[root].file);
        file.is_some_and(|file| self.under_a_tree.contains(&(file, index)))
    }

    /// Adds what a type takes from around its uses.
    fn taken(&mut self, root: usize, wrong: &mut Vec<Wrong>) {
        if !self.taken.contains_key(&root) {
            let taken = self.takes(root);
            self.taken.insert(root, taken);
        }
        wrong.extend(self.taken[&root].iter().copied().map(Wrong::Takes));
    }

    /// What a composite, or a type given to one, takes from around its uses:
    /// its own type, and those it reads. The composites it uses are looked at where it uses them.
    fn takes(&self, root: usize) -> Vec<Taken> {
        let (mut parent, mut order, mut encoding) = (false, false, false);
        // How many types stand between each and what is around the root, at
        // the least: the nearest come first.
        let mut seen = HashMap::from([(root, 0)]);
        let mut left = VecDeque::from([(root, 0)]);
        // The first types of descriptions that `_root._parent` goes outwards
        // from, and how many types.
        let mut from_first = Vec::new();
        while let Some((ty, inside)) = left.pop_front() {
            let entries = &self.entries[ty];
            let loose = entries.iter().flat_map(|entry| entry.exprs.iter().copied());
            let pieces = || entries.iter().flat_map(|entry| &entry.pieces);
            let held = pieces().flat_map(|piece| piece.exprs());
            for expr in loose.chain(held) {
                let (up, of_first) = reaches_up(expr);
                parent |= up > inside;
                from_first.push((self.first_of(ty), of_first));
            }
            for piece in pieces() {
                match piece.what {
                    What::Number(Number::Default { bytes, .. }) if *bytes > 1 => {
                        order |= self.tree.endian(ty).is_none();
                    }
                    What::Str { encoding: None, .. } => {
                        encoding |= self.tree.encoding(ty).is_none();
                    }
                    What::User { .. } => {
                        let target = self.reads.target(ty, piece.what);
                        if let Some(target) = target.filter(|target| !seen.contains_key(target)) {
                            seen.insert(target, inside + 1);
                            left.push_back((target, inside + 1));
                        }
                    }
                    _ => {}
                }
            }
        }
        // `_root._parent` is `_parent` as the first type of the description
        // writes it: past the root when that type is not so deep.
        let past = |(first, up): &(usize, usize)| seen.get(first).is_some_and(|inside| up > inside);
        parent |= from_first.iter().any(past);
        let all = [
            (parent, Taken::Parent),
            (order, Taken::ByteOrder),
            (encoding, Taken::Encoding),
        ];
        all.into_iter()
            .filter_map(|(is, one)| is.then_some(one))
            .collect()
    }

    // Relations.

    fn relation(&mut self, here: Here<'a>, piece: &Piece<'a>, relation: &'a Relation) {
        let place = Some(here.place);
        let inside = piece.step(Step::Relation);
        if !may_be_worth(piece.what, relation) {
            self.add(place, inside.clone(), Wrong::NotWhole);
        }
        if relation.base.is_some_and(|base| !(2..=36).contains(&base)) {
            self.add(place, inside.clone(), Wrong::NoDigits);
        }
        for (index, quantity) in relation.of.iter().enumerate() {
            if let Err(wrong) = self.quantity(here, quantity) {
                let mut inside = inside.clone();
                inside.push(Step::Measured(index));
                self.add(place, inside, wrong);
            }
        }
        if let Err(wrong) = self.expression(here, &relation.value, Some(relation.of.len())) {
            self.add(place, inside.clone(), wrong);
        }
        if let Some(Err(wrong)) = (relation.cond.as_ref()).map(|c| self.expression(here, c, None)) {
            self.add(place, inside.clone(), wrong);
        }
        if doubtful(&relation.evidence) {
            self.add(place, inside, Wrong::Confidence);
        }
    }

    fn quantity(&self, here: Here<'a>, quantity: &'a Quantity) -> Result<(), Wrong> {
        match quantity {
            Quantity::Len(region) => self.region(here, region, false),
            Quantity::Checksum { region, own, .. } => self.region(here, region, own.is_none()),
            Quantity::Count(field) => {
                for last in self
                    .ways(here, field)?
                    .1
                    .iter()
                    .filter_map(|way| way.last())
                {
                    if last.attr.repeat.is_none() || last.element.is_some() {
                        let name = last.attr.id.clone().unwrap_or_default();
                        return Err(Wrong::NotRepeated(name));
                    }
                }
                Ok(())
            }
            Quantity::Offset(field) => {
                let starts = |way: &Way| self.starts_whole(way);
                match self.ways(here, field)?.1.iter().all(starts) {
                    true => Ok(()),
                    false => Err(Wrong::MidByte),
                }
            }
        }
    }

    /// Whether a field starts at a whole byte, as far as it can be told.
    fn starts_whole(&self, way: &Way) -> bool {
        self.whole_at(way, 0)
    }

    /// Whether a byte starts so many fields after the last of a way.
    fn whole_at(&self, way: &Way, after: usize) -> bool {
        way.last().is_none_or(|spot| match spot.place {
            Place::Seq(at) => !shares_a_byte(self.node(spot.ty), at + after),
            _ => true,
        })
    }

    /// `apart` when the region may not hold the field itself.
    fn region(&self, here: Here<'a>, region: &'a Region, apart: bool) -> Result<(), Wrong> {
        if region
            .decoded
            .is_some_and(|codec| codec.of_bytes().is_none())
        {
            return Err(Wrong::BytesOfTree);
        }
        let ends = [&region.first, &region.last].map(|end| (is_stream(end), end));
        if ends.iter().any(|(stream, _)| stream.is_some()) {
            // Where a stream stands is not known before a file is read.
            return ends.into_iter().try_for_each(|(stream, end)| match stream {
                Some(base) => self.tops(base).map(drop),
                None => self.ways(here, end).map(drop),
            });
        }
        let (base, firsts) = self.ways(here, &region.first)?;
        let (last_base, lasts) = self.ways(here, &region.last)?;
        if base != last_base {
            return Err(Wrong::Apart);
        }
        // One pair for each type the names are looked up from.
        for (first, last) in firsts.iter().zip(&lasts) {
            follow_each_other(first, last)?;
            if !self.starts_whole(first) || !self.whole_at(last, 1) {
                return Err(Wrong::MidByte);
            }
            if apart && self.holds(here, base, first, last) {
                return Err(Wrong::HoldsItself);
            }
        }
        Ok(())
    }

    /// The first type of the description a type stands in.
    fn first_of(&self, ty: usize) -> usize {
        self.tree.roots()[self.tree.nodes()[ty].file]
    }

    /// Whether every structure of the type is an element of a repeated field.
    fn is_element(&self) -> bool {
        let uses = &self.read_by[self.ty];
        self.tree.roots().first() != Some(&self.ty)
            && !uses.is_empty()
            && uses.iter().all(|&at| self.uses[at].repeated)
    }

    /// The types a name is looked up from.
    fn tops(&self, base: Base) -> Result<BTreeSet<usize>, Wrong> {
        let (from, up) = match base {
            Base::Root(up) => (self.first_of(self.ty), up),
            Base::Up(up) => (self.ty, up),
        };
        let mut tops = BTreeSet::from([from]);
        for _ in 0..up {
            let mut around = BTreeSet::new();
            for ty in tops {
                let uses = &self.read_by[ty];
                // The first type of the library is read with nothing around
                // it, whatever else reads it.
                if uses.is_empty() || self.tree.roots().first() == Some(&ty) {
                    return Err(Wrong::NoParent);
                }
                for &at in uses {
                    if self.uses[at].parent_set {
                        return Err(Wrong::NotFollowed);
                    }
                    around.insert(self.uses[at].by);
                }
            }
            tops = around;
        }
        Ok(tops)
    }

    /// The way to a field from each type its name is looked up from.
    fn ways<'e>(&self, here: Here<'a>, expr: &'e Expr) -> Result<(Base, Vec<Way<'a, 'e>>), Wrong> {
        let Named { base, names } = named(expr).ok_or(Wrong::NotFollowed)?;
        for element in names.iter().filter_map(|one| one.element) {
            self.expression(here, element, None)?;
        }
        let way = |top| self.way(top, &names);
        let ways: Result<Vec<_>, _> = self.tops(base)?.into_iter().map(way).collect();
        Ok((base, ways?))
    }

    fn way<'e>(&self, top: usize, names: &[Picked<'e>]) -> Result<Way<'a, 'e>, Wrong> {
        let (mut ty, mut way) = (top, Vec::new());
        for (index, one) in names.iter().enumerate() {
            let (name, element) = (one.name, one.element);
            let last = index + 1 == names.len();
            let (place, attr) = match find(self.node(ty), name) {
                None => return Err(Wrong::NoField(name.into())),
                Some(Found::Given) if last => return Err(Wrong::NotRead(name.into())),
                Some(Found::Given) => return Err(Wrong::NotFollowed),
                Some(Found::Read(place, attr)) => (place, attr),
            };
            if element.is_some() && attr.repeat.is_none() {
                return Err(Wrong::NotRepeated(name.into()));
            }
            if element.and_then(whole_constant).is_some_and(|at| at < 0) {
                return Err(Wrong::NoField(name.into()));
            }
            way.push(Spot {
                ty,
                place,
                attr,
                element,
            });
            if !last {
                let a_list = attr.repeat.is_some() && element.is_none();
                let seen = one.seen.map(|seen| {
                    let path: Vec<String> = seen.split("::").map(str::to_string).collect();
                    self.tree.find_type(self.ty, &path)
                });
                let target = seen.unwrap_or_else(|| self.reads.target(ty, &attr.what));
                ty = target.filter(|_| !a_list).ok_or(Wrong::NotFollowed)?;
            }
        }
        Ok(way)
    }

    /// Whether a region holds the field looked at, in one of the ways its
    /// type is read from the one the region is named from.
    fn holds(&self, here: Here, base: Base, first: &[Spot], last: &[Spot]) -> bool {
        let depth = match base {
            Base::Up(up) => Some(up),
            Base::Root(_) => None,
        };
        // A type, how deep it is read, and whether it is the one that the
        // way to each end goes through there: if not, it is past the start,
        // or before the end.
        let start = (first[0].ty, 0, true, true);
        let (mut seen, mut left) = (HashSet::from([start]), vec![start]);
        while let Some((ty, at, on_first, on_last)) = left.pop() {
            let within = |place: Place| {
                let first = side(first, at, on_first, place, |here, end| here > end)?;
                let last = side(last, at, on_last, place, |here, end| here < end)?;
                Some((first, last))
            };
            let arrived = ty == self.ty && depth.is_none_or(|depth| depth == at);
            if arrived && within(here.place).is_some() {
                return true;
            }
            if depth == Some(at) {
                continue;
            }
            for &index in &self.reading[ty] {
                let Use { place, to, .. } = self.uses[index];
                let Some((on_first, on_last)) = within(place) else {
                    continue;
                };
                // Past both ways, how deep no longer counts for a name from
                // the root: types that read each other are met once.
                let free = depth.is_none() && !on_first && !on_last;
                let at = if free { usize::MAX } else { at + 1 };
                let next = (to, at, on_first, on_last);
                if seen.insert(next) {
                    left.push(next);
                }
            }
        }
        false
    }

    /// The first fault of an expression. `measured` is how many things are
    /// measured, in the value of a relation. The names looked up are those
    /// of the type and those after `_parent`, `_root` and `_root._parent`.
    fn expression(
        &self,
        here: Here<'a>,
        expr: &Expr,
        measured: Option<usize>,
    ) -> Result<(), Wrong> {
        let mut left = vec![expr];
        while let Some(expr) = left.pop() {
            if let Some(base) = base(expr) {
                self.tops(base)?;
                continue;
            }
            match expr {
                Expr::Index(of, index) if is_underscore(of) => {
                    let measured = measured.ok_or(Wrong::Underscore)?;
                    match **index {
                        Expr::Int(at) if (0..measured as i128).contains(&at) => continue,
                        _ => return Err(Wrong::NotMeasured),
                    }
                }
                Expr::Name(name) => self.name(here, name, measured.is_some())?,
                Expr::Member(of, name) if !of_the_language(name) => {
                    if let Some(base) = base(of) {
                        for top in self.tops(base)? {
                            find(self.node(top), name)
                                .ok_or_else(|| Wrong::NoField(name.clone()))?;
                        }
                        continue;
                    }
                }
                _ => {}
            }
            left.extend(expr.parts().into_iter().rev());
        }
        Ok(())
    }

    /// A name alone. `is_value` in the value of a relation, which may use
    /// its own field only for another element of it.
    fn name(&self, here: Here<'a>, name: &str, is_value: bool) -> Result<(), Wrong> {
        let once = !here.repeated;
        match name {
            "_" => Err(Wrong::Underscore),
            "_index" if once && !self.is_element() => Err(Wrong::NoIndex),
            _ if of_the_language(name) => Ok(()),
            _ if is_value && once && here.attr.id.as_deref() == Some(name) => Err(Wrong::OwnValue),
            _ => match find(self.node(self.ty), name) {
                Some(_) => Ok(()),
                None => Err(Wrong::NoField(name.into())),
            },
        }
    }
}

fn is_underscore(expr: &Expr) -> bool {
    matches!(expr, Expr::Name(name) if name == "_")
}

/// Whether a place, so deep on the way to an end of a region, is still on
/// that way; `None` when it is on the wrong side of the end.
fn side(
    way: &[Spot],
    at: usize,
    on_way: bool,
    place: Place,
    inside: impl Fn(usize, usize) -> bool,
) -> Option<bool> {
    if !on_way {
        return Some(false);
    }
    match (place, way[at].place) {
        (place, end) if place == end => Some(at + 1 < way.len()),
        (Place::Seq(place), Place::Seq(end)) if inside(place, end) => Some(false),
        _ => None,
    }
}
