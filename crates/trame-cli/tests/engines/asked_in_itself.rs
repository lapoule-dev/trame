//! An instance of the first type that is asked for by a structure read in
//! it, once everything is read, where a second instance reads the same type:
//! the data in the tables is what the reader that Kaitai's compiler writes
//! gives for the same bytes.

use trame_testing::agreement::{hex, json};
use trame_testing::engines::parsers;
use trame_testing::tables::table;

/// `i` of the structure `l` that is in `m`, and of the one that is in `m2`.
#[test]
fn an_instance_is_whole_for_what_is_read_in_it_once_everything_is() {
    let source = "
meta: {id: t}
seq: [{id: z, type: u1}]
types:
  p: {seq: [{id: a, type: u1}, {id: l, type: r}, {id: g, type: c, size: 2}]}
  c: {seq: [{id: v, size-eos: true}]}
  r: {seq: [{id: h, type: u1}], instances: {$}}
instances: {$}
";
    let both = "m: {pos: 4, type: p}, m2: {pos: 3, type: p}";
    let turned = "m2: {pos: 3, type: p}, m: {pos: 4, type: p}";
    table(
        r#"
        # In the stream of a part of it, and by what it gives.
        i: {io: _root.m.g._io, pos: 0, size: 1} => "i":"63" and "i":"63"
        i: {pos: _root.m.g._io.size, size: 1} => "i":"78" and "i":"78"
        i: {pos: _root.m.g._io.pos, size: 1} => "i":"78" and "i":"78"
        i: {pos: _root.m.g.v.length, type: u1} => "i":120 and "i":120
        i: {pos: _root.m.a, size: 1} => "i":"62" and "i":"62"
        i: {pos: _root.m2.l.h, type: u1} => "i":98 and "i":98
        i: {pos: 0, type: u1, if: _root.m.a == 5} => "i":122 and "i":122
        i: {value: _root.m.g.v.size} => "i":2 and "i":2
        # By an instance of the same structure, and by a size that it has.
        i: {pos: _root.m.l.j, type: u1}, j: {value: h & 3} => "i":120,"j":2 and "i":120,"j":1
        i: {pos: _root.m.l._sizeof, type: u1} => "i":121 and "i":121
        # One that asks for itself: Kaitai never ends.
        i: {pos: _root.m.l.i + 1, type: u1} => and
        "#,
        |cells| {
            let found = |instances: &str| {
                let source = source
                    .replacen('$', cells[0], 1)
                    .replacen('$', instances, 1);
                let data = json(&parsers(&source), &hex("7a797877056263640102")).unwrap();
                [r#""h":98"#, r#""h":5"#].map(|h| {
                    let (_, rest) = data.split_once(h).unwrap();
                    let (given, _) = rest.split_once('}').unwrap();
                    given.trim_start_matches(',').to_string()
                })
            };
            assert_eq!(found(turned), found(both), "{}", cells[0]);
            found(both).join(" and ").trim().to_string()
        },
    );
}
