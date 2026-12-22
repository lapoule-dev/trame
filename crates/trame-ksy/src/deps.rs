//! What the types of descriptions depend on, counted and listed (brief,
//! section 11.1, the first step of phase 1).

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write;

use trame_core::model::Library;
use trame_core::model::deps::{Deps, Target, Via};
use trame_core::model::tree::Tree;

use crate::load::LoadError;

/// Types that refer to each other.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Cycle {
    /// Their names, in the order of the alphabet.
    pub types: Vec<String>,
    /// Whether they are of several descriptions, which then import each
    /// other: each of them finds the same cycle.
    pub across: bool,
}

/// What the types of one description depend on. The types counted and
/// listed are its own: those of the descriptions it imports are counted
/// with theirs.
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct Found {
    pub types: usize,
    /// Those and the types of every description it brings in.
    pub with_imports: usize,
    /// How many references each thing makes.
    pub refs: BTreeMap<Via, usize>,
    /// The type that writes a name of nothing, what writes it, and the name.
    pub missing: Vec<(String, Via, String)>,
    /// Types that take nothing from outside themselves.
    pub alone: usize,
    /// Of those, the ones whose dependencies take nothing either.
    pub alone_throughout: usize,
    /// The components of more than one type.
    pub cycles: Vec<Cycle>,
    /// How many components the longest chain of them goes through.
    pub depth: usize,
}

pub fn measure(library: &Library) -> Found {
    let tree = Tree::new(library);
    let deps = Deps::of(&tree);
    let own = |ty: usize| tree.nodes()[ty].file == 0;
    let mut found = Found {
        with_imports: tree.nodes().len(),
        ..Found::default()
    };
    for ty in (0..tree.nodes().len()).filter(|&ty| own(ty)) {
        found.types += 1;
        found.alone += usize::from(deps.outside(ty).nothing());
        for reference in deps.refs(ty) {
            *found.refs.entry(reference.via).or_default() += 1;
        }
    }
    let missing = deps.missing().iter().filter(|one| own(one.ty));
    found.missing = missing
        .map(|one| (tree.path(one.ty), one.via, one.name.join("::")))
        .collect();
    // Components come callees first: what a component refers to is done
    // when it is reached.
    let (mut depth, mut closed) = (Vec::new(), Vec::new());
    for (id, members) in deps.components().iter().enumerate() {
        let (mut longest, mut nothing) = (0, true);
        for &member in members {
            nothing &= deps.outside(member).nothing();
            for reference in deps.refs(member) {
                let Target::Type(target) = reference.target else {
                    continue;
                };
                let other = deps.component(target);
                if other != id {
                    longest = longest.max(depth[other]);
                    nothing &= closed[other];
                }
            }
        }
        depth.push(longest + 1);
        closed.push(nothing);
        let mine = members.iter().filter(|&&ty| own(ty)).count();
        if mine > 0 {
            found.depth = found.depth.max(longest + 1);
            found.alone_throughout += if nothing { mine } else { 0 };
            if members.len() > 1 {
                let mut types: Vec<String> = members.iter().map(|&ty| tree.path(ty)).collect();
                types.sort_unstable();
                let across = mine < members.len();
                found.cycles.push(Cycle { types, across });
            }
        }
    }
    found
}

const MADE_BY: [(Via, &str); 8] = [
    (Via::Field, "Type of a field of the sequence"),
    (Via::Instance, "Type of an instance"),
    (Via::Case, "Case of a switch"),
    (Via::Param, "Type of a parameter"),
    (Via::Cast, "`.as<...>`"),
    (Via::SizeOf, "`sizeof<...>` or `bitsizeof<...>`"),
    (Via::EnumOf, "Enum of a field, instance or parameter"),
    (Via::Label, "`enum::label`"),
];

fn made_by(via: Via) -> &'static str {
    let found = MADE_BY.iter().find(|(one, _)| *one == via);
    found.map_or("", |(_, words)| words)
}

fn cell(text: &str) -> String {
    text.replace('|', "\\|").replace(['\n', '\r'], " ")
}

/// The report, in Markdown, and whether every description was read and
/// every name in them names something.
pub fn render(
    outcomes: &[(String, Result<Found, LoadError>)],
    source: &[String],
) -> (String, bool) {
    let read: Vec<(&str, &Found)> = outcomes
        .iter()
        .filter_map(|(name, one)| Some((name.as_str(), one.as_ref().ok()?)))
        .collect();
    let sum = |of: fn(&Found) -> usize| read.iter().map(|(_, one)| of(one)).sum::<usize>();
    let refs = |via: Via| {
        let counted = read.iter().filter_map(|(_, one)| one.refs.get(&via));
        counted.sum::<usize>()
    };
    let all_refs = |enums: bool| {
        let vias = MADE_BY.iter().filter(|(via, _)| via.names_enum() == enums);
        vias.map(|&(via, _)| refs(via)).sum::<usize>()
    };
    let missing = sum(|one| one.missing.len());
    // A cycle across descriptions is listed for the first that finds it.
    let mut across = BTreeSet::new();
    let cycles: Vec<(&str, &[String])> = read
        .iter()
        .flat_map(|&(name, one)| one.cycles.iter().map(move |cycle| (name, cycle)))
        .filter(|(_, cycle)| !cycle.across || across.insert(&cycle.types))
        .map(|(name, cycle)| (name, &cycle.types[..]))
        .collect();
    let depth = read.iter().map(|(_, one)| one.depth).max().unwrap_or(0);
    let mut out = String::from("# What the types of descriptions depend on\n\n");
    for line in source {
        writeln!(out, "- {line}").unwrap();
    }
    writeln!(out, "- Descriptions: {}", outcomes.len()).unwrap();
    writeln!(out, "- Read: {}", read.len()).unwrap();
    writeln!(out, "- Types: {}", sum(|one| one.types)).unwrap();
    writeln!(out, "- References to types: {}", all_refs(false)).unwrap();
    writeln!(out, "- References to enums: {}", all_refs(true)).unwrap();
    writeln!(out, "- Names that name nothing: {missing}").unwrap();
    writeln!(
        out,
        "- Types that can be read alone: {}",
        sum(|one| one.alone)
    )
    .unwrap();
    writeln!(
        out,
        "- Of which all they depend on can be too: {}",
        sum(|one| one.alone_throughout)
    )
    .unwrap();
    writeln!(out, "- Components of more than one type: {}", cycles.len()).unwrap();
    writeln!(out, "- Longest chain of components: {depth}").unwrap();
    writeln!(
        out,
        "\nA type is counted with the description that declares it: with those each\n\
         description imports, {} types were looked at. A type can be read alone\n\
         when its own text uses neither `_parent` nor `_root` (a root is its own\n\
         `_root`), it has no parameter, and it inherits no byte order, bit order\n\
         or encoding that it uses. Descriptions that import each other find the\n\
         same component: it is listed once.",
        sum(|one| one.with_imports)
    )
    .unwrap();
    out.push_str("\n## References\n\n| Made by | Count |\n|---|---:|\n");
    for (via, words) in MADE_BY {
        writeln!(out, "| {words} | {} |", refs(via)).unwrap();
    }
    if missing > 0 {
        out.push_str("\n## Names that name nothing\n\n");
        out.push_str("| Description | Type | Made by | Name |\n|---|---|---|---|\n");
        for (name, one) in &read {
            for (ty, via, lost) in &one.missing {
                let (ty, lost) = (cell(ty), cell(lost));
                let by = made_by(*via);
                writeln!(out, "| `{name}` | `{ty}` | {by} | `{lost}` |").unwrap();
            }
        }
    }
    if !cycles.is_empty() {
        out.push_str("\n## Components of more than one type\n\n");
        out.push_str("| Description | Size | Types |\n|---|---:|---|\n");
        for (name, types) in &cycles {
            let list: Vec<String> = types.iter().map(|ty| cell(ty)).collect();
            let list = list.join("`, `");
            writeln!(out, "| `{name}` | {} | `{list}` |", types.len()).unwrap();
        }
    }
    if read.len() < outcomes.len() {
        out.push_str("\n## Not read\n\n| Description | Why |\n|---|---|\n");
        for (name, one) in outcomes {
            // No path, which is not the same from one machine to the next.
            if let Err(LoadError { error, .. }) = one {
                let why = cell(&format!("{}: {}", error.construct, error.msg));
                writeln!(out, "| `{name}` | {why} |").unwrap();
            }
        }
    }
    let whole = read.len() == outcomes.len() && missing == 0;
    (out, whole)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::import::import;

    fn library(text: &str) -> Library {
        Library::alone(import(text).unwrap())
    }

    /// `main` imports `lib`. In `lib`, `ping` and `pong` refer to each
    /// other, and `up` reads its parent.
    fn imports() -> Library {
        let main = "meta:\n  id: main\n  imports:\n    - lib\nseq:\n  - id: a\n    type: lib\n\
            types:\n  leaf:\n    seq:\n      - id: x\n        type: u1\n";
        let lib = "meta:\n  id: lib\nseq:\n  - id: a\n    type: ping\n  - id: b\n    type: up\n\
            types:\n  ping:\n    seq:\n      - id: x\n        type: pong\n        if: 'false'\n\
            \x20 pong:\n    seq:\n      - id: x\n        type: ping\n        if: 'false'\n\
            \x20 up:\n    seq:\n      - id: x\n        size: _parent.a.x.x.x._io.size\n";
        Library {
            roots: vec![import(main).unwrap(), import(lib).unwrap()],
            imports: vec![vec![1], vec![]],
        }
    }

    #[test]
    fn a_description_is_measured_by_its_own_types() {
        let found = measure(&imports());
        assert_eq!((found.types, found.with_imports), (2, 6));
        assert_eq!(found.refs, BTreeMap::from([(Via::Field, 1)]));
        // `main` takes nothing itself, but depends on `up`, which does.
        assert_eq!((found.alone, found.alone_throughout), (2, 1));
        // The cycle is of the description imported, and is counted there.
        assert_eq!(found.cycles, []);
        // `main`, `lib`, then the component of `ping` and `pong`.
        assert_eq!(found.depth, 3);

        let mut lib = imports();
        lib.roots.remove(0);
        lib.imports = vec![vec![]];
        let found = measure(&lib);
        assert_eq!((found.types, found.with_imports), (4, 4));
        let cycle = Cycle {
            types: vec!["lib::ping".into(), "lib::pong".into()],
            across: false,
        };
        assert_eq!(found.cycles, [cycle]);
        assert_eq!((found.alone, found.alone_throughout), (3, 2));
        assert_eq!(found.depth, 2);
    }

    #[test]
    fn a_cycle_across_descriptions_is_listed_once() {
        let a = "meta:\n  id: a\n  imports:\n    - b\nseq:\n  - id: x\n    type: b\n";
        let b = "meta:\n  id: b\n  imports:\n    - a\nseq:\n  - id: x\n    type: a\n";
        let measured = |one: &str, other: &str| {
            measure(&Library {
                roots: vec![import(one).unwrap(), import(other).unwrap()],
                imports: vec![vec![1], vec![0]],
            })
        };
        let (first, second) = (measured(a, b), measured(b, a));
        let cycle = Cycle {
            types: vec!["a".into(), "b".into()],
            across: true,
        };
        assert_eq!(first.cycles, [cycle]);
        assert_eq!(second.cycles, first.cycles);
        let outcomes = [("a.ksy".into(), Ok(first)), ("b.ksy".into(), Ok(second))];
        let (report, _) = render(&outcomes, &[]);
        assert!(report.contains("\n- Components of more than one type: 1\n"));
        assert!(report.ends_with("| `a.ksy` | 2 | `a`, `b` |\n"), "{report}");

        // Two descriptions may name their types alike without sharing them.
        let alone = measure(&library(
            "meta:\n  id: c\nseq:\n  - id: x\n    type: d\n\
             types:\n  d:\n    seq:\n      - id: y\n        type: c\n",
        ));
        let outcomes = [
            ("c.ksy".into(), Ok(alone.clone())),
            ("e.ksy".into(), Ok(alone)),
        ];
        let (report, _) = render(&outcomes, &[]);
        assert!(report.contains("\n- Components of more than one type: 2\n"));
    }

    #[test]
    fn a_name_of_nothing_or_a_description_not_read_fails_the_report() {
        let good = measure(&library("meta:\n  id: good\n"));
        let (report, whole) = render(&[("a.ksy".into(), Ok(good.clone()))], &[]);
        assert!(whole, "{report}");
        for absent in ["## Names", "## Components", "## Not read"] {
            assert!(!report.contains(absent), "{report}");
        }

        let lost = measure(&library(
            "meta:\n  id: lost\nseq:\n  - id: a\n    type: no::where\n",
        ));
        let (report, whole) = render(&[("b.ksy".into(), Ok(lost))], &[]);
        assert!(!whole);
        let row = "| `b.ksy` | `lost` | Type of a field of the sequence | `no::where` |\n";
        assert!(report.ends_with(row), "{report}");

        let refused = load_error("why | so\nand so");
        let outcomes = [("a.ksy".into(), Ok(good)), ("c.ksy".into(), Err(refused))];
        let (report, whole) = render(&outcomes, &[]);
        assert!(!whole);
        assert!(report.contains("\n- Descriptions: 2\n- Read: 1\n"));
        let row = "| `c.ksy` | unknown: why \\| so and so |\n";
        assert!(report.ends_with(row), "{report}");
    }

    fn load_error(msg: &str) -> LoadError {
        LoadError {
            file: "c.ksy".into(),
            error: crate::import::ImportError {
                line: 1,
                construct: "unknown".into(),
                msg: msg.into(),
            },
        }
    }
}
