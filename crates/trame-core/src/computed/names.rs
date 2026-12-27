//! What names mean where an expression stands, and what is known of a
//! library before any file is read.

use std::borrow::Cow;
use std::cell::OnceCell;
use std::collections::{BTreeSet, HashMap, HashSet};
use std::sync::{Arc, OnceLock};

use super::about::{About, MayAsk, Works};
use super::quick::Numbers;
use super::{Evaluated, Handle, NONE, NOTHING, Place, Source, Values, When, invalid, unsupported};
use crate::expr::{self, Env, EvalError, Expr, Value};
use crate::lower::{Lowered, Reading, asked_anew, bytes_for, kept_so_far, names_one, trees};
use crate::model::tree::Tree;
use crate::model::{
    Attr, Enum, Extent, Instance, InstanceBody, Library, Number, Process, Repeat, Size, Switch,
    Type, What,
};
use crate::prim::{Kind, Prim, bits_named};
use crate::typing::{self, Typing};

/// What is known of the computed instances of a library before any file is
/// read.
#[derive(Clone, Debug, Default)]
pub struct Known {
    /// The library as its fields are read from it, where that is not the one
    /// that was given: all that is known here is of this one
    /// ([`Known::library`]).
    read: Option<Arc<Library>>,
    /// Those of each type, as [`Tree`] lists the types: by their places among
    /// the instances that it has.
    computed: Vec<Box<[usize]>>,
    /// The names that expressions name. The value of an instance that has
    /// another name is asked for once, and not kept.
    named: HashSet<String>,
    /// Those that reading a sequence may ask for: what its fields name, and
    /// what the instances of those names do. Whether one is ever that of a
    /// member of something else.
    asked: HashMap<String, bool>,
    /// The instances that are read and may be nothing when the sequence
    /// asks for them, and something later.
    later: HashSet<String>,
    /// The computed instances of each type that keep what an array was when
    /// one of its keys first asked for them, by their places there.
    so_far: Vec<BTreeSet<usize>>,
    /// Those that reading an instance at a position may ask for once its
    /// stream has moved there, in the same way.
    moved: HashMap<String, bool>,
    /// The same for an instance that is read in another stream than that of
    /// the first structure, and for what the structures read there ask for.
    moved_apart: HashMap<String, bool>,
    /// The type that holds each field of the plan, when it is one type.
    holders: Vec<Option<usize>>,
    /// What the parameters of the first structure are given.
    given: Vec<Value>,
    /// The sides of a `?:` that are floats where the other is an integer,
    /// each with the type that writes it.
    floats: HashSet<(usize, String)>,
    /// How the instances of each type that are numbers are worked out, once
    /// a structure of it was met.
    numbers: Vec<OnceLock<Arc<Numbers>>>,
    by_name: bool,
    /// What follows from the library, once something asks for it: the same
    /// for all that are made of this one.
    about: Arc<About>,
}

/// What the lowering wrote of a library before it was read, when it did.
fn as_read(library: &Library) -> Option<Arc<Library>> {
    trees::spoken(library).map(Arc::new)
}

impl Known {
    /// What is known of a library, `lowered` being what reads its files.
    /// Nothing when none of its types has a computed instance.
    pub fn of(library: &Library, lowered: &Lowered) -> Option<Known> {
        let read = as_read(library);
        let library = read.as_deref().unwrap_or(library);
        let tree = Tree::new(library);
        let known = Known::named_in(library, &tree, &lowered.unread);
        let computes = known.computed.iter().any(|computed| !computed.is_empty());
        let known = computes.then(|| known.held(&tree, lowered))?;
        Some(Known { read, ..known })
    }

    /// The same, whatever its types compute.
    pub fn whole(library: &Library, lowered: &Lowered) -> Known {
        let read = as_read(library);
        let library = read.as_deref().unwrap_or(library);
        let tree = Tree::new(library);
        let known = Known::named_in(library, &tree, &lowered.unread).held(&tree, lowered);
        Known { read, ..known }
    }

    /// The library that all of this is of, and that every value is worked out
    /// with ([`Values::new`]): the one that it was made for, `given` here, or
    /// what the lowering wrote of it where it speaks of the trees of syntaxes
    /// ([`trees::spoken`]). The fields of the plan are of that one, and so are
    /// the numbers of the types and the places of the instances: nothing goes
    /// from them to the types of another.
    pub fn library<'k>(&'k self, given: &'k Library) -> &'k Library {
        self.read.as_deref().unwrap_or(given)
    }

    fn held(self, tree: &Tree<'_>, lowered: &Lowered) -> Known {
        let holders = Known::holders(tree, lowered);
        Known { holders, ..self }
    }

    /// What was worked out so far of the library alone: for the tests of that
    /// work.
    pub fn works(&self) -> Works {
        self.about.works()
    }

    pub(super) fn about(&self) -> &About {
        &self.about
    }

    /// The type that holds each field of a plan. The plan names each field by
    /// the path of its type: two descriptions of one name leave it unsaid.
    pub(crate) fn holders(tree: &Tree<'_>, lowered: &Lowered) -> Vec<Option<usize>> {
        let mut types: HashMap<String, Option<usize>> = HashMap::new();
        for ty in 0..tree.nodes().len() {
            let one = types.entry(tree.path(ty));
            one.and_modify(|one| *one = None).or_insert(Some(ty));
        }
        let holder = |name: &String| *types.get(name.rsplit_once('/')?.0)?;
        lowered.plan.fields.iter().map(holder).collect()
    }

    /// The same, over data that no plan is known to have read.
    pub fn alone(library: &Library) -> Known {
        Known::named_in(library, &Tree::new(library), &[])
    }

    /// The same, for files whose first type is given these values for its
    /// parameters, in the order they are declared
    /// ([`Given::values`](crate::lower::Given::values)). The library stays
    /// the one that declares them: another structure of the first type has
    /// what the field that reads it gives.
    pub fn given(self, values: Vec<Value>) -> Known {
        Known {
            given: values,
            ..self
        }
    }

    /// The same, with every value worked out by the evaluator, as those that
    /// are not numbers are, and not taken from the plan that recorded it: the
    /// values are the same, and take longer.
    pub fn by_name_only(self) -> Known {
        Known {
            by_name: true,
            ..self
        }
    }

    pub(super) fn by_name(&self) -> bool {
        self.by_name
    }

    /// What is given for the parameter of the first structure at this place.
    pub(super) fn given_for(&self, index: usize) -> Option<&Value> {
        self.given.get(index)
    }

    fn named_in(library: &Library, tree: &Tree, unread: &[String]) -> Known {
        let mut known = Known {
            floats: float_sides(library, tree),
            numbers: vec![OnceLock::new(); tree.nodes().len()],
            about: Arc::new(About::new(tree, unread)),
            ..Known::default()
        };
        let mut instances: HashMap<&str, Vec<&Instance>> = HashMap::new();
        let (mut asked, mut moved) = (Vec::new(), Vec::new());
        let (mut moved_apart, apart) = (Vec::new(), read_apart(tree));
        for (ty, node) in tree.nodes().iter().enumerate() {
            let computed = |one: &Instance| matches!(one.body, InstanceBody::Value { .. });
            let all = node.ty.instances.iter().enumerate();
            let computed = all.filter(|(_, one)| computed(one));
            known
                .computed
                .push(computed.map(|(index, _)| index).collect());
            let types = |what: &What| match what {
                What::User { path, .. } => {
                    let found = tree.find_type(ty, path)?;
                    Some(tree.nodes()[found].ty)
                }
                _ => None,
            };
            let first = node.parent.is_none();
            known.so_far.push(kept_so_far(node.ty, first, &types));
            asked.extend(node.ty.seq.iter().flat_map(|attr| asked_by(attr).all()));
            for one in &node.ty.instances {
                instances.entry(&one.id).or_default().push(one);
                if let InstanceBody::Read { io, attr, .. } = &one.body {
                    moved.extend(asked_by(attr).once_there());
                    if apart.contains(&ty) || io.is_some() {
                        moved_apart.extend(asked_by(attr).once_there());
                        let below = below(tree, read_by(tree, ty, attr)).into_iter();
                        let fields = below.flat_map(|ty| &tree.nodes()[ty].ty.seq);
                        moved_apart.extend(fields.flat_map(|attr| asked_by(attr).all()));
                    }
                }
            }
        }
        let read = |id: &String| {
            let mut all = instances[id.as_str()].iter();
            all.any(|one| matches!(one.body, InstanceBody::Read { .. }))
        };
        let anew = asked_anew(tree.nodes().iter().map(|node| node.ty));
        known.later = anew.into_iter().filter(read).collect();
        known.asked = reached(asked, &instances);
        known.moved = reached(moved, &instances);
        known.moved_apart = reached(moved_apart, &instances);
        known.named = known.asked.keys().cloned().collect();
        for one in instances.values().flatten() {
            for expr in asked_by_instance(one) {
                each_name(expr, &mut |name, _| {
                    if !known.named.contains(name) {
                        known.named.insert(name.to_string());
                    }
                });
            }
        }
        known
    }

    /// Whether an expression of a type is the side of a `?:` that is a
    /// float where the other is an integer.
    pub(super) fn is_float_side(&self, ty: usize, expr: &Expr) -> bool {
        !self.floats.is_empty() && self.floats.contains(&(ty, expr.to_string()))
    }

    /// How the instances of a type that are numbers are worked out.
    pub(super) fn numbers(&self, ty: usize, of: impl FnOnce() -> Numbers) -> &Numbers {
        self.numbers[ty].get_or_init(|| Arc::new(of()))
    }

    /// The computed instances of a type, by their places among those that it
    /// has.
    pub(crate) fn computed(&self, ty: usize) -> &[usize] {
        self.computed.get(ty).map_or(&[], |computed| computed)
    }

    pub(super) fn computes(&self, ty: usize) -> bool {
        !self.computed(ty).is_empty()
    }

    /// Whether the plan has a field for each value that is computed by a type
    /// of which it has another, and what it records is taken from it.
    pub(crate) fn records_all(&self, lowered: &Lowered) -> bool {
        let fields = || lowered.fields.iter().zip(&self.holders);
        let recorded = fields().filter(|(field, _)| matches!(field.reading, Reading::Worth(_)));
        let recorded: HashSet<_> = recorded.map(|(field, ty)| (*ty, field.instance)).collect();
        let is_there = |ty: &usize| {
            let mut computed = self.computed(*ty).iter();
            computed.all(|index| recorded.contains(&(Some(*ty), Some(*index))))
        };
        !self.by_name && self.holders.iter().flatten().all(is_there)
    }

    /// Whether the type that has this field of the plan may have some.
    pub(crate) fn may_compute(&self, field: usize) -> bool {
        self.holder(field).is_none_or(|ty| self.computes(ty))
    }

    /// Whether an expression names this.
    pub(crate) fn names(&self, name: &str) -> bool {
        self.named.contains(name)
    }

    /// Whether reading a sequence may ask for this: `None` when it does
    /// not, and else whether it may as for a member of something.
    pub(super) fn asked(&self, name: &str) -> Option<bool> {
        self.asked.get(name).copied()
    }

    /// Whether this names an instance that is read, and that may be there
    /// later than it was asked for.
    pub(super) fn comes_later(&self, name: &str) -> bool {
        self.later.contains(name)
    }

    /// Whether a computed instance of a type is what an array was when one
    /// of its keys first asked for it.
    pub(super) fn is_so_far(&self, ty: usize, index: usize) -> bool {
        self.so_far.get(ty).is_some_and(|all| all.contains(&index))
    }

    /// Whether an expression names an instance that is there by the end,
    /// and may not have been when the sequence asked for this instance, or
    /// for what a field of it hands.
    pub(super) fn is_later(&self, id: Option<&str>, expr: &Expr) -> bool {
        !self.later.is_empty()
            && id.is_none_or(|id| self.asked(id).is_some())
            && names_one(expr, &self.later)
    }

    /// Whether something may ask for this while a stream is not at rest,
    /// other than a field of the same structure.
    pub(super) fn asked_midway(&self, name: &str) -> bool {
        self.asked(name) == Some(true) || self.moved.contains_key(name)
    }

    /// Whether an instance may ask for this from a place that it went to in
    /// another stream than that of the first structure.
    pub(super) fn asked_apart(&self, name: &str) -> bool {
        self.moved_apart.contains_key(name)
    }

    /// The type that holds a field of the plan.
    pub(crate) fn holder(&self, field: usize) -> Option<usize> {
        self.holders.get(field).copied().flatten()
    }
}

/// The types that a field reads.
fn read_by(tree: &Tree, ty: usize, attr: &Attr) -> Vec<usize> {
    let find = |what: &What| match what {
        What::User { path, .. } => tree.find_type(ty, path),
        _ => None,
    };
    match &attr.what {
        What::Switch(choice) => {
            let cases = choice.cases.iter();
            cases.filter_map(|(_, what)| find(what)).collect()
        }
        what => find(what).into_iter().collect(),
    }
}

/// These types, and all that reading one of them may read.
fn below(tree: &Tree, mut left: Vec<usize>) -> HashSet<usize> {
    let mut found = HashSet::new();
    while let Some(ty) = left.pop() {
        if found.insert(ty) {
            let (seq, instances) = (&tree.nodes()[ty].ty.seq, &tree.nodes()[ty].ty.instances);
            let placed = instances.iter().filter_map(|one| match &one.body {
                InstanceBody::Read { attr, .. } => Some(&**attr),
                InstanceBody::Value { .. } => None,
            });
            left.extend(
                seq.iter()
                    .chain(placed)
                    .flat_map(|attr| read_by(tree, ty, attr)),
            );
        }
    }
    found
}

/// The types that may be read in another stream than that of the first
/// structure.
fn read_apart(tree: &Tree) -> HashSet<usize> {
    let mut apart = Vec::new();
    for (ty, node) in tree.nodes().iter().enumerate() {
        let fields = node.ty.seq.iter().map(|attr| (attr, false));
        let placed = node.ty.instances.iter().filter_map(|one| match &one.body {
            InstanceBody::Read { io, attr, .. } => Some((&**attr, io.is_some())),
            InstanceBody::Value { .. } => None,
        });
        for (attr, elsewhere) in fields.chain(placed) {
            if elsewhere || attr.extent.is_some() || attr.is_decoded() {
                apart.extend(read_by(tree, ty, attr));
            }
        }
    }
    below(tree, apart)
}

/// The sides of the conditionals of a library, and the lists among lists,
/// that hold floats where another holds integers: whichever is taken, it is
/// then a float.
fn float_sides(library: &Library, tree: &Tree) -> HashSet<(usize, String)> {
    let typing = OnceCell::new();
    let is_float = |ty: usize, side: &Expr| {
        expr::writes_float(side).unwrap_or_else(|| {
            let typing = typing.get_or_init(|| Typing::of(library));
            let mut kind = typing.kind(&typing::Scope::of(ty), side);
            while let Ok(typing::Kind::List(of)) = kind {
                kind = Ok(*of);
            }
            matches!(kind, Ok(typing::Kind::Float))
        })
    };
    let mut found = HashSet::new();
    for (ty, node) in tree.nodes().iter().enumerate() {
        let fields = node.ty.seq.iter().flat_map(|attr| asked_by(attr).all());
        let mut left: Vec<&Expr> = fields.collect();
        left.extend(node.ty.instances.iter().flat_map(asked_by_instance));
        while let Some(part) = left.pop() {
            let sides: Vec<&Expr> = match part {
                Expr::Ternary(_, one, other) => vec![one, other],
                Expr::Array(items) => items.iter().collect(),
                _ => Vec::new(),
            };
            let (floats, others): (Vec<_>, Vec<_>) =
                sides.into_iter().partition(|side| is_float(ty, side));
            if !others.is_empty() {
                found.extend(floats.iter().map(|side| (ty, side.to_string())));
            }
            left.extend(part.parts());
        }
    }
    found
}

/// Whether a number is a float.
pub(super) fn is_float(number: Number) -> bool {
    let kind = match number {
        Number::Exact(prim) => prim.kind(),
        Number::Default { kind, .. } => kind,
    };
    kind == Kind::Float
}

/// The names that some expressions may ask for, through instances or not, and
/// whether each is ever that of a member of something else.
fn reached<'a>(
    mut left: Vec<&'a Expr>,
    instances: &HashMap<&str, Vec<&'a Instance>>,
) -> HashMap<String, bool> {
    let mut found: HashMap<String, bool> = HashMap::new();
    while let Some(expr) = left.pop() {
        each_name(expr, &mut |name, member| match found.get_mut(name) {
            Some(reached) => *reached |= member,
            None => {
                found.insert(name.to_string(), member);
                let same = instances.get(name).into_iter().flatten();
                left.extend(same.flat_map(|one| asked_by_instance(one)));
            }
        });
    }
    found
}

/// What an instance names, in any of its keys.
pub(super) fn asked_by_instance(one: &Instance) -> Vec<&Expr> {
    match &one.body {
        InstanceBody::Value { value, cond, .. } => [value].into_iter().chain(cond).collect(),
        InstanceBody::Read { pos, io, attr } => {
            let mut all = asked_by(attr).all();
            all.extend(pos.iter().chain(io));
            all
        }
    }
}

/// The expressions of a field, by when they are worked out.
#[derive(Default)]
pub(super) struct Asked<'e> {
    /// Where the field starts, first: its `if`.
    pub cond: Option<&'e Expr>,
    /// Where the field starts, once, when its `if` holds: its count.
    pub count: Option<&'e Expr>,
    /// Where each element starts, for one that takes the bytes of its field:
    /// its size.
    pub size: Option<&'e Expr>,
    /// Where each element starts.
    pub each: Vec<&'e Expr>,
    /// Once the bytes of each element are read, for one that is read in what
    /// they decode to: what they are decoded with.
    pub keys: Vec<&'e Expr>,
    /// Once the bytes of each element are read, before what is read in
    /// them.
    pub passed: Vec<&'e Expr>,
    /// Once each element is read.
    pub read: Vec<&'e Expr>,
    /// When it is not known when, or whether.
    pub after: Vec<&'e Expr>,
}

impl<'e> Asked<'e> {
    pub(super) fn all(self) -> Vec<&'e Expr> {
        self.cond.into_iter().chain(self.once_there()).collect()
    }

    /// Those of an instance that are worked out once its stream has moved to
    /// its position: all but the condition, which comes first.
    fn once_there(self) -> Vec<&'e Expr> {
        let rest = [self.each, self.keys, self.passed, self.read, self.after];
        let first = self.count.into_iter().chain(self.size);
        first.chain(rest.into_iter().flatten()).collect()
    }
}

pub(super) fn asked_by(attr: &Attr) -> Asked<'_> {
    let mut asked = Asked {
        cond: attr.cond.as_ref(),
        ..Asked::default()
    };
    match &attr.repeat {
        Some(Repeat::Times(count)) => asked.count = Some(count),
        Some(Repeat::Until(ended)) => asked.read.push(ended),
        Some(Repeat::ToEnd | Repeat::Many { .. }) | None => {}
    }
    if let Some(Extent::Sized {
        size: Size::Bytes(size),
        ..
    }) = &attr.extent
    {
        asked.size = Some(size);
    }
    // A type that is given bytes is handed its arguments once they are
    // read.
    let args = match attr.extent {
        Some(_) => &mut asked.passed,
        None => &mut asked.each,
    };
    match &attr.what {
        What::User { args: given, .. } | What::Composite { args: given, .. } => args.extend(given),
        What::Switch(choice) => {
            asked.each.push(&choice.on);
            for (key, what) in &choice.cases {
                asked.after.extend(key);
                if let What::User { args, .. } = what {
                    asked.after.extend(args);
                }
            }
        }
        _ => {}
    }
    match &attr.process {
        Some(Process::Xor(key) | Process::Rol(key) | Process::Ror(key)) => asked.keys.push(key),
        Some(Process::Custom { args, .. }) => asked.keys.extend(args),
        Some(Process::Zlib) | None => {}
    }
    asked
        .keys
        .extend(attr.codec_choices().flat_map(Switch::exprs));
    if let Some(valid) = &attr.valid {
        let one = [&valid.eq, &valid.min, &valid.max, &valid.expr];
        asked.read.extend(one.into_iter().flatten());
        // None is looked at past the one that it is.
        asked.after.extend(&valid.any_of);
    }
    asked.after.extend(&attr.parent);
    asked
}

/// The names of the instances of a library that name each name, and whether
/// each is one that is read.
pub(super) type Naming = HashMap<String, Vec<(String, bool)>>;

pub(super) fn naming(tree: &Tree<'_>) -> Naming {
    let mut naming: Naming = HashMap::new();
    for one in tree.nodes().iter().flat_map(|node| &node.ty.instances) {
        let is_read = matches!(one.body, InstanceBody::Read { .. });
        for expr in asked_by_instance(one) {
            each_name(expr, &mut |name, _| {
                let all = naming.entry(name.to_string()).or_default();
                all.push((one.id.clone(), is_read));
            });
        }
    }
    naming
}

/// The names of the instances that may ask for one of this name, itself
/// included, through others or not, and whether each is one that is read or
/// may ask through one that is.
pub(super) fn may_ask(naming: &Naming, name: &str) -> MayAsk {
    let mut found = HashMap::from([(name.to_string(), false)]);
    let mut left = vec![name];
    while let Some(name) = left.pop() {
        let through = found[name];
        for (id, is_read) in naming.get(name).into_iter().flatten() {
            let read = through || *is_read;
            // Each is gone through once more at most: when it is known to
            // be through one that is read.
            if found.get(id).is_none_or(|known| read && !known) {
                found.insert(id.clone(), read);
                left.push(id);
            }
        }
    }
    found
}

/// Calls `on` with each name in an expression, and whether it is that of a
/// member of something else. What a stream is asked for (`_io.size`) is the
/// name of nothing that a description says.
pub(super) fn each_name<'e>(expr: &'e Expr, on: &mut impl FnMut(&'e str, bool)) {
    let mut left = vec![expr];
    while let Some(expr) = left.pop() {
        match expr {
            Expr::Name(name) => on(name, false),
            Expr::Member(base, _) if of_stream(base) => {}
            Expr::Member(_, name) | Expr::Call(_, name, _) => on(name, true),
            _ => {}
        }
        left.extend(expr.parts());
    }
}

fn of_stream(expr: &Expr) -> bool {
    matches!(expr, Expr::Name(name) | Expr::Member(_, name) if name == "_io")
}

/// What a name is in a structure.
#[derive(Clone, Copy, Debug)]
pub(crate) enum Member {
    Param(usize),
    /// A field, or an instance that is read, by its place.
    Field(usize),
    Value(usize),
    /// An instance that the parser reads in no file.
    Unread,
}

/// The members of a type by their names.
#[derive(Debug)]
pub(crate) struct Table(HashMap<String, Member, foldhash::fast::RandomState>);

impl Table {
    pub(crate) fn new(ty: &Type, path: &str, unread: &[String]) -> Table {
        let mut names = HashMap::default();
        // Of two of one name, the first is named.
        let mut add = |name: &String, member| _ = names.entry(name.clone()).or_insert(member);
        for (index, param) in ty.params.iter().enumerate() {
            add(&param.id, Member::Param(index));
        }
        for (place, attr) in ty.seq.iter().enumerate() {
            if let Some(id) = &attr.id {
                add(id, Member::Field(place));
            }
        }
        for (index, one) in ty.instances.iter().enumerate() {
            let left = || {
                let is = |name: &String| name.rsplit_once('/') == Some((path, &one.id));
                unread.iter().any(is)
            };
            let member = match &one.body {
                InstanceBody::Value { .. } => Member::Value(index),
                InstanceBody::Read { .. } if left() => Member::Unread,
                InstanceBody::Read { .. } => Member::Field(ty.seq.len() + index),
            };
            add(&one.id, member);
        }
        Table(names)
    }

    pub(crate) fn get(&self, name: &str) -> Option<Member> {
        self.0.get(name).copied()
    }
}

/// The name of the field at a place of a type, as the data has it.
pub(crate) fn name_of(ty: &Type, place: usize) -> Cow<'_, str> {
    match ty.seq.get(place) {
        Some(attr) => match &attr.id {
            Some(id) => Cow::Borrowed(id),
            None => Cow::Owned(format!("_unnamed{place}")),
        },
        None => {
            let one = ty.instances.get(place - ty.seq.len());
            Cow::Borrowed(one.map_or("", |one| &one.id))
        }
    }
}

/// The enums of a library, each by its name from its root.
#[derive(Default)]
pub(super) struct Enums<'a> {
    named: HashMap<String, &'a Enum>,
    /// The name of each, by its address.
    names: HashMap<usize, String>,
}

impl<'a> Enums<'a> {
    fn fill(&mut self, tree: &Tree<'a>) {
        if !self.names.is_empty() {
            return;
        }
        for (ty, node) in tree.nodes().iter().enumerate() {
            for one in &node.ty.enums {
                let name = format!("{}::{}", tree.path(ty), one.id);
                self.named.entry(name.clone()).or_insert(one);
                self.names.insert(std::ptr::from_ref(one) as usize, name);
            }
        }
    }

    pub(super) fn name(&mut self, tree: &Tree<'a>, found: &'a Enum) -> String {
        self.fill(tree);
        let address = std::ptr::from_ref(found) as usize;
        self.names.get(&address).cloned().unwrap_or_default()
    }

    pub(super) fn named(&mut self, tree: &Tree<'a>, name: &str) -> Option<&'a Enum> {
        self.fill(tree);
        self.named.get(name).copied()
    }
}

/// What a name means at a place.
pub(super) struct Scope<'v, 'a, S> {
    values: &'v Values<'a, S>,
    at: Place,
    /// Whether the expression is one of somebody who looks at the data, not
    /// of the description: it says `null`, and names any description by
    /// its name.
    said: bool,
    /// What `_[i]` is, in an expression of a relation: that is worked out
    /// once the file is read, whichever field it is on.
    measured: Option<&'v dyn Fn(i128) -> Evaluated>,
}

/// The handle of `_` in the value of a relation: what is measured.
const MEASURED: u64 = 6 << 32;

impl<'v, 'a, S: Source> Scope<'v, 'a, S> {
    pub(super) fn new(values: &'v Values<'a, S>, at: Place) -> Self {
        Scope {
            values,
            at,
            said: false,
            measured: None,
        }
    }

    pub(super) fn said(values: &'v Values<'a, S>, at: Place) -> Self {
        Scope {
            said: true,
            ..Scope::new(values, at)
        }
    }

    pub(super) fn of_relation(
        values: &'v Values<'a, S>,
        at: Place,
        measured: &'v dyn Fn(i128) -> Evaluated,
    ) -> Self {
        Scope {
            measured: Some(measured),
            ..Scope::new(values, at)
        }
    }

    /// The type an expression stands in.
    fn from(&self) -> usize {
        self.values.structure(self.at.within).ty
    }

    /// What a name is found to be from the type an expression stands in, or
    /// from any description for whoever looks at the data.
    fn found<T>(&self, find: impl Fn(&Tree<'a>, usize) -> Option<T>) -> Option<T> {
        let tree = &self.values.tree;
        let anywhere = || tree.roots().iter().find_map(|&root| find(tree, root));
        find(tree, self.from()).or_else(|| self.said.then(anywhere).flatten())
    }

    /// A value, as a message names it.
    fn show(&self, value: &Value) -> String {
        self.values.show(value)
    }

    /// A number seen as another keeps its value, as in the lowering: one
    /// that the type cannot hold is an error. Eight bytes are what a plan
    /// keeps of any number, its 64 low bits, read with a sign or without:
    /// -1 as `u8` is `2^64 - 1`. A float is cut toward zero, and is an error
    /// where eight bytes do not hold what is left.
    fn cast_number(&self, value: Value, ty: &str, prim: Prim) -> Evaluated {
        let wrong = |value: &Value| invalid(format!("{} as {ty}", self.show(value)));
        let number = match &value {
            Value::Int(number) => *number,
            Value::Float(float) => match prim.kind() {
                Kind::Float if prim.size() == 4 => {
                    return Ok(Value::Float(f64::from(*float as f32)));
                }
                Kind::Float => return Ok(value),
                kind => {
                    let most = match (kind, prim.size()) {
                        (Kind::Unsigned, 8) => 2.0 * HALF,
                        _ => HALF,
                    };
                    match (-HALF..most).contains(float) {
                        true => *float as i128,
                        false => return wrong(&value),
                    }
                }
            },
            Value::Enum { value, .. } => *value,
            Value::Bool(bit) => i128::from(*bit),
            _ => return wrong(&value),
        };
        let bits = 8 * prim.size() as u32;
        let held = match prim.kind() {
            Kind::Float if bits == 32 => return Ok(Value::Float(f64::from(number as f32))),
            Kind::Float => return Ok(Value::Float(number as f64)),
            Kind::Unsigned if bits == 64 => return Ok(Value::Int(i128::from(number as u64))),
            Kind::Signed if bits == 64 => return Ok(Value::Int(i128::from(number as i64))),
            Kind::Unsigned => (0..1 << bits).contains(&number),
            Kind::Signed => (-1 << (bits - 1)..1 << (bits - 1)).contains(&number),
        };
        match held {
            true => Ok(Value::Int(number)),
            false => invalid(format!("{number} as {ty}")),
        }
    }

    /// The items of a list that is written out, each seen as `ty`: a whole
    /// number stays the one it is where the type is one of whole numbers, and
    /// what is no number stays what it is.
    fn cast_items(&self, mut items: Vec<Value>, ty: &str) -> Evaluated {
        let whole = match number(ty) {
            Some(prim) => prim.kind() != Kind::Float,
            None if is_condition(ty) => false,
            None if bits_named(ty).is_some() => true,
            None => return Ok(Value::Array(items)),
        };
        for item in &mut items {
            let value = self
                .values
                .given(std::mem::replace(item, Value::Obj(NOTHING)))?;
            *item = match &value {
                Value::Float(_) => self.cast(value, ty)?,
                Value::Int(_) | Value::Bool(_) | Value::Enum { .. } if !whole => {
                    self.cast(value, ty)?
                }
                _ => value,
            };
        }
        Ok(Value::Array(items))
    }

    /// A number seen as a condition: any but zero is true.
    fn cast_condition(&self, value: Value, ty: &str) -> Evaluated {
        Ok(Value::Bool(match value {
            Value::Bool(bit) => bit,
            Value::Int(value) | Value::Enum { value, .. } => value != 0,
            Value::Float(value) => value != 0.0,
            value => return invalid(format!("{} as {ty}", self.show(&value))),
        }))
    }
}

/// What a number with a sign holds in eight bytes: from less than this to
/// one below it.
const HALF: f64 = 9_223_372_036_854_775_808.0;

const STREAM_OF: &str = "stream (`_io`)";
const SIZE_OF: &str = "size of a type";

impl<S: Source> Env for Scope<'_, '_, S> {
    fn is_float(&self, expr: &Expr) -> bool {
        let known = &self.values.known;
        expr::writes_float(expr).unwrap_or_else(|| known.is_float_side(self.from(), expr))
    }

    fn name(&self, name: &str) -> Evaluated {
        match (name, self.at.index) {
            ("null", _) if self.said => Ok(Value::Obj(NOTHING)),
            ("_", _) if self.measured.is_some() => Ok(Value::Obj(MEASURED)),
            ("_index", Some(index)) => Ok(Value::Int(index as i128)),
            ("_", Some(_)) if matches!(self.at.when, When::Ended(_)) => {
                self.values.just_read(self.at)
            }
            ("_io", _) => self.values.stream(self.at.within),
            ("_sizeof", _) => match self.said {
                true => unsupported(SIZE_OF),
                false => self.size(self.values.size_of_type(self.from())),
            },
            _ => self.values.member_of(self.at.within, name),
        }
    }

    fn member(&self, obj: u64, name: &str) -> Evaluated {
        let values = self.values;
        match Handle::of(obj) {
            Handle::Nothing if matches!(name, "_io" | "_sizeof") => self.no_value(name),
            Handle::Nothing => invalid(format!("`{name}` of what was not read")),
            Handle::Structure(at) => match name {
                "_io" => values.stream(at),
                "_sizeof" => unsupported(SIZE_OF),
                _ => values.member_of(at, name),
            },
            Handle::Stream(at) => values.of_stream(at, name, self.at),
            Handle::Array(at) => {
                let count = match self.measured {
                    Some(_) => values.source.count(at),
                    None => values.count_for(at, self.at)?,
                };
                match name {
                    "size" | "length" => Ok(Value::Int(count as i128)),
                    "first" | "last" if count > 0 => {
                        let place = if name == "first" { 0 } else { count - 1 };
                        values.element_of(at, place)
                    }
                    _ => expr::method(values.given(Value::Obj(obj))?, name, &[]),
                }
            }
            Handle::Kept(at) => match (name, &*values.kept(at)) {
                ("size" | "length", Value::Array(items)) => Ok(Value::Int(items.len() as i128)),
                ("first", Value::Array(items)) if !items.is_empty() => values.copy(&items[0]),
                ("last", Value::Array(items)) if !items.is_empty() => {
                    values.copy(&items[items.len() - 1])
                }
                _ => expr::method(values.given(Value::Obj(obj))?, name, &[]),
            },
            Handle::Loose(at) => values.loose_member(at, name),
            Handle::Leaf(at) => match (name, values.source.bytes(at)) {
                ("size" | "length", Some(bytes)) => Ok(Value::Int(bytes.len() as i128)),
                _ => expr::method(values.whole(Value::Obj(obj))?, name, &[]),
            },
        }
    }

    fn enum_value(&self, path: &[String], label: &str) -> Evaluated {
        let Some(found) = self.found(|tree, from| tree.find_enum(from, path)) else {
            return unsupported(format!("enum that is not found: {}", path.join("::")));
        };
        match found.values.iter().find(|(_, name)| name == label) {
            Some((value, _)) => Ok(Value::Enum {
                ty: self.values.enum_name(found),
                value: *value,
            }),
            None => unsupported(format!("name that no enum gives: {label}")),
        }
    }

    fn cast(&self, value: Value, ty: &str) -> Evaluated {
        let values = self.values;
        if let Some(prim) = number(ty) {
            return self.cast_number(values.given(value)?, ty, prim);
        }
        if is_condition(ty) {
            return self.cast_condition(values.given(value)?, ty);
        }
        // Bits are held in eight bytes, however many they are.
        if bits_named(ty).is_some() {
            return self.cast_number(values.given(value)?, ty, Prim::U64Le);
        }
        if let "struct" | "io" | "any" = ty {
            return Ok(value);
        }
        if ty == "bytes" {
            return match value {
                Value::Obj(obj) => match Handle::of(obj) {
                    // They stay where they are.
                    Handle::Leaf(at) if values.source.bytes(at).is_some() => Ok(value),
                    _ => bytes(values.given(value)?),
                },
                value => bytes(value),
            };
        }
        if let Some(one) = ty.strip_suffix("[]") {
            return match value {
                Value::Array(items) => self.cast_items(items, one),
                Value::Bytes(bytes) => match numbers(&bytes) {
                    Value::Array(items) => self.cast_items(items, one),
                    value => Ok(value),
                },
                Value::Obj(obj) => match Handle::of(obj) {
                    Handle::Array(_) | Handle::Kept(_) => Ok(value),
                    Handle::Loose(at) if values.loose_count(at).is_some() => Ok(value),
                    _ => invalid(format!("{} as {ty}", self.show(&value))),
                },
                _ => invalid(format!("{} as {ty}", self.show(&value))),
            };
        }
        match (ty, values.given(value)?) {
            ("str", value @ Value::Str(_)) => Ok(value),
            (_, value) => {
                let path: Vec<String> = ty.split("::").map(str::to_string).collect();
                let Some(found) = self.found(|tree, from| tree.find_type(from, &path)) else {
                    return unsupported(format!("cast to {ty}"));
                };
                let seen = match value {
                    Value::Obj(obj) => match Handle::of(obj) {
                        Handle::Structure(at) => values.structure(at).ty == found,
                        Handle::Loose(at) => values.loose_is(at, found)?,
                        _ => false,
                    },
                    _ => false,
                };
                match seen {
                    true => Ok(value),
                    false => invalid(format!("{} as {ty}", self.show(&value))),
                }
            }
        }
    }

    fn size_of(&self, ty: &str, bits: bool) -> Result<i128, EvalError> {
        let size = match self.said {
            true => None,
            false => self.values.size_of_name(self.from(), ty),
        };
        match size {
            Some(size) if bits => Ok(i128::from(size)),
            Some(size) => Ok(i128::from(bytes_for(size))),
            None => unsupported(format!("size of `{ty}`")),
        }
    }

    fn size_of_named(&self, named: &Expr) -> Option<Evaluated> {
        // Whoever looks at the data asks the size of what was read.
        let size = || self.size(self.values.size_named(self.from(), named));
        (!self.said).then(size)
    }

    fn whole(&self, value: Value) -> Evaluated {
        self.values.whole(value)
    }

    fn is_none(&self, value: &Value) -> bool {
        *value == Value::Obj(NONE)
    }

    /// What was not read may stand in a list, which has it as nothing.
    fn item(&self, value: Value) -> Evaluated {
        self.values.given(value)
    }

    fn element(&self, obj: u64, index: i128) -> Option<Evaluated> {
        let values = self.values;
        if let (MEASURED, Some(measured)) = (obj, self.measured) {
            return Some(measured(index));
        }
        let out_of = |len| Err(EvalError::IndexOutOfRange { index, len });
        let at = usize::try_from(index);
        match Handle::of(obj) {
            Handle::Array(array) => {
                let len = values.source.count(array);
                let within = at.ok().filter(|&at| at < len);
                Some(match within {
                    Some(at) => values.element_of(array, at),
                    None => values.past_those(array, index),
                })
            }
            Handle::Leaf(leaf) => {
                let bytes = values.source.bytes(leaf)?;
                let byte = at.ok().and_then(|at| bytes.get(at));
                let number = |byte: &u8| Ok(Value::Int(i128::from(*byte)));
                Some(byte.map_or_else(|| out_of(bytes.len()), number))
            }
            Handle::Kept(kept) => match &*values.kept(kept) {
                Value::Array(items) => {
                    let item = at.ok().and_then(|at| items.get(at));
                    Some(item.map_or_else(|| out_of(items.len()), |item| values.copy(item)))
                }
                _ => None,
            },
            Handle::Loose(loose) => {
                let len = values.loose_count(loose)?;
                let within = at.ok().filter(|&at| at < len);
                Some(within.map_or_else(|| out_of(len), |at| values.loose_element(loose, at)))
            }
            Handle::Nothing | Handle::Structure(_) | Handle::Stream(_) => None,
        }
    }

    fn lists_are_bytes(&self) -> bool {
        !self.said
    }
}

impl<S: Source> Scope<'_, '_, S> {
    /// What `_io` and `_sizeof` are of what was not read.
    fn no_value(&self, name: &str) -> Evaluated {
        match (name, self.values.source.spans()) {
            ("_io", None) => unsupported(STREAM_OF),
            ("_sizeof", _) => unsupported(SIZE_OF),
            _ => invalid(format!("`{name}` of what was not read")),
        }
    }

    /// A size in bytes, which only what has a whole number of them has.
    fn size(&self, bits: Option<u64>) -> Evaluated {
        self.values.computed.set(true);
        match bits {
            Some(bits) => Ok(Value::Int(i128::from(bytes_for(bits)))),
            None => unsupported(SIZE_OF),
        }
    }
}

/// The type of numbers of this name, whatever its order.
pub(super) fn number(name: &str) -> Option<Prim> {
    Prim::from_name(name).or_else(|| Prim::from_name(&format!("{name}le")))
}

/// Whether a type of the language is that of a condition.
fn is_condition(name: &str) -> bool {
    name == "bool" || bits_named(name) == Some(1)
}

/// Bytes, from bytes or from a list of numbers that bytes hold.
pub(super) fn bytes(value: Value) -> Evaluated {
    let items = match value {
        Value::Bytes(_) => return Ok(value),
        Value::Array(items) => items,
        other => return invalid(format!("{} as bytes", other.kind())),
    };
    let byte = |item| match item {
        Value::Int(number) => u8::try_from(number).ok(),
        _ => None,
    };
    match items.into_iter().map(byte).collect() {
        Some(bytes) => Ok(Value::Bytes(bytes)),
        None => invalid("list as bytes"),
    }
}

/// The list of the numbers that bytes are.
pub(super) fn numbers(bytes: &[u8]) -> Value {
    let number = |byte: &u8| Value::Int(i128::from(*byte));
    Value::Array(bytes.iter().map(number).collect())
}
