//! What two formats have in common: the structure, with holes, that is
//! nearest to both.
//!
//! It is what is called their anti-unification. What the two say alike
//! stays; where they say another number, there is a hole, which each fills
//! with its own. Two rules keep out what only looks alike:
//!
//! - what is in common stands at a known place: it comes after fields that
//!   take a fixed number of bytes in each of the two. That a byte is
//!   somewhere in both says nothing;
//! - fixed bytes are in common from [`LEAST`] of them that are not zero;
//! - a number of bytes is never in common, equal or not: that two headers
//!   take four bytes says nothing of the two. There is a hole wherever some
//!   may stand, but before fixed bytes, whose place counts.

use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet};

use super::form::{Big, Count, Form, Item, Len, More, Place, Width, every_byte, union, width};
use super::graph::weight;
use super::proof::prove;

/// How many bytes, not counting zeros, two formats must share for it not to
/// be chance. With 250 formats there are 31125 pairs: bytes drawn at random
/// would give 0.47 pair that shares two, and 0.002 that shares three.
pub const LEAST: usize = 3;

/// A form that holds both, with a proof for each found, or nothing.
pub fn common(a: &Form, b: &Form) -> Option<Form> {
    let mut pairs = Pairs::default();
    let mut all = Vec::new();
    for x in a.sequences() {
        for y in b.sequences() {
            // The numbers of a sequence are its own.
            pairs.numbers.clear();
            let items = pairs.align(x, y).1;
            let items = linked(items, &mut BTreeSet::new());
            all.push(pairs.loose(items, true));
        }
    }
    let form = Form::of_all(said_once(all), union(a.bytes, b.bytes)).0;
    (prove(&form, a).is_some() && prove(&form, b).is_some()).then_some(form)
}

/// Those of the sequences that say more than the others, what says most
/// first. One that another is inside is left out: with it goes only that two
/// holes are one.
fn said_once(all: Vec<Vec<Item>>) -> Vec<Vec<Item>> {
    if all.len() < 2 {
        return all;
    }
    let alone = |items: Vec<Item>| Form::new(items, every_byte());
    let mut all: Vec<(Vec<Item>, Form)> = all
        .into_iter()
        .map(|items| (items.clone(), alone(items)))
        .filter(|(_, form)| !form.is_anything())
        .collect();
    all.sort_by_cached_key(|(_, form)| (Reverse(weight(&form.items)), form.items.clone()));
    let mut kept: Vec<(Vec<Item>, Form)> = Vec::new();
    for (items, form) in all {
        if kept.iter().all(|(_, held)| prove(&form, held).is_none()) {
            kept.push((items, form));
        }
    }
    kept.into_iter().map(|(items, _)| items).collect()
}

#[derive(Default)]
struct Pairs {
    /// The two numbers that each number of what is common stands for.
    numbers: BTreeMap<(u32, u32), u32>,
    /// The hole for two byte orders: the same wherever these two are met,
    /// so that a format has one order and not one for each number.
    orders: BTreeMap<(Big, Big), u32>,
    holes: u32,
}

impl Pairs {
    fn id(&mut self, a: u32, b: u32) -> u32 {
        let next = self.numbers.len() as u32;
        *self.numbers.entry((a, b)).or_insert(next)
    }

    fn hole(&mut self) -> u32 {
        self.holes += 1;
        self.holes
    }

    fn width(&mut self, a: Width, b: Width) -> Width {
        match (a, b) {
            (Width::Any, _) | (_, Width::Any) => Width::Any,
            (Width::Is(n), Width::Is(m)) if n == m => a,
            _ => Width::Hole(self.hole()),
        }
    }

    fn order(&mut self, a: Big, b: Big) -> Big {
        match (a, b) {
            (Big::Any, _) | (_, Big::Any) => Big::Any,
            (Big::Is(x), Big::Is(y)) if x == y => a,
            _ => match self.orders.get(&(a, b)) {
                Some(hole) => Big::Hole(*hole),
                None => {
                    let hole = self.hole();
                    self.orders.insert((a, b), hole);
                    Big::Hole(hole)
                }
            },
        }
    }

    /// What is common, and how much it says. Of the ways to put the items of
    /// one against those of the other, the one that says most.
    fn align(&mut self, a: &[Item], b: &[Item]) -> (u64, Vec<Item>) {
        let (n, m) = (a.len(), b.len());
        let mut met = vec![vec![None; m]; n];
        for (i, x) in a.iter().enumerate() {
            for (j, y) in b.iter().enumerate() {
                met[i][j] = self.meet(x, y);
            }
        }
        // What is passed over must take a fixed number of bytes: after what
        // does not, no place is known.
        let mut best = vec![vec![0u64; m + 1]; n + 1];
        for i in (0..n).rev() {
            for j in (0..m).rev() {
                let mut most = 0;
                if let Some((score, items)) = &met[i][j] {
                    let goes_on = items.last() != Some(&Item::Gap(Width::Any));
                    most = score + if goes_on { best[i + 1][j + 1] } else { 0 };
                }
                if width(&a[i]) != Width::Any {
                    most = most.max(best[i + 1][j]);
                }
                if width(&b[j]) != Width::Any {
                    most = most.max(best[i][j + 1]);
                }
                best[i][j] = most;
            }
        }
        let (mut i, mut j, mut out) = (0, 0, Vec::new());
        let mut from = (Some(Width::Is(0)), Some(Width::Is(0)));
        while i < n && j < m && best[i][j] > 0 {
            if let Some((score, items)) = &met[i][j] {
                let ends = items.last() == Some(&Item::Gap(Width::Any));
                let rest = if ends { 0 } else { best[i + 1][j + 1] };
                if best[i][j] == score + rest {
                    out.push(self.gap(from));
                    out.extend(items.iter().cloned());
                    from = (Some(Width::Is(0)), Some(Width::Is(0)));
                    (i, j) = (i + 1, j + 1);
                    if ends {
                        return (best[0][0], out);
                    }
                    continue;
                }
            }
            if width(&a[i]) != Width::Any && best[i][j] == best[i + 1][j] {
                from.0 = wider(from.0, &a[i]);
                i += 1;
            } else {
                from.1 = wider(from.1, &b[j]);
                j += 1;
            }
        }
        from.0 = a[i..].iter().fold(from.0, wider);
        from.1 = b[j..].iter().fold(from.1, wider);
        out.push(self.gap(from));
        (best[0][0], out)
    }

    /// The items with a hole for each number of bytes: see the rules above.
    /// What follows the last of `open` items is not said.
    fn loose(&mut self, items: Vec<Item>, open: bool) -> Vec<Item> {
        let mut out: Vec<Item> = Vec::new();
        let any = Item::Gap(Width::Any);
        let mut items = items
            .into_iter()
            .filter(|item| *item != Item::Gap(Width::Is(0)));
        let mut next = items.next();
        while let Some(item) = next {
            next = items.next();
            let hole = Item::Gap(Width::Hole(self.hole()));
            match item {
                Item::Gap(Width::Any) => {
                    out.push(any);
                    return out;
                }
                Item::Gap(_) if matches!(next, Some(Item::Lit(_))) => out.push(item),
                Item::Gap(_) => out.push(hole),
                Item::Num { .. } => out.extend([hole, item]),
                Item::Sized { len, body } => {
                    let body = self.loose(body, true);
                    let len = match len {
                        Len::Field(id, _) => Len::Field(id, More::Hole(self.hole())),
                        len => len,
                    };
                    out.extend([hole, Item::Sized { len, body }]);
                }
                Item::Rep { count, body } => {
                    let body = self.loose(body, false);
                    out.extend([hole, Item::Rep { count, body }]);
                }
                item => out.push(item),
            }
        }
        // Whatever ends an element, such as padding.
        if !open && out.iter().any(|item| !matches!(item, Item::Gap(_))) {
            out.push(any);
        }
        out
    }

    /// The gap that stands for what was passed over on each side.
    fn gap(&mut self, from: (Option<Width>, Option<Width>)) -> Item {
        Item::Gap(match from {
            (Some(a), Some(b)) => self.width(a, b),
            _ => Width::Any,
        })
    }

    /// What two items have in common, when it says something.
    fn meet(&mut self, a: &Item, b: &Item) -> Option<(u64, Vec<Item>)> {
        match (a, b) {
            (Item::Lit(x), Item::Lit(y)) => {
                let start = x.iter().zip(y).take_while(|(x, y)| x == y).count();
                if x[..start].iter().filter(|&&byte| byte != 0).count() < LEAST {
                    return None;
                }
                let left = |bytes: &[u8]| Width::Is((bytes.len() - start) as u64);
                let left = self.width(left(x), left(y));
                let items = vec![Item::Lit(x[..start].to_vec()), Item::Gap(left)];
                Some((8 * start as u64, items))
            }
            (
                Item::Num { id, width, big },
                Item::Num {
                    id: j,
                    width: wide,
                    big: order,
                },
            ) => {
                let one = Width::Is(1);
                // One byte has no order: the other says it.
                let big = match () {
                    () if *width == one => *order,
                    () if *wide == one => *big,
                    () => self.order(*big, *order),
                };
                let num = Item::Num {
                    id: self.id(*id, *j),
                    width: self.width(*width, *wide),
                    big,
                };
                Some((3 + u64::from(width == wide), vec![num]))
            }
            (Item::Sized { len, body }, Item::Sized { len: held, body: b }) => {
                let len = match (len, held) {
                    (Len::Const(n), Len::Const(m)) if n == m => Len::Const(*n),
                    (Len::Field(i, more), Len::Field(j, other)) => {
                        let more = match more == other {
                            true => *more,
                            false => More::Hole(self.hole()),
                        };
                        Len::Field(self.id(*i, *j), more)
                    }
                    _ => return None,
                };
                let (score, body) = self.align(body, b);
                Some((10 + score, vec![Item::Sized { len, body }]))
            }
            (
                Item::Rep { count, body },
                Item::Rep {
                    count: held,
                    body: b,
                },
            ) => {
                let count = match (count, held) {
                    (Count::Field(i), Count::Field(j)) => Count::Field(self.id(*i, *j)),
                    (x, y) if x == y => *x,
                    (Count::Some | Count::Const(1..), Count::Some | Count::Const(1..)) => {
                        Count::Some
                    }
                    _ => return None,
                };
                let (score, body) = self.align(body, b);
                Some((5 + score, vec![Item::Rep { count, body }]))
            }
            (Item::Seek(Place::Field(i, more)), Item::Seek(Place::Field(j, other))) => {
                let more = match more == other {
                    true => *more,
                    false => More::Hole(self.hole()),
                };
                let place = Place::Field(self.id(*i, *j), more);
                Some((6, vec![Item::Seek(place)]))
            }
            (Item::Seek(x), Item::Seek(y)) if x == y => Some((6, vec![a.clone()])),
            (Item::Term(x), Item::Term(y)) if x == y => Some((8, vec![Item::Term(*x)])),
            (Item::Opt(x), Item::Opt(y)) => {
                let (score, body) = self.align(x, y);
                (score > 0).then(|| (score, vec![Item::Opt(body)]))
            }
            (Item::Choice(x), Item::Choice(y)) if x == y => Some((8, vec![a.clone()])),
            _ => None,
        }
    }
}

fn wider(sum: Option<Width>, item: &Item) -> Option<Width> {
    match (sum?, width(item)) {
        (_, Width::Any) => None,
        (Width::Is(n), Width::Is(m)) => Some(Width::Is(n + m)),
        (hole @ Width::Hole(_), _) | (_, hole) => Some(hole),
    }
}

/// The items, where a length or a count that refers to a number that is not
/// in common is not said any more.
fn linked(items: Vec<Item>, known: &mut BTreeSet<u32>) -> Vec<Item> {
    let mut out = Vec::new();
    for item in items {
        match item {
            Item::Num { id, .. } => {
                known.insert(id);
                out.push(item);
            }
            Item::Sized { len, body } => {
                let body = linked(body, known);
                match len {
                    Len::Field(id, _) if !known.contains(&id) => {
                        out.extend(body);
                        out.push(Item::Gap(Width::Any));
                        return out;
                    }
                    _ => out.push(Item::Sized { len, body }),
                }
            }
            Item::Rep { count, body } => match count {
                Count::Field(id) if !known.contains(&id) => {
                    out.push(Item::Gap(Width::Any));
                    return out;
                }
                // What is read inside is not known outside.
                count => {
                    let body = linked(body, &mut known.clone());
                    out.push(Item::Rep { count, body });
                }
            },
            // From a place that is not known, nothing is.
            Item::Seek(Place::Field(id, _)) if !known.contains(&id) => return out,
            Item::Opt(body) => out.push(Item::Opt(linked(body, &mut known.clone()))),
            item => out.push(item),
        }
    }
    out
}
