//! Reading the storage form, which [`Expr`] prints.
//!
//! [`super::parse`] reads what a person writes and bounds how deep the
//! parentheses go. The storage form writes one pair for each operation, so a
//! long sum that was parsed once has more of them than that. This reader
//! walks no deeper than a loop: what it keeps of the parentheses still open
//! is a list, and the tree it builds is at most [`MAX_DEPTH`] deep.

use super::MAX_DEPTH;
use super::ast::{BinOp, Expr, UnOp, add_text};
use super::lex::{Words, err};
use super::parse::{ParseError, enum_literal, type_arg};

/// The operators written with signs, longest first: `<=` is not `<`.
const SIGNS: [BinOp; 16] = [
    BinOp::Shl,
    BinOp::Shr,
    BinOp::Eq,
    BinOp::Ne,
    BinOp::Le,
    BinOp::Ge,
    BinOp::Lt,
    BinOp::Gt,
    BinOp::Add,
    BinOp::Sub,
    BinOp::Mul,
    BinOp::Div,
    BinOp::Rem,
    BinOp::BitAnd,
    BinOp::BitOr,
    BinOp::BitXor,
];

/// An expression with the depth of its tree.
struct Node {
    expr: Expr,
    depth: usize,
}

/// What waits for the expression being read.
enum Open {
    /// `(`, before it is known what it holds.
    Paren,
    Unary(UnOp),
    Binary(BinOp, Node),
    Then(Node),
    Else(Node, Node),
    Array(Vec<Expr>, usize),
    Call(Node, String, Vec<Expr>, usize),
    Index(Node),
    /// A string with values inside it, whose value is being read: where it
    /// starts, its parts so far and the depth of the deepest.
    Interp(usize, Vec<Expr>, usize),
}

/// Reads the storage form of an expression: every tree at most [`MAX_DEPTH`]
/// deep that [`super::parse`] gives, from its printed text. Other text may be
/// read too; whoever needs the one writing of a tree prints it again.
pub fn parse_stored(src: &str) -> Result<Expr, ParseError> {
    let mut reader = Reader {
        words: Words::new(src)?,
    };
    let mut open = Vec::new();
    loop {
        let Some(mut node) = reader.operand(&mut open)? else {
            continue;
        };
        // What follows a whole expression: what is done to it, then what it
        // is a part of. Each turn closes one thing, or leaves to read more.
        loop {
            if reader.eat(".") {
                let name = reader.name()?;
                if name == "as" && reader.angle_follows() {
                    let ty = reader.type_arg()?;
                    let base = Box::new(node.expr);
                    node = reader.node(node.depth, Expr::Cast(base, ty))?;
                } else if !reader.eat("(") {
                    let base = Box::new(node.expr);
                    node = reader.node(node.depth, Expr::Member(base, name))?;
                } else if reader.eat(")") {
                    let base = Box::new(node.expr);
                    node = reader.node(node.depth, Expr::Call(base, name, Vec::new()))?;
                } else {
                    open.push(Open::Call(node, name, Vec::new(), 0));
                    break;
                }
                continue;
            }
            if reader.eat("[") {
                open.push(Open::Index(node));
                break;
            }
            let Some(waiting) = open.pop() else {
                return match reader.words.is_done() {
                    true => Ok(node.expr),
                    false => Err(reader.error("unexpected token")),
                };
            };
            match waiting {
                Open::Paren => {
                    if reader.eat(")") {
                        continue;
                    }
                    if reader.eat("?") {
                        open.push(Open::Then(node));
                    } else {
                        let op = reader.binary()?;
                        open.push(Open::Binary(op, node));
                    }
                    break;
                }
                Open::Unary(op) => {
                    reader.expect(")")?;
                    let inner = Box::new(node.expr);
                    node = reader.node(node.depth, Expr::Unary(op, inner))?;
                }
                Open::Binary(op, left) => {
                    reader.expect(")")?;
                    let below = left.depth.max(node.depth);
                    let expr = Expr::Binary(op, Box::new(left.expr), Box::new(node.expr));
                    node = reader.node(below, expr)?;
                }
                Open::Then(cond) => {
                    reader.expect(":")?;
                    open.push(Open::Else(cond, node));
                    break;
                }
                Open::Else(cond, then) => {
                    reader.expect(")")?;
                    let below = cond.depth.max(then.depth).max(node.depth);
                    let expr = Expr::Ternary(
                        Box::new(cond.expr),
                        Box::new(then.expr),
                        Box::new(node.expr),
                    );
                    node = reader.node(below, expr)?;
                }
                Open::Array(mut items, below) => {
                    let below = below.max(node.depth);
                    items.push(node.expr);
                    if reader.eat(",") {
                        open.push(Open::Array(items, below));
                        break;
                    }
                    reader.expect("]")?;
                    node = reader.node(below, Expr::Array(items))?;
                }
                Open::Call(base, name, mut args, below) => {
                    let below = below.max(node.depth);
                    args.push(node.expr);
                    if reader.eat(",") {
                        open.push(Open::Call(base, name, args, below));
                        break;
                    }
                    reader.expect(")")?;
                    let below = below.max(base.depth);
                    node = reader.node(below, Expr::Call(Box::new(base.expr), name, args))?;
                }
                Open::Index(base) => {
                    reader.expect("]")?;
                    let below = base.depth.max(node.depth);
                    let expr = Expr::Index(Box::new(base.expr), Box::new(node.expr));
                    node = reader.node(below, expr)?;
                }
                Open::Interp(start, mut parts, below) => {
                    if !reader.words.eat_value_end() {
                        return Err(reader.error("expected `}`"));
                    }
                    let below = below.max(node.depth);
                    match node.expr {
                        Expr::Str(text) => add_text(&mut parts, &text),
                        value => parts.push(value),
                    }
                    match reader.interp(start, parts, below, &mut open)? {
                        Some(whole) => node = whole,
                        None => break,
                    }
                }
            }
        }
    }
}

struct Reader<'a> {
    words: Words<'a>,
}

impl Reader<'_> {
    fn error(&self, msg: &str) -> ParseError {
        err(self.words.at(), msg)
    }

    fn eat(&mut self, sign: &str) -> bool {
        self.words.eat(sign)
    }

    fn expect(&mut self, sign: &str) -> Result<(), ParseError> {
        match self.eat(sign) {
            true => Ok(()),
            false => Err(self.error(&format!("expected `{sign}`"))),
        }
    }

    fn name(&mut self) -> Result<String, ParseError> {
        let name = self.words.eat_name().map(str::to_string);
        name.ok_or_else(|| self.error("expected a name"))
    }

    /// Whether `<` stands against the name just read. A comparison is
    /// written with a space, a type argument without.
    fn angle_follows(&self) -> bool {
        self.words.touch() && self.words.next() == Some(b'<')
    }

    fn type_arg(&mut self) -> Result<String, ParseError> {
        type_arg(&mut self.words).ok_or_else(|| self.error("expected a type"))
    }

    fn binary(&mut self) -> Result<BinOp, ParseError> {
        let words = [BinOp::And, BinOp::Or];
        let word = words
            .into_iter()
            .find(|op| self.words.eat_word(op.symbol()));
        let sign = |reader: &mut Self| SIGNS.into_iter().find(|op| reader.eat(op.symbol()));
        let found = word.or_else(|| sign(self));
        found.ok_or_else(|| self.error("expected an operator"))
    }

    /// A node one level above subtrees whose deepest has depth `below`.
    fn node(&self, below: usize, expr: Expr) -> Result<Node, ParseError> {
        if below >= MAX_DEPTH {
            return Err(self.error("expression too deep"));
        }
        Ok(Node {
            expr,
            depth: below + 1,
        })
    }

    /// The start of an expression: a whole one, or `None` with what it opens
    /// put on `open`.
    fn operand(&mut self, open: &mut Vec<Open>) -> Result<Option<Node>, ParseError> {
        let start = self.words.at();
        let leaf = if self.eat("-") {
            match self.words.is_number() {
                true => match self.words.number()? {
                    Expr::Int(value) => value.checked_neg().map(Expr::Int),
                    Expr::Float(value) => Some(Expr::Float(-value)),
                    _ => None,
                }
                .ok_or_else(|| self.error("integer out of range"))?,
                false => return Err(self.error("expected a number")),
            }
        } else if self.words.is_number() {
            self.words.number()?
        } else if let Some(text) = self.words.strings()? {
            Expr::Str(text)
        } else if self.eat("(") {
            open.push(match self.unary() {
                Some(op) => Open::Unary(op),
                None => Open::Paren,
            });
            return Ok(None);
        } else if self.eat("[") {
            if !self.eat("]") {
                open.push(Open::Array(Vec::new(), 0));
                return Ok(None);
            }
            Expr::Array(Vec::new())
        } else if self.words.eat_values_string() {
            return self.interp(start, Vec::new(), 0, open);
        } else {
            self.named()?
        };
        Ok(Some(Node {
            expr: leaf,
            depth: 1,
        }))
    }

    /// What starts with a name, or with the `::` before one.
    fn named(&mut self) -> Result<Expr, ParseError> {
        let top = self.eat("::");
        if self.words.name().is_none() {
            return Err(self.error("unexpected token"));
        }
        let first = self.name()?;
        let size = !top && matches!(first.as_str(), "sizeof" | "bitsizeof");
        if size && self.angle_follows() {
            let (ty, bits) = (self.type_arg()?, first == "bitsizeof");
            return Ok(Expr::SizeOf { ty, bits });
        }
        let mut names = vec![first];
        while self.eat("::") {
            names.push(self.name()?);
        }
        if let ([_], false) = (&names[..], top) {
            let name = names.remove(0);
            return Ok(match name.as_str() {
                "true" => Expr::Bool(true),
                "false" => Expr::Bool(false),
                _ => Expr::Name(name),
            });
        }
        enum_literal(top, names).ok_or_else(|| self.error("expected `::`"))
    }

    /// Goes on with a string with values inside it that starts at a place,
    /// after its start or after one of its values: the whole string when it
    /// ends there, or `None` with the string put on `open` when a value
    /// comes first.
    fn interp(
        &mut self,
        start: usize,
        mut parts: Vec<Expr>,
        below: usize,
        open: &mut Vec<Open>,
    ) -> Result<Option<Node>, ParseError> {
        let mut text = String::new();
        let value = self.words.values_text(start, &mut text)?;
        add_text(&mut parts, &text);
        let below = below.max(usize::from(!text.is_empty()));
        if value {
            open.push(Open::Interp(start, parts, below));
            return Ok(None);
        }
        self.node(below, Expr::Interp(parts)).map(Some)
    }

    /// The unary operator a `(` holds, taken, when it holds one. A `-`
    /// before a number is part of the number, unless something is done to
    /// the number first: `(-1.to_s)` negates what `to_s` gives. `(not)` is
    /// the name `not`, and so is `(not::e::a`, which is written with no
    /// space.
    fn unary(&mut self) -> Option<UnOp> {
        let before = self.words;
        if self.eat("~") {
            return Some(UnOp::BitNot);
        }
        if self.words.eat_word("not") {
            let named = match self.words.next() {
                Some(b':') => self.words.touch(),
                next => next == Some(b')'),
            };
            if !named {
                return Some(UnOp::Not);
            }
            self.words = before;
        }
        if self.eat("-") {
            let mut after = self.words;
            let literal = after.is_number() && after.number().is_ok();
            if !literal || matches!(after.next(), Some(b'.' | b'[')) {
                return Some(UnOp::Neg);
            }
        }
        self.words = before;
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::expr::parse;

    #[test]
    fn what_is_printed_is_what_a_stored_library_holds() {
        // Changing a letter of it changes every stored library: each text
        // here is written out.
        let text = Expr::Str("\u{1}\u{1f} \u{e9}\"\\\n".into());
        assert_eq!(text.to_string(), r#""\u0001\u001f é\"\\\n""#);
        // Only a number with a sign is put in parentheses.
        for src in ["0.to_s", "1[0]", "(-1).to_s", "(-0.0).to_s", "x.as<u1>"] {
            assert_eq!(parse(src).unwrap().to_string(), src);
        }
    }

    #[test]
    fn a_sum_too_long_in_parentheses_for_the_parser_is_read() {
        let chain = parse(&format!("x{}", " + x".repeat(MAX_DEPTH - 1))).unwrap();
        assert!(parse(&chain.to_string()).is_err());
        assert_eq!(parse_stored(&chain.to_string()), Ok(chain));
    }

    #[test]
    fn a_tree_is_at_most_as_deep_as_the_parser_builds() {
        // Each way an expression holds another, around a tree of the depth
        // asked for.
        let around = [
            ("(-", ")"),
            ("(~", ")"),
            ("(not ", ")"),
            ("(x + ", ")"),
            ("(", " + x)"),
            ("(", " ? x : x)"),
            ("(x ? ", " : x)"),
            ("(x ? x : ", ")"),
            ("[", "]"),
            ("[", ", x]"),
            ("x.f(", ")"),
            ("x.f(", ", x)"),
            ("", ".f(x)"),
            ("", ".f()"),
            ("", ".a"),
            ("", ".as<t>"),
            ("x[", "]"),
            ("", "[x]"),
            ("f\"{", "}\""),
            ("f\"a{", "}{x}b\""),
            ("f\"{x}{", "}\""),
        ];
        for (before, after) in around {
            let nested = |depth: usize| {
                let (before, after) = (before.repeat(depth - 1), after.repeat(depth - 1));
                parse_stored(&format!("{before}x{after}"))
            };
            assert!(nested(MAX_DEPTH).is_ok(), "{before}{after}");
            let error = nested(MAX_DEPTH + 1).unwrap_err();
            assert_eq!(error.msg, "expression too deep", "{before}{after}");
        }
    }

    #[test]
    fn hostile_text_is_an_error_not_a_crash() {
        for src in [
            "(".repeat(100_000),
            "[".repeat(100_000),
            "x[".repeat(100_000),
            "(~".repeat(100_000),
            format!("x{}", ".a".repeat(100_000)),
            "f\"{".repeat(100_000),
            "f\"a{(".repeat(100_000),
        ] {
            assert!(parse_stored(&src).is_err());
        }
        for src in [
            "",
            "(",
            "(a",
            "(a b)",
            "(a + b",
            "a b",
            "a.",
            "[1,",
            "x.f(1",
            "- x",
            "(a ? b)",
            "x.as<",
            "sizeof<>",
            "'",
            ")",
            "-",
            "f\"",
            "f\"{",
            "f\"{x",
            "f\"{x}",
            "f\"{}\"",
            "f\"{x y}\"",
            "}",
            "f\"a\" b",
        ] {
            assert!(parse_stored(src).is_err(), "{src}");
        }
    }
    /// Where an expression is to start and an operator stands, the error is
    /// told at the place of that operator, not at what follows it.
    #[test]
    fn an_operator_where_an_expression_starts_is_told_at_its_own_place() {
        for (src, at) in [(")", 0), ("(a + ))", 5), ("[1, ]", 4), ("x.f(*)", 4)] {
            let error = parse_stored(src).unwrap_err();
            assert_eq!(
                (error.msg.as_str(), error.pos),
                ("unexpected token", at),
                "{src}"
            );
        }
    }
}
