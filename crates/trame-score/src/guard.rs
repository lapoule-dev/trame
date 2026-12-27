//! What no rule may break, held on descriptions drawn at random from every
//! construct that has one: the files of one length that a description reads
//! share one at most, and bytes with no structure give it no evidence.
//!
//! The constants are those at which a number turns: nothing, one, the
//! greatest and the least of each width, and those whose products and sums
//! do not hold in 64 bits. The files are read by the engine alone, without
//! the writer: what is counted must hold for all that a run reads.

use std::cell::Cell;
use std::fmt::Write;

use trame_core::model::{Attr, Library, Repeat, Text, What};
use trame_core::plan::ByteSet;
use trame_testing::drawn::{Choices, drawn};

use super::*;

/// The numbers at which something turns.
const TURNS: &[i128] = &[
    0,
    1,
    2,
    3,
    7,
    8,
    127,
    128,
    255,
    256,
    -1,
    -2,
    -128,
    -129,
    32767,
    65535,
    65536,
    (1 << 31) - 1,
    1 << 31,
    1 << 32,
    1 << 56,
    1 << 61,
    1 << 62,
    (1 << 63) - 1,
    1 << 63,
    (1 << 64) - 1,
    1 << 64,
    -(1 << 63),
];

/// A description that is being drawn.
#[derive(Default)]
struct Drawing {
    /// The numbers read so far in the sequence that is being drawn.
    numbers: Vec<String>,
    names: usize,
    types: String,
    inside: usize,
}

impl Drawing {
    fn name(&mut self) -> String {
        self.names += 1;
        format!("f{}", self.names)
    }

    fn turn(c: &mut Choices) -> String {
        match c.one_in(3) {
            true => c.pick(TURNS).to_string(),
            // The files are small: most of what is told of them is too.
            false => c.pick(&TURNS[..6]).to_string(),
        }
    }

    /// A number made of one that was read, or of none.
    fn expr(&self, c: &mut Choices) -> String {
        let one = |c: &mut Choices| match self.numbers.len() {
            0 => c.pick(&["_io.size", "_io.pos", "1"]).to_string(),
            // The last one, most often.
            count => {
                let back = c.below(count.min(3));
                self.numbers[count - 1 - back].clone()
            }
        };
        let n = one(c);
        let (a, b) = (Self::turn(c), Self::turn(c));
        match c.below(13) {
            0..3 => n,
            3 => format!("{n} + {a}"),
            4 => format!("{n} - {a}"),
            5 => format!("{a} - {n}"),
            6 => format!("{n} * {a}"),
            7 => format!("{n} * {a} * {b}"),
            // A product that is a multiple of 2^64.
            12 => {
                let [a, b] = c.pick(&[[1i128 << 63, 2], [1 << 32, 1 << 32], [1 << 61, 8]]);
                format!("{n} * {a} * {b}")
            }
            8 => format!("{n} * {a} + {b}"),
            9 => format!("({n} + {a}) * {b}"),
            10 => format!("-{n}"),
            _ => format!("{n} + {}", one(c)),
        }
    }

    /// The type of a number, a small one most often.
    fn number(c: &mut Choices) -> &'static str {
        match c.one_in(4) {
            false => c.pick(&["u1", "s1", "b8", "b4", "b1", "b3"]),
            true => c.pick(&[
                "u2le", "s2be", "b12", "b16", "u4be", "s4le", "u8le", "s8be", "b64",
            ]),
        }
    }

    fn valid(&self, c: &mut Choices) -> String {
        let (a, b) = (Self::turn(c), Self::turn(c));
        let known = c.pick(&["_io.size", "_io.pos"]).to_string();
        let known = self.numbers.last().cloned().unwrap_or(known);
        match c.below(7) {
            0 => format!("{{max: {a}}}"),
            1 => format!("{{min: {a}}}"),
            2 => format!("{{min: {a}, max: {b}}}"),
            3 => format!("{{any-of: [{a}, {b}, 5]}}"),
            4 => "{in-enum: true}, enum: kinds".into(),
            5 => format!("{{eq: {a}}}"),
            _ => format!("{{eq: '{known}'}}"),
        }
    }

    /// What is read by one field, without its name: no number of it can be
    /// named.
    fn piece(&mut self, c: &mut Choices) -> String {
        match c.below(9) {
            0 => format!("type: {}", Self::number(c)),
            1 => "type: u1".into(),
            2 => format!("size: '{}'", self.expr(c)),
            3 if self.inside < 2 => {
                let ty = self.sequence(c);
                match c.below(4) {
                    0 | 1 => format!("type: {ty}"),
                    2 => format!("type: {ty}, size: '{}'", self.expr(c)),
                    _ => format!("type: {ty}, terminator: {}", c.below(3)),
                }
            }
            4 => c.pick(&["contents: [0]", "contents: [1, 0]"]).into(),
            5 => c
                .pick(&[
                    "terminator: 0",
                    "terminator: 0, include: true",
                    "terminator: 1, consume: false",
                    "terminator: 2, eos-error: false",
                    "type: strz",
                    "size: 2, terminator: 0",
                    "size: 1, pad-right: 0",
                    "type: str, size: 1",
                ])
                .into(),
            6 => {
                let on = self.expr(c);
                let cases = c.pick(&["0: u1, 1: u2le, _: s1", "0: u1, 255: b8", "1: s2be, _: u1"]);
                format!("type: {{switch-on: '{on}', cases: {{{cases}}}}}")
            }
            _ => c.pick(&["type: s1", "type: b8", "size: 1"]).into(),
        }
    }

    /// The fields of a sequence, as they are written.
    fn fields(&mut self, c: &mut Choices) -> Vec<String> {
        let mut fields = Vec::new();
        for _ in 0..=c.below(3) {
            if c.below(4) > 0 {
                let mut keys = format!("type: {}", Self::number(c));
                if c.one_in(4) {
                    let _ = write!(keys, ", valid: {}", self.valid(c));
                }
                let name = self.name();
                fields.push(format!("{{id: {name}, {keys}}}"));
                self.numbers.push(name);
            }
            let mut keys = match c.below(3) {
                0 => format!("size: '{}'", self.expr(c)),
                1 => {
                    let of = c.pick(&["type: u1", "type: u1", "type: u2le", "size: 1"]);
                    format!("{of}, repeat: expr, repeat-expr: '{}'", self.expr(c))
                }
                _ => {
                    let mut keys = self.piece(c);
                    match c.below(6) {
                        0 => {
                            let times = self.expr(c);
                            let _ = write!(keys, ", repeat: expr, repeat-expr: '{times}'");
                        }
                        1 => keys += ", repeat: eos",
                        2 => keys += ", repeat: until, repeat-until: '_io.eof'",
                        _ => {}
                    }
                    keys
                }
            };
            if c.one_in(6) {
                let _ = write!(keys, ", if: '{} > {}'", self.expr(c), Self::turn(c));
            }
            let name = self.name();
            fields.push(format!("{{id: {name}, {keys}}}"));
        }
        fields
    }

    /// A type of a few fields, by its name.
    fn sequence(&mut self, c: &mut Choices) -> String {
        let outside = std::mem::take(&mut self.numbers);
        self.inside += 1;
        let fields = self.fields(c);
        self.inside -= 1;
        self.numbers = outside;
        let name = format!("t{}", self.name());
        let _ = writeln!(self.types, "  {name}: {{seq: [{}]}}", fields.join(", "));
        name
    }
}

/// A description of a few fields. Most read what is left, so that files of
/// any length are read.
fn description(c: &mut Choices) -> String {
    let mut drawing = Drawing::default();
    let mut fields = drawing.fields(c);
    match c.below(4) {
        0 => {}
        1 => {
            let ty = drawing.sequence(c);
            fields.push(format!("{{id: all, type: {ty}, repeat: eos}}"));
        }
        _ => fields.push("{id: rest, size-eos: true}".into()),
    }
    let mut text = String::from("meta: {id: t, bit-endian: be, encoding: ASCII}\n");
    text += "enums: {kinds: {0: none, 1: some, 255: last, -1: least}}\nseq:\n";
    for field in fields {
        let _ = writeln!(text, "  - {field}");
    }
    if !drawing.types.is_empty() {
        text += "types:\n";
        text += &drawing.types;
    }
    text
}

/// The library of a description, with something now and then that no
/// description of this grammar says: as many as are there, and pieces of
/// text.
fn library(c: &mut Choices, text: &str) -> Library {
    let mut library = trame_testing::lowering::library(text);
    if !c.one_in(3) {
        return library;
    }
    let Some(first) = library.roots.first_mut() else {
        return library;
    };
    for attr in &mut first.seq {
        if matches!(attr.repeat, Some(Repeat::ToEnd)) && c.one_in(2) {
            attr.repeat = Some(Repeat::Many {
                min: c.below(3) as u64,
            });
        }
    }
    let run = |c: &mut Choices| {
        What::Text(Text::Run {
            set: ByteSet::span(0, c.pick(&[0, 1, 127, 254, 255])),
            min: c.below(2) as u64,
            max: None,
        })
    };
    let word = What::Magic(vec![c.pick(&[0, 1, 255])]);
    let piece = match c.below(5) {
        0 => run(c),
        1 => What::Text(Text::Choice(vec![Attr::new(word), Attr::new(run(c))])),
        2 => What::Text(Text::Ahead(Box::new(word))),
        3 => What::Text(Text::Not(Box::new(word))),
        _ => word,
    };
    let at = c.below(first.seq.len() + 1);
    let attr = Attr {
        id: Some("piece".into()),
        ..Attr::new(piece)
    };
    first.seq.insert(at, attr);
    library
}

/// What counts the free bits of the files that an engine reads whole.
struct Counting<'p> {
    reader: Reader<'p>,
    coding: Coding,
    fields: usize,
    /// Whether the engine gave up on a file: it does on the others too, and
    /// takes long to.
    gave_up: bool,
}

impl<'p> Counting<'p> {
    /// None for a description that says something with no rule.
    fn new(library: &Library, parser: &'p Parser) -> Option<Counting<'p>> {
        let ruled = rules::rules(library, parser.lowered()).ok()?;
        Some(Counting {
            reader: Reader::new(parser, &ruled),
            coding: Coding::new(parser.lowered(), ruled),
            fields: parser.lowered().fields.len(),
            gave_up: false,
        })
    }

    /// The free bits of a file: none when it is not read whole.
    fn free(&mut self, file: &[u8]) -> Option<f64> {
        if self.gave_up {
            return None;
        }
        let parsed = self.reader.parser.fields(file);
        self.gave_up = parsed.is_err();
        let parsed = parsed.ok()??;
        if parsed.end != file.len() {
            return None;
        }
        let read = self.reader.asked(file, parsed).expect("a run");
        let mut counts = Counts::new(self.fields);
        let coded = self.coding.file(file, &read, &mut counts);
        coded.expect("values that are counted");
        Some(counts.free_bits)
    }

    /// What files of one length share.
    fn share(&mut self, files: impl Iterator<Item = Vec<u8>>) -> (f64, usize) {
        let free = files.filter_map(|file| self.free(&file));
        free.fold((0.0, 0), |(sum, read), free| {
            (sum + (-free).exp2(), read + 1)
        })
    }
}

/// Files of eight bytes and a few more, whose first eight are a number at
/// which something turns, in one order or the other.
fn wide(rest: &'static [u8]) -> impl Iterator<Item = Vec<u8>> {
    let mut words: Vec<[u8; 8]> = Vec::new();
    for turn in TURNS {
        for near in -1..=1 {
            let word = (turn + near) as u64;
            words.extend([word.to_le_bytes(), word.to_be_bytes()]);
        }
    }
    words.sort_unstable();
    words.dedup();
    words
        .into_iter()
        .map(move |word| [&word[..], rest].concat())
}

#[test]
fn the_files_of_any_description_share_one_at_most() {
    let seen = Cell::new([0usize; 3]);
    drawn(1500, 120, |c| {
        let text = description(c);
        let library = library(c, &text);
        let Ok(parser) = parser(&library) else {
            return;
        };
        let Some(mut counting) = Counting::new(&library, &parser) else {
            return;
        };
        let any = 0..=255u8;
        let ends: &[u8] = &[0, 1, 2, 128, 255];
        let two = any
            .clone()
            .flat_map(|one| ends.iter().map(move |two| vec![one, *two]));
        let mut shares = vec![
            counting.share(any.map(|one| vec![one])),
            counting.share(two),
        ];
        if ["u8", "s8", "b64"].iter().any(|wide| text.contains(wide)) {
            shares.extend([&[][..], &[0], &[1, 1]].map(|rest| counting.share(wide(rest))));
        }
        let [cases, read, some] = seen.get();
        let files: usize = shares.iter().map(|(_, read)| read).sum();
        seen.set([cases + 1, read + files, some + usize::from(files > 0)]);
        let most = shares.iter().map(|(sum, _)| *sum).fold(0.0, f64::max);
        assert!(most <= 1.0 + 1e-9, "{shares:?}\n{text}");
    });
    let [cases, read, some] = seen.get();
    assert!(
        cases > 700 && some > 400 && read > 100_000,
        "{cases} {some} {read}"
    );
}

/// Bytes drawn one by one, all as likely.
fn random(seed: u64, length: usize) -> Vec<u8> {
    let mut state = seed;
    let mut byte = || {
        state = state.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut word = state;
        word = (word ^ (word >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        word = (word ^ (word >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        (word ^ (word >> 31)) as u8
    };
    (0..length).map(|_| byte()).collect()
}

#[test]
fn bytes_with_no_structure_give_no_evidence() {
    let seen = Cell::new([0usize; 2]);
    drawn(3000, 120, |c| {
        let text = description(c);
        let library = library(c, &text);
        let Ok(parser) = parser(&library) else {
            return;
        };
        let Some(mut counting) = Counting::new(&library, &parser) else {
            return;
        };
        let described = description_bits(&library);
        for _ in 0..3 {
            let file = random(c.below(1 << 30) as u64, 1 + c.below(300));
            let Some(free) = counting.free(&file) else {
                continue;
            };
            let evidence = 8.0 * file.len() as f64 - free - described;
            // One file in a million at most would have as much.
            assert!(
                evidence < 20.0,
                "{evidence} on {} bytes\n{text}",
                file.len()
            );
            let [read, determined] = seen.get();
            let some = free < 8.0 * file.len() as f64;
            seen.set([read + 1, determined + usize::from(some)]);
        }
    });
    let [read, determined] = seen.get();
    assert!(read > 500 && determined > 100, "{read} {determined}");
}
