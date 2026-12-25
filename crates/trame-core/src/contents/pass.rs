//! The values of a file, told straight from the fields that a run found.
//!
//! [`contents`](super::contents) makes a list of the values, which is then
//! looked at. Where each value is one field, or a number that the plan worked
//! out, that list says nothing more than the fields do: [`Pass`] goes through
//! them once, and tells each value as it comes to it.

use std::collections::{HashMap, HashSet};
use std::ops::Range;

use super::does::Does;
use super::leaf::{kind_of, named, worth};
use super::{Column, Event, Kind};
use crate::computed::Known;
use crate::lower::{Field, Lowered, Reading, Worth};
use crate::plan::{MAX_DEPTH, Parsed};

/// What a pass does with each field of a plan. It is made once for all the
/// files that the plan reads.
#[derive(Clone, Debug)]
pub struct Pass {
    steps: Vec<Step>,
    /// Whether some type computes a value.
    computes: bool,
}

#[derive(Clone, Debug)]
struct Step {
    name: Box<str>,
    does: Does,
    /// Its number among the instances of its type, and whether it is told
    /// after the fields that follow it.
    instance: usize,
    waits: bool,
    /// How many values a structure of which this is the first field computes.
    /// Nothing when it is not known.
    computes: Option<usize>,
}

/// What was told before a pass came to what it does not tell.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Stopped {
    /// How many events.
    pub told: usize,
}

/// A structure or an array that is being told.
struct Frame {
    /// The place after its last field.
    end: usize,
    named: bool,
    /// How many computed values are still to be told in it.
    computes: usize,
    /// Where those of its fields that wait start among all that do, and the
    /// one that is told next.
    waits: usize,
    turn: usize,
}

impl Pass {
    /// Nothing when some field of the plan stands for something that is to be
    /// made of others, or when the plan never works out some value that the
    /// description computes.
    pub fn of(lowered: &Lowered, known: Option<&Known>) -> Option<Pass> {
        if known.is_some_and(|known| !known.records_all(lowered)) {
            return None;
        }
        let computed = |field| match known {
            Some(known) => Some(known.computed(known.holder(field)?)),
            None => Some(&[][..]),
        };
        let of_type = |index: usize| {
            let path = lowered.plan.fields.get(index)?;
            path.rsplit_once('/').map(|(ty, _)| ty)
        };
        let is_worth = |field: &Field| matches!(field.reading, Reading::Worth(_));
        // The numbers that a type computes come after its fields, one after
        // the other as the plan has them. They wait only where that is not
        // the order of its instances, or where some of these are read.
        let mut last: HashMap<_, usize> = HashMap::new();
        let mut mixed = HashSet::new();
        for (index, field) in lowered.fields.iter().enumerate() {
            if let Some(instance) = field.instance {
                let before = last.insert(of_type(index), instance);
                if !is_worth(field) || before.is_some_and(|before| before > instance) {
                    mixed.insert(of_type(index));
                }
            }
        }
        let steps = lowered.fields.iter().enumerate().map(|(index, field)| {
            let does = match field.reading {
                // What a text gathers is made of pieces that mean something.
                Reading::Means(_) | Reading::Opaque | Reading::Found => return None,
                // A value that was given for a parameter is not in the data.
                Reading::Worth(_)
                    if !computed(index)
                        .is_some_and(|all| all.iter().any(|one| field.instance == Some(*one))) =>
                {
                    Does::Nothing
                }
                _ => Does::of(field),
            };
            Some(Step {
                name: field.name.as_str().into(),
                does,
                instance: field.instance.unwrap_or_default(),
                waits: field.instance.is_some() && mixed.contains(&of_type(index)),
                computes: computed(index).map(<[usize]>::len),
            })
        });
        Some(Pass {
            steps: steps.collect::<Option<_>>()?,
            computes: known.is_some(),
        })
    }

    /// Tells the values of `input`: the same, in the same order, as
    /// [`Item::tell`](super::Item::tell) of what [`contents`](super::contents)
    /// gives, or [`with_computed`](super::with_computed) when the pass knows
    /// what is computed. `parsed` is what an engine found in `input` with the
    /// plan of `lowered`.
    ///
    /// It stops where a value is to be made, where the plan did not work out
    /// one, and where a field is not one of a run over `input`. The others are
    /// then to be told from what those functions give, without those that were
    /// told ([`Stopped::told`]).
    #[inline]
    pub fn tell<'a>(
        &'a self,
        lowered: &'a Lowered,
        parsed: &'a Parsed,
        input: &'a [u8],
        to: &mut impl FnMut(Event<'a>),
    ) -> Result<(), Stopped> {
        let mut told = 0;
        let all = self.all(lowered, parsed, input, |event| {
            told += 1;
            to(event);
        });
        all.ok_or(Stopped { told })
    }

    #[inline]
    fn all<'a>(
        &'a self,
        lowered: &'a Lowered,
        parsed: &'a Parsed,
        input: &'a [u8],
        mut tell: impl FnMut(Event<'a>),
    ) -> Option<()> {
        let run = parsed.recorded();
        let mut frame = self.structure(parsed, 0..run.spans.len(), 0)?;
        // What is around it, outermost first.
        let mut around: Vec<Frame> = Vec::with_capacity(16);
        // The instances that wait for the end of the fields of what holds
        // them, each with its number among those of its type and its place.
        let mut waiting: Vec<(usize, usize)> = Vec::new();
        let mut index = 0;
        tell(Event::Map);
        loop {
            let at = if index < frame.end {
                index
            } else if frame.turn < waiting.len() {
                if frame.turn == frame.waits {
                    waiting[frame.waits..].sort_unstable();
                }
                frame.turn += 1;
                waiting[frame.turn - 1].1
            } else {
                // One was not worked out: only what works out the others can
                // say why, or that it is not to be there.
                if frame.computes > 0 {
                    return None;
                }
                tell(Event::Close);
                waiting.truncate(frame.waits);
                frame = match around.pop() {
                    Some(last) => last,
                    None => return Some(()),
                };
                if frame.turn > frame.waits {
                    index = frame.end;
                }
                continue;
            };
            let span = run.spans.get(at)?;
            let step = self.steps.get(span.field as usize)?;
            let inside = at + 1..(at + 1).saturating_add(span.inside as usize);
            if inside.end > frame.end {
                return None;
            }
            if index < frame.end {
                index = inside.end;
                if frame.named && step.waits {
                    waiting.push((step.instance, at));
                    continue;
                }
            }
            if step.does == Does::Nothing {
                if !inside.is_empty() {
                    return None;
                }
                continue;
            }
            if frame.named {
                tell(Event::Key(Kind::Str(&step.name)));
            }
            let open = match step.does {
                Does::Structure => {
                    let open = self.structure(parsed, inside.clone(), waiting.len())?;
                    tell(Event::Map);
                    open
                }
                Does::Array => match self.column(parsed, input, inside.clone()) {
                    Some(column) => {
                        tell(Event::Column(column));
                        continue;
                    }
                    None => {
                        tell(Event::List);
                        Frame {
                            end: inside.end,
                            named: false,
                            computes: 0,
                            waits: waiting.len(),
                            turn: waiting.len(),
                        }
                    }
                },
                _ if !inside.is_empty() => return None,
                Does::Unsigned(prim) => {
                    let word = prim.read(run.bytes(input, span)?)?;
                    tell(Event::Value(Kind::Int(word.into())));
                    continue;
                }
                Does::Bits(down, mask) => {
                    let [byte] = run.bytes(input, span)? else {
                        return None;
                    };
                    tell(Event::Value(Kind::Int(((byte >> down) & mask).into())));
                    continue;
                }
                Does::Worth(kind) => {
                    frame.computes = frame.computes.checked_sub(1)?;
                    match kind {
                        // Most are.
                        Worth::Int => tell(Event::Value(worth(Worth::Int, span.start))),
                        kind => tell(Event::Value(worth(kind, span.start))),
                    }
                    continue;
                }
                Does::Named => {
                    frame.computes = frame.computes.checked_sub(1)?;
                    let field = lowered.fields.get(span.field as usize)?;
                    let number = worth(Worth::Int, span.start);
                    tell(Event::Value(named(lowered, field, number)));
                    continue;
                }
                Does::Leaf => {
                    let field = lowered.fields.get(span.field as usize)?;
                    let bytes = run.bytes(input, span)?;
                    tell(Event::Value(kind_of(lowered, field, bytes).ok()??));
                    continue;
                }
                does => {
                    tell(Event::Value(does.kind_of(run.bytes(input, span)?)?));
                    continue;
                }
            };
            if around.len() >= MAX_DEPTH {
                return None;
            }
            around.push(std::mem::replace(&mut frame, open));
            index = inside.start;
        }
    }

    /// The elements of an array that holds these fields, when they are one.
    #[inline]
    fn column<'a>(
        &self,
        parsed: &'a Parsed,
        input: &'a [u8],
        inside: Range<usize>,
    ) -> Option<Column<'a>> {
        let span = parsed.spans.get(inside.start)?;
        match self.steps.get(span.field as usize)?.does {
            Does::Column(prim) if inside.len() == 1 => {
                Some(Column::new(prim, parsed.bytes(input, span)?))
            }
            _ => None,
        }
    }

    /// A structure that holds these fields: it is of the type that the first
    /// one says. One that holds none may be of any.
    #[inline]
    fn structure(&self, parsed: &Parsed, inside: Range<usize>, waits: usize) -> Option<Frame> {
        let first = parsed
            .spans
            .get(inside.start)
            .filter(|_| !inside.is_empty());
        let computes = match first {
            Some(first) => self.steps.get(first.field as usize)?.computes,
            None if self.computes => return None,
            None => Some(0),
        };
        Some(Frame {
            end: inside.end,
            named: true,
            computes: computes?,
            waits,
            turn: waits,
        })
    }
}
