//! A file that is looked at with the expressions of its description.
//!
//! What a file says of itself is worked out once for each time that the file
//! is another, and asked for as often as it takes.

use std::cell::{Cell, OnceCell, RefCell};
use std::collections::HashMap;
use std::sync::Arc;

use super::{Refused, Rule, Rules, Unheld, Writer, rules, sums};
use crate::computed::{
    Leaf, Looked, Of, Read, Reads, Related, Sought, Spans, Values, Worked, most_work,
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
    wrong: OnceCell<Rules<'v>>,
    /// Whether the description states relations.
    has_relations: bool,
    rules: OnceCell<Rules<'v>>,
    related: OnceCell<Vec<Related<'v>>>,
    /// What each relation asks for.
    worked: RefCell<HashMap<Leaf, Worked>>,
    /// What was being worked out when the evaluator had no step left, where
    /// that was no rule.
    gave_up_at: Cell<Option<Of>>,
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
            gave_up_at: Cell::new(None),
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
        &self
            .rules
            .get_or_init(|| rules(&self.values, self.reads()))
            .0
    }

    /// What the first rule is of that was asked for so far and was not
    /// worked out for want of steps: [`Seen::rules`] and [`Seen::wrong`] lack
    /// it, and those after it. Or what else was being worked out when they
    /// ran out ([`Seen::asked`]).
    pub fn lost(&self) -> Option<Of> {
        let lost = |all: &OnceCell<Rules<'v>>| all.get().and_then(|(_, lost)| *lost);
        let of_rules = lost(&self.wrong).or_else(|| lost(&self.rules));
        of_rules.or(self.gave_up_at.get())
    }

    /// Whether the evaluator had no step left for something of this file: a
    /// key, a relation, a rule or how one is turned round. It is so from
    /// then on, whoever asked.
    pub fn gave_up(&self) -> bool {
        self.values.gave_up()
    }

    /// Notes that something of a field was just asked of the evaluator:
    /// when it had no step left for it, that is the first that was lost.
    pub fn asked(&self, of: Of) {
        if self.gave_up() && self.lost().is_none() {
            self.gave_up_at.set(Some(of));
        }
    }

    /// How many fields the evaluator is asked of, for what is not so.
    pub fn suspects(&self) -> usize {
        self.that(Looked::RULES, |sought| &sought.rules).len()
    }

    /// What they say that is not so.
    pub fn wrong(&self) -> &[Rule<'v>] {
        let wrong = self.wrong.get_or_init(|| {
            let of = self.that(Looked::RULES, |sought| &sought.rules);
            let sought = self
                .sought
                .as_ref()
                .filter(|_| self.looked.has(Looked::RULES));
            // Steps that ran out while the fields were looked for are not
            // read here: who writes the file asks ([`Seen::gave_up`]).
            if sought.is_some_and(|sought| of.is_empty() && !sought.is_first) {
                return (Vec::new(), None);
            }
            let (mut wrong, lost) = rules(&self.values, of);
            wrong.retain(Rule::is_wrong);
            (wrong, lost)
        });
        &wrong.0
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
        self.asked(Of::Read(one.leaf));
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
        Values::new(self.library(), known, spans, &self.lowered.unread, steps)
    }

    /// Looks at a file for this, and for no more than there is.
    pub(super) fn seen<'v>(&'v self, file: (&'v [u8], &'v Parsed), what: Looked) -> Seen<'v> {
        let values = self.values(file.0, file.1);
        let has_relations = self.library().has_relations();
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

    /// Looks at a file with how each of its fields was read. Not at one
    /// whose steps ran out before each structure was known for what it is:
    /// that one is refused, with the first that is not.
    pub(super) fn look<T>(
        &self,
        input: &[u8],
        parsed: &Parsed,
        with: impl for<'v> FnOnce(&Values<'v, Spans<'v>>, &[Option<Read<'v>>]) -> T,
    ) -> Result<T, Refused> {
        let values = self.values(input, parsed);
        let (reads, lost) = values.all_known();
        match lost {
            Some(field) => Err(Refused::TooMuch {
                field: Some(field),
                number: None,
                name: None,
            }),
            None => Ok(with(&values, &reads)),
        }
    }
}
