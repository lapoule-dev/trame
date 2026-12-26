//! The values that a file is made from, as text: JSON as `trame parse`
//! prints it, or YAML, which has all of it.

use std::fmt::Write;

use trame_core::hash::Hash;
use trame_core::write::{DEEPEST, Piece, Put, Rest};
use trame_ksy::yaml::{self, Yaml};

/// The name under which what no value says of a file stands beside its
/// values. No field has it: none starts with an underscore, but for those
/// that have no name.
pub const REST: &str = "_rest";

/// What a text gives to make a file.
#[derive(Clone, Debug, PartialEq)]
pub struct Given {
    pub values: Put,
    pub rest: Option<Rest>,
}

/// The values that a text holds. What a number, a name or bytes are written
/// as is left as it is: the field that takes it says what it reads.
pub fn values(text: &str) -> Result<Given, String> {
    let held = yaml::load_to(text, DEEPEST).map_err(|error| error.to_string())?;
    let mut values = value(&held)?;
    let mut rest = None;
    if let Put::Map(items) = &mut values
        && let Some(at) = items.iter().position(|(name, _)| name == REST)
    {
        rest = Some(said(&items.remove(at).1).ok_or(format!("{REST}: not as parse prints it"))?);
    }
    Ok(Given { values, rest })
}

/// It nests no deeper than what reads the text lets it
/// ([`DEEPEST`]).
fn value(held: &Yaml) -> Result<Put, String> {
    Ok(match held {
        Yaml::Seq(items) => Put::List(items.iter().map(value).collect::<Result<_, _>>()?),
        Yaml::Map(items) => {
            let named = |(name, one): &(Yaml, Yaml)| {
                let name = name
                    .text()
                    .ok_or("a name is asked for, and not what holds others")?;
                Ok((name.to_string(), value(one)?))
            };
            Put::Map(items.iter().map(named).collect::<Result<_, String>>()?)
        }
        Yaml::Scalar(one) => match one.plain && matches!(&one.text[..], "" | "null" | "~") {
            true => Put::Null,
            false if one.plain => Put::Word(one.text.clone()),
            false => Put::Said(one.text.clone()),
        },
    })
}

/// What no value says of a file, as JSON.
pub fn rest(rest: &Rest) -> String {
    let hex = |bytes: &[u8]| {
        let mut text = String::with_capacity(2 * bytes.len());
        for byte in bytes {
            let _ = write!(text, "{byte:02x}");
        }
        text
    };
    let encoded = rest.encoded.iter();
    let encoded: Vec<String> = encoded
        .map(|(of, bytes)| format!(r#"{{"of":"{of}","bytes":"{}"}}"#, hex(bytes)))
        .collect();
    let bytes = rest.bytes.iter().map(|Piece { at, over, bytes }| {
        // As many as they are, unless it is said.
        let over = match *over == bytes.len() {
            true => String::new(),
            false => format!(r#""over":{over},"#),
        };
        format!(r#"{{"at":{at},{over}"bytes":"{}"}}"#, hex(bytes))
    });
    let bytes: Vec<String> = bytes.collect();
    format!(
        r#"{{"of":"{}","size":{},"encoded":[{}],"bytes":[{}]}}"#,
        rest.of,
        rest.long,
        encoded.join(","),
        bytes.join(",")
    )
}

/// What [`rest`] wrote.
fn said(value: &Put) -> Option<Rest> {
    let part = |value: &Put, name: &str| match value {
        Put::Map(items) => {
            let found = items.iter().find(|(one, _)| one == name);
            found.map(|(_, value)| value.clone())
        }
        _ => None,
    };
    let text = |value: &Put, name| match part(value, name)? {
        Put::Said(text) | Put::Word(text) => Some(text),
        _ => None,
    };
    let bytes = |value: &Put, name| {
        let text = text(value, name)?;
        let digits = text.as_bytes().chunks(2);
        let byte = |two: &[u8]| {
            let digit = |one: u8| char::from(one).to_digit(16);
            match two {
                [high, low] => Some((digit(*high)? << 4 | digit(*low)?) as u8),
                _ => None,
            }
        };
        digits.map(byte).collect::<Option<Vec<u8>>>()
    };
    let hash = |value: &Put| Some(Hash::from_bytes(bytes(value, "of")?.try_into().ok()?));
    let number = |value: &Put, name| text(value, name)?.parse::<usize>().ok();
    let list = |name| match part(value, name)? {
        Put::List(items) => Some(items),
        _ => None,
    };
    let encoded = list("encoded")?;
    let encoded = encoded
        .iter()
        .map(|one| Some((hash(one)?, bytes(one, "bytes")?)));
    let changed = list("bytes")?;
    let changed = changed.iter().map(|one| {
        let bytes = bytes(one, "bytes")?;
        let over = match part(one, "over") {
            Some(_) => number(one, "over")?,
            None => bytes.len(),
        };
        let at = number(one, "at")?;
        Some(Piece { at, over, bytes })
    });
    Some(Rest {
        of: hash(value)?,
        long: number(value, "size")?,
        encoded: encoded.collect::<Option<_>>()?,
        bytes: changed.collect::<Option<_>>()?,
    })
}
