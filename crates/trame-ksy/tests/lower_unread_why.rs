//! Why an instance is left unread: the refusals that the lowering keeps for
//! each instance it cannot write as a plan, beside its name.

use trame_core::json::json;
use trame_core::lower::{Lowered, MAX_KEPT, Unsupported, lower};
use trame_core::model::Library;
use trame_core::plan;
use trame_ksy::import::import;

fn library(sources: &[&str], imports: &[&[usize]]) -> Library {
    Library {
        roots: sources
            .iter()
            .map(|source| import(source).unwrap())
            .collect(),
        imports: imports.iter().map(|of| of.to_vec()).collect(),
    }
}

fn lowered(source: &str) -> Lowered {
    lower(&library(&[source], &[&[]])).unwrap_or_else(|refused| panic!("refused: {refused:?}"))
}

/// A description whose first type is `t`, little-endian.
fn described(rest: &str) -> String {
    format!("meta:\n  id: t\n  endian: le\n  encoding: ASCII\n{rest}")
}

/// The instances a plan leaves unread, each with what was refused of it,
/// as `type/instance <- at: construct; at: construct`.
fn unread(lowered: &Lowered) -> Vec<String> {
    assert_eq!(lowered.unread.len(), lowered.why_unread.len());
    let told = |(name, why): (&String, &Vec<Unsupported>)| {
        let why: Vec<String> = why.iter().map(Unsupported::to_string).collect();
        format!("{name} <- {}", why.join("; "))
    };
    lowered
        .unread
        .iter()
        .zip(&lowered.why_unread)
        .map(told)
        .collect()
}

/// The data a plan finds in these bytes.
fn data(lowered: &Lowered, input: &[u8]) -> String {
    match plan::run(&lowered.plan, input).unwrap() {
        Some(parsed) => json(lowered, &parsed, input).unwrap(),
        None => "no match".into(),
    }
}

/// A type that cannot be written as a plan, as it stands under `types:`.
const SPOILED: &str = "
  spoiled:
    seq:
      - id: b
        size: 1
        process: mine([])
";

#[test]
fn an_unread_instance_keeps_the_construct_that_refused_it_and_its_place() {
    // What `far` is, and the refusal kept for it.
    let cases = [
        (
            "    size: 0\n    repeat: eos\n",
            "t/far: instance/with no position, repeated to the end of its stream",
        ),
        (
            "    io: a\n    pos: 0\n    type: u1\n",
            "t/far: instance/io that is not the stream of a structure",
        ),
        (
            "    pos: 0\n    size: 1\n    process: mine([])\n",
            "t/far: process/argument that is an empty list",
        ),
        (
            "    pos: nope\n    type: u1\n",
            "t/far: expr/name not found",
        ),
        // The construct is in a type that the instance reads: the refusal
        // is found there.
        (
            "    pos: 0\n    type: spoiled\n",
            "t::spoiled/b: process/argument that is an empty list",
        ),
    ];
    for (far, refusal) in cases {
        let source = described(&format!(
            "
seq:
  - id: a
    type: u1
instances:
  far:
{far}  near:
    pos: 1
    type: u1
types:{SPOILED}"
        ));
        let found = lowered(&source);
        assert_eq!(found.unread, ["t/far"], "{far}");
        let (at, construct) = refusal.split_once(": ").unwrap();
        let kept = Unsupported {
            at: at.into(),
            construct: construct.into(),
        };
        assert_eq!(found.why_unread, [vec![kept]], "{far}");
        // The instance beside it is read, and the one left unread is not
        // in the data.
        assert_eq!(data(&found, &[3, 7]), r#"{"a":3,"near":7}"#, "{far}");
    }
}

#[test]
fn each_unread_instance_has_its_own_refusals_in_the_order_of_unread() {
    // Declared against the order of their names, in the first type and in
    // the types nested in it.
    let source = described(&format!(
        "
seq:
  - id: a
    type: u1
  - id: z
    type: zz
  - id: y
    type: aa
instances:
  zed:
    size: 0
    repeat: eos
  near:
    pos: 0
    type: u1
  both:
    pos: nope
    size: 1
    process: mine([])
  alpha:
    pos: 0
    size: 1
    process: mine([])
types:
  zz:
    seq:
      - id: c
        type: u1
    instances:
      far:
        io: c
        pos: 0
        type: u1
  aa:
    seq:
      - id: d
        type: u1
    instances:
      far:
        pos: 0
        type: spoiled{SPOILED}"
    ));
    let found = lowered(&source);
    assert_eq!(
        found.unread,
        ["t/alpha", "t/both", "t/zed", "t::aa/far", "t::zz/far"]
    );
    assert_eq!(
        unread(&found),
        [
            "t/alpha <- t/alpha: process/argument that is an empty list",
            // Two constructs in the way of one instance: both, sorted.
            "t/both <- t/both: expr/name not found; t/both: process/argument that is an empty list",
            "t/zed <- t/zed: instance/with no position, repeated to the end of its stream",
            "t::aa/far <- t::spoiled/b: process/argument that is an empty list",
            "t::zz/far <- t::zz/far: instance/io that is not the stream of a structure",
        ]
    );
    assert_eq!(
        data(&found, &[1, 2, 3]),
        r#"{"a":1,"z":{"c":2},"y":{"d":3},"near":1}"#
    );
}

#[test]
fn an_instance_that_needs_an_unread_one_has_the_refusals_of_that_one() {
    // `second` is where `first` says, `third` where `second` says, and
    // `fourth` where a computed instance says, which names `first`.
    let chain = |first: &str| {
        described(&format!(
            "
seq:
  - id: a
    type: u1
instances:
  third:
    pos: second
    type: u1
  second:
    pos: first
    type: u1
  first:
{first}  fourth:
    pos: twice
    type: u1
  twice:
    value: first * 2
  near:
    pos: 0
    type: u1
"
        ))
    };
    // `first` cannot be written. Nothing is refused in the others
    // themselves: each is told by the refusal of `first`, found in `first`.
    let found = lowered(&chain("    io: a\n    pos: 1\n    type: u1\n"));
    assert_eq!(
        unread(&found),
        [
            "t/first <- t/first: instance/io that is not the stream of a structure",
            "t/fourth <- t/first: instance/io that is not the stream of a structure",
            "t/second <- t/first: instance/io that is not the stream of a structure",
            "t/third <- t/first: instance/io that is not the stream of a structure",
        ]
    );
    assert_eq!(data(&found, &[9, 2, 3, 1, 5]), r#"{"a":9,"near":9}"#);
    // Once `first` can be read, all of them are.
    let found = lowered(&chain("    pos: 1\n    type: u1\n"));
    assert_eq!(unread(&found), Vec::<String>::new());
    assert_eq!(
        data(&found, &[9, 2, 3, 1, 5]),
        r#"{"a":9,"third":1,"second":3,"first":2,"fourth":5,"near":9}"#
    );
}

#[test]
fn a_description_with_nothing_unread_has_no_refusal() {
    let read = lowered(&described(
        "seq:\n  - id: a\n    type: u1\ninstances:\n  near:\n    pos: 0\n    type: u1\n",
    ));
    assert_eq!(read.unread, Vec::<String>::new());
    assert_eq!(read.why_unread, Vec::<Vec<Unsupported>>::new());
    let none = lowered(&described("seq:\n  - id: a\n    type: u1\n"));
    assert_eq!(none.unread, Vec::<String>::new());
    assert_eq!(none.why_unread, Vec::<Vec<Unsupported>>::new());
}

#[test]
fn the_refusals_are_those_of_the_plan_with_the_instances_read_so_far() {
    // Each instance needs a number kept, and a rule keeps so many of them:
    // one is taken by the start of the stream.
    let kept = |instances: std::ops::Range<usize>| {
        let mut source = String::from("seq:\n");
        for at in 0..MAX_KEPT {
            source.push_str(&format!("  - id: f{at}\n    type: u1\n"));
        }
        source.push_str("instances:\n");
        for at in instances {
            source.push_str(&format!("  i{at}:\n    pos: f{at}\n    type: u1\n"));
        }
        described(&source)
    };
    // The last one tried is the one too many. The refusal is not in it:
    // it is in the rule, written with all the others and this one.
    let found = lowered(&kept(0..MAX_KEPT));
    assert_eq!(
        unread(&found),
        ["t/i31 <- t: type/more than 32 values kept"]
    );
    // Alone, it is read.
    let alone = lowered(&kept(MAX_KEPT - 1..MAX_KEPT));
    assert_eq!(unread(&alone), Vec::<String>::new());
}

#[test]
fn many_unread_instances_each_keep_their_own_refusal() {
    // Their names are not in the order they are declared in: `i10` comes
    // before `i2`.
    let mut source = String::from("instances:\n");
    for at in 0..200 {
        let process = if at % 3 == 0 {
            ""
        } else {
            "    process: mine([])\n"
        };
        source.push_str(&format!("  i{at}:\n    pos: 0\n    size: 1\n{process}"));
    }
    let found = lowered(&described(&source));
    assert_eq!(found.unread.len(), 133);
    assert!(found.unread.is_sorted());
    let expected: Vec<Vec<Unsupported>> = found
        .unread
        .iter()
        .map(|name| {
            vec![Unsupported {
                at: name.clone(),
                construct: "process/argument that is an empty list".into(),
            }]
        })
        .collect();
    assert_eq!(found.why_unread, expected);
}
