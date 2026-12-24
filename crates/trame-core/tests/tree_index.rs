//! What the name of a type means from a type, rule by rule, and the work it
//! takes to find it among many types beside each other.
//!
//! The rules are those the lookup had when it compared the names one by
//! one. That lookup is kept here, written over what the tree shows, and the
//! tree is held to it: on the libraries of each rule, and on libraries that
//! are drawn.
//!
//! The work is counted, not timed: the tree says how many times it compared
//! two names. Two tests hold a time, for the check of the model, which
//! counts nothing. The times themselves are printed by measures that are
//! not run with the tests.
//!
//! And what the check knows of each composite before it looks at the uses:
//! which of its type parameters it reads as the tree of a syntax.

use std::sync::mpsc::{self, RecvTimeoutError};
use std::thread;
use std::time::{Duration, Instant};

use trame_core::expr::Expr;
use trame_core::hash::Hash;
use trame_core::lower::lower;
use trame_core::model::check::{Fault, Step, Wrong, faults};
use trame_core::model::deps::{Deps, Place};
use trame_core::model::hash::Hashes;
use trame_core::model::tree::{MAX_LOOKED_FROM, Tree};
use trame_core::model::{
    Attr, Codec, Extent, Layer, Level, Library, Number, Size, Text, Type, What,
};
use trame_core::prim::Prim;

// Structures.

fn named(id: &str, types: Vec<Type>) -> Type {
    Type {
        id: id.into(),
        types,
        ..Type::default()
    }
}

/// A type with a mark that tells it from the others of its name: the
/// encoding it says, which is no part of a name.
fn ty(id: &str, mark: &str, types: Vec<Type>) -> Type {
    Type {
        encoding: Some(mark.into()),
        ..named(id, types)
    }
}

fn path(written: &str) -> Vec<String> {
    written.split("::").map(str::to_string).collect()
}

/// A field that reads the type of a name.
fn user(name: &str) -> Attr {
    Attr::new(What::User {
        path: path(name),
        args: Vec::new(),
    })
}

fn name(at: usize) -> String {
    format!("t{at}")
}

/// A first type over `count` types beside each other, of which the one at
/// each index reads the type that `read` names for it.
fn beside(count: usize, read: impl Fn(usize) -> String) -> Library {
    let one = |at: usize| Type {
        seq: vec![user(&read(at))],
        ..named(&name(at), Vec::new())
    };
    Library::alone(named("r", (0..count).map(one).collect()))
}

// The lookup, written as its rule is said.

/// The type a path names, every name compared one by one in the order the
/// types are written, with nothing kept of what was looked at. After an
/// empty name they are looked up from the first type of the description.
/// The library comes with what [`Library::loaded`] says of it.
fn one_by_one(library: Loaded, tree: &Tree, from: usize, path: &[String]) -> Option<usize> {
    let nodes = tree.nodes();
    match path {
        [top, names @ ..] if top.is_empty() && !names.is_empty() => {
            outwards(library, tree, tree.roots()[nodes[from].file], names)
        }
        names => outwards(library, tree, from, names),
    }
}

type Loaded<'a> = (&'a Library, &'a [usize]);

fn outwards(library: Loaded, tree: &Tree, from: usize, path: &[String]) -> Option<usize> {
    let nodes = tree.nodes();
    let (first, rest) = path.split_first()?;
    let named = |among: &[usize]| {
        let is = |&&node: &&usize| nodes[node].ty.id == *first;
        among.iter().find(is).copied()
    };
    // The other names, from what the first one is.
    let through = |found: usize| match rest {
        [] => Some(found),
        rest => outwards(library, tree, found, rest),
    };
    let node = &nodes[from];
    if let Some(found) = named(&node.children).and_then(through) {
        return Some(found);
    }
    if let Some(parent) = node.parent {
        return outwards(library, tree, parent, path);
    }
    if node.ty.id == *first {
        return through(from);
    }
    let files = library.0.imports.get(node.file).into_iter().flatten();
    let roots = files.filter_map(|&file| tree.roots().get(file));
    let imported = named(&roots.copied().collect::<Vec<_>>());
    // Then those that are read with it, whichever imports them.
    let loaded = || {
        let roots = library.1.iter().map(|&file| tree.roots()[file]);
        let with_it = library.1.contains(&node.file);
        with_it.then(|| named(&roots.collect::<Vec<_>>()))?
    };
    imported.or_else(loaded).and_then(through)
}

// The rules.

/// The type of a mark.
fn marked(tree: &Tree, mark: &str) -> usize {
    let nodes = tree.nodes().iter().enumerate();
    let mut found = nodes.filter(|(_, node)| node.ty.encoding.as_deref() == Some(mark));
    let (ty, _) = found.next().unwrap_or_else(|| panic!("no type {mark}"));
    assert!(found.next().is_none(), "two types {mark}");
    ty
}

/// Holds the tree to what each name means from each type: the type a name
/// is looked up from, the name, and the type found, each type by its mark.
/// The lookup one by one is held to the same.
fn means(library: &Library, table: &[(&str, &str, Option<&str>)]) {
    let tree = Tree::new(library);
    let mark = |found: Option<usize>| found.and_then(|ty| tree.nodes()[ty].ty.encoding.as_deref());
    for &(from, written, expected) in table {
        let (from_ty, path) = (marked(&tree, from), path(written));
        let found = tree.find_type(from_ty, &path);
        assert_eq!(mark(found), expected, "{written} from {from}");
        let before = one_by_one((library, &library.loaded()), &tree, from_ty, &path);
        assert_eq!(mark(before), expected, "one by one, {written} from {from}");
    }
}

#[test]
fn a_name_is_looked_up_from_a_type_outwards() {
    let a = ty(
        "a",
        "A",
        vec![
            ty("x", "AX", vec![ty("deep", "AXD", vec![])]),
            ty("y", "AY", vec![]),
        ],
    );
    let b = ty("b", "B", vec![ty("x", "BX", vec![])]);
    let library = Library::alone(ty("r", "R", vec![a, b, ty("x", "X", vec![])]));
    means(
        &library,
        &[
            // A type nested in the type itself.
            ("AX", "deep", Some("AXD")),
            ("B", "x", Some("BX")),
            ("R", "x", Some("X")),
            ("R", "a", Some("A")),
            // A type beside it: one nested in the type around.
            ("AY", "x", Some("AX")),
            ("A", "b", Some("B")),
            ("B", "a", Some("A")),
            // Its own name is that of the type beside it that it is.
            ("AY", "y", Some("AY")),
            ("BX", "x", Some("BX")),
            // Further out, one type around after the other.
            ("AXD", "y", Some("AY")),
            ("AXD", "b", Some("B")),
            ("AXD", "a", Some("A")),
            ("AXD", "r", Some("R")),
            // The nearest of a name, not the first written.
            ("AXD", "x", Some("AX")),
            ("A", "x", Some("AX")),
            // What is nested in a type beside is not seen, nor what is
            // nested deeper in the type itself.
            ("B", "y", None),
            ("X", "y", None),
            ("A", "deep", None),
            ("R", "deep", None),
            ("R", "y", None),
            ("AXD", "nowhere", None),
        ],
    );
}

#[test]
fn a_first_type_is_known_inside_itself_by_its_own_name() {
    let r = ty("r", "R", vec![ty("a", "A", vec![ty("b", "AB", vec![])])]);
    // A type nested in the first type has the name of the first type.
    let inner = ty("s", "SS", vec![ty("k", "SSK", vec![])]);
    let s = ty("s", "S", vec![inner, ty("t", "ST", vec![])]);
    // Two types of one name, neither the first type.
    let twins = vec![ty("u", "U1", vec![]), ty("u", "U2", vec![])];
    let library = Library {
        roots: vec![r, s, ty("v", "V", twins)],
        imports: vec![vec![], vec![], vec![]],
    };
    means(
        &library,
        &[
            ("R", "r", Some("R")),
            ("A", "r", Some("R")),
            ("AB", "r", Some("R")),
            ("AB", "r::a::b", Some("AB")),
            ("V", "v", Some("V")),
            ("U2", "v", Some("V")),
            // Inside itself only: another description does not know it.
            ("S", "r", None),
            ("R", "s", None),
            ("U1", "r", None),
            // A type nested in it that has its name comes before it, from
            // the first type itself too.
            ("S", "s", Some("SS")),
            ("ST", "s", Some("SS")),
            ("SS", "s", Some("SS")),
            ("SSK", "s", Some("SS")),
            ("ST", "s::k", Some("SSK")),
            // It has no `t`, and what is around it has one.
            ("ST", "s::t", Some("ST")),
            ("S", "s::s", Some("SS")),
            // Only a first type is known by its own name: a type nested is
            // found as one of those beside it, and is the first of them.
            ("U2", "u", Some("U1")),
            ("U1", "u", Some("U1")),
        ],
    );
}

#[test]
fn a_name_nothing_around_has_is_looked_up_among_the_imports() {
    let main = ty(
        "main",
        "M",
        vec![ty("in", "MI", vec![]), ty("lone", "ML", vec![])],
    );
    let two = ty("two", "T", vec![ty("part", "TP", vec![])]);
    let roots = vec![
        main,
        ty("one", "O1", vec![]),
        two,
        ty("one", "O2", vec![]),
        ty("lone", "L", vec![]),
    ];
    // `main` imports the second `one` before the first, a description that
    // is not there, then `two`, `lone` and itself. The last description has
    // no list of imports at all.
    let imports = vec![vec![3, 1, 9, 2, 4, 0], vec![2], vec![], vec![4]];
    let library = Library { roots, imports };
    means(
        &library,
        &[
            // From any type of the description.
            ("M", "two", Some("T")),
            ("MI", "two", Some("T")),
            // Of two descriptions of one name, the first imported, which
            // is not the first of the library here.
            ("M", "one", Some("O2")),
            ("MI", "one", Some("O2")),
            // What is around comes before what is imported.
            ("M", "lone", Some("ML")),
            ("MI", "lone", Some("ML")),
            ("M", "main", Some("M")),
            // An import that is no description of the library is passed
            // over, and those after it are looked at.
            ("M", "two::part", Some("TP")),
            // A description is imported by the name of its first type: the
            // types nested in it are named through it.
            ("M", "part", None),
            // What a description does not import is any that is read with
            // it, the first of the library of that name.
            ("O1", "two", Some("T")),
            ("O1", "one", Some("O1")),
            ("O1", "main", Some("M")),
            ("O1", "lone", Some("L")),
            ("O2", "lone", Some("L")),
            ("O2", "two", Some("T")),
            ("O2", "one", Some("O2")),
            ("T", "one", Some("O1")),
            ("TP", "main", Some("M")),
            // So for one with no list of imports.
            ("L", "one", Some("O1")),
            ("L", "lone", Some("L")),
        ],
    );
}

#[test]
fn each_name_of_a_path_is_looked_up_outwards_from_the_one_before() {
    let a = ty("a", "A", vec![ty("b", "AB", vec![ty("c", "ABC", vec![])])]);
    let n = ty(
        "n",
        "N",
        vec![
            ty("a", "NA", vec![ty("z", "NAZ", vec![])]),
            ty("m", "NM", vec![]),
        ],
    );
    let library = Library::alone(ty("r", "R", vec![a, n]));
    means(
        &library,
        &[
            ("R", "a::b", Some("AB")),
            ("R", "a::b::c", Some("ABC")),
            ("ABC", "a::b::c", Some("ABC")),
            ("R", "n::a::z", Some("NAZ")),
            // The first name is looked up as a name alone is: outwards.
            ("NM", "a::z", Some("NAZ")),
            ("NM", "n::m", Some("NM")),
            ("ABC", "r::n::a::z", Some("NAZ")),
            ("ABC", "n::a", Some("NA")),
            // Each further name is nested in the type found so far, or
            // around it, and not deeper.
            ("R", "a::c", None),
            ("R", "a::b::a", Some("A")),
            ("R", "a::a", Some("A")),
            ("R", "a::n", Some("N")),
            ("R", "a::n::a", Some("NA")),
            ("R", "n::r", Some("R")),
            ("R", "a::b::nowhere", None),
            // The first name is looked up again when the others lead
            // nowhere: the nearer `a` has no `b`, and nothing around it
            // has, so it is the one further out.
            ("NM", "a::b", Some("AB")),
            ("NA", "a::b", Some("AB")),
            ("N", "a::b::c", Some("ABC")),
        ],
    );
    // No name at all names nothing.
    let tree = Tree::new(&library);
    for from in 0..tree.nodes().len() {
        assert_eq!(tree.find_type(from, &[]), None, "{from}");
        assert_eq!(one_by_one((&library, &[0]), &tree, from, &[]), None);
    }
}

#[test]
fn of_two_types_of_one_name_beside_each_other_it_is_the_first_written() {
    let first = ty("twin", "T1", vec![ty("in", "T1I", vec![])]);
    let second = ty(
        "twin",
        "T2",
        vec![ty("in", "T2I", vec![]), ty("only", "T2O", vec![])],
    );
    let third = ty("twin", "T3", vec![]);
    // Types written before, between and after them, whose names sort on
    // both sides of theirs.
    let mid = ty(
        "mid",
        "M",
        vec![ty("x", "MX1", vec![]), ty("x", "MX2", vec![])],
    );
    let types = vec![
        ty("zed", "Z", vec![]),
        first,
        mid,
        second,
        ty("alpha", "A", vec![]),
        third,
    ];
    let library = Library {
        roots: vec![
            ty("r", "R", types),
            ty("dup", "D1", vec![]),
            ty("dup", "D2", vec![]),
        ],
        imports: vec![vec![2, 1, 2], vec![2], vec![1]],
    };
    means(
        &library,
        &[
            ("R", "twin", Some("T1")),
            ("M", "twin", Some("T1")),
            ("Z", "twin", Some("T1")),
            ("A", "twin", Some("T1")),
            // From the others of the name too, and from inside them.
            ("T1", "twin", Some("T1")),
            ("T2", "twin", Some("T1")),
            ("T3", "twin", Some("T1")),
            ("T2I", "twin", Some("T1")),
            // A path goes through the first, and what only another of the
            // name holds is not found.
            ("R", "twin::in", Some("T1I")),
            ("T2", "twin::in", Some("T1I")),
            ("R", "twin::only", None),
            ("T2", "only", Some("T2O")),
            // Among the types a further name is looked up in, likewise.
            ("R", "mid::x", Some("MX1")),
            ("MX2", "x", Some("MX1")),
            ("R", "r::twin::in", Some("T1I")),
            // Among the imports it is the first imported. A first type is
            // itself inside itself, whatever else has its name.
            ("R", "dup", Some("D2")),
            ("D1", "dup", Some("D1")),
            ("D2", "dup", Some("D2")),
            // The others stay where they are.
            ("R", "zed", Some("Z")),
            ("R", "alpha", Some("A")),
            ("R", "mid", Some("M")),
        ],
    );
}

#[test]
fn a_type_hides_those_of_its_name_further_out() {
    let hiding = ty(
        "in",
        "I",
        vec![
            ty("x", "IX", vec![ty("q", "IXQ", vec![])]),
            ty("main", "IM", vec![]),
            ty("other", "IO", vec![]),
            ty("leaf", "IL", vec![]),
        ],
    );
    let main = ty(
        "main",
        "M",
        vec![ty("x", "X", vec![ty("y", "XY", vec![])]), hiding],
    );
    let other = ty("other", "O", vec![ty("part", "OP", vec![])]);
    let library = Library {
        roots: vec![main, other],
        imports: vec![vec![1], vec![]],
    };
    means(
        &library,
        &[
            // Where nothing hides them.
            ("X", "x", Some("X")),
            ("XY", "x::y", Some("XY")),
            ("X", "main", Some("M")),
            ("X", "other", Some("O")),
            ("X", "other::part", Some("OP")),
            ("M", "main::x::y", Some("XY")),
            // A type beside the one that writes the name hides the type
            // around of that name,
            ("IL", "x", Some("IX")),
            ("IL", "x::q", Some("IXQ")),
            // and not what that one holds: a name it does not have is
            // looked up in the one around.
            ("IL", "x::y", Some("XY")),
            // A type nested in the one that writes the name does as much.
            ("I", "x", Some("IX")),
            ("I", "x::y", Some("XY")),
            // The first type of the description is hidden like any other,
            // and the next name is that of the type beside the one that
            // hides it.
            ("IL", "main", Some("IM")),
            ("IL", "main::x", Some("IX")),
            ("IXQ", "main::in", Some("I")),
            // So is a description that is imported.
            ("IL", "other", Some("IO")),
            ("IXQ", "other::part", Some("OP")),
        ],
    );
}

// Libraries drawn.

/// xorshift64*, from a seed: what is drawn is the same every time.
struct Drawn(u64);

impl Drawn {
    fn seeded(seed: u64) -> Drawn {
        // No seed gives the state of all zeros, which never moves.
        Drawn(seed.wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1)
    }

    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0.wrapping_mul(0x2545_f491_4f6c_dd1d) >> 16
    }

    fn below(&mut self, bound: usize) -> usize {
        self.next() as usize % bound
    }
}

/// What the names drawn start with: few, so that many types share a name,
/// and some that sort oddly. Nothing at all, a name that starts another, a
/// capital, a letter that is not ASCII, and one that is written as a path
/// is.
const NAMES: [&str; 8] = ["a", "b", "aa", "", "B", "ab", "é", "a::b"];

/// A name drawn: one of the first `names`, one time in three with a digit
/// after it.
fn drawn_name(rng: &mut Drawn, names: usize) -> String {
    let start = NAMES[rng.below(names)];
    match rng.below(9) {
        digit @ 0..3 => format!("{start}{digit}"),
        _ => start.to_string(),
    }
}

/// A description drawn: so many types, each nested in one drawn among those
/// before it. `wide` nests them in the first few, so that many stand beside
/// each other; otherwise in one of the last few, so that they nest deep.
fn drawn_root(rng: &mut Drawn, types: usize, names: usize, wide: bool) -> Type {
    let reach = 1 + rng.below(3);
    let around = |at: usize, rng: &mut Drawn| match wide {
        true => rng.below(at.min(reach)),
        false => at - 1 - rng.below(at.min(reach)),
    };
    let parents: Vec<usize> = (1..types).map(|at| around(at, rng)).collect();
    let ids: Vec<String> = (0..types).map(|_| drawn_name(rng, names)).collect();
    // Each type is made once all those written after it are, and so all
    // those nested in it: the last first.
    let mut nested: Vec<Vec<Type>> = vec![Vec::new(); types];
    for at in (1..types).rev() {
        let mut types = std::mem::take(&mut nested[at]);
        types.reverse();
        nested[parents[at - 1]].push(named(&ids[at], types));
    }
    let mut types = std::mem::take(&mut nested[0]);
    types.reverse();
    named(&ids[0], types)
}

/// A library drawn, and how many of the names its types are named from:
/// a few descriptions of many types, or many of a few types, which have
/// more to find in each other. Its lists of imports are not always as many
/// as its descriptions, and what they name is not always there.
fn drawn_library(rng: &mut Drawn) -> (Library, usize) {
    let names = 1 + rng.below(NAMES.len());
    let wide = rng.below(2) == 0;
    let (files, most) = match rng.below(2) {
        0 => (1 + rng.below(4), 1 + rng.below(120)),
        _ => (2 + rng.below(10), 1 + rng.below(4)),
    };
    let mut root = || {
        let types = 1 + rng.below(most);
        drawn_root(rng, types, names, wide)
    };
    let roots: Vec<Type> = (0..files).map(|_| root()).collect();
    let lists = (files + rng.below(3)).saturating_sub(1);
    let imports = (0..lists)
        .map(|_| {
            (0..rng.below(files + 4))
                .map(|_| rng.below(files + 2))
                .collect()
        })
        .collect();
    (Library { roots, imports }, names)
}

/// A path drawn: so many names, drawn as those of the types are and from
/// one more start, which no type of the library has.
fn drawn_path(rng: &mut Drawn, parts: usize, names: usize) -> Vec<String> {
    let among = (names + 1).min(NAMES.len());
    (0..parts).map(|_| drawn_name(rng, among)).collect()
}

/// A path that leads to a type drawn, from a type around it or from itself:
/// the names of some of the types around it, and its own.
fn path_to_one(rng: &mut Drawn, tree: &Tree) -> Vec<String> {
    let nodes = tree.nodes();
    let mut path = Vec::new();
    let mut at = Some(rng.below(nodes.len()));
    while let Some(ty) = at {
        path.push(nodes[ty].ty.id.clone());
        at = nodes[ty].parent.filter(|_| rng.below(3) > 0);
    }
    path.reverse();
    path
}

#[test]
fn the_tree_finds_what_the_lookup_one_by_one_finds() {
    // How many libraries: `TREE_INDEX_DRAWN` draws more of them, each from
    // its own seed, which is its number.
    let libraries = std::env::var("TREE_INDEX_DRAWN").map_or(1_000, |count| count.parse().unwrap());
    let (mut types, mut lookups) = (0, 0u64);
    // How many found a type, how many by a path of several names, and how
    // many in another description.
    let (mut found, mut several, mut abroad) = (0u64, 0u64, 0u64);
    for seed in 0..libraries {
        let mut rng = Drawn::seeded(seed);
        let (library, names) = drawn_library(&mut rng);
        let (tree, loaded) = (Tree::new(&library), library.loaded());
        types += tree.nodes().len();
        for from in 0..tree.nodes().len() {
            // Every start of a name alone, names and paths drawn, and paths
            // that lead to a type from somewhere.
            let mut paths: Vec<Vec<String>> = NAMES.iter().map(|name| path(name)).collect();
            paths.extend((0..8).map(|at| drawn_path(&mut rng, 1 + at % 4, names)));
            paths.extend((0..6).map(|_| path_to_one(&mut rng, &tree)));
            for path in paths {
                let (new, old) = (
                    tree.find_type(from, &path),
                    one_by_one((&library, &loaded), &tree, from, &path),
                );
                assert_eq!(new, old, "seed {seed}: {path:?} from {from} in {library:?}");
                lookups += 1;
                found += u64::from(new.is_some());
                several += u64::from(new.is_some() && path.len() > 1);
                let file = |ty: usize| tree.nodes()[ty].file;
                abroad += u64::from(new.is_some_and(|new| file(new) != file(from)));
            }
        }
    }
    // What is drawn finds a type often enough, and in each of the ways.
    println!(
        "{libraries} libraries, {types} types, {lookups} lookups: {found} found, \
         {several} by a path, {abroad} in another description"
    );
    assert!(
        5 * found > lookups && 4 * found < 3 * lookups,
        "{found} of {lookups}"
    );
    assert!(100 * several > lookups, "{several} of {lookups}");
    assert!(100 * abroad > lookups, "{abroad} of {lookups}");
}

// The work.

/// How many bits a number has: one more than its logarithm, rounded down.
fn bits(count: usize) -> usize {
    (usize::BITS - count.leading_zeros()) as usize
}

/// The most times a name is compared to find it among so many sorted: once
/// for each halving, once more where they end, and once to see that it is
/// the name.
fn at_most(count: usize) -> usize {
    match count {
        0 => 0,
        _ => bits(count) + 2,
    }
}

/// The fewest: no halving tells so many apart in fewer.
fn at_least(count: usize) -> usize {
    bits(count).saturating_sub(1)
}

#[test]
fn the_comparisons_of_a_lookup_are_counted_one_by_one() {
    let counted = |library: &Library, from: usize, written: &str| {
        Tree::new(library).find_type_counted(from, &path(written))
    };
    // A first type alone: its own name is compared once.
    let alone = Library::alone(named("r", vec![]));
    assert_eq!(counted(&alone, 0, "r"), (Some(0), 1));
    assert_eq!(counted(&alone, 0, "x"), (None, 1));
    assert_eq!(Tree::new(&alone).find_type_counted(0, &[]), (None, 0));
    // One type nested: the name is compared with it, and compared again to
    // see that it is the one, unless it sorts after it. What is not found
    // is then compared with the name of the first type.
    let one = Library::alone(named("r", vec![named("m", vec![])]));
    assert_eq!(counted(&one, 0, "m"), (Some(1), 2));
    assert_eq!(counted(&one, 0, "z"), (None, 2));
    assert_eq!(counted(&one, 0, "a"), (None, 3));
    assert_eq!(counted(&one, 0, "r"), (Some(0), 2));
    // From the type nested, which holds nothing: the same comparisons.
    assert_eq!(counted(&one, 1, "m"), (Some(1), 2));
    assert_eq!(counted(&one, 1, "a"), (None, 3));
    assert_eq!(counted(&one, 1, "r"), (Some(0), 2));
    // Each further name is compared with what the type found so far holds,
    // then with what is around it.
    assert_eq!(counted(&one, 0, "r::m"), (Some(1), 4));
    assert_eq!(counted(&one, 0, "m::m"), (Some(1), 4));
    assert_eq!(counted(&one, 0, "m::r"), (Some(0), 4));
    assert_eq!(counted(&one, 0, "z::m"), (None, 2));
    // What nothing around has is compared with the imports.
    let two = Library {
        roots: vec![named("r", vec![]), named("s", vec![])],
        imports: vec![vec![1], vec![]],
    };
    assert_eq!(counted(&two, 0, "s"), (Some(1), 3));
    // Then with all that is read together: `r` and `s`, in two halvings.
    assert_eq!(counted(&two, 0, "t"), (None, 4));
    assert_eq!(counted(&two, 1, "r"), (Some(0), 4));
}

#[test]
fn a_name_is_found_among_many_by_halving() {
    for count in [1, 2, 3, 4, 5, 7, 8, 9, 1_000, 100_000] {
        let library = beside(count, |_| name(0));
        let tree = Tree::new(&library);
        let (most, least) = (at_most(count), at_least(count));
        let mut all = 0;
        for at in 0..count {
            // From the first type, which holds them, and from one of them,
            // which holds nothing.
            for from in [0, 1 + (at + 1) % count] {
                let (found, steps) = tree.find_type_counted(from, &[name(at)]);
                assert_eq!(found, Some(at + 1), "{count} {at} {from}");
                assert!((least..=most).contains(&steps), "{count} {at}: {steps}");
                all += steps;
            }
        }
        // All of them together: nowhere near one comparison for each pair
        // of types.
        assert!(all <= 2 * count * most, "{count}: {all}");
        assert!(count < 1_000 || 10 * all < count * count, "{count}: {all}");
        // A name that none has is compared no more, but once with the name
        // of the first type; and one that sorts before them all, or after.
        for missing in ["t", "t5x", "u", "", "r"] {
            let (found, steps) = tree.find_type_counted(1, &[missing.to_string()]);
            assert_eq!(found, (missing == "r").then_some(0), "{count} {missing}");
            assert!(
                (least..=most + 1).contains(&steps),
                "{count} {missing}: {steps}"
            );
        }
    }
}

#[test]
fn a_name_is_found_among_many_imports_by_halving() {
    for count in [1, 2, 3, 1_000, 20_000] {
        // The first description imports all the others, the last first.
        let others = (0..count).map(|at| named(&name(at), vec![]));
        let roots: Vec<Type> = std::iter::once(named("r", vec![])).chain(others).collect();
        let mut imports = vec![Vec::new(); count + 1];
        imports[0] = (1..=count).rev().collect();
        let library = Library { roots, imports };
        let tree = Tree::new(&library);
        // Nothing is nested, so the name of the first type is compared
        // once, and then the imports.
        let (most, least) = (at_most(count) + 1, at_least(count) + 1);
        for at in 0..count {
            let (found, steps) = tree.find_type_counted(0, &[name(at)]);
            assert_eq!(found, Some(at + 1), "{count} {at}");
            assert!((least..=most).contains(&steps), "{count} {at}: {steps}");
        }
        // What is not there is looked for among all that are read, too.
        let (found, steps) = tree.find_type_counted(0, &["nowhere".to_string()]);
        assert_eq!(found, None, "{count}");
        let all = at_most(count + 1);
        assert!(
            (2 * least - 1..=most + all).contains(&steps),
            "{count}: {steps}"
        );
        // The others import nothing, and find each other there.
        let (found, steps) = tree.find_type_counted(1, &[name(1)]);
        assert_eq!(found, (count > 1).then_some(2), "{count}");
        assert!((least..=all + 1).contains(&steps), "{count}: {steps}");
    }
}

/// A name that sorts as its number does.
fn padded(at: usize) -> String {
    format!("t{at:06}")
}

/// Types beside each other, written in an order of their names: the one at
/// each index is `(index * step) % count`, with a step that shares no
/// factor with the count.
fn written(count: usize, step: usize) -> Vec<Type> {
    let one = |at: usize| named(&padded((at * step) % count), vec![]);
    (0..count).map(one).collect()
}

#[test]
fn sorting_the_types_beside_each_other_compares_few_of_the_pairs() {
    for count in [2, 3, 10, 1_000, 100_000] {
        // Sorted already, backwards, and in strides that leave no run.
        for step in [1, count - 1, 7, 9_973, 49_999] {
            let library = Library::alone(named("r", written(count, step)));
            let (tree, steps) = Tree::new_counted(&library);
            assert_eq!(tree.nodes().len(), count + 1);
            // Each type is compared with another once at least, and all of
            // them in proportion to their number and its bits.
            let most = 2 * count * bits(count);
            assert!(
                (count - 1..=most).contains(&steps),
                "{count} {step}: {steps}"
            );
            // The lookup counts on the sorting: each is found where it is
            // written.
            for at in 0..count {
                let found = tree.find_type(0, &[padded((at * step) % count)]);
                assert_eq!(found, Some(at + 1), "{count} {step} {at}");
            }
        }
        // Types of one name are compared, each with the next.
        let same = (0..count).map(|_| named("same", vec![])).collect();
        let library = Library::alone(named("r", same));
        let (tree, steps) = Tree::new_counted(&library);
        assert!((count - 1..=2 * count).contains(&steps), "{count}: {steps}");
        assert_eq!(tree.find_type(0, &path("same")), Some(1), "{count}");
    }
    // Nothing is compared where nothing stands beside anything: one type
    // nested in each. Two descriptions that are read together are compared
    // once, however they import each other.
    let chain = named("a", vec![named("b", vec![named("c", vec![])])]);
    let alone = Library::alone(chain.clone());
    assert_eq!(Tree::new_counted(&alone).1, 0);
    let library = Library {
        roots: vec![chain, named("d", vec![])],
        imports: vec![vec![1], vec![0]],
    };
    assert_eq!(Tree::new_counted(&library).1, 1);
    // Two types beside each other, two descriptions imported, and three
    // read together.
    let pair = named("r", vec![named("b", vec![]), named("a", vec![])]);
    let library = Library {
        roots: vec![pair, named("d", vec![]), named("c", vec![])],
        imports: vec![vec![1, 2], vec![], vec![]],
    };
    assert_eq!(Tree::new_counted(&library).1, 5);
}

#[test]
fn a_lookup_compares_a_few_names_for_each_type_around() {
    // Types nested one in the other, each beside one more: the name is
    // looked up from the innermost, and found in the first type, or
    // nowhere. It is compared once at least in each type around, and no
    // more than with two types that are sorted.
    let depth = 2_000;
    let most = (depth + 1) * at_most(2) + 1;
    let mut inner = named("in", vec![]);
    for _ in 0..depth {
        inner = named("in", vec![inner, named("leaf", vec![])]);
    }
    let library = Library::alone(named("r", vec![inner, named("far", vec![])]));
    let tree = Tree::new(&library);
    let innermost = (0..tree.nodes().len())
        .rfind(|&ty| tree.nodes()[ty].ty.id == "in")
        .unwrap();
    let (found, steps) = tree.find_type_counted(innermost, &path("far"));
    assert_eq!(found.map(|ty| tree.path(ty)).as_deref(), Some("r::far"));
    assert!((depth..=most).contains(&steps), "{steps}");
    let (found, steps) = tree.find_type_counted(innermost, &path("nowhere"));
    assert_eq!(found, None);
    assert!((depth..=most).contains(&steps), "{steps}");
    // A path as long as they nest deep, from the first type inwards.
    let inwards: Vec<String> = (0..=depth).map(|_| "in".to_string()).collect();
    let (found, steps) = tree.find_type_counted(0, &inwards);
    assert_eq!(found, Some(innermost));
    assert!((depth..=most).contains(&steps), "{steps}");
}

#[test]
fn a_path_is_looked_up_from_so_many_types_and_no_more() {
    // Types `a` and `b` in one another on every side, so deep: a path of
    // the two names in turn may go through all of them.
    fn both(depth: usize) -> Vec<Type> {
        match depth {
            0 => Vec::new(),
            _ => vec![named("a", both(depth - 1)), named("b", both(depth - 1))],
        }
    }
    let library = Library::alone(named("r", both(13)));
    let tree = Tree::new(&library);
    let turns = |count: usize| (0..count).map(|at| ["a", "b"][at % 2].to_string());
    let nowhere = |count: usize| {
        let names: Vec<String> = turns(count).chain(["nowhere".into()]).collect();
        tree.find_type_counted(0, &names)
    };
    // Each type takes the names of the two nested in it, and that of the
    // first type at most.
    let from = |steps: usize| steps / 4;
    let (found, few) = nowhere(6);
    assert_eq!(found, None);
    assert!((20..200).contains(&from(few)), "{few}");
    for count in [40, 400, 4_000] {
        let (found, steps) = nowhere(count);
        assert_eq!(found, None);
        assert!(
            from(steps) <= count + 2 * MAX_LOOKED_FROM,
            "{count}: {steps}"
        );
    }
    // One that is there is found however long its path is: the way in is
    // looked at first.
    let inwards: Vec<String> = turns(13).collect();
    let (found, steps) = tree.find_type_counted(0, &inwards);
    assert_eq!(
        found.map(|ty| tree.path(ty)),
        Some(format!("r::{}", inwards.join("::")))
    );
    assert!(steps <= 4 * 13, "{steps}");
}

// What a composite reads as a tree.

/// A byte.
fn byte() -> What {
    What::Number(Number::Exact(Prim::from_name("u1").unwrap()))
}

/// A field that holds what a use gives for a type parameter.
fn held(name: &str) -> Attr {
    Attr::new(What::TypeParam(name.into()))
}

/// The same, read in what a codec gives of four bytes.
fn under(codec: Codec, level: Level, name: &str) -> Attr {
    let extent = Extent::Sized {
        size: Size::Bytes(Expr::Int(4)),
        terminator: None,
        pad_right: None,
    };
    Attr {
        extent: Some(extent),
        layers: vec![Layer::new(codec, level)],
        ..held(name)
    }
}

/// A use of a composite that is given these.
fn given(hash: Hash, types: Vec<What>) -> Attr {
    let args = Vec::new();
    Attr::new(What::Composite { hash, args, types })
}

#[test]
fn what_is_given_is_held_to_what_its_own_composite_reads_as_a_tree() {
    let generic = |id: &str, seq: Vec<Attr>, types: Vec<Type>| Type {
        type_params: vec!["a".into(), "b".into()],
        seq,
        ..named(id, types)
    };
    let inner = Type {
        seq: vec![under(Codec::Yaml, Level::Tree, "b")],
        ..named("inner", vec![])
    };
    let composites = vec![
        // The first parameter under a syntax, in the composite itself.
        generic(
            "first",
            vec![under(Codec::Json, Level::Tree, "a"), held("b")],
            vec![],
        ),
        // The second, in a type nested in the composite.
        generic("second", vec![held("a"), user("inner")], vec![inner]),
        // Both in what a codec gives as bytes.
        generic(
            "bytes",
            vec![
                under(Codec::Hex, Level::Frozen, "a"),
                under(Codec::Hex, Level::Frozen, "b"),
            ],
            vec![],
        ),
        // Both as they stand.
        generic("plain", vec![held("a"), held("b")], vec![]),
    ];
    let as_a_tree = [(0, 0), (1, 1)];
    let mut library = Library::alone(Type::default());
    let hashes: Vec<Hash> = composites
        .into_iter()
        .map(|one| library.define(one))
        .collect();
    // Each composite is given, for each of its parameters in turn, a
    // number, a type that reads a byte and a type that reads nothing; and
    // for the other, a type that reads nothing.
    let nothing = || user("empty").what;
    let (mut seq, mut expected) = (Vec::new(), Vec::new());
    for (composite, &hash) in hashes.iter().enumerate() {
        for index in 0..2 {
            for (what, reads) in [
                (byte(), true),
                (user("full").what, true),
                (nothing(), false),
            ] {
                if reads && as_a_tree.contains(&(composite, index)) {
                    expected.push(Fault {
                        ty: 0,
                        place: Some(Place::Seq(seq.len())),
                        inside: vec![Step::Given(index)],
                        wrong: Wrong::BytesOfTree,
                    });
                }
                let mut types = vec![nothing(), nothing()];
                types[index] = what;
                seq.push(given(hash, types));
            }
        }
    }
    let full = Type {
        seq: vec![Attr::new(byte())],
        ..named("full", vec![])
    };
    library.roots[0] = Type {
        seq,
        ..named("t", vec![named("empty", vec![]), full])
    };
    assert_eq!(expected.len(), 4);
    assert_eq!(faults(&Tree::new(&library)), expected);
}

/// So many types beside each other, each of which gives a byte to a
/// composite that reads it.
fn giving(count: usize) -> Library {
    let composite = Type {
        type_params: vec!["item".into()],
        seq: vec![held("item")],
        ..named("one", vec![])
    };
    let mut library = Library::alone(Type::default());
    let hash = library.define(composite);
    let one = |at: usize| Type {
        seq: vec![given(hash, vec![byte()])],
        ..named(&name(at), vec![])
    };
    library.roots[0] = named("r", (0..count).map(one).collect());
    library
}

// In time.

/// How long the check of many types beside each other may take before it is
/// said not to end. It takes a few seconds at most; when each name was
/// compared with every type beside it, it took minutes.
const LIMIT: Duration = Duration::from_secs(300);

/// How many types beside each other are checked in time.
const MANY: usize = 60_000;

/// What the check finds. It runs apart, and is left behind if it has not
/// ended in time: the test ends whatever the check does.
fn in_time(library: Library) -> Vec<Fault> {
    let (done, found) = mpsc::channel();
    thread::spawn(move || done.send(faults(&Tree::new(&library))));
    match found.recv_timeout(LIMIT) {
        Ok(faults) => faults,
        Err(RecvTimeoutError::Timeout) => panic!("the check has not ended after {LIMIT:?}"),
        Err(RecvTimeoutError::Disconnected) => panic!("the check failed"),
    }
}

#[test]
fn types_beside_each_other_are_checked_in_time() {
    // Each reads the last, which is the furthest to find one by one, and
    // then each reads a type that is not there.
    assert_eq!(in_time(beside(MANY, |_| name(MANY - 1))), []);
    assert_eq!(in_time(beside(MANY, |_| "nowhere".into())), []);
}

/// How many uses of a composite that is given a type are checked in time.
/// When the types of the library were gone over for each use, so many took
/// minutes.
const GIVEN: usize = 120_000;

#[test]
fn types_given_to_a_composite_are_checked_in_time() {
    assert_eq!(in_time(giving(GIVEN)), []);
}

// Measures.

/// What something gives, and how long it took to give it.
fn timed<T>(run: impl FnOnce() -> T) -> (T, String) {
    let start = Instant::now();
    let given = std::hint::black_box(run());
    let ms = start.elapsed().as_secs_f64() * 1e3;
    (given, format!("{ms:.1} ms"))
}

/// The numbers of types that are measured: those `TREE_INDEX_SIZES` gives,
/// with commas between them, or five that double.
fn sizes() -> Vec<usize> {
    let sizes = std::env::var("TREE_INDEX_SIZES").unwrap_or("1600,3200,6400,12800,25600".into());
    sizes.split(',').map(|size| size.parse().unwrap()).collect()
}

/// Prints how long each thing that looks names up takes on types beside
/// each other. It checks nothing: `cargo test --release -p trame-core
/// --test tree_index -- --ignored --nocapture times_on_types`.
#[test]
#[ignore = "a measure: it prints times and checks nothing"]
fn times_on_types_beside_each_other() {
    type Read = fn(usize, usize) -> String;
    let shapes: [(&str, Read); 3] = [
        ("each reads the next", |at, count| name((at + 1) % count)),
        ("each reads the last", |_, count| name(count - 1)),
        ("each reads a name that is not there", |_, _| {
            "nowhere".into()
        }),
    ];
    println!("| Types | What each reads | Tree | Deps | Hashes | Check | Lowering |");
    println!("|---:|---|---:|---:|---:|---:|---:|");
    for count in sizes() {
        for (shape, read) in shapes {
            let library = beside(count, |at| read(at, count));
            let (tree, built) = timed(|| Tree::new(&library));
            let (_, deps) = timed(|| Deps::of(&tree));
            let (_, hashes) = timed(|| Hashes::of(&tree));
            let (_, check) = timed(|| faults(&tree));
            let (_, lowering) = timed(|| lower(&library).is_ok());
            println!("| {count} | {shape} | {built} | {deps} | {hashes} | {check} | {lowering} |");
        }
    }
}

/// Prints how long the check takes on one choice of many alternatives,
/// where no name is looked up among many. It checks nothing: `cargo test
/// --release -p trame-core --test tree_index -- --ignored --nocapture
/// times_of_the_check_on_a_choice`.
#[test]
#[ignore = "a measure: it prints times and checks nothing"]
fn times_of_the_check_on_a_choice() {
    let literal = |at: usize| Attr::new(What::Magic(format!("{at:06}").into_bytes()));
    let choice = |alternatives: Vec<Attr>| Attr::new(What::Text(Text::Choice(alternatives)));
    // One choice of so many fixed bytes, none of which starts another.
    let literals = |count: usize| {
        let root = Type {
            seq: vec![choice((0..count).map(literal).collect())],
            ..named("r", vec![])
        };
        Library::alone(root)
    };
    // One choice of so many types, each of which reads its own bytes.
    let types = |count: usize| {
        let one = |at: usize| Type {
            seq: vec![literal(at)],
            ..named(&name(at), vec![])
        };
        let root = Type {
            seq: vec![choice((0..count).map(|at| user(&name(at))).collect())],
            ..named("r", (0..count).map(one).collect())
        };
        Library::alone(root)
    };
    let shapes: [(&str, &dyn Fn(usize) -> Library); 2] =
        [("fixed bytes", &literals), ("types", &types)];
    println!("| Alternatives | Each is | Check |");
    println!("|---:|---|---:|");
    for count in sizes() {
        for (shape, library) in shapes {
            let library = library(count);
            let tree = Tree::new(&library);
            let (_, check) = timed(|| faults(&tree));
            println!("| {count} | {shape} | {check} |");
        }
    }
}

/// Prints how long the check takes on many uses of a composite that is
/// given a type. It checks nothing: `cargo test --release -p trame-core
/// --test tree_index -- --ignored --nocapture times_of_the_check_on_types`.
#[test]
#[ignore = "a measure: it prints times and checks nothing"]
fn times_of_the_check_on_types_given() {
    println!("| Types that each give a byte to a composite | Check |");
    println!("|---:|---:|");
    for count in sizes() {
        let library = giving(count);
        let tree = Tree::new(&library);
        let (_, check) = timed(|| faults(&tree));
        println!("| {count} | {check} |");
    }
}
