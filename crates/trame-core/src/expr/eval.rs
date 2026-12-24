use std::cmp::Ordering;
use std::fmt;

use super::MAX_DEPTH;
use super::ast::{BinOp, Expr, UnOp};
use crate::encoding::Encoding;
use crate::plan::float_remainder;

#[derive(Debug, Clone, PartialEq)]
pub enum Value {
    Int(i128),
    Float(f64),
    Bool(bool),
    Str(String),
    Bytes(Vec<u8>),
    Array(Vec<Value>),
    Enum {
        ty: String,
        value: i128,
    },
    /// Handle to something the environment owns, such as a parsed node or a
    /// stream. Only the environment knows its members.
    Obj(u64),
}

impl Value {
    pub fn kind(&self) -> &'static str {
        match self {
            Value::Int(_) => "int",
            Value::Float(_) => "float",
            Value::Bool(_) => "bool",
            Value::Str(_) => "str",
            Value::Bytes(_) => "bytes",
            Value::Array(_) => "array",
            Value::Enum { .. } => "enum",
            Value::Obj(_) => "object",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EvalError {
    UnknownName(String),
    /// No such field or method on this kind of value, or wrong arguments.
    UnknownMember {
        on: &'static str,
        name: String,
    },
    /// An operator applied to kinds of values it does not accept.
    Type {
        op: &'static str,
        got: String,
    },
    Overflow,
    DivisionByZero,
    IndexOutOfRange {
        index: i128,
        len: usize,
    },
    /// A value the operation cannot use: bad radix, text that is not a
    /// number, bytes that are not valid in the encoding.
    Invalid(String),
    Unsupported(String),
    TooDeep,
}

impl fmt::Display for EvalError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            EvalError::UnknownName(name) => write!(f, "unknown name `{name}`"),
            EvalError::UnknownMember { on, name } => write!(f, "no `{name}` on {on}"),
            EvalError::Type { op, got } => write!(f, "`{op}` does not apply to {got}"),
            EvalError::Overflow => f.write_str("integer overflow"),
            EvalError::DivisionByZero => f.write_str("division by zero"),
            EvalError::IndexOutOfRange { index, len } => {
                write!(f, "index {index} out of range for length {len}")
            }
            EvalError::Invalid(what) => write!(f, "invalid {what}"),
            EvalError::Unsupported(what) => write!(f, "unsupported {what}"),
            EvalError::TooDeep => f.write_str("expression too deep"),
        }
    }
}

impl std::error::Error for EvalError {}

/// What an expression is evaluated against. Names such as `_root`, `_parent`,
/// `_io`, `_index` and `_` come through [`Env::name`] like any other.
pub trait Env {
    fn name(&self, name: &str) -> Result<Value, EvalError>;

    /// A field or instance of an object handed out as [`Value::Obj`].
    fn member(&self, obj: u64, name: &str) -> Result<Value, EvalError> {
        let _ = obj;
        Err(EvalError::UnknownMember {
            on: "object",
            name: name.to_string(),
        })
    }

    fn enum_value(&self, path: &[String], label: &str) -> Result<Value, EvalError> {
        Err(EvalError::Unsupported(format!(
            "enum `{}::{label}`",
            path.join("::")
        )))
    }

    fn cast(&self, value: Value, ty: &str) -> Result<Value, EvalError> {
        let _ = ty;
        Ok(value)
    }

    /// Size of a type in bytes, or in bits when `bits` is set.
    fn size_of(&self, ty: &str, bits: bool) -> Result<i128, EvalError> {
        let _ = bits;
        Err(EvalError::Unsupported(format!("size of `{ty}`")))
    }

    /// `named._sizeof`: the size in bytes of what an expression names,
    /// which is a matter of what is named and not of its value. `None`:
    /// `_sizeof` is a member like another.
    fn size_of_named(&self, named: &Expr) -> Option<Result<Value, EvalError>> {
        let _ = named;
        None
    }

    /// The value that an object stands for. An environment may hand out an
    /// object for a long array or for many bytes ([`Env::member`] and
    /// [`Env::element`] then answer for it): this is asked before an
    /// operator or a method with arguments looks at the value itself.
    fn whole(&self, value: Value) -> Result<Value, EvalError> {
        Ok(value)
    }

    /// The same for an item of a list that is written, which may be nothing
    /// where the environment has something of that kind.
    fn item(&self, value: Value) -> Result<Value, EvalError> {
        self.whole(value)
    }

    /// The element of an object at an index. `None`: it has no elements,
    /// or [`Env::whole`] gives them.
    fn element(&self, obj: u64, index: i128) -> Option<Result<Value, EvalError>> {
        let _ = (obj, index);
        None
    }

    /// Whether a list of numbers that is written out, each of which a byte
    /// holds, is bytes, as in a description of Kaitai. It is an array
    /// otherwise, and the two are equal. A list with a float among its
    /// numbers is then one of floats too, and each of its integers the
    /// nearest float; otherwise each number is what it is alone.
    fn lists_are_bytes(&self) -> bool {
        false
    }

    /// Whether an expression that is not worked out would give a float: the
    /// side of a `?:` that is not taken, when the other gave an integer. By
    /// itself, the way it is written says it.
    fn is_float(&self, expr: &Expr) -> bool {
        writes_float(expr) == Some(true)
    }
}

/// Whether an expression gives a float, when the way it is written says it:
/// nothing where that depends on what it names.
pub fn writes_float(expr: &Expr) -> Option<bool> {
    let (mut left, mut says) = (vec![expr], Some(false));
    while let Some(part) = left.pop() {
        match part {
            Expr::Float(_) => return Some(true),
            Expr::Unary(UnOp::Neg, of) => left.push(of),
            Expr::Binary(BinOp::Add | BinOp::Sub | BinOp::Mul | BinOp::Div | BinOp::Rem, a, b)
            | Expr::Ternary(_, a, b) => left.extend([&**a, &**b]),
            Expr::Name(_)
            | Expr::Member(..)
            | Expr::Call(..)
            | Expr::Index(..)
            | Expr::Cast(..) => says = None,
            _ => {}
        }
    }
    says
}

pub fn eval(expr: &Expr, env: &dyn Env) -> Result<Value, EvalError> {
    ev(expr, env, 1)
}

fn ev(expr: &Expr, env: &dyn Env, depth: usize) -> Result<Value, EvalError> {
    // Trees built by hand are not bounded by the parser.
    if depth > MAX_DEPTH {
        return Err(EvalError::TooDeep);
    }
    let sub = |e: &Expr| ev(e, env, depth + 1);
    // The same, for what looks at the value.
    let seen = |e: &Expr| env.whole(sub(e)?);
    Ok(match expr {
        Expr::Int(v) => Value::Int(*v),
        Expr::Float(v) => Value::Float(*v),
        Expr::Str(s) => Value::Str(s.clone()),
        Expr::Bool(v) => Value::Bool(*v),
        Expr::Name(name) => env.name(name)?,
        Expr::EnumLit { path, label } => env.enum_value(path, label)?,
        Expr::Array(items) => match env.lists_are_bytes().then(|| listed(items)).flatten() {
            Some(bytes) => Value::Bytes(bytes),
            None => {
                let item = |item| env.item(sub(item)?);
                let items = items.iter().map(item).collect::<Result<_, _>>()?;
                Value::Array(match env.lists_are_bytes() {
                    true => alike(items),
                    false => items,
                })
            }
        },
        Expr::Unary(op, a) => unary(*op, seen(a)?)?,
        // `and`, `or` and `?:` only evaluate what they need.
        Expr::Binary(BinOp::And, a, b) => {
            Value::Bool(truth("and", seen(a)?)? && truth("and", seen(b)?)?)
        }
        Expr::Binary(BinOp::Or, a, b) => {
            Value::Bool(truth("or", seen(a)?)? || truth("or", seen(b)?)?)
        }
        Expr::Binary(op, a, b) => binary(*op, seen(a)?, seen(b)?)?,
        Expr::Ternary(cond, a, b) => {
            let (taken, other) = match truth("?:", seen(cond)?)? {
                true => (a, b),
                false => (b, a),
            };
            // An integer or a float is a float, whichever it is.
            match sub(taken)? {
                Value::Int(whole) if env.is_float(other) => Value::Float(whole as f64),
                value => value,
            }
        }
        Expr::Member(base, name) => {
            let size = match name.as_str() {
                "_sizeof" => env.size_of_named(base),
                _ => None,
            };
            match size {
                Some(size) => size?,
                None => match sub(base)? {
                    Value::Obj(obj) => env.member(obj, name)?,
                    value => method(value, name, &[])?,
                },
            }
        }
        Expr::Call(base, name, args) => {
            let base = seen(base)?;
            let args: Vec<Value> = args.iter().map(seen).collect::<Result<_, _>>()?;
            method(base, name, &args)?
        }
        Expr::Index(base, index) => {
            let (base, index) = (sub(base)?, seen(index)?);
            let element = match (&base, &index) {
                (Value::Obj(obj), Value::Int(at)) => env.element(*obj, *at),
                _ => None,
            };
            match element {
                Some(element) => element?,
                None => index_into(env.whole(base)?, index)?,
            }
        }
        Expr::Cast(base, ty) => env.cast(sub(base)?, ty)?,
        Expr::SizeOf { ty, bits } => Value::Int(env.size_of(ty, *bits)?),
        // A string is put as it is and an integer in decimal, as `to_s`
        // writes it. How a value of another kind is written is not known.
        Expr::Interp(parts) => {
            let mut text = String::new();
            for part in parts {
                match seen(part)? {
                    Value::Str(value) => text.push_str(&value),
                    Value::Int(value) => text.push_str(&value.to_string()),
                    other => return Err(mismatch("f\"\"", &[&other])),
                }
            }
            Value::Str(text)
        }
    })
}

/// The items of a list that is written out, as Kaitai takes them: with a
/// float among them, a whole number is the nearest float.
fn alike(mut items: Vec<Value>) -> Vec<Value> {
    if items.iter().any(|item| matches!(item, Value::Float(_))) {
        for item in &mut items {
            if let Value::Int(whole) = item {
                *item = Value::Float(*whole as f64);
            }
        }
    }
    items
}

/// The bytes that a list of numbers is, when it is written out and each of
/// them is one. A list of nothing is no bytes: nothing says so.
fn listed(items: &[Expr]) -> Option<Vec<u8>> {
    let byte = |item: &Expr| match item {
        Expr::Int(number) => u8::try_from(*number).ok(),
        _ => None,
    };
    let bytes = items.iter().map(byte).collect::<Option<Vec<u8>>>();
    bytes.filter(|bytes| !bytes.is_empty())
}

fn mismatch(op: &'static str, values: &[&Value]) -> EvalError {
    let got = values
        .iter()
        .map(|v| v.kind())
        .collect::<Vec<_>>()
        .join(" and ");
    EvalError::Type { op, got }
}

fn truth(op: &'static str, value: Value) -> Result<bool, EvalError> {
    match value {
        Value::Bool(v) => Ok(v),
        other => Err(mismatch(op, &[&other])),
    }
}

fn unary(op: UnOp, value: Value) -> Result<Value, EvalError> {
    Ok(match (op, value) {
        (UnOp::Neg, Value::Int(v)) => Value::Int(v.checked_neg().ok_or(EvalError::Overflow)?),
        (UnOp::Neg, Value::Float(v)) => Value::Float(-v),
        (UnOp::BitNot, Value::Int(v)) => Value::Int(!v),
        (UnOp::Not, Value::Bool(v)) => Value::Bool(!v),
        (UnOp::Neg, other) => return Err(mismatch("-", &[&other])),
        (UnOp::BitNot, other) => return Err(mismatch("~", &[&other])),
        (UnOp::Not, other) => return Err(mismatch("not", &[&other])),
    })
}

fn as_f64(value: &Value) -> Option<f64> {
    match value {
        Value::Int(v) => Some(*v as f64),
        Value::Float(v) => Some(*v),
        _ => None,
    }
}

fn binary(op: BinOp, a: Value, b: Value) -> Result<Value, EvalError> {
    use BinOp::*;
    let sym = op.symbol();
    let ordered = |want: &[Ordering]| -> Result<Value, EvalError> {
        // An unordered pair (NaN) satisfies no comparison.
        Ok(Value::Bool(
            order(sym, &a, &b)?.is_some_and(|o| want.contains(&o)),
        ))
    };
    match op {
        Eq => return Ok(Value::Bool(equal(sym, &a, &b)?)),
        Ne => return Ok(Value::Bool(!equal(sym, &a, &b)?)),
        Lt => return ordered(&[Ordering::Less]),
        Le => return ordered(&[Ordering::Less, Ordering::Equal]),
        Gt => return ordered(&[Ordering::Greater]),
        Ge => return ordered(&[Ordering::Greater, Ordering::Equal]),
        _ => {}
    }
    Ok(match (op, &a, &b) {
        (Add, Value::Str(x), Value::Str(y)) => Value::Str(format!("{x}{y}")),
        (_, Value::Int(x), Value::Int(y)) => Value::Int(int_op(op, *x, *y)?),
        (Add | Sub | Mul | Div | Rem, _, _) => match (as_f64(&a), as_f64(&b)) {
            (Some(x), Some(y)) => Value::Float(match op {
                Add => x + y,
                Sub => x - y,
                Mul => x * y,
                Div => x / y,
                // Rounded down, as that of integers.
                _ => float_remainder(x, y),
            }),
            _ => return Err(mismatch(sym, &[&a, &b])),
        },
        _ => return Err(mismatch(sym, &[&a, &b])),
    })
}

/// Exact integer arithmetic. `/` and `%` are floored.
fn int_op(op: BinOp, a: i128, b: i128) -> Result<i128, EvalError> {
    let result = match op {
        BinOp::Add => a.checked_add(b),
        BinOp::Sub => a.checked_sub(b),
        BinOp::Mul => a.checked_mul(b),
        BinOp::Div | BinOp::Rem => {
            if b == 0 {
                return Err(EvalError::DivisionByZero);
            }
            // Truncated first; fails only for `MIN / -1`.
            let (q, r) = (a.checked_div(b), a.checked_rem(b));
            let (q, r) = q.zip(r).ok_or(EvalError::Overflow)?;
            let adjust = r != 0 && ((r < 0) != (b < 0));
            match (op, adjust) {
                (BinOp::Div, false) => Some(q),
                (BinOp::Div, true) => q.checked_sub(1),
                (_, false) => Some(r),
                (_, true) => Some(r + b),
            }
        }
        BinOp::Shl | BinOp::Shr if b < 0 => {
            return Err(EvalError::Invalid(format!("shift by {b}")));
        }
        BinOp::Shl if a == 0 => Some(0),
        BinOp::Shl if b > 126 => None,
        BinOp::Shl => a.checked_mul(1 << b),
        BinOp::Shr if b > 127 => Some(if a < 0 { -1 } else { 0 }),
        BinOp::Shr => Some(a >> b),
        BinOp::BitAnd => Some(a & b),
        BinOp::BitOr => Some(a | b),
        BinOp::BitXor => Some(a ^ b),
        _ => unreachable!("comparisons and logic are handled before"),
    };
    result.ok_or(EvalError::Overflow)
}

/// Equality between values of the same kind. Integers compare with floats,
/// and a byte string compares with an array of integers.
pub fn equal(op: &'static str, a: &Value, b: &Value) -> Result<bool, EvalError> {
    use Value::*;
    Ok(match (a, b) {
        (Int(x), Int(y)) => x == y,
        (Int(_) | Float(_), Int(_) | Float(_)) => as_f64(a) == as_f64(b),
        (Bool(x), Bool(y)) => x == y,
        (Str(x), Str(y)) => x == y,
        (Bytes(x), Bytes(y)) => x == y,
        (Enum { ty: tx, value: x }, Enum { ty: ty_, value: y }) if tx == ty_ => x == y,
        (Array(x), Array(y)) => {
            if x.len() != y.len() {
                return Ok(false);
            }
            for (x, y) in x.iter().zip(y) {
                if !equal(op, x, y)? {
                    return Ok(false);
                }
            }
            true
        }
        (Bytes(bytes), Array(items)) | (Array(items), Bytes(bytes)) => {
            if let Some(odd) = items.iter().find(|v| !matches!(v, Int(_))) {
                return Err(mismatch(op, &[a, odd]));
            }
            bytes.len() == items.len()
                && bytes
                    .iter()
                    .zip(items)
                    .all(|(x, y)| *y == Int(i128::from(*x)))
        }
        _ => return Err(mismatch(op, &[a, b])),
    })
}

fn order(op: &'static str, a: &Value, b: &Value) -> Result<Option<Ordering>, EvalError> {
    use Value::*;
    Ok(match (a, b) {
        (Int(x), Int(y)) => Some(x.cmp(y)),
        (Int(_) | Float(_), Int(_) | Float(_)) => as_f64(a).partial_cmp(&as_f64(b)),
        // What holds comes after what does not.
        (Bool(x), Bool(y)) => Some(x.cmp(y)),
        (Str(x), Str(y)) => Some(x.cmp(y)),
        (Bytes(x), Bytes(y)) => Some(x.cmp(y)),
        // Beside bytes, a list is one of bytes: they are compared one by
        // one, as numbers.
        (Bytes(_), Array(items)) | (Array(items), Bytes(_)) => {
            if let Some(odd) = items.iter().find(|item| !matches!(item, Int(_))) {
                return Err(mismatch(op, &[a, odd]));
            }
            Some(numbers(a).cmp(numbers(b)))
        }
        // The first items that differ say, then the sizes.
        (Array(x), Array(y)) => {
            for (x, y) in x.iter().zip(y) {
                match order(op, x, y)? {
                    Some(Ordering::Equal) => {}
                    stands => return Ok(stands),
                }
            }
            Some(x.len().cmp(&y.len()))
        }
        _ => return Err(mismatch(op, &[a, b])),
    })
}

/// The whole numbers of a list, or those that bytes are.
fn numbers(list: &Value) -> impl Iterator<Item = i128> {
    let (bytes, items): (&[u8], &[Value]) = match list {
        Value::Bytes(bytes) => (bytes, &[]),
        Value::Array(items) => (&[], items),
        _ => (&[], &[]),
    };
    let items = items.iter().filter_map(|item| match item {
        Value::Int(number) => Some(*number),
        _ => None,
    });
    bytes.iter().map(|byte| i128::from(*byte)).chain(items)
}

/// The bytes that a list is when each of its items is a number that a byte
/// holds. A list of nothing is no bytes: nothing says so.
fn held(items: &[Value]) -> Option<Vec<u8>> {
    let byte = |item: &Value| match item {
        Value::Int(number) => u8::try_from(*number).ok(),
        _ => None,
    };
    let bytes = items.iter().map(byte).collect::<Option<Vec<u8>>>();
    bytes.filter(|bytes| !bytes.is_empty())
}

fn index_into(base: Value, index: Value) -> Result<Value, EvalError> {
    let Value::Int(i) = index else {
        return Err(mismatch("[]", &[&base, &index]));
    };
    let at = usize::try_from(i).ok();
    let (found, len) = match &base {
        Value::Array(items) => (at.and_then(|at| items.get(at).cloned()), items.len()),
        Value::Bytes(bytes) => (
            at.and_then(|at| bytes.get(at))
                .map(|b| Value::Int(i128::from(*b))),
            bytes.len(),
        ),
        _ => return Err(mismatch("[]", &[&base, &index])),
    };
    found.ok_or(EvalError::IndexOutOfRange { index: i, len })
}

/// What a method gives on a value that is no object.
pub(crate) fn method(base: Value, name: &str, args: &[Value]) -> Result<Value, EvalError> {
    use Value::*;
    let empty = |len: usize| EvalError::IndexOutOfRange { index: 0, len };
    Ok(match (&base, name, args) {
        (Int(v), "to_s", []) => Str(v.to_string()),
        (Float(v), "to_i", []) => {
            // Truncates toward zero; 2^127 is the first float out of range.
            if !v.is_finite() || v.abs() >= 2f64.powi(127) {
                return Err(EvalError::Overflow);
            }
            Int(v.trunc() as i128)
        }
        (Bool(v), "to_i", []) => Int(i128::from(*v)),
        (Enum { value, .. }, "to_i", []) => Int(*value),

        (Str(s), "length", []) => Int(s.chars().count() as i128),
        (Str(s), "reverse", []) => Str(s.chars().rev().collect()),
        (Str(s), "to_i", []) => Int(parse_int(s, 10)?),
        (Str(s), "to_i", [Int(radix)]) => Int(parse_int(s, *radix)?),
        (Str(s), "substring", [Int(from), Int(to)]) => {
            // Counted in characters; `to` is exclusive.
            let len = s.chars().count();
            let bound = |i: &i128| usize::try_from(*i).ok().filter(|i| *i <= len);
            let from_at = bound(from).ok_or(EvalError::IndexOutOfRange { index: *from, len })?;
            let to_at = bound(to)
                .filter(|to| *to >= from_at)
                .ok_or(EvalError::IndexOutOfRange { index: *to, len })?;
            Str(s.chars().skip(from_at).take(to_at - from_at).collect())
        }
        (Str(s), "to_b", [Str(encoding)]) => Bytes(encode(s, encoding)?),

        (Bytes(b), "length" | "size", []) => Int(b.len() as i128),
        (Bytes(b), "first", []) => Int(i128::from(*b.first().ok_or(empty(0))?)),
        (Bytes(b), "last", []) => Int(i128::from(*b.last().ok_or(empty(0))?)),
        (Bytes(b), "min", []) => Int(i128::from(*b.iter().min().ok_or(empty(0))?)),
        (Bytes(b), "max", []) => Int(i128::from(*b.iter().max().ok_or(empty(0))?)),
        (Bytes(b), "to_s", [Str(encoding)]) => Str(decode(b, encoding)?),
        // A number that no byte holds is not there either.
        (Bytes(b), "index_of", [Int(byte)]) => {
            let place = b.iter().position(|b| i128::from(*b) == *byte);
            Int(place.map_or(-1, |place| place as i128))
        }

        (Array(items), "length" | "size", []) => Int(items.len() as i128),
        (Array(items), "first", []) => items.first().cloned().ok_or(empty(0))?,
        (Array(items), "last", []) => items.last().cloned().ok_or(empty(0))?,
        (Array(items), "min" | "max", []) => {
            let keep = if name == "min" {
                Ordering::Less
            } else {
                Ordering::Greater
            };
            let mut best = items.first().ok_or(empty(0))?;
            for item in &items[1..] {
                match order(if name == "min" { "min" } else { "max" }, item, best)? {
                    Some(o) if o == keep => best = item,
                    Some(_) => {}
                    None => return Err(EvalError::Invalid("comparison with NaN".into())),
                }
            }
            best.clone()
        }

        _ => {
            // A list of numbers that bytes hold is asked what bytes are.
            if let (Array(items), "to_s" | "index_of") = (&base, name)
                && let Some(bytes) = held(items)
            {
                return method(Bytes(bytes), name, args);
            }
            return Err(EvalError::UnknownMember {
                on: base.kind(),
                name: name.to_string(),
            });
        }
    })
}

fn parse_int(text: &str, radix: i128) -> Result<i128, EvalError> {
    let radix = u32::try_from(radix)
        .ok()
        .filter(|r| (2..=36).contains(r))
        .ok_or_else(|| EvalError::Invalid(format!("radix {radix}")))?;
    i128::from_str_radix(text, radix)
        .map_err(|_| EvalError::Invalid(format!("integer {text:?} in base {radix}")))
}

/// An encoding, named as a description names it, and the name that a
/// message gives it.
fn encoding(name: &str) -> Result<(Encoding, &str), EvalError> {
    match Encoding::named(name) {
        Some(Encoding::Ascii) => Ok((Encoding::Ascii, "ASCII")),
        Some(known) => Ok((known, name)),
        None => Err(EvalError::Unsupported(format!("encoding {name:?}"))),
    }
}

/// The text that bytes are in an encoding.
fn decode(bytes: &[u8], name: &str) -> Result<String, EvalError> {
    let (known, name) = encoding(name)?;
    let invalid = || EvalError::Invalid(format!("{name} text"));
    known.decode(bytes).ok_or_else(invalid)
}

/// The bytes that a text is in an encoding: an error where that lacks one
/// of its characters, or has several forms of it.
fn encode(text: &str, name: &str) -> Result<Vec<u8>, EvalError> {
    let (known, name) = encoding(name)?;
    let invalid = || EvalError::Invalid(format!("text with no one form in {name}"));
    known.encode(text).ok_or_else(invalid)
}

#[cfg(test)]
mod tests {
    use super::super::parse;
    use super::*;
    use Value::{Bool, Int, Str};

    /// A file with a header object (`hdr`, handle 1) and a few fields.
    struct File;

    impl Env for File {
        fn name(&self, name: &str) -> Result<Value, EvalError> {
            Ok(match name {
                "_root" => Value::Obj(0),
                "magic" => Value::Bytes(vec![0x89, b'P', b'N', b'G']),
                "name" => Str("héllo".into()),
                "kind" => Value::Enum {
                    ty: "block::kind".into(),
                    value: 3,
                },
                "ratio" => Value::Float(2.5),
                "sizes" => Value::Array(vec![Int(4), Int(16), Int(8)]),
                _ => return Err(EvalError::UnknownName(name.to_string())),
            })
        }

        fn member(&self, obj: u64, name: &str) -> Result<Value, EvalError> {
            Ok(match (obj, name) {
                (0, "hdr") => Value::Obj(1),
                (1, "len") => Int(20),
                _ => {
                    return Err(EvalError::UnknownMember {
                        on: "object",
                        name: name.into(),
                    });
                }
            })
        }

        fn enum_value(&self, path: &[String], label: &str) -> Result<Value, EvalError> {
            let ty = path.join("::");
            let value = match (ty.as_str(), label) {
                ("block::kind", "end") => 3,
                ("block::kind", "data") => 1,
                ("color", "red") => 3,
                _ => return Err(EvalError::Unsupported(format!("enum `{ty}::{label}`"))),
            };
            Ok(Value::Enum { ty, value })
        }

        fn size_of(&self, ty: &str, bits: bool) -> Result<i128, EvalError> {
            match ty {
                "hdr" => Ok(if bits { 96 } else { 12 }),
                _ => Err(EvalError::Unsupported(format!("size of `{ty}`"))),
            }
        }
    }

    fn run(src: &str) -> Result<Value, EvalError> {
        eval(&parse(src).unwrap_or_else(|e| panic!("{src}: {e}")), &File)
    }

    fn int(src: &str) -> i128 {
        match run(src) {
            Ok(Int(v)) => v,
            other => panic!("{src}: {other:?}"),
        }
    }

    fn truth(src: &str) -> bool {
        match run(src) {
            Ok(Bool(v)) => v,
            other => panic!("{src}: {other:?}"),
        }
    }

    #[test]
    fn division_and_remainder_are_floored() {
        for (a, b, q, r) in [
            (7, 2, 3, 1),
            (-7, 2, -4, 1),
            (7, -2, -4, -1),
            (-7, -2, 3, -1),
        ] {
            assert_eq!(int(&format!("({a}) / ({b})")), q, "{a} / {b}");
            assert_eq!(int(&format!("({a}) % ({b})")), r, "{a} % {b}");
            assert_eq!(q * b + r, a);
        }
        assert_eq!(int("6 / 3"), 2);
        assert_eq!(int("-6 % 3"), 0);
        assert_eq!(run("1 / 0"), Err(EvalError::DivisionByZero));
        assert_eq!(run("1 % 0"), Err(EvalError::DivisionByZero));
    }

    #[test]
    fn integers_are_exact_or_fail() {
        let max = i128::MAX;
        assert_eq!(int("0xffff_ffff_ffff_ffff + 1"), 1 << 64);
        assert_eq!(run(&format!("{max} + 1")), Err(EvalError::Overflow));
        assert_eq!(run(&format!("-{max} - 2")), Err(EvalError::Overflow));
        assert_eq!(run(&format!("{max} * 2")), Err(EvalError::Overflow));
        assert_eq!(run(&format!("(-{max} - 1) / -1")), Err(EvalError::Overflow));
        assert_eq!(run(&format!("-(-{max} - 1)")), Err(EvalError::Overflow));
        assert_eq!(int("1 << 126"), 1 << 126);
        assert_eq!(run("1 << 127"), Err(EvalError::Overflow));
        assert_eq!(run("3 << 126"), Err(EvalError::Overflow));
        assert_eq!(int("0 << 1000"), 0);
        assert_eq!(int("-1 >> 1000"), -1);
        assert_eq!(int("5 >> 1000"), 0);
        assert_eq!(int("-8 >> 1"), -4);
        assert!(matches!(run("1 << -1"), Err(EvalError::Invalid(_))));
        assert!(matches!(run("1 >> -1"), Err(EvalError::Invalid(_))));
    }

    #[test]
    fn bitwise() {
        assert_eq!(int("0b1100 & 0b1010"), 0b1000);
        assert_eq!(int("0b1100 | 0b1010"), 0b1110);
        assert_eq!(int("0b1100 ^ 0b1010"), 0b0110);
        assert_eq!(int("~0"), -1);
        assert_eq!(int("2 << (0x87 & 7)"), 256);
    }

    #[test]
    fn floats_mix_with_integers() {
        assert_eq!(run("ratio * 2"), Ok(Value::Float(5.0)));
        assert_eq!(run("1 / 2.0"), Ok(Value::Float(0.5)));
        assert_eq!(int("ratio.to_i"), 2);
        assert_eq!(int("(0 - ratio).to_i"), -2);
        assert_eq!(run("(1e300 * 1e300).to_i"), Err(EvalError::Overflow));
        assert!(truth(
            "ratio > 2 and 2 < ratio and ratio == 2.5 and 3 == 3.0"
        ));
        assert_eq!(run("ratio % 2"), Ok(Value::Float(0.5)));
        assert!(matches!(
            run("ratio & 1"),
            Err(EvalError::Type { op: "&", .. })
        ));
    }

    #[test]
    fn logic_only_evaluates_what_it_needs() {
        assert!(!truth("false and 1 / 0 == 0"));
        assert!(truth("true or 1 / 0 == 0"));
        assert_eq!(int("true ? 1 : 1 / 0"), 1);
        assert_eq!(int("false ? missing : 2"), 2);
        assert_eq!(run("true and 1 / 0 == 0"), Err(EvalError::DivisionByZero));
        assert!(truth("not false and not (1 > 2)"));
    }

    #[test]
    fn comparisons() {
        assert!(truth("1 < 2 and 2 <= 2 and 3 > 2 and 2 >= 2 and 1 != 2"));
        assert!(truth(r#""abc" < "abd" and "a" + "b" == "ab""#));
        assert!(truth("magic == [0x89, 0x50, 0x4e, 0x47]"));
        assert!(truth("[0x89, 0x50] != magic"));
        assert!(truth("[1, [2, 3.0]] == [1, [2, 3]]"));
        assert!(truth(
            "kind == block::kind::end and kind != block::kind::data"
        ));
        // NaN is not ordered and not equal to itself.
        assert!(!truth(
            "(1e300 * 1e300 - 1e300 * 1e300) == (1e300 * 1e300 - 1e300 * 1e300)"
        ));
        assert!(!truth("(1e300 * 1e300 - 1e300 * 1e300) <= 1"));
    }

    #[test]
    fn kinds_do_not_mix_silently() {
        for (src, op) in [
            (r#"1 + "a""#, "+"),
            (r#"1 == "1""#, "=="),
            ("1 == true", "=="),
            ("not 1", "not"),
            ("1 and true", "and"),
            ("1 ? 2 : 3", "?:"),
            ("-true", "-"),
            ("~1.5", "~"),
            (r#""a" < 1"#, "<"),
            ("kind == color::red", "=="),
            ("kind == 3", "=="),
            ("magic == [1, true]", "=="),
            ("sizes[true]", "[]"),
            ("1[0]", "[]"),
        ] {
            match run(src) {
                Err(EvalError::Type { op: got, .. }) => assert_eq!(got, op, "{src}"),
                other => panic!("{src}: {other:?}"),
            }
        }
    }

    #[test]
    fn methods() {
        assert_eq!(run("42.to_s"), Ok(Str("42".into())));
        assert_eq!(int("true.to_i + false.to_i"), 1);
        assert_eq!(int("kind.to_i"), 3);
        assert_eq!(int("name.length"), 5);
        assert_eq!(run("name.reverse"), Ok(Str("olléh".into())));
        assert_eq!(run("name.substring(1, 3)"), Ok(Str("él".into())));
        assert_eq!(run("name.substring(5, 5)"), Ok(Str(String::new())));
        assert_eq!(int(r#""-12".to_i + "ff".to_i(16) + "101".to_i(2)"#), 248);
        assert_eq!(
            int("magic.length + magic.first + magic.last"),
            4 + 0x89 + 0x47
        );
        assert_eq!(int("magic.min * 1000 + magic.max"), 0x47 * 1000 + 0x89);
        assert_eq!(int("sizes.size * 100 + sizes.min * 10 + sizes.first"), 344);
        assert_eq!(int("sizes.max + sizes.last + sizes[1]"), 40);
        assert_eq!(run(r#"[80, 78, 71].min"#), Ok(Int(71)));
        assert_eq!(
            run(r#"magic.to_s("ascii")"#),
            Err(EvalError::Invalid("ASCII text".into()))
        );
        assert_eq!(run(r#"[1.5, 2].max"#), Ok(Int(2)));
        // The encodings that text is read in, by any of their names.
        let text = |name: &str| run(&format!("magic.to_s({name:?})"));
        assert_eq!(text("utf-16"), Ok(Str("\u{8950}\u{4e47}".into())));
        assert_eq!(text("latin1"), Ok(Str("\u{89}PNG".into())));
        assert_eq!(text("ISO-8859-1"), Ok(Str("\u{89}PNG".into())));
        assert_eq!(text("IBM437"), Ok(Str("ëPNG".into())));
        assert_eq!(text("cp1252"), Ok(Str("‰PNG".into())));
        assert_eq!(text("UTF-16LE"), Ok(Str("傉䝎".into())));
    }

    #[test]
    fn methods_reject_bad_input() {
        let range = |index, len| Err(EvalError::IndexOutOfRange { index, len });
        assert_eq!(run("sizes[3]"), range(3, 3));
        assert_eq!(run("sizes[-1]"), range(-1, 3));
        assert_eq!(run("magic[4]"), range(4, 4));
        assert_eq!(run("[].first"), range(0, 0));
        assert_eq!(run("[].max"), range(0, 0));
        assert_eq!(run("name.substring(2, 6)"), range(6, 5));
        assert_eq!(run("name.substring(3, 2)"), range(2, 5));
        assert_eq!(run("name.substring(-1, 2)"), range(-1, 5));
        assert!(matches!(run(r#""12a".to_i"#), Err(EvalError::Invalid(_))));
        assert!(matches!(run(r#""12".to_i(1)"#), Err(EvalError::Invalid(_))));
        assert!(matches!(
            run(r#""12".to_i(37)"#),
            Err(EvalError::Invalid(_))
        ));
        assert!(matches!(
            run(r#"magic.to_s("utf-8")"#),
            Err(EvalError::Invalid(_))
        ));
        assert!(matches!(
            run(r#"magic.to_s("koi8-u")"#),
            Err(EvalError::Unsupported(_))
        ));
        for src in [
            "1.length",
            "name.to_s",
            "name.substring(1)",
            "sizes.to_i",
            "1.to_s(2)",
        ] {
            assert!(
                matches!(run(src), Err(EvalError::UnknownMember { .. })),
                "{src}"
            );
        }
    }

    #[test]
    fn environment() {
        assert_eq!(int("_root.hdr.len + sizeof<hdr>"), 32);
        assert_eq!(int("bitsizeof<hdr>"), 96);
        assert_eq!(int("_root.hdr.as<hdr>.len"), 20);
        assert_eq!(
            run("missing"),
            Err(EvalError::UnknownName("missing".into()))
        );
        assert_eq!(
            run("_root.hdr.nope"),
            Err(EvalError::UnknownMember {
                on: "object",
                name: "nope".into()
            })
        );
        assert!(matches!(
            run("_root.hdr.len()"),
            Err(EvalError::UnknownMember { .. })
        ));
        assert!(matches!(
            run("sizeof<nope>"),
            Err(EvalError::Unsupported(_))
        ));
        assert!(matches!(run("nope::x"), Err(EvalError::Unsupported(_))));
    }

    /// An environment that hands out objects for values, as one that does
    /// not copy them does: 1 for an array, 2 for bytes. It has no 3.
    struct Lent;

    impl Env for Lent {
        fn name(&self, name: &str) -> Result<Value, EvalError> {
            Ok(match name {
                "list" => Value::Obj(1),
                "bytes" => Value::Obj(2),
                _ => Value::Obj(3),
            })
        }

        fn member(&self, obj: u64, name: &str) -> Result<Value, EvalError> {
            match (obj, name) {
                (1, "size") => Ok(Int(1000)),
                _ => method(self.whole(Value::Obj(obj))?, name, &[]),
            }
        }

        fn whole(&self, value: Value) -> Result<Value, EvalError> {
            Ok(match value {
                Value::Obj(1) => Value::Array(vec![Int(7), Int(9)]),
                Value::Obj(2) => Value::Bytes(vec![7, 9]),
                Value::Obj(_) => return Err(EvalError::Invalid("three".into())),
                value => value,
            })
        }

        fn element(&self, obj: u64, index: i128) -> Option<Result<Value, EvalError>> {
            (obj == 1).then_some(Ok(Int(index + 100)))
        }

        fn size_of_named(&self, named: &Expr) -> Option<Result<Value, EvalError>> {
            (*named == Expr::Name("bytes".into())).then_some(Ok(Int(55)))
        }

        fn lists_are_bytes(&self) -> bool {
            true
        }
    }

    #[test]
    fn a_value_that_stands_for_another_is_looked_at_only_when_it_must_be() {
        let run = |src: &str| eval(&parse(src).unwrap(), &Lent);
        // What the environment answers for by itself.
        assert_eq!(run("list"), Ok(Value::Obj(1)));
        assert_eq!(run("list.size"), Ok(Int(1000)));
        assert_eq!(run("list[1]"), Ok(Int(101)));
        assert_eq!(run("bytes._sizeof"), Ok(Int(55)));
        assert!(run("list._sizeof").is_err());
        assert_eq!(run("true ? list : bytes"), Ok(Value::Obj(1)));
        // What needs the value.
        assert_eq!(run("list.last"), Ok(Int(9)));
        assert_eq!(run("bytes[1]"), Ok(Int(9)));
        assert_eq!(run("bytes == list"), Ok(Bool(true)));
        assert_eq!(run("bytes < [7, 10]"), Ok(Bool(true)));
        assert_eq!(run(r#"bytes.to_s("ASCII")"#), Ok(Str("\u{7}\t".into())));
        assert_eq!(
            run("[bytes, 1]"),
            Ok(Value::Array(vec![Value::Bytes(vec![7, 9]), Int(1)]))
        );
        let three = Err(EvalError::Invalid("three".into()));
        for src in [
            "other + 1",
            "1 + other",
            "-other",
            "other and true",
            "true and other",
            "other or true",
            "false or other",
            "other ? 1 : 2",
            "other[0]",
            "list[other]",
            "[other]",
            "other.f(1)",
            "bytes.to_s(other)",
            "f\"{other}\"",
        ] {
            assert_eq!(run(src), three, "{src}");
        }
    }

    #[test]
    fn a_list_that_is_written_out_is_bytes_where_the_environment_says_so() {
        let run = |src: &str| eval(&parse(src).unwrap(), &Lent);
        let ints = |ints: &[i128]| Value::Array(ints.iter().copied().map(Int).collect());
        assert_eq!(run("[0, 255]"), Ok(Value::Bytes(vec![0, 255])));
        // Not one that a byte does not hold, that is worked out, or of
        // nothing.
        assert_eq!(run("[0, 256]"), Ok(ints(&[0, 256])));
        assert_eq!(run("[0, -1]"), Ok(ints(&[0, -1])));
        assert_eq!(run("[0, 1 + 1]"), Ok(ints(&[0, 2])));
        assert_eq!(run("[]"), Ok(ints(&[])));
        // Nor anywhere else.
        let elsewhere = eval(&parse("[0, 255]").unwrap(), &File);
        assert_eq!(elsewhere, Ok(ints(&[0, 255])));
    }

    #[test]
    fn the_deepest_parsed_tree_evaluates() {
        let chain = format!("1{}", " + 1".repeat(MAX_DEPTH - 1));
        assert_eq!(int(&chain), MAX_DEPTH as i128);
    }

    #[test]
    fn a_hand_built_tree_that_is_too_deep_is_an_error() {
        let wrap = |n: usize| {
            (0..n).fold(Expr::Name("ratio".into()), |e, _| {
                Expr::Unary(UnOp::Neg, Box::new(e))
            })
        };
        assert!(eval(&wrap(MAX_DEPTH - 1), &File).is_ok());
        assert_eq!(eval(&wrap(MAX_DEPTH), &File), Err(EvalError::TooDeep));
    }
}
