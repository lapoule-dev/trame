use std::fmt;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum UnOp {
    Neg,
    BitNot,
    Not,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum BinOp {
    Add,
    Sub,
    Mul,
    Div,
    Rem,
    Shl,
    Shr,
    BitAnd,
    BitOr,
    BitXor,
    Eq,
    Ne,
    Lt,
    Le,
    Gt,
    Ge,
    And,
    Or,
}

impl BinOp {
    pub fn symbol(self) -> &'static str {
        match self {
            BinOp::Add => "+",
            BinOp::Sub => "-",
            BinOp::Mul => "*",
            BinOp::Div => "/",
            BinOp::Rem => "%",
            BinOp::Shl => "<<",
            BinOp::Shr => ">>",
            BinOp::BitAnd => "&",
            BinOp::BitOr => "|",
            BinOp::BitXor => "^",
            BinOp::Eq => "==",
            BinOp::Ne => "!=",
            BinOp::Lt => "<",
            BinOp::Le => "<=",
            BinOp::Gt => ">",
            BinOp::Ge => ">=",
            BinOp::And => "and",
            BinOp::Or => "or",
        }
    }

    /// Whether it says that two values are the same, or that they are not.
    pub fn is_equality(self) -> bool {
        matches!(self, BinOp::Eq | BinOp::Ne)
    }
}

/// An expression. Names such as `_root`, `_parent`, `_io`, `_index` and `_`
/// are ordinary [`Expr::Name`]s: the environment gives them their meaning.
#[derive(Debug, Clone, PartialEq)]
pub enum Expr {
    Int(i128),
    Float(f64),
    Str(String),
    Bool(bool),
    Name(String),
    /// `path::to::enum::label`. The path starts with an empty name when it
    /// is written with a leading `::`: the types it goes through are then
    /// looked for from the first type of the description.
    EnumLit {
        path: Vec<String>,
        label: String,
    },
    Array(Vec<Expr>),
    Unary(UnOp, Box<Expr>),
    Binary(BinOp, Box<Expr>, Box<Expr>),
    Ternary(Box<Expr>, Box<Expr>, Box<Expr>),
    /// `base.name`: a field, an instance, or a method without arguments.
    Member(Box<Expr>, String),
    /// `base.name(args)`
    Call(Box<Expr>, String, Vec<Expr>),
    Index(Box<Expr>, Box<Expr>),
    /// `base.as<type>`. The type is kept as it is written: a leading `::`
    /// says that it is looked for from the first type of the description.
    Cast(Box<Expr>, String),
    /// `sizeof<type>` or `bitsizeof<type>`, with the type as in a cast.
    SizeOf {
        ty: String,
        bits: bool,
    },
    /// `f"text{value}text"`: a string with values inside it. Its parts are
    /// in the order they are written: a part that is an [`Expr::Str`] is
    /// text as it stands, any other is a value, whose text is put there.
    /// A value written as a literal string is text like any other, so
    /// [`super::parse`] gives no empty text and no two texts in a row.
    Interp(Vec<Expr>),
}

impl Expr {
    /// What it is made of, in the order it is written.
    pub fn parts(&self) -> Vec<&Expr> {
        match self {
            Expr::Int(_)
            | Expr::Float(_)
            | Expr::Str(_)
            | Expr::Bool(_)
            | Expr::Name(_)
            | Expr::EnumLit { .. }
            | Expr::SizeOf { .. } => Vec::new(),
            Expr::Array(items) | Expr::Interp(items) => items.iter().collect(),
            Expr::Unary(_, inner) | Expr::Member(inner, _) | Expr::Cast(inner, _) => vec![inner],
            Expr::Binary(_, a, b) | Expr::Index(a, b) => vec![a, b],
            Expr::Ternary(cond, then, other) => vec![cond, then, other],
            Expr::Call(base, _, args) => std::iter::once(&**base).chain(args).collect(),
        }
    }

    /// The same, to change them.
    pub fn parts_mut(&mut self) -> Vec<&mut Expr> {
        match self {
            Expr::Int(_)
            | Expr::Float(_)
            | Expr::Str(_)
            | Expr::Bool(_)
            | Expr::Name(_)
            | Expr::EnumLit { .. }
            | Expr::SizeOf { .. } => Vec::new(),
            Expr::Array(items) | Expr::Interp(items) => items.iter_mut().collect(),
            Expr::Unary(_, inner) | Expr::Member(inner, _) | Expr::Cast(inner, _) => vec![inner],
            Expr::Binary(_, a, b) | Expr::Index(a, b) => vec![a, b],
            Expr::Ternary(cond, then, other) => vec![cond, then, other],
            Expr::Call(base, _, args) => std::iter::once(&mut **base).chain(args).collect(),
        }
    }

    /// Puts what `with` gives in place of each part, or of the whole, that
    /// it gives something for. What is put there is not looked at again.
    pub fn put(&mut self, with: &dyn Fn(&Expr) -> Option<Expr>) {
        let mut todo = vec![self];
        while let Some(expr) = todo.pop() {
            match with(expr) {
                Some(value) => *expr = value,
                None => todo.extend(expr.parts_mut()),
            }
        }
    }
}

/// Adds text to the parts of a string with values inside it: to the text
/// they end with, when they end with one.
pub(super) fn add_text(parts: &mut Vec<Expr>, text: &str) {
    match parts.last_mut() {
        _ if text.is_empty() => {}
        Some(Expr::Str(last)) => last.push_str(text),
        _ => parts.push(Expr::Str(text.to_string())),
    }
}

/// Storage form: every nested operation is parenthesised. For any tree that
/// [`super::parse`] produced, [`super::parse_stored`] reads the same tree
/// back from the printed text. [`super::parse`] does too, unless the
/// parentheses nest deeper than it goes. This is not a pretty-printer.
impl fmt::Display for Expr {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Expr::Int(v) => write!(f, "{v}"),
            // `{:?}` always keeps a `.0` or an exponent, so it stays a float.
            Expr::Float(v) => write!(f, "{v:?}"),
            Expr::Str(s) => {
                f.write_str("\"")?;
                write_text(f, s, false)?;
                f.write_str("\"")
            }
            Expr::Bool(v) => write!(f, "{v}"),
            // On its own it would be the operator, whatever follows.
            Expr::Name(n) if n == "not" => f.write_str("(not)"),
            Expr::Name(n) => f.write_str(n),
            Expr::EnumLit { path, label } => write!(f, "{}::{label}", path.join("::")),
            Expr::Array(items) => {
                f.write_str("[")?;
                write_list(f, items)?;
                f.write_str("]")
            }
            Expr::Unary(op, e) => match op {
                UnOp::Neg => write!(f, "(-{e})"),
                UnOp::BitNot => write!(f, "(~{e})"),
                UnOp::Not => write!(f, "(not {e})"),
            },
            Expr::Binary(op, a, b) => write!(f, "({a} {} {b})", op.symbol()),
            Expr::Ternary(c, a, b) => write!(f, "({c} ? {a} : {b})"),
            Expr::Member(e, name) => {
                write_base(f, e)?;
                write!(f, ".{name}")
            }
            Expr::Call(e, name, args) => {
                write_base(f, e)?;
                write!(f, ".{name}(")?;
                write_list(f, args)?;
                f.write_str(")")
            }
            Expr::Index(e, i) => {
                write_base(f, e)?;
                write!(f, "[{i}]")
            }
            Expr::Cast(e, ty) => {
                write_base(f, e)?;
                write!(f, ".as<{ty}>")
            }
            Expr::SizeOf { ty, bits: false } => write!(f, "sizeof<{ty}>"),
            Expr::SizeOf { ty, bits: true } => write!(f, "bitsizeof<{ty}>"),
            Expr::Interp(parts) => {
                f.write_str("f\"")?;
                for part in parts {
                    match part {
                        Expr::Str(text) => write_text(f, text, true)?,
                        value => write!(f, "{{{value}}}")?,
                    }
                }
                f.write_str("\"")
            }
        }
    }
}

/// The characters of a string as they are written between its quotes. In
/// a string with values inside it a brace is written as an escape: there
/// `{` starts a value.
fn write_text(f: &mut fmt::Formatter<'_>, text: &str, braces: bool) -> fmt::Result {
    for c in text.chars() {
        match c {
            '"' => f.write_str("\\\"")?,
            '\\' => f.write_str("\\\\")?,
            '\n' => f.write_str("\\n")?,
            '\r' => f.write_str("\\r")?,
            '\t' => f.write_str("\\t")?,
            '{' | '}' if braces => write!(f, "\\u{:04x}", c as u32)?,
            c if (c as u32) < 0x20 => write!(f, "\\u{:04x}", c as u32)?,
            c => write!(f, "{c}")?,
        }
    }
    Ok(())
}

/// What something is done to. A negative number is put in parentheses:
/// `-1.to_s` is the negation of `1.to_s`.
fn write_base(f: &mut fmt::Formatter<'_>, base: &Expr) -> fmt::Result {
    let negative = match base {
        Expr::Int(v) => *v < 0,
        Expr::Float(v) => v.is_sign_negative(),
        _ => false,
    };
    match negative {
        true => write!(f, "({base})"),
        false => write!(f, "{base}"),
    }
}

fn write_list(f: &mut fmt::Formatter<'_>, items: &[Expr]) -> fmt::Result {
    for (i, e) in items.iter().enumerate() {
        if i > 0 {
            f.write_str(", ")?;
        }
        write!(f, "{e}")?;
    }
    Ok(())
}
