//! A specification of Kaitai Struct's test suite, a `.kst` file, as data:
//! the description it is about, the file of bytes to read with it, and
//! what a correct parser gives.
//!
//! ```yaml
//! id: name_of_a_description
//! data: name_of_a_file.bin
//! asserts:
//!   - actual: records[1].len
//!     expected: 0x10
//! ```
//!
//! Both sides of an assert are expressions and are kept as text: nothing
//! is evaluated here. Instead of `expected`, an assert may have an
//! `exception`: working out `actual` is an error. Instead of `asserts`, the
//! file may have an `exception`: reading the bytes is an error. `imports`
//! names the descriptions whose types and enums the expressions use beside
//! those of the description itself.
//!
//! This is what the specifications themselves show and no more. Whatever
//! else a file holds is an error that names the file, the line and the key.

use std::fmt;
use std::fs;
use std::path::{Path, PathBuf};

use crate::yaml::{self, Yaml};

/// What a specification says.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Spec {
    /// The description, by its name: a file name without `.ksy`.
    pub id: String,
    /// The name of the file of bytes.
    pub data: String,
    pub imports: Vec<String>,
    pub expects: Expects,
}

/// What reading the bytes gives.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Expects {
    /// Data of which all of this holds. With no assert, data and no more.
    Data(Vec<Assert>),
    /// An error.
    Error(Exception),
}

/// One thing said of the data.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Assert {
    /// An expression over the data.
    pub actual: String,
    pub expected: Expected,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Expected {
    /// The value, written as an expression.
    Value(String),
    /// Working the value out is an error.
    Error(Exception),
}

/// An expected error.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Exception {
    /// Its name, as the file writes it: `ValidationNotEqualError<u1>`.
    pub name: String,
    pub message: Option<String>,
}

impl fmt::Display for Exception {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.name)?;
        match &self.message {
            Some(message) => write!(f, ": {message}"),
            None => Ok(()),
        }
    }
}

/// Something in a specification that is not understood.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SpecError {
    pub file: PathBuf,
    /// 0 when it is about the whole file.
    pub line: usize,
    /// The key it is under, or empty: `asserts/actual`.
    pub key: String,
    pub msg: String,
}

impl fmt::Display for SpecError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: line {}: ", self.file.display(), self.line)?;
        if !self.key.is_empty() {
            write!(f, "`{}`: ", self.key)?;
        }
        f.write_str(&self.msg)
    }
}

impl std::error::Error for SpecError {}

/// Reads a specification from its file.
pub fn load(file: &Path) -> Result<Spec, SpecError> {
    let source = fs::read_to_string(file).map_err(|error| SpecError {
        file: file.to_path_buf(),
        line: 0,
        key: String::new(),
        msg: error.to_string(),
    })?;
    parse(file, &source)
}

/// Reads a specification from its text. `file` is only named in errors.
pub fn parse(file: &Path, source: &str) -> Result<Spec, SpecError> {
    let reader = Reader { file };
    let doc = yaml::load(source).map_err(|error| reader.wrong(error.line, "", error.msg))?;
    let keys = ["id", "data", "imports", "asserts", "exception"];
    let [id, data, imports, asserts, exception] = reader.fields(&doc, "", keys)?;
    let line = doc.line();
    let needed = |value: Option<&Yaml>, key: &str| match value {
        Some(value) => reader.name(value, key),
        None => Err(reader.wrong(line, key, "missing")),
    };
    let id = needed(id, "id")?;
    let data = needed(data, "data")?;
    let named = |item| reader.name(item, "imports");
    let imports = imports.map_or(Ok(&[][..]), |value| reader.items(value, "imports"))?;
    let imports = imports.iter().map(named).collect::<Result<_, _>>()?;
    let expects = match (asserts, exception) {
        (Some(_), Some(exception)) => {
            let msg = "beside `asserts`: which of them is meant is not known";
            return Err(reader.wrong(exception.line(), "exception", msg));
        }
        (None, Some(exception)) => Expects::Error(reader.exception(exception, "exception")?),
        (Some(asserts), None) => {
            let items = reader.items(asserts, "asserts")?;
            let items = items.iter().map(|item| reader.assert(item));
            Expects::Data(items.collect::<Result<_, _>>()?)
        }
        (None, None) => Expects::Data(Vec::new()),
    };
    Ok(Spec {
        id,
        data,
        imports,
        expects,
    })
}

struct Reader<'a> {
    file: &'a Path,
}

impl Reader<'_> {
    fn wrong(&self, line: usize, key: &str, msg: impl Into<String>) -> SpecError {
        SpecError {
            file: self.file.to_path_buf(),
            line,
            key: key.into(),
            msg: msg.into(),
        }
    }

    /// The values of these keys of a mapping, which has no other key and
    /// none twice. `at` is the key the mapping is under.
    fn fields<'y, const N: usize>(
        &self,
        map: &'y Yaml,
        at: &str,
        keys: [&str; N],
    ) -> Result<[Option<&'y Yaml>; N], SpecError> {
        let Yaml::Map(pairs) = map else {
            return Err(self.wrong(map.line(), at, "not a mapping"));
        };
        let mut found = [None; N];
        for (key, value) in pairs {
            let name = key.text().unwrap_or("a key that is not text");
            let name = match at {
                "" => name.to_string(),
                _ => format!("{at}/{name}"),
            };
            let place = keys.iter().position(|one| key.text() == Some(one));
            let Some(place) = place else {
                return Err(self.wrong(key.line(), &name, "unknown key"));
            };
            if found[place].replace(value).is_some() {
                return Err(self.wrong(key.line(), &name, "written twice"));
            }
        }
        Ok(found)
    }

    fn items<'y>(&self, value: &'y Yaml, key: &str) -> Result<&'y [Yaml], SpecError> {
        match value {
            Yaml::Seq(items) => Ok(items),
            _ => Err(self.wrong(value.line(), key, "not a list")),
        }
    }

    fn text(&self, value: &Yaml, key: &str) -> Result<String, SpecError> {
        match value.text().map(str::trim) {
            Some("") => Err(self.wrong(value.line(), key, "empty")),
            Some(text) => Ok(text.to_string()),
            None => Err(self.wrong(value.line(), key, "not text")),
        }
    }

    /// The name of a file of a directory of the suite, which it does not
    /// leave.
    fn name(&self, value: &Yaml, key: &str) -> Result<String, SpecError> {
        let name = self.text(value, key)?;
        match name.starts_with('.') || name.contains(['/', '\\']) {
            true => Err(self.wrong(value.line(), key, format!("not a file name: {name}"))),
            false => Ok(name),
        }
    }

    fn assert(&self, item: &Yaml) -> Result<Assert, SpecError> {
        let keys = ["actual", "expected", "exception"];
        let [actual, expected, exception] = self.fields(item, "asserts", keys)?;
        let Some(actual) = actual else {
            return Err(self.wrong(item.line(), "asserts/actual", "missing"));
        };
        let expected = match (expected, exception) {
            (Some(value), None) => Expected::Value(self.text(value, "asserts/expected")?),
            (None, Some(error)) => Expected::Error(self.exception(error, "asserts/exception")?),
            (None, None) => {
                return Err(self.wrong(item.line(), "asserts/expected", "missing"));
            }
            (Some(_), Some(error)) => {
                return Err(self.wrong(error.line(), "asserts/exception", "beside `expected`"));
            }
        };
        Ok(Assert {
            actual: self.text(actual, "asserts/actual")?,
            expected,
        })
    }

    /// An error: its name, or a mapping with its `type` and `message`.
    fn exception(&self, value: &Yaml, key: &str) -> Result<Exception, SpecError> {
        if value.scalar().is_some() {
            return Ok(Exception {
                name: self.text(value, key)?,
                message: None,
            });
        }
        let [name, message] = self.fields(value, key, ["type", "message"])?;
        let Some(name) = name else {
            return Err(self.wrong(value.line(), &format!("{key}/type"), "missing"));
        };
        let message = message.map(|message| self.text(message, &format!("{key}/message")));
        Ok(Exception {
            name: self.text(name, &format!("{key}/type"))?,
            message: message.transpose()?,
        })
    }
}
