use std::cmp::Ordering;
use std::fmt;

use super::MAX_DEPTH;
use super::ast::{BinOp, Expr, UnOp};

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
    Ok(match expr {
        Expr::Int(v) => Value::Int(*v),
        Expr::Float(v) => Value::Float(*v),
        Expr::Str(s) => Value::Str(s.clone()),
        Expr::Bool(v) => Value::Bool(*v),
        Expr::Name(name) => env.name(name)?,
        Expr::EnumLit { path, label } => env.enum_value(path, label)?,
        Expr::Array(items) => Value::Array(items.iter().map(sub).collect::<Result<_, _>>()?),
        Expr::Unary(op, a) => unary(*op, sub(a)?)?,
        // `and`, `or` and `?:` only evaluate what they need.
        Expr::Binary(BinOp::And, a, b) => {
            Value::Bool(truth("and", sub(a)?)? && truth("and", sub(b)?)?)
        }
        Expr::Binary(BinOp::Or, a, b) => {
            Value::Bool(truth("or", sub(a)?)? || truth("or", sub(b)?)?)
        }
        Expr::Binary(op, a, b) => binary(*op, sub(a)?, sub(b)?)?,
        Expr::Ternary(cond, a, b) => {
            if truth("?:", sub(cond)?)? {
                sub(a)?
            } else {
                sub(b)?
            }
        }
        Expr::Member(base, name) => match sub(base)? {
            Value::Obj(obj) => env.member(obj, name)?,
            value => method(value, name, &[])?,
        },
        Expr::Call(base, name, args) => {
            let base = sub(base)?;
            let args: Vec<Value> = args.iter().map(sub).collect::<Result<_, _>>()?;
            method(base, name, &args)?
        }
        Expr::Index(base, index) => index_into(sub(base)?, sub(index)?)?,
        Expr::Cast(base, ty) => env.cast(sub(base)?, ty)?,
        Expr::SizeOf { ty, bits } => Value::Int(env.size_of(ty, *bits)?),
        // A string is put as it is and an integer in decimal, as `to_s`
        // writes it. How a value of another kind is written is not known.
        Expr::Interp(parts) => {
            let mut text = String::new();
            for part in parts {
                match sub(part)? {
                    Value::Str(value) => text.push_str(&value),
                    Value::Int(value) => text.push_str(&value.to_string()),
                    other => return Err(mismatch("f\"\"", &[&other])),
                }
            }
            Value::Str(text)
        }
    })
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
        (Add | Sub | Mul | Div, _, _) => match (as_f64(&a), as_f64(&b)) {
            (Some(x), Some(y)) => Value::Float(match op {
                Add => x + y,
                Sub => x - y,
                Mul => x * y,
                _ => x / y,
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
fn equal(op: &'static str, a: &Value, b: &Value) -> Result<bool, EvalError> {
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
        (Str(x), Str(y)) => Some(x.cmp(y)),
        (Bytes(x), Bytes(y)) => Some(x.cmp(y)),
        _ => return Err(mismatch(op, &[a, b])),
    })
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

fn method(base: Value, name: &str, args: &[Value]) -> Result<Value, EvalError> {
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

        (Bytes(b), "length" | "size", []) => Int(b.len() as i128),
        (Bytes(b), "first", []) => Int(i128::from(*b.first().ok_or(empty(0))?)),
        (Bytes(b), "last", []) => Int(i128::from(*b.last().ok_or(empty(0))?)),
        (Bytes(b), "min", []) => Int(i128::from(*b.iter().min().ok_or(empty(0))?)),
        (Bytes(b), "max", []) => Int(i128::from(*b.iter().max().ok_or(empty(0))?)),
        (Bytes(b), "to_s", [Str(encoding)]) => Str(decode(b, encoding)?),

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

fn decode(bytes: &[u8], encoding: &str) -> Result<String, EvalError> {
    let ascii_only = match encoding.to_ascii_uppercase().as_str() {
        "ASCII" | "US-ASCII" => true,
        "UTF-8" | "UTF8" => false,
        _ => return Err(EvalError::Unsupported(format!("encoding {encoding:?}"))),
    };
    if ascii_only && !bytes.is_ascii() {
        return Err(EvalError::Invalid("ASCII text".into()));
    }
    String::from_utf8(bytes.to_vec()).map_err(|_| EvalError::Invalid(format!("{encoding} text")))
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
        assert!(matches!(
            run("ratio % 2"),
            Err(EvalError::Type { op: "%", .. })
        ));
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
            run(r#"magic.to_s("latin1")"#),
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
