//! What the lowering refuses of a field under a layer that is a syntax, by
//! name, and what a description says of such a layer.

use trame_core::model::{Codec, Layer, Level};
use trame_ksy::import::import;
use trame_testing::lowering::refused;
use trame_testing::tables::table;

/// A description of these keys, as the inside of one map.
fn described(part: &str) -> String {
    format!("{{meta: {{id: t, endian: le}}, {part}}}")
}

/// What is refused of a description, each construct after the other.
fn said(part: &str) -> String {
    refused(&described(part)).join(" | ")
}

/// What is refused of a type that speaks of the tree of a JSON text, of
/// which these are the keys. `row` is a type that speaks of a node.
fn said_of(doc: &str) -> String {
    let field = "{id: d, size-eos: true, type: doc, -layers: [json]}";
    let row = "row: {instances: {x: {value: _io.size}}}";
    let more = "pair: {seq: [{id: b, type: u1}]}, inner: {}";
    said(&format!(
        "seq: [{field}], types: {{doc: {{{doc}}}, {row}, {more}}}"
    ))
}

#[test]
fn a_syntax_is_the_last_layer_of_a_field_and_gives_its_tree() {
    let layers = |said: &str| {
        let source = described(&format!(
            "seq: [{{id: d, size-eos: true, type: doc, -layers: {said}}}], types: {{doc: {{}}}}"
        ));
        import(&source).unwrap().seq[0].layers.clone()
    };
    let tree = |codec| Layer::new(codec, Level::Tree);
    let frozen = |codec| Layer::new(codec, Level::Frozen);
    assert_eq!(layers("[json]"), [tree(Codec::Json)]);
    assert_eq!(layers("[yaml]"), [tree(Codec::Yaml)]);
    assert_eq!(
        layers("[hex, gzip, json]"),
        [frozen(Codec::Hex), frozen(Codec::Gzip), tree(Codec::Json)]
    );
    // What reads a field that has one is lowered.
    assert_eq!(said_of(""), "lowered");
    assert_eq!(said_of("instances: {a: {value: _io.size}}"), "lowered");
    // And no other name is one.
    let source = described("seq: [{id: d, size-eos: true, -layers: [toml]}]");
    assert_eq!(import(&source).unwrap_err().construct, "layers/codec");
}

#[test]
fn what_reads_bytes_where_a_syntax_gives_a_tree_is_refused_by_name() {
    table(
        "
        # Bytes, a string or a number in place of a type that speaks of the tree.
        seq: [{id: d, size-eos: true, -layers: [json]}]
          => t/d: tree/bytes read where a syntax gives a tree
        seq: [{id: d, size-eos: true, type: str, encoding: UTF-8, -layers: [yaml]}]
          => t/d: tree/bytes read where a syntax gives a tree
        seq: [{id: d, size: 4, type: u4, -layers: [json]}]
          => t/d: tree/bytes read where a syntax gives a tree
        instances: {d: {pos: 0, size-eos: true, -layers: [gzip, json]}}
          => t/d: tree/bytes read where a syntax gives a tree
        # A type that a value chooses.
        seq: [{id: k, type: u1}, {id: d, size-eos: true, type: {switch-on: k, cases: {1: a, 2: b}}, -layers: [json]}], types: {a: {}, b: {}}
          => t/d: tree/type under a syntax that is chosen or given
        # A layer after the syntax, and a syntax that a value chooses.
        seq: [{id: d, size-eos: true, type: doc, -layers: [json, base64]}], types: {doc: {}}
          => t/d: tree/layer after a syntax
        seq: [{id: d, size-eos: true, type: doc, -layers: [json, yaml]}], types: {doc: {}}
          => t/d: tree/layer after a syntax
        seq: [{id: k, type: u1}, {id: d, size-eos: true, type: doc, -layers: [{switch-on: k, cases: {1: json, 2: hex}}]}], types: {doc: {}}
          => t/d: tree/syntax that a value chooses
        ",
        |cells| said(cells[0]),
    );
    table(
        "
        # A field of the sequence, and an instance that says no node.
        seq: [{id: a, type: u1}] => t::doc/a: tree/field that reads the bytes of a tree
        seq: [{id: a, type: u1}, {size: 2}], instances: {v: {value: _io.size}}
          => t::doc/_unnamed1: tree/field that reads the bytes of a tree | t::doc/a: tree/field that reads the bytes of a tree
        instances: {a: {pos: 0, type: u1}} => t::doc/a: tree/instance that reads the bytes of a tree
        instances: {a: {size-eos: true}} => t::doc/a: tree/instance that reads the bytes of a tree
        # Where the tree stands or ends.
        instances: {a: {value: _io.pos}} => t::doc/a: tree/position in a tree
        instances: {a: {value: _io.eof}} => t::doc/a: tree/position in a tree
        instances: {a: {value: '_io[0].pos + 1'}} => t::doc/a: tree/position in a tree
        # A position, a size or a process in a node.
        instances: {a: {io: '_io[0]', pos: 1, size-eos: true}} => t::doc/a: tree/position in a tree
        instances: {a: {io: '_io[0]', size: 2}} => t::doc/a: tree/size in a tree
        instances: {a: {io: '_io[0]', terminator: 0}} => t::doc/a: tree/size in a tree
        instances: {a: {io: '_io[0]', size-eos: true, process: xor(1)}} => t::doc/a: tree/process on a node
        # A leaf is read whole, which a type that has no layer need not say.
        instances: {a: {io: '_io[0]', size-eos: true}} => lowered
        instances: {a: {io: '_io[0]', type: pair}} => lowered
        instances: {a: {io: '_io[0]', size-eos: true, type: pair, -layers: [hex]}} => lowered
        instances: {a: {io: '_io[0]', size-eos: true, type: inner, -layers: [json]}} => lowered
        ",
        |cells| said_of(cells[0]),
    );
    // Layers cover the bytes that a size gives, in a leaf as elsewhere.
    for layer in ["hex", "json"] {
        let a = format!("{{io: '_io[0]', type: inner, -layers: [{layer}]}}");
        let source = described(&format!(
            "types: {{doc: {{instances: {{a: {a}}}}}, inner: {{}}}}"
        ));
        assert_eq!(
            import(&source).unwrap_err().construct,
            "layers/with no size"
        );
    }
}

/// A file whose field `d` is a text of JSON: `doc` speaks of its tree, `mid` of
/// a node there and `low` of one in that, and a leaf of `mid` is read by
/// `plain`, which speaks of none. `low` or `plain` has this instance.
fn nested(of: &str, value: &str) -> String {
    let with = |ty: &str| match ty == of {
        true => format!("v: {{value: '{value}'}}"),
        false => "k: {value: 1}".into(),
    };
    said(&format!(
        "seq: [{{id: d, size-eos: true, type: doc, -layers: [json]}}], types: {{
          doc: {{instances: {{a: {{io: '_io[0]', type: mid}}}}}},
          mid: {{instances: {{
            b: {{io: '_io[0]', type: low}},
            s: {{io: '_io[1]', size-eos: true, type: plain}},
            n: {{value: _io.size}}}}}},
          low: {{instances: {{x: {{value: _io.size}}, {}}}}},
          plain: {{seq: [{{id: y, type: u1}}], instances: {{{}}}}}}}",
        with("low"),
        with("plain"),
    ))
}

/// Only the type that speaks of a tree knows what it holds. Whatever leads to
/// a structure of one from elsewhere, its tree is refused; the stream of one
/// that speaks of none is a stream.
#[test]
fn the_tree_of_a_structure_is_not_named_from_another_whatever_leads_there() {
    let refused = |of: &str| format!("t::{of}: tree/tree named from another type");
    for of in ["low", "plain"] {
        for way in [
            "_parent",
            "_parent._parent",
            "_root.d",
            "_root.d.a",
            "_root.d.a.b",
            "_root.d.a.b._parent",
            "_root.d.a.s._parent",
            "_root.d.a.s._parent._parent",
            "_parent.s._parent",
            "_parent.as<mid>",
            "_parent._parent.as<doc>",
            "_parent.as<mid>._parent",
            "(1 == 1 ? _parent : _root.d.a)",
        ] {
            for asked in ["size", "pos", "eof"] {
                let value = format!("{way}._io.{asked}");
                assert_eq!(nested(of, &value), refused(of), "{of}: {value}");
            }
        }
        // The file, and the text of a leaf.
        for way in [
            "_root",
            "_parent._parent._parent",
            "_root.d._parent",
            "_root.d.a.s",
        ] {
            let value = format!("{way}._io.size");
            assert_eq!(nested(of, &value), "lowered", "{of}: {value}");
        }
    }
}

#[test]
fn what_no_list_of_a_tree_gives_is_refused_by_name() {
    table(
        r#"
        # A repetition that is not a count of elements, or that walks none.
        instances: {a: {io: '_io[0]', size-eos: true, repeat: expr, repeat-expr: 2}}
          => t::doc/a: tree/repetition that is not a count of elements
        instances: {a: {io: '_io[_index]', size-eos: true, repeat: eos}}
          => t::doc/a: tree/repetition that is not a count of elements
        instances: {a: {io: '_io[_index]', size-eos: true, repeat: until, repeat-until: _index == 1}}
          => t::doc/a: tree/repetition that is not a count of elements
        instances: {a: {io: '_io[_index]', size-eos: true}}
          => t::doc/a: tree/repetition that is not a count of elements
        # A step after the element.
        instances: {a: {io: '_io[_index][0]', size-eos: true, repeat: expr, repeat-expr: 2}}
          => t::doc/a: tree/step after an element of a repetition
        # A key, where an element is found by its number: a constant list, a field, a leaf.
        instances: {a: {io: '_io[["x", "y"][_index]]', size-eos: true, repeat: expr, repeat-expr: 2}}
          => t::doc/a: tree/key that differs for each element
        instances: {b: {value: '"xy"'}, a: {io: '_io[b.substring(_index, _index + 1)]', size-eos: true, repeat: expr, repeat-expr: 2}}
          => t::doc/a: tree/key that differs for each element
        instances: {a: {io: '_io["l"][_index == 0 ? "x" : "y"]', size-eos: true, repeat: expr, repeat-expr: 2}}
          => t::doc/a: tree/key that differs for each element
        # A value asked for each element: it is asked in the type of the element.
        instances: {a: {io: '_io[_index]', size-eos: true, repeat: expr, repeat-expr: '_io[_index].size'}}
          => t::doc/a: tree/value asked for each element
        instances: {a: {io: '_io[_index]', size-eos: true, if: '_io[_index].as<s8> > 0', repeat: expr, repeat-expr: 2}}
          => t::doc/a: tree/value asked for each element
        "#,
        |cells| said_of(cells[0]),
    );
}

#[test]
fn what_is_asked_of_a_node_and_has_no_answer_is_refused_by_name() {
    table(
        "
        # A node of which nothing is asked.
        instances: {a: {value: '_io[0]'}} => t::doc/a: tree/node that nothing is asked of
        instances: {a: {value: _io}} => t::doc/a: tree/node that nothing is asked of
        instances: {a: {value: '[_io[0].size, _io[1]]'}} => t::doc/a: tree/node that nothing is asked of
        # A type that no leaf is asked as, and a method that a node does not have.
        instances: {a: {value: '_io[0].as<doc>'}} => t::doc/a: tree/type that no leaf is asked as
        instances: {a: {value: '_io[0].as<bytes>'}} => t::doc/a: tree/type that no leaf is asked as
        instances: {a: {value: '_io[0].as<u2le>'}} => t::doc/a: tree/type that no leaf is asked as
        instances: {a: {value: '_io[0].to_s'}} => t::doc/a: tree/method that a node does not have
        instances: {a: {value: '_io[0].has(1, 2)'}} => t::doc/a: tree/method that a node does not have
        instances: {a: {value: '_io.substring(0, 1)'}} => t::doc/a: tree/method that a node does not have
        # The tree named where no instance is: the type has it left.
        instances: {a: {io: '_io[0]', size-eos: true, -layers: [{codec: base64, line-width: _io.size}]}}
          => t::doc: tree/node that nothing is asked of
        ",
        |cells| said_of(cells[0]),
    );
}

#[test]
fn a_type_that_speaks_of_a_tree_is_read_in_one_way_and_where_there_is_one() {
    table(
        "
        # Where there is no tree.
        seq: [{id: d, size-eos: true, type: doc, -layers: [json]}, {id: e, type: doc}], types: {doc: {instances: {a: {value: _io.size}}}}
          => t/e: tree/type of a tree read where there is none
        seq: [{id: d, size-eos: true, type: doc, -layers: [json]}, {id: e, type: row}], types: {doc: {instances: {a: {io: '_io[0]', type: row}}}, row: {}}
          => t/e: tree/type of a tree read where there is none
        seq: [{id: k, type: u1}, {id: d, size-eos: true, type: doc, -layers: [json]}, {id: e, type: {switch-on: k, cases: {1: doc}}}], types: {doc: {instances: {a: {value: _io.size}}}}
          => t/e: tree/type of a tree read where there is none
        # The file is no tree until a layer says of which syntax.
        seq: [{id: d, size-eos: true, type: t, -layers: [json]}]
          => t: tree/type of a tree read where there is none | t/d: tree/field that reads the bytes of a tree
        # Under two syntaxes, and as a tree and as a node of one.
        seq: [{id: d, size: 2, type: doc, -layers: [json]}, {id: e, size: 2, type: doc, -layers: [yaml]}], types: {doc: {instances: {a: {value: _io.size}}}}
          => t/e: tree/type of a tree read in two ways
        seq: [{id: d, size-eos: true, type: doc, -layers: [json]}], types: {doc: {instances: {a: {io: '_io[0]', type: doc}}}}
          => t::doc/a: tree/type of a tree read in two ways
        # The tree of a structure, named from another type.
        seq: [{id: d, size-eos: true, type: doc, -layers: [json]}], instances: {a: {value: d._io.size}}, types: {doc: {instances: {a: {value: _io.size}}}}
          => t: tree/tree named from another type
        seq: [{id: d, size-eos: true, type: doc, -layers: [json]}], types: {doc: {instances: {a: {io: '_io[0]', type: row}}}, row: {instances: {x: {value: _parent._io.size}}}}
          => t::row: tree/tree named from another type
        seq: [{id: d, size: 4, type: doc, -layers: [json], repeat: until, repeat-until: _._io.size == 0}], types: {doc: {instances: {a: {value: _io.size}}}}
          => t: tree/tree named from another type
        seq: [{id: d, size: 4, type: doc, -layers: [json], valid: {expr: _._io.size == 0}}], types: {doc: {instances: {a: {value: _io.size}}}}
          => t: tree/tree named from another type
        seq: [{id: d, size: 4, type: doc, -layers: [json], repeat: expr, repeat-expr: 2}, {id: e, size: 'd[0]._io.size'}], types: {doc: {instances: {a: {value: _io.size}}}}
          => t: tree/tree named from another type
        # Of a structure that may be that of one: nothing says what it is.
        seq: [{id: d, size: 4, type: doc, -layers: [json]}, {id: e, type: any(d)}], types: {doc: {instances: {a: {value: _io.size}}}, any: {params: [{id: x, type: struct}], instances: {v: {value: x._io.size}}}}
          => t::any: tree/tree named from another type
        seq: [{id: d, size: 4, type: doc, -layers: [json]}, {id: e, type: low}], types: {doc: {instances: {a: {io: '_io[0]', type: row}, b: {io: '_io[1]', size-eos: true, type: low}}}, row: {}, low: {seq: [{id: x, type: u1}], instances: {v: {value: _parent._io.size}}}}
          => t::low: tree/tree named from another type
        seq: [{id: d, size: 4, type: doc, -layers: [json]}, {id: e, type: any(_root)}], types: {doc: {instances: {a: {value: _io.size}}}, any: {params: [{id: x, type: struct}], instances: {v: {value: x.d._io.size}}}}
          => t::any: tree/tree named from another type
        seq: [{id: d, size: 4, type: doc, -layers: [json]}, {id: e, type: any(d)}], types: {doc: {instances: {a: {value: _io.size}}}, any: {params: [{id: x, type: struct}], instances: {v: {value: x._parent._io.size}}}}
          => t::any: tree/tree named from another type
        # An element of a list, one of several types and one read in several, none of a tree.
        seq: [{id: d, size: 4, type: doc, -layers: [json]}, {id: e, type: low, repeat: until, repeat-until: _._io.eof}], types: {doc: {instances: {a: {value: _io.size}}}, low: {seq: [{id: x, type: u1}]}}
          => lowered
        seq: [{id: d, size: 4, type: doc, -layers: [json]}, {id: e, type: {switch-on: 1, cases: {1: low, 2: mid}}}], instances: {v: {value: e._io.size}}, types: {doc: {instances: {a: {value: _io.size}}}, low: {seq: [{id: x, type: u1}]}, mid: {seq: [{id: x, type: low}]}}
          => lowered
        seq: [{id: d, size: 4, type: doc, -layers: [json]}, {id: e, type: low}, {id: f, type: mid}], types: {doc: {instances: {a: {value: _io.size}}}, low: {seq: [{id: x, type: u1}], instances: {v: {value: _parent._io.size}}}, mid: {seq: [{id: x, type: low}]}}
          => lowered
        # The stream of another type is its own.
        seq: [{id: n, type: u1}, {id: d, size: _io.size - 1, type: doc, -layers: [json]}], instances: {a: {value: _io.size}}, types: {doc: {instances: {a: {value: _io.size}}}}
          => lowered
        ",
        |cells| said(cells[0]),
    );
}
