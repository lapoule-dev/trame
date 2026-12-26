//! Streams handed to a type that asks where they stand: what is read as if the
//! type had named the structure around it, and what is refused of the rest.

use trame_core::expr::MAX_DEPTH;
use trame_testing::lowering::{described, found, libraries, lowered, made, refused};
use trame_testing::tables::table;
use trame_testing::threads::in_time;

const MOVING: &str = "expr/place in a stream that is still read, asked from another structure";

#[test]
fn it_is_read_as_if_the_type_had_named_the_structure_around_it() {
    table(
        "
        # Handed => asked of it => the same, as the type names it.
        _io => p.pos => _parent._io.pos => the same plan
        _io => p.eof ? 1 : 0 => _parent._io.eof ? 1 : 0 => the same plan
        _parent._io => p.pos => _parent._parent._io.pos => the same plan
        _root._io => p.pos + p.pos => _root._io.pos + _root._io.pos => the same plan
        near._io => p.pos => _parent._io.pos => the same plan
        holds.near._io => p.pos => _parent._io.pos => the same plan
        ",
        |cells| {
            let plan = |asked: &str| {
                lowered(&described(&format!(
                    "seq: [{{id: m, type: mid}}]
types:
  mid: {{seq: [{{id: near, type: one}}, {{id: holds, type: two}}, {{id: z, type: 'pa({})'}}]}}
  one: {{seq: [{{id: b, type: u1}}]}}
  two: {{seq: [{{id: near, type: one}}]}}
  pa: {{params: [{{id: p, type: io}}], seq: [{{id: v, size: '{asked}'}}]}}",
                    cells[0]
                )))
                .plan
            };
            match plan(cells[1]) == plan(cells[2]) {
                true => "the same plan".into(),
                false => "another plan".into(),
            }
        },
    );
}

#[test]
fn what_is_not_one_stream_around_the_type_is_refused() {
    let types = "sub: {seq: [{id: q, type: u1}]}, pa: {params: [{id: p, type: io}], seq: [{id: v, type: u1, if: p.pos == 3}]}";
    let lines = "
        # Read in the same stream by one, and in bytes of its own by the other.
        {id: z, type: pa(_io), size: 2}, {id: y, type: pa(_io)} => TYPES => t::pa/v: MOVING
        # Two streams, one of which is another structure's.
        {id: l, type: sub, size: 1}, {id: z, type: pa(l._io)}, {id: y, type: pa(_io)} => TYPES => t/y: MOVING
        # That of one element, and of one that may not be there.
        {id: l, type: sub, repeat: expr, repeat-expr: 2}, {id: z, type: 'pa(l[0]._io)'} => TYPES => t/z: MOVING
        {id: l, type: sub, if: a == 1}, {id: z, type: pa(l._io)} => TYPES => t/z: MOVING
        # Handed as one of them and as another.
        {id: z, type: b, size: 3} => b: {seq: [{id: y, type: pa(_io)}, {id: z, type: pa(_root._io)}]}, TYPES => t::b/y: MOVING; t::b/z: MOVING
        # The structure above is another than the one that reads the type.
        {id: z, type: pa(_io), size: 1, parent: _root} => TYPES => t/z: MOVING
        # Asked for by what is read in the type.
        {id: z, type: pa(_io), size: 1} => sub: {seq: [{id: w, type: u1, if: _parent.p.pos == 2}]}, pa: {params: [{id: p, type: io}], seq: [{id: v, type: sub}]} => t/z: MOVING
        # The type hands it to itself.
        {id: z, type: pa(_io)} => pa: {params: [{id: p, type: io}], seq: [{id: v, type: u1}, {id: n, type: pa(p), if: p.pos < 4}]} => t/z: MOVING
        # Named by a field that reads one of two of its type.
        {id: p, type: b, size: 3}, {id: z, type: b, size: 3} => b: {seq: [{id: y, type: pb}]}, pb: {seq: [{id: v, type: u1}, {id: w, type: u1, if: _root.p._io.pos == 1}]} => t::pb/w: MOVING
        # Asked by a type that is read elsewhere as well: in another stream, in
        # bytes of its own, and in a stream that is named.
        {id: p, type: b, size: 3}, {id: z, type: pb} => b: {seq: [{id: y, type: pb}]}, pb: {seq: [{id: v, type: u1}, {id: w, type: u1, if: _root.p._io.pos == 1}]} => t::pb/w: MOVING
        {id: p, type: b, size: 5} => b: {seq: [{id: y, type: pb}, {id: x, type: pb, size: 2}]}, pb: {seq: [{id: v, type: u1}, {id: w, type: u1, if: _root.p._io.pos == 1}]} => t::pb/w: MOVING
        {id: p, type: b, size: 3} => b: {seq: [{id: y, type: pb}], instances: {x: {io: _root._io, pos: 0, type: pb}}}, pb: {seq: [{id: v, type: u1}, {id: w, type: u1, if: _root.p._io.pos == 1}]} => t::pb/w: MOVING
        # In the stream of a structure above, by a field that is read later.
        {id: z, type: pa}, {id: f, type: sub} => sub: {seq: [{id: q, type: u1}]}, pa: {seq: [{id: v, type: u1, if: _root.f._io.pos == 3}]} => t/z: expr/field that is not read yet
        # Looking for that, whichever way it does, leaves enough for the others.
        {id: y, type: b(_io)}, {id: z, type: pa(_io)} => b: {params: [{id: o, type: io}], seq: [{id: v, type: u1}, {type: b(o), if: o.pos == 4}, {type: b(o), if: o.pos == 5}, {type: b(o), if: o.pos == 6}]}, TYPES => t/y: MOVING
        ";
    let lines = lines.replace("MOVING", MOVING).replace("TYPES", types);
    table(&lines, |cells| {
        refused(&described(&format!(
            "seq: [{{id: a, type: u1}}, {}]\ntypes: {{{}}}",
            cells[0], cells[1]
        )))
        .join("; ")
    });
}

#[test]
fn a_type_of_another_description_names_the_structure_around_it() {
    // Its `_root` is not that of what reads it, and the first type of a
    // description has no name for what does.
    let main = |ty: &str| {
        format!(
            "meta: {{id: main, imports: [t]}}\nseq: [{{id: n, type: u1}}, {{id: a, type: '{ty}', size: 2}}]\n"
        )
    };
    let keys = "params: [{id: p, type: io}], seq: [{id: v, type: u1, if: p.pos == 3}]";
    let t = format!("meta: {{id: t}}\ntypes: {{of: {{{keys}}}}}\n");
    let read = |ty: &str, other: &str| made(&libraries(&[&main(ty), other], &[&[1], &[]]));
    let both = read("t::of(_io)", &t).unwrap();
    assert_eq!(found(&both, b"\x09abc"), r#"{"n":9,"a":{"v":97}}"#);
    let refused = [format!("main/a: {MOVING}")];
    assert_eq!(read("t::of(_root._io)", &t).unwrap_err(), refused);
    let first = format!("{{meta: {{id: t}}, {keys}}}");
    assert_eq!(read("t(_io)", &first).unwrap_err(), refused);
}

/// A stream handed on through so many types to one that asks where it stands.
fn handed_on(times: usize) -> String {
    let mut types = String::from(
        "\n  t0: {params: [{id: p, type: io}], seq: [{id: v, type: u1, if: p.pos == 1}]}",
    );
    for at in 1..=times {
        types += &format!(
            "\n  t{at}: {{params: [{{id: p, type: io}}], seq: [{{id: z, type: t{}(p)}}]}}",
            at - 1
        );
    }
    described(&format!(
        "seq: [{{id: z, type: t{times}(_io)}}]\ntypes:{types}"
    ))
}

#[test]
fn it_is_looked_for_through_so_many_types() {
    // One more is for what is asked of it, and two for the condition.
    assert_eq!(refused(&handed_on(MAX_DEPTH - 3)), ["lowered"]);
    let all = refused(&handed_on(MAX_DEPTH - 2));
    assert_eq!(all, [format!("t/z: {MOVING}")]);
}

#[test]
fn it_is_looked_for_among_so_many_fields() {
    // Each type is looked for among all that is read.
    let many = |types: usize| {
        let of = |write: fn(usize) -> String, by: &str| {
            let all: Vec<String> = (0..types).map(write).collect();
            all.join(by)
        };
        described(&format!(
            "seq: [{}]\ntypes:{}",
            of(|at| format!("{{id: z{at}, type: t{at}(_io)}}"), ", "),
            of(
                |at| format!(
                    "\n  t{at}: {{params: [{{id: p, type: io}}], seq: [{{id: v, type: u1, if: p.pos == 1}}]}}"
                ),
                "",
            )
        ))
    };
    assert_eq!(refused(&many(20)), ["lowered"]);
    let source = many(400);
    let all = in_time(move || refused(&source));
    assert!(all.iter().all(|one| one.ends_with(MOVING)), "{all:?}");
}
