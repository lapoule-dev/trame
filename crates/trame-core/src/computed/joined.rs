//! The fields whose bytes an instance joins ([`Joined`](crate::model::Joined)).

use super::turned::Read;
use super::{Handle, Place, Source, Spans, Values, When};
use crate::expr::Value;

impl<'a> Values<'a, Spans<'a>> {
    /// The fields whose bytes an instance joins, in the order they are put
    /// end to end, by their places among those of the run. Nothing when it
    /// joins none, or when an element gives bytes that are no field: an
    /// expression works them out, and they stand nowhere.
    pub(crate) fn joined_from(&self, read: &Read<'a>) -> Option<Vec<usize>> {
        let joined = read.held.attr.joined.as_ref()?;
        let beside = Place {
            within: read.held.by,
            field: None,
            index: None,
            added: false,
            when: When::Unknown,
        };
        let Ok(Value::Obj(array)) = self.settle(|| self.work_out(&joined.of, beside)) else {
            return None;
        };
        let Handle::Array(array) = Handle::of(array) else {
            return None;
        };
        let list = self.holdings.borrow().get(&array).copied()?;
        let mut all = Vec::new();
        for index in 0..self.source.count(array) {
            // The element is `_`, once it is read.
            let at = Place {
                within: list.by,
                field: Some(list.place),
                index: Some(index),
                added: true,
                when: When::Ended(None),
            };
            if let Some(cond) = &joined.cond
                && !self.settle(|| self.holds(cond, at)).ok()?
            {
                continue;
            }
            let Ok(Value::Obj(each)) = self.settle(|| self.work_out(&joined.each, at)) else {
                return None;
            };
            let Handle::Leaf(each) = Handle::of(each) else {
                return None;
            };
            all.push(each as usize - 1);
        }
        Some(all)
    }
}
