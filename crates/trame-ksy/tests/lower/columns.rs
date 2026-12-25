//! Arrays of numbers that nothing names: they are found as one field, and
//! the data is that of the numbers one by one.

use trame_core::lower::Reading;
use trame_core::plan::Functions;
use trame_core::prim::Prim;
use trame_testing::drawn::drawn;
use trame_testing::lowering::{library, places, written};
use trame_testing::tag;

/// How an array says how many elements it has.
#[derive(Clone, Copy, PartialEq)]
enum Many {
    Fixed,
    /// As many as a number of eight bytes with a sign says.
    Told,
    ToEnd,
}

#[tag(drawn)]
#[test]
fn numbers_found_at_once_are_those_found_one_by_one() {
    drawn(400, 100, |choices| {
        let prim = choices.pick(Prim::ALL);
        let many = choices.pick(&[Many::Fixed, Many::Told, Many::ToEnd]);
        let count = choices.below(9);
        let repeat = match many {
            Many::Fixed => format!("repeat: expr, repeat-expr: {count}"),
            Many::Told => "repeat: expr, repeat-expr: n".into(),
            Many::ToEnd => "repeat: eos".into(),
        };
        let source = |more: &str| {
            let list = format!("{{id: a, type: {}, {repeat}}}", prim.name());
            library(&format!(
                "meta: {{id: t}}\nseq: [{{id: n, type: s8be}}, {list}]\n{more}"
            ))
        };
        // The same once an expression names it.
        let (at_once, each) = (source(""), source("instances: {b: {value: a.size}}"));
        // Too many, less than none, or so many that their bytes are not
        // counted in 64 bits.
        let told = match choices.below(6) {
            0 => -1 - choices.below(3) as i64,
            1 => choices.pick(&[i64::MAX, i64::MIN, 1 << 61, 1 << 62, (1 << 61) + 1]),
            _ => count as i64,
        };
        let there = choices.below(9 * prim.size());
        let bytes: Vec<u8> = (0..there).map(|_| choices.byte()).collect();
        let input = [&told.to_be_bytes()[..], &bytes].concat();
        let expected = match many {
            Many::Fixed => Some(count),
            // Less than none is none.
            Many::Told => usize::try_from(told.max(0)).ok(),
            Many::ToEnd => there
                .is_multiple_of(prim.size())
                .then(|| there / prim.size()),
        };
        let expected = expected.filter(|count| *count <= there / prim.size());
        let of = |library| {
            let lowered = trame_core::lower::lower(library).unwrap();
            let column = Reading::Column(prim);
            let columns = lowered.fields.iter().filter(|one| one.reading == column);
            let columns = columns.count();
            (
                columns,
                written(library, &lowered, &Functions::default(), &input).unwrap(),
            )
        };
        let ((columns, found), (none, one_by_one)) = (of(&at_once), of(&each));
        assert_eq!((columns, none), (1, 0));
        assert_eq!(found.is_some(), expected.is_some(), "{input:02x?}");
        let (Some(found), Some(one_by_one)) = (found, one_by_one) else {
            return;
        };
        let count = expected.unwrap();
        assert_eq!(
            format!("{},\"b\":{count}}}", found.json.strip_suffix('}').unwrap()),
            one_by_one.json
        );
    });
}

#[test]
fn numbers_that_something_is_asked_of_are_found_one_by_one() {
    places(
        "
meta: {id: t}
seq: [{id: a, $}]
types: {pair: {seq: [{id: x, type: u1}]}}
enums: {e: {1: one}}
",
        "
        type: u1, repeat: eos => 0102 => 2: t/a 0..2, t/a 0..2
        type: u1, enum: e, repeat: eos => 0102 => 2: t/a 0..2, t/a 0..1, t/a 1..2
        type: u1, valid: {max: 9}, repeat: eos => 0102 => 2: t/a 0..2, t/a 0..1, t/a 1..2
        type: u1, repeat: until, repeat-until: _ == 2 => 0102 => 2: t/a 0..2, t/a 0..1, t/a 1..2
        ",
    );
}
