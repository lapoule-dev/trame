//! What each type of a library depends on: every type and enum it names,
//! resolved, the names that name nothing, what it takes from the types
//! around it, and the components that types referring to each other form.
//!
//! Names resolve as they do for the content hash ([`super::hash`]). What is
//! listed for a type is what its own text says: the references made by the
//! types nested in it are theirs, and those of a byte order chosen by value
//! are those of the type that declares the choice.
//!
//! What a use of a composite gives for its type parameters is something the
//! type that writes the use depends on.
//!
//! Nothing recurses over the graph of the types, over their nesting, over
//! text held in text or over types given to composites. An expression is recursed over as deep as it nests,
//! which the parser of [`crate::expr`] bounds by [`crate::expr::MAX_DEPTH`].

use std::cell::OnceCell;
use std::collections::HashMap;

use super::hash::{Hashes, cast_target, components, of_the_language, sizeof_target};
use super::tree::Tree;
use super::{
    Attr, Endian, Enum, Extent, InstanceBody, Level, Number, Path, Process, Quantity, Relation,
    Repeat, Size, Switch, Text, Type, ValueType, What,
};
use crate::expr::Expr;

/// Where in a type something is written: the choice of its byte order, or
/// the parameter, field of the sequence or instance at an index.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Place {
    Endian,
    Param(usize),
    Seq(usize),
    Instance(usize),
}

/// What makes a reference.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Via {
    /// The type of a field of the sequence.
    Field,
    /// The type of an instance.
    Instance,
    /// A case of a switch, in a field or in an instance.
    Case,
    /// The type of a parameter.
    Param,
    /// `.as<...>` in an expression.
    Cast,
    /// `sizeof<...>` or `bitsizeof<...>` in an expression.
    SizeOf,
    /// The enum of a field, of an instance or of a parameter.
    EnumOf,
    /// `enum::label` in an expression.
    Label,
    /// A composite, by the hash of its description, wherever it is used or
    /// given.
    Composite,
    /// The type given for a type parameter of a composite.
    TypeArg,
    /// A type parameter, which a field uses by its name. It is no type
    /// until the composite is used, so this only comes with [`Missing`].
    TypeParam,
}

impl Via {
    /// Whether what is named is an enum, not a type.
    pub fn names_enum(self) -> bool {
        matches!(self, Via::EnumOf | Via::Label)
    }
}

/// What a reference is to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Target<'a> {
    /// A type, by its index in the tree.
    Type(usize),
    /// An enum, by the type that declares it and its name.
    Enum { declared_in: usize, name: &'a str },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Ref<'a> {
    pub place: Place,
    pub via: Via,
    pub target: Target<'a>,
}

/// A name of a type, of a type parameter or of an enum that names nothing,
/// or the hash of a composite that the library does not hold.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Missing {
    /// The type that writes it.
    pub ty: usize,
    pub place: Place,
    pub via: Via,
    /// The name as it is written; for a composite, its hash in hexadecimal.
    pub name: Path,
}

/// What the text of a type takes from outside the type. What the types it
/// refers to take is said of them.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct Outside {
    /// An expression uses `_parent`.
    pub parent: bool,
    /// An expression uses `_root`, and the type is not the root of its
    /// description, which is its own.
    pub root: bool,
    /// The type has parameters.
    pub params: bool,
    /// The type has type parameters, or a field of it holds one that the
    /// first type of its description has.
    pub type_params: bool,
    /// The type around that gives the byte order of a number read here.
    pub endian: Option<usize>,
    /// The type around that gives the bit order of bits read here.
    pub bit_order: Option<usize>,
    /// The type around that gives the encoding of a string read here.
    pub encoding: Option<usize>,
}

impl Outside {
    /// Whether nothing is taken: the type can then be read alone.
    pub fn nothing(&self) -> bool {
        *self == Outside::default()
    }
}

/// What the types of a [`Tree`] depend on, at the same indices.
#[derive(Clone, Debug)]
pub struct Deps<'a> {
    refs: Vec<Vec<Ref<'a>>>,
    missing: Vec<Missing>,
    outside: Vec<Outside>,
    components: Vec<Vec<usize>>,
    component: Vec<usize>,
}

impl<'a> Deps<'a> {
    pub fn of(tree: &Tree<'a>) -> Deps<'a> {
        // The type that declares each enum, by its address in the library.
        let mut declared = HashMap::new();
        for (ty, node) in tree.nodes().iter().enumerate() {
            for one in &node.ty.enums {
                declared.insert(std::ptr::from_ref(one), ty);
            }
        }
        let (mut refs, mut missing, mut outside) = (Vec::new(), Vec::new(), Vec::new());
        // Worked out when the first composite is met.
        let hashes = OnceCell::new();
        for ty in 0..tree.nodes().len() {
            let mut reader = Reader {
                tree,
                ty,
                declared: &declared,
                hashes: &hashes,
                place: Place::Endian,
                refs: Vec::new(),
                missing: &mut missing,
                outside: Outside::default(),
            };
            reader.ty();
            refs.push(reader.refs);
            outside.push(reader.outside);
        }
        let edges: Vec<Vec<usize>> = refs
            .iter()
            .map(|refs| refs.iter().filter_map(type_of).collect())
            .collect();
        let mut components = components(&edges);
        let mut component = vec![0; edges.len()];
        for (id, members) in components.iter_mut().enumerate() {
            members.sort_unstable();
            for &member in members.iter() {
                component[member] = id;
            }
        }
        Deps {
            refs,
            missing,
            outside,
            components,
            component,
        }
    }

    /// Every reference a type makes, in the order of the model: the choice
    /// of the byte order, the parameters, the sequence, the instances.
    pub fn refs(&self, ty: usize) -> &[Ref<'a>] {
        &self.refs[ty]
    }

    /// The names that name nothing, type by type.
    pub fn missing(&self) -> &[Missing] {
        &self.missing
    }

    pub fn outside(&self, ty: usize) -> Outside {
        self.outside[ty]
    }

    /// The types that refer to each other in cycles, together, and every
    /// other type on its own: each component after all those it refers to.
    pub fn components(&self) -> &[Vec<usize>] {
        &self.components
    }

    /// The index in [`Deps::components`] of the component of a type.
    pub fn component(&self, ty: usize) -> usize {
        self.component[ty]
    }

    /// All the types a type depends on, directly or not, by index. The type
    /// itself is among them only when it is in a cycle.
    pub fn reachable(&self, ty: usize) -> Vec<usize> {
        let mut seen = vec![false; self.refs.len()];
        let mut todo = vec![ty];
        while let Some(at) = todo.pop() {
            for target in self.refs[at].iter().filter_map(type_of) {
                if !seen[target] {
                    seen[target] = true;
                    todo.push(target);
                }
            }
        }
        (0..seen.len()).filter(|&ty| seen[ty]).collect()
    }
}

fn type_of(reference: &Ref) -> Option<usize> {
    match reference.target {
        Target::Type(ty) => Some(ty),
        Target::Enum { .. } => None,
    }
}

fn split(name: &str) -> Path {
    name.split("::").map(str::to_string).collect()
}

/// What is left to read of a field.
enum Left<'w> {
    /// What a field, a case or a text holds, or what a composite is given,
    /// and what makes it a reference when it is a type.
    What(&'w What, Via),
    /// The key of a case.
    Key(&'w Option<Expr>),
    /// What a field says beside what it holds.
    Around(&'w Attr),
}

/// Reads one type.
struct Reader<'r, 'a> {
    tree: &'r Tree<'a>,
    ty: usize,
    declared: &'r HashMap<*const Enum, usize>,
    /// The hash of each type, for the composites, which are used by it.
    hashes: &'r OnceCell<Hashes>,
    place: Place,
    refs: Vec<Ref<'a>>,
    missing: &'r mut Vec<Missing>,
    outside: Outside,
}

impl<'a> Reader<'_, 'a> {
    fn ty(&mut self) {
        let ty = self.tree.nodes()[self.ty].ty;
        if let Some(Endian::Switch(Switch { on, cases })) = &ty.endian {
            self.expr(on);
            for (key, _) in cases {
                self.option(key);
            }
        }
        self.outside.params = !ty.params.is_empty();
        self.outside.type_params = !ty.type_params.is_empty();
        for (index, param) in ty.params.iter().enumerate() {
            self.place = Place::Param(index);
            if let Some(ty) = &param.ty {
                self.value_type(ty);
            }
            self.enum_of(&param.enum_name);
        }
        for (index, attr) in ty.seq.iter().enumerate() {
            self.place = Place::Seq(index);
            self.attr(attr, Via::Field);
        }
        for (index, instance) in ty.instances.iter().enumerate() {
            self.place = Place::Instance(index);
            match &instance.body {
                InstanceBody::Value {
                    value,
                    enum_name,
                    cond,
                    evidence: _,
                } => {
                    self.expr(value);
                    self.enum_of(enum_name);
                    self.option(cond);
                }
                InstanceBody::Read { pos, io, attr } => {
                    self.option(pos);
                    self.option(io);
                    self.attr(attr, Via::Instance);
                }
            }
        }
    }

    fn found(&mut self, via: Via, target: Target<'a>) {
        let place = self.place;
        self.refs.push(Ref { place, via, target });
    }

    fn lost(&mut self, via: Via, name: Path) {
        let (ty, place) = (self.ty, self.place);
        self.missing.push(Missing {
            ty,
            place,
            via,
            name,
        });
    }

    fn type_path(&mut self, via: Via, path: &[String]) {
        match self.tree.find_type(self.ty, path) {
            Some(target) => self.found(via, Target::Type(target)),
            None => self.lost(via, path.to_vec()),
        }
    }

    fn enum_path(&mut self, via: Via, path: &[String]) {
        match self.tree.find_enum(self.ty, path) {
            Some(found) => {
                let declared_in = self.declared[&std::ptr::from_ref(found)];
                let name = found.id.as_str();
                self.found(via, Target::Enum { declared_in, name });
            }
            None => self.lost(via, path.to_vec()),
        }
    }

    fn enum_of(&mut self, path: &Option<Path>) {
        if let Some(path) = path {
            self.enum_path(Via::EnumOf, path);
        }
    }

    /// What `.as<...>` or `sizeof<...>` names, once resolved.
    fn written(&mut self, via: Via, name: &str, target: Option<usize>) {
        match target {
            Some(target) => self.found(via, Target::Type(target)),
            None if of_the_language(name) => {}
            None => self.lost(via, split(name)),
        }
    }

    fn value_type(&mut self, mut ty: &ValueType) {
        // Arrays of arrays go as deep as written: a loop.
        while let ValueType::Array(item) = ty {
            ty = item;
        }
        if let ValueType::User(path) = ty {
            self.type_path(Via::Param, path);
        }
    }

    /// A field: what it holds, then what else it says. Text holds fields
    /// that hold text, and composites are given composites, as deep as it is
    /// written, so what is left to read is kept in a list, last first, and
    /// nothing recurses.
    fn attr(&mut self, attr: &Attr, via: Via) {
        let mut left = vec![Left::Around(attr), Left::What(&attr.what, via)];
        while let Some(next) = left.pop() {
            match next {
                Left::What(what, via) => self.what(what, via, &mut left),
                Left::Key(key) => self.option(key),
                Left::Around(attr) => self.around(attr),
            }
        }
    }

    /// What a field says beside what it holds.
    fn around(&mut self, attr: &Attr) {
        let Attr {
            id: _,
            what: _,
            extent,
            process,
            enum_name,
            valid,
            repeat,
            cond,
            parent,
            relation,
            layers,
            means: _,
            evidence: _,
        } = attr;
        match extent {
            Some(Extent::Sized {
                size: Size::Bytes(len),
                ..
            }) => self.expr(len),
            Some(Extent::Sized {
                size: Size::ToEnd, ..
            })
            | Some(Extent::Terminated(_))
            | None => {}
        }
        match process {
            Some(Process::Xor(by) | Process::Rol(by) | Process::Ror(by)) => self.expr(by),
            Some(Process::Custom { name: _, args }) => self.exprs(args),
            Some(Process::Zlib) | None => {}
        }
        self.enum_of(enum_name);
        if let Some(valid) = valid {
            self.option(&valid.eq);
            self.option(&valid.min);
            self.option(&valid.max);
            self.exprs(&valid.any_of);
            self.option(&valid.expr);
        }
        match repeat {
            Some(Repeat::Times(expr) | Repeat::Until(expr)) => self.expr(expr),
            Some(Repeat::ToEnd | Repeat::Many { .. }) | None => {}
        }
        self.option(cond);
        self.option(parent);
        if let Some(relation) = relation {
            self.relation(relation);
        }
        // A layer names what its settings do, when the structure states
        // them.
        for layer in layers {
            let settings = match &layer.level {
                Level::Exact(settings) => settings.as_slice(),
                Level::Tree | Level::Frozen => &[],
            };
            for setting in settings {
                self.option(&setting.value);
            }
        }
    }

    /// A relation names fields, and types and enums where its expressions
    /// do.
    fn relation(&mut self, relation: &Relation) {
        for quantity in &relation.of {
            match quantity {
                Quantity::Len(region) | Quantity::Checksum { region, .. } => {
                    self.expr(&region.first);
                    self.expr(&region.last);
                }
                Quantity::Count(field) | Quantity::Offset(field) => self.expr(field),
            }
        }
        self.expr(&relation.value);
        self.option(&relation.cond);
    }

    fn what<'w>(&mut self, what: &'w What, via: Via, left: &mut Vec<Left<'w>>) {
        match what {
            What::Magic(_) | What::Bytes | What::Opaque => {}
            What::Str { encoding: None, .. } => {
                let from = self.said_around(|ty| ty.encoding.is_some());
                self.outside.encoding = self.outside.encoding.or(from);
            }
            What::Str { .. } => {}
            What::Number(Number::Default { bytes, .. }) if *bytes > 1 => {
                let from = self.said_around(|ty| ty.endian.is_some());
                self.outside.endian = self.outside.endian.or(from);
            }
            What::Number(_) => {}
            What::Bits { order: None, .. } => {
                let from = self.said_around(|ty| ty.bit_endian.is_some());
                self.outside.bit_order = self.outside.bit_order.or(from);
            }
            What::Bits { .. } => {}
            What::User { path, args } => {
                self.type_path(via, path);
                self.exprs(args);
            }
            What::Switch(Switch { on, cases }) => {
                self.expr(on);
                for (key, case) in cases.iter().rev() {
                    left.push(Left::What(case, Via::Case));
                    left.push(Left::Key(key));
                }
            }
            What::Composite { hash, args, types } => {
                let hashes = self.hashes.get_or_init(|| Hashes::of(self.tree));
                match hashes.root(self.tree, *hash) {
                    Some(root) => self.found(Via::Composite, Target::Type(root)),
                    None => self.lost(Via::Composite, vec![hash.to_string()]),
                }
                self.exprs(args);
                let given = types.iter().rev();
                left.extend(given.map(|one| Left::What(one, Via::TypeArg)));
            }
            What::TypeParam(name) => match self.tree.type_param(self.ty, name) {
                Some(_) => self.outside.type_params = true,
                None => self.lost(Via::TypeParam, vec![name.clone()]),
            },
            What::Text(Text::Run { .. }) => {}
            What::Text(Text::Choice(alternatives)) => {
                for alternative in alternatives.iter().rev() {
                    left.push(Left::Around(alternative));
                    left.push(Left::What(&alternative.what, via));
                }
            }
            What::Text(Text::Ahead(what) | Text::Not(what)) => left.push(Left::What(what, via)),
        }
    }

    /// The nearest type that says something, when it is not this one.
    fn said_around(&self, says: impl Fn(&Type) -> bool) -> Option<usize> {
        let nodes = self.tree.nodes();
        let mut at = Some(self.ty);
        while let Some(ty) = at {
            if says(nodes[ty].ty) {
                return (ty != self.ty).then_some(ty);
            }
            at = nodes[ty].parent;
        }
        None
    }

    fn option(&mut self, expr: &Option<Expr>) {
        if let Some(expr) = expr {
            self.expr(expr);
        }
    }

    fn exprs(&mut self, exprs: &[Expr]) {
        exprs.iter().for_each(|expr| self.expr(expr));
    }

    fn uses_root(&mut self) {
        self.outside.root |= self.tree.nodes()[self.ty].parent.is_some();
    }

    fn expr(&mut self, expr: &Expr) {
        match expr {
            Expr::Int(_) | Expr::Float(_) | Expr::Str(_) | Expr::Bool(_) => {}
            Expr::Name(name) => match name.as_str() {
                "_parent" => self.outside.parent = true,
                "_root" => self.uses_root(),
                _ => {}
            },
            Expr::EnumLit { path, label: _ } => self.enum_path(Via::Label, path),
            Expr::Array(items) | Expr::Interp(items) => self.exprs(items),
            Expr::Unary(_, inner) => self.expr(inner),
            Expr::Binary(_, a, b) | Expr::Index(a, b) => {
                self.expr(a);
                self.expr(b);
            }
            Expr::Ternary(cond, then, other) => {
                self.expr(cond);
                self.expr(then);
                self.expr(other);
            }
            Expr::Member(base, name) => {
                self.expr(base);
                if name == "_root" {
                    self.uses_root();
                }
            }
            Expr::Call(base, _, args) => {
                self.expr(base);
                self.exprs(args);
            }
            Expr::Cast(base, written) => {
                self.expr(base);
                let target = cast_target(self.tree, self.ty, written);
                let name = written.strip_suffix("[]").unwrap_or(written);
                self.written(Via::Cast, name, target);
            }
            Expr::SizeOf { ty, bits: _ } => {
                let target = sizeof_target(self.tree, self.ty, ty);
                self.written(Via::SizeOf, ty, target);
            }
        }
    }
}
