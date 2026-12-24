//! The bound on how deep what is given to a composite may nest, where no
//! test looked: what is hashed and what is stored of a use at the bound and
//! one level past it, and that the bound counts the uses that are inside one
//! another, not those that came before.

use std::thread;

use trame_core::expr::parse as expr;
use trame_core::hash::Hash;
use trame_core::model::store::{Error, ErrorKind, MAX_TYPE_ARG_DEPTH, Nesting, parse, to_bytes};
use trame_core::model::{Attr, Library, Number, Type, What};
use trame_core::prim::Prim;

// Structures.

/// A structure whose fields hold these.
fn holding(fields: Vec<What>) -> Library {
    Library::alone(Type {
        id: "t".into(),
        seq: fields.into_iter().map(Attr::new).collect(),
        ..Type::default()
    })
}

/// The hash by which the uses name their composite. No composite has it:
/// neither the hash nor the stored form looks for one.
fn composite() -> Hash {
    Hash::of(b"a")
}

/// A use of a composite, given these types.
fn given(types: Vec<What>) -> What {
    let (hash, args) = (composite(), Vec::new());
    What::Composite { hash, args, types }
}

/// `depth` uses, each given the next, around this.
fn nest(depth: usize, last: What) -> What {
    (0..depth).fold(last, |what, _| given(vec![what]))
}

fn number(name: &str) -> What {
    What::Number(Number::Exact(Prim::from_name(name).unwrap()))
}

/// More than the bound is deep.
const MANY: usize = MAX_TYPE_ARG_DEPTH + 1;

/// That many uses, one field after the other.
fn fields_side_by_side() -> Library {
    holding(vec![given(vec![number("u1")]); MANY])
}

/// That many uses, all given to one use.
fn types_side_by_side() -> Library {
    let uses = vec![given(vec![number("u1")]); MANY];
    holding(vec![given(uses)])
}

/// Two fields, each as deep as the bound allows.
fn twice_to_the_bound() -> Library {
    holding(vec![nest(MAX_TYPE_ARG_DEPTH, number("u1")); 2])
}

/// Runs on far less stack than a call for each level would take.
fn on_a_small_stack<T: Send>(run: impl FnOnce() -> T + Send) -> T {
    thread::scope(|scope| {
        let thread = thread::Builder::new().stack_size(256 * 1024);
        thread.spawn_scoped(scope, run).unwrap().join().unwrap()
    })
}

// What is hashed, written by hand.

fn word(n: usize) -> Vec<u8> {
    (n as u64).to_le_bytes().to_vec()
}

/// The hash of a type that stands alone and holds fields written so, with
/// this written after it.
fn hash_of(fields: &[Vec<u8>], after: &[u8]) -> Hash {
    let mut writing = b"trame node 1\n".to_vec();
    // No choice of order, no parameters.
    writing.push(0);
    writing.extend(word(0));
    writing.extend(word(fields.len()));
    for what in fields {
        // No id, what the field holds, and nothing else said.
        writing.push(0);
        writing.extend_from_slice(what);
        writing.extend([0; 7]);
    }
    // No instances.
    writing.extend(word(0));
    writing.extend_from_slice(after);
    Hash::of(&writing)
}

/// A number, by its name.
fn number_hashed(name: &str) -> Vec<u8> {
    [vec![3, 0], word(name.len()), name.as_bytes().to_vec()].concat()
}

/// Types one after the other: how many, and each.
fn listed(types: &[Vec<u8>]) -> Vec<u8> {
    [word(types.len()), types.concat()].concat()
}

/// A use that is given types: its tag, the hash of its composite, no
/// argument, and what says where the types are written.
fn use_hashed(types: &[u8]) -> Vec<u8> {
    let hash = composite().bytes().to_vec();
    [vec![9], hash, word(0), types.to_vec()].concat()
}

/// A use with what it is given written where it stands.
fn in_place(types: &[Vec<u8>]) -> Vec<u8> {
    use_hashed(&[vec![0], listed(types)].concat())
}

/// A use with what it is given put aside.
fn aside() -> Vec<u8> {
    use_hashed(&[1])
}

/// `depth` uses with what they are given written where it stands, each
/// given the next, around this.
fn nest_hashed(depth: usize, last: Vec<u8>) -> Vec<u8> {
    (0..depth).fold(last, |inner, _| in_place(&[inner]))
}

/// The writing of what is hashed: it changes only on purpose. To the bound,
/// what a use is given is written where it stands. One level deeper, the use
/// says that it is put aside, and it is written after the type.
#[test]
fn the_hash_writes_what_is_given_in_place_to_the_bound_and_after_the_type_beyond() {
    let u1 = || number_hashed("u1");
    for depth in [1, 2, MAX_TYPE_ARG_DEPTH - 1, MAX_TYPE_ARG_DEPTH] {
        let library = holding(vec![nest(depth, number("u1"))]);
        let expected = hash_of(&[nest_hashed(depth, u1())], &[]);
        assert_eq!(library.hash(), expected, "{depth}");
    }
    let past = MAX_TYPE_ARG_DEPTH + 1;
    let library = holding(vec![nest(past, number("u1"))]);
    let field = nest_hashed(MAX_TYPE_ARG_DEPTH, aside());
    let expected = hash_of(std::slice::from_ref(&field), &listed(&[u1()]));
    assert_eq!(library.hash(), expected);
    // The bound is on one field: the next one starts again. What is put
    // aside comes in the order it was met.
    let library = holding(vec![nest(past, number("u1")), nest(past, number("u2le"))]);
    let after = [listed(&[u1()]), listed(&[number_hashed("u2le")])].concat();
    assert_eq!(library.hash(), hash_of(&[field.clone(), field], &after));
}

/// Uses that follow one another are not inside one another: however many
/// there are, what each is given is written where it stands.
#[test]
fn the_hash_counts_the_uses_inside_one_another_and_not_those_before() {
    let one = || in_place(&[number_hashed("u1")]);
    let expected = hash_of(&vec![one(); MANY], &[]);
    assert_eq!(fields_side_by_side().hash(), expected);
    let expected = hash_of(&[in_place(&vec![one(); MANY])], &[]);
    assert_eq!(types_side_by_side().hash(), expected);
    let deepest = nest_hashed(MAX_TYPE_ARG_DEPTH, number_hashed("u1"));
    let expected = hash_of(&[deepest.clone(), deepest], &[]);
    assert_eq!(twice_to_the_bound().hash(), expected);
}

// The stored form.

/// Where the first use that is given types starts in a stored structure.
fn first_use(bytes: &[u8]) -> usize {
    // The version line ends with the byte that is the tag.
    let line = b"trame model 4\n".len();
    let start = bytes[line..].iter().position(|&byte| byte == 10);
    line + start.expect("a use")
}

/// The bytes of a use before what it is given: its tag, the hash of its
/// composite, how many arguments and how many types.
const LEVEL: usize = 1 + 32 + 8 + 8;

#[test]
fn a_use_one_level_past_the_bound_is_left_at_its_tag() {
    let stored = |what: What| to_bytes(&holding(vec![what]));
    // At the bound, what the deepest use is given is written.
    let deepest = |last: &str| stored(nest(MAX_TYPE_ARG_DEPTH, number(last)));
    assert_ne!(deepest("u1"), deepest("s1"));
    assert!(parse(&deepest("u1")).is_ok());
    // One level past it, a use is its tag and no more, whatever its
    // composite, its arguments and what it is given.
    let past = |last: What| stored(nest(MAX_TYPE_ARG_DEPTH, last));
    let written = past(given(vec![number("u1")]));
    let other = |hash: &[u8], args: &[&str], types: Vec<What>| What::Composite {
        hash: Hash::of(hash),
        args: args.iter().map(|arg| expr(arg).unwrap()).collect(),
        types,
    };
    for other in [
        given(vec![number("s1")]),
        given(vec![number("u1"), number("u1")]),
        given(vec![given(vec![number("u1")])]),
        other(b"b", &[], vec![number("u1")]),
        other(b"a", &["1"], vec![number("u1")]),
    ] {
        assert_eq!(past(other.clone()), written, "{other:?}");
    }
    // That tag is where the level before it ends: it takes the place of
    // what that level is given, one byte for one byte.
    let around = stored(nest(MAX_TYPE_ARG_DEPTH, What::Bytes));
    let tag = first_use(&around) + MAX_TYPE_ARG_DEPTH * LEVEL;
    assert_eq!(written.len(), around.len());
    assert_eq!((written[tag], around[tag]), (10, 1));
    assert_eq!(written[..tag], around[..tag]);
    assert_eq!(written[tag + 1..], around[tag + 1..]);
    // There it is refused.
    let kind = ErrorKind::Nesting(Nesting::TypeArgs);
    assert_eq!(parse(&written), Err(Error { at: tag, kind }));
}

/// The stored form, which is read back as it was.
#[track_caller]
fn kept(library: &Library) {
    let bytes = to_bytes(library);
    let back = parse(&bytes).unwrap_or_else(|error| panic!("{error}"));
    assert_eq!(&back, library);
    assert_eq!(to_bytes(&back), bytes);
}

/// Uses that follow one another are not inside one another: however many
/// there are, each is read.
#[test]
fn the_reader_counts_the_uses_inside_one_another_and_not_those_before() {
    kept(&fields_side_by_side());
    kept(&types_side_by_side());
    kept(&twice_to_the_bound());
    // After a field that went to the bound, bytes that say they nest
    // without end are refused at the bound of their own field, on a small
    // stack.
    let first = nest(MAX_TYPE_ARG_DEPTH, What::Bytes);
    let bytes = to_bytes(&holding(vec![first, nest(1, What::Bytes)]));
    // What the deepest use of the first field is given. No byte from there
    // to the second use is the tag.
    let end = first_use(&bytes) + MAX_TYPE_ARG_DEPTH * LEVEL;
    assert_eq!(bytes[end], 1);
    let second = bytes[end..].iter().position(|&byte| byte == 10);
    let second = end + second.expect("a second use");
    let mut endless = bytes[..second].to_vec();
    for _ in 0..50_000 {
        endless.extend_from_slice(&bytes[second..second + LEVEL]);
    }
    let error = on_a_small_stack(|| parse(&endless)).unwrap_err();
    let kind = ErrorKind::Nesting(Nesting::TypeArgs);
    let at = second + MAX_TYPE_ARG_DEPTH * LEVEL;
    assert_eq!(error, Error { at, kind });
}
