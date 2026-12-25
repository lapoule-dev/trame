//! Arrays of numbers: they are found as one field, the data is that of the
//! numbers one by one, and what is asked of a number is answered.

use trame_core::lower::{Field, Reading};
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
            let column =
                |field: &&Field| matches!(field.reading, Reading::Column { of, .. } if of == prim);
            let columns = lowered.fields.iter().filter(column).count();
            (
                columns,
                written(library, &lowered, &Functions::default(), &input).unwrap(),
            )
        };
        let ((columns, found), (named, one_by_one)) = (of(&at_once), of(&each));
        assert_eq!((columns, named), (1, 1));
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

/// The items of the list that a member is, as they are written.
fn items<'a>(data: &'a str, member: &str) -> Vec<&'a str> {
    let list = data.split_once(&format!("\"{member}\":[")).expect(data).1;
    let list = list.split_once(']').unwrap().0;
    list.split(',').filter(|item| !item.is_empty()).collect()
}

/// Two arrays in each of several structures, of a number of elements and up
/// to one of them, and values that ask for some: those of one structure, then
/// those of others.
#[tag(drawn)]
#[test]
fn each_number_that_is_asked_for_is_the_one_in_the_data() {
    drawn(300, 100, |choices| {
        let [a, b] = [(); 2].map(|()| choices.pick(Prim::ALL));
        let library = library(&format!(
            "
meta: {{id: t}}
seq: [{{id: all, type: one, repeat: eos}}]
instances: {{far: {{value: 'all.last.b[all.first.n]'}}, there: {{value: 'all[all.size / 2].b.first'}}}}
types:
  one:
    seq:
      - {{id: n, type: u1}}
      - {{id: a, type: {}, repeat: expr, repeat-expr: n}}
      - {{id: b, type: {}, repeat: until, repeat-until: _index == n}}
    instances:
      sizes: {{value: 'a.size * 100 + b.size'}}
      middle: {{value: 'a[n / 2]', if: n != 0}}
      first: {{value: b.first}}
      within: {{value: 'b[n / 2]'}}
      last: {{value: b.last}}
      again: {{value: a}}
",
            a.name(),
            b.name()
        ));
        let (count, most) = (1 + choices.below(3), choices.pick(&[0, 1, 5]));
        let mut input = Vec::new();
        let mut lengths = Vec::new();
        for _ in 0..count {
            // The last is as long as the first at least.
            let n = lengths.first().copied().unwrap_or(0) + choices.below(most + 1);
            lengths.push(n);
            input.push(n as u8);
            input.extend((0..n * a.size() + (n + 1) * b.size()).map(|_| choices.byte()));
        }
        let lowered = trame_core::lower::lower(&library).unwrap();
        let column = |field: &&Field| matches!(field.reading, Reading::Column { .. });
        assert_eq!(lowered.fields.iter().filter(column).count(), 2);
        let found = written(&library, &lowered, &Functions::default(), &input);
        let found = found.unwrap().unwrap();
        assert_eq!(found.uncomputed, []);
        let all: Vec<&str> = found.json.split("{\"n\":").skip(1).collect();
        assert_eq!(all.len(), count);
        for (one, n) in all.iter().zip(&lengths) {
            let (a, b) = (items(one, "a"), items(one, "b"));
            assert_eq!((a.len(), b.len()), (*n, n + 1), "{one}");
            assert!(one.contains(&format!("\"sizes\":{}", 101 * n + 1)), "{one}");
            assert_eq!(items(one, "again"), a, "{one}");
            let [first, within, last] = [b[0], b[n / 2], b[*n]];
            let ends = format!("\"first\":{first},\"within\":{within},\"last\":{last}");
            assert!(one.contains(&ends), "{one}");
            let middle = a.get(n / 2).map(|item| format!("\"middle\":{item},"));
            match middle {
                Some(middle) => assert!(one.contains(&middle), "{one}"),
                None => assert!(!one.contains("middle"), "{one}"),
            }
        }
        let far = items(all[count - 1], "b")[lengths[0]];
        let there = items(all[count / 2], "b")[0];
        let last = format!("\"far\":{far},\"there\":{there}}}");
        assert!(found.json.ends_with(&last), "{} {last}", found.json);
    });
}

#[test]
fn numbers_that_are_checked_or_named_are_found_one_by_one() {
    places(
        "
meta: {id: t}
seq: [{id: a, $}]
types: {pair: {seq: [{id: x, type: u1}]}}
enums: {e: {1: one}}
",
        "
        type: u1, repeat: eos => 0102 => 2: t/a 0..2
        type: u1, enum: e, repeat: eos => 0102 => 2: t/a 0..2, t/a 0..1, t/a 1..2
        type: u1, valid: {max: 9}, repeat: eos => 0102 => 2: t/a 0..2, t/a 0..1, t/a 1..2
        type: u1, repeat: until, repeat-until: _ == 2 => 0102 => 2: t/a 0..2
        type: u1, repeat: until, repeat-until: _ == 2 or a.size == 2 => 0103 => 2: t/a 0..2
        type: u1, repeat: until, repeat-until: _ == 2 => 0101 => no match
        ",
    );
}
