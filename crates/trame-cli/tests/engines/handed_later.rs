//! Structures that a function is handed before they are read: what hands one
//! reads it again where it starts. The data in the tables is what the reader
//! that Kaitai's compiler writes gives for the same bytes, with the same
//! function.

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use trame_cli::{Arg, Functions};
use trame_testing::tables::{bytes, table};

use super::handed_trees::{agreed, parsers};

/// `tell` gives what it was handed, in place of the bytes that it decodes.
fn functions() -> Functions {
    Functions::new().with("tell", |args| {
        let all: Vec<String> = args.iter().map(|arg| format!("{arg:?}")).collect();
        let all = all.join(" ").replace('"', "'").into_bytes();
        Ok(Box::new(move |_: &[u8]| Ok(all.clone())))
    })
}

/// Holds the data of a description, of which the first `$` is the fields of
/// the second cell, and the other what the function is handed.
#[track_caller]
fn hands(source: &str, lines: &str) {
    let above = std::cell::RefCell::new(String::new());
    table(lines, |cells| {
        let (handed, fields, input) = match cells {
            [handed, fields, input] => {
                *above.borrow_mut() = fields.to_string();
                (handed, fields.to_string(), input)
            }
            [handed, input] => (handed, above.borrow().clone(), input),
            _ => panic!("so many cells: {cells:?}"),
        };
        // Only the types that it reads.
        let read = |line: &&str| match line.trim().split_once(": {seq") {
            Some((ty @ ("nest" | "deep" | "near"), _)) => fields.contains(ty),
            Some(("less", _)) => fields.contains("near"),
            _ => true,
        };
        let source: Vec<&str> = source.lines().filter(read).collect();
        let source = source.join("\n");
        let source = source.replacen('$', &fields, 1).replace('$', handed);
        let data = agreed(&parsers(&source, &functions()), &bytes(input));
        data.unwrap_or_else(|| "no match".into())
    });
}

#[test]
fn a_structure_that_is_read_later_is_handed_as_it_will_be() {
    hands(
        "
meta: {id: t, bit-endian: be}
seq: [{id: k, type: kid}, $]
types:
  words: {seq: [{id: w, type: str, size-eos: true, encoding: ASCII}]}
  kid: {seq: [{id: b, type: u1}], instances: {x: {pos: 0, size: 0, type: words, process: 'tell($)'}}}
  sub: {seq: [{id: q, type: u1}, {id: s, size: q & 1}], instances: {c: {value: q + 1}, d: {pos: 1, type: u1}}}
  inner: {seq: [{id: i, type: u1}], instances: {f: {value: i + _parent.o}}}
  outer: {seq: [{id: o, type: u1}, {id: l, type: inner}], instances: {g: {value: l.f + 1}, h: {value: 2 + l.i}}}
  sized: {seq: [{id: q, type: u1}, {id: l, type: least}], instances: {h: {value: _io.size}}}
  least: {seq: [{id: i, type: u1}], instances: {f: {value: _parent._io.size}}}
  given: {params: [{id: n, type: u1}], seq: [{id: q, type: u1}, {id: s, size: n & 3}]}
  bits: {seq: [{id: q, type: b4}, {id: r, type: b4}]}
",
        r#"
        _root.z => {id: z, type: sub} => 017a7978776162636465 => {"k":{"b":1,"x":{"w":"Tree({'q':122,'s':x'','c':123,'d':122})"}},"z":{"q":122,"s":"","c":123,"d":122}}
        => 020102030405060708 => {"k":{"b":2,"x":{"w":"Tree({'q':1,'s':x'02','c':2,'d':1})"}},"z":{"q":1,"s":"02","c":2,"d":1}}
        _parent.z => {id: z, type: sub} => 017a7978776162636465 => {"k":{"b":1,"x":{"w":"Tree({'q':122,'s':x'','c':123,'d':122})"}},"z":{"q":122,"s":"","c":123,"d":122}}
        b, _root.z, _root.z.q => {id: z, type: sub} => 017a7978776162636465 => {"k":{"b":1,"x":{"w":"Int(1) Tree({'q':122,'s':x'','c':123,'d':122}) Int(122)"}},"z":{"q":122,"s":"","c":123,"d":122}}
        _root.z => {id: y, type: u1}, {id: z, type: sub}, {id: j, type: kid} => 017a7978776162636465 => {"k":{"b":1,"x":{"w":"Tree({'q':121,'s':x'78','c':122,'d':122})"}},"y":122,"z":{"q":121,"s":"78","c":122,"d":122},"j":{"b":119,"x":{"w":"Tree({'q':121,'s':x'78','c':122,'d':122})"}}}
        _root.z => {id: z, type: sub}, {id: j, type: kid, repeat: expr, repeat-expr: 2} => 017a7978776162636465 => {"k":{"b":1,"x":{"w":"Tree({'q':122,'s':x'','c':123,'d':122})"}},"z":{"q":122,"s":"","c":123,"d":122},"j":[{"b":121,"x":{"w":"Tree({'q':122,'s':x'','c':123,'d':122})"}},{"b":120,"x":{"w":"Tree({'q':122,'s':x'','c':123,'d':122})"}}]}
        [_root.z, _root.y] => {id: y, type: sub}, {id: z, type: sub} => 017a7978776162636465 => {"k":{"b":1,"x":{"w":"List([Tree({'q':121,'s':x'78','c':122,'d':122}), Tree({'q':122,'s':x'','c':123,'d':122})])"}},"y":{"q":122,"s":"","c":123,"d":122},"z":{"q":121,"s":"78","c":122,"d":122}}
        b == 1 ? _root.z : _root.y => {id: y, type: sub}, {id: z, type: sub} => 017a7978776162636465 => {"k":{"b":1,"x":{"w":"Tree({'q':121,'s':x'78','c':122,'d':122})"}},"y":{"q":122,"s":"","c":123,"d":122},"z":{"q":121,"s":"78","c":122,"d":122}}
        => 020102030405060708 => {"k":{"b":2,"x":{"w":"Tree({'q':1,'s':x'02','c':2,'d':1})"}},"y":{"q":1,"s":"02","c":2,"d":1},"z":{"q":3,"s":"04","c":4,"d":1}}
        [b == 1 ? _root.z : _root.y] => {id: y, type: sub}, {id: z, type: sub} => 017a7978776162636465 => {"k":{"b":1,"x":{"w":"List([Tree({'q':121,'s':x'78','c':122,'d':122})])"}},"y":{"q":122,"s":"","c":123,"d":122},"z":{"q":121,"s":"78","c":122,"d":122}}
        _root.z => {id: y, type: u1}, {id: z, type: outer} => 017a7978776162636465 => {"k":{"b":1,"x":{"w":"Tree({'o':121,'l':{'i':120,'f':241},'g':242,'h':122})"}},"y":122,"z":{"o":121,"l":{"i":120,"f":241},"g":242,"h":122}}
        _root.z => {id: y, type: u1}, {id: z, type: bits} => 017a7978776162636465 => {"k":{"b":1,"x":{"w":"Tree({'q':7,'r':9})"}},"y":122,"z":{"q":7,"r":9}}
        _root.z => {id: y, type: u1}, {id: z, type: sub, size: k.b + 1} => 017a7978776162636465 => {"k":{"b":1,"x":{"w":"Tree({'q':121,'s':x'78','c':122,'d':120})"}},"y":122,"z":{"q":121,"s":"78","c":122,"d":120}}
        _root.z => {id: y, type: u1}, {id: z, type: sized, size: y & 6 + 2} => 017a7978776162636465 => {"k":{"b":1,"x":{"w":"Tree({'q':121,'l':{'i':120,'f':8},'h':8})"}},"y":122,"z":{"q":121,"l":{"i":120,"f":8},"h":8}}
        _root.z => {id: y, type: u1}, {id: z, type: given(k.b)} => 017a7978776162636465 => {"k":{"b":1,"x":{"w":"Tree({'q':121,'s':x'78'})"}},"y":122,"z":{"q":121,"s":"78"}}
        => 020102030405060708 => {"k":{"b":2,"x":{"w":"Tree({'q':2,'s':x'0304'})"}},"y":1,"z":{"q":2,"s":"0304"}}
        _root.z => {id: y, type: u1}, {id: z, type: given(_root.y)} => 017a7978776162636465 => {"k":{"b":1,"x":{"w":"Tree({'q':121,'s':x'7877'})"}},"y":122,"z":{"q":121,"s":"7877"}}
        _root.z => {id: y, type: u1}, {id: z, type: sub, if: k.b == 1} => 017a7978776162636465 => {"k":{"b":1,"x":{"w":"Tree({'q':121,'s':x'78','c':122,'d':122})"}},"y":122,"z":{"q":121,"s":"78","c":122,"d":122}}
        => 020102030405060708 => {"k":{"b":2},"y":1}
        _root.z => {id: y, type: u1}, {id: z, type: sub, if: y == 1} => 017a7978776162636465 => {"k":{"b":1},"y":122}
        => 020102030405060708 => {"k":{"b":2,"x":{"w":"Tree({'q':2,'s':x'','c':3,'d':1})"}},"y":1,"z":{"q":2,"s":"","c":3,"d":1}}
        "#,
    );
}

/// The one that hands it may be read in a stream of its own, and so may the
/// one that holds both.
#[test]
fn it_is_read_in_the_stream_and_for_the_structure_that_has_it() {
    hands(
        "
meta: {id: t}
seq: [{id: a, type: u1}, $]
types:
  words: {seq: [{id: w, type: str, size-eos: true, encoding: ASCII}]}
  kid: {seq: [{id: b, type: u1}], instances: {x: {pos: 0, size: 0, type: words, process: 'tell($)'}}}
  nest: {seq: [{id: k, type: kid}, {id: y, type: u1}, {id: z, type: sub}]}
  inner: {seq: [{id: v, size: 0}], instances: {f: {value: _parent.q + 1}}}
  near: {seq: [{id: y, type: u1}, {id: z, type: less}]}
  less: {seq: [{id: q, type: u1}]}
  deep: {seq: [{id: k, type: kid}]}
  sub: {seq: [{id: q, type: u1}, {id: s, size: _parent.y & 3}, {id: i, type: inner}], instances: {d: {pos: 1, type: u1}}}
",
        r#"
        _parent.z => {id: k, type: kid}, {id: y, type: u1}, {id: z, type: sub} => 0506020102030405060708 => {"a":5,"k":{"b":6,"x":{"w":"Tree({'q':1,'s':x'0203','i':{'v':x'','f':2},'d':6})"}},"y":2,"z":{"q":1,"s":"0203","i":{"v":"","f":2},"d":6}}
        _parent.z => {id: k, type: kid, size: 1}, {id: y, type: u1}, {id: z, type: sub} => 0506020102030405060708 => {"a":5,"k":{"b":6,"x":{"w":"Tree({'q':1,'s':x'0203','i':{'v':x'','f':2},'d':6})"}},"y":2,"z":{"q":1,"s":"0203","i":{"v":"","f":2},"d":6}}
        _parent.z => {id: n, type: nest} => 0506020102030405060708 => {"a":5,"n":{"k":{"b":6,"x":{"w":"Tree({'q':1,'s':x'0203','i':{'v':x'','f':2},'d':6})"}},"y":2,"z":{"q":1,"s":"0203","i":{"v":"","f":2},"d":6}}}
        _parent.z => {id: n, type: nest, size: 5}, {id: e, type: u1} => 0506020102030405060708 => {"a":5,"n":{"k":{"b":6,"x":{"w":"Tree({'q':1,'s':x'0203','i':{'v':x'','f':2},'d':2})"}},"y":2,"z":{"q":1,"s":"0203","i":{"v":"","f":2},"d":2}},"e":4}
        _parent.z => {id: n, type: nest, size: 5, repeat: expr, repeat-expr: 2} => 0506020102030405060708 => {"a":5,"n":[{"k":{"b":6,"x":{"w":"Tree({'q':1,'s':x'0203','i':{'v':x'','f':2},'d':2})"}},"y":2,"z":{"q":1,"s":"0203","i":{"v":"","f":2},"d":2}},{"k":{"b":4,"x":{"w":"Tree({'q':6,'s':x'07','i':{'v':x'','f':7},'d':5})"}},"y":5,"z":{"q":6,"s":"07","i":{"v":"","f":7},"d":5}}]}
        _root.z => {id: n, type: deep, size: 1}, {id: y, type: u1}, {id: z, type: sub} => 0506020102030405060708 => {"a":5,"n":{"k":{"b":6,"x":{"w":"Tree({'q':1,'s':x'0203','i':{'v':x'','f':2},'d':6})"}}},"y":2,"z":{"q":1,"s":"0203","i":{"v":"","f":2},"d":6}}
        _parent._parent.z => {id: n, type: deep}, {id: y, type: u1}, {id: z, type: sub} => 0506020102030405060708 => {"a":5,"n":{"k":{"b":6,"x":{"w":"Tree({'q':1,'s':x'0203','i':{'v':x'','f':2},'d':6})"}}},"y":2,"z":{"q":1,"s":"0203","i":{"v":"","f":2},"d":6}}
        _root.z, _root.n.z => {id: n, type: near}, {id: k, type: kid}, {id: y, type: u1}, {id: z, type: sub} => 0506020102030405060708 => {"a":5,"n":{"y":6,"z":{"q":2}},"k":{"b":1,"x":{"w":"Tree({'q':3,'s':x'0405','i':{'v':x'','f':4},'d':6}) Tree({'q':2})"}},"y":2,"z":{"q":3,"s":"0405","i":{"v":"","f":4},"d":6}}
        "#,
    );
}

/// Reading it again calls no function, and the one that is handed it is
/// called once for each field that says so.
#[test]
fn the_function_is_called_once_for_each_that_hands_it() {
    let source = "
meta: {id: t}
seq: [{id: k, type: kid, repeat: expr, repeat-expr: 2}, {id: z, type: sub}]
types:
  kid: {seq: [{id: b, type: u1}], instances: {x: {pos: 0, size: 1, process: counted(_root.z)}}}
  sub: {seq: [{id: q, type: u1}], instances: {c: {value: q + 1}}}
";
    let calls = Arc::new(AtomicUsize::new(0));
    let counted = Arc::clone(&calls);
    let functions = Functions::new().with("counted", move |args| {
        counted.fetch_add(1, Ordering::Relaxed);
        let [Arg::Tree(tree)] = args else {
            return Err("it takes a structure".into());
        };
        assert_eq!(tree.to_json(), r#"{"q":7,"c":8}"#);
        Ok(Box::new(|bytes: &[u8]| Ok(bytes.to_vec())))
    });
    for parser in parsers(source, &functions) {
        calls.store(0, Ordering::Relaxed);
        let (_, data) = parser.parse(&[5, 6, 7]).unwrap().unwrap();
        assert_eq!(
            data,
            r#"{"k":[{"b":5,"x":"05"},{"b":6,"x":"05"}],"z":{"q":7,"c":8}}"#
        );
        assert_eq!(calls.load(Ordering::Relaxed), 2);
    }
}
