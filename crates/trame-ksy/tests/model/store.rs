//! The stored form of a library.

use std::cell::Cell;

use trame_core::expr::{Expr, MAX_DEPTH, UnOp};
use trame_core::model::check::{Wrong, faults};
use trame_core::model::store::{
    Error, ErrorKind, MAX_ARRAY_DEPTH, MAX_TYPE_DEPTH, Nesting, parse, to_bytes,
};
use trame_core::model::tree::Tree;
use trame_core::model::{Attr, Library, Number, Param, Switch, Type, ValueType, What};
use trame_core::prim::{Kind, Prim};
use trame_testing::drawn::drawn;
use trame_testing::lowering::{libraries, library};
use trame_testing::tables::table;
use trame_testing::tag;

#[track_caller]
fn round_trip(library: &Library) -> Vec<u8> {
    let bytes = to_bytes(library);
    let back = parse(&bytes).unwrap_or_else(|error| panic!("{error}"));
    assert_eq!(&back, library);
    assert_eq!(back.hash(), library.hash());
    assert_eq!(to_bytes(&back), bytes);
    bytes
}

/// Every construct of the model that a description can write.
const EVERY: &str = r#"
meta: {id: every, endian: le, bit-endian: be, encoding: UTF-8, imports: [other, /deeper/third]}
params:
  - {id: p, type: u4, enum: colours}
  - {id: q, type: b3}
  - {id: r, type: bool}
  - {id: s, type: str}
  - {id: t, type: bytes}
  - {id: u, type: struct}
  - {id: v, type: io}
  - {id: w, type: any}
  - {id: x, type: child}
  - {id: y, type: 'u2[]'}
  - {id: z, type: 'child::inner[]'}
  - {id: zz, type: f8be}
  - {id: untyped}
seq:
  - {id: magic, contents: [1, 2]}
  - {contents: [3]}
  - {id: n, type: u4}
  - {id: m, type: s8be}
  - {id: half, type: f4}
  - {id: kind, type: u1, enum: colours, valid: {in-enum: true}}
  - {id: checked, type: u2, valid: {eq: 11}}
  - {id: between, type: u2, valid: {min: 12, max: 13}}
  - {id: either, type: u2, valid: {any-of: [14, 15]}}
  - {id: other, type: u2, valid: {expr: _ != 16}}
  - {id: text, type: str, encoding: ASCII, size: n, terminator: 7, pad-right: 8, include: true, consume: false, eos-error: false}
  - {id: line, terminator: 10}
  - {id: zname, type: strz}
  - {id: x1, size: 4, process: xor(9)}
  - {id: x2, size: 4, process: rol(1)}
  - {id: x3, size: 4, process: ror(2)}
  - {id: x4, size: 4, process: zlib}
  - {id: x5, size: 4, process: 'mine(1, n)'}
  - {id: rest, size-eos: true, if: n > 1}
  - {id: list, type: u1, repeat: expr, repeat-expr: m}
  - {id: all, type: u1, repeat: eos}
  - {id: some, type: u1, repeat: until, repeat-until: _ == 0}
  - {id: child, type: child(n), parent: _root}
  - {id: choice, type: {switch-on: kind, cases: {'colours::red': u1, 3: child(1), 4: str, _: u2}}}
  - {id: flags, type: b5}
  - {id: flags_le, type: b12le}
  - {id: unknown, type: 'nowhere::at_all'}
  - id: sum
    type: u1
    valid:
      expr: >-
        _ == sizeof<child> + bitsizeof<b3> + [1.5, -0.0, 2.5e-30, "a\t\"é", true].size
        + (-n + ~m + (not true).to_i) + -5 - -1.5 + (-1).to_s.length + -1.to_i
  - {id: pick, type: u1, valid: {expr: '(n > 0 ? n : m) + text.to_s("x").length + child.as<child>.x + line[0] + []'}}
instances:
  total: {value: n * 17, enum: colours, if: n == 18}
  plain: {value: 170141183460469231731687303715884105727}
  shown: {value: 'f"\u007b<{f"{n}"}>{n + 1}"'}
  far: {pos: 19, io: _root._io, type: s2}
  here: {type: u1}
types:
  child:
    meta: {endian: {switch-on: q, cases: {1: le, _: be}}}
    params: [{id: q, type: u4}]
    seq: [{id: x, type: u2}]
    types: {inner: {meta: {endian: be}}}
    enums: {small: {0: none}}
enums: {colours: {-170141183460469231731687303715884105727: red, 2: green}, empty: {}}
"#;

#[test]
fn every_construct_is_read_back() {
    let bytes = round_trip(&library(EVERY));
    let more = [&bytes[..], &[0]].concat();
    refused(&more, bytes.len(), ErrorKind::Trailing);
    // In the version line, and in the middle of a number.
    refused(&bytes[..5], 5, ErrorKind::Truncated);
    refused(&bytes[..17], 14, ErrorKind::Truncated);
    // Nothing in it, and several descriptions, whose table of imports is
    // kept as it is, whatever it says.
    round_trip(&Library::default());
    round_trip(&Library::alone(Type::default()));
    let main = "{meta: {id: main, imports: [part, leaf]}, seq: [{id: a, type: part}]}";
    let part = "{meta: {id: part, imports: [leaf]}, seq: [{id: b, type: leaf}]}";
    let leaf = "{meta: {id: leaf}, seq: [{id: c, type: u1}]}";
    let mut several = libraries(&[main, part, leaf], &[&[1, 2], &[2], &[]]);
    round_trip(&several);
    several.imports = vec![vec![2, 2, 7, usize::MAX]];
    round_trip(&several);
}

/// Whatever one bit is changed, the bytes are refused or are the one writing
/// of what is read from them, which is safe to use.
#[tag(drawn)]
#[test]
fn no_two_byte_strings_read_as_one_library() {
    let bytes = to_bytes(&library(EVERY));
    let read = Cell::new(0);
    drawn(4000, 4, |c| {
        let mut changed = bytes.clone();
        let (at, bit) = (c.below(bytes.len()), c.below(8));
        changed[at] ^= 1 << bit;
        if let Ok(library) = parse(&changed) {
            assert_eq!(to_bytes(&library), changed, "byte {at}, bit {bit}");
            library.hash();
            read.set(read.get() + 1);
        }
    });
    assert!(read.get() > 200, "{} read", read.get());
}

/// The stored form is kept on disk: it changes only on purpose, with its
/// version.
#[test]
fn the_stored_form_is_frozen() {
    let small = library(
        "{meta: {id: t, endian: le}, seq: [{id: a, type: u2, repeat: expr, repeat-expr: 1 + 2}], enums: {e: {-1: m}}}",
    );
    let word = |n: u64| n.to_le_bytes().to_vec();
    let text = |s: &str| [word(s.len() as u64), s.as_bytes().to_vec()].concat();
    let expected = [
        b"trame model 4\n".to_vec(),
        // One description: its id, its byte order, no bit order, no
        // encoding, no imports, no parameters.
        word(1),
        text("t"),
        vec![1, 0, 0, 0, 0],
        word(0),
        word(0),
        // One field: its id, a number of the order of the type, unsigned, 2
        // bytes; no extent, process, enum or checks; a repetition, a number
        // of times; no condition, no parent, no relation, no
        // layers and no evidence.
        word(1),
        vec![1],
        text("a"),
        vec![3, 1, 0],
        word(2),
        vec![0, 0, 0, 0, 1, 0],
        text("(1 + 2)"),
        vec![0, 0, 0],
        word(0),
        vec![0],
        // No instances, no types, one enum, no evidence.
        word(0),
        word(0),
        word(1),
        text("e"),
        word(1),
        (-1i128).to_le_bytes().to_vec(),
        text("m"),
        vec![0],
        // One table of imports, empty.
        word(1),
        word(0),
    ]
    .concat();
    assert_eq!(round_trip(&small), expected);
}

/// A library of one field.
fn holding(what: What) -> Library {
    let seq = vec![Attr::new(what)];
    Library::alone(Type {
        seq,
        ..Type::default()
    })
}

/// A library of one field, read under this condition.
fn conditional(cond: Expr) -> Library {
    let mut library = holding(What::Bytes);
    library.roots[0].seq[0].cond = Some(cond);
    library
}

#[track_caller]
fn refused(bytes: &[u8], at: usize, kind: ErrorKind) {
    assert_eq!(parse(bytes), Err(Error { at, kind }));
}

/// Where two writings part.
#[track_caller]
fn parting(one: &[u8], other: &[u8]) -> usize {
    let parts = one.iter().zip(other).position(|(one, other)| one != other);
    parts.expect("they differ")
}

#[test]
fn an_unknown_tag_is_refused_wherever_a_tag_is_read() {
    // For each place a tag is read, two descriptions that are written alike
    // up to that tag.
    table(
        "
        seq: [{type: str, size: 1}] => seq: [{type: strz, size: 1}] => a flag
        seq: [{type: u1, valid: {in-enum: false}}] => seq: [{type: u1, valid: {in-enum: true}}] => a flag
        seq: [{terminator: 0}] => seq: [{terminator: 0, include: true}] => a flag
        seq: [{terminator: 0}] => seq: [{terminator: 0, consume: false}] => a flag
        seq: [{terminator: 0}] => seq: [{terminator: 0, eos-error: false}] => a flag
        seq: [{size: 1}] => seq: [{id: a, size: 1}] => what may be absent
        meta: {id: t, endian: le} => meta: {id: t, endian: {switch-on: 0, cases: {1: le}}} => a byte order
        meta: {id: t, endian: le} => meta: {id: t, endian: be} => an order
        params: [{id: p, type: bool}] => params: [{id: p, type: str}] => a type of value
        seq: [{type: u1}] => seq: [{type: u4}] => a number
        seq: [{type: u4}] => seq: [{type: s4}] => a kind of number
        seq: [{size: 1}] => seq: [{contents: [1]}] => what a field holds
        seq: [{size-eos: true}] => seq: [{size: 0}] => a size
        seq: [{size-eos: true}] => seq: [{terminator: 0}] => an extent
        seq: [{size: 1, process: zlib}] => seq: [{size: 1, process: xor(0)}] => a process
        seq: [{type: u1, repeat: eos}] => seq: [{type: u1, repeat: expr, repeat-expr: 0}] => a repetition
        instances: {i: {value: 0}} => instances: {i: {size: 0}} => an instance
        ",
        |cells| {
            let written = |part: &str| {
                let meta = if part.starts_with("meta") { "" } else { "meta: {id: t}, " };
                round_trip(&library(&format!("{{{meta}{part}}}")))
            };
            let (mut bytes, other) = (written(cells[0]), written(cells[1]));
            let at = parting(&bytes, &other);
            bytes[at] = 99;
            match parse(&bytes) {
                Err(Error { at: found, kind: ErrorKind::Tag { what, tag: 99 } }) if found == at => what.into(),
                other => format!("{other:?}, not at {at}"),
            }
        },
    );
}

/// `bytes` with the text `from`, its length before it, written as `to`, and
/// where the text itself starts.
fn retext(bytes: &[u8], from: &str, to: &str) -> (Vec<u8>, usize) {
    let text = |s: &str| [&(s.len() as u64).to_le_bytes(), s.as_bytes()].concat();
    let (from, to) = (text(from), text(to));
    let at = bytes
        .windows(from.len())
        .position(|window| window == from)
        .expect("it is there");
    (
        [&bytes[..at], &to, &bytes[at + from.len()..]].concat(),
        at + 8,
    )
}

#[test]
fn another_version_and_what_is_no_stored_model_are_told_apart() {
    let bytes = to_bytes(&Library::default());
    // The versions before this one: without enrichments, then without type
    // parameters.
    for version in ["1", "2"] {
        let mut before = bytes.clone();
        before[12] = version.as_bytes()[0];
        refused(&before, 0, ErrorKind::Version(version.into()));
        let said = parse(&before).unwrap_err().to_string();
        let expected = format!("a stored model of version `{version}`, not 3, at byte 0");
        assert_eq!(said, expected);
    }
    let endless = [&b"trame model "[..], &[b'9'; 100]].concat();
    refused(&endless, 0, ErrorKind::Version("9".repeat(16)));
    let mut other = bytes;
    other[0] = b'T';
    refused(&other, 0, ErrorKind::NotAModel);
    refused(b"meta:\n", 0, ErrorKind::NotAModel);
}

#[test]
fn a_length_or_a_text_that_cannot_be_is_refused() {
    let bytes = to_bytes(&library("meta: {id: name}\n"));
    // Before room is made for it: the number of descriptions, then the length
    // of the id of the first.
    for at in [14, 22] {
        for length in [u64::MAX, u64::MAX / 2, 1 << 40, bytes.len() as u64] {
            let mut bytes = bytes.clone();
            bytes[at..at + 8].copy_from_slice(&length.to_le_bytes());
            refused(&bytes, at, ErrorKind::Length(length));
        }
    }
    let mut other = bytes;
    other[32] = 0xff;
    refused(&other, 32, ErrorKind::Utf8);
}

#[test]
fn an_expression_is_read_only_as_it_is_written() {
    // The text that is stored, another one, and why it is refused.
    table(
        r#"
        n + 1 => (n + 1) => ((n + 1)) => another writing
        n + 1 => (n + 1) => n + 1 => no expression
        n + 1 => (n + 1) => (n+1) => another writing
        n + 1 => (n + 1) => (n + 0x1) => another writing
        n + 1 => (n + 1) => (n + => no expression
        # A brace of the text is written as an escape.
        f"\u007b" => f"\u007b" => f"{"\u007b"}" => another writing
        "#,
        |cells| {
            let bytes = to_bytes(&library(&format!(
                "{{meta: {{id: t}}, seq: [{{id: a, size: '{}'}}]}}",
                cells[0]
            )));
            let (bytes, at) = retext(&bytes, cells[1], cells[2]);
            match parse(&bytes) {
                Err(Error {
                    at: found,
                    kind: ErrorKind::ExprWriting,
                }) if found == at => "another writing".into(),
                Err(Error {
                    at: found,
                    kind: ErrorKind::Expr(_),
                }) if found == at => "no expression".into(),
                other => format!("{other:?}, not at {at}"),
            }
        },
    );
    // What an expression cannot say is refused, not read as another. Two
    // texts in a row are one text once read.
    let texts = ["a", "b"].map(|text| Expr::Str(text.into()));
    for expr in [
        Expr::Float(f64::NAN),
        Expr::Float(f64::INFINITY),
        Expr::Int(i128::MIN),
        Expr::Name("not a name".into()),
        Expr::Name("true".into()),
        Expr::Unary(UnOp::Neg, Box::new(Expr::Int(1))),
        Expr::Interp(texts.into()),
    ] {
        let said = format!("{expr:?}");
        let error = parse(&to_bytes(&conditional(expr))).expect_err(&said);
        assert!(matches!(error.kind, ErrorKind::Expr(_)), "{said}: {error}");
    }
    for value in [-0.0, 0.1 + 0.2, f64::MIN_POSITIVE, 5e-324, f64::MAX] {
        let back = parse(&to_bytes(&conditional(Expr::Float(value)))).unwrap();
        let Some(Expr::Float(read)) = back.roots[0].seq[0].cond else {
            panic!("a float");
        };
        assert_eq!(read.to_bits(), value.to_bits(), "{value:?}");
    }
}

#[test]
fn a_name_no_number_has_and_a_width_no_number_has_are_refused() {
    let exact = Number::Exact(Prim::from_name("u4le").unwrap());
    let (other, at) = retext(&to_bytes(&holding(What::Number(exact))), "u4le", "u5le");
    refused(&other, at - 8, ErrorKind::NumberName);
    // One byte has no order, so it is no number of the order of its type.
    for (kind, bytes) in [(Kind::Unsigned, 1), (Kind::Float, 2), (Kind::Signed, 3)] {
        let error = parse(&to_bytes(&holding(What::Number(Number::Default {
            kind,
            bytes,
        }))))
        .unwrap_err();
        let bytes = bytes as u64;
        assert_eq!(error.kind, ErrorKind::Number { kind, bytes });
    }
}

#[test]
fn what_is_nested_deeper_than_its_bound_is_refused_at_the_one_too_many() {
    // Types in types.
    let types = |depth: usize| {
        let inside = |ty, _| Type {
            types: vec![ty],
            ..Type::default()
        };
        Library::alone((1..depth).fold(Type::default(), inside))
    };
    round_trip(&types(MAX_TYPE_DEPTH));
    for depth in [MAX_TYPE_DEPTH + 1, 2_000] {
        let error = parse(&to_bytes(&types(depth))).unwrap_err();
        assert_eq!(error.kind, ErrorKind::Nesting(Nesting::Types), "{depth}");
    }
    // What is nested deeper than the bound is counted and not written: the
    // count is enough for the bytes to be refused.
    let over = to_bytes(&types(MAX_TYPE_DEPTH + 1));
    assert!(over == to_bytes(&types(MAX_TYPE_DEPTH + 2)));
    assert!(over != to_bytes(&types(MAX_TYPE_DEPTH)));
    // Arrays of arrays.
    let arrays = |depth: usize| {
        let ty = (0..depth).fold(ValueType::Bool, |ty, _| ValueType::Array(Box::new(ty)));
        let params = vec![Param {
            id: "p".into(),
            ty: Some(ty),
            enum_name: None,
        }];
        Library::alone(Type {
            params,
            ..Type::default()
        })
    };
    round_trip(&arrays(MAX_ARRAY_DEPTH));
    // A case of a choice that is a choice.
    let choices = |depth: usize| {
        let inside = |case, _| {
            What::Switch(Switch {
                on: Expr::Int(0),
                cases: vec![(None, case)],
            })
        };
        holding((0..depth).fold(What::Bytes, inside))
    };
    let arrays =
        [MAX_ARRAY_DEPTH, MAX_ARRAY_DEPTH + 1, 3_000].map(|depth| to_bytes(&arrays(depth)));
    let choices = [1, 2, 200].map(|depth| to_bytes(&choices(depth)));
    for ([most, over, deep], nesting) in [(arrays, Nesting::Arrays), (choices, Nesting::Switches)] {
        refused(&over, parting(&most, &over), ErrorKind::Nesting(nesting));
        assert_eq!(parse(&deep).unwrap_err().kind, ErrorKind::Nesting(nesting));
    }
}

#[test]
fn expressions_are_no_deeper_than_their_bound() {
    let name = || Expr::Name("x".into());
    let negated =
        |depth: usize| (1..depth).fold(name(), |expr, _| Expr::Unary(UnOp::Neg, Box::new(expr)));
    let strings = |depth: usize| (1..depth).fold(name(), |expr, _| Expr::Interp(vec![expr]));
    let around = |expr| Expr::Interp(vec![Expr::Str("a".into()), expr, Expr::Str("b".into())]);
    for expr in [
        negated(MAX_DEPTH),
        strings(MAX_DEPTH),
        around(negated(MAX_DEPTH - 1)),
    ] {
        let library = conditional(expr);
        round_trip(&library);
        assert_eq!(faults(&Tree::new(&library)), []);
    }
    for expr in [
        negated(MAX_DEPTH + 1),
        negated(3_000),
        strings(MAX_DEPTH + 1),
        strings(3_000),
        around(negated(MAX_DEPTH)),
        around(negated(3_000)),
    ] {
        let library = conditional(expr);
        // Nothing recurses to find that it is too deep: far less stack than a
        // call for each level takes.
        let (bytes, found) = std::thread::scope(|scope| {
            let small = std::thread::Builder::new().stack_size(128 * 1024);
            let work = || (to_bytes(&library), faults(&Tree::new(&library)));
            small.spawn_scoped(scope, work).unwrap().join().unwrap()
        });
        let error = parse(&bytes).unwrap_err();
        assert!(matches!(error.kind, ErrorKind::Expr(_)), "{error}");
        assert_eq!(
            found
                .iter()
                .map(|fault| fault.wrong.clone())
                .collect::<Vec<_>>(),
            [Wrong::TooDeep]
        );
    }
    // Bytes that hold the text of one that is too deep.
    let bytes = to_bytes(&conditional(name()));
    let (bytes, at) = retext(&bytes, "x", &negated(MAX_DEPTH + 1).to_string());
    let error = parse(&bytes).unwrap_err();
    assert_eq!(error.at, at);
    assert!(error.to_string().contains("expression too deep"), "{error}");
}
