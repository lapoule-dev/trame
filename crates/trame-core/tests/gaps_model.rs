//! The stored form of text at its bound, where no test looked: what is
//! written of a text that is one level too deep, and where it is refused.

use std::thread;

use trame_core::model::store::{Error, ErrorKind, MAX_TEXT_DEPTH, Nesting, parse, to_bytes};
use trame_core::model::{Attr, Library, Text, Type, What};
use trame_core::plan::ByteSet;

/// The stored form of a structure with one field.
fn stored(what: What) -> Vec<u8> {
    to_bytes(&Library::alone(Type {
        id: "t".into(),
        seq: vec![Attr::new(what)],
        ..Type::default()
    }))
}

/// `depth` texts inside one another, each reading ahead what the next is,
/// around this.
fn ahead(depth: usize, last: What) -> What {
    (0..depth).fold(last, |what, _| What::Text(Text::Ahead(Box::new(what))))
}

fn magic(bytes: &[u8]) -> What {
    What::Magic(bytes.to_vec())
}

/// Runs on far less stack than a call for each level would take.
fn on_a_small_stack<T: Send>(run: impl FnOnce() -> T + Send) -> T {
    thread::scope(|scope| {
        let thread = thread::Builder::new().stack_size(256 * 1024);
        thread.spawn_scoped(scope, run).unwrap().join().unwrap()
    })
}

/// Where the first text of a stored structure starts, and the bytes of one
/// level that reads ahead: the tag of a text, then that of reading ahead.
fn first_text() -> (usize, [u8; 2]) {
    let bytes = stored(ahead(1, What::Bytes));
    // No byte before the field is the tag of a text.
    let start = bytes.iter().position(|&byte| byte == 8).expect("a text");
    assert_eq!(bytes[start..start + 3], [8, 2, 1]);
    (start, [8, 2])
}

#[test]
fn text_one_level_past_its_bound_is_left_at_its_tag() {
    // At the bound, what the deepest text holds is written.
    let deepest = |last: &[u8]| stored(ahead(MAX_TEXT_DEPTH, magic(last)));
    assert_ne!(deepest(b"x"), deepest(b"y"));
    assert!(parse(&deepest(b"x")).is_ok());
    // One level past it, a text is its tag and no more, whatever kind of
    // text it is and whatever it holds.
    let past = |last: Text| stored(ahead(MAX_TEXT_DEPTH, What::Text(last)));
    let written = past(Text::Ahead(Box::new(magic(b"x"))));
    for other in [
        Text::Ahead(Box::new(magic(b"y"))),
        Text::Not(Box::new(magic(b"x"))),
        Text::Choice(vec![Attr::new(magic(b"x")), Attr::new(What::Bytes)]),
        Text::Run {
            set: ByteSet::of(b"x"),
            min: 1,
            max: Some(2),
        },
    ] {
        assert_eq!(past(other.clone()), written, "{other:?}");
    }
    // That tag is where the level before it ends: it takes the place of
    // what that level holds, one byte for one byte.
    let (start, level) = first_text();
    let tag = start + MAX_TEXT_DEPTH * level.len();
    let around = stored(ahead(MAX_TEXT_DEPTH, What::Bytes));
    assert_eq!(written.len(), around.len());
    assert_eq!((written[tag], around[tag]), (8, 1));
    assert_eq!(written[..tag], around[..tag]);
    assert_eq!(written[tag + 1..], around[tag + 1..]);
}

/// Bytes that say they nest without end are refused at the bound, on a
/// small stack: at the tag of the text that is one level too deep.
#[test]
fn the_reader_refuses_text_past_its_bound_at_its_tag() {
    let (start, level) = first_text();
    let mut endless = stored(ahead(1, What::Bytes))[..start].to_vec();
    for _ in 0..50_000 {
        endless.extend_from_slice(&level);
    }
    let error = on_a_small_stack(|| parse(&endless)).unwrap_err();
    let kind = ErrorKind::Nesting(Nesting::Texts);
    let at = start + MAX_TEXT_DEPTH * level.len();
    assert_eq!(error, Error { at, kind });
    // A structure built too deep is written as far, and refused there too.
    for depth in [MAX_TEXT_DEPTH + 1, 2_000] {
        let bytes = stored(ahead(depth, What::Bytes));
        assert_eq!(bytes[at], 8, "{depth}");
        let kind = ErrorKind::Nesting(Nesting::Texts);
        assert_eq!(parse(&bytes), Err(Error { at, kind }), "{depth}");
    }
}
