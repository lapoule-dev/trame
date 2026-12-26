//! What is written back of descriptions and files drawn at random: a file
//! with no change is what it was, and with one only what follows from it is
//! another. The files of the corpus are held to the same by `corpus write`.

use std::cell::Cell;

use trame_bench::made;
use trame_bench::written::{Tally, file};
use trame_cli::{Engine, Parser, given};
use trame_codec::{Codec, Settings};
use trame_core::model::Library;
use trame_ksy::import::import;
use trame_testing::descriptions::{self, description};
use trame_testing::drawn::{Choices, drawn};
use trame_testing::tag;

#[tag(drawn)]
#[test]
fn a_file_that_is_written_is_what_was_asked_and_nothing_else() {
    let (all, whole) = (Cell::new([0; 2]), Cell::new(0));
    let by_code = Cell::new(0);
    drawn(1500, 900, |choices| {
        let input = descriptions::file(choices, 60);
        let seed = choices.below(1 << 20) as u64;
        let source = description(choices);
        let Ok(library) = import(&source).map(Library::alone) else {
            return;
        };
        let Ok(parser) = Parser::new(&library, Engine::Reference) else {
            return;
        };
        let mut tally = Tally::default();
        file(&parser, "drawn", &input, seed, 6, &mut tally);
        assert!(
            tally.wrong.is_empty(),
            "{:?}\n{input:?}\n{source}",
            tally.wrong
        );
        // Its values make it again, to the last byte with what they do not
        // say, or it is told why not.
        let mut again = made::Tally::default();
        // Code makes some of them too: the same, with their numbers or without.
        let compiled =
            (choices.below(4) == 0).then(|| Parser::new(&library, Engine::Compiled).unwrap());
        let other = compiled.as_ref().unwrap_or(&parser);
        made::file([&parser, other], "drawn", &input, &mut again);
        assert_eq!(again.other, [""; 0], "{input:?}\n{source}");
        if compiled.is_some() {
            assert_eq!(again.gave_up.len(), 0, "{:?}\n{source}", again.gave_up);
            by_code.set(by_code.get() + again.made.iter().map(|[_, code]| code).sum::<usize>());
        }
        let not = &again.not_whole;
        assert!(
            !not.contains_key(made::OTHER),
            "{not:?}\n{input:?}\n{source}"
        );
        whole.set(whole.get() + again.whole);
        let [files, written] = all.get();
        all.set([files + tally.files, written + tally.written]);
    });
    // Enough of them were read, and written.
    let [files, written] = all.get();
    assert!(files > 200 && written > 400, "{files} {written}");
    assert!(whole.get() * 100 >= files * 95, "{} {files}", whole.get());
    assert!(by_code.get() > 150, "{}", by_code.get());
}

/// Something of a file whose sizes, counts and positions are said by others.
#[derive(Clone, Debug)]
enum Part {
    /// A text, and how its size is said.
    Text(usize, String),
    /// One that ends at a zero.
    Ended(String),
    /// So many numbers.
    Numbers(Vec<u8>),
    /// Others in bytes of their own, and how these are encoded. The first
    /// text has its size in what holds it.
    Held(usize, String, Vec<Part>),
}

/// How a size is said by a field `n`: its type, the expression, and the
/// bytes of the field for a size.
type Way = (&'static str, &'static str, fn(usize) -> Vec<u8>);
const WAYS: [Way; 14] = [
    ("type: u1", "n", |size| vec![size as u8]),
    ("type: u2", "n - 3", |size| {
        (size as u16 + 3).to_be_bytes().into()
    }),
    ("type: u1", "250 - n", |size| vec![250 - size as u8]),
    ("type: u1", "n ^ 5", |size| vec![size as u8 ^ 5]),
    ("type: s1", "-n", |size| vec![(size as u8).wrapping_neg()]),
    ("type: u2le", "'true ? n : 1'", |size| {
        (size as u16).to_le_bytes().into()
    }),
    ("type: str, size: 4", "n.to_i(16)", |size| {
        format!("{size:04x}").into()
    }),
    ("type: pair", "n.high << 8 | n.low", |size| {
        (size as u16).to_be_bytes().into()
    }),
    ("type: pair", "n.both - 1", |size| {
        (size as u16 + 1).to_be_bytes().into()
    }),
    // Of several numbers, the least.
    ("type: u1", "n / 3", |size| vec![3 * size as u8]),
    ("type: u1", "n >> 2", |size| vec![4 * size as u8]),
    ("type: u2", "(n + 7) / 8", |size| {
        (8 * size as u16).saturating_sub(7).to_be_bytes().into()
    }),
    ("type: pair", "(n.both + 1) / 2", |size| {
        (2 * size as u16).saturating_sub(1).to_be_bytes().into()
    }),
    ("type: u1", "n & 0x1f", |size| vec![size as u8]),
];

const ENCODED: [&str; 4] = [
    "",
    "process: 'xor([1, 2, 255])', ",
    "process: ror(3), ",
    "process: zlib, ",
];

fn encoded(how: usize, bytes: Vec<u8>) -> Vec<u8> {
    match how {
        0 => bytes,
        1 => bytes
            .iter()
            .zip([1, 2, 255].iter().cycle())
            .map(|(byte, key)| byte ^ key)
            .collect(),
        2 => bytes.iter().map(|byte| byte.rotate_left(3)).collect(),
        _ => {
            let mut out = Vec::new();
            let settings = Settings {
                effort: Some(9),
                ..Settings::default()
            };
            trame_codec::encode(Codec::Zlib, &bytes, &settings, &mut out).unwrap();
            out
        }
    }
}

/// Letters that no number in digits is made of.
fn letters(choices: &mut Choices) -> String {
    let long = choices.below(20);
    (0..long)
        .map(|_| char::from(b'g' + choices.below(20) as u8))
        .collect()
}

fn parts(choices: &mut Choices, deep: usize) -> Vec<Part> {
    let part = |choices: &mut Choices| match choices.below(if deep > 0 { 5 } else { 3 }) {
        0 => Part::Text(choices.below(WAYS.len()), letters(choices)),
        1 => Part::Ended(letters(choices)),
        2 => Part::Numbers(choices.bytes(5)),
        _ => Part::Held(
            choices.below(ENCODED.len()),
            letters(choices),
            parts(choices, deep - 1),
        ),
    };
    (0..=choices.below(4)).map(|_| part(choices)).collect()
}

/// The fields of these parts, the types that they are of, and their bytes.
/// `at` is the path of what holds them.
fn made(parts: &[Part], at: &str, types: &mut Vec<String>) -> (String, Vec<u8>) {
    let (mut seq, mut bytes) = (String::new(), Vec::new());
    for (index, part) in parts.iter().enumerate() {
        let mut then = |id: &str, keys: &str| seq += &format!("{{id: {id}{index}, {keys}}}, ");
        match part {
            Part::Text(way, text) => {
                let (keys, expr, said) = &WAYS[*way];
                then("n", keys);
                let expr = expr.replace("n", &format!("n{index}"));
                then("t", &format!("type: str, size: {expr}"));
                bytes.extend(said(text.len()));
                bytes.extend(text.bytes());
            }
            Part::Ended(text) => {
                then("t", "type: strz");
                bytes.extend(text.bytes());
                bytes.push(0);
            }
            Part::Numbers(all) => {
                then("n", "type: u1");
                then(
                    "a",
                    &format!("type: u1, repeat: expr, repeat-expr: n{index}"),
                );
                bytes.push(all.len() as u8);
                bytes.extend(all);
            }
            Part::Held(how, first, parts) => {
                let name = format!("{at}_{index}");
                let (inside, held) = made(parts, &name, types);
                let first_of = format!("{{id: f, type: str, size: _parent.f{index}}}");
                types.push(format!("{name}: {{seq: [{first_of}, {inside}]}}"));
                then("f", "type: u1");
                then("n", "type: u4");
                then(
                    "h",
                    &format!("size: n{index}, {}type: {name}", ENCODED[*how]),
                );
                bytes.push(first.len() as u8);
                let held = encoded(*how, [first.as_bytes(), &held].concat());
                bytes.extend((held.len() as u32).to_be_bytes());
                bytes.extend(held);
            }
        }
    }
    (seq, bytes)
}

/// A description of these parts and a file of it: a position first, that of
/// the last byte.
fn whole(parts: &[Part]) -> (String, Vec<u8>) {
    let mut types = vec![
        "pair: {seq: [{id: high, type: u1}, {id: low, type: u1}], instances: {both: {value: high * 256 + low}}}"
            .to_string(),
    ];
    let (seq, held) = made(parts, "p", &mut types);
    let source = format!(
        "{{meta: {{id: t, endian: be, encoding: ASCII}}, seq: [{{id: ofs, type: u2}}, {seq}], \
         instances: {{last: {{pos: ofs, type: u1}}}}, types: {{{}}}}}",
        types.join(", ")
    );
    let mut bytes = (held.len() as u16 + 2).to_be_bytes().to_vec();
    bytes.extend(held);
    bytes.push(0xa5);
    (source, bytes)
}

/// Gives another value to what is drawn among these parts, and says what
/// that is as changes of a file.
fn change(choices: &mut Choices, parts: &mut [Part], at: &str, to: &mut Vec<(String, String)>) {
    for (index, part) in parts.iter_mut().enumerate() {
        let other = choices.one_in(3).then(|| letters(choices));
        match (part, other) {
            (Part::Text(_, text) | Part::Ended(text), Some(other)) => {
                to.push((format!("{at}t{index}"), other.clone()));
                *text = other;
            }
            (Part::Numbers(all), Some(_)) if !all.is_empty() => {
                let (place, number) = (choices.below(all.len()), choices.byte());
                to.push((format!("{at}a{index}[{place}]"), number.to_string()));
                all[place] = number;
            }
            (Part::Held(_, first, parts), other) => {
                let at = format!("{at}h{index}.");
                if let Some(other) = other {
                    to.push((format!("{at}f"), other.clone()));
                    *first = other;
                }
                change(choices, parts, &at, to);
            }
            _ => {}
        }
    }
}

/// Takes the numbers that say a size, a count or a position out of values.
fn unsaid(data: &mut serde_json::Value) {
    if let Some(items) = data.as_object_mut() {
        let is_said = |name: &str| name.starts_with(['n', 'f', 'o']);
        items.retain(|name, value| !(is_said(name) && value.is_number()));
        items.values_mut().for_each(unsaid);
    }
}

/// The file is the one that is made of the new values from the start.
#[tag(drawn)]
#[test]
fn what_says_sizes_counts_and_positions_is_what_it_has_to_be() {
    let followed = Cell::new(0);
    drawn(1200, 300, |choices| {
        let mut parts = parts(choices, 3);
        let (source, before) = whole(&parts);
        let mut changes = Vec::new();
        change(choices, &mut parts, "", &mut changes);
        let (_, after) = whole(&parts);
        let library =
            Library::alone(import(&source).unwrap_or_else(|why| panic!("{why}\n{source}")));
        let parser = Parser::new(&library, Engine::Reference);
        let parser = parser.unwrap_or_else(|why| panic!("{why}\n{source}"));
        let asked: Vec<(&str, &str)> = changes
            .iter()
            .map(|(path, to)| (&path[..], &to[..]))
            .collect();
        let written = parser.write(&before, &asked);
        let written =
            written.unwrap_or_else(|why| panic!("{why}\n{asked:?}\n{before:?}\n{source}"));
        assert_eq!(written.bytes, after, "{asked:?}\n{before:?}\n{source}");

        // The same file is made of what it holds, without its sizes.
        let data = parser.data(&after).unwrap().unwrap().json;
        let mut data = serde_json::from_str(&data).unwrap();
        unsaid(&mut data);
        let values = given::values(&data.to_string()).unwrap().values;
        let made = parser.make(&values);
        let made = made.unwrap_or_else(|why| panic!("{why}\n{data}\n{after:?}\n{source}"));
        // No other bytes of what is compressed are told apart.
        if !source.contains("zlib") {
            assert_eq!(made.bytes, after, "{data}\n{source}");
        }
        let again = parser.data(&made.bytes).unwrap().unwrap().json;
        let mut again = serde_json::from_str(&again).unwrap();
        unsaid(&mut again);
        assert_eq!(again, data, "{source}");
        followed.set(followed.get() + usize::from(!written.followed.is_empty()));
    });
    assert!(followed.get() > 300, "{}", followed.get());
}
