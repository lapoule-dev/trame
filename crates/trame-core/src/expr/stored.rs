//! Reading the storage form, which [`Expr`] prints.
//!
//! [`super::parse`] reads what a person writes and bounds how deep the
//! parentheses go. The storage form writes one pair for each operation, so a
//! long sum that was parsed once has more of them than that. This reader
//! walks no deeper than a loop: what it keeps of the parentheses still open
//! is a list, and the tree it builds is at most [`MAX_DEPTH`] deep.

use super::MAX_DEPTH;
use super::ast::{BinOp, Expr, UnOp, add_text};
use super::lex::{Tok, lex};
use super::parse::ParseError;

const BINARY: [BinOp; 18] = [
    BinOp::Add,
    BinOp::Sub,
    BinOp::Mul,
    BinOp::Div,
    BinOp::Rem,
    BinOp::Shl,
    BinOp::Shr,
    BinOp::BitAnd,
    BinOp::BitOr,
    BinOp::BitXor,
    BinOp::Eq,
    BinOp::Ne,
    BinOp::Lt,
    BinOp::Le,
    BinOp::Gt,
    BinOp::Ge,
    BinOp::And,
    BinOp::Or,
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
    /// A string with values inside it, whose value is being read: its
    /// parts so far and the depth of the deepest.
    Interp(Vec<Expr>, usize),
}

/// Reads the storage form of an expression: every tree at most [`MAX_DEPTH`]
/// deep that [`super::parse`] gives, from its printed text. Other text may be
/// read too; whoever needs the one writing of a tree prints it again.
pub fn parse_stored(src: &str) -> Result<Expr, ParseError> {
    let mut reader = Reader {
        toks: lex(src)?,
        at: 0,
        end: src.len(),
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
                let name = reader.ident()?;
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
                return match reader.peek() {
                    None => Ok(node.expr),
                    Some(_) => Err(reader.error("unexpected token")),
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
                Open::Interp(mut parts, below) => {
                    reader.expect("}")?;
                    let below = below.max(node.depth);
                    match node.expr {
                        Expr::Str(text) => add_text(&mut parts, &text),
                        value => parts.push(value),
                    }
                    match reader.interp(parts, below, &mut open)? {
                        Some(whole) => node = whole,
                        None => break,
                    }
                }
            }
        }
    }
}

struct Reader {
    toks: Vec<(usize, Tok)>,
    at: usize,
    end: usize,
}

impl Reader {
    fn peek(&self) -> Option<&Tok> {
        self.toks.get(self.at).map(|(_, tok)| tok)
    }

    /// The token `ahead` places after the next one.
    fn after(&self, ahead: usize) -> Option<&Tok> {
        self.toks.get(self.at + ahead).map(|(_, tok)| tok)
    }

    fn error(&self, msg: &str) -> ParseError {
        let pos = self.toks.get(self.at).map_or(self.end, |(pos, _)| *pos);
        ParseError {
            pos,
            msg: msg.to_string(),
        }
    }

    fn eat(&mut self, op: &str) -> bool {
        let hit = matches!(self.peek(), Some(Tok::Op(found)) if *found == op);
        self.at += usize::from(hit);
        hit
    }

    fn expect(&mut self, op: &str) -> Result<(), ParseError> {
        match self.eat(op) {
            true => Ok(()),
            false => Err(self.error(&format!("expected `{op}`"))),
        }
    }

    fn ident(&mut self) -> Result<String, ParseError> {
        match self.peek() {
            Some(Tok::Ident(name)) => {
                let name = name.clone();
                self.at += 1;
                Ok(name)
            }
            _ => Err(self.error("expected a name")),
        }
    }

    /// Whether `<` stands against the name just read. A comparison is
    /// written with a space, a type argument without.
    fn angle_follows(&self) -> bool {
        let Some((pos, Tok::Ident(name))) = self.toks.get(self.at.wrapping_sub(1)) else {
            return false;
        };
        matches!(self.toks.get(self.at), Some((next, Tok::Op("<"))) if *next == pos + name.len())
    }

    fn type_arg(&mut self) -> Result<String, ParseError> {
        self.expect("<")?;
        let mut ty = self.ident()?;
        while self.eat("::") {
            ty.push_str("::");
            ty.push_str(&self.ident()?);
        }
        if self.eat("[") {
            self.expect("]")?;
            ty.push_str("[]");
        }
        self.expect(">")?;
        Ok(ty)
    }

    fn binary(&mut self) -> Result<BinOp, ParseError> {
        let found = BINARY.into_iter().find(|op| match self.peek() {
            Some(Tok::Op(written)) => *written == op.symbol(),
            Some(Tok::Ident(written)) => written == op.symbol(),
            _ => false,
        });
        let op = found.ok_or_else(|| self.error("expected an operator"))?;
        self.at += 1;
        Ok(op)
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
        let Some(tok) = self.peek().cloned() else {
            return Err(self.error("unexpected end of expression"));
        };
        self.at += 1;
        let leaf = match tok {
            Tok::Int(value) => Expr::Int(value),
            Tok::Float(value) => Expr::Float(value),
            Tok::Str(value) => Expr::Str(value),
            Tok::Op("-") => {
                let negated = match self.peek() {
                    Some(&Tok::Int(value)) => value.checked_neg().map(Expr::Int),
                    Some(&Tok::Float(value)) => Some(Expr::Float(-value)),
                    _ => None,
                };
                self.at += 1;
                negated.ok_or_else(|| self.error("expected a number"))?
            }
            Tok::Op("(") => {
                open.push(match self.unary() {
                    Some(op) => Open::Unary(op),
                    None => Open::Paren,
                });
                return Ok(None);
            }
            Tok::Op("[") => {
                if !self.eat("]") {
                    open.push(Open::Array(Vec::new(), 0));
                    return Ok(None);
                }
                Expr::Array(Vec::new())
            }
            Tok::Ident(name) => match name.as_str() {
                "true" => Expr::Bool(true),
                "false" => Expr::Bool(false),
                "sizeof" | "bitsizeof" if self.angle_follows() => Expr::SizeOf {
                    ty: self.type_arg()?,
                    bits: name == "bitsizeof",
                },
                _ => {
                    let mut path = vec![name];
                    while self.eat("::") {
                        path.push(self.ident()?);
                    }
                    let last = path.pop().expect("at least one segment");
                    match path.is_empty() {
                        true => Expr::Name(last),
                        false => Expr::EnumLit { path, label: last },
                    }
                }
            },
            Tok::Start => return self.interp(Vec::new(), 0, open),
            // The text and the end of a string follow its start.
            Tok::Op(_) | Tok::Text(_) | Tok::End => {
                self.at -= 1;
                return Err(self.error("unexpected token"));
            }
        };
        Ok(Some(Node {
            expr: leaf,
            depth: 1,
        }))
    }

    /// Goes on with a string with values inside it, after its start or
    /// after one of its values: the whole string when it ends there, or
    /// `None` with the string put on `open` when a value comes first.
    fn interp(
        &mut self,
        mut parts: Vec<Expr>,
        mut below: usize,
        open: &mut Vec<Open>,
    ) -> Result<Option<Node>, ParseError> {
        if let Some(Tok::Text(text)) = self.peek() {
            add_text(&mut parts, text);
            below = below.max(1);
            self.at += 1;
        }
        if self.eat("{") {
            open.push(Open::Interp(parts, below));
            return Ok(None);
        }
        match self.peek() {
            Some(Tok::End) => self.at += 1,
            // The lexer ends every string it starts.
            _ => return Err(self.error("unexpected token")),
        }
        self.node(below, Expr::Interp(parts)).map(Some)
    }

    /// The unary operator a `(` holds, taken, when it holds one. A `-`
    /// before a number is part of the number, unless something is done to
    /// the number first: `(-1.to_s)` negates what `to_s` gives.
    fn unary(&mut self) -> Option<UnOp> {
        let op = match self.peek()? {
            Tok::Op("~") => UnOp::BitNot,
            Tok::Ident(word) if word == "not" => UnOp::Not,
            Tok::Op("-") => {
                let literal = matches!(self.after(1), Some(Tok::Int(_) | Tok::Float(_)));
                let used = matches!(self.after(2), Some(Tok::Op("." | "[")));
                if literal && !used {
                    return None;
                }
                UnOp::Neg
            }
            _ => return None,
        };
        self.at += 1;
        Some(op)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::expr::parse;

    #[track_caller]
    fn reads_back(tree: &Expr) {
        let printed = tree.to_string();
        assert_eq!(parse_stored(&printed).as_ref(), Ok(tree), "{printed}");
    }

    #[test]
    fn what_is_parsed_is_read_back_from_its_printed_text() {
        for src in [
            "a ? b : c ? d : e",
            "not a == b and c or d",
            "a == false ? true : false",
            "-a.b + ~c[0] * 2.5e-3",
            r#"s.to_i(16) + "é\"\\\t\u0001".length"#,
            "x.as<foo::bar>.items[i + 1].first",
            "x.as<u1[]>",
            "[1, 2] == _io.read and sizeof<t> % 4 != bitsizeof<b3>",
            "[] + [[1], [a, b]]",
            "f.g() + f.h(1, x - 1)",
            "-9223372036854775808 - -0.5 - -0.0",
            "-5",
            "-x",
            "~-1",
            "-1.to_s",
            "-1[0]",
            "-(-1).to_s",
            "(-1).to_s",
            "(-1.5)[0]",
            "(-1).f(2)",
            "(-1).as<u1>",
            "a::b::c != a::b",
            "(sizeof) < x",
            "(x.as) < y",
            "as.as",
            "- - - x",
            r#"f"""#,
            r#"f"a{b + 1}c{'d'}{e}\u007b""#,
            r#"f"{f"{-1}{(-1).to_s}"}".length + f"{x ? "}" : '{'}"[0]"#,
            r#"[f"{a}", f"b"].size == f.f(f"{f}")"#,
        ] {
            reads_back(&parse(src).unwrap_or_else(|error| panic!("{src}: {error}")));
        }
    }

    #[test]
    fn what_is_done_to_a_negative_number_is_not_the_negation_of_what_is_done() {
        for src in [
            "(-1).to_s",
            "(-1.5).to_i + 1",
            "(-0.0).to_i",
            "(-1)[0]",
            "(-1).as<u1>",
            "(-1).f(2)",
            "(-1).to_s + 1",
            "-1.to_s + 1",
        ] {
            let tree = parse(src).unwrap();
            assert_eq!(parse(&tree.to_string()), Ok(tree.clone()), "{src}");
            reads_back(&tree);
        }
    }

    #[test]
    fn what_is_printed_is_what_a_stored_library_holds() {
        // Changing a letter of it changes every stored library: each text
        // here is written out.
        let text = Expr::Str("\u{1}\u{1f} \u{e9}\"\\\n".into());
        assert_eq!(text.to_string(), r#""\u0001\u001f é\"\\\n""#);
        // Only a number below zero is put in parentheses.
        for src in ["0.to_s", "1[0]", "(-1).to_s", "x.as<u1>"] {
            assert_eq!(parse(src).unwrap().to_string(), src);
        }
    }

    #[test]
    fn a_sum_too_long_in_parentheses_for_the_parser_is_read() {
        let chain = parse(&format!("x{}", " + x".repeat(MAX_DEPTH - 1))).unwrap();
        assert!(parse(&chain.to_string()).is_err());
        reads_back(&chain);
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
            "f\"}\"",
            "}",
            "f\"a\" b",
        ] {
            assert!(parse_stored(src).is_err(), "{src}");
        }
    }
}
