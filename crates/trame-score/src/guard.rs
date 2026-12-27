//! What no rule may break, held on descriptions drawn at random: the files
//! of one length that a description reads share one at most, bytes with no
//! structure give it no evidence, and the count of descriptions is that of
//! a prefix code. What is drawn leaves constructs out, and seldom brings two
//! rare ones together: [`crate::pairs`] walks all of them, two by two.
//!
//! The constants are those at which a number turns: nothing, one, the
//! greatest and the least of each width, and those whose products and sums
//! do not hold in 64 bits. The files are read by the engine alone, without
//! the writer: what is counted must hold for all that a run reads.

use std::cell::{Cell, RefCell};
use std::fmt::Write;

use trame_core::model::{Attr, Library, Repeat, Text, What};
use trame_core::plan::ByteSet;
use trame_testing::drawn::{Choices, drawn};

use super::*;
use crate::description::{Told, told};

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
pub(crate) struct Counting<'p> {
    reader: Reader<'p>,
    coding: Coding,
    fields: usize,
    /// Whether the engine gave up on a file: it does on the others too, and
    /// takes long to.
    gave_up: bool,
}

impl<'p> Counting<'p> {
    /// None for a description that says something with no rule.
    pub(crate) fn new(library: &Library, parser: &'p Parser) -> Option<Counting<'p>> {
        let ruled = rules::rules(library, parser.lowered()).ok()?;
        Some(Counting {
            reader: Reader::new(parser, &ruled),
            coding: Coding::new(parser.lowered(), ruled),
            fields: parser.lowered().fields.len(),
            gave_up: false,
        })
    }

    /// Whether the description is run byte by byte.
    pub(crate) fn asks(&self) -> bool {
        self.reader.machine.is_some()
    }

    /// The free bits of a file: none when it is not read whole.
    fn free(&mut self, file: &[u8]) -> Option<f64> {
        self.structure(file).map(|structure| structure.free_bits)
    }

    /// What is said of a file, when no other was seen.
    fn structure(&mut self, file: &[u8]) -> Option<Structure> {
        let mut counts = Counts::new(self.fields);
        self.coding.estimate = Estimate::new();
        self.add(file, &mut counts)
            .then(|| counts.structure(0.0, 0.0))
    }

    /// What is said of those of some files that are read, and how many they
    /// are, by a description of so many bits.
    fn of(&mut self, files: &[Vec<u8>], described: f64) -> (usize, Structure) {
        let mut counts = Counts::new(self.fields);
        self.coding.estimate = Estimate::new();
        for file in files {
            self.add(file, &mut counts);
        }
        let which_bits = code::which_bits(counts.files, files.len());
        (counts.files, counts.structure(described, which_bits))
    }

    /// Counts a file, when it is read whole.
    fn add(&mut self, file: &[u8], to: &mut Counts) -> bool {
        self.adds(file, to).is_some()
    }

    fn adds(&mut self, file: &[u8], to: &mut Counts) -> Option<()> {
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
        let coded = self.coding.file(file, &read, to);
        coded.expect("values that are counted");
        Some(())
    }

    /// What files of one length share under each code, and how many of them
    /// are read.
    pub(crate) fn share(&mut self, files: impl Iterator<Item = Vec<u8>>) -> ([f64; 2], usize) {
        let each = files.filter_map(|file| self.structure(&file));
        each.fold(([0.0; 2], 0), |([one, other], read), each| {
            let free = [each.free_bits, each.background.free_bits];
            let [more, by_files] = free.map(|free| (-free).exp2());
            ([one + more, other + by_files], read + 1)
        })
    }
}

/// Files of eight bytes and a few more, whose first eight are a number at
/// which something turns, in one order or the other.
pub(crate) fn wide(rest: &'static [u8]) -> impl Iterator<Item = Vec<u8>> {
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
        let most = shares
            .iter()
            .flat_map(|(both, _)| *both)
            .fold(0.0, f64::max);
        assert!(most <= 1.0 + 1e-9, "{shares:?}\n{text}");
    });
    let [cases, read, some] = seen.get();
    assert!(
        cases > 700 && some > 400 && read > 100_000,
        "{cases} {some} {read}"
    );
}

/// A description that says something of every byte: records to the end of
/// the file, of one field to three. Bytes of some law give much to it
/// against bytes that are all as likely, and that is not a field.
fn of_every_byte(c: &mut Choices) -> String {
    let mut text = String::from(
        "meta: {id: t, encoding: ASCII}\nseq:\n  - {id: all, type: record, repeat: eos}\n\
         types:\n  record:\n    seq:\n",
    );
    for at in 0..1 + c.below(3) {
        let least = c.pick(&[0, 0, 1, 97]);
        let most = least + c.pick(&[1, 7, 25, 63, 192, 255 - least]).min(255 - least);
        let field = match c.below(8) {
            0..=3 => format!("type: u1, valid: {{min: {least}, max: {most}}}"),
            4 => format!("type: u2le, valid: {{max: {}}}", most * 256 + 255),
            5 => "type: u1, valid: {any-of: [0, 1, 2, 98]}".into(),
            6 => "type: str, terminator: 0".into(),
            _ => {
                let _ = writeln!(text, "      - {{id: len{at}, type: u1}}");
                format!("size: len{at}")
            }
        };
        let _ = writeln!(text, "      - {{id: f{at}, {field}}}");
    }
    text
}

/// Bytes that are drawn each alone, whatever their law, give no evidence
/// against the background of the files, where they give much against bytes
/// that are all as likely.
#[test]
fn bytes_drawn_each_alone_give_no_evidence_against_their_background() {
    let laws: [fn(u8) -> u8; 6] = [
        |byte| byte,
        // Zeros three times in four, and any byte, or a small number.
        |byte| byte.saturating_sub(191) * 3,
        |byte| byte.saturating_sub(191) % 8,
        // Letters, and two values only.
        |byte| b'a' + byte % 26,
        |byte| byte & 1,
        // Small numbers, the less the more often.
        |byte| byte.trailing_zeros() as u8,
    ];
    let seen = Cell::new([0usize; 3]);
    let most = Cell::new([f64::MIN; 3]);
    drawn(600, 120, |c| {
        let text = match c.one_in(2) {
            true => description(c),
            false => of_every_byte(c),
        };
        let library = library(c, &text);
        let Ok(parser) = parser(&library) else {
            return;
        };
        let Some(mut counting) = Counting::new(&library, &parser) else {
            return;
        };
        let described = description_bits(&library);
        for law in laws {
            // Some files, short and long: which ones are read is paid.
            let (seed, longest) = (c.below(1 << 20) as u64, c.pick(&[4, 30, 300]));
            let files: Vec<Vec<u8>> = (0..24)
                .map(|at| random(1000 * seed + at, 1 + (7 * at as usize + 5) % longest))
                .map(|file| file.into_iter().map(law).collect())
                .collect();
            let (read, structure) = counting.of(&files, described);
            if read == 0 {
                continue;
            }
            // One set of files in a million at most would have as much.
            let (evidence, uniform) = (structure.background.evidence_bits, structure.evidence_bits);
            assert!(evidence < 20.0, "{evidence} on {files:?}\n{text}");
            let [sets, some, large] = seen.get();
            let some = some + usize::from(structure.background.determined_bits > 1.0);
            seen.set([sets + 1, some, large + usize::from(uniform > 20.0)]);
            let without = evidence + structure.background.regret_bits;
            let [one, two, three] = most.get();
            most.set([one.max(evidence), two.max(without), three.max(uniform)]);
        }
    });
    let ([sets, some, large], most) = (seen.get(), most.get());
    println!(
        "{sets} sets of files, something determined of {some}, the most evidence {:.1}, \
         and {:.1} without the regret; against any bytes {large} with more than 20 bits, \
         the most {:.1}",
        most[0], most[1], most[2]
    );
    assert!(
        sets > 1000 && some > 300 && large > 50,
        "{sets} {some} {large}"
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

/// Whether two descriptions are told apart by a decoder: what is told of
/// one and of the other is the same up to a first thing, which is one of
/// the same alternatives for both. Two that are told the same are not.
#[track_caller]
fn apart(one: &[Told], other: &[Told]) -> bool {
    let first = one.iter().zip(other).position(|(one, other)| one != other);
    let Some(first) = first else {
        assert_eq!(one.len(), other.len(), "one ends before the other");
        return false;
    };
    let alternatives = |told: &Told| match told {
        Told::One { of, .. } => (0, *of, 0),
        Told::Some { which, of } => (1, *of, which.len()),
        Told::Whole(_) => (2, 0, 0),
        Told::Bits { width, .. } => (3, *width as usize, 0),
    };
    let (one, other) = (&one[first], &other[first]);
    assert_eq!(alternatives(one), alternatives(other), "{one:?} {other:?}");
    true
}

/// Each thing told is one of its alternatives.
#[track_caller]
fn is_one_of_its_alternatives(told: &Told) {
    let is = match told {
        Told::One { which, of } => which < of,
        Told::Some { which, of } => {
            which.is_sorted_by(|one, next| one < next) && which.last().is_none_or(|one| one < of)
        }
        Told::Whole(_) => true,
        Told::Bits { value, width } => *width == 64 || value >> width == 0,
    };
    assert!(is, "{told:?}");
}

/// What may be said in one way or another of a description of a few types:
/// each number is one thing that is said, and two descriptions that have
/// all but one the same say one thing differently.
type Ways = [usize; 24];

fn ways(c: &mut Choices) -> Ways {
    std::array::from_fn(|_| c.below(60))
}

/// Descriptions of which one names, nests or orders what the other does
/// otherwise.
fn told_so(ways: &Ways) -> String {
    let pick = |at: usize, of: &[&'static str]| of[ways[at] % of.len()];
    let names = |at: usize| {
        let all = ["n", "size", "pos", "first", "last", "length", "m"];
        let one = ways[at] % all.len();
        (
            all[one],
            all[(one + 1 + ways[at + 1] % (all.len() - 1)) % all.len()],
        )
    };
    let orders = |at: usize| {
        let endian = pick(at, &["", ", endian: le", ", endian: be"]);
        let bits = pick(at + 1, &["", ", bit-endian: le", ", bit-endian: be"]);
        format!("{endian}{bits}")
    };
    let (n, m) = names(0);
    let (x, y) = names(2);
    let numbers = &["u1", "u2", "b4", "b12", "s2", "u2le"];
    let known = [
        n.to_string(),
        m.to_string(),
        "_io.size".into(),
        "_io.pos".into(),
        format!("s.{x}"),
        format!("s.{y}"),
        "s.in.v".into(),
        "arr.first".into(),
        "arr.last".into(),
        "arr.size".into(),
        "e0::a.to_i".into(),
        "e1::b.to_i".into(),
        "s.in.up".into(),
        "twice".into(),
    ];
    let known = &known[ways[4] % known.len()];
    let valid = [
        "{in-enum: true}, enum: e0".into(),
        "{in-enum: true}, enum: e1".into(),
        "{eq: _io.size}".into(),
        "{eq: _io.pos}".into(),
        "{eq: 'e0::a'}".into(),
        "{eq: 'e1::a'}".into(),
        format!("{{eq: {n}}}"),
        format!("{{eq: {m}}}"),
        "{max: 2}".into(),
    ];
    let valid: &String = &valid[ways[5] % valid.len()];
    // What the innermost type reads, wherever it stands.
    let up = [
        format!("_root.{n}"),
        format!("_root.{m}"),
        format!("_parent.{x}"),
        format!("_parent.{y}"),
        "v".into(),
    ];
    let up = &up[ways[6] % up.len()];
    let inner = format!(
        "{{seq: [{{id: v, type: {}}}], instances: {{up: {{value: '{up}'}}}}}}",
        pick(7, numbers)
    );
    let place = ways[8] % 3;
    let at = |here: usize, text: &str| match place == here {
        true => text.to_string(),
        false => String::new(),
    };
    let chosen = match ways[9] % 4 {
        0 => format!(
            ", endian: {{switch-on: '{}', cases: {{{}: le, _: be}}}}",
            pick(10, &["n0", "_io.size"]),
            ways[11] % 3
        ),
        1 => ", endian: be".into(),
        _ => ", endian: le".into(),
    };
    format!(
        "meta: {{id: t{chosen}{}, encoding: {}}}
enums:
  e0: {{{}: a, 1: b}}
  e1: {{{}: a, 2: b}}
seq:
  - {{id: n0, type: u1}}
  - {{id: {n}, type: u1}}
  - {{id: {m}, type: {}}}
  - {{id: s, type: sub}}
  - {{id: arr, type: u1, repeat: expr, repeat-expr: 2}}
  - {{id: q, type: u1, valid: {valid}}}
  - {{id: opt, type: str, size: 1, if: '{known} > {}'}}
  - {{id: rest, size-eos: true}}
instances:
  twice: {{value: '{n} * 2'}}
types:
  sub:
    meta: {{encoding: UTF-8{}}}
    seq:
      - {{id: {x}, type: {}}}
      - {{id: {y}, type: {}}}
      - {{id: in, type: {}}}
    types: {{{}}}
  out:
    meta: {{encoding: UTF-8{}}}
    types: {{{}}}
{}",
        pick(12, &["", ", bit-endian: le", ", bit-endian: be"]),
        pick(13, &["ASCII", "UTF-8"]),
        pick(14, &["0", "3"]),
        pick(15, &["0", "3"]),
        pick(16, numbers),
        pick(17, &["0", "1", "2"]),
        orders(18),
        pick(20, numbers),
        pick(21, numbers),
        match place {
            1 => "out::inner",
            _ => "inner",
        },
        at(0, &format!("inner: {inner}")),
        orders(22),
        at(1, &format!("inner: {inner}")),
        at(2, &format!("  inner: {inner}\n")),
    )
}

/// The count of descriptions is that of a prefix code: whatever two
/// descriptions say, a decoder tells one from the other by what it was
/// told, or they read the same.
#[test]
fn descriptions_that_are_told_the_same_read_the_same() {
    // Files of small numbers, so that some of what is said of them holds.
    let files: Vec<Vec<u8>> = (0..400u64)
        .map(|at| {
            let bytes = random(at, 8 + at as usize % 10);
            bytes.into_iter().map(|byte| byte % 4).collect()
        })
        .collect();
    let counted = Cell::new([0usize; 4]);
    let last: RefCell<Vec<Vec<Told>>> = RefCell::default();
    drawn(3000, 60, |c| {
        let one = ways(c);
        let mut other = one;
        for _ in 0..1 + c.below(2) {
            other[c.below(one.len())] = c.below(60);
        }
        let texts = [told_so(&one), told_so(&other)];
        if texts[0] == texts[1] {
            return;
        }
        let libraries = texts.each_ref();
        let libraries = libraries.map(|text| trame_testing::lowering::library(text));
        let parsers = libraries.each_ref().map(parser);
        let [Ok(first), Ok(second)] = &parsers else {
            return;
        };
        let codes = libraries.each_ref().map(told);
        for (code, library) in codes.iter().zip(&libraries) {
            code.iter().for_each(is_one_of_its_alternatives);
            // One that was drawn before says other things.
            last.borrow().iter().for_each(|one| {
                apart(one, code);
            });
            assert!(description_bits(library) > 0.0);
        }
        let [pairs, same, read, _] = counted.get();
        if apart(&codes[0], &codes[1]) {
            counted.set([pairs + 1, same, read, 0]);
        } else {
            let free = |library: &Library, parser: &Parser| -> Vec<Option<f64>> {
                let mut counting = Counting::new(library, parser).expect("rules");
                files.iter().map(|file| counting.free(file)).collect()
            };
            let one = free(&libraries[0], first);
            assert_eq!(
                one,
                free(&libraries[1], second),
                "{}\n{}",
                texts[0],
                texts[1]
            );
            let read = read + one.iter().flatten().count();
            counted.set([pairs + 1, same + 1, read, 0]);
        }
        last.borrow_mut().truncate(8);
        last.borrow_mut().insert(0, codes[0].clone());
    });
    let [pairs, same, read, _] = counted.get();
    println!("{pairs} pairs, {same} told the same, {read} files read by both");
    assert!(
        pairs > 1000 && same > 100 && read > 1000,
        "{pairs} {same} {read}"
    );
}

/// The same for descriptions of any construct that has a rule.
#[test]
fn descriptions_drawn_at_random_are_told_apart() {
    let last: RefCell<Vec<Vec<Told>>> = RefCell::default();
    let pairs = Cell::new(0);
    drawn(1000, 120, |c| {
        let text = description(c);
        let library = library(c, &text);
        let code = told(&library);
        code.iter().for_each(is_one_of_its_alternatives);
        let mut last = last.borrow_mut();
        for one in last.iter() {
            pairs.set(pairs.get() + usize::from(apart(one, &code)));
        }
        last.truncate(10);
        last.insert(0, code);
    });
    assert!(pairs.get() > 5000, "{}", pairs.get());
}
