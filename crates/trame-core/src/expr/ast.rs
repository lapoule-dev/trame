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
    /// `path::to::enum::label`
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
    /// `base.as<type>`
    Cast(Box<Expr>, String),
    /// `sizeof<type>` or `bitsizeof<type>`
    SizeOf {
        ty: String,
        bits: bool,
    },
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
                for c in s.chars() {
                    match c {
                        '"' => f.write_str("\\\"")?,
                        '\\' => f.write_str("\\\\")?,
                        '\n' => f.write_str("\\n")?,
                        '\r' => f.write_str("\\r")?,
                        '\t' => f.write_str("\\t")?,
                        c if (c as u32) < 0x20 => write!(f, "\\u{:04x}", c as u32)?,
                        c => write!(f, "{c}")?,
                    }
                }
                f.write_str("\"")
            }
            Expr::Bool(v) => write!(f, "{v}"),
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
        }
    }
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
