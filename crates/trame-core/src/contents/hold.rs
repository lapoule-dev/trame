//! The values of a file for who holds them once the file is gone: as what a
//! function found ([`Found`]), which borrows nothing.

use super::{Item, Kind, List, Map, Node, print};
use crate::found::{Builder, Found, size_of_chunk, size_of_int};

/// How many bytes say where a name is, for as many as memory holds, but for
/// the one that is counted as the kind of its text.
const PLACE: usize = 4;

/// What is left of a list or of a map.
enum Left<'c> {
    List(List<'c>),
    Map(Map<'c>),
}

/// The same value: written as JSON, both are the same. The key of a map is a
/// name there, the one that JSON has for it.
impl From<Item<'_>> for Found {
    fn from(item: Item) -> Found {
        let mut to = Builder::default();
        let mut open = Vec::new();
        let mut next = Some(item);
        while let Some(item) = next {
            match item.kind() {
                Kind::Null => to.null(),
                Kind::Bool(value) => to.bool(value),
                Kind::Int(value) => to.int(value),
                Kind::Float(value) => match item.node() {
                    Node::Single(value) => to.single(value),
                    _ => to.float(value),
                },
                Kind::Str(text) => to.text(text),
                Kind::Bytes(bytes) => to.bytes(bytes),
                Kind::Named { name, value } => to.named(name, value),
                Kind::Undecoded { encoding, bytes } => to.undecoded(encoding, bytes),
                Kind::Path(path) => to.path(path),
                Kind::List(list) => {
                    to.list();
                    open.push(Left::List(list));
                }
                Kind::Map(map) => {
                    to.structure();
                    open.push(Left::Map(map));
                }
            }
            next = None;
            while let (None, Some(last)) = (next, open.last_mut()) {
                next = match last {
                    Left::List(list) => list.next(),
                    Left::Map(map) => map.next().map(|(key, value)| {
                        to.key(&print::name(key));
                        value
                    }),
                };
                if next.is_none() {
                    to.close();
                    open.pop();
                }
            }
        }
        to.finish()
    }
}

impl Item<'_> {
    /// How many bytes a [`Found`] takes for it at most: each name in it is
    /// counted as if it came for the first time.
    pub(crate) fn held(self) -> usize {
        let (of, at) = (self.of, self.at);
        let of_one = |node| match node {
            Node::Null | Node::Bool(_) => 1,
            Node::Int(_) | Node::Unsigned(_) | Node::Wide(_) => size_of_int(of.int_of(node)),
            Node::Float(_) | Node::List(_) | Node::Column(_) => 9,
            // The name of a member takes a place more, to say where it is.
            Node::Map(held) => 9 + PLACE * held.count,
            Node::Single(_) => 5,
            Node::Str(_) | Node::MadeStr(..) => size_of_chunk(of.text_of(node).len()),
            Node::Bytes(_) | Node::MadeBytes(..) => size_of_chunk(of.bytes_of(node).len()),
            // What each is made of follows it.
            Node::Named | Node::Undecoded => 1 + PLACE,
            Node::Path => 0,
        };
        let size = |node| match node {
            Node::Column(column) => {
                let elements = (0..column.len()).map(|index| of_one(column.node(index)));
                of_one(node) + elements.sum::<usize>()
            }
            node => of_one(node),
        };
        match self.element {
            0 => {
                let nodes = at..=at + of.node(at).inside();
                nodes.map(|at| size(of.node(at))).sum()
            }
            _ => size(self.node()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::contents;
    use crate::prim::Prim;

    #[test]
    fn holding_a_value_takes_no_more_than_is_counted() {
        let named = |at: usize| format!("name {at}");
        let many: Vec<String> = (0..3000).map(named).collect();
        let all = |value: fn(&str) -> Found| {
            Found::structure(many.iter().map(|name| (name.as_str(), value(name))))
        };
        // Where the names stand apart is written before them, once.
        let before = size_of::<u64>();
        let held = |found: &Found| {
            let mut values = contents::Builder::default();
            values.found(found.root(), "");
            let values = values.finish();
            assert_eq!(Found::from(values.root()), *found);
            before + values.root().held()
        };
        for found in [
            Found::null(),
            Found::bool(true),
            Found::int(0),
            Found::int(-64),
            Found::int(64),
            Found::int(i128::MIN),
            Found::float(0.5),
            Found::single(0.5),
            Found::text(&"x".repeat(127)),
            Found::bytes(&[0; 128]),
            Found::path("a/b"),
            Found::list([Found::text(""), Found::list([])]),
        ] {
            assert_eq!(held(&found), found.size(), "{found}");
        }
        // Numbers that are left in the file are counted one by one.
        let bytes = [0, 0x7f, 0, 0xff, 0xff, 0x80, 1, 2, 3];
        for prim in [Prim::U8, Prim::S16Le, Prim::F32Be, Prim::F64Le] {
            let mut values = contents::Builder::default();
            values.column(contents::Column::new(prim, &bytes));
            let values = values.finish();
            let held = before + values.root().held();
            assert_eq!(held, Found::from(values.root()).size(), "{prim:?}");
            let last = values.root().as_list().unwrap().last().unwrap();
            assert_eq!(before + last.held(), Found::from(last).size(), "{prim:?}");
        }
        for found in [
            Found::structure([("", Found::structure([]))]),
            Found::undecoded(None, b"ab"),
            all(|_| Found::null()),
            all(|name| Found::named(name, 1)),
            all(|name| Found::undecoded(Some(name), b"")),
            // Names that are there already where they are named.
            Found::list([
                all(|_| Found::null()),
                all(|name| Found::named(name, 0)),
                all(|name| Found::undecoded(Some(name), b"")),
            ]),
        ] {
            let (held, size) = (held(&found), found.size());
            assert!((size..=6 * size).contains(&held), "{held} of {size}");
        }
    }
}
