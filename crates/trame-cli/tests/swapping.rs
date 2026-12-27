//! A file written back with elements that come and that go: what follows, what
//! stays, and what is refused.

use trame_cli::{Edit, Engine, Parser, given};
use trame_testing::engines::parsers;
use trame_testing::tables::{bytes, table};

mod holding;

/// What a file becomes: its bytes, then the fields that changed too, and the
/// bytes that no value says, or why it is not written. `+a[1] 7` is what comes,
/// `-a[1]` what goes, `a := 7` another value and `a: 7` one as a text.
fn swapped(parser: &Parser, input: &[u8], edits: &str) -> String {
    let all: Vec<(&str, &str)> = edits
        .split_terminator("; ")
        .map(|one| match one.split_at(1) {
            ("+", one) => one.split_once(' ').expect(one),
            ("-", one) => (one, ""),
            _ => one.split_once(" := ").or(one.split_once(": ")).expect(one),
        })
        .collect();
    let values: Vec<_> = all
        .iter()
        .map(|(_, value)| given::comes(value).unwrap_or_default())
        .collect();
    let edits: Vec<Edit> = edits
        .split_terminator("; ")
        .zip(all.iter().zip(&values))
        .map(|(one, ((path, text), value))| match &one[..1] {
            "+" => Edit::Add(path, value),
            "-" => Edit::Remove(path),
            _ if one.contains(" := ") => Edit::Put(path, value),
            _ => Edit::Set(path, text),
        })
        .collect();
    let written = match parser.edit(input, &edits) {
        Ok(written) => written,
        Err(why) => return why.to_string(),
    };
    let hex = written.bytes.iter().map(|byte| format!("{byte:02x}"));
    let followed = written.followed.iter();
    let paths = followed.map(|field| parser.path_of(&written.fields, *field));
    let unsaid = written.unsaid.iter();
    let unsaid =
        unsaid.map(|one| format!("({} unsaid from {} of {})", one.count, one.at, one.path));
    let unheld = written.unheld.iter().map(|one| format!("({one})"));
    let all = [hex.collect()].into_iter().chain(paths).chain(unsaid);
    let all = all.chain(unheld);
    all.collect::<Vec<String>>().join(" ")
}

#[track_caller]
fn swaps(lines: &str) {
    table(lines, |cells| {
        let [part, input, edits] = cells else {
            panic!("so many cells: {cells:?}");
        };
        let source = format!("{{meta: {{id: t, endian: be, encoding: ASCII}}, {part}}}");
        let input = bytes(input);
        let [first, others @ ..] = parsers(&source).map(|parser| swapped(&parser, &input, edits));
        assert!(
            others.iter().all(|other| *other == first),
            "{part}: {others:?}"
        );
        first
    });
}

#[test]
fn an_element_comes_and_another_goes() {
    swaps(
        "
        ## What the description works out is found in what comes too.
        seq: [{id: n, type: u1}, {id: a, type: a, repeat: expr, repeat-expr: n}], types: {a: {seq: [{id: t, type: u1}, {id: x, type: u1, if: is_long}, {id: y, type: u1}], instances: {is_long: {value: t > 5}, twice: {value: t * 2}}}} => 02 060102 0103 => +a[1] {t: 2, y: 9} => 0306010202090103 n
        => 02 060102 0103 => +a[1] {t: 9, x: 8, y: 7}; -a[0] => 020908070103
        => 02 060102 0103 => a[0].t: 1; -a[0].x => 0201020103
        => 02 060102 0103 => a[1].t: 7; +a[1].x 5 => 02060102070503
        => 02 060102 0103 => +a[1].x 5 => a[1].x is there, and its condition does not hold: is_long, where is_long is false: several numbers would say it
        ## A type that is in itself, of which the first structure is one.
        seq: [{id: v, type: u1}, {id: n, type: u1}, {id: k, type: t, repeat: expr, repeat-expr: n}] => 01 01 02 00 => +k[0] {v: 5, k: [{v: 6, k: []}]} => 0102050106000200 n k[0].n k[0].k[0].n
        => 01 01 02 00 => +k[0].k[] {v: 5, k: []}; v: 9 => 090102010500 k[0].n k[0].k[0].n
        ## An instance with no position goes with what asks for it, or ends what holds it.
        seq: [{id: n, type: u1}, {id: a, type: p, repeat: expr, repeat-expr: n}, {id: e, type: u1}], types: {p: {seq: [{id: q, type: u1}, {id: c, type: u1, if: w == 5}], instances: {w: {type: u1}}}} => 02 010506 0207 ee => +a[1] {q: 3, c: 8, w: 5} => 030105060305080207ee n
        => 02 010506 0207 ee => +a[] {q: 3, w: 4}; -a[0] => 0202070304ee
        => 02 010506 0207 ee => +a[1] {q: 3, c: 8} => 030105060305080207ee n a[1].w
        => 02 010506 0207 ee => -a[0].c => a[0].c is not there, and its condition holds: (w == 5), where w is 5: several numbers would say it
        seq: [{id: n, type: u1}, {id: a, type: p, size: 2, repeat: expr, repeat-expr: n}, {id: e, type: u1}], types: {p: {seq: [{id: q, type: u1}], instances: {w: {type: u1}}}} => 02 0105 0206 ee => +a[1] {q: 3, w: 7}; -a[0] => 0203070206ee
        ## What is decoded from no byte stays before what comes there.
        seq: [{id: n, type: u1}, {id: v, size: 0, process: xor(1)}, {id: k, type: u1, repeat: expr, repeat-expr: n}] => 00 => +k[0] 5 => 0105 n
        seq: [{id: n, type: u1}, {id: k, type: u1, repeat: expr, repeat-expr: n}, {id: v, size: 0, process: xor(1)}, {id: e, type: u1}] => 00 ee => +k[0] 5; e: 7 => 010507 n
        ## What has another key is encoded again where nothing else follows.
        seq: [{id: a, type: u1, repeat: until, repeat-until: _ == 0}, {id: b, size-eos: true, process: xor(a.size)}] => 0100 0706 => -a[0] => 000405
        => 0100 0706 => +a[0] 3 => 0301000607
        ## An array of numbers is one field.
        seq: [{id: n, type: u1}, {id: a, type: u2, repeat: expr, repeat-expr: n}, {id: e, type: u1}] => 02 0001 0002 ee => +a[1] 9 => 03000100090002ee n
        => 02 0001 0002 ee => +a[] 9; +a[0] 7; +a[0] 8 => 0500070008000100020009ee n
        => 02 0001 0002 ee => -a[0]; a[1]: 5 => 010005ee n
        => 02 0001 0002 ee => -a[-1]; -a[-2] => 00ee n
        => 02 0001 0002 ee => -a[1]; +a[1] 9 => 0200010009ee
        => 00 ee => +a[0] 9 => 010009ee n
        => 02 0001 0002 ee => +a[3] 9 => a[3]: the list has 2 elements
        => 02 0001 0002 ee => -a[2] => a[2]: a has no [2]
        => 02 0001 0002 ee => -a[1]; -a[1] => a[1]: it is taken out twice, or is another too
        => 02 0001 0002 ee => -a[1]; a[1]: 5 => a[1]: it is taken out or is another, and a value of it is changed
        => 02 0001 0002 ee => +a[1] x => a[1]: a whole number is asked for
        => 02 0001 0002 ee => +a[1] 70000 => a[1]: 70000 does not fit in u2be
        => 02 0001 0002 ee => n: 2; +a[1] 9 => n is asked to be 3 by the number of elements of a, and to be something else
        => 02 0001 0002 ee => n: 3; +a[1] 9 => 03000100090002ee
        => 02 0001 0002 ee => a[1] := 9; a[0]: 3 => 0200030009ee
        => 02 0001 0002 ee => a := [4, 5, 6] => 03000400050006ee n
        ## Structures, whose size is said by one of them.
        seq: [{id: n, type: u1}, {id: a, type: a, repeat: expr, repeat-expr: n}, {id: e, type: u1}], types: {a: {seq: [{id: l, type: u1}, {id: t, type: str, size: l}]}} => 02 01 'x' 02 'yz' ee => +a[1] {t: abc} => 0301780361626302797aee n a[1].l
        => 02 01 'x' 02 'yz' ee => +a[1] {l: 3, t: abc} => 0301780361626302797aee n
        => 02 01 'x' 02 'yz' ee => +a[1] {l: 4, t: abc} => a[1].l: 4 is given, and 3 follows from the rest
        => 02 01 'x' 02 'yz' ee => +a[1] {l: 3} => a[1].t: it is not given
        => 02 01 'x' 02 'yz' ee => +a[1] {t: abc, u: 1} => a[1].u: the description has no such field
        => 02 01 'x' 02 'yz' ee => +a[] {t: ''}; -a[0]; a[1].t: abcd => 02046162636400ee a[0].l a[1].l
        => 02 01 'x' 02 'yz' ee => a[0] := {t: abc} => 020361626302797aee a[0].l
        => 02 01 'x' 02 'yz' ee => a[0] := {t: abc}; a[0].t: x => a[0]: it is taken out or is another, and a value of it is changed
        => 02 01 'x' 02 'yz' ee => -a[0]; -a[1] => 00ee n
        => 00 ee => +a[] {t: x}; +a[0] {t: ''} => 02017800ee n a[0].l a[1].l
        => 02 01 'x' 02 'yz' ee => a := [{t: q}] => 010171ee n a[0].l
        => 02 01 'x' 02 'yz' ee => a := []; +a[0] {t: a} => a[0]: what it is in is taken out, or is another
        => 02 01 'x' 02 'yz' ee => +a[1].t[0] 5 => a[1].t[0]: no list has it
        => 02 01 'x' 02 'yz' ee => -a[1].l => a[1].l: it has no condition: it is always there
        => 02 01 'x' 02 'yz' ee => -a[1].z => a[1].z: it is not there
        => 02 01 'x' 02 'yz' ee => -n => n: it has no condition: it is always there
        ## Texts that end with a zero, bytes and numbers.
        seq: [{id: a, type: strz, repeat: eos}] => 'a' 00 'bc' 00 => +a[1] xyz; -a[0] => 78797a00626300
        => 'a' 00 'bc' 00 => +a[] '' => 610062630000
        => 'a' 00 'bc' 00 => -a[1] => 6100
        ## What a list holds may be a list.
        seq: [{id: n, type: u1}, {id: a, type: a, repeat: expr, repeat-expr: n}], types: {a: {seq: [{id: m, type: u1}, {id: b, type: b, repeat: expr, repeat-expr: m}]}, b: {seq: [{id: c, type: u1}, {id: d, type: u1}]}} => 02 01 0102 02 0304 0506 => +a[0].b[] {c: 7, d: 8}; -a[1].b[0] => 020201020708010506 a[0].m a[1].m
        => 02 01 0102 02 0304 0506 => +a[1] {b: [{c: 7, d: 8}, {c: 9, d: 9}]}; -a[1].b[1] => 030101020207080909010304 n a[1].m a[2].m
        => 02 01 0102 02 0304 0506 => -a[1]; -a[1].b[1] => a[1].b[1]: what it is in is taken out, or is another
        => 02 01 0102 02 0304 0506 => -a[1].b[1]; -a[1] => a[1].b[1]: what it is in is taken out, or is another
        ",
    );
}

#[test]
fn what_measures_a_list_follows() {
    swaps(
        "
        ## The size of what holds it, and a position after it.
        seq: [{id: l, type: u1}, {id: b, size: l, type: b}, {id: at, type: u1}, {id: c, type: u1}], instances: {d: {pos: at, type: u1}}, types: {b: {seq: [{id: a, type: a, repeat: eos}]}, a: {seq: [{id: x, type: u1}, {id: y, type: u1}]}} => 02 0102 04 09 => +b.a[0] {x: 7, y: 8} => 04070801020609 l at
        => 02 0102 04 09 => -b.a[0] => 000209 l at
        ## A size that no field says, and the room that is left in it.
        seq: [{id: n, type: u1}, {id: b, size: 5, type: b}, {id: c, type: u1}], types: {b: {seq: [{id: a, type: u1, repeat: expr, repeat-expr: _root.n}]}} => 02 0102 000000 09 => +b.a[] 7 => b would take 6 bytes, and its size is 5: no field of the file says it
        ## What ends it.
        seq: [{id: a, type: a, repeat: until, repeat-until: _.last}, {id: e, type: u1}], types: {a: {seq: [{id: last, type: b1}, {id: v, type: b7}]}} => 01 82 ee => +a[0] {v: 5} => 050182ee a[0].last
        => 01 82 ee => +a[] {v: 5} => 010285ee a[1].last a[2].last
        => 01 82 ee => -a[1] => 81ee a[0].last
        => 01 82 ee => -a[0]; -a[1] => with these values the file would not be what the description says
        => 01 82 ee => +a[0] {last: true, v: 5} => a[0] is not the last, and what ends its list holds: _.last, where _.last is true
        seq: [{id: a, type: u1, repeat: until, repeat-until: _ == 0}] => 010200 => +a[1] 7 => 01070200
        => 010200 => +a[] 7 => a[2] is not the last, and what ends its list holds: (_ == 0), where _ is 0: several numbers would say it
        => 010200 => -a[2] => 0100 a
        ## What is encoded, and streams in the elements.
        seq: [{id: n, type: u1}, {id: b, size: n, process: xor(0x0f), type: b}, {id: c, type: u1}], types: {b: {seq: [{id: a, type: strz, repeat: eos}]}} => 04 6e0f6d0f 09 => +b.a[1] c; -b.a[0] => 046c0f6d0f09
        => 04 6e0f6d0f 09 => +b.a[1] c => 066e0f6c0f6d0f09 n
        seq: [{id: a, type: a, repeat: eos}], types: {a: {seq: [{id: n, type: u1}, {id: b, size: n, process: xor(0x0f), type: b}]}, b: {seq: [{id: t, size: 1}, {id: u, size-eos: true, process: xor(0xff)}]}} => 02 0e0f 03 0d0e0f => +a[1] {b: {t: '05', u: '0607'}} => 020e0f030af6f7030d0e0f a[1].n
        => 02 0e0f 03 0d0e0f => -a[0]; a[1].b.u: aa => 020d5a a[0].n
        => 02 0e0f 03 0d0e0f => a[0] := {b: {t: '05', u: ''}}; +a[] {b: {t: '00', u: '00'}} => 010a030d0e0f020ff0 a[0].n a[2].n
        ## A checksum of what holds it, and one in each.
        seq: [{id: n, type: u1}, {id: b, size: n, type: b}, {id: s, type: u1, -relation: {checksum: sum, field: b}}], types: {b: {seq: [{id: a, type: u1, repeat: eos}]}} => 02 0102 03 => +b.a[] 9 => 030102090c n s
        => 02 0102 04 => +b.a[] 9 => 030102090c n s
        => 02 0102 03 => +b.a[] 9; s: 3 => s is given 3, and 0x0c follows from the rest
        seq: [{id: a, type: a, repeat: eos}], types: {a: {seq: [{id: b, type: u1}, {id: c, type: u1, -relation: {checksum: sum, field: b}}]}} => 0101 0202 => +a[1] {b: 5}; -a[0] => 05050202 a[0].c
        => 0101 0202 => +a[1] {b: 5, c: 6} => a[1].c: 6 is given, and 5 follows from the rest
        => 0101 0202 => +a[1] {b: 5, c: 6, _rest: {unheld: {c: ['6', '5']}}} => 010105060202 (a[1].c is 0x06, and should be 0x05)
        => 0101 0202 => +a[1] {b: 5, c: 6, _rest: {unheld: {c: ['6', '7']}}} => a[1].c: 6 is given, and 5 follows from the rest
        ## What no value says of what comes.
        seq: [{id: a, type: a, size: 4, repeat: eos}], types: {a: {seq: [{id: b, type: u1}]}} => 01020304 05060708 => +a[] {b: 9}; +a[1] {b: 7}; -a[0] => 070000000506070809000000 (3 unsaid from 1 of a[2]) (3 unsaid from 1 of a[0])
        => 01020304 05060708 => +a[1] {b: 9, _rest: {after: '0a0b0c'}} => 01020304090a0b0c05060708
        => 01020304 05060708 => +a[1] {b: 9, _rest: {after: '0a0b0c0d'}} => a[1]._rest: 4 bytes that no value says are given, and there is room for 3 bytes
        => 01020304 05060708 => +a[1] {b: 9, _rest: {of: 1}} => a[1]._rest: the description has no such field
        ",
    );
}

#[test]
fn a_field_that_a_condition_says_comes_and_goes() {
    swaps(
        "
        seq: [{id: has, type: u1}, {id: a, type: u2, if: has != 0}, {id: b, type: u1}] => 01 0002 09 => -a => 0009 has
        => 00 09 => +a 5 => a is there, and its condition does not hold: (has != 0), where has is 0: several numbers would say it
        => 00 09 => +a 5; has: 3 => 03000509
        => 00 09 => +a 5; has: 0 => a is there, and its condition does not hold: (has != 0), where has is 0
        => 01 0002 09 => +a 5 => a: it is there already
        => 00 09 => -a => a: it is not there
        => 00 09 => a := 5 => a: the file has no a
        => 01 0002 09 => a := 5 => 01000509
        => 01 0002 09 => -b => b: it has no condition: it is always there
        => 01 0002 09 => +c 5 => c: the description has no such field
        seq: [{id: f, type: u1}, {id: s, type: strz, if: f & 1 != 0}, {id: a, type: a, if: f & 2 != 0}, {id: l, type: a, repeat: expr, repeat-expr: 2, if: f & 4 != 0}], types: {a: {seq: [{id: x, type: u1}, {id: y, type: u1}]}} => 01 'ab' 00 => +a {x: 1, y: 2} => 036162000102 f
        => 01 'ab' 00 => -s; +l [{x: 1, y: 2}, {x: 3, y: 4}] => 0401020304 f
        => 01 'ab' 00 => +l [{x: 1, y: 2}] => l would have 1 element, and its number of elements is 2: no field of the file says it
        => 07 'ab' 00 0102 03040506 => -a => 0561620003040506 f
        => 07 'ab' 00 0102 03040506 => -a; -s; -l => 00 f
        => 00 => +s abc; +l [{x: 1, y: 2}, {x: 3, y: 4}]; +a {x: 5, y: 6} => 0761626300050601020304 f
        ## In an element.
        seq: [{id: a, type: a, repeat: eos}], types: {a: {seq: [{id: k, type: b1}, {id: r, type: b7}, {id: v, type: u1, if: k}]}} => 81 07 02 => +a[1].v 9; -a[0].v => 018209 a[0].k a[1].k
        ",
    );
}

/// A structure that holds nothing says nothing of its type, and a text in
/// no encoding chooses none: a file with such a one is read, and nothing comes
/// in a structure whose type is not known. That is said, and of which one.
#[test]
fn nothing_comes_in_a_structure_whose_type_is_not_known() {
    swaps(
        r#"
        seq: [{id: n, type: u1}, {id: s, type: str, size: 1}, {id: x, type: {switch-on: s, cases: {'"a"': g, _: h}}}, {id: r, size-eos: true}], types: {g: {seq: []}, h: {seq: [{id: y, type: u1, if: _root.n == 77}]}} => 02 'b' 05 => +x.y 9 => 4d620905 n
        => 02 ff 05 => +x.y 9 => x.y: the type of x is not known: invalid ASCII text
        => 02 ff 05 => +x.z 9 => x.z: the type of x is not known: invalid ASCII text
        => 02 ff 05 => -x.y => x.y: it is not there
        => 02 ff 05 => r: 0607 => 02ff0607
        ## In a list, each one.
        seq: [{id: n, type: u1}, {id: s, type: str, size: 1}, {id: x, type: {switch-on: s, cases: {'"a"': g, _: h}}, repeat: expr, repeat-expr: 2}], types: {g: {seq: []}, h: {seq: [{id: y, type: u1, if: _root.n == 77}]}} => 02 ff => +x[0].y 9 => x[0].y: the type of x[0] is not known: invalid ASCII text
        => 02 ff => +x[1].y 9 => x[1].y: the type of x[1] is not known: invalid ASCII text
        ## Each element is asked as the one that it is.
        seq: [{id: n, type: u1}, {id: k, type: str, size: 1, repeat: expr, repeat-expr: 2}, {id: x, type: {switch-on: 'k[_index]', cases: {'"a"': g, _: h}}, repeat: expr, repeat-expr: 2}], types: {g: {seq: []}, h: {seq: [{id: y, type: u1, if: _root.n == 77}]}} => 02 'b' ff => +x[1].y 9 => x[1].y: the type of x[1] is not known: invalid ASCII text
        => 02 ff 'b' => +x[0].y 9 => x[0].y: the type of x[0] is not known: invalid ASCII text
        ## In another structure, alone and in a list, after one that is known and before one.
        seq: [{id: n, type: u1}, {id: o, type: o, repeat: expr, repeat-expr: 2}], types: {o: {seq: [{id: s, type: str, size: 1}, {id: k, type: u1}, {id: x, type: {switch-on: s, cases: {'"a"': g, _: h}}}, {id: l, type: {switch-on: s, cases: {'"a"': g, _: i}}, repeat: expr, repeat-expr: 2}]}, g: {seq: []}, h: {seq: [{id: y, type: u1, if: _parent.k == 77}]}, i: {seq: [{id: y, type: u1, if: _root.n == 78}]}} => 02 'b' 01 ff 01 => +o[0].x.y 9 => 02624d09ff01 o[0].k
        => 02 'b' 01 ff 01 => +o[1].x.y 9 => o[1].x.y: the type of o[1].x is not known: invalid ASCII text
        => 02 'b' 01 ff 01 => +o[1].l[0].y 9 => o[1].l[0].y: the type of o[1].l[0] is not known: invalid ASCII text
        => 02 'b' 01 ff 01 => +o[1].l[1].y 9 => o[1].l[1].y: the type of o[1].l[1] is not known: invalid ASCII text
        => 02 ff 01 'b' 01 => +o[0].l[1].y 9 => o[0].l[1].y: the type of o[0].l[1] is not known: invalid ASCII text
        => 02 ff 01 'b' 01 => +o[1].x.y 9 => 02ff01624d09 o[1].k
        "#,
    );
}

/// What cannot be done, and why.
#[test]
fn what_would_move_what_is_shared_is_refused() {
    swaps(
        "
        ## Bits.
        seq: [{id: a, type: b4, repeat: expr, repeat-expr: 2}, {id: b, type: u1}] => 12 03 => +a[1] 5 => a[1]: its bytes are also those of another field
        => 12 03 => -a[0] => a[0]: its bytes are also those of another field
        ## What stands elsewhere.
        seq: [{id: n, type: u1}, {id: a, type: a, repeat: expr, repeat-expr: n}, {id: d, type: u1}], types: {a: {seq: [{id: at, type: u1}], instances: {v: {pos: at, type: u1}}}} => 01 02 07 => -a[0] => a[0].v: it stands elsewhere than what holds it, which cannot go
        => 01 02 07 => +a[] {at: 2, v: 7} => a[1].v: it stands at a position, and only what stands in its place is added
        ## What another field reads again.
        seq: [{id: a, type: a, repeat: eos}], types: {a: {seq: [{id: x, type: u1}, {id: y, type: u1}]}}, instances: {c: {pos: 0, type: u1}} => 0102 0304 => -a[0] => c: its bytes are also those of another field
        => 0102 0304 => -a[1] => 0102
        ## What says how many there are is read again too.
        seq: [{id: n, type: u1}, {id: a, type: u1, repeat: expr, repeat-expr: n}], instances: {h: {pos: 0, type: u1}} => 01 07 => +a[1] 9 => 020709 n h
        ## What stands after, by a position, was read before what comes.
        seq: [{id: n, type: u1}, {id: r, type: r}, {id: a, type: u1, repeat: expr, repeat-expr: n}], types: {r: {seq: [{id: at, type: u1}], instances: {b: {pos: at, size: 2}}}} => 01 03 07 'ab' => +a[1] 9 => 020407096162 n r.at
        => 01 03 07 'ab' => +a[0] 9 => 020409076162 n r.at
        => 00 02 'ab' => +a[] 9 => 0103096162 n r.at
        seq: [{id: n, type: u1}, {id: a, type: u1, repeat: expr, repeat-expr: n}], instances: {b: {pos: 1, size: 2}} => 01 07 'ab' => +a[1] 9 => b: its bytes are also those of another field
        => 01 07 'ab' => +a[0] 9 => b would stand at 2, and its position is 1: no field of the file says it
        => 00 'ab' => +a[0] 9 => b would stand at 2, and its position is 1: no field of the file says it
        seq: [{id: r, type: r}, {id: n, type: u1}, {id: a, type: u1, repeat: expr, repeat-expr: n}, {id: z, type: u1}], types: {r: {seq: [{id: at, type: u1}], instances: {b: {pos: at, size: 2, io: _root._io}}}} => 02 00 01 02 => +a[] 9 => r.b would take 3 bytes, and its size is 2: no field of the file says it
        => 02 01 07 01 02 => -a[0] => r.b: its bytes are also those of another field
        ## Bits that no field takes, and what is given beside what has none.
        seq: [{id: a, type: a, repeat: eos}], types: {a: {seq: [{id: y, type: b3}, {id: x, type: u1}]}} => 2001 4002 => +a[1] {x: 5, y: 7} => 2001e0054002 (1 unsaid from 0 of a[1])
        => 2001 4002 => +a[1] {x: 5, y: 7, _rest: {gaps: ['1f']}} => a[1]._rest: 1 byte that no value says are given, and there is no room for them
        ## What takes all that is left.
        seq: [{id: a, type: u1}, {id: b, size-eos: true}], instances: {c: {pos: 0, type: u1}} => 01 02 => -b => b: it has no condition: it is always there
        => 01 02 => -c => c: it stands at a position, and only what stands in its place is added or taken out
        => 01 02 => +d 1 => d: the description has no such field
        ## The bytes of one that nobody changed would be others: those of the element that comes.
        seq: [{id: n, type: u1}, {id: k, type: u1, repeat: expr, repeat-expr: n}, {id: x, size: 3}], instances: {p: {pos: 1, size: n}} => 01 07 050609 => +k[1] 3 => p: its bytes are also those of another field
        ",
    );
}

/// Texts in a file, and the composites that a description may be of.
#[test]
fn a_text_is_given_whole_and_a_composite_is_as_others_are() {
    let lines = r#"
        json => 0003 '[1]7;' 07 => body[0]: 22 => body[0]: body is a text, which is given whole
        => 0003 '[1]7;' 07 => body := [3, 4] => 00055b332c345d373b07 long
        => 0003 '[1]7;' 07 => body[0] := 5 => body[0]: body is a text, which is given whole
        => 0003 '[1]7;' 07 => +body[] 5 => body[]: body is a text, which is given whole
        => 0003 '[1]7;' 07 => -body[0] => body[0]: body is a text, which is given whole
        => 0007 '{"a":1}7;' 07 => body.a: 22 => body.a: body is a text, which is given whole
        => 0007 '{"a":1}7;' 07 => +body.b 5 => body.b: body is a text, which is given whole
        => 0003 '[1]7;' 07 => count: 12 => 00035b315d31323b07
        => 0003 '[1]7;' 07 => count: x => with these values the file would not be what the description says
        => 0003 '[1]7;' 07 => after: 12 => 00035b315d373b0c
        yaml => 0005 'a: 1' 0a '7;' 07 => body.a: 22 => body.a: body is a text, which is given whole
        => 0005 'a: 1' 0a '7;' 07 => body := {a: 22} => 0006613a2032320a373b07 long
        => 0005 'a: 1' 0a '7;' 07 => body.b.c: 22 => body.b.c: body is a text, which is given whole
        => 0003 '- a' '7;' 07 => +body[] 5 => body[]: body is a text, which is given whole
        lines => 0003 'a' 0a 'b' '7;' 07 => body := {lines: [{line: x}, {line: yz}], line: b}; after: 9 => 0006780a797a0a62373b09 long
        => 0003 'a' 0a 'b' '7;' 07 => body.lines[0].line: xyz => 000578797a0a62373b07 long
        => 0003 'a' 0a 'b' '7;' 07 => body.none: xyz => body.none: body has no none
        only json => '[1, 2]' => +[1] 5 => [1]: a path starts with a name
        => '{"a": [1, 2]}' => +a[1] 5 => a[1]: the file is a text, which is given whole
        => '{"a": [1, 2]}' => +b 5 => b: the file is a text, which is given whole
        => '{"a": [1, 2]}' => -a => a: the file is a text, which is given whole
        => '{"a": [1, 2]}' => a[0]: 5 => a[0]: the file is a text, which is given whole
        ## What composites are given.
        lists => 0100 00000005 0100 0100 'a' => +numbers.items[0] 7; -strings.items[0]; +strings.items[] {text: bc} => 02000000000700000005010002006263 numbers.count strings.items[0].length
        records => 01 0800 01000000 02000000 02 0500 0300 070809 => point.value := {x: 3, y: 4}; +bytes.value.items[1] 5 => 0108000300000004000000020600040007050809 bytes.length bytes.value.count
        pairs => 01 0002 00000003 00000004 => great.first := {is: {long: 5}}; small := {first: 6, second: 7} => 0600070000000500000004
        ## One of which it is not known what it is given has fields all the same,
        ## which are of no type that is known: nothing comes in it, nor in those.
        chosen => 02 'b' 05 06 => +x.is.y 9 => 02624d0906 x.is.v
        => 02 'b' 05 06 => +x.is.o.z 9 => 0262054d09 x.is.o.w
        => 02 ff 05 06 => +x.is.y 9 => x.is.y: the type of x.is is not known: unsupported structure whose type is not known
        => 02 ff 05 06 => +x.is.o.z 9 => x.is.o.z: the type of x.is.o is not known
        "#;
    table(lines, |cells| {
        let [name, input, edits] = cells else {
            panic!("so many cells: {cells:?}");
        };
        let library = holding::library(name);
        let input = bytes(input);
        let [first, others @ ..] = Engine::ALL.map(|engine| {
            let parser = Parser::new(&library, engine).unwrap();
            swapped(&parser, &input, edits)
        });
        assert!(others.iter().all(|other| *other == first), "{others:?}");
        first
    });
}

/// A list of structures that each hold the next: one that nests deep comes in
/// it, whatever the stack this runs on.
#[test]
fn what_comes_may_nest_deep() {
    let source = "{meta: {id: t}, seq: [{id: m, type: u1}, {id: a, type: t, repeat: expr, \
                  repeat-expr: m}], types: {t: {seq: [{id: n, type: u1}, {id: a, type: t, \
                  if: n != 0}]}}}";
    for deep in [1, 40, 200] {
        let comes = (1..deep).fold("{n: 0}".to_string(), |held, _| {
            format!("{{n: 1, a: {held}}}")
        });
        let mut file = vec![1; deep];
        file[deep - 1] = 0;
        let hex = file.iter().map(|byte| format!("{byte:02x}"));
        let made = format!("02{}00 m", hex.collect::<String>());
        for parser in parsers(source) {
            let edits = format!("+a[0] {comes}");
            assert_eq!(swapped(&parser, &[1, 0], &edits), made, "{deep}");
        }
    }
}
