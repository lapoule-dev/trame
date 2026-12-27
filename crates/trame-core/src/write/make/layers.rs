//! A field under layers, made: a window for each of what decodes its bytes,
//! each in the one before it.
//!
//! A run gives a stream for a `process` and for each layer, the outer one
//! first, and reads the field in the last. So a file that is made has a
//! window for each: what the field holds is written in the last, and when
//! that one is over each is encoded into the one that holds it, down to
//! where the field stands. The streams of what is made are then those that
//! a run finds.

use super::{Maker, Refused, Undo};
use crate::computed::Slot;
use crate::expr::Expr;
use crate::write::layers::{Coded, DEEPEST, too_deep};

impl<'a> Maker<'_, 'a> {
    /// What undoes each of what decodes a field, the first that decodes
    /// first: its `process`, then its layers.
    pub(super) fn undoes(
        &self,
        slot: Slot<'a>,
        holder: usize,
        window: usize,
    ) -> Result<Vec<Undo>, Refused> {
        let mut all: Vec<Undo> = self.undo(slot, holder)?.into_iter().collect();
        let layers = &slot.attr().layers;
        if !layers.is_empty() && self.layers_around(window) + layers.len() > DEEPEST {
            return self.no(holder, slot, too_deep());
        }
        for layer in layers {
            let value = |expr: &'a Expr| self.values.said(slot, expr).ok();
            match Coded::of(layer, &value) {
                Ok(coded) => all.push(Undo::Layer(coded)),
                Err(no) => return self.no(holder, slot, no.why),
            }
        }
        Ok(all)
    }

    /// How many layers the bytes of a window are under: no more than
    /// [`DEEPEST`] are counted.
    fn layers_around(&self, window: usize) -> usize {
        let (mut window, mut layers) = (Some(window), 0);
        while let Some(one) = window.filter(|_| layers <= DEEPEST) {
            let one = &self.windows[one];
            layers += usize::from(matches!(one.undo, Some(Undo::Layer(_))));
            window = one.stands.map(|(into, _)| into);
        }
        layers
    }

    /// Opens a window for each of these but the last, each in the one
    /// before it and the first at this place. Gives where the last is to
    /// stand and what undoes it, then the windows that were opened.
    pub(super) fn open_each(
        &mut self,
        mut stands: (usize, usize),
        mut undo: Vec<Undo>,
    ) -> ((usize, usize), Option<Undo>, Vec<usize>) {
        let last = undo.pop();
        let mut around = Vec::with_capacity(undo.len());
        for one in undo {
            let window = self.open(Some(stands), Some(one), None, None);
            around.push(window);
            stands = (window, 0);
        }
        (stands, last, around)
    }

    /// Closes the windows that are around one that is over, the inner one
    /// first, and gives the outer one: the one that is over when there is
    /// none.
    pub(super) fn close_each(
        &mut self,
        around: &[usize],
        window: usize,
        node: usize,
    ) -> Result<usize, Refused> {
        for outer in around.iter().rev() {
            self.close(*outer, node, 0)?;
        }
        Ok(around.first().copied().unwrap_or(window))
    }
}
