//! Where a description says in Kaitai Struct what it did not say here: what
//! each construct gives was worked out from the compiler of Kaitai and from
//! its runtimes, with bytes small enough to be read by hand.

use trame_core::expr::Expr;
use trame_core::model::{InstanceBody, Process, Type, What};
use trame_ksy::import::import;

#[track_caller]
fn read(source: &str) -> Type {
    import(source).unwrap_or_else(|error| panic!("{error}\n{source}"))
}

/// The construct that is refused, and its line.
#[track_caller]
fn refused(source: &str) -> (String, usize) {
    let error = import(source).expect_err(source);
    (error.construct, error.line)
}

/// A description whose only field has these keys.
fn field(keys: &str) -> String {
    format!("meta: {{id: t, encoding: ASCII}}\nseq:\n  - {{id: a, {keys}}}\ntypes: {{u: {{}}}}\n")
}

#[test]
fn fixed_bytes_are_those_that_each_item_writes() {
    let bytes = |written: &str| {
        let attr = read(&field(&format!("contents: {written}"))).seq.remove(0);
        match attr.what {
            What::Magic(bytes) => bytes,
            what => panic!("{written}: {what:?}"),
        }
    };
    for (written, expected) in [
        // A number between quotes is a byte, in base ten or sixteen.
        ("['65']", &b"A"[..]),
        ("['7', '007', '-1', '0x41', '0xfF']", b"\x07\x07\xffA\xff"),
        // Anything else is a text.
        (
            "['+5', '0X41', '0x', '-0x1', '6 5', '65a', '-', '']",
            b"+50X410x-0x16 565a-",
        ),
        ("[0o17, 0X1f]", b"0o170X1f"),
        // The numbers of YAML, with no quotes.
        ("[0b101, 010, 1:30, 0x_41]", b"\x05\x08\x5aA"),
        // A text that stands alone is no byte.
        ("'65'", b"65"),
        ("'0x41'", b"0x41"),
        ("3DI", b"3DI"),
        ("''", b""),
        ("[]", b""),
    ] {
        assert_eq!(bytes(written), expected, "{written}");
    }
}

#[test]
fn fixed_bytes_that_are_no_text_and_no_byte_are_refused() {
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
        // In a sequence, all but a number that is a byte.
        "['256']",
        "['-129']",
        "['0x100']",
        "['99999999999999999999999999999999999999999']",
        "[256]",
        "[1.5]",
        "[true]",
        "[~]",
        "[[1]]",
        "[{a: 1}]",
        "{a: 1}",
    ] {
        let (construct, line) = refused(&field(&format!("contents: {written}")));
        assert_eq!(
            (construct.as_str(), line),
            ("attr/contents", 3),
            "{written}"
        );
    }
}

#[test]
fn a_name_of_an_enum_that_yaml_makes_a_boolean_is_true_or_false() {
    let source = "
meta: {id: t}
enums: {switch: {0: off, 1: ON, 2: 'yes', 3: {id: No}, 4: y, 5: tRue, 6: {id: \"on\"}}}
";
    let values = read(source).enums.remove(0).values;
    let names: Vec<_> = values.iter().map(|value| value.1.as_str()).collect();
    assert_eq!(names, ["false", "true", "yes", "false", "y", "tRue", "on"]);
}

#[test]
fn a_boolean_of_yaml_is_one_in_an_expression() {
    let value = |written: &str| {
        let source = format!("meta: {{id: t}}\ninstances: {{i: {{value: {written}}}}}\n");
        read(&source).instances.remove(0)
    };
    for (written, same) in [("Yes", "true"), ("on", "true"), ("OFF", "false")] {
        assert_eq!(value(written), value(same), "{written}");
        // Between quotes, and beside anything else, it is a name.
        assert_ne!(value(&format!("'{written}'")), value(same), "{written}");
    }
    assert_ne!(value("true"), value("false"));
}

#[test]
fn a_boolean_between_quotes_is_a_text_and_no_boolean() {
    for value in ["'true'", "\"no\"", "1", "y"] {
        let source = field(&format!("size-eos: {value}"));
        assert_eq!(refused(&source), ("attr/size-eos".into(), 3), "{value}");
    }
}

#[test]
fn nothing_where_a_text_goes_is_refused() {
    for (keys, construct) in [
        ("type: ", "attr/type"),
        ("type: ~", "attr/type"),
        ("size: null", "attr/size"),
        ("size: Null", "attr/size"),
        ("type: str, size: 1, encoding: ", "attr/encoding"),
        ("size: 1, if: ", "attr/if"),
        ("type: u1, valid: ", "valid/eq"),
        ("type: {switch-on: 1, cases: {1: }}", "switch/case type"),
    ] {
        assert_eq!(refused(&field(keys)), (construct.into(), 3), "{keys}");
    }
    // Between quotes it is a text: here, a name.
    read(&field("size: \"'null'.length\""));
    read(&field("type: 'null'"));
}

#[test]
fn a_float_is_the_one_that_yaml_reads() {
    let value = |written: &str| {
        let source = format!("meta: {{id: t}}\ninstances: {{i: {{value: {written}}}}}\n");
        match read(&source).instances.remove(0).body {
            InstanceBody::Value { value, .. } => value,
            other => panic!("{other:?}"),
        }
    };
    for (written, number) in [
        ("1.5", 1.5),
        (".5", 0.5),
        ("1.", 1.0),
        ("-0.25", -0.25),
        ("+2.5", 2.5),
        ("1_0.2_5", 10.25),
        ("1e3", 1000.0),
        ("25E-1", 2.5),
    ] {
        assert_eq!(value(written), Expr::Float(number), "{written}");
    }
    let nowhere = "meta: {id: t}\ninstances: {i: {value: .inf}}\n";
    assert_eq!(refused(nowhere), ("attr/value".into(), 2));
}

#[test]
fn a_process_with_no_argument_or_another_one_is_a_function_of_its_name() {
    let process = |written: &str| {
        let source = field(&format!("size: 1, process: '{written}'"));
        read(&source).seq.remove(0).process.unwrap()
    };
    let function = |name: &str, args: &[i128]| Process::Custom {
        name: name.into(),
        args: args.iter().map(|arg| Expr::Int(*arg)).collect(),
    };
    for name in ["xor", "rol", "ror"] {
        assert_eq!(process(name), function(name, &[]));
    }
    assert_eq!(process("zlib(1)"), function("zlib", &[1]));
    assert_eq!(process("a.b_2.c"), function("a.b_2.c", &[]));
    assert_eq!(process("rolx(1, 2)"), function("rolx", &[1, 2]));
    // Those that Kaitai has.
    assert_eq!(process("zlib"), Process::Zlib);
    assert_eq!(process("xor( 1 )"), Process::Xor(Expr::Int(1)));
    assert_eq!(process("rol(2)"), Process::Rol(Expr::Int(2)));
    assert_eq!(process("ror(3)"), Process::Ror(Expr::Int(3)));
}

#[test]
fn a_process_that_kaitai_cannot_read_is_refused() {
    for (written, construct) in [
        ("xor()", "process/arguments"),
        ("zlib()", "process/arguments"),
        ("foo( )", "process/arguments"),
        ("xor(1,)", "process/arguments"),
        ("xor(1, 2)", "process/xor"),
        ("Foo", "process/name"),
        ("_foo", "process/name"),
        ("xor (1)", "process/name"),
        ("1x", "process/name"),
        ("foo(1", "process/name"),
        ("foo(1) + 1", "process/name"),
        ("", "process/name"),
    ] {
        let source = field(&format!("size: 1, process: '{written}'"));
        assert_eq!(refused(&source), (construct.into(), 3), "{written}");
    }
}

#[test]
fn a_type_is_given_a_value_at_least_between_parentheses() {
    let args = |written: &str| match read(&field(&format!("type: '{written}'")))
        .seq
        .remove(0)
        .what
    {
        What::User { args, .. } => args.len(),
        other => panic!("{other:?}"),
    };
    let counts = ["u", "u(1)", "u (1)", "u(1, )", "u(1, 2)"].map(args);
    assert_eq!(counts, [0, 1, 1, 1, 2]);
    for written in ["u()", "u( )", "u(,)", "u1()"] {
        let source = field(&format!("type: '{written}'"));
        assert_eq!(refused(&source), ("type/arguments".into(), 3), "{written}");
    }
}
