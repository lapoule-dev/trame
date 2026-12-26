//! The data of a file as what expressions are evaluated over.
//!
//! The data is the JSON that a parser writes ([`trame_cli::Parser::parse`]):
//! what is judged is what trame gives whoever uses it, and it is the same
//! whichever engine ran. JSON does not say whether a string is text or
//! bytes in hexadecimal, nor of which enum a name is, nor what the type of
//! a structure computes: the model of the description does, so the two are
//! walked together, a field of the model with its member of the data.
//!
//! What was not read is worked out from the model: computed instances,
//! parameters, and which case of a choice was read. It is done by
//! [`trame_core::computed`], which is what the parser works its own data
//! out with, and by no engine: see [`Data::computed`]. Here it is asked of
//! the JSON and not of the fields that were found, and the computed
//! instances that the JSON holds are compared with it ([`Data::written`]).

use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::Arc;

use trame_core::computed::{At, Held, Known, Source, Spans, Values};
use trame_core::encoding::Encoding;
use trame_core::expr::{self, EvalError, Expr, Value};
use trame_core::found::Found;
use trame_core::model::{Library, Number, What};
use trame_core::prim::Kind;
use trame_ksy::yaml::Yaml;

/// How much stack working a value out may take: an expression of a
/// specification, over those of the description that are in progress
/// ([`trame_core::computed::DEPTH`]).
pub const STACK: usize = 16 << 20;

/// How many steps the values of one file may take: more than any file of
/// the suite needs, and few enough that a run ends.
const STEPS: u64 = 1 << 28;

type Evaluated = Result<Value, EvalError>;

fn unsupported<T>(what: impl Into<String>) -> Result<T, EvalError> {
    Err(EvalError::Unsupported(what.into()))
}

const NOT: &str = "data that is not what the description says";

/// The values of a file, worked out from its JSON.
pub struct Data<'a> {
    values: Values<'a, Json<'a>>,
}

impl<'a> Data<'a> {
    /// The data of a file read with the first description of a library:
    /// `read` is the JSON of it, `unread` what the parser leaves out.
    pub fn new(library: &'a Library, read: &'a Yaml, unread: &'a [String]) -> Data<'a> {
        let json = Json::default();
        // The first structure is the first place.
        json.place(read);
        let known = Arc::new(Known::alone(library));
        Data {
            values: Values::new(library, known, json, unread, STEPS),
        }
    }

    /// The value of an expression of a specification, over the first
    /// structure.
    pub fn eval(&self, expr: &Expr) -> Evaluated {
        self.values.eval(expr)
    }

    /// Whether the last value needed something that was not read.
    pub fn computed(&self) -> bool {
        self.values.computed()
    }

    /// A value, as an expression would write it.
    pub fn show(&self, value: &Value) -> String {
        self.values.show(value)
    }

    /// Whether a value is that of what was not read, or that has none.
    fn is_nothing(&self, value: &Value) -> bool {
        Values::<Json<'a>>::is_nothing(value)
    }

    /// Whether a value read is the one a specification expects.
    ///
    /// Two values of different kinds are not the same, but for a number and
    /// a value of an enum that has no name for it. A float that four bytes
    /// hold is compared as four bytes: the value expected is written with
    /// the digits that four bytes keep.
    pub fn agrees(&self, found: &Value, expected: &Value) -> bool {
        match (found, expected) {
            _ if self.is_nothing(found) => self.is_nothing(expected),
            (Value::Obj(found), Value::Obj(expected)) => found == expected,
            (Value::Float(x), Value::Float(y)) => {
                let narrow = |x: f64| x as f32;
                x == y || (f64::from(narrow(*x)) == *x && narrow(*x) == narrow(*y))
            }
            (Value::Enum { value, .. }, Value::Int(expected)) => {
                self.values.label(found).is_none() && value == expected
            }
            (Value::Array(found), Value::Array(expected)) => {
                let mut both = found.iter().zip(expected);
                found.len() == expected.len() && both.all(|(x, y)| self.agrees(x, y))
            }
            _ => expr::equal("==", found, expected).unwrap_or(false),
        }
    }

    /// What the JSON holds where an expression leads, when it is a way
    /// through it by names and by numbers. The first structure has it all.
    /// Such a way does not go through a structure that is a value: the JSON
    /// says where it is, and it is judged there.
    fn at(&self, way: &Expr) -> Option<&'a Yaml> {
        let first = trame_core::computed::FIRST;
        match way {
            Expr::Name(name) => self.values.source().node(first).get(name),
            Expr::Member(base, name) => match self.at(base)? {
                held if is_path(held) => None,
                held => held.get(name),
            },
            Expr::Index(base, index) => match **index {
                Expr::Int(index) => self.at(base)?.items().get(usize::try_from(index).ok()?),
                _ => None,
            },
            _ => None,
        }
    }

    /// Whether the JSON holds a value where the expression that gave it
    /// leads, written as it should be. Nothing when the expression is no
    /// way through the JSON, or leads to nothing in it.
    pub fn written(&self, way: &Expr, value: &Value) -> Option<bool> {
        Some(self.is(self.at(way)?, value))
    }

    /// Whether this JSON is a value.
    fn is(&self, json: &'a Yaml, value: &Value) -> bool {
        let text = json.text();
        let number = |json: &Yaml, number: &i128| json.text() == Some(&number.to_string());
        match value {
            Value::Int(value) => number(json, value),
            Value::Bool(value) => text == Some(&value.to_string()),
            Value::Str(value) => text == Some(value),
            Value::Bytes(value) => {
                // Text that is not text in its encoding is written as bytes.
                let bytes = json.get("bytes").and_then(Yaml::text).or(text);
                bytes.and_then(unhex).as_ref() == Some(value)
            }
            Value::Float(value) => {
                let read = text.and_then(|text| text.parse::<f64>().ok());
                read.is_some_and(|read| {
                    read == *value || read.is_nan() && value.is_nan()
                        // One that four bytes hold has the digits of four.
                        || f64::from(read as f32) == *value
                })
            }
            Value::Enum { value: of, .. } => match self.values.label(value) {
                Some(label) => {
                    json.get("name").and_then(Yaml::text) == Some(label)
                        && json.get("value").is_some_and(|value| number(value, of))
                }
                None => number(json, of),
            },
            Value::Array(items) => {
                let mut both = json.items().iter().zip(items);
                json.items().len() == items.len() && both.all(|(json, item)| self.is(json, item))
            }
            // A structure that was read, or the way to one.
            Value::Obj(_) => matches!(json, Yaml::Map(_)),
        }
    }
}

/// Whether this is how the JSON writes a structure that is a value: an
/// object that holds one string, `path`. A structure that holds nothing but
/// such a string is taken for one.
fn is_path(json: &Yaml) -> bool {
    let Yaml::Map(members) = json else {
        return false;
    };
    let way = json.get("path").and_then(Yaml::scalar);
    members.len() == 1 && way.is_some_and(|way| !way.plain)
}

/// The nodes of the JSON that were come to, each by the number it got.
#[derive(Default)]
pub struct Json<'a> {
    nodes: RefCell<Vec<&'a Yaml>>,
    /// The number of each, by its address: a member is the same structure
    /// whoever names it.
    places: RefCell<HashMap<usize, At>>,
}

impl<'a> Json<'a> {
    fn node(&self, at: At) -> &'a Yaml {
        self.nodes.borrow()[at as usize]
    }

    fn place(&self, node: &'a Yaml) -> At {
        let mut nodes = self.nodes.borrow_mut();
        let address = std::ptr::from_ref(node) as usize;
        *self.places.borrow_mut().entry(address).or_insert_with(|| {
            nodes.push(node);
            nodes.len() as At - 1
        })
    }
}

impl Source for Json<'_> {
    fn member(&self, structure: At, name: &str, _: Option<usize>) -> Result<Option<At>, EvalError> {
        Ok(self.node(structure).get(name).map(|node| self.place(node)))
    }

    fn count(&self, array: At) -> usize {
        self.node(array).items().len()
    }

    fn element(&self, array: At, index: usize) -> Option<At> {
        let element = self.node(array).items().get(index)?;
        Some(self.place(element))
    }

    /// An object may be a structure, a number with its name or text with
    /// its encoding: the description says which.
    fn held(&self, _: At) -> Option<Held> {
        None
    }

    fn value(&self, at: At, what: &What) -> Result<Option<Value>, EvalError> {
        let read = self.node(at);
        let text = read.text().unwrap_or_default();
        let bytes = |text: &str| match unhex(text) {
            Some(bytes) => Ok(Some(Value::Bytes(bytes))),
            None => unsupported(NOT),
        };
        match what {
            What::Magic(_) | What::Bytes | What::Opaque => bytes(text),
            What::Str { .. } => match read.get("encoding").and_then(Yaml::text) {
                None => Ok(Some(Value::Str(text.to_string()))),
                // An encoding whose text the data holds as text
                // ([`trame_core::json`]): the bytes are not text in it, and
                // they are what was found.
                Some(encoding) if Encoding::named(encoding).is_some() => {
                    bytes(read.get("bytes").and_then(Yaml::text).unwrap_or_default())
                }
                Some(encoding) => {
                    unsupported(format!("text in {encoding}, which trame gives as bytes"))
                }
            },
            What::Number(number) if kind(*number) == Kind::Float => {
                let size = match number {
                    Number::Exact(prim) => prim.size(),
                    Number::Default { bytes, .. } => *bytes,
                };
                let read = match size == 4 {
                    true => text.parse::<f32>().map(f64::from),
                    false => text.parse::<f64>(),
                };
                read.map(|read| Some(Value::Float(read)))
                    .or_else(|_| unsupported(NOT))
            }
            What::Number(_) | What::Bits { .. } => {
                let number = read.get("value").and_then(Yaml::text).unwrap_or(text);
                match number {
                    "true" => return Ok(Some(Value::Bool(true))),
                    "false" => return Ok(Some(Value::Bool(false))),
                    _ => {}
                }
                match number.parse::<i128>() {
                    Ok(number) => Ok(Some(Value::Int(number))),
                    Err(_) => unsupported(NOT),
                }
            }
            // The place of the structure is what is handed out.
            What::User { .. } => match read {
                Yaml::Map(_) => Ok(None),
                _ => unsupported(NOT),
            },
            What::Switch(_) | What::Composite { .. } | What::TypeParam(_) | What::Text(_) => {
                unsupported("what Kaitai cannot say")
            }
        }
    }

    /// Nothing but structures is handed out as a place.
    fn whole(&self, _: At) -> Evaluated {
        unsupported(NOT)
    }

    fn bytes(&self, _: At) -> Option<&[u8]> {
        None
    }

    fn found(&self, at: At) -> Option<Found> {
        Some(found(self.node(at)))
    }

    fn label(&self, at: At) -> Option<Option<&str>> {
        Some(self.node(at).get("name").and_then(Yaml::text))
    }

    fn spans(&self) -> Option<&Spans<'_>> {
        None
    }
}

/// What was found of a type that the description does not define, as the JSON
/// says it: nothing else does. Text in quotes is text, though what was found
/// may be bytes, and an object is a number with its name, or text that is not
/// decoded, when it is written as one. The JSON nests no deeper than what
/// reads it lets it ([`trame_ksy::yaml::MAX_DEPTH`]).
fn found(json: &Yaml) -> Found {
    let part = |name: &str| json.get(name).and_then(Yaml::scalar);
    let number = |text: &str| text.parse::<i128>().ok();
    match json {
        Yaml::Seq(items) => Found::list(items.iter().map(found)),
        Yaml::Map(members) if members.len() == 2 => {
            let named = part("name").zip(part("value"));
            let named = named.filter(|(name, value)| !name.plain && value.plain);
            let named = named.and_then(|(name, value)| Some((&name.text, number(&value.text)?)));
            let lost = part("encoding").zip(part("bytes").and_then(|bytes| unhex(&bytes.text)));
            match (named, lost) {
                (Some((name, value)), _) => Found::named(name, value),
                (None, Some((encoding, bytes))) => {
                    let encoding = (!encoding.plain).then_some(encoding.text.as_str());
                    Found::undecoded(encoding, &bytes)
                }
                (None, None) => structure(members),
            }
        }
        Yaml::Map(members) => structure(members),
        Yaml::Scalar(scalar) => match scalar.text.as_str() {
            text if !scalar.plain => Found::text(text),
            "null" => Found::null(),
            "true" => Found::bool(true),
            "false" => Found::bool(false),
            text => match (number(text), text.parse()) {
                (Some(number), _) => Found::int(number),
                (None, Ok(float)) => Found::float(float),
                (None, Err(_)) => Found::text(text),
            },
        },
    }
}

fn structure(members: &[(Yaml, Yaml)]) -> Found {
    let names = members
        .iter()
        .map(|(name, _)| name.text().unwrap_or_default());
    Found::structure(names.zip(members.iter().map(|(_, value)| found(value))))
}

fn kind(number: Number) -> Kind {
    match number {
        Number::Exact(prim) => prim.kind(),
        Number::Default { kind, .. } => kind,
    }
}

fn unhex(text: &str) -> Option<Vec<u8>> {
    let digits = text.as_bytes();
    let byte = |pair: &[u8]| {
        let digit = |at: usize| char::from(pair[at]).to_digit(16);
        Some((digit(0)? * 16 + digit(1)?) as u8)
    };
    match digits.len() % 2 {
        0 => digits.chunks_exact(2).map(byte).collect(),
        _ => None,
    }
}
