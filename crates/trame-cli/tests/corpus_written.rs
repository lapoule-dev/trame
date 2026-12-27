//! What is written back of descriptions and files drawn at random: a file
//! with no change is what it was, and with one only what follows from it is
//! another. The files of the corpus are held to the same by `corpus write`.

use std::cell::Cell;

use trame_cli::corpus::made;
use trame_cli::corpus::swapped;
use trame_cli::corpus::written::{Tally, file};
use trame_cli::{Comes, Edit, Engine, Parser, given};
use trame_codec::{Codec, Settings};
use trame_core::model::Library;
use trame_ksy::import::import;
use trame_testing::descriptions::{self, description};
use trame_testing::drawn::{Choices, drawn};
use trame_testing::tag;

/// What was done of the files that were drawn: how many were read, and how
/// many times one was written with other values, with others in the place of
/// some, whole from its values, and by code.
#[derive(Clone, Copy, Debug, Default)]
struct Done {
    files: usize,
    written: usize,
    swapped: usize,
    whole: usize,
    by_code: usize,
}

#[tag(drawn)]
#[test]
fn a_file_that_is_written_is_what_was_asked_and_nothing_else() {
    let done = is_what_was_asked(1500, &|_| true, |choices| {
        let input = descriptions::file(choices, 60);
        let seed = choices.below(1 << 20) as u64;
        let source = description(choices);
        let library = import(&source).ok().map(Library::alone);
        (input, source, library, seed)
    });
    // Enough of them were read, and written.
    assert!(done.files > 200 && done.written > 400, "{done:?}");
    assert!(done.swapped > 60, "{done:?}");
    assert!(done.whole * 100 >= done.files * 95, "{done:?}");
    assert!(done.by_code > 150, "{done:?}");
}

/// The same with fields under layers, and instances that join the bytes of
/// elements, before the others, and with structures that are composites.
#[tag(drawn)]
#[test]
fn a_file_with_layers_is_written_as_was_asked_and_nothing_else() {
    let (with, composed) = (Cell::new(0), Cell::new(0));
    // An element that nothing ends but the end of the file is given an end
    // when it is put there again, a byte that nobody asked for: this is not
    // of layers, and these descriptions are not held to it.
    let is_swapped = |source: &str| !source.contains("eos-error: false");
    let done = is_what_was_asked(1000, &is_swapped, |choices| {
        let drawn = descriptions::layered(choices, 60);
        let seed = choices.below(1 << 20) as u64;
        with.set(with.get() + usize::from(drawn.source.contains("-layers: ")));
        composed.set(composed.get() + usize::from(drawn.composites > 0));
        (drawn.input, drawn.source, drawn.library, seed)
    });
    assert!(with.get() > 450, "{}", with.get());
    assert!(composed.get() > 100, "{}", composed.get());
    assert!(done.files > 200 && done.written > 800, "{done:?}");
    assert!(done.swapped > 100, "{done:?}");
    assert!(done.whole * 100 >= done.files * 95, "{done:?}");
    assert!(done.by_code > 200, "{done:?}");
}

/// Draws files, each with a description that reads it or not and a seed for
/// what is changed in it, and holds what is written of each: with others in
/// the place of some of its elements when the description `is_swapped`.
fn is_what_was_asked(
    cases: u32,
    is_swapped: &dyn Fn(&str) -> bool,
    draw: impl Fn(&mut Choices) -> (Vec<u8>, String, Option<Library>, u64),
) -> Done {
    let all = Cell::new(Done::default());
    drawn(cases, 900, |choices| {
        let (input, source, library, seed) = draw(choices);
        let Some(library) = library else {
            return;
        };
        let Ok(parser) = Parser::new(&library, Engine::Reference) else {
            return;
        };
        let (mut tally, mut swaps) = (Tally::default(), Tally::default());
        file(&parser, "drawn", &input, seed, 6, &mut tally);
        if is_swapped(&source) {
            swapped::file(&parser, "drawn", &input, seed, 6, &mut swaps);
        }
        tally.wrong.append(&mut swaps.wrong);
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
        let mut done = all.get();
        if compiled.is_some() {
            assert_eq!(again.gave_up.len(), 0, "{:?}\n{source}", again.gave_up);
            done.by_code += again.made.iter().map(|[_, code]| code).sum::<usize>();
        }
        let not = &again.not_whole;
        assert!(
            !not.contains_key(made::OTHER),
            "{not:?}\n{input:?}\n{source}"
        );
        done.files += tally.files;
        done.written += tally.written;
        done.swapped += swaps.written;
        done.whole += again.whole;
        all.set(done);
    });
    all.get()
}

/// Something of a file whose sizes, counts and positions are said by others.
#[derive(Clone, Debug)]
enum Part {
    /// A text, and how its size is said.
    Text(usize, String),
    /// One that ends at a zero.
    Ended(String),
    /// One whose size is said by the elements of a list together, three bits
    /// in each, and how many there are at least.
    Grown(usize, String),
    /// So many numbers.
    Numbers(Vec<u8>),
    /// So many texts, each with its size.
    List(Vec<String>),
    /// Numbers of 7 bits, each with one that says whether it is the last.
    Until(Vec<u8>),
    /// A text that ends at a zero, and that a bit says is there.
    Maybe(Option<String>),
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
    let part = |choices: &mut Choices| match choices.below(if deep > 0 { 9 } else { 7 }) {
        0 => Part::Text(choices.below(WAYS.len()), letters(choices)),
        1 => Part::Ended(letters(choices)),
        2 => Part::Numbers(choices.bytes(5)),
        3 => Part::Grown(1 + choices.below(3), letters(choices)),
        4 => Part::List((0..choices.below(4)).map(|_| letters(choices)).collect()),
        5 => Part::Until(
            (0..=choices.below(3))
                .map(|_| choices.byte() & 0x7f)
                .collect(),
        ),
        6 => Part::Maybe(choices.one_in(2).then(|| letters(choices))),
        _ => Part::Held(
            choices.below(ENCODED.len()),
            letters(choices),
            parts(choices, deep - 1),
        ),
    };
    (0..=choices.below(4)).map(|_| part(choices)).collect()
}

/// How many elements say the size of a text: no fewer than there were.
fn groups(least: usize, text: &str) -> usize {
    least.max(1 + usize::from(text.len() > 7))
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
            Part::Grown(least, text) => {
                then("n", "type: small");
                then("t", &format!("type: str, size: n{index}.v"));
                let count = groups(*least, text);
                bytes.extend((0..count).map(|nth| {
                    let more = if nth + 1 < count { 0x80 } else { 0 };
                    more | (text.len() >> (3 * nth) & 7) as u8
                }));
                bytes.extend(text.bytes());
            }
            Part::List(all) => {
                then("n", "type: u1");
                then(
                    "l",
                    &format!("type: item, repeat: expr, repeat-expr: n{index}"),
                );
                bytes.push(all.len() as u8);
                for text in all {
                    bytes.push(text.len() as u8);
                    bytes.extend(text.bytes());
                }
            }
            Part::Until(all) => {
                then("u", "type: one, repeat: until, repeat-until: _.last");
                let last = all.len() - 1;
                let marked = all.iter().enumerate();
                bytes.extend(marked.map(|(nth, one)| one | u8::from(nth == last) << 7));
            }
            Part::Maybe(text) => {
                then("b", "type: b1");
                then("r", "type: b7");
                then("t", &format!("type: strz, if: b{index}"));
                bytes.push(u8::from(text.is_some()) << 7);
                if let Some(text) = text {
                    bytes.extend(text.bytes());
                    bytes.push(0);
                }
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
        "small: {seq: [{id: g, type: group, repeat: until, repeat-until: not _.more}], \
         instances: {v: {value: 'g[0].v + (g.size > 1 ? g[1].v << 3 : 0) + (g.size > 2 ? g[2].v << 6 : 0)'}}}"
            .to_string(),
        "group: {seq: [{id: more, type: b1}, {id: r, type: b4}, {id: v, type: b3}]}".to_string(),
        "item: {seq: [{id: n, type: u1}, {id: t, type: str, size: n}]}".to_string(),
        "one: {seq: [{id: last, type: b1}, {id: v, type: b7}]}".to_string(),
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

/// What is done to a file.
#[derive(Clone, Debug)]
enum Do {
    Set(String, String),
    /// The value is JSON.
    Add(String, String),
    Remove(String),
}

/// Makes some of the elements of a list others, some go and some come: each
/// place is that of the list as it was. `set` says the path of one within an
/// element, and its text.
fn change_all<T: Clone>(
    choices: &mut Choices,
    (all, least): (&mut Vec<T>, usize),
    (list, to): (&str, &mut Vec<Do>),
    new: impl Fn(&mut Choices) -> T,
    (within, text): (&str, impl Fn(&T) -> String),
    json: impl Fn(&T) -> String,
) {
    let was = std::mem::take(all);
    let mut dones = Vec::new();
    for nth in 0..=was.len() {
        if choices.one_in(6) {
            let one = new(choices);
            let path = match nth == was.len() && choices.one_in(2) {
                true => format!("{list}[]"),
                false => format!("{list}[{nth}]"),
            };
            dones.push(Do::Add(path, json(&one)));
            all.push(one);
        }
        let Some(one) = was.get(nth) else {
            break;
        };
        // What is left is enough, whatever comes after.
        let can_go = all.len() + was.len() - nth > least;
        if can_go && choices.one_in(6) {
            // From the end too.
            dones.push(Do::Remove(match choices.one_in(2) {
                true => format!("{list}[{nth}]"),
                false => format!("{list}[-{}]", was.len() - nth),
            }));
            continue;
        }
        all.push(match choices.one_in(4) {
            true => {
                let one = new(choices);
                dones.push(Do::Set(format!("{list}[{nth}]{within}"), text(&one)));
                one
            }
            false => one.clone(),
        });
    }
    // Those that come at different places may be given in any order.
    let from = choices.below(dones.len() + 1);
    dones.rotate_left(from);
    to.extend(dones);
}

/// Changes what is drawn among these parts, and says how that is done to a
/// file.
fn change(choices: &mut Choices, parts: &mut [Part], at: &str, to: &mut Vec<Do>) {
    for (index, part) in parts.iter_mut().enumerate() {
        let quoted = |text: &String| format!("\"{text}\"");
        let other = choices.one_in(3).then(|| letters(choices));
        match (part, other) {
            (Part::Text(_, text) | Part::Ended(text), Some(other)) => {
                to.push(Do::Set(format!("{at}t{index}"), other.clone()));
                *text = other;
            }
            (Part::Grown(least, text), Some(other)) => {
                to.push(Do::Set(format!("{at}t{index}"), other.clone()));
                *least = groups(*least, text);
                *text = other;
            }
            (Part::Numbers(all), Some(_)) => {
                let list = format!("{at}a{index}");
                let number = |one: &u8| one.to_string();
                let to = (&list[..], &mut *to);
                change_all(choices, (all, 0), to, Choices::byte, ("", number), number);
            }
            (Part::List(all), Some(_)) => {
                let list = format!("{at}l{index}");
                let json = |one: &String| format!("{{\"t\":\"{one}\"}}");
                let to = (&list[..], &mut *to);
                change_all(choices, (all, 0), to, letters, (".t", String::clone), json);
            }
            (Part::Until(all), Some(_)) => {
                let list = format!("{at}u{index}");
                let new = |choices: &mut Choices| choices.byte() & 0x7f;
                let json = |one: &u8| format!("{{\"v\":{one}}}");
                let to = (&list[..], &mut *to);
                change_all(choices, (all, 1), to, new, (".v", u8::to_string), json);
            }
            (Part::Maybe(text), Some(other)) => {
                let path = format!("{at}t{index}");
                match (text.is_some(), choices.one_in(2)) {
                    (true, true) => {
                        to.push(Do::Remove(path));
                        *text = None;
                    }
                    (is_there, _) => {
                        to.push(match is_there {
                            true => Do::Set(path, other.clone()),
                            false => Do::Add(path, quoted(&other)),
                        });
                        *text = Some(other);
                    }
                }
            }
            (Part::Held(_, first, parts), other) => {
                let at = format!("{at}h{index}.");
                if let Some(other) = other {
                    to.push(Do::Set(format!("{at}f"), other.clone()));
                    *first = other;
                }
                change(choices, parts, &at, to);
            }
            _ => {}
        }
    }
}

/// Takes the numbers that say a size, a count or a position, and the bits that
/// say that something is there or is the last, out of values.
fn unsaid(data: &mut serde_json::Value) {
    if let Some(all) = data.as_array_mut() {
        all.iter_mut().for_each(unsaid);
    }
    if let Some(items) = data.as_object_mut() {
        let is_said = |name: &str| name.starts_with(['n', 'f', 'o']);
        items.retain(|name, value| !(is_said(name) && value.is_number() || value.is_boolean()));
        items.values_mut().for_each(unsaid);
    }
}

/// The file is the one that is made of the new values from the start.
#[tag(drawn)]
#[test]
fn what_says_sizes_counts_and_positions_is_what_it_has_to_be() {
    let (followed, moved) = (Cell::new(0), Cell::new(0));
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
        let values = changes.iter().map(|one| match one {
            Do::Add(_, value) => given::comes(value).unwrap(),
            _ => Comes::default(),
        });
        let values: Vec<Comes> = values.collect();
        let edits = changes.iter().zip(&values).map(|(one, value)| match one {
            Do::Set(path, to) => Edit::Set(path, to),
            Do::Add(path, _) => Edit::Add(path, value),
            Do::Remove(path) => Edit::Remove(path),
        });
        let edits: Vec<Edit> = edits.collect();
        let written = parser.edit(&before, &edits);
        let written =
            written.unwrap_or_else(|why| panic!("{why}\n{changes:?}\n{before:?}\n{source}"));
        assert_eq!(written.bytes, after, "{changes:?}\n{before:?}\n{source}");
        let moves = |one: &Do| !matches!(one, Do::Set(..));
        moved.set(moved.get() + changes.iter().filter(|one| moves(one)).count());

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
    assert!(moved.get() > 300, "{}", moved.get());
}
