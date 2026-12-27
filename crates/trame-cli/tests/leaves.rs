//! Which field reads each byte of a file.

use trame_cli::{Engine, Leaf, Parser};
use trame_core::model::known;
use trame_testing::engines::parsers;
use trame_testing::tables::{bytes, table};

/// The leaves of a file, each by its bytes, its path when it has one, and
/// what it is: the same by every engine.
fn leaves(parsers: &[Parser], input: &[u8]) -> String {
    let of = |parser: &Parser| {
        let parsed = parser.fields(input).unwrap();
        parsed.map(|parsed| parser.leaves(input, &parsed))
    };
    let [first, others @ ..] = &parsers.iter().map(of).collect::<Vec<_>>()[..] else {
        panic!("no parser");
    };
    assert!(others.iter().all(|other| other == first), "{others:?}");
    let Some(leaves) = first else {
        return "no match".into();
    };
    let told = |leaf: &Leaf| {
        let space = if leaf.path.is_empty() { "" } else { " " };
        let Leaf { start, end, .. } = leaf;
        format!("{start}-{end} {}{space}{}", leaf.path, leaf.what)
    };
    leaves.iter().map(told).collect::<Vec<_>>().join(", ")
}

#[test]
fn a_leaf_is_what_reads_bytes_and_the_first_that_reads_a_byte_has_it() {
    let lines = "
        # Each by what it is.
        seq: [{id: a, type: u2le}, {id: b, size: 2}, {id: c, type: str, size: 1}] => 0100 aabb 'x' => 0-2 t/a u2le, 2-4 t/b bytes, 4-5 t/c text
        seq: [{id: a, type: b3}, {id: b, type: b13}] => ff00 => 0-1 t/a b3, 0-2 t/b b13
        seq: [{id: a, type: u2, repeat: eos}] => 00010002 => 0-4 t/a array of u2be
        # What is fixed is what `contents` says. What is checked once it is read is what it is.
        seq: [{id: a, contents: [1, 2]}, {id: b, type: u1, valid: 3}, {id: c, size: 1, valid: '[4]'}] => 01020304 => 0-2 t/a constant, 2-3 t/b u1, 3-4 t/c bytes
        # A structure and an array are none, what is in them is.
        seq: [{id: r, type: r, repeat: eos}], types: {r: {seq: [{id: n, type: u1}, {id: x, size: n}]}} => 01050002aabb => 0-1 t::r/n u1, 1-2 t::r/x bytes, 2-3 t::r/n u1, 3-3 t::r/x bytes, 3-4 t::r/n u1, 4-6 t::r/x bytes
        # Neither is what is worked out, and what is left out of the file.
        seq: [{id: a, type: u1}], instances: {b: {value: a + 1}, c: {pos: 9, type: u1}} => 05 => 0-1 t/a u1
        # What no field reads comes last, a run at a time.
        seq: [{id: a, type: u1}], instances: {b: {pos: 3, type: u1}} => 0102030405 => 0-1 t/a u1, 3-4 t/b u1, 1-3 gap, 4-5 gap
        seq: [{id: a, type: strz}, {id: b, type: u1}] => 'ab' 00 05 => 0-2 t/a text, 3-4 t/b u1, 2-3 gap
        # A field that reads again what one before it has is no leaf, and what it alone reads no field has.
        seq: [{id: a, size-eos: true}], instances: {b: {pos: 1, type: u1}} => 010203 => 0-3 t/a bytes
        seq: [{id: a, type: u1}, {id: c, size: 2}], instances: {b: {pos: 2, size: 2}} => 01020304 => 0-1 t/a u1, 1-3 t/c bytes, 3-4 gap
        seq: [{id: a, size: 1}], instances: {b: {pos: 0, type: b1le}} => 01 => 0-1 t/a bytes
        # Bits that share a byte are told each, and once.
        seq: [{id: a, type: b4}, {id: c, type: b4}], instances: {b: {pos: 0, type: b8}} => 12 => 0-1 t/a b4, 0-1 t/c b4
        # What is read in bytes that were decoded is in no byte of the file.
        seq: [{id: a, size: 2, process: xor(1), type: r}], types: {r: {seq: [{id: x, type: u2}]}} => 0102 => 0-2 gap
        seq: [{id: a, type: u1}] => => no match
        ";
    table(lines, |cells| {
        let [part, input] = cells else {
            panic!("so many cells: {cells:?}");
        };
        let source = format!("{{meta: {{id: t, endian: be, encoding: ASCII}}, {part}}}");
        leaves(&parsers(&source), &bytes(input))
    });
}

/// What a piece of a text is worth is a leaf, unless a piece of it is a
/// field: a list is none, and its elements are.
#[test]
fn a_piece_of_a_text_is_a_leaf_when_no_piece_of_it_is_a_field() {
    let json = known::json();
    let parsers = Engine::ALL.map(|engine| Parser::new(&json, engine).unwrap());
    let told = leaves(&parsers, b"[12, null]");
    let expected = "1-3 json::value/_unnamed0 text, 5-9 json::value/_unnamed0 text, \
        0-1 gap, 3-5 gap, 9-10 gap";
    assert_eq!(told, expected);
}
