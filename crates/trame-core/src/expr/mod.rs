//! The expression language: exact integers, floats, booleans, strings, byte
//! strings, arrays and enum values, with arithmetic, bitwise, comparison,
//! logical and ternary operators, member access, method calls, indexing and
//! casts.
//!
//! A string in single quotes is taken as it is. One in double quotes has
//! escapes. One written `f"..."` has values inside it: `f"n={n + 1}"` is
//! `n=` followed by what `n + 1` gives. Between `{` and `}` stands any
//! expression, strings included; in the text around the values a brace is
//! written as an escape.
//!
//! Operator precedence, lowest first:
//! `?:`, `or`, `and`, `not`, comparisons, `|`, `^`, `&`, `<< >>`, `+ -`,
//! `* / %`, unary `- ~ +`, postfix (`.name`, `.name(args)`, `[i]`,
//! `.as<type>`).
//!
//! Integers are exact (`i128`, every operation checked). `/` and `%` on
//! integers are floored: the remainder has the sign of the divisor, and so
//! has that of floats, which never fails.

/// Deepest expression tree the parser builds and the evaluator walks. Both
/// recurse, so this bound keeps hostile input from overflowing the stack.
/// Measured cost of one level in the evaluator: about 10 KB of stack in a
/// debug build, 1 KB in release.
pub const MAX_DEPTH: usize = 64;

mod ast;
mod eval;
mod lex;
mod parse;
mod stored;

pub use ast::{BinOp, Expr, UnOp};
pub(crate) use eval::method;
pub use eval::{Env, EvalError, Value, equal, eval, writes_float};
pub use parse::{ParseError, parse};
pub use stored::parse_stored;
