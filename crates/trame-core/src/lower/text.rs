//! Text: what a type lacks to follow a syntax ([`Text`]), and as many of a
//! field as read ([`Repeat::Many`]).
//!
//! Each is an operation that a plan has, and means there what the model
//! says:
//!
//! - a run is the longest run of its class. One that has a most takes that
//!   many bytes when the class goes that far, and the longest run when it
//!   does not;
//! - a choice tries its alternatives in order. An alternative whose `if`
//!   does not hold fails as one that does not read, and the next is tried;
//! - what is read ahead and what must not be there leave the plan where it
//!   was, and no field found there is kept;
//! - as many as read is a loop that ends at the first round that fails or
//!   does not move forward, and fails under its least count.
//!
//! What fails leaves the position and the fields as they were. Slots are
//! not put back: a number kept by an alternative that then failed stays.
//! Nothing names what an alternative holds, so no expression sees it.
//!
//! A type that a text reads is read by the type that holds the text:
//! `_parent` is that type there, when no other type reads it.
//!
//! Two numbers come out of text. `spaces.length` is how many bytes a run
//! took, for a field of the sequence that is a run, read ahead or not: it
//! is kept in a slot when an expression asks. `next.spaces.length`, where
//! `next` reads a type ahead, is a value of that structure, given back by
//! its rule as for any field that holds a structure.
//!
//! A repetition that the check of the model knows never to move forward is
//! refused by name. Where only the bytes decide, the round that does not
//! move ends the loop.
//!
//! What shows in the data is what has a name. A type is text when its
//! sequence reads nothing but text, fixed bytes and types that are text,
//! and text is found in it or in a type it names. In such a type a piece
//! without a name is no field: the spaces, the punctuation, the choice
//! that only says which piece comes. What it holds that has a name belongs
//! to the field around it. A field that holds no name at all is one
//! string, the bytes it read: a key of JSON, a number. Fixed bytes of a
//! type that is text are a string too. Nothing read ahead is a field. A
//! piece that has a meaning ([`Meaning`]) shows with a name or without: it
//! is one field, which holds those of its pieces that have a meaning too,
//! and nothing else that it reads is a field. An
//! instance is a name: a type that has one is a structure, in a file that
//! is without the instance too.

use std::collections::{BTreeSet, HashMap};

use crate::encoding::Encoding;
use crate::expr::Expr;
use crate::model::check::{Fault, Wrong, faults};
use crate::model::deps::Place;
use crate::model::store::MAX_TEXT_DEPTH;
use crate::model::tree::Tree;
use crate::model::{Attr, InstanceBody, Meaning, Process, Repeat, Text, Type, What};
use crate::plan::build::{ahead, byte, check, choice, field, lit, not, num, set, slot, sub};
use crate::plan::{ByteSet, Num, Op, Rule};

use super::fields::nothing;
use super::paths::{chain, members, past_its_stream, there};
use super::scope::Scope;
use super::{Asked, Cut, Field, Lowerer, Reading};

/// A count that a plan cannot hold.
const COUNT: &str = "text/count of more than 32 bits";

/// What the lowering keeps for text, from one field to the next.
#[derive(Default)]
pub(super) struct Texts {
    /// How many texts are being written, one inside the other.
    depth: usize,
    /// The slots that take the length of the run about to be written: where
    /// it starts, and how long it is.
    measure: Option<(usize, usize)>,
    /// The repetitions that never move forward, each as a type and the
    /// place of the field in it. `None` until one is asked for.
    still: Option<BTreeSet<(usize, usize)>>,
    /// What each type is for the data. `None` until one is asked for.
    sorts: Option<Vec<Sort>>,
    /// The fields taken out of what records them, since everything was
    /// last written.
    hidden: BTreeSet<u32>,
    /// The name that an alternative without one has: that of the field
    /// that chooses. Empty when that has none, and inside a piece that has
    /// a meaning.
    named: String,
}

/// What a type is for the data.
#[derive(Clone, Copy, Default)]
struct Sort {
    /// It is text: its pieces without a name are no fields.
    text: bool,
    /// It is text and nothing in it has a name: what reads it is a string.
    wordless: bool,
}

/// What a type holds, for [`Sort`].
#[derive(Default)]
struct Held<'a> {
    /// It reads nothing but text, fixed bytes and types.
    plain: bool,
    /// Text is found in its sequence.
    direct: bool,
    /// Something in it has a name that shows in the data.
    named: bool,
    /// The types it names, and whether each is read for the data.
    uses: Vec<(usize, bool)>,
    /// What is left to look at.
    left: Vec<(&'a What, bool)>,
}

/// Marks spread from each type to those that name it, as far as `through`
/// lets them: whether a type is marked in the end.
fn spread(
    mut marked: Vec<bool>,
    users: &[Vec<(usize, bool)>],
    through: impl Fn(usize, bool) -> bool,
) -> Vec<bool> {
    let mut left: Vec<usize> = (0..marked.len()).filter(|&ty| marked[ty]).collect();
    while let Some(ty) = left.pop() {
        for &(user, shown) in &users[ty] {
            if !marked[user] && through(user, shown) {
                marked[user] = true;
                left.push(user);
            }
        }
    }
    marked
}

/// Calls `on` for each operation inside this one, then for itself.
pub(super) fn each(op: &mut Op, on: &mut impl FnMut(&mut Op)) {
    match op {
        Op::Seq(items) | Op::Choice(items) => items.iter_mut().for_each(|item| each(item, on)),
        Op::Many { body, .. } | Op::Times { body, .. } | Op::Sub { body, .. } => each(body, on),
        Op::Ahead(body) | Op::Not(body) | Op::Also(body) => each(body, on),
        Op::Open { body, .. } => each(body, on),
        Op::Field { body, .. } | Op::At { body, .. } | Op::Decode { body, .. } => each(body, on),
        Op::Switch { cases, default, .. } => {
            cases.iter_mut().for_each(|case| each(&mut case.body, on));
            if let Some(default) = default {
                each(default, on);
            }
        }
        Op::Tried { ways, past } => {
            (ways.iter_mut().chain(&mut past[..])).for_each(|item| each(item, on));
        }
        // Named one by one: an operation added later that holds others
        // must say here what it holds.
        Op::Lit(_)
        | Op::Byte(_)
        | Op::Run { .. }
        | Op::Prim { .. }
        | Op::Skip(_)
        | Op::Call { .. }
        | Op::Let { .. }
        | Op::Make { .. }
        | Op::Again { .. }
        | Op::Check(_)
        | Op::End => {}
    }
    on(op);
}

/// Takes out of these operations the fields that `gone` names, leaving what
/// each holds in its place. The fields taken out.
fn without(ops: &mut [Op], gone: impl Fn(u32) -> bool) -> Vec<u32> {
    let mut taken = Vec::new();
    let mut bare = |op: &mut Op| {
        if let Op::Field { field, body } = op
            && gone(*field)
        {
            taken.push(*field);
            *op = std::mem::replace(body.as_mut(), Op::End);
        }
    };
    ops.iter_mut().for_each(|op| each(op, &mut bare));
    taken
}

/// The name under which the length of a run is kept, beside the names of
/// the fields whose number is kept: no field has a name with a point.
fn length_of(field: &str) -> String {
    format!("{field}.length")
}

/// What a field holds once what it reads ahead is taken off, and whether
/// anything was.
fn ahead_of(mut what: &What) -> (&What, bool) {
    let mut ahead = false;
    while let What::Text(Text::Ahead(held)) = what {
        (what, ahead) = (held, true);
    }
    (what, ahead)
}

/// Whether what a field holds is read and not kept.
fn unkept(what: &What) -> bool {
    matches!(what, What::Text(Text::Ahead(_) | Text::Not(_)))
}

/// One operation for several.
fn one(mut ops: Vec<Op>) -> Op {
    match ops.len() {
        1 => ops.remove(0),
        _ => Op::Seq(ops),
    }
}

/// What the fields of a type read, wherever it is written: as a field, as
/// a case of a choice of types, or in text. Each comes with whether text
/// holds it.
pub(super) fn read(ty: &Type) -> Vec<(&What, bool)> {
    let placed = ty.instances.iter().filter_map(|one| match &one.body {
        InstanceBody::Read { attr, .. } => Some(&**attr),
        InstanceBody::Value { .. } => None,
    });
    let fields = ty.seq.iter().chain(placed);
    let mut left: Vec<(&What, bool)> = fields.map(|attr: &Attr| (&attr.what, false)).collect();
    let mut found = Vec::new();
    while let Some((what, in_text)) = left.pop() {
        match what {
            What::Switch(choice) => {
                left.extend(choice.cases.iter().map(|(_, what)| (what, in_text)));
            }
            What::Text(Text::Ahead(held) | Text::Not(held)) => left.push((held, true)),
            What::Text(Text::Choice(alternatives)) => {
                let held = alternatives.iter();
                left.extend(held.map(|alternative| (&alternative.what, true)));
            }
            _ => found.push((what, in_text)),
        }
    }
    found
}

impl<'a> Lowerer<'a> {
    /// A piece of text, in the field that `attr` is.
    pub(super) fn text(&mut self, scope: &mut Scope, attr: &'a Attr, text: &'a Text) -> Vec<Op> {
        if self.texts.depth == MAX_TEXT_DEPTH {
            let construct = format!("text/nested more than {MAX_TEXT_DEPTH} deep");
            return vec![self.no(scope, construct)];
        }
        // Nothing says what the value of a text is compared with.
        if attr.valid.is_some() {
            self.refuse(scope, "valid/on text");
        }
        if attr.extent.is_some() {
            self.refuse(scope, "text/in bytes that are counted or ended");
        }
        let place = (scope.ty, scope.place());
        let own = std::ptr::eq(attr, self.attr_at(scope.ty, scope.place()));
        let whole = matches!(&attr.what, What::Text(whole) if std::ptr::eq(whole, text));
        if own && whole {
            if self.compared.contains_key(&place) {
                self.refuse(scope, "expr/text compared with a constant");
            }
            self.texts.measure = self.measured(scope, attr);
        }
        self.texts.depth += 1;
        let ops = match text {
            Text::Run {
                set: class,
                min,
                max,
            } => {
                let cut = Cut::default();
                let encoding = self.encoding(scope.ty).or_else(|| Some("UTF-8".into()));
                let id = self.field(scope, attr, Reading::Text { encoding, cut });
                let read = field(id, self.run_of(scope, *class, *min, *max));
                match self.texts.measure.take() {
                    Some((start, length)) => vec![
                        set(start, Num::Pos),
                        read,
                        set(length, Num::Pos - slot(start)),
                    ],
                    None => vec![read],
                }
            }
            Text::Choice(alternatives) => {
                let mut found = Vec::new();
                for alternative in alternatives {
                    found.push(self.alternative(scope, attr, alternative));
                }
                vec![choice(found)]
            }
            Text::Ahead(held) => vec![ahead(self.unkept(scope, attr, held))],
            Text::Not(held) => vec![not(self.unkept(scope, attr, held))],
        };
        self.texts.depth -= 1;
        ops
    }

    /// What is read and not kept: no field is recorded there.
    fn unkept(&mut self, scope: &mut Scope, attr: &'a Attr, what: &'a What) -> Op {
        let mut ops = self.in_text(scope, attr, what);
        self.texts.hidden.extend(without(&mut ops, |_| true));
        one(ops)
    }

    /// What a text holds. Fixed bytes of a type that is text are a string,
    /// and so is a structure in which nothing has a name.
    fn in_text(&mut self, scope: &mut Scope, attr: &'a Attr, what: &'a What) -> Vec<Op> {
        let string = match what {
            What::Magic(_) => self.sort(scope.ty).text,
            _ => {
                let ty = self.structure_of(scope.ty, what);
                ty.is_some_and(|ty| self.sort(ty).wordless)
            }
        };
        if !string {
            return self.element(scope, attr, what, None);
        }
        let mut ops = self.on_a_byte(scope, attr, what);
        let id = self.field(scope, attr, self.string(scope.ty));
        match what {
            What::Magic(fixed) => ops.push(field(id, lit(fixed))),
            What::User { path, args } => ops.extend(self.user(scope, attr, id, path, args)),
            _ => ops.extend(self.of_use(scope, attr, what, Some(id))),
        }
        ops
    }

    /// How the bytes of a string of text are read, in a type.
    fn string(&self, ty: usize) -> Reading {
        let encoding = self.encoding(ty).or_else(|| Some("UTF-8".into()));
        let cut = Cut::default();
        Reading::Text { encoding, cut }
    }

    /// A field of a sequence. In a type that is text, one without a name
    /// is no field: what it holds that has a name stays.
    pub(super) fn piece(&mut self, scope: &mut Scope, attr: &'a Attr) -> Vec<Op> {
        let name = attr.id.clone().unwrap_or_default();
        let inside = match attr.means {
            Some(_) => String::new(),
            None => name.clone(),
        };
        let outer = std::mem::replace(&mut self.texts.named, inside);
        let mut ops = self.attr(scope, attr);
        self.texts.named = outer;
        if attr.means.is_some() {
            if attr.cond.is_some() {
                self.refuse(scope, "text/meaning of a field that has an if");
            }
            ops = vec![self.meant(scope, attr, name, ops)];
        } else if attr.id.is_none() && self.sort(scope.ty).text {
            self.bare(scope, &mut ops);
        }
        ops
    }

    /// The field of a type that nothing defines. In a text it is a value as
    /// one that has a meaning is: it is there without a name too.
    pub(super) fn opaque_field(&mut self, scope: &Scope, attr: &Attr) -> u32 {
        match self.sort(scope.ty).text {
            true => {
                let name = self.texts.named.clone();
                self.field_called(scope, attr, name, Reading::Opaque)
            }
            false => self.field(scope, attr, Reading::Opaque),
        }
    }

    /// Takes out what records the piece that is being written, but not what
    /// is a value in it.
    fn bare(&mut self, scope: &Scope, ops: &mut [Op]) {
        let (fields, shapes) = (&self.fields, &self.shapes);
        let own = |field: u32| {
            let field = field as usize;
            let value = matches!(
                shapes[field].reading,
                Reading::Means(_) | Reading::Opaque | Reading::Found
            );
            fields[field] == scope.at && !value
        };
        let taken = without(ops, own);
        self.texts.hidden.extend(taken);
    }

    /// A piece that is worth what its description says, as one field of this
    /// name.
    fn meant(&mut self, scope: &Scope, attr: &Attr, name: String, mut ops: Vec<Op>) -> Op {
        let Some(means) = &attr.means else {
            return one(ops);
        };
        if !self.sort(scope.ty).text {
            self.refuse(scope, "text/meaning outside a text");
        }
        if let Meaning::Number { base } = means
            && !(2..=36).contains(base)
        {
            self.refuse(scope, format!("text/number in base {base}"));
        }
        let encoding = self.encoding(scope.ty);
        let known = encoding
            .as_deref()
            .map_or(Some(Encoding::Utf8), Encoding::named);
        if !matches!(known, Some(Encoding::Utf8 | Encoding::Ascii)) {
            self.refuse(scope, "text/meaning in an encoding other than UTF-8");
        }
        self.bare(scope, &mut ops);
        let id = self.field_called(scope, attr, name, Reading::Means(means.clone()));
        field(id, one(ops))
    }

    /// Whether a type of the description is text.
    pub(super) fn has_text(&self) -> bool {
        let sorts = self.texts.sorts.as_ref();
        sorts.is_some_and(|all| all.iter().any(|sort| sort.text))
    }

    /// Whether a type is text, once that was asked of one.
    pub(super) fn is_of_text(&self, ty: usize) -> bool {
        self.texts.sorts.as_ref().is_some_and(|all| all[ty].text)
    }

    /// What a type is for the data.
    fn sort(&mut self, ty: usize) -> Sort {
        if self.texts.sorts.is_none() {
            self.texts.sorts = Some(self.sorts());
        }
        self.texts
            .sorts
            .as_ref()
            .map_or(Sort::default(), |all| all[ty])
    }

    /// What every type is for the data. Nothing here follows a type into
    /// another, nor a text into the text it holds: each is looked at once.
    fn sorts(&self) -> Vec<Sort> {
        let mut all = Vec::new();
        for (index, node) in self.nodes.iter().enumerate() {
            let mut held = Held {
                plain: true,
                ..Held::default()
            };
            for attr in &node.ty.seq {
                let top = matches!(&attr.what, What::Text(_)) || attr.means.is_some();
                held.direct |= top || matches!(attr.repeat, Some(Repeat::Many { .. }));
                let shows = attr.id.is_some() || attr.means.is_some();
                held.named |= shows && !unkept(&attr.what);
                held.left.push((&attr.what, true));
            }
            while let Some((what, shown)) = held.left.pop() {
                match what {
                    What::Magic(_) | What::Text(Text::Run { .. }) => {}
                    What::Text(Text::Ahead(what) | Text::Not(what)) => {
                        held.left.push((what, false));
                    }
                    What::Text(Text::Choice(alternatives)) => {
                        for alternative in alternatives {
                            let shows = alternative.id.is_some() || alternative.means.is_some();
                            let named = shows && !unkept(&alternative.what);
                            held.named |= shown && named;
                            held.left.push((&alternative.what, shown));
                        }
                    }
                    // A type by its name, or one that a composite is or
                    // is given.
                    _ => match self.structure_of(index, what) {
                        Some(ty) => held.uses.push((ty, shown)),
                        None => held.plain = false,
                    },
                }
            }
            all.push(held);
        }
        let mut users = vec![Vec::new(); all.len()];
        for (index, held) in all.iter().enumerate() {
            for &(ty, shown) in &held.uses {
                users[ty].push((index, shown));
            }
        }
        // A type that names one that is not plain is not plain itself.
        let mixed = all.iter().map(|held| !held.plain).collect();
        let mixed = spread(mixed, &users, |_, _| true);
        // Text is found in a type, or in one that it names.
        let direct = |(index, held): (usize, &Held)| held.direct && !mixed[index];
        let text = all.iter().enumerate().map(direct).collect();
        let text = spread(text, &users, |user, _| !mixed[user]);
        // A name is found in a type, or in one that it reads for the data.
        let named = |(index, held): (usize, &Held)| {
            held.named || !text[index] || !self.nodes[index].ty.instances.is_empty()
        };
        let named = all.iter().enumerate().map(named).collect();
        let named = spread(named, &users, |_, shown| shown);
        let sort = |index: usize| Sort {
            text: text[index],
            wordless: !named[index],
        };
        (0..all.len()).map(sort).collect()
    }

    /// Forgets the fields that were taken out: everything is written
    /// again.
    pub(super) fn written_again(&mut self) {
        self.texts.hidden.clear();
    }

    /// Once everything is written: a field of a sequence that is fixed
    /// bytes of a type that is text, or a structure in which nothing has a
    /// name, is a string. The fields that were taken out and that nothing
    /// records are no fields of the plan.
    pub(super) fn settle_text(&mut self) {
        let places: Vec<(usize, usize)> = self.field_ids.keys().copied().collect();
        for (ty, place) in places {
            let string = match &self.attr_at(ty, place).what {
                What::Magic(_) if self.sort(ty).text => Reading::Bytes(Cut::default()),
                what => match self.structure_of(ty, what) {
                    Some(callee) if self.sort(callee).wordless => Reading::Structure,
                    _ => continue,
                },
            };
            let reading = self.string(ty);
            for &id in &self.field_ids[&(ty, place)] {
                let shape: &mut Field = &mut self.shapes[id as usize];
                if shape.reading == string {
                    shape.reading = reading.clone();
                }
            }
        }
        let mut gone = std::mem::take(&mut self.texts.hidden);
        let mut recorded = |op: &mut Op| {
            if let Op::Field { field, .. } = op {
                gone.remove(field);
            }
        };
        let rules = self.rules.iter_mut().flatten();
        rules.for_each(|rule: &mut Rule| each(&mut rule.body, &mut recorded));
        if gone.is_empty() {
            return;
        }
        let kept = |id: &u32| !gone.contains(id);
        let ids: Vec<u32> = (0..self.fields.len() as u32).filter(kept).collect();
        let now: HashMap<u32, u32> = ids.iter().zip(0..).map(|(&was, now)| (was, now)).collect();
        let mut renamed = |op: &mut Op| {
            if let Op::Field { field, .. } = op {
                *field = now[field];
            }
        };
        let rules = self.rules.iter_mut().flatten();
        rules.for_each(|rule: &mut Rule| each(&mut rule.body, &mut renamed));
        let mut at = 0;
        self.fields.retain(|_| (kept(&at), at += 1).0);
        at = 0;
        self.shapes.retain(|_| (kept(&at), at += 1).0);
    }

    /// The slots for the length of the run that a field of the sequence
    /// is, when an expression asks for it.
    fn measured(&mut self, scope: &mut Scope, attr: &Attr) -> Option<(usize, usize)> {
        let name = length_of(attr.id.as_ref()?);
        let run = matches!(ahead_of(&attr.what).0, What::Text(Text::Run { .. }));
        let asked = run && attr.repeat.is_none() && self.kept.contains(&(scope.ty, name.clone()));
        asked.then(|| (scope.borrow(), scope.hold(Some(&name))))
    }

    /// The longest run of a class, `most` bytes at most, `least` at least.
    fn run_of(&mut self, scope: &Scope, set: ByteSet, least: u64, most: Option<u64>) -> Op {
        let Ok(least) = u32::try_from(least) else {
            return self.no(scope, COUNT);
        };
        let Ok(most) = most.map(u32::try_from).transpose() else {
            return self.no(scope, COUNT);
        };
        match most {
            None => Op::Run { set, min: least },
            Some(most) if most < least => self.no(scope, "text/run whose most is under its least"),
            Some(0) => nothing(),
            Some(1) if least == 1 => byte(set),
            Some(most) => {
                // That many bytes of the class, when they are there.
                let all = sub(i64::from(most), Op::Run { set, min: most });
                match least == most {
                    true => all,
                    false => choice([all, Op::Run { set, min: least }]),
                }
            }
        }
    }

    /// One alternative of a choice: what it reads, when its `if` holds. One
    /// that has a name is a field of its own, held by the field of the
    /// choice.
    fn alternative(&mut self, scope: &mut Scope, holder: &'a Attr, alternative: &'a Attr) -> Op {
        if alternative.repeat.is_some() {
            self.refuse(scope, "text/alternative that is repeated");
        }
        if alternative.valid.is_some() {
            self.refuse(scope, "valid/on an alternative");
        }
        if alternative.parent.is_some() {
            self.refuse(scope, "attr/parent");
        }
        if let Some(relation) = &alternative.relation {
            let sum = usize::from(relation.is_checksum());
            self.refuse(scope, ["enrich/relation", "enrich/checksum"][sum]);
        }
        if !alternative.layers.is_empty() {
            self.refuse(scope, "enrich/layer");
        }
        if let Some(process) = &alternative.process {
            let name = match process {
                Process::Xor(_) => "xor",
                Process::Rol(_) => "rol",
                Process::Ror(_) => "ror",
                Process::Zlib => "zlib",
                Process::Custom { .. } => "custom",
            };
            self.refuse(scope, format!("process/{name}"));
        }
        // One without a name has that of its choice, but inside a piece
        // that has a meaning.
        let around = self.texts.named.clone();
        let name = alternative.id.clone().unwrap_or_else(|| around.clone());
        self.texts.named = match alternative.means {
            Some(_) => String::new(),
            None => name.clone(),
        };
        let mut ops = Vec::new();
        if let Some(cond) = &alternative.cond {
            let holds = self.num(scope, cond);
            scope.flush(&mut ops);
            ops.push(check(holds));
        }
        match &alternative.id {
            None => {
                let read = self.in_text(scope, alternative, &alternative.what);
                ops.extend(self.worth(scope, alternative, name, read));
            }
            Some(id) => {
                let holds = self.field(scope, holder, Reading::Structure);
                let path = &self.nodes[scope.ty].path;
                let outer = std::mem::replace(&mut scope.at, format!("{path}/{id}"));
                let read = self.in_text(scope, alternative, &alternative.what);
                let read = self.worth(scope, alternative, name, read);
                scope.at = outer;
                ops.push(field(holds, one(read)));
            }
        }
        self.texts.named = around;
        one(ops)
    }

    /// What an alternative reads, as one field when it has a meaning.
    fn worth(&mut self, scope: &Scope, attr: &Attr, name: String, ops: Vec<Op>) -> Vec<Op> {
        match attr.means {
            Some(_) => vec![self.meant(scope, attr, name, ops)],
            None => ops,
        }
    }

    /// As many rounds as read and move forward, `least` at least, as the
    /// field `id`. `next` counts a round, where rounds are counted, and
    /// `value` is the slot that keeps the number of an element.
    pub(super) fn many(
        &mut self,
        scope: &mut Scope,
        (id, least): (u32, u64),
        mut round: Vec<Op>,
        (next, value): (Option<Op>, Option<usize>),
    ) -> Vec<Op> {
        if self.still(scope.ty, scope.place()) {
            let construct = "text/as many as read of what never moves forward";
            return vec![self.no(scope, construct)];
        }
        let Ok(min) = u32::try_from(least) else {
            return vec![self.no(scope, COUNT)];
        };
        // A round that does not move forward is not one: it must not count.
        if let Some(next) = next {
            let start = scope.borrow_for_long();
            round.insert(0, set(start, Num::Pos));
            round.push(check(Num::Pos.is_not(slot(start))));
            round.push(next);
        }
        // Nor may it, or a round that fails, say anything of the last
        // element. Slots are not put back: what a round keeps for later is
        // set aside before it, and taken again after the last.
        let place = scope.place();
        let given = |(at, _, kept): &(usize, Asked, usize)| (*at == place).then_some(*kept);
        let kinds = [scope.kinds.get(&place), scope.which.get(&place)];
        let kept = value
            .into_iter()
            .chain(kinds.into_iter().flatten().copied());
        let kept: Vec<usize> = kept.chain(scope.members.iter().filter_map(given)).collect();
        let mut after = Vec::new();
        for kept in kept {
            let aside = scope.borrow_for_long();
            round.insert(0, set(aside, slot(kept)));
            after.push(set(kept, slot(aside)));
        }
        let body = Box::new(one(round));
        after.insert(0, field(id, Op::Many { min, body }));
        after
    }

    /// Says again what `_parent` is in a type that is read otherwise than
    /// by a field that names it: in text, as the use of a composite, or as
    /// what a use gives. It is the only type that reads it, in whatever
    /// way.
    pub(super) fn read_otherwise(&mut self) {
        let mut readers = vec![BTreeSet::new(); self.nodes.len()];
        let mut otherwise = BTreeSet::new();
        for (reader, node) in self.nodes.iter().enumerate() {
            for (what, in_text) in read(node.ty) {
                let Some(ty) = self.structure_of(reader, what) else {
                    continue;
                };
                readers[ty].insert(reader);
                if in_text || !matches!(what, What::User { .. }) {
                    otherwise.insert(ty);
                }
            }
        }
        for ty in otherwise {
            let only = readers[ty].first().copied();
            self.above[ty] = only.filter(|_| readers[ty].len() == 1);
        }
    }

    /// Whether the check of the model says that the field at this place is
    /// repeated and never moves forward.
    fn still(&mut self, ty: usize, place: usize) -> bool {
        // A type of a use of a composite is what its composite is.
        let ty = self.origin(ty);
        let library = self.library;
        let nodes = &self.nodes;
        let still = self.texts.still.get_or_insert_with(|| {
            let found = faults(&Tree::new(library));
            let place = |fault: &Fault| {
                let after = nodes[fault.ty].ty.seq.len();
                match fault.place? {
                    Place::Seq(index) => Some((fault.ty, index)),
                    Place::Instance(index) => Some((fault.ty, after + index)),
                    Place::Endian | Place::Param(_) => None,
                }
            };
            let still =
                |fault: &&Fault| fault.wrong == Wrong::NeverMoves && fault.inside.is_empty();
            found.iter().filter(still).filter_map(place).collect()
        });
        still.contains(&(ty, place))
    }

    /// A number that text gives: how long a run is, or a value of a
    /// structure that is read ahead. Nothing for anything else.
    pub(super) fn of_text(&mut self, scope: &mut Scope, whole: &Expr) -> Option<Num> {
        let names = chain(whole)?;
        let (first, rest) = names.split_first()?;
        let ty = self.nodes[scope.ty].ty;
        if ty.params.iter().any(|param| param.id == *first) {
            return None;
        }
        let named = |attr: &Attr| attr.id.as_deref() == Some(*first);
        let field = ty.seq.iter().position(named)?;
        let attr = &ty.seq[field];
        if attr.repeat.is_some() {
            return None;
        }
        let unread = "expr/field that is not read yet";
        match (ahead_of(&attr.what), rest) {
            ((What::Text(Text::Run { .. }), _), ["length"]) => {
                if field >= scope.known() {
                    return Some(self.bad(scope, unread));
                }
                // A run that is passed over has no length to give.
                if attr.cond.is_some() {
                    return Some(self.bad(scope, "expr/length of text that has an if"));
                }
                let name = length_of(first);
                self.changed |= self.kept.insert((scope.ty, name.clone()));
                Some(scope.held.get(&name).map_or(num(0), |&held| slot(held)))
            }
            ((What::User { path, .. }, true), [_, ..]) => {
                if field >= scope.read {
                    return Some(self.bad(scope, unread));
                }
                if past_its_stream(rest) {
                    let construct = "expr/stream of a structure, other than its size";
                    return Some(self.bad(scope, construct));
                }
                let Some(callee) = self.find_type(scope.ty, path) else {
                    return Some(self.bad(scope, "type/not found"));
                };
                Some(self.given_ahead(scope, field, (callee, members(rest))))
            }
            _ => None,
        }
    }

    /// The slot of a value that a structure read ahead gives back. Asking
    /// for it is what makes the rule of the structure give it and the field
    /// keep it, the next time everything is written.
    fn given_ahead(&mut self, scope: &mut Scope, field: usize, asked: Asked) -> Num {
        let (callee, value) = &asked;
        let gives = self.gives.entry(*callee).or_default();
        if !gives.contains(value) {
            gives.push(value.clone());
            self.changed = true;
        }
        let of_field = self.asked.entry((scope.ty, field)).or_default();
        if !of_field.contains(&asked) {
            of_field.push(asked.clone());
            self.changed = true;
        }
        self.hand_on(scope, *callee, value);
        let kept = |(at, of, _): &&(usize, Asked, usize)| *at == field && *of == asked;
        let found = scope.members.iter().find(kept);
        let found = found.map_or(num(0), |(.., kept)| slot(*kept));
        if self.may_miss(&asked) {
            let (callee, value) = asked;
            let there = self.given_ahead(scope, field, (callee, there(value)));
            scope.demand(there, Vec::new());
        }
        found
    }
}
