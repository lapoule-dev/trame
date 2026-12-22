//! The expression language: exact integers, floats, booleans, strings,
//! arrays and enum values, with arithmetic, bitwise, comparison, logical and
//! ternary operators, member access, method calls, indexing and casts.
//!
//! Operator precedence, lowest first:
//! `?:`, `or`, `and`, `not`, comparisons, `|`, `^`, `&`, `<< >>`, `+ -`,
//! `* / %`, unary `- ~ +`, postfix (`.name`, `.name(args)`, `[i]`,
//! `.as<type>`).

/// Deepest expression tree the parser builds. Code that walks a tree
/// recursively relies on this bound to keep hostile input from overflowing
/// the stack.
pub const MAX_DEPTH: usize = 64;

mod ast;
mod lex;
mod parse;

pub use ast::{BinOp, Expr, UnOp};
pub use parse::{ParseError, parse};
