//! What stands in what: code writes one inside the other at once, and the
//! reference each apart.

use super::*;

/// Bytes of two values only: two that are said of one place are often the
/// same. They may be told by their digits.
fn few(c: &mut Choices, long: usize) -> Put {
    let bytes: Vec<u8> = (0..long).map(|_| c.pick(&[0, 0, 0, 1])).collect();
    match c.below(3) {
        0 => Put::Said(bytes.iter().map(|one| format!("{one:02x}")).collect()),
        _ => Put::Bytes(bytes),
    }
}

/// An instance of so many bytes, in one of the streams around it, and what it
/// is worth. It may be in a structure of its own, which may have no size.
fn instance(c: &mut Choices, streams: &[&str]) -> (String, Vec<(&'static str, Put)>) {
    if c.below(3) == 0 {
        return (String::new(), Vec::new());
    }
    let (io, pos, long) = (
        c.pick(streams),
        c.pick(&[0, 1, 2, 2, 3, 3, 4, 5, 7, 9]),
        1 + c.below(2),
    );
    let size = format!("size: {long}");
    let (of, is) = match c.below(4) {
        0 => (format!("{size}, type: held"), map(&[("a", few(c, 1))])),
        1 => ("type: held".into(), map(&[("a", few(c, 1))])),
        _ => (size, few(c, long)),
    };
    let body = format!(", instances: {{i: {{io: {io}, pos: {pos}, {of}}}}}");
    (body, vec![("i", is)])
}

/// A window is written as if it was apart, whatever is written in it and in
/// what holds it once it is over, and past where it ends.
#[tag(drawn)]
#[test]
fn a_window_is_written_where_it_stands_as_if_it_was_apart() {
    let (made, refused) = (Cell::new(0), Cell::new(0));
    drawn(300, 60, |c| {
        let (inner, more) = instance(c, &["_io", "_parent._io", "_root._io"]);
        let (outer, others) = instance(c, &["_io", "_root._io", "one._io", "two._io"]);
        let (root, last) = instance(c, &["_io", "s._io", "s.one._io", "s.two._io"]);
        let mut size = |least: usize| match c.below(4) {
            0 => String::new(),
            _ => format!(", size: {}", least + c.below(4)),
        };
        let (one, two, around) = (size(3), size(3), size(8));
        let source = format!(
            "{{meta: {{id: t}}, seq: [{{id: h, size: 1}}, \
             {{id: s, type: outer{around}}}, {{id: z, size: 2}}]{root}, \
             types: {{outer: {{seq: [{{id: p, size: 1}}, {{id: one, type: inner{one}}}, \
             {{id: two, type: inner{two}}}]{outer}}}, \
             inner: {{seq: [{{id: x, size: 2}}, {{id: y, size: 1, if: 'x == [1, 0]'}}]\
             {inner}}}, held: {{seq: [{{id: a, size: 1}}]}}}}}}"
        );
        let both = Both::new(&source);
        let (one, told) = (Put::Bytes(vec![1, 0]), Put::Said("0100".into()));
        for _ in 0..4 {
            let held = |c: &mut Choices| {
                let mut all = vec![("x", few(c, 2))];
                if c.below(4) == 0 {
                    all = vec![("x", c.pick(&[&one, &told]).clone()), ("y", few(c, 1))];
                }
                all.extend(more.iter().cloned());
                map(&all)
            };
            let mut around = vec![("p", few(c, 1)), ("one", held(c)), ("two", held(c))];
            around.extend(others.iter().cloned());
            let mut data = vec![("h", few(c, 1)), ("s", map(&around)), ("z", few(c, 2))];
            data.extend(last.iter().cloned());
            let count = match both.made(&map(&data), None) {
                Ok(_) => &made,
                Err(_) => &refused,
            };
            count.set(count.get() + 1);
        }
    });
    assert!(
        made.get() > 200 && refused.get() > 200,
        "{made:?} {refused:?}"
    );
}

/// What stands in the stream of a window that is over is written there and in
/// what holds it, or refused when that is encoded.
#[test]
fn what_is_written_in_a_window_that_is_over_is_there_too() {
    let one = |of: &str, more: &str| {
        Both::new(&format!(
            "{{meta: {{id: t}}, seq: [{{id: h, size: 1}}, {{id: s, type: s, {of}}}]{more}, \
             types: {{s: {{seq: [{{id: p, size: 1}}, {{id: a, type: a, size: 3}}]}}, \
             a: {{seq: [{{id: x, size: 1}}, {{id: y, size: 1, if: 'x == [5]'}}]}}}}}}"
        ))
    };
    let i = |io: &str, pos: usize| format!(", instances: {{i: {{io: {io}, pos: {pos}, size: 1}}}}");
    let (plain, xor) = ("size: 5", "size: 4, process: xor(1)");
    let hex = |text: &str| Put::Said(text.into());
    // `x` is five, which asks for `y`, or six.
    let cases: [(&str, String, bool, Option<&[u8]>); 12] = [
        (plain, String::new(), true, Some(&[1, 2, 5, 7, 0, 0])),
        (plain, String::new(), false, Some(&[1, 2, 6, 0, 0, 0])),
        (xor, String::new(), true, Some(&[1, 3, 4, 6, 1])),
        (plain, i("s.a._io", 2), true, Some(&[1, 2, 5, 7, 9, 0])),
        (plain, i("s.a._io", 1), false, Some(&[1, 2, 6, 9, 0, 0])),
        (plain, i("s.a._io", 1), true, None),
        (plain, i("s._io", 4), true, Some(&[1, 2, 5, 7, 0, 9])),
        (plain, i("s._io", 3), true, Some(&[1, 2, 5, 7, 9, 0])),
        (plain, i("_io", 4), true, Some(&[1, 2, 5, 7, 9, 0])),
        // Nothing is written any more in what is encoded.
        (xor, i("s.a._io", 2), true, None),
        (xor, i("s._io", 3), true, None),
        (xor, i("_io", 4), true, None),
    ];
    for (of, more, is_five, wanted) in cases {
        let both = one(of, &more);
        let a = match is_five {
            true => map(&[("x", hex("05")), ("y", hex("07"))]),
            false => map(&[("x", hex("06"))]),
        };
        let s = map(&[("p", hex("02")), ("a", a)]);
        let mut data = vec![("h", hex("01")), ("s", s)];
        if !more.is_empty() {
            data.push(("i", hex("09")));
        }
        let made = bytes(&both, &map(&data));
        assert_eq!(made.as_deref(), wanted, "{of}{more}, {is_five}");
    }
}

/// Bytes that are given by their digits are looked at where they are written:
/// in a window, from where it starts.
#[test]
fn bytes_in_a_window_choose_what_follows_them() {
    let both = Both::new(
        "{meta: {id: t}, seq: [{id: h, size: 1}, {id: s, type: s, size: 3}], \
         types: {s: {seq: [{id: k, size: 1}, \
         {id: v, type: {switch-on: 'k == [5] ? 1 : 0', cases: {0: u2le, 1: u2be}}}]}}}",
    );
    for (h, k, wanted) in [
        ("01", "05", [1, 5, 1, 2]),
        ("05", "01", [5, 1, 2, 1]),
        ("05", "05", [5, 5, 1, 2]),
    ] {
        let hex = |text: &str| Put::Said(text.into());
        let s = map(&[("k", hex(k)), ("v", Put::Int(0x102))]);
        let made = bytes(&both, &map(&[("h", hex(h)), ("s", s)]));
        assert_eq!(made.as_deref(), Some(&wanted[..]), "{h} {k}");
    }
    assert_eq!(both.asked(), []);
}
