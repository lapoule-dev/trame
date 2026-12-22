//! Static census of the constructs used by `.ksy` descriptions.
//!
//! Nothing is interpreted: the scan walks each description, names what it
//! sees, and hands every expression to trame's own parser to learn whether
//! the expression language covers it.

use std::collections::BTreeMap;

use trame_core::expr::{self, Expr, UnOp};

use crate::yaml::{self, Yaml};

/// How often a construct appears.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct Count {
    /// Descriptions that use it at least once.
    pub files: usize,
    /// Occurrences over all descriptions.
    pub uses: usize,
}

/// An expression that trame's parser refused.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Rejected {
    pub file: String,
    pub line: usize,
    /// The key the expression was written under.
    pub key: String,
    pub text: String,
    pub error: String,
}

/// Construct usage over a set of descriptions. Constructs are named
/// `group/label`.
#[derive(Debug, Default)]
pub struct Census {
    pub files: usize,
    /// Files that are not a readable YAML document, with the reason.
    pub unreadable: Vec<(String, String)>,
    pub constructs: BTreeMap<String, Count>,
    /// `meta.license` of each description.
    pub licences: BTreeMap<String, usize>,
    pub expressions: usize,
    pub rejected: Vec<Rejected>,
}

impl Census {
    pub fn add(&mut self, file: &str, src: &str) {
        let doc = match yaml::load(src) {
            Ok(doc) => doc,
            Err(e) => return self.unreadable.push((file.to_string(), e.to_string())),
        };
        let mut one = Walk {
            file,
            uses: BTreeMap::new(),
            expressions: 0,
            rejected: Vec::new(),
        };
        one.spec(&doc, true);

        self.files += 1;
        let licence = doc
            .get("meta")
            .and_then(|m| m.get("license"))
            .and_then(Yaml::text);
        *self
            .licences
            .entry(licence.unwrap_or("(none)").to_string())
            .or_default() += 1;
        for (construct, uses) in one.uses {
            let count = self.constructs.entry(construct).or_default();
            count.files += 1;
            count.uses += uses;
        }
        self.expressions += one.expressions;
        self.rejected.extend(one.rejected);
    }

    pub fn count(&self, construct: &str) -> Count {
        self.constructs.get(construct).copied().unwrap_or_default()
    }
}

/// What a type reference names.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum TypeKind {
    Builtin,
    User,
    Switch,
}

/// Methods of the expression language that take no argument.
const METHODS: [&str; 9] = [
    "to_s", "to_i", "length", "size", "first", "last", "min", "max", "reverse",
];

/// Keys that carry no structure.
const SILENT: [&str; 3] = ["id", "doc", "doc-ref"];

struct Walk<'a> {
    file: &'a str,
    uses: BTreeMap<String, usize>,
    expressions: usize,
    rejected: Vec<Rejected>,
}

impl Walk<'_> {
    fn hit(&mut self, construct: impl Into<String>) {
        *self.uses.entry(construct.into()).or_default() += 1;
    }

    /// A key the level does not give a meaning to.
    fn other_key(&mut self, level: &str, key: &str) {
        if key.starts_with('-') {
            self.hit(format!("extension key/{key}"));
        } else if !SILENT.contains(&key) {
            self.hit(format!("unknown key/{level}: {key}"));
        }
    }

    /// A type: the top level of a description, or an entry of `types`.
    fn spec(&mut self, spec: &Yaml, top: bool) {
        for (key, value) in spec.pairs() {
            match key.text().unwrap_or_default() {
                "meta" => self.meta(value, top),
                "seq" => {
                    self.hit("spec/seq");
                    for attr in value.items() {
                        self.attr(attr, false);
                    }
                }
                "instances" => {
                    self.hit("spec/instances");
                    for (_, attr) in value.pairs() {
                        self.attr(attr, true);
                    }
                }
                "types" => {
                    self.hit("spec/types");
                    for (_, nested) in value.pairs() {
                        self.hit("spec/nested type");
                        self.spec(nested, false);
                    }
                }
                "enums" => {
                    self.hit("spec/enums");
                    for _ in value.pairs() {
                        self.hit("spec/enum");
                    }
                }
                "params" => {
                    self.hit("spec/params");
                    for param in value.items() {
                        self.hit("spec/parameter");
                        match param.get("type") {
                            Some(ty) => {
                                self.type_ref(ty, "param type");
                            }
                            None => self.hit("param type/none"),
                        }
                        if param.get("enum").is_some() {
                            self.hit("param type/with an enum");
                        }
                    }
                }
                "to-string" => {
                    self.expr("to-string", value);
                    self.hit("spec/to-string");
                }
                other => self.other_key("type", other),
            }
        }
    }

    fn meta(&mut self, meta: &Yaml, top: bool) {
        if !top {
            self.hit("meta/in a nested type");
        }
        for (key, value) in meta.pairs() {
            let key = key.text().unwrap_or_default();
            match key {
                "endian" | "bit-endian" => match value.text() {
                    Some(order) => self.hit(format!("meta/{key}: {order}")),
                    None => {
                        self.hit(format!("meta/{key}: switch-on"));
                        self.switch(value, |_, _| {});
                    }
                },
                "imports" => {
                    self.hit("meta/imports");
                    for _ in value.items() {
                        self.hit("meta/import");
                    }
                }
                "encoding" => {
                    self.hit("meta/encoding");
                    self.encoding(value);
                }
                "ks-opaque-types" | "ks-debug" => self.hit(format!("meta/{key}")),
                "title" | "application" | "file-extension" | "xref" | "license" | "ks-version"
                | "tags" => {}
                other => self.other_key("meta", other),
            }
        }
    }

    /// An entry of `seq`, or an instance.
    fn attr(&mut self, attr: &Yaml, instance: bool) {
        let mut kind = None;
        let has = |key: &str| attr.get(key).is_some();
        for (key, value) in attr.pairs() {
            let key = key.text().unwrap_or_default();
            match key {
                "type" => kind = Some(self.type_ref(value, "type")),
                "size" | "repeat-expr" => {
                    let fixed = matches!(self.expr(key, value), Some(Expr::Int(_)));
                    self.hit(format!(
                        "attr/{key}: {}",
                        if fixed { "constant" } else { "computed" }
                    ));
                }
                "repeat-until" | "if" | "pos" | "io" | "value" | "parent" => {
                    self.expr(key, value);
                    self.hit(format!("attr/{key}"));
                }
                "repeat" => self.hit(format!("attr/repeat: {}", value.text().unwrap_or("?"))),
                "contents" => self.hit("attr/contents"),
                "valid" => self.valid(value),
                "process" => self.process(value),
                "encoding" => {
                    self.hit("attr/encoding");
                    self.encoding(value);
                }
                "size-eos" | "terminator" | "consume" | "include" | "eos-error" | "pad-right"
                | "enum" => self.hit(format!("attr/{key}")),
                other => self.other_key("attribute", other),
            }
        }

        if instance {
            self.hit(match (has("value"), has("pos"), has("io")) {
                (true, _, _) => "instance/computed value",
                (false, true, true) => "instance/at a position in another stream",
                (false, true, false) => "instance/at a position",
                (false, false, _) => "instance/at the current position",
            });
        }
        if kind.is_none() && !has("contents") && !has("value") {
            self.hit("type/raw bytes (no type)");
        }
        let sized = has("size") || has("size-eos") || has("terminator");
        if sized && matches!(kind, Some(TypeKind::User | TypeKind::Switch)) {
            self.hit("attr/substream: sized user type");
        }
    }

    fn encoding(&mut self, name: &Yaml) {
        let name = name.text().unwrap_or("?").trim().to_ascii_uppercase();
        self.hit(format!("encoding/{name}"));
    }

    /// `valid: x`, or a mapping of checks.
    fn valid(&mut self, valid: &Yaml) {
        if valid.scalar().is_some() {
            self.hit("valid/eq");
            self.expr("valid", valid);
            return;
        }
        for (key, value) in valid.pairs() {
            let key = key.text().unwrap_or_default();
            self.hit(format!("valid/{key}"));
            match key {
                "eq" | "min" | "max" | "expr" => {
                    self.expr("valid", value);
                }
                "any-of" => value
                    .items()
                    .iter()
                    .for_each(|item| drop(self.expr("valid", item))),
                _ => {}
            }
        }
    }

    /// `process: name` or `process: name(args)`.
    fn process(&mut self, process: &Yaml) {
        let text = process.text().unwrap_or_default();
        let (name, args) = split_args(text);
        let known = ["xor", "rol", "ror", "zlib"].contains(&name);
        self.hit(format!(
            "process/{}",
            if known { name } else { "custom routine" }
        ));
        self.args("process", args, process.line());
    }

    /// A `type:` value: a name, or a switch between names.
    fn type_ref(&mut self, ty: &Yaml, group: &str) -> TypeKind {
        let Some(text) = ty.text() else {
            self.hit(format!("{group}/switch-on"));
            self.switch(ty, |walk, case| {
                walk.type_ref(case, "switch case");
            });
            return TypeKind::Switch;
        };
        let (name, args) = split_args(text);
        let (label, kind) = classify(name);
        self.hit(format!("{group}/{label}"));
        if label.starts_with("bit field") {
            self.hit(format!("{group}/bit field, any width"));
        }
        if kind == TypeKind::User {
            if args.is_some() {
                self.hit(format!("{group}/user type with arguments"));
            }
            if name.contains("::") {
                self.hit(format!("{group}/user type named by path"));
            }
        }
        self.args("type", args, ty.line());
        kind
    }

    /// `{switch-on: expr, cases: {expr: value}}`.
    fn switch(&mut self, switch: &Yaml, mut case: impl FnMut(&mut Self, &Yaml)) {
        if let Some(on) = switch.get("switch-on") {
            self.expr("switch-on", on);
        }
        for (key, value) in switch.get("cases").map_or(&[][..], Yaml::pairs) {
            if key.text() == Some("_") {
                self.hit("switch case/default (_)");
            }
            self.expr("cases", key);
            case(self, value);
        }
    }

    /// The arguments between the parentheses of `name(args)`.
    fn args(&mut self, key: &str, args: Option<&str>, line: usize) {
        if let Some(args) = args {
            self.source(key, &format!("[{args}]"), line);
        }
    }

    fn expr(&mut self, key: &str, value: &Yaml) -> Option<Expr> {
        match value.scalar() {
            Some(scalar) => self.source(key, &scalar.text, scalar.line),
            None => {
                self.hit(format!("unknown key/{key}: not a scalar"));
                None
            }
        }
    }

    fn source(&mut self, key: &str, text: &str, line: usize) -> Option<Expr> {
        self.expressions += 1;
        match expr::parse(text) {
            Ok(tree) => {
                self.walk(&tree);
                Some(tree)
            }
            Err(e) => {
                self.rejected.push(Rejected {
                    file: self.file.to_string(),
                    line,
                    key: key.to_string(),
                    text: text.to_string(),
                    error: e.to_string(),
                });
                None
            }
        }
    }

    /// Names what an expression uses. The parser bounds the depth.
    fn walk(&mut self, tree: &Expr) {
        match tree {
            Expr::Int(_) => self.hit("expr/literal: integer"),
            Expr::Float(_) => self.hit("expr/literal: float"),
            Expr::Str(_) => self.hit("expr/literal: string"),
            Expr::Bool(_) => self.hit("expr/literal: boolean"),
            Expr::EnumLit { .. } => self.hit("expr/literal: enum value"),
            Expr::Name(name) if name.starts_with('_') => self.hit(format!("expr/name: {name}")),
            Expr::Name(_) => self.hit("expr/name: a field"),
            Expr::Array(items) => {
                self.hit("expr/literal: array");
                items.iter().for_each(|item| self.walk(item));
            }
            Expr::Unary(op, a) => {
                self.hit(match op {
                    UnOp::Neg => "expr/operator: unary -",
                    UnOp::BitNot => "expr/operator: ~",
                    UnOp::Not => "expr/operator: not",
                });
                self.walk(a);
            }
            Expr::Binary(op, a, b) => {
                self.hit(format!("expr/operator: {}", op.symbol()));
                self.walk(a);
                self.walk(b);
            }
            Expr::Ternary(cond, a, b) => {
                self.hit("expr/operator: ?:");
                [cond, a, b].into_iter().for_each(|part| self.walk(part));
            }
            Expr::Member(base, name) => {
                let on_stream = matches!(&**base, Expr::Name(n) | Expr::Member(_, n) if n == "_io");
                if on_stream {
                    self.hit(format!("expr/stream: _io.{name}"));
                } else if METHODS.contains(&name.as_str()) {
                    self.hit(format!("expr/method: .{name}"));
                } else if name.starts_with('_') {
                    self.hit(format!("expr/member: .{name}"));
                } else {
                    self.hit("expr/member: a field of a field");
                }
                self.walk(base);
            }
            Expr::Call(base, name, args) => {
                self.hit(format!("expr/method: .{name}(...)"));
                self.walk(base);
                args.iter().for_each(|arg| self.walk(arg));
            }
            Expr::Index(base, index) => {
                self.hit("expr/index: [...]");
                self.walk(base);
                self.walk(index);
            }
            Expr::Cast(base, _) => {
                self.hit("expr/cast: .as<...>");
                self.walk(base);
            }
            Expr::SizeOf { bits: false, .. } => self.hit("expr/sizeof<...>"),
            Expr::SizeOf { bits: true, .. } => self.hit("expr/bitsizeof<...>"),
            Expr::Interp(parts) => {
                self.hit("expr/literal: string with values inside");
                let values = parts.iter().filter(|part| !matches!(part, Expr::Str(_)));
                values.for_each(|value| self.walk(value));
            }
        }
    }
}

/// Splits `name(args)` into the name and what is between the parentheses.
fn split_args(text: &str) -> (&str, Option<&str>) {
    let text = text.trim();
    match text.split_once('(') {
        Some((name, rest)) if rest.ends_with(')') => (name.trim(), Some(&rest[..rest.len() - 1])),
        _ => (text, None),
    }
}

/// Names the kind of a type from its name alone.
fn classify(name: &str) -> (&'static str, TypeKind) {
    let name = name.strip_suffix("[]").unwrap_or(name);
    let (base, order) = match name
        .len()
        .checked_sub(2)
        .and_then(|at| name.split_at_checked(at))
    {
        Some((base, "le" | "be")) => (base, true),
        _ => (name, false),
    };
    let bytes = |prefixes: &[char], widths: &[&str]| {
        base.strip_prefix(prefixes)
            .is_some_and(|width| widths.contains(&width))
    };
    let label = if bytes(&['u', 's'], &["1"]) && !order {
        "integer, one byte"
    } else if bytes(&['u', 's'], &["2", "4", "8"]) {
        if order {
            "integer, byte order given"
        } else {
            "integer, default byte order"
        }
    } else if bytes(&['f'], &["4", "8"]) {
        if order {
            "float, byte order given"
        } else {
            "float, default byte order"
        }
    } else if base
        .strip_prefix('b')
        .is_some_and(|n| !n.is_empty() && n.bytes().all(|c| c.is_ascii_digit()))
    {
        if base == "b1" {
            "bit field, one bit (boolean)"
        } else {
            "bit field, several bits"
        }
    } else {
        match name {
            "str" => "string (str)",
            "strz" => "string, zero-terminated (strz)",
            "bytes" | "bool" | "io" | "struct" | "any" => {
                "other built-in (bytes, bool, io, struct, any)"
            }
            _ => return ("user type", TypeKind::User),
        }
    };
    (label, TypeKind::Builtin)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An invented format that touches most constructs.
    const SAMPLE: &str = r#"
meta:
  id: sample
  license: CC0-1.0
  endian: le
  imports:
    - common/other
    - common/more
  -custom: kept
seq:
  - id: magic
    contents: [0x89, "TRM"]
  - id: version
    type: u1
    valid:
      min: 1
      max: 3
  - id: num_blocks
    type: u4
  - id: name
    type: strz
    encoding: UTF-8
  - id: blocks
    type: block(version, _index)
    repeat: expr
    repeat-expr: num_blocks
  - id: trailer
    size: 16
    process: xor(0x5a)
  - id: rest
    size-eos: true
instances:
  first_kind:
    value: 'blocks[0].kind == kind::data ? 1 : _root.version.to_s.length'
  directory:
    pos: _io.size - 8
    type: u8be
types:
  block:
    params:
      - id: version
        type: u1
      - id: index
        type: s4
    seq:
      - id: kind
        type: u1
        enum: kind
      - id: flags
        type: b3
      - id: last
        type: b1
      - id: len
        type: u2
      - id: body
        size: len
        type:
          switch-on: kind
          cases:
            'kind::data': data
            'kind::text': strz
            _: other::raw
      - id: bad
        if: len ==
enums:
  kind:
    1: data
    2: text
"#;

    fn sample() -> Census {
        let mut census = Census::default();
        census.add("sample.ksy", SAMPLE);
        census
    }

    #[test]
    fn counts_constructs() {
        let census = sample();
        assert_eq!(census.files, 1);
        assert_eq!(census.licences.get("CC0-1.0"), Some(&1));
        for (construct, uses) in [
            ("meta/endian: le", 1),
            ("meta/import", 2),
            ("extension key/-custom", 1),
            ("spec/seq", 2),
            ("spec/nested type", 1),
            ("spec/enum", 1),
            ("spec/parameter", 2),
            ("param type/integer, one byte", 1),
            ("param type/integer, default byte order", 1),
            ("attr/contents", 1),
            ("valid/min", 1),
            ("valid/max", 1),
            ("type/integer, one byte", 2),
            ("type/integer, default byte order", 2),
            ("type/integer, byte order given", 1),
            ("type/string, zero-terminated (strz)", 1),
            ("type/user type", 1),
            ("type/user type with arguments", 1),
            ("type/bit field, several bits", 1),
            ("type/bit field, one bit (boolean)", 1),
            ("type/bit field, any width", 2),
            ("encoding/UTF-8", 1),
            ("type/switch-on", 1),
            ("switch case/user type", 2),
            ("switch case/user type named by path", 1),
            ("switch case/string, zero-terminated (strz)", 1),
            ("switch case/default (_)", 1),
            ("type/raw bytes (no type)", 3),
            ("attr/repeat: expr", 1),
            ("attr/repeat-expr: computed", 1),
            ("attr/size: constant", 1),
            ("attr/size: computed", 1),
            ("attr/size-eos", 1),
            ("attr/substream: sized user type", 1),
            ("process/xor", 1),
            ("attr/enum", 1),
            ("attr/encoding", 1),
            ("instance/computed value", 1),
            ("instance/at a position", 1),
            ("expr/stream: _io.size", 1),
            ("expr/name: _index", 1),
            ("expr/name: _root", 1),
            ("expr/operator: ?:", 1),
            ("expr/operator: ==", 1),
            ("expr/index: [...]", 1),
            ("expr/literal: enum value", 3),
            ("expr/method: .to_s", 1),
            ("expr/method: .length", 1),
            ("expr/member: a field of a field", 2),
        ] {
            assert_eq!(
                census.count(construct),
                Count { files: 1, uses },
                "{construct}"
            );
        }
        let unknown: Vec<_> = census
            .constructs
            .keys()
            .filter(|k| k.starts_with("unknown"))
            .collect();
        assert!(unknown.is_empty(), "{unknown:?}");
    }

    #[test]
    fn records_the_expressions_trame_refuses() {
        let census = sample();
        assert_eq!(census.expressions, 14);
        assert_eq!(
            census.rejected,
            [Rejected {
                file: "sample.ksy".into(),
                line: 64,
                key: "if".into(),
                text: "len ==".into(),
                error: "unexpected end of expression at offset 6".into(),
            }]
        );
    }

    #[test]
    fn counts_files_once_and_uses_every_time() {
        let mut census = sample();
        census.add(
            "other.ksy",
            "meta: {id: o}\nseq:\n  - {id: a, type: u1}\n  - {id: b, type: s1}\n",
        );
        census.add("broken.ksy", "seq: [");
        assert_eq!(census.files, 2);
        assert_eq!(
            census.count("type/integer, one byte"),
            Count { files: 2, uses: 4 }
        );
        assert_eq!(census.count("spec/enum"), Count { files: 1, uses: 1 });
        assert_eq!(census.licences.get("(none)"), Some(&1));
        assert_eq!(census.unreadable.len(), 1);
        assert_eq!(census.unreadable[0].0, "broken.ksy");
    }

    #[test]
    fn rarer_keys() {
        let mut census = Census::default();
        census.add(
            "x.ksy",
            "meta: {id: x, encoding: ascii}\nto-string: name + '!'\nseq:\n  - {id: a, type: sub, parent: _parent}\n  - {id: name, type: str, size: 4, encoding: ' utf-16le '}\n",
        );
        for construct in [
            "spec/to-string",
            "attr/parent",
            "expr/name: _parent",
            "meta/encoding",
            "attr/encoding",
            "encoding/ASCII",
            "encoding/UTF-16LE",
        ] {
            assert_eq!(census.count(construct).uses, 1, "{construct}");
        }
        assert_eq!(census.expressions, 3);
        assert!(census.constructs.keys().all(|k| !k.starts_with("unknown")));
    }

    #[test]
    fn unknown_keys_are_reported_not_dropped() {
        let mut census = Census::default();
        census.add(
            "x.ksy",
            "sequence: []\nmeta: {idd: x}\nseq:\n  - {id: a, typo: u1, size: [1]}\n",
        );
        for construct in [
            "unknown key/type: sequence",
            "unknown key/meta: idd",
            "unknown key/attribute: typo",
            "unknown key/size: not a scalar",
        ] {
            assert_eq!(census.count(construct).uses, 1, "{construct}");
        }
    }

    #[test]
    fn type_names() {
        for (name, label) in [
            ("u1", "integer, one byte"),
            ("s1", "integer, one byte"),
            ("u2", "integer, default byte order"),
            ("s8be", "integer, byte order given"),
            ("u4le", "integer, byte order given"),
            ("f4", "float, default byte order"),
            ("f8le", "float, byte order given"),
            ("b1", "bit field, one bit (boolean)"),
            ("b12", "bit field, several bits"),
            ("b4le", "bit field, several bits"),
            ("str", "string (str)"),
            ("strz", "string, zero-terminated (strz)"),
            ("bytes", "other built-in (bytes, bool, io, struct, any)"),
            ("u1[]", "integer, one byte"),
            // Not built-in: wrong width, or only looks like one.
            ("u3", "user type"),
            ("u1le", "user type"),
            ("b", "user type"),
            ("ble", "user type"),
            ("table", "user type"),
            ("file", "user type"),
            ("u", "user type"),
            ("", "user type"),
        ] {
            assert_eq!(classify(name).0, label, "{name:?}");
        }
        assert_eq!(split_args("blk(1, f(2))"), ("blk", Some("1, f(2)")));
        assert_eq!(split_args(" zlib "), ("zlib", None));
        assert_eq!(split_args("odd(1"), ("odd(1", None));
    }
}
