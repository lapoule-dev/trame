//! What `-join` says of an instance in the model, and what is refused of it.

use trame_core::expr::parse;
use trame_core::model::{Attr, Extent, InstanceBody, Joined, Size};
use trame_ksy::check::check_alone;
use trame_ksy::import::import;
use trame_testing::tables::table;

/// A description whose instance `all` has these keys, and that has a list of
/// bytes and one of structures.
fn joining(keys: &str) -> String {
    format!(
        "meta: {{id: t, encoding: ASCII}}\n\
         seq: [{{id: n, type: u1}}, {{id: raw, size: 2, repeat: eos}}, {{id: parts, type: part, repeat: eos}}]\n\
         instances: {{all: {{{keys}}}}}\n\
         types: {{part: {{seq: [{{id: kind, type: u1}}, {{id: data, size: 2}}]}}}}\n"
    )
}

/// The position of the instance, and what it reads there.
#[track_caller]
fn read(keys: &str) -> (String, Attr) {
    let source = joining(keys);
    let ty = import(&source).unwrap_or_else(|error| panic!("{error}\n{source}"));
    match &ty.instances[0].body {
        InstanceBody::Read {
            pos,
            io: None,
            attr,
        } => (format!("{pos:?}"), (**attr).clone()),
        body => panic!("{keys}: {body:?}"),
    }
}

#[test]
fn an_instance_reads_the_bytes_that_the_elements_of_a_list_hold() {
    let joined = |of: &str, each: &str, cond: Option<&str>| {
        let expr = |text: &str| parse(text).unwrap();
        Some(Joined {
            of: expr(of),
            each: expr(each),
            cond: cond.map(expr),
        })
    };
    // The element itself holds them, when nothing says what does.
    for keys in ["raw", "{of: raw}", "{of: raw, each: _}"] {
        let (_, attr) = read(&format!("-join: {keys}"));
        assert_eq!(attr.joined, joined("raw", "_", None), "{keys}");
    }
    let (_, attr) = read("-join: {if: _.kind == 1, each: _.data, of: parts}");
    assert_eq!(attr.joined, joined("parts", "_.data", Some("_.kind == 1")));
}

/// From the first of them on, and all of them.
#[test]
fn nothing_said_is_all_the_bytes_that_are_joined() {
    let all = |attr: &Attr| matches!(&attr.extent, Some(Extent::Sized { size, .. }) if *size == Size::ToEnd);
    for keys in [
        "",
        ", type: str",
        ", type: strz",
        ", type: part",
        ", type: u1",
        ", contents: ab",
        ", -layers: [zlib]",
        ", process: zlib",
        ", -opaque: true",
    ] {
        let (pos, attr) = read(&format!("-join: raw{keys}"));
        assert!(all(&attr), "{keys}: {attr:?}");
        assert_eq!(pos, "Some(Int(0))", "{keys}");
    }
    let (pos, attr) = read("-join: raw, pos: 1, size: 3, type: part");
    assert_eq!(pos, "Some(Int(1))");
    assert!(!all(&attr) && attr.extent.is_some(), "{attr:?}");
    let (_, attr) = read("-join: raw, terminator: 0");
    assert!(matches!(attr.extent, Some(Extent::Terminated(_))));
}

#[test]
fn what_is_said_wrong_is_refused_with_its_line() {
    table(
        "
        -join: raw => read
        -join: {of: raw, by: 2} => 3: unknown key/join: by
        -join: {each: _} => 3: join/of
        -join: {} => 3: join/of
        -join: [raw] => 3: join/of
        -join: {of: raw, each: _ +} => 3: join/each
        -join: {of: raw, if: _ +} => 3: join/if
        # It is what it reads that is in them, and nothing that is worked out.
        -join: raw, value: 1 => 3: instance/value with -join
        -join: raw, io: _root._io => 3: join/with io
        # Each would take them all.
        -join: raw, type: u1, repeat: eos => 3: join/repeated with no size
        -join: raw, type: u1, size: 1, repeat: eos => read
        ",
        |cells| {
            import(&joining(cells[0])).map_or_else(
                |error| format!("{}: {}", error.line, error.construct),
                |_| "read".into(),
            )
        },
    );
}

#[test]
fn it_is_read_of_an_instance_and_of_nothing_else() {
    table(
        "
        seq: [{id: a, size: 1, -join: a}] => misplaced key/-join
        types: {u: {-join: a}} => misplaced key/-join
        instances: {a: {pos: 0, size: 1, -joins: a}} => unknown key/-joins
        instances: {a: {pos: 0, size: 1, -joint: a}} => unknown key/-joint
        instances: {a: {pos: 0, size: 1, -joined-by: a}} => read
        ",
        |cells| {
            let source = format!("{{meta: {{id: t}}, {}}}", cells[0]);
            import(&source).map_or_else(|error| error.construct, |_| "read".into())
        },
    );
}

/// What each expression is worth is looked at before any file is read.
#[test]
fn what_is_joined_is_a_list_of_what_holds_bytes() {
    table(
        "
        {of: parts, each: _.data, if: _.kind == 1} => fine
        raw => fine
        n => /instances/all/-join: a list is wanted, and this is a whole number
        nil => /instances/all/-join: `nil` is no field, parameter or instance of the type `t`
        parts => /instances/all/-join: bytes is wanted, and this is a structure of the type `t::part`
        {of: parts, each: _.kind} => /instances/all/-join/each: bytes is wanted, and this is a whole number
        {of: parts, each: _.nil} => /instances/all/-join/each: `nil` is no field, parameter or instance of the type `t::part`
        {of: parts, each: _.data, if: _.kind} => /instances/all/-join/if: a boolean is wanted, and this is a whole number
        ",
        |cells| {
            let source = joining(&format!("-join: {}", cells[0]));
            check_alone(&source).map_or_else(|error| error.msg, |_| "fine".into())
        },
    );
}
