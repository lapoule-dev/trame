//! A syntax that nothing else knows: settings in sections. What writes a text
//! is given its description and nothing more, so what holds for it holds for
//! any other one.
//!
//! ```text
//! ; what follows is of one host
//! [host-1]
//! title = 'it\'s a reed'
//! active = yes
//! ratio = 12.5
//! tags = ('weft'; 'warp';)
//! ```

use std::io::Write;

use trame_core::model::{Attr, Constant, Library, Meaning, Repeat, Text, What};
use trame_core::plan::ByteSet;
use trame_core::write::Put;

use crate::drawn::Choices;
use crate::model::{literal, ty, user};
use crate::values;

/// Its description. A name has quotes unless it is a word, and so has any
/// text that is a value.
pub fn settings() -> Library {
    let of = |name: &str| Attr::new(user(name));
    let run = |set, min, max| Attr::new(What::Text(Text::Run { set, min, max }));
    let choice = |all: Vec<Attr>| Attr::new(What::Text(Text::Choice(all)));
    let means = |attr: Attr, meaning| Attr {
        means: Some(meaning),
        ..attr
    };
    let many = |attr: Attr| Attr {
        repeat: Some(Repeat::Many { min: 0 }),
        ..attr
    };
    let is = |bytes: &str, value| means(literal(bytes), Meaning::Is(value));
    let stands = |bytes: &str, text: &str| is(bytes, Constant::Str(text.into()));
    let space = || run(ByteSet::of(b" \t"), 0, None);
    let digit = ByteSet::span(b'0', b'9');
    let word = digit.and_span(b'a', b'z').and_span(b'A', b'Z');
    let plain = ByteSet::of(b"'\\\n\r").inverted();
    let two = run(digit.and_span(b'a', b'f'), 2, Some(2));
    let any = What::Text(Text::Run {
        set: ByteSet::EMPTY.inverted(),
        min: 1,
        max: Some(1),
    });
    let last = What::Text(Text::Ahead(Box::new(What::Magic(b")".to_vec()))));
    let types = vec![
        ty("note", vec![choice(vec![of("remark"), literal("\n")])]),
        ty(
            "remark",
            vec![
                literal(";"),
                run(ByteSet::of(b"\n").inverted(), 0, None),
                literal("\n"),
            ],
        ),
        ty(
            "section",
            vec![
                literal("["),
                of("name"),
                literal("]\n"),
                means(many(of("line")), Meaning::Map),
            ],
        ),
        ty("line", vec![choice(vec![of("entry"), of("note")])]),
        ty(
            "entry",
            vec![
                of("name"),
                space(),
                literal("="),
                space(),
                of("value"),
                space(),
                literal("\n"),
            ],
        ),
        ty(
            "name",
            vec![choice(vec![
                means(run(word.and_bytes(b"_-"), 1, None), Meaning::Text),
                of("quoted"),
            ])],
        ),
        ty(
            "value",
            vec![choice(vec![
                means(of("number"), Meaning::Number { base: 10 }),
                is("yes", Constant::Bool(true)),
                is("none", Constant::Null),
                is("no", Constant::Bool(false)),
                of("quoted"),
                means(of("list"), Meaning::List),
            ])],
        ),
        ty(
            "list",
            vec![literal("("), space(), many(of("item")), literal(")")],
        ),
        ty(
            "item",
            vec![
                of("value"),
                space(),
                choice(vec![literal(";"), Attr::new(last)]),
                space(),
            ],
        ),
        ty(
            "quoted",
            vec![
                literal("'"),
                means(
                    many(choice(vec![run(plain, 1, None), of("escape")])),
                    Meaning::Text,
                ),
                literal("'"),
            ],
        ),
        ty(
            "escape",
            vec![choice(vec![
                stands("\\'", "'"),
                stands("\\\\", "\\"),
                stands("\\n", "\n"),
                means(of("coded"), Meaning::Char),
            ])],
        ),
        ty(
            "coded",
            vec![literal("\\x"), means(two, Meaning::Number { base: 16 })],
        ),
        ty(
            "number",
            vec![
                choice(vec![literal("-"), literal("")]),
                run(digit, 1, None),
                choice(vec![of("fraction"), literal("")]),
            ],
        ),
        ty("fraction", vec![literal("."), run(digit, 1, None)]),
    ];
    let mut file = ty(
        "settings",
        vec![
            many(of("note")),
            means(many(of("section")), Meaning::Map),
            Attr::new(What::Text(Text::Not(Box::new(any)))),
        ],
    );
    file.types = types;
    Library::alone(file)
}

const WORDS: &[&str] = &[
    "warp", "weft", "shuttle", "heddle", "reed", "it's", "pick", "a\nb", "twill", "satin",
];

/// Sections whose text is about so long.
pub fn sections(size: usize) -> Put {
    let mut seed = 99_u32;
    let mut below = move |most: usize| {
        seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        (seed >> 8) as usize % most
    };
    let one = |at: usize| {
        let mut words = |count| {
            let all = (0..count).map(|_| WORDS[below(WORDS.len())]);
            all.collect::<Vec<&str>>()
        };
        let text = |words: Vec<&str>| Put::Str(words.join(" "));
        let (title, note) = (text(words(2)), text(words(6)));
        let tags = words(at % 5).into_iter().map(|tag| Put::Str(tag.into()));
        let entries = [
            ("id", Put::Int(below(1_000_000) as i128)),
            ("title", title),
            ("note", note),
            (
                "active",
                match at % 3 {
                    0 => Put::Null,
                    left => Put::Bool(left == 1),
                },
            ),
            ("ratio", Put::Float(below(100_000) as f64 / 1000.0)),
            ("tags", Put::List(tags.collect())),
        ];
        let entries = entries.map(|(name, value)| (name.to_string(), value));
        (format!("host-{at}"), Put::Map(entries.into()))
    };
    // What one of them is written in.
    Put::Map((0..size.div_ceil(130)).map(one).collect())
}

/// The text of [`sections`], by a loop that is written for this syntax and
/// does no more than they ask for.
pub fn printed(sections: &Put) -> Vec<u8> {
    let mut out = Vec::new();
    let Put::Map(sections) = sections else {
        panic!("sections are asked for");
    };
    for (name, entries) in sections {
        let Put::Map(entries) = entries else {
            panic!("the entries of a section are asked for");
        };
        writeln!(out, "[{name}]").unwrap();
        for (name, value) in entries {
            out.extend_from_slice(name.as_bytes());
            out.push(b'=');
            print(&mut out, value);
            out.push(b'\n');
        }
    }
    out
}

fn print(out: &mut Vec<u8>, value: &Put) {
    match value {
        Put::Null => out.extend_from_slice(b"none"),
        Put::Bool(true) => out.extend_from_slice(b"yes"),
        Put::Bool(false) => out.extend_from_slice(b"no"),
        Put::Int(number) => write!(out, "{number}").unwrap(),
        Put::Float(number) => write!(out, "{number}").unwrap(),
        Put::Str(text) => {
            out.push(b'\'');
            for byte in text.bytes() {
                match byte {
                    b'\'' => out.extend_from_slice(b"\\'"),
                    b'\\' => out.extend_from_slice(b"\\\\"),
                    b'\n' => out.extend_from_slice(b"\\n"),
                    byte => out.push(byte),
                }
            }
            out.push(b'\'');
        }
        Put::List(items) => {
            out.push(b'(');
            for item in items {
                print(out, item);
                out.push(b';');
            }
            out.push(b')');
        }
        _ => panic!("no value of these sections"),
    }
}

/// Sections drawn at random, some of which hold what this syntax has no way
/// to write.
pub fn drawn(c: &mut Choices) -> Put {
    let name = |c: &mut Choices| match c.one_in(2) {
        true => values::text(c),
        false => c.pick(&["a", "no", "b-c", "yes", "12", ""]).into(),
    };
    let one = |c: &mut Choices| match c.one_in(9) {
        true => values::value(c, 2),
        false => values::scalar(c),
    };
    let entry = |c: &mut Choices| match c.one_in(4) {
        true => (
            name(c),
            Put::List((0..c.below(4)).map(|_| one(c)).collect()),
        ),
        false => (name(c), one(c)),
    };
    let section = |c: &mut Choices| {
        let entries = (0..c.below(4)).map(|_| entry(c)).collect();
        (name(c), Put::Map(entries))
    };
    Put::Map((0..c.below(4)).map(|_| section(c)).collect())
}
