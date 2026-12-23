//! How [`Contents`] is filled.

use super::{Contents, Held, Node};

/// Fills a [`Contents`], one value after the other: a list or a map is
/// opened before what it holds and closed after, and a map is given a key,
/// then its value, in turn.
#[derive(Default)]
pub struct Builder<'a> {
    made: Contents<'a>,
}

/// A list or a map that was opened: the place of its node.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Opened(usize);

impl<'a> Builder<'a> {
    /// One that has room for this many values.
    pub fn with_room(values: usize) -> Builder<'a> {
        let mut builder = Builder::default();
        builder.made.nodes.reserve(values);
        builder
    }

    pub fn finish(self) -> Contents<'a> {
        self.made
    }

    fn push(&mut self, node: Node<'a>) {
        self.made.nodes.push(node);
    }

    pub fn null(&mut self) {
        self.push(Node::Null);
    }

    pub fn bool(&mut self, value: bool) {
        self.push(Node::Bool(value));
    }

    pub fn signed(&mut self, value: i64) {
        self.push(Node::Int(value));
    }

    pub fn unsigned(&mut self, value: u64) {
        self.push(match i64::try_from(value) {
            Ok(value) => Node::Int(value),
            Err(_) => Node::Unsigned(value),
        });
    }

    pub fn int(&mut self, value: i128) {
        match (i64::try_from(value), u64::try_from(value)) {
            (Ok(value), _) => self.signed(value),
            (_, Ok(value)) => self.unsigned(value),
            _ => {
                self.push(Node::Wide(self.made.wide.len()));
                self.made.wide.push(value);
            }
        }
    }

    pub fn float(&mut self, value: f64) {
        self.push(Node::Float(value));
    }

    pub fn single(&mut self, value: f32) {
        self.push(Node::Single(value));
    }

    pub fn str(&mut self, text: &'a str) {
        self.push(Node::Str(text));
    }

    /// Text that is kept here.
    pub fn made_str(&mut self, text: &str) {
        let start = self.made.text.len();
        self.made.text.push_str(text);
        self.push(Node::MadeStr(start, self.made.text.len()));
    }

    pub fn bytes(&mut self, bytes: &'a [u8]) {
        self.push(Node::Bytes(bytes));
    }

    /// Bytes that are kept here.
    pub fn made_bytes(&mut self, bytes: &[u8]) {
        let start = self.made.bytes.len();
        self.made.bytes.extend_from_slice(bytes);
        self.push(Node::MadeBytes(start, self.made.bytes.len()));
    }

    /// A number that has a name.
    pub fn named(&mut self, name: &'a str, value: i128) {
        self.push(Node::Named);
        self.str(name);
        self.int(value);
    }

    /// Text that is not decoded, as its bytes.
    pub fn undecoded(&mut self, encoding: Option<&'a str>, bytes: &'a [u8]) {
        self.push(Node::Undecoded);
        match encoding {
            Some(encoding) => self.str(encoding),
            None => self.null(),
        }
        self.bytes(bytes);
    }

    /// The path of a structure, joined by `/`.
    pub fn path(&mut self, path: &str) {
        self.push(Node::Path);
        self.made_str(path);
    }

    pub fn list(&mut self) -> Opened {
        self.push(Node::List(Held::default()));
        Opened(self.made.nodes.len() - 1)
    }

    pub fn map(&mut self) -> Opened {
        self.push(Node::Map(Held::default()));
        Opened(self.made.nodes.len() - 1)
    }

    /// Closes a list or a map that holds so many elements, or keys: all
    /// that was given since it was opened.
    pub fn close(&mut self, Opened(at): Opened, count: usize) {
        let nodes = self.made.nodes.len().saturating_sub(at + 1);
        if let Some(Node::List(held) | Node::Map(held)) = self.made.nodes.get_mut(at) {
            *held = Held { count, nodes };
        }
    }
}
