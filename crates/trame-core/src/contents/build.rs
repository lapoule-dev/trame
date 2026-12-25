//! How [`Contents`] is filled.

use std::ops::Range;

use super::{Column, Contents, Held, Item, Node};
use crate::found::{self, Event, Kind};

/// Fills a [`Contents`], one value after the other: a list or a map is
/// opened before what it holds and closed after, and a map is given a key,
/// then its value, in turn.
#[derive(Default)]
pub struct Builder<'a> {
    made: Contents<'a>,
    /// The values that come after the others of what holds them, each with
    /// its number among those and its place. What is opened last is closed
    /// first, so those of all that is open stand here one after the other.
    last: Vec<(usize, Range<usize>)>,
}

/// A list or a map that was opened: the place of its node.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Opened(usize);

/// Where a [`Builder`] stood, to go back to.
#[derive(Clone, Copy)]
pub(crate) struct Mark {
    nodes: usize,
    text: usize,
    bytes: usize,
    wide: usize,
}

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

    /// The place of the next value.
    pub(crate) fn here(&self) -> usize {
        self.made.nodes.len()
    }

    /// The value that was given at this place.
    pub(crate) fn item(&self, at: usize) -> Item<'_> {
        self.made.item(at)
    }

    pub(crate) fn mark(&self) -> Mark {
        Mark {
            nodes: self.made.nodes.len(),
            text: self.made.text.len(),
            bytes: self.made.bytes.len(),
            wide: self.made.wide.len(),
        }
    }

    /// Forgets all that was given since, in which there was no column.
    pub(crate) fn back_to(&mut self, mark: Mark) {
        self.made.nodes.truncate(mark.nodes);
        self.made.text.truncate(mark.text);
        self.made.bytes.truncate(mark.bytes);
        self.made.wide.truncate(mark.wide);
    }

    fn push(&mut self, node: Node<'a>) {
        self.made.nodes.push(node);
    }

    /// A value that holds no other.
    #[inline]
    pub(super) fn alone(&mut self, kind: super::Kind<'a>) {
        match kind {
            super::Kind::Null => self.null(),
            super::Kind::Bool(value) => self.bool(value),
            super::Kind::Int(value) => self.int(value),
            super::Kind::Float(value) => self.float(value),
            super::Kind::Single(value) => self.single(value),
            super::Kind::Str(text) => self.str(text),
            super::Kind::Bytes(bytes) => self.bytes(bytes),
            super::Kind::Named { name, value } => self.named(name, value),
            super::Kind::Undecoded { encoding, bytes } => self.undecoded(encoding, bytes),
            super::Kind::Path(path) => self.path(path),
            // What is in them is given by itself.
            super::Kind::List(_) | super::Kind::Map(_) => {}
        }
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
        self.push(Node::of_unsigned(value));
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

    /// Text that is kept here and given piece by piece: where it starts.
    pub(crate) fn start_str(&self) -> usize {
        self.made.text.len()
    }

    pub(crate) fn more_str(&mut self, text: &str) {
        self.made.text.push_str(text);
    }

    /// The text that was given piece by piece from there on.
    pub(crate) fn end_str(&mut self, start: usize) {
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

    /// What a function found ([`crate::found`]), a structure as a map.
    /// `from` is the way to it from the first structure of the file: the way
    /// to another part of it is then said from there.
    pub fn found(&mut self, item: found::Item<'a>, from: &str) {
        self.parts(item, from, Builder::str, Builder::bytes);
    }

    /// The same, kept here.
    pub fn made_found(&mut self, item: found::Item) {
        self.parts(item, "", Builder::made_str, Builder::made_bytes);
    }

    fn parts<'f>(
        &mut self,
        item: found::Item<'f>,
        from: &str,
        str: fn(&mut Builder<'a>, &'f str),
        bytes: fn(&mut Builder<'a>, &'f [u8]),
    ) {
        // Each list and structure that is open, and how many it holds.
        let mut open: Vec<(Opened, usize)> = Vec::new();
        for event in item.events() {
            let kind = match event {
                Event::Key(name) => {
                    str(self, name);
                    continue;
                }
                Event::Close => {
                    if let Some((opened, count)) = open.pop() {
                        self.close(opened, count);
                    }
                    continue;
                }
                Event::Value(kind) => kind,
            };
            if let Some((_, count)) = open.last_mut() {
                *count += 1;
            }
            match kind {
                Kind::Null => self.null(),
                Kind::Bool(value) => self.bool(value),
                Kind::Int(value) => self.int(value),
                Kind::Float(value) => self.float(value),
                Kind::Single(value) => self.single(value),
                Kind::Text(text) => str(self, text),
                Kind::Bytes(all) => bytes(self, all),
                Kind::List(_) => open.push((self.list(), 0)),
                Kind::Structure(_) => open.push((self.map(), 0)),
                Kind::Named { name, value } => {
                    self.push(Node::Named);
                    str(self, name);
                    self.int(value);
                }
                Kind::Undecoded {
                    encoding,
                    bytes: all,
                } => {
                    self.push(Node::Undecoded);
                    match encoding {
                        Some(encoding) => str(self, encoding),
                        None => self.null(),
                    }
                    bytes(self, all);
                }
                Kind::Path(path) => {
                    let names = [from, path].into_iter().filter(|names| !names.is_empty());
                    self.path(&names.collect::<Vec<_>>().join("/"));
                }
            }
        }
    }

    /// A list of numbers that follow one another.
    pub fn column(&mut self, column: Column<'a>) {
        self.made.in_columns += column.len();
        self.push(Node::Column(column));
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

    /// Says that what was given since this place comes after the others of
    /// what holds it, at this number among those that do.
    pub(crate) fn comes_last(&mut self, number: usize, since: usize) {
        self.last.push((number, since..self.here()));
    }

    /// How many values were said to come last and are not put there yet.
    pub(crate) fn coming_last(&self) -> usize {
        self.last.len()
    }

    /// Puts the values that were said to come last, but so many that were
    /// said before, after all the others from the first of them on, in the
    /// order of their numbers; those of one number stay in the order they
    /// are in.
    pub(crate) fn put_last(&mut self, but: usize) {
        let last = &mut self.last[but..];
        let Some(first) = last.first().map(|(_, place)| place.start) else {
            return;
        };
        let mut next = first;
        let there = last.iter().all(|(_, place)| {
            let follows = place.start == next;
            next = place.end;
            follows
        });
        let there = there && next == self.made.nodes.len();
        if there && last.is_sorted_by_key(|(number, _)| *number) {
            self.last.truncate(but);
            return;
        }
        let moved = self.made.nodes.split_off(first);
        let nodes = &mut self.made.nodes;
        let mut at = 0;
        for (_, place) in &*last {
            nodes.extend_from_slice(&moved[at..place.start - first]);
            at = place.end - first;
        }
        nodes.extend_from_slice(&moved[at..]);
        last.sort_by_key(|(number, _)| *number);
        for (_, place) in &*last {
            nodes.extend_from_slice(&moved[place.start - first..place.end - first]);
        }
        self.last.truncate(but);
    }
}
