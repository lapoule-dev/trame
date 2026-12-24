//! What [`Typing`] says that an expression is, and what [`eval`] gives of
//! it: the same, for expressions drawn at random over a value of each kind.

use std::cell::Cell;

use trame_core::expr::{Env, EvalError, Expr, Value, eval, parse};
use trame_core::model::{Attr, Enum, Extent, Library, Number, Repeat, Size, Type, What};
use trame_core::prim::Prim;
use trame_core::typing::{Kind, Scope, Typing, Wrong};
use trame_testing::drawn::{Choices, drawn};
use trame_testing::model::ty;

/// The fields that the expressions name: whole numbers, floats, a boolean, a
/// string, bytes, lists of three kinds and a value of an enum.
fn library() -> Library {
    let number = |name| What::Number(Number::Exact(Prim::from_name(name).unwrap()));
    let string = What::Str {
        encoding: Some("UTF-8".into()),
        zero_ended: true,
    };
    let bit = What::Bits {
        width: 1,
        order: None,
    };
    let field = |id: &str, what| Attr {
        id: Some(id.into()),
        ..Attr::new(what)
    };
    let many = |id, what| Attr {
        repeat: Some(Repeat::Times(Expr::Int(3))),
        ..field(id, what)
    };
    let seq = vec![
        field("n", number("u1")),
        field("m", number("s2le")),
        field("x", number("f8le")),
        field("t", bit),
        field("s", string.clone()),
        Attr {
            extent: Some(Extent::Sized {
                size: Size::Bytes(Expr::Int(3)),
                terminator: None,
                pad_right: None,
            }),
            ..field("b", What::Bytes)
        },
        many("l", number("u2le")),
        many("fl", number("f4le")),
        many("sl", string),
        Attr {
            enum_name: Some(vec!["animals".into()]),
            ..field("e", number("u1"))
        },
    ];
    Library::alone(Type {
        enums: vec![Enum {
            id: "animals".into(),
            values: [(1, "cat".to_string()), (7, "dog".to_string())].into(),
        }],
        ..ty("root", seq)
    })
}

/// The values of those fields.
struct Fields<'a>(&'a Typing<'a>);

impl Env for Fields<'_> {
    fn name(&self, name: &str) -> Result<Value, EvalError> {
        let text = |text: &str| Value::Str(text.into());
        Ok(match name {
            "n" => Value::Int(7),
            "m" => Value::Int(-300),
            "x" => Value::Float(2.5),
            "t" => Value::Bool(true),
            "s" => text("12é"),
            "b" => Value::Bytes(vec![49, 0, 200]),
            "l" => Value::Array(vec![Value::Int(300), Value::Int(1), Value::Int(2)]),
            "fl" => Value::Array(vec![Value::Float(0.5), Value::Float(-1.0)]),
            "sl" => Value::Array(vec![text("a"), text("")]),
            "e" => self.enum_value(&[], "dog")?,
            _ => return Err(EvalError::UnknownName(name.into())),
        })
    }

    fn enum_value(&self, _: &[String], label: &str) -> Result<Value, EvalError> {
        Ok(Value::Enum {
            ty: "animals".into(),
            value: if label == "cat" { 1 } else { 7 },
        })
    }

    fn lists_are_bytes(&self) -> bool {
        true
    }

    fn is_float(&self, expr: &Expr) -> bool {
        matches!(self.0.kind(&Scope::of(0), expr), Ok(Kind::Float))
    }
}

/// What an expression is drawn to be.
#[derive(Clone, Copy, Debug, PartialEq)]
enum To {
    Int,
    Float,
    Bool,
    Str,
    Bytes,
    Ints,
    Floats,
    Strs,
    Enum,
}
use To::*;
const ALL: [To; 9] = [Int, Float, Bool, Str, Bytes, Ints, Floats, Strs, Enum];

/// An expression of a kind, or of another one now and then.
fn of(c: &mut Choices, to: To, depth: usize) -> String {
    let to = match c.one_in(24) {
        true => c.pick(&ALL),
        false => to,
    };
    let alone: &[&str] = match to {
        Int => &["n", "m", "0", "2", "-1", "255", "300", "16"],
        Float => &["x", "0.5", "-1.5", "0.0"],
        Bool => &["t", "false"],
        Str => &["s", "'7'", "''", "\"\\u00e9a\"", "'ff'"],
        Bytes => &["b", "[49, 50]", "[255]"],
        Ints => &["l", "[n, 300]", "[1, 2, 3]", "[m]"],
        Floats => &["fl", "[0.5]", "[1, x]", "[x, 2]"],
        Strs => &["sl", "['b', 'a']"],
        Enum => &["e", "animals::cat", "animals::dog"],
    };
    if depth == 0 || c.below(4) == 0 {
        return c.pick(alone).into();
    }
    let what = c.below(8);
    let a = |c: &mut Choices, to| of(c, to, depth - 1);
    let list = |c: &mut Choices| c.pick(&[Ints, Bytes, Floats, Strs]);
    if what == 7 {
        return format!("({} ? {} : {})", a(c, Bool), a(c, to), a(c, to));
    }
    match (to, what) {
        (Int, 0) => {
            let (one, op, two) = (a(c, Int), c.pick(&["+", "-", "*", "/", "%"]), a(c, Int));
            format!("({one} {op} {two})")
        }
        (Int, 1) => {
            let (one, op, two) = (a(c, Int), c.pick(&["&", "|", "^", "<<", ">>"]), a(c, Int));
            format!("({one} {op} {two})")
        }
        (Int, 2) => format!("{}({})", c.pick(&["-", "~"]), a(c, Int)),
        (Int, 3) => {
            let base = list(c);
            format!("{}.{}", a(c, base), c.pick(&["size", "length"]))
        }
        (Int, 4) => {
            let (base, name) = c.pick(&[
                (Str, "to_i"),
                (Float, "to_i"),
                (Bool, "to_i"),
                (Enum, "to_i"),
                (Str, "to_i(16)"),
                (Str, "length"),
                (Bytes, "index_of(n)"),
            ]);
            format!("({}).{name}", a(c, base))
        }
        (Int, 5 | 7..) => {
            let base = c.pick(&[Bytes, Ints]);
            format!("{}[{}]", a(c, base), a(c, Int))
        }
        (Int | Float | Str, 6) => {
            let base = match to {
                Int => c.pick(&[Bytes, Ints]),
                Float => Floats,
                _ => Strs,
            };
            let name = c.pick(&["first", "last", "min", "max"]);
            format!("{}.{name}", a(c, base))
        }
        (Float, 0..=3) => {
            let (one, two) = c.pick(&[(Float, Float), (Float, Int), (Int, Float)]);
            let op = c.pick(&["+", "-", "*", "/", "%"]);
            format!("({} {op} {})", a(c, one), a(c, two))
        }
        (Float, 4) => format!("-({})", a(c, Float)),
        (Float, _) => format!("{}[{}]", a(c, Floats), a(c, Int)),
        (Bool, 0..=3) => {
            let one = c.pick(&ALL);
            let two = match one {
                Int | Float => c.pick(&[Int, Float]),
                Ints | Bytes => c.pick(&[Ints, Bytes]),
                _ => one,
            };
            let op = c.pick(&["==", "!=", "<", "<=", ">", ">="]);
            format!("({} {op} {})", a(c, one), a(c, two))
        }
        (Bool, 4 | 5) => format!("({} {} {})", a(c, Bool), c.pick(&["and", "or"]), a(c, Bool)),
        (Bool, _) => format!("(not {})", a(c, Bool)),
        (Str, 0) => format!("({} + {})", a(c, Str), a(c, Str)),
        (Str, 1) => format!("({}).to_s", a(c, Int)),
        (Str, 2) => {
            let name = c.pick(&["UTF-8", "ASCII", "UTF-16LE", "EBCDIC"]);
            format!("{}.to_s(\"{name}\")", a(c, Bytes))
        }
        (Str, 3) => format!("({}).substring({}, {})", a(c, Str), a(c, Int), a(c, Int)),
        (Str, 4) => format!("({}).reverse", a(c, Str)),
        (Str, _) => format!("f\"a{{{}}}{{{}}}\"", a(c, Str), a(c, Int)),
        (Bytes, 0..=3) => {
            let name = c.pick(&["UTF-8", "ASCII", "UTF-16BE"]);
            format!("({}).to_b(\"{name}\")", a(c, Str))
        }
        (Bytes, _) => format!("[{}, 9]", a(c, Int)),
        (Ints, _) => format!("[{}, {}]", a(c, Int), a(c, Int)),
        (Floats, _) => format!("[{}, {}]", a(c, Float), a(c, Float)),
        (Strs, _) => format!("[{}, {}]", a(c, Str), a(c, Str)),
        (Enum, _) => c.pick(alone).into(),
    }
}

/// Whether a value is what a kind says.
fn fits(kind: &Kind, value: &Value) -> bool {
    match (kind, value) {
        (Kind::Unknown, _) => true,
        (Kind::Int, Value::Int(_))
        | (Kind::Float, Value::Float(_))
        | (Kind::Bool, Value::Bool(_))
        | (Kind::Str, Value::Str(_))
        | (Kind::Bytes | Kind::Numbers, Value::Bytes(_))
        | (Kind::Enum(_), Value::Enum { .. }) => true,
        // Numbers that are bytes, one by one.
        (Kind::Numbers | Kind::Bytes, Value::Array(items)) => {
            items.iter().all(|item| fits(&Kind::Int, item))
        }
        (Kind::List(of), Value::Bytes(_)) => fits(of, &Value::Int(0)),
        (Kind::List(of), Value::Array(items)) => items.iter().all(|item| fits(of, item)),
        _ => false,
    }
}

/// Whether a list of floats stands beside one of whole numbers. A kind says
/// that either is then a list of floats, as a float beside a whole number
/// makes a float of it, and that bytes are compared with it: the evaluator
/// leaves whole numbers as they are, and refuses the bytes.
fn apart(typing: &Typing, expr: &Expr) -> bool {
    let parts = expr.parts();
    let kinds = || {
        parts
            .iter()
            .filter_map(|part| typing.kind(&Scope::of(0), part).ok())
    };
    let floats = |kind: Kind| matches!(kind, Kind::List(of) if matches!(*of, Kind::Float));
    let whole = |kind: Kind| match kind {
        Kind::Bytes | Kind::Numbers => true,
        Kind::List(of) => matches!(*of, Kind::Int),
        _ => false,
    };
    (kinds().any(floats) && kinds().any(whole)) || parts.into_iter().any(|part| apart(typing, part))
}

#[test]
fn an_expression_gives_what_its_kind_says() {
    let library = library();
    let typing = Typing::of(&library);
    let (env, at) = (Fields(&typing), Scope::of(0));
    // How many gave a value of each kind that was drawn, gave none for what
    // the values are, and are refused.
    let seen: [Cell<usize>; 11] = Default::default();
    drawn(12_000, 40, |c| {
        let to = c.pick(&ALL);
        let text = of(c, to, 3);
        let tree = parse(&text).unwrap_or_else(|error| panic!("{text}: {error}"));
        if apart(&typing, &tree) {
            return;
        }
        let (kind, value) = (typing.kind(&at, &tree), eval(&tree, &env));
        let count = match (&kind, &value) {
            (Ok(kind), Ok(value)) => {
                assert!(fits(kind, value), "{text}: {kind:?} but {value:?}");
                to as usize
            }
            (Ok(kind), Err(error)) => {
                let on_values = matches!(
                    error,
                    EvalError::Overflow
                        | EvalError::DivisionByZero
                        | EvalError::IndexOutOfRange { .. }
                        | EvalError::Invalid(_)
                        | EvalError::Unsupported(_)
                );
                let on_values = on_values
                    || match error {
                        // A list of numbers is one of bytes when they are such.
                        EvalError::UnknownMember { on: "array", name } => {
                            name == "to_s" || name == "index_of"
                        }
                        // The values of an enum have no order, which their
                        // kind does not say of the least of a list.
                        EvalError::Type { op, got } => {
                            ["min", "max"].contains(op) && got == "enum and enum"
                        }
                        _ => false,
                    };
                assert!(on_values, "{text}: {kind:?} but {error}");
                9
            }
            (Err(wrong), value) => {
                // What is worked out only when it is wanted may be left.
                let left = ["?", " and ", " or "].iter().any(|op| text.contains(op));
                // Two lists that are not as long differ whatever they hold.
                let loose = match wrong {
                    Wrong::NotAlike { .. } => true,
                    Wrong::NotCompared { one, .. } => one.contains("list"),
                    _ => false,
                };
                assert!(
                    left || loose || value.is_err(),
                    "{text}: {wrong} but {value:?}"
                );
                10
            }
        };
        seen[count].set(seen[count].get() + 1);
    });
    assert!(seen.iter().all(|seen| seen.get() > 100), "{seen:?}");
}
