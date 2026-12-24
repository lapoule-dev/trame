//! What the data of a file is written as: the text of JSON, or a value that
//! another description holds.

use std::fmt::Display;

use super::build::Builder;
use super::{Event, Item, Kind};
use crate::json::{finite_or_not, hex, named, string};

/// Takes the data, a part at a time, in the order of the data.
pub(crate) trait Out: Default {
    /// Another member or another element comes after one.
    fn another(&mut self);

    /// The name of the member that comes next.
    fn key(&mut self, name: &str);

    /// An array, or a structure, whose parts come next.
    fn open(&mut self, array: bool);

    /// The end of the one that was opened last.
    fn close(&mut self, array: bool);

    /// A whole number, and its name when it has one.
    fn number(&mut self, value: impl Display + Into<i128>, name: Option<&str>);

    /// Any other value that holds none.
    fn leaf(&mut self, value: Kind);

    /// A value that was written apart.
    fn apart(&mut self, value: Self);

    /// How many bytes were written.
    fn len(&self) -> usize;

    /// What a function found. `from` is the way to it from the structure
    /// that a way in it is then said from.
    fn found(&mut self, item: Item, from: &str) {
        // Whether a value came before in what is open.
        let mut after = false;
        // Whether each list or structure that is open is a list.
        let mut open = Vec::new();
        for event in item.events() {
            if after && event != Event::Close {
                self.another();
            }
            after = true;
            match event {
                Event::Key(name) => {
                    self.key(name);
                    after = false;
                }
                Event::Close => self.close(open.pop() == Some(true)),
                Event::Value(kind) => match kind {
                    Kind::List(_) | Kind::Structure(_) => {
                        let array = matches!(kind, Kind::List(_));
                        self.open(array);
                        open.push(array);
                        after = false;
                    }
                    Kind::Int(value) => self.number(value, None),
                    Kind::Named { name, value } => self.number(value, Some(name)),
                    Kind::Path(path) if !from.is_empty() => {
                        let names = [from, path].into_iter().filter(|names| !names.is_empty());
                        self.leaf(Kind::Path(&names.collect::<Vec<_>>().join("/")));
                    }
                    value => self.leaf(value),
                },
            }
        }
    }
}

/// JSON, on one line.
impl Out for String {
    fn another(&mut self) {
        self.push(',');
    }

    fn key(&mut self, name: &str) {
        string(self, name);
        self.push(':');
    }

    fn open(&mut self, array: bool) {
        self.push(if array { '[' } else { '{' });
    }

    fn close(&mut self, array: bool) {
        self.push(if array { ']' } else { '}' });
    }

    fn number(&mut self, value: impl Display + Into<i128>, name: Option<&str>) {
        named(self, &value, name);
    }

    fn leaf(&mut self, value: Kind) {
        match value {
            Kind::Null => self.push_str("null"),
            Kind::Bool(value) => self.push_str(if value { "true" } else { "false" }),
            Kind::Int(value) => self.number(value, None),
            Kind::Named { name, value } => self.number(value, Some(name)),
            Kind::Float(value) => finite_or_not(self, value, &value.to_string()),
            // Four bytes are written as four bytes read, and looked at as
            // eight: that changes neither what is finite nor a sign.
            Kind::Single(value) => finite_or_not(self, value.into(), &value.to_string()),
            Kind::Text(value) => string(self, value),
            Kind::Bytes(value) => hex(self, value),
            Kind::Undecoded { encoding, bytes } => {
                self.push_str("{\"encoding\":");
                match encoding {
                    Some(name) => string(self, name),
                    None => self.push_str("null"),
                }
                self.push_str(",\"bytes\":");
                hex(self, bytes);
                self.push('}');
            }
            Kind::Path(path) => {
                self.push_str("{\"path\":");
                string(self, path);
                self.push('}');
            }
            Kind::List(_) | Kind::Structure(_) => unreachable!("it holds others"),
        }
    }

    fn apart(&mut self, value: String) {
        self.push_str(&value);
    }

    fn len(&self) -> usize {
        self.len()
    }
}

impl Out for Builder {
    fn another(&mut self) {}

    fn key(&mut self, name: &str) {
        self.key(name);
    }

    fn open(&mut self, array: bool) {
        match array {
            true => self.list(),
            false => self.structure(),
        }
    }

    fn close(&mut self, _: bool) {
        self.close();
    }

    fn number(&mut self, value: impl Display + Into<i128>, name: Option<&str>) {
        match name {
            Some(name) => self.named(name, value.into()),
            None => self.int(value.into()),
        }
    }

    fn leaf(&mut self, value: Kind) {
        match value {
            Kind::Null => self.null(),
            Kind::Bool(value) => self.bool(value),
            Kind::Int(value) => self.int(value),
            Kind::Named { name, value } => self.named(name, value),
            Kind::Float(value) => self.float(value),
            Kind::Single(value) => self.single(value),
            Kind::Text(value) => self.text(value),
            Kind::Bytes(value) => self.bytes(value),
            Kind::Undecoded { encoding, bytes } => self.undecoded(encoding, bytes),
            Kind::Path(path) => self.path(path),
            Kind::List(_) | Kind::Structure(_) => unreachable!("it holds others"),
        }
    }

    fn apart(&mut self, value: Builder) {
        self.found(value.finish().root(), "");
    }

    fn len(&self) -> usize {
        self.size()
    }
}
