//! A file that is looked at with the expressions of its description.
//!
//! What a file says of itself is worked out once for each time that the file
//! is another, and asked for as often as it takes.

use std::cell::{OnceCell, RefCell};
use std::collections::HashMap;
use std::sync::Arc;

use super::{Rule, Unheld, Writer, rules, sums};
use crate::computed::{
    Leaf, Looked, Read, Reads, Related, Sought, Spans, Values, Worked, most_work,
};
use crate::plan::Parsed;

/// A file, and what its description says of its fields.
pub(super) struct Seen<'v> {
    /// Its bytes and its fields.
    pub file: (&'v [u8], &'v Parsed),
    pub values: Values<'v, Spans<'v>>,
    /// What was looked for in it, and the fields that are that: nothing when
    /// only the evaluator says which.
    looked: Looked,
    sought: Option<Sought<'v>>,
    /// All the fields that something may be said of.
    reads: OnceCell<Reads<'v>>,
    wrong: OnceCell<Vec<Rule<'v>>>,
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
        looked: Looked,
        sought: Option<Sought<'v>>,
        has_relations: bool,
    ) -> Seen<'v> {
        Seen {
            file,
            values,
            looked,
            sought,
            has_relations,
            reads: OnceCell::new(),
            wrong: OnceCell::new(),
            rules: OnceCell::new(),
            related: OnceCell::new(),
            worked: RefCell::default(),
        }
    }

    /// All the fields that something may be said of.
    pub fn reads(&self) -> &Reads<'v> {
        self.reads.get_or_init(|| self.values.all_met())
    }

    /// Those that hold something that was looked for, and maybe others.
    fn that<'s>(
        &'s self,
        what: Looked,
        of: impl Fn(&'s Sought<'v>) -> &'s Reads<'v>,
    ) -> &'s Reads<'v> {
        match &self.sought {
            Some(sought) if self.looked.has(what) => of(sought),
            _ => self.reads(),
        }
    }

    /// Those that are decoded, and maybe others.
    pub fn decoded(&self) -> &Reads<'v> {
        self.that(Looked::KEYS, |sought| &sought.keys)
    }

    /// What the expressions say of each field ([`rules`]).
    pub fn rules(&self) -> &[Rule<'v>] {
        self.rules.get_or_init(|| rules(&self.values, self.reads()))
    }

    /// How many fields the evaluator is asked of, for what is not so.
    pub fn suspects(&self) -> usize {
        self.that(Looked::RULES, |sought| &sought.rules).len()
    }

    /// What they say that is not so.
    pub fn wrong(&self) -> &[Rule<'v>] {
        self.wrong.get_or_init(|| {
            let of = self.that(Looked::RULES, |sought| &sought.rules);
            let sought = self
                .sought
                .as_ref()
                .filter(|_| self.looked.has(Looked::RULES));
            if sought.is_some_and(|sought| of.is_empty() && !sought.is_first) {
                return Vec::new();
            }
            let mut wrong = rules(&self.values, of);
            wrong.retain(Rule::is_wrong);
            wrong
        })
    }

    /// The relations of the fields, in their order.
    pub fn related(&self) -> &[Related<'v>] {
        self.related.get_or_init(|| match self.has_relations {
            true => {
                let of = self.that(Looked::RELATED, |sought| &sought.related);
                self.values.related(of)
            }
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
    /// was worked out and what tells the bytes that were measured.
    pub fn not_held(&self) -> (usize, Vec<(Unheld, Worked)>) {
        let mut held = 0;
        let wrong = self.related().iter().filter_map(|one| {
            let worked = self.wanted(one);
            let wanted = worked.wanted.clone().transpose()?;
            let is = self.values.is_worth(one);
            let holds = is.is_ok() && is == wanted;
            held += usize::from(holds);
            let told = || sums::told(one, self.values.text_said(one), is, wanted);
            (!holds).then(|| (told(), self.values.digested(one, &worked)))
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

    /// Looks at a file for this, and for no more than there is.
    pub(super) fn seen<'v>(&'v self, file: (&'v [u8], &'v Parsed), what: Looked) -> Seen<'v> {
        let values = self.values(file.0, file.1);
        let has_relations = self.library.has_relations();
        let mut looked = what;
        if file.1.streams.is_empty() {
            looked = looked.but(Looked::KEYS);
        }
        if !has_relations {
            looked = looked.but(Looked::RELATED);
        }
        let sought = match self.by_evaluator {
            true => None,
            false => values.sought(looked),
        };
        Seen::new(file, values, looked, sought, has_relations)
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
