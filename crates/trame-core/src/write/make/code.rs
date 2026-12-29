//! What code that follows the values of a file shares with what makes it
//! here.
//!
//! A structure that is come to may be written by code compiled for its type
//! ([`Run::structure`]). The code writes in the window that the structure
//! stands in, after what is there, and asks [`Host`] for what it does not do
//! itself: a field that the description says in a way it does not know, a
//! value that is not told as it expects one, bytes that another value says
//! already. What is asked is done by the same functions as when there is no
//! code, so that a file is the same, or is refused, whoever writes it.
//!
//! The code numbers the fields that it writes from [`Host::nodes`] on, and
//! hands them over ([`Host::note`]) before it asks for anything that looks at
//! them.

use std::rc::Rc;

pub use super::super::given::{Given, Places};
use super::super::writing::{Leaf, Window, Writing};
use super::*;

/// The code of a description, for the files that are made from their values.
pub trait Code: Sync {
    /// What it was made from.
    fn writing(&self) -> &Writing;
    /// What writes one file.
    fn start(&self) -> Rc<dyn Run + '_>;
}

/// What writes the structures of one file. It is asked again while it asks
/// for something: it keeps nothing borrowed meanwhile.
pub trait Run {
    /// Writes the fields of a structure, and gives where they end. Nothing
    /// when it leaves them to who asks: it has then written nothing.
    fn structure(&self, host: &mut dyn Host, one: Entered) -> Option<Result<Stood, Refused>>;
}

/// A structure that is to be written.
#[derive(Clone, Copy, Debug)]
pub struct Entered {
    /// Its place among the values, and its type.
    pub at: At,
    pub ty: usize,
    /// The structure that holds it, the place of the field there, and the
    /// number of the element.
    pub held: Option<(At, usize, Option<usize>)>,
    /// The number of the field that it is.
    pub node: usize,
    pub stood: Stood,
    /// How many levels there may be in it.
    pub deep: usize,
}

/// A place in a window.
#[derive(Clone, Copy, Debug)]
pub struct Stood {
    pub window: usize,
    pub at: usize,
    /// How many bits of the byte there are taken, and from which end.
    pub taken: u8,
    pub order: Order,
}

impl Stood {
    pub fn whole(window: usize, at: usize) -> Stood {
        Cursor::start(window, at).into()
    }
}

impl From<Cursor> for Stood {
    fn from(cursor: Cursor) -> Stood {
        let Cursor {
            window,
            at,
            taken,
            order,
        } = cursor;
        Stood {
            window,
            at,
            taken,
            order,
        }
    }
}

impl From<Stood> for Cursor {
    fn from(stood: Stood) -> Cursor {
        let Stood {
            window,
            at,
            taken,
            order,
        } = stood;
        Cursor {
            window,
            at,
            taken,
            order,
        }
    }
}

/// The bytes of a window, which start at a place of these.
pub struct Page<'p> {
    pub bytes: &'p mut Vec<u8>,
    /// The bits of each that a value says: as many.
    pub said: &'p mut Vec<u8>,
    pub base: usize,
    /// How long the window is, when that is said.
    pub long: Option<usize>,
    /// Whether what is added after all of these is written nowhere else, and
    /// is what comes next in the window: they are looked at only then.
    pub is_open: bool,
}

/// How much room there is after many bytes for what follows them, which is
/// most often short.
const AFTER: usize = 1 << 12;

impl Page<'_> {
    /// Makes room for bytes that are added after all of these.
    pub(super) fn has_room(&mut self, more: usize) {
        for one in [&mut *self.bytes, &mut *self.said] {
            if one.capacity() - one.len() < more {
                one.reserve(more + AFTER);
            }
        }
    }

    /// Adds bytes that a value says after all of these.
    pub fn add(&mut self, bytes: &[u8]) {
        self.has_room(bytes.len());
        self.bytes.extend_from_slice(bytes);
        self.said.resize(self.bytes.len(), 0xff);
    }
}

/// A field that was written.
#[derive(Clone, Copy, Debug)]
pub struct Note {
    pub window: usize,
    pub start: usize,
    pub end: usize,
    /// Its number in the plan.
    pub field: u32,
    /// The number of the field that holds it: nothing for the file.
    pub holder: Option<usize>,
    /// Where it is among the values, when it was given.
    pub at: Option<At>,
    /// Whether it is to be worked out.
    pub is_free: bool,
}

/// What code asks for.
pub trait Host {
    /// The values that the file is made from.
    fn given(&self) -> &Given<'_>;

    /// The places of the values whose bytes are given beside them.
    fn spelled(&self) -> Vec<At>;

    fn page(&mut self, window: usize) -> Page<'_>;

    /// Says that so many bytes were written where the page had some that no
    /// value said.
    fn is_said(&mut self, count: usize);

    /// How many fields were written.
    fn nodes(&self) -> usize;

    /// Adds the next one.
    fn note(&mut self, one: Note);

    /// Says where one that was added ends.
    fn ends(&mut self, node: usize, end: usize);

    /// Says that a value was given which the description works out.
    fn is_computed(&mut self, at: At);

    /// Says where a window stands, for the expressions that ask for it.
    fn stand(&mut self, window: usize, at: usize);

    /// Says in which window a structure is written.
    fn is_in(&mut self, at: At, window: usize);

    /// Tells what works expressions out of a structure that code came to:
    /// what holds it, told before, the place of its field there and the
    /// number of the element. It starts there in its window, when that is
    /// asked for.
    fn opened(
        &mut self,
        at: At,
        held: (At, usize, Option<usize>),
        start: Option<(usize, usize)>,
    ) -> Result<(), Refused>;

    /// The order of the bytes of a structure that was told of.
    fn order(&self, at: At) -> Option<Order>;

    /// Writes the fields at these places of a structure that was told of, and
    /// gives where they end.
    fn fields(
        &mut self,
        by: At,
        places: Range<usize>,
        node: Option<usize>,
        stood: Stood,
        deep: usize,
    ) -> Result<Stood, Refused>;

    /// Writes an element of one of them.
    fn element(
        &mut self,
        by: At,
        element: (usize, usize),
        node: usize,
        stood: Stood,
        deep: usize,
    ) -> Result<Stood, Refused>;

    /// Writes the instances of a structure that was told of, or leaves them
    /// for when what they stand in is over.
    fn instances(&mut self, by: At, node: Option<usize>, stood: Stood) -> Result<(), Refused>;

    /// Writes a value that holds no other as a field, in this room when there
    /// is one: its number, and where it ends.
    fn value(
        &mut self,
        field: u32,
        value: At,
        room: Option<usize>,
        stood: Stood,
    ) -> Result<(Option<i64>, usize), Refused>;

    /// Writes what ends such a field, and gives where the next one starts.
    fn ended(&mut self, leaf: &Leaf, stood: Stood) -> Result<usize, Refused>;

    /// Writes numbers that follow one another, and gives where they end.
    fn column(&mut self, field: u32, list: At, stood: Stood) -> Result<usize, Refused>;

    /// Opens a window for a structure.
    fn enter(
        &mut self,
        window: &Window,
        value: At,
        long: Option<usize>,
        stood: Stood,
    ) -> Result<usize, Refused>;

    /// Whether an instance waits for the end of a window.
    fn is_waited_for(&self, window: usize) -> bool;

    /// Closes a window whose fields end at a place: how many bytes it has,
    /// and where what follows it starts.
    fn leave(
        &mut self,
        window: &Window,
        inner: Stood,
        outer: Stood,
        node: usize,
        deep: usize,
    ) -> Result<(usize, usize), Refused>;
}

fn node_of(holder: Option<usize>) -> usize {
    holder.unwrap_or(NONE)
}

impl<'m, 'a> Maker<'m, 'a> {
    /// Leaves a structure to code, when there is some for its type.
    pub(super) fn by_code(
        &mut self,
        at: At,
        holder: usize,
        cursor: &mut Cursor,
        deep: usize,
    ) -> Option<Result<(), Refused>> {
        let run = Rc::clone(self.run.as_ref()?);
        // One that is not given has no place among the values.
        let is_given = (at as usize) < self.values.source().how_many();
        if cursor.taken != 0 || !is_given {
            return None;
        }
        let entered = Entered {
            at,
            ty: self.values.type_at(at).0,
            held: self.values.held_by(at),
            node: holder,
            stood: (*cursor).into(),
            deep,
        };
        let done = run.structure(self, entered)?;
        Some(done.map(|stood| *cursor = stood.into()))
    }

    /// The field at a place of a structure, or an element of it.
    fn slot(&self, by: At, place: usize, index: Option<usize>) -> Slot<'m> {
        let slot = self.values.slot(by, place).expect("a field that is read");
        index.map_or(slot, |index| slot.element(index))
    }
}

impl Host for Maker<'_, '_> {
    fn given(&self) -> &Given<'_> {
        self.values.source()
    }

    fn spelled(&self) -> Vec<At> {
        let all = self.beside.iter();
        let all = all.filter(|(_, left)| left.spelled.is_some());
        all.map(|(at, _)| *at).collect()
    }

    fn page(&mut self, window: usize) -> Page<'_> {
        let long = self.values.source().left(window, 0);
        self.windows.page(window, long)
    }

    fn is_said(&mut self, count: usize) {
        self.room = self.room.saturating_add(count);
    }

    fn nodes(&self) -> usize {
        self.nodes.len()
    }

    fn note(&mut self, one: Note) {
        let node = Node {
            window: one.window,
            start: one.start,
            end: one.end,
            field: one.field,
            kids: Vec::new(),
            holder: node_of(one.holder),
            at: one.at,
        };
        let node = self.add(node.holder, node);
        if one.is_free {
            self.free.push(node);
        }
    }

    fn ends(&mut self, node: usize, end: usize) {
        self.nodes[node].end = end;
    }

    fn is_computed(&mut self, at: At) {
        self.computed.insert(at);
    }

    fn stand(&mut self, window: usize, at: usize) {
        self.values.source().stand(window, at);
    }

    fn is_in(&mut self, at: At, window: usize) {
        self.values.source().is_in(at, window);
    }

    fn opened(
        &mut self,
        at: At,
        held: (At, usize, Option<usize>),
        start: Option<(usize, usize)>,
    ) -> Result<(), Refused> {
        let slot = self.slot(held.0, held.1, held.2);
        // What it is handed is worked out as where it starts.
        let stood = start.map(|(window, at)| {
            let source = self.values.source();
            (window, source.stand(window, at))
        });
        if let Err(why) = self.values.opened(at, slot) {
            return self.no(NONE, slot, format!("its type is not known: {why}"));
        }
        self.values.hand(at);
        if let Some((window, at)) = stood {
            self.values.source().stand(window, at);
        }
        Ok(())
    }

    fn order(&self, at: At) -> Option<Order> {
        self.values.order_at(at)
    }

    fn fields(
        &mut self,
        by: At,
        places: Range<usize>,
        node: Option<usize>,
        stood: Stood,
        deep: usize,
    ) -> Result<Stood, Refused> {
        let mut cursor = stood.into();
        self.in_sequence(by, places, node_of(node), &mut cursor, deep)?;
        Ok(cursor.into())
    }

    fn element(
        &mut self,
        by: At,
        (place, index): (usize, usize),
        node: usize,
        stood: Stood,
        deep: usize,
    ) -> Result<Stood, Refused> {
        let ty = self.values.type_at(by).0;
        let list = (self.values.source()).under(by, &self.values.name_at(ty, place));
        let at = list.and_then(|list| self.values.source().held(list).get(index));
        let at = at.filter(|at| self.values.source().get(*at).is_some());
        let mut cursor = stood.into();
        self.one(
            self.slot(by, place, Some(index)),
            at,
            node,
            &mut cursor,
            deep,
        )?;
        Ok(cursor.into())
    }

    fn instances(&mut self, by: At, node: Option<usize>, stood: Stood) -> Result<(), Refused> {
        self.left_for_later(by, node_of(node), &stood.into())
    }

    fn value(
        &mut self,
        field: u32,
        value: At,
        room: Option<usize>,
        stood: Stood,
    ) -> Result<(Option<i64>, usize), Refused> {
        let lowered = self.writer.lowered;
        let of = &lowered.fields[field as usize];
        let to = self.values.source().get(value).unwrap_or(&Put::Null);
        let room = room.map(|room| (room, &mut self.room));
        let bytes = match leaf::fresh(lowered, of, to, room) {
            Ok(bytes) => bytes,
            Err(why) => return self.at(NONE, &of.name, why),
        };
        self.named(Some(value), of, to);
        let number = match of.reading {
            Reading::Number(_) => leaf::whole(lowered, of, to).ok(),
            _ => None,
        };
        let bytes = self.spelled(Some(value), bytes, false);
        self.put(stood.window, stood.at, &bytes, None, NONE)?;
        let number = number.and_then(|number| i64::try_from(number).ok());
        Ok((number, stood.at + bytes.len()))
    }

    fn ended(&mut self, leaf: &Leaf, stood: Stood) -> Result<usize, Refused> {
        let mut cursor = stood.into();
        if let Some((ender, width)) = &leaf.ender {
            self.ended(ender, *width, &mut cursor, NONE)?;
        }
        Ok(cursor.at)
    }

    fn column(&mut self, field: u32, list: At, stood: Stood) -> Result<usize, Refused> {
        let mut cursor = stood.into();
        self.numbers(field, list, &mut cursor, NONE)?;
        Ok(cursor.at)
    }

    fn enter(
        &mut self,
        window: &Window,
        value: At,
        long: Option<usize>,
        stood: Stood,
    ) -> Result<usize, Refused> {
        self.values.source().stand(stood.window, stood.at);
        let undo = self.undoes_of(window, value, stood.window)?;
        let (stands, undo, _) = self.open_each((stood.window, stood.at), undo);
        let room = self.with.rooms.get(&self.windows.how_many()).copied();
        Ok(self.open(Some(stands), undo, long.max(room), Some(value)))
    }

    fn is_waited_for(&self, window: usize) -> bool {
        !self.windows[window].later.is_empty()
    }

    fn leave(
        &mut self,
        window: &Window,
        inner: Stood,
        outer: Stood,
        node: usize,
        deep: usize,
    ) -> Result<(usize, usize), Refused> {
        self.windows[inner.window].end = inner.at;
        self.reach(inner.window, inner.at, node)?;
        if let Some(long) = self.values.source().left(inner.window, 0) {
            self.fill(window.extent.as_ref(), inner.window, long, node)?;
        }
        self.close(inner.window, node, deep)?;
        let last = self.close_up_to(inner.window, outer.window, node)?;
        let takes = self.windows[last].takes;
        let mut cursor = Cursor::start(outer.window, outer.at + takes);
        let long = self.windows.long(inner.window);
        if let Some(Extent::Terminated(ender)) = &window.extent {
            self.ended(ender, 1, &mut cursor, node)?;
        }
        Ok((long, cursor.at))
    }
}
