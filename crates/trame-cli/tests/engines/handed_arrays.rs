//! An element of an array that a type is handed, at a place that only that
//! type works out: by every engine. The data in the tables is what the
//! reader that Kaitai's compiler writes gives.

use trame_core::lower::MAX_COPIES;
use trame_core::plan::run_bounded;
use trame_testing::drawn::{Choices, drawn};
use trame_testing::engines::{agreed, parsers, read};
use trame_testing::lowering::{lowered, refused, refuses};
use trame_testing::tables::{bytes, table};

/// Holds what every engine reads: `what is read; what it is handed as; what
/// is asked => bytes => data`, these three standing for `READ`, `HANDED` and
/// `$` in the description.
#[track_caller]
fn hands(source: &str, lines: &str) {
    table(lines, |cells| match cells {
        [part, input] => {
            let parts: Vec<&str> = part.split("; ").collect();
            let [array, handed, asked] = parts[..] else {
                panic!("three parts: {part}");
            };
            let source = source.replace("READ", array).replace("HANDED", handed);
            read(&source.replace('$', asked), &bytes(input))
        }
        _ => panic!("so many cells: {cells:?}"),
    });
}

/// Holds what every engine reads: `part => bytes => data`, the part being
/// what stands for `$` in the description.
#[track_caller]
fn reads(source: &str, lines: &str) {
    table(lines, |cells| match cells {
        [part, input] => read(&source.replace('$', part), &bytes(input)),
        _ => panic!("so many cells: {cells:?}"),
    });
}

#[test]
fn an_element_of_any_sort_is_found_at_a_place_that_the_type_reads() {
    hands(
        "
meta: {id: t, encoding: ASCII}
seq: [{id: n, type: u1}, {id: x, READ, repeat: expr, repeat-expr: n}, {id: z, type: pa(x)}]
types:
  pa: {params: [{id: p, type: 'HANDED[]'}], seq: [{id: a, type: u1}, {id: v, type: u1, if: '$'}]}
  h: {seq: [{id: b, type: u1}, {id: l, type: u1, repeat: expr, repeat-expr: b & 1}], instances: {w: {value: b * 2}, r: {value: '[b, 300]'}}}
  g: {seq: [{id: b, type: u2le}]}
",
        r#"
        # Numbers, with a sign, of 64 bits and of a part of a byte.
        type: u1; u1; p[a] == 2 => 0301020301 05 => {"n":3,"x":[1,2,3],"z":{"a":1,"v":5}}
        => 0301020302 05 => {"n":3,"x":[1,2,3],"z":{"a":2}}
        type: s1; s1; p[a] == -1 => 03ff020300 05 => {"n":3,"x":[-1,2,3],"z":{"a":0,"v":5}}
        type: u8le; u8; p[a] > 5
            => 02 ffffffffffffffff 0100000000000000 00 05 =>
                {"n":2,"x":[18446744073709551615,1],"z":{"a":0,"v":5}}
        => 02 ffffffffffffffff 0100000000000000 01 05 =>
            {"n":2,"x":[18446744073709551615,1],"z":{"a":1}}
        type: f4le; f4; p[a] == 2.0
            => 02 0000803f 00000040 01 05 => {"n":2,"x":[1,2],"z":{"a":1,"v":5}}
        type: b4; b4; p[a] == 6 => 02 56 01 05 => {"n":2,"x":[5,6],"z":{"a":1,"v":5}}
        # Past the end of the array: no match.
        type: u1; u1; p[a] == 2 => 0301020303 05 => no match
        # Bytes and strings.
        type: str, size: 1; str; p[a] == "b"
            => 02 6162 01 05 => {"n":2,"x":["a","b"],"z":{"a":1,"v":5}}
        type: strz; str; p[a].length == 2
            => 02 610062630001 05 => {"n":2,"x":["a","bc"],"z":{"a":1,"v":5}}
        size: 2; bytes; p[a][1] == 100
            => 02 61626364 01 05 => {"n":2,"x":["6162","6364"],"z":{"a":1,"v":5}}
        # What a structure reads, computes and has a list of.
        type: h; h; p[a].b == 2
            => 02 0107 02 01 05 =>
                {"n":2,"x":[{"b":1,"l":[7],"w":2,"r":[1,300]},{"b":2,"l":[],"w":4,"r":[2,300]}],"z":{"a":1,"v":5}}
        type: h; h; p[a].w + a == 5
            => 02 0107 02 01 05 =>
                {"n":2,"x":[{"b":1,"l":[7],"w":2,"r":[1,300]},{"b":2,"l":[],"w":4,"r":[2,300]}],"z":{"a":1,"v":5}}
        type: h; h; p[a].l[0] == 7
            => 02 0107 02 00 05 =>
                {"n":2,"x":[{"b":1,"l":[7],"w":2,"r":[1,300]},{"b":2,"l":[],"w":4,"r":[2,300]}],"z":{"a":0,"v":5}}
        type: h; h; p[a].l[a] == 7
            => 02 0107 02 00 05 =>
                {"n":2,"x":[{"b":1,"l":[7],"w":2,"r":[1,300]},{"b":2,"l":[],"w":4,"r":[2,300]}],"z":{"a":0,"v":5}}
        => 02 0107 02 01 05 => no match
        type: h; h; p[a].l.size == a
            => 02 0107 02 00 05 =>
                {"n":2,"x":[{"b":1,"l":[7],"w":2,"r":[1,300]},{"b":2,"l":[],"w":4,"r":[2,300]}],"z":{"a":0}}
        type: h; h; p[a].r[0] == 2
            => 02 0107 02 01 05 =>
                {"n":2,"x":[{"b":1,"l":[7],"w":2,"r":[1,300]},{"b":2,"l":[],"w":4,"r":[2,300]}],"z":{"a":1,"v":5}}
        type: h; struct; p[a].as<h>.w == 4
            => 02 0107 02 01 05 =>
                {"n":2,"x":[{"b":1,"l":[7],"w":2,"r":[1,300]},{"b":2,"l":[],"w":4,"r":[2,300]}],"z":{"a":1,"v":5}}
        # A place that is itself an element.
        type: u1; u1; p[p[a]] == 3 => 0301020301 05 => {"n":3,"x":[1,2,3],"z":{"a":1,"v":5}}
        "#,
    );
}

/// The array may be any that is handed for the parameter, whoever hands it
/// on and whatever it is read as.
#[test]
fn an_element_is_found_whichever_array_is_handed() {
    reads(
        "
meta: {id: t}
seq:
  - {id: n, type: u1}
  - {id: x, type: u1, repeat: expr, repeat-expr: n}
  - {id: y, type: u1, repeat: until, repeat-until: _ == 0}
  - {id: none, type: u1, repeat: expr, repeat-expr: 3, if: n == 9}
  - {id: z, type: '$'}
instances:
  far: {pos: 1, type: u1, repeat: expr, repeat-expr: n - 1}
  same: {value: x}
types:
  pa: {params: [{id: p, type: 'u1[]'}], seq: [{id: a, type: u1}, {id: v, type: u1, if: 'p[a] == 9'}]}
  pb: {params: [{id: q, type: 'u1[]'}], seq: [{id: s, type: pa(q)}]}
  pc: {seq: [{id: s, type: pa(_root.x)}]}
  pd: {params: [{id: of, type: t}], seq: [{id: a, type: u1}, {id: v, type: u1, if: 'of.y[a] == 9'}]}
  pe: {params: [{id: p, type: 'u1[]'}], seq: [{id: a, type: u1}, {id: s, type: pe(p), if: 'p[a] == 9'}]}
  pf: {params: [{id: p, type: 'u1[]'}], seq: [{id: s, type: pg}]}
  pg: {seq: [{id: a, type: u1}, {id: v, type: u1, if: '_parent.p[a] == 9'}]}
",
        r#"
        pa(x)
            => 03 010903 070900 01 05 =>
                {"n":3,"x":[1,9,3],"y":[7,9,0],"z":{"a":1,"v":5},"far":[1,9],"same":[1,9,3]}
        pa(y)
            => 03 010903 070900 01 05 =>
                {"n":3,"x":[1,9,3],"y":[7,9,0],"z":{"a":1,"v":5},"far":[1,9],"same":[1,9,3]}
        => 03 010903 070900 02 05 =>
            {"n":3,"x":[1,9,3],"y":[7,9,0],"z":{"a":2},"far":[1,9],"same":[1,9,3]}
        pa(far)
            => 03 010903 070900 01 05 =>
                {"n":3,"x":[1,9,3],"y":[7,9,0],"z":{"a":1,"v":5},"far":[1,9],"same":[1,9,3]}
        pa(same)
            => 03 010903 070900 01 05 =>
                {"n":3,"x":[1,9,3],"y":[7,9,0],"z":{"a":1,"v":5},"far":[1,9],"same":[1,9,3]}
        pa(n == 3 ? x : y)
            => 03 010903 070900 01 05 =>
                {"n":3,"x":[1,9,3],"y":[7,9,0],"z":{"a":1,"v":5},"far":[1,9],"same":[1,9,3]}
        => 02 0103 070900 01 05 =>
            {"n":2,"x":[1,3],"y":[7,9,0],"z":{"a":1,"v":5},"far":[1],"same":[1,3]}
        pb(y)
            => 03 010903 070900 01 05 =>
                {"n":3,"x":[1,9,3],"y":[7,9,0],"z":{"s":{"a":1,"v":5}},"far":[1,9],"same":[1,9,3]}
        pc
            => 03 010903 070900 01 05 =>
                {"n":3,"x":[1,9,3],"y":[7,9,0],"z":{"s":{"a":1,"v":5}},"far":[1,9],"same":[1,9,3]}
        pd(_root)
            => 03 010903 070900 01 05 =>
                {"n":3,"x":[1,9,3],"y":[7,9,0],"z":{"a":1,"v":5},"far":[1,9],"same":[1,9,3]}
        pe(x)
            => 03 010903 070900 01 01 00 =>
                {"n":3,"x":[1,9,3],"y":[7,9,0],"z":{"a":1,"s":{"a":1,"s":{"a":0}}},"far":[1,9],"same":[1,9,3]}
        # One that is not read has no element.
        pa(none) => 03 010903 070900 01 05 => no match
        pf(y)
            => 03 010903 070900 01 05 =>
                {"n":3,"x":[1,9,3],"y":[7,9,0],"z":{"s":{"a":1,"v":5}},"far":[1,9],"same":[1,9,3]}
        "#,
    );
}

/// Two arrays that one type is handed, and one of them that another is: what
/// is written down of each is what either asks for.
#[test]
fn arrays_that_are_asked_for_different_things_say_each_in_one_place() {
    reads(
        "
meta: {id: t}
seq: [{id: n, type: u1}, {id: x, type: h, repeat: expr, repeat-expr: n}, {id: y, type: h, repeat: expr, repeat-expr: n}, $]
types:
  h: {seq: [{id: b, type: u1}, {id: c, type: u1}]}
  pb: {params: [{id: p, type: 'h[]'}], seq: [{id: a, type: u1}, {id: v, type: u1, if: 'p[a].b == 3'}]}
  pc: {params: [{id: p, type: 'h[]'}], seq: [{id: a, type: u1}, {id: v, type: u1, if: 'p[a].c == 4'}]}
",
        r#"
        {id: s, type: pb(x)}, {id: t, type: pc(x)}, {id: u, type: pc(y)}
            => 02 01020304 03040506 01 05 01 06 00 07 =>
                {"n":2,"x":[{"b":1,"c":2},{"b":3,"c":4}],"y":[{"b":3,"c":4},{"b":5,"c":6}],"s":{"a":1,"v":5},"t":{"a":1,"v":6},"u":{"a":0,"v":7}}
        => 02 01020304 03040506 00 00 01 07 =>
            {"n":2,"x":[{"b":1,"c":2},{"b":3,"c":4}],"y":[{"b":3,"c":4},{"b":5,"c":6}],"s":{"a":0},"t":{"a":0},"u":{"a":1}}
        {id: s, type: pc(y)}, {id: t, type: pc(x)}, {id: u, type: pb(y)}
            => 02 01020304 03040506 00 05 01 06 00 07 =>
                {"n":2,"x":[{"b":1,"c":2},{"b":3,"c":4}],"y":[{"b":3,"c":4},{"b":5,"c":6}],"s":{"a":0,"v":5},"t":{"a":1,"v":6},"u":{"a":0,"v":7}}
        "#,
    );
}

/// Whoever has a structure asks it for what it is handed.
#[test]
fn an_element_of_what_a_structure_is_handed_is_asked_of_it() {
    reads(
        "
meta: {id: t}
seq: [{id: n, type: u1}, {id: x, type: u1, repeat: expr, repeat-expr: n}, {id: z, type: pa(x)}, {id: k, type: u1}, {id: v, type: u1, if: '$'}]
types: {pa: {params: [{id: p, type: 'u1[]'}], seq: [{id: a, type: u1}]}}
",
        r#"
        z.p[k] == 9 => 03010903 07 01 05 => {"n":3,"x":[1,9,3],"z":{"a":7},"k":1,"v":5}
        => 03010903 07 02 05 => {"n":3,"x":[1,9,3],"z":{"a":7},"k":2}
        => 03010903 07 03 05 => no match
        z.p[n - 2] == 9 => 03010903 07 01 05 => {"n":3,"x":[1,9,3],"z":{"a":7},"k":1,"v":5}
        "#,
    );
}

/// One that is being read has the elements that were.
#[test]
fn an_array_that_is_being_read_has_the_elements_that_were() {
    reads(
        "
meta: {id: t}
seq: [{id: n, type: u1}, {id: xs, type: e(xs), repeat: expr, repeat-expr: n}, $]
types:
  e: {params: [{id: p, type: 'e[]'}], seq: [{id: a, type: u1}, {id: s, type: u1, if: 'a > 1 and p[a - 2].a == 1'}]}
",
        r#"
        {id: z, type: u1}
            => 03 01 02 05 03 09 => {"n":3,"xs":[{"a":1},{"a":2,"s":5},{"a":3}],"z":9}
        => 03 01 02 05 04 09 => no match
        => 03 01 03 05 03 09 => no match
        "#,
    );
}

/// A type that is handed several kinds of list is read as several types,
/// where an element of one is not found as an element of another.
#[test]
fn an_element_is_found_in_each_kind_of_list() {
    reads(
        "{meta: {id: t}, $}",
        r#"
        seq: [{id: n, type: u1}, {id: x, type: u1, repeat: expr, repeat-expr: n + 1}, {id: y, type: pa(x)}, {id: z, type: 'pa([n, 300, 2])'}], types: {pa: {params: [{id: p, type: 'u1[]'}], seq: [{id: a, type: u1}, {id: v, type: u1, if: 'p[a] > 7'}], instances: {l: {value: p.size}}}}
            => 01 08 07 00 05 01 06 => {"n":1,"x":[8,7],"y":{"a":0,"v":5,"l":2},"z":{"a":1,"v":6,"l":3}}
        => 01 08 07 01 02 => {"n":1,"x":[8,7],"y":{"a":1,"l":2},"z":{"a":2,"l":3}}
        => 01 08 07 02 05 01 06 => no match
        => 01 08 07 00 05 03 06 => no match
        seq: [{id: n, type: u1}, {id: y, type: 'pa([n + 0])'}, {id: z, type: 'pa([n, 300])'}], types: {pa: {params: [{id: p, type: 'u1[]'}], seq: [{id: a, type: u1}, {id: v, type: u1, if: 'p[a] == 300'}]}}
            => 01 00 01 05 => {"n":1,"y":{"a":0},"z":{"a":1,"v":5}}
        => 01 01 01 05 => no match
        => 01 00 02 05 => no match
        seq: [{id: n, type: u1}, {id: x, type: u1, repeat: expr, repeat-expr: n}, {id: w, type: u2le, repeat: expr, repeat-expr: n}, {id: y, type: 'pa(x, w)'}, {id: z, type: 'pa(w, x)'}, {id: u, type: 'pa(w, w)'}], types: {pa: {params: [{id: p, type: 'u1[]'}, {id: q, type: 'u1[]'}], seq: [{id: a, type: u1}, {id: v, type: u1, if: 'p[a] > q[a]'}]}}
            => 02 01 02 00 01 01 00 01 05 00 06 00 => {"n":2,"x":[1,2],"w":[256,1],"y":{"a":1,"v":5},"z":{"a":0,"v":6},"u":{"a":0}}
        => 02 01 02 00 01 01 00 02 05 00 06 00 => no match
        seq: [{id: n, type: u1}, {id: x, type: u1, repeat: expr, repeat-expr: n}, {id: w, type: u2le, repeat: expr, repeat-expr: n}, {id: y, type: pb(x)}, {id: z, type: pb(w)}, {id: u, type: pa(x)}], types: {pa: {params: [{id: p, type: 'u1[]'}], seq: [{id: a, type: u1}, {id: v, type: u1, if: 'p[a] == 2'}, {id: o, type: pa(p), if: a == 1}]}, pb: {params: [{id: h, type: 'u1[]'}], seq: [{id: b, type: u1}, {id: c, type: pa(h)}]}}
            => 02 01 02 02 00 02 01 09 01 05 00 08 00 06 01 07 00 => {"n":2,"x":[1,2],"w":[2,258],"y":{"b":9,"c":{"a":1,"v":5,"o":{"a":0}}},"z":{"b":8,"c":{"a":0,"v":6}},"u":{"a":1,"v":7,"o":{"a":0}}}
        => 02 01 02 02 00 02 01 09 01 05 02 => no match
        seq: [{id: n, type: u1}, {id: x, type: u1, repeat: expr, repeat-expr: n}, {id: w, type: u2le, repeat: expr, repeat-expr: n}, {id: y, type: {switch-on: n, cases: {1: pa(x), 2: pa(w), _: 'pa([n + 0, 5])'}}}], instances: {t: {value: 'y.as<pa>.a'}}, types: {pa: {params: [{id: p, type: 'u1[]'}], seq: [{id: a, type: u1}, {id: v, type: u1, if: 'p[a] == 5'}]}}
            => 01 05 00 01 00 07 => {"n":1,"x":[5],"w":[256],"y":{"a":0,"v":7},"t":0}
        => 02 01 02 06 00 05 00 01 07 => {"n":2,"x":[1,2],"w":[6,5],"y":{"a":1,"v":7},"t":1}
        => 00 01 07 => {"n":0,"x":[],"w":[],"y":{"a":1,"v":7},"t":1}
        seq: [{id: n, type: u1}, {id: hs, type: h, repeat: expr, repeat-expr: n}, {id: gs, type: g, repeat: expr, repeat-expr: n}, {id: y, type: ps(hs)}, {id: z, type: ps(gs)}], types: {ps: {params: [{id: p, type: 'struct[]'}], seq: [{id: a, type: u1}, {id: v, type: u1, if: 'p.size > a and a != 1'}]}, h: {seq: [{id: b, type: u1}]}, g: {seq: [{id: a, type: u1}, {id: b, type: u1}]}}
            => 01 09 08 07 00 05 01 => {"n":1,"hs":[{"b":9}],"gs":[{"a":8,"b":7}],"y":{"a":0,"v":5},"z":{"a":1}}
        seq: [{id: n, type: u1}, {id: x, type: u1, repeat: expr, repeat-expr: n}, {id: y, type: pb(x)}, {id: z, type: 'pb([n, 300])'}], types: {pa: {params: [{id: p, type: 'u1[]'}], seq: [{id: a, type: u1}, {id: v, type: u1, if: 'p[a] == 300'}]}, pb: {params: [{id: h, type: 'u1[]'}], seq: [{id: c, type: pa(h)}]}}
            => 01 05 00 01 07 => {"n":1,"x":[5],"y":{"c":{"a":0}},"z":{"c":{"a":1,"v":7}}}
        => 01 05 01 01 07 => no match
        seq: [{id: n, type: u1}, {id: x, type: u1, repeat: expr, repeat-expr: 2}, {id: y, type: 'pb(n > 1 ? x : [n, 300])'}, {id: z, type: 'pb([n, 300, 5])'}], types: {pa: {params: [{id: p, type: 'u1[]'}], seq: [{id: a, type: u1}, {id: v, type: u1, if: 'p[a] == 5'}]}, pb: {params: [{id: h, type: 'u1[]'}], seq: [{id: c, type: pa(h)}]}}
            => 02 05 06 00 09 02 08 => {"n":2,"x":[5,6],"y":{"c":{"a":0,"v":9}},"z":{"c":{"a":2,"v":8}}}
        => 01 05 06 00 02 08 => {"n":1,"x":[5,6],"y":{"c":{"a":0}},"z":{"c":{"a":2,"v":8}}}
        => 01 05 06 02 02 08 => no match
        "#,
    );
}

/// Each two kinds have a type of their own, up to so many: here no two
/// structures are handed lists of the same two sizes.
#[test]
fn a_type_is_written_for_so_many_kinds_of_list_at_most() {
    let of = |kinds: usize| {
        let list = |size| format!("[{}300]", "n, ".repeat(size));
        let two = |one| format!("{}, {}", list(one % 9), list(one / 9));
        let field = |one| format!(", {{id: y{one}, type: 'pa({})'}}", two(one));
        let handed: String = (0..kinds).map(field).collect();
        refused(&format!(
            "
meta: {{id: t}}
seq: [{{id: n, type: u1}}{handed}]
types:
  pa:
    params: [{{id: p, type: 'u1[]'}}, {{id: q, type: 'u1[]'}}]
    seq: [{{id: a, type: u1}}, {{id: v, type: u1, if: 'p[a] == q[a]'}}]
"
        ))
    };
    assert_eq!(of(MAX_COPIES + 1), ["lowered"]);
    let refused = of(MAX_COPIES + 2);
    assert_eq!(refused, ["t::pa/v: expr/element of a parameter"]);
}

/// An instance that asks for an element is read in each, and one that is left
/// out of all of them is no reason to leave it out too.
#[test]
fn an_instance_is_read_for_each_kind_of_list() {
    let unread = |handed: &str| {
        lowered(&format!(
            "
meta: {{id: t}}
seq: [{{id: n, type: u1}}, {{id: x, type: u1, repeat: expr, repeat-expr: n}}, {{id: y, type: pa(x)}}, {{id: z, type: 'pa({handed})'}}]
types:
  pa:
    params: [{{id: p, type: 'u1[]'}}]
    seq: [{{id: a, type: u1}}]
    instances:
      e: {{pos: 0, type: u1, if: 'p[a] > 7'}}
      f: {{pos: 0, type: 'pb(a > 1 ? _root.x : [a + 0, 300])'}}
  pb: {{params: [{{id: q, type: 'u1[]'}}], seq: [{{id: b, type: u1}}, {{id: c, type: u1, if: 'q[b] == 1'}}]}}
"
        ))
        .unread
    };
    assert_eq!(unread("[n, 300]"), ["t::pa/f", "t::pa<list 2>/f"]);
    // Where what is handed is not known, nothing is gained.
    assert_eq!(unread("n > 1 ? x : [n, 300]"), ["t::pa/e", "t::pa/f"]);
}

/// Nor is it read so where another one is then left out: one type may be
/// handed a structure of either kind, and no type is both.
#[test]
fn an_instance_is_not_read_where_another_is_left_out_for_it() {
    let lowered = lowered(
        "
meta: {id: t}
seq: [{id: n, type: u1}, {id: x, type: u1, repeat: expr, repeat-expr: n}, {id: y, type: {switch-on: n, cases: {1: pa(x), 2: 'pa([n, 300])'}}}]
instances:
  f: {pos: 0, type: pb(y.as<pa>)}
types:
  pa: {params: [{id: p, type: 'u1[]'}], seq: [{id: a, type: u1}], instances: {e: {pos: 0, type: u1, if: 'p[a] > 7'}}}
  pb: {params: [{id: q, type: pa}], seq: [{id: b, type: u1, if: q.a == 1}]}
",
    );
    assert_eq!(lowered.unread, ["t::pa/e"]);
}

/// What a record says is known of arrays that are read, whose elements are
/// all of one type, and once they are read.
#[test]
fn what_is_not_written_down_alike_is_refused() {
    refuses(
        "
meta: {id: t}
seq: [{id: n, type: u1}, {id: x, type: u1, repeat: expr, repeat-expr: n}, {id: hs, type: h, repeat: expr, repeat-expr: n}, $]
types:
  pa: {params: [{id: p, type: 'u1[]'}], seq: [{id: a, type: u1}, {id: v, type: u1, if: 'p[a] == 9'}]}
  ps: {params: [{id: p, type: 'struct[]'}], seq: [{id: a, type: u1}, {id: v, type: u1, if: 'p[a].as<h>.b == 9'}]}
  pp: {params: [{id: p, type: 'h[]'}], seq: [{id: a, type: u1}, {id: v, type: u1, if: 'p[a]._io.pos == 9'}]}
  e: {params: [{id: p, type: 'e[]'}], seq: [{id: a, type: u1}], instances: {v: {value: 'p[a].a'}}}
  h: {seq: [{id: b, type: u1}]}
  g: {seq: [{id: a, type: u1}, {id: b, type: u1}]}
",
        "
        # A list that an expression makes, or an array: which is not known.
        {id: y, type: 'pa(n > 1 ? x : [n, 300])'} => t::pa/v: expr/element of a parameter
        # Arrays of two types: a structure of one is seen as the other.
        {id: gs, type: g, repeat: expr, repeat-expr: n}, {id: y, type: ps(hs)}, {id: z, type: ps(gs)} => t::ps/v: expr/element of a parameter
        # Where a stream stands is not written down.
        {id: y, type: pp(hs)} => t::pp/v: expr/place in a stream that is still read, asked from another structure
        # Kaitai asks for the value when something names it, by when the
        # array has grown.
        {id: xs, type: e(xs), repeat: expr, repeat-expr: n}, {id: z, type: u1, if: 'xs[0].v == 3'} => t/xs: expr/array that is still being read, for a value worked out when it is asked for
        ",
    );
}

/// Two arrays of any length and as many structures that are handed one or
/// the other, each asking for the element that it says.
#[test]
fn each_structure_finds_the_element_that_it_names() {
    let known = parsers(
        "
meta: {id: t}
seq:
  - {id: n, type: u1}
  - {id: x, type: u1, repeat: expr, repeat-expr: n}
  - {id: k, type: u1}
  - {id: y, type: u1, repeat: expr, repeat-expr: k}
  - {id: z, type: 'pa(_index % 2 == 0 ? x : y)', repeat: eos}
types:
  pa: {params: [{id: p, type: 'u1[]'}], seq: [{id: a, type: u1}, {id: d, size: 'p[a]'}]}
",
    );
    drawn(200, 80, |choices: &mut Choices| {
        let mut array = || -> Vec<u8> {
            let count = 1 + choices.below(20);
            (0..count).map(|_| choices.below(4) as u8).collect()
        };
        let arrays = [array(), array()];
        let mut input = Vec::new();
        for array in &arrays {
            input.push(array.len() as u8);
            input.extend(array);
        }
        let mut data = Vec::new();
        for at in 0..choices.below(8) {
            let array = &arrays[at % 2];
            let place = choices.below(array.len());
            let size = usize::from(array[place]);
            input.push(place as u8);
            input.extend(vec![0xaa; size]);
            data.push(format!("{{\"a\":{place},\"d\":\"{}\"}}", "aa".repeat(size)));
        }
        let [x, y] = arrays.map(|array| format!("{array:?}").replace(' ', ""));
        let count = [input[0], input[usize::from(input[0]) + 1]];
        assert_eq!(
            agreed(&known, &input).unwrap(),
            format!(
                "{{\"n\":{},\"x\":{x},\"k\":{},\"y\":{y},\"z\":[{}]}}",
                count[0],
                count[1],
                data.join(",")
            )
        );
    });
}

/// As many structures as the array has elements, each asking for the first:
/// going back to it takes few steps however far it is.
#[test]
fn an_array_twice_as_long_takes_little_more_than_twice_the_steps() {
    let plan = lowered(
        "
meta: {id: t, endian: le}
seq: [{id: n, type: u2}, {id: x, type: u1, repeat: expr, repeat-expr: n}, {id: z, type: pa(x), repeat: expr, repeat-expr: n}]
types: {pa: {params: [{id: p, type: 'u1[]'}], seq: [{id: a, type: u1}, {id: d, size: 'p[a]'}]}}
",
    )
    .plan;
    let steps = [500, 1000, 2000, 4000].map(|count: u16| {
        let input = [&count.to_le_bytes()[..], &vec![0; usize::from(count) * 2]].concat();
        let (answer, _, steps) = run_bounded(&plan, &input, u64::MAX);
        assert_eq!(answer.unwrap().unwrap().end, input.len(), "{count}");
        steps
    });
    for (one, two) in steps.iter().zip(&steps[1..]) {
        assert!(*two * 10 < one * 25, "{steps:?}");
    }
}
