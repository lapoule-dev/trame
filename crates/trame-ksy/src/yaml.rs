//! A YAML document as a plain tree that keeps every scalar as written.
//!
//! In a `.ksy` file the meaning of a scalar depends on the key it sits
//! under: `0x10` may be a size, `true` a condition, `foo` a field name or a
//! string. So nothing is converted here; the tree only records the text and
//! whether it was quoted.
//!
//! What an alias (`*x`) names is written again in its place, with the lines
//! where it stands, and the pairs of a mapping under the key `<<` are those
//! of the mapping that has it, but for the keys that it writes itself. The
//! YAML reader of Kaitai does both. A few lines of aliases to aliases name
//! more than memory holds: how much is named, all together, is bounded.

use std::collections::HashMap;
use std::collections::hash_map::Entry;
use std::fmt;

use saphyr_parser::{Event, Marker, Parser, ScalarStyle};

use crate::scalar::{self, Plain};

/// Deepest nesting of sequences and mappings accepted. Code that walks a
/// tree recursively relies on this bound.
pub const MAX_DEPTH: usize = 64;

/// The most that the anchors and the aliases of a document may name, all
/// together: one for each scalar, sequence or mapping, and one for each byte
/// of text.
pub const MAX_ALIASED: usize = 1 << 20;

/// The most aliases of a sequence or a mapping in a document, as in Kaitai.
pub const MAX_ALIASES: usize = 50;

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

    /// The text of a scalar that is a name: one that YAML makes a boolean
    /// is `true` or `false`, whatever it is written as. A field whose `id`
    /// is `on` is named `true`, as in Kaitai.
    pub fn word(&self) -> Option<&str> {
        let scalar = self.scalar()?;
        let boolean = scalar.plain.then(|| scalar::boolean(&scalar.text));
        Some(match boolean.flatten() {
            Some(true) => "true",
            Some(false) => "false",
            None => &scalar.text,
        })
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

/// What an anchor names, how much it is and how deep it nests.
struct Anchored {
    node: Yaml,
    size: usize,
    depth: usize,
}

/// How much a tree is and how deep it nests.
fn extent(node: &Yaml) -> (usize, usize) {
    let (mut size, mut depth) = (0, 0);
    let mut left = vec![(node, 0)];
    while let Some((node, above)) = left.pop() {
        size += 1;
        let inside = above + 1;
        match node {
            Yaml::Scalar(scalar) => size += scalar.text.len(),
            Yaml::Seq(items) => {
                depth = depth.max(inside);
                left.extend(items.iter().map(|item| (item, inside)));
            }
            Yaml::Map(pairs) => {
                depth = depth.max(inside);
                let both = pairs.iter().flat_map(|(key, value)| [key, value]);
                left.extend(both.map(|one| (one, inside)));
            }
        }
    }
    (size, depth)
}

/// Whether a key says that what is under it is merged.
fn merges(key: &Yaml) -> bool {
    key.scalar()
        .is_some_and(|key| key.plain && key.text == "<<")
}

/// A key as it is compared with another: `1` is a number, and with quotes a
/// text.
type Same = (bool, String);

fn same(key: &Yaml) -> Option<Same> {
    let scalar = key.scalar()?;
    let is_text = !scalar.plain || scalar::plain(&scalar.text) == Plain::Text;
    Some((is_text, key.word()?.to_string()))
}

/// The pairs of a mapping, with those of the mappings under `<<` where it
/// stands: one mapping, or a list of them of which the first that has a key
/// is the one that counts. A key that the mapping writes itself has the
/// value that it writes. Gives the key under which there is something else.
fn merged(pairs: Vec<(Yaml, Yaml)>) -> Result<Vec<(Yaml, Yaml)>, Yaml> {
    if !pairs.iter().any(|(key, _)| merges(key)) {
        return Ok(pairs);
    }
    // Where each key stands, and whether it was merged: it is until the
    // mapping writes it.
    let mut all: Vec<(Yaml, Yaml)> = Vec::new();
    let mut known: HashMap<Same, (usize, bool)> = HashMap::new();
    for (key, value) in pairs {
        if !merges(&key) {
            match same(&key).and_then(|same| known.get_mut(&same)) {
                Some((at, merged @ true)) => (all[*at], *merged) = ((key, value), false),
                _ => {
                    let at = (all.len(), false);
                    same(&key).map(|same| known.entry(same).or_insert(at));
                    all.push((key, value));
                }
            }
            continue;
        }
        let mappings = match value {
            Yaml::Seq(items) => items,
            one => vec![one],
        };
        for mapping in mappings {
            let Yaml::Map(pairs) = mapping else {
                return Err(key);
            };
            for pair in pairs {
                let Some(same) = same(&pair.0) else {
                    all.push(pair);
                    continue;
                };
                if let Entry::Vacant(place) = known.entry(same) {
                    place.insert((all.len(), true));
                    all.push(pair);
                }
            }
        }
    }
    Ok(all)
}

/// Loads the single document of `src`.
pub fn load(src: &str) -> Result<Yaml, YamlError> {
    load_to(src, MAX_DEPTH)
}

/// The same for a document that nests no deeper than this.
pub fn load_to(src: &str, deepest: usize) -> Result<Yaml, YamlError> {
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
    // The anchor of each that is open, and what those that were read name.
    let mut names: Vec<usize> = Vec::new();
    let mut anchored: HashMap<usize, Anchored> = HashMap::new();
    let (mut aliases, mut kept) = (0, 0);
    let mut root = None;
    for event in Parser::new_from_str(src) {
        let (event, span) = match event {
            Ok(pair) => pair,
            Err(e) => return fail(place(e.marker()), e.info()),
        };
        let at = place(&span.start);
        let (done, name) = match event {
            Event::Scalar(text, style, name, _) => {
                let scalar = Scalar {
                    text: text.into_owned(),
                    plain: style == ScalarStyle::Plain,
                    line: at.0,
                    column: at.1,
                };
                (Yaml::Scalar(scalar), name)
            }
            Event::SequenceStart(name, _) | Event::MappingStart(name, _) => {
                if open.len() == deepest {
                    return fail(at, "document nested too deeply");
                }
                open.push(match event {
                    Event::SequenceStart(..) => Open::Seq(Vec::new()),
                    _ => Open::Map(Vec::new(), None),
                });
                names.push(name);
                continue;
            }
            Event::SequenceEnd | Event::MappingEnd => {
                let node = match open.pop() {
                    Some(Open::Seq(items)) => Yaml::Seq(items),
                    Some(Open::Map(pairs, None)) => match merged(pairs) {
                        Ok(pairs) => Yaml::Map(pairs),
                        Err(key) => {
                            let place = key.scalar().map_or(at, |key| (key.line, key.column));
                            return fail(place, "`<<` over something else than mappings");
                        }
                    },
                    _ => return fail(at, "unbalanced document"),
                };
                (node, names.pop().unwrap_or(0))
            }
            Event::Alias(name) => {
                let Some(named) = anchored.get(&name) else {
                    return fail(at, "alias inside what it names");
                };
                aliases += usize::from(named.depth > 0);
                kept += named.size;
                if open.len() + named.depth > deepest {
                    return fail(at, "document nested too deeply");
                }
                if aliases > MAX_ALIASES || kept > MAX_ALIASED {
                    return fail(at, "aliases that name too much");
                }
                (named.node.clone(), 0)
            }
            Event::DocumentStart(_) if root.is_some() => {
                return fail(at, "more than one document");
            }
            _ => continue,
        };
        // An anchor is a number, and 0 is none.
        if name > 0 {
            let (size, depth) = extent(&done);
            kept += size;
            if kept > MAX_ALIASED {
                return fail(at, "aliases that name too much");
            }
            let node = done.clone();
            anchored.insert(name, Anchored { node, size, depth });
        }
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
            ("a: &x [1, *x]\n", "alias inside what it names"),
            (
                "a: &x 1\nb: {<<: *x}\n",
                "`<<` over something else than mappings",
            ),
            (
                "a: &x {b: 1}\nc: {<<: [*x, 2]}\n",
                "`<<` over something else than mappings",
            ),
            ("a: 1\n---\nb: 2\n", "more than one document"),
        ] {
            assert_eq!(load(src).unwrap_err().msg, msg, "{src:?}");
        }
        let broken = load("a: [1, 2\nb: }\n").unwrap_err();
        assert!(broken.line >= 1, "{broken}");
        assert!(load("a: *x\nb: &x 1\n").is_err());
        let merged = load("a: &x 1\nb:\n  <<: *x\n").unwrap_err();
        assert_eq!((merged.line, merged.column), (3, 3));
    }

    /// A tree as text, to compare: what is quoted has quotes.
    fn shown(yaml: &Yaml) -> String {
        match yaml {
            Yaml::Scalar(one) if one.plain => one.text.clone(),
            Yaml::Scalar(one) => format!("'{}'", one.text),
            Yaml::Seq(items) => {
                let items: Vec<String> = items.iter().map(shown).collect();
                format!("[{}]", items.join(", "))
            }
            Yaml::Map(pairs) => {
                let pair =
                    |(key, value): &(Yaml, Yaml)| format!("{}: {}", shown(key), shown(value));
                let pairs: Vec<String> = pairs.iter().map(pair).collect();
                format!("{{{}}}", pairs.join(", "))
            }
        }
    }

    #[test]
    fn an_alias_is_what_its_anchor_names() {
        for (src, wanted) in [
            ("a: &x 1\nb: *x\n", "{a: 1, b: 1}"),
            ("a: &x '1'\n*x : 2\n", "{a: '1', '1': 2}"),
            (
                "a: &x [1, {b: 2}]\nc: [*x, *x]\n",
                "{a: [1, {b: 2}], c: [[1, {b: 2}], [1, {b: 2}]]}",
            ),
            // The last anchor of a name is the one that counts, and one may
            // be inside another.
            ("a: &x 1\nb: &x 2\nc: *x\n", "{a: 1, b: 2, c: 2}"),
            (
                "a: &x [&y 1, *y]\nb: [*x, *y]\n",
                "{a: [1, 1], b: [[1, 1], 1]}",
            ),
            ("a: &x\nb: *x\n", "{a: , b: }"),
        ] {
            assert_eq!(shown(&load(src).unwrap()), wanted, "{src}");
        }
        // It stands where the anchor does.
        let doc = load("a: &x {b: 1}\nc: *x\n").unwrap();
        assert_eq!(doc.get("c").unwrap().line(), 1);
    }

    #[test]
    fn a_merged_mapping_gives_what_is_not_written() {
        for (keys, wanted) in [
            ("<<: *x, c: 9", "{a: 1, b: 2, c: 9}"),
            ("c: 9, <<: *x", "{c: 9, a: 1, b: 2}"),
            // Its own keys win, wherever they are.
            ("<<: *x, a: 9", "{a: 9, b: 2}"),
            ("a: 9, <<: *x", "{a: 9, b: 2}"),
            // The first of a list wins.
            ("<<: [*x, *y]", "{a: 1, b: 2, d: 4}"),
            ("<<: [*y, *x]", "{a: 3, d: 4, b: 2}"),
            ("<<: {e: 5}, <<: *x", "{e: 5, a: 1, b: 2}"),
            // Merged through another.
            ("<<: *z", "{a: 1, b: 7}"),
            ("<<: []", "{}"),
            // Written twice, it is there twice: whoever reads it says so.
            ("<<: *x, a: 9, a: 8", "{a: 9, b: 2, a: 8}"),
            // `1` and `'1'` are two keys, `a` and `'a'` are one.
            ("<<: {1: x, a: y}, '1': 7, 'a': 8", "{1: x, 'a': 8, '1': 7}"),
            ("<<: {on: x}, yes: y, 'on': z", "{yes: y, 'on': z}"),
            ("<<: {[1]: x}, <<: {[2]: y}", "{[1]: x, [2]: y}"),
            // With quotes it is a key as another.
            ("'<<': *x", "{'<<': {a: 1, b: 2}}"),
        ] {
            let anchors = "- &x {a: 1, b: 2}\n- &y {a: 3, d: 4}\n- &z {<<: *x, b: 7}\n";
            let doc = load(&format!("{anchors}- {{{keys}}}\n")).unwrap();
            assert_eq!(shown(&doc.items()[3]), wanted, "{keys}");
        }
    }

    #[test]
    fn what_aliases_name_is_bounded() {
        let error = |src: &str| load(src).unwrap_err().msg;
        let much = "aliases that name too much";
        // Each line names the one before twice: 2^40 of the first.
        let mut lines = "a0: &a0 [x]\n".to_string();
        for at in 1..=24 {
            let before = at - 1;
            lines += &format!("a{at}: &a{at} [*a{before}, *a{before}]\n");
        }
        assert_eq!(error(&lines), much);
        // As many sequences as Kaitai takes, and one more. Scalars are not
        // counted so.
        let many = |what: &str, count: usize| {
            let aliases = "- *x\n".repeat(count);
            format!("- &x {what}\n{aliases}")
        };
        assert!(load(&many("[1]", MAX_ALIASES)).is_ok());
        assert_eq!(error(&many("[1]", MAX_ALIASES + 1)), much);
        assert!(load(&many("1", 1000)).is_ok());
        // Each names a text and is one more, the anchor too.
        let text = "y".repeat((1 << 10) - 1);
        assert!(load(&many(&text, (1 << 10) - 1)).is_ok());
        assert_eq!(error(&many(&text, 1 << 10)), much);
        // So does each anchor around it.
        let around = |anchors: usize| {
            let open: String = (0..anchors).map(|at| format!("&a{at} [")).collect();
            format!("- {open}{}{}\n", "y".repeat(1 << 15), "]".repeat(anchors))
        };
        assert!(load(&around(31)).is_ok());
        assert_eq!(error(&around(32)), much);
        // An alias is as deep as what it names.
        let nested = |n: usize| format!("{}{}", "[".repeat(n), "]".repeat(n));
        let below = |n: usize| {
            let (open, close) = ("[".repeat(n), "]".repeat(n));
            format!("- &x {}\n- {open}*x{close}\n", nested(40))
        };
        assert!(load(&below(MAX_DEPTH - 41)).is_ok());
        assert_eq!(error(&below(MAX_DEPTH - 40)), "document nested too deeply");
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
