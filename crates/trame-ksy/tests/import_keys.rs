//! The keys of a description, those that the compiler of Kaitai Struct
//! takes: what each becomes in the model, and the ones it takes and makes
//! nothing of, which leave the model as it is without them.

use trame_core::expr::{Expr, MAX_DEPTH};
use trame_core::model::{InstanceBody, Process, Type, What};
use trame_ksy::check::check_alone;
use trame_ksy::import::{MAX_ON_BYTES, import};
use trame_testing::tables::table;

#[track_caller]
fn read(source: &str) -> Type {
    import(source).unwrap_or_else(|error| panic!("{error}\n{source}"))
}

/// The construct that is refused and its line, or `read`.
fn refused(source: &str) -> String {
    import(source).map_or_else(
        |error| format!("{}: {}", error.line, error.construct),
        |_| "read".into(),
    )
}

/// A description whose only field has these keys.
fn field(keys: &str) -> String {
    format!("meta: {{id: t, encoding: ASCII}}\nseq: [{{id: a, {keys}}}]\ntypes: {{u: {{}}}}\n")
}

#[test]
fn a_key_that_says_nothing_where_it_stands_is_passed_over() {
    let same = |lines: &str| {
        table(lines, |cells| {
            (read(&field(cells[0])) == read(&field(cells[1]))).to_string()
        })
    };
    same(
        "
        # How a terminator is treated, where there is none.
        size: 4, consume: false => size: 4 => true
        size: 4, include: true, eos-error: false => size: 4 => true
        type: str, size-eos: true, include: true => type: str, size-eos: true => true
        type: u, consume: false => type: u => true
        type: u2be, include: false => type: u2be => true
        type: b3, eos-error: false => type: b3 => true
        # A terminator, where the width is known.
        type: u1, terminator: 0 => type: u1 => true
        type: f4le, terminator: 7, consume: false => type: f4le => true
        type: b3, terminator: 0 => type: b3 => true
        # How far fixed bytes go, which is as far as they do.
        contents: ab, size: 2 => contents: ab => true
        contents: ab, size: 3 => contents: ab => true
        contents: ab, size: n => contents: ab => true
        contents: ab, size-eos: true => contents: ab => true
        contents: ab, size: 1, size-eos: true => contents: ab => true
        contents: ab, terminator: 0, include: true => contents: ab => true
        contents: ab, pad-right: 0 => contents: ab => true
        # Padding, where nothing has a size.
        terminator: 0, pad-right: 32 => terminator: 0 => true
        type: str, terminator: 0, pad-right: 32 => type: str, terminator: 0 => true
        type: strz, pad-right: 32 => type: strz => true
        type: u, pad-right: 32 => type: u => true
        type: u, terminator: 0, pad-right: 32 => type: u, terminator: 0 => true
        type: {switch-on: 1, cases: {1: u}}, pad-right: 32 => type: {switch-on: 1, cases: {1: u}} => true
        # Notes in what a value must be.
        type: u1, valid: {min: 1, -note: x} => type: u1, valid: {min: 1} => true
        # A number written with a zero first is octal, as YAML reads it.
        size: 010 => size: 8 => true
        size: 0010 => size: 8 => true
        size: 0_17 => size: 15 => true
        size: +010 => size: 8 => true
        size: -010 => size: -8 => true
        size: 00 => size: 0 => true
        size: 0_ => size: 0 => true
        size: 0x1F => size: 31 => true
        size: 1_000 => size: 1000 => true
        # The type is looked for as without it.
        type: '::u' => type: u => true
        type: '::u(1)' => type: u(1) => true
        type: u (1) => type: u(1) => true
        type: 'u(1, )' => type: u(1) => true
        # These say something.
        size: 4, terminator: 0, consume: false => size: 4, terminator: 0 => false
        size: 4, terminator: 0 => size: 4 => false
        size: 4, pad-right: 32 => size: 4 => false
        size-eos: true, pad-right: 32 => size-eos: true => false
        type: strz, include: true => type: strz => false
        type: u(1) => type: u => false
        type: 'u(1, 2)' => type: u(1) => false
        type: strz, eos-error: false => type: strz => false
        contents: ab, process: xor(1) => contents: ab => false
        type: u, terminator: 0 => type: u => false
        type: {switch-on: 1, cases: {1: strz}}, eos-error: false => type: {switch-on: 1, cases: {1: strz}} => false
        ",
    );
    // Every word of YAML for true and false says the same, here and for a
    // stream that is not copied, which reads the same.
    let meta = |more: &str| format!("meta: {{id: t{more}}}\nseq: [{{id: a, type: u1}}]\n");
    for (value, words) in [
        ("true", "True TRUE yes Yes YES on On ON"),
        ("false", "False FALSE no No NO off Off OFF"),
    ] {
        for word in words.split(' ') {
            same(&format!(
                "terminator: 0, consume: {word} => terminator: 0, consume: {value} => true"
            ));
            assert_eq!(
                read(&meta(&format!(", ks-zero-copy-substream: {word}"))),
                read(&meta("")),
                "{word}"
            );
        }
    }
    same("terminator: 0, consume: true => terminator: 0, consume: false => false");
    for value in ["1", "maybe", "[true]", "'yes'"] {
        assert_eq!(
            refused(&meta(&format!(", ks-zero-copy-substream: {value}"))),
            "1: meta/ks-zero-copy-substream",
            "{value}"
        );
    }
}

#[test]
fn what_kaitai_refuses_of_a_field_is_refused() {
    table(
        "
        type: u4be, size: 4 => 2: attr/size on a fixed width
        type: b4, size-eos: true => 2: attr/size on a fixed width
        type: u1, pad-right: 0 => 2: attr/pad-right
        type: u1, terminator: 0, pad-right: 0 => 2: attr/pad-right
        pad-right: 0 => 2: attr/bytes with no size
        consume: false => 2: attr/bytes with no size
        type: str, consume: false => 2: attr/string with no size
        type: str, pad-right: 0 => 2: attr/string with no size
        size: 1, size-eos: true => 2: attr/size
        contents: ab, type: u => 2: attr/contents
        type: ':::u' => 2: type/name
        type: '::' => 2: type/name
        type: 'u::' => 2: type/name
        type: u1() => 2: type/arguments
        # Between quotes, it is a text that holds an expression, in which no
        # number starts with a zero. And no octal number has an eight.
        size: '010' => 2: attr/size
        size: 08 => 2: attr/size
        size: 0_9 => 2: attr/size
        size: 010 + 1 => 2: attr/size
        # A boolean between quotes is a text and no boolean.
        size-eos: 'true' => 2: attr/size-eos
        size-eos: \"no\" => 2: attr/size-eos
        size-eos: 1 => 2: attr/size-eos
        size-eos: y => 2: attr/size-eos
        # Nothing where a text goes. Between quotes, it is one.
        type: => 2: attr/type
        type: ~ => 2: attr/type
        size: null => 2: attr/size
        size: Null => 2: attr/size
        type: str, size: 1, encoding: => 2: attr/encoding
        size: 1, if: => 2: attr/if
        type: u1, valid: => 2: valid/eq
        type: {switch-on: 1, cases: {1: }} => 2: switch/case type
        size: \"'null'.length\" => read
        type: 'null' => read
        # An encoding goes with a string, and a choice is none.
        contents: ab, encoding: ASCII => 2: attr/encoding
        type: {switch-on: 1, cases: {1: u}}, size: 1, encoding: ASCII => 2: attr/encoding
        # An enum names integers.
        type: {switch-on: 1, cases: {1: u}}, size: 1, enum: e => 2: attr/enum
        type: {switch-on: 1, cases: {1: u1}}, enum: e => 2: attr/enum
        type: u1, enum: e => read
        type: s8, enum: e => read
        type: b1, enum: e => read
        type: b3, enum: e => read
        # Bytes are decoded, once they are counted.
        type: str, size: 1, process: zlib => 2: attr/process
        type: strz, process: zlib => 2: attr/process
        type: u1, process: zlib => 2: attr/process
        type: b3, process: zlib => 2: attr/process
        type: u, process: zlib => 2: process/with no size
        type: {switch-on: 1, cases: {1: u1, 2: u}}, process: zlib => 2: process/with no size
        type: {switch-on: 1, cases: {1: u1}}, process: zlib => read
        type: u, size-eos: true, process: zlib => read
        type: u, terminator: 1, process: zlib => read
        # A structure is given another one as the one above.
        type: str, size: 1, parent: _root => 2: attr/parent
        type: u1, parent: _root => 2: attr/parent
        type: b3, parent: _root => 2: attr/parent
        size: 1, process: zlib, parent: _root => read
        contents: a, process: zlib, parent: _root => read
        type: u, size: 1, process: zlib, parent: _root => read
        type: {switch-on: 1, cases: {1: u}}, size: 1, process: zlib, parent: _root => read
        # What is valid is said in one way, and `contents` is one.
        contents: a, valid: 1 => 2: attr/contents with valid
        type: u1, valid: {} => 2: valid/empty
        type: u1, valid: {-note: 1} => 2: valid/empty
        type: u1, valid: {eq: 1, min: 1} => 2: valid/several ways
        type: u1, valid: {max: 1, any-of: [1]} => 2: valid/several ways
        type: u1, valid: {any-of: [1], expr: 'true'} => 2: valid/several ways
        type: u1, valid: {in-enum: true, eq: 1} => 2: valid/several ways
        type: u1, valid: {min: 1, max: 2, expr: 'true'} => 2: valid/several ways
        type: u1, valid: {eq: 1, doc: a} => 2: unknown key/valid: doc
        type: u1, valid: 1 => read
        type: u1, valid: {eq: 1} => read
        type: u1, valid: {min: 1} => read
        type: u1, valid: {max: 2, -note: a, min: 1} => read
        type: u1, valid: {any-of: [1, 2]} => read
        type: u1, valid: {in-enum: true} => read
        type: u1, valid: {expr: _ == 1} => read
        # A process that Kaitai cannot read.
        size: 1, process: xor() => 2: process/arguments
        size: 1, process: zlib() => 2: process/arguments
        size: 1, process: 'xor(1,)' => 2: process/arguments
        size: 1, process: 'xor(1, 2)' => 2: process/xor
        size: 1, process: Foo => 2: process/name
        size: 1, process: _foo => 2: process/name
        size: 1, process: xor (1) => 2: process/name
        size: 1, process: 1x => 2: process/name
        size: 1, process: foo(1 => 2: process/name
        size: 1, process: foo(1) + 1 => 2: process/name
        size: 1, process: '' => 2: process/name
        ",
        |cells| refused(&field(cells[0])),
    );
}

#[test]
fn an_enum_names_what_is_an_integer() {
    // The importer takes a field of bytes, and the check says what it is.
    table(
        "
        type: u1 => fine
        type: s8 => fine
        type: b1 => fine
        type: b3 => fine
        size: 1 => bytes
        contents: a => bytes
        type: str, size: 1 => a string
        type: u => a structure of the type `t::u`
        type: f4be => a float
        type: f8 => a float
        ",
        |cells| {
            let source = format!(
                "meta: {{id: t, endian: le, encoding: ASCII}}\nseq: [{{id: a, {}, enum: e}}]\ntypes: {{u: {{seq: []}}}}\nenums: {{e: {{1: a}}}}\n",
                cells[0]
            );
            check_alone(&source).map_or_else(
                |error| {
                    error
                        .msg
                        .replace("/seq/0/enum: an enum names whole numbers, and this is ", "")
                },
                |_| "fine".into(),
            )
        },
    );
    // A parameter is of a type that is one.
    let param = |keys: &str| {
        refused(&format!(
            "meta: {{id: t}}\nparams: [{{id: a{keys}, enum: e}}]\n"
        ))
    };
    for ty in ["u1", "s4", "b2", "b64"] {
        assert_eq!(param(&format!(", type: {ty}")), "read", "{ty}");
    }
    for keys in [
        "",
        ", type: b1",
        ", type: bool",
        ", type: f4",
        ", type: f8",
        ", type: str",
        ", type: bytes",
        ", type: any",
        ", type: u",
        ", type: 'u1[]'",
    ] {
        assert_eq!(param(keys), "2: param/enum", "{keys}");
    }
}

#[test]
fn fixed_bytes_are_those_that_each_item_writes() {
    table(
        "
        # A number between quotes is a byte, in base ten or sixteen, and
        # anything else is a text.
        ['65'] => 41
        ['7', '007', '-1', '0x41', '0xfF'] => 0707ff41ff
        ['+5', '0X41', '0x', '-0x1', '6 5', '65a', '-', ''] => '+50X410x-0x16 565a-'
        [0o17, 0X1f] => '0o170X1f'
        # The numbers of YAML, with no quotes: octal after a zero.
        [65, 0x42, C] => 'ABC'
        [-1, -128, 255, 010] => ff80ff08
        [0b101, 1:30, 0x_41] => 055a41
        # A text that stands alone is no byte.
        '65' => '65'
        '0x41' => '0x41'
        3DI => '3DI'
        '' =>
        [] =>
        ",
        |cells| {
            let What::Magic(found) = read(&field(&format!("contents: {}", cells[0])))
                .seq
                .remove(0)
                .what
            else {
                panic!("fixed bytes")
            };
            let text = String::from_utf8(found.clone())
                .ok()
                .filter(|text| text.bytes().all(|byte| (b' '..=b'~').contains(&byte)));
            match text {
                Some(text) if text.len() != 1 && !text.is_empty() => format!("'{text}'"),
                _ => found.iter().map(|byte| format!("{byte:02x}")).collect(),
            }
        },
    );
    for written in [
        // Alone, YAML gives a number, a boolean or nothing, and no text.
        "65",
        "0x41",
        "1.5",
        "02.10",
        "true",
        "no",
        "~",
        "",
        "{a: 1}",
        // In a sequence, all but a number that is a byte.
        "['256']",
        "['-129']",
        "['0x100']",
        "['99999999999999999999999999999999999999999']",
        "[256]",
        "[-129]",
        "[0x100]",
        "[99999999999]",
        "[1.5]",
        "[true]",
        "[~]",
        "[[1]]",
        "[{a: 1}]",
    ] {
        assert_eq!(
            refused(&field(&format!("contents: {written}"))),
            "2: attr/contents",
            "{written}"
        );
    }
}

#[test]
fn a_boolean_or_a_float_is_the_one_that_yaml_reads() {
    // The names of an enum: `010` is octal, and a boolean is true or false.
    let source = "meta: {id: t}\nenums: {e: {010: off, 9: ON, 2: 'yes', 3: {id: No}, 4: y, 5: tRue, 6: {id: \"on\"}}}\n";
    let values = read(source).enums.remove(0).values;
    let values: Vec<_> = values
        .iter()
        .map(|(value, name)| (*value, name.as_str()))
        .collect();
    assert_eq!(
        values,
        [
            (8, "false"),
            (9, "true"),
            (2, "yes"),
            (3, "false"),
            (4, "y"),
            (5, "tRue"),
            (6, "on")
        ]
    );
    // In an expression, between quotes and beside anything else it is a name.
    table(
        "
        true => Bool(true)
        Yes => Bool(true)
        on => Bool(true)
        OFF => Bool(false)
        'Yes' => Name(\"Yes\")
        'on' => Name(\"on\")
        1.5 => Float(1.5)
        .5 => Float(0.5)
        1. => Float(1.0)
        -0.25 => Float(-0.25)
        +2.5 => Float(2.5)
        1_0.2_5 => Float(10.25)
        1e3 => Float(1000.0)
        25E-1 => Float(2.5)
        .inf => 2: attr/value
        ",
        |cells| {
            let source = format!(
                "meta: {{id: t}}\ninstances: {{i: {{value: {}}}}}\n",
                cells[0]
            );
            match import(&source).map(|mut ty| ty.instances.remove(0).body) {
                Ok(InstanceBody::Value { value, .. }) => format!("{value:?}"),
                Ok(other) => format!("{other:?}"),
                Err(error) => format!("{}: {}", error.line, error.construct),
            }
        },
    );
}

#[test]
fn a_process_with_no_argument_or_another_one_is_a_function_of_its_name() {
    table(
        "
        zlib => Zlib
        xor( 1 ) => Xor(Int(1))
        rol(2) => Rol(Int(2))
        ror(3) => Ror(Int(3))
        # Those that Kaitai has with other arguments, and the others.
        xor => xor []
        rol => rol []
        ror => ror []
        zlib(1) => zlib [Int(1)]
        zlib(1, 2) => zlib [Int(1), Int(2)]
        a.b_2.c => a.b_2.c []
        rolx(1, 2) => rolx [Int(1), Int(2)]
        ",
        |cells| match read(&field(&format!("size: 1, process: '{}'", cells[0])))
            .seq
            .remove(0)
            .process
            .unwrap()
        {
            Process::Custom { name, args } => format!("{name} {args:?}"),
            process => format!("{process:?}"),
        },
    );
}

#[test]
fn documentation_goes_with_what_has_some() {
    let keys = |meta: &str, choice: &str| {
        format!(
            "meta: {{id: t{meta}}}
doc: a
params: [{{id: p, type: u1, doc: a, doc-ref: a}}]
seq: [{{id: a, doc: a, doc-ref: [a], type: {{switch-on: p, cases: {{1: u1}}{choice}}}}}]
instances: {{i: {{value: 1, doc: a}}}}
enums: {{e: {{1: {{id: one, doc: a}}}}}}
"
        )
    };
    assert_eq!(refused(&keys(", -doc: a", ", -doc: a")), "read");
    for key in ["doc", "doc-ref"] {
        let more = format!(", {key}: a");
        assert_eq!(
            refused(&keys(&more, "")),
            format!("1: unknown key/meta: {key}")
        );
        assert_eq!(
            refused(&keys("", &more)),
            format!("4: unknown key/switch: {key}")
        );
    }
}

#[test]
fn types_instances_parameters_and_imports_have_their_names() {
    // From their keys, for a nested type and an instance.
    let source = "meta: {id: t}\nseq: [{id: a, type: u}]\ntypes: {u: {meta: {id: other}, seq: [{id: b, type: u1}]}}\ninstances: {i: {id: other, pos: 0, type: u1}}\n";
    let named = read(source);
    assert_eq!(
        named,
        read(
            &source
                .replace("meta: {id: other}, ", "")
                .replace("id: other, ", "")
        )
    );
    assert_eq!(
        (named.types[0].id.as_str(), named.instances[0].id.as_str()),
        ("u", "i")
    );
    // It is still a name, and a computed instance has no such key.
    assert_eq!(
        refused(&source.replace("meta: {id: other}", "meta: {id: Other One}")),
        "3: meta/id"
    );
    assert_eq!(
        refused("meta: {id: t}\ninstances: {i: {id: i, value: 1}}\n"),
        "2: instance/value with id"
    );
    // A parameter with no name is called by its place.
    let source = "meta: {id: t}\nparams: [{id: a, type: u1}, {type: str}, {id: c}, {}]\n";
    let ids: Vec<String> = read(source).params.into_iter().map(|one| one.id).collect();
    assert_eq!(ids, ["a", "_unnamed1", "c", "_unnamed3"]);
    // One import may be written alone.
    table(
        "a => a\n/common/a => /common/a\n[a, b] => a b\n[] =>\n{a: b} => 1: meta/imports",
        |cells| {
            let imports = import(&format!("meta: {{id: t, imports: {}}}\n", cells[0]));
            imports.map_or_else(
                |error| format!("{}: {}", error.line, error.construct),
                |ty| ty.imports.join(" "),
            )
        },
    );
}

#[test]
fn the_value_switched_on_stands_where_a_case_names_it() {
    // The key of the only case, and what its type is given.
    table(
        r#"
        switch-on: n + 1, cases: {_on: 'u(_on, 2 * _on, x._on, [_on])'} => (n + 1): (n + 1), (2 * (n + 1)), x._on, [(n + 1)]
        switch-on: 'k.f(1)[2]', cases: {1: 'u(f"a{_on}", "_on")'} => 1: f"a{k.f(1)[2]}", "_on"
        # Before what is switched on is written, too.
        cases: {_on + 1: u}, switch-on: n => (n + 1):
        "#,
        |cells| {
            let What::Switch(switch) = read(&field(&format!("type: {{{}}}", cells[0])))
                .seq
                .remove(0)
                .what
            else {
                panic!("a switch")
            };
            let (Some(key), What::User { args, .. }) = &switch.cases[0] else {
                panic!("{switch:?}")
            };
            let args: Vec<String> = args.iter().map(Expr::to_string).collect();
            format!("{key}: {}", args.join(", ")).trim_end().into()
        },
    );
    // Only in the cases: elsewhere it is a name like another.
    let attr = read(&field(
        "type: {switch-on: _on, cases: {1: u(_on)}}, if: _on == 1",
    ))
    .seq
    .remove(0);
    assert_eq!(attr.cond.unwrap().to_string(), "(_on == 1)");
}

#[test]
fn the_value_switched_on_takes_so_much_in_the_cases_and_no_more() {
    // It is a hundred bytes long as it is stored, quotes included.
    let on = format!("\"{}\"", "a".repeat(98));
    let most = MAX_ON_BYTES / 100;
    let named = |times: usize| vec!["_on"; times].join(", ");
    // In one case, in all of them together, and in one expression.
    let shapes: [(usize, &dyn Fn(usize) -> String); 3] = [
        (most, &|times| format!("1: 'u({})'", named(times))),
        (most / 2, &|times| {
            format!("1: 'u({0})', 2: 'u({0})'", named(times))
        }),
        (most, &|times| format!("1: 'u([{}])'", named(times))),
    ];
    for (most, cases) in shapes {
        let of = |times| {
            refused(&field(&format!(
                "type: {{switch-on: '{on}', cases: {{{}}}}}",
                cases(times)
            )))
        };
        assert_eq!([most, most + 1].map(of), ["read", "2: switch/_on"]);
    }
    // It nests no deeper than an expression may: the value is `on + 1` deep,
    // and stands under `arg` more.
    let deep = |of: &str, members: usize| format!("{of}{}", ".a".repeat(members));
    let half = MAX_DEPTH / 2;
    let nested = |arg| {
        refused(&field(&format!(
            "type: {{switch-on: {}, cases: {{1: u({})}}}}",
            deep("n", half),
            deep("_on", arg)
        )))
    };
    assert_eq!([half - 1, half].map(nested), ["read", "2: switch/_on"]);
}

#[test]
fn arguments_are_those_of_a_call() {
    // Of a type, and of a function that decodes. A comma after the last is
    // for a type alone.
    table(
        "
        => read, read
        (1) => read, read
        ( 1 , 2 ) => read, read
        ((1) + (2)) => read, read
        ([1, 2,], x.f(3)) => read, read
        () => 2: type/arguments, 2: process/arguments
        ( ) => 2: type/arguments, 2: process/arguments
        (,) => 2: type/arguments, 2: process/arguments
        (1,,) => 2: type/arguments, 2: process/arguments
        (, 1) => 2: type/arguments, 2: process/arguments
        (1 2) => 2: type/arguments, 2: process/arguments
        (1) + f(2) => 2: type/arguments, 2: process/arguments
        (1).f(2) => 2: type/arguments, 2: process/arguments
        (1, ) => read, 2: process/arguments
        (1, 2,) => read, 2: process/arguments
        ",
        |cells| {
            let of = |keys: String| refused(&field(&keys));
            format!(
                "{}, {}",
                of(format!("type: 'u{}'", cells[0])),
                of(format!("size: 1, process: 'foo{}'", cells[0]))
            )
        },
    );
}
