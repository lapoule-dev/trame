//! The work of the check of the model. What is known of types that read
//! each other is found in steps that the library bounds, in whatever order
//! its types are written, and a check allowed fewer steps says so.

use std::sync::mpsc::{self, RecvTimeoutError};
use std::thread;
use std::time::Duration;

use trame_core::expr::{Expr, parse};
use trame_core::model::check::{Fault, Step, Wrong, faults, faults_bounded};
use trame_core::model::deps::Place;
use trame_core::model::tree::Tree;
use trame_core::model::{Attr, Library, Repeat, Switch, Text, Type, What};
use trame_core::plan::ByteSet;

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
const LIMIT: Duration = Duration::from_secs(60);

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
