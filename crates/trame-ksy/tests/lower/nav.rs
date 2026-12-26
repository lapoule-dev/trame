//! What is above a structure: `_root` in a first type that reads itself,
//! `_parent`, and the key that names another one. The plans are run on
//! bytes by the reference engine.

use trame_core::plan;
use trame_testing::lowering::{found, libraries, lowered, made, reads, refuses};

#[test]
fn root_is_the_outermost_structure_where_the_first_type_reads_itself() {
    // Each node holds the next one when its length is 2, then as many bytes
    // as a size says: that of the first one, and not its own.
    reads(
        "{meta: {id: t}, seq: [{id: len, type: u1}, {id: next, type: t, if: len == 2}, $}\n",
        r#"
        {id: body, size: _root.len}] => 0207 'abcd' => {"len":2,"next":{"len":7,"body":"6162"},"body":"6364"}
        => 020209 'abcdef' => {"len":2,"next":{"len":2,"next":{"len":9,"body":"6162"},"body":"6364"},"body":"6566"}
        # Alone, a structure is its own root.
        => 01 'ab' => {"len":1,"body":"61"}
        => 0201 'abc' => no match
        # Each node reading its own length is another description.
        {id: body, size: len}] => 0201 'abc' => {"len":2,"next":{"len":1,"body":"61"},"body":"6263"}
        # What the suite of Kaitai asks of `nav_root_recursive`, made to
        # count: the body of the first node is as long as its `next` says the
        # root is.
        {id: body, size: next.root_len, if: len == 2}], instances: {root_len: {value: _root.len}} => 0207 'ab' => {"len":2,"next":{"len":7},"body":"6162"}
        => 0207 'a' => no match
        # A type that a node reads is handed it too.
        {id: tail, type: part}], types: {part: {seq: [{id: body, size: _root.len}]}}
          => 0201 'abcd' => {"len":2,"next":{"len":1,"tail":{"body":"6162"}},"tail":{"body":"6364"}}
        # The parent of a node is the node that holds it. Seen as the first
        # type, which a node and the first structure both are, too. The first
        # structure has none: it is no match where it asks.
        {id: body, size: next.up, if: len == 2}], instances: {up: {value: _parent.len}} => 0207 'ab' => {"len":2,"next":{"len":7},"body":"6162"}
        {id: body, size: next.up, if: len == 2}], instances: {up: {value: _parent.as<t>.len}} => 0207 'ab' => {"len":2,"next":{"len":7},"body":"6162"}
        {id: body, size: _parent.len}] => 0207 'abcd' => no match
        # An instance is read by the first structure and by a node. One that
        # no plan reads is said once, and is in neither.
        {id: body, size: _root.len}], instances: {first: {pos: 0, type: u1}} => 0207 'abcd' => {"len":2,"next":{"len":7,"body":"6162","first":2},"body":"6364","first":2}
        {id: body, size: _root.len}], instances: {first: {pos: 0, type: u1}, nowhere: {type: u1}} => 0207 'abcd'
          => {"len":2,"next":{"len":7,"body":"6162","first":2},"body":"6364","first":2}; unread t/nowhere <- t/nowhere: instance/with no position, beside another in what is read of its stream; t/nowhere: instance/with no position, in a stream that is not that of its structure
        "#,
    );
    // A node read in two bytes of its own: its first byte is 0, and the first
    // of the root is 2.
    reads(
        "meta: {id: t}\nseq: [{id: len, type: u1}, {id: next, size: len, type: t, if: len != 0}]\ninstances: {here: {pos: 0, type: u1}, there: {pos: 0, io: _root._io, type: u1}}\n",
        r#"020009 => {"len":2,"next":{"len":0,"here":0,"there":2},"here":2,"there":2}"#,
    );
}

#[test]
fn an_array_above_is_named_from_a_node_inside() {
    reads(
        "{meta: {id: t}, seq: [{id: n, type: u1}, {id: sizes, type: u1, repeat: expr, repeat-expr: n}, {id: next, type: t, if: n == 2}, $}\n",
        r#"
        # The node inside has one size, 5, and takes the second of the root.
        {id: body, size: '_root.sizes[n % 2]'}] => 0201030105 'abcd' => {"n":2,"sizes":[1,3],"next":{"n":1,"sizes":[5],"body":"616263"},"body":"64"}
        # Seen as its own type, the root is the same structure.
        {id: body, size: '_root.as<t>.sizes[n % 2]'}] => 0201030105 'abcd' => {"n":2,"sizes":[1,3],"next":{"n":1,"sizes":[5],"body":"616263"},"body":"64"}
        # An element with a constant for index is handed as a value.
        {id: body, size: '_root.sizes[0]'}] => 0201030105 'ab' => {"n":2,"sizes":[1,3],"next":{"n":1,"sizes":[5],"body":"61"},"body":"62"}
        {id: body, size: '_root.as<t>.sizes[0]'}] => 0201030105 'ab' => {"n":2,"sizes":[1,3],"next":{"n":1,"sizes":[5],"body":"61"},"body":"62"}
        # `part` is read by the first structure and by the nodes inside: its
        # parent is of one type all the same.
        {id: tail, type: part}], types: {part: {seq: [{id: body, size: '_parent.sizes[_parent.n - 1]'}]}}
          => 0201030102 'abxyz' => {"n":2,"sizes":[1,3],"next":{"n":1,"sizes":[2],"tail":{"body":"6162"}},"tail":{"body":"78797a"}}
        "#,
    );
}

#[test]
fn a_first_type_read_from_another_description_starts_a_root() {
    let main = "meta: {id: main, imports: [t]}\nseq: [{id: n, type: u1}, {id: a, type: t}, {id: b, type: t}]\n";
    let nodes = "meta: {id: t}\nseq: [{id: len, type: u1}, {id: next, type: t, if: len == 2}, {id: body, size: _root.len}]\n";
    let both = made(&libraries(&[main, nodes], &[&[1], &[]])).unwrap();
    // `a` holds a node, which takes the length of `a`; `b` takes its own.
    assert_eq!(
        found(&both, b"\x09\x02\x01xyzw\x01v"),
        r#"{"n":9,"a":{"len":2,"next":{"len":1,"body":"7879"},"body":"7a77"},"b":{"len":1,"body":"76"}}"#
    );
}

#[test]
fn a_first_type_that_reads_itself_with_no_end_is_an_error_and_not_a_crash() {
    let lowered = lowered("meta: {id: t}\nseq: [{id: a, type: u1}, {id: next, type: t}]\n");
    // The file ends before the list does.
    assert_eq!(found(&lowered, &[1, 2, 3]), "no match");
    // A long one goes as deep as an engine goes: that is its bound.
    assert_eq!(
        plan::run(&lowered.plan, &[0; 4096]),
        Err(plan::Error::TooDeep)
    );
}

#[test]
fn the_parent_key_names_the_parent_of_what_a_field_reads() {
    // The piece of the type in between takes the length of the first
    // structure, as the piece that the first structure reads.
    let between = "
meta: {id: t}
seq: [{id: len, type: u1}, {id: one, type: piece}, {id: two, type: between}]
types: {between: {seq: [{id: piece, type: piece$}]}, piece: {seq: [{id: data, size: _parent.len}]}}
";
    reads(
        between,
        r#"
        , parent: _parent => 02 'abcd' => {"len":2,"one":{"data":"6162"},"two":{"piece":{"data":"6364"}}}
        => 02 'abc' => no match
        , parent: _root => 02 'abcd' => {"len":2,"one":{"data":"6162"},"two":{"piece":{"data":"6364"}}}
        "#,
    );
    // Without the key the parent is the type in between, which has no length.
    refuses(
        between,
        ", id: piece => t::between/piece: expr/name not found",
    );
    // The tree of the guide of Kaitai: every node takes the size of its
    // chunk from the tree, which is the parent of the first node alone. A
    // node cut short is no match, however deep.
    reads(
        "
meta: {id: t}
seq: [{id: chunk_size, type: u1}, {id: node, type: node}]
types:
  node:
    seq:
      - {id: chunk, size: _parent.chunk_size}
      - {id: has_left, type: u1}
      - {id: has_right, type: u1}
      - {id: left, type: node, parent: _parent, if: has_left != 0}
      - {id: right, type: node, parent: _parent, if: has_right != 0}
",
        r#"
        02 'ab' 0101 'cd' 0000 'ef' 0100 'gh' 0000 => {"chunk_size":2,"node":{"chunk":"6162","has_left":1,"has_right":1,"left":{"chunk":"6364","has_left":0,"has_right":0},"right":{"chunk":"6566","has_left":1,"has_right":0,"left":{"chunk":"6768","has_left":0,"has_right":0}}}}
        02 'ab' 0101 'cd' 0000 'ef' 0100 'gh' => no match
        "#,
    );
    // A field names the parent of what another reads, or a field of a field.
    reads(
        "
meta: {id: t}
seq: [{id: head, type: head}, {id: piece, type: piece, parent: $}]
types:
  head: {seq: [{id: len, type: u1}, {id: more, type: more}]}
  more: {seq: [{id: len, type: u1}]}
  piece: {seq: [{id: data, size: _parent.len}]}
",
        r#"
        head => 0102 'abc' => {"head":{"len":1,"more":{"len":2}},"piece":{"data":"61"}}
        head.more => 0102 'abc' => {"head":{"len":1,"more":{"len":2}},"piece":{"data":"6162"}}
        "#,
    );
}

#[test]
fn an_array_of_a_parent_is_named_when_every_parent_is_of_one_known_type() {
    // The first type here, for both pieces, and that alone where the piece in
    // between has no parent.
    let sized = "
meta: {id: t}
seq: [{id: sizes, type: u1, repeat: expr, repeat-expr: 2}, {id: one, type: piece}, {id: two, type: between}]
types:
  between: {seq: [{id: sizes, type: u1, repeat: expr, repeat-expr: 1}, {id: piece, type: piece$}]}
  piece: {seq: [{id: which, type: u1}, {id: data, size: '_parent.sizes[which]', if: which < 3}]}
";
    reads(
        sized,
        r#"
        , parent: _parent => 010201 'ab' 0000 'c' => {"sizes":[1,2],"one":{"which":1,"data":"6162"},"two":{"sizes":[0],"piece":{"which":0,"data":"63"}}}
        # An element past the end of the array of the parent is no match.
        => 010201 'ab' 0002 'c' => no match
        , parent: _root => 010201 'ab' 0000 'c' => {"sizes":[1,2],"one":{"which":1,"data":"6162"},"two":{"sizes":[0],"piece":{"which":0,"data":"63"}}}
        , parent: false => 010201 'ab' 0007 => {"sizes":[1,2],"one":{"which":1,"data":"6162"},"two":{"sizes":[0],"piece":{"which":7}}}
        "#,
    );
    // Without the key the pieces have parents of two types.
    refuses(
        sized,
        ", id: piece => t::piece/data: expr/element of an array",
    );
    // The parent of the first piece is the first structure, that of the
    // second is what the key names. A head has sizes of two bytes each: a
    // parent of another type, and one whose type is not worked out, which may
    // be of another type.
    let two = "
meta: {id: t}
seq: [{id: sizes, type: u1, repeat: expr, repeat-expr: 2}, {id: head, type: head}, {id: one, type: piece}, {id: two, type: piece, parent: $}]
instances: {alias: {value: head}}
types:
  head: {seq: [{id: sizes, type: u2le, repeat: expr, repeat-expr: 1}]}
  piece: {seq: [{id: which, type: u1}, {id: data, size: '_parent.sizes[which]'}]}
";
    reads(
        two,
        r#"_root => 0102050000 'a' 01 'bc' => {"sizes":[1,2],"head":{"sizes":[5]},"one":{"which":0,"data":"61"},"two":{"which":1,"data":"6263"}}"#,
    );
    refuses(
        two,
        "head => t::piece/data: expr/element of an array\nalias => t::piece/data: expr/element of an array",
    );
    // `between` is written before the type that reads it: its parent is known
    // only once every type is seen.
    reads(
        "
meta: {id: t}
seq: [{id: late, type: late}]
types:
  between: {seq: [{id: piece, type: piece, parent: _parent}]}
  piece: {seq: [{id: which, type: u1}, {id: data, size: '_parent.sizes[which]'}]}
  late: {seq: [{id: sizes, type: u1, repeat: expr, repeat-expr: 2}, {id: between, type: between}]}
",
        r#"010201 'ab' => {"late":{"sizes":[1,2],"between":{"piece":{"which":1,"data":"6162"}}}}"#,
    );
}

#[test]
fn a_structure_with_no_parent_is_read_as_long_as_it_asks_nothing_of_it() {
    // Two holders of a piece: one that is the parent of its piece and one
    // whose piece has no parent. A piece has more when its code is 1, as long
    // as the first structure says: nothing is there to ask.
    let parentless = "
meta: {id: t}
seq: [{id: len, type: u1}, {id: held, type: holder}, {id: bare, type: bare}]
types:
  holder: {seq: [{id: piece, type: piece}, {id: bare, type: bare}]}
  bare: {seq: [{id: piece, type: piece$}]}
  piece: {seq: [{id: code, type: u1}, {id: more, size: _parent._parent.len, if: code == 1}]}
";
    reads(
        parentless,
        r#"
        , parent: false => 0201 'ab' 0000 => {"len":2,"held":{"piece":{"code":1,"more":"6162"},"bare":{"piece":{"code":0}}},"bare":{"piece":{"code":0}}}
        => 020001 'ab' 00 => no match
        => 02000001 'ab' => no match
        "#,
    );
    // With a parent, `bare` would be asked for the length of its own parent,
    // which a holder has not.
    refuses(
        parentless,
        ", id: piece => t::holder/bare: expr/name not found",
    );
    reads(
        "{meta: {id: t}, $}\n",
        r#"
        # On a field that reads no structure the key says nothing.
        seq: [{id: piece, type: piece, parent: false}, {id: byte, size: 1, parent: false}], types: {piece: {seq: [{id: code, type: u1}]}}
          => 0708 => {"piece":{"code":7},"byte":"08"}
        # The piece has a parent, which has none: what the piece asks of the
        # parent of its parent is missing where it is used, and not before.
        seq: [{id: len, type: u1}, {id: holder, type: holder, parent: false}],
          types: {holder: {seq: [{id: piece, type: piece}]}, piece: {seq: [{id: code, type: u1}, {id: more, size: _parent._parent.len, if: code == 1}]}}
          => 0200 => {"len":2,"holder":{"piece":{"code":0}}}
        => 0201 'ab' => no match
        seq: [{id: len, type: u1}, {id: holder, type: holder}],
          types: {holder: {seq: [{id: piece, type: piece}]}, piece: {seq: [{id: code, type: u1}, {id: more, size: _parent._parent.len, if: code == 1}]}}
          => 0201 'ab' => {"len":2,"holder":{"piece":{"code":1,"more":"6162"}}}
        "#,
    );
}

#[test]
fn a_parent_named_by_a_field_is_of_the_type_that_the_field_reads() {
    // The head `[1, 2]` with more `[3, 0]`, then one in an array, `[2, 1]`
    // with more `[0, 0]`, and a piece whose parent is what the key names.
    let headed = |size: &str| {
        "
meta: {id: t}
seq:
  - {id: len, type: u1}
  - {id: head, type: head}
  - {id: heads, type: head, repeat: expr, repeat-expr: 1}
  - {id: piece, type: piece, parent: '$'}
instances: {alias: {value: head}}
types:
  head: {seq: [{id: len, type: u1}, {id: sizes, type: u1, repeat: expr, repeat-expr: 2}, {id: more, type: more}]}
  more: {seq: [{id: sizes, type: u1, repeat: expr, repeat-expr: 2}]}
  piece: {seq: [{id: which, type: u1}, {id: data, size: 'SIZE'}]}
"
        .replace("SIZE", size)
    };
    let read = |size: &str, lines: &str| {
        let head = r#"{"len":9,"head":{"len":7,"sizes":[1,2],"more":{"sizes":[3,0]}},"heads":[{"len":8,"sizes":[2,1],"more":{"sizes":[0,0]}}],"piece":"#;
        reads(
            &headed(size),
            &lines
                .replace("=> _", "=> 0907010203000802010000")
                .replace("PIECE", head),
        );
    };
    // An array of the parent is that of the structure the field holds, a
    // field of a field, and one from the root.
    read(
        "_parent.sizes[which]",
        r#"
        head => _ 00 'abc' => PIECE{"which":0,"data":"61"}}
        head.more => _ 00 'abc' => PIECE{"which":0,"data":"616263"}}
        _root.head.more => _ 00 'abc' => PIECE{"which":0,"data":"616263"}}
        "#,
    );
    // An element with a constant for index is handed whole.
    read(
        "_parent.sizes[1]",
        r#"
        head => _ 00 'abc' => PIECE{"which":0,"data":"6162"}}
        => _ 00 'a' => no match
        "#,
    );
    // A computed value that is a structure, an element of an array: a number
    // is that of what the key names, and needs no type.
    read(
        "_parent.len",
        r#"
        alias => _ 00 'abcdefghi' => PIECE{"which":0,"data":"61626364656667"}}
        heads[0] => _ 00 'abcdefghi' => PIECE{"which":0,"data":"6162636465666768"}}
        heads.last => _ 00 'abcdefghi' => PIECE{"which":0,"data":"6162636465666768"}}
        _root => _ 00 'abcdefghi' => PIECE{"which":0,"data":"616263646566676869"}}
        "#,
    );
    // A piece that asks nothing of its parent is read whatever it is.
    read("1", r#"len => _ 05 'a' => PIECE{"which":5,"data":"61"}}"#);
    // What is not a structure is refused where it is asked. Of what type
    // `alias` is is not worked out: an array of such a parent is refused.
    refuses(
        &headed("_parent.len"),
        "
        len => t/piece: expr/method: len
        1 + 1 => t/piece: expr/method: len
        heads => t/piece: expr/array: len
        _io => t/piece: expr/stream: len
        ",
    );
    refuses(
        &headed("_parent.sizes[which]"),
        "
        heads => t/piece: expr/array: sizes
        len => t::piece/data: expr/element of an array
        alias => t::piece/data: expr/element of an array
        heads[0] => t::piece/data: expr/element of an array
        ",
    );
}

#[test]
fn a_structure_is_named_through_the_field_that_holds_it_while_it_is_read() {
    // A tag whose body goes on for as long as the tag says: the body asks the
    // first type for the tag that it is part of. The length is that of the
    // tag being read: nothing of the first type is read whole yet.
    let tagged = "
meta: {id: t}
seq: [{id: tag, KEYS}]
types:
  tag: {seq: [{id: len, type: u1}, {id: body, BODY}, {id: after, type: u1}]}
  body: {seq: [{id: kind, type: u1}, {id: rest, size: $}]}
";
    let tag = tagged
        .replace("KEYS", "type: tag")
        .replace("BODY", "type: body");
    reads(
        &tag,
        r#"
        _root.tag.len - _io.pos => 050901020307 => {"tag":{"len":5,"body":{"kind":9,"rest":"010203"},"after":7}}
        => 020907 => {"tag":{"len":2,"body":{"kind":9,"rest":""},"after":7}}
        => 090901020307 => no match
        # The same through the parent, from the type the field reads and from
        # a type under it.
        _parent.body.kind => 0502010207 => {"tag":{"len":5,"body":{"kind":2,"rest":"0102"},"after":7}}
        _parent._parent.tag.len => 0209010207 => {"tag":{"len":2,"body":{"kind":9,"rest":"0102"},"after":7}}
        "#,
    );
    // It has only what is read so far, and is not a number itself.
    refuses(
        &tag,
        "
        _root.tag.after => t::tag/body: expr/field that is not read yet
        _root.tag => t/tag: expr/a structure as a value
        ",
    );
    // In the second of two tags the name is the first, which is read whole:
    // in the first it is not read yet, and one rule reads both. Nor is a type
    // read several times by one field, whose name is a list. A field that
    // reads a choice of types names one only where all of them are that one.
    let keyed = tagged
        .replace("BODY", "type: body")
        .replace('$', "_root.tag.len - 1")
        .replace("KEYS", "$");
    refuses(
        &keyed,
        "
        type: tag}, {id: other, type: tag => t/tag: expr/field that is not read yet
        type: tag, repeat: expr, repeat-expr: 2 => t/tag: expr/array: len
        type: {switch-on: 1, cases: {1: tag, _: body}} => t/tag: expr/field of a choice of types
        ",
    );
    reads(
        &keyed,
        r#"type: {switch-on: 1, cases: {1: tag, 2: tag}} => 02090107 => {"tag":{"len":2,"body":{"kind":9,"rest":"01"},"after":7}}"#,
    );
    // A parent that a key names is not the structure that reads.
    refuses(
        &tagged
            .replace("KEYS", "type: tag")
            .replace("BODY", "type: body, parent: _root"),
        "_parent.body.kind => t/tag: expr/name not found",
    );
}
