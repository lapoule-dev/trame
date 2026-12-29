//! The bits of a description: a count over the model.
//!
//! What a description says is told as a sequence of things, each of which is
//! one of so many, a whole number, or bits as they are ([`Told`]), and the
//! count is what they cost together. No coder of descriptions is written:
//! [`Score::stored_bytes`](crate::Score::stored_bytes) stands beside the
//! count, the size of a real message, which holds the names as well.
//!
//! # The lengths of a prefix code
//!
//! The count is the lengths of a prefix code over descriptions, where two
//! descriptions that read the same bytes the same way may be one, as two
//! that differ by their names alone. What a description is worth on files
//! rests on it: a search chooses a description after it has seen the files,
//! and what it chose is paid by the bits that tell it apart from every
//! other one, so that `2^-bits` add up to one at most over all
//! descriptions.
//!
//! It holds because a decoder that was told what comes before knows which
//! alternatives there are for what comes next, and each pays for them all.
//! Three things are held by the tests over descriptions drawn at random, and
//! make it so:
//!
//! - of two descriptions that are not told the same, the first thing that
//!   differs is one of the same alternatives for both, and neither ends
//!   before the other: the sequences are a prefix code;
//! - two descriptions that are told the same read the same files, and
//!   leave the same bits free;
//! - the bits are those of the sequence.
//!
//! # What is told of what depends on another place
//!
//! A name costs nothing where it is given, and names are looked for where
//! they are used. So what a use finds is told, not the name:
//!
//! - a type is told by which of the types that count it is, whatever its
//!   name and wherever it is nested;
//! - a type that reads a number without a byte order, bits without a bit
//!   order or text without an encoding takes them from the types around it.
//!   Where a type stands is not told, so each type tells the ones that it
//!   ends up with, once, and only when something in it takes them. What a
//!   type says of them that nothing takes is not told, and costs nothing;
//! - an enum is told where something of it changes what is read: a label in
//!   an expression, and a `valid` that is `in-enum`. It is one of those
//!   told before, or a new one, which is then told with its values;
//! - a name after a dot is one of those told before, or a new one: a name
//!   that the language gives, a name of fields, or both, and then which of
//!   the fields of all the types have it. Which one of them it is follows
//!   from what stands before the dot;
//! - an encoding is one of those told before, or a new one, with its
//!   letters;
//! - `_root`, in a type that is not the first, is the first type or another
//!   one: the first of the description that it was imported with.
//!
//! | What is said | Bits |
//! |---|---|
//! | an identifier, the name of an enum on a field, imports, evidence, a type that nothing reaches from the first | 0 |
//! | how many types count, less one | `2 * floor(log2(n + 1)) + 1` |
//! | how many parameters, fields, instances and type parameters each has | as four lists |
//! | the byte order of a type that takes one from itself or from around it | `log2 3`: one, the other, or one that a value chooses; this one is of a type, `log2` of how many types count, and is told the first time: its expression and its cases |
//! | the bit order, likewise | 1 |
//! | the encoding, likewise | something that may be absent, then one of those told before or a new one |
//! | one among those told before, or a new one, where `n` were | `log2 (n + 1)` |
//! | a new encoding | a text |
//! | a new enum | the list of its values |
//! | a new name after a dot | 2, which says which kind it is; `log2 16` when the language gives it; and when fields have it, how many less one, and which: `log2 C(m, k)` for `k` of the `m` fields, instances and parameters of all the types that count |
//! | one of the `K` variants of an enum of the model | `log2 K` |
//! | something that may be absent, a truth | 1 |
//! | a whole number `n`, and how many things a list holds | `2 * floor(log2(n + 1)) + 1` |
//! | a whole number that may be negative | the same of its size, and 1 |
//! | a byte: of `contents`, a terminator, padding | 8 |
//! | a text: an encoding, a literal, the name of a routine | its length, and 8 for each byte |
//! | a float | 64 |
//! | a set of bytes | 256 |
//! | a type, by its name, and a composite, by its hash | `log2` of how many types count |
//! | a type parameter, by its name | `log2` of how many there are in all |
//! | a name in an expression | `log2` of the fields, instances and parameters of the type it stands in, and 5 |
//! | the type of a cast, of a size, of a parameter | `log2 3`, and: `log2` of how many types count when it is one of them; `log2` of the numbers of the language when it is one; else its text |
//! | joined streams | the list, the bytes of each, and which |
//! | a label of an enum in an expression | the enum, and `log2` of how many values it has |
//! | `_root` in a type that is not the first, the first time | 1, and when it is not the first type, `log2` of how many types count |
//! | a node of an expression | `log2 16`, and what the node holds |
//!
//! The 5 are the names that every type has: `_`, `_parent`, `_root`, `_io`
//! and `_index`. The types that count are the first type and those that it
//! reaches ([`Deps::reachable`]). A type is its parameters, its fields and
//! its instances.
//!
//! What names nothing, as a type that is not defined or a name that no type
//! has, is told by its letters, which no decoder would know from the rest: a
//! description that holds one has no score, and its bits are worth
//! nothing.

use std::cell::{Cell, OnceCell};
use std::collections::{HashMap, HashSet};

use trame_core::expr::{BinOp, Expr, UnOp};
use trame_core::hash::Hash;
use trame_core::model::deps::Deps;
use trame_core::model::enrich::{Alphabet, Knob};
use trame_core::model::hash::Hashes;
use trame_core::model::tree::Tree;
use trame_core::model::{
    Attr, Codec, Coding, Constant, Endian, Enum, Extent, InstanceBody, Layer, Level, Library,
    Meaning, Number, Own, Process, Quantity, Region, Relation, Repeat, Size, Terminator, Text,
    Type, Valid, ValueType, What,
};
use trame_core::prim::{Kind, Order, Prim};

/// The names that every type has.
const OWN_NAMES: &[&str] = &["_", "_parent", "_root", "_io", "_index"];

/// The names that the language gives after a dot, as its documentation
/// lists them: what a structure, a stream and a list have, and the methods
/// of the values.
const GIVEN: &[&str] = &[
    "_io",
    "_parent",
    "_root",
    "_sizeof",
    "eof",
    "first",
    "last",
    "length",
    "max",
    "min",
    "pos",
    "reverse",
    "size",
    "substring",
    "to_i",
    "to_s",
];

/// One thing that is told of a description.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Told {
    /// One of so many.
    One { which: usize, of: usize },
    /// Some of so many things, when how many they are was told.
    Some { which: Vec<usize>, of: usize },
    /// A whole number that is not negative.
    Whole(u128),
    /// So many bits, as they are.
    Bits { value: u64, width: u32 },
}

impl Told {
    fn bits(&self) -> f64 {
        match self {
            // None when there is no choice.
            Told::One { of, .. } => (*of.max(&1) as f64).log2(),
            Told::Some { which, of } => {
                let few = which.len().min(of.saturating_sub(which.len()));
                let ways = (1..=few).map(|one| ((of - few + one) as f64 / one as f64).log2());
                ways.sum()
            }
            Told::Whole(number) => f64::from(2 * number.saturating_add(1).ilog2() + 1),
            Told::Bits { width, .. } => f64::from(*width),
        }
    }
}

/// The bits of a description: see the table of the module. A model that
/// holds something deeper than any description that is read
/// ([`crate::deep`]) is none, and has no end of bits.
pub fn description_bits(library: &Library) -> f64 {
    if crate::deep::within(library).is_err() {
        return f64::INFINITY;
    }
    let mut bits = 0.0;
    tell(library, &mut |told| bits += told.bits());
    bits
}

/// What is told of a description, in order.
#[cfg(test)]
pub(crate) fn told(library: &Library) -> Vec<Told> {
    let mut all = Vec::new();
    tell(library, &mut |told| all.push(told));
    all
}

fn tell(library: &Library, to: &mut dyn FnMut(Told)) {
    let tree = Tree::new(library);
    let Some(&first) = tree.roots().first() else {
        return;
    };
    let nodes = tree.nodes();
    let counted = counted(&tree, first);
    let mut teller = Teller::new(&tree, &counted, to);
    // One type at least.
    teller.whole(counted.len() as u128 - 1);
    for &ty in &counted {
        let ty = nodes[ty].ty;
        teller.count(&ty.params);
        teller.count(&ty.type_params);
        teller.count(&ty.seq);
        teller.count(&ty.instances);
    }
    for &ty in &counted {
        teller.of(ty);
    }
}

/// The types that count: the first, then those that it reaches.
fn counted(tree: &Tree, first: usize) -> Vec<usize> {
    let mut counted = Deps::of(tree).reachable(first);
    counted.retain(|&ty| ty != first);
    counted.insert(0, first);
    counted
}

/// The bits that the `valid` of each of these fields takes when it is told
/// alone: what it shares with the rest of the description, as an enum that
/// others name, is told again. Each field is given with the type that holds
/// it, as the tree numbers it.
pub(crate) fn valid_bits(library: &Library, fields: &[(usize, &Attr)]) -> Vec<f64> {
    let tree = Tree::new(library);
    let Some(&first) = tree.roots().first() else {
        return vec![0.0; fields.len()];
    };
    let counted = counted(&tree, first);
    let bits = Cell::new(0.0);
    let mut add = |told: Told| bits.set(bits.get() + told.bits());
    let mut teller = Teller::new(&tree, &counted, &mut add);
    let mut each = Vec::with_capacity(fields.len());
    for &(ty, attr) in fields {
        teller.forget();
        teller.stand_in(ty);
        teller.rooted = ty == first;
        bits.set(0.0);
        if let Some(valid) = &attr.valid {
            teller.valid(valid, attr);
        }
        each.push(bits.get());
    }
    each
}

/// The names of the fields of a type, of its instances and of its
/// parameters: none for a field that has none.
fn names(ty: &Type) -> impl Iterator<Item = Option<&str>> {
    let fields = ty.seq.iter().map(|one| one.id.as_deref());
    let instances = ty.instances.iter().map(|one| Some(one.id.as_str()));
    let params = ty.params.iter().map(|one| Some(one.id.as_str()));
    fields.chain(instances).chain(params)
}

/// What something in a type takes from the type or from those around it.
#[derive(Clone, Copy, Default)]
struct Takes {
    endian: bool,
    bit_order: bool,
    encoding: bool,
}

/// Tells a description.
struct Teller<'t, 'a> {
    tree: &'t Tree<'a>,
    /// The hash of each type, for the composites, which are used by it.
    hashes: OnceCell<Hashes>,
    /// The types that count, by their place in the tree: which one each is.
    places: HashMap<usize, usize>,
    /// The fields, instances and parameters of the types that count, by
    /// their names, and how many there are.
    members: HashMap<&'a str, Vec<usize>>,
    all: usize,
    /// The type parameters of these types, each with its type.
    type_params: Vec<(usize, &'a str)>,
    to: &'t mut dyn FnMut(Told),
    /// The type being told, and its names.
    ty: usize,
    names: HashMap<&'a str, usize>,
    /// What was told: the enums, the names after a dot, the encodings, and
    /// the types whose byte order a value chooses.
    enums: Vec<*const Enum>,
    after_dots: HashMap<String, usize>,
    encodings: Vec<String>,
    choices: HashSet<usize>,
    /// Of the type being told: what something in it takes, and whether the
    /// type that `_root` is was told.
    takes: Takes,
    rooted: bool,
}

impl<'t, 'a> Teller<'t, 'a> {
    fn new(tree: &'t Tree<'a>, counted: &[usize], to: &'t mut dyn FnMut(Told)) -> Teller<'t, 'a> {
        let nodes = tree.nodes();
        // The fields, instances and parameters of all the types, by their
        // names, and the type parameters.
        let mut members: HashMap<&str, Vec<usize>> = HashMap::new();
        let (mut all, mut type_params) = (0, Vec::new());
        for &ty in counted {
            for name in names(nodes[ty].ty) {
                if let Some(name) = name {
                    members.entry(name).or_default().push(all);
                }
                all += 1;
            }
            let params = nodes[ty].ty.type_params.iter();
            type_params.extend(params.map(|name| (ty, name.as_str())));
        }
        let places = counted.iter().enumerate();
        Teller {
            places: places.map(|(place, &ty)| (ty, place)).collect(),
            tree,
            hashes: OnceCell::new(),
            members,
            all,
            type_params,
            to,
            ty: tree.roots()[0],
            names: HashMap::new(),
            enums: Vec::new(),
            after_dots: HashMap::new(),
            encodings: Vec::new(),
            choices: HashSet::new(),
            takes: Takes::default(),
            rooted: false,
        }
    }

    /// Nothing was told yet.
    fn forget(&mut self) {
        self.enums.clear();
        self.after_dots.clear();
        self.encodings.clear();
        self.choices.clear();
    }

    fn one(&mut self, which: usize, of: usize) {
        (self.to)(Told::One { which, of });
    }

    fn whole(&mut self, number: u128) {
        (self.to)(Told::Whole(number));
    }

    fn signed(&mut self, number: i128) {
        self.whole(number.unsigned_abs());
        self.truth(number < 0);
    }

    fn bits(&mut self, value: u64, width: u32) {
        (self.to)(Told::Bits { value, width });
    }

    fn byte(&mut self, byte: u8) {
        self.bits(u64::from(byte), 8);
    }

    fn truth(&mut self, truth: bool) {
        self.bits(u64::from(truth), 1);
    }

    fn order(&mut self, order: Order) {
        self.truth(order == Order::Big);
    }

    /// How many things a list holds.
    fn count<T>(&mut self, list: &[T]) {
        self.whole(list.len() as u128);
    }

    fn text(&mut self, text: &str) {
        self.whole(text.len() as u128);
        text.bytes().for_each(|byte| self.byte(byte));
    }

    /// Something that may be absent.
    fn option<T>(&mut self, one: &Option<T>, tell: impl FnOnce(&mut Self, &T)) {
        self.truth(one.is_some());
        if let Some(one) = one {
            tell(self, one);
        }
    }

    /// The names of a type, for the expressions that stand in it.
    fn stand_in(&mut self, ty: usize) {
        self.ty = ty;
        let names = names(self.tree.nodes()[ty].ty).enumerate();
        self.names = names.filter_map(|(at, name)| Some((name?, at))).collect();
    }

    /// One of the types that count, or the letters of what is none.
    fn counted(&mut self, ty: Option<usize>, written: &str) {
        match ty.and_then(|ty| self.places.get(&ty)) {
            Some(&place) => self.one(place, self.places.len()),
            None => self.text(written),
        }
    }

    /// An encoding: one of those told before, or a new one.
    fn encoding(&mut self, name: &str) {
        let before = self.encodings.len();
        let known = self.encodings.iter().position(|one| one == name);
        self.one(known.unwrap_or(before), before + 1);
        if known.is_none() {
            self.encodings.push(name.to_string());
            self.text(name);
        }
    }

    /// An enum, likewise.
    fn one_enum(&mut self, one: &Enum) {
        let before = self.enums.len();
        let known = self.enums.iter().position(|told| std::ptr::eq(*told, one));
        self.one(known.unwrap_or(before), before + 1);
        if known.is_none() {
            self.enums.push(one);
            self.count(&one.values);
            one.values.iter().for_each(|(value, _)| self.signed(*value));
        }
    }

    /// A name after a dot, likewise.
    fn after_dot(&mut self, name: &str) {
        let before = self.after_dots.len();
        let known = self.after_dots.get(name).copied();
        self.one(known.unwrap_or(before), before + 1);
        if known.is_some() {
            return;
        }
        self.after_dots.insert(name.to_string(), before);
        let given = GIVEN.iter().position(|one| *one == name);
        let members = self.members.get(name).cloned();
        let kind = match (given, &members) {
            (Some(_), None) => 0,
            (None, Some(_)) => 1,
            (Some(_), Some(_)) => 2,
            (None, None) => 3,
        };
        self.one(kind, 4);
        if let Some(given) = given {
            self.one(given, GIVEN.len());
        }
        if let Some(which) = members {
            self.whole(which.len() as u128 - 1);
            (self.to)(Told::Some {
                which,
                of: self.all,
            });
        }
        if kind == 3 {
            self.text(name);
        }
    }

    /// A type.
    fn of(&mut self, ty: usize) {
        self.stand_in(ty);
        (self.takes, self.rooted) = (Takes::default(), ty == self.tree.roots()[0]);
        let node = self.tree.nodes()[ty].ty;
        for param in &node.params {
            self.option(&param.ty, |to, ty| to.value_type(ty));
        }
        node.seq.iter().for_each(|attr| self.attr(attr));
        for instance in &node.instances {
            match &instance.body {
                InstanceBody::Value { value, cond, .. } => {
                    self.truth(false);
                    self.expr(value);
                    self.maybe(cond);
                }
                InstanceBody::Read { pos, io, attr } => {
                    self.truth(true);
                    self.maybe(pos);
                    self.maybe(io);
                    self.attr(attr);
                }
            }
        }
        // What something in it takes from it or from around it: whether it
        // does was told.
        if self.takes.bit_order {
            self.order(self.tree.bit_order(ty));
        }
        if self.takes.encoding {
            let encoding = self.tree.encoding(ty);
            self.option(&encoding, |to, name| to.encoding(name));
        }
        if self.takes.endian {
            self.endian(ty);
        }
    }

    /// The byte order that a type ends up with. A description in which
    /// nothing gives one has no parser.
    fn endian(&mut self, ty: usize) {
        let Some((from, endian)) = self.tree.endian(ty) else {
            return self.text("");
        };
        match endian {
            Endian::Fixed(Order::Little) => self.one(0, 3),
            Endian::Fixed(Order::Big) => self.one(1, 3),
            Endian::Switch(choice) => {
                self.one(2, 3);
                self.counted(Some(from), "");
                if self.choices.insert(from) {
                    self.stand_in(from);
                    self.rooted = from == self.tree.roots()[0];
                    self.expr(&choice.on);
                    self.count(&choice.cases);
                    for (key, order) in &choice.cases {
                        self.maybe(key);
                        self.order(*order);
                    }
                }
            }
        }
    }

    fn maybe(&mut self, expr: &Option<Expr>) {
        self.option(expr, |to, expr| to.expr(expr));
    }

    fn exprs(&mut self, list: &[Expr]) {
        self.count(list);
        list.iter().for_each(|one| self.expr(one));
    }

    fn attr(&mut self, attr: &Attr) {
        self.what(&attr.what);
        self.option(&attr.extent, |to, extent| to.extent(extent));
        self.option(&attr.process, |to, process| to.process(process));
        self.option(&attr.valid, |to, valid| to.valid(valid, attr));
        self.option(&attr.repeat, |to, repeat| to.repeat(repeat));
        self.maybe(&attr.cond);
        self.maybe(&attr.parent);
        self.option(&attr.relation, |to, relation| to.relation(relation));
        self.count(&attr.layers);
        attr.layers.iter().for_each(|one| self.layer(one));
        self.option(&attr.means, |to, means| to.meaning(means));
        self.option(&attr.joined, |to, joined| {
            to.expr(&joined.of);
            to.expr(&joined.each);
            to.maybe(&joined.cond);
        });
    }

    fn what(&mut self, what: &What) {
        let which = match what {
            What::Magic(_) => 0,
            What::Bytes => 1,
            What::Str { .. } => 2,
            What::Number(_) => 3,
            What::Bits { .. } => 4,
            What::User { .. } => 5,
            What::Composite { .. } => 6,
            What::TypeParam(_) => 7,
            What::Switch(_) => 8,
            What::Opaque => 9,
            What::Text(_) => 10,
        };
        self.one(which, 11);
        match what {
            What::Magic(bytes) => {
                self.count(bytes);
                bytes.iter().for_each(|byte| self.byte(*byte));
            }
            What::Bytes | What::Opaque => {}
            What::Str {
                encoding,
                zero_ended,
            } => {
                self.option(encoding, |to, name| to.encoding(name));
                self.truth(*zero_ended);
                self.takes.encoding |= encoding.is_none();
            }
            What::Number(number) => {
                self.number(number);
                let takes = matches!(number, Number::Default { bytes, .. } if *bytes > 1);
                self.takes.endian |= takes;
            }
            What::Bits { width, order } => {
                self.whole(u128::from(*width));
                self.option(order, |to, order| to.order(*order));
                self.takes.bit_order |= order.is_none();
            }
            What::User { path, args } => {
                let found = self.tree.find_type(self.ty, path);
                self.counted(found, &path.join("::"));
                self.exprs(args);
            }
            What::Composite { hash, args, types } => {
                self.counted(self.composite(*hash), &hash.to_string());
                self.exprs(args);
                self.count(types);
                types.iter().for_each(|one| self.what(one));
            }
            What::TypeParam(name) => {
                // One that the first type of its description has.
                let root = self.tree.roots()[self.tree.nodes()[self.ty].file];
                let is = |one: &(usize, &str)| *one == (root, name.as_str());
                match self.type_params.iter().position(is) {
                    Some(place) => self.one(place, self.type_params.len()),
                    None => self.text(name),
                }
            }
            What::Switch(switch) => {
                self.expr(&switch.on);
                self.count(&switch.cases);
                for (key, what) in &switch.cases {
                    self.maybe(key);
                    self.what(what);
                }
            }
            What::Text(text) => self.piece(text),
        }
    }

    fn composite(&self, hash: Hash) -> Option<usize> {
        let hashes = self.hashes.get_or_init(|| Hashes::of(self.tree));
        hashes.root(self.tree, hash)
    }

    /// A piece of text.
    fn piece(&mut self, text: &Text) {
        match text {
            Text::Run { set, min, max } => {
                self.one(0, 4);
                for word in 0..4u16 {
                    let has = |bit: &u16| set.has((64 * word + bit) as u8);
                    let word = (0..64u16).filter(has).fold(0, |word, bit| word | 1 << bit);
                    self.bits(word, 64);
                }
                self.whole(u128::from(*min));
                self.option(max, |to, max| to.whole(u128::from(*max)));
            }
            Text::Choice(alternatives) => {
                self.one(1, 4);
                self.count(alternatives);
                alternatives.iter().for_each(|one| self.attr(one));
            }
            Text::Ahead(what) => {
                self.one(2, 4);
                self.what(what);
            }
            Text::Not(what) => {
                self.one(3, 4);
                self.what(what);
            }
        }
    }

    fn number(&mut self, number: &Number) {
        match number {
            Number::Exact(prim) => {
                self.truth(false);
                self.prim(*prim);
            }
            Number::Default { kind, bytes } => {
                self.truth(true);
                let kind = match kind {
                    Kind::Unsigned => 0,
                    Kind::Signed => 1,
                    Kind::Float => 2,
                };
                self.one(kind, 3);
                self.whole(*bytes as u128);
            }
        }
    }

    /// One of the numbers of the language.
    fn prim(&mut self, prim: Prim) {
        let which = Prim::ALL.iter().position(|one| *one == prim);
        self.one(which.unwrap_or(Prim::ALL.len()), Prim::ALL.len());
    }

    fn extent(&mut self, extent: &Extent) {
        match extent {
            Extent::Sized {
                size,
                terminator,
                pad_right,
            } => {
                self.truth(false);
                match size {
                    Size::Bytes(size) => {
                        self.truth(false);
                        self.expr(size);
                    }
                    Size::ToEnd => self.truth(true),
                }
                self.option(terminator, |to, one| to.terminator(one));
                self.option(pad_right, |to, byte| to.byte(*byte));
            }
            Extent::Terminated(terminator) => {
                self.truth(true);
                self.terminator(terminator);
            }
        }
    }

    fn terminator(&mut self, terminator: &Terminator) {
        let Terminator {
            byte,
            include,
            consume,
            eos_error,
        } = *terminator;
        self.byte(byte);
        self.truth(include);
        self.truth(consume);
        self.truth(eos_error);
    }

    fn process(&mut self, process: &Process) {
        let which = match process {
            Process::Xor(_) => 0,
            Process::Rol(_) => 1,
            Process::Ror(_) => 2,
            Process::Zlib => 3,
            Process::Custom { .. } => 4,
        };
        self.one(which, 5);
        match process {
            Process::Xor(by) | Process::Rol(by) | Process::Ror(by) => self.expr(by),
            Process::Zlib => {}
            Process::Custom { name, args } => {
                self.text(name);
                self.exprs(args);
            }
        }
    }

    /// The `valid` of a field.
    fn valid(&mut self, valid: &Valid, of: &Attr) {
        self.maybe(&valid.eq);
        self.maybe(&valid.min);
        self.maybe(&valid.max);
        self.exprs(&valid.any_of);
        self.maybe(&valid.expr);
        self.truth(valid.in_enum);
        if valid.in_enum {
            let path = of.enum_name.as_deref().unwrap_or_default();
            match self.tree.find_enum(self.ty, path) {
                Some(one) => self.one_enum(one),
                None => self.text(&path.join("::")),
            }
        }
    }

    fn repeat(&mut self, repeat: &Repeat) {
        let which = match repeat {
            Repeat::Times(_) => 0,
            Repeat::ToEnd => 1,
            Repeat::Until(_) => 2,
            Repeat::Many { .. } => 3,
        };
        self.one(which, 4);
        match repeat {
            Repeat::Times(by) | Repeat::Until(by) => self.expr(by),
            Repeat::ToEnd => {}
            Repeat::Many { min } => self.whole(u128::from(*min)),
        }
    }

    fn relation(&mut self, relation: &Relation) {
        self.count(&relation.of);
        relation.of.iter().for_each(|one| self.quantity(one));
        self.expr(&relation.value);
        self.maybe(&relation.cond);
        self.option(&relation.base, |to, base| to.whole(u128::from(*base)));
    }

    fn quantity(&mut self, quantity: &Quantity) {
        let which = match quantity {
            Quantity::Len(_) => 0,
            Quantity::Count(_) => 1,
            Quantity::Offset(_) => 2,
            Quantity::Checksum { .. } => 3,
        };
        self.one(which, 4);
        match quantity {
            Quantity::Len(of) => self.region(of),
            Quantity::Count(of) | Quantity::Offset(of) => self.expr(of),
            Quantity::Checksum {
                algorithm,
                region,
                own,
            } => {
                // One of those that the codecs know: a byte.
                self.byte(*algorithm as u8);
                self.region(region);
                self.option(own, |to, own| match own {
                    Own::Byte(byte) => {
                        to.truth(false);
                        to.byte(*byte);
                    }
                    Own::LeftOut => to.truth(true),
                });
            }
        }
    }

    fn region(&mut self, region: &Region) {
        self.expr(&region.first);
        self.expr(&region.last);
        self.option(&region.decoded, |to, one| to.codec(one));
    }

    fn layer(&mut self, layer: &Layer) {
        match &layer.codec {
            Coding::Fixed(one) => {
                self.truth(false);
                self.codec(one);
            }
            // Cases, each of a codec or of none.
            Coding::Switch(choice) => {
                self.truth(true);
                self.expr(&choice.on);
                self.count(&choice.cases);
                for (key, one) in &choice.cases {
                    self.maybe(key);
                    self.option(one, |to, one| to.codec(one));
                }
            }
        }
        match &layer.level {
            Level::Exact(settings) => {
                self.one(0, 3);
                self.count(settings);
                for setting in settings {
                    let which = match setting.knob {
                        Knob::Padding => 0,
                        Knob::LineWidth => 1,
                        Knob::LineEnd => 2,
                        Knob::Upper => 3,
                        Knob::Effort => 4,
                        Knob::Window => 5,
                        Knob::Memory => 6,
                        Knob::Strategy => 7,
                    };
                    self.one(which, 8);
                    self.maybe(&setting.value);
                }
            }
            Level::Tree => self.one(1, 3),
            Level::Frozen => self.one(2, 3),
        }
    }

    fn codec(&mut self, codec: &Codec) {
        // Each is named, so that one more does not compile until it is
        // told.
        let which = match codec {
            Codec::Base64(_) => 0,
            Codec::Hex => 1,
            Codec::Zlib => 2,
            Codec::Gzip => 3,
            Codec::Deflate => 4,
            Codec::Lz4 => 5,
            Codec::Lz4Block => 6,
            Codec::Zstd => 7,
            Codec::Snappy => 8,
            Codec::Json => 9,
            Codec::Yaml => 10,
        };
        self.one(which, 11);
        if let Codec::Base64(alphabet) = codec {
            self.truth(*alphabet == Alphabet::Url);
        }
    }

    fn meaning(&mut self, meaning: &Meaning) {
        let which = match meaning {
            Meaning::Is(_) => 0,
            Meaning::Number { .. } => 1,
            Meaning::Text => 2,
            Meaning::Char => 3,
            Meaning::List => 4,
            Meaning::Map => 5,
        };
        self.one(which, 6);
        match meaning {
            Meaning::Is(constant) => self.constant(constant),
            Meaning::Number { base } => self.whole(u128::from(*base)),
            Meaning::Text | Meaning::Char | Meaning::List | Meaning::Map => {}
        }
    }

    fn constant(&mut self, constant: &Constant) {
        let which = match constant {
            Constant::Null => 0,
            Constant::Bool(_) => 1,
            Constant::Str(_) => 2,
            Constant::Infinite { .. } => 3,
            Constant::NotANumber => 4,
        };
        self.one(which, 5);
        match constant {
            Constant::Bool(truth) | Constant::Infinite { negative: truth } => self.truth(*truth),
            Constant::Str(literal) => self.text(literal),
            Constant::Null | Constant::NotANumber => {}
        }
    }

    fn value_type(&mut self, ty: &ValueType) {
        let which = match ty {
            ValueType::Number(_) => 0,
            ValueType::Bits(_) => 1,
            ValueType::Bool => 2,
            ValueType::Str => 3,
            ValueType::Bytes => 4,
            ValueType::Struct => 5,
            ValueType::Io => 6,
            ValueType::Any => 7,
            ValueType::User(_) => 8,
            ValueType::Array(_) => 9,
        };
        self.one(which, 10);
        match ty {
            ValueType::Number(number) => self.number(number),
            ValueType::Bits(width) => self.whole(u128::from(*width)),
            ValueType::Array(of) => self.value_type(of),
            ValueType::User(path) => self.named_type(&path.join("::")),
            ValueType::Bool
            | ValueType::Str
            | ValueType::Bytes
            | ValueType::Struct
            | ValueType::Io
            | ValueType::Any => {}
        }
    }

    /// A type as an expression writes it: one of those that count, a number
    /// of the language, or its letters, as those of a list of a type, which
    /// is then told too.
    fn named_type(&mut self, written: &str) {
        let find = |name: &str| {
            let path: Vec<String> = name.split("::").map(str::to_string).collect();
            let found = self.tree.find_type(self.ty, &path);
            found.filter(|ty| self.places.contains_key(ty))
        };
        let of = written.trim_end_matches("[]");
        match (Prim::from_name(written), find(written), find(of)) {
            (Some(prim), ..) => {
                self.one(0, 3);
                self.prim(prim);
            }
            (None, Some(ty), _) => {
                self.one(1, 3);
                self.counted(Some(ty), written);
            }
            (None, None, Some(ty)) => {
                self.one(2, 3);
                self.text(&written[of.len()..]);
                self.counted(Some(ty), of);
            }
            (None, None, None) => {
                self.one(2, 3);
                self.text(written);
            }
        }
    }

    fn expr(&mut self, expr: &Expr) {
        let which = match expr {
            Expr::Int(_) => 0,
            Expr::Float(_) => 1,
            Expr::Str(_) => 2,
            Expr::Bool(_) => 3,
            Expr::Name(_) => 4,
            Expr::EnumLit { .. } => 5,
            Expr::Array(_) => 6,
            Expr::Unary(..) => 7,
            Expr::Binary(..) => 8,
            Expr::Ternary(..) => 9,
            Expr::Member(..) => 10,
            Expr::Call(..) => 11,
            Expr::Index(..) => 12,
            Expr::Cast(..) => 13,
            Expr::SizeOf { .. } => 14,
            Expr::Interp(_) => 15,
        };
        self.one(which, 16);
        match expr {
            Expr::Int(number) => self.signed(*number),
            Expr::Float(number) => self.bits(number.to_bits(), 64),
            Expr::Str(literal) => self.text(literal),
            Expr::Bool(truth) => self.truth(*truth),
            Expr::Name(name) => self.name(name),
            Expr::EnumLit { path, label } => self.label(path, label),
            Expr::Array(items) | Expr::Interp(items) => self.count(items),
            Expr::Unary(op, _) => {
                let which = match op {
                    UnOp::Neg => 0,
                    UnOp::BitNot => 1,
                    UnOp::Not => 2,
                };
                self.one(which, 3);
            }
            Expr::Binary(op, ..) => self.one(binary(*op), 18),
            Expr::Ternary(..) | Expr::Index(..) => {}
            Expr::Member(_, name) => self.after_dot(name),
            Expr::Call(_, name, args) => {
                self.after_dot(name);
                self.count(args);
            }
            Expr::Cast(_, ty) => self.named_type(ty),
            Expr::SizeOf { ty, bits } => {
                self.named_type(ty);
                self.truth(*bits);
            }
        }
        let parts = expr.parts();
        parts.into_iter().for_each(|part| self.expr(part));
    }

    /// A name in an expression: one of its type, or one that every type
    /// has.
    fn name(&mut self, name: &str) {
        let own = self.names.get(name).copied();
        let after = names(self.tree.nodes()[self.ty].ty).count();
        let every = OWN_NAMES.iter().position(|one| *one == name);
        match own.or(every.map(|place| after + place)) {
            Some(which) => self.one(which, after + OWN_NAMES.len()),
            None => self.text(name),
        }
        if name == "_root" && !self.rooted {
            self.rooted = true;
            let roots = self.tree.roots();
            let root = roots[self.tree.nodes()[self.ty].file];
            self.truth(root == roots[0]);
            if root != roots[0] {
                self.counted(Some(root), "");
            }
        }
    }

    /// A label of an enum in an expression.
    fn label(&mut self, path: &[String], label: &str) {
        let Some(one) = self.tree.find_enum(self.ty, path) else {
            return self.text(label);
        };
        self.one_enum(one);
        match one.values.iter().position(|(_, name)| name == label) {
            Some(which) => self.one(which, one.values.len()),
            None => self.text(label),
        }
    }
}

/// Which of the operators on two values one is.
fn binary(op: BinOp) -> usize {
    match op {
        BinOp::Add => 0,
        BinOp::Sub => 1,
        BinOp::Mul => 2,
        BinOp::Div => 3,
        BinOp::Rem => 4,
        BinOp::Shl => 5,
        BinOp::Shr => 6,
        BinOp::BitAnd => 7,
        BinOp::BitOr => 8,
        BinOp::BitXor => 9,
        BinOp::Eq => 10,
        BinOp::Ne => 11,
        BinOp::Lt => 12,
        BinOp::Le => 13,
        BinOp::Gt => 14,
        BinOp::Ge => 15,
        BinOp::And => 16,
        BinOp::Or => 17,
    }
}
