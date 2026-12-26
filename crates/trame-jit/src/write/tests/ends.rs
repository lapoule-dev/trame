//! Lists that end at an element: one that is given no element is for the
//! reference to refuse.

use trame_core::write::Refused;

use super::*;

/// A list that ends at one of its elements has one at least. Code writes
/// none of one that is given empty: it asks the reference, which says why
/// there is no file.
#[test]
fn a_list_that_ends_at_an_element_is_not_written_empty() {
    let rows = [
        // Numbers, structures, strings, and what a number chooses.
        ("type: u1", "_ == 0", Put::Int(0)),
        ("type: u2le", "_ == 0", Put::Int(0)),
        ("type: e", "_.v == 0", map(&[("v", Put::Int(0))])),
        (
            "type: strz, encoding: ASCII",
            "_ == 'z'",
            Put::Str("z".into()),
        ),
        (
            "type: {switch-on: 1, cases: {1: u1}}",
            "_ == 0",
            Put::Int(0),
        ),
    ];
    for (what, ends, last) in rows {
        let both = Both::new(&format!(
            "{{meta: {{id: t}}, seq: [{{id: l, {what}, repeat: until, repeat-until: {ends}}}, \
             {{id: r, size-eos: true}}], types: {{e: {{seq: [{{id: v, type: u1}}]}}}}}}"
        ));
        let file = |l: Vec<Put>| {
            let rest = Put::Bytes(vec![0, 1]);
            map(&[("l", Put::List(l.into())), ("r", rest)])
        };
        // With its last element, code writes all of it.
        assert!(bytes(&both, &file(vec![last])).is_some(), "{what}");
        assert_eq!(both.asked(), [], "{what}");
        // With none, what follows it would be read as its elements.
        let refused = both.made(&file(vec![]), None).unwrap_err().refused;
        let Refused::Given { path, why } = refused else {
            panic!("{what}: {refused:?}");
        };
        assert_eq!(path, "l", "{what}");
        assert!(why.starts_with("it has one element at least"), "{why}");
        assert_eq!(both.asked(), [("t/l".to_string(), 1)], "{what}");
    }
}

/// A list that ends otherwise may have no element, and code writes it.
#[test]
fn a_list_that_ends_otherwise_is_written_empty() {
    let rows = [
        ("seq: [{id: l, type: u1, repeat: eos}]", vec![]),
        (
            "seq: [{id: n, type: u1}, {id: l, type: e, repeat: expr, repeat-expr: n}], \
             types: {e: {seq: [{id: v, type: u1}]}}",
            vec![0],
        ),
    ];
    for (part, file) in rows {
        let both = Both::new(&format!("{{meta: {{id: t}}, {part}}}"));
        let made = bytes(&both, &map(&[("l", list([]))]));
        assert_eq!(made, Some(file), "{part}");
        assert_eq!(both.asked(), [], "{part}");
    }
}
