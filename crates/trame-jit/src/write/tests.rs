//! The writer compiled to machine code, held to the reference: the same file
//! from the same values, or the same refusal.

use std::cell::Cell;
use std::time::Duration;

use trame_core::computed::Known;
use trame_core::contents;
use trame_core::lower::Lowered;
use trame_core::model::Library;
use trame_core::plan::{self, Parsed};
use trame_core::prim::Prim;
use trame_core::write::{DEEPEST, Made, Put, Rest, Unmade, Writer};
use trame_testing::descriptions;
use trame_testing::drawn::{Choices, drawn};
use trame_testing::lowering::{library, made};
use trame_testing::tag;

use super::tier::{Tiered, saved};
use super::*;
use crate::pack::Packing;
use crate::tests::store::{Dir, counts};

mod columns;
mod ends;
mod windows;

/// The writer of a description, and its code.
struct Both {
    library: Library,
    lowered: Lowered,
    program: Program,
}

impl Both {
    fn of(library: Library, lowered: Lowered) -> Both {
        let writing = Arc::new(Writing::of(&library, &lowered));
        let program = Units::new().compile_writing(writing).unwrap();
        Both {
            library,
            lowered,
            program,
        }
    }

    fn new(source: &str) -> Both {
        let library = library(source);
        let lowered = made(&library).unwrap_or_else(|why| panic!("{why:?}\n{source}"));
        Both::of(library, lowered)
    }

    /// The values of a file, those that the description works out included.
    fn data(&self, parsed: &Parsed, input: &[u8]) -> Put {
        let Some(known) = Known::of(&self.library, &self.lowered) else {
            let read = contents::contents(&self.lowered, parsed, input).unwrap();
            return Put::from(read.root());
        };
        let described = (&self.library, &Arc::new(known));
        let read = contents::with_computed(described, &self.lowered, parsed, input);
        Put::from(read.unwrap().contents.root())
    }

    fn writer(&self) -> Writer<'_> {
        Writer::new(&self.library, &self.lowered, Vec::new())
    }

    /// What the reference makes, which is what the code makes. Why there is no
    /// file is for the reference to say.
    #[track_caller]
    fn made(&self, data: &Put, rest: Option<&Rest>) -> Result<Made, Box<Unmade>> {
        let reference = self.writer().make(data, rest);
        let by_code = self.writer().with_code(&self.program).make(data, rest);
        assert_eq!(
            by_code.as_ref().ok(),
            reference.as_ref().ok(),
            "{data:?}\n{by_code:?}"
        );
        reference
    }

    /// How many fields the code left to the reference, by their names.
    fn asked(&self) -> Vec<(String, u64)> {
        let name = |(ty, place)| self.program.writing.name(ty, place);
        let asked = self.program.asked().into_iter();
        asked.map(|(at, times)| (name(at), times)).collect()
    }
}

fn map(items: &[(&str, Put)]) -> Put {
    let items = items
        .iter()
        .map(|(name, value)| (name.to_string(), value.clone()));
    Put::Map(items.collect())
}

/// A number, or a text of its digits as JSON gives it.
fn number(c: &mut Choices, number: i128) -> Put {
    match c.below(3) {
        0 => Put::Int(number),
        1 => Put::Word(number.to_string()),
        _ if number >= 0 => Put::Word(format!("{number:#x}")),
        _ => Put::Said(number.to_string()),
    }
}

/// Another value in the place of one: the same told in another way, or one
/// that the field may not take.
fn turned(c: &mut Choices, value: &mut Put) {
    let other = [0, 1, -1, 2, 127, 128, 255, 256, 65_536, 1 << 40, i128::MAX];
    *value = match (c.below(6), &*value) {
        (0 | 1, Put::Int(is)) => number(c, *is),
        (2, Put::Int(is)) => {
            let by = c.pick(&[1, -1]);
            number(c, is.wrapping_add(by))
        }
        (0..=2, Put::Bytes(is)) => {
            let hex: String = is.iter().map(|byte| format!("{byte:02x}")).collect();
            Put::Said(hex)
        }
        (0 | 1, Put::Str(is)) => Put::Said(is.clone()),
        (2, Put::Str(is)) => Put::Str(format!("{is}a")),
        (0, Put::Bool(is)) => Put::Word(is.to_string()),
        (1, Put::Bool(is)) => Put::Bool(!is),
        (0, Put::Float(is)) => Put::Word(is.to_string()),
        (_, Put::List(items)) => {
            let mut items = items.clone();
            match (c.below(3), items.pop()) {
                (0, _) | (_, None) => {}
                (1, Some(last)) => items.extend([last.clone(), last]),
                (_, Some(last)) => items.insert(0, last),
            }
            Put::List(items)
        }
        (_, Put::Map(items)) => {
            let mut items = items.clone();
            match c.below(4) {
                _ if items.is_empty() => {}
                // What is not given is worked out, or missed.
                0 | 1 => _ = items.remove(c.below(items.len())),
                2 => items.rotate_left(1),
                _ => {
                    let again = items[c.below(items.len())].clone();
                    items.push(again);
                }
            }
            Put::Map(items)
        }
        (3, _) => Put::Null,
        (4, _) => {
            let other = c.pick(&other);
            number(c, other)
        }
        _ => Put::Bytes(c.bytes(3)),
    };
}

/// All that a value holds, and itself.
fn all(value: &mut Put, each: &mut impl FnMut(&mut Put)) {
    match value {
        Put::List(items) => items.iter_mut().for_each(|one| all(one, each)),
        Put::Map(items) => items.iter_mut().for_each(|(_, one)| all(one, each)),
        _ => {}
    }
    each(value);
}

/// The bytes that values make, by both.
#[track_caller]
fn bytes(both: &Both, data: &Put) -> Option<Vec<u8>> {
    both.made(data, None).ok().map(|made| made.written.bytes)
}

fn list(items: impl IntoIterator<Item = i128>) -> Put {
    Put::List(items.into_iter().map(Put::Int).collect())
}

/// So many structures of a type, each in the field `a` of the one before.
fn nested(deep: usize) -> Put {
    let last = map(&[("n", Put::Int(0))]);
    (1..deep).fold(last, |held, _| map(&[("n", Put::Int(1)), ("a", held)]))
}

#[test]
fn structures_nest_as_deep_as_values_do_and_no_deeper() {
    // One inside another in the code, then through the reference each time.
    for (how, asked) in [("", false), (", parent: _parent", true)] {
        let both = Both::new(&format!(
            "{{meta: {{id: t}}, seq: [{{id: n, type: u1}}, {{id: a, type: t, if: n != 0{how}}}]}}"
        ));
        for deep in [1, 2, DEEPEST - 2, DEEPEST - 1] {
            let made = bytes(&both, &nested(deep)).expect("no deeper than values nest");
            assert_eq!(made.len(), deep);
        }
        let asks = both.asked().iter().any(|(name, _)| name == "t/a");
        assert_eq!(asks, asked, "{how:?}");
        for deep in [DEEPEST, DEEPEST + 1, 4 * DEEPEST] {
            assert_eq!(bytes(&both, &nested(deep)), None, "{deep}");
        }
    }
}

/// Values are not what bounds these: nothing is given.
#[test]
fn structures_nest_no_deeper_where_nothing_is_given() {
    for how in ["", ", parent: _parent"] {
        let both = Both::new(&format!(
            "{{meta: {{id: t}}, seq: [{{id: x, contents: [7]}}, {{id: a, type: t{how}}}]}}"
        ));
        assert_eq!(bytes(&both, &map(&[])), None, "{how:?}");
    }
    // The levels of those that are given, which code writes, count too.
    let long = 40;
    let chain = (1..long).map(|at| {
        let next = if at + 1 < long { at + 1 } else { 0 };
        format!("c{at}: {{seq: [{{id: x, type: c{next}}}]}}, ")
    });
    let both = Both::new(&format!(
        "{{meta: {{id: t}}, seq: [{{id: n, type: u1}}, {{id: a, type: t, if: n != 0}}, \
         {{id: c, type: c1, if: n == 0}}], \
         types: {{{}c0: {{seq: [{{id: x, contents: [7]}}]}}}}}}",
        chain.collect::<String>()
    ));
    for (deep, is_made) in [(DEEPEST - long, true), (DEEPEST - long + 1, false)] {
        let made = bytes(&both, &nested(deep));
        assert_eq!(made.is_some(), is_made, "{deep}");
    }
}

/// What two fields say of the same bytes is the same, or there is no file.
#[test]
fn what_the_window_has_is_not_written_over() {
    let both = Both::new(
        "{meta: {id: t}, seq: [{id: n, type: u1}, {id: m, type: u1}], \
         instances: {a: {pos: 1, type: a}}, \
         types: {a: {seq: [{id: x, type: u1}, {id: y, type: u1}]}}}",
    );
    for (x, is) in [(2, Some(&[1, 2, 3][..])), (5, None)] {
        let a = map(&[("x", Put::Int(x)), ("y", Put::Int(3))]);
        let data = map(&[("n", Put::Int(1)), ("m", Put::Int(2)), ("a", a)]);
        assert_eq!(bytes(&both, &data).as_deref(), is);
    }
}

/// Bytes that no value said and that code writes come off the count of
/// those, as they do where the reference writes them: what is made has as
/// many left to be made, whoever wrote it. In the bytes that a position left,
/// in some of them that go up to one that is said, and in a window.
#[test]
fn what_code_writes_where_nothing_was_said_is_counted_as_the_reference_does() {
    let both = Both::new(
        "{meta: {id: t, endian: be}, seq: [{id: a, type: u1}], \
         instances: {x: {pos: 20, type: u1}, y: {pos: 4, type: e}, z: {pos: 14, type: e}, \
         w: {pos: 30, size: 12, type: i}}, \
         types: {e: {seq: [{id: v, type: u4}, {id: w, type: u2}]}, \
         i: {seq: [{id: v, type: u1}], instances: {p: {pos: 8, type: u1}, q: {pos: 1, type: e}}}}}",
    );
    let e = || map(&[("v", Put::Int(1)), ("w", Put::Int(2))]);
    let i = map(&[("v", Put::Int(3)), ("p", Put::Int(4)), ("q", e())]);
    let all = [
        ("a", Put::Int(5)),
        ("x", Put::Int(6)),
        ("y", e()),
        ("z", e()),
        ("w", i),
    ];
    for count in 1..=all.len() {
        both.made(&map(&all[..count]), None).unwrap();
    }
    // The code left none of their fields to the reference.
    let asked = both.asked();
    let left = |name: &str| asked.iter().any(|(asked, _)| asked.ends_with(name));
    assert!(!left("e.v") && !left("e.w"), "{asked:?}");
}

/// Code counts places in a signed word, and adds to them: a structure that
/// stands past what that holds is left to the reference, which refuses in its
/// words what would end past the last place of a file.
#[test]
fn a_structure_that_stands_past_a_signed_word_is_left_to_the_reference() {
    let both = Both::new(
        "{meta: {id: t, endian: be}, seq: [{id: n, type: u8}], \
         instances: {x: {pos: n, type: e}}, types: {e: {seq: [{id: v, type: u1}]}}}",
    );
    let file = |n: i128| {
        let x = map(&[("v", Put::Int(1))]);
        map(&[("n", Put::Int(n)), ("x", x)])
    };
    let near = bytes(&both, &file(9)).unwrap();
    assert_eq!(near, [0, 0, 0, 0, 0, 0, 0, 9, 0, 1]);
    assert_eq!(bytes(&both, &file(i128::from(i64::MAX))), None);
    let past = i128::from(i64::MAX) + 1;
    for n in [past, i128::from(u64::MAX) - 1, i128::from(u64::MAX)] {
        let reference = both.writer().make(&file(n), None).unwrap_err();
        let code = both.writer().with_code(&both.program);
        let by_code = code.make(&file(n), None).unwrap_err();
        assert_eq!(by_code.refused, reference.refused, "{n}");
        let why = format!("{:?}", reference.refused);
        assert!(why.contains("x.v") && why.contains("bytes that no value says"));
    }
}

/// Code writes a long list of numbers with no look at each of them, but for
/// one that is named, or when each is written in its turn.
#[test]
fn the_elements_of_a_long_list_are_there_when_they_are_asked_for() {
    let both = Both::new(
        "{meta: {id: t, endian: be}, seq: [{id: a, type: u2, repeat: expr, repeat-expr: 300}, \
         {id: b, size: 'a[_index]', repeat: expr, repeat-expr: 300}, \
         {id: c, type: u1, if: 'a[299] == 2 and a[7] == 1'}, \
         {id: d, type: u1, enum: d, repeat: eos}], enums: {d: {1: one}}}",
    );
    let sizes = |last: i128| (0..300).map(move |at| if at == 299 { last } else { at % 3 });
    let file = |last: i128, c: &[(&str, Put)]| {
        let of = |size: i128| Put::Bytes(vec![7; size as usize]);
        let named = [Put::Word("one".into()), Put::Int(9)];
        let d = named.iter().cycle().take(299).cloned();
        let all = [
            ("a", list(sizes(last))),
            ("b", Put::List(sizes(last).map(of).collect())),
        ];
        map(&[&all[..], c, &[("d", Put::List(d.collect()))]].concat())
    };
    let c = [("c", Put::Int(5))];
    let made = bytes(&both, &file(2, &c)).unwrap();
    assert_eq!((made.len(), &made[900..903]), (1200, &[5, 1, 9][..]));
    assert_eq!(both.asked(), []);
    assert_eq!(bytes(&both, &file(1, &c)), None);
    assert_eq!(bytes(&both, &file(2, &[])), None);
}

/// Other bytes are read as each of these values: they are given beside.
#[test]
fn a_value_is_spelled_as_it_was() {
    let both = Both::new(
        "{meta: {id: t, endian: be, encoding: UTF-8}, seq: [{id: d, type: f8}, {id: f, type: f4}, \
         {id: l, type: f4, repeat: expr, repeat-expr: 2}, {id: s, type: str, size: 2}, \
         {id: z, type: strz, size: 3}, {id: n, type: u1}, \
         {id: m, type: {switch-on: n, cases: {9: f4}}, repeat: expr, repeat-expr: 200}]}",
    );
    let nan = [0x7f, 0xc0, 0, 1];
    let input = [
        &[0x7f, 0xf8, 0, 0, 0, 0, 0, 3][..],
        &nan,
        &nan,
        &[0; 4],
        b"\xffa",
        b"b\0c",
        &[9],
        // One of many, for which code looks at them all only when it needs to.
        &[0; 4 * 150],
        &nan,
        &[0; 4 * 49],
    ];
    let input = input.concat();
    let parsed = plan::run(&both.lowered.plan, &input).unwrap().unwrap();
    let data = both.data(&parsed, &input);
    let rest = both.writer().rest(&input, &parsed, &data).unwrap();
    // Each is beside its value: nothing is left to put in the file by place.
    assert_eq!(rest.other, None);
    let made = both.made(&data, Some(&rest)).unwrap();
    assert_eq!(made.written.bytes, input);
    assert_ne!(
        both.made(&data, None).ok().map(|made| made.written.bytes),
        Some(input)
    );
}

#[test]
fn there_is_room_for_many_values() {
    // To the end of the file, and in a window that is told how long it is.
    let list = "seq: [{id: a, type: a, repeat: eos}]";
    let told = "seq: [{id: n, type: u4}, {id: w, type: w, size: n}]";
    for (seq, before) in [(list, 0), (told, 4)] {
        let both = Both::new(&format!(
            "{{meta: {{id: t, endian: be}}, {seq}, types: {{w: {{{list}}}, \
             a: {{seq: [{{id: x, type: u2}}, {{id: s, size: 3}}, {{id: b, type: b, size: 1}}]}}, \
             b: {{seq: [{{id: y, type: u1}}]}}}}}}"
        ));
        for count in [0, 1, 100, 10_000] {
            let each = |x: i128| {
                map(&[
                    ("x", Put::Int(x)),
                    ("s", Put::Bytes(vec![1, 2, 3])),
                    ("b", map(&[("y", Put::Int(x & 0xff))])),
                ])
            };
            let a = map(&[("a", Put::List((0..count).map(each).collect()))]);
            let data = match before {
                0 => a,
                _ => map(&[("n", Put::Int(6 * count)), ("w", a)]),
            };
            let made = bytes(&both, &data).unwrap();
            assert_eq!(made.len(), before + 6 * count as usize);
            if let (Some(last), true) = (made.last_chunk::<6>(), count > 0) {
                let [high, low] = (count as u16 - 1).to_be_bytes();
                assert_eq!(*last, [high, low, 1, 2, 3, low]);
            }
        }
        assert_eq!(both.asked(), []);
    }
}

/// A structure of two types, and the values of a file of it.
fn small() -> (Library, Arc<Writing>, Lowered, Put) {
    let library = library(
        "{meta: {id: t, endian: be}, seq: [{id: n, type: u1}, {id: a, type: a, size: n}], \
         types: {a: {seq: [{id: b, type: u2}, {id: c, type: strz, encoding: ASCII}]}}}",
    );
    let lowered = made(&library).unwrap();
    let writing = Arc::new(Writing::of(&library, &lowered));
    let a = map(&[("b", Put::Int(1)), ("c", Put::Str("x".into()))]);
    let data = map(&[("n", Put::Int(4)), ("a", a)]);
    (library, writing, lowered, data)
}

#[test]
fn a_unit_that_writes_is_kept_in_a_store_and_in_a_pack() {
    let (library, writing, lowered, data) = small();
    let makes = |units: &Units| {
        let program = units.compile_writing(Arc::clone(&writing)).unwrap();
        let writer = Writer::new(&library, &lowered, Vec::new()).with_code(&program);
        let made = writer.make(&data, None).unwrap().written.bytes;
        assert_eq!(made, [4, 0, 1, b'x', 0]);
        assert!(program.asked().is_empty());
        units.counts()
    };
    let dir = Dir::new();
    assert_eq!(makes(&dir.units()), counts(2, 0, 0, 0));
    assert_eq!(makes(&dir.units()), counts(0, 2, 0, 0));
    // What reads the same file is beside it, with names of its own.
    let count = lowered.plan.rules.len() as u64;
    let units = dir.units();
    units.compile(&lowered.plan).unwrap();
    assert_eq!(units.counts(), counts(count, 0, 0, 0));
    assert_eq!(makes(&units), counts(count, 2, 0, 0));
    let packing = Packing::new().unwrap();
    assert_eq!(packing.add_writing(&writing).unwrap(), 0);
    assert_eq!(packing.add(&lowered.plan).unwrap(), 0);
    assert_eq!(packing.len() as u64, count + 2);
    let units = Units::new().with_pack(packing.bytes().leak());
    assert_eq!(makes(&units), counts(0, 2, 0, 0));
    units.compile(&lowered.plan).unwrap();
    assert_eq!(units.counts(), counts(0, count + 2, 0, 0));
    // One that is damaged is compiled again, and right.
    let names = dir.files();
    for name in &names {
        let path = dir.path().join(name);
        let mut entry = std::fs::read(&path).unwrap();
        *entry.last_mut().unwrap() ^= 1;
        std::fs::write(&path, entry).unwrap();
    }
    assert_eq!(makes(&dir.units()), counts(2, 0, 2, 0));
}

#[test]
fn a_writer_is_compiled_when_that_pays() {
    let (_, writing, ..) = small();
    let units = Arc::new(Units::new());
    let new = || Tiered::new(Arc::clone(&writing), Arc::clone(&units));
    let tiered = new();
    let cost = tiered.cost();
    let pays = (1..).find(|values| saved(*values) >= cost).unwrap();
    assert!((1_000..100_000).contains(&pays), "{pays}");
    // The values that the reference wrote count, and those to come.
    assert!(tiered.program(pays - 1).is_none());
    tiered.made(pays - 10);
    assert!(tiered.program(9).is_none() && tiered.compiled().is_none());
    assert!(tiered.program(10).is_some() && tiered.compiled().is_some());
    // From there on whatever is to come, and for whoever has the same units.
    assert!(tiered.program(0).is_some());
    assert!(tiered.failed().is_none());
    assert_eq!(new().cost(), Duration::ZERO);
    assert!(new().program(0).is_some());
    assert_eq!(units.counts(), counts(2, 0, 0, 0));
}

/// What an expression takes for a structure of a type is one, or is left to
/// the reference.
#[test]
fn a_structure_of_another_type_is_not_taken_for_one() {
    let both = Both::new(
        "{meta: {id: t, endian: be}, seq: [{id: k, type: u1}, \
         {id: a, type: {switch-on: k, cases: {1: b, 2: c}}}, \
         {id: d, type: u1, if: a.as<b>.x == 1}], \
         types: {b: {seq: [{id: x, type: u1}]}, \
         c: {seq: [{id: y, type: u1}, {id: z, type: u1}]}}}",
    );
    let given = |k: i128, a: Put| {
        let d = Put::Int(5);
        bytes(&both, &map(&[("k", Put::Int(k)), ("a", a), ("d", d)]))
    };
    let of_b = |x: i128| map(&[("x", Put::Int(x))]);
    assert_eq!(given(1, of_b(1)).as_deref(), Some(&[1, 1, 5][..]));
    assert_eq!(given(1, of_b(2)), None);
    assert_eq!(both.asked(), [("t/d".to_string(), 1)]);
    given(2, map(&[("y", Put::Int(1)), ("z", Put::Int(1))]));
    assert_eq!(both.asked(), [("t/d".to_string(), 2)]);
}

/// The numbers at the edges of what each type holds, each told in the ways
/// there are: a file has the number that is given, or there is none.
#[test]
fn a_number_is_never_cut() {
    let edges = [0, 7, 8, 15, 16, 31, 32, 63, 64].map(|bits| 1i128 << bits);
    let wholes: Vec<i128> = (edges.iter())
        .flat_map(|edge| [edge - 1, *edge, -edge, -edge - 1])
        .collect();
    let floats = [
        0.0,
        -0.0,
        1.5,
        1e39,
        -1e39,
        1e-60,
        f64::MAX,
        f64::INFINITY,
        f64::NAN,
    ];
    let mut made = 0;
    for prim in Prim::ALL {
        let both = Both::new(&format!(
            "{{meta: {{id: t}}, seq: [{{id: a, type: {}}}, {{id: b, type: u1}}]}}",
            prim.name()
        ));
        let words = wholes
            .iter()
            .flat_map(|one| [Put::Int(*one), Put::Word(one.to_string())]);
        let parts = floats
            .iter()
            .flat_map(|one| [Put::Float(*one), Put::Word(one.to_string())]);
        for value in words.chain(parts) {
            let data = map(&[("a", value), ("b", Put::Int(7))]);
            made += usize::from(bytes(&both, &data).is_some());
        }
    }
    assert!(made > 400, "{made}");
}

/// A number that an expression is, of the fields `n`, `m`, `k` and `t`.
fn a_number(c: &mut Choices, deep: usize) -> String {
    let more = |c: &mut Choices| a_number(c, deep - 1);
    match c.below(if deep == 0 { 4 } else { 9 }) {
        0 => c.pick(&["n", "m"]).into(),
        1 => c.below(4).to_string(),
        2 => c.pick(&["n", "m", "t.to_i", "k.size"]).into(),
        3 => c.pick(&["9223372036854775807", "64", "255"]).into(),
        4 => format!("({}{})", c.pick(&["-", "~"]), more(c)),
        5 => format!("k[{}]", more(c)),
        6 => format!("({} ? {} : {})", a_truth(c, deep - 1), more(c), more(c)),
        _ => {
            let op = c.pick(&["+", "-", "*", "/", "%", "&", "|", "^", "<<", ">>"]);
            format!("({} {op} {})", more(c), more(c))
        }
    }
}

fn a_truth(c: &mut Choices, deep: usize) -> String {
    let more = |c: &mut Choices| a_truth(c, deep - 1);
    match c.below(if deep == 0 { 5 } else { 8 }) {
        0 => c.pick(&["t == \"12\"", "t != \"ab\""]).into(),
        5 => format!("(not {})", more(c)),
        6 | 7 => {
            let op = c.pick(&["and", "or"]);
            format!("({} {op} {})", more(c), more(c))
        }
        _ => {
            let op = c.pick(&["==", "!=", "<", "<=", ">", ">="]);
            format!("({} {op} {})", a_number(c, deep), a_number(c, deep))
        }
    }
}

/// An expression is what it is for the reference, or is left to it. Nothing
/// reads the file again here: what code gets wrong is seen.
#[tag(drawn)]
#[test]
fn an_expression_is_worked_out_as_by_the_reference() {
    let [made, asked] = [0; 2].map(Cell::new);
    drawn(400, 300, |c| {
        let cond = a_truth(c, 3);
        let both = Both::new(&format!(
            "{{meta: {{id: t}}, seq: [{{id: n, type: s8le}}, {{id: m, type: s8le}}, \
             {{id: k, type: s8le, repeat: expr, repeat-expr: 3}}, \
             {{id: t, type: strz, encoding: UTF-8}}, {{id: a, type: u1, if: '{cond}'}}]}}"
        ));
        for _ in 0..8 {
            let any = |c: &mut Choices| {
                let near = c.pick(&[0, 0, 0, 63, -64, i64::MAX, i64::MIN]);
                Put::Int(near.wrapping_add(c.below(4) as i64).into())
            };
            let k = Put::List(vec![any(c), any(c), any(c)].into());
            let t = Put::Str(c.pick(&["12", "ab", "-3", ""]).into());
            let mut data = vec![("n", any(c)), ("m", any(c)), ("k", k), ("t", t)];
            let not = bytes(&both, &map(&data));
            data.push(("a", Put::Int(1)));
            let is = bytes(&both, &map(&data));
            made.set(made.get() + u64::from(is.is_some()) + u64::from(not.is_some()));
        }
        let of = both.asked();
        asked.set(asked.get() + of.iter().map(|(_, times)| times).sum::<u64>());
    });
    // It is asked of the reference when a number leaves 64 bits on the way,
    // when a text is no number, and when there is no such element.
    let [made, asked] = [made.get(), asked.get()];
    assert!(made > 2_000 && asked < made, "{made} {asked}");
}

/// What a value is not is found, wherever it stands.
#[test]
fn a_value_of_another_kind_is_refused() {
    let both = Both::new(
        "{meta: {id: t, endian: le}, seq: [{id: n, type: u4}, {id: f, type: f4}, \
         {id: b, type: b1}, {id: c, type: b7}, {id: s, type: strz, encoding: UTF-8}, \
         {id: k, size: 2}, {id: l, type: u2, repeat: expr, repeat-expr: 2}, {id: a, type: a}, \
         {id: w, type: {switch-on: n, cases: {1: u1}}}], \
         types: {a: {seq: [{id: x, type: u1}]}}}",
    );
    let right = [
        ("n", Put::Int(1)),
        ("f", Put::Float(1.5)),
        ("b", Put::Bool(true)),
        ("c", Put::Int(3)),
        ("s", Put::Str("é".into())),
        ("k", Put::Bytes(vec![1, 2])),
        ("l", list([1, 2])),
        ("a", map(&[("x", Put::Int(9))])),
        ("w", Put::Int(5)),
    ];
    let made = bytes(&both, &map(&right)).unwrap();
    assert_eq!(
        made,
        b"\x01\0\0\0\0\0\xc0\x3f\x83\xc3\xa9\0\x01\x02\x01\0\x02\0\x09\x05"
    );
    assert_eq!(both.asked(), []);
    // Each in the place of each other: what is made is what the reference
    // makes, if it makes something.
    let mut refused = 0;
    for (at, _) in right.iter().enumerate() {
        for (_, other) in &right {
            let mut data = right.clone();
            data[at].1 = other.clone();
            refused += usize::from(bytes(&both, &map(&data)).is_none());
        }
        let mut data = right.to_vec();
        let taken = data.remove(at);
        let _ = bytes(&both, &map(&data));
        data.extend([taken.clone(), taken]);
        assert_eq!(bytes(&both, &map(&data)), None, "one is given twice");
    }
    assert!(refused > 40, "{refused}");
}

#[tag(drawn)]
#[test]
fn code_makes_the_file_of_the_reference() {
    let least = [500, 150, 400, 100, 60];
    makes_the_file_of_the_reference(600, least, |c| {
        let input = descriptions::file(c, 40);
        let source = descriptions::description(c);
        let library = library(&source);
        (input, source, Some(library))
    });
}

#[tag(drawn)]
#[test]
fn code_makes_the_file_of_the_reference_under_layers() {
    let least = [500, 150, 400, 100, 25];
    makes_the_file_of_the_reference(600, least, |c| {
        let drawn = descriptions::layered(c, 40);
        (drawn.input, drawn.source, drawn.library)
    });
}

/// Files that are read, with what their values do not say and without it,
/// then with some of their values changed: each is drawn with its
/// description. Enough of them are read, made, changed, refused, and made by
/// code alone.
fn makes_the_file_of_the_reference(
    cases: u32,
    least: [usize; 5],
    draw: impl Fn(&mut Choices) -> (Vec<u8>, String, Option<Library>),
) {
    let (read, files, refused, changed) = Default::default();
    let count = |of: &Cell<usize>| of.set(of.get() + 1);
    let by_code = Cell::new(0);
    drawn(cases, 400, |c| {
        let (input, source, library) = draw(c);
        let Some(library) = library else {
            return;
        };
        let Ok(lowered) = made(&library) else {
            return;
        };
        count(&read);
        let both = Both::of(library, lowered);
        let Ok(Some(parsed)) = plan::run(&both.lowered.plan, &input) else {
            return;
        };
        let data = both.data(&parsed, &input);
        let what = || format!("{source}\n{data:?}");
        let rest = both.writer().rest(&input, &parsed, &data).ok();
        let made = both.made(&data, rest.as_ref());
        if let (Ok(made), Some(_)) = (&made, &rest) {
            assert_eq!(made.written.bytes, input, "{}", what());
        }
        let _ = both.made(&data, None);
        // Its numbers may be given one by one as well as together.
        let mut alone = data.clone();
        all(&mut alone, &mut |one| {
            if let Put::List(items) = one {
                *items = items.iter().cloned().collect();
            }
        });
        let by_one = both.writer().make(&alone, rest.as_ref());
        match (&made, &by_one) {
            (Ok(made), Ok(by_one)) => assert_eq!(made, by_one, "{}", what()),
            (Err(made), Err(by_one)) => assert_eq!(made.refused, by_one.refused, "{}", what()),
            _ => panic!("{}\n{made:?}\n{by_one:?}", what()),
        }
        count(&files);
        for _ in 0..4 {
            let mut data = data.clone();
            let mut nodes = 0;
            all(&mut data, &mut |_| nodes += 1);
            for _ in 0..=c.below(3) {
                let mut at = c.below(nodes);
                let mut done = false;
                all(&mut data, &mut |one| {
                    if at == 0 && !done {
                        turned(c, one);
                        done = true;
                    }
                    at = at.saturating_sub(1);
                });
            }
            let rest = rest.as_ref().filter(|_| c.one_in(2));
            match both.made(&data, rest) {
                Ok(_) => count(&changed),
                Err(_) => count(&refused),
            }
        }
        by_code.set(by_code.get() + usize::from(both.asked().is_empty()));
    });
    let seen = [&read, &files, &changed, &refused, &by_code].map(Cell::get);
    assert!(
        seen.iter().zip(least).all(|(n, least)| *n >= least),
        "{seen:?}"
    );
}
