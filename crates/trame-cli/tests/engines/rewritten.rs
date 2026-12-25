//! A description written another way reads the same, for descriptions and
//! bytes drawn at random.

use std::cell::Cell;

use trame_cli::{Engine, Parser};
use trame_testing::descriptions::{Drawing, Sort, file};
use trame_testing::drawn::{Choices, drawn};
use trame_testing::lowering::library;
use trame_testing::tag;

/// The data that the reference engine reads, or nothing when it does not
/// match: what one engine reads the others do. A plan may not say what is
/// described. With it, how much could not be computed.
fn data(source: &str, input: &[u8]) -> Option<(usize, Option<String>)> {
    let parser = Parser::new(&library(source), Engine::Reference).ok()?;
    let data = parser.data(input).ok()?;
    let not = data.as_ref().map_or(0, |data| data.uncomputed.len());
    Some((not, data.map(|data| data.json)))
}

/// Holds that two descriptions read the same bytes alike, once `said` is made
/// of the data of each: one in so many must match.
fn alike(
    (choices, one_in): (usize, usize),
    both: impl Fn(&mut Choices) -> [String; 2],
    said: [fn(String) -> Option<String>; 2],
) {
    let [all, read, matched] = [(); 3].map(|()| Cell::new(0));
    drawn(300, choices, |choices| {
        let input = file(choices, 80);
        let [one, two] = both(choices);
        all.set(all.get() + 1);
        let (Some(first), Some(second)) = (data(&one, &input), data(&two, &input)) else {
            return;
        };
        // An error in what asks for an instance leaves it unknown when that
        // was, which is told: it is not so where nothing asks for it.
        if first.0 != second.0 {
            return;
        }
        read.set(read.get() + 1);
        let [first, second] =
            [(first.1, said[0]), (second.1, said[1])].map(|(data, said)| data.and_then(said));
        assert_eq!(second, first, "{input:?}\n{one}\n{two}");
        matched.set(matched.get() + usize::from(first.is_some()));
    });
    let [all, read, matched] = [all, read, matched].map(Cell::into_inner);
    assert!(
        read * 10 > all * 7 && matched * one_in > all,
        "{matched} of {read} of {all}"
    );
}

/// What fields, an instance or a type are named and in which order is the
/// only thing that was written another way.
const SAME: [fn(String) -> Option<String>; 2] = [Some; 2];

#[tag(drawn, slow)]
#[test]
fn types_in_another_order_and_under_other_names() {
    let both = |choices: &mut Choices| {
        let mut drawing = Drawing::new(choices);
        drawing.computed(choices);
        let one = drawing.written();
        drawing.turned();
        [one, drawing.written().replace("tv", "other_")]
    };
    alike((800, 5), both, SAME);
}

#[tag(drawn, slow)]
#[test]
fn an_instance_put_in_place_of_its_name() {
    let both = |choices: &mut Choices| {
        let mut drawing = Drawing::new(choices);
        // What the stream says is another thing once it moved.
        drawing.then("whole", "size: 0");
        let sort = choices.pick(&Sort::ALL);
        let said = drawing.expr(choices, sort, 3);
        drawing.instance("said", &format!("value: '{said}'"));
        drawing.name("said", sort);
        let cond = drawing.expr(choices, Sort::Flag, 3);
        let mut other = drawing.clone();
        drawing.then("there", &format!("size: 0, if: '{cond}'"));
        let cond = cond.replace("said", &format!("({said})"));
        other.then("there", &format!("size: 0, if: '{cond}'"));
        [drawing.written(), other.written()]
    };
    alike((800, 5), both, SAME);
}

#[tag(drawn, slow)]
#[test]
fn fields_in_a_type_of_their_own() {
    let both = |choices: &mut Choices| {
        let mut drawing = Drawing::new(choices);
        drawing.computed(choices);
        drawing.settled();
        let one = drawing.written();
        let keys = choices.pick(&["", ", size-eos: true", ", size: _io.size"]);
        [one, drawing.inside("held", keys)]
    };
    let held = |data: String| Some(format!("{{\"held\":{data}}}"));
    alike((800, 5), both, [held, Some]);
}

/// What `valid` says of a field is a condition on it: each form of it, and
/// that condition on `IT`.
const VALID: &[(&str, &str)] = &[
    ("{expr: '_ != ONE'}", "IT != ONE"),
    ("{expr: 'ANY or _ == ONE'}", "ANY or IT == ONE"),
    ("{any-of: ['ONE', 'TWO', 'ONE']}", "IT == ONE or IT == TWO"),
    ("'ONE'", "IT == ONE"),
    ("{min: 'ONE'}", "IT >= ONE"),
    ("{max: 'TWO'}", "IT <= TWO"),
    ("{min: 'ONE', max: 'TWO'}", "IT >= ONE and IT <= TWO"),
];

#[tag(drawn)]
#[test]
fn what_a_field_must_be_is_a_condition_on_it() {
    let both = |choices: &mut Choices| {
        // Most of the time after nothing else: more of them match.
        let mut drawing = match choices.one_in(4) {
            true => Drawing::new(choices),
            false => Drawing::default(),
        };
        let (keys, sort) = drawing.plain(choices);
        // One that is read the same way is often the same value.
        drawing.then("y", &keys);
        drawing.name("y", sort);
        let ordered = !matches!(sort, Sort::Flag | Sort::Enum);
        let forms = if ordered { VALID } else { &VALID[..4] };
        let (valid, cond) = match keys.starts_with("contents") {
            true => ("{expr: 'ANY'}", "ANY"),
            false => choices.pick(forms),
        };
        let [one, two] = [(); 2].map(|()| drawing.expr(choices, sort, 2));
        let mut asking = drawing.clone();
        asking.name("IT", sort);
        let any = asking.expr(choices, Sort::Flag, 2);
        let filled = |text: &str, it: &str| {
            let text = text.replace("ANY", &any).replace("IT", it);
            text.replace("ONE", &one).replace("TWO", &two)
        };
        let mut other = drawing.clone();
        let more = match keys.starts_with("contents") {
            true => String::new(),
            false => format!(", valid: {}", filled(valid, "_")),
        };
        drawing.then("x", &format!("{keys}{more}"));
        other.then("x", &keys);
        let cond = if more.is_empty() { "true" } else { cond };
        other.then("held", &format!("size: 0, if: '{}'", filled(cond, "x")));
        [drawing.written(), other.written()]
    };
    // It is as it must be, or there is no match. Bytes that are no text are
    // given as such: some encodings say no more of them.
    let text = |data: String| Some(data).filter(|data| !data.contains("\"encoding\":"));
    let held = |data: String| {
        let found = data.contains(",\"held\":\"\"") && !data.contains("\"encoding\":");
        found.then(|| data.replace(",\"held\":\"\"", ""))
    };
    alike((400, 8), both, [text, held]);
}

#[tag(drawn, slow)]
#[test]
fn a_type_that_is_chosen_is_that_of_the_first_case_that_is_the_value() {
    let both = |choices: &mut Choices| {
        let mut drawing = Drawing::new(choices);
        let sort = choices.pick(&[Sort::Int, Sort::Text, Sort::Bytes, Sort::Enum]);
        let on = drawing.expr(choices, sort, 2);
        let mut cases: Vec<String> = Vec::new();
        for _ in 0..3 {
            let case = drawing.expr(choices, sort, 2);
            // What is written twice is no description.
            if !cases.contains(&case) {
                cases.push(case);
            }
        }
        drawing.ty(
            "mark",
            "params: [{id: p, type: u1}], seq: [{id: at, size: p}]",
        );
        let mut other = drawing.clone();
        // The default is written before the last.
        let mut written: Vec<String> = Vec::new();
        let mut first = "0".to_string();
        for (at, case) in cases.iter().enumerate().rev() {
            written.insert(0, format!("'{case}': mark({})", at + 1));
            first = format!("(({on}) == ({case}) ? {} : {first})", at + 1);
        }
        written.insert(written.len() - 1, "_: mark(0)".into());
        let written = written.join(", ");
        // A part past the end of a string is no match where it is worked
        // out, and a condition may be known without it.
        if format!("{on}{first}").contains(".substring(") {
            return [drawing.written(), other.written()];
        }
        drawing.then(
            "x",
            &format!("type: {{switch-on: '{on}', cases: {{{written}}}}}"),
        );
        other.then("x", &format!("type: 'mark({first})'"));
        [drawing.written(), other.written()]
    };
    alike((800, 5), both, SAME);
}

/// Fields one after the other, and the same in types that share a stream,
/// which must read the same.
struct Alike<'c> {
    choices: &'c mut Choices,
    /// The fields of one type, and those of the types of the other.
    flat: String,
    types: String,
    fields: usize,
    groups: usize,
}

impl Alike<'_> {
    /// Some fields, down to types inside one another. Each stands in the
    /// flat description once for each time its structures are read: `reads`
    /// says when, and what the name of a copy ends with.
    fn some(&mut self, deep: usize, reads: &[(String, String)]) -> String {
        let mut seq = String::new();
        for _ in 0..1 + self.choices.below(3) {
            if deep > 0 && self.choices.below(3) > 0 {
                seq += &self.group(deep, reads);
                continue;
            }
            let id = format!("f{}", self.fields);
            self.fields += 1;
            let what = match self.choices.below(8) {
                0 => "type: u1".to_string(),
                1 => "size: 1".to_string(),
                // What reads nothing: where the stream stands.
                2 => "type: 'told(_io.pos, _io.eof)'".to_string(),
                _ => format!("type: b{}", 1 + self.choices.below(13)),
            };
            let said = match self.choices.below(4) {
                0 => Some(format!("_root.n & {} != 0", 1 << self.choices.below(3))),
                _ => None,
            };
            let when = |also: &str| {
                let both = [said.as_deref().unwrap_or(""), also];
                let both: Vec<&str> = both.into_iter().filter(|one| !one.is_empty()).collect();
                match both.is_empty() {
                    true => String::new(),
                    false => format!(", if: {}", both.join(" and ")),
                }
            };
            seq += &format!("      - {{id: {id}, {what}{}}}\n", when(""));
            for (read, copy) in reads {
                // Copies are written later than what they are copies of.
                self.flat += &format!("{copy}|  - {{id: {id}_{copy}, {what}{}}}\n", when(read));
            }
        }
        seq
    }

    /// A field that reads a type, once, perhaps, or several times.
    fn group(&mut self, deep: usize, reads: &[(String, String)]) -> String {
        let name = format!("g{}", self.groups);
        self.groups += 1;
        let start = self.flat.len();
        let (keys, copies): (String, Vec<String>) = match self.choices.below(4) {
            0 => {
                let when = format!("_root.n & {} != 0", 1 << self.choices.below(3));
                (format!(", if: {when}"), vec![when])
            }
            1 => {
                let count = "(_root.n >> 3) % 4";
                let there = (0..3).map(|at| format!("{count} > {at}")).collect();
                (format!(", repeat: expr, repeat-expr: {count}"), there)
            }
            2 => (
                ", repeat: expr, repeat-expr: 2".into(),
                vec![String::new(); 2],
            ),
            _ => (String::new(), vec![String::new()]),
        };
        let mut inner = Vec::new();
        for (when, copy) in reads {
            for (at, there) in copies.iter().enumerate() {
                let both = [when.as_str(), there.as_str()];
                let both: Vec<&str> = both.into_iter().filter(|one| !one.is_empty()).collect();
                inner.push((both.join(" and "), format!("{copy}{at}")));
            }
        }
        let seq = self.some(deep - 1, &inner);
        // What was written of each copy goes together, the first ones
        // first.
        let written = self.flat.split_off(start);
        for (_, copy) in reads {
            for at in 0..copies.len() {
                let of = format!("{copy}{at}");
                for line in written.lines().filter(|line| line.starts_with(&of)) {
                    self.flat += &format!("{copy}{}\n", &line[line.find('|').unwrap()..]);
                }
            }
        }
        self.types += &format!("  {name}:\n    seq:\n{seq}");
        format!("      - {{id: {name}, type: {name}{keys}}}\n")
    }
}

/// The values of fields in the order in which they are read, without the
/// structures, the arrays and what a name ends with.
fn values(data: String) -> Option<String> {
    let mut found = String::new();
    for part in data.split(['{', '}', '[', ']', ',']) {
        match part.split_once(':') {
            Some((name, value)) if !value.is_empty() => {
                let name = name.split('_').next().unwrap_or(name).trim_matches('"');
                found += &format!("{name}:{value} ");
            }
            _ => {}
        }
    }
    Some(found)
}

/// Kaitai keeps the bits left of a byte with the stream: fields that are
/// put in types of the same stream read what they read without them.
#[tag(drawn, slow)]
#[test]
fn types_of_one_stream_read_as_if_their_fields_were_there() {
    let inside = Cell::new(0);
    let both = |choices: &mut Choices| {
        let order = choices.pick(&["be", "le"]);
        let mut alike = Alike {
            choices,
            flat: String::new(),
            types: String::new(),
            fields: 0,
            groups: 0,
        };
        let seq = alike.some(3, &[(String::new(), "c".into())]);
        let head = format!("meta: {{id: t, bit-endian: {order}}}\nseq:\n");
        let n = "{id: n, type: u1}\n";
        let told = "types:\n  told:\n    params: [{id: p, type: u4}, {id: e, type: bool}]\n    \
                    instances: {at: {value: p}, end: {value: e}}\n";
        let flat = (alike.flat.lines()).map(|line| line.split_once('|').unwrap().1);
        let flat = flat.collect::<Vec<_>>().join("\n");
        let flat = format!("{head}  - {n}{flat}\n{told}");
        let nested = format!("{head}      - {n}{seq}{told}{}", alike.types);
        let bits = nested.contains("type: g") && nested.contains("type: b");
        inside.set(inside.get() + usize::from(bits));
        [nested, flat]
    };
    alike((400, 5), both, [values; 2]);
    // Enough of them have bits in types.
    assert!(inside.get() > 100, "{}", inside.get());
}
