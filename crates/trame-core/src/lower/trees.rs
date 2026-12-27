//! What a description says of the tree of a syntax, written with what reads
//! it.
//!
//! ```text
//! seq: [{id: document, size-eos: true, type: document, -layers: [gzip, json]}]
//! types:
//!   document:
//!     instances:
//!       name: {value: '_io["name"].as<str>'}
//!       payload: {io: '_io["payload"]', size-eos: true, type: record, -layers: [base64]}
//! ```
//!
//! A layer that is a syntax ([`Codec::Json`], [`Codec::Yaml`]) is the last
//! of its field: what comes out of the layers before it is a text, and the
//! type of the field speaks of the tree that the text writes. The text is
//! read by the structure that the model holds for the syntax
//! ([`known::json`], [`known::yaml`]), as any structure is: it is added to
//! the library, and the type gets a field that reads it, before anything
//! else. That field has a name that no description can write and is in no
//! data. A type that says nothing of its own, no instance and no parameter,
//! is the tree: the field then reads the structure of the syntax itself, and
//! its data is that of the text read alone.
//!
//! In such a type `_io` is the tree, and this is what may be said of it:
//!
//! - `_io["key"]` is the member of a map, `_io[2]` the element of a list,
//!   and so on from there, to any depth: `_io["a"][0]["b"]`. A key and a
//!   number are any expression of that type, worked out as any other is: a
//!   constant, a field of the file (`_io[_root.name]`), a parameter, another
//!   leaf (`_io[_io["key"].as<str>]`), or what is made of these. Of several
//!   members of one key, it is the first, and nothing leads to the others;
//! - `node.size` is how many members a map has, one for each of its keys, or
//!   elements a list;
//! - `node.has("key")` is whether a map has that key, and `node.has(2)`
//!   whether a list has an element of that number;
//! - `node.as<s8>` is the number that a leaf writes, for any of the
//!   integers and floats of the language without a byte order,
//!   `node.as<str>` its text, what stands for something else undone, and
//!   `node.as<bool>` what a condition is. A whole number is one that is
//!   written as one, `-0` and not `1.0` nor `1e3`, and none is given that the
//!   type does not hold;
//! - an instance reads from a leaf that is a text (`io: node`): bytes, or a
//!   type, in what its own layers make of the text. The leaf is read whole:
//!   no other size than `size-eos` is said, and that one has to be where
//!   there are layers, which cover the bytes that a size gives. A type with
//!   no layer may leave it out. A syntax among the layers makes of the type
//!   one that speaks of the tree written there;
//! - an instance whose type reads no bytes and has no layer is that type
//!   speaking of the node (`io: node`, `type: item`): there `_io` is the
//!   node;
//! - a repeated instance reads each element of a list:
//!   `io: _io["items"][_index]`, `repeat-expr: _io["items"].size`.
//!
//! Each thing that is asked is written as an instance that the run answers
//! ([`nodes`]), which is handed the node of the type and the steps of the
//! path from there; the elements of a list are asked once, and each is then
//! found by its number. As any instance that nothing in a sequence asks
//! for, one that cannot be read is done without, and whoever names it is
//! not there either: a key that the file does not have is not a mismatch
//! until something that must be there needs it. A leaf that is nothing
//! (`null`) has no value either. The added instances have names that no
//! description can write, which say what was asked (` _io["n"] as<s8>`):
//! they are in no data, and are told with what is left out of a file.
//!
//! Refused by name, as nothing says what it would mean or how to read it:
//!
//! - bytes, a string or a number under a syntax, and a type that a value
//!   chooses there;
//! - a layer after a syntax, a syntax among the codecs that a value
//!   chooses, and one on an alternative of a text;
//! - a field of the sequence in a type that speaks of a tree, and an
//!   instance that reads there without saying of which node;
//! - a position or a size in a node, a `process` there, and a repetition
//!   that is not a count of elements;
//! - a step of a path that follows `_index`, a key that `_index` gives
//!   (`_io[names[_index]]`), and a value asked with `_index` or `_`: it is
//!   asked in the type of the element;
//! - where the tree stands or ends (`_io.pos`, `_io.eof`), a node of which
//!   nothing is asked, a method that a node does not have, and a type that
//!   no leaf is asked as;
//! - a type that speaks of a tree and is read where there is none, or in
//!   two ways, and the tree of a structure named from another type,
//!   whatever leads there (`document._io`, `_parent._parent._io`). A
//!   structure that is handed as any is (`struct`) may be one of a tree, and
//!   its stream is refused as that is.

use std::cell::LazyCell;
use std::collections::{BTreeMap, BTreeSet};

use crate::expr::{BinOp, Expr};
use crate::model::tree::Tree;
use crate::model::{
    Attr, Codec, Coding, Extent, Instance, InstanceBody, Layer, Level, Library, Number, Param,
    Process, Repeat, Size, Switch, Text, Type, ValueType, What, known,
};
use crate::plan::nodes;
use crate::prim::Prim;
use crate::typing::{Kind, Scope, Typing};

use super::given::each_of;
use super::simpler::to_copy;
use super::{Rewritten, Source, Unsupported, unsupported};

/// The field of a type that reads the text of its tree.
const TEXT: &str = " text";
/// The node that a type speaks of: an instance where the type reads the
/// text, a parameter where it is handed a node of another.
const AT: &str = " at";
/// The description that holds the types of what a tree answers.
const ANSWERS: &str = " tree";
/// What such a type reads.
const VALUE: &str = "v";
/// How many steps a function is handed after a node, at most: with the
/// node and what is asked there, no more than a function takes
/// ([`MAX_ARGS`](crate::plan::MAX_ARGS)).
const MOST_STEPS: usize = 12;

const _: () = assert!(MOST_STEPS + 2 <= crate::plan::MAX_ARGS);
/// The elements of a list, each as its node.
const ITEMS: &str = "items";

pub(super) const BYTES: &str = "tree/bytes read where a syntax gives a tree";
pub(super) const CHOSEN_TYPE: &str = "tree/type under a syntax that is chosen or given";
pub(super) const LAYER_AFTER: &str = "tree/layer after a syntax";
pub(super) const CHOSEN_SYNTAX: &str = "tree/syntax that a value chooses";
pub(super) const FIELD: &str = "tree/field that reads the bytes of a tree";
pub(super) const READ_THERE: &str = "tree/instance that reads the bytes of a tree";
pub(super) const POSITION: &str = "tree/position in a tree";
pub(super) const SIZE: &str = "tree/size in a tree";
pub(super) const PROCESS: &str = "tree/process on a node";
pub(super) const REPEAT: &str = "tree/repetition that is not a count of elements";
pub(super) const AFTER_ELEMENT: &str = "tree/step after an element of a repetition";
pub(super) const KEY_OF_EACH: &str = "tree/key that differs for each element";
pub(super) const EACH: &str = "tree/value asked for each element";
pub(super) const NOTHING_ASKED: &str = "tree/node that nothing is asked of";
pub(super) const NO_METHOD: &str = "tree/method that a node does not have";
pub(super) const NO_TYPE: &str = "tree/type that no leaf is asked as";
pub(super) const ELSEWHERE: &str = "tree/type of a tree read where there is none";
pub(super) const TWO_WAYS: &str = "tree/type of a tree read in two ways";
pub(super) const FROM_OUTSIDE: &str = "tree/tree named from another type";
pub(super) const IN_TEXT: &str = "tree/syntax on an alternative of a text";
pub(super) const NO_SIZE: &str = "enrich/layer with no size";

/// The syntaxes that a layer may be, each with the structure that reads it.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Syntax {
    Json,
    Yaml,
}

impl Syntax {
    const ALL: [Syntax; 2] = [Syntax::Json, Syntax::Yaml];

    /// The syntax that a codec is: nothing for one of bytes. Every codec is
    /// named here, so that a new one is said to be one or the other.
    fn of(codec: Codec) -> Option<Syntax> {
        match codec {
            Codec::Json => Some(Syntax::Json),
            Codec::Yaml => Some(Syntax::Yaml),
            Codec::Base64(_)
            | Codec::Hex
            | Codec::Zlib
            | Codec::Gzip
            | Codec::Deflate
            | Codec::Lz4
            | Codec::Lz4Block
            | Codec::Zstd
            | Codec::Snappy => None,
        }
    }

    /// The name of its structure in the library that speaks of it.
    fn name(self) -> &'static str {
        match self {
            Syntax::Json => " json",
            Syntax::Yaml => " yaml",
        }
    }

    /// What reads its texts.
    fn structure(self) -> Library {
        match self {
            Syntax::Json => known::json(),
            Syntax::Yaml => known::yaml(),
        }
    }
}

/// How a type speaks of a tree.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Speaks {
    /// It reads the text of this syntax, and speaks of all that it writes.
    Whole(Syntax),
    /// It is handed a node.
    Part,
}

/// Whether what a type reads is the text that a layer says is of a syntax:
/// the type is the structure of that syntax, or speaks of all that the text
/// writes. The library is the one that [`spoken`] gives.
pub(crate) fn is_of_a_text(ty: &Type) -> bool {
    let first = ty.seq.first().and_then(|first| first.id.as_deref());
    first == Some(TEXT) || Syntax::ALL.map(Syntax::name).contains(&ty.id.as_str())
}

/// Whether a field of a plan, by its name there (`type/field`), is one that
/// such a type reads: of the structure of a syntax, or what holds it.
pub(crate) fn is_in_a_text(field: &str) -> bool {
    field.rsplit_once('/').is_some_and(|(of, name)| {
        let root = of.split_once("::").map_or(of, |(root, _)| root);
        name == TEXT || Syntax::ALL.map(Syntax::name).contains(&root)
    })
}

/// Whether a layer is a syntax, or may be one.
fn is_syntax(layer: &Layer) -> bool {
    let mut codecs = layer.codec.codecs();
    codecs.any(|codec| Syntax::of(codec).is_some())
}

/// The syntax that the layers of a field end with, or the construct that
/// they are refused for.
fn syntax_of(attr: &Attr) -> Result<Option<Syntax>, &'static str> {
    let mut last = None;
    for layer in &attr.layers {
        if last.is_some() {
            return Err(LAYER_AFTER);
        }
        match &layer.codec {
            Coding::Fixed(codec) => last = Syntax::of(*codec),
            Coding::Switch(_) if is_syntax(layer) => return Err(CHOSEN_SYNTAX),
            Coding::Switch(_) => {}
        }
    }
    Ok(last)
}

/// The steps of a path from the tree: `_io["a"][0]` is `"a"`, then `0`.
/// Nothing for what is no such path.
fn path(expr: &Expr) -> Option<Vec<&Expr>> {
    let (mut steps, mut at) = (Vec::new(), expr);
    loop {
        match at {
            Expr::Name(name) if name == "_io" => break,
            Expr::Index(base, step) => {
                steps.push(&**step);
                at = base;
            }
            _ => return None,
        }
    }
    steps.reverse();
    Some(steps)
}

/// Whether a field asks for the stream of what it reads: `_._io`.
fn of_the_element(attr: &Attr) -> bool {
    let until = match &attr.repeat {
        Some(Repeat::Until(until)) => Some(until),
        _ => None,
    };
    let valid = attr.valid.as_ref().and_then(|valid| valid.expr.as_ref());
    let mut left: Vec<&Expr> = until.into_iter().chain(valid).collect();
    while let Some(part) = left.pop() {
        let element = |of| matches!(listed(of), Expr::Name(name) if name == "_");
        if matches!(part, Expr::Member(of, name) if name == "_io" && element(of)) {
            return true;
        }
        left.extend(part.parts());
    }
    false
}

/// The list, or whatever else it is, that this is an element of, or this.
fn listed(mut expr: &Expr) -> &Expr {
    while let Expr::Index(of, _) = expr {
        expr = of;
    }
    expr
}

/// Whether an expression names one of these.
fn names(expr: &Expr, any: &[&str]) -> bool {
    let mut left = vec![expr];
    while let Some(part) = left.pop() {
        if matches!(part, Expr::Name(name) if any.contains(&name.as_str())) {
            return true;
        }
        left.extend(part.parts());
    }
    false
}

/// What moves with the elements of a repetition.
const MOVING: [&str; 2] = ["_index", "_"];

/// The fields of a type and what its instances read, each with its name and
/// with the stream that it is read in, when it says one.
fn read(ty: &Type) -> impl Iterator<Item = (String, &Attr, Option<&Expr>)> {
    let seq = ty.seq.iter().enumerate().map(|(place, attr)| {
        let name = attr.id.clone();
        (
            name.unwrap_or_else(|| format!("_unnamed{place}")),
            attr,
            None,
        )
    });
    let placed = ty.instances.iter().filter_map(|one| match &one.body {
        InstanceBody::Read { io, attr, .. } => Some((one.id.clone(), &**attr, io.as_ref())),
        InstanceBody::Value { .. } => None,
    });
    seq.chain(placed)
}

/// Every content that a field may have: each that a value chooses, each that
/// a composite is given, and those of a text, whichever it turns out to be
/// or only looks ahead at.
fn contents(what: &What) -> Vec<&What> {
    let (mut found, mut left) = (Vec::new(), vec![what]);
    while let Some(what) = left.pop() {
        found.push(what);
        match what {
            What::Switch(choice) => left.extend(choice.cases.iter().map(|(_, what)| what)),
            What::Composite { types, .. } => left.extend(types),
            What::Text(Text::Choice(all)) => left.extend(all.iter().map(|one| &one.what)),
            What::Text(Text::Ahead(what) | Text::Not(what)) => left.push(what),
            What::Text(Text::Run { .. })
            | What::User { .. }
            | What::Magic(_)
            | What::Bytes
            | What::Str { .. }
            | What::Number(_)
            | What::Bits { .. }
            | What::TypeParam(_)
            | What::Opaque => {}
        }
    }
    found
}

/// The types that a field names, whichever a value or a text chooses.
fn named_by(what: &What) -> Vec<&[String]> {
    let mut named = Vec::new();
    for what in contents(what) {
        if let What::User { path, .. } = what {
            named.push(&path[..]);
        }
    }
    named
}

/// Whether an alternative of a text has a layer that is a syntax.
fn has_one_inside(what: &What) -> bool {
    let is_one = |one: &Attr| one.layers.iter().any(is_syntax);
    let has = |what: &What| matches!(what, What::Text(Text::Choice(all)) if all.iter().any(is_one));
    contents(what).into_iter().any(has)
}

/// What is known of the types of a library that speak of trees.
struct Spoken<'a> {
    tree: Tree<'a>,
    speaks: Vec<Option<Speaks>>,
    refused: Vec<Unsupported>,
}

impl<'a> Spoken<'a> {
    fn ty(&self, ty: usize) -> &'a Type {
        self.tree.nodes()[ty].ty
    }

    fn at(&self, ty: usize, name: Option<&str>) -> String {
        match name {
            Some(name) => format!("{}/{name}", self.tree.path(ty)),
            None => self.tree.path(ty),
        }
    }

    fn refuse(&mut self, ty: usize, name: Option<&str>, construct: &str) {
        let refused = unsupported(&self.at(ty, name), construct);
        if !self.refused.contains(&refused) {
            self.refused.push(refused);
        }
    }

    /// Whether a type that reads the text of a tree says nothing of its
    /// own: the field that reads it is then the tree.
    fn is_the_tree(&self, ty: usize) -> bool {
        let whole = matches!(self.speaks[ty], Some(Speaks::Whole(_)));
        let ty = self.ty(ty);
        whole && ty.instances.is_empty() && ty.params.is_empty() && ty.seq.is_empty()
    }

    /// Whether what an instance of a type that speaks of a tree reads in a
    /// node is a type speaking of that node: one that reads no bytes, under
    /// no layer.
    fn speaks_of_part(&self, by: usize, attr: &Attr) -> Option<usize> {
        let What::User { path, .. } = &attr.what else {
            return None;
        };
        let to = self.tree.find_type(by, path)?;
        (attr.layers.is_empty() && self.ty(to).seq.is_empty()).then_some(to)
    }

    fn says(&mut self, by: (usize, Option<&str>), to: usize, speaks: Speaks) -> bool {
        match self.speaks[to] {
            None => {
                self.speaks[to] = Some(speaks);
                true
            }
            Some(known) if known == speaks => false,
            Some(_) => {
                self.refuse(by.0, by.1, TWO_WAYS);
                false
            }
        }
    }

    /// Finds the types that speak of trees, and refuses what cannot be
    /// read of the fields that have a syntax.
    fn find(&mut self) {
        let count = self.tree.nodes().len();
        for by in 0..count {
            for (name, attr, _) in read(self.ty(by)) {
                let name = Some(name.as_str());
                if has_one_inside(&attr.what) {
                    self.refuse(by, name, IN_TEXT);
                }
                let syntax = match syntax_of(attr) {
                    Ok(Some(syntax)) => syntax,
                    Ok(None) => continue,
                    Err(construct) => {
                        self.refuse(by, name, construct);
                        continue;
                    }
                };
                if attr.extent.is_none() {
                    self.refuse(by, name, NO_SIZE);
                }
                match &attr.what {
                    What::User { path, .. } => {
                        if let Some(to) = self.tree.find_type(by, path) {
                            self.says((by, name), to, Speaks::Whole(syntax));
                        }
                    }
                    What::Switch(_) | What::Composite { .. } | What::TypeParam(_) => {
                        self.refuse(by, name, CHOSEN_TYPE);
                    }
                    _ => self.refuse(by, name, BYTES),
                }
            }
        }
        // A type that is handed a node hands nodes in its turn.
        let mut left: Vec<usize> = (0..count).filter(|ty| self.speaks[*ty].is_some()).collect();
        while let Some(by) = left.pop() {
            for (name, attr, io) in read(self.ty(by)) {
                let of_a_node = io.is_some_and(|io| path(io).is_some());
                let to = self.speaks_of_part(by, attr).filter(|_| of_a_node);
                if let Some(to) = to
                    && self.says((by, Some(&name)), to, Speaks::Part)
                {
                    left.push(to);
                }
            }
        }
    }

    /// Refuses the types that speak of trees and are read where there is
    /// none, and those that read the bytes of their tree.
    fn check(&mut self) {
        // A file is no tree until a layer says of which syntax.
        if self.speaks.first().is_some_and(Option::is_some) {
            self.refuse(0, None, ELSEWHERE);
        }
        for by in 0..self.tree.nodes().len() {
            let ty = self.ty(by);
            for (name, attr, io) in read(ty) {
                let whole = syntax_of(attr).ok().flatten();
                let of_a_node =
                    self.speaks[by].is_some() && io.is_some_and(|io| path(io).is_some());
                let part = self.speaks_of_part(by, attr).filter(|_| of_a_node);
                let direct = match &attr.what {
                    What::User { path, .. } => self.tree.find_type(by, path),
                    _ => None,
                };
                for named in named_by(&attr.what) {
                    let Some(to) = self.tree.find_type(by, named) else {
                        continue;
                    };
                    // One that is read in two ways is refused for that.
                    let fine = match self.speaks[to] {
                        None => true,
                        Some(_) => direct == Some(to) && (whole.is_some() || part == Some(to)),
                    };
                    if !fine {
                        self.refuse(by, Some(&name), ELSEWHERE);
                    }
                }
            }
            if self.speaks[by].is_none() || self.is_the_tree(by) {
                continue;
            }
            for (name, _, _) in read(ty).take(ty.seq.len()) {
                self.refuse(by, Some(&name), FIELD);
            }
            for one in &ty.instances {
                if let InstanceBody::Read { io: None, .. } = &one.body {
                    self.refuse(by, Some(&one.id), READ_THERE);
                }
            }
        }
    }

    /// Refuses the tree of a structure that is named from another type:
    /// only the type that speaks of a tree knows what it holds. `structure`
    /// is the type of the structure that an expression of a type gives, where
    /// it is known. Where it is not, one that may speak of a tree is taken for
    /// one that does: its stream is that of the text, and what is asked of it
    /// would be answered of that.
    fn check_outside(
        &mut self,
        exprs: &[(usize, Vec<&Expr>)],
        structure: impl Fn(usize, &Expr) -> Option<usize>,
    ) {
        // The names of what types read, and of those that are structures
        // speaking of trees, whichever type has them.
        let (mut fields, mut members) = (BTreeSet::new(), BTreeSet::new());
        // The types that are read by one that speaks of a tree, and those that
        // ask that of an element which does.
        let count = self.speaks.len();
        let (mut read_by_one, mut asks_one) = (vec![false; count], Vec::new());
        for by in 0..self.tree.nodes().len() {
            for (name, attr, _) in read(self.ty(by)) {
                for named in named_by(&attr.what) {
                    let Some(to) = self.tree.find_type(by, named) else {
                        continue;
                    };
                    if self.speaks[to].is_some() {
                        members.insert(name.clone());
                        if of_the_element(attr) {
                            asks_one.push(by);
                        }
                    }
                    read_by_one[to] |= self.speaks[by].is_some();
                }
                fields.insert(name);
            }
        }
        for by in asks_one {
            self.refuse(by, None, FROM_OUTSIDE);
        }
        for (by, exprs) in exprs {
            let mut left: Vec<&Expr> = exprs.clone();
            while let Some(part) = left.pop() {
                left.extend(part.parts());
                let Expr::Member(of, name) = part else {
                    continue;
                };
                if name != "_io" {
                    continue;
                }
                let speaks = match (structure(*by, of), listed(of)) {
                    (Some(to), _) => self.speaks.get(to).is_some_and(Option::is_some),
                    // What a field reads was looked at with the field.
                    (None, Expr::Name(name)) if name == "_" => false,
                    (None, Expr::Name(name)) if name == "_parent" => read_by_one[*by],
                    // By its name, whichever type has it.
                    (None, Expr::Name(name) | Expr::Member(_, name)) if fields.contains(name) => {
                        members.contains(name)
                    }
                    // One that is handed as any structure is, or that nothing
                    // says.
                    (None, _) => true,
                };
                if speaks {
                    self.refuse(*by, None, FROM_OUTSIDE);
                }
            }
        }
    }
}

/// What writes the instances of one type that speaks of a tree.
struct Writer {
    /// The node that the type speaks of, as a number.
    own: Expr,
    /// The instances that are added, and the name of each by what it asks.
    added: Vec<Instance>,
    known: BTreeMap<String, String>,
    /// The types of [`ANSWERS`] that are read.
    answers: BTreeSet<&'static str>,
    refused: BTreeSet<&'static str>,
}

/// A field of which nothing is said but what it holds.
fn plain(what: What) -> Attr {
    Attr::new(what)
}

/// As many bytes as that, and all of them.
fn sized(size: Size) -> Option<Extent> {
    Some(Extent::Sized {
        size,
        terminator: None,
        pad_right: None,
    })
}

fn name(name: &str) -> Expr {
    Expr::Name(name.into())
}

fn member(of: Expr, name: &str) -> Expr {
    Expr::Member(Box::new(of), name.into())
}

/// The type of [`ANSWERS`] of this name.
fn answer(holds: &str) -> What {
    What::User {
        path: vec![ANSWERS.into(), format!(" {holds}")],
        args: Vec::new(),
    }
}

impl Writer {
    /// The value of an instance that the run answers: this function,
    /// handed these, read as the type of [`ANSWERS`] of this name. It is
    /// added once for all that ask the same, and named by what the
    /// description `said` there.
    fn asked(&mut self, said: &str, function: &str, args: Vec<Expr>, holds: &'static str) -> Expr {
        let handed: Vec<String> = args.iter().map(Expr::to_string).collect();
        let key = format!("{function}({})", handed.join(", "));
        let id = match self.known.get(&key) {
            Some(id) => id.clone(),
            None => {
                // A name that no description can write, and that is not
                // taken for one of those that the lowering adds elsewhere:
                // those are made of names and dots, or have `is` in them.
                let mut id = format!(" {}", said.replace('.', " "));
                // Two may share a space, as in `is is`.
                while id.contains(" is ") {
                    id = id.replace(" is ", " is_ ");
                }
                while self.added.iter().any(|one| one.id == id) {
                    id.push('\'');
                }
                self.read(&id, function, args, holds);
                self.known.insert(key, id.clone());
                id
            }
        };
        member(name(&id), VALUE)
    }

    /// Adds the instance of this name.
    fn read(&mut self, id: &str, function: &str, args: Vec<Expr>, holds: &'static str) {
        self.answers.insert(holds);
        let attr = Attr {
            extent: sized(Size::Bytes(Expr::Int(0))),
            process: Some(Process::Custom {
                name: function.into(),
                args,
            }),
            ..plain(answer(holds))
        };
        self.added.push(Instance {
            id: id.into(),
            body: InstanceBody::Read {
                pos: Some(Expr::Int(0)),
                io: None,
                attr: Box::new(attr),
            },
        });
    }

    /// What a function is handed for the node that these steps lead to from
    /// that of the type, a node and the steps from there, and that node as
    /// the description writes it. A function is handed so many things and
    /// no more: of more steps, the first are read apart, as a node.
    fn led_to(&mut self, steps: &[&Expr]) -> (Vec<Expr>, String) {
        let (mut args, mut said) = (vec![self.own.clone()], String::from("_io"));
        for step in steps {
            if args.len() > MOST_STEPS {
                args = vec![self.asked(&said, nodes::NODE, args, "s8")];
            }
            said = format!("{said}[{step}]");
            let mut step = (*step).clone();
            self.write(&mut step);
            args.push(step);
        }
        (args, said)
    }

    /// The node that these steps lead to from that of the type, as a
    /// number.
    fn node(&mut self, steps: &[&Expr]) -> (Expr, String) {
        let (mut args, said) = self.led_to(steps);
        let node = match args.len() {
            1 => args.remove(0),
            _ => self.asked(&said, nodes::NODE, args, "s8"),
        };
        (node, said)
    }

    /// Writes what an expression asks of the tree as the instances that
    /// answer it.
    fn write(&mut self, expr: &mut Expr) {
        let steps = |of: &Expr| path(of).map(|steps| steps.into_iter().cloned().collect());
        let (of, asked): (Vec<Expr>, _) = match &*expr {
            Expr::Member(of, name) => match (steps(of), name.as_str()) {
                (Some(of), "size") => (of, (nodes::COUNT.to_string(), None, "s8")),
                (Some(_), "pos" | "eof") => return self.refuse(POSITION),
                (Some(_), _) => return self.refuse(NO_METHOD),
                (None, _) => return self.write_parts(expr),
            },
            Expr::Cast(of, ty) => {
                let known = nodes::TYPES.iter().find(|(known, _)| *known == ty.as_str());
                match (steps(of), known) {
                    (Some(of), Some((known, _))) => {
                        (of, (format!("{}{known}", nodes::AS), None, *known))
                    }
                    (Some(_), None) => return self.refuse(NO_TYPE),
                    (None, _) => return self.write_parts(expr),
                }
            }
            Expr::Call(of, name, args) => match (steps(of), name.as_str(), &args[..]) {
                (Some(of), "has", [by]) => (of, (nodes::HAS.to_string(), Some(by.clone()), "bool")),
                (Some(_), ..) => return self.refuse(NO_METHOD),
                (None, ..) => return self.write_parts(expr),
            },
            _ if path(expr).is_some() => return self.refuse(NOTHING_ASKED),
            _ => return self.write_parts(expr),
        };
        let (function, by, holds) = asked;
        let moves = |one: &Expr| names(one, &MOVING);
        if of.iter().chain(&by).any(moves) {
            return self.refuse(EACH);
        }
        let said = expr.to_string();
        let of: Vec<&Expr> = of.iter().collect();
        let mut args = self.led_to(&of).0;
        if let Some(mut by) = by {
            self.write(&mut by);
            args.push(by);
        }
        let value = self.asked(&said, &function, args, holds);
        *expr = match holds {
            // A condition is read as a number.
            "bool" => Expr::Binary(BinOp::Ne, Box::new(value), Box::new(Expr::Int(0))),
            _ => value,
        };
    }

    fn write_parts(&mut self, expr: &mut Expr) {
        for part in expr.parts_mut() {
            self.write(part);
        }
    }

    fn refuse(&mut self, construct: &'static str) {
        self.refused.insert(construct);
    }

    /// Writes an instance that reads in a node: the text of a leaf, decoded
    /// as the function that gives it says, or a type that is handed the
    /// node. `part` says which.
    fn read_in(&mut self, body: &mut InstanceBody, part: bool) {
        let InstanceBody::Read { pos, io, attr } = body else {
            return;
        };
        let Some(steps) = io.as_ref().and_then(path) else {
            return;
        };
        let steps: Vec<Expr> = steps.into_iter().cloned().collect();
        let moves = |one: &Expr| names(one, &MOVING);
        let (last, before) = match steps.split_last() {
            Some((last, before)) if moves(last) => (Some(last), before),
            _ => (None, &steps[..]),
        };
        match (&attr.repeat, last) {
            _ if before.iter().any(moves) => self.refuse(AFTER_ELEMENT),
            (None, None) | (Some(Repeat::Times(_)), Some(_)) => {}
            _ => self.refuse(REPEAT),
        }
        if pos.is_some() {
            self.refuse(POSITION);
        }
        let all = sized(Size::ToEnd);
        if attr.extent.is_some() && attr.extent != all {
            self.refuse(SIZE);
        }
        if attr.process.is_some() || attr.joined.is_some() {
            self.refuse(PROCESS);
        }
        let before: Vec<&Expr> = before.iter().collect();
        // The node as a number, or what leads to it.
        let (node, led) = match last {
            // The nodes of the elements are read once, and each is found
            // there by its number.
            Some(last) => {
                let mut last = last.clone();
                self.write(&mut last);
                let (args, said) = self.led_to(&before);
                let said = format!("{said} elements");
                let items = self.asked(&said, nodes::ITEMS, args, ITEMS);
                let node = Expr::Index(Box::new(items), Box::new(last));
                (Some(node.clone()), vec![node])
            }
            None if part => (Some(self.node(&before).0), Vec::new()),
            None => (None, self.led_to(&before).0),
        };
        (*pos, *io) = (Some(Expr::Int(0)), None);
        match (&mut attr.what, node) {
            (What::User { args, .. }, Some(node)) if part => {
                args.push(node);
                attr.extent = None;
            }
            _ => {
                attr.extent = sized(Size::Bytes(Expr::Int(0)));
                attr.process = Some(Process::Custom {
                    name: nodes::TEXT.into(),
                    args: led,
                });
                // What is read there that is neither bytes nor a type, a
                // string or a number, is read in what comes out of layers:
                // of one that changes nothing, when it has none.
                let as_it_is = matches!(attr.what, What::Bytes | What::User { .. });
                if attr.layers.is_empty() && !as_it_is {
                    let none = Switch {
                        on: Expr::Int(0),
                        cases: vec![(Some(Expr::Int(0)), None)],
                    };
                    attr.layers
                        .push(Layer::new(Coding::Switch(none), Level::Frozen));
                }
            }
        }
    }
}

/// The type of [`ANSWERS`] of this name: what is answered is read as it.
fn answers(holds: &str) -> Type {
    let number = |name: &str| {
        let prim = Prim::from_name(name).expect("a primitive of the table");
        What::Number(Number::Exact(prim))
    };
    let what = match holds {
        "str" => What::Str {
            encoding: Some("UTF-8".into()),
            zero_ended: false,
        },
        "bool" | "s1" | "u1" => number(if holds == "s1" { "s1" } else { "u1" }),
        ITEMS => number("s8le"),
        _ => number(&format!("{holds}le")),
    };
    let value = Attr {
        id: Some(VALUE.into()),
        extent: (holds == "str").then(|| sized(Size::ToEnd)).flatten(),
        repeat: (holds == ITEMS).then_some(Repeat::ToEnd),
        ..plain(what)
    };
    Type {
        id: format!(" {holds}"),
        seq: vec![value],
        ..Type::default()
    }
}

/// The library as it is read where it speaks of the trees of syntaxes:
/// what [`spoken_in`] gives of it alone. Nothing when it speaks of none, or
/// says something that is refused.
pub(crate) fn spoken(library: &Library) -> Option<Library> {
    let again = None;
    let spoken = spoken_in(Source { library, again }).ok().flatten();
    spoken.map(|spoken| spoken.library)
}

/// What is lowered, with what it says of the trees of syntaxes written as
/// what reads them. Nothing when it speaks of none, and what is refused
/// when something is.
pub(super) fn spoken_in(source: Source) -> Result<Option<Rewritten>, Vec<Unsupported>> {
    let has_syntax = |ty: &Type| {
        let has = |attr: &Attr| attr.layers.iter().any(is_syntax) || has_one_inside(&attr.what);
        read(ty).any(|(_, attr, _)| has(attr))
    };
    let roots = source.library.roots.iter();
    if !roots.flat_map(Type::all).any(has_syntax) {
        return Ok(None);
    }
    // What nests too deep to be copied is refused by name where it is
    // lowered.
    let Some(copied) = to_copy(source) else {
        return Ok(None);
    };
    drop(copied);
    let tree = Tree::new(source.library);
    let count = tree.nodes().len();
    let mut spoken = Spoken {
        tree,
        speaks: vec![None; count],
        refused: Vec::new(),
    };
    spoken.find();
    spoken.check();
    let exprs = |ty: usize| {
        let exprs = crate::model::check::expressions(spoken.ty(ty));
        (ty, exprs.unwrap_or_default())
    };
    let exprs: Vec<(usize, Vec<&Expr>)> = (0..count).map(exprs).collect();
    let typing = LazyCell::new(|| Typing::of(source.library));
    spoken.check_outside(&exprs, |by, of| match typing.kind(&Scope::of(by), of) {
        Ok(Kind::Struct(to)) => Some(to),
        _ => None,
    });
    drop(exprs);

    let mut written = Rewritten::of(source);
    let mut syntaxes = BTreeSet::new();
    let mut answered = BTreeSet::new();
    let mut refused = Vec::new();
    written.each_type(&mut |place, ty| {
        // The first type as it reads itself again is the first.
        let by = place.unwrap_or(0);
        let at = |name: Option<&str>| spoken.at(by, name);
        // The fields that have a syntax read the structure of it, through
        // the type that speaks of its tree.
        let whats = {
            let seq = ty.seq.iter_mut();
            let placed = ty
                .instances
                .iter_mut()
                .filter_map(|one| match &mut one.body {
                    InstanceBody::Read { attr, .. } => Some(&mut **attr),
                    InstanceBody::Value { .. } => None,
                });
            seq.chain(placed)
        };
        for attr in whats {
            let Ok(Some(syntax)) = syntax_of(attr) else {
                continue;
            };
            attr.layers.pop();
            syntaxes.insert(syntax);
            let What::User { path, args } = &mut attr.what else {
                continue;
            };
            let to = spoken.tree.find_type(by, path);
            if to.is_some_and(|to| spoken.is_the_tree(to)) {
                (*path, *args) = (vec![syntax.name().into()], Vec::new());
            }
        }
        let Some(speaks) = spoken.speaks[by].filter(|_| !spoken.is_the_tree(by)) else {
            return;
        };
        let own = match speaks {
            Speaks::Whole(_) => member(name(AT), VALUE),
            Speaks::Part => name(AT),
        };
        let mut writer = Writer {
            own,
            added: Vec::new(),
            known: BTreeMap::new(),
            answers: BTreeSet::new(),
            refused: BTreeSet::new(),
        };
        match speaks {
            Speaks::Whole(syntax) => {
                let text = What::User {
                    path: vec![syntax.name().into()],
                    args: Vec::new(),
                };
                ty.seq = vec![Attr {
                    id: Some(TEXT.into()),
                    ..plain(text)
                }];
                writer.read(AT, nodes::ROOT, vec![name(TEXT)], "s8");
            }
            Speaks::Part => ty.params.push(Param {
                id: AT.into(),
                ty: Some(ValueType::Number(Number::Exact(
                    Prim::from_name("s8le").expect("a primitive of the table"),
                ))),
                enum_name: None,
            }),
        }
        let before = refused.len();
        for index in 0..ty.instances.len() {
            let one = &ty.instances[index];
            let id = one.id.clone();
            // The elements of a list are found by their numbers.
            let by_a_text = |last: &Expr| {
                let kind = typing.kind(&Scope::of(by), last);
                names(last, &MOVING) && matches!(kind, Ok(Kind::Str))
            };
            if let InstanceBody::Read { io: Some(io), .. } = &one.body
                && path(io).is_some_and(|steps| steps.last().is_some_and(|last| by_a_text(last)))
            {
                refused.push(unsupported(&at(Some(&id)), KEY_OF_EACH));
            }
            let part = match &one.body {
                InstanceBody::Read {
                    io: Some(io), attr, ..
                } if path(io).is_some() => {
                    let to = spoken.speaks_of_part(by, attr);
                    Some(to.is_some_and(|to| spoken.speaks[to] == Some(Speaks::Part)))
                }
                _ => None,
            };
            let one = &mut ty.instances[index];
            if let Some(part) = part {
                writer.read_in(&mut one.body, part);
            }
            match &mut one.body {
                InstanceBody::Value { value, cond, .. } => {
                    writer.write(value);
                    cond.iter_mut().for_each(|cond| writer.write(cond));
                }
                InstanceBody::Read { pos, io, attr } => {
                    pos.iter_mut().chain(io).for_each(|one| writer.write(one));
                    each_of(attr, &mut |one| writer.write(one));
                }
            }
            for construct in std::mem::take(&mut writer.refused) {
                refused.push(unsupported(&at(Some(&id)), construct));
            }
        }
        answered.extend(writer.answers.iter().copied());
        ty.instances.append(&mut writer.added);
        // Whatever else the type writes is not looked at: it may not name
        // the tree.
        let left = crate::model::check::expressions(ty).unwrap_or_default();
        let names_it = left.into_iter().any(|one| names(one, &["_io"]));
        if names_it && refused.len() == before {
            refused.push(unsupported(&at(None), NOTHING_ASKED));
        }
    });
    refused.append(&mut spoken.refused);
    if !refused.is_empty() {
        refused.sort_by(|a, b| (&a.at, &a.construct).cmp(&(&b.at, &b.construct)));
        refused.dedup();
        return Err(refused);
    }
    // The structures of the syntaxes, and what is answered, are read with
    // the first description.
    let library = &mut written.library;
    library.imports.resize(library.roots.len(), Vec::new());
    let mut add = |root: Type| {
        library.imports[0].push(library.roots.len());
        library.roots.push(root);
        library.imports.push(Vec::new());
    };
    for syntax in syntaxes {
        let mut root = syntax.structure().roots.swap_remove(0);
        root.id = syntax.name().into();
        add(root);
    }
    if !answered.is_empty() {
        add(Type {
            id: ANSWERS.into(),
            types: answered.into_iter().map(answers).collect(),
            ..Type::default()
        });
    }
    Ok(Some(written))
}
