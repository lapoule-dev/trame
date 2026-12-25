//! The values of a file, told one after the other.

use super::{Column, Item, Kind, List, Map};

/// What comes next in a value, in the order of the file.
///
/// A structure is told as `Map`, then a `Key` and its value for each field,
/// then `Close`. The value of a key is one event, or all those from a `Map` or
/// a `List` to its `Close`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Event<'c> {
    /// A structure, or a map that a syntax writes: its members follow.
    Map,
    /// A list: its elements follow.
    List,
    /// The end of the structure, of the map or of the list that is open.
    Close,
    /// The name of a field, or the key of a map: its value follows.
    Key(Kind<'c>),
    /// The numbers of a list, all at once: neither `List` nor `Close` is told
    /// for it.
    Column(Column<'c>),
    /// A value that holds no other: it is never a list nor a map.
    Value(Kind<'c>),
}

/// A list or a map of which some is still to be told.
enum Left<'c> {
    List(List<'c>),
    Map(Map<'c>),
}

impl<'c> Item<'c> {
    /// Tells the value and all that it holds, however deep.
    pub fn tell(self, mut to: impl FnMut(Event<'c>)) {
        let mut open: Vec<Left> = Vec::new();
        let mut next = Some(self);
        loop {
            if let Some(item) = next {
                match item.kind() {
                    Kind::List(list) => match item.as_column() {
                        Some(column) => to(Event::Column(column)),
                        None => {
                            to(Event::List);
                            open.push(Left::List(list));
                        }
                    },
                    Kind::Map(map) => {
                        to(Event::Map);
                        open.push(Left::Map(map));
                    }
                    kind => to(Event::Value(kind)),
                }
            }
            next = match open.last_mut() {
                None => return,
                Some(Left::List(list)) => list.next(),
                Some(Left::Map(map)) => map.next().map(|(key, value)| {
                    to(Event::Key(key.kind()));
                    value
                }),
            };
            if next.is_none() {
                to(Event::Close);
                open.pop();
            }
        }
    }
}
