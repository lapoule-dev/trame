//! The parameters of the first type, given a value from outside.
//!
//! Kaitai's guide says that a type with parameters cannot be read from a
//! file directly, since something must supply them (section 7.10). For the
//! first type that is whoever makes a parser: [`Given::of`] takes a value
//! for each parameter, by its name, and [`lower_given`](super::lower_given)
//! writes the plan for those values.
//!
//! A value is a constant of the plan. The first type is written again
//! without its parameters. An expression that names one has its value
//! instead, `_root.name` in the types inside it included, so all that takes
//! a constant takes it: a size, a count, a condition, a case of a choice,
//! `valid`, a string compared with what is read. What names the parameter
//! some other way (`_parent.name`) finds a computed instance of its name,
//! after the instances of the type: that does for a number, and is refused
//! as any computed instance is where only a constant does, for a case or
//! for a string that is compared. Nothing of this reaches an engine.
//!
//! The first type may also be read by a field, as any other type. It is
//! then given its parameters by that field, and has nothing of what was
//! given from outside:
//!
//! - read in its own description, it is the type that is read again
//!   (`roots`), which keeps its parameters. `_root` is still the outermost
//!   structure there;
//! - read in another description, which knows it by name as it does all
//!   that are read together, it is a root of its own: the library has the
//!   description twice, as it was given and as it was written.
//!
//! What a parameter takes is what its declaration says. An integer is one
//! that the bytes of its type hold, and one of bits (`b3`) that they hold.
//! A float of 4 bytes is the nearest that there is. One bit, as a field
//! `b1` is, and `bool` are true or false. An enum is given by the name of
//! a value or by its number, which the enum need not name, as in a file.
//! Bytes, which are also what a parameter of no declared type is (guide,
//! 7.10), and a string are given whole. A structure, a stream, an array
//! and `any` are nothing that can be given from outside.

use std::borrow::Cow;
use std::collections::BTreeMap;
use std::fmt;

use crate::expr::{self, Expr};
use crate::model::tree::Tree;
use crate::model::{
    Attr, Endian, Extent, Instance, InstanceBody, Library, Number, Param, Process, Repeat, Size,
    Switch, Type, ValueType, What,
};
use crate::prim::Kind;

/// A value given for a parameter of the first type.
#[derive(Clone, Debug, PartialEq)]
pub enum Value {
    /// Text, read as the parameter is declared: a string as it is, bytes
    /// in hexadecimal, `true` or `false`, the name of a value of an enum,
    /// a number as the expression language writes it (`-5`, `0x1f`, `1.5`).
    Text(String),
    /// An integer, a float, or the number of a value of an enum.
    Int(i128),
    Float(f64),
    Bool(bool),
    Bytes(Vec<u8>),
}

impl From<&str> for Value {
    fn from(text: &str) -> Value {
        Value::Text(text.into())
    }
}

/// As it is told to whoever gave it.
impl fmt::Display for Value {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Value::Text(text) => write!(f, "{text:?}"),
            Value::Int(value) => write!(f, "{value}"),
            Value::Float(value) => write!(f, "{value:?}"),
            Value::Bool(value) => write!(f, "{value}"),
            Value::Bytes(bytes) if bytes.len() == 1 => f.write_str("1 byte"),
            Value::Bytes(bytes) => write!(f, "{} bytes", bytes.len()),
        }
    }
}

/// A name for which the first type has no value that it can take, and why.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Unfit {
    pub param: String,
    pub why: Misfit,
}

/// Why a parameter of the first type has no value. `takes` is what the
/// parameter takes, in words, with its type as it is declared.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Misfit {
    /// Nothing gives it one.
    Missing { takes: String },
    /// The type has no parameter of this name.
    Unknown,
    /// It is given more than once.
    Twice,
    /// It is given something of another sort.
    Sort { given: String, takes: String },
    /// It is given a number that its type does not hold.
    Range { given: String, takes: String },
    /// Its enum has no value of the name that is given.
    Label { given: String, takes: String },
    /// Nothing can be given for it: `what` it is, and its type.
    Whole { what: &'static str, ty: String },
    /// Another parameter, a field or an instance of the type has its name
    /// too: which of the two an expression names is not said.
    Shared,
}

impl fmt::Display for Unfit {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: ", self.param)?;
        match &self.why {
            Misfit::Missing { takes } => write!(f, "no value is given, it takes {takes}"),
            Misfit::Unknown => f.write_str("the type has no such parameter"),
            Misfit::Twice => f.write_str("it is given twice"),
            Misfit::Sort { given, takes } => write!(f, "{given} does not do, it takes {takes}"),
            Misfit::Range { given, takes } => {
                write!(f, "{given} is out of range, it takes {takes}")
            }
            Misfit::Label { given, takes } => {
                write!(f, "{given} is not a name of the enum, it takes {takes}")
            }
            Misfit::Whole { what, ty } => {
                write!(f, "{what} ({ty}) cannot be given from outside")
            }
            Misfit::Shared => f.write_str("something else of the type has the same name"),
        }
    }
}

/// A library whose first type has a value for each of its parameters.
#[derive(Clone, Debug)]
pub struct Given<'a> {
    library: Cow<'a, Library>,
    /// The first type as its own description reads it again, with its
    /// parameters, when it has some.
    again: Option<Type>,
    /// What each parameter was given, in the order they are declared.
    values: Vec<expr::Value>,
}

impl<'a> Given<'a> {
    /// Gives the first type of a library these values, each by the name of
    /// its parameter: exactly one for each parameter. Otherwise every name
    /// that does not fit, in the order the type declares them, then those
    /// that it does not have.
    pub fn of(library: &'a Library, values: &[(String, Value)]) -> Result<Given<'a>, Vec<Unfit>> {
        let params = library.roots.first().map_or(&[][..], |root| &root.params);
        let declared = |name: &str| params.iter().any(|param| param.id == name);
        let mut unfit = Vec::new();
        let mut found = Vec::new();
        for param in params {
            match one(library, param, values) {
                Ok(value) => found.push(value),
                Err(why) => unfit.push(Unfit {
                    param: param.id.clone(),
                    why,
                }),
            }
        }
        for (at, (name, _)) in values.iter().enumerate() {
            let before = values[..at].iter().any(|(other, _)| other == name);
            if !declared(name) && !before {
                unfit.push(Unfit {
                    param: name.clone(),
                    why: Misfit::Unknown,
                });
            }
        }
        if !unfit.is_empty() {
            return Err(unfit);
        }
        if params.is_empty() {
            return Ok(Given {
                library: Cow::Borrowed(library),
                again: None,
                values: Vec::new(),
            });
        }
        Ok(written(library, found))
    }

    /// The library, with the values: the first type has no parameter, and
    /// ends with a computed instance for each that it had, of its name.
    pub fn library(&self) -> &Library {
        &self.library
    }

    /// What each parameter of the first type was given, in the order they
    /// are declared, for whoever works values out over the library as it
    /// was: see [`Known::given`](crate::computed::Known::given).
    pub fn values(&self) -> &[expr::Value] {
        &self.values
    }

    /// The first type as a field of its own description reads it.
    pub(super) fn again(&self) -> Option<&Type> {
        self.again.as_ref()
    }
}

/// What a parameter is given, as an expression, and the enum it is a value
/// of.
struct Constant<'a> {
    param: &'a Param,
    value: Expr,
    /// What stands for it in the expressions of its type, where a constant
    /// can: a value of an enum is one when the enum names it.
    literal: Option<Expr>,
}

/// The value that these give to a parameter of the first type.
fn one<'a>(
    library: &Library,
    param: &'a Param,
    values: &[(String, Value)],
) -> Result<Constant<'a>, Misfit> {
    if let Some(what) = whole(param) {
        let ty = declared(param);
        return Err(Misfit::Whole { what, ty });
    }
    let first = &library.roots[0];
    let field = |attr: &Attr| attr.id.as_ref() == Some(&param.id);
    let instance = |one: &Instance| one.id == param.id;
    let same = first.params.iter().filter(|other| other.id == param.id);
    if same.count() > 1 || first.seq.iter().any(field) || first.instances.iter().any(instance) {
        return Err(Misfit::Shared);
    }
    let mut given = values.iter().filter(|(name, _)| *name == param.id);
    let takes = || takes(param);
    let Some((_, value)) = given.next() else {
        return Err(Misfit::Missing { takes: takes() });
    };
    if given.next().is_some() {
        return Err(Misfit::Twice);
    }
    let sort = || Misfit::Sort {
        given: value.to_string(),
        takes: takes(),
    };
    let range = || Misfit::Range {
        given: value.to_string(),
        takes: takes(),
    };
    let plain = |value: Expr| Constant {
        param,
        literal: Some(value.clone()),
        value,
    };
    match takes_of(param) {
        Takes::Text => match value {
            Value::Text(text) => Ok(plain(Expr::Str(text.clone()))),
            _ => Err(sort()),
        },
        Takes::Bytes => {
            let bytes = match value {
                Value::Text(text) => from_hex(text),
                Value::Bytes(bytes) => Some(bytes.clone()),
                _ => None,
            };
            let item = |byte: u8| Expr::Int(i128::from(byte));
            let bytes = bytes.ok_or_else(sort)?.into_iter().map(item);
            Ok(plain(Expr::Array(bytes.collect())))
        }
        Takes::Bool => match value {
            Value::Bool(value) => Ok(plain(Expr::Bool(*value))),
            Value::Text(text) if text == "true" => Ok(plain(Expr::Bool(true))),
            Value::Text(text) if text == "false" => Ok(plain(Expr::Bool(false))),
            _ => Err(sort()),
        },
        Takes::Float { bytes } => {
            let number = match value {
                Value::Float(value) => *value,
                Value::Int(value) => *value as f64,
                Value::Text(text) => match expr::parse(text) {
                    Ok(Expr::Float(value)) => value,
                    Ok(Expr::Int(value)) => value as f64,
                    _ => return Err(sort()),
                },
                _ => return Err(sort()),
            };
            let held = match bytes {
                4 => f64::from(number as f32),
                _ => number,
            };
            match held.is_finite() {
                true => Ok(plain(Expr::Float(held))),
                false => Err(range()),
            }
        }
        Takes::Integer { min, max } => {
            let known = param.enum_name.as_ref().map(|path| {
                let tree = Tree::new(library);
                let found = tree.find_enum(tree.roots()[0], path);
                found.map_or(&[][..], |found| &found.values)
            });
            let labelled = |label: &str| {
                let mut values = known.into_iter().flatten();
                values.find(|(_, name)| name == label)
            };
            let number = match value {
                Value::Int(value) => *value,
                Value::Text(text) => match (labelled(text), expr::parse(text)) {
                    (Some((value, _)), _) => *value,
                    (None, Ok(Expr::Int(value))) => value,
                    (None, Ok(Expr::Name(_))) if known.is_some() => {
                        return Err(Misfit::Label {
                            given: value.to_string(),
                            takes: takes(),
                        });
                    }
                    _ => return Err(sort()),
                },
                _ => return Err(sort()),
            };
            if !(min..=max).contains(&number) {
                return Err(range());
            }
            let Some(path) = &param.enum_name else {
                return Ok(plain(Expr::Int(number)));
            };
            // Of two values of one name, a constant is the first.
            let named = known
                .into_iter()
                .flatten()
                .find(|(value, _)| *value == number);
            let named =
                named.filter(|(_, name)| labelled(name).is_some_and(|(value, _)| *value == number));
            let literal = named.map(|(_, label)| Expr::EnumLit {
                path: path.clone(),
                label: label.clone(),
            });
            Ok(Constant {
                param,
                value: Expr::Int(number),
                literal,
            })
        }
    }
}

/// The library whose first type has these values in place of its
/// parameters.
fn written<'a>(library: &Library, found: Vec<Constant>) -> Given<'a> {
    let mut library = library.clone();
    let mut again = library.roots[0].clone();
    // Any other description reads the first one as it was written.
    let others = library.loaded().split_off(1);
    if !others.is_empty() {
        let twin = library.roots.len();
        library.roots.push(again.clone());
        library.imports.resize(twin, Vec::new());
        library.imports.push(library.imports[0].clone());
        for imports in library.imports.iter_mut().skip(1) {
            let first = imports.iter_mut().filter(|file| **file == 0);
            first.for_each(|file| *file = twin);
        }
        // One that does not import it finds the first of its name, which
        // it is.
        for file in others {
            library.imports[file].push(twin);
        }
    }
    let literals = found.iter().filter_map(|one| {
        let literal = one.literal.clone()?;
        Some((one.param.id.as_str(), literal))
    });
    let literals: BTreeMap<&str, Expr> = literals.collect();
    let own = |expr: &Expr| match expr {
        Expr::Name(name) => literals.get(name.as_str()).cloned(),
        _ => None,
    };
    // An enum is looked for from the type that writes its name, and a type
    // inside may have one of that name: a value of it stays asked of the
    // first type.
    let of_root = |expr: &Expr| match expr {
        Expr::Member(base, name) if matches!(&**base, Expr::Name(root) if root == "_root") => {
            let literal = literals.get(name.as_str());
            literal
                .filter(|one| !matches!(one, Expr::EnumLit { .. }))
                .cloned()
        }
        _ => None,
    };
    let values = found.iter().map(|one| held(&one.value)).collect();
    let first = &mut library.roots[0];
    let mut todo: Vec<&mut Type> = first.types.iter_mut().collect();
    while let Some(ty) = todo.pop() {
        each(ty, &mut |expr| expr.put(&of_root));
        todo.extend(&mut ty.types);
    }
    each(first, &mut |expr| {
        expr.put(&|expr| own(expr).or_else(|| of_root(expr)))
    });
    each(&mut again, &mut |expr| expr.put(&of_root));
    first.params.clear();
    first
        .instances
        .extend(found.into_iter().map(|one| Instance {
            id: one.param.id.clone(),
            body: InstanceBody::Value {
                value: one.value,
                enum_name: one.param.enum_name.clone(),
                cond: None,
                evidence: None,
            },
        }));
    Given {
        library: Cow::Owned(library),
        again: Some(again),
        values,
    }
}

/// What a constant is worth. An array is one of bytes ([`one`]).
fn held(constant: &Expr) -> expr::Value {
    match constant {
        Expr::Int(value) => expr::Value::Int(*value),
        Expr::Float(value) => expr::Value::Float(*value),
        Expr::Bool(value) => expr::Value::Bool(*value),
        Expr::Str(value) => expr::Value::Str(value.clone()),
        Expr::Array(items) => {
            let byte = |item: &Expr| match item {
                Expr::Int(byte) => *byte as u8,
                _ => unreachable!("bytes are written as numbers"),
            };
            expr::Value::Bytes(items.iter().map(byte).collect())
        }
        _ => unreachable!("nothing else is given"),
    }
}

/// Goes through the expressions that a type itself writes, those that
/// Kaitai's grammar has, and what chooses the codec of a layer: not those
/// of the types inside it. An expression of text, of a setting, of a
/// relation or of a composite is left as it is, and finds the computed
/// instance.
pub(super) fn each(ty: &mut Type, on: &mut dyn FnMut(&mut Expr)) {
    each_placed(ty, &mut |_, expr| on(expr));
}

/// The same, each with the place of the field that writes it: nothing for
/// what an instance or the type itself does.
pub(super) fn each_placed(ty: &mut Type, on: &mut dyn FnMut(Option<usize>, &mut Expr)) {
    let own = &mut |expr: &mut Expr| on(None, expr);
    if let Some(Endian::Switch(choice)) = &mut ty.endian {
        own(&mut choice.on);
        let keys = choice.cases.iter_mut();
        keys.filter_map(|(key, _)| key.as_mut()).for_each(&mut *own);
    }
    for (place, attr) in ty.seq.iter_mut().enumerate() {
        each_of(attr, &mut |expr| on(Some(place), expr));
    }
    let own = &mut |expr: &mut Expr| on(None, expr);
    for instance in &mut ty.instances {
        match &mut instance.body {
            InstanceBody::Value { value, cond, .. } => {
                own(value);
                cond.iter_mut().for_each(&mut *own);
            }
            InstanceBody::Read { pos, io, attr } => {
                pos.iter_mut().chain(io).for_each(&mut *own);
                each_of(attr, own);
            }
        }
    }
}

/// Goes through the expressions of a field.
pub(super) fn each_of(attr: &mut Attr, on: &mut dyn FnMut(&mut Expr)) {
    let mut todo = vec![&mut attr.what];
    while let Some(what) = todo.pop() {
        match what {
            What::User { args, .. } => args.iter_mut().for_each(&mut *on),
            What::Switch(choice) => {
                on(&mut choice.on);
                for (key, what) in &mut choice.cases {
                    key.iter_mut().for_each(&mut *on);
                    todo.push(what);
                }
            }
            _ => {}
        }
    }
    if let Some(Extent::Sized {
        size: Size::Bytes(size),
        ..
    }) = &mut attr.extent
    {
        on(size);
    }
    match &mut attr.process {
        Some(Process::Xor(by) | Process::Rol(by) | Process::Ror(by)) => on(by),
        Some(Process::Custom { args, .. }) => args.iter_mut().for_each(&mut *on),
        Some(Process::Zlib) | None => {}
    }
    if let Some(valid) = &mut attr.valid {
        let one = [
            &mut valid.eq,
            &mut valid.min,
            &mut valid.max,
            &mut valid.expr,
        ];
        one.into_iter().flatten().for_each(&mut *on);
        valid.any_of.iter_mut().for_each(&mut *on);
    }
    if let Some(Repeat::Times(by) | Repeat::Until(by)) = &mut attr.repeat {
        on(by);
    }
    attr.cond
        .iter_mut()
        .chain(&mut attr.parent)
        .for_each(&mut *on);
    attr.codec_choices_mut()
        .flat_map(Switch::exprs_mut)
        .for_each(&mut *on);
    if let Some(joined) = &mut attr.joined {
        [&mut joined.of, &mut joined.each]
            .into_iter()
            .chain(&mut joined.cond)
            .for_each(on);
    }
}

/// What a parameter takes from outside.
enum Takes {
    Integer { min: i128, max: i128 },
    Float { bytes: usize },
    Bool,
    Text,
    Bytes,
}

/// What nothing outside a file can give, when a parameter is that.
fn whole(param: &Param) -> Option<&'static str> {
    match param.ty.as_ref()? {
        ValueType::User(_) | ValueType::Struct => Some("a structure"),
        ValueType::Io => Some("a stream"),
        ValueType::Array(_) => Some("an array"),
        ValueType::Any => Some("a value of any type"),
        _ => None,
    }
}

/// What a parameter takes, that is not [`whole`].
fn takes_of(param: &Param) -> Takes {
    let unsigned = |bits: u32| Takes::Integer {
        min: 0,
        max: (1 << bits) - 1,
    };
    match &param.ty {
        Some(ValueType::Number(number)) => {
            let (kind, bytes) = match *number {
                Number::Exact(prim) => (prim.kind(), prim.size()),
                Number::Default { kind, bytes } => (kind, bytes),
            };
            let bits = 8 * bytes as u32;
            match kind {
                Kind::Unsigned => unsigned(bits),
                Kind::Signed => Takes::Integer {
                    min: -(1 << (bits - 1)),
                    max: (1 << (bits - 1)) - 1,
                },
                Kind::Float => Takes::Float { bytes },
            }
        }
        // One bit is a condition, unless an enum names its values.
        Some(ValueType::Bits(1)) if param.enum_name.is_none() => Takes::Bool,
        Some(ValueType::Bits(width)) => unsigned(u32::from(*width)),
        Some(ValueType::Bool) => Takes::Bool,
        Some(ValueType::Str) => Takes::Text,
        _ => Takes::Bytes,
    }
}

/// What a parameter takes, in words.
fn takes(param: &Param) -> String {
    let ty = declared(param);
    match (takes_of(param), &param.enum_name) {
        (Takes::Integer { min, max }, Some(path)) => {
            let path = path.join("::");
            format!("a name of {path} or a number from {min} to {max} ({ty})")
        }
        (Takes::Integer { min, max }, None) => format!("a number from {min} to {max} ({ty})"),
        (Takes::Float { .. }, _) => format!("a number ({ty})"),
        (Takes::Bool, _) => format!("true or false ({ty})"),
        (Takes::Text, _) => format!("a string ({ty})"),
        (Takes::Bytes, _) => format!("bytes in hexadecimal ({ty})"),
    }
}

/// The type of a parameter as a description declares it.
fn declared(param: &Param) -> String {
    name_of(param.ty.as_ref())
}

/// The name of a type of values, as a description writes it.
pub(super) fn name_of(mut ty: Option<&ValueType>) -> String {
    let mut arrays = 0;
    while let Some(ValueType::Array(of)) = ty {
        (ty, arrays) = (Some(&**of), arrays + 1);
    }
    let name = match ty {
        Some(ValueType::Number(Number::Exact(prim))) => prim.name().into(),
        Some(ValueType::Number(Number::Default { kind, bytes })) => {
            let kind = match kind {
                Kind::Unsigned => "u",
                Kind::Signed => "s",
                Kind::Float => "f",
            };
            format!("{kind}{bytes}")
        }
        Some(ValueType::Bits(width)) => format!("b{width}"),
        Some(ValueType::Bool) => "bool".into(),
        Some(ValueType::Str) => "str".into(),
        Some(ValueType::Struct) => "struct".into(),
        Some(ValueType::Io) => "io".into(),
        Some(ValueType::Any) => "any".into(),
        Some(ValueType::User(path)) => path.join("::"),
        Some(ValueType::Bytes) | None => "bytes".into(),
        Some(ValueType::Array(_)) => unreachable!("taken apart above"),
    };
    name + &"[]".repeat(arrays)
}

/// Bytes written in hexadecimal: two digits for each, in either case, and
/// nothing between them.
fn from_hex(text: &str) -> Option<Vec<u8>> {
    let digit = |digit: &u8| char::from(*digit).to_digit(16);
    let pairs = text.as_bytes().chunks(2);
    let byte = |pair: &[u8]| match pair {
        [high, low] => Some((digit(high)? * 16 + digit(low)?) as u8),
        _ => None,
    };
    pairs.map(byte).collect()
}
