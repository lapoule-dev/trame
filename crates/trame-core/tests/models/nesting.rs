//! The bounds on how deep a field may nest, in the stored form and in the
//! hash: texts in texts, and types given to composites. Within a bound all
//! is written where it stands. Past it, what is stored is left at its tag
//! and refused there, and what is hashed is whole all the same.

use trame_core::hash::Hash;
use trame_core::model::check::{Wrong, faults};
use trame_core::model::store::{
    Error, ErrorKind, MAX_TEXT_DEPTH, MAX_TYPE_ARG_DEPTH, Nesting, parse, to_bytes,
};
use trame_core::model::tree::Tree;
use trame_core::model::{Attr, Library, Switch, Text, What};
use trame_core::plan::ByteSet;
use trame_testing::model::{expr, number, ty};
use trame_testing::threads::on_a_stack_of;

use crate::kept;

/// A structure whose fields hold these.
fn holding(fields: Vec<What>) -> Library {
    Library::alone(ty("t", fields.into_iter().map(Attr::new).collect()))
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

fn choice(of: Vec<What>) -> What {
    What::Text(Text::Choice(of.into_iter().map(Attr::new).collect()))
}

fn switch(what: What) -> What {
    let cases = vec![(None, what)];
    What::Switch(Switch {
        on: expr("n"),
        cases,
    })
}

/// Composites given to one another in every place, as many as `depth`,
/// around this.
pub fn given_deep(depth: usize, last: What) -> What {
    (0..depth).fold(last, |what, at| match at % 3 {
        0 => given(vec![what]),
        1 => given(vec![what, number("u1")]),
        _ => given(vec![number("u1"), what]),
    })
}

/// One way to nest.
struct Way {
    /// Something in one more level.
    inside: fn(What) -> What,
    /// So many levels, in every way that there is to be inside one.
    mix: fn(usize, What) -> What,
    /// The bytes of one level, before what is inside: the first is its tag.
    level: Vec<u8>,
    bound: usize,
    kind: Nesting,
    said: &'static str,
    /// Levels that differ in all but their tag.
    others: Vec<What>,
}

impl Way {
    fn nest(&self, depth: usize, last: What) -> What {
        (0..depth).fold(last, |what, _| (self.inside)(what))
    }
}

fn ways() -> [Way; 2] {
    let u1 = || number("u1");
    let ahead = |what| What::Text(Text::Ahead(Box::new(what)));
    let run = What::Text(Text::Run {
        set: ByteSet::of(b"x"),
        min: 1,
        max: Some(2),
    });
    let use_of = |hash: &[u8], args: &[&str]| What::Composite {
        hash: Hash::of(hash),
        args: args.iter().map(|arg| expr(arg)).collect(),
        types: vec![number("u1")],
    };
    let no_words = [0; 8];
    let one = 1_u64.to_le_bytes();
    let texts = Way {
        inside: ahead,
        mix: |depth, last| {
            (0..depth).fold(last, |what, at| match at % 4 {
                0 => What::Text(Text::Ahead(Box::new(what))),
                1 => What::Text(Text::Not(Box::new(what))),
                2 => choice(vec![number("u4le"), what, number("u4le")]),
                _ => choice(vec![switch(what)]),
            })
        },
        level: vec![8, 2],
        bound: MAX_TEXT_DEPTH,
        kind: Nesting::Texts,
        said: "text nested more than 32 deep in one field, at byte ",
        others: vec![
            ahead(u1()),
            ahead(number("s1")),
            What::Text(Text::Not(Box::new(u1()))),
            choice(vec![u1(), What::Bytes]),
            run,
        ],
    };
    let types = Way {
        inside: |what| given(vec![what]),
        mix: given_deep,
        level: [&[10][..], composite().bytes(), &no_words, &one].concat(),
        bound: MAX_TYPE_ARG_DEPTH,
        kind: Nesting::TypeArgs,
        said: "types given to composites nested more than 32 deep in one field, at byte ",
        others: vec![
            given(vec![u1()]),
            given(vec![number("s1")]),
            given(vec![u1(), u1()]),
            given(vec![given(vec![u1()])]),
            use_of(b"b", &[]),
            use_of(b"a", &["1"]),
        ],
    };
    [texts, types]
}

/// Runs on far less stack than a call for each level would take.
fn on_a_small_stack<T: Send>(work: impl FnOnce() -> T + Send) -> T {
    on_a_stack_of(256 << 10, work)
}

/// Where the first of these levels starts, from a place on.
fn first(way: &Way, bytes: &[u8], from: usize) -> usize {
    let start = bytes[from..].iter().position(|byte| *byte == way.level[0]);
    from + start.expect("a level")
}

/// The version line ends with a byte that could be a tag.
const LINE: usize = b"trame model 5\n".len();

#[test]
fn a_field_is_stored_to_the_bound_and_left_at_its_tag_past_it() {
    let stored = |what: What| to_bytes(&holding(vec![what]));
    for way in ways() {
        let bound = way.bound;
        // At the bound, what the deepest level holds is written. The bound
        // is on one field: the next one starts again.
        for last in [number("u1"), number("s1"), given(vec![])] {
            kept(&holding(vec![(way.mix)(bound, last.clone()); 2]));
            kept(&holding(vec![way.nest(bound, last); 2]));
        }
        // One level past it, a level is its tag and no more, whatever it
        // says. That tag takes the place of what the level before holds,
        // one byte for one byte, and is where it is refused.
        let around = stored(way.nest(bound, What::Bytes));
        let at = first(&way, &around, LINE) + bound * way.level.len();
        assert_eq!(around[at], 1);
        let mut written = around;
        written[at] = way.level[0];
        let error = Error {
            at,
            kind: ErrorKind::Nesting(way.kind),
        };
        for other in &way.others {
            assert_eq!(stored(way.nest(bound, other.clone())), written, "{other:?}");
        }
        assert_eq!(parse(&written), Err(error.clone()));
        assert_eq!(error.to_string(), format!("{}{at}", way.said));
        // A structure built far too deep is written as far.
        let deep = holding(vec![way.nest(2_000, number("u1"))]);
        assert_eq!(on_a_small_stack(|| to_bytes(&deep)), written);
        for depth in [bound + 1, 2_000] {
            let deep = stored((way.mix)(depth, number("u1")));
            let error = parse(&deep).unwrap_err();
            assert_eq!(error.kind, ErrorKind::Nesting(way.kind), "{depth}");
        }
    }
}

/// Bytes that say they nest without end are refused at the bound, on a
/// small stack: in the first field, and in one after a field that went to
/// the bound.
#[test]
fn the_reader_stops_at_the_bound_of_each_field() {
    for way in ways() {
        let (bound, long) = (way.bound, way.level.len());
        let one = || way.nest(1, What::Bytes);
        let alone = to_bytes(&holding(vec![one()]));
        let second = to_bytes(&holding(vec![way.nest(bound, What::Bytes), one()]));
        let start = first(&way, &alone, LINE);
        assert_eq!(alone[start..start + long], way.level);
        // No byte between what the deepest level holds and the next field
        // is the tag.
        let end = first(&way, &second, LINE) + bound * long;
        let next = first(&way, &second, end);
        for (bytes, start) in [(alone, start), (second, next)] {
            let endless = [bytes[..start].to_vec(), way.level.repeat(50_000)].concat();
            let error = on_a_small_stack(|| parse(&endless)).unwrap_err();
            let kind = ErrorKind::Nesting(way.kind);
            let at = start + bound * long;
            assert_eq!(error, Error { at, kind });
        }
    }
}

#[test]
fn what_is_past_the_bound_is_hashed_whole_without_recursion() {
    for way in ways() {
        let hash = |depth, last: &str| {
            let library = holding(vec![(way.mix)(depth, number(last))]);
            on_a_small_stack(|| library.hash())
        };
        for depth in [way.bound + 1, 100, 2_000] {
            let whole = hash(depth, "u1");
            assert_eq!(hash(depth, "u1"), whole);
            assert_ne!(hash(depth, "s1"), whole, "{depth}");
            assert_ne!(hash(depth + 1, "u1"), whole, "{depth}");
        }
    }
}

/// Texts and types given to composites, each to its bound, one in the
/// other.
#[test]
fn both_bounds_hold_together() {
    let both = |texts: usize, types: usize| {
        let mut what = number("u1");
        for at in 0..texts.max(types) {
            if at < types {
                what = given(vec![what]);
            }
            if at < texts {
                what = choice(vec![switch(what)]);
            }
        }
        holding(vec![what])
    };
    let most = both(MAX_TEXT_DEPTH, MAX_TYPE_ARG_DEPTH);
    kept(&most);
    let deep = |library: &Library| {
        let faults = faults(&Tree::new(library));
        faults.iter().any(|one| one.wrong == Wrong::TooDeep)
    };
    assert!(!deep(&most));
    for (texts, types, nesting) in [
        (MAX_TEXT_DEPTH + 1, MAX_TYPE_ARG_DEPTH, Nesting::Texts),
        (MAX_TEXT_DEPTH, MAX_TYPE_ARG_DEPTH + 1, Nesting::TypeArgs),
    ] {
        let library = both(texts, types);
        assert!(deep(&library));
        let error = parse(&to_bytes(&library)).unwrap_err();
        assert_eq!(error.kind, ErrorKind::Nesting(nesting));
        assert_ne!(library.hash(), most.hash());
    }
}

// What is hashed, written by hand.

/// `depth` uses, each given the next, around this.
fn nest(depth: usize, last: What) -> What {
    (0..depth).fold(last, |what, _| given(vec![what]))
}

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
/// there are, each is read, and what it is given is hashed where it stands.
#[test]
fn the_uses_inside_one_another_count_and_not_those_before() {
    const MANY: usize = MAX_TYPE_ARG_DEPTH + 1;
    let (one, hashed) = (given(vec![number("u1")]), in_place(&[number_hashed("u1")]));
    let deepest = nest_hashed(MAX_TYPE_ARG_DEPTH, number_hashed("u1"));
    let side_by_side = vec![one; MANY];
    for (fields, expected) in [
        (side_by_side.clone(), vec![hashed.clone(); MANY]),
        (
            vec![given(side_by_side)],
            vec![in_place(&vec![hashed; MANY])],
        ),
        (
            vec![nest(MAX_TYPE_ARG_DEPTH, number("u1")); 2],
            vec![deepest; 2],
        ),
    ] {
        let library = holding(fields);
        kept(&library);
        assert_eq!(library.hash(), hash_of(&expected, &[]));
    }
}
