//! The strings of a description: escapes in double quotes, and strings
//! with values inside them (`f"..."`), from the description to the model,
//! its stored form, its hashes, what it depends on, the census and the
//! lowering. Every description here is written for this file.

use std::thread;

use trame_core::expr::{Expr, MAX_DEPTH, UnOp};
use trame_core::lower::lower;
use trame_core::model::check::{Wrong, faults};
use trame_core::model::deps::Via;
use trame_core::model::store::{self, ErrorKind};
use trame_core::model::tree::Tree;
use trame_core::model::{Attr, InstanceBody, Library, Number, Type, What};
use trame_core::prim::Prim;
use trame_ksy::import::import;
use trame_ksy::scan::Census;
use trame_ksy::{deps, stored};

fn library(source: &str) -> Library {
    Library::alone(import(source).unwrap_or_else(|error| panic!("{error}")))
}

/// The expression of a computed instance of a type.
fn value<'a>(ty: &'a Type, id: &str) -> &'a Expr {
    let instance = ty.instances.iter().find(|instance| instance.id == id);
    match &instance.unwrap_or_else(|| panic!("no instance {id}")).body {
        InstanceBody::Value { value, .. } => value,
        other => panic!("{id}: {other:?}"),
    }
}

fn text(text: &str) -> Expr {
    Expr::Str(text.into())
}

fn name(name: &str) -> Expr {
    Expr::Name(name.into())
}

/// A description that writes strings every way.
const SHOWN: &str = r#"meta:
  id: shown
  encoding: UTF-8
seq:
  - id: label
    type: str
    size: 3
  - id: count
    type: u1
instances:
  escaped:
    value: '"\a\b\t\n\v\f\r\e\"\\\0\7\101\u00e9"'
  after_zero:
    value: '"\0\65\65"'
  nothing:
    value: f""
  plain:
    value: f"tab\there"
  both:
    value: 'f"{label}: {count + 1}"'
  block:
    value: |
      f"[{count}]"
  folded:
    value: f"is {'text'}"
  inner:
    value: 'f"<{f"{count}"}>"'
  braces:
    value: 'f"\u007b{count}\u007d"'
"#;

#[test]
fn a_description_gives_the_strings_it_writes_to_the_model() {
    let ty = import(SHOWN).unwrap_or_else(|error| panic!("{error}"));
    assert_eq!(
        value(&ty, "escaped"),
        &text("\u{7}\u{8}\t\n\u{b}\u{c}\r\u{1b}\"\\\0\u{7}A\u{e9}")
    );
    assert_eq!(value(&ty, "after_zero"), &text("\u{0}55"));
    assert_eq!(value(&ty, "nothing"), &Expr::Interp(vec![]));
    assert_eq!(value(&ty, "plain"), &Expr::Interp(vec![text("tab\there")]));
    let sum = trame_core::expr::parse("count + 1").unwrap();
    assert_eq!(
        value(&ty, "both"),
        &Expr::Interp(vec![name("label"), text(": "), sum])
    );
    // A value written as a block ends with a line break, which is no text.
    assert_eq!(
        value(&ty, "block"),
        &Expr::Interp(vec![text("["), name("count"), text("]")])
    );
    assert_eq!(value(&ty, "folded"), &Expr::Interp(vec![text("is text")]));
    let count = Expr::Interp(vec![name("count")]);
    assert_eq!(
        value(&ty, "inner"),
        &Expr::Interp(vec![text("<"), count, text(">")])
    );
    assert_eq!(
        value(&ty, "braces"),
        &Expr::Interp(vec![text("{"), name("count"), text("}")])
    );
}

#[test]
fn a_string_that_is_malformed_is_refused_with_its_line() {
    let cases = [
        ("f\"abc={count\"", "unterminated string at offset 12"),
        ("f\"{}\"", "unexpected token at offset 3"),
        ("f\"a}\"", "`}` that ends no value at offset 3"),
        ("\"\\400\"", "octal escape above \\177 at offset 1"),
        ("\"\\x41\"", "unknown escape at offset 1"),
    ];
    for (written, why) in cases {
        let source = format!("meta:\n  id: t\ninstances:\n  bad:\n    value: '{written}'\n");
        let error = import(&source).unwrap_err();
        assert_eq!((error.line, error.construct.as_str()), (5, "attr/value"));
        assert_eq!(error.msg, format!("`{written}`: {why}"));
    }
}

#[test]
fn such_strings_are_stored_and_read_back_the_same() {
    let library = library(SHOWN);
    let kept = stored::keep(&library);
    assert_eq!(kept.lost, None);
    let bytes = store::to_bytes(&library);
    assert_eq!(bytes.len(), kept.bytes);
    let back = store::parse(&bytes).unwrap_or_else(|error| panic!("{error}"));
    assert_eq!(back, library);
    assert_eq!(back.hash(), library.hash());
    // The stored form holds each expression as the text of its storage
    // form: a brace of the text as an escape, a value between braces.
    let held = |text: &str| bytes.windows(text.len()).any(|at| at == text.as_bytes());
    assert!(held(r#"f"{label}: {(count + 1)}""#));
    assert!(held(r#"f"<{f"{count}"}>""#));
    assert!(held(r#"f"\u007b{count}\u007d""#));
    assert!(held(r#"f"is text""#));
    assert!(held(r#"f"""#));
}

#[test]
fn the_hash_of_a_type_follows_what_such_a_string_says() {
    let hash = |written: &str| {
        let source = format!("meta:\n  id: t\ninstances:\n  shown:\n    value: '{written}'\n");
        library(&source).hash()
    };
    let base = hash(r#"f"a{count}b""#);
    assert_eq!(hash(r#"f"a{ count }b""#), base);
    // Another text, another value, another order, a part less.
    for other in [
        r#"f"A{count}b""#,
        r#"f"a{count}c""#,
        r#"f"a{total}b""#,
        r#"f"a{count + 0}b""#,
        r#"f"{count}ab""#,
        r#"f"ab{count}""#,
        r#"f"a{count}""#,
        r#"f"{count}b""#,
        r#"f"a{count}b{count}""#,
        r#"f"a{f"{count}"}b""#,
    ] {
        assert_ne!(hash(other), base, "{other}");
    }
    // A value written as a string is text: the same tree, the same hash.
    assert_eq!(hash(r#"f"a{"b"}""#), hash(r#"f"ab""#));
    // A string with no value inside is not the plain string, nor the name.
    assert_ne!(hash(r#"f"ab""#), hash(r#""ab""#));
    assert_ne!(hash(r#"f"{count}""#), hash("count"));
    assert_ne!(hash(r#"f"""#), hash(r#""""#));
    assert_ne!(hash(r#"f"{[a]}""#), hash("[a]"));
    assert_ne!(hash(r#"f"{a}{b}""#), hash("[a, b]"));
}

#[test]
fn what_a_value_of_such_a_string_names_is_what_its_type_depends_on() {
    let source = r#"meta:
  id: t
seq:
  - id: first
    type: inner
types:
  inner:
    seq:
      - id: a
        type: u1
        if: f"{_parent.first.a}{kind::one.to_i}" == f"{missing::none.to_i}"
enums:
  kind:
    1: one
"#;
    let found = deps::measure(&library(source));
    assert_eq!(found.types, 2);
    // The type that names its parent inside a value cannot be read alone.
    assert_eq!(found.alone, 1);
    assert_eq!(found.refs.get(&Via::Label), Some(&1));
    assert_eq!(
        found.missing,
        [("t::inner".to_string(), Via::Label, "missing".to_string())]
    );
}

#[test]
fn the_census_counts_such_a_string_and_what_its_values_use() {
    let source = r#"meta:
  id: t
seq:
  - id: count
    type: u1
instances:
  shown:
    value: 'f"n={count + 1} of {total.to_s}"'
  plain:
    value: '"text"'
"#;
    let mut census = Census::default();
    census.add("t.ksy", source);
    assert!(census.rejected.is_empty(), "{:?}", census.rejected);
    let uses = |construct: &str| census.count(construct).uses;
    assert_eq!(uses("expr/literal: string with values inside"), 1);
    // The text of such a string is not one more literal string.
    assert_eq!(uses("expr/literal: string"), 1);
    assert_eq!(uses("expr/operator: +"), 1);
    assert_eq!(uses("expr/name: a field"), 2);
    assert_eq!(uses("expr/method: .to_s"), 1);
    assert_eq!(uses("expr/literal: integer"), 1);
}

#[test]
fn the_lowering_refuses_such_a_string_by_name_where_a_number_is_asked() {
    let described = |size: &str| {
        let source = format!(
            "meta:\n  id: t\nseq:\n  - id: count\n    type: u1\n  - id: body\n    size: {size}\n"
        );
        lower(&library(&source))
    };
    assert!(described("count").is_ok());
    let refused = described("f\"{count}\"").unwrap_err();
    let named: Vec<String> = refused.iter().map(ToString::to_string).collect();
    assert_eq!(named, ["t/body: expr/string with values inside"]);

    // A computed instance that nothing asks for stops no plan, whatever it
    // says: it is not read.
    let unused = "meta:\n  id: t\nseq:\n  - id: count\n    type: u1\ninstances:\n  shown:\n    value: f\"n={count}\"\n";
    assert!(lower(&library(unused)).is_ok());
}

// Trees built by hand: what a description cannot write.

/// A type whose one field is read under this condition.
fn conditional(cond: Expr) -> Library {
    let byte = Prim::from_name("u1").unwrap();
    let field = Attr {
        id: Some("a".into()),
        cond: Some(cond),
        ..Attr::new(What::Number(Number::Exact(byte)))
    };
    Library::alone(Type {
        id: "t".into(),
        seq: vec![field],
        ..Type::default()
    })
}

/// A name in so many negations that the tree is `depth` deep.
fn negated(depth: usize) -> Expr {
    let down = |expr, _| Expr::Unary(UnOp::Neg, Box::new(expr));
    (1..depth).fold(name("x"), down)
}

/// A name in so many such strings that the tree is `depth` deep.
fn strings(depth: usize) -> Expr {
    (1..depth).fold(name("x"), |expr, _| Expr::Interp(vec![expr]))
}

/// Runs on far less stack than a call for each level of a deep tree takes.
fn on_a_small_stack<T: Send>(work: impl FnOnce() -> T + Send) -> T {
    thread::scope(|scope| {
        let thread = thread::Builder::new().stack_size(128 * 1024);
        thread.spawn_scoped(scope, work).unwrap().join().unwrap()
    })
}

#[test]
fn a_tree_too_deep_in_or_of_such_strings_is_not_stored_and_is_a_fault() {
    let deepest = [
        strings(MAX_DEPTH),
        Expr::Interp(vec![text("a"), negated(MAX_DEPTH - 1), text("b")]),
    ];
    for expr in deepest {
        let library = conditional(expr);
        let bytes = store::to_bytes(&library);
        assert_eq!(store::parse(&bytes).as_ref(), Ok(&library));
        assert_eq!(faults(&Tree::new(&library)), []);
    }
    let too_deep = [
        strings(MAX_DEPTH + 1),
        strings(3_000),
        Expr::Interp(vec![text("a"), negated(MAX_DEPTH), text("b")]),
        Expr::Interp(vec![negated(3_000)]),
        Expr::Interp(vec![name("y"), Expr::Interp(vec![negated(3_000)])]),
    ];
    for expr in too_deep {
        let library = conditional(expr);
        // Nothing recurses to find that it is too deep.
        let (bytes, found) = on_a_small_stack(|| {
            let tree = Tree::new(&library);
            (store::to_bytes(&library), faults(&tree))
        });
        let error = store::parse(&bytes).unwrap_err();
        assert!(matches!(error.kind, ErrorKind::Expr(_)), "{error}");
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].wrong, Wrong::TooDeep);
    }
}

#[test]
fn a_tree_that_its_text_does_not_read_as_is_not_stored() {
    // Two texts in a row are one text once read: the bytes hold no
    // expression, and are refused.
    let split = conditional(Expr::Interp(vec![text("a"), text("b")]));
    let error = store::parse(&store::to_bytes(&split)).unwrap_err();
    assert!(matches!(error.kind, ErrorKind::Expr(_)), "{error}");
    let whole = conditional(Expr::Interp(vec![text("ab")]));
    assert_eq!(store::parse(&store::to_bytes(&whole)), Ok(whole));

    // Another writing of the same string is not the one writing of it.
    let bytes = store::to_bytes(&conditional(Expr::Interp(vec![text("{")])));
    let canon = br#"f"\u007b""#;
    let other = br#"f"{"\u007b"}""#;
    let at = bytes.windows(canon.len()).position(|part| part == canon);
    let at = at.expect("the text of the expression");
    let mut changed = bytes[..at].to_vec();
    changed.extend_from_slice(other);
    changed.extend_from_slice(&bytes[at + canon.len()..]);
    // The length of the text stands before it, in eight bytes.
    let length = (other.len() as u64).to_le_bytes();
    changed[at - 8..at].copy_from_slice(&length);
    let error = store::parse(&changed).unwrap_err();
    assert_eq!(error.kind, ErrorKind::ExprWriting);
}
