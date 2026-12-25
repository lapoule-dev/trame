//! Instances with no position whose `io` names the stream of a structure
//! above, when that may not be the one of their type: they are left unread.
//! Those that are read are held against Kaitai in the tests of the engines.

use trame_core::lower::lower;
use trame_testing::lowering::{libraries, lowered, refused, unreads};

const TAKES: &str = "t::p/w <- t::p/w: instance/with no position";

#[test]
fn a_stream_above_that_may_be_another_is_not_taken_for_its_own() {
    let w = |io: &str| {
        format!("p: {{seq: [{{id: a, type: u1}}], instances: {{w: {{io: {io}, type: u1}}}}}}")
    };
    let (first, holder) = (w("_root._io"), w("_parent._io"));
    let (cast, inside) = (
        w("_root.as<t>._io"),
        w("a._io").replace("a, type: u1", "a, size: 2, type: r"),
    );
    let h = "h: {seq: [{id: x, type: p}]}";
    let above = "h: {seq: [{id: x, type: p, parent: _root}]}";
    let x = "h: {instances: {x: {pos: 5, io: _root._io, type: p}}}";
    unreads(
        "{meta: {id: t}, seq: [{id: a, type: u1}, $}",
        &format!(
            "
        # Bytes of its own, or those of what is around it.
        {{id: x, type: p, size: 2}}], types: {{{first}}} => {TAKES}
        {{id: x, type: p, size: 2}}], types: {{{holder}}} => {TAKES}
        {{id: g, type: h, size: 4}}], types: {{{h}, {first}}} => {TAKES}
        # One of those that read it does.
        {{id: x, type: p}}, {{id: y, type: p, size: 2}}], types: {{{first}}} => {TAKES}
        {{id: x, type: p}}, {{id: y, type: p, size: 2}}], types: {{{holder}}} => {TAKES}
        # The one that is said to hold it is not the one that reads it.
        {{id: g, type: h, size: 4}}], types: {{{above}, {holder}}} => {TAKES}
        # It is read by an instance that names a stream.
        {{id: g, type: h, size: 4}}], types: {{{x}, {holder}}} => {TAKES}
        # Named in another way, or the stream of something else.
        {{id: x, type: p}}], types: {{{cast}}} => {TAKES}
        {{id: x, type: p}}], types: {{{inside}, r: {{seq: [{{id: b, type: u1}}]}}}} => {TAKES}
        "
        ),
    );
}

#[test]
fn the_first_type_of_another_description_has_a_stream_of_its_own() {
    // `_root` is that of the description that a type is written in.
    let first = "{meta: {id: t, imports: [other]}, seq: [{id: a, type: u1}, {id: x, type: other, size: 2}]}";
    let other = "{meta: {id: other}, seq: [{id: b, type: p}], types: {p: {instances: {w: {io: _root._io, type: u1}}}}}";
    let left = |first: &str| {
        let both = lower(&libraries(&[first, other], &[&[1], &[]])).unwrap();
        both.unread
    };
    assert_eq!(left(first), Vec::<String>::new());
    assert_eq!(left(&first.replace(", size: 2", "")), Vec::<String>::new());
    // One that is read again in itself hands on the first of all.
    let again = "{meta: {id: t}, seq: [{id: a, type: u1}, {id: x, type: t, size: 4, if: a == 1}, {id: b, type: p}], types: {p: {instances: {w: {io: _root._io, type: u1}}}}}";
    assert_eq!(lowered(again).unread, ["t::p/w"]);
    let asked = again.replace("p: {", "p: {seq: [{id: c, type: u1, if: w == 3}], ");
    assert_eq!(refused(&asked), ["t::p/w: instance/with no position"]);
}

#[test]
fn a_type_that_another_description_reads_is_not_in_the_stream_of_its_first() {
    let first =
        "{meta: {id: t, imports: [other]}, seq: [{id: a, type: u1}, {id: x, type: 'other::p'}]}";
    let other = "{meta: {id: other}, seq: [{id: b, type: u1}], types: {p: {seq: [{id: c, type: u1}], instances: {w: {io: _root._io, type: u1}}}}}";
    let both = lower(&libraries(&[first, other], &[&[1], &[]])).unwrap();
    assert_eq!(both.unread, ["other::p/w"]);
}
