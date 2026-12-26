//! Instances that are read and have no position: each stands where its stream
//! does when it is first asked for.
//!
//! What the description says of a field is worked out in the order in which
//! the reader asks for it, and an instance that this asks for is written
//! before the field. Those that nothing asks for come once the sequence is
//! written, in the order in which the description has them, the computed ones
//! asking for others in their turn (`lower::unplaced`, `lower::in_turn`).

use super::*;
use crate::model::Type;

/// Whether an instance is read and has no position.
pub(super) fn is_unplaced(body: &InstanceBody) -> bool {
    matches!(
        body,
        InstanceBody::Read {
            pos: None,
            io: None,
            ..
        }
    )
}

/// The names of the instances that have no position, and of those that may ask
/// for one when they are worked out: what is written of a structure that has
/// one, or of a field that names one, depends on what was asked for before.
pub(in crate::write) struct Waiting<'a>(HashSet<&'a str>);

impl<'a> Waiting<'a> {
    pub fn of(tree: &Tree<'a>) -> Waiting<'a> {
        let instances = || tree.nodes().iter().flat_map(|node| &node.ty.instances);
        let unplaced = instances().filter(|one| is_unplaced(&one.body));
        let mut names = Waiting(unplaced.map(|one| one.id.as_str()).collect());
        let mut count = 0;
        while count != names.0.len() {
            count = names.0.len();
            for one in instances() {
                if let InstanceBody::Value { value, cond, .. } = &one.body
                    && [value]
                        .into_iter()
                        .chain(cond)
                        .any(|expr| names.is_in(expr))
                {
                    names.0.insert(&one.id);
                }
            }
        }
        names
    }

    pub fn is_in(&self, expr: &Expr) -> bool {
        let is_one = match expr {
            Expr::Name(name) | Expr::Member(_, name) => self.0.contains(name.as_str()),
            _ => false,
        };
        is_one || expr.parts().into_iter().any(|part| self.is_in(part))
    }

    pub fn is_of(&self, ty: &Type) -> bool {
        let mut instances = ty.instances.iter();
        instances.any(|one| self.0.contains(one.id.as_str()))
    }
}

impl<'m, 'a> Maker<'m, 'a> {
    /// Says which instances of a structure are written when they are asked
    /// for, and what holds them.
    pub(super) fn wait(&mut self, at: At, holder: usize) {
        for (index, one) in self.values.type_at(at).1.instances.iter().enumerate() {
            if is_unplaced(&one.body) {
                self.values.source().waits(at, index);
                self.holders.insert(at, holder);
            }
        }
    }

    /// The last instance of a structure that has no position and is given.
    pub(super) fn last_unplaced(&self, at: At) -> Option<usize> {
        let of = self.values.type_at(at).1;
        of.instances.iter().rposition(|one| {
            is_unplaced(&one.body) && self.values.source().under(at, &one.id).is_some()
        })
    }

    /// Works something out, and writes the instances that it is the first to
    /// ask for where the next field was to stand.
    pub(super) fn asks(
        &mut self,
        cursor: &mut Cursor,
        deep: usize,
        ask: impl FnOnce(&Values<'a, Given<'m>>),
    ) -> Result<(), Refused> {
        if !self.values.source().has_waiting() {
            return Ok(());
        }
        ask(&self.values);
        for (by, index) in self.values.source().asked() {
            if !self.values.source().is_written(by, index) {
                continue;
            }
            let of = self.values.type_at(by).1;
            let slot = self.values.slot(by, of.seq.len() + index);
            let slot = slot.expect("an instance that is read");
            let holder = self.holders[&by];
            let Some(deep) = deep.checked_sub(1) else {
                let why = format!("more than {DEEPEST} are asked for, each by the one before");
                return self.no(holder, slot, why);
            };
            let value = self.values.source().under(by, &of.instances[index].id);
            self.attr(slot, value, holder, cursor, deep)?;
        }
        self.values.source().stand(cursor.window, cursor.at);
        Ok(())
    }

    /// The same once the sequence of a structure is written: the stream is
    /// left after what was asked for.
    pub(super) fn at_the_end(
        &mut self,
        by: At,
        deep: usize,
        ask: impl FnOnce(&Values<'a, Given<'m>>),
    ) -> Result<(), Refused> {
        let Some(window) = self.values.source().stream_of(by) else {
            return Ok(());
        };
        let mut cursor = Cursor::start(window, self.windows[window].end);
        self.values.source().stand(window, cursor.at);
        self.asks(&mut cursor, deep, ask)?;
        self.windows[window].end = cursor.end();
        Ok(())
    }

    /// Writes what an instance that stands at a position asks for first. Its
    /// condition leaves the stream after that, and its position does not: the
    /// stream goes back to where it stood when that was asked for.
    pub(super) fn first_asked(
        &mut self,
        slot: Slot<'a>,
        pos: Option<&'a Expr>,
        deep: usize,
    ) -> Result<(), Refused> {
        if let Some(cond) = &slot.attr().cond {
            self.at_the_end(slot.by(), deep, |values| _ = values.said(slot, cond))?;
        }
        if let Some(pos) = pos
            && let Some(window) = self.values.source().stream_of(slot.by())
        {
            let end = self.windows[window].end;
            self.at_the_end(slot.by(), deep, |values| _ = values.said(slot, pos))?;
            self.windows[window].end = end;
        }
        Ok(())
    }
}
