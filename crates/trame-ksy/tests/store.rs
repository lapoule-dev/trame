//! The stored form of a library.
//!
//! It is written and read in `trame-core`. It is tested here because this is
//! where a structure can be written as a description.

use trame_core::expr::{Expr, MAX_DEPTH, UnOp};
use trame_core::model::store::{
    Error, ErrorKind, MAX_ARRAY_DEPTH, MAX_TYPE_DEPTH, Nesting, parse, to_bytes,
};
use trame_core::model::{
    Attr, Endian, Extent, Instance, InstanceBody, Library, Number, Param, Process, Repeat, Size,
    Switch, Terminator, Type, Valid, ValueType, What,
};
use trame_core::prim::{Kind, Order, Prim};
use trame_ksy::import::import;

fn library(sources: &[&str], imports: &[&[usize]]) -> Library {
    Library {
        roots: sources
            .iter()
            .map(|source| import(source).unwrap())
            .collect(),
        imports: imports.iter().map(|of| of.to_vec()).collect(),
    }
}

fn alone(source: &str) -> Library {
    library(&[source], &[&[]])
}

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
const EVERY: &str = r#"meta:
  id: every
  endian: le
  bit-endian: be
  encoding: UTF-8
  imports:
    - other
    - /deeper/third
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
  - id: magic
    contents: [1, 2]
  - contents: [3]
  - {id: n, type: u4}
  - {id: m, type: s8be}
  - {id: half, type: f4}
  - {id: kind, type: u1, enum: colours, valid: {in-enum: true}}
  - id: checked
    type: u2
    valid:
      eq: 11
  - {id: between, type: u2, valid: {min: 12, max: 13}}
  - {id: either, type: u2, valid: {any-of: [14, 15]}}
  - {id: other, type: u2, valid: {expr: _ != 16}}
  - id: text
    type: str
    encoding: ASCII
    size: n
    terminator: 7
    pad-right: 8
    include: true
    consume: false
    eos-error: false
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
  - id: choice
    type:
      switch-on: kind
      cases:
        colours::red: u1
        3: child(1)
        4: str
        _: u2
  - {id: flags, type: b5}
  - {id: flags_le, type: b12le}
  - {id: unknown, type: 'nowhere::at_all'}
  - id: sum
    type: u1
    valid:
      expr: >-
        _ == sizeof<child> + bitsizeof<b3> + [1.5, -0.0, 2.5e-30, "a\t\"é", true].size
        + (-n + ~m + (not true).to_i) + -5 - -1.5 + (-1).to_s.length + -1.to_i
  - id: pick
    type: u1
    valid:
      expr: '(n > 0 ? n : m) + text.to_s("x").length + child.as<child>.x + line[0] + []'
  - id: long
    size: a + a + a + a + a + a + a + a + a + a + a + a + a + a + a + a + a + a + a + a + a + a + a + a + a + a + a + a + a + a + a + a + a + a + a + a + a + a + a + a
instances:
  total: {value: n * 17, enum: colours, if: n == 18}
  plain: {value: 170141183460469231731687303715884105727}
  far: {pos: 19, io: _root._io, type: s2}
  here: {type: u1}
types:
  child:
    meta:
      endian:
        switch-on: q
        cases:
          1: le
          _: be
    params:
      - {id: q, type: u4}
    seq:
      - {id: x, type: u2}
    types:
      inner:
        meta:
          endian: be
    enums:
      small:
        0: none
enums:
  colours:
    -170141183460469231731687303715884105727: red
    2: green
  empty: {}
"#;

fn every() -> Library {
    alone(EVERY)
}

#[test]
fn every_construct_is_read_back() {
    round_trip(&every());
}

#[test]
fn a_library_of_several_descriptions_is_read_back() {
    let main = "meta:\n  id: main\n  imports: [part, leaf]\nseq:\n  - {id: a, type: part}\n";
    let part = "meta:\n  id: part\n  imports: [leaf]\nseq:\n  - {id: b, type: leaf}\n";
    let leaf = "meta:\n  id: leaf\nseq:\n  - {id: c, type: u1}\n";
    let several = library(&[main, part, leaf], &[&[1, 2], &[2], &[]]);
    round_trip(&several);
    // The table is kept as it is, whatever it says.
    let mut odd = several;
    odd.imports = vec![vec![2, 2, 7, usize::MAX]];
    round_trip(&odd);
}

#[test]
fn a_library_with_nothing_in_it_is_read_back() {
    round_trip(&Library::default());
    round_trip(&Library::alone(Type::default()));
}

/// The stored form is kept on disk: it changes only on purpose, with its
/// version.
#[test]
fn the_stored_form_is_frozen() {
    let small = alone(
        "meta:\n  id: t\n  endian: le\nseq:\n  - {id: a, type: u2, repeat: expr, \
         repeat-expr: 1 + 2}\nenums:\n  e: {-1: m}\n",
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

fn attr(what: What) -> Attr {
    Attr::new(what)
}

fn holding(attr: Attr) -> Library {
    Library::alone(Type {
        seq: vec![attr],
        ..Type::default()
    })
}

fn with(change: impl FnOnce(&mut Attr)) -> Library {
    let mut field = attr(What::Bytes);
    change(&mut field);
    holding(field)
}

fn param(ty: ValueType) -> Library {
    Library::alone(Type {
        params: vec![Param {
            id: "p".into(),
            ty: Some(ty),
            enum_name: None,
        }],
        ..Type::default()
    })
}

fn sized(size: Size, terminator: Option<Terminator>) -> Library {
    with(|field| {
        field.extent = Some(Extent::Sized {
            size,
            terminator,
            pad_right: None,
        });
    })
}

fn instance(body: InstanceBody) -> Library {
    Library::alone(Type {
        instances: vec![Instance {
            id: "i".into(),
            body,
        }],
        ..Type::default()
    })
}

/// For each place a tag is read, two libraries that are written alike up to
/// that tag.
fn tags() -> Vec<(&'static str, Library, Library)> {
    let text = |zero_ended| {
        holding(attr(What::Str {
            encoding: None,
            zero_ended,
        }))
    };
    let default = |kind| holding(attr(What::Number(Number::Default { kind, bytes: 4 })));
    let endian = |endian| {
        Library::alone(Type {
            endian: Some(endian),
            ..Type::default()
        })
    };
    let chosen = Endian::Switch(Switch {
        on: Expr::Int(0),
        cases: Vec::new(),
    });
    let ended = |change: fn(&mut Terminator)| {
        let mut terminator = Terminator::new(0);
        change(&mut terminator);
        with(|field| field.extent = Some(Extent::Terminated(terminator)))
    };
    let process = |process| with(|field| field.process = Some(process));
    let repeat = |repeat| with(|field| field.repeat = Some(repeat));
    let valid = |in_enum| {
        with(|field| {
            field.valid = Some(Valid {
                in_enum,
                ..Valid::default()
            });
        })
    };
    let value = InstanceBody::Value {
        value: Expr::Int(0),
        enum_name: None,
        cond: None,
        evidence: None,
    };
    let read = InstanceBody::Read {
        pos: None,
        io: None,
        attr: Box::new(attr(What::Bytes)),
    };
    vec![
        ("a flag", text(false), text(true)),
        ("a flag", valid(false), valid(true)),
        ("a flag", ended(|_| {}), ended(|t| t.include = true)),
        ("a flag", ended(|_| {}), ended(|t| t.consume = false)),
        ("a flag", ended(|_| {}), ended(|t| t.eos_error = false)),
        (
            "what may be absent",
            with(|_| {}),
            with(|field| field.id = Some("a".into())),
        ),
        (
            "a byte order",
            endian(Endian::Fixed(Order::Little)),
            endian(chosen),
        ),
        (
            "an order",
            endian(Endian::Fixed(Order::Little)),
            endian(Endian::Fixed(Order::Big)),
        ),
        (
            "a type of value",
            param(ValueType::Bool),
            param(ValueType::Str),
        ),
        (
            "a number",
            holding(attr(What::Number(Number::Exact(Prim::ALL[0])))),
            default(Kind::Unsigned),
        ),
        (
            "a kind of number",
            default(Kind::Unsigned),
            default(Kind::Signed),
        ),
        (
            "what a field holds",
            holding(attr(What::Bytes)),
            holding(attr(What::Magic(Vec::new()))),
        ),
        (
            "a size",
            sized(Size::ToEnd, None),
            sized(Size::Bytes(Expr::Int(0)), None),
        ),
        ("an extent", sized(Size::ToEnd, None), ended(|_| {})),
        (
            "a process",
            process(Process::Zlib),
            process(Process::Xor(Expr::Int(0))),
        ),
        (
            "a repetition",
            repeat(Repeat::ToEnd),
            repeat(Repeat::Times(Expr::Int(0))),
        ),
        ("an instance", instance(value), instance(read)),
    ]
}

#[test]
fn an_unknown_tag_is_refused_wherever_a_tag_is_read() {
    for (what, one, other) in tags() {
        let (bytes, others) = (round_trip(&one), round_trip(&other));
        let at = bytes.iter().zip(&others).position(|(a, b)| a != b);
        let at = at.expect("two writings");
        let mut bytes = bytes;
        bytes[at] = 99;
        let kind = ErrorKind::Tag { what, tag: 99 };
        assert_eq!(parse(&bytes), Err(Error { at, kind }), "{what}");
    }
}

/// Where `part` first stands in `bytes`.
fn place(bytes: &[u8], part: &[u8]) -> usize {
    let found = bytes.windows(part.len()).position(|window| window == part);
    found.expect("not there")
}

/// `bytes` with the text `from`, its length before it, written as `to`.
fn retext(bytes: &[u8], from: &str, to: &str) -> (Vec<u8>, usize) {
    let text = |s: &str| [&(s.len() as u64).to_le_bytes(), s.as_bytes()].concat();
    let (from, to) = (text(from), text(to));
    let at = place(bytes, &from);
    let out = [&bytes[..at], &to, &bytes[at + from.len()..]].concat();
    // Where the text itself starts.
    (out, at + 8)
}

#[track_caller]
fn refused(bytes: &[u8], at: usize, kind: ErrorKind) {
    assert_eq!(parse(bytes), Err(Error { at, kind }));
}

/// Where two writings part.
#[track_caller]
fn parting(one: &[u8], other: &[u8]) -> usize {
    let differ = |(one, other): (&u8, &u8)| one != other;
    one.iter().zip(other).position(differ).expect("they differ")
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
fn every_prefix_of_a_stored_library_is_refused() {
    let bytes = to_bytes(&every());
    for length in 0..bytes.len() {
        let error = parse(&bytes[..length]).expect_err("a prefix");
        assert!(
            matches!(error.kind, ErrorKind::Truncated | ErrorKind::Length(_)),
            "{length}: {error}"
        );
        assert!(error.at <= length, "{length}: {error}");
    }
    // In the version line, and in the middle of a number.
    refused(&bytes[..5], 5, ErrorKind::Truncated);
    refused(&bytes[..17], 14, ErrorKind::Truncated);
}

#[test]
fn bytes_after_the_library_are_refused() {
    let mut bytes = to_bytes(&every());
    let end = bytes.len();
    bytes.push(0);
    refused(&bytes, end, ErrorKind::Trailing);
}

#[test]
fn a_length_beyond_the_input_is_refused_before_room_is_made_for_it() {
    let bytes = to_bytes(&alone("meta:\n  id: name\n"));
    // The number of descriptions, then the length of the id of the first.
    for at in [14, 22] {
        for length in [u64::MAX, u64::MAX / 2, 1 << 40, bytes.len() as u64] {
            let mut bytes = bytes.clone();
            bytes[at..at + 8].copy_from_slice(&length.to_le_bytes());
            refused(&bytes, at, ErrorKind::Length(length));
        }
    }
}

#[test]
fn text_that_is_not_utf_8_is_refused() {
    let mut bytes = to_bytes(&alone("meta:\n  id: name\n"));
    let at = place(&bytes, b"name") + 2;
    bytes[at] = 0xff;
    refused(&bytes, at, ErrorKind::Utf8);
}

#[test]
fn an_expression_is_read_only_as_it_is_written() {
    let bytes = to_bytes(&alone("meta:\n  id: t\nseq:\n  - {id: a, size: n + 1}\n"));
    for text in ["n + 1", "((n + 1))", "(n+1)", "(n + 0x1)"] {
        let (bytes, at) = retext(&bytes, "(n + 1)", text);
        let error = parse(&bytes).expect_err(text);
        assert_eq!(error.at, at, "{text}");
        assert!(
            matches!(error.kind, ErrorKind::ExprWriting | ErrorKind::Expr(_)),
            "{text}: {error}"
        );
    }
    let (other, at) = retext(&bytes, "(n + 1)", "((n + 1))");
    refused(&other, at, ErrorKind::ExprWriting);
    let (other, at) = retext(&bytes, "(n + 1)", "(n +");
    let error = parse(&other).unwrap_err();
    assert_eq!(error.at, at);
    assert!(matches!(error.kind, ErrorKind::Expr(_)), "{error}");
}

#[test]
fn a_name_no_number_has_and_a_width_no_number_has_are_refused() {
    let exact = Number::Exact(Prim::from_name("u4le").unwrap());
    let bytes = to_bytes(&holding(attr(What::Number(exact))));
    let (other, at) = retext(&bytes, "u4le", "u5le");
    refused(&other, at - 8, ErrorKind::NumberName);
    // One byte has no order, so it is no number of the order of its type.
    for (kind, width) in [(Kind::Unsigned, 1), (Kind::Float, 2), (Kind::Signed, 3)] {
        let number = Number::Default { kind, bytes: width };
        let bytes = to_bytes(&holding(attr(What::Number(number))));
        let error = parse(&bytes).unwrap_err();
        let bytes = width as u64;
        assert_eq!(error.kind, ErrorKind::Number { kind, bytes });
    }
}

/// `depth` types, each inside the one before.
fn nested(depth: usize) -> Library {
    let mut ty = Type::default();
    for _ in 1..depth {
        ty = Type {
            types: vec![ty],
            ..Type::default()
        };
    }
    Library::alone(ty)
}

#[test]
fn types_are_nested_no_deeper_than_their_bound() {
    round_trip(&nested(MAX_TYPE_DEPTH));
    for depth in [MAX_TYPE_DEPTH + 1, 2_000] {
        let error = parse(&to_bytes(&nested(depth))).unwrap_err();
        assert_eq!(error.kind, ErrorKind::Nesting(Nesting::Types), "{depth}");
    }
    // What is nested deeper than the bound is counted and not written: the
    // count is enough for the bytes to be refused.
    let over = to_bytes(&nested(MAX_TYPE_DEPTH + 1));
    assert!(over == to_bytes(&nested(MAX_TYPE_DEPTH + 2)));
    assert!(over != to_bytes(&nested(MAX_TYPE_DEPTH)));
}

fn arrays(depth: usize) -> Library {
    let mut ty = ValueType::Bool;
    for _ in 0..depth {
        ty = ValueType::Array(Box::new(ty));
    }
    param(ty)
}

#[test]
fn arrays_are_nested_no_deeper_than_their_bound() {
    round_trip(&arrays(MAX_ARRAY_DEPTH));
    for depth in [MAX_ARRAY_DEPTH + 1, 3_000] {
        let error = parse(&to_bytes(&arrays(depth))).unwrap_err();
        assert_eq!(error.kind, ErrorKind::Nesting(Nesting::Arrays), "{depth}");
    }
    // The error is at the array too many.
    let most = to_bytes(&arrays(MAX_ARRAY_DEPTH));
    let over = to_bytes(&arrays(MAX_ARRAY_DEPTH + 1));
    let at = parting(&most, &over);
    refused(&over, at, ErrorKind::Nesting(Nesting::Arrays));
}

#[test]
fn a_case_of_a_switch_is_not_a_switch() {
    let switch = |case| {
        What::Switch(Switch {
            on: Expr::Int(0),
            cases: vec![(None, case)],
        })
    };
    let mut deep = What::Bytes;
    for depth in 1..=200 {
        deep = switch(deep);
        if depth == 2 || depth == 200 {
            let error = parse(&to_bytes(&holding(attr(deep.clone())))).unwrap_err();
            assert_eq!(error.kind, ErrorKind::Nesting(Nesting::Switches), "{depth}");
        }
    }
    // The error is at the switch that is a case.
    let one = to_bytes(&holding(attr(switch(What::Bytes))));
    let two = to_bytes(&holding(attr(switch(switch(What::Bytes)))));
    let at = parting(&one, &two);
    refused(&two, at, ErrorKind::Nesting(Nesting::Switches));
}

/// A tree `depth` deep.
fn negated(depth: usize) -> Expr {
    let mut expr = Expr::Name("x".into());
    for _ in 1..depth {
        expr = Expr::Unary(UnOp::Neg, Box::new(expr));
    }
    expr
}

fn conditional(expr: Expr) -> Library {
    with(|field| field.cond = Some(expr))
}

#[test]
fn expressions_are_no_deeper_than_their_bound() {
    round_trip(&conditional(negated(MAX_DEPTH)));
    for depth in [MAX_DEPTH + 1, 3_000] {
        let error = parse(&to_bytes(&conditional(negated(depth)))).unwrap_err();
        assert!(matches!(error.kind, ErrorKind::Expr(_)), "{depth}: {error}");
    }
    // Bytes that hold the text of one that is too deep.
    let bytes = to_bytes(&conditional(Expr::Name("x".into())));
    let deep = negated(MAX_DEPTH + 1).to_string();
    let (bytes, at) = retext(&bytes, "x", &deep);
    let error = parse(&bytes).unwrap_err();
    assert_eq!(error.at, at);
    let ErrorKind::Expr(error) = error.kind else {
        panic!("{error}");
    };
    assert_eq!(error.msg, "expression too deep");
}

#[test]
fn what_an_expression_cannot_say_is_refused_not_read_as_another() {
    for expr in [
        Expr::Float(f64::NAN),
        Expr::Float(f64::INFINITY),
        Expr::Int(i128::MIN),
        Expr::Name("not a name".into()),
        Expr::Name("true".into()),
        Expr::Unary(UnOp::Neg, Box::new(Expr::Int(1))),
    ] {
        let said = format!("{expr:?}");
        let error = parse(&to_bytes(&conditional(expr))).expect_err(&said);
        assert!(matches!(error.kind, ErrorKind::Expr(_)), "{said}: {error}");
    }
}

#[test]
fn a_float_keeps_its_bits() {
    for value in [-0.0, 0.1 + 0.2, f64::MIN_POSITIVE, 5e-324, f64::MAX] {
        let bytes = to_bytes(&conditional(Expr::Float(value)));
        let back = parse(&bytes).unwrap();
        let cond = &back.roots[0].seq[0].cond;
        let Some(Expr::Float(read)) = cond else {
            panic!("{cond:?}");
        };
        assert_eq!(read.to_bits(), value.to_bits(), "{value:?}");
    }
}

/// Whatever one bit is changed, the bytes are refused or are the one writing
/// of what is read from them.
#[test]
fn no_two_byte_strings_read_as_one_library() {
    let bytes = to_bytes(&every());
    assert!(bytes.len() < 10_000, "the loop is bounded by the input");
    let mut read = 0;
    for at in 0..bytes.len() {
        for bit in 0..8 {
            let mut changed = bytes.clone();
            changed[at] ^= 1 << bit;
            if let Ok(library) = parse(&changed) {
                assert_eq!(to_bytes(&library), changed, "byte {at}, bit {bit}");
                // What is read is safe to use.
                library.hash();
                read += 1;
            }
        }
    }
    assert!(read > 0);
}
