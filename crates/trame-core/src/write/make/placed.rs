//! One thing of a file, made from its values where it is to stand: an element
//! that comes in a list, or a field that comes in a structure.

use super::*;

/// What is made, by its place among the values of the file.
pub(in crate::write) struct Here<'r> {
    /// The places that lead to it, each among the values that the one before
    /// holds.
    pub steps: &'r [usize],
    /// Where it stands in its stream.
    pub at: usize,
    /// What no value says of it, among what none says of the file.
    pub left: &'r Left,
}

/// The bytes and the fields of one value of a file: their places are counted
/// from where it stands. What it asks of what is around it is answered by the
/// other values.
///
/// An element of an array of numbers that is one field has no field.
pub(in crate::write) fn placed(
    writer: &Writer<'_>,
    data: &Put,
    here: &Here<'_>,
) -> Result<Made, Refused> {
    let mut rooms = Rooms::new();
    for _ in 0..=DEEPEST {
        let mut more = Rooms::new();
        let made = with_room(data, &mut more, |more, levels| {
            let with = With {
                left: Some(here.left),
                rooms: rooms.clone(),
                ..With::default()
            };
            let mut maker = match Maker::new(writer, data, with, more) {
                Ok(maker) => maker,
                Err(why) => return Some(Err(why)),
            };
            let end = maker.placed(here, levels);
            let is_more = maker.is_deep && levels < DEEPEST;
            (!is_more).then(|| end.and_then(|end| maker.counted_from(here.at, end)))
        });
        if more.is_empty() {
            return made;
        }
        rooms.extend(more);
    }
    Err(Refused::Endless)
}

/// A type whose values are text all together.
const TEXT: &str = "it is a text, which is given whole";

impl<'a> Maker<'_, 'a> {
    /// Makes it, and gives where it ends.
    fn placed(&mut self, here: &Here<'_>, levels: usize) -> Result<usize, Refused> {
        let file = self.open(None, None, None, None);
        // What is before it is there already.
        self.windows.add(file, 0, &vec![0; here.at], None);
        let mut cursor = Cursor::start(file, here.at);
        let (mut at, mut list) = (FIRST, None);
        for (nth, step) in here.steps.iter().enumerate() {
            let is_last = nth + 1 == here.steps.len();
            let kid = self.values.source().held(at).get(*step);
            let kid = kid.expect("a step to one of the values");
            self.here = Some(self.values.source().path(kid));
            let slot = match list.take() {
                Some(list) => Slot::element(list, *step),
                None => {
                    self.values.source().is_in(at, file);
                    self.values.hand(at);
                    self.named_slot(at, *step)?
                }
            };
            let is_list = slot.attr().repeat.is_some() && slot.index().is_none();
            if is_last {
                match slot.index().is_some() {
                    true => self.element(slot, kid, &mut cursor, levels)?,
                    false => self.all(slot, Some(kid), NONE, &mut cursor, levels)?,
                }
            } else if is_list {
                list = Some(slot);
            } else {
                self.around(slot, kid)?;
            }
            at = kid;
        }
        Ok(cursor.end())
    }

    /// The field that a value of a structure is of.
    fn named_slot(&self, at: At, step: usize) -> Result<Slot<'a>, Refused> {
        let (ty, of) = self.values.type_at(at);
        let mut places = 0..of.seq.len() + of.instances.len();
        let place = match self.values.source().get(at) {
            Some(Put::Map(items)) => {
                places.find(|place| self.values.name_at(ty, *place) == items[step].0)
            }
            _ => None,
        };
        let Some(place) = place else {
            return self.at(NONE, "", "the description has no such field");
        };
        match self.values.slot(at, place) {
            Some(slot) => Ok(slot),
            None => self.at(NONE, "", "the description works it out"),
        }
    }

    /// Makes a structure known that has what is made in it.
    fn around(&mut self, slot: Slot<'a>, at: At) -> Result<(), Refused> {
        let what = self.values.read_as(at, slot).ok().flatten();
        let what = what.and_then(|what| Some(self.values.said_by(slot.by(), what)?.1));
        let Some(what) = what else {
            return self.no(NONE, slot, "its type is not known");
        };
        if matches!(what, What::Text(_)) {
            return self.no(NONE, slot, TEXT);
        }
        if let Err(why) = self.values.opened(at, slot) {
            return self.no(NONE, slot, format!("its type is not known: {why}"));
        }
        match self.text(slot, (at, Some(at)), what, NONE)? {
            Some(_) => self.no(NONE, slot, TEXT),
            None => Ok(()),
        }
    }

    fn element(
        &mut self,
        slot: Slot<'a>,
        at: At,
        cursor: &mut Cursor,
        levels: usize,
    ) -> Result<(), Refused> {
        let is_column = |of: &Reading| matches!(of, Reading::Column { .. });
        let lowered = self.writer.lowered;
        let Some(Reading::Column { each, .. }) = self
            .field(slot, is_column)
            .map(|field| &lowered.fields[field as usize].reading)
        else {
            return self.one(slot, Some(at), NONE, cursor, levels);
        };
        let given = self.values.source().get(at).unwrap_or(&Put::Null);
        match leaf::fresh(lowered, &lowered.fields[*each as usize], given, None) {
            Ok(bytes) => {
                self.put(cursor.window, cursor.at, &bytes, None, NONE)?;
                cursor.at += bytes.len();
                Ok(())
            }
            Err(why) => self.no(NONE, slot, why),
        }
    }

    /// What was made, without what is before it.
    fn counted_from(self, from: usize, end: usize) -> Result<Made, Refused> {
        let mut later = self.windows[0].later.iter();
        // What an instance joins is what comes with it: it stands nowhere.
        let is_read = |later: &&Later| {
            let slot = self.values.slot(later.by, later.place);
            slot.is_some_and(|slot| slot.attr().joined.is_none())
        };
        if let Some(later) = later.find(is_read) {
            let (ty, of) = self.values.type_at(later.by);
            let name = self.values.name_at(ty, later.place);
            let stands = match is_unplaced(&of.instances[later.place - of.seq.len()].body) {
                true => "after what is read in sequence",
                false => "at a position",
            };
            return Err(Refused::Given {
                path: join(&self.values.source().path(later.by), &name),
                why: format!("it stands {stands}, and only what stands in its place is added"),
            });
        }
        let path = self.here.clone().unwrap_or_default();
        let mut made = self.laid_out(end)?;
        made.bytes.drain(..from);
        made.fields.end -= from;
        // What is in no stream of its own is counted from its start.
        if let Some(unsaid) = &mut made.unsaid
            && unsaid.path.is_empty()
        {
            (unsaid.path, unsaid.at) = (path, unsaid.at - from);
        }
        let from = from as u64;
        for span in &mut made.fields.spans {
            (span.start, span.end) = (span.start - from, span.end - from);
        }
        for stream in &mut made.fields.streams {
            stream.start -= from;
            stream.read = stream.read.start - from..stream.read.end - from;
        }
        Ok(made)
    }
}
