use std::fmt;

use super::MAX_DEPTH;
use super::ast::{BinOp, Expr, UnOp, add_text};
use super::lex::{Tok, lex};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParseError {
    /// Byte offset in the source.
    pub pos: usize,
    pub msg: String,
}

impl fmt::Display for ParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} at offset {}", self.msg, self.pos)
    }
}

impl std::error::Error for ParseError {}

/// Nesting of parentheses, brackets, prefix operators and strings with
/// values inside them that the parser accepts: a value of such a string is
/// one level down, as what parentheses hold is.
/// This bounds the parser's own recursion; [`MAX_DEPTH`] bounds the tree.
/// Measured cost of one level: about 24 KB of stack in a debug build, 4 KB
/// in release.
const MAX_NESTING: usize = 32;

/// Parses an expression. A leading `-` on a number literal is part of the
/// literal: `-5` is `Int(-5)`.
pub fn parse(src: &str) -> Result<Expr, ParseError> {
    let mut p = Parser {
        toks: lex(src)?,
        at: 0,
        end: src.len(),
        nesting: 0,
    };
    let node = p.ternary()?;
    match p.peek() {
        None => Ok(node.expr),
        Some(_) => Err(p.error("unexpected token")),
    }
}

/// An expression with the depth of its tree.
struct Node {
    expr: Expr,
    depth: usize,
}

fn leaf(expr: Expr) -> Node {
    Node { expr, depth: 1 }
}

struct Parser {
    toks: Vec<(usize, Tok)>,
    at: usize,
    end: usize,
    nesting: usize,
}

/// Binary levels between comparisons and `* / %`, loosest first.
const LEVELS: [&[(&str, BinOp)]; 5] = [
    &[("|", BinOp::BitOr)],
    &[("^", BinOp::BitXor)],
    &[("&", BinOp::BitAnd)],
    &[("<<", BinOp::Shl), (">>", BinOp::Shr)],
    &[("+", BinOp::Add), ("-", BinOp::Sub)],
];
const TERM: &[(&str, BinOp)] = &[("*", BinOp::Mul), ("/", BinOp::Div), ("%", BinOp::Rem)];
const COMPARE: &[(&str, BinOp)] = &[
    ("==", BinOp::Eq),
    ("!=", BinOp::Ne),
    ("<=", BinOp::Le),
    (">=", BinOp::Ge),
    ("<", BinOp::Lt),
    (">", BinOp::Gt),
];

impl Parser {
    fn peek(&self) -> Option<&Tok> {
        self.toks.get(self.at).map(|(_, t)| t)
    }

    fn error(&self, msg: &str) -> ParseError {
        let pos = self.toks.get(self.at).map_or(self.end, |(pos, _)| *pos);
        ParseError {
            pos,
            msg: msg.to_string(),
        }
    }

    fn eat_op(&mut self, op: &str) -> bool {
        let hit = matches!(self.peek(), Some(Tok::Op(o)) if *o == op);
        self.at += usize::from(hit);
        hit
    }

    fn eat_word(&mut self, word: &str) -> bool {
        let hit = matches!(self.peek(), Some(Tok::Ident(w)) if w == word);
        self.at += usize::from(hit);
        hit
    }

    fn expect_op(&mut self, op: &str) -> Result<(), ParseError> {
        if self.eat_op(op) {
            Ok(())
        } else {
            Err(self.error(&format!("expected `{op}`")))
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

    fn one_of(&mut self, ops: &[(&str, BinOp)]) -> Option<BinOp> {
        let found = ops
            .iter()
            .find(|(sym, _)| matches!(self.peek(), Some(Tok::Op(o)) if o == sym));
        found.map(|(_, op)| {
            self.at += 1;
            *op
        })
    }

    /// Runs `f` one nesting level down.
    fn nested<T>(
        &mut self,
        f: impl FnOnce(&mut Self) -> Result<T, ParseError>,
    ) -> Result<T, ParseError> {
        if self.nesting == MAX_NESTING {
            return Err(self.error("expression nested too deeply"));
        }
        self.nesting += 1;
        let out = f(self);
        self.nesting -= 1;
        out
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

    fn binary_node(&self, op: BinOp, a: Node, b: Node) -> Result<Node, ParseError> {
        self.node(
            a.depth.max(b.depth),
            Expr::Binary(op, Box::new(a.expr), Box::new(b.expr)),
        )
    }

    fn ternary(&mut self) -> Result<Node, ParseError> {
        self.nested(|p| {
            let cond = p.or()?;
            if !p.eat_op("?") {
                return Ok(cond);
            }
            let then = p.ternary()?;
            p.expect_op(":")?;
            let other = p.ternary()?;
            let below = cond.depth.max(then.depth).max(other.depth);
            let expr = Expr::Ternary(
                Box::new(cond.expr),
                Box::new(then.expr),
                Box::new(other.expr),
            );
            p.node(below, expr)
        })
    }

    fn or(&mut self) -> Result<Node, ParseError> {
        let mut left = self.and()?;
        while self.eat_word("or") {
            let right = self.and()?;
            left = self.binary_node(BinOp::Or, left, right)?;
        }
        Ok(left)
    }

    fn and(&mut self) -> Result<Node, ParseError> {
        let mut left = self.not()?;
        while self.eat_word("and") {
            let right = self.not()?;
            left = self.binary_node(BinOp::And, left, right)?;
        }
        Ok(left)
    }

    fn not(&mut self) -> Result<Node, ParseError> {
        if self.eat_word("not") {
            let inner = self.nested(Self::not)?;
            return self.node(inner.depth, Expr::Unary(UnOp::Not, Box::new(inner.expr)));
        }
        // Comparisons do not chain: `a < b < c` is an error.
        let left = self.binary(0)?;
        match self.one_of(COMPARE) {
            Some(op) => {
                let right = self.binary(0)?;
                self.binary_node(op, left, right)
            }
            None => Ok(left),
        }
    }

    fn binary(&mut self, level: usize) -> Result<Node, ParseError> {
        let ops = LEVELS.get(level).copied().unwrap_or(TERM);
        let mut left = self.operand(level)?;
        while let Some(op) = self.one_of(ops) {
            let right = self.operand(level)?;
            left = self.binary_node(op, left, right)?;
        }
        Ok(left)
    }

    fn operand(&mut self, level: usize) -> Result<Node, ParseError> {
        if level < LEVELS.len() {
            self.binary(level + 1)
        } else {
            self.unary()
        }
    }

    fn unary(&mut self) -> Result<Node, ParseError> {
        let op = if self.eat_op("-") {
            UnOp::Neg
        } else if self.eat_op("~") {
            UnOp::BitNot
        } else if self.eat_op("+") {
            return self.nested(Self::unary);
        } else {
            return self.postfix();
        };
        let inner = self.nested(Self::unary)?;
        match (op, &inner.expr) {
            (UnOp::Neg, Expr::Int(v)) => match v.checked_neg() {
                Some(v) => Ok(leaf(Expr::Int(v))),
                None => Err(self.error("integer out of range")),
            },
            (UnOp::Neg, Expr::Float(v)) => Ok(leaf(Expr::Float(-v))),
            _ => self.node(inner.depth, Expr::Unary(op, Box::new(inner.expr))),
        }
    }

    fn postfix(&mut self) -> Result<Node, ParseError> {
        let mut e = self.atom()?;
        loop {
            if self.eat_op(".") {
                let name = self.ident()?;
                let base = Box::new(e.expr);
                e = if name == "as" && matches!(self.peek(), Some(Tok::Op("<"))) {
                    let ty = self.type_arg()?;
                    self.node(e.depth, Expr::Cast(base, ty))?
                } else if self.eat_op("(") {
                    let (args, below) = self.list(")")?;
                    self.node(e.depth.max(below), Expr::Call(base, name, args))?
                } else {
                    self.node(e.depth, Expr::Member(base, name))?
                };
            } else if self.eat_op("[") {
                let index = self.ternary()?;
                self.expect_op("]")?;
                let below = e.depth.max(index.depth);
                e = self.node(below, Expr::Index(Box::new(e.expr), Box::new(index.expr)))?;
            } else {
                return Ok(e);
            }
        }
    }

    /// `<path::to::type>` or `<type[]>`, kept as text.
    fn type_arg(&mut self) -> Result<String, ParseError> {
        self.expect_op("<")?;
        let mut ty = self.ident()?;
        while self.eat_op("::") {
            ty.push_str("::");
            ty.push_str(&self.ident()?);
        }
        if self.eat_op("[") {
            self.expect_op("]")?;
            ty.push_str("[]");
        }
        self.expect_op(">")?;
        Ok(ty)
    }

    /// Comma-separated expressions up to `close`, which is consumed. A comma
    /// may follow the last item. Also returns the depth of the deepest item.
    fn list(&mut self, close: &str) -> Result<(Vec<Expr>, usize), ParseError> {
        let mut items = Vec::new();
        let mut below = 0;
        if self.eat_op(close) {
            return Ok((items, below));
        }
        loop {
            let item = self.ternary()?;
            below = below.max(item.depth);
            items.push(item.expr);
            if self.eat_op(close) {
                return Ok((items, below));
            }
            self.expect_op(",")?;
            if self.eat_op(close) {
                return Ok((items, below));
            }
        }
    }

    fn atom(&mut self) -> Result<Node, ParseError> {
        let Some(tok) = self.peek().cloned() else {
            return Err(self.error("unexpected end of expression"));
        };
        self.at += 1;
        match tok {
            Tok::Int(v) => Ok(leaf(Expr::Int(v))),
            Tok::Float(v) => Ok(leaf(Expr::Float(v))),
            Tok::Str(s) => Ok(leaf(Expr::Str(s))),
            Tok::Op("(") => {
                let e = self.ternary()?;
                self.expect_op(")")?;
                Ok(e)
            }
            Tok::Op("[") => {
                let (items, below) = self.list("]")?;
                self.node(below, Expr::Array(items))
            }
            Tok::Ident(name) => {
                match name.as_str() {
                    "true" => return Ok(leaf(Expr::Bool(true))),
                    "false" => return Ok(leaf(Expr::Bool(false))),
                    "sizeof" | "bitsizeof" if matches!(self.peek(), Some(Tok::Op("<"))) => {
                        let ty = self.type_arg()?;
                        return Ok(leaf(Expr::SizeOf {
                            ty,
                            bits: name == "bitsizeof",
                        }));
                    }
                    "not" | "and" | "or" => {
                        self.at -= 1;
                        return Err(self.error("unexpected keyword"));
                    }
                    _ => {}
                }
                if !matches!(self.peek(), Some(Tok::Op("::"))) {
                    return Ok(leaf(Expr::Name(name)));
                }
                let mut path = vec![name];
                while self.eat_op("::") {
                    path.push(self.ident()?);
                }
                let label = path.pop().expect("at least two segments");
                Ok(leaf(Expr::EnumLit { path, label }))
            }
            Tok::Start => self.interp(),
            // The text and the end of a string follow its start.
            Tok::Op(_) | Tok::Text(_) | Tok::End => {
                self.at -= 1;
                Err(self.error("unexpected token"))
            }
        }
    }

    /// A string with values inside it, after its start: its text and its
    /// values in turn, up to its end.
    fn interp(&mut self) -> Result<Node, ParseError> {
        let mut parts = Vec::new();
        let mut below = 0;
        loop {
            if let Some(Tok::Text(text)) = self.peek() {
                add_text(&mut parts, text);
                below = below.max(1);
                self.at += 1;
            }
            if !self.eat_op("{") {
                break;
            }
            let value = self.ternary()?;
            self.expect_op("}")?;
            below = below.max(value.depth);
            match value.expr {
                Expr::Str(text) => add_text(&mut parts, &text),
                value => parts.push(value),
            }
        }
        match self.peek() {
            Some(Tok::End) => self.at += 1,
            // The lexer ends every string it starts.
            _ => return Err(self.error("unexpected token")),
        }
        self.node(below, Expr::Interp(parts))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Parses, then prints in the fully parenthesised storage form.
    fn show(src: &str) -> String {
        parse(src)
            .unwrap_or_else(|e| panic!("{src}: {e}"))
            .to_string()
    }

    #[test]
    fn precedence() {
        assert_eq!(show("1 + 2 * 3"), "(1 + (2 * 3))");
        assert_eq!(show("1 - 2 - 3"), "((1 - 2) - 3)");
        assert_eq!(
            show("a | b ^ c & d << 1 + 2"),
            "(a | (b ^ (c & (d << (1 + 2)))))"
        );
        assert_eq!(show("a & 7 == 0"), "((a & 7) == 0)");
        assert_eq!(
            show("not a == b and c or d"),
            "(((not (a == b)) and c) or d)"
        );
        assert_eq!(show("-a.b + ~c[0]"), "((-a.b) + (~c[0]))");
        assert_eq!(show("a ? b : c ? d : e"), "(a ? b : (c ? d : e))");
        assert_eq!(show("(1 + 2) * 3"), "((1 + 2) * 3)");
        assert_eq!(show("2 - -3"), "(2 - -3)");
    }

    #[test]
    fn literals() {
        assert_eq!(
            show("0x1F + 0b1000_0000 + 0o17 + 1_000"),
            "(((31 + 128) + 15) + 1000)"
        );
        assert_eq!(show("1.5"), "1.5");
        assert_eq!(show("1e3"), "1000.0");
        assert_eq!(show("0xe"), "14");
        assert_eq!(show(r#""a\"b\n" + 'c\d'"#), r#"("a\"b\n" + "c\\d")"#);
        assert_eq!(show("[1, [2, 3], true]"), "[1, [2, 3], true]");
        assert_eq!(show("[]"), "[]");
        assert_eq!(show("[1, [2, 3,], ]"), "[1, [2, 3]]");
        assert_eq!(show("s.substring(1, 2,)"), "s.substring(1, 2)");
        assert_eq!(show("1500. + x / 2.5e3"), "(1500.0 + (x / 2500.0))");
        // A dot followed by a name is always a member access.
        assert_eq!(show("2.e3"), "2.e3");
        let max = i128::MAX.to_string();
        assert_eq!(parse(&max), Ok(Expr::Int(i128::MAX)));
        assert!(parse("170141183460469231731687303715884105728").is_err());
        assert!(parse("1e999").is_err());
    }

    #[test]
    fn a_minus_sign_belongs_to_a_number_literal() {
        assert_eq!(parse("-5"), Ok(Expr::Int(-5)));
        assert_eq!(parse("-1.5"), Ok(Expr::Float(-1.5)));
        assert_eq!(parse("- - 5"), Ok(Expr::Int(5)));
        assert_eq!(
            parse("-x"),
            Ok(Expr::Unary(UnOp::Neg, Box::new(Expr::Name("x".into()))))
        );
        // Postfix binds tighter than the sign.
        assert_eq!(show("-1.to_s"), "(-1.to_s)");
    }

    #[test]
    fn postfix_forms() {
        assert_eq!(show("_root.hdr.len"), "_root.hdr.len");
        assert_eq!(show("1.to_s"), "1.to_s");
        assert_eq!(show("s.substring(1, n - 1)"), "s.substring(1, (n - 1))");
        assert_eq!(show("_io.size - _io.pos"), "(_io.size - _io.pos)");
        assert_eq!(show("x.as<foo::bar>.len"), "x.as<foo::bar>.len");
        assert_eq!(show("x.as<u1[]>"), "x.as<u1[]>");
        assert_eq!(
            show("sizeof<hdr> + bitsizeof<b3>"),
            "(sizeof<hdr> + bitsizeof<b3>)"
        );
        assert_eq!(
            show("_.kind != block::kind::end"),
            "(_.kind != block::kind::end)"
        );
        assert_eq!(show("as.as"), "as.as");
    }

    #[test]
    fn storage_form_reads_back_to_the_same_tree() {
        for src in [
            "a ? b : c ? d : e",
            "not a == b and c or d",
            "-a.b + ~c[0] * 2.5e-3",
            r#"s.to_i(16) + "é\"\\\t\u0001".length"#,
            "x.as<foo::bar>.items[i + 1].first",
            "[1, 2] == _io.read and sizeof<t> % 4 != 0",
            "-9223372036854775808 - -0.5",
        ] {
            let tree = parse(src).unwrap();
            assert_eq!(parse(&tree.to_string()).unwrap(), tree, "{src}");
        }
    }

    #[test]
    fn errors_carry_a_position() {
        for (src, pos) in [
            ("", 0),
            ("1 +", 3),
            ("1 2", 2),
            ("(1", 2),
            ("a < b < c", 6),
            ("a.", 2),
            ("'abc", 0),
            ("\"a\\q\"", 2),
            ("1 $ 2", 2),
            ("12ab", 0),
            ("0x", 0),
            ("a ? b", 5),
            ("a and or", 6),
            ("x.as<", 5),
            ("[1,", 3),
            ("[,]", 1),
            ("[1,,]", 3),
            ("1..2", 3),
            ("1 + )", 4),
        ] {
            let e = parse(src).expect_err(src);
            assert_eq!(e.pos, pos, "{src}: {e}");
        }
    }

    #[test]
    fn deep_input_is_an_error_not_a_crash() {
        let nested = |n: usize| format!("{}1{}", "(".repeat(n), ")".repeat(n));
        assert_eq!(parse(&nested(MAX_NESTING - 1)), Ok(Expr::Int(1)));
        for src in [
            nested(MAX_NESTING),
            nested(100_000),
            "~".repeat(100_000) + "x",
            "not ".repeat(100_000) + "x",
        ] {
            assert_eq!(parse(&src).unwrap_err().msg, "expression nested too deeply");
        }

        let chain = |n: usize| format!("x{}", " + x".repeat(n - 1));
        assert!(parse(&chain(MAX_DEPTH)).is_ok());
        for src in [
            chain(MAX_DEPTH + 1),
            chain(100_000),
            format!("x{}", ".a".repeat(100_000)),
        ] {
            assert_eq!(parse(&src).unwrap_err().msg, "expression too deep");
        }
    }

    #[test]
    fn strings_with_values_inside_nest_as_deep_as_parentheses_and_no_deeper() {
        // Strings in the values of one another, then parentheses, around 1.
        let nested = |strings: usize, parens: usize| {
            let open = "f\"{".repeat(strings) + &"(".repeat(parens);
            let close = ")".repeat(parens) + &"}\"".repeat(strings);
            parse(&format!("{open}1{close}"))
        };
        let too_deep = |tree: Result<Expr, ParseError>| {
            assert_eq!(tree.unwrap_err().msg, "expression nested too deeply");
        };
        let mut deepest = nested(MAX_NESTING - 1, 0).unwrap();
        for _ in 0..MAX_NESTING - 1 {
            let Expr::Interp(mut parts) = deepest else {
                panic!("{deepest}");
            };
            assert_eq!(parts.len(), 1);
            deepest = parts.remove(0);
        }
        assert_eq!(deepest, Expr::Int(1));
        too_deep(nested(MAX_NESTING, 0));
        too_deep(nested(100_000, 0));
        // The two count together.
        assert!(nested(10, MAX_NESTING - 11).is_ok());
        too_deep(nested(10, MAX_NESTING - 10));
        too_deep(nested(MAX_NESTING - 1, 1));
    }
}
