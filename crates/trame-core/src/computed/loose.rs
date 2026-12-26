//! Types that the description does not define, as expressions see them: what
//! a function found there says by itself what it holds, and nothing says it
//! before.
//!
//! A part of it that is a number, text, bytes or a boolean is that value.
//! Any other is handed out as a place: a structure and a list, which are
//! asked for their members and their elements, and what is written otherwise
//! than its value is, a number with a name and a float of four bytes. What
//! was not found is an error where it is asked for, as an element past the
//! end of an array is.

use std::rc::Rc;

use super::told::Seen;
use super::{At, Evaluated, Holding, LOOSE, NOTHING, Source, Values, handle};
use super::{deeper, invalid, unsupported};
use crate::expr::{self, EvalError, Value};
use crate::found::{Found, Item, Kind};

/// A part of what was found of a type.
#[derive(Clone)]
pub(super) struct Loose {
    /// The field that holds the type, and all that was found of it.
    field: At,
    found: Rc<Found>,
    /// Where this part is there.
    place: usize,
    up: Up,
}

/// What a part is of what holds it.
#[derive(Clone)]
enum Up {
    /// All that was found.
    Whole,
    /// The member of this name, of the part at this place.
    Member(At, String),
    /// The element of this number.
    Element(At, usize),
}

impl Loose {
    fn item(&self) -> Item<'_> {
        self.found.part(self.place)
    }
}

impl<'a, S: Source> Values<'a, S> {
    /// What a field holds that is of a type which nothing defines.
    pub(super) fn opaque(&self, at: At, held: Holding<'a>) -> Evaluated {
        let known = self.founds.borrow().get(&at).cloned();
        let found = match known {
            Some(found) => found,
            None => {
                let Some(found) = self.source.found(at) else {
                    return unsupported("type that the description does not define");
                };
                self.spend(found.size())?;
                let found = Rc::new(found);
                self.founds.borrow_mut().insert(at, Rc::clone(&found));
                self.holdings.borrow_mut().insert(at, held);
                found
            }
        };
        self.part(at, &found, found.root(), Up::Whole)
    }

    /// The value of a part, or the place that is handed out for it.
    fn part(&self, field: At, found: &Rc<Found>, item: Item, up: Up) -> Evaluated {
        Ok(match item.kind() {
            Kind::Null => Value::Obj(NOTHING),
            Kind::Bool(value) => Value::Bool(value),
            Kind::Int(value) => Value::Int(value),
            Kind::Float(value) => Value::Float(value),
            Kind::Text(value) => {
                self.spend(value.len())?;
                Value::Str(value.into())
            }
            Kind::Bytes(value) => {
                self.spend(value.len())?;
                Value::Bytes(value.into())
            }
            _ => {
                let place = found.place(item);
                let mut places = self.loose_at.borrow_mut();
                let mut loose = self.loose.borrow_mut();
                let at = *places.entry((field, place)).or_insert_with(|| {
                    loose.push(Loose {
                        field,
                        found: Rc::clone(found),
                        place,
                        up,
                    });
                    loose.len() as At - 1
                });
                handle(LOOSE, at)
            }
        })
    }

    fn loose(&self, at: At) -> Loose {
        self.loose.borrow()[at as usize].clone()
    }

    /// A member of a part, as an expression names it.
    pub(super) fn loose_member(&self, at: At, name: &str) -> Evaluated {
        let one = self.loose(at);
        match one.item().kind() {
            Kind::Structure(_) if name.starts_with('_') => {
                unsupported(format!("`{name}` of a type that is not defined"))
            }
            Kind::Structure(held) => {
                for (known, item) in held.members() {
                    self.spend(1)?;
                    if known == name {
                        let up = Up::Member(at, name.into());
                        return self.part(one.field, &one.found, item, up);
                    }
                }
                invalid(format!("`{name}`, which was not found"))
            }
            Kind::List(held) => {
                let count = held.elements().count();
                self.spend(count)?;
                match name {
                    "size" | "length" => Ok(Value::Int(count as i128)),
                    "first" if count > 0 => self.loose_element(at, 0),
                    "last" if count > 0 => self.loose_element(at, count - 1),
                    _ => expr::method(self.given(handle(LOOSE, at))?, name, &[]),
                }
            }
            _ => expr::method(self.whole(handle(LOOSE, at))?, name, &[]),
        }
    }

    /// How many elements a part has, when it is a list.
    pub(super) fn loose_count(&self, at: At) -> Option<usize> {
        match self.loose(at).item().kind() {
            Kind::List(held) => Some(held.elements().count()),
            _ => None,
        }
    }

    /// An element of a part that is a list, one that is there.
    pub(super) fn loose_element(&self, at: At, index: usize) -> Evaluated {
        let one = self.loose(at);
        self.spend(index + 1)?;
        let Kind::List(held) = one.item().kind() else {
            return unsupported("element of what is no list");
        };
        match held.elements().nth(index) {
            Some(item) => self.part(one.field, &one.found, item, Up::Element(at, index)),
            None => unsupported("element that is not there"),
        }
    }

    /// The elements of a part that is a list, places as they are handed out.
    fn loose_elements(&self, at: At) -> Result<Vec<Value>, EvalError> {
        let one = self.loose(at);
        let Kind::List(held) = one.item().kind() else {
            return Ok(Vec::new());
        };
        let elements = held.elements().enumerate();
        let element = |(index, item)| {
            self.spend(1)?;
            self.part(one.field, &one.found, item, Up::Element(at, index))
        };
        elements.map(element).collect()
    }

    /// The value of a part that was handed out as a place, in so many lists:
    /// a structure stays one.
    pub(super) fn loose_value(&self, at: At, lists: usize) -> Evaluated {
        match self.loose(at).item().kind() {
            Kind::Named { value, .. } => Ok(Value::Int(value)),
            Kind::Single(value) => Ok(Value::Float(value.into())),
            Kind::List(_) => {
                deeper(lists)?;
                let items = self.loose_elements(at)?.into_iter();
                let given = items.map(|item| self.given_within(item, lists + 1));
                Ok(Value::Array(given.collect::<Result<_, _>>()?))
            }
            Kind::Undecoded { encoding, .. } => {
                let named = encoding.map_or("in no encoding".into(), |name| format!("in {name}"));
                unsupported(format!("text {named}, which trame gives as bytes"))
            }
            Kind::Path(_) => unsupported("structure that stands elsewhere in what was found"),
            _ => Ok(handle(LOOSE, at)),
        }
    }

    /// Whether a part is all that was found of this type.
    pub(super) fn loose_is(&self, at: At, ty: usize) -> Result<bool, EvalError> {
        let one = self.loose(at);
        if !matches!(one.up, Up::Whole) {
            return Ok(false);
        }
        let held = self.holdings.borrow()[&one.field];
        self.case(one.field, held)?;
        let read = self.said_at(one.field, held);
        let read = read.and_then(|(by, what)| self.reads(self.structure(by).ty, what));
        Ok(read == Some(ty))
    }

    /// What a part is called in a message.
    pub(super) fn loose_shown(&self, at: At) -> &'static str {
        match self.loose(at).item().kind() {
            Kind::Structure(_) => "a structure",
            Kind::List(_) => "an array",
            _ => "a value",
        }
    }

    /// The names that lead to a part from the structure that has the field,
    /// the last one first, and what holds that field.
    fn loose_names(&self, mut at: At) -> Result<(Vec<String>, Holding<'a>), EvalError> {
        let mut names = Vec::new();
        loop {
            self.spend(1)?;
            let one = self.loose(at);
            match one.up {
                Up::Whole => return Ok((names, self.holdings.borrow()[&one.field])),
                Up::Member(by, name) => {
                    names.push(name);
                    at = by;
                }
                Up::Element(by, index) => {
                    names.push(index.to_string());
                    at = by;
                }
            }
        }
    }

    /// What a part that was handed out is, for what writes it.
    pub(super) fn loose_seen(
        &self,
        at: At,
        path: impl FnOnce(Holding<'a>) -> Result<String, EvalError>,
    ) -> Result<Seen, EvalError> {
        let one = self.loose(at);
        let inside = match one.item().kind() {
            Kind::Structure(_) => None,
            Kind::Path(inside) => Some(inside.to_string()),
            Kind::List(_) => {
                let items = Value::Array(self.loose_elements(at)?);
                return Ok(Seen::Kept(Rc::new(items)));
            }
            _ => return Ok(Seen::Found(Rc::clone(&one.found), one.place)),
        };
        // What stands elsewhere is named from all that was found.
        let from = match inside {
            Some(_) => self.loose_at.borrow().get(&(one.field, 0)).copied(),
            None => Some(at),
        };
        let (mut names, held) = self.loose_names(from.unwrap_or(at))?;
        names.push(path(held)?);
        names.reverse();
        names.extend(inside.filter(|inside| !inside.is_empty()));
        Ok(Seen::Structure(names.join("/")))
    }
}
