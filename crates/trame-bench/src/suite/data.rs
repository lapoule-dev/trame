//! The data of a file as what expressions are evaluated over.
//!
//! The data is the JSON that a parser writes ([`trame_cli::Parser::parse`]):
//! what is judged is what trame gives whoever uses it, and it is the same
//! whichever engine ran. JSON does not say whether a string is text or
//! bytes in hexadecimal, nor of which enum a name is, nor what the type of
//! a structure computes: the model of the description does, so the two are
//! walked together, a field of the model with its member of the data.
//!
//! What the JSON does not hold is worked out here from the model: computed
//! instances, parameters, and which case of a choice was read. It is done
//! by the evaluator of [`trame_core::expr`] and by no engine: see
//! [`Data::computed`].

use std::cell::{Cell, RefCell};
use std::collections::HashMap;

use trame_core::expr::{self, Env, EvalError, Expr, Value};
use trame_core::model::tree::Tree;
use trame_core::model::{
    Attr, Enum, Instance, InstanceBody, Library, Number, Param, Path, Switch, Type, ValueType, What,
};
use trame_core::prim::{Kind, Prim};
use trame_ksy::yaml::Yaml;

/// The handle of what was not read: a field whose `if` did not hold, a
/// choice that took no case. It is what a specification calls `null`.
const NOTHING: u64 = u64::MAX;

/// Through how many computed values, parameters and choices one is worked
/// out. Expressions come from files, and one may name itself.
const NESTED: usize = 32;

/// How much stack working a value out may take: each of the [`NESTED`]
/// levels walks an expression as deep as the parser reads.
pub const STACK: usize = 64 << 20;

/// The encodings whose text the data holds as text, when it is text in it
/// ([`trame_core::json`]).
const DECODED: [&str; 9] = [
    "ASCII",
    "US-ASCII",
    "UTF-8",
    "UTF8",
    "UTF-16LE",
    "UTF-16BE",
    "ISO-8859-1",
    "ISO8859-1",
    "LATIN1",
];

type Evaluated = Result<Value, EvalError>;

/// The structures of a file, each with its type.
pub struct Data<'a> {
    tree: Tree<'a>,
    /// Instances the parser leaves out, as `type/instance`.
    unread: &'a [String],
    structures: RefCell<Vec<Structure<'a>>>,
    /// Values already worked out: the same member is the same structure.
    known: RefCell<HashMap<(u64, String), Value>>,
    nested: Cell<usize>,
    computed: Cell<bool>,
}

#[derive(Clone)]
struct Structure<'a> {
    ty: usize,
    members: &'a [(Yaml, Yaml)],
    args: &'a [Expr],
    /// Where the field that holds it stands, for its arguments.
    from: Option<Place>,
    parent: Value,
    root: u64,
}

/// Where an expression stands: in a structure, and for a repeated field at
/// an element.
#[derive(Clone, Copy)]
struct Place {
    within: u64,
    index: Option<usize>,
}

/// What a name means at a place.
struct Scope<'d, 'a> {
    data: &'d Data<'a>,
    at: Place,
    /// Whether the expression is one of a specification, not of the
    /// description: it says `null`, and names any description by its name.
    said: bool,
}

fn unsupported<T>(what: impl Into<String>) -> Result<T, EvalError> {
    Err(EvalError::Unsupported(what.into()))
}

fn invalid<T>(what: impl Into<String>) -> Result<T, EvalError> {
    Err(EvalError::Invalid(what.into()))
}

impl<'a> Data<'a> {
    /// The data of a file read with the first description of a library:
    /// `read` is the JSON of it, `unread` what the parser leaves out.
    pub fn new(library: &'a Library, read: &'a Yaml, unread: &'a [String]) -> Data<'a> {
        let root = Structure {
            ty: 0,
            members: read.pairs(),
            args: &[],
            from: None,
            parent: Value::Obj(NOTHING),
            root: 0,
        };
        Data {
            tree: Tree::new(library),
            unread,
            structures: RefCell::new(vec![root]),
            known: RefCell::default(),
            nested: Cell::new(0),
            computed: Cell::new(false),
        }
    }

    /// The value of an expression of a specification, over the first
    /// structure.
    pub fn eval(&self, expr: &Expr) -> Evaluated {
        self.computed.set(false);
        let at = Place {
            within: 0,
            index: None,
        };
        let scope = Scope {
            data: self,
            at,
            said: true,
        };
        expr::eval(expr, &scope)
    }

    /// Whether the last value needed something that the JSON does not hold.
    pub fn computed(&self) -> bool {
        self.computed.get()
    }

    fn structure(&self, handle: u64) -> Structure<'a> {
        self.structures.borrow()[handle as usize].clone()
    }

    fn ty(&self, handle: u64) -> &'a Type {
        self.tree.nodes()[self.structures.borrow()[handle as usize].ty].ty
    }

    /// The value of an expression of the description, at a place.
    fn work_out(&self, expr: &Expr, at: Place) -> Evaluated {
        if self.nested.get() == NESTED {
            return Err(EvalError::TooDeep);
        }
        self.nested.set(self.nested.get() + 1);
        let scope = Scope {
            data: self,
            at,
            said: false,
        };
        let value = expr::eval(expr, &scope);
        self.nested.set(self.nested.get() - 1);
        value
    }

    fn holds(&self, cond: &Expr, at: Place) -> Result<bool, EvalError> {
        match self.work_out(cond, at)? {
            Value::Bool(holds) => Ok(holds),
            other => unsupported(format!("a condition that is {}", other.kind())),
        }
    }

    /// A member of a structure: a parameter, a field or an instance.
    fn member_of(&self, handle: u64, name: &str) -> Evaluated {
        if handle == NOTHING {
            return invalid(format!("`{name}` of what was not read"));
        }
        let key = (handle, name.to_string());
        let known = self.known.borrow().get(&key).cloned();
        let value = match known {
            Some(value) => value,
            None => self.find(handle, name)?,
        };
        if self.computes(handle, name) {
            self.computed.set(true);
        }
        self.known.borrow_mut().insert(key, value.clone());
        Ok(value)
    }

    /// Whether a member is computed: a parameter, or an instance that is
    /// not read.
    fn computes(&self, handle: u64, name: &str) -> bool {
        let ty = self.ty(handle);
        let instance = ty.instances.iter().find(|one| one.id == name);
        let computed = |one: &Instance| matches!(one.body, InstanceBody::Value { .. });
        ty.params.iter().any(|param| param.id == name) || instance.is_some_and(computed)
    }

    fn find(&self, handle: u64, name: &str) -> Evaluated {
        let structure = self.structure(handle);
        match name {
            "_parent" => return Ok(structure.parent),
            "_root" => return Ok(Value::Obj(structure.root)),
            _ => {}
        }
        let ty = self.ty(handle);
        let at = Place {
            within: handle,
            index: None,
        };
        if let Some(place) = ty.params.iter().position(|param| param.id == name) {
            let (Some(arg), Some(from)) = (structure.args.get(place), structure.from) else {
                return unsupported("parameter that is given no value");
            };
            let value = self.work_out(arg, from)?;
            return self.given(&ty.params[place], structure.ty, value);
        }
        let field = |attr: &&Attr| attr.id.as_deref() == Some(name);
        if let Some(attr) = ty.seq.iter().find(field) {
            return self.field(attr, name, at);
        }
        let Some(instance) = ty.instances.iter().find(|one| one.id == name) else {
            return unsupported(format!("name that the description does not say: {name}"));
        };
        match &instance.body {
            InstanceBody::Read { attr, .. } => {
                let path = format!("{}/{name}", self.tree.path(structure.ty));
                if self.unread.contains(&path) {
                    return unsupported("instance that the parser leaves unread");
                }
                self.field(attr, name, at)
            }
            InstanceBody::Value {
                value,
                enum_name,
                cond,
                ..
            } => {
                if let Some(cond) = cond
                    && !self.holds(cond, at)?
                {
                    return Ok(Value::Obj(NOTHING));
                }
                let value = self.work_out(value, at)?;
                self.of_enum(enum_name.as_ref(), structure.ty, value)
            }
        }
    }

    /// The value a parameter is given.
    fn given(&self, param: &Param, ty: usize, value: Value) -> Evaluated {
        let value = self.of_enum(param.enum_name.as_ref(), ty, value)?;
        match (&param.ty, value) {
            // A list written out is one of numbers until something says
            // that it is bytes.
            (Some(ValueType::Bytes), list @ Value::Array(_)) => bytes(list),
            (Some(ValueType::Bits(1)), Value::Int(bit @ (0 | 1))) => Ok(Value::Bool(bit == 1)),
            (_, value) => Ok(value),
        }
    }

    /// A number as a value of the enum it is said to be of.
    fn of_enum(&self, name: Option<&Path>, ty: usize, value: Value) -> Evaluated {
        let (Some(name), Value::Int(value)) = (name, &value) else {
            return Ok(value);
        };
        let Some(found) = self.tree.find_enum(ty, name) else {
            return unsupported(format!("enum that is not found: {}", name.join("::")));
        };
        Ok(Value::Enum {
            ty: self.name_of(found),
            value: *value,
        })
    }

    /// The name of an enum from its root, which no other enum has.
    fn name_of(&self, found: &Enum) -> String {
        let nodes = self.tree.nodes().iter();
        let holds = |ty: &Type| ty.enums.iter().any(|one| std::ptr::eq(one, found));
        let holder = nodes.enumerate().find(|(_, node)| holds(node.ty));
        let holder = holder.map_or(String::new(), |(ty, _)| self.tree.path(ty));
        format!("{holder}::{}", found.id)
    }

    /// The enum of this name, as [`Data::name_of`] gives it.
    fn enum_named(&self, name: &str) -> Option<&'a Enum> {
        let enums = self.tree.nodes().iter().flat_map(|node| &node.ty.enums);
        enums.into_iter().find(|one| self.name_of(one) == name)
    }

    /// A field, from its member in the data: nothing when it has none.
    fn field(&self, attr: &'a Attr, name: &str, at: Place) -> Evaluated {
        let members = self.structure(at.within).members;
        let Some((_, read)) = members.iter().find(|(key, _)| key.text() == Some(name)) else {
            return Ok(Value::Obj(NOTHING));
        };
        if attr.repeat.is_none() {
            return self.value(attr, &attr.what, read, at);
        }
        let element = |(index, read)| {
            let index = Some(index);
            self.value(attr, &attr.what, read, Place { index, ..at })
        };
        let elements = read.items().iter().enumerate().map(element);
        Ok(Value::Array(elements.collect::<Result<_, _>>()?))
    }

    /// One value of a field, from the JSON of it.
    fn value(&self, attr: &'a Attr, what: &'a What, read: &'a Yaml, at: Place) -> Evaluated {
        let ty = self.structure(at.within).ty;
        let text = read.text().unwrap_or_default();
        match what {
            What::Magic(_) | What::Bytes | What::Opaque => match unhex(text) {
                Some(bytes) => Ok(Value::Bytes(bytes)),
                None => unsupported("data that is not what the description says"),
            },
            What::Str { .. } => match read.get("encoding").and_then(Yaml::text) {
                None => Ok(Value::Str(text.to_string())),
                // The bytes are not text in their encoding: they are what
                // was found.
                Some(encoding) if DECODED.contains(&encoding.to_ascii_uppercase().as_str()) => {
                    self.value(attr, &What::Bytes, read.get("bytes").unwrap_or(read), at)
                }
                Some(encoding) => {
                    unsupported(format!("text in {encoding}, which trame gives as bytes"))
                }
            },
            What::Number(number) if kind(*number) == Kind::Float => {
                let size = match number {
                    Number::Exact(prim) => prim.size(),
                    Number::Default { bytes, .. } => *bytes,
                };
                let read = match size == 4 {
                    true => text.parse::<f32>().map(f64::from),
                    false => text.parse::<f64>(),
                };
                read.map(Value::Float)
                    .or_else(|_| unsupported("data that is not what the description says"))
            }
            What::Number(_) | What::Bits { .. } => {
                let number = read.get("value").and_then(Yaml::text).unwrap_or(text);
                match number {
                    "true" => return Ok(Value::Bool(true)),
                    "false" => return Ok(Value::Bool(false)),
                    _ => {}
                }
                let Ok(number) = number.parse::<i128>() else {
                    return unsupported("data that is not what the description says");
                };
                let value = self.of_enum(attr.enum_name.as_ref(), ty, Value::Int(number))?;
                // The name in the data is the one the enum gives.
                let name = read.get("name").and_then(Yaml::text);
                match name == self.label(&value) {
                    true => Ok(value),
                    false => invalid(format!("name in the data: {name:?} for {number}")),
                }
            }
            What::User { path, args } => {
                let Some(held) = self.tree.find_type(ty, path) else {
                    return unsupported(format!("type that is not found: {}", path.join("::")));
                };
                self.open(attr, held, args, read, at)
            }
            What::Switch(switch) => match self.case(switch, at)? {
                Some(case) => self.value(attr, case, read, at),
                // Without a case, what is kept is the bytes.
                None => self.value(attr, &What::Bytes, read, at),
            },
            What::Composite { .. } | What::TypeParam(_) | What::Text(_) => {
                unsupported("what Kaitai cannot say")
            }
        }
    }

    /// The name an enum gives a value, when it gives one.
    fn label(&self, value: &Value) -> Option<&'a str> {
        let Value::Enum { ty, value } = value else {
            return None;
        };
        let named = |(number, name): &'a (i128, String)| (number == value).then_some(name.as_str());
        self.enum_named(ty)?.values.iter().find_map(named)
    }

    /// The case a choice takes: the first whose key is the value.
    fn case(&self, switch: &'a Switch<What>, at: Place) -> Result<Option<&'a What>, EvalError> {
        // What chooses the type of a value does not make it a computed one.
        let computed = self.computed.get();
        let case = self.taken(switch, at);
        self.computed.set(computed);
        case
    }

    fn taken(&self, switch: &'a Switch<What>, at: Place) -> Result<Option<&'a What>, EvalError> {
        let on = self.work_out(&switch.on, at)?;
        for (key, case) in &switch.cases {
            if let Some(key) = key
                && same(&on, &self.work_out(key, at)?)?
            {
                return Ok(Some(case));
            }
        }
        Ok(switch.default())
    }

    /// A structure held by a field.
    fn open(
        &self,
        attr: &'a Attr,
        ty: usize,
        args: &'a [Expr],
        read: &'a Yaml,
        at: Place,
    ) -> Evaluated {
        let Yaml::Map(members) = read else {
            return unsupported("data that is not what the description says");
        };
        let holder = self.structure(at.within);
        let nodes = self.tree.nodes();
        // A structure of another description knows nothing of this one.
        let foreign = nodes[ty].file != nodes[holder.ty].file;
        let parent = match &attr.parent {
            _ if foreign => Value::Obj(NOTHING),
            None => Value::Obj(at.within),
            Some(Expr::Bool(false)) => Value::Obj(NOTHING),
            Some(parent) => self.work_out(parent, at)?,
        };
        // Taken once the parent is found, which may open structures.
        let handle = self.structures.borrow().len() as u64;
        let root = match (foreign, nodes[ty].parent) {
            (false, _) => holder.root,
            (true, None) => handle,
            (true, Some(_)) => NOTHING,
        };
        self.structures.borrow_mut().push(Structure {
            ty,
            members,
            args,
            from: Some(at),
            parent,
            root,
        });
        Ok(Value::Obj(handle))
    }

    /// Whether a value read is the one a specification expects.
    ///
    /// Two values of different kinds are not the same, but for a number and
    /// a value of an enum that has no name for it. A float that four bytes
    /// hold is compared as four bytes: the value expected is written with
    /// the digits that four bytes keep.
    pub fn agrees(&self, found: &Value, expected: &Value) -> bool {
        match (found, expected) {
            (Value::Obj(found), Value::Obj(expected)) => found == expected,
            (Value::Float(x), Value::Float(y)) => {
                let narrow = |x: f64| x as f32;
                x == y || (f64::from(narrow(*x)) == *x && narrow(*x) == narrow(*y))
            }
            (Value::Enum { value, .. }, Value::Int(expected)) => {
                self.label(found).is_none() && value == expected
            }
            (Value::Array(found), Value::Array(expected)) => {
                let mut both = found.iter().zip(expected);
                found.len() == expected.len() && both.all(|(x, y)| self.agrees(x, y))
            }
            _ => same(found, expected).unwrap_or(false),
        }
    }

    /// A value, as an expression would write it.
    pub fn show(&self, value: &Value) -> String {
        let list = |items: Vec<String>| format!("[{}]", items.join(", "));
        match value {
            Value::Int(value) => value.to_string(),
            Value::Float(value) => format!("{value:?}"),
            Value::Bool(value) => value.to_string(),
            Value::Str(text) => Expr::Str(text.clone()).to_string(),
            Value::Bytes(bytes) => {
                let bytes = bytes.iter().map(|byte| format!("0x{byte:02x}"));
                format!("bytes {}", list(bytes.collect()))
            }
            Value::Array(items) => list(items.iter().map(|item| self.show(item)).collect()),
            Value::Enum { ty, value: number } => match self.label(value) {
                Some(label) => format!("{ty}::{label}"),
                None => format!("{number}, which {ty} does not name"),
            },
            Value::Obj(NOTHING) => "null".into(),
            Value::Obj(handle) => {
                let ty = self.structures.borrow()[*handle as usize].ty;
                format!("a structure of type {}", self.tree.path(ty))
            }
        }
    }
}

impl Env for Scope<'_, '_> {
    fn name(&self, name: &str) -> Evaluated {
        match (name, self.at.index) {
            ("null", _) if self.said => Ok(Value::Obj(NOTHING)),
            ("_index", Some(index)) => Ok(Value::Int(index as i128)),
            ("_io", _) => unsupported("stream (`_io`)"),
            ("_sizeof", _) => unsupported("size of a type"),
            _ => self.data.member_of(self.at.within, name),
        }
    }

    fn member(&self, obj: u64, name: &str) -> Evaluated {
        match name {
            "_io" => unsupported("stream (`_io`)"),
            "_sizeof" => unsupported("size of a type"),
            _ => self.data.member_of(obj, name),
        }
    }

    fn enum_value(&self, path: &[String], label: &str) -> Evaluated {
        let tree = &self.data.tree;
        let from = self.data.structure(self.at.within).ty;
        let anywhere = || {
            let mut roots = tree.roots().iter();
            roots.find_map(|&root| tree.find_enum(root, path))
        };
        let found = tree.find_enum(from, path);
        let Some(found) = found.or_else(|| self.said.then(anywhere).flatten()) else {
            return unsupported(format!("enum that is not found: {}", path.join("::")));
        };
        match found.values.iter().find(|(_, name)| name == label) {
            Some((value, _)) => Ok(Value::Enum {
                ty: self.data.name_of(found),
                value: *value,
            }),
            None => unsupported(format!("name that no enum gives: {label}")),
        }
    }

    fn cast(&self, value: Value, ty: &str) -> Evaluated {
        if let Some(prim) = number(ty) {
            return self.data.cast_number(value, ty, prim);
        }
        match (ty, &value) {
            ("bytes", _) => return bytes(value),
            ("str", Value::Str(_)) | ("bool", Value::Bool(_)) | ("struct" | "any", _) => {
                return Ok(value);
            }
            _ if ty.ends_with("[]") => match value {
                Value::Array(_) => return Ok(value),
                _ => return invalid(format!("{} as {ty}", self.data.show(&value))),
            },
            _ => {}
        }
        let path: Vec<String> = ty.split("::").map(str::to_string).collect();
        let tree = &self.data.tree;
        let from = self.data.structure(self.at.within).ty;
        let anywhere = || {
            let mut roots = tree.roots().iter();
            roots.find_map(|&root| tree.find_type(root, &path))
        };
        let found = tree.find_type(from, &path);
        let Some(found) = found.or_else(|| self.said.then(anywhere).flatten()) else {
            return unsupported(format!("cast to {ty}"));
        };
        match value {
            Value::Obj(handle) if handle != NOTHING && self.data.structure(handle).ty == found => {
                Ok(value)
            }
            _ => invalid(format!("{} as {ty}", self.data.show(&value))),
        }
    }
}

impl Data<'_> {
    /// A number seen as another keeps its value, as in the lowering: one
    /// that the type cannot hold is an error.
    fn cast_number(&self, value: Value, ty: &str, prim: Prim) -> Evaluated {
        let number = match &value {
            Value::Int(number) => *number,
            Value::Float(float) if prim.kind() == Kind::Float => {
                return Ok(Value::Float(match prim.size() {
                    4 => f64::from(*float as f32),
                    _ => *float,
                }));
            }
            Value::Enum { value, .. } => *value,
            Value::Bool(bit) => i128::from(*bit),
            _ => return invalid(format!("{} as {ty}", self.show(&value))),
        };
        let bits = 8 * prim.size() as u32;
        let held = match prim.kind() {
            Kind::Float => return Ok(Value::Float(number as f64)),
            Kind::Unsigned => (0..1 << bits).contains(&number),
            Kind::Signed => (-1 << (bits - 1)..1 << (bits - 1)).contains(&number),
        };
        match held {
            true => Ok(Value::Int(number)),
            false => invalid(format!("{number} as {ty}")),
        }
    }
}

/// The type of numbers of this name, whatever its order.
fn number(name: &str) -> Option<Prim> {
    Prim::from_name(name).or_else(|| Prim::from_name(&format!("{name}le")))
}

fn kind(number: Number) -> Kind {
    match number {
        Number::Exact(prim) => prim.kind(),
        Number::Default { kind, .. } => kind,
    }
}

/// Bytes, from bytes or from a list of numbers that bytes hold.
fn bytes(value: Value) -> Evaluated {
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

/// What the evaluator says of two values with `==`.
fn same(one: &Value, other: &Value) -> Result<bool, EvalError> {
    struct Two<'v>(&'v Value, &'v Value);
    impl Env for Two<'_> {
        fn name(&self, name: &str) -> Evaluated {
            Ok(if name == "one" { self.0 } else { self.1 }.clone())
        }
    }
    let name = |name: &str| Box::new(Expr::Name(name.into()));
    let equal = Expr::Binary(expr::BinOp::Eq, name("one"), name("other"));
    Ok(expr::eval(&equal, &Two(one, other))? == Value::Bool(true))
}

fn unhex(text: &str) -> Option<Vec<u8>> {
    let digits = text.as_bytes();
    let byte = |pair: &[u8]| {
        let digit = |at: usize| char::from(pair[at]).to_digit(16);
        Some((digit(0)? * 16 + digit(1)?) as u8)
    };
    match digits.len() % 2 {
        0 => digits.chunks_exact(2).map(byte).collect(),
        _ => None,
    }
}
