//! What most of a file is, given in one go: structures and arrays whose
//! fields stand one after the other, and hold numbers, bytes and text.
//!
//! What is done with a field is worked out once for the file ([`Step`]), and
//! little is kept of what is open ([`Frame`]). Whatever asks for more is left
//! to [`Walk::next`], which gives the same for all that is given here.

use std::cell::OnceCell;

use super::{Entered, Holds, Open, Unwritten, Walk, column};
use crate::computed::{At, Needs};
use crate::contents::leaf::{is_leaf, value_of};
use crate::contents::{Builder, Opened};
use crate::lower::{Field, Lowered, Reading};
use crate::plan::MAX_DEPTH;
use crate::prim::{Kind, Order, Prim};

/// What a field is given as.
pub(super) struct Step<'a> {
    name: &'a str,
    does: Does,
    /// What a structure of which this is the first field needs for what it
    /// computes, once one was met.
    needs: OnceCell<Needs>,
}

#[derive(Clone, Copy)]
enum Does {
    /// An integer that has no name, with or without a sign.
    Unsigned(Prim),
    Signed(Prim),
    /// Bits of one byte, this many above the last of them.
    Bit(u8),
    Bits(u8, u8),
    /// A value by itself that is none of these.
    Leaf,
    Structure,
    Array,
    /// What the plan worked out.
    Worth,
    /// It is left to who gives anything.
    Other,
}

impl<'a> Step<'a> {
    /// Those of the fields of a plan.
    pub(super) fn all(lowered: &'a Lowered) -> Vec<Step<'a>> {
        let plain = lowered.gathered.is_empty();
        let step = |field: &'a Field| Step {
            name: &field.name,
            does: Does::of(field, plain),
            needs: OnceCell::new(),
        };
        lowered.fields.iter().map(step).collect()
    }
}

impl Does {
    fn of(field: &Field, plain: bool) -> Does {
        let named = field.names.is_some();
        match field.reading {
            Reading::Worth(_) => Does::Worth,
            _ if field.instance.is_some() => Does::Other,
            Reading::Structure if plain => Does::Structure,
            Reading::Array => Does::Array,
            Reading::Number(prim) if !named && prim.kind() == Kind::Unsigned => {
                Does::Unsigned(prim)
            }
            Reading::Number(prim) if !named && prim.kind() == Kind::Signed => Does::Signed(prim),
            Reading::Bits {
                taken,
                width: width @ 1..,
                order,
            } if !named && taken.saturating_add(width) <= 8 => {
                let down = match order {
                    Order::Big => 8 - taken - width,
                    Order::Little => taken,
                };
                match width {
                    1 => Does::Bit(down),
                    _ => Does::Bits(down, u8::MAX >> (8 - width)),
                }
            }
            ref reading if is_leaf(reading) => Does::Leaf,
            _ => Does::Other,
        }
    }
}

/// A structure or an array that is open, of which all is plain so far.
pub(super) struct Frame {
    at: At,
    /// The place after its last field.
    end: usize,
    /// The list or the map that it is: what was open before says its own.
    opened: Option<Opened>,
    count: usize,
    named: bool,
    /// The type of a structure that computes something that is not given yet.
    computes: Option<usize>,
}

impl Frame {
    /// Counts one more value in it, and gives its name where it has one.
    #[inline]
    fn name<'a>(&mut self, to: &mut Builder<'a>, step: &Step<'a>) {
        self.count += 1;
        if self.named {
            to.str(step.name);
        }
    }
}

impl<'a> Walk<'a, '_> {
    /// Gives what follows as long as it is plain, up to the end of what was
    /// opened last. What is not, and what is wrong, is left to
    /// [`Walk::next`].
    pub(super) fn plain(&mut self) -> Result<(), Unwritten> {
        let Some(holder) = self.open.last() else {
            return Ok(());
        };
        if holder.turns.is_some() {
            return Ok(());
        }
        let computes = match (&self.computing, holder.entered) {
            _ if holder.later != self.to.coming_last() => None,
            (Some(_), Entered::Alone(ty)) => Some(ty),
            (Some(computing), Entered::Computes) => Some(computing.values.type_of(holder.at)),
            _ => None,
        };
        let mut frames = std::mem::take(&mut self.frames);
        frames.push(Frame {
            at: holder.at,
            end: holder.end,
            opened: None,
            count: 0,
            named: holder.holds == Holds::Named,
            computes,
        });
        self.members(&mut frames)?;
        // What is open is so for who gives the rest.
        let mut left = frames.drain(..);
        if let (Some(first), Some(holder)) = (left.next(), self.open.last_mut()) {
            holder.count += first.count;
            holder.found += first.count;
            if computes.is_some() && first.computes.is_none() {
                holder.entered = Entered::Quiet;
            }
        }
        let recorded = (self.computing.as_ref()).map_or(0, |computing| computing.recorded.len());
        let later = self.to.coming_last();
        self.open.extend(left.map(|frame| Open {
            at: frame.at,
            end: frame.end,
            holds: match frame.named {
                true => Holds::Named,
                false => Holds::Array,
            },
            opened: frame.opened,
            count: frame.count,
            found: frame.count,
            entered: frame.computes.map_or(Entered::No, Entered::Alone),
            recorded,
            later,
            aside: None,
            turns: None,
            still: false,
        }));
        self.frames = frames;
        Ok(())
    }

    /// Gives what comes next in the last of the frames, one after the other,
    /// as long as it is plain.
    fn members(&mut self, frames: &mut Vec<Frame>) -> Result<(), Unwritten> {
        let (lowered, parsed, input) = (self.lowered, self.parsed, self.input);
        let (to, steps) = (&mut self.to, &self.steps);
        let above = self.open.len();
        while let Some(frame) = frames.last_mut() {
            let index = self.index;
            if frame.end <= index {
                let Some(opened) = frame.opened.filter(|_| frame.computes.is_none()) else {
                    break;
                };
                to.close(opened, frame.count);
                frames.pop();
                continue;
            }
            let Some(span) = parsed.spans.get(index) else {
                break;
            };
            let Some(step) = steps.get(span.field as usize) else {
                break;
            };
            // What is still being read goes past what holds it.
            let after = (index + 1).saturating_add(span.inside as usize);
            if frame.end < after {
                break;
            }
            // What the plan worked out comes last in a structure.
            if let Does::Worth = step.does {
                let given = match (&self.computing, frame.computes) {
                    (Some(computing), Some(ty)) => computing.all_recorded(to, ty, index..frame.end),
                    _ => None,
                };
                let Some(given) = given else {
                    break;
                };
                // Where that takes too many steps, nothing is given in the end.
                frame.count += given.unwrap_or_default();
                frame.computes = None;
                self.index = frame.end;
                continue;
            }
            let Some(bytes) = parsed.bytes(input, span) else {
                break;
            };
            let start = to.here() + usize::from(frame.named);
            let column = match step.does {
                Does::Array => column(lowered, parsed, input, index),
                _ => None,
            };
            let named = matches!(step.does, Does::Structure);
            if named || column.is_none() && matches!(step.does, Does::Array) {
                let needs = match &self.computing {
                    Some(computing) if named => {
                        // It is of the type that its first field says.
                        let first = parsed.spans.get(index + 1).filter(|_| span.inside != 0);
                        let first = first.and_then(|first| steps.get(first.field as usize));
                        let asked = || computing.values.needs(index as At + 1);
                        first.map_or_else(asked, |first| *first.needs.get_or_init(asked))
                    }
                    _ => Needs::Nothing,
                };
                let computes = match needs {
                    Needs::Nothing => None,
                    Needs::Itself(ty) => Some(ty),
                    Needs::Around => break,
                };
                if above + frames.len() > MAX_DEPTH + 1 {
                    break;
                }
                let Some(frame) = frames.last_mut() else {
                    break;
                };
                frame.name(to, step);
                self.room.take(to, start)?;
                let opened = match named {
                    true => to.map(),
                    false => to.list(),
                };
                frames.push(Frame {
                    at: index as At + 1,
                    end: after,
                    opened: Some(opened),
                    count: 0,
                    named,
                    computes,
                });
                self.index += 1;
                continue;
            }
            match (step.does, column) {
                (_, Some(column)) => {
                    frame.name(to, step);
                    to.column(column);
                }
                _ if span.inside != 0 => break,
                (Does::Unsigned(prim) | Does::Signed(prim), _) => {
                    let Some(word) = prim.read(bytes) else {
                        break;
                    };
                    frame.name(to, step);
                    match step.does {
                        Does::Signed(_) => to.signed(word as i64),
                        _ => to.unsigned(word),
                    }
                }
                (Does::Bit(down) | Does::Bits(down, _), _) => {
                    let [byte] = bytes else {
                        break;
                    };
                    frame.name(to, step);
                    match step.does {
                        Does::Bits(_, mask) => to.unsigned(u64::from((byte >> down) & mask)),
                        _ => to.bool((byte >> down) & 1 != 0),
                    }
                }
                (Does::Leaf, _) => {
                    frame.name(to, step);
                    let field = &lowered.fields[span.field as usize];
                    value_of(to, lowered, field, bytes).map_err(|wrong| wrong.of(index))?;
                }
                _ => break,
            }
            self.room.take(to, start)?;
            self.index = after;
        }
        Ok(())
    }
}
