//! The work of the check of the model. What is known of types that read
//! each other is found in steps that the library bounds, in whatever order
//! its types are written, and a check allowed fewer steps says so.
//!
//! And `_root._parent`: what is around the first type of a description,
//! looked up wherever the names of an expression are.

use std::sync::mpsc::{self, RecvTimeoutError};
use std::thread;
use std::time::Duration;

use trame_core::expr::{Expr, parse};
use trame_core::model::check::{Fault, Step, Taken, Wrong, faults, faults_bounded};
use trame_core::model::deps::Place;
use trame_core::model::hash::Hashes;
use trame_core::model::tree::Tree;
use trame_core::model::{
    Algorithm, Attr, Codec, Extent, Knob, Layer, Level, Library, Number, Quantity, Region,
    Relation, Repeat, Setting, Size, Switch, Text, Type, What,
};
use trame_core::plan::ByteSet;
use trame_core::prim::Prim;

// Structures.

fn e(text: &str) -> Expr {
    parse(text).unwrap_or_else(|error| panic!("{text}: {error}"))
}

fn ty(id: &str, seq: Vec<Attr>) -> Type {
    Type {
        id: id.into(),
        seq,
        ..Type::default()
    }
}

fn with(types: Vec<Type>, root: Type) -> Type {
    Type { types, ..root }
}

fn attr(what: What) -> Attr {
    Attr::new(what)
}

fn user(name: &str) -> Attr {
    attr(What::User {
        path: vec![name.into()],
        args: Vec::new(),
    })
}

fn lit(bytes: &str) -> Attr {
    attr(What::Magic(bytes.as_bytes().to_vec()))
}

/// As many `a` as there are, none included.
fn some_a() -> Attr {
    attr(What::Text(Text::Run {
        set: ByteSet::of(b"a"),
        min: 0,
        max: None,
    }))
}

fn choice(alternatives: Vec<Attr>) -> Attr {
    attr(What::Text(Text::Choice(alternatives)))
}

fn ahead(held: Attr) -> Attr {
    attr(What::Text(Text::Ahead(Box::new(held.what))))
}

fn not(held: Attr) -> Attr {
    attr(What::Text(Text::Not(Box::new(held.what))))
}

fn when(cond: &str, attr: Attr) -> Attr {
    Attr {
        cond: Some(e(cond)),
        ..attr
    }
}

fn to_end(attr: Attr) -> Attr {
    Attr {
        repeat: Some(Repeat::ToEnd),
        ..attr
    }
}

// What is known of a type, as the check shows it.

/// The two fields of a first type that show what is known of each type
/// named: the first is a fault when the type never moves forward, the second
/// when it always reads.
fn shown(names: &[&str]) -> Vec<Attr> {
    let two = |name: &&str| [to_end(user(name)), choice(vec![user(name), lit("z")])];
    names.iter().flat_map(two).collect()
}

/// The faults of [`shown`], for what is known of each type in the same
/// order: that it always reads, then that it never moves forward.
fn known(of: &[(bool, bool)]) -> Vec<Fault> {
    let mut faults = Vec::new();
    for (at, &(always, still)) in of.iter().enumerate() {
        if still {
            faults.push(Fault {
                ty: 0,
                place: Some(Place::Seq(2 * at)),
                inside: Vec::new(),
                wrong: Wrong::NeverMoves,
            });
        }
        if always {
            faults.push(Fault {
                ty: 0,
                place: Some(Place::Seq(2 * at + 1)),
                inside: vec![Step::Alternative(1)],
                wrong: Wrong::NeverReached,
            });
        }
    }
    faults
}

fn all(root: Type) -> Vec<Fault> {
    let library = Library::alone(root);
    faults(&Tree::new(&library))
}

// Types that read each other.

/// What the last type of a ring is, and so what is known of every type of
/// it: each of the others reads the next and nothing else.
#[derive(Clone, Copy, Debug)]
enum Last {
    /// It reads the first ahead, or nothing: it always reads and never
    /// moves forward.
    Both,
    /// It reads the first, or nothing: it always reads, and whether it moves
    /// is asked in a circle.
    Always,
    /// It reads the first ahead: it never moves, and whether it always
    /// reads is asked in a circle.
    Still,
    /// It reads the first: both are asked in a circle.
    Neither,
}

impl Last {
    const ALL: [Last; 4] = [Last::Both, Last::Always, Last::Still, Last::Neither];

    fn seq(self, first: &str) -> Vec<Attr> {
        let first = user(first);
        vec![match self {
            Last::Both => choice(vec![when("true", ahead(first)), lit("")]),
            Last::Always => choice(vec![when("true", first), lit("")]),
            Last::Still => ahead(first),
            Last::Neither => first,
        }]
    }

    /// Whether a type of the ring always reads, and whether it never moves.
    fn known(self) -> (bool, bool) {
        match self {
            Last::Both => (true, true),
            Last::Always => (true, false),
            Last::Still => (false, true),
            Last::Neither => (false, false),
        }
    }
}

fn name(at: usize) -> String {
    format!("t{at}")
}

/// `count` types, of which each reads the next and the last reads the
/// first, in the order that makes each wait for the one written after it.
fn ring(count: usize, last: Last) -> Vec<Type> {
    let mut types: Vec<Type> = (0..count - 1)
        .map(|at| ty(&name(at), vec![user(&name(at + 1))]))
        .collect();
    types.push(ty(&name(count - 1), last.seq(&name(0))));
    types
}

/// A ring, and one more type that reads every type of it, the last first:
/// each thing learnt of the ring is one more field of it that is known.
fn comb(count: usize) -> Vec<Type> {
    let mut types = ring(count, Last::Both);
    types[count - 1] = ty(&name(count - 1), Last::Both.seq("all"));
    let fields = (0..count).rev().map(|at| user(&name(at))).collect();
    types.push(ty("all", fields));
    types
}

/// The orders a few types are written in: as given, backwards, from the
/// middle, and every other one first.
fn orders(types: Vec<Type>) -> Vec<Vec<Type>> {
    let backwards = types.iter().rev().cloned().collect();
    let mut turned = types.clone();
    turned.rotate_left(types.len() / 2);
    let (even, odd): (Vec<_>, Vec<_>) = types
        .iter()
        .cloned()
        .enumerate()
        .partition(|(at, _)| at % 2 == 0);
    let mixed = even.into_iter().chain(odd).map(|(_, ty)| ty).collect();
    vec![types, backwards, turned, mixed]
}

/// A first type that shows what is known of `first`, over these types.
fn showing(first: &str, types: Vec<Type>) -> Type {
    with(types, ty("r", shown(&[first])))
}

#[test]
fn what_a_type_does_is_what_its_sequence_does() {
    let switch = attr(What::Switch(Switch {
        on: e("1"),
        cases: vec![(Some(e("1")), lit("").what), (None, ahead(lit("a")).what)],
    }));
    // The sequence of a type, whether it always reads, whether it never
    // moves forward.
    let table = vec![
        (vec![], true, true),
        (vec![lit("")], true, true),
        (vec![lit("a")], false, false),
        (vec![some_a()], true, false),
        (vec![ahead(lit("a"))], false, true),
        (vec![not(lit("a"))], false, true),
        // Two alternatives that always read: either is enough.
        (vec![choice(vec![lit(""), lit("")])], true, true),
        (vec![choice(vec![lit("a"), some_a()])], true, false),
        (
            vec![choice(vec![not(lit("a")), ahead(lit("a"))])],
            false,
            true,
        ),
        (vec![choice(vec![])], false, true),
        // Every field counts.
        (vec![lit(""), lit("a")], false, false),
        (vec![lit(""), some_a(), lit("")], true, false),
        (vec![lit(""), not(lit("a")), lit("")], false, true),
        // A switch is not known to read; it stays where every case does.
        (vec![switch], false, true),
    ];
    let names: Vec<String> = (0..table.len()).map(name).collect();
    let names: Vec<&str> = names.iter().map(String::as_str).collect();
    let types = |through: &dyn Fn(usize, Vec<Attr>) -> Vec<Type>| -> Vec<Type> {
        let each = table.iter().enumerate();
        each.flat_map(|(at, (seq, _, _))| through(at, seq.clone()))
            .collect()
    };
    let expected: Vec<(bool, bool)> = table
        .iter()
        .map(|&(_, always, still)| (always, still))
        .collect();
    let found = |types: Vec<Type>| {
        let found = all(with(types, ty("r", shown(&names))));
        // What the table itself has wrong is not looked at here.
        let of_first = |fault: &Fault| fault.ty == 0;
        found.into_iter().filter(of_first).collect::<Vec<_>>()
    };
    // Each type alone.
    assert_eq!(
        found(types(&|at, seq| vec![ty(names[at], seq)])),
        known(&expected)
    );
    // Each read through another, written before it and after it.
    for before in [true, false] {
        let through = |at: usize, seq: Vec<Attr>| {
            let inner = format!("inner{at}");
            let mut two = vec![ty(names[at], vec![user(&inner)]), ty(&inner, seq)];
            if !before {
                two.reverse();
            }
            two
        };
        assert_eq!(found(types(&through)), known(&expected), "{before}");
    }
    // Each read by a type that then reads a byte: nothing is known of that
    // one, however many things say that the type it reads always reads.
    let then_a_byte = |at: usize, seq: Vec<Attr>| {
        let inner = format!("inner{at}");
        let reader = ty(names[at], vec![user(&inner), lit("a")]);
        vec![reader, ty(&inner, seq)]
    };
    let nothing = vec![(false, false); table.len()];
    assert_eq!(found(types(&then_a_byte)), known(&nothing));
}

#[test]
fn types_that_always_read_and_read_each_other_are_each_found_once() {
    // `t0` reads `t1` or nothing, and so always reads; the others each read
    // the next and the last reads `t0`, and so they do too. `t0` is then
    // told that `t1` does: nothing more is found from that, and the check
    // ends with no fault of its own.
    for count in [2, 3, 9] {
        let first = ty("t0", vec![choice(vec![user("t1"), lit("")])]);
        let rest = (1..count).map(|at| ty(&name(at), vec![user(&name((at + 1) % count))]));
        let types: Vec<Type> = std::iter::once(first).chain(rest).collect();
        for (order, types) in orders(types).into_iter().enumerate() {
            for shown in 0..count {
                let found = all(showing(&name(shown), types.clone()));
                assert!(!gave_up(&found), "{count} {order} {shown}: {found:?}");
                // In `t0`, nothing is never reached: that is a fault too.
                let (of_first, others): (Vec<_>, Vec<_>) =
                    found.into_iter().partition(|fault| fault.ty == 0);
                assert_eq!(of_first, known(&[(true, false)]), "{count} {order} {shown}");
                let wrong: Vec<&Wrong> = others.iter().map(|fault| &fault.wrong).collect();
                assert_eq!(wrong, [&Wrong::NeverReached], "{count} {order} {shown}");
            }
        }
    }
}

#[test]
fn what_is_known_goes_round_a_ring_in_whatever_order_it_is_written() {
    for count in [2, 3, 7, 40] {
        for last in Last::ALL {
            for (order, types) in orders(ring(count, last)).into_iter().enumerate() {
                for first in [0, count / 2, count - 1] {
                    let found = all(showing(&name(first), types.clone()));
                    let expected = known(&[last.known()]);
                    assert_eq!(found, expected, "{count} {last:?} {order} {first}");
                }
            }
        }
    }
}

#[test]
fn a_type_that_reads_every_type_of_a_ring_knows_what_they_all_do() {
    for count in [2, 5, 40] {
        for (order, types) in orders(comb(count)).into_iter().enumerate() {
            let found = all(showing("all", types));
            assert_eq!(found, known(&[(true, true)]), "{count} {order}");
        }
        // One type of the ring that moves, and the type that reads them all
        // moves.
        let mut types = comb(count);
        types[0].seq.push(lit("a"));
        assert_eq!(all(showing("all", types)), [], "{count}");
    }
}

// In time.

/// How long the check of a few thousand types may take before it is said
/// not to end. It takes a fraction of a second; when every type was read
/// again for each thing learnt, the rings below took minutes.
const LIMIT: Duration = Duration::from_secs(300);

/// What the check finds. It runs apart, and is left behind if it has not
/// ended in time: the test ends whatever the check does.
fn in_time(root: Type) -> Vec<Fault> {
    let (done, found) = mpsc::channel();
    thread::spawn(move || done.send(all(root)));
    match found.recv_timeout(LIMIT) {
        Ok(faults) => faults,
        Err(RecvTimeoutError::Timeout) => panic!("the check has not ended after {LIMIT:?}"),
        Err(RecvTimeoutError::Disconnected) => panic!("the check failed"),
    }
}

/// How many types the rings checked in time have.
const MANY: usize = 4000;

#[test]
fn a_ring_written_against_its_order_is_checked_in_time() {
    let both = known(&[(true, true)]);
    let against = ring(MANY, Last::Both);
    let with_it: Vec<Type> = against.iter().rev().cloned().collect();
    assert_eq!(in_time(showing("t0", against)), both);
    assert_eq!(in_time(showing("t0", with_it)), both);
}

#[test]
fn a_type_that_reads_every_type_of_a_ring_is_checked_in_time() {
    assert_eq!(in_time(showing("all", comb(MANY))), known(&[(true, true)]));
}

// The steps.

fn gave_up(found: &[Fault]) -> bool {
    found.iter().any(|fault| fault.wrong == Wrong::TooManySteps)
}

/// The fewest steps the check of a library must be allowed.
fn steps(root: Type) -> usize {
    let library = Library::alone(root);
    let tree = Tree::new(&library);
    let enough = |steps: usize| !gave_up(&faults_bounded(&tree, steps));
    // Between too few and enough, halved until they meet.
    let (mut few, mut many) = (0, 1);
    if enough(0) {
        return 0;
    }
    while !enough(many) {
        (few, many) = (many, 2 * many);
        assert!(many < 1 << 30, "no number of steps is enough");
    }
    while many - few > 1 {
        let middle = few + (many - few) / 2;
        match enough(middle) {
            true => many = middle,
            false => few = middle,
        }
    }
    many
}

#[test]
fn a_check_allowed_too_few_steps_says_so_and_nothing_else() {
    // A ring, and a fault of another kind in the first type.
    let mut root = showing("t0", ring(5, Last::Both));
    root.seq.push(choice(vec![]));
    let needed = steps(root.clone());
    assert!(needed > 5, "{needed}");
    let library = Library::alone(root);
    let tree = Tree::new(&library);
    let whole = faults(&tree);
    assert_eq!(whole.len(), 3, "{whole:?}");
    assert!(!gave_up(&whole));
    for allowed in 0..needed {
        let found = faults_bounded(&tree, allowed);
        assert_eq!(found.len(), 1, "{allowed}: {found:?}");
        let Fault {
            ty,
            place,
            inside,
            wrong,
        } = &found[0];
        assert_eq!((place, inside.as_slice()), (&None, &[][..]), "{allowed}");
        assert_eq!(*wrong, Wrong::TooManySteps, "{allowed}");
        assert!(*ty < tree.nodes().len(), "{allowed}: {ty}");
    }
    for allowed in [needed, needed + 1, 2 * needed, usize::MAX] {
        assert_eq!(faults_bounded(&tree, allowed), whole, "{allowed}");
    }
}

#[test]
fn the_fault_names_a_type_that_was_being_looked_at() {
    // Nothing is found of a type that reads a byte, so the only type looked
    // at is the empty one, wherever it stands.
    for at in 0..4 {
        let mut types: Vec<Type> = (0..4).map(|at| ty(&name(at), vec![lit("a")])).collect();
        types[at].seq.clear();
        let library = Library::alone(with(types, ty("r", vec![lit("a")])));
        let tree = Tree::new(&library);
        assert_eq!(faults(&tree), []);
        let gave_up = [Fault {
            ty: at + 1,
            place: None,
            inside: Vec::new(),
            wrong: Wrong::TooManySteps,
        }];
        // That it always reads and that it never moves are two things found,
        // of its sequence then of the type.
        for allowed in 0..4 {
            assert_eq!(faults_bounded(&tree, allowed), gave_up, "{at} {allowed}");
        }
        assert_eq!(faults_bounded(&tree, 4), []);
    }
}

#[test]
fn a_library_that_needs_no_step_is_checked_with_none() {
    assert_eq!(faults_bounded(&Tree::new(&Library::default()), 0), []);
    let moving = with(vec![ty("a", vec![lit("a")])], ty("r", vec![user("a")]));
    assert_eq!(steps(moving), 0);
}

#[test]
fn the_steps_grow_with_the_library_and_not_with_the_order() {
    let of = |types: Vec<Type>, first: &str| -> Vec<usize> {
        let each = orders(types).into_iter();
        each.map(|types| steps(showing(first, types))).collect()
    };
    for last in Last::ALL {
        let rings: Vec<Vec<usize>> = [100, 200, 300]
            .into_iter()
            .map(|count| of(ring(count, last), "t0"))
            .collect();
        for steps in &rings {
            // The same in every order.
            assert_eq!(steps[1..], [steps[0]; 3], "{last:?}");
        }
        // As many more for a hundred types more.
        let (a, b, c) = (rings[0][0], rings[1][0], rings[2][0]);
        assert_eq!(b - a, c - b, "{last:?}: {a} {b} {c}");
        // A few for each type, when something is found of it.
        match last {
            Last::Neither => assert_eq!((a, b), (0, 0)),
            _ => assert!((1..=400).contains(&(b - a)), "{last:?}: {a} {b}"),
        }
    }
    let combs: Vec<Vec<usize>> = [100, 200, 300]
        .into_iter()
        .map(|count| of(comb(count), "all"))
        .collect();
    for steps in &combs {
        assert_eq!(steps[1..], [steps[0]; 3]);
    }
    let (a, b, c) = (combs[0][0], combs[1][0], combs[2][0]);
    assert_eq!(b - a, c - b, "{a} {b} {c}");
    assert!((1..=400).contains(&(b - a)), "{a} {b}");
}

// The parent of the root.

fn named(id: &str, attr: Attr) -> Attr {
    Attr {
        id: Some(id.into()),
        ..attr
    }
}

fn sized(size: Size, what: What) -> Attr {
    let extent = Extent::Sized {
        size,
        terminator: None,
        pad_right: None,
    };
    Attr {
        extent: Some(extent),
        ..attr(what)
    }
}

/// Four bytes under a name.
fn bytes(id: &str) -> Attr {
    named(id, sized(Size::Bytes(e("4")), What::Bytes))
}

/// Bytes under the name `data`, as many as an expression says: no name of
/// it is looked up.
fn data(size: &str) -> Attr {
    named("data", sized(Size::Bytes(e(size)), What::Bytes))
}

fn region(first: &str, last: &str) -> Region {
    Region {
        first: e(first),
        last: e(last),
    }
}

fn len(first: &str, last: &str) -> Quantity {
    Quantity::Len(region(first, last))
}

fn checksum(first: &str, last: &str) -> Quantity {
    Quantity::Checksum {
        algorithm: Algorithm::Crc32,
        region: region(first, last),
    }
}

/// The field `n`: a number that is a quantity, or this value from it.
fn n(quantity: Quantity, value: Option<&str>) -> Attr {
    let mut relation = Relation::is(quantity);
    if let Some(value) = value {
        relation.value = e(value);
    }
    let number = What::Number(Number::Exact(Prim::from_name("u4le").unwrap()));
    Attr {
        relation: Some(relation),
        ..named("n", attr(number))
    }
}

const MEASURED: &[Step] = &[Step::Relation, Step::Measured(0)];

/// A sequence that writes an expression in each place where the names of
/// one are looked up, and where a fault of it is said in its first field:
/// what is measured, the value of a relation, the element picked of what is
/// measured, and what a layer is told.
fn written(expr: &str) -> Vec<(Vec<Attr>, &'static [Step])> {
    let value = format!("{expr} + _[0]");
    let element = format!("list[{expr}]");
    let list = Attr {
        repeat: Some(Repeat::Times(e("2"))),
        ..bytes("list")
    };
    let setting = Setting {
        knob: Knob::Effort,
        value: Some(e(expr)),
    };
    let under = Attr {
        layers: vec![Layer::new(Codec::Zlib, Level::Exact(vec![setting]))],
        ..sized(Size::ToEnd, What::Bytes)
    };
    vec![
        (vec![n(len(expr, expr), None)], MEASURED),
        (
            vec![n(len("own", "own"), Some(&value)), bytes("own")],
            &[Step::Relation],
        ),
        (vec![n(len(&element, &element), None), list], MEASURED),
        (vec![under], &[Step::Layer(0), Step::Setting(0)]),
    ]
}

fn found(library: &Library) -> Vec<Fault> {
    faults(&Tree::new(library))
}

/// One fault, in the first field of a type.
fn one(ty: usize, inside: &[Step], wrong: Wrong) -> Vec<Fault> {
    vec![Fault {
        ty,
        place: Some(Place::Seq(0)),
        inside: inside.to_vec(),
        wrong,
    }]
}

fn no_field(name: &str) -> Wrong {
    Wrong::NoField(name.into())
}

/// Two descriptions, of which the first names the second.
fn two(first: Type, second: Type) -> Library {
    Library {
        roots: vec![first, second],
        imports: vec![vec![1], vec![]],
    }
}

/// `other`, the first type of a description, with this sequence, or reading
/// `inner` which has it: the type that has it is the second of the
/// description then.
fn other(deep: bool, seq: Vec<Attr>) -> Type {
    match deep {
        true => with(vec![ty("inner", seq)], ty("other", vec![user("inner")])),
        false => ty("other", seq),
    }
}

/// `t` has four bytes under a name, and reads `other` when it is asked to.
fn around(id: &str, reads: bool, other: Type) -> Library {
    let mut seq = vec![bytes(id)];
    if reads {
        seq.push(user("other"));
    }
    two(ty("t", seq), other)
}

#[test]
fn a_name_after_the_parent_of_the_root_is_looked_up_around_the_first_type() {
    for deep in [false, true] {
        // `t`, `other`, then `inner`.
        let at = 1 + usize::from(deep);
        for (seq, inside) in written("_root._parent.data") {
            let of = |id, reads| found(&around(id, reads, other(deep, seq.clone())));
            assert_eq!(of("data", true), [], "{deep} {inside:?}");
            assert_eq!(of("date", true), one(at, inside, no_field("data")));
            // What nothing reads has nothing around it.
            assert_eq!(of("data", false), one(at, inside, Wrong::NoParent));
        }
    }
}

#[test]
fn the_parent_of_the_root_is_the_parent_where_the_first_type_writes_it() {
    let (from_root, from_itself) = (written("_root._parent.data"), written("_parent.data"));
    for ((from_root, inside), (from_itself, _)) in from_root.into_iter().zip(from_itself) {
        for (id, reads) in [("data", true), ("date", true), ("data", false)] {
            let of = |seq: &Vec<Attr>| found(&around(id, reads, other(false, seq.clone())));
            assert_eq!(of(&from_root), of(&from_itself), "{id} {reads} {inside:?}");
        }
    }
}

#[test]
fn the_first_type_of_the_library_has_nothing_around_it_wherever_that_is_asked() {
    // What is measured is a field: where none is named after it, the first
    // place is left out.
    let fields = ["_root._parent.data", "_root._parent._parent.data"].map(|expr| (expr, 0));
    let alone = ["_root._parent", "_root._parent._io.size"].map(|expr| (expr, 1));
    for (expr, from) in fields.into_iter().chain(alone) {
        for (seq, inside) in written(expr).into_iter().skip(from) {
            let first = ty("t", seq.clone());
            assert_eq!(all(first), one(0, inside, Wrong::NoParent), "{expr}");
            // In a type that the first type reads, which has it around.
            let inner = ty("inner", seq);
            let root = with(vec![inner], ty("t", vec![bytes("data"), user("inner")]));
            assert_eq!(all(root), one(1, inside, Wrong::NoParent), "{expr}");
        }
    }
}

#[test]
fn a_use_of_the_first_type_that_sets_its_parent_is_not_followed() {
    for (seq, inside) in written("_root._parent.data") {
        let mut library = around("data", true, other(true, seq));
        assert_eq!(found(&library), []);
        library.roots[0].seq[1].parent = Some(e("_root"));
        assert_eq!(found(&library), one(2, inside, Wrong::NotFollowed));
    }
}

#[test]
fn the_types_around_the_first_type_are_gone_through_one_after_the_other() {
    // `t` has `data` and reads `a`, which has `x` and reads `other`.
    let is = |expr: &str, wrong: Option<Wrong>| {
        for (seq, inside) in written(expr) {
            let a = ty("a", vec![bytes("x"), user("other")]);
            let t = with(vec![a], ty("t", vec![bytes("data"), user("a")]));
            // `t`, `a`, `other`, then `inner`.
            let expected = wrong.clone().map(|wrong| one(3, inside, wrong));
            let found = found(&two(t, other(true, seq)));
            assert_eq!(found, expected.unwrap_or_default(), "{expr} {inside:?}");
        }
    };
    is("_root._parent.x", None);
    is("_root._parent._parent.data", None);
    is("_root._parent.data", Some(no_field("data")));
    is("_root._parent._parent.x", Some(no_field("x")));
    is("_root._parent._parent._parent.data", Some(Wrong::NoParent));
}

#[test]
fn every_type_that_reads_the_first_type_is_looked_at() {
    // `a` and `b` both read `other`.
    let of = |b_has: &str, seq: Vec<Attr>| {
        let a = ty("a", vec![bytes("data"), user("other")]);
        let b = ty("b", vec![bytes(b_has), user("other")]);
        let t = with(vec![a, b], ty("t", vec![user("a"), user("b")]));
        found(&two(t, other(true, seq)))
    };
    for (seq, inside) in written("_root._parent.data") {
        assert_eq!(of("data", seq.clone()), []);
        // `t`, `a`, `b`, `other`, then `inner`.
        assert_eq!(of("date", seq), one(4, inside, no_field("data")));
    }
}

#[test]
fn a_checksum_over_what_is_around_the_first_type_is_not_over_itself() {
    // t: a, mid { x, n, y }, b, where `mid` is `other`; or `other` reads
    // `inner`, which has them.
    for deep in [false, true] {
        let of = |first: &str, last: &str| {
            let at = |name: &str| format!("_root._parent.{name}");
            let sum = n(checksum(&at(first), &at(last)), None);
            let seq = vec![bytes("x"), sum, bytes("y")];
            let mid = named("mid", user("other"));
            let t = ty("t", vec![bytes("a"), mid, bytes("b")]);
            let inner = named("inner", user("inner"));
            let other = match deep {
                true => with(vec![ty("inner", seq)], ty("other", vec![inner])),
                false => ty("other", seq),
            };
            found(&two(t, other))
        };
        let itself = vec![Fault {
            ty: 1 + usize::from(deep),
            place: Some(Place::Seq(1)),
            inside: MEASURED.to_vec(),
            wrong: Wrong::HoldsItself,
        }];
        assert_eq!(of("a", "a"), [], "{deep}");
        assert_eq!(of("b", "b"), [], "{deep}");
        assert_eq!(of("a", "b"), itself, "{deep}");
        assert_eq!(of("a", "mid"), itself, "{deep}");
        assert_eq!(of("mid", "mid"), itself, "{deep}");
    }
}

// What a composite takes.

/// A library whose first type reads the type at this place among its first
/// types, as a composite.
fn using(mut library: Library, composite: usize) -> Library {
    let tree = Tree::new(&library);
    let hash = Hashes::of(&tree).get(tree.roots()[composite]);
    library.roots[0].seq = vec![attr(What::Composite {
        hash,
        args: Vec::new(),
        types: Vec::new(),
    })];
    library
}

/// What the use of a composite is said to take: it is the only fault.
fn taken(library: &Library) -> Vec<Taken> {
    let taken = |fault: Fault| match fault {
        Fault {
            ty: 0,
            place: Some(Place::Seq(0)),
            wrong: Wrong::Takes(taken),
            ..
        } => taken,
        other => panic!("{other:?}"),
    };
    found(library).into_iter().map(taken).collect()
}

#[test]
fn a_composite_that_names_what_is_around_its_first_type_takes_it() {
    let of = |composite: Type| {
        let mut library = Library::alone(ty("t", vec![]));
        library.define(composite);
        taken(&using(library, 1))
    };
    let parent = [Taken::Parent];
    assert_eq!(of(ty("c", vec![data("_root._sizeof")])), []);
    assert_eq!(of(ty("c", vec![data("_root._parent.n")])), parent);
    assert_eq!(of(ty("c", vec![data("_root._parent._io.size")])), parent);
    // It is said once, however many times it is taken and however it is.
    for first in ["_parent.n", "_root._parent.n"] {
        for second in ["_parent.n", "_root._parent.n"] {
            let seq = vec![data(first), data(second)];
            assert_eq!(of(ty("c", seq)), parent, "{first} {second}");
        }
    }
    // The first type of a type inside it is the composite still.
    let holding = |size: &str| {
        let seq = vec![bytes("n"), user("inner")];
        with(vec![ty("inner", vec![data(size)])], ty("c", seq))
    };
    assert_eq!(of(holding("_root.n[0]")), []);
    assert_eq!(of(holding("_parent.n[0]")), []);
    assert_eq!(of(holding("_root._parent.n")), parent);
}

#[test]
fn the_first_type_of_a_description_that_a_composite_reads_has_it_around() {
    // `c` reads `far`, the first type of another description, which reads
    // `deep`: `far` has the composite around it, and no more.
    let of = |in_far: &str, in_deep: &str| {
        let deep = ty("deep", vec![data(in_deep)]);
        let far = with(vec![deep], ty("far", vec![data(in_far), user("deep")]));
        let c = ty("c", vec![bytes("n"), user("far")]);
        let library = Library {
            roots: vec![ty("t", vec![]), c, far],
            imports: vec![vec![], vec![2], vec![]],
        };
        taken(&using(library, 1))
    };
    let parent = [Taken::Parent];
    assert_eq!(of("4", "4"), []);
    assert_eq!(of("_root.data[0]", "_root.data[0]"), []);
    assert_eq!(of("_root._parent.n[0]", "_root._parent.n[0]"), []);
    assert_eq!(of("_root._parent._parent.n", "4"), parent);
    // From `deep`, it is still from `far` that the types are gone through.
    assert_eq!(of("4", "_root._parent._parent.n"), parent);
    assert_eq!(of("4", "_parent._parent.n[0]"), []);
    assert_eq!(of("4", "_parent._parent._parent.n"), parent);
}
