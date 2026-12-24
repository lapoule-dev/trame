//! The keys of a description, those that the compiler of Kaitai Struct
//! takes: what each becomes in the model, and the ones it takes and makes
//! nothing of, which leave the model as it is without them.

use trame_core::expr::{Expr, MAX_DEPTH};
use trame_core::model::{Type, What};
use trame_ksy::import::{MAX_ON_BYTES, import};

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
fn a_key_that_says_nothing_where_it_stands_is_passed_over() {
    for (keys, alone) in [
        // How a terminator is treated, where there is none.
        ("size: 4, consume: false", "size: 4"),
        ("size: 4, include: true, eos-error: false", "size: 4"),
        (
            "type: str, size-eos: true, include: true",
            "type: str, size-eos: true",
        ),
        ("type: u, consume: false", "type: u"),
        ("type: u2be, include: false", "type: u2be"),
        ("type: b3, eos-error: false", "type: b3"),
        // A terminator, where the width is known.
        ("type: u1, terminator: 0", "type: u1"),
        ("type: f4le, terminator: 7, consume: false", "type: f4le"),
        ("type: b3, terminator: 0", "type: b3"),
        // How far fixed bytes go, which is as far as they do.
        ("contents: ab, size: 2", "contents: ab"),
        ("contents: ab, size: 3", "contents: ab"),
        ("contents: ab, size: n", "contents: ab"),
        ("contents: ab, size-eos: true", "contents: ab"),
        ("contents: ab, size: 1, size-eos: true", "contents: ab"),
        ("contents: ab, terminator: 0, include: true", "contents: ab"),
        ("contents: ab, pad-right: 0", "contents: ab"),
        // Padding, where nothing has a size.
        ("terminator: 0, pad-right: 32", "terminator: 0"),
        (
            "type: str, terminator: 0, pad-right: 32",
            "type: str, terminator: 0",
        ),
        ("type: strz, pad-right: 32", "type: strz"),
        ("type: u, pad-right: 32", "type: u"),
        (
            "type: u, terminator: 0, pad-right: 32",
            "type: u, terminator: 0",
        ),
        (
            "type: {switch-on: 1, cases: {1: u}}, pad-right: 32",
            "type: {switch-on: 1, cases: {1: u}}",
        ),
        // Notes in what a value must be.
        (
            "type: u1, valid: {min: 1, -note: x}",
            "type: u1, valid: {min: 1}",
        ),
        // The type is looked for as without it.
        ("type: '::u'", "type: u"),
        ("type: '::u(1)'", "type: u(1)"),
    ] {
        assert_eq!(read(&field(keys)), read(&field(alone)), "{keys}");
    }
}

#[test]
fn a_key_that_says_something_is_not_passed_over() {
    for (keys, without) in [
        (
            "size: 4, terminator: 0, consume: false",
            "size: 4, terminator: 0",
        ),
        ("size: 4, terminator: 0", "size: 4"),
        ("size: 4, pad-right: 32", "size: 4"),
        ("size-eos: true, pad-right: 32", "size-eos: true"),
        ("type: strz, include: true", "type: strz"),
        ("type: strz, eos-error: false", "type: strz"),
        ("contents: ab, process: xor(1)", "contents: ab"),
        ("type: u, terminator: 0", "type: u"),
        (
            "type: {switch-on: 1, cases: {1: strz}}, eos-error: false",
            "type: {switch-on: 1, cases: {1: strz}}",
        ),
    ] {
        assert_ne!(read(&field(keys)), read(&field(without)), "{keys}");
    }
}

#[test]
fn what_kaitai_refuses_of_a_field_is_refused() {
    for (keys, construct) in [
        ("type: u4be, size: 4", "attr/size on a fixed width"),
        ("type: b4, size-eos: true", "attr/size on a fixed width"),
        ("type: u1, pad-right: 0", "attr/pad-right"),
        ("type: u1, terminator: 0, pad-right: 0", "attr/pad-right"),
        ("pad-right: 0", "attr/bytes with no size"),
        ("consume: false", "attr/bytes with no size"),
        ("type: str, consume: false", "attr/string with no size"),
        ("type: str, pad-right: 0", "attr/string with no size"),
        ("size: 1, size-eos: true", "attr/size"),
        ("contents: ab, type: u", "attr/contents"),
        ("contents: ab, encoding: ASCII", "attr/encoding"),
        ("type: ':::u'", "type/name"),
        ("type: '::'", "type/name"),
        ("type: 'u::'", "type/name"),
        (
            "type: u1, valid: {min: 1, note: x}",
            "unknown key/valid: note",
        ),
    ] {
        assert_eq!(refused(&field(keys)), (construct.into(), 3), "{keys}");
    }
}

#[test]
fn a_substream_that_is_not_copied_reads_the_same() {
    let with = |more: &str| format!("meta: {{id: t{more}}}\nseq: [{{id: a, type: u1}}]\n");
    for value in ["true", "false", "yes", "Off"] {
        let one = with(&format!(", ks-zero-copy-substream: {value}"));
        assert_eq!(read(&one), read(&with("")), "{value}");
    }
    for value in ["1", "maybe", "[true]", "'yes'"] {
        let one = with(&format!(", ks-zero-copy-substream: {value}"));
        assert_eq!(
            refused(&one),
            ("meta/ks-zero-copy-substream".into(), 1),
            "{value}"
        );
    }
}

#[test]
fn every_word_of_yaml_for_true_and_false_says_the_same() {
    let with = |value: &str| field(&format!("terminator: 0, consume: {value}"));
    let [yes, no] = ["true", "false"].map(|value| read(&with(value)));
    assert_ne!(yes, no);
    for value in ["True", "TRUE", "yes", "Yes", "YES", "on", "On", "ON"] {
        assert_eq!(read(&with(value)), yes, "{value}");
    }
    for value in ["False", "FALSE", "no", "No", "NO", "off", "Off", "OFF"] {
        assert_eq!(read(&with(value)), no, "{value}");
    }
}

#[test]
fn a_nested_type_and_an_instance_have_their_names_from_their_keys() {
    let source = "
meta: {id: t}
seq: [{id: a, type: u}]
types: {u: {meta: {id: other}, seq: [{id: b, type: u1}]}}
instances: {i: {id: other, pos: 0, type: u1}}
";
    let alone = source
        .replace("meta: {id: other}, ", "")
        .replace("id: other, ", "");
    assert_eq!(read(source), read(&alone));
    assert_eq!(read(source).types[0].id, "u");
    assert_eq!(read(source).instances[0].id, "i");
    // It is still a name.
    let odd = source.replace("meta: {id: other}", "meta: {id: Other One}");
    assert_eq!(refused(&odd), ("meta/id".into(), 4));
    // A computed instance has no such key.
    let value = "meta: {id: t}\ninstances: {i: {id: i, value: 1}}\n";
    assert_eq!(refused(value), ("instance/value with id".into(), 2));
}

#[test]
fn one_import_may_be_written_alone() {
    let read = |imports: &str| read(&format!("meta: {{id: t, imports: {imports}}}\n")).imports;
    assert_eq!(read("a"), ["a"]);
    assert_eq!(read("/common/a"), ["/common/a"]);
    assert_eq!(read("[a, b]"), ["a", "b"]);
    assert_eq!(read("[]"), [""; 0]);
    let none = "meta: {id: t, imports: {a: b}}\n";
    assert_eq!(refused(none), ("meta/imports".into(), 1));
}

#[test]
fn a_parameter_with_no_name_is_called_by_its_place() {
    let source = "meta: {id: t}\nparams: [{id: a, type: u1}, {type: str}, {id: c}, {}]\n";
    let ids: Vec<String> = read(source).params.into_iter().map(|one| one.id).collect();
    assert_eq!(ids, ["a", "_unnamed1", "c", "_unnamed3"]);
}

#[test]
fn a_number_is_the_one_that_yaml_reads() {
    let size = |written: &str| match &read(&field(&format!("size: {written}"))).seq[0].extent {
        Some(extent) => format!("{extent:?}"),
        None => panic!("no size: {written}"),
    };
    for (written, number) in [
        ("010", "8"),
        ("0010", "8"),
        ("0_17", "15"),
        ("+010", "8"),
        ("00", "0"),
        ("0_", "0"),
        ("0x1F", "31"),
        ("1_000", "1000"),
    ] {
        assert_eq!(size(written), size(number), "{written}");
    }
    assert_eq!(size("-010"), size("-8"));
    // Between quotes, it is a text that holds an expression, in which no
    // number starts with a zero. And no octal number has an eight.
    for written in ["'010'", "08", "0_9", "010 + 1"] {
        let field = field(&format!("size: {written}"));
        assert_eq!(refused(&field), ("attr/size".into(), 3), "{written}");
    }
    let source = "meta: {id: t}\nenums: {e: {010: eight, 9: nine}}\n";
    let values = read(source).enums.remove(0).values;
    assert_eq!(values, [(8, "eight".into()), (9, "nine".into())]);
}

#[test]
fn an_item_of_fixed_bytes_is_a_byte_when_it_is_a_number() {
    let bytes = |written: &str| match &read(&field(&format!("contents: {written}"))).seq[0].what {
        What::Magic(bytes) => bytes.clone(),
        other => panic!("{written}: {other:?}"),
    };
    assert_eq!(bytes("[65, 0x42, C]"), b"ABC");
    assert_eq!(bytes("[-1, -128, 255, 010]"), [255, 128, 255, 8]);
    // Between quotes it is the byte that it writes, in a sequence alone.
    assert_eq!(bytes("['65', '-1', '0x42']"), [65, 255, 0x42]);
    assert_eq!(bytes("'65'"), b"65");
    for written in ["[256]", "[-129]", "[0x100]", "[99999999999]"] {
        let field = field(&format!("contents: {written}"));
        assert_eq!(refused(&field), ("attr/contents".into(), 3), "{written}");
    }
}

/// The expressions of the only case of the only field: its key, and what
/// its type is given.
fn case(on: &str, key: &str, ty: &str) -> (String, Vec<String>) {
    let keys = format!("type: {{switch-on: '{on}', cases: {{'{key}': '{ty}'}}}}");
    let what = read(&field(&keys)).seq.remove(0).what;
    let What::Switch(switch) = what else {
        panic!("{what:?}");
    };
    let (Some(key), What::User { args, .. }) = &switch.cases[0] else {
        panic!("{switch:?}");
    };
    (key.to_string(), args.iter().map(Expr::to_string).collect())
}

#[test]
fn the_value_switched_on_stands_where_a_case_names_it() {
    let args = |args: &[&str]| args.iter().map(ToString::to_string).collect::<Vec<_>>();
    assert_eq!(
        case("n + 1", "_on", "u(_on, 2 * _on, x._on, [_on])"),
        (
            "(n + 1)".into(),
            args(&["(n + 1)", "(2 * (n + 1))", "x._on", "[(n + 1)]"])
        )
    );
    assert_eq!(
        case("k.f(1)[2]", "_on > 1 ? 1 : 2", "u(f\"a{_on}\", \"_on\")").1,
        args(&[r#"f"a{k.f(1)[2]}""#, r#""_on""#])
    );
    // Before what is switched on is written, too.
    let source = field("type: {cases: {_on + 1: u}, switch-on: n}");
    let What::Switch(switch) = read(&source).seq.remove(0).what else {
        panic!("a switch");
    };
    assert_eq!(switch.cases[0].0.as_ref().unwrap().to_string(), "(n + 1)");
    // Only in the cases: elsewhere it is a name like another.
    let source = field("type: {switch-on: _on, cases: {1: u(_on)}}, if: _on == 1");
    let attr = read(&source).seq.remove(0);
    assert_eq!(attr.cond.unwrap().to_string(), "(_on == 1)");
}

#[test]
fn the_value_switched_on_takes_so_many_bytes_in_the_cases_and_no_more() {
    // It is a hundred bytes long as it is stored, quotes included.
    let on = format!("\"{}\"", "a".repeat(98));
    let named = |times: usize| {
        let args = vec!["_on"; times].join(", ");
        field(&format!(
            "type: {{switch-on: '{on}', cases: {{1: 'u({args})'}}}}"
        ))
    };
    let most = MAX_ON_BYTES / 100;
    read(&named(most));
    assert_eq!(refused(&named(most + 1)), ("switch/_on".into(), 3));
    // In all the cases together.
    let both = |times: usize| {
        let args = vec!["_on"; times].join(", ");
        let cases = format!("1: 'u({args})', 2: 'u({args})'");
        field(&format!("type: {{switch-on: '{on}', cases: {{{cases}}}}}"))
    };
    read(&both(most / 2));
    assert_eq!(refused(&both(most / 2 + 1)), ("switch/_on".into(), 3));
    // In one expression.
    let listed = |times: usize| {
        let items = vec!["_on"; times].join(", ");
        field(&format!(
            "type: {{switch-on: '{on}', cases: {{1: 'u([{items}])'}}}}"
        ))
    };
    read(&listed(most));
    assert_eq!(refused(&listed(most + 1)), ("switch/_on".into(), 3));
}

#[test]
fn the_value_switched_on_nests_no_deeper_than_an_expression_may() {
    let deep = |members: usize| format!("n{}", ".a".repeat(members));
    // The value is `on + 1` deep, and stands under `arg` more.
    let nested = |on: usize, arg: usize| {
        let arg = format!("_on{}", ".a".repeat(arg));
        field(&format!(
            "type: {{switch-on: {}, cases: {{1: u({arg})}}}}",
            deep(on)
        ))
    };
    let half = MAX_DEPTH / 2;
    read(&nested(half, half - 1));
    assert_eq!(refused(&nested(half, half)), ("switch/_on".into(), 3));
}

#[test]
fn arguments_are_those_of_a_call() {
    let both = |args: &str| {
        let of = |keys: String| import(&field(&keys)).map_err(|error| error.construct);
        let ty = of(format!("type: 'u{args}'"));
        let process = of(format!("size: 1, process: 'foo{args}'"));
        (ty.map(|_| ()), process.map(|_| ()))
    };
    for args in ["", "(1)", "( 1 , 2 )", "((1) + (2))", "([1, 2,], x.f(3))"] {
        assert_eq!(both(args), (Ok(()), Ok(())), "{args}");
    }
    let refused = (
        Err("type/arguments".to_string()),
        Err("process/arguments".to_string()),
    );
    for args in [
        "()",
        "( )",
        "(,)",
        "(1,,)",
        "(, 1)",
        "(1 2)",
        "(1) + f(2)",
        "(1).f(2)",
    ] {
        assert_eq!(both(args), refused, "{args}");
    }
    // A comma after the last is for a type alone.
    for args in ["(1, )", "(1, 2,)"] {
        assert_eq!(both(args), (Ok(()), refused.1.clone()), "{args}");
    }
}
