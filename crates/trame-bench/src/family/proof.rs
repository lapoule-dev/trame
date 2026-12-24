//! Why a format is inside another: a proof, and the few rules it may use.
//!
//! [`apply`] is the kernel. It holds every rule, and does one step: it takes
//! what is to be shown, and gives what is left to show, or nothing when the
//! rule does not hold there. A [`Proof`] is the list of the steps, and
//! [`Proof::check`] takes them one after the other, with no search. What
//! finds them ([`prove`]) is trusted for nothing: a step that is wrong is
//! refused by the kernel.
//!
//! What is proven is on the forms alone, for all files at once: no file is
//! read. An outer form may have holes. What fills them is part of the
//! proof, and is the same for every file of the inner form.
//!
//! To find no proof is not to know that there is none: whether one language
//! is inside another is not decidable for such forms.

use std::collections::BTreeMap;

use std::rc::Rc;

use super::form::{Big, Count, Form, Item, Len, More, Place, Width, width};

/// How many steps a search tries before it gives up.
const TRIED: usize = 3_000;
/// How long a proof may be.
const LONGEST: usize = 400;

/// To be shown: whatever `inner` reads, `outer` reads. When `open`, any byte
/// may follow what `outer` reads.
#[derive(Clone, Debug)]
pub struct Goal {
    outer: Vec<Item>,
    inner: Vec<Item>,
    open: bool,
    /// The sequences of the inner form, while none was chosen: each reads the
    /// file, so that one that is enough is enough.
    among: Rc<Vec<Vec<Item>>>,
}

/// What the steps so far have settled, for all the goals that are left.
#[derive(Clone, Debug, Default)]
pub struct Known {
    pub holes: Holes,
    /// Which number of the inner form each number of the outer one is. The
    /// goals are taken in the order that the outer form is read in, and a
    /// copy has numbers of its own, so that a number is always settled where
    /// it is read, before what refers to it.
    same: BTreeMap<u32, u32>,
}

/// What fills a hole of the outer form: a number, and holes of the inner
/// form that are added to it.
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct Value {
    pub number: i64,
    pub holes: Vec<u32>,
}

/// What fills the holes of the outer form.
pub type Holes = BTreeMap<u32, Value>;

/// A step of a proof: which rule is used on the last goal.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    /// Of the sequences of the inner form, this one is looked at.
    From(usize),
    /// Nothing is left to read outside, and nothing or anything inside.
    Done,
    /// The first items of the two are written the same.
    Same,
    /// The first items of the two, one against the other.
    First,
    /// A gap outside holds this many items inside, and this many bytes of
    /// the fixed ones after them.
    Hold(usize, usize),
    /// Outside, something that may be there is, or is not.
    There,
    Absent,
    /// Outside, this one of a choice.
    Pick(usize),
    /// Outside, a repetition starts with one that is written on its own.
    Once,
    /// Inside, each way that a choice, or what may be there, may go.
    Cases,
    /// Inside, a repetition of one or more starts with one.
    Unroll,
}

/// Why every file of a form is one of another.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Proof {
    pub steps: Vec<Step>,
    pub holes: Holes,
}

fn after(first: Vec<Item>, then: &[Item]) -> Vec<Item> {
    let mut all = first;
    for item in then {
        // Fixed bytes that follow each other are one item.
        match (all.last_mut(), item) {
            (Some(Item::Lit(before)), Item::Lit(bytes)) => before.extend(bytes),
            _ => all.push(item.clone()),
        }
    }
    all
}

fn fill(holes: &mut Holes, hole: u32, value: Value) -> bool {
    *holes.entry(hole).or_insert_with(|| value.clone()) == value
}

fn plus(sum: &mut Value, width: Width) -> bool {
    match width {
        Width::Is(n) => match i64::try_from(n)
            .ok()
            .and_then(|n| sum.number.checked_add(n))
        {
            Some(n) => sum.number = n,
            None => return false,
        },
        Width::Hole(hole) => {
            sum.holes.push(hole);
            sum.holes.sort_unstable();
        }
        Width::Any => return false,
    }
    true
}

/// Whether an outer width takes an inner one.
fn wide(outer: Width, inner: Width, holes: &mut Holes) -> bool {
    let mut value = Value::default();
    match outer {
        Width::Any => true,
        Width::Is(_) => outer == inner,
        Width::Hole(hole) => plus(&mut value, inner) && fill(holes, hole, value),
    }
}

/// Whether what an outer form adds to a number takes what an inner one adds.
fn added(outer: More, inner: More, holes: &mut Holes) -> bool {
    match (outer, inner) {
        (More::Is(n), More::Is(m)) => n == m,
        (More::Hole(hole), More::Is(number)) => {
            let no = Vec::new();
            fill(holes, hole, Value { number, holes: no })
        }
        (More::Hole(hole), More::Hole(other)) => {
            let (number, one) = (0, vec![other]);
            fill(holes, hole, Value { number, holes: one })
        }
        _ => false,
    }
}

/// Whether what follows an item may be read from another place.
fn moves(item: &Item) -> bool {
    match item {
        Item::Seek(_) => true,
        Item::Choice(all) => all.iter().flatten().any(moves),
        _ => false,
    }
}

/// The kernel: one step on one goal, and the goals that are then left.
/// `fresh` numbers the copies that [`Step::Unroll`] and [`Step::Once`] make.
pub fn apply(goal: &Goal, step: Step, known: &mut Known, fresh: u32) -> Option<Vec<Goal>> {
    let (outer, inner) = (&goal.outer[..], &goal.inner[..]);
    let Known { holes, same } = known;
    let left = |outer: Vec<Item>, inner: Vec<Item>| Goal {
        outer,
        inner,
        ..goal.clone()
    };
    let part = |outer: &[Item], inner: &[Item], open| Goal {
        outer: outer.to_vec(),
        inner: inner.to_vec(),
        open,
        among: Rc::default(),
    };
    if !goal.among.is_empty() || matches!(step, Step::From(_)) {
        let Step::From(one) = step else { return None };
        return Some(vec![part(outer, goal.among.get(one)?, goal.open)]);
    }
    if step == Step::Done {
        return (outer.is_empty() && (goal.open || inner.is_empty())).then(Vec::new);
    }
    // The rules on the inner form.
    match (step, inner.split_first()) {
        (Step::Cases, Some((Item::Choice(all), rest))) => {
            let case = |one: &Vec<Item>| left(outer.to_vec(), after(one.clone(), rest));
            return Some(all.iter().map(case).collect());
        }
        (Step::Cases, Some((Item::Opt(body), rest))) => {
            return Some(vec![
                left(outer.to_vec(), rest.to_vec()),
                left(outer.to_vec(), after(body.clone(), rest)),
            ]);
        }
        (
            Step::Unroll,
            Some((
                Item::Rep {
                    count: Count::Some,
                    body,
                },
                rest,
            )),
        ) => {
            let (count, own) = (Count::Any, anew(body, fresh));
            let body = body.clone();
            let more = after(vec![Item::Rep { count, body }], rest);
            return Some(vec![left(outer.to_vec(), after(own, &more))]);
        }
        (Step::Cases | Step::Unroll, _) => return None,
        _ => {}
    }
    let (first, then) = outer.split_first()?;
    match (step, first) {
        (Step::There, Item::Opt(body)) => {
            Some(vec![left(after(body.clone(), then), inner.to_vec())])
        }
        (Step::Absent, Item::Opt(_))
        | (
            Step::Absent,
            Item::Rep {
                count: Count::Any, ..
            },
        ) => Some(vec![left(then.to_vec(), inner.to_vec())]),
        (Step::Pick(at), Item::Choice(all)) => Some(vec![left(
            after(all.get(at)?.clone(), then),
            inner.to_vec(),
        )]),
        (Step::Once, Item::Rep { count, body }) => {
            let count = match count {
                Count::Some | Count::Any => Count::Any,
                Count::End => Count::End,
                Count::Const(_) | Count::Field(_) => return None,
            };
            let more = after(
                vec![Item::Rep {
                    count,
                    body: body.clone(),
                }],
                then,
            );
            Some(vec![left(after(anew(body, fresh), &more), inner.to_vec())])
        }
        (Step::Hold(items, bytes), Item::Gap(gap)) => {
            let (held, rest) = inner.split_at_checked(items)?;
            // What is read from another place may be before.
            if held.iter().any(moves) {
                return None;
            }
            let mut value = Value::default();
            let known = held.iter().all(|item| plus(&mut value, width(item)));
            let rest = match (bytes, rest.split_first()) {
                (0, _) => rest.to_vec(),
                (_, Some((Item::Lit(held), rest))) if bytes < held.len() => {
                    after(vec![Item::Lit(held[bytes..].to_vec())], rest)
                }
                (_, Some((Item::Gap(Width::Is(n)), rest))) if (bytes as u64) < *n => {
                    after(vec![Item::Gap(Width::Is(n - bytes as u64))], rest)
                }
                _ => return None,
            };
            let known = known && plus(&mut value, Width::Is(bytes as u64));
            let holds = match *gap {
                Width::Any => true,
                Width::Is(n) => {
                    known && value.holes.is_empty() && i64::try_from(n) == Ok(value.number)
                }
                Width::Hole(hole) => known && fill(holes, hole, value),
            };
            holds.then(|| vec![left(then.to_vec(), rest)])
        }
        (Step::Same, _) => {
            let (held, rest) = inner.split_first()?;
            let one = std::slice::from_ref(first);
            let (mut read, mut used, mut hole) = (Vec::new(), Vec::new(), false);
            numbers(one, &mut read, &mut used, &mut hole);
            let settled = |id: &u32| read.contains(id) || same.get(id) == Some(id);
            let fits = first == held && !hole && used.iter().all(settled);
            fits.then(|| {
                same.extend(read.iter().map(|&id| (id, id)));
                vec![left(then.to_vec(), rest.to_vec())]
            })
        }
        // What is read from a place does not depend on what was read before
        // it, but for the number that says where it is.
        (Step::First, Item::Seek(place)) => {
            let at = inner
                .iter()
                .position(|item| matches!(item, Item::Seek(_)))?;
            let Item::Seek(held) = &inner[at] else {
                return None;
            };
            let fits = match (place, held) {
                (Place::End(n), Place::End(m)) => n == m,
                (Place::Field(i, more), Place::Field(j, other)) => {
                    added(*more, *other, holes) && same.get(i) == Some(j)
                }
                _ => false,
            };
            fits.then(|| vec![left(then.to_vec(), inner[at + 1..].to_vec())])
        }
        (Step::First, _) => {
            let (held, rest) = inner.split_first()?;
            match (first, held) {
                (Item::Lit(bytes), Item::Lit(held)) => {
                    let n = bytes.len().min(held.len());
                    let cut = |bytes: &[u8], then: &[Item]| match bytes.len() > n {
                        true => after(vec![Item::Lit(bytes[n..].to_vec())], then),
                        false => then.to_vec(),
                    };
                    (bytes[..n] == held[..n]).then(|| vec![left(cut(bytes, then), cut(held, rest))])
                }
                (Item::Term(byte), Item::Term(held)) => {
                    (byte == held).then(|| vec![left(then.to_vec(), rest.to_vec())])
                }
                (
                    Item::Num { id, width, big },
                    Item::Num {
                        id: held,
                        width: size,
                        big: order,
                    },
                ) => {
                    let ordered = match (*big, *order) {
                        // One byte has no order.
                        _ if *size == Width::Is(1) => true,
                        (Big::Any, _) => true,
                        (Big::Is(big), Big::Is(order)) => big == order,
                        (Big::Hole(hole), Big::Is(order)) => {
                            let (number, no) = (i64::from(order), Vec::new());
                            fill(holes, hole, Value { number, holes: no })
                        }
                        (Big::Hole(hole), Big::Hole(order)) => {
                            let (number, one) = (0, vec![order]);
                            fill(holes, hole, Value { number, holes: one })
                        }
                        _ => false,
                    };
                    if !ordered || !wide(*width, *size, holes) {
                        return None;
                    }
                    same.insert(*id, *held);
                    Some(vec![left(then.to_vec(), rest.to_vec())])
                }
                (Item::Sized { len, body }, Item::Sized { len: size, body: b }) => {
                    let fits = match (len, size) {
                        (Len::Const(n), Len::Const(m)) => n == m,
                        (Len::Field(i, more), Len::Field(j, other)) => {
                            added(*more, *other, holes) && same.get(i) == Some(j)
                        }
                        _ => false,
                    };
                    fits.then(|| vec![left(then.to_vec(), rest.to_vec()), part(body, b, true)])
                }
                (
                    Item::Rep { count, body },
                    Item::Rep {
                        count: held,
                        body: b,
                    },
                ) => {
                    // The bodies are read as many times, or what is left of
                    // the outer repetition may still read more.
                    let still = |count| {
                        let body = body.clone();
                        after(vec![Item::Rep { count, body }], then)
                    };
                    let then = match (count, held) {
                        (Count::Any, _) => still(Count::Any),
                        (Count::Some, Count::Some | Count::Const(1..)) => still(Count::Any),
                        (Count::End, Count::End) => then.to_vec(),
                        (Count::End, _) => still(Count::End),
                        (Count::Const(n), Count::Const(m)) if n == m => then.to_vec(),
                        (Count::Field(i), Count::Field(j)) if same.get(i) == Some(j) => {
                            then.to_vec()
                        }
                        _ => return None,
                    };
                    Some(vec![left(then, rest.to_vec()), part(body, b, false)])
                }
                _ => None,
            }
        }
        _ => None,
    }
}

/// Whether each number that items refer to was read before them, whatever the
/// file: not in a part that may be left out or read again. The steps rest on
/// it, so that a form that is not so has no proof. Nor has one that goes to
/// another place from a part of it (`top` is false there): the place is one
/// of the file, and a part has an end of its own.
fn known_when_used(items: &[Item], read: &mut Vec<u32>, top: bool) -> bool {
    items.iter().all(|item| match item {
        Item::Num { id, .. } => {
            let first = !read.contains(id);
            read.push(*id);
            first
        }
        Item::Sized { len, body } => {
            let known = match len {
                Len::Field(id, _) => read.contains(id),
                Len::Const(_) => true,
            };
            known && known_when_used(body, read, false)
        }
        Item::Rep { count, body } => {
            let known = match count {
                Count::Field(id) => read.contains(id),
                _ => true,
            };
            known && known_when_used(body, &mut read.clone(), false)
        }
        Item::Opt(body) => known_when_used(body, &mut read.clone(), false),
        Item::Choice(all) => all
            .iter()
            .all(|one| known_when_used(one, &mut read.clone(), top)),
        Item::Seek(Place::Field(id, _)) => top && read.contains(id),
        Item::Seek(Place::End(_)) => top,
        Item::Gap(_) | Item::Lit(_) | Item::Term(_) => true,
    })
}

/// The numbers that items read, those they refer to, and whether they have a
/// hole.
fn numbers(items: &[Item], read: &mut Vec<u32>, used: &mut Vec<u32>, hole: &mut bool) {
    for item in items {
        *hole |= matches!(width(item), Width::Hole(_));
        match item {
            Item::Num { id, big, .. } => {
                *hole |= matches!(big, Big::Hole(_));
                read.push(*id);
            }
            Item::Sized { len, body } => {
                if let Len::Field(id, more) = len {
                    *hole |= matches!(more, More::Hole(_));
                    used.push(*id);
                }
                numbers(body, read, used, hole);
            }
            Item::Rep { count, body } => {
                if let Count::Field(id) = count {
                    used.push(*id);
                }
                numbers(body, read, used, hole);
            }
            Item::Seek(Place::Field(id, more)) => {
                *hole |= matches!(more, More::Hole(_));
                used.push(*id);
            }
            Item::Opt(body) => numbers(body, read, used, hole),
            Item::Choice(all) => all.iter().for_each(|one| numbers(one, read, used, hole)),
            _ => {}
        }
    }
}

/// A copy of items whose numbers are numbers of their own. A form has fewer
/// numbers than there are between two values of `fresh`.
fn anew(items: &[Item], fresh: u32) -> Vec<Item> {
    fn rename(items: &mut [Item], ids: &[u32], fresh: u32) {
        let to = |id: &mut u32| {
            if let Some(at) = ids.iter().position(|own| own == id) {
                *id = fresh + at as u32;
            }
        };
        for item in items {
            match item {
                Item::Num { id, .. } => to(id),
                Item::Sized { len, body } => {
                    if let Len::Field(id, _) = len {
                        to(id);
                    }
                    rename(body, ids, fresh);
                }
                Item::Rep { count, body } => {
                    if let Count::Field(id) = count {
                        to(id);
                    }
                    rename(body, ids, fresh);
                }
                Item::Seek(Place::Field(id, _)) => to(id),
                Item::Opt(body) => rename(body, ids, fresh),
                Item::Choice(all) => all.iter_mut().for_each(|one| rename(one, ids, fresh)),
                _ => {}
            }
        }
    }
    let (mut items, mut ids) = (items.to_vec(), Vec::new());
    numbers(&items, &mut ids, &mut Vec::new(), &mut false);
    rename(&mut items, &ids, fresh);
    items
}

fn fresh(step: usize) -> u32 {
    (step as u32 + 1) << 16
}

/// What is to be shown, the last first: a file of the inner form is read by
/// each sequence of the outer one.
fn start(outer: &Form, inner: &Form) -> Option<Vec<Goal>> {
    let one = |items: &Vec<Item>| known_when_used(items, &mut Vec::new(), true);
    let read = |form: &Form| form.sequences().all(one);
    if !read(outer) || !read(inner) {
        return None;
    }
    let bytes = (0..=255).all(|byte| outer.bytes.has(byte) || !inner.bytes.has(byte));
    let among: Rc<Vec<Vec<Item>>> = match inner.also[..] {
        [] => Rc::default(),
        _ => Rc::new(inner.sequences().cloned().collect()),
    };
    let goal = |outer: &Vec<Item>| Goal {
        outer: outer.clone(),
        inner: inner.items.clone(),
        open: true,
        among: among.clone(),
    };
    let mut goals: Vec<Goal> = outer.sequences().map(goal).collect();
    goals.reverse();
    bytes.then_some(goals)
}

impl Proof {
    /// Whether this is a proof that every file of `inner` is one of `outer`:
    /// the steps are taken one by one, and nothing is looked for.
    pub fn check(&self, outer: &Form, inner: &Form) -> bool {
        let Some(mut goals) = start(outer, inner) else {
            return false;
        };
        let mut known = Known::default();
        for (at, step) in self.steps.iter().enumerate() {
            let Some(goal) = goals.pop() else {
                return false;
            };
            match apply(&goal, *step, &mut known, fresh(at)) {
                Some(more) => goals.extend(more),
                None => return false,
            }
        }
        goals.is_empty() && known.holes == self.holes
    }
}

/// Looks for a proof that every file of `inner` is one of `outer`.
pub fn prove(outer: &Form, inner: &Form) -> Option<Proof> {
    let mut search = Search {
        tried: 0,
        steps: Vec::new(),
    };
    let holes = search.find(start(outer, inner)?, Known::default())?.holes;
    Some(Proof {
        steps: search.steps,
        holes,
    })
}

struct Search {
    tried: usize,
    steps: Vec<Step>,
}

impl Search {
    fn find(&mut self, mut goals: Vec<Goal>, known: Known) -> Option<Known> {
        let Some(goal) = goals.pop() else {
            return Some(known);
        };
        if self.steps.len() >= LONGEST {
            return None;
        }
        for step in steps(&goal) {
            self.tried += 1;
            if self.tried > TRIED {
                return None;
            }
            let mut known = known.clone();
            let Some(more) = apply(&goal, step, &mut known, fresh(self.steps.len())) else {
                continue;
            };
            let goals = goals.iter().cloned().chain(more).collect();
            self.steps.push(step);
            if let Some(known) = self.find(goals, known) {
                return Some(known);
            }
            self.steps.pop();
        }
        None
    }
}

/// The steps worth a try on a goal, the likeliest first.
fn steps(goal: &Goal) -> Vec<Step> {
    if !goal.among.is_empty() {
        let mut all: Vec<usize> = (0..goal.among.len()).collect();
        all.sort_by_key(|&one| goal.among[one] != goal.outer);
        return all.into_iter().map(Step::From).collect();
    }
    let Some(first) = goal.outer.first() else {
        let ends = goal.open || goal.inner.is_empty();
        return if ends { vec![Step::Done] } else { Vec::new() };
    };
    let mut steps = vec![Step::First];
    if goal.inner.first() == Some(first) {
        steps.insert(0, Step::Same);
    }
    match first {
        Item::Gap(_) => {
            steps.retain(|step| *step == Step::Same);
            for at in 0..=goal.inner.len() {
                steps.push(Step::Hold(at, 0));
                let cuts = match goal.inner.get(at) {
                    Some(Item::Lit(bytes)) => bytes.len(),
                    Some(Item::Gap(Width::Is(n))) => {
                        // All of the gap that this one leaves room for.
                        let held = goal.inner[..at].iter().map(super::form::fixed).sum();
                        if let (Item::Gap(Width::Is(all)), Some(held)) = (first, held)
                            && let Some(cut) = u64::checked_sub(*all, held)
                            && cut > 0
                            && cut < *n
                        {
                            steps.push(Step::Hold(at, cut as usize));
                        }
                        0
                    }
                    _ => 0,
                };
                steps.extend((1..cuts).map(|cut| Step::Hold(at, cut)));
            }
        }
        Item::Rep { .. } => steps.extend([Step::Once, Step::Absent]),
        Item::Opt(_) => steps.extend([Step::There, Step::Absent]),
        Item::Choice(all) => steps.extend((0..all.len()).map(Step::Pick)),
        _ => {}
    }
    match goal.inner.first() {
        Some(Item::Choice(_) | Item::Opt(_)) => steps.push(Step::Cases),
        Some(Item::Rep {
            count: Count::Some, ..
        }) => steps.push(Step::Unroll),
        _ => {}
    }
    steps
}
