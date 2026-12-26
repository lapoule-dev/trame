//! Functions that are handed the structure that has an instance, by what the
//! instance is placed with: the structures are read ahead for it, and the
//! functions are called once, when they are read for good. The data in the
//! table is what the reader that Kaitai's compiler writes gives for the same
//! bytes, with the same functions.

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use trame_testing::tables::{bytes, table};

use super::handed_trees::{agreed, functions, parsers};

#[test]
fn what_a_function_is_not_needed_for_is_read_ahead_of_it() {
    let source = "
meta: {id: t}
seq: [{id: k, type: kid}, {id: z, type: nest}]
types:
  kid: {seq: [{id: b, type: u1}], instances: {x: {pos: '$', type: u1}}}
  nest: {seq: [$]}
  part: {seq: [{id: v, type: u1}, {id: w, size: 2, process: same(_root.k)}]}
  byte: {seq: [{id: q, type: u1}]}
  whole: {seq: [{id: v, type: u1}, {id: w, size-eos: true, process: same(_root.k)}, {id: e, size: 0}]}
";
    let functions = functions().with("same", |_| Ok(Box::new(|bytes: &[u8]| Ok(bytes.to_vec()))));
    table(
        r#"
        _root.z.v => {id: v, type: u1}, {id: w, size: 1, process: same(_root.k)} => 7a02787761626364656667686970 => {"k":{"b":122,"x":120},"z":{"v":2,"w":"78"}}
        # A size that the file gives, and an end that it has.
        _root.z.u & 3 => {id: v, type: u1}, {id: w, size: v, process: same(_root.k)}, {id: u, type: u1} => 7a02787761626364656667686970 => {"k":{"b":122,"x":2},"z":{"v":2,"w":"7877","u":97}}
        _root.z.u & 3 => {id: v, type: u1}, {id: w, size: v, process: same(_root.k)}, {id: u, type: u1} => 7a037877616263646566 => {"k":{"b":122,"x":120},"z":{"v":3,"w":"787761","u":98}}
        _root.z.u & 3 => {id: w, terminator: 119, process: same(_root.k)}, {id: u, type: u1} => 7a02787761626364656667686970 => {"k":{"b":122,"x":2},"z":{"w":"0278","u":97}}
        _root.z.u & 3 => {id: w, terminator: 119, consume: false, process: same(_root.k)}, {id: u, type: u1} => 7a02787761626364656667686970 => {"k":{"b":122,"x":119},"z":{"w":"0278","u":119}}
        _root.z.u & 3 => {id: w, size: 3, terminator: 120, process: same(_root.k)}, {id: u, type: u1} => 7a02787761626364656667686970 => {"k":{"b":122,"x":2},"z":{"w":"02","u":97}}
        # Several, and one that is not there.
        _root.z.u & 3 => {id: v, type: u1}, {id: w, size: 1, repeat: expr, repeat-expr: v, process: same(_root.k)}, {id: u, type: u1} => 7a02787761626364656667686970 => {"k":{"b":122,"x":2},"z":{"v":2,"w":["78","77"],"u":97}}
        _root.z.u & 3 => {id: v, type: u1}, {id: w, size: 1, if: v == 2, process: same(_root.k)}, {id: u, type: u1} => 7a02787761626364656667686970 => {"k":{"b":122,"x":119},"z":{"v":2,"w":"78","u":119}}
        _root.z.u & 3 => {id: v, type: u1}, {id: w, size: 1, if: v == 2, process: same(_root.k)}, {id: u, type: u1} => 7a037877616263646566 => {"k":{"b":122,"x":122},"z":{"v":3,"u":120}}
        # A structure in what the function makes.
        _root.z.u & 3 => {id: w, size: 2, type: byte, process: same(_root.k)}, {id: u, type: u1} => 7a02787761626364656667686970 => {"k":{"b":122,"x":119},"z":{"w":{"q":2},"u":119}}
        # In a structure that is read there, and in the elements of an array.
        _root.z.u & 3 => {id: p, type: part}, {id: u, type: u1} => 7a02787761626364656667686970 => {"k":{"b":122,"x":2},"z":{"p":{"v":2,"w":"7877"},"u":97}}
        _root.z.p.v & 3 => {id: p, type: whole, size: 3} => 7a02787761626364656667686970 => {"k":{"b":122,"x":120},"z":{"p":{"v":2,"w":"7877","e":""}}}
        _root.z.p[1].v & 3 => {id: p, type: part, repeat: expr, repeat-expr: 2} => 7a02787761626364656667686970 => {"k":{"b":122,"x":2},"z":{"p":[{"v":2,"w":"7877"},{"v":97,"w":"6263"}]}}
        b & 1 == 0 ? _root.z.p[0].v : 5 => {id: p, type: part, repeat: eos} => 7a027877616263 => {"k":{"b":122,"x":120},"z":{"p":[{"v":2,"w":"7877"},{"v":97,"w":"6263"}]}}
        b & 1 == 0 ? _root.z.p[0].v : 5 => {id: p, type: part, repeat: eos} => 7b027877616263 => {"k":{"b":123,"x":98},"z":{"p":[{"v":2,"w":"7877"},{"v":97,"w":"6263"}]}}
        "#,
        |cells| match cells {
            [pos, seq, input] => {
                let source = source.replacen('$', pos, 1).replacen('$', seq, 1);
                agreed(&parsers(&source, &functions), &bytes(input)).unwrap_or("no match".into())
            }
            _ => panic!("so many cells: {cells:?}"),
        },
    );
}

/// Where a value is made of what a function makes, or may be another one by
/// the time that the function asks for it, the instance is left unread: of
/// each, whether it is read.
#[test]
fn what_a_function_may_change_is_not_read_ahead_of_it() {
    let source = "
meta: {id: t}
seq: [{id: k, type: kid}, {id: many, type: u1, repeat: expr, repeat-expr: 2}, {id: z, type: nest}]
instances: {far: {pos: 4, type: u1}}
types:
  kid: {seq: [{id: b, type: u1}], instances: {x: {pos: '_root.z.$ & 3', type: u1}}}
  nest: {seq: [$], instances: {twice: {value: 2 * u}, so_far: {value: _root.many.size}, one: {pos: 1, type: u1}, there: {pos: 1, type: part}}}
  asks: {seq: [{id: a, type: b3}, {id: b, type: b4, if: _root.far == 97}]}
  part: {seq: [{id: v, type: u1}, {id: w, size: 2, process: same(_root.k)}]}
";
    let functions = functions().with("same", |_| Ok(Box::new(|bytes: &[u8]| Ok(bytes.to_vec()))));
    table(
        "
        # As a reference, by a computed value, and by an instance.
        twice => {id: w, size: 1, process: same(_root.k)}, {id: u, type: u1} => true
        one => {id: w, size: 1, process: same(_root.k)}, {id: u, type: u1} => true
        # By what the function makes, by its name or through the structure.
        w.length => {id: w, size: 1, process: same(_root.k)}, {id: u, type: u1} => false
        u => {id: w, size: 1, process: same(_root.k)}, {id: u, type: u1, if: _root.z.w.length == 1} => false
        u => {id: w, size: 1, process: same(_root.k)}, {id: i, size: w.length}, {id: u, type: u1} => false
        # What the function makes is checked, or ends an array.
        u => {id: w, size: 1, valid: {expr: _.length == 1}, process: same(_root.k)}, {id: u, type: u1} => false
        u => {id: w, size: 1, repeat: until, repeat-until: _.length == 1, process: same(_root.k)}, {id: u, type: u1} => false
        # By a structure that is read elsewhere, which may ask for anything.
        there.v => {id: w, size: 1, process: same(_root.k)}, {id: u, type: u1} => false
        # By the elements that an array has so far, and not by the first.
        so_far => {id: w, size: 1, process: same(_root.k)}, {id: u, type: u1} => false
        p.size => {id: p, type: part, repeat: expr, repeat-expr: 3}, {id: u, type: u1} => false
        p.last.v => {id: p, type: part, repeat: expr, repeat-expr: 2}, {id: u, type: u1} => false
        p.first.v => {id: p, type: part, repeat: expr, repeat-expr: 2}, {id: u, type: u1} => true
        # By what comes after a structure that has the stream forget a byte.
        u => {id: i, type: b3}, {id: p, size: 1, type: asks, process: same(_root.k)}, {id: q, type: b3}, {id: r, type: b2, if: _root.far == 97}, {id: u, type: u1}, {id: w, size: 0} => false
        ",
        |cells| match cells {
            [value, seq] => {
                let source = source.replacen('$', value, 1).replacen('$', seq, 1);
                let read = agreed(&parsers(&source, &functions), b"z\x01\x02\x02xwabcdefghij");
                read.expect("a match").contains("\"x\":").to_string()
            }
            _ => panic!("so many cells: {cells:?}"),
        },
    );
}

/// The function is handed the instance with the rest of the structure, and
/// is called once for each field.
#[test]
fn a_function_is_called_once_all_that_it_is_handed_is_there() {
    let source = "
meta: {id: t}
seq: [{id: k, type: kid}, {id: z, type: nest}]
types:
  kid: {seq: [{id: b, type: u1}], instances: {x: {pos: '_root.z.p[1].v', type: u1}}}
  nest: {seq: [{id: p, type: part, repeat: expr, repeat-expr: 2}]}
  part: {seq: [{id: v, type: u1}, {id: w, size: 1, process: counted(_root.k)}]}
";
    let calls = Arc::new(AtomicUsize::new(0));
    let counted = Arc::clone(&calls);
    let functions = trame_cli::Functions::new().with("counted", move |args| {
        counted.fetch_add(1, Ordering::Relaxed);
        let [trame_cli::Arg::Tree(tree)] = args else {
            return Err("it takes a structure".into());
        };
        assert_eq!(tree.to_json(), r#"{"b":122,"x":9}"#);
        Ok(Box::new(|bytes: &[u8]| Ok(bytes.to_vec())))
    });
    for parser in parsers(source, &functions) {
        calls.store(0, Ordering::Relaxed);
        let (_, data) = parser.parse(&[122, 9, 7, 1, 8]).unwrap().unwrap();
        assert_eq!(
            data,
            r#"{"k":{"b":122,"x":9},"z":{"p":[{"v":9,"w":"07"},{"v":1,"w":"08"}]}}"#
        );
        assert_eq!(calls.load(Ordering::Relaxed), 2);
    }
}
