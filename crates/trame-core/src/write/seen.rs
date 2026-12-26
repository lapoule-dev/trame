//! A file that is looked at with the expressions of its description.
//!
//! What a file says of itself is worked out once for each time that the file
//! is another, and asked for as often as it takes.

use std::cell::{OnceCell, RefCell};
use std::collections::HashMap;
use std::sync::Arc;

use super::{Rule, Unheld, Writer, rules, sums};
use crate::computed::{Leaf, Read, Reads, Related, Spans, Values, Worked, most_work};
use crate::plan::Parsed;

/// A file, and what its description says of its fields.
pub(super) struct Seen<'v> {
    /// Its bytes and its fields.
    pub file: (&'v [u8], &'v Parsed),
    pub values: Values<'v, Spans<'v>>,
    /// The fields that something may be said of.
    pub reads: Reads<'v>,
    /// Whether the description states relations.
    has_relations: bool,
    rules: OnceCell<Vec<Rule<'v>>>,
    related: OnceCell<Vec<Related<'v>>>,
    /// What each relation asks for.
    worked: RefCell<HashMap<Leaf, Worked>>,
}

impl<'v> Seen<'v> {
    fn new(
        file: (&'v [u8], &'v Parsed),
        values: Values<'v, Spans<'v>>,
        reads: Reads<'v>,
        has_relations: bool,
    ) -> Seen<'v> {
        Seen {
            file,
            values,
            reads,
            has_relations,
            rules: OnceCell::new(),
            related: OnceCell::new(),
            worked: RefCell::default(),
        }
    }

    /// What the expressions say of each field ([`rules`]).
    pub fn rules(&self) -> &[Rule<'v>] {
        self.rules.get_or_init(|| rules(&self.values, &self.reads))
    }

    /// The relations of the fields, in their order.
    pub fn related(&self) -> &[Related<'v>] {
        self.related.get_or_init(|| match self.has_relations {
            true => self.values.related(&self.reads),
            false => Vec::new(),
        })
    }

    /// What a relation asks for.
    pub fn wanted(&self, one: &Related<'v>) -> Worked {
        if let Some(known) = self.worked.borrow().get(&one.leaf) {
            return known.clone();
        }
        let worked = self.values.wanted(one);
        let mut all = self.worked.borrow_mut();
        all.insert(one.leaf, worked.clone());
        worked
    }

    /// How many of the relations hold, and those that do not, each with what
    /// was worked out.
    pub fn not_held(&self) -> (usize, Vec<(Unheld, Worked)>) {
        let mut held = 0;
        let wrong = self.related().iter().filter_map(|one| {
            let worked = self.wanted(one);
            let wanted = worked.wanted.clone().transpose()?;
            let is = self.values.is_worth(one);
            let holds = is.is_ok() && is == wanted;
            held += usize::from(holds);
            let told = || sums::told(one, self.values.text_said(one), is, wanted);
            (!holds).then(|| (told(), worked))
        });
        let wrong = wrong.collect();
        (held, wrong)
    }
}

impl Writer<'_> {
    /// What there is to look at a file with.
    fn values<'v>(&'v self, input: &'v [u8], parsed: &'v Parsed) -> Values<'v, Spans<'v>> {
        let spans = Spans::new(self.lowered, parsed, input, Arc::clone(&self.known));
        let steps = most_work(input.len(), parsed.spans.len());
        let known = Arc::clone(&self.known);
        Values::new(self.library, known, spans, &self.lowered.unread, steps)
    }

    /// Looks at all the fields of a file.
    pub(super) fn seen<'v>(&'v self, file: (&'v [u8], &'v Parsed)) -> Seen<'v> {
        let values = self.values(file.0, file.1);
        let reads = values.all_met();
        Seen::new(file, values, reads, self.library.has_relations())
    }

    /// Looks at a file with how each of its fields was read.
    pub(super) fn look<T>(
        &self,
        input: &[u8],
        parsed: &Parsed,
        with: impl for<'v> FnOnce(&Values<'v, Spans<'v>>, &[Option<Read<'v>>]) -> T,
    ) -> T {
        let values = self.values(input, parsed);
        let reads = values.all_read();
        with(&values, &reads)
    }
}
