//! The relations of a description in a file: which do not hold, and what
//! has to change for them to, in one that is written.
//!
//! A length, a count or a place is followed as what a size says is: when the
//! field is not what is measured, it is written again. A checksum waits for
//! all of those to have settled. Each is worked out over the bytes as they
//! stand, so one over a region that holds others is worked out again once
//! they have changed: from the inside out, until nothing moves.
//!
//! Nothing is put right, or left wrong, without a word:
//!
//! - a value that is given to a field has to be the one that its relation
//!   says: another is refused, with both ([`Refused::Unlike`]);
//! - a relation that did not hold before the change is told
//!   ([`Written::unheld`](super::Written::unheld)). Its field is left as it
//!   is while nothing that it measures changes, and is worked out again when
//!   something does;
//! - what a field has to be and cannot be worked out is refused, unless it
//!   could not be before and what it measures is the same.
//!
//! In a file that is made from its values there is no before. A value that is
//! given and is not what its relation says is another one than what follows
//! from the rest ([`super::Made::same`]), unless it is known not to have been
//! that in the file that it comes from ([`super::Left::unheld`]); and one that
//! cannot be worked out is what was given, and is told.

use std::collections::{BTreeMap, HashMap};

use super::spliced::Moved;
use super::{By, Edit, Leaf, Put, Refused, Was, Writer, digits_like};
use crate::computed::{Read, Related, Spans, Values, Worked, Worth};
use crate::expr::EvalError;
use crate::plan::Parsed;

/// A relation that does not hold in a file, or that is not known to.
#[derive(Clone, Debug, PartialEq)]
pub struct Unheld {
    /// The field, by its place among those of the run.
    pub field: usize,
    /// Which of its numbers, for an array of numbers that is one field.
    pub number: Option<usize>,
    /// Whether it says a checksum.
    pub is_checksum: bool,
    /// What the field is, or why that is not known.
    pub is: Result<Put, String>,
    /// What it should be, or why that cannot be worked out.
    pub wanted: Result<Put, String>,
}

/// Which fields stay what they are although their relation does not hold.
#[derive(Clone)]
pub(super) enum Stays {
    /// In a file that changes: those of which that was so before, while what
    /// they measure is the same.
    Before(HashMap<Leaf, Worked>),
    /// In a file that is made: those that are known for it, with what their
    /// relation asked for.
    Known(HashMap<Leaf, String>),
    /// All of them.
    All,
}

impl Stays {
    pub(super) fn before(not_held: &[(Unheld, Worked)]) -> Stays {
        let leaf = |one: &Unheld| (one.field, one.number);
        let all = not_held
            .iter()
            .map(|(one, worked)| (leaf(one), worked.clone()));
        Stays::Before(all.collect())
    }

    /// The same once the places of the fields moved.
    pub(super) fn moved(self, moved: &Moved) -> Stays {
        match self {
            Stays::Before(all) => Stays::Before(moved.leaves(all)),
            Stays::Known(all) => Stays::Known(moved.leaves(all)),
            Stays::All => Stays::All,
        }
    }

    fn stays<'v>(
        &self,
        values: &Values<'v, Spans<'v>>,
        one: &Related<'v>,
        worked: &Worked,
    ) -> bool {
        match self {
            Stays::Before(all) => (all.get(&one.leaf)).is_some_and(|old| worked.is_still(old)),
            Stays::Known(all) => all.get(&one.leaf).is_some_and(|old| {
                let wanted = worked.wanted.clone().ok().flatten();
                let wanted = wanted.map(|worth| put(worth, one, values.text_said(one).as_deref()));
                wanted.is_some_and(|wanted| said(&wanted) == *old)
            }),
            Stays::All => true,
        }
    }
}

/// A number, a text or bytes, as a text.
pub(super) fn said(put: &Put) -> String {
    match put {
        Put::Str(text) => text.clone(),
        Put::Bytes(bytes) => bytes.iter().map(|byte| format!("{byte:02x}")).collect(),
        Put::Int(number) => number.to_string(),
        other => format!("{other:?}"),
    }
}

impl Writer<'_> {
    /// Those of the fields of a file that is made that stay what they are, of
    /// those that did not hold in the file they come from: the ones that are
    /// what they were.
    pub(super) fn known(
        &self,
        (input, parsed): (&[u8], &Parsed),
        unheld: &HashMap<Leaf, &(String, String)>,
    ) -> Stays {
        if unheld.is_empty() {
            return Stays::Known(HashMap::new());
        }
        self.look(input, parsed, |values, reads| {
            let related = values.related(reads);
            let known = related.iter().filter_map(|one| {
                let (was, wanted) = unheld.get(&one.leaf)?;
                let is = is(one, values.text_said(one).as_deref(), values.is_worth(one));
                (said(&is.ok()?) == *was).then(|| (one.leaf, wanted.clone()))
            });
            Stays::Known(known.collect())
        })
    }

    /// Of these fields, those that a relation says, or why the first that one
    /// should say cannot be worked out.
    pub(super) fn related(
        &self,
        (input, parsed): (&[u8], &Parsed),
        fields: &[usize],
    ) -> Result<Vec<usize>, Refused> {
        if !self.library.has_relations() {
            return Ok(Vec::new());
        }
        self.look(input, parsed, |values, reads| {
            let mut all = Vec::new();
            for one in values.related(reads) {
                if fields.contains(&one.leaf.0) {
                    match values.wanted(&one).wanted {
                        Ok(Some(_)) => all.push(one.leaf.0),
                        Ok(None) => {}
                        Err(why) => return Err(unknown(&one, &why)),
                    }
                }
            }
            Ok(all)
        })
    }

    /// The relations that the description states and that do not hold in a
    /// file, in the order of its fields: [`Unheld`]. The file is what the
    /// description says all the same.
    pub fn unheld(&self, input: &[u8], parsed: &Parsed) -> Vec<Unheld> {
        self.relations(input, parsed).1
    }

    /// How many of the relations that the description states hold in a file,
    /// and those that do not.
    pub fn relations(&self, input: &[u8], parsed: &Parsed) -> (usize, Vec<Unheld>) {
        let (held, unheld) = self.not_held(input, parsed);
        (held, unheld.into_iter().map(|(unheld, _)| unheld).collect())
    }

    /// The same, each with what was worked out.
    pub(super) fn not_held(&self, input: &[u8], parsed: &Parsed) -> (usize, Vec<(Unheld, Worked)>) {
        if !self.library.has_relations() {
            return (0, Vec::new());
        }
        self.look(input, parsed, |values, reads| {
            let (related, mut held) = (values.related(reads), 0);
            let wrong = related.iter().filter_map(|one| {
                let worked = values.wanted(one);
                let wanted = worked.wanted.clone().transpose()?;
                let is = values.is_worth(one);
                let holds = is.is_ok() && is == wanted;
                held += usize::from(holds);
                (!holds).then(|| (told(one, values.text_said(one), is, wanted), worked))
            });
            let wrong = wrong.collect();
            (held, wrong)
        })
    }

    /// Changes the fields that are not what their relation says once the file
    /// is laid out. It gives one of them, or nothing when none changed.
    ///
    /// `settled`: every size, count and position is what it has to be.
    pub(super) fn relate<'v>(
        &self,
        (values, reads): (&Values<'v, Spans<'v>>, &[Option<Read<'v>>]),
        was: &Was,
        settled: bool,
        edits: &mut BTreeMap<Leaf, Edit>,
    ) -> Result<Option<usize>, Refused> {
        let stays = &was.stays;
        // Without a change every relation is what it was.
        let is_same = edits.is_empty() && !was.is_other && matches!(stays, Stays::Before(_));
        if is_same || !self.library.has_relations() {
            return Ok(None);
        }
        let all = values.related(reads);
        let by_hand = |one: &Related<'_>, edits: &BTreeMap<Leaf, Edit>| {
            edits.get(&one.leaf).is_some_and(Edit::is_by_hand)
        };
        for sums in [false, true] {
            let mut moved = None;
            if sums && !settled {
                return Ok(None);
            }
            for one in (all.iter()).filter(|one| one.relation.is_checksum() == sums) {
                if !by_hand(one, edits) && follow(values, one, stays, settled, edits)? {
                    moved = Some(one.leaf.0);
                }
            }
            if moved.is_some() {
                return Ok(moved);
            }
        }
        // All that follows is known: what was given has to agree with it.
        for one in all.iter().filter(|one| by_hand(one, edits)) {
            let wanted = match values.wanted(one).wanted {
                Ok(Some(wanted)) => wanted,
                Ok(None) => continue,
                Err(why) => return Err(unknown(one, &why)),
            };
            if values.is_worth(one).as_ref() != Ok(&wanted) {
                return Err(Refused::Unlike {
                    field: one.leaf.0,
                    number: one.leaf.1,
                    is_checksum: one.relation.is_checksum(),
                    is_given: true,
                    is: edits[&one.leaf].to.clone(),
                    wanted: put(wanted, one, values.text_said(one).as_deref()),
                });
            }
        }
        Ok(None)
    }
}

/// Changes a field that is not what its relation says, and says whether it
/// did.
fn follow<'v>(
    values: &Values<'v, Spans<'v>>,
    one: &Related<'v>,
    stays: &Stays,
    settled: bool,
    edits: &mut BTreeMap<Leaf, Edit>,
) -> Result<bool, Refused> {
    let worked = values.wanted(one);
    let by = By::Relation;
    let edited = edits.get(&one.leaf);
    let is_ours = edited.is_some_and(|edit| edit.is_by(by));
    // Where it is not stated, and where it is as wrong as it was, the field
    // is what it was.
    if worked.wanted == Ok(None) || stays.stays(values, one, &worked) {
        if is_ours {
            edits.remove(&one.leaf);
        }
        return Ok(is_ours);
    }
    let wanted = match worked.wanted {
        Ok(Some(wanted)) => wanted,
        // What is not settled yet may be why.
        Err(why) if settled && matches!(stays, Stays::Before(_)) => {
            return Err(unknown(one, &why));
        }
        Ok(None) | Err(_) => return Ok(false),
    };
    if values.is_worth(one).as_ref() == Ok(&wanted) {
        return Ok(false);
    }
    let number = match wanted {
        Worth::Number(number) | Worth::Digits(number) => Some(number),
        Worth::Bytes(_) => None,
    };
    let to = put(wanted, one, values.text_said(one).as_deref());
    // A size may take several, of which this one.
    let is_taken = |edit: &Edit| number.is_some_and(|to| edit.against(by, to).is_none());
    match edited {
        // It was given that, and is not worth it once it is laid out.
        Some(edit) if is_ours && edit.to == to => {
            return Err(Refused::Value {
                field: one.leaf.0,
                why: "it cannot say what its relation asks for".into(),
            });
        }
        Some(edit) if !is_ours && !is_taken(edit) => {
            // What said that is not laid out yet, or says something else in
            // its turn.
            if !settled {
                return Ok(false);
            }
            return Err(Refused::Unlike {
                field: one.leaf.0,
                number: one.leaf.1,
                is_checksum: one.relation.is_checksum(),
                is_given: false,
                is: edit.to.clone(),
                wanted: to,
            });
        }
        _ => {}
    }
    let edit = edits.entry(one.leaf).or_default();
    edit.takes(by, to, number.unwrap_or_default(), None);
    Ok(true)
}

fn unknown(one: &Related<'_>, why: &EvalError) -> Refused {
    Refused::Value {
        field: one.leaf.0,
        why: format!("what it has to be cannot be worked out: {why}"),
    }
}

/// What a field is. Digits are told as the text that they are, and so is what
/// stands there and is no number.
fn is(
    one: &Related<'_>,
    text: Option<&str>,
    is: Result<Worth, EvalError>,
) -> Result<Put, EvalError> {
    match text {
        Some(text) => Ok(Put::Str(text.into())),
        None => Ok(put(is?, one, None)),
    }
}

fn told(
    one: &Related<'_>,
    text: Option<String>,
    is: Result<Worth, EvalError>,
    wanted: Result<Worth, EvalError>,
) -> Unheld {
    let put = |worth: Worth| put(worth, one, text.as_deref());
    let (field, number) = one.leaf;
    Unheld {
        field,
        number,
        is_checksum: one.relation.is_checksum(),
        is: self::is(one, text.as_deref(), is).map_err(|why| why.to_string()),
        wanted: wanted.map(put).map_err(|why| why.to_string()),
    }
}

/// The value that a field is given to be worth something. A number in digits
/// takes the place of those that the text has: with the zeros or the spaces
/// that these start with, and what follows them.
fn put(worth: Worth, one: &Related<'_>, text: Option<&str>) -> Put {
    let number = match worth {
        Worth::Number(number) => return Put::Int(number),
        Worth::Bytes(bytes) => return Put::Bytes(bytes),
        Worth::Digits(number) => number,
    };
    let old = text.unwrap_or_default();
    let mut text = digits_like(old, number, one.relation.base.unwrap_or(10));
    let after = old.len() - old.trim_end_matches(['\0', ' ']).len();
    // Digits that need the place of what follows take it.
    let after = after.min(old.len().saturating_sub(text.len()));
    text.push_str(&old[old.len() - after..]);
    Put::Str(text)
}
