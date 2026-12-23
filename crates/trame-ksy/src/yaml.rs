//! A YAML document as a plain tree that keeps every scalar as written.
//!
//! In a `.ksy` file the meaning of a scalar depends on the key it sits
//! under: `0x10` may be a size, `true` a condition, `foo` a field name or a
//! string. So nothing is converted here; the tree only records the text and
//! whether it was quoted.

use std::fmt;

use saphyr_parser::{Event, Marker, Parser, ScalarStyle};

/// Deepest nesting of sequences and mappings accepted. Code that walks a
/// tree recursively relies on this bound.
pub const MAX_DEPTH: usize = 64;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Yaml {
    Scalar(Scalar),
    Seq(Vec<Yaml>),
    /// Pairs in document order.
    Map(Vec<(Yaml, Yaml)>),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Scalar {
    pub text: String,
    /// Written without quotes and not as a block.
    pub plain: bool,
    /// Line in the source, starting at 1.
    pub line: usize,
    /// Column in the line, starting at 1.
    pub column: usize,
}

impl Yaml {
    pub fn scalar(&self) -> Option<&Scalar> {
        match self {
            Yaml::Scalar(s) => Some(s),
            _ => None,
        }
    }

    pub fn text(&self) -> Option<&str> {
        self.scalar().map(|s| s.text.as_str())
    }

    /// Items of a sequence; empty for anything else.
    pub fn items(&self) -> &[Yaml] {
        match self {
            Yaml::Seq(items) => items,
            _ => &[],
        }
    }

    /// Pairs of a mapping; empty for anything else.
    pub fn pairs(&self) -> &[(Yaml, Yaml)] {
        match self {
            Yaml::Map(pairs) => pairs,
            _ => &[],
        }
    }

    /// Value under a scalar key of a mapping.
    pub fn get(&self, key: &str) -> Option<&Yaml> {
        self.pairs()
            .iter()
            .find(|(k, _)| k.text() == Some(key))
            .map(|(_, v)| v)
    }

    /// Line where this node starts, when known.
    pub fn line(&self) -> usize {
        match self {
            Yaml::Scalar(s) => s.line,
            Yaml::Seq(items) => items.first().map_or(0, Yaml::line),
            Yaml::Map(pairs) => pairs.first().map_or(0, |(k, _)| k.line()),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct YamlError {
    /// Where it is, both starting at 1; 0 when nothing is there to point at.
    pub line: usize,
    pub column: usize,
    pub msg: String,
}

impl fmt::Display for YamlError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} at line {}", self.msg, self.line)
    }
}

impl std::error::Error for YamlError {}

/// A sequence or mapping whose end has not been read yet.
enum Open {
    Seq(Vec<Yaml>),
    /// The pairs so far, and a key still waiting for its value.
    Map(Vec<(Yaml, Yaml)>, Option<Yaml>),
}

/// Loads the single document of `src`. Aliases are refused: descriptions do
/// not need them, and expanding them is how small inputs become huge trees.
pub fn load(src: &str) -> Result<Yaml, YamlError> {
    let fail = |(line, column), msg: &str| {
        Err(YamlError {
            line,
            column,
            msg: msg.to_string(),
        })
    };
    // The parser counts lines from 1 and columns from 0.
    let place = |marker: &Marker| (marker.line(), marker.col() + 1);
    let mut open: Vec<Open> = Vec::new();
    let mut root = None;
    for event in Parser::new_from_str(src) {
        let (event, span) = match event {
            Ok(pair) => pair,
            Err(e) => return fail(place(e.marker()), e.info()),
        };
        let at = place(&span.start);
        let done = match event {
            Event::Scalar(text, style, _, _) => Yaml::Scalar(Scalar {
                text: text.into_owned(),
                plain: style == ScalarStyle::Plain,
                line: at.0,
                column: at.1,
            }),
            Event::SequenceStart(..) | Event::MappingStart(..) => {
                if open.len() == MAX_DEPTH {
                    return fail(at, "document nested too deeply");
                }
                open.push(match event {
                    Event::SequenceStart(..) => Open::Seq(Vec::new()),
                    _ => Open::Map(Vec::new(), None),
                });
                continue;
            }
            Event::SequenceEnd | Event::MappingEnd => match open.pop() {
                Some(Open::Seq(items)) => Yaml::Seq(items),
                Some(Open::Map(pairs, None)) => Yaml::Map(pairs),
                _ => return fail(at, "unbalanced document"),
            },
            Event::Alias(_) => return fail(at, "aliases are not supported"),
            Event::DocumentStart(_) if root.is_some() => {
                return fail(at, "more than one document");
            }
            _ => continue,
        };
        match open.last_mut() {
            None => root = Some(done),
            Some(Open::Seq(items)) => items.push(done),
            Some(Open::Map(pairs, key)) => match key.take() {
                None => *key = Some(done),
                Some(k) => pairs.push((k, done)),
            },
        }
    }
    match root {
        Some(root) => Ok(root),
        None => fail((0, 0), "empty document"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scalars_keep_their_text() {
        let doc =
            load("a: 0x10\nb: '0x10'\nc: true\nd: \"x\\ty\"\ne: |\n  two\n  lines\nf:\n").unwrap();
        let get = |k| doc.get(k).and_then(Yaml::scalar).unwrap();
        assert_eq!((get("a").text.as_str(), get("a").plain), ("0x10", true));
        assert_eq!((get("b").text.as_str(), get("b").plain), ("0x10", false));
        assert_eq!((get("c").text.as_str(), get("c").plain), ("true", true));
        assert_eq!((get("d").text.as_str(), get("d").plain), ("x\ty", false));
        assert_eq!(
            (get("e").text.as_str(), get("e").plain),
            ("two\nlines\n", false)
        );
        assert_eq!(get("a").line, 1);
        assert_eq!(get("c").line, 3);
        assert!(doc.get("f").is_some());
        assert!(doc.get("g").is_none());
    }

    #[test]
    fn mappings_keep_their_order_and_nest() {
        let doc = load("z: 1\na:\n  - x\n  - {k: v, 0x21: w}\nm: []\n").unwrap();
        let keys: Vec<_> = doc.pairs().iter().map(|(k, _)| k.text().unwrap()).collect();
        assert_eq!(keys, ["z", "a", "m"]);
        let a = doc.get("a").unwrap();
        assert_eq!(a.items().len(), 2);
        assert_eq!(a.items()[0].text(), Some("x"));
        assert_eq!(a.items()[1].get("0x21").and_then(Yaml::text), Some("w"));
        assert_eq!(a.line(), 3);
        assert!(doc.get("m").unwrap().items().is_empty());
        assert!(doc.get("z").unwrap().pairs().is_empty());
    }

    #[test]
    fn refused_documents() {
        for (src, msg) in [
            ("", "empty document"),
            ("a: &x 1\nb: *x\n", "aliases are not supported"),
            ("a: 1\n---\nb: 2\n", "more than one document"),
        ] {
            assert_eq!(load(src).unwrap_err().msg, msg, "{src:?}");
        }
        let broken = load("a: [1, 2\nb: }\n").unwrap_err();
        assert!(broken.line >= 1, "{broken}");
    }

    #[test]
    fn deep_nesting_is_an_error_not_a_crash() {
        let nested = |n: usize| format!("{}{}", "[".repeat(n), "]".repeat(n));
        assert!(load(&nested(MAX_DEPTH)).is_ok());
        assert_eq!(
            load(&nested(MAX_DEPTH + 1)).unwrap_err().msg,
            "document nested too deeply"
        );
        // Far beyond our bound, the YAML parser's own limit may answer first.
        assert!(load(&nested(100_000)).is_err());
        let blocks: String = (0..10_000)
            .map(|i| format!("{}a:\n", " ".repeat(i)))
            .collect();
        assert!(load(&blocks).is_err());
    }
}
