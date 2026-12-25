//! Instances that say where a stream stands, and that nothing asks for where
//! the sequences are read: Kaitai works them out once everything is read, as
//! whoever writes the data asks for them. The values are those of its reader
//! in Python.

use trame_testing::engines::read;
use trame_testing::tables::{bytes, table};

/// Descriptions with their bytes, and what every engine reads.
#[track_caller]
fn reads(lines: &str) {
    table(lines, |cells| {
        read(
            &format!("{{meta: {{id: t}}, {}}}", cells[0]),
            &bytes(cells[1]),
        )
    });
}

#[test]
fn what_nothing_asks_for_stands_where_the_stream_does_at_last() {
    // The place is that of the end of the stream's own structure, whichever structure has the instance.
    reads(
        r#"
        seq: [{id: a, type: p}, {id: b, type: u1}], types: {p: {seq: [{id: q, type: u1}], instances: {i: {pos: _io.pos, type: u1}}}} => 05 06 07 08 09 => {"a":{"q":5,"i":7},"b":6}
        seq: [{id: a, type: p}, {id: b, type: u1}], types: {p: {seq: [{id: q, type: u1}], instances: {i: {pos: _io.size - _io.pos, type: u1}}}} => 05 06 07 08 09 => {"a":{"q":5,"i":8},"b":6}
        seq: [{id: a, type: p}, {id: b, type: u1}], types: {p: {seq: [{id: q, type: u1}], instances: {i: {pos: 0, type: u1, if: _io.eof}, j: {pos: 1, type: u1, if: not _io.eof}}}} => 05 06 => {"a":{"q":5,"i":5},"b":6}
        seq: [{id: a, type: p}, {id: b, type: u1}], types: {p: {seq: [{id: q, type: u1}], instances: {i: {pos: 0, type: u1, if: _io.eof}, j: {pos: 1, type: u1, if: not _io.eof}}}} => 05 06 07 => {"a":{"q":5,"j":6},"b":6}
        seq: [{id: a, type: p}, {id: b, type: b3}], types: {p: {seq: [{id: q, type: u1}], instances: {i: {pos: 0, type: u1, if: _io.eof}, j: {pos: _io.pos - 1, type: u1, if: not _io.eof}}}} => 05 06 => {"a":{"q":5,"j":6},"b":0}
        seq: [{id: a, type: p, repeat: expr, repeat-expr: 3}, {id: b, type: u1}], types: {p: {seq: [{id: q, type: u1}], instances: {i: {pos: _io.pos - q, type: u1}}}} => 01 02 03 04 => {"a":[{"q":1,"i":4},{"q":2,"i":3},{"q":3,"i":2}],"b":4}
        seq: [{id: a, type: r}, {id: b, type: u1}], types: {p: {seq: [{id: q, type: u1}], instances: {i: {pos: _io.pos, type: u1}}}, r: {seq: [{id: c, type: p}, {id: d, type: u1}]}} => 05 06 07 08 09 => {"a":{"c":{"q":5,"i":8},"d":6},"b":7}
        seq: [{id: a, type: r, size: 3}, {id: b, type: u1}], types: {p: {seq: [{id: q, type: u1}], instances: {i: {pos: _io.pos, type: u1}}}, r: {seq: [{id: c, type: p}, {id: d, type: u1}]}} => 05 06 07 08 09 => {"a":{"c":{"q":5,"i":7},"d":6},"b":8}
        seq: [{id: a, type: r, size: 4}, {id: b, type: p, size: 2}, {id: c, type: r}, {id: d, type: p}, {id: e, type: u1}], types: {p: {seq: [{id: q, type: u1}], instances: {i: {pos: _io.pos, type: u1}}}, r: {seq: [{id: c, type: p}, {id: d, type: u1}]}} => 00 01 02 03 04 05 06 07 08 09 0a 0b 0c => {"a":{"c":{"q":0,"i":2},"d":1},"b":{"q":4,"i":5},"c":{"c":{"q":6,"i":10},"d":7},"d":{"q":8,"i":10},"e":9}
        "#,
    );
}

#[test]
fn so_it_does_for_what_an_instance_reads() {
    // An instance puts its stream back once it is read.
    reads(
        r#"
        seq: [{id: b, type: u1}], instances: {a: {pos: 3, type: p}}, types: {p: {seq: [{id: q, type: u1}], instances: {i: {pos: _io.pos, type: u1}}}} => 05 06 07 08 09 => {"b":5,"a":{"q":8,"i":6}}
        seq: [{id: b, type: r}, {id: c, type: u1}], types: {p: {seq: [{id: q, type: u1}], instances: {i: {pos: _io.pos, type: u1}}}, r: {seq: [{id: b, type: u1}], instances: {a: {pos: 3, type: p}}}} => 05 06 07 08 09 => {"b":{"b":5,"a":{"q":8,"i":7}},"c":6}
        seq: [{id: x, type: far, size: 3}, {id: b, type: u1}], instances: {a: {io: x._io, pos: 1, type: p}}, types: {p: {seq: [{id: q, type: u1}], instances: {i: {pos: _io.pos, type: u1}}}, far: {seq: [{id: q, type: u1}]}} => 05 06 07 08 09 => {"x":{"q":5},"b":8,"a":{"q":6,"i":6}}
        seq: [{id: x, type: r}, {id: b, type: u1}], types: {p: {seq: [{id: q, type: u1}], instances: {i: {pos: _io.pos, type: u1}}}, r: {seq: [{id: q, type: u1}], instances: {a: {io: _root._io, pos: 1, type: p}}}} => 05 06 07 08 09 => {"x":{"q":5,"a":{"q":6,"i":7}},"b":6}
        seq: [{id: x, type: far, size: 3}, {id: a, type: p}, {id: b, type: u1}], types: {far: {seq: [{id: q, type: u1}]}, p: {seq: [{id: q, type: u1}], instances: {i: {io: _root.x._io, pos: 0, size: '_io.pos == 5 ? 1 : 2'}}}} => 05 06 07 08 09 => {"x":{"q":5},"a":{"q":8,"i":"05"},"b":9}
        seq: [{id: a, type: p}], types: {p: {seq: [{id: q, type: u1}], instances: {k: {pos: 0, type: s}, w: {type: u1}}}, s: {seq: [{id: q, type: u1}], instances: {i: {pos: _io.pos, type: u1}}}} => 05 06 07 08 09 => {"a":{"q":5,"k":{"q":5,"i":6},"w":6}}
        "#,
    );
}

#[test]
fn what_is_asked_for_right_after_keeps_the_place_it_had() {
    // The field after a structure asks first, and what others of its type have is where the stream stands at last.
    reads(
        r#"
        seq: [{id: a, type: p}, {id: b, type: u1, if: a.i == 6}, {id: c, type: u1}], types: {p: {seq: [{id: q, type: u1}], instances: {i: {pos: _io.pos, type: u1}, j: {pos: _io.pos, type: u1}}}} => 05 06 07 08 09 => {"a":{"q":5,"i":6,"j":8},"b":6,"c":7}
        seq: [{id: a, type: p}, {id: b, type: u1, if: a.j == 6}, {id: c, type: u1}], types: {p: {seq: [{id: q, type: u1}], instances: {i: {pos: _io.pos, type: u1}, j: {pos: i, type: u1}}}} => 05 01 07 08 09 => {"a":{"q":5,"i":1,"j":1},"c":1}
        seq: [{id: a, type: p}, {id: e, type: p}, {id: b, type: u1, if: e.i == 6}, {id: c, type: u1}], types: {p: {seq: [{id: q, type: u1}], instances: {i: {pos: _io.pos, type: u1}}}} => 05 06 07 08 09 => {"a":{"q":5,"i":8},"e":{"q":6,"i":7},"c":7}
        seq: [{id: a, type: p}, {id: b, type: u1, if: a.i == 6}, {id: z, type: u1}], instances: {k: {pos: 2, type: p}}, types: {p: {seq: [{id: q, type: u1}], instances: {i: {pos: _io.pos, type: u1}}}} => 05 06 07 08 09 => {"a":{"q":5,"i":6},"b":6,"z":7,"k":{"q":7,"i":8}}
        seq: [{id: a, type: r}, {id: b, type: u1, if: a.c.i == 7}, {id: c, type: u1}], types: {p: {seq: [{id: q, type: u1}], instances: {i: {pos: _io.pos, type: u1}}}, r: {seq: [{id: d, type: u1}, {id: c, type: p}]}} => 05 06 07 08 09 => {"a":{"d":5,"c":{"q":6,"i":7}},"b":7,"c":8}
        seq: [{id: a, type: p, repeat: until, repeat-until: _.i == 7}, {id: c, type: u1}], types: {p: {seq: [{id: q, type: u1}], instances: {i: {pos: _io.pos, type: u1}}}} => 05 06 07 08 09 => {"a":[{"q":5,"i":6},{"q":6,"i":7}],"c":7}
        seq: [{id: a, type: p, size: 2, repeat: expr, repeat-expr: 2}, {id: b, type: u1, if: 'a[1].i == 8'}, {id: c, type: p}, {id: d, type: u1}], types: {p: {seq: [{id: q, type: u1}], instances: {i: {pos: _io.pos, type: u1}}}} => 05 06 07 08 09 0a 01 => {"a":[{"q":5,"i":6},{"q":7,"i":8}],"b":9,"c":{"q":10},"d":1}
        "#,
    );
}

#[test]
fn the_stream_of_a_structure_above_goes_on_too() {
    // It is past the bytes of the structure that asks when that ends, and further on at last.
    reads(
        r#"
        seq: [{id: a, type: p, size: 2}, {id: b, type: u1}], types: {p: {seq: [{id: q, type: u1}], instances: {i: {io: _root._io, pos: _root._io.pos, type: u1}}}} => 05 06 07 08 09 => {"a":{"q":5,"i":8},"b":7}
        seq: [{id: a, type: p, size: 2}, {id: b, type: u1}], types: {p: {seq: [{id: q, type: u1}], instances: {i: {pos: 0, type: u1, if: _parent._io.eof}}}} => 05 06 07 => {"a":{"q":5,"i":5},"b":7}
        seq: [{id: a, type: p, size: 2}, {id: b, type: u1, if: a.i == 7}, {id: c, type: u1}], types: {p: {seq: [{id: q, type: u1}], instances: {i: {io: _root._io, pos: _root._io.pos, type: u1}}}} => 05 06 07 08 09 => {"a":{"q":5,"i":7},"b":7,"c":8}
        seq: [{id: a, type: p, size: 1}, {id: e, type: p, size: 1}, {id: b, type: u1, if: e.i == 7}, {id: c, type: u1}], types: {p: {seq: [{id: q, type: u1}], instances: {i: {io: _root._io, pos: _root._io.pos, type: u1}}}} => 05 06 07 08 09 => {"a":{"q":5,"i":9},"e":{"q":6,"i":7},"b":7,"c":8}
        seq: [{id: a, type: r, size: 3}, {id: b, type: u1, if: a.c.i == 8}, {id: c, type: u1}], types: {p: {seq: [{id: q, type: u1}], instances: {i: {io: _root._io, pos: _root._io.pos, type: u1}}}, r: {seq: [{id: c, type: p, size: 1}, {id: d, type: u1}]}} => 05 06 07 08 09 => {"a":{"c":{"q":5,"i":8},"d":6},"b":8,"c":9}
        seq: [{id: a, type: r, size: 3}, {id: c, type: u1}], types: {p: {seq: [{id: q, type: u1}], instances: {i: {io: _root._io, pos: _root._io.pos, type: u1}}}, r: {seq: [{id: c, type: p, size: 1}, {id: d, type: u1, if: c.i == 8}]}} => 05 06 07 08 09 => {"a":{"c":{"q":5,"i":8},"d":6},"c":8}
        seq: [{id: b, type: u1}], instances: {a: {pos: 3, type: p, size: 2}}, types: {p: {seq: [{id: q, type: u1}], instances: {i: {io: _root._io, pos: _root._io.pos, type: u1}}}} => 05 06 07 08 09 => {"b":5,"a":{"q":8,"i":6}}
        seq: [{id: a, type: p, size: 2, repeat: until, repeat-until: _.i == 9}, {id: b, type: u1}], types: {p: {seq: [{id: q, type: u1}], instances: {i: {io: _root._io, pos: _root._io.pos, type: u1}}}} => 05 06 07 08 09 08 07 => {"a":[{"q":5,"i":7},{"q":7,"i":9}],"b":9}
        seq: [{id: b, type: u1}, {id: a, type: p, size: 2}], types: {p: {seq: [{id: q, type: u1}], instances: {i: {io: _root._io, pos: _root._io.pos, type: u1}}}} => 05 06 07 08 09 => {"b":5,"a":{"q":6,"i":8}}
        "#,
    );
}

#[test]
fn what_is_not_known_when_a_structure_ends_is_refused() {
    let types = |place: &str| {
        format!(
            "types: {{p: {{seq: [{{id: q, type: u1}}], instances: {{i: {{pos: {place}, type: u1}}}}}}}}"
        )
    };
    let elsewhere = "instance/that depends on where the stream is, asked for from another structure once it moved";
    for (seq, place, at) in [
        // Whether the field asks is only known once the structure is read.
        (
            "{id: a, type: p}, {id: b, type: u1, if: a.q == 1 and a.i == 6}, {id: c, type: u1}",
            "_io.pos",
            "t::p/i",
        ),
        // What asks comes later, and not at last.
        (
            "{id: a, type: p}, {id: b, type: u1}, {id: c, type: u1, if: a.i == 7}",
            "_io.pos",
            "t/c",
        ),
        // Which element is the last one is not known.
        (
            "{id: a, type: p, size: 1, repeat: expr, repeat-expr: 2}, {id: c, type: u1, if: 'a[0].i == 5'}",
            "_root._io.pos - 2",
            "t/c",
        ),
        (
            "{id: a, type: p, size: 1}, {id: b, type: u1}, {id: c, type: u1, if: a.i == 5}",
            "_root._io.pos - 2",
            "t/c",
        ),
    ] {
        let source = format!("{{meta: {{id: t}}, seq: [{seq}], {}}}", types(place));
        let told = read(&source, &bytes("05 06 07 08 09"));
        assert!(
            told.contains(&format!("{at}: {elsewhere}")),
            "{seq}: {told}"
        );
        assert_eq!(told.matches(elsewhere).count(), 1, "{seq}: {told}");
    }
}
