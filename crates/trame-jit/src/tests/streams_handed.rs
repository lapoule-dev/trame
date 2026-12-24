//! A stream that a function is handed: a record of the run that says where
//! it starts, how many bytes it has and where it stands. Both engines hand
//! the same, and match nothing where there is none.

use super::handed::{given, handing, held, same};
use super::*;
use trame_core::plan::Each;

const STREAM: (u8, Each) = (0, Each::Stream);

/// A record of a stream, whose address is in the first slot.
fn stream(start: impl Into<Num>, size: impl Into<Num>, pos: impl Into<Num>) -> Op {
    let start = start.into();
    seq([set(0, start), record(0, (size.into(), pos.into()), 1)])
}

#[test]
fn both_engines_hand_a_stream() {
    let one_of = |body: [Op; 2]| one(5, seq([seq(body), skip(Num::Left)]));
    let handed = |body: Op| one_of([body, handing([held(STREAM, slot(0), 0)])]);
    // All of the file, a part of it, and one with no byte. The second
    // number says nothing.
    let whole = handed(stream(0, 3, 1));
    assert_eq!(
        given(&whole, b"abc"),
        "[Stream { bytes: [97, 98, 99], pos: 1 }]"
    );
    let part = [
        stream(1, 1, 1),
        handing([held(STREAM, slot(0), -7), held(STREAM, slot(0), 9)]),
    ];
    assert_eq!(
        given(&one_of(part), b"abc"),
        "[Stream { bytes: [98], pos: 1 }, Stream { bytes: [98], pos: 1 }]"
    );
    let none = handed(stream(3, 0, 0));
    assert_eq!(given(&none, b"abc"), "[Stream { bytes: [], pos: 0 }]");
    // Bytes that the run made, and a list of two streams.
    let made = make([decimal(-12)], [], 0, 1);
    let list = seq([
        made,
        set(2, slot(0)),
        stream(slot(2), 3, 2),
        set(3, slot(0)),
        stream(0, 1, 0),
        set(4, slot(0)),
        set(0, 0),
        record(0, (slot(3), num(0)), 1),
        record(0, (slot(4), num(0)), 1),
    ]);
    let plan = one_of([list, handing([held((1, Each::Stream), slot(0), 2)])]);
    assert_eq!(
        given(&plan, b"abc"),
        "[List([Stream { bytes: [45, 49, 50], pos: 2 }, Stream { bytes: [97], pos: 0 }])]"
    );
}

#[test]
fn a_stream_that_is_not_in_the_run_is_no_match() {
    let handed = |body: Op, at: Num| {
        let plan = seq([body, handing([held(STREAM, at, 0)]), skip(Num::Left)]);
        same(&one(2, plan), b"abc")
    };
    // Its bytes are not all there.
    for (start, size) in [
        (-1, 0),
        (0, 4),
        (3, 1),
        (1, -1),
        (i64::MAX, 1),
        (0, i64::MIN),
    ] {
        assert_eq!(
            handed(stream(start, size, 0), slot(0)),
            None,
            "{start} {size}"
        );
    }
    // Neither is the record: a byte before it, after it, or nowhere.
    let at = |by: i64| handed(stream(0, 3, 0), slot(0) + by);
    assert!(at(0).is_some());
    for by in [-1, 1, 24, i64::MIN] {
        assert_eq!(at(by), None, "{by}");
    }
}
