//! What each expression gives.
//!
//! What may be done to a value is what Kaitai's expressions allow, and a
//! little more where trame reads more: two lists are compared, element by
//! element, and a list with bytes; a list has a `length`, as bytes do; a
//! list of whole numbers written out is bytes wherever bytes are wanted; and
//! the stream of a syntax is indexed, which gives the stream of what it
//! holds there.

use super::names::unknown;
use super::{IS_READ, Kind, Scope, Typing, Wrong};
use crate::expr::{BinOp, Expr, UnOp};
use crate::model::Enum;

/// What a method takes.
enum Takes {
    Nothing,
    Whole,
    /// It may be left out.
    MaybeWhole,
    TwoWholes,
    /// The name of an encoding, written out.
    Encoding,
    /// The key of a map or the number of an element, in the tree of a
    /// syntax.
    Key,
}

impl Takes {
    fn said(&self) -> &'static str {
        match self {
            Takes::Nothing => "nothing",
            Takes::Whole => "a whole number",
            Takes::MaybeWhole => "a whole number or nothing",
            Takes::TwoWholes => "two whole numbers",
            Takes::Key => "a string or a whole number",
            Takes::Encoding => "a string",
        }
    }
}

impl<'a> Kind<'a> {
    fn is_number(&self) -> bool {
        matches!(self, Kind::Int | Kind::Float | Kind::Unknown)
    }

    /// Whether a whole number may be wanted where this is.
    pub(super) fn is_whole(&self) -> bool {
        matches!(self, Kind::Int | Kind::Unknown)
    }

    pub(super) fn is_condition(&self) -> bool {
        matches!(self, Kind::Bool | Kind::Unknown)
    }

    pub(super) fn is_structure(&self) -> bool {
        matches!(self, Kind::Struct(_) | Kind::AnyStruct | Kind::Unknown)
    }
}

fn same(one: &Enum, other: &Enum) -> bool {
    std::ptr::eq(one, other)
}

impl<'a> Typing<'a> {
    /// What an expression gives, or the first thing wrong in it.
    pub fn kind(&self, at: &Scope<'a>, expr: &Expr) -> Result<Kind<'a>, Wrong> {
        self.far(|| self.at_depth(at, expr, 0))
    }

    /// The same, `depth` levels under the expression that is worked out.
    ///
    /// Each case that needs room of its own on the stack is a function of
    /// its own, so that a level of any other takes little.
    pub(super) fn at_depth(
        &self,
        at: &Scope<'a>,
        expr: &Expr,
        depth: usize,
    ) -> Result<Kind<'a>, Wrong> {
        if Typing::is_too_deep(depth) {
            return Err(Wrong::TooDeep);
        }
        let depth = depth + 1;
        match expr {
            Expr::Int(_) => Ok(Kind::Int),
            Expr::Float(_) => Ok(Kind::Float),
            Expr::Str(_) => Ok(Kind::Str),
            Expr::Bool(_) => Ok(Kind::Bool),
            Expr::Name(name) => self.name(at, name, depth),
            Expr::EnumLit { path, label } => self.label(at.ty, path, label),
            Expr::Array(items) => self.list(at, items, depth),
            Expr::Unary(op, inner) => self.unary(at, *op, inner, depth),
            Expr::Binary(op, a, b) => self.binary(at, *op, a, b, depth),
            Expr::Ternary(condition, then, other) => {
                self.choice(at, [condition, then, other], depth)
            }
            Expr::Member(base, name) if name == "_sizeof" => self.size_of(at, base, depth),
            Expr::Member(_, name) if name == IS_READ => Ok(Kind::Bool),
            Expr::Member(base, name) => {
                let base = self.at_depth(at, base, depth)?;
                self.member_of(at, &base, name, depth)
            }
            Expr::Call(base, name, args) => {
                let base = self.at_depth(at, base, depth)?;
                self.method(at, &base, name, Some(args), depth)
            }
            Expr::Index(base, index) => self.index(at, base, index, depth),
            Expr::Cast(inner, name) => {
                let kind = self.type_written(at.ty, name)?;
                self.at_depth(at, inner, depth)?;
                Ok(kind)
            }
            Expr::SizeOf { ty, .. } => self.size_of_type(at.ty, ty),
            Expr::Interp(parts) => self.text(at, parts, depth),
        }
    }

    /// `base.name`, where the base is of this kind.
    pub(super) fn member_of(
        &self,
        at: &Scope<'a>,
        base: &Kind<'a>,
        name: &str,
        depth: usize,
    ) -> Result<Kind<'a>, Wrong> {
        match base {
            Kind::Struct(ty) => self.asked(*ty, name, depth),
            base => self.method(at, base, name, None, depth),
        }
    }

    fn label(&self, ty: usize, path: &[String], label: &str) -> Result<Kind<'a>, Wrong> {
        let words = path.iter().map(String::as_str);
        let kind = self
            .enum_named(ty, path)
            .map_err(|wrong| unknown(words, wrong))?;
        match &kind {
            Kind::Enum(of) if !self.has_label(of, label) => {
                let (label, of) = (label.to_string(), path.join("::"));
                Err(unknown(
                    [&*label],
                    Wrong::NoLabel {
                        label: label.clone(),
                        of,
                    },
                ))
            }
            _ => Ok(kind),
        }
    }

    fn list(&self, at: &Scope<'a>, items: &[Expr], depth: usize) -> Result<Kind<'a>, Wrong> {
        let mut of = None;
        for item in items {
            let kind = self.at_depth(at, item, depth)?;
            of = Some(match of {
                None => kind,
                Some(one) => self.both(&one, &kind)?,
            });
        }
        let byte = |item: &Expr| match item {
            Expr::Int(value) => u8::try_from(*value).is_ok(),
            _ => true,
        };
        Ok(match of {
            Some(Kind::Int) if items.iter().all(byte) => Kind::Numbers,
            of => Kind::List(of.unwrap_or(Kind::Unknown).into()),
        })
    }

    fn unary(
        &self,
        at: &Scope<'a>,
        op: UnOp,
        inner: &Expr,
        depth: usize,
    ) -> Result<Kind<'a>, Wrong> {
        let kind = self.at_depth(at, inner, depth)?;
        let (op, wanted, fits, gives) = match op {
            UnOp::Neg => ("-", "a number", kind.is_number(), kind.clone()),
            UnOp::BitNot => ("~", "a whole number", kind.is_whole(), Kind::Int),
            UnOp::Not => ("not", "a boolean", kind.is_condition(), Kind::Bool),
        };
        match fits {
            true => Ok(gives),
            false => Err(self.given_to(op, wanted, &kind)),
        }
    }

    fn given_to(&self, op: &'static str, wanted: &'static str, is: &Kind<'a>) -> Wrong {
        Wrong::Operator {
            op,
            wanted,
            is: self.said(is),
        }
    }

    fn binary(
        &self,
        at: &Scope<'a>,
        op: BinOp,
        a: &Expr,
        b: &Expr,
        depth: usize,
    ) -> Result<Kind<'a>, Wrong> {
        let one = self.at_depth(at, a, depth)?;
        let other = self.at_depth(at, b, depth)?;
        let (wanted, fits): (_, fn(&Kind<'a>) -> bool) = match op {
            BinOp::And | BinOp::Or => ("booleans", Kind::is_condition),
            BinOp::Eq | BinOp::Ne | BinOp::Lt | BinOp::Le | BinOp::Gt | BinOp::Ge => {
                let ordered = !matches!(op, BinOp::Eq | BinOp::Ne);
                return self.compared(&one, &other, ordered).map(|()| Kind::Bool);
            }
            BinOp::Shl | BinOp::Shr | BinOp::BitAnd | BinOp::BitOr | BinOp::BitXor => {
                ("whole numbers", Kind::is_whole)
            }
            BinOp::Add => {
                let string = |kind: &Kind| matches!(kind, Kind::Str);
                let either = |kind: &Kind| matches!(kind, Kind::Str | Kind::Unknown);
                if (string(&one) || string(&other)) && either(&one) && either(&other) {
                    return Ok(Kind::Str);
                }
                ("two numbers or two strings", Kind::is_number)
            }
            BinOp::Sub | BinOp::Mul | BinOp::Div | BinOp::Rem => ("numbers", Kind::is_number),
        };
        if let Some(wrong) = [&one, &other].into_iter().find(|kind| !fits(kind)) {
            // Of a string and a number, neither is wrong alone.
            let is = match (op, wrong) {
                (BinOp::Add, Kind::Str) => {
                    format!("{} and {}", self.said(&one), self.said(&other))
                }
                _ => self.said(wrong),
            };
            return Err(Wrong::Operator {
                op: op.symbol(),
                wanted,
                is,
            });
        }
        Ok(match (one, other) {
            (Kind::Bool, _) | (_, Kind::Bool) => Kind::Bool,
            (Kind::Float, _) | (_, Kind::Float) => Kind::Float,
            (Kind::Unknown, _) | (_, Kind::Unknown) => Kind::Unknown,
            (one, _) => one,
        })
    }

    fn choice(
        &self,
        at: &Scope<'a>,
        [condition, then, other]: [&Expr; 3],
        depth: usize,
    ) -> Result<Kind<'a>, Wrong> {
        let kind = self.at_depth(at, condition, depth)?;
        if !kind.is_condition() {
            return Err(self.given_to("?", "a boolean", &kind));
        }
        let one = self.at_depth(at, then, depth)?;
        let other = self.at_depth(at, other, depth)?;
        self.both(&one, &other)
    }

    /// What holds two values, either of which may be the one.
    fn both(&self, one: &Kind<'a>, other: &Kind<'a>) -> Result<Kind<'a>, Wrong> {
        self.either(one, other).ok_or_else(|| Wrong::NotAlike {
            one: self.said(one),
            other: self.said(other),
        })
    }

    pub(super) fn either(&self, one: &Kind<'a>, other: &Kind<'a>) -> Option<Kind<'a>> {
        // As deep as the shallower of the two is a list of lists.
        let (mut one, mut other, mut lists) = (one, other, 0);
        while let (Kind::List(a), Kind::List(b)) = (one, other) {
            (one, other, lists) = (a, b, lists + 1);
        }
        let mut kind = match (one, other) {
            (Kind::Unknown, _) | (_, Kind::Unknown) => Kind::Unknown,
            (Kind::Int, Kind::Int) => Kind::Int,
            (Kind::Int | Kind::Float, Kind::Int | Kind::Float) => Kind::Float,
            (Kind::Bool, Kind::Bool) => Kind::Bool,
            (Kind::Str, Kind::Str) => Kind::Str,
            (Kind::Numbers, Kind::Numbers) => Kind::Numbers,
            (Kind::Bytes | Kind::Numbers, Kind::Bytes | Kind::Numbers) => Kind::Bytes,
            (Kind::Numbers, Kind::List(of)) | (Kind::List(of), Kind::Numbers) => match **of {
                Kind::Int => Kind::List(Kind::Int.into()),
                Kind::Float => Kind::List(Kind::Float.into()),
                Kind::Unknown => Kind::Numbers,
                _ => return None,
            },
            (Kind::Enum(a), Kind::Enum(b)) if same(a, b) => Kind::Enum(a),
            (Kind::Struct(a), Kind::Struct(b)) if a == b => Kind::Struct(*a),
            (Kind::Struct(_) | Kind::AnyStruct, Kind::Struct(_) | Kind::AnyStruct) => {
                Kind::AnyStruct
            }
            (Kind::Stream, Kind::Stream) => Kind::Stream,
            (Kind::Any, Kind::Any) => Kind::Any,
            _ => return None,
        };
        for _ in 0..lists {
            kind = Kind::List(kind.into());
        }
        Some(kind)
    }

    /// That two values are compared, in order or only as equal or not.
    pub(super) fn compared(
        &self,
        one: &Kind<'a>,
        other: &Kind<'a>,
        ordered: bool,
    ) -> Result<(), Wrong> {
        let (mut a, mut b) = (one, other);
        while let (Kind::List(one), Kind::List(other)) = (a, b) {
            (a, b) = (one, other);
        }
        // What bytes are compared with holds no float.
        match (a, b) {
            (Kind::List(of), Kind::Bytes | Kind::Numbers)
            | (Kind::Bytes | Kind::Numbers, Kind::List(of))
                if !matches!(**of, Kind::Float) =>
            {
                (a, b) = (of, &Kind::Int);
            }
            _ => {}
        }
        match (a, b) {
            (Kind::Unknown, _) | (_, Kind::Unknown) => Ok(()),
            (Kind::Int | Kind::Float, Kind::Int | Kind::Float)
            | (Kind::Str, Kind::Str)
            | (Kind::Bool, Kind::Bool)
            | (Kind::Bytes | Kind::Numbers, Kind::Bytes | Kind::Numbers) => Ok(()),
            (Kind::Enum(a), Kind::Enum(b)) if same(a, b) => match ordered {
                true => Err(Wrong::NoOrder(a.id.clone())),
                false => Ok(()),
            },
            _ => Err(Wrong::NotCompared {
                one: self.said(one),
                other: self.said(other),
            }),
        }
    }

    fn index(
        &self,
        at: &Scope<'a>,
        base: &Expr,
        index: &Expr,
        depth: usize,
    ) -> Result<Kind<'a>, Wrong> {
        let base = self.at_depth(at, base, depth)?;
        let place = self.at_depth(at, index, depth)?;
        let element = match base {
            Kind::List(of) => *of,
            Kind::Bytes | Kind::Numbers => Kind::Int,
            // In the tree of a syntax, by a name too.
            Kind::Stream if matches!(place, Kind::Str) => return Ok(Kind::Stream),
            Kind::Stream => Kind::Stream,
            Kind::Unknown => Kind::Unknown,
            other => return Err(self.given_to("[]", "a list or bytes", &other)),
        };
        match place.is_whole() {
            true => Ok(element),
            false => Err(self.given_to("[]", "the number of an element", &place)),
        }
    }

    fn size_of_type(&self, ty: usize, written: &str) -> Result<Kind<'a>, Wrong> {
        let kind = self.type_written(ty, written)?;
        let fixed = match kind {
            Kind::Struct(found) => self.type_has_size(found),
            Kind::Int | Kind::Float | Kind::Bool | Kind::Unknown => true,
            _ => false,
        };
        match fixed {
            true => Ok(Kind::Int),
            false => Err(Wrong::NoSize(self.said(&kind))),
        }
    }

    fn text(&self, at: &Scope<'a>, parts: &[Expr], depth: usize) -> Result<Kind<'a>, Wrong> {
        for part in parts {
            let kind = self.at_depth(at, part, depth)?;
            if !matches!(kind, Kind::Str | Kind::Int | Kind::Unknown) {
                return Err(self.given_to("f\"\"", "strings and whole numbers", &kind));
            }
        }
        Ok(Kind::Str)
    }

    /// What is asked of a value that is no structure of a known type, with
    /// what is between the parentheses, when there are any.
    fn method(
        &self,
        at: &Scope<'a>,
        base: &Kind<'a>,
        name: &str,
        args: Option<&[Expr]>,
        depth: usize,
    ) -> Result<Kind<'a>, Wrong> {
        let mut given = Vec::new();
        for arg in args.unwrap_or_default() {
            given.push(self.at_depth(at, arg, depth)?);
        }
        let (takes, gives) = match (base, name) {
            (Kind::Unknown, _) => return Ok(Kind::Unknown),
            (Kind::AnyStruct, "_parent") => (Takes::Nothing, Kind::AnyStruct),
            (Kind::AnyStruct, "_io") => (Takes::Nothing, Kind::Stream),

            (Kind::Str, "length") => (Takes::Nothing, Kind::Int),
            (Kind::Str, "reverse") => (Takes::Nothing, Kind::Str),
            (Kind::Str, "to_i") => (Takes::MaybeWhole, Kind::Int),
            (Kind::Str, "substring") => (Takes::TwoWholes, Kind::Str),
            (Kind::Str, "to_b") => (Takes::Encoding, Kind::Bytes),

            (Kind::Bytes | Kind::Numbers, "to_s") => (Takes::Encoding, Kind::Str),
            (Kind::Bytes | Kind::Numbers, "index_of") => (Takes::Whole, Kind::Int),
            (Kind::Bytes | Kind::Numbers, "first" | "last" | "min" | "max") => {
                (Takes::Nothing, Kind::Int)
            }
            (Kind::List(of), "first" | "last" | "min" | "max") => (Takes::Nothing, Kind::clone(of)),
            (Kind::Bytes | Kind::Numbers | Kind::List(_), "length" | "size") => {
                (Takes::Nothing, Kind::Int)
            }

            (Kind::Int, "to_s") => (Takes::Nothing, Kind::Str),
            (Kind::Float | Kind::Bool | Kind::Enum(_), "to_i") => (Takes::Nothing, Kind::Int),
            (Kind::Stream, "size" | "pos") => (Takes::Nothing, Kind::Int),
            (Kind::Stream, "eof") => (Takes::Nothing, Kind::Bool),
            // In the tree of a syntax: whether a map has a key, or a list
            // an element of that number.
            (Kind::Stream, "has") => (Takes::Key, Kind::Bool),
            _ => {
                return Err(Wrong::NoMethod {
                    name: name.to_string(),
                    of: self.said(base),
                });
            }
        };
        let fits = match (&takes, &*given) {
            (Takes::Nothing | Takes::MaybeWhole, []) => true,
            (Takes::Whole | Takes::MaybeWhole, [one]) => one.is_whole(),
            (Takes::TwoWholes, [one, other]) => one.is_whole() && other.is_whole(),
            (Takes::Encoding, [one]) => matches!(one, Kind::Str | Kind::Unknown),
            (Takes::Key, [one]) => one.is_whole() || matches!(one, Kind::Str | Kind::Unknown),
            _ => false,
        };
        if !fits {
            return Err(Wrong::Given {
                name: name.to_string(),
                of: self.said(base),
                wanted: takes.said(),
                given: self.all_said(&given),
            });
        }
        if let (Takes::Encoding, Some([arg])) = (takes, args)
            && !matches!(arg, Expr::Str(_))
        {
            return Err(Wrong::EncodingNotWritten(name.to_string()));
        }
        Ok(gives)
    }

    /// Whether a value may be given for a parameter.
    pub(super) fn fits(&self, value: &Kind<'a>, param: &Kind<'a>) -> bool {
        // The lowering makes a float of it. Kaitai's compiler refuses it.
        if let (Kind::Int, Kind::Float) = (value, param) {
            return true;
        }
        let (mut value, mut param) = (value, param);
        while let (Kind::List(a), Kind::List(b)) = (value, param) {
            (value, param) = (a, b);
        }
        match (value, param) {
            (_, Kind::Any | Kind::Unknown) | (Kind::Unknown, _) => true,
            (Kind::Int, Kind::Int)
            | (Kind::Float, Kind::Float)
            | (Kind::Bool, Kind::Bool)
            | (Kind::Str, Kind::Str)
            | (Kind::Stream, Kind::Stream)
            | (Kind::Bytes | Kind::Numbers, Kind::Bytes) => true,
            (Kind::Numbers, Kind::List(of)) => {
                matches!(**of, Kind::Int | Kind::Any | Kind::Unknown)
            }
            (Kind::Enum(a), Kind::Enum(b)) => same(a, b),
            (Kind::Struct(a), Kind::Struct(b)) => a == b,
            (Kind::Struct(_) | Kind::AnyStruct, Kind::AnyStruct) => true,
            _ => false,
        }
    }

    /// A type, in words.
    pub(super) fn type_said(&self, ty: usize) -> String {
        format!("the type `{}`", self.tree.path(ty))
    }

    /// What a value is, in words.
    pub fn said(&self, kind: &Kind<'a>) -> String {
        match kind {
            Kind::Int => "a whole number".into(),
            Kind::Float => "a float".into(),
            Kind::Bool => "a boolean".into(),
            Kind::Str => "a string".into(),
            Kind::Bytes => "bytes".into(),
            Kind::Numbers => "a list of whole numbers".into(),
            Kind::Enum(of) => format!("a value of the enum `{}`", of.id),
            Kind::Struct(ty) => format!("a structure of {}", self.type_said(*ty)),
            Kind::AnyStruct => "a structure of no known type".into(),
            Kind::Stream => "a stream".into(),
            Kind::List(of) => match &**of {
                Kind::Int => "a list of whole numbers".into(),
                Kind::Float => "a list of floats".into(),
                Kind::Bool => "a list of booleans".into(),
                Kind::Str => "a list of strings".into(),
                Kind::Struct(ty) => format!("a list of {}", self.type_said(*ty)),
                Kind::Enum(of) => format!("a list of values of the enum `{}`", of.id),
                _ => "a list".into(),
            },
            Kind::Any => "a value of any kind".into(),
            Kind::Unknown => "a value that is not known".into(),
        }
    }

    fn all_said(&self, kinds: &[Kind<'a>]) -> String {
        match kinds {
            [] => "nothing".into(),
            [one] => self.said(one),
            _ => {
                let said: Vec<String> = kinds.iter().map(|kind| self.said(kind)).collect();
                said.join(", ")
            }
        }
    }
}
