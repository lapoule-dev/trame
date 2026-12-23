//! Types that a description names and does not define (`ks-opaque-types`):
//! what the model says of them, and what stays refused without it.

use trame_core::model::Library;
use trame_core::model::hash::Hashes;
use trame_core::model::store::{parse, to_bytes};
use trame_core::model::tree::Tree;
use trame_ksy::import::import;

fn library(sources: &[&str], imports: &[&[usize]]) -> Library {
    Library {
        roots: sources
            .iter()
            .map(|source| import(source).unwrap_or_else(|error| panic!("{error}\n{source}")))
            .collect(),
        imports: imports.iter().map(|of| of.to_vec()).collect(),
    }
}

/// A description whose first type is `t`, little-endian, that may name types
/// which nothing defines.
fn described(rest: &str) -> String {
    format!("meta:\n  id: t\n  endian: le\n  encoding: ASCII\n  ks-opaque-types: true\n{rest}")
}

fn alone(source: &str) -> Library {
    library(&[source], &[&[]])
}

/// Names of types in every place that has one, some defined.
const NAMES: &str = "
params:
  - {id: p, type: given}
  - {id: q, type: 'many[]'}
  - {id: r, type: child}
  - {id: s, type: u1}
seq:
  - {id: a, type: hello}
  - {id: b, type: child}
  - {id: c, type: 'far::away(1)'}
  - {id: d, type: 'child::none'}
  - {id: e, type: child::inner}
  - id: f
    type:
      switch-on: s
      cases:
        1: one
        2: child
        3: u1
        _: hello
instances:
  g: {pos: 0, type: late}
  h: {value: 1}
types:
  child:
    seq:
      - {id: a, type: hello, if: false}
      - {id: b, type: t, if: false}
    types:
      inner: {seq: [{id: a, type: nested, if: false}]}
";

const NOT_DEFINED: [&str; 8] = [
    "child::none",
    "far::away",
    "given",
    "hello",
    "late",
    "many",
    "nested",
    "one",
];

#[test]
fn a_description_says_whether_it_may_name_types_that_nothing_defines() {
    let said = |line: &str| {
        let source = format!("meta:\n  id: t\n{line}seq:\n  - {{id: a, type: hello}}\n");
        alone(&source).roots[0].opaque_types
    };
    assert!(said("  ks-opaque-types: true\n"));
    assert!(!said("  ks-opaque-types: false\n"));
    assert!(!said(""));
    let wrong = import("meta: {id: t, ks-opaque-types: 1}\n").unwrap_err();
    assert!(wrong.to_string().contains("ks-opaque-types"), "{wrong}");
}

#[test]
fn a_tree_has_a_type_for_each_name_that_nothing_defines() {
    let library = alone(&described(NAMES));
    let plain = Tree::new(&library);
    let tree = Tree::with_opaque(&library);
    let first = plain.nodes().len();
    let names: Vec<String> = (first..tree.nodes().len())
        .map(|at| tree.path(at))
        .collect();
    assert_eq!(names, NOT_DEFINED);
    // The others are where they were.
    for at in 0..first {
        assert_eq!(tree.path(at), plain.path(at));
        assert_eq!(tree.opaque(at), None);
    }
    let find = |tree: &Tree, from: usize, name: &str| {
        let path: Vec<String> = name.split("::").map(str::to_string).collect();
        tree.find_type(from, &path)
    };
    for (at, name) in NOT_DEFINED.iter().enumerate() {
        // The same from any type of the description, and only with them.
        for from in 0..first {
            assert_eq!(find(&tree, from, name), Some(first + at), "{name}");
            assert_eq!(find(&plain, from, name), None, "{name}");
        }
        assert_eq!(tree.opaque(first + at).unwrap().join("::"), *name);
    }
    // What is defined is found first, and what no field names is not there.
    assert_eq!(find(&tree, 0, "child"), Some(1));
    assert_eq!(find(&tree, 0, "child::inner"), Some(2));
    assert_eq!(find(&tree, 0, "nowhere"), None);
    assert_eq!(find(&tree, 0, "away"), None);
}

/// The flag is that of the description whose text names the type: not that
/// of one that imports it, nor one that a nested type says.
#[test]
fn a_description_says_it_for_itself_alone() {
    let without = "meta: {id: u}\nseq:\n  - {id: a, type: hello, if: false}\n";
    let with = described("seq:\n  - {id: a, type: hello}\n  - {id: b, type: u}\n");
    let both = library(&[&with, without], &[&[1], &[]]);
    let tree = Tree::with_opaque(&both);
    let hello = ["hello".to_string()];
    assert_eq!(tree.nodes().len(), 3);
    assert_eq!(tree.find_type(0, &hello), Some(2));
    assert_eq!(tree.find_type(1, &hello), None);
    assert!(tree.may_be_opaque(0) && !tree.may_be_opaque(1));

    let nested = "
meta: {id: t}
seq:
  - {id: a, type: u}
types:
  u:
    meta: {ks-opaque-types: true}
    seq:
      - {id: a, type: hello}
";
    let library = alone(nested);
    assert_eq!(Tree::with_opaque(&library).nodes().len(), 2);
}

#[test]
fn an_imported_type_comes_before_one_that_nothing_defines() {
    let hello = "meta: {id: hello}\nseq:\n  - {id: one, type: u1}\n";
    let source = described("seq:\n  - {id: a, type: hello}\n");
    let both = library(&[&source, hello], &[&[1], &[]]);
    let tree = Tree::with_opaque(&both);
    assert_eq!(tree.nodes().len(), 2);
    assert_eq!(tree.find_type(0, &["hello".into()]), Some(1));
}

/// A name may be that of a type in one place and lead nowhere from another.
#[test]
fn a_name_is_looked_for_from_where_it_is_written() {
    let library = alone(&described(
        "
seq:
  - {id: a, type: inner}
  - {id: b, type: child}
types:
  child:
    seq:
      - {id: a, type: inner}
    types:
      inner: {seq: [{id: a, type: u1}]}
",
    ));
    let tree = Tree::with_opaque(&library);
    let inner = ["inner".to_string()];
    let paths: Vec<String> = (0..tree.nodes().len()).map(|at| tree.path(at)).collect();
    assert_eq!(paths, ["t", "t::child", "t::child::inner", "inner"]);
    assert_eq!(tree.find_type(0, &inner), Some(3));
    assert_eq!(tree.find_type(1, &inner), Some(2));
}

#[test]
fn it_is_stored_and_nothing_else_moves() {
    let with = alone(&described(NAMES));
    let mut without = with.clone();
    without.roots[0].opaque_types = false;
    let (long, short) = (to_bytes(&with), to_bytes(&without));
    assert_eq!(parse(&long).unwrap(), with);
    assert_eq!(parse(&short).unwrap(), without);
    // One byte says it, and none that nothing does.
    assert_eq!(long.len(), short.len() + 1);
    let at = long.iter().zip(&short).position(|(a, b)| a != b).unwrap();
    assert_eq!([&long[..at], &long[at + 1..]].concat(), short);
    // Beside type parameters and evidence, which have tags there too.
    let mut every = with;
    every.roots[0].type_params = vec!["x".into()];
    every.roots[0].types[0].opaque_types = true;
    assert_eq!(parse(&to_bytes(&every)).unwrap(), every);
}

#[test]
fn a_type_that_is_read_by_a_function_is_not_one_that_cannot_be_read() {
    let hash = |source: &str| alone(source).hash();
    let without = |source: &str| source.replace("  ks-opaque-types: true\n", "");
    // Nothing changes for a description that defines what it names.
    let all = described("seq:\n  - {id: a, type: u}\ntypes:\n  u: {seq: [{id: b, type: u1}]}\n");
    assert_eq!(hash(&all), hash(&without(&all)));
    let source = described("seq:\n  - {id: a, type: hello}\n");
    assert_ne!(hash(&source), hash(&without(&source)));
    // Its name is part of what the description is.
    assert_ne!(hash(&source), hash(&source.replace("hello", "world")));
    // The types that do not name one are what they were.
    let library = alone(&described(NAMES));
    let mut other = library.clone();
    other.roots[0].opaque_types = false;
    let (tree, plain) = (Tree::new(&library), Tree::new(&other));
    let (with, without) = (Hashes::of(&tree), Hashes::of(&plain));
    assert_ne!(with.get(0), without.get(0));
}
