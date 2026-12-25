//! What holds of any description, on descriptions that are drawn: it is
//! stored and read back the same, it is lowered the same however it is
//! written, and what is wrong in it is refused by a name.

use std::cell::Cell;

use trame_core::model::store::{ErrorKind, parse, to_bytes};
use trame_ksy::import::import;
use trame_testing::descriptions::description;
use trame_testing::drawn::drawn;
use trame_testing::lowering::{library, made};
use trame_testing::tag;

#[tag(drawn)]
#[test]
fn what_a_description_gives_is_stored_and_read_back_the_same() {
    drawn(400, 96, |c| {
        let place = c.below(60_000);
        let source = description(c);
        let library = library(&source);
        let bytes = to_bytes(&library);
        let back = parse(&bytes).unwrap_or_else(|error| panic!("{error}\n{source}"));
        assert_eq!(back, library, "{source}");
        assert_eq!(back.hash(), library.hash(), "{source}");
        assert_eq!(to_bytes(&back), bytes, "{source}");
        // Cut anywhere, it is refused there.
        let cut = place % bytes.len();
        let error = parse(&bytes[..cut]).expect_err("a part of it");
        assert!(
            matches!(error.kind, ErrorKind::Truncated | ErrorKind::Length(_)),
            "{cut}: {error}"
        );
        assert!(error.at <= cut, "{cut}: {error}");
    });
}

/// The same description, written otherwise: what fields inherit is said by
/// each of them, and each expression is between parentheses.
fn otherwise(source: &str) -> String {
    let first = match source.contains("bit-endian: le") {
        true => "le",
        false => "be",
    };
    let inherited = format!("endian: le, bit-endian: {first}, encoding: ASCII");
    let mut keys = source.replacen(&inherited, "encoding: ASCII", 1);
    keys = keys.replace("type: str,", "type: str, encoding: ASCII,");
    let types = ["u2", "s2", "u4", "s4", "u8", "s8", "f4", "f8"].map(|ty| (ty.to_string(), "le"));
    let bits = (1..=64).map(|bits| (format!("b{bits}"), first));
    for (ty, order) in types.into_iter().chain(bits) {
        for end in [",", "}"] {
            keys = keys.replace(&format!(": {ty}{end}"), &format!(": {ty}{order}{end}"));
        }
    }
    let parts = keys.split('\'').enumerate();
    let parts = parts.map(|(at, part)| {
        // A type or a process that is handed values is a name, and these.
        let handed = ["tv", "xor(", "rol(", "ror("];
        if at % 2 == 1 && !handed.iter().any(|name| part.starts_with(name)) {
            format!("( {part})")
        } else {
            part.to_string()
        }
    });
    parts.collect::<Vec<_>>().join("'")
}

#[tag(drawn)]
#[test]
fn a_description_means_the_same_however_it_is_written() {
    let planned = Cell::new(0);
    drawn(400, 96, |c| {
        let source = description(c);
        let said = otherwise(&source);
        let (one, other) = (library(&source), library(&said));
        assert_eq!(one.hash(), other.hash(), "{source}\n{said}");
        let (one, other) = (made(&one), made(&other));
        planned.set(planned.get() + usize::from(one.is_ok()));
        assert_eq!(format!("{one:?}"), format!("{other:?}"), "{source}\n{said}");
    });
    assert!(planned.get() > 300, "{} planned", planned.get());
}

/// What is written in place of a name or of a number, and of what is
/// between them.
const WORDS: &[&str] = &[
    "nowhere",
    "_parent",
    "_root",
    "_io",
    "_",
    "1.5",
    "-1",
    "[1, 2]",
    "[]",
    "\"a\"",
    "true",
    "v1",
    "v2",
    "sizeof<t>",
    "f4",
    "str",
];
const SIGNS: &[&str] = &[
    "", "{}", "}", "'", ".pos", ".first", "(", " + ", "\n", "  ", ": ",
];

#[tag(drawn)]
#[test]
fn what_is_wrong_in_a_description_is_refused_by_a_name() {
    // A name is a category, then a construct: `type/not found`.
    let named = |name: &str| {
        let (category, construct) = name.split_once('/').unwrap_or_default();
        !category.is_empty() && !category.contains(':') && !construct.is_empty()
    };
    let seen = [const { Cell::new(0) }; 3];
    drawn(1500, 96, |c| {
        // What is wrong is drawn first, while there is something to draw from.
        let (expression, place) = (c.one_in(2), c.below(60_000));
        let (sign, word) = (c.pick(SIGNS), c.pick(WORDS));
        let source = description(c);
        // One word, or what is between two, is another: anywhere, or in an
        // expression, which is between quotes.
        let mut starts: Vec<(usize, bool)> = Vec::new();
        let (mut last, mut quoted) = (' ', false);
        for (at, char) in source.char_indices() {
            if !(char.is_alphanumeric() && last.is_alphanumeric()) {
                starts.push((at, quoted && char != '\''));
            }
            quoted ^= char == '\'';
            last = char;
        }
        if expression && starts.iter().any(|(_, quoted)| *quoted) {
            starts.retain(|(_, quoted)| *quoted);
        }
        let (start, _) = starts[place % starts.len()];
        let rest = &source[start..];
        let end = rest
            .find(|char: char| !char.is_alphanumeric())
            .unwrap_or(rest.len());
        let (end, other) = if end == 0 { (1, sign) } else { (end, word) };
        let wrong = [&source[..start], other, &rest[end..]].concat();
        let which = match import(&wrong) {
            Err(error) => {
                assert!(named(&error.construct), "{error}\n{wrong}");
                eprintln!("ERR {error}");
                0
            }
            Ok(_) => match made(&library(&wrong)) {
                Ok(_) => 1,
                Err(refused) => {
                    assert!(!refused.is_empty(), "{wrong}");
                    for one in refused {
                        let (_, name) = one.split_once(": ").unwrap_or(("", &one));
                        assert!(named(name), "{one}\n{wrong}");
                    }
                    2
                }
            },
        };
        seen[which].set(seen[which].get() + 1);
    });
    assert!(seen.iter().all(|seen| seen.get() > 60), "{seen:?}");
}
