//! What the names of a library stand for.

use std::cell::{Cell, OnceCell};
use std::collections::HashMap;

use super::{Kind, MAX_LEVELS, Scope, Step, Typing, Wrong};
use crate::expr::Expr;
use crate::model::tree::Tree;
use crate::model::{
    Attr, Enum, InstanceBody, Library, Number, Param, Path, Switch, Text, Type, ValueType, What,
};
use crate::prim::{self, Prim};

/// Whether a name is one that a description can write: a small letter, then
/// small letters, digits and `_`. The names of a library are whatever they
/// are: a library may be made so that nothing it is given has its names.
pub fn is_name(name: &str) -> bool {
    let rest = |c: char| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_';
    name.starts_with(|c: char| c.is_ascii_lowercase()) && name.chars().all(rest)
}

/// What is wrong with a name that is not found: that nothing has it, or
/// that nothing can.
pub(super) fn unknown<'n>(words: impl IntoIterator<Item = &'n str>, wrong: Wrong) -> Wrong {
    let none = words.into_iter().find(|word| !is_name(word));
    none.map_or(wrong, |word| Wrong::NotAName(word.to_string()))
}

/// What a name of a type is.
#[derive(Clone, Copy)]
pub(super) enum Slot<'a> {
    Param(&'a Param),
    /// A field, or an instance that is read.
    Field(&'a Attr),
    /// A computed instance, by its index among those of the library.
    Worked(usize),
}

/// A computed instance.
pub(super) struct Worked<'a> {
    pub ty: usize,
    pub value: &'a Expr,
    pub enum_name: Option<&'a Path>,
}

/// A place where a type is read: the type that reads it, and what it says
/// the parent is.
#[derive(Clone, Copy)]
pub(super) struct Use<'a> {
    pub by: usize,
    pub parent: Option<&'a Expr>,
}

/// How far something is worked out.
#[derive(Clone)]
pub(super) enum State<T> {
    New,
    /// It is being worked out: what asks for it now is part of what it is.
    Open,
    Done(T),
}

impl<T: Clone> State<T> {
    fn many(count: usize) -> Vec<State<T>> {
        vec![State::New; count]
    }
}

/// The contents that a field holds, one in another: itself, the cases of a
/// switch, the alternatives of a text, each with what a use says its parent
/// is.
pub(super) fn held(attr: &Attr) -> Vec<(&What, Option<&Expr>)> {
    let mut found = Vec::new();
    let mut left = vec![(&attr.what, attr.parent.as_ref())];
    while let Some((what, parent)) = left.pop() {
        found.push((what, parent));
        match what {
            What::Switch(Switch { cases, .. }) => {
                left.extend(cases.iter().map(|(_, case)| (case, parent)));
            }
            What::Text(Text::Choice(among)) => {
                left.extend(among.iter().map(|one| (&one.what, one.parent.as_ref())));
            }
            What::Text(Text::Ahead(inner) | Text::Not(inner)) => left.push((inner, parent)),
            _ => {}
        }
    }
    found
}

/// The fields of a type and the instances that it reads.
fn read(ty: &Type) -> impl Iterator<Item = &Attr> {
    let instances = ty.instances.iter().filter_map(|one| match &one.body {
        InstanceBody::Read { attr, .. } => Some(&**attr),
        InstanceBody::Value { .. } => None,
    });
    ty.seq.iter().chain(instances)
}

impl<'a> Typing<'a> {
    pub fn of(library: &'a Library) -> Typing<'a> {
        let tree = Tree::new(library);
        let types = tree.nodes().len();
        let found = |file: usize| library.imports.get(file).map_or(0, Vec::len);
        let lacks = |(file, root): (usize, &Type)| root.imports.len() > found(file);
        let lacking = library.roots.iter().enumerate().map(lacks).collect();

        let mut slots = Vec::with_capacity(types);
        let mut worked = Vec::new();
        for (ty, node) in tree.nodes().iter().enumerate() {
            let mut names: HashMap<&str, Slot> = HashMap::new();
            // Of two things of one name, which is told, a field comes first.
            for one in &node.ty.instances {
                let slot = match &one.body {
                    InstanceBody::Read { attr, .. } => Slot::Field(attr),
                    InstanceBody::Value {
                        value, enum_name, ..
                    } => {
                        worked.push(Worked {
                            ty,
                            value,
                            enum_name: enum_name.as_ref(),
                        });
                        Slot::Worked(worked.len() - 1)
                    }
                };
                names.insert(&one.id, slot);
            }
            let params = node.ty.params.iter();
            names.extend(params.map(|one| (one.id.as_str(), Slot::Param(one))));
            let fields = node.ty.seq.iter();
            names.extend(fields.filter_map(|one| Some((one.id.as_deref()?, Slot::Field(one)))));
            slots.push(names);
        }

        let mut uses: Vec<Vec<Use>> = vec![Vec::new(); types];
        for (by, node) in tree.nodes().iter().enumerate() {
            for (what, parent) in read(node.ty).flat_map(held) {
                let What::User { path, .. } = what else {
                    continue;
                };
                // A description does not know who reads it.
                let own = |&found: &usize| tree.nodes()[found].file == node.file;
                if let Some(found) = tree.find_type(by, path).filter(own) {
                    uses[found].push(Use { by, parent });
                }
            }
        }

        let mut typing = Typing {
            library,
            lacking,
            slots,
            kinds: State::many(worked.len()).into(),
            reached: Cell::new(None),
            worked,
            uses,
            parents: State::many(types).into(),
            fixed: Vec::new(),
            sizes: OnceCell::new(),
            labels: Default::default(),
            tree,
        };
        typing.fixed = super::sizes::fixed_types(&typing);
        typing
    }

    /// The types of the library, which a [`Scope`] names by their index.
    pub fn tree(&self) -> &Tree<'a> {
        &self.tree
    }

    fn root(&self, ty: usize) -> usize {
        self.tree.roots()[self.tree.nodes()[ty].file]
    }

    /// Whether a name that is not found may be that of something in a
    /// description that the library lacks.
    fn lacks(&self, ty: usize) -> bool {
        self.lacking[self.tree.nodes()[ty].file]
    }

    pub(super) fn slot(&self, ty: usize, name: &str) -> Option<Slot<'a>> {
        self.slots[ty].get(name).copied()
    }

    /// The type of a name, as a structure of it is.
    pub(super) fn type_named(&self, ty: usize, path: &[String]) -> Result<Kind<'a>, Wrong> {
        match self.tree.find_type(ty, path) {
            Some(found) => Ok(Kind::Struct(found)),
            None if self.lacks(ty) || self.tree.may_be_opaque(ty) => Ok(Kind::Unknown),
            None => Err(Wrong::NoType(path.join("::"))),
        }
    }

    /// The enum of a name, when the library has what the name is in.
    pub(super) fn enum_named(&self, ty: usize, path: &[String]) -> Result<Kind<'a>, Wrong> {
        match self.tree.find_enum(ty, path) {
            Some(found) => Ok(Kind::Enum(found)),
            // Only the type before the name may come from elsewhere.
            None if path.len() > 1 && self.lacks(ty) => Ok(Kind::Unknown),
            None => Err(Wrong::NoEnum(path.join("::"))),
        }
    }

    /// The values that an enum names, in words: whether one has this name.
    pub(super) fn has_label(&self, of: &'a Enum, label: &str) -> bool {
        let mut known = self.labels.borrow_mut();
        let names = || of.values.iter().map(|(_, name)| name.as_str()).collect();
        known.entry(of).or_insert_with(names).contains(label)
    }

    /// What a name is where an expression stands.
    pub(super) fn name(&self, at: &Scope<'a>, name: &str, depth: usize) -> Result<Kind<'a>, Wrong> {
        let here = |kind: &Option<Kind<'a>>| match kind {
            Some(kind) => Ok(kind.clone()),
            None => Err(Wrong::Nothing(name.to_string())),
        };
        match name {
            "_root" => Ok(Kind::Struct(self.root(at.ty))),
            "_parent" => self.parent(at.ty, depth),
            "_io" => Ok(Kind::Stream),
            "_index" => Ok(Kind::Int),
            "_sizeof" => match self.type_has_size(at.ty) {
                true => Ok(Kind::Int),
                false => Err(Wrong::NoSize(self.type_said(at.ty))),
            },
            "_" => here(&at.element),
            "_on" => here(&at.on),
            _ => self.member(at.ty, name, depth),
        }
    }

    /// What a name of the description is, asked of a structure of a type.
    pub(super) fn member(&self, ty: usize, name: &str, depth: usize) -> Result<Kind<'a>, Wrong> {
        match self.slot(ty, name) {
            Some(Slot::Param(param)) => Ok(self.param(ty, param)),
            Some(Slot::Field(attr)) => Ok(self.field(ty, attr)),
            Some(Slot::Worked(index)) => self.worked(index, depth),
            None => {
                let (name, of) = (name.to_string(), self.type_said(ty));
                Err(unknown(
                    [&*name],
                    Wrong::NoMember {
                        name: name.clone(),
                        of,
                    },
                ))
            }
        }
    }

    /// What is asked of a structure of a known type.
    pub(super) fn asked(&self, ty: usize, name: &str, depth: usize) -> Result<Kind<'a>, Wrong> {
        match name {
            "_root" => Ok(Kind::Struct(self.root(ty))),
            "_parent" => self.parent(ty, depth),
            "_io" => Ok(Kind::Stream),
            _ => self.member(ty, name, depth),
        }
    }

    /// The parent of the structures of a type.
    pub(super) fn parent(&self, ty: usize, depth: usize) -> Result<Kind<'a>, Wrong> {
        match &self.parents.borrow()[ty] {
            State::New => {}
            State::Open => return Ok(Kind::Unknown),
            State::Done(kind) => return Ok(kind.clone()),
        }
        self.parents.borrow_mut()[ty] = State::Open;
        let found = self.parent_of_uses(ty, depth);
        self.parents.borrow_mut()[ty] = match &found {
            Ok(kind) => State::Done(kind.clone()),
            Err(_) => State::New,
        };
        found
    }

    fn parent_of_uses(&self, ty: usize, depth: usize) -> Result<Kind<'a>, Wrong> {
        if self.root(ty) == ty {
            return Ok(Kind::AnyStruct);
        }
        let mut parent = None;
        for one in &self.uses[ty] {
            let kind = match one.parent {
                None => Kind::Struct(one.by),
                // `parent: false`: there is none.
                Some(Expr::Bool(false)) => continue,
                Some(expr) => match self.at_depth(&Scope::of(one.by), expr, depth) {
                    Ok(kind) => kind,
                    Err(Wrong::TooDeep) => return Err(Wrong::TooDeep),
                    // It is told where it is written.
                    Err(_) => Kind::Unknown,
                },
            };
            match (&parent, kind) {
                (_, Kind::Unknown) => {}
                (None, Kind::Struct(by)) => parent = Some(by),
                (Some(known), Kind::Struct(by)) if *known == by => {}
                _ => return Ok(Kind::AnyStruct),
            }
        }
        Ok(parent.map_or(Kind::AnyStruct, Kind::Struct))
    }

    /// Works out something that may ask for computed instances, each worked
    /// out from others: where that goes too deep, the instance reached there
    /// is worked out first, by itself, and what asked for it once more.
    /// Those that wait are in a list, and not on the stack.
    pub(super) fn far(
        &self,
        what: impl Fn() -> Result<Kind<'a>, Wrong>,
    ) -> Result<Kind<'a>, Wrong> {
        loop {
            self.reached.set(None);
            match (what(), self.reached.get()) {
                (Err(Wrong::TooDeep), Some(index)) => self.work_out(index),
                (found, _) => return found,
            }
        }
    }

    fn work_out(&self, index: usize) {
        let open = |index: usize| self.kinds.borrow_mut()[index] = State::Open;
        open(index);
        let mut waiting = vec![index];
        while let Some(&index) = waiting.last() {
            self.reached.set(None);
            let kind = match (self.value_of(index, 0), self.reached.get()) {
                (Err(Wrong::TooDeep), Some(next)) => {
                    open(next);
                    waiting.push(next);
                    continue;
                }
                // What is wrong with it is told where it is written.
                (found, _) => found.unwrap_or(Kind::Unknown),
            };
            self.kinds.borrow_mut()[index] = State::Done(kind);
            waiting.pop();
        }
    }

    /// What a computed instance is, or what is wrong with it.
    fn value_of(&self, index: usize, depth: usize) -> Result<Kind<'a>, Wrong> {
        let one = &self.worked[index];
        match one.enum_name {
            Some(path) => self.enum_named(one.ty, path),
            None => self.at_depth(&Scope::of(one.ty), one.value, depth),
        }
    }

    /// What a computed instance is, asked by what is worked out.
    fn worked(&self, index: usize, depth: usize) -> Result<Kind<'a>, Wrong> {
        match &self.kinds.borrow()[index] {
            State::New => {}
            State::Open => return Ok(Kind::Unknown),
            State::Done(kind) => return Ok(kind.clone()),
        }
        self.kinds.borrow_mut()[index] = State::Open;
        let (state, found) = match self.value_of(index, depth) {
            Err(Wrong::TooDeep) => {
                // The last one reached, not those that led to it.
                self.reached.set(self.reached.get().or(Some(index)));
                (State::New, Err(Wrong::TooDeep))
            }
            // What is wrong with it is told where it is written.
            Err(_) => (State::Done(Kind::Unknown), Ok(Kind::Unknown)),
            Ok(kind) => (State::Done(kind.clone()), Ok(kind)),
        };
        self.kinds.borrow_mut()[index] = state;
        found
    }

    /// What the elements of a field are, or the field itself when it is not
    /// repeated.
    pub(super) fn element(&self, ty: usize, attr: &Attr) -> Kind<'a> {
        let known = |kind: Result<Kind<'a>, Wrong>| kind.unwrap_or(Kind::Unknown);
        if let Some(path) = &attr.enum_name {
            return known(self.enum_named(ty, path));
        }
        match &attr.what {
            What::Switch(switch) => {
                let mut kinds = switch.cases.iter().map(|(_, case)| self.content(ty, case));
                let first = kinds.next().unwrap_or(Kind::Bytes);
                let both = |one: Kind<'a>, other| self.either(&one, &other).unwrap_or(Kind::Any);
                kinds.fold(first, both)
            }
            what => self.content(ty, what),
        }
    }

    /// What is read by what a field holds, its enum aside.
    pub(super) fn content(&self, ty: usize, what: &What) -> Kind<'a> {
        match what {
            What::Magic(_) | What::Bytes | What::Opaque => Kind::Bytes,
            What::Str { .. } => Kind::Str,
            What::Number(number) => of_number(*number),
            What::Bits { width: 1, .. } => Kind::Bool,
            What::Bits { .. } => Kind::Int,
            What::User { path, .. } => self.type_named(ty, path).unwrap_or(Kind::Unknown),
            What::Composite { .. } | What::TypeParam(_) | What::Switch(_) | What::Text(_) => {
                Kind::Unknown
            }
        }
    }

    /// What a field is, with all its elements.
    pub fn field(&self, ty: usize, attr: &Attr) -> Kind<'a> {
        let element = self.element(ty, attr);
        match attr.repeat {
            Some(_) => Kind::List(element.into()),
            None => element,
        }
    }

    /// What a parameter is.
    pub fn param(&self, ty: usize, param: &Param) -> Kind<'a> {
        match (&param.enum_name, &param.ty) {
            (Some(path), _) => self.enum_named(ty, path).unwrap_or(Kind::Unknown),
            (None, Some(value)) => self.value_type(ty, value).unwrap_or(Kind::Unknown),
            // As the user guide says.
            (None, None) => Kind::Bytes,
        }
    }

    pub(super) fn value_type(&self, ty: usize, value: &ValueType) -> Result<Kind<'a>, Wrong> {
        let mut lists = 0;
        let mut value = value;
        while let ValueType::Array(item) = value {
            lists += 1;
            value = item;
        }
        let kind = match value {
            ValueType::Number(number) => of_number(*number),
            ValueType::Bits(1) | ValueType::Bool => Kind::Bool,
            ValueType::Bits(_) => Kind::Int,
            ValueType::Str => Kind::Str,
            ValueType::Bytes => Kind::Bytes,
            ValueType::Struct => Kind::AnyStruct,
            ValueType::Io => Kind::Stream,
            ValueType::Any | ValueType::Array(_) => Kind::Any,
            ValueType::User(path) => self.type_named(ty, path)?,
        };
        Ok(in_lists(kind, lists))
    }

    /// What `.as<...>` or `sizeof<...>` names.
    pub(super) fn type_written(&self, ty: usize, written: &str) -> Result<Kind<'a>, Wrong> {
        let (name, lists) = match written.strip_suffix("[]") {
            Some(item) => (item, 1),
            None => (written, 0),
        };
        let kind = match name {
            "bool" | "b1" | "b1le" | "b1be" => Kind::Bool,
            "str" | "strz" => Kind::Str,
            "bytes" => Kind::Bytes,
            "struct" => Kind::AnyStruct,
            "io" => Kind::Stream,
            "any" => Kind::Any,
            _ => match number_named(name) {
                Some(kind) => kind,
                None => {
                    let path: Vec<String> = name.split("::").map(str::to_string).collect();
                    let words = path.iter().map(String::as_str);
                    self.type_named(ty, &path)
                        .map_err(|wrong| unknown(words, wrong))?
                }
            },
        };
        Ok(in_lists(kind, lists))
    }

    /// The way to a type from the top of its description.
    pub(super) fn way(&self, ty: usize) -> Vec<Step> {
        let mut way = Vec::new();
        let mut at = ty;
        while let Some(parent) = self.tree.nodes()[at].parent {
            way.push(Step::Name(self.tree.nodes()[at].ty.id.clone()));
            way.push(Step::Key("types"));
            at = parent;
        }
        way.reverse();
        way
    }

    /// Whether as many levels as are followed were gone through.
    pub(super) fn is_too_deep(depth: usize) -> bool {
        depth >= MAX_LEVELS
    }
}

fn in_lists(mut kind: Kind, lists: usize) -> Kind {
    for _ in 0..lists {
        kind = Kind::List(kind.into());
    }
    kind
}

fn of_number<'a>(number: Number) -> Kind<'a> {
    let kind = match number {
        Number::Exact(prim) => prim.kind(),
        Number::Default { kind, .. } => kind,
    };
    match kind {
        prim::Kind::Float => Kind::Float,
        prim::Kind::Unsigned | prim::Kind::Signed => Kind::Int,
    }
}

/// A number or bits, by a name with its byte order or without.
fn number_named<'a>(name: &str) -> Option<Kind<'a>> {
    let known = Prim::from_name(name).or_else(|| Prim::from_name(&format!("{name}le")));
    if let Some(prim) = known {
        return Some(of_number(Number::Exact(prim)));
    }
    let digits = name.strip_prefix('b')?;
    let digits = digits.strip_suffix("le").or(digits.strip_suffix("be"));
    let digits = digits.unwrap_or(&name[1..]);
    digits.parse::<u8>().ok().map(|_| Kind::Int)
}
