//! What is wrong with the text of a description: a key that the language
//! does not have, a list where a mapping goes, a byte of 256, a value that
//! is not there.
//!
//! This is looked at before a description is imported, so that all that is
//! wrong is told at once and by its place, which is the way of keys to it:
//! `/types/header/seq/0/size`. What is told here is told by Kaitai's own
//! compiler too. What the importer refuses and Kaitai takes, or may take, is
//! left to the importer to say. What the names and the expressions mean is
//! not looked at: [`trame_core::typing`] does, on what is imported.
//!
//! The recursion is that of the tree of the text, which has a bound
//! ([`crate::yaml::MAX_DEPTH`]).

use std::collections::HashMap;
use std::fmt::Write;

use trame_core::expr::{self, Expr};
use trame_core::typing::{Wrong, is_name};

use crate::import::yaml_boolean;
use crate::joins;
use crate::scalar::{self, Plain};
use crate::yaml::Yaml;

/// The last version of the language that trame follows.
const VERSION: [u64; 3] = [0, 12, 0];
/// The first there is, for a description that says which it wants.
const FIRST: [u64; 3] = [0, 6, 0];

/// Something wrong in the text of a description.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Slip {
    /// Where, as the way of keys to it; nothing when the text is no tree
    /// there.
    pub at: Option<String>,
    pub line: usize,
    /// 0 where only the line is told.
    pub column: usize,
    pub said: String,
}

/// One step on the way of keys.
#[derive(Clone, Copy, Debug)]
pub(crate) enum Step<'y> {
    Key(&'y str),
    Item(usize),
}

/// Steps as a path. The path of nothing is `/`.
pub(crate) fn path(steps: &[Step]) -> String {
    let mut path = String::new();
    for step in steps {
        let _ = match step {
            Step::Key(key) => write!(path, "/{key}"),
            Step::Item(index) => write!(path, "/{index}"),
        };
    }
    match path.is_empty() {
        true => "/".into(),
        false => path,
    }
}

/// How a type says what is shown of it (`to-string`): the model does not
/// hold it, so what it gives is checked apart.
#[derive(Debug)]
pub(crate) struct Shown<'y> {
    /// The way of keys to the type.
    pub ty: Vec<Step<'y>>,
    pub expr: Expr,
    pub line: usize,
}

/// What a look at the text of a description found.
#[derive(Default)]
pub(crate) struct Shape<'y> {
    pub slips: Vec<Slip>,
    pub shown: Vec<Shown<'y>>,
    at: Vec<Step<'y>>,
    /// The line of what is looked at.
    line: usize,
}

/// Looks at a description.
pub(crate) fn look(doc: &Yaml) -> Shape<'_> {
    let mut shape = Shape {
        line: doc.line().max(1),
        ..Shape::default()
    };
    shape.twice(doc);
    shape.type_of(doc);
    if let Yaml::Map(_) = doc {
        let meta = doc.get("meta");
        if meta.is_none_or(|meta| matches!(meta, Yaml::Map(_)) && meta.get("id").is_none()) {
            let line = meta.map_or(0, Yaml::line).max(shape.line);
            let at = Step::Key("meta");
            shape.under(at, line, |shape| {
                shape.tell("a description names itself, and there is no `id`");
            });
        }
    }
    shape
}

/// Whether nothing is written where a value goes, or the word for it.
fn is_null(value: &Yaml) -> bool {
    let null = |text: &str| matches!(text, "" | "~" | "null" | "Null" | "NULL");
    value
        .scalar()
        .is_some_and(|scalar| scalar.plain && null(&scalar.text))
}

/// A text as it is shown in what is told: its start, when it is long.
fn short(text: &str) -> String {
    const MOST: usize = 60;
    match text.char_indices().nth(MOST) {
        Some((cut, _)) => format!("`{}...`", &text[..cut]),
        None => format!("`{text}`"),
    }
}

/// A key as YAML compares it: two ways to write one number, or one boolean,
/// are one key.
#[derive(PartialEq, Eq, Hash)]
enum Key<'y> {
    Number(i128),
    Boolean(bool),
    Text(&'y str),
}

/// A whole number, as YAML or an expression writes it.
fn whole(text: &str) -> Option<i128> {
    if let Some(value) = scalar::whole(text) {
        return Some(value);
    }
    let digit = |c: char| c == '-' || c == '+' || c.is_ascii_digit();
    match text.starts_with(digit).then(|| expr::parse(text)) {
        Some(Ok(Expr::Int(value))) => Some(value),
        _ => None,
    }
}

impl<'y> Shape<'y> {
    fn tell(&mut self, said: impl Into<String>) {
        self.slips.push(Slip {
            at: Some(path(&self.at)),
            line: self.line,
            column: 0,
            said: said.into(),
        });
    }

    /// Tells that something else is written than what goes here.
    fn wanted(&mut self, wanted: &str, value: &Yaml) {
        let is = match value {
            _ if is_null(value) => "nothing is there".into(),
            Yaml::Scalar(scalar) => format!("this is {}", short(&scalar.text)),
            Yaml::Seq(_) => "this is a list".into(),
            Yaml::Map(_) => "this is a mapping".into(),
        };
        self.tell(format!("{wanted} is wanted, and {is}"));
    }

    fn under(&mut self, step: Step<'y>, line: usize, look: impl FnOnce(&mut Self)) {
        let before = self.line;
        self.at.push(step);
        self.line = if line == 0 { before } else { line };
        look(self);
        self.line = before;
        self.at.pop();
    }

    /// The keys that a mapping gives twice, wherever it is.
    fn twice(&mut self, value: &'y Yaml) {
        let mut first: HashMap<Key, usize> = HashMap::new();
        for (key, value) in value.pairs() {
            if let Some(scalar) = key.scalar() {
                let number = scalar.plain.then(|| whole(&scalar.text)).flatten();
                let same = match (number, yaml_boolean(key)) {
                    (Some(number), _) => Key::Number(number),
                    (_, Some(boolean)) => Key::Boolean(boolean),
                    _ => Key::Text(&scalar.text),
                };
                match first.get(&same) {
                    Some(line) => self.slips.push(Slip {
                        at: None,
                        line: scalar.line,
                        column: scalar.column,
                        said: format!("the key {} is already on line {line}", short(&scalar.text)),
                    }),
                    None => drop(first.insert(same, scalar.line)),
                }
            }
            self.twice(value);
        }
        value.items().iter().for_each(|item| self.twice(item));
    }

    /// Each entry of a mapping, one step further, or that this is none.
    fn entries(&mut self, node: &'y Yaml, mut look: impl FnMut(&mut Self, &'y str, &'y Yaml)) {
        let Yaml::Map(pairs) = node else {
            return self.wanted("a mapping", node);
        };
        for (key, value) in pairs {
            match key.word() {
                Some(text) => self.under(Step::Key(text), key.line(), |shape| {
                    look(shape, text, value);
                }),
                None => self.wanted("a word for a key", key),
            }
        }
    }

    /// Each key of the language in a mapping: `look` says whether it is one
    /// that goes there. Those that start with `-` are for other tools.
    fn keys(&mut self, node: &'y Yaml, look: impl Fn(&mut Self, &'y str, &'y Yaml) -> bool) {
        self.entries(node, |shape, key, value| {
            if !key.starts_with('-') && !look(shape, key, value) {
                shape.tell("no such key goes here");
            }
        });
    }

    /// Each entry of a mapping of names to what they name.
    fn names(&mut self, node: &'y Yaml, look: impl Fn(&mut Self, &'y Yaml)) {
        self.entries(node, |shape, name, value| {
            shape.a_name(name);
            look(shape, value);
        });
    }

    fn list(&mut self, node: &'y Yaml, look: impl Fn(&mut Self, &'y Yaml)) {
        let Yaml::Seq(items) = node else {
            return self.wanted("a list", node);
        };
        for (index, item) in items.iter().enumerate() {
            self.under(Step::Item(index), item.line(), |shape| look(shape, item));
        }
    }

    /// The text of a value, told and nothing when there is none.
    fn text(&mut self, wanted: &str, value: &'y Yaml) -> Option<&'y str> {
        let text = value.word().filter(|_| !is_null(value));
        if text.is_none() {
            self.wanted(wanted, value);
        }
        text
    }

    fn a_name(&mut self, name: &str) {
        if !is_name(name) {
            self.tell(Wrong::NotAName(name.into()).to_string());
        }
    }

    fn name(&mut self, value: &'y Yaml) {
        if let Some(name) = self.text("a name", value) {
            self.a_name(name);
        }
    }

    fn word(&mut self, words: &[&str], wanted: &str, value: &'y Yaml) {
        let text = self.text(wanted, value);
        if text.is_some_and(|text| !words.contains(&text)) {
            self.wanted(wanted, value);
        }
    }

    /// `true` or `false`, or another word of YAML for them.
    fn boolean(&mut self, value: &'y Yaml) {
        let wanted = "`true` or `false`";
        let text = self.text(wanted, value);
        if text.is_some() && yaml_boolean(value).is_none() {
            self.wanted(wanted, value);
        }
    }

    fn byte(&mut self, value: &'y Yaml) {
        let wanted = "a number from 0 to 255";
        let number = self.text(wanted, value).map(whole);
        if number.is_some_and(|number| !number.is_some_and(|int| (0..=255).contains(&int))) {
            self.wanted(wanted, value);
        }
    }

    fn expression(&mut self, value: &'y Yaml) {
        self.expression_or("an expression", value);
    }

    /// An expression, where what `wanted` says may be written too. What YAML
    /// reads as a number or as a boolean is that.
    fn expression_or(&mut self, wanted: &str, value: &'y Yaml) {
        let known = value.scalar().is_some_and(|scalar| {
            let read = scalar::plain(&scalar.text);
            scalar.plain && matches!(read, Plain::Bool(_) | Plain::Int(_) | Plain::Float)
        });
        if let Some(text) = self.text(wanted, value).filter(|_| !known) {
            self.parsed(text);
        }
    }

    fn parsed(&mut self, text: &str) -> Option<Expr> {
        match expr::parse(text) {
            Ok(expr) => Some(expr),
            Err(error) => {
                self.tell(format!("{} is no expression: {error}", short(text)));
                None
            }
        }
    }

    /// What stands between the parentheses of `name(values)`: how many
    /// values, when they are.
    fn values(&mut self, text: &str) -> Option<usize> {
        match expr::parse(&format!("[{text}]")) {
            Ok(Expr::Array(values)) => Some(values.len()),
            Ok(_) => {
                self.tell(format!("{} is no list of values", short(text)));
                None
            }
            Err(mut error) => {
                // Without the bracket put before it.
                error.pos = error.pos.saturating_sub(1);
                self.tell(format!("{} is no list of values: {error}", short(text)));
                None
            }
        }
    }

    /// `name(values)`, or the name alone: the name, and how many values when
    /// there are parentheses.
    fn call<'t>(&mut self, text: &'t str) -> Option<(&'t str, Option<usize>)> {
        let text = text.trim();
        let Some((name, rest)) = text.split_once('(') else {
            return Some((text, None));
        };
        match rest.strip_suffix(')') {
            Some(values) => Some((name.trim(), Some(self.values(values)?))),
            None => {
                self.tell(format!("{}: a parenthesis is not closed", short(text)));
                None
            }
        }
    }

    /// The top of a description, or an entry of `types`.
    fn type_of(&mut self, node: &'y Yaml) {
        self.keys(node, |shape, key, value| {
            match key {
                "doc" | "doc-ref" => {}
                "meta" => shape.meta(value),
                "params" => shape.list(value, Self::param),
                "seq" => shape.list(value, |shape, field| shape.field(field, false)),
                "instances" => shape.names(value, |shape, field| shape.field(field, true)),
                "types" => shape.names(value, Self::type_of),
                "enums" => shape.names(value, Self::enumeration),
                "to-string" => shape.what_shows(value),
                _ => return false,
            }
            true
        });
    }

    fn what_shows(&mut self, value: &'y Yaml) {
        let text = self.text("an expression", value);
        if let Some(expr) = text.and_then(|text| self.parsed(text)) {
            self.shown.push(Shown {
                ty: self.at[..self.at.len() - 1].to_vec(),
                expr,
                line: self.line,
            });
        }
    }

    fn meta(&mut self, node: &'y Yaml) {
        const ORDER: (&[&str], &str) = (&["le", "be"], "`le` or `be`");
        self.keys(node, |shape, key, value| {
            match key {
                "title" | "application" | "file-extension" | "xref" | "license" | "tags"
                | "doc" | "doc-ref" => {}
                "id" => shape.name(value),
                "endian" if matches!(value, Yaml::Map(_)) => {
                    shape.switch(value, |shape, case| shape.word(ORDER.0, ORDER.1, case));
                }
                "endian" => shape.word(ORDER.0, "`le`, `be` or a switch", value),
                "bit-endian" => shape.word(ORDER.0, ORDER.1, value),
                "encoding" => drop(shape.text("the name of an encoding", value)),
                "ks-version" => shape.version(value),
                "ks-debug" | "ks-opaque-types" | "ks-zero-copy-substream" => shape.boolean(value),
                "imports" => match value {
                    // One alone, which Kaitai takes for a list of one.
                    Yaml::Scalar(_) if !is_null(value) => {}
                    _ => shape.list(value, |shape, one| {
                        shape.text("the path of a description", one);
                    }),
                },
                _ => return false,
            }
            true
        });
    }

    /// The version of the language that a description wants.
    fn version(&mut self, value: &'y Yaml) {
        let Some(written) = self.text("a version", value) else {
            return;
        };
        // Without quotes, YAML takes two numbers with a dot between for one
        // number, which ends with no zero.
        let digits = |text: &str| !text.is_empty() && text.bytes().all(|c| c.is_ascii_digit());
        let is_plain = value.scalar().is_some_and(|scalar| scalar.plain);
        let read = match written.split_once('.') {
            Some((whole, part)) if is_plain && digits(whole) && digits(part) => {
                match part.trim_end_matches('0') {
                    "" => format!("{whole}.0"),
                    part => format!("{whole}.{part}"),
                }
            }
            _ => written.to_string(),
        };
        let number = |part: &str| {
            let is_one = digits(part) && (part == "0" || !part.starts_with('0'));
            is_one.then(|| part.parse().unwrap_or(u64::MAX))
        };
        let parts: Option<Vec<u64>> = read.split('.').map(number).collect();
        let version = match parts.as_deref() {
            Some(&[major, minor]) => [major, minor, 0],
            Some(&[major, minor, patch]) => [major, minor, patch],
            _ => {
                return self.wanted("a version, as `0.9` or `0.10.1`,", value);
            }
        };
        let quotes = match read == written {
            true => String::new(),
            false => format!(", which `{written}` is without quotes"),
        };
        let said = |of: [u64; 3]| format!("{}.{}", of[0], of[1]);
        if version < FIRST {
            let first = said(FIRST);
            self.tell(format!(
                "there is no version before {first} to want, and this is {read}{quotes}"
            ));
        } else if version > VERSION {
            let last = said(VERSION);
            self.tell(format!(
                "version {read} of the language is wanted, and trame follows it to {last}"
            ));
        }
    }

    /// `{switch-on: expression, cases: {key: case}}`.
    fn switch(&mut self, node: &'y Yaml, case: impl Fn(&mut Self, &'y Yaml)) {
        self.keys(node, |shape, key, value| {
            match key {
                "doc" | "doc-ref" => {}
                "switch-on" => shape.expression(value),
                "cases" => shape.entries(value, |shape, key, value| {
                    if key != "_" {
                        shape.parsed(key);
                    }
                    case(shape, value);
                }),
                _ => return false,
            }
            true
        });
        for key in ["switch-on", "cases"] {
            if node.get(key).is_none() {
                self.tell(format!("a switch has `{key}`, and there is none"));
            }
        }
    }

    fn param(&mut self, node: &'y Yaml) {
        self.keys(node, |shape, key, value| {
            match key {
                "doc" | "doc-ref" => {}
                "id" => shape.name(value),
                "type" => drop(shape.text("the name of a type", value)),
                "enum" => drop(shape.text("the name of an enum", value)),
                _ => return false,
            }
            true
        });
    }

    fn enumeration(&mut self, node: &'y Yaml) {
        self.entries(node, |shape, key, label| {
            if whole(key).is_none() {
                shape.tell("an enum names whole numbers, and this is none");
            }
            match label {
                Yaml::Map(_) => {
                    shape.keys(label, |shape, key, value| {
                        match key {
                            "doc" | "doc-ref" => {}
                            "id" => shape.name(value),
                            _ => return false,
                        }
                        true
                    });
                    if label.get("id").is_none() {
                        shape.tell("a value of an enum has a name, and there is no `id`");
                    }
                }
                _ => shape.name(label),
            }
        });
    }

    /// The name of a type that is read, with what it is given. It is written
    /// as in an expression: from the first type when it starts with `::`,
    /// with blanks between its words, and `[]` after them, which says nothing
    /// here.
    fn type_name(&mut self, value: &'y Yaml) {
        let Some(text) = self.text("the name of a type", value) else {
            return;
        };
        let Some((name, _)) = self.call(text) else {
            return;
        };
        let word = |word: &str| {
            let rest = |c: char| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_';
            word.starts_with(|c: char| c.is_ascii_lowercase() || c == '_') && word.chars().all(rest)
        };
        let blank = [' ', '\n'];
        let words = name.strip_prefix("::").unwrap_or(name);
        let of_a_list = words
            .strip_suffix(']')
            .map(|rest| rest.trim_end_matches(blank));
        let words = of_a_list
            .and_then(|rest| rest.strip_suffix('['))
            .unwrap_or(words);
        if !words.split("::").all(|one| word(one.trim_matches(blank))) {
            self.tell(format!("{} is not the name of a type", short(name)));
        }
    }

    /// A field: in `seq`, or an instance.
    fn field(&mut self, node: &'y Yaml, instance: bool) {
        if instance && node.get("value").is_some() {
            return self.computed(node);
        }
        let before = self.slips.len();
        self.keys(node, |shape, key, value| {
            match key {
                "doc" | "doc-ref" => {}
                // The importer refuses it on an instance, which has a name.
                "id" if instance => {}
                "id" => shape.name(value),
                "type" => match value {
                    Yaml::Map(_) => shape.switch(value, Self::type_name),
                    Yaml::Scalar(_) if !is_null(value) => shape.type_name(value),
                    _ => shape.wanted("the name of a type, or a switch,", value),
                },
                "contents" => shape.contents(value),
                "size" | "if" | "repeat-expr" | "repeat-until" | "parent" => {
                    shape.expression(value);
                }
                "pos" | "io" if instance => shape.expression(value),
                "size-eos" | "include" | "consume" | "eos-error" => shape.boolean(value),
                "terminator" | "pad-right" => shape.byte(value),
                "encoding" => drop(shape.text("the name of an encoding", value)),
                "enum" => drop(shape.text("the name of an enum", value)),
                "process" => shape.process(value),
                "valid" => shape.valid(value),
                "repeat" => {
                    shape.word(&["expr", "eos", "until"], "`expr`, `eos` or `until`", value)
                }
                _ => return false,
            }
            true
        });
        // What the keys say together is looked at when each means something.
        if self.slips.len() == before {
            self.repeat(node);
            self.extent(node);
        }
    }

    /// That `repeat` goes with the key that it wants, and with no other.
    fn repeat(&mut self, node: &'y Yaml) {
        let repeat = node.get("repeat");
        let wants = match repeat.and_then(Yaml::text) {
            Some("expr") => Some("repeat-expr"),
            Some("until") => Some("repeat-until"),
            _ => None,
        };
        if let Some((key, repeat)) = wants.filter(|key| node.get(key).is_none()).zip(repeat) {
            return self.under(Step::Key("repeat"), repeat.line(), |shape| {
                shape.tell(format!("this goes with `{key}`, and there is none"));
            });
        }
        for (key, goes) in [("repeat-expr", "expr"), ("repeat-until", "until")] {
            if let Some(value) = node.get(key).filter(|_| wants != Some(key)) {
                self.under(Step::Key(key), value.line(), |shape| {
                    shape.tell(format!("this goes with `repeat: {goes}` alone"));
                });
            }
        }
    }

    /// That bytes and strings say where they end, once.
    fn extent(&mut self, node: &'y Yaml) {
        let has = |key: &str| node.get(key).is_some();
        let to_end = node.get("size-eos").and_then(yaml_boolean) == Some(true);
        let what = match node.get("type").map(Yaml::text) {
            None if has("contents") => return,
            // All of those that are joined.
            _ if has(joins::KEY) && !has("size") => return,
            None => "these bytes",
            Some(Some("str")) => "this string",
            Some(_) => return,
        };
        if has("size") && to_end {
            self.tell(format!(
                "`size` and `size-eos` both say where {what} end{}",
                if what == "these bytes" { "" } else { "s" }
            ));
        } else if !has("size") && !to_end && !has("terminator") {
            self.tell(format!(
                "nothing says how long {what} may be: `size`, `size-eos` or `terminator`"
            ));
        }
    }

    /// An instance that is worked out: nothing is read.
    fn computed(&mut self, node: &'y Yaml) {
        self.keys(node, |shape, key, value| {
            match key {
                "doc" | "doc-ref" => {}
                "value" | "if" => shape.expression(value),
                "enum" => drop(shape.text("the name of an enum", value)),
                _ => shape.tell("a value that is worked out is not read: this does not go with it"),
            }
            true
        });
    }

    fn contents(&mut self, value: &'y Yaml) {
        let wanted = "a string, or a list of bytes and strings,";
        match value {
            Yaml::Seq(_) => self.list(value, |shape, item| {
                shape.text("a byte or a string", item);
            }),
            _ => drop(self.text(wanted, value)),
        }
    }

    fn valid(&mut self, node: &'y Yaml) {
        let wanted = "an expression, or a mapping,";
        let Yaml::Map(_) = node else {
            return self.expression_or(wanted, node);
        };
        self.keys(node, |shape, key, value| {
            match key {
                "eq" | "min" | "max" | "expr" => shape.expression(value),
                "any-of" => match value {
                    // One alone, which Kaitai takes for a list of one.
                    Yaml::Scalar(_) if !is_null(value) => {}
                    _ => shape.list(value, Self::expression),
                },
                "in-enum" => {
                    shape.boolean(value);
                    if yaml_boolean(value) == Some(false) {
                        shape.tell("only `true` says something here: leave the key out");
                    }
                }
                _ => return false,
            }
            true
        });
    }

    fn process(&mut self, value: &'y Yaml) {
        let Some(text) = self.text("the name of a process", value) else {
            return;
        };
        // A comma may stand after the last value that a type is given, and
        // not here.
        let given = text.split_once('(');
        let given = given.and_then(|(_, rest)| rest.trim_end().strip_suffix(')'));
        if let Some(given) = given.filter(|given| given.trim_end().ends_with(',')) {
            return self.tell(format!("{}: nothing is after the last comma", short(given)));
        }
        let Some((name, given)) = self.call(text) else {
            return;
        };
        let rest = |c: char| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_' || c == '.';
        if !name.starts_with(|c: char| c.is_ascii_lowercase()) || !name.chars().all(rest) {
            self.tell(format!("{} is not the name of a process", short(name)));
        }
        if let ("xor" | "rol" | "ror", Some(given)) = (name, given)
            && given != 1
        {
            self.tell(format!("`{name}` takes one value, and is given {given}"));
        }
    }
}
