//! From a `.ksy` description to the structure language of `trame-core`.
//!
//! The importer is strict: a key it does not know, a value of the wrong
//! shape or an expression it cannot read is an error that names the
//! construct and the line, never something skipped in silence. Four kinds
//! of keys carry no structure and are passed over: documentation (`doc`,
//! `doc-ref`), the descriptive entries of `meta`, the keys that start with
//! `-`, which Kaitai's own tools ignore, and those that its compiler takes
//! and makes nothing of where they stand, such as `consume` with no
//! terminator. Four keys that start with `-` are read. On a field,
//! `-relation` says what its value is worth ([`crate::relations`]),
//! `-layers` what its bytes are decoded by ([`crate::layers`]), and
//! `-opaque` that nothing explains them ([`crate::ours`]). On an instance,
//! `-join` says which elements hold the bytes that it reads
//! ([`crate::joins`]). One of them where it is not read is refused, and so
//! is one that is nearly one of them.
//!
//! Names are not resolved here: a type or an enum that is used is kept as
//! the path that was written.

use std::fmt;

use trame_core::expr::{self, Expr, MAX_DEPTH};
use trame_core::model::{
    Attr, Endian, Enum, Extent, Instance, InstanceBody, Number, Param, Path, Process, Repeat, Size,
    Switch, Terminator, Type, Valid, ValueType, What,
};
use trame_core::prim::{Kind, Order, Prim};

use crate::joins;
use crate::layers;
use crate::ours;
use crate::relations;
use crate::scalar::{self, Plain};
use crate::yaml::{self, Scalar, Yaml, YamlError};

/// Why a description was not imported.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImportError {
    /// Line in the source, starting at 1; 0 when it is not known.
    pub line: usize,
    /// The construct at fault, named `group/label` as in the census.
    pub construct: String,
    pub msg: String,
}

impl fmt::Display for ImportError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "line {}: {}: {}", self.line, self.construct, self.msg)
    }
}

impl std::error::Error for ImportError {}

pub(crate) type Res<T> = Result<T, ImportError>;

pub(crate) fn refuse<T>(at: &Yaml, construct: impl Into<String>, msg: impl Into<String>) -> Res<T> {
    Err(ImportError {
        line: at.line(),
        construct: construct.into(),
        msg: msg.into(),
    })
}

/// Imports the description in `src`: its root type, with the types nested
/// in it.
pub fn import(src: &str) -> Res<Type> {
    import_read(&yaml::load(src)?)
}

impl From<YamlError> for ImportError {
    fn from(error: YamlError) -> ImportError {
        ImportError {
            line: error.line,
            construct: "yaml/not a readable document".into(),
            msg: error.msg,
        }
    }
}

/// Imports a description of which the text was read already.
pub fn import_read(doc: &Yaml) -> Res<Type> {
    let id = doc.get("meta").and_then(|meta| meta.get("id"));
    let Some(id) = id.and_then(Yaml::word) else {
        return refuse(doc, "meta/no id", "a description names itself in meta.id");
    };
    spec(doc, id)
}

/// The most bytes that the value switched on, as it is stored, may take in
/// the cases of one choice, which may name it `_on` many times.
pub const MAX_ON_BYTES: usize = 1 << 16;

/// Keys of `meta` that describe and do not structure.
const DESCRIPTIVE: [&str; 8] = [
    "title",
    "application",
    "file-extension",
    "xref",
    "license",
    "ks-version",
    "tags",
    "ks-debug",
];

/// Whether a key is a note, passed over wherever it stands, but for one
/// that is trame's own ([`ours::passed`]).
fn note(key: &str) -> bool {
    key.starts_with('-')
}

/// Whether a key documents what has some documentation: a type, a field, a
/// parameter, a value of an enum. `meta` and a choice have none.
fn document(key: &str) -> bool {
    key == "doc" || key == "doc-ref"
}

/// What a scalar is, and its text: what stands between quotes is a text.
fn kind(scalar: &Scalar) -> (Plain, &str) {
    let kind = match scalar.plain {
        true => scalar::plain(&scalar.text),
        false => Plain::Text,
    };
    (kind, &scalar.text)
}

/// The text of a key. A key that is not a scalar is refused.
pub(crate) fn key_text<'a>(key: &'a Yaml, level: &str) -> Res<&'a str> {
    match key.word() {
        Some(text) => Ok(text),
        None => refuse(key, format!("{level}/key"), "a key is a scalar"),
    }
}

/// The text of a scalar. Nothing at all is no text.
pub(crate) fn text<'a>(value: &'a Yaml, construct: &str) -> Res<&'a str> {
    match (value.scalar().map(kind), value.word()) {
        (Some((Plain::Null, _)), _) => refuse(value, construct, "nothing is written"),
        (_, Some(text)) => Ok(text),
        (_, None) => refuse(value, construct, "a scalar is expected"),
    }
}

/// `true` or `false`, or another word that is one in YAML 1.1: that is the
/// YAML of a description. Between quotes, it is a text and no boolean.
pub(crate) fn yaml_boolean(value: &Yaml) -> Option<bool> {
    match value.scalar().map(kind)? {
        (Plain::Bool(value), _) => Some(value),
        _ => None,
    }
}

fn boolean(value: &Yaml, construct: &str) -> Res<bool> {
    let written = text(value, construct)?;
    match yaml_boolean(value) {
        Some(word) => Ok(word),
        None => refuse(
            value,
            construct,
            format!("`{written}` is not true or false"),
        ),
    }
}

/// An expression written as a scalar. A number is the one that YAML reads,
/// which has more ways to write one than an expression: `010` is eight, and
/// `.5` is a half. So has a boolean: `yes` is true.
pub(crate) fn expression(value: &Yaml, construct: &str) -> Res<Expr> {
    let source = text(value, construct)?;
    let float = |text: &str| text.replace('_', "").parse().ok();
    match value.scalar().map(kind) {
        Some((Plain::Bool(value), _)) => Ok(Expr::Bool(value)),
        Some((Plain::Int(number), _)) => Ok(Expr::Int(number)),
        Some((Plain::Float, text)) if let Some(number) = float(text) => Ok(Expr::Float(number)),
        _ => parsed(value, source, construct),
    }
}

fn parsed(at: &Yaml, source: &str, construct: &str) -> Res<Expr> {
    expr::parse(source).or_else(|error| refuse(at, construct, format!("`{source}`: {error}")))
}

/// An integer written as a literal, with a sign or not: the parser of
/// expressions gives a negative literal as one integer.
pub(crate) fn integer(value: &Yaml, construct: &str) -> Res<i128> {
    match expression(value, construct)? {
        Expr::Int(int) => Ok(int),
        _ => refuse(value, construct, "an integer is expected"),
    }
}

pub(crate) fn byte(value: &Yaml, construct: &str) -> Res<u8> {
    let int = integer(value, construct)?;
    u8::try_from(int).or_else(|_| refuse(value, construct, format!("{int} is not a byte")))
}

/// `a::b` as a path.
fn path(at: &Yaml, name: &str, construct: &str) -> Res<Path> {
    let parts: Vec<String> = name.split("::").map(str::to_string).collect();
    let word = |part: &String| {
        let mut chars = part.chars();
        chars
            .next()
            .is_some_and(|c| c.is_ascii_lowercase() || c == '_')
            && chars.all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_')
    };
    match parts.iter().all(word) {
        true => Ok(parts),
        false => refuse(at, construct, format!("`{name}` is not a name")),
    }
}

/// A type: the top level of a description, or an entry of `types`.
fn spec(node: &Yaml, id: &str) -> Res<Type> {
    if !matches!(node, Yaml::Map(_)) {
        return refuse(node, "type/not a mapping", "a type is a mapping");
    }
    let mut ty = Type {
        id: id.to_string(),
        ..Type::default()
    };
    for (key, value) in node.pairs() {
        match key_text(key, "type")? {
            "meta" => meta(value, &mut ty)?,
            "seq" => {
                let Yaml::Seq(attrs) = value else {
                    return refuse(value, "type/seq", "a sequence is expected");
                };
                for attr in attrs {
                    let (id, field) = field(attr, false)?;
                    ty.seq.push(Attr { id, ..field.attr });
                }
            }
            "instances" => {
                for (name, body) in mapping(value, "type/instances")? {
                    ty.instances.push(instance(name, body)?);
                }
            }
            "types" => {
                for (name, nested) in mapping(value, "type/types")? {
                    let id = key_text(name, "types")?;
                    path(name, id, "types/name")?;
                    ty.types.push(spec(nested, id)?);
                }
            }
            "enums" => {
                for (name, values) in mapping(value, "type/enums")? {
                    ty.enums.push(enumeration(name, values)?);
                }
            }
            "params" => {
                let Yaml::Seq(params) = value else {
                    return refuse(value, "type/params", "a sequence is expected");
                };
                for (index, param) in params.iter().enumerate() {
                    ty.params.push(parameter(param, index)?);
                }
            }
            // How a value of the type is shown: not structure.
            "to-string" => {}
            other if document(other) => {}
            other if note(other) => ours::passed(key, other)?,
            other => return refuse(key, format!("unknown key/type: {other}"), "not known"),
        }
    }
    Ok(ty)
}

pub(crate) fn mapping<'a>(value: &'a Yaml, construct: &str) -> Res<&'a [(Yaml, Yaml)]> {
    match value {
        Yaml::Map(pairs) => Ok(pairs),
        _ => refuse(value, construct, "a mapping is expected"),
    }
}

fn order(value: &Yaml, construct: &str) -> Res<Order> {
    match text(value, construct)? {
        "le" => Ok(Order::Little),
        "be" => Ok(Order::Big),
        other => refuse(value, construct, format!("`{other}` is not le or be")),
    }
}

fn meta(node: &Yaml, ty: &mut Type) -> Res<()> {
    for (key, value) in mapping(node, "meta/not a mapping")? {
        match key_text(key, "meta")? {
            "endian" if value.scalar().is_some() => {
                ty.endian = Some(Endian::Fixed(order(value, "meta/endian")?));
            }
            "endian" => {
                let construct = "meta/endian: switch-on";
                let case = |case: &Yaml| order(case, construct);
                let switch = switch(value, construct, case, |_| &mut [])?;
                ty.endian = Some(Endian::Switch(switch));
            }
            "bit-endian" => ty.bit_endian = Some(order(value, "meta/bit-endian")?),
            "encoding" => ty.encoding = Some(text(value, "meta/encoding")?.to_string()),
            "imports" => {
                let imports = match value {
                    Yaml::Seq(imports) => &imports[..],
                    Yaml::Scalar(_) => std::slice::from_ref(value),
                    Yaml::Map(_) => {
                        return refuse(value, "meta/imports", "a sequence is expected");
                    }
                };
                for import in imports {
                    ty.imports.push(text(import, "meta/import")?.to_string());
                }
            }
            // Types that are used and defined nowhere are then allowed:
            // names are not resolved here.
            "ks-opaque-types" => ty.opaque_types = boolean(value, "meta/ks-opaque-types")?,
            // Whether a structure that has a size reads a part of the bytes
            // around it or a copy of that part: it reads the same.
            "ks-zero-copy-substream" => drop(boolean(value, "meta/ks-zero-copy-substream")?),
            // The root takes its name from here. A nested type has it from
            // its key, whatever this says.
            "id" => drop(path(value, text(value, "meta/id")?, "meta/id")?),
            other if DESCRIPTIVE.contains(&other) => {}
            other if note(other) => ours::passed(key, other)?,
            other => return refuse(key, format!("unknown key/meta: {other}"), "not known"),
        }
    }
    Ok(())
}

/// `{switch-on: expr, cases: {key: value}}`. `exprs` are the expressions of
/// what a case says: `_on` is the value switched on there and in the keys.
pub(crate) fn switch<T>(
    node: &Yaml,
    construct: &str,
    case: impl Fn(&Yaml) -> Res<T>,
    exprs: impl Fn(&mut T) -> &mut [Expr],
) -> Res<Switch<T>> {
    let (mut on, mut cases) = (None, Vec::new());
    for (key, value) in mapping(node, construct)? {
        match key_text(key, "switch")? {
            "switch-on" => on = Some(expression(value, "switch/switch-on")?),
            "cases" => {
                for (key, value) in mapping(value, "switch/cases")? {
                    let key = match key.text() {
                        Some("_") => None,
                        _ => Some(expression(key, "switch/case")?),
                    };
                    cases.push((key, case(value)?));
                }
            }
            other if note(other) => ours::passed(key, other)?,
            other => return refuse(key, format!("unknown key/switch: {other}"), "not known"),
        }
    }
    let Some(on) = on else {
        return refuse(node, construct, "no switch-on");
    };
    let mut left = MAX_ON_BYTES;
    for (key, case) in &mut cases {
        for expr in key.iter_mut().chain(exprs(case)) {
            put_on(node, expr, &on, &mut left)?;
        }
    }
    Ok(Switch { on, cases })
}

/// Puts the value switched on where an expression names it, `_on`, as long
/// as there are bytes `left` for it.
fn put_on(at: &Yaml, expr: &mut Expr, on: &Expr, left: &mut usize) -> Res<()> {
    let is_on = |expr: &Expr| matches!(expr, Expr::Name(name) if name == "_on");
    let named = every(expr).filter(|(part, _)| is_on(part)).count();
    if named == 0 {
        return Ok(());
    }
    let added = named.saturating_mul(on.to_string().len());
    let Some(rest) = left.checked_sub(added) else {
        let msg = format!("the cases name `_on` for more than {MAX_ON_BYTES} bytes of it");
        return refuse(at, "switch/_on", msg);
    };
    *left = rest;
    expr.put(&|part| is_on(part).then(|| on.clone()));
    match every(expr).all(|(_, depth)| depth <= MAX_DEPTH) {
        true => Ok(()),
        false => refuse(at, "switch/_on", "the expression is nested too deep"),
    }
}

/// Every part of an expression, itself first, and how deep each is.
fn every(expr: &Expr) -> impl Iterator<Item = (&Expr, usize)> {
    let mut left = vec![(expr, 1)];
    std::iter::from_fn(move || {
        let (part, depth) = left.pop()?;
        left.extend(part.parts().into_iter().map(|inner| (inner, depth + 1)));
        Some((part, depth))
    })
}

/// Splits `name(args)` into the name and what is between the parentheses.
fn split_args(text: &str) -> (&str, Option<&str>) {
    let text = text.trim();
    match text.split_once('(') {
        Some((name, rest)) if rest.ends_with(')') => (name.trim(), Some(&rest[..rest.len() - 1])),
        _ => (text, None),
    }
}

/// What stands between the parentheses of `name(args)`, when there are some:
/// a value at least.
fn arguments(at: &Yaml, args: Option<&str>, construct: &str) -> Res<Vec<Expr>> {
    let Some(args) = args else {
        return Ok(Vec::new());
    };
    if args.trim().is_empty() {
        return refuse(at, construct, "nothing is between the parentheses");
    }
    match parsed(at, &format!("[{args}]"), construct)? {
        Expr::Array(items) => Ok(items),
        _ => refuse(at, construct, "arguments are expected"),
    }
}

/// A name with `le` or `be` at its end, as the name and the order.
fn ordered(name: &str) -> (&str, Option<Order>) {
    let cut = name.len().checked_sub(2);
    match cut.and_then(|at| name.split_at_checked(at)) {
        Some((base, "le")) => (base, Some(Order::Little)),
        Some((base, "be")) => (base, Some(Order::Big)),
        _ => (name, None),
    }
}

/// A number by its name: `u4`, `s2be`, `f8le`.
fn number(name: &str) -> Option<Number> {
    if let Some(prim) = Prim::from_name(name) {
        return Some(Number::Exact(prim));
    }
    let (kind, bytes) = match name {
        "u2" | "u4" | "u8" => (Kind::Unsigned, &name[1..]),
        "s2" | "s4" | "s8" => (Kind::Signed, &name[1..]),
        "f4" | "f8" => (Kind::Float, &name[1..]),
        _ => return None,
    };
    let bytes = bytes.parse().ok()?;
    Some(Number::Default { kind, bytes })
}

/// The width of a bit field by its name without its order: `b1` to `b64`.
fn bits(base: &str) -> Option<u8> {
    let digits = base.strip_prefix('b')?;
    let plain = !digits.starts_with('0') && digits.bytes().all(|digit| digit.is_ascii_digit());
    let width: u8 = digits.parse().ok().filter(|_| plain)?;
    (1..=64).contains(&width).then_some(width)
}

/// What a type name stands for where something is read.
fn named(at: &Yaml, written: &str) -> Res<What> {
    let (name, args) = split_args(written);
    let (base, bit_order) = ordered(name);
    let what = if let Some(number) = number(name) {
        What::Number(number)
    } else if let Some(width) = bits(base) {
        What::Bits {
            width,
            order: bit_order,
        }
    } else if name == "str" || name == "strz" {
        What::Str {
            encoding: None,
            zero_ended: name == "strz",
        }
    } else {
        // A `::` before the name changes nothing here, as it does in an
        // expression: the type is looked for from where it is named.
        let name = name.strip_prefix("::").unwrap_or(name);
        return Ok(What::User {
            path: path(at, name, "type/name")?,
            args: arguments(at, args, "type/arguments")?,
        });
    };
    match args {
        None => Ok(what),
        Some(_) => refuse(at, "type/arguments", format!("`{name}` takes none")),
    }
}

/// A `type:` value: a name, or a switch between names.
fn type_ref(value: &Yaml) -> Res<What> {
    if value.scalar().is_some() {
        return named(value, text(value, "attr/type")?);
    }
    let case = |case: &Yaml| named(case, text(case, "switch/case type")?);
    fn args(case: &mut What) -> &mut [Expr] {
        match case {
            What::User { args, .. } => args,
            _ => &mut [],
        }
    }
    let switch = switch(value, "type/switch-on", case, args)?;
    Ok(What::Switch(switch))
}

/// The type of a parameter.
fn value_type(at: &Yaml, written: &str) -> Res<ValueType> {
    if let Some(item) = written.strip_suffix("[]") {
        return Ok(ValueType::Array(Box::new(value_type(at, item)?)));
    }
    let (base, _) = ordered(written);
    Ok(match written {
        "bool" => ValueType::Bool,
        "str" => ValueType::Str,
        "bytes" => ValueType::Bytes,
        "struct" => ValueType::Struct,
        "io" => ValueType::Io,
        "any" => ValueType::Any,
        _ => match (number(written), bits(base)) {
            (Some(number), _) => ValueType::Number(number),
            (None, Some(width)) => ValueType::Bits(width),
            (None, None) => ValueType::User(path(at, written, "param/type")?),
        },
    })
}

/// Whether a parameter is an integer: one bit is a boolean.
fn is_integer(ty: &ValueType) -> bool {
    match ty {
        ValueType::Number(number) => !is_float(number),
        ValueType::Bits(width) => *width > 1,
        _ => false,
    }
}

fn is_float(number: &Number) -> bool {
    match number {
        Number::Exact(prim) => prim.kind() == Kind::Float,
        Number::Default { kind, .. } => *kind == Kind::Float,
    }
}

/// A parameter. One with no name is given like the others, and nothing can
/// name it: it is called by its place, as a field is.
fn parameter(node: &Yaml, index: usize) -> Res<Param> {
    let (mut id, mut ty, mut enum_name) = (None, None, None);
    for (key, value) in mapping(node, "param/not a mapping")? {
        match key_text(key, "param")? {
            "id" => id = Some(text(value, "param/id")?.to_string()),
            "type" => ty = Some(value_type(value, text(value, "param/type")?)?),
            "enum" => enum_name = Some(path(value, text(value, "param/enum")?, "param/enum")?),
            other if document(other) => {}
            other if note(other) => ours::passed(key, other)?,
            other => return refuse(key, format!("unknown key/param: {other}"), "not known"),
        }
    }
    if enum_name.is_some() && !ty.as_ref().is_some_and(is_integer) {
        return refuse(node, "param/enum", "an enum names integers");
    }
    let id = id.unwrap_or_else(|| format!("_unnamed{index}"));
    Ok(Param { id, ty, enum_name })
}

fn enumeration(name: &Yaml, values: &Yaml) -> Res<Enum> {
    let id = key_text(name, "enums")?.to_string();
    path(name, &id, "enums/name")?;
    let mut named = Vec::new();
    for (key, value) in mapping(values, "enum/not a mapping")? {
        let int = integer(key, "enum/value")?;
        for (key, _) in value.pairs() {
            if let Some(name) = key.text().filter(|name| note(name)) {
                ours::passed(key, name)?;
            }
        }
        let value = value.get("id").unwrap_or(value);
        named.push((int, text(value, "enum/label")?.to_string()));
    }
    Ok(Enum { id, values: named })
}

/// `contents`: a string, or a sequence of bytes and strings. A byte below
/// zero is the one that a signed byte of that value is. In a sequence, a
/// string that is a number and nothing else is that byte, quotes or not:
/// `"65"` is `A`, and so is `"0x41"`.
fn contents(value: &Yaml) -> Res<Vec<u8>> {
    let byte = |item: &Yaml, number: i128| match number {
        -128..=255 => Ok(number as u8),
        _ => refuse(item, "attr/contents", format!("{number} is not a byte")),
    };
    let piece = |item: &Yaml, out: &mut Vec<u8>| -> Res<()> {
        match item.scalar().map(kind) {
            Some((Plain::Int(number), _)) => out.push(byte(item, number)?),
            Some((Plain::Text, text)) => match number_in_text(text) {
                Some(number) => out.push(byte(item, number)?),
                None => out.extend_from_slice(text.as_bytes()),
            },
            _ => return refuse(item, "attr/contents", "a byte or a string is expected"),
        }
        Ok(())
    };
    let mut out = Vec::new();
    match value {
        Yaml::Seq(items) => items.iter().try_for_each(|item| piece(item, &mut out))?,
        _ => match value.scalar().map(kind) {
            Some((Plain::Text, text)) => out.extend_from_slice(text.as_bytes()),
            _ => return refuse(value, "attr/contents", "a string or a sequence is expected"),
        },
    }
    Ok(out)
}

/// The number that a string of `contents` is: digits in base ten with a
/// minus or not, or in base sixteen after `0x`, and nothing else. One too
/// large to be told is the largest there is.
fn number_in_text(text: &str) -> Option<i128> {
    let (radix, digits) = match text.strip_prefix("0x") {
        Some(digits) => (16, digits),
        None => (10, text.strip_prefix('-').unwrap_or(text)),
    };
    let is_one = !digits.is_empty() && digits.chars().all(|digit| digit.is_digit(radix));
    let number = i128::from_str_radix(digits, radix).unwrap_or(i128::MAX);
    is_one.then(|| {
        if text.starts_with('-') {
            -number
        } else {
            number
        }
    })
}

/// `valid`: the value itself, or one way to say what it must be. Kaitai
/// checks one, so two together are refused, but for a least and a greatest.
fn valid(at: &Yaml, value: &Yaml) -> Res<Valid> {
    if value.scalar().is_some() {
        return Ok(Valid {
            eq: Some(expression(value, "valid/eq")?),
            ..Valid::default()
        });
    }
    let mut valid = Valid::default();
    let mut first = None;
    for (key, value) in mapping(value, "valid/not a mapping")? {
        let name = key_text(key, "valid")?;
        match name {
            "eq" => valid.eq = Some(expression(value, "valid/eq")?),
            "min" => valid.min = Some(expression(value, "valid/min")?),
            "max" => valid.max = Some(expression(value, "valid/max")?),
            "expr" => valid.expr = Some(expression(value, "valid/expr")?),
            "in-enum" => valid.in_enum = boolean(value, "valid/in-enum")?,
            "any-of" => {
                let Yaml::Seq(items) = value else {
                    return refuse(value, "valid/any-of", "a sequence is expected");
                };
                for item in items {
                    valid.any_of.push(expression(item, "valid/any-of")?);
                }
            }
            other if note(other) => {
                ours::passed(key, other)?;
                continue;
            }
            other => return refuse(key, format!("unknown key/valid: {other}"), "not known"),
        }
        let way = match name {
            "min" | "max" => "min or max",
            other => other,
        };
        let first = *first.get_or_insert(way);
        if first != way {
            let msg = format!("{first} and {way} together");
            return refuse(key, "valid/several ways", msg);
        }
    }
    match first {
        Some(_) => Ok(valid),
        None => refuse(at, "valid/empty", "nothing says what the value must be"),
    }
}

/// `process`: one of the four that Kaitai has, written with what it takes,
/// or a function that is given from outside. Any other way to write one of
/// the four, such as `xor` alone or `zlib(1)`, is a function of that name.
fn process(value: &Yaml) -> Res<Process> {
    let written = text(value, "attr/process")?;
    let (name, args) = match written.split_once('(') {
        Some((name, rest)) if let Some(args) = rest.strip_suffix(')') => (name, Some(args)),
        _ => (written, None),
    };
    let letter = |c: char| c.is_ascii_lowercase();
    let inside = |c: char| letter(c) || c.is_ascii_digit() || c == '_' || c == '.';
    if !name.starts_with(letter) || !name.chars().all(inside) {
        return refuse(value, "process/name", format!("`{name}` is not a name"));
    }
    // A comma may stand after the last argument of a type, and not here.
    if args.is_some_and(|args| args.trim_end().ends_with(',')) {
        return refuse(
            value,
            "process/arguments",
            "nothing is after the last comma",
        );
    }
    let args = arguments(value, args, "process/arguments")?;
    let makes: Option<fn(Expr) -> Process> = match name {
        "xor" => Some(Process::Xor),
        "rol" => Some(Process::Rol),
        "ror" => Some(Process::Ror),
        _ => None,
    };
    let count = args.len();
    match (makes, <[Expr; 1]>::try_from(args)) {
        (Some(make), Ok([arg])) => Ok(make(arg)),
        (Some(_), Err(args)) if !args.is_empty() => refuse(
            value,
            format!("process/{name}"),
            format!("{count} arguments where one is expected"),
        ),
        (_, Err(args)) if name == "zlib" && args.is_empty() => Ok(Process::Zlib),
        (_, args) => Ok(Process::Custom {
            name: name.to_string(),
            args: args.map_or_else(|args| args, Vec::from),
        }),
    }
}

/// A field as it is written, in `seq` or as an instance that is read: the
/// attribute and what only such an instance may say.
struct Field {
    attr: Attr,
    pos: Option<Expr>,
    io: Option<Expr>,
}

/// What the keys of a field say before they are put together.
#[derive(Default)]
struct Raw {
    id: Option<String>,
    contents: Option<Vec<u8>>,
    ty: Option<What>,
    size: Option<Expr>,
    size_eos: bool,
    terminator: Option<u8>,
    include: Option<bool>,
    consume: Option<bool>,
    eos_error: Option<bool>,
    pad_right: Option<u8>,
    encoding: Option<String>,
    repeat: Option<String>,
    repeat_expr: Option<Expr>,
    repeat_until: Option<Expr>,
    opaque: bool,
}

fn field(node: &Yaml, instance: bool) -> Res<(Option<String>, Field)> {
    let mut raw = Raw::default();
    let mut field = Field {
        attr: Attr {
            id: None,
            what: What::Bytes,
            extent: None,
            process: None,
            enum_name: None,
            valid: None,
            repeat: None,
            cond: None,
            parent: None,
            relation: None,
            layers: Vec::new(),
            joined: None,
            means: None,
            evidence: None,
        },
        pos: None,
        io: None,
    };
    for (key, value) in mapping(node, "attr/not a mapping")? {
        let attr = &mut field.attr;
        match key_text(key, "attribute")? {
            // An instance has its name from its key, whatever this says.
            "id" if instance => drop(text(value, "attr/id")?),
            "id" => raw.id = Some(text(value, "attr/id")?.to_string()),
            "contents" => raw.contents = Some(contents(value)?),
            "type" => raw.ty = Some(type_ref(value)?),
            "size" => raw.size = Some(expression(value, "attr/size")?),
            "size-eos" => raw.size_eos = boolean(value, "attr/size-eos")?,
            "terminator" => raw.terminator = Some(byte(value, "attr/terminator")?),
            "include" => raw.include = Some(boolean(value, "attr/include")?),
            "consume" => raw.consume = Some(boolean(value, "attr/consume")?),
            "eos-error" => raw.eos_error = Some(boolean(value, "attr/eos-error")?),
            "pad-right" => raw.pad_right = Some(byte(value, "attr/pad-right")?),
            "encoding" => raw.encoding = Some(text(value, "attr/encoding")?.to_string()),
            "repeat" => raw.repeat = Some(text(value, "attr/repeat")?.to_string()),
            "repeat-expr" => raw.repeat_expr = Some(expression(value, "attr/repeat-expr")?),
            "repeat-until" => raw.repeat_until = Some(expression(value, "attr/repeat-until")?),
            "process" => attr.process = Some(process(value)?),
            "enum" => {
                attr.enum_name = Some(path(value, text(value, "attr/enum")?, "attr/enum")?);
            }
            "valid" => attr.valid = Some(valid(key, value)?),
            "if" => attr.cond = Some(expression(value, "attr/if")?),
            "parent" => attr.parent = Some(expression(value, "attr/parent")?),
            "pos" if instance => field.pos = Some(expression(value, "attr/pos")?),
            "io" if instance => field.io = Some(expression(value, "attr/io")?),
            relations::KEY => attr.relation = Some(relations::relation(value)?),
            layers::KEY => attr.layers = layers::layers(key, value)?,
            joins::KEY if instance => attr.joined = Some(joins::joined(key, value)?),
            ours::OPAQUE => raw.opaque = boolean(value, "opaque/not a truth")?,
            other if document(other) => {}
            other if note(other) => ours::passed(key, other)?,
            other => {
                return refuse(key, format!("unknown key/attribute: {other}"), "not known");
            }
        }
    }
    let id = raw.id.take();
    assemble(node, raw, &mut field.attr)?;
    if field.attr.joined.is_some() {
        if field.io.is_some() {
            let said = "what is read is in the bytes that are joined, and in no other stream";
            return refuse(node, "join/with io", said);
        }
        field.pos.get_or_insert(Expr::Int(0));
    }
    Ok((id, field))
}

/// Puts together what the keys of a field said, and refuses what they
/// cannot say together. A key that Kaitai takes and makes nothing of is
/// passed over: how `contents` would end or be padded, and what size it
/// would have, a terminator on a number, how a terminator is treated where
/// there is none, and padding where nothing has a size.
///
/// Under layers the size, the terminator and the padding are those of the
/// bytes in the file, whatever is read in what they decode to: `contents`, a
/// number and a string have them too, and a `strz` ends at a zero of what
/// comes out. So it is of bytes that are joined, which are all taken when
/// nothing says how many are.
fn assemble(node: &Yaml, raw: Raw, attr: &mut Attr) -> Res<()> {
    let layered = attr.is_layered();
    attr.repeat = match (raw.repeat.as_deref(), raw.repeat_expr, raw.repeat_until) {
        (None, None, None) => None,
        (Some("expr"), Some(count), None) => Some(Repeat::Times(count)),
        (Some("eos"), None, None) => Some(Repeat::ToEnd),
        (Some("until"), None, Some(until)) => Some(Repeat::Until(until)),
        _ => {
            return refuse(
                node,
                "attr/repeat",
                "repeat is expr with repeat-expr, eos, or until with repeat-until",
            );
        }
    };
    let mut what = match (raw.contents, raw.ty) {
        (Some(_), _) | (_, Some(_)) if raw.opaque => {
            let said = "what nothing explains has no type and no contents";
            return refuse(node, "opaque/with a type", said);
        }
        (Some(bytes), None) => What::Magic(bytes),
        (None, Some(ty)) => ty,
        (None, None) if raw.opaque => What::Opaque,
        (None, None) => What::Bytes,
        (Some(_), Some(_)) => {
            return refuse(node, "attr/contents", "contents has no type");
        }
    };
    if attr.valid.is_some() && matches!(what, What::Magic(_)) {
        return refuse(
            node,
            "attr/contents with valid",
            "contents is what is valid",
        );
    }
    let zero_ended = |what: &What| {
        matches!(
            what,
            What::Str {
                zero_ended: true,
                ..
            }
        )
    };
    let ends = match &what {
        What::Switch(switch) => switch.cases.iter().any(|(_, case)| zero_ended(case)),
        other => zero_ended(other),
    };
    let magic = matches!(what, What::Magic(_)) && !layered;
    let mut counted = None;
    if let (What::Magic(bytes), Some(_)) = (&what, &attr.process)
        && !(bytes.is_empty() || layered)
    {
        // As many bytes as are written, and compared once they are decoded:
        // a field that has the size and the value of these.
        let count = Expr::Int(bytes.len() as i128);
        let bytes = bytes.iter().map(|byte| Expr::Int(i128::from(*byte)));
        attr.valid = Some(Valid {
            eq: Some(Expr::Array(bytes.collect())),
            ..Valid::default()
        });
        counted = Some(Size::Bytes(count));
        what = What::Bytes;
    }
    let number = matches!(what, What::Number(_) | What::Bits { .. }) && !layered;
    // The three flags of a `strz` with no terminator written are kept on a
    // terminator of zero: the one that ends the string of itself, as wide
    // as its characters. With one written, it is that byte that ends the
    // string, as it does any other.
    if raw.terminator.is_some() && !layered {
        ended_as_written(&mut what);
    }
    let flags = [raw.include, raw.consume, raw.eos_error];
    if layered && ends && raw.terminator.is_none() && flags.iter().any(Option::is_some) {
        let said = "how a terminator is treated goes with one that is written, under layers or \
                    in joined bytes";
        return refuse(node, "layers/no terminator", said);
    }
    let terminator = match ends && flags.iter().any(Option::is_some) {
        _ if magic || number => None,
        true => raw.terminator.or(Some(0)),
        false => raw.terminator,
    };
    let terminator = terminator.map(|byte| Terminator {
        byte,
        include: raw.include.unwrap_or(false),
        consume: raw.consume.unwrap_or(true),
        eos_error: raw.eos_error.unwrap_or(true),
    });
    let size = match (raw.size, raw.size_eos) {
        _ if magic => counted,
        (Some(_), true) => return refuse(node, "attr/size", "size and size-eos together"),
        (Some(size), false) => Some(Size::Bytes(size)),
        (None, true) => Some(Size::ToEnd),
        (None, false) => None,
    };
    attr.extent = match (size, terminator) {
        (Some(size), terminator) => Some(Extent::Sized {
            size,
            terminator,
            pad_right: raw.pad_right.filter(|_| !magic),
        }),
        (None, _) if number && raw.pad_right.is_some() => {
            return refuse(node, "attr/pad-right", "padding goes with a size");
        }
        (None, terminator) => terminator.map(Extent::Terminated),
    };
    if let Some(written) = raw.encoding {
        // The types of a choice have the one of the description.
        let What::Str { encoding, .. } = &mut what else {
            return refuse(node, "attr/encoding", "an encoding goes with a string");
        };
        *encoding = Some(written);
    }
    attr.what = what;
    if attr.joined.is_some() && attr.extent.is_none() {
        if attr.repeat.is_some() {
            let said = "each would take all of the bytes that are joined: `size` says how many \
                        it takes, or one type reads them all";
            return refuse(node, "join/repeated with no size", said);
        }
        attr.extent = Some(Extent::Sized {
            size: Size::ToEnd,
            terminator: None,
            pad_right: raw.pad_right,
        });
    }
    if layered && attr.extent.is_none() {
        let said = "layers are over bytes that a size or a terminator ends";
        return refuse(node, "layers/with no size", said);
    }
    // What cannot delimit itself needs an extent, and what has a fixed width
    // takes none.
    let construct = match (&attr.what, &attr.extent) {
        (What::Bytes | What::Opaque, None) => "attr/bytes with no size",
        (
            What::Str {
                zero_ended: false, ..
            },
            None,
        ) => "attr/string with no size",
        (What::Number(_) | What::Bits { .. }, Some(_)) if !layered => "attr/size on a fixed width",
        // What decodes bytes, and what is given to a structure.
        (What::Str { .. } | What::Number(_) | What::Bits { .. }, _)
            if attr.process.is_some() && !layered =>
        {
            "attr/process"
        }
        (What::Str { .. } | What::Number(_) | What::Bits { .. }, _) if attr.parent.is_some() => {
            "attr/parent"
        }
        // Of anything else that is no integer it is said with the types, and
        // where.
        (What::Switch(_), _) if attr.enum_name.is_some() => "attr/enum",
        (what, None) if attr.process.is_some() && has_structure(what) => "process/with no size",
        _ => return Ok(()),
    };
    refuse(node, construct, "the keys of this field do not go together")
}

/// The same strings, which end where it is written that they do and not of
/// themselves: those of a choice too.
fn ended_as_written(what: &mut What) {
    match what {
        What::Str { zero_ended, .. } => *zero_ended = false,
        What::Switch(choice) => {
            let cases = choice.cases.iter_mut();
            cases.for_each(|(_, what)| ended_as_written(what));
        }
        _ => {}
    }
}

/// Whether a field is a structure, or may be one by its value.
fn has_structure(what: &What) -> bool {
    match what {
        What::User { .. } => true,
        What::Switch(switch) => switch.cases.iter().any(|(_, case)| has_structure(case)),
        _ => false,
    }
}

fn instance(name: &Yaml, body: &Yaml) -> Res<Instance> {
    let id = key_text(name, "instances")?.to_string();
    path(name, &id, "instances/name")?;
    let written = |key: &str| body.get(key).is_some();
    if written("value") {
        // A value is computed: nothing is read, so nothing says how.
        let allowed = ["value", "enum", "if"];
        for (key, _) in mapping(body, "instance/not a mapping")? {
            let key_name = key_text(key, "instance")?;
            if note(key_name) && !ours::is(key_name) {
                ours::passed(key, key_name)?;
            } else if !allowed.contains(&key_name) && !document(key_name) {
                let construct = format!("instance/value with {key_name}");
                return refuse(key, construct, "a computed value is not read");
            }
        }
        let path_of = |key: &str| match body.get(key) {
            Some(value) => path(value, text(value, "attr/enum")?, "attr/enum").map(Some),
            None => Ok(None),
        };
        let expr_of = |key: &str, construct: &str| match body.get(key) {
            Some(value) => expression(value, construct).map(Some),
            None => Ok(None),
        };
        let value = expr_of("value", "attr/value")?.expect("the key was found");
        return Ok(Instance {
            id,
            body: InstanceBody::Value {
                value,
                enum_name: path_of("enum")?,
                cond: expr_of("if", "attr/if")?,
                evidence: None,
            },
        });
    }
    let (_, field) = field(body, true)?;
    Ok(Instance {
        id,
        body: InstanceBody::Read {
            pos: field.pos,
            io: field.io,
            attr: Box::new(field.attr),
        },
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An invented format that writes every construct the importer reads.
    const SAMPLE: &str = r#"meta:
  id: sample
  title: A sample
  license: CC0-1.0
  ks-opaque-types: true
  endian: le
  bit-endian: be
  encoding: UTF-8
  imports:
    - common/other
    - /abs/more
  -custom: passed over
doc: passed over
to-string: name
seq:
  - id: magic
    contents: [0x89, "TRM", 13, "7", plain]
    doc: passed over
  - id: text_magic
    contents: abc
    size: 3
  - id: version
    type: u1
    valid:
      min: 1
      max: 3
  - id: kind
    type: u2
    enum: kinds
    valid:
      in-enum: true
  - id: flags
    type: b3
  - id: more_flags
    type: b13le
  - id: len_name
    type: u4be
  - id: name
    type: str
    size: len_name
    encoding: ASCII
  - id: label
    type: strz
  - id: padded
    type: str
    size: 16
    terminator: 0x20
    pad-right: 0
    include: true
    consume: false
    eos-error: false
  - id: blob
    size-eos: true
    process: xor(0xff)
    if: version > 1
  - id: records
    type: record(len_name, true)
    size: 8
    repeat: expr
    repeat-expr: 4
  - id: rest
    type: other::thing
    repeat: eos
  - id: counted
    type: u1
    repeat: until
    repeat-until: _ == 0
  - id: body
    size: 4
    type:
      switch-on: kind
      -note: passed over
      cases:
        kinds::first: record(1, false)
        2: u4
        '"x"': strz
        _: other::thing
    parent: _root
  - type: f8
    valid: 1.5
  - id: line
    terminator: 10
  - id: kept
    type: strz
    consume: false
instances:
  total:
    value: len_name + 1
    enum: sample::kinds
    if: version == 1
    doc: passed over
  far:
    pos: 16
    io: _root._io
    type: s2
  near:
    size: 2
    process: my.routine(1, name)
types:
  record:
    meta:
      id: record
      endian:
        switch-on: _root.version
        cases:
          1: le
          _: be
    params:
      - id: len
        type: u4
        enum: kinds
      - id: flag
        type: bool
        doc: passed over
      - id: items
        type: u2be[]
      - id: who
        type: struct
      - id: thing
        type: other::thing
      - id: bit
        type: b1
      - id: plain
    seq:
      - id: x
        type: u4
        valid:
          any-of: [1, 2]
      - id: even
        type: u4
        valid:
          expr: _ % 2 == 0
      - id: two
        type: u4
        valid:
          eq: 2
      - id: zipped
        size: 2
        process: zlib
      - id: turned
        size: 2
        process: rol(3)
      - id: back
        size: 2
        process: ror(len)
    types:
      inner:
        seq: []
enums:
  kinds:
    1: first
    0x10:
      id: second
      doc: passed over
    -1: none
"#;

    fn e(source: &str) -> Expr {
        expr::parse(source).unwrap()
    }

    fn field<'a>(ty: &'a Type, id: &str) -> &'a Attr {
        let named = |attr: &&Attr| attr.id.as_deref() == Some(id);
        ty.seq.iter().find(named).expect("no such field")
    }

    fn plain(what: What) -> Attr {
        Attr {
            id: None,
            what,
            extent: None,
            process: None,
            enum_name: None,
            valid: None,
            repeat: None,
            cond: None,
            parent: None,
            relation: None,
            layers: Vec::new(),
            joined: None,
            means: None,
            evidence: None,
        }
    }

    fn number(name: &str) -> What {
        What::Number(super::number(name).unwrap())
    }

    fn sized(size: &str) -> Option<Extent> {
        Some(Extent::Sized {
            size: Size::Bytes(e(size)),
            terminator: None,
            pad_right: None,
        })
    }

    fn user(path: &[&str], args: &[&str]) -> What {
        What::User {
            path: path.iter().map(|part| part.to_string()).collect(),
            args: args.iter().map(|arg| e(arg)).collect(),
        }
    }

    fn string(encoding: Option<&str>, zero_ended: bool) -> What {
        What::Str {
            encoding: encoding.map(str::to_string),
            zero_ended,
        }
    }

    #[test]
    fn a_description_becomes_the_model_of_what_it_writes() {
        let root = import(SAMPLE).unwrap();
        assert_eq!(root.id, "sample");
        assert_eq!(root.endian, Some(Endian::Fixed(Order::Little)));
        assert_eq!(root.bit_endian, Some(Order::Big));
        assert_eq!(root.encoding.as_deref(), Some("UTF-8"));
        assert_eq!(root.imports, ["common/other", "/abs/more"]);
        assert!(root.params.is_empty());
        let ids: Vec<Option<&str>> = root.seq.iter().map(|attr| attr.id.as_deref()).collect();
        let expected = [
            "magic",
            "text_magic",
            "version",
            "kind",
            "flags",
            "more_flags",
            "len_name",
            "name",
            "label",
            "padded",
            "blob",
            "records",
            "rest",
            "counted",
            "body",
        ];
        assert_eq!(ids[..15], expected.map(Some));
        assert_eq!(ids[15..], [None, Some("line"), Some("kept")]);

        let with_id = |id: &str, attr: Attr| Attr {
            id: Some(id.into()),
            ..attr
        };
        let is = |id: &str, attr: Attr| assert_eq!(*field(&root, id), with_id(id, attr), "{id}");
        // A quoted digit is a byte as a plain one is.
        is(
            "magic",
            plain(What::Magic(b"\x89TRM\x0d\x07plain".to_vec())),
        );
        is("text_magic", plain(What::Magic(b"abc".to_vec())));
        is(
            "version",
            Attr {
                valid: Some(Valid {
                    min: Some(e("1")),
                    max: Some(e("3")),
                    ..Valid::default()
                }),
                ..plain(number("u1"))
            },
        );
        is(
            "kind",
            Attr {
                enum_name: Some(vec!["kinds".into()]),
                valid: Some(Valid {
                    in_enum: true,
                    ..Valid::default()
                }),
                ..plain(What::Number(Number::Default {
                    kind: Kind::Unsigned,
                    bytes: 2,
                }))
            },
        );
        let bits = |width, order| plain(What::Bits { width, order });
        is("flags", bits(3, None));
        is("more_flags", bits(13, Some(Order::Little)));
        is("len_name", plain(number("u4be")));
        is(
            "name",
            Attr {
                extent: sized("len_name"),
                ..plain(string(Some("ASCII"), false))
            },
        );
        is("label", plain(string(None, true)));
        is(
            "padded",
            Attr {
                extent: Some(Extent::Sized {
                    size: Size::Bytes(e("16")),
                    terminator: Some(Terminator {
                        byte: 0x20,
                        include: true,
                        consume: false,
                        eos_error: false,
                    }),
                    pad_right: Some(0),
                }),
                ..plain(string(None, false))
            },
        );
        is(
            "blob",
            Attr {
                extent: Some(Extent::Sized {
                    size: Size::ToEnd,
                    terminator: None,
                    pad_right: None,
                }),
                process: Some(Process::Xor(e("0xff"))),
                cond: Some(e("version > 1")),
                ..plain(What::Bytes)
            },
        );
        is(
            "records",
            Attr {
                extent: sized("8"),
                repeat: Some(Repeat::Times(e("4"))),
                ..plain(user(&["record"], &["len_name", "true"]))
            },
        );
        is(
            "rest",
            Attr {
                repeat: Some(Repeat::ToEnd),
                ..plain(user(&["other", "thing"], &[]))
            },
        );
        is(
            "counted",
            Attr {
                repeat: Some(Repeat::Until(e("_ == 0"))),
                ..plain(number("u1"))
            },
        );
        let cases = vec![
            (Some(e("kinds::first")), user(&["record"], &["1", "false"])),
            (Some(e("2")), number("u4")),
            (Some(e("\"x\"")), string(None, true)),
            (None, user(&["other", "thing"], &[])),
        ];
        is(
            "body",
            Attr {
                extent: sized("4"),
                parent: Some(e("_root")),
                ..plain(What::Switch(Switch {
                    on: e("kind"),
                    cases,
                }))
            },
        );
        let unnamed = Attr {
            valid: Some(Valid {
                eq: Some(e("1.5")),
                ..Valid::default()
            }),
            ..plain(number("f8"))
        };
        assert_eq!(root.seq[15], unnamed);
        is(
            "line",
            Attr {
                extent: Some(Extent::Terminated(Terminator::new(10))),
                ..plain(What::Bytes)
            },
        );
        // A flag on a `strz` is kept on the zero that ends it.
        is(
            "kept",
            Attr {
                extent: Some(Extent::Terminated(Terminator {
                    consume: false,
                    ..Terminator::new(0)
                })),
                ..plain(string(None, true))
            },
        );

        let instance = |id: &str, body: InstanceBody| Instance {
            id: id.into(),
            body,
        };
        let total = InstanceBody::Value {
            value: e("len_name + 1"),
            enum_name: Some(vec!["sample".into(), "kinds".into()]),
            cond: Some(e("version == 1")),
            evidence: None,
        };
        let far = InstanceBody::Read {
            pos: Some(e("16")),
            io: Some(e("_root._io")),
            attr: Box::new(plain(number("s2"))),
        };
        let near = InstanceBody::Read {
            pos: None,
            io: None,
            attr: Box::new(Attr {
                extent: sized("2"),
                process: Some(Process::Custom {
                    name: "my.routine".into(),
                    args: vec![e("1"), e("name")],
                }),
                ..plain(What::Bytes)
            }),
        };
        let expected = [
            instance("total", total),
            instance("far", far),
            instance("near", near),
        ];
        assert_eq!(root.instances, expected);

        let kinds = Enum {
            id: "kinds".into(),
            values: vec![
                (1, "first".into()),
                (16, "second".into()),
                (-1, "none".into()),
            ],
        };
        assert_eq!(root.enums, [kinds]);

        let [record] = &root.types[..] else {
            panic!("one nested type is expected");
        };
        assert_eq!(record.id, "record");
        let endian = Switch {
            on: e("_root.version"),
            cases: vec![(Some(e("1")), Order::Little), (None, Order::Big)],
        };
        assert_eq!(record.endian, Some(Endian::Switch(endian)));
        assert_eq!((record.bit_endian, &record.encoding), (None, &None));
        let param = |id: &str, ty: Option<ValueType>| Param {
            id: id.into(),
            ty,
            enum_name: None,
        };
        let u4 = ValueType::Number(super::number("u4").unwrap());
        let u2be = ValueType::Number(super::number("u2be").unwrap());
        let thing = ValueType::User(vec!["other".into(), "thing".into()]);
        let expected = [
            Param {
                enum_name: Some(vec!["kinds".into()]),
                ..param("len", Some(u4))
            },
            param("flag", Some(ValueType::Bool)),
            param("items", Some(ValueType::Array(Box::new(u2be)))),
            param("who", Some(ValueType::Struct)),
            param("thing", Some(thing)),
            param("bit", Some(ValueType::Bits(1))),
            param("plain", None),
        ];
        assert_eq!(record.params, expected);
        let any_of = Valid {
            any_of: vec![e("1"), e("2")],
            ..Valid::default()
        };
        let expr = Valid {
            expr: Some(e("_ % 2 == 0")),
            ..Valid::default()
        };
        let eq = Valid {
            eq: Some(e("2")),
            ..Valid::default()
        };
        for (id, valid) in [("x", any_of), ("even", expr), ("two", eq)] {
            assert_eq!(field(record, id).valid, Some(valid));
        }
        let process = |id: &str| field(record, id).process.clone();
        assert_eq!(process("zipped"), Some(Process::Zlib));
        assert_eq!(process("turned"), Some(Process::Rol(e("3"))));
        assert_eq!(process("back"), Some(Process::Ror(e("len"))));
        let [inner] = &record.types[..] else {
            panic!("one type inside the nested type is expected");
        };
        assert_eq!(
            *inner,
            Type {
                id: "inner".into(),
                ..Type::default()
            }
        );
    }

    #[test]
    fn the_other_types_of_values_are_read_by_name() {
        let node = Yaml::Seq(Vec::new());
        let ty = |written: &str| value_type(&node, written).unwrap();
        assert_eq!(ty("str"), ValueType::Str);
        assert_eq!(ty("bytes"), ValueType::Bytes);
        assert_eq!(ty("io"), ValueType::Io);
        assert_eq!(ty("any"), ValueType::Any);
        assert_eq!(ty("b12"), ValueType::Bits(12));
        let nested = ValueType::Array(Box::new(ValueType::Array(Box::new(ValueType::Str))));
        assert_eq!(ty("str[][]"), nested);
        assert!(value_type(&node, "Not A Name").is_err());

        // Numbers, with the order they give or none.
        let default = |kind, bytes| Some(Number::Default { kind, bytes });
        assert_eq!(super::number("u8"), default(Kind::Unsigned, 8));
        assert_eq!(super::number("s4"), default(Kind::Signed, 4));
        assert_eq!(super::number("f4"), default(Kind::Float, 4));
        let exact = |name: &str| Some(Number::Exact(Prim::from_name(name).unwrap()));
        assert_eq!(super::number("s1"), exact("s1"));
        assert_eq!(super::number("f8be"), exact("f8be"));
        for not in ["u3", "f2", "u", "u16", "x4", "u4xe", ""] {
            assert_eq!(super::number(not), None, "{not}");
        }
        // Bit fields are one to sixty-four bits wide, written plainly.
        assert_eq!([bits("b1"), bits("b64")], [Some(1), Some(64)]);
        for not in ["b0", "b65", "b", "b01", "b+1", "c1", "b1x"] {
            assert_eq!(bits(not), None, "{not}");
        }
        assert_eq!(ordered("b4le"), ("b4", Some(Order::Little)));
        assert_eq!(ordered("u2be"), ("u2", Some(Order::Big)));
        assert_eq!(ordered("thing"), ("thing", None));
        // A user type may end like an order: it is still a user type.
        assert_eq!(named(&node, "table").unwrap(), user(&["table"], &[]));
        assert_eq!(ty("table"), ValueType::User(vec!["table".into()]));
        assert_eq!(ordered("e"), ("e", None));
        assert_eq!(split_args(" name ( 1, 2 ) "), ("name", Some(" 1, 2 ")));
        assert_eq!(split_args("name"), ("name", None));
        assert_eq!(split_args("name(1"), ("name(1", None));

        // A name is made of lower-case words, digits and underscores, and
        // does not start with a digit.
        let parts = |name: &str| path(&node, name, "x").ok();
        let expected = ["a_b", "c2", "_d"].map(str::to_string).to_vec();
        assert_eq!(parts("a_b::c2::_d"), Some(expected));
        for not in ["", "a::", "::a", "A", "aB", "2a", "a-b", "a b", "a:b"] {
            assert_eq!(parts(not), None, "{not}");
        }
    }

    /// The line and the construct a description is refused for.
    fn refused(source: &str) -> (usize, String) {
        let error = import(source).expect_err("the description was imported");
        assert!(!error.msg.is_empty());
        (error.line, error.construct)
    }

    /// A description with one field written from these lines.
    fn with_field(lines: &str) -> String {
        format!("meta:\n  id: t\nseq:\n  - id: a\n{lines}")
    }

    #[test]
    fn what_a_description_cannot_say_is_refused_by_name_and_line() {
        let cases: &[(&str, usize, &str)] = &[
            ("meta: [1", 2, "yaml/not a readable document"),
            ("seq: []", 1, "meta/no id"),
            ("meta:\n  id: [a]", 1, "meta/no id"),
            ("- a", 1, "meta/no id"),
            ("meta:\n  id: t\nfoo: 1", 3, "unknown key/type: foo"),
            ("meta:\n  id: t\n[a]: 1", 3, "type/key"),
            ("meta:\n  id: t\n  bar: 1", 3, "unknown key/meta: bar"),
            ("meta:\n  id: t\n  endian: middle", 3, "meta/endian"),
            ("meta:\n  id: t\n  bit-endian: [le]", 3, "meta/bit-endian"),
            ("meta:\n  id: t\n  imports:\n    - [a]", 4, "meta/import"),
            ("meta:\n  id: t\n  encoding: [a]", 3, "meta/encoding"),
            (
                "meta:\n  id: t\n  ks-opaque-types: maybe",
                3,
                "meta/ks-opaque-types",
            ),
            (
                "meta:\n  id: t\n  endian:\n    cases:\n      1: le",
                4,
                "meta/endian: switch-on",
            ),
            (
                "meta:\n  id: t\n  endian:\n    switch-on: a\n    cases:\n      1: up",
                6,
                "meta/endian: switch-on",
            ),
            ("meta:\n  id: t\nseq: a", 3, "type/seq"),
            ("meta:\n  id: t\nseq:\n  - a", 4, "attr/not a mapping"),
            ("meta:\n  id: t\ntypes: a", 3, "type/types"),
            ("meta:\n  id: t\ntypes:\n  a: 1", 4, "type/not a mapping"),
            ("meta:\n  id: t\ntypes:\n  Bad: {}", 4, "types/name"),
            ("meta:\n  id: t\ninstances: a", 3, "type/instances"),
            (
                "meta:\n  id: t\ninstances:\n  A:\n    value: 1",
                4,
                "instances/name",
            ),
            ("meta:\n  id: t\nenums: a", 3, "type/enums"),
            ("meta:\n  id: t\nenums:\n  Bad: {}", 4, "enums/name"),
            ("meta:\n  id: t\nenums:\n  e: a", 4, "enum/not a mapping"),
            ("meta:\n  id: t\nenums:\n  e:\n    a: b", 5, "enum/value"),
            (
                "meta:\n  id: t\nenums:\n  e:\n    1 + 1: b",
                5,
                "enum/value",
            ),
            ("meta:\n  id: t\nenums:\n  e:\n    -a: b", 5, "enum/value"),
            ("meta:\n  id: t\nenums:\n  e:\n    1: [b]", 5, "enum/label"),
            (
                "meta:\n  id: t\nenums:\n  e:\n    1:\n      id: [b]",
                6,
                "enum/label",
            ),
            ("meta:\n  id: t\nparams: a", 3, "type/params"),
            ("meta:\n  id: t\nparams:\n  - a", 4, "param/not a mapping"),
            (
                "meta:\n  id: t\nparams:\n  - id: a\n    kind: u1",
                5,
                "unknown key/param: kind",
            ),
            (
                "meta:\n  id: t\nparams:\n  - id: a\n    type: Nope",
                5,
                "param/type",
            ),
            (
                "meta:\n  id: t\nparams:\n  - id: a\n    enum: Nope",
                5,
                "param/enum",
            ),
        ];
        for (source, line, construct) in cases {
            assert_eq!(refused(source), (*line, construct.to_string()), "{source}");
        }
    }

    #[test]
    fn a_field_whose_keys_do_not_go_together_is_refused() {
        let cases: &[(&str, usize, &str)] = &[
            ("    sise: 1", 5, "unknown key/attribute: sise"),
            ("    pos: 1\n    type: u1", 5, "unknown key/attribute: pos"),
            ("    io: a\n    type: u1", 5, "unknown key/attribute: io"),
            ("    value: 1", 5, "unknown key/attribute: value"),
            ("    size: 1 +", 5, "attr/size"),
            ("    size: [1]", 5, "attr/size"),
            ("    size: 1\n    size-eos: true", 4, "attr/size"),
            ("    size-eos: maybe", 5, "attr/size-eos"),
            ("    type: u1\n    repeat: expr", 4, "attr/repeat"),
            ("    type: u1\n    repeat: often", 4, "attr/repeat"),
            (
                "    type: u1\n    repeat: eos\n    repeat-expr: 2",
                4,
                "attr/repeat",
            ),
            (
                "    type: u1\n    repeat: expr\n    repeat-until: _ == 0",
                4,
                "attr/repeat",
            ),
            ("    type: u1\n    repeat-expr: 2", 4, "attr/repeat"),
            ("    type: u1\n    repeat: [eos]", 6, "attr/repeat"),
            ("    contents: ab\n    type: u1", 4, "attr/contents"),
            ("    contents:\n      a: 1", 6, "attr/contents"),
            ("    contents: [[1]]", 5, "attr/contents"),
            ("    contents: [256]", 5, "attr/contents"),
            ("    terminator: 256", 5, "attr/terminator"),
            ("    terminator: -1", 5, "attr/terminator"),
            ("    terminator: a", 5, "attr/terminator"),
            ("    terminator: 0\n    include: 1", 6, "attr/include"),
            ("    size: 2\n    pad-right: 300", 6, "attr/pad-right"),
            ("    type: u1\n    encoding: ASCII", 4, "attr/encoding"),
            ("    size: 1\n    encoding: ASCII", 4, "attr/encoding"),
            ("    doc: nothing else", 4, "attr/bytes with no size"),
            ("    type: str", 4, "attr/string with no size"),
            ("    type: u4\n    size: 4", 4, "attr/size on a fixed width"),
            (
                "    type: b4\n    size-eos: true",
                4,
                "attr/size on a fixed width",
            ),
            ("    type: Foo", 5, "type/name"),
            ("    type: 'a::'", 5, "type/name"),
            ("    type: 1a", 5, "type/name"),
            ("    type: u4(1)", 5, "type/arguments"),
            ("    type: str(1)\n    size: 1", 5, "type/arguments"),
            ("    type: a(1 +)", 5, "type/arguments"),
            (
                "    type:\n      cases:\n        1: u1",
                6,
                "type/switch-on",
            ),
            (
                "    type:\n      switch-on: a\n      casez: {}",
                7,
                "unknown key/switch: casez",
            ),
            (
                "    type:\n      switch-on: a\n      cases: b",
                7,
                "switch/cases",
            ),
            (
                "    type:\n      switch-on: a\n      cases:\n        1 +: u1",
                8,
                "switch/case",
            ),
            (
                "    type:\n      switch-on: a\n      cases:\n        1: [u1]",
                8,
                "switch/case type",
            ),
            (
                "    type:\n      switch-on: [a]\n      cases: {}",
                6,
                "switch/switch-on",
            ),
            ("    type: u1\n    enum: Nope", 6, "attr/enum"),
            ("    type: u1\n    if: 1 +", 6, "attr/if"),
            ("    type: a\n    parent: 1 +", 6, "attr/parent"),
            (
                "    type: u1\n    valid:\n      mni: 1",
                7,
                "unknown key/valid: mni",
            ),
            ("    type: u1\n    valid:\n      min: 1 +", 7, "valid/min"),
            ("    type: u1\n    valid:\n      max: 1 +", 7, "valid/max"),
            ("    type: u1\n    valid:\n      eq: 1 +", 7, "valid/eq"),
            ("    type: u1\n    valid: 1 +", 6, "valid/eq"),
            ("    type: u1\n    valid:\n      expr: 1 +", 7, "valid/expr"),
            (
                "    type: u1\n    valid:\n      any-of: 1",
                7,
                "valid/any-of",
            ),
            (
                "    type: u1\n    valid:\n      any-of: [1 +]",
                7,
                "valid/any-of",
            ),
            (
                "    type: u1\n    valid:\n      in-enum: maybe",
                7,
                "valid/in-enum",
            ),
            ("    type: u1\n    valid: [1]", 6, "valid/not a mapping"),
            ("    size: 1\n    process: rol(1, 2)", 6, "process/rol"),
            ("    size: 1\n    process: ror()", 6, "process/arguments"),
            ("    size: 1\n    process: xor(1 +)", 6, "process/arguments"),
            ("    size: 1\n    process: [zlib]", 6, "attr/process"),
        ];
        for (lines, line, construct) in cases {
            let source = with_field(lines);
            assert_eq!(refused(&source), (*line, construct.to_string()), "{lines}");
        }
        let instance = |lines: &str| format!("meta:\n  id: t\ninstances:\n  a:\n{lines}");
        let cases: &[(&str, usize, &str)] = &[
            ("    value: 1\n    size: 2", 6, "instance/value with size"),
            ("    value: 1\n    pos: 2", 6, "instance/value with pos"),
            ("    value: 1 +", 5, "attr/value"),
            ("    value: 1\n    if: 1 +", 6, "attr/if"),
            ("    value: 1\n    enum: Nope", 6, "attr/enum"),
            ("    pos: 1 +\n    type: u1", 5, "attr/pos"),
            ("    io: 1 +\n    type: u1", 5, "attr/io"),
            ("    pos: 1", 5, "attr/bytes with no size"),
        ];
        for (lines, line, construct) in cases {
            let source = instance(lines);
            assert_eq!(refused(&source), (*line, construct.to_string()), "{lines}");
        }
    }

    #[test]
    fn an_error_says_where_and_what() {
        let error = import(&with_field("    size: 1 +")).unwrap_err();
        let shown = error.to_string();
        assert!(shown.starts_with("line 5: attr/size: `1 +`: "), "{shown}");
    }
}
