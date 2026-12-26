//! How many elements an array had when something asked.
//!
//! The data of a file is worked out once the file is read, and every array
//! has all its elements by then. Kaitai has worked some of it out before, and
//! keeps it: what a structure of the array is handed (`type: p(x.size)`), and
//! an instance that something names where sequences are read. From inside an
//! element, the array has the elements before that one, and no other.
//!
//! What asks stands in an element when the element is a structure around it,
//! or when it is a key of the element itself. Between the two, what is read
//! at the place of an instance, and what an instance computes, is worked out
//! when something asks for the instance: once the array is read, where
//! nothing that is read with it names one of that name. Where something
//! does, when it did is not known here, and neither is what the array was:
//! the value is told, as is one that depends on where a stream stands
//! (`streams`).

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use super::names::{asked_by, asked_by_instance, each_name};
use super::{At, EvalError, Holding, Place, Source, Values, When, unsupported};
use crate::expr::Expr;
use crate::model::{Attr, Instance, InstanceBody, What};

/// The names of what may be asked for while an array is read.
pub(super) type Asked = Arc<HashSet<String>>;

impl<'a, S: Source> Values<'a, S> {
    /// How many elements of an array were read when an expression that
    /// stands at a place asked for them.
    pub(super) fn count_for(&self, array: At, from: Place) -> Result<usize, EvalError> {
        let count = || self.count(array);
        let Some(held) = self.holdings.borrow().get(&array).copied() else {
            return count();
        };
        // What asks, from the inside out: a structure, the place of the field
        // that is read there, and the element of it.
        let mut at = from.within;
        let mut field = match from.when {
            When::Asked(index) => {
                let after = self.ty(self.structure(at).ty).seq.len();
                Some((after + index, None))
            }
            _ => from.field.map(|place| {
                let before = |index: usize| index + usize::from(from.added);
                (place, from.index.map(before))
            }),
        };
        let mut unsure = false;
        let mut is_ended = matches!(from.when, When::Ended(_));
        loop {
            if let Some((place, index)) = field {
                if (at, place) == (held.by, held.place) {
                    return match index {
                        Some(_) if unsure => unsupported("array that was being read when asked"),
                        // The one that was just read is there.
                        Some(index) if is_ended => Ok(index + 1),
                        Some(index) => Ok(index),
                        None => count(),
                    };
                }
                let ty = self.ty(self.structure(at).ty);
                if let Some(instance) = place.checked_sub(ty.seq.len()) {
                    let asked = self.asked_with(held);
                    match asked.contains(&ty.instances[instance].id) {
                        true => unsure = true,
                        false => return count(),
                    }
                }
            }
            if at == held.by {
                return count();
            }
            self.spend(1)?;
            let Some(around) = self.structure(at).held else {
                return count();
            };
            at = around.by;
            field = Some((around.place, around.index));
            is_ended = false;
        }
    }

    /// What may be asked for while an array is read: what its keys name and
    /// the sequences of the types that are read in it, what the instances of
    /// those names do, and so on.
    fn asked_with(&self, held: Holding<'a>) -> Asked {
        let array = (self.structure(held.by).ty, held.place);
        if let Some(known) = self.asked_with.borrow().get(&array) {
            return Arc::clone(known);
        }
        let of = || self.asked_while(array.0, held.attr);
        let names = self.known.about().asked_with(array, of);
        let mut known = self.asked_with.borrow_mut();
        known.insert(array, Arc::clone(&names));
        names
    }

    /// The same for a field of this type.
    fn asked_while(&self, from: usize, attr: &'a Attr) -> HashSet<String> {
        let mut instances: HashMap<&str, Vec<(usize, &'a Instance)>> = HashMap::new();
        for (ty, node) in self.tree.nodes().iter().enumerate() {
            for one in &node.ty.instances {
                instances.entry(&one.id).or_default().push((ty, one));
            }
        }
        let mut names = HashSet::new();
        let mut types = HashSet::new();
        let mut exprs: Vec<&'a Expr> = Vec::new();
        let mut attrs: Vec<(usize, &'a Attr)> = vec![(from, attr)];
        loop {
            if let Some((from, attr)) = attrs.pop() {
                exprs.extend(asked_by(attr).all());
                let read = match &attr.what {
                    What::Switch(choice) => choice.cases.iter().map(|(_, what)| what).collect(),
                    what => vec![what],
                };
                for ty in read.into_iter().filter_map(|what| self.reads(from, what)) {
                    if types.insert(ty) {
                        attrs.extend(self.ty(ty).seq.iter().map(|attr| (ty, attr)));
                    }
                }
            } else if let Some(expr) = exprs.pop() {
                let mut new = Vec::new();
                each_name(expr, &mut |name, _| {
                    if names.insert(name) {
                        new.extend(instances.get(name).into_iter().flatten());
                    }
                });
                for (ty, one) in new {
                    exprs.extend(asked_by_instance(one));
                    if let InstanceBody::Read { attr, .. } = &one.body {
                        attrs.push((ty, attr));
                    }
                }
            } else {
                break;
            }
        }
        names.into_iter().map(str::to_string).collect()
    }
}
