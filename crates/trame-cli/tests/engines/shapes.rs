//! Descriptions that each ask one thing of an engine, on bytes drawn for
//! them: every engine finds the same fields and the same data, in files that
//! match and in files that do not. What the values are is said elsewhere.
//!
//! A description is written on one line: the bytes that it reads, by a letter
//! for each part ([`part`]), then its fields, one after each `;`, and what
//! else it has.

use std::cell::Cell;

use trame_core::lower::MAX_KEPT;
use trame_testing::drawn::{Choices, drawn};
use trame_testing::engines::parsers;
use trame_testing::tag;

/// A float: a small one that may count bytes, one at an edge of what an
/// integer or a float holds, or any bits.
fn float(choices: &mut Choices) -> f64 {
    const EDGES: [u64; 12] = [
        0x7ff8_0000_0000_0000,
        0xfff8_0000_0000_0000,
        0x7ff0_0000_0000_0001,
        0x7ff4_0000_dead_beef,
        0x0000_0000_0000_0001,
        0x000f_ffff_ffff_ffff,
        0x7ff0_0000_0000_0000,
        0xfff0_0000_0000_0000,
        0x7fef_ffff_ffff_ffff,
        0x43df_ffff_ffff_ffff,
        0xc3e0_0000_0000_0001,
        0x8000_0000_0000_0000,
    ];
    match choices.below(12) {
        0..6 => choices.below(9) as f64 / 2.0,
        6 => -(choices.below(9) as f64) / 2.0,
        7 => choices.below(50) as f64 * 0.1,
        8..11 => f64::from_bits(choices.pick(&EDGES)),
        _ => f64::from_bits(word(choices)),
    }
}

/// The same of four bytes, with bits that no float of eight makes when it is
/// narrowed.
fn single(choices: &mut Choices) -> f32 {
    match choices.below(8) {
        0..6 => float(choices) as f32,
        6 => f32::from_bits(choices.pick(&[0x7fa0_0001, 0xffc1_2345, 1, 0x7f7f_ffff])),
        _ => f32::from_bits(word(choices) as u32),
    }
}

/// Eight bytes: a small number, one near an edge of what they hold with a
/// sign, without one or as a float, or any.
fn word(choices: &mut Choices) -> u64 {
    const EDGES: [u64; 7] = [0, 10, 1 << 32, 1 << 53, 1 << 63, u64::MAX / 3, u64::MAX];
    match choices.below(6) {
        0 | 1 => choices.below(9) as u64,
        2..5 => {
            let edge = choices.pick(&EDGES);
            edge.wrapping_add(choices.below(5) as u64).wrapping_sub(2)
        }
        _ => u64::from_le_bytes([(); 8].map(|()| choices.byte())),
    }
}

/// The bytes that a letter stands for.
fn part(choices: &mut Choices, letter: char) -> Vec<u8> {
    match letter {
        // Floats of eight bytes and of four, of either order.
        'd' => float(choices).to_le_bytes().into(),
        'D' => float(choices).to_be_bytes().into(),
        'f' => single(choices).to_le_bytes().into(),
        'F' => single(choices).to_be_bytes().into(),
        // Eight bytes, a byte that is small, one that is less so, and any.
        'w' => word(choices).to_le_bytes().into(),
        'n' => vec![choices.below(5) as u8],
        'm' => vec![choices.below(40) as u8],
        'b' => vec![choices.byte()],
        // A byte that is often a terminator, or padding.
        'z' => vec![choices.byte() & 0x83],
        // As many bytes as there may be.
        '*' => choices.bytes(60),
        _ => unreachable!("{letter}"),
    }
}

/// The bytes of a file, of which a few more follow, or the last are missing.
fn file(choices: &mut Choices, layout: &str) -> Vec<u8> {
    let mut file: Vec<u8> = (layout.chars())
        .flat_map(|letter| part(choices, letter))
        .collect();
    match choices.below(8) {
        7 => file.truncate(file.len().saturating_sub(1 + choices.below(3))),
        more => file.extend(1..=more as u8),
    }
    file
}

/// Every engine reads files of this layout alike. How many there were, and
/// how many of them matched.
fn held(layout: &str, source: &str) -> [usize; 2] {
    let parsers = parsers(source);
    let [first, others @ ..] = &parsers;
    let [_, compiled, reference] = &parsers;
    assert!(compiled.compiled() && !reference.compiled());
    assert_eq!(first.unread(), [""; 0]);
    // The engine that is taken when none is asked for runs compiled code
    // too, once it is worth it.
    first.expect(1 << 30);
    let (matched, all) = (Cell::new(0), Cell::new(0));
    drawn(150, 150 + 10 * layout.len(), |choices| {
        let input = file(choices, layout);
        let what = || format!("{input:?}\n{source}");
        let fields = first.fields(&input);
        let (data, checked) = (first.parse(&input), first.check(&input));
        for other in others {
            assert_eq!(other.fields(&input), fields, "{}", what());
            assert_eq!(other.parse(&input), data, "{}", what());
            assert_eq!(other.check(&input), checked, "{}", what());
        }
        // What was left out is told the same, from the plan that checks as
        // from the fields.
        if let Ok(Some(fields)) = &fields {
            for parser in &parsers {
                let told = parser.check_told(&input).unwrap().unwrap();
                assert_eq!(told.left_out, Ok(parser.left_out(fields)), "{}", what());
            }
        }
        all.set(all.get() + 1);
        matched.set(matched.get() + usize::from(data.unwrap().is_some()));
    });
    [all, matched].map(|count| count.get())
}

/// Every engine reads files of this layout alike, some that match and some
/// that do not.
fn alike(layout: &str, source: &str) {
    let [all, matched] = held(layout, source);
    let least = matched.min(all - matched);
    assert!(least * 100 >= all, "{matched} of {all}\n{source}");
}

/// A description of these fields and of what else it has.
fn of(fields: &str, more: &str) -> String {
    let fields = fields.replace("; ", "}\n  - {");
    format!("meta: {{id: t, endian: le, encoding: ASCII}}\nseq:\n  - {{{fields}}}\n{more}")
}

/// The layout of a description that is written on one line, and what it is.
fn on_a_line(line: &str) -> (&str, String) {
    let mut parts = line.splitn(3, " | ");
    let [layout, fields, more] = [(); 3].map(|()| parts.next().unwrap_or_default());
    (layout, of(fields, more))
}

#[tag(drawn)]
#[test]
fn floats() {
    for line in [
        // The four operations, each compared with a float that is read.
        "ddd | id: a, type: f8; id: b, type: f8; id: c, type: f8; \
         id: sum, size: 'a + b >= c ? 1 : 0'; id: less, size: 'a - b < c ? 1 : 0'; \
         id: times, size: 'a * b == c ? 1 : 0'; id: by, size: 'a / b != c ? 1 : 0'",
        // Floats of four bytes and of the other order.
        "fFD | id: a, type: f4; id: b, type: f4be; id: c, type: f8be; \
         id: x, size: 'a * b > c ? 1 : 0'; id: y, size: '(a / b <= c or a != a) ? 1 : 0'; \
         id: z, size: 'a == b ? 1 : 0'",
        // Cut to an integer: as many bytes as a float says.
        "d | id: a, type: f8; id: body, size: a.to_i",
        "F | id: a, type: f4be; id: body, size: (a * 2).to_i",
        // An integer that meets a float.
        "wd | id: n, type: s8; id: a, type: f8; id: x, size: 'n < a ? 1 : 0'; \
         id: y, size: 'n == a ? 1 : 0'; id: z, size: (n + a).to_i & 3; \
         id: v, size: (a / n * 2).to_i & 1",
        // One float or another, and a float negated.
        "ndd | id: n, type: u1; id: a, type: f8; id: b, type: f8; \
         id: x, size: '(n % 2 == 0 ? -a : b).to_i & 3'; id: y, size: '1 / -a < 0 ? 1 : 0'; \
         id: z, size: 'n == 1 ? a.to_i & 1 : 1'",
        // An element, and floats read until one says so.
        "nfff | id: n, type: u1; id: a, type: f4, repeat: expr, repeat-expr: 3; \
         id: x, size: 'a[n].to_i & 3'; id: y, size: 'a.first < a.last ? 1 : 0'",
        "ddd | id: a, type: f8, repeat: until, repeat-until: _ > 1.0 or _ != _; \
         id: x, size: 'a.last > 2 ? 1 : 0'",
        // What is checked of one.
        "ff | id: a, type: f4, valid: {expr: _ >= 0.5 and _ < 100}; \
         id: b, type: f4, valid: {min: -2.5, max: 4.0}; id: body, size: (a + b).to_i & 3",
        // Handed to a structure, and given back by one.
        "fnd | id: a, type: f4; id: n, type: u1; id: sub, type: 'sub(a * 2, n)'; \
         id: x, size: 'sub.sum > 4.5 ? 1 : 0'; id: y, size: sub.more.to_i & 1 | \
         types: {sub: {params: [{id: p, type: f8}, {id: k, type: f8}], \
         seq: [{id: more, type: f8}, {id: body, size: (p + more + k).to_i & 3}], \
         instances: {sum: {value: p + more}}}}",
        // As many floats as two floats say.
        "ff | id: a, type: f4; id: b, type: f4; \
         id: c, type: u1, repeat: expr, repeat-expr: b.to_i - a.to_i - 1",
        // Computed instances, one of them under a condition, that a type
        // below names as well.
        "ndf | id: n, type: u1; id: a, type: f8; id: sub, type: sub; \
         id: x, size: 'n == 1 ? whole & 3 : 1' | instances: {more: {value: a + n}, \
         twice: {value: more * 2}, whole: {value: twice.to_i, if: n == 1}}\n\
         types: {sub: {seq: [{id: b, type: f4}, {id: y, size: '_parent.twice > b ? 1 : 0'}, \
         {id: z, size: (_root.a - b).to_i & 1, if: _parent.n == 2}]}}",
    ] {
        let (layout, source) = on_a_line(line);
        alike(layout, &source);
    }
}

#[tag(drawn)]
#[test]
fn numbers_on_both_sides_of_the_sign() {
    // `ABC` stands for three numbers of eight bytes, the last with a sign.
    for line in [
        // Compared with one another, and with a number that has a sign.
        "www | ABC; id: x, size: '(a < b ? 1 : 0) + (a <= c ? 2 : 0) + (c < b ? 1 : 0)'; \
         id: y, size: '(a == c or b != c) ? 1 : 0'",
        // Divided and shifted, by a number without a sign or with one.
        "www | ABC; id: x, size: 'a / b > 3 ? 1 : 0'; id: y, size: a % (b + 1) & 1; \
         id: z, size: '(a / c < 0 ? 1 : 0) + (c % a > 2 ? 1 : 0)'",
        "www | ABC; id: x, size: '(a >> (b & 63)) & 1 + (b >> 62)'",
        // What 64 bits do not hold, looked at in full.
        "www | ABC; \
         id: x, size: '(a - b < 0 ? 1 : 0) + (a + b > 0xffff_ffff_ffff_ffff ? 1 : 0)'; \
         id: y, size: '(a * b > a ? 1 : 0) + (-a < c ? 1 : 0)'; \
         id: z, size: '((a - b) / 3 > 5 ? 1 : 0) + ((a - b) >> 3 < 0 ? 1 : 0)'",
        // Made a float and a narrower number.
        "www | ABC; id: x, size: '(a * 0.5 > b ? 1 : 0) + (c + 0.5 > a ? 1 : 0)'; \
         id: y, size: 'b < 200 ? b.as<u1> & 3 : 1'; id: z, size: a.as<s1> & 1",
        // What a field must be, and which of several.
        "wwwww | ABC; id: d, type: u8, valid: {min: a}; id: e, type: s8, valid: {max: b}",
        "wn | id: a, type: u8, valid: {any-of: [1, 2, 3, 0x8000000000000000, \
         0xffffffffffffffff, -2]}; id: n, type: u1",
        // A choice made on it, and one of numbers of both kinds.
        "www | ABC; id: x, type: {switch-on: a, cases: {-1: u1, 1: u2, 0x8000000000000000: u1, \
         0xffffffffffffffff: u4}}",
        "nw | id: k, type: u1; id: a, type: {switch-on: k, cases: {0: u8, 1: s8, 2: u8be, \
         3: s8be}}; id: x, size: '(a > 5 ? 1 : 0) + (a / 2 < 0 ? 2 : 0)'",
        // A size, a count and a place.
        "www | ABC; id: x, size: a; id: y, type: u1, repeat: expr, repeat-expr: b",
        "ww | id: a, type: u8; id: b, type: u8; id: x, size: 'v > 3 ? 1 : 2' | \
         instances: {v: {pos: a, type: u8}, w: {value: a - _io.pos}}",
        // Handed to a structure, and given back by one.
        "www | ABC; id: x, type: 'part(a, b - 1, c)'; \
         id: y, size: '(x.less < 0 ? 1 : 0) + (x.half > 5 ? 1 : 0)' | \
         types: {part: {params: [{id: p, type: u8}, {id: q, type: u8}, {id: r, type: s8}], \
         seq: [{id: said, size: 'p > q ? 1 : 2'}], \
         instances: {less: {value: q - p}, half: {value: (r - q) / 2 + p}}}}",
        // An element, the least, the greatest, and one that ends an array.
        "wwwn | id: a, type: u8, repeat: expr, repeat-expr: 3; id: n, type: u1; id: x, \
         size: '(a.max > 5 ? 1 : 0) + (a.min > 5 ? 1 : 0) + (a[n] > a.first ? 1 : 0)'; \
         id: y, size: 'a.last / 2 > [a[0], -5].min ? 1 : 0'",
        "wwww | id: a, type: u8, repeat: until, repeat-until: _ > 100; id: x, size: 'a.last % 3'",
        // Written as a text.
        "www | ABC; id: x, size: 'a.to_s == \"18446744073709551615\" ? 1 : 0'; \
         id: y, size: '(\"n\" + (b - 1).to_s == \"n-1\" or b > 3) ? 1 : 0'",
    ] {
        let line = line.replace("ABC", "id: a, type: u8; id: b, type: u8; id: c, type: s8");
        let (layout, source) = on_a_line(&line);
        alike(layout, &source);
    }
}

#[tag(drawn)]
#[test]
fn bit_fields() {
    for line in [
        // Under a condition, and a byte that is read or not.
        "nbbb | id: n, type: u1; id: a, type: b3, if: n == 1; id: b, type: b7, if: n != 2; \
         id: c, type: b12",
        "nbbb | id: n, type: u1; id: a, type: b4; id: b, type: u1, if: n == 1; \
         id: c, type: b4, valid: {max: 11}",
        // Repeated: so many times, to the end, and up to a value.
        "nbbb | id: n, type: u1; id: a, type: b3, repeat: expr, repeat-expr: n + 1, \
         valid: {max: 6}; id: z, type: u1, if: 'a[n] == 5'",
        "b* | id: n, type: b4; id: a, type: b4, repeat: eos; id: z, size: n & 1",
        "nbbbb | id: n, type: u1; id: a, type: b5, repeat: until, \
         repeat-until: _ == n or _index == 9; id: rest, type: b6",
        // In a choice of types, once and for each element.
        "nbb | id: n, type: u1; id: a, type: {switch-on: n, cases: {0: b4, 1: u2be, 2: b12}}; \
         id: b, type: b4",
        "nbb | id: n, type: u1; id: a, type: {switch-on: n, cases: {0: b4, 1: u1, _: b6}}, \
         repeat: expr, repeat-expr: 3",
        // Into a ninth byte, and what a stream says between two.
        "nw | id: n, type: b3; id: wide, type: b64, valid: {expr: _ != 0}; \
         id: c, type: b5, if: _io.pos == 9; id: z, size: n",
        // A structure of the same stream that may end inside a byte.
        "nbb | id: n, type: u1; id: p, type: pair, repeat: expr, repeat-expr: 2; \
         id: last, type: b4, if: not _io.eof | types: {pair: {seq: [{id: f, type: b1}, \
         {id: a, type: b7, if: f}, {id: b, type: b3, if: not f}]}}",
    ] {
        let (layout, source) = on_a_line(line);
        for order in ["bit-endian: be", "bit-endian: le"] {
            let meta = format!("meta: {{{order}, ");
            alike(layout, &source.replacen("meta: {", &meta, 1));
        }
    }
}

/// A byte, then as many bytes as this expression says.
fn sized(size: &str) -> String {
    format!("id: n, type: u1; id: x, size: '{size}'")
}

/// What was once a power of its lines to write as a plan.
#[tag(drawn)]
#[test]
fn conditions_and_values_inside_one_another() {
    let ifs = |from: usize, count: usize| -> String {
        let each = (0..count).map(|at| format!("n == {} ? {at} : ", from + at));
        each.collect()
    };
    let chain = |from| format!("({}9)", ifs(from, 12));
    let mut sizes: Vec<String> = [1, 8, 16, 31]
        .map(|count| format!("{}{count}", ifs(1, count)))
        .into();
    sizes.push(format!("{} == 9 ? {} : {}", chain(0), chain(10), chain(20)));
    sizes.push("(n > 9 ? n < 20 : n == 4) ? (n > 15 ? 1 : 2) : (n > 30 ? n - 30 : 3)".into());
    for size in sizes {
        alike("m*", &of(&sized(&size), ""));
    }
    // Each value is the next one, `V`, named several times: the last is `n`.
    for (shape, length) in [
        ("V + V - V", 3),
        ("V + V - V", 21),
        ("V ^ V ^ V ^ V ^ V", 12),
        ("((V & 127) + (V & 127)) / 2", 12),
        // 5^12 times the byte, which no file holds unless it is 0.
        ("V + V + V + V + V", 12),
    ] {
        let value = |at: usize| {
            let next = match at + 1 == length {
                true => "n".to_string(),
                false => format!("v{}", at + 1),
            };
            format!("  v{at}: {{value: '{}'}}\n", shape.replace('V', &next))
        };
        let values: String = (0..length).map(value).collect();
        alike("n*", &of(&sized("v0"), &format!("instances:\n{values}")));
    }
}

#[tag(drawn)]
#[test]
fn a_value_kept_for_the_fields_that_name_it() {
    // Heavy enough to be kept before the first field that names it.
    let sum = ["(n & 3)"; 30].join(" + ");
    let value = format!("instances:\n  w: {{value: '{sum}'}}\n");
    for fields in [
        "id: x, size: w; id: y, size: w",
        "id: x, size: w, if: n > 200; id: y, size: w",
        "id: x, size: w - 29, if: w == 30, repeat: expr, repeat-expr: w - 28; id: y, size: n",
    ] {
        alike("b*", &of(&format!("id: n, type: u1; {fields}"), &value));
    }
    // At a position, which every file matches.
    let placed = format!("{value}  at: {{pos: w - 29, size: w}}\n  next: {{pos: 1, size: w}}\n");
    held("b*", &of("id: n, type: u1", &placed));
}

#[tag(drawn)]
#[test]
fn as_many_values_as_a_type_keeps_or_gives_back() {
    let each = |count: usize, of: &dyn Fn(usize) -> String| -> String {
        (0..count).map(of).collect::<Vec<_>>().join("; ")
    };
    for count in [17, 31, MAX_KEPT] {
        // As many lengths, then a body of each.
        let lengths = each(count, &|at| format!("id: len{at}, type: u1"));
        let bodies = each(count, &|at| format!("id: body{at}, size: len{at} & 1"));
        let layout = "b".repeat(count) + "*";
        alike(&layout, &of(&format!("{lengths}; {bodies}"), ""));
        // A structure that gives as many to two others.
        let half = |from: usize| {
            let body = |at| format!("id: body{at}, size: h.v{}", from + at);
            let bodies = each(count / 2, &body).replace("; ", "}, {");
            format!("{{seq: [{{id: h, type: head}}, {{{bodies}}}]}}")
        };
        let value = |at| format!("v{at}: {{value: (n + {at}) % 2}}");
        let values = each(count, &value).replace("; ", ", ");
        let types = format!(
            "types:\n  one: {}\n  two: {}\n  \
             head: {{seq: [{{id: n, type: u1}}], instances: {{{values}}}}}\n",
            half(0),
            half(count / 2),
        );
        alike("*", &of("id: one, type: one; id: two, type: two", &types));
    }
}

#[tag(drawn)]
#[test]
fn numbers_that_nest_deep() {
    // A number written seven bits a byte, as long as the high bit of one is
    // set: each value holds the one after it.
    let mut fields = "id: b0, type: u1".to_string();
    let mut values = "instances:\n".to_string();
    for at in 1..10 {
        let one = at - 1;
        fields += &format!("; id: b{at}, type: u1, if: b{one} & 128 != 0");
        let more = format!("(b{one} & 128) == 0 ? 0 : (v{at} << 7)");
        values += &format!("  v{one}: {{value: '(b{one} & 127) + ({more})'}}\n");
    }
    values += "  v9: {value: b9 & 127}\n";
    let source = of(&format!("{fields}; id: x, size: v0"), &values);
    for layout in ["n*", "m*", "bn*", "bbn*", "bbbbbbbbbn"] {
        alike(layout, &source);
    }
}

#[tag(drawn)]
#[test]
fn bytes_that_are_decoded() {
    for line in [
        // Counted, with a key read before, and what follows as it stands.
        "nz | id: n, type: u1; id: a, size: n, process: xor(n + 1); id: b, type: u1, repeat: eos",
        // A structure up to a terminator, rotated, with bits inside it.
        "nzzzzz | id: n, type: u1; id: a, terminator: 0, process: rol(n), type: pair; \
         id: b, type: b4 | types: {pair: {seq: [{id: a, type: b3}, \
         {id: b, type: u1, if: _io.size > 1}]}}",
        // Each element, and a type that is chosen for what was decoded.
        "bbbb* | id: key, size: 2; id: a, size: 2, process: xor(key), type: one, repeat: eos | \
         types: {one: {seq: [{id: a, type: u2le}]}}",
        "nbbbz | id: n, type: u1; id: a, size: 3, process: ror(n), type: {switch-on: n, \
         cases: {0: wide, 1: bits}}; id: tail, size-eos: true, process: 'xor([1, 2, 3])' | \
         types: {wide: {seq: [{id: x, type: u2be}]}, \
         bits: {seq: [{id: y, type: b3}, {id: z, type: b5}, {id: w, type: u1}]}}",
        // A stream in a stream, with a key that says where it is.
        "nbzzzz* | id: n, type: u1; id: key, size: 1; \
         id: a, size-eos: true, process: xor(key), type: inner(n) | \
         types: {inner: {params: [{id: n, type: u1}], seq: [{id: b, size: 2, \
         process: xor(_index + _io.pos), repeat: expr, repeat-expr: n}, \
         {id: last, size-eos: true, process: xor(_parent.n + 1)}]}}",
        // Cut at a terminator or of padding before that.
        "nzzzzzz | id: n, type: u1; id: a, size: 4, terminator: 0x80, pad-right: 0, \
         process: rol(n); id: b, size: n, pad-right: 0x80, process: xor(0x80)",
        // At a position, in the file and in what was decoded.
        "nbbbb | id: n, type: u1; id: a, size: 4, process: xor(0x55), type: inner | \
         instances: {far: {pos: n, size: 2, process: ror(3)}}\n\
         types: {inner: {seq: [{id: a, type: u1}], instances: {near: {pos: _parent.n, type: u1}}}}",
    ] {
        let (layout, source) = on_a_line(line);
        alike(layout, &source);
    }
}
