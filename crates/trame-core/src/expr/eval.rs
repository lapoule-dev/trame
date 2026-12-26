use std::borrow::Cow;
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
    /// A value that a file has, asked for before that is read.
    NotYet(String),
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
            EvalError::NotYet(what) => write!(f, "not known yet: {what}"),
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

    /// Whether a value is that of something which has none, as an instance of
    /// Kaitai whose condition says no. It is equal to another such value and
    /// to nothing else, and it is a condition that does not hold.
    fn is_none(&self, value: &Value) -> bool {
        let _ = value;
        false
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

    /// Whether an expression would give a float, or a list of floats: the
    /// side of a `?:` that is not taken, when the other gave integers, or
    /// one list among others. By itself, the way it is written says it.
    fn is_float(&self, expr: &Expr) -> bool {
        writes_float(expr) == Some(true)
    }
}

/// Whether an expression gives a float, or a list of floats, when the way it
/// is written says it: nothing where that depends on what it names.
pub fn writes_float(expr: &Expr) -> Option<bool> {
    let (mut left, mut says) = (vec![expr], Some(false));
    while let Some(part) = left.pop() {
        match part {
            Expr::Float(_) => return Some(true),
            Expr::Unary(UnOp::Neg, of) => left.push(of),
            Expr::Binary(BinOp::Add | BinOp::Sub | BinOp::Mul | BinOp::Div | BinOp::Rem, a, b)
            | Expr::Ternary(_, a, b) => left.extend([&**a, &**b]),
            Expr::Array(items) => left.extend(items),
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

/// Works out an expression that is `depth` deep. It calls itself through one
/// function for each kind of expression, which holds what that kind needs and
/// no more: the less a level takes of the stack, the deeper they may be.
fn ev(expr: &Expr, env: &dyn Env, depth: usize) -> Result<Value, EvalError> {
    // Trees built by hand are not bounded by the parser.
    if depth > MAX_DEPTH {
        return Err(EvalError::TooDeep);
    }
    let inside = Inside {
        env,
        depth: depth + 1,
    };
    match expr {
        Expr::Int(v) => Ok(Value::Int(*v)),
        Expr::Float(v) => Ok(Value::Float(*v)),
        Expr::Str(s) => Ok(Value::Str(s.clone())),
        Expr::Bool(v) => Ok(Value::Bool(*v)),
        Expr::Name(name) => env.name(name),
        Expr::EnumLit { path, label } => env.enum_value(path, label),
        Expr::Array(items) => inside.list(items),
        Expr::Unary(op, a) => inside.unary(*op, a),
        Expr::Binary(op @ (BinOp::And | BinOp::Or), a, b) => inside.sides(*op, a, b),
        Expr::Binary(op, a, b) => inside.two(*op, a, b),
        Expr::Ternary(cond, a, b) => inside.either(cond, a, b),
        Expr::Member(base, name) => inside.member(base, name),
        Expr::Call(base, name, args) => inside.call(base, name, args),
        Expr::Index(base, index) => inside.element(base, index),
        Expr::Cast(base, ty) => inside.sub(base).and_then(|value| env.cast(value, ty)),
        Expr::SizeOf { ty, bits } => env.size_of(ty, *bits).map(Value::Int),
        Expr::Interp(parts) => inside.text(parts),
    }
}

/// What is inside an expression: what its names are, and how deep it is.
#[derive(Clone, Copy)]
struct Inside<'a> {
    env: &'a dyn Env,
    depth: usize,
}

impl Inside<'_> {
    fn sub(self, expr: &Expr) -> Result<Value, EvalError> {
        ev(expr, self.env, self.depth)
    }

    /// The same, for what looks at the value.
    fn seen(self, expr: &Expr) -> Result<Value, EvalError> {
        self.env.whole(self.sub(expr)?)
    }

    fn all_seen(self, exprs: &[Expr]) -> Result<Vec<Value>, EvalError> {
        exprs.iter().map(|expr| self.seen(expr)).collect()
    }

    /// A list that is written out.
    fn list(self, items: &[Expr]) -> Result<Value, EvalError> {
        let bytes = self.env.lists_are_bytes();
        if let Some(bytes) = bytes.then(|| listed(items)).flatten() {
            return Ok(Value::Bytes(bytes));
        }
        let item = |item| self.env.item(self.sub(item)?);
        let given = items.iter().map(item).collect::<Result<_, _>>()?;
        Ok(Value::Array(match bytes {
            true => alike(given, |of| self.env.is_float(&items[of])),
            false => given,
        }))
    }

    fn unary(self, op: UnOp, a: &Expr) -> Result<Value, EvalError> {
        let value = self.sub(a)?;
        match op {
            UnOp::Not if self.env.is_none(&value) => Ok(Value::Bool(true)),
            _ => unary(op, self.env.whole(value)?),
        }
    }

    /// `and` and `or` only evaluate what they need. Their value is that of
    /// the side that says what they are.
    fn sides(self, op: BinOp, a: &Expr, b: &Expr) -> Result<Value, EvalError> {
        match self.side(op, a)? {
            (_, holds) if holds == (op == BinOp::And) => Ok(self.side(op, b)?.0),
            (value, _) => Ok(value),
        }
    }

    /// What a side is worth, and whether it holds.
    fn side(self, op: BinOp, expr: &Expr) -> Result<(Value, bool), EvalError> {
        let value = self.sub(expr)?;
        if self.env.is_none(&value) {
            return Ok((value, false));
        }
        let name = match op {
            BinOp::And => "and",
            _ => "or",
        };
        let holds = truth(name, self.env.whole(value)?)?;
        Ok((Value::Bool(holds), holds))
    }

    fn two(self, op: BinOp, a: &Expr, b: &Expr) -> Result<Value, EvalError> {
        let (a, b) = (self.sub(a)?, self.sub(b)?);
        let (none, other) = (self.env.is_none(&a), self.env.is_none(&b));
        if !(none || other) || !op.is_equality() {
            return binary(op, self.env.whole(a)?, self.env.whole(b)?);
        }
        // What has a value has to be there to be compared.
        if !none {
            self.env.whole(a)?;
        }
        if !other {
            self.env.whole(b)?;
        }
        Ok(Value::Bool((none == other) == (op == BinOp::Eq)))
    }

    /// `?:` only evaluates the side that it takes.
    fn either(self, cond: &Expr, a: &Expr, b: &Expr) -> Result<Value, EvalError> {
        let (taken, other) = match self.holds(cond)? {
            true => (a, b),
            false => (b, a),
        };
        // An integer or a float is a float, whichever it is, and so are
        // those of a list or of another.
        let value = self.sub(taken)?;
        match value {
            Value::Str(_) | Value::Bool(_) | Value::Float(_) => Ok(value),
            _ if self.env.is_float(other) => Ok(floats(self.env.whole(value)?)),
            _ => Ok(value),
        }
    }

    fn holds(self, cond: &Expr) -> Result<bool, EvalError> {
        let cond = self.sub(cond)?;
        Ok(!self.env.is_none(&cond) && truth("?:", self.env.whole(cond)?)?)
    }

    fn member(self, base: &Expr, name: &str) -> Result<Value, EvalError> {
        if name == "_sizeof"
            && let Some(size) = self.env.size_of_named(base)
        {
            return size;
        }
        match self.sub(base)? {
            Value::Obj(obj) => self.env.member(obj, name),
            value => method(value, name, &[]),
        }
    }

    fn call(self, base: &Expr, name: &str, args: &[Expr]) -> Result<Value, EvalError> {
        let base = self.seen(base)?;
        method(base, name, &self.all_seen(args)?)
    }

    fn element(self, base: &Expr, index: &Expr) -> Result<Value, EvalError> {
        let (base, index) = (self.sub(base)?, self.seen(index)?);
        let element = match (&base, &index) {
            (Value::Obj(obj), Value::Int(at)) => self.env.element(*obj, *at),
            _ => None,
        };
        match element {
            Some(element) => element,
            None => index_into(self.env.whole(base)?, index),
        }
    }

    /// A string is put as it is and an integer in decimal, as `to_s` writes
    /// it. How a value of another kind is written is not known.
    fn text(self, parts: &[Expr]) -> Result<Value, EvalError> {
        let mut text = String::new();
        for part in parts {
            match self.seen(part)? {
                Value::Str(value) => text.push_str(&value),
                Value::Int(value) => text.push_str(&value.to_string()),
                other => return Err(mismatch("f\"\"", &[&other])),
            }
        }
        Ok(Value::Str(text))
    }
}

/// The items of a list that is written out, as Kaitai takes them: with a
/// float among them, a whole number is the nearest float. A list of floats
/// among lists does the same, whatever it holds: only `is_float`, given the
/// place of an item, says it of one that is empty.
fn alike(items: Vec<Value>, is_float: impl Fn(usize) -> bool) -> Vec<Value> {
    let float = |(at, item): (usize, &Value)| match item {
        Value::Float(_) => true,
        Value::Array(_) => is_float(at),
        _ => false,
    };
    match items.iter().enumerate().any(float) {
        true => items.into_iter().map(floats).collect(),
        false => items,
    }
}

/// A value whose whole numbers, in lists or not, are the nearest floats.
fn floats(value: Value) -> Value {
    match value {
        Value::Int(whole) => Value::Float(whole as f64),
        Value::Bytes(bytes) => {
            let float = |byte| Value::Float(f64::from(byte));
            Value::Array(bytes.into_iter().map(float).collect())
        }
        Value::Array(items) => Value::Array(items.into_iter().map(floats).collect()),
        value => value,
    }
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
        // One by one, as numbers when one of the two is bytes.
        (Bytes(_) | Array(_), Bytes(_) | Array(_)) => {
            if len(a) != len(b) {
                return Ok(false);
            }
            for (x, y) in items(a).zip(items(b)) {
                if !equal(op, &x, &y)? {
                    return Ok(false);
                }
            }
            true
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
        // No order is asked of them otherwise.
        (
            Enum { ty: one, value: x },
            Enum {
                ty: other,
                value: y,
            },
        ) if one == other && matches!(op, "min" | "max") => Some(x.cmp(y)),
        // The first items that differ say, then the sizes.
        (Bytes(_) | Array(_), Bytes(_) | Array(_)) => {
            for (x, y) in items(a).zip(items(b)) {
                match order(op, &x, &y)? {
                    Some(Ordering::Equal) => {}
                    stands => return Ok(stands),
                }
            }
            Some(len(a).cmp(&len(b)))
        }
        _ => return Err(mismatch(op, &[a, b])),
    })
}

/// The items of a list, or the numbers that bytes are.
fn items(list: &Value) -> impl Iterator<Item = Cow<'_, Value>> {
    let (bytes, items): (&[u8], &[Value]) = match list {
        Value::Bytes(bytes) => (bytes, &[]),
        Value::Array(items) => (&[], items),
        _ => (&[], &[]),
    };
    let bytes = bytes
        .iter()
        .map(|byte| Cow::Owned(Value::Int(i128::from(*byte))));
    bytes.chain(items.iter().map(Cow::Borrowed))
}

/// How many of them there are.
fn len(list: &Value) -> usize {
    match list {
        Value::Bytes(bytes) => bytes.len(),
        Value::Array(items) => items.len(),
        _ => 0,
    }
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

    #[track_caller]
    fn holds(all: &[&str]) {
        for src in all {
            assert_eq!(run(src), Ok(Bool(true)), "{src}");
        }
    }

    #[test]
    fn division_and_remainder_are_floored() {
        for (a, b, q, r) in [
            (7, 2, 3, 1),
            (-7, 2, -4, 1),
            (7, -2, -4, -1),
            (-7, -2, 3, -1),
            (6, 3, 2, 0),
            (-6, 3, -2, 0),
        ] {
            assert_eq!(run(&format!("({a}) / ({b})")), Ok(Int(q)), "{a} / {b}");
            assert_eq!(run(&format!("({a}) % ({b})")), Ok(Int(r)), "{a} % {b}");
            assert_eq!(q * b + r, a);
        }
        assert_eq!(run("1 / 0"), Err(EvalError::DivisionByZero));
        assert_eq!(run("1 % 0"), Err(EvalError::DivisionByZero));
    }

    #[test]
    fn integers_are_exact_or_fail() {
        let max = i128::MAX;
        let over = [
            format!("{max} + 1"),
            format!("-{max} - 2"),
            format!("{max} * 2"),
            format!("(-{max} - 1) / -1"),
            format!("-(-{max} - 1)"),
            "1 << 127".into(),
            "3 << 126".into(),
        ];
        for src in over {
            assert_eq!(run(&src), Err(EvalError::Overflow), "{src}");
        }
        holds(&[
            "0xffff_ffff_ffff_ffff + 1 == 18446744073709551616",
            "1 << 126 == 85070591730234615865843651857942052864",
            "0 << 1000 == 0",
            "-1 >> 1000 == -1",
            "5 >> 1000 == 0",
            "-8 >> 1 == -4",
            "0b1100 & 0b1010 == 0b1000",
            "0b1100 | 0b1010 == 0b1110",
            "0b1100 ^ 0b1010 == 0b0110",
            "~0 == -1",
        ]);
        for src in ["1 << -1", "1 >> -1"] {
            assert!(matches!(run(src), Err(EvalError::Invalid(_))), "{src}");
        }
    }

    #[test]
    fn floats_mix_with_integers() {
        for (src, float) in [("ratio * 2", 5.0), ("1 / 2.0", 0.5), ("ratio % 2", 0.5)] {
            assert_eq!(run(src), Ok(Value::Float(float)), "{src}");
        }
        holds(&[
            "ratio.to_i == 2",
            "(0 - ratio).to_i == -2",
            "ratio > 2 and 2 < ratio and ratio == 2.5 and 3 == 3.0",
        ]);
        assert_eq!(run("(1e300 * 1e300).to_i"), Err(EvalError::Overflow));
    }

    #[test]
    fn logic_only_evaluates_what_it_needs() {
        holds(&[
            "not (false and 1 / 0 == 0)",
            "true or 1 / 0 == 0",
            "(true ? 1 : 1 / 0) == 1",
            "(false ? missing : 2) == 2",
            "not false and not (1 > 2)",
        ]);
        assert_eq!(run("true and 1 / 0 == 0"), Err(EvalError::DivisionByZero));
    }

    #[test]
    fn comparisons() {
        holds(&[
            "1 < 2 and 2 <= 2 and 3 > 2 and 2 >= 2 and 1 != 2",
            r#""abc" < "abd" and "a" + "b" == "ab""#,
            "magic == [0x89, 0x50, 0x4e, 0x47]",
            "[0x89, 0x50] != magic",
            "[1, [2, 3.0]] == [1, [2, 3]]",
            "kind == block::kind::end and kind != block::kind::data",
            // NaN is not ordered and not equal to itself.
            "(1e300 * 1e300 - 1e300 * 1e300) != (1e300 * 1e300 - 1e300 * 1e300)",
            "not ((1e300 * 1e300 - 1e300 * 1e300) <= 1)",
        ]);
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
            ("magic == [magic[0], true, 1, 1]", "=="),
            ("sizes[true]", "[]"),
            ("1[0]", "[]"),
            ("ratio & 1", "&"),
        ] {
            match run(src) {
                Err(EvalError::Type { op: got, .. }) => assert_eq!(got, op, "{src}"),
                other => panic!("{src}: {other:?}"),
            }
        }
    }

    #[test]
    fn methods() {
        holds(&[
            "42.to_s == '42'",
            "true.to_i == 1 and false.to_i == 0",
            "kind.to_i == 3",
            "name.length == 5",
            "name.reverse == 'olléh'",
            "name.substring(1, 3) == 'él'",
            "name.substring(5, 5) == ''",
            "'-12'.to_i == -12 and 'ff'.to_i(16) == 255 and '101'.to_i(2) == 5",
            "magic.length == 4 and magic.first == 0x89 and magic.last == 0x47",
            "magic.min == 0x47 and magic.max == 0x89",
            "sizes.size == 3 and sizes.first == 4 and sizes.last == 8",
            "sizes.min == 4 and sizes.max == 16 and sizes[1] == 16",
            "[80, 78, 71].min == 71",
            // The encodings that text is read in, by any of their names.
            r#"magic.to_s("utf-16") == "\u8950\u4e47""#,
            r#"magic.to_s("latin1") == "\u0089PNG""#,
            r#"magic.to_s("IBM437") == "ëPNG""#,
            r#"magic.to_s("cp1252") == "‰PNG""#,
        ]);
        assert_eq!(run("[1.5, 2].max"), Ok(Int(2)));
    }

    #[test]
    fn methods_reject_bad_input() {
        for (src, index, len) in [
            ("sizes[3]", 3, 3),
            ("sizes[-1]", -1, 3),
            ("magic[4]", 4, 4),
            ("[].first", 0, 0),
            ("[].max", 0, 0),
            ("name.substring(2, 6)", 6, 5),
            ("name.substring(3, 2)", 2, 5),
            ("name.substring(-1, 2)", -1, 5),
        ] {
            assert_eq!(run(src), Err(EvalError::IndexOutOfRange { index, len }));
        }
        let ascii = Err(EvalError::Invalid("ASCII text".into()));
        assert_eq!(run(r#"magic.to_s("ascii")"#), ascii);
        for src in [
            r#""12a".to_i"#,
            r#""12".to_i(1)"#,
            r#""12".to_i(37)"#,
            r#"magic.to_s("utf-8")"#,
        ] {
            assert!(matches!(run(src), Err(EvalError::Invalid(_))), "{src}");
        }
        let unsupported = run(r#"magic.to_s("koi8-u")"#);
        assert!(matches!(unsupported, Err(EvalError::Unsupported(_))));
        for src in [
            "1.length",
            "name.to_s",
            "name.substring(1)",
            "sizes.to_i",
            "1.to_s(2)",
        ] {
            let refused = matches!(run(src), Err(EvalError::UnknownMember { .. }));
            assert!(refused, "{src}");
        }
    }

    #[test]
    fn environment() {
        holds(&[
            "_root.hdr.len + sizeof<hdr> == 32",
            "bitsizeof<hdr> == 96",
            "_root.hdr.as<hdr>.len == 20",
        ]);
        let missing = Err(EvalError::UnknownName("missing".into()));
        assert_eq!(run("missing"), missing);
        let nope = EvalError::UnknownMember {
            on: "object",
            name: "nope".into(),
        };
        assert_eq!(run("_root.hdr.nope"), Err(nope));
        let called = run("_root.hdr.len()");
        assert!(matches!(called, Err(EvalError::UnknownMember { .. })));
        for src in ["sizeof<nope>", "nope::x"] {
            assert!(matches!(run(src), Err(EvalError::Unsupported(_))), "{src}");
        }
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
        assert_eq!(run(&chain), Ok(Int(MAX_DEPTH as i128)));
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
