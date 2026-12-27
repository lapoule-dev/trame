//! The values that a file is made from, as text: JSON as `trame parse`
//! prints it, or YAML, which has all of it.

use std::fmt::Write;

use trame_core::contents::quoted;
use trame_core::hash::Hash;
use trame_core::write::{Comes, DEEPEST, Gap, Left, Piece, Put, Rest, Run};
use trame_ksy::yaml::{self, Yaml};

mod json;

/// The name under which what no value says of a structure stands beside its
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
    let mut values = match json::values(text) {
        Some(values) => values,
        None => by_yaml(text)?,
    };
    let mut rest = Rest {
        long: None,
        encoded: Vec::new(),
        left: Left::default(),
        other: None,
    };
    let mut is_given = false;
    if let Put::Map(items) = &mut values
        && let Some(at) = items.iter().position(|(name, _)| name == REST)
    {
        let said = said(items, at, Some(&mut rest));
        rest.left = said.ok_or(format!("{REST}: not as parse prints it"))?;
        is_given = true;
    }
    let mut left = std::mem::take(&mut rest.left);
    beside(&mut values, &mut left);
    rest.left = left;
    is_given |= !rest.left.is_empty();
    let rest = is_given.then_some(rest);
    Ok(Given { values, rest })
}

/// One value that comes in a file, with what no value says of it when it is
/// there under [`REST`].
pub fn comes(text: &str) -> Result<Comes, String> {
    let held = yaml::load_to(text, DEEPEST).map_err(|error| format!("not JSON: {error}"))?;
    let mut held = Put::List(vec![value(&held)?].into());
    let mut left = Left::default();
    beside(&mut held, &mut left);
    let Put::List(mut all) = held else {
        return Err("no value".into());
    };
    let is = all.pop().unwrap_or_default();
    if is == Put::Null {
        return Err("a value is asked for, and null is none".into());
    }
    let left = left.inside.remove(&0).unwrap_or_default();
    Ok(Comes { is, left })
}

/// Takes what no value says out of the structures that a value holds.
fn beside(value: &mut Put, left: &mut Left) {
    let of = |index: usize, one: &mut Put, left: &mut Left| {
        let mut own = Left::default();
        if let Put::Map(items) = one
            && let Some(at) = items.iter().position(|(name, _)| name == REST)
            && let Some(said) = said(items, at, None)
        {
            own = said;
        }
        // How it is spelled is said by what holds it, and so is what it
        // should be.
        let old = left.inside.remove(&index).unwrap_or_default();
        (own.spelled, own.unheld) = (old.spelled, old.unheld);
        old.inside.into_iter().for_each(|(at, one)| {
            own.inside.entry(at).or_insert(one);
        });
        beside(one, &mut own);
        if !own.is_empty() {
            left.inside.insert(index, own);
        }
    };
    match value {
        // What no value says of a number is said by what holds it.
        Put::List(items) if items.is_numbers() => {}
        Put::List(items) => {
            let all = items.iter_mut().enumerate();
            all.for_each(|(index, one)| of(index, one, left));
        }
        Put::Map(items) => {
            let all = items.iter_mut().enumerate();
            all.for_each(|(index, (_, one))| of(index, one, left));
        }
        _ => {}
    }
}

/// It nests no deeper than what reads the text lets it
/// ([`DEEPEST`]).
/// The values of a text that may be YAML, or why it has none.
fn by_yaml(text: &str) -> Result<Put, String> {
    value(&yaml::load_to(text, DEEPEST).map_err(|error| error.to_string())?)
}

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

/// The values of a file, as JSON, with what they do not say of it: each
/// structure has its own, under [`REST`]. Nothing when they are not a
/// structure, or have something of that name.
pub fn whole(json: &str, rest: &Rest) -> Option<String> {
    let mut beside = Beside {
        json,
        at: 0,
        out: String::with_capacity(json.len() + json.len() / 8),
        is_there: false,
    };
    if !json.starts_with('{') {
        return None;
    }
    beside.value(Some(&rest.left), Some(rest));
    (!beside.is_there).then_some(beside.out)
}

/// Copies the values of a file, as they are printed, and puts beside them
/// what they do not say.
struct Beside<'j> {
    json: &'j str,
    at: usize,
    out: String,
    /// Whether the first structure has something of the name already.
    is_there: bool,
}

impl<'j> Beside<'j> {
    fn next(&self) -> u8 {
        self.json.as_bytes()[self.at]
    }

    /// Copies up to a place, and says what.
    fn to(&mut self, end: usize) -> &'j str {
        let json = self.json;
        let copied = &json[self.at..end];
        self.out.push_str(copied);
        self.at = end;
        copied
    }

    /// Where the string that starts here ends.
    fn string(&self) -> usize {
        let bytes = self.json.as_bytes();
        let mut at = self.at + 1;
        while bytes[at] != b'"' {
            at += 1 + usize::from(bytes[at] == b'\\');
        }
        at + 1
    }

    /// Copies a value of which there is nothing to say.
    fn copy(&mut self) {
        let (start, bytes) = (self.at, self.json.as_bytes());
        let mut deep = 0;
        while let Some(byte) = bytes.get(self.at) {
            match byte {
                b'"' => {
                    self.at = self.string();
                    continue;
                }
                b'{' | b'[' => deep += 1,
                b',' if deep == 0 => break,
                b'}' | b']' if deep == 0 => break,
                b'}' | b']' => deep -= 1,
                _ => {}
            }
            self.at += 1;
        }
        let end = std::mem::replace(&mut self.at, start);
        self.to(end);
    }

    fn value(&mut self, left: Option<&Left>, root: Option<&Rest>) {
        let Some(left) = left else {
            return self.copy();
        };
        let is_map = match self.next() {
            b'{' => true,
            b'[' => false,
            _ => return self.copy(),
        };
        self.to(self.at + 1);
        let (mut index, mut written, mut unheld) = (0, Vec::new(), Vec::new());
        while !matches!(self.next(), b'}' | b']') {
            if index > 0 {
                self.to(self.at + 1);
            }
            let mut name = "";
            if is_map {
                let key = self.to(self.string());
                name = &key[1..key.len() - 1];
                self.is_there |= root.is_some() && name == REST;
                self.to(self.at + 1);
            }
            let inside = left.inside.get(&index);
            let is_list = self.next() == b'[';
            self.value(inside, None);
            if let (true, Some(inside)) = (is_map, inside) {
                // A structure says it of its own values.
                let all = inside.inside.iter().filter(|_| is_list);
                let all = all.map(|(at, one)| (format!("[{at}]"), one));
                for (at, one) in [(String::new(), inside)].into_iter().chain(all) {
                    if let Some((is, instead)) = &one.spelled {
                        let (is, instead) = (hex(is), hex(instead));
                        written.push(format!(r#""{name}{at}":["{is}","{instead}"]"#));
                    }
                    if let Some((is, wanted)) = &one.unheld {
                        let (is, wanted) = (quoted(is), quoted(wanted));
                        unheld.push(format!(r#""{name}{at}":[{is},{wanted}]"#));
                    }
                }
            }
            index += 1;
        }
        let said = match is_map {
            true => own(left, root, &written, &unheld),
            false => String::new(),
        };
        if !said.is_empty() {
            let and = if index == 0 { "" } else { "," };
            let _ = write!(self.out, "{and}\"{REST}\":{{{said}}}");
        }
        self.to(self.at + 1);
    }
}

fn hex(bytes: &[u8]) -> String {
    let mut text = String::with_capacity(2 * bytes.len());
    for byte in bytes {
        let _ = write!(text, "{byte:02x}");
    }
    text
}

/// What no value says of a structure, or nothing when there is nothing to
/// say.
fn own(left: &Left, root: Option<&Rest>, written: &[String], unheld: &[String]) -> String {
    let mut all = Vec::new();
    if let Some(Rest { long, encoded, .. }) = root {
        all.extend(long.map(|long| format!(r#""size":{long}"#)));
        let encoded = encoded.iter();
        let encoded: Vec<String> = encoded
            .map(|(of, bytes)| format!(r#"{{"of":"{of}","bytes":"{}"}}"#, hex(bytes)))
            .collect();
        if !encoded.is_empty() {
            all.push(format!(r#""encoded":[{}]"#, encoded.join(",")));
        }
    }
    let run = |run: &Run| match run {
        Run::Zeros(long) => long.to_string(),
        Run::Bytes(bytes) => format!(r#""{}""#, hex(bytes)),
    };
    let gap = |gap: &Gap| match &gap.0[..] {
        [one] => run(one),
        all => format!("[{}]", all.iter().map(run).collect::<Vec<_>>().join(",")),
    };
    if !left.gaps.is_empty() {
        let gaps: Vec<String> = left.gaps.iter().map(gap).collect();
        all.push(format!(r#""gaps":[{}]"#, gaps.join(",")));
    }
    if let Some(after) = &left.after {
        all.push(format!(r#""after":{}"#, gap(after)));
    }
    if !written.is_empty() {
        all.push(format!(r#""written":{{{}}}"#, written.join(",")));
    }
    if !unheld.is_empty() {
        all.push(format!(r#""unheld":{{{}}}"#, unheld.join(",")));
    }
    if let Some((of, pieces)) = root.and_then(|root| root.other.as_ref()) {
        let pieces = pieces.iter().map(|Piece { at, over, bytes }| {
            // As many as they are, unless it is said.
            let over = match *over == bytes.len() {
                true => String::new(),
                false => format!(r#""over":{over},"#),
            };
            format!(r#"{{"at":{at},{over}"bytes":"{}"}}"#, hex(bytes))
        });
        let pieces: Vec<String> = pieces.collect();
        all.push(format!(r#""of":"{of}","bytes":[{}]"#, pieces.join(",")));
    }
    all.join(",")
}

fn text(value: &Put) -> Option<&str> {
    match value {
        Put::Said(text) | Put::Word(text) => Some(text),
        _ => None,
    }
}

fn number(value: &Put) -> Option<usize> {
    text(value)?.parse().ok()
}

fn bytes(value: &Put) -> Option<Vec<u8>> {
    let digits = text(value)?.as_bytes().chunks(2);
    let byte = |two: &[u8]| {
        let digit = |one: u8| char::from(one).to_digit(16);
        match two {
            [high, low] => Some((digit(*high)? << 4 | digit(*low)?) as u8),
            _ => None,
        }
    };
    digits.map(byte).collect()
}

fn list(value: &Put) -> Option<&[Put]> {
    match value {
        Put::List(items) => Some(items),
        _ => None,
    }
}

fn part<'p>(value: &'p Put, name: &str) -> Option<&'p Put> {
    match value {
        Put::Map(items) => items
            .iter()
            .find(|(one, _)| one == name)
            .map(|(_, one)| one),
        _ => None,
    }
}

fn hash(value: &Put) -> Option<Hash> {
    Some(Hash::from_bytes(bytes(value)?.try_into().ok()?))
}

/// Bytes, how many zeros they are, or a list of these. What is quoted is
/// bytes: `"10"` is one byte, and `10` is ten zeros.
fn gap(value: &Put) -> Option<Gap> {
    let run = |value: &Put| match value {
        Put::Word(_) => Some(Run::Zeros(number(value)?)),
        value => Some(Run::Bytes(bytes(value)?)),
    };
    let all = match list(value) {
        Some(all) => all.iter().map(run).collect::<Option<_>>()?,
        None => vec![run(value)?],
    };
    Some(Gap(all))
}

/// Reads what [`own`] wrote, which is at a place among the fields of a
/// structure, and takes it from there. It stays there when it is not that.
fn said(items: &mut Vec<(String, Put)>, at: usize, root: Option<&mut Rest>) -> Option<Left> {
    let Put::Map(parts) = &items[at].1 else {
        return None;
    };
    let mut of = Rest {
        long: None,
        encoded: Vec::new(),
        left: Left::default(),
        other: None,
    };
    let mut left = Left::default();
    let place = |name: &str| {
        let found = items.iter().position(|(one, _)| one == name)?;
        Some(found - usize::from(found > at))
    };
    for (part_of, value) in parts {
        match part_of.as_str() {
            "gaps" => left.gaps = list(value)?.iter().map(gap).collect::<Option<_>>()?,
            "after" => left.after = Some(gap(value)?),
            "written" | "unheld" => {
                let Put::Map(all) = value else {
                    return None;
                };
                for (name, ways) in all {
                    let [is, instead] = list(ways)? else {
                        return None;
                    };
                    let of_list = name.strip_suffix(']');
                    let of_list = of_list.and_then(|name| name.rsplit_once('['));
                    let (name, index) = match of_list {
                        Some((name, index)) => (name, Some(index.parse().ok()?)),
                        None => (name.as_str(), None),
                    };
                    let steps: Vec<usize> = match place(name) {
                        Some(place) => [place].into_iter().chain(index).collect(),
                        // What is not given any more is worked out anew.
                        None if part_of == "unheld" => continue,
                        None => return None,
                    };
                    let of = left.at(&steps);
                    match part_of.as_str() {
                        "written" => of.spelled = Some((bytes(is)?, bytes(instead)?)),
                        _ => of.unheld = Some((text(is)?.into(), text(instead)?.into())),
                    }
                }
            }
            _ if root.is_none() => return None,
            "size" => of.long = Some(number(value)?),
            "encoded" => {
                let one = |one: &Put| Some((hash(part(one, "of")?)?, bytes(part(one, "bytes")?)?));
                of.encoded = list(value)?.iter().map(one).collect::<Option<_>>()?;
            }
            "of" => {
                let pieces = list(part(&items[at].1, "bytes")?)?.iter().map(|one| {
                    let bytes = bytes(part(one, "bytes")?)?;
                    let over = match part(one, "over") {
                        Some(over) => number(over)?,
                        None => bytes.len(),
                    };
                    let at = number(part(one, "at")?)?;
                    Some(Piece { at, over, bytes })
                });
                of.other = Some((hash(value)?, pieces.collect::<Option<_>>()?));
            }
            "bytes" if part(&items[at].1, "of").is_some() => {}
            _ => return None,
        }
    }
    items.remove(at);
    if let Some(root) = root {
        *root = of;
    }
    Some(left)
}
