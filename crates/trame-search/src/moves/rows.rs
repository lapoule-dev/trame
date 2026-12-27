//! The rows: records of a fixed size, one after the other to the end.
//!
//! A leaf that goes to the end of its stream becomes some bytes, then
//! records of `k` bytes to the end, each cut into fields by what the
//! columns of the records show ([`template`](super::template)).
//!
//! # Which size
//!
//! No list of sizes is tried. The records go to the end, so `k` divides
//! what any two views have more than one another: every size of
//! [`MAX_ROW`] bytes at most that does is looked at, of which there is one
//! or a few when the views have many lengths. Of views that all have the
//! same length nothing is known, and every size is. They are compared by
//! what their columns cost, each learned apart ([`Shows::apart`]), against
//! the bytes of the leaf in no order. Those that cost least have their
//! template made, [`ROWS_TRIED`] at most. A size that cannot cost less than
//! the best template so far, by the frequencies of its columns
//! ([`Shows::least`]), is passed over. One draft is made of a leaf: the
//! template that costs least, of those that have something to show.
//!
//! Twice the size that is there is a size too, whose template says the same
//! thing twice: it costs more to say, and gains nothing. A size that is so
//! many times the best so far is passed over. Where records come two by two
//! the pair is what costs least, and is the size.
//!
//! # Where the records start
//!
//! A template that is shifted by one byte is one of the same period, and
//! its columns show as much. The records go to the end, so that is where
//! they are counted from: the last one ends where the view does, and the
//! bytes that are left before the first are the phase, `len % k`. It is the
//! same in every view, as `k` divides the differences. So a header does not
//! shift the records, and no choice is made of the phase. What is left to
//! say is whether a header is longer than one record: the first records
//! are then none, and spoil the columns. Each of `len % k`, `len % k + k`
//! and so on is looked at as where the records start, [`MAX_AHEAD`] bytes at
//! most, with what the bytes before it cost as a field of their own, and
//! the one that costs least is kept for each size.
//!
//! # What it claims
//!
//! Some view has two records at least, and the records are alike
//! ([`Rows::are_alike`]): nothing shows a repetition that nothing repeats.
//! What the bytes before the records save by being apart is no gain of the
//! records: a cut does as much.
//!
//! Where the template has constants, the move claims that they are always
//! so, and goes through the gate of every claim: with what they determine,
//! and with what they show against the bytes of the leaf. The constants of
//! one template are one claim: that the bytes are records of this kind.
//! Where no constant shows enough, the records are plain bytes, cut into
//! fields. The move then claims only that the size of the leaf is a whole
//! number of records, after what is before them. The scorer counts nothing
//! for it, as it pays the lengths first, and the move is proposed only when
//! it saves bits under the code that learns.

use std::sync::LazyLock;

use trame_core::model::{Library, Repeat};
use trame_score::description_bits;

use super::template::{Rows, Said, Shows, Template, learned, own};
use crate::moves::{Bound, Change, Draft, Move, Reached, Says, Seen};
use crate::shape::{self, Parts, Reach};
use crate::views::{Counts, View};

/// The longest record that is looked for. [`Reached`] counts, as `row`, the
/// leaves whose lengths a longer one divides as well.
pub const MAX_ROW: usize = 128;

pub(crate) const ROW: Bound = Bound {
    name: "max_row",
    most: MAX_ROW,
    reached: "row",
};

/// The most bytes before the first record. [`Reached`] counts, as `ahead`,
/// the leaves where records of a size that was looked at could start
/// further in.
pub const MAX_AHEAD: usize = 64;

pub(crate) const AHEAD: Bound = Bound {
    name: "max_ahead",
    most: MAX_AHEAD,
    reached: "ahead",
};

/// How many sizes of a record have their template made: those whose columns cost least. [`Reached`] counts, as
/// `tried`, the leaves where one more could cost less than the best of them
/// and than no records at all.
pub const ROWS_TRIED: usize = 8;

pub(crate) const TRIED: Bound = Bound {
    name: "rows_tried",
    most: ROWS_TRIED,
    reached: "tried",
};

/// How many bytes of a leaf are looked at to compare the sizes, the last of
/// each view: the template is made of all. [`Reached`] counts, as
/// `looked`, the leaves that have more.
pub const ROWS_LOOKED: usize = 1 << 16;

pub(crate) const LOOKED: Bound = Bound {
    name: "rows_looked",
    most: ROWS_LOOKED,
    reached: "looked",
};

/// What the fields of a record cost to say, and the bytes before the first.
static SAID: LazyLock<Said> = LazyLock::new(|| Said::of(MAX_ROW.max(MAX_AHEAD)));

/// The move, as the table of the moves has it.
pub(crate) struct Engine;

impl Move for Engine {
    fn bounds(&self) -> &'static [Bound] {
        &[ROW, AHEAD, TRIED, LOOKED]
    }

    fn drafts(&self, seen: &Seen, _part: usize, reached: &mut Reached) -> Vec<Draft> {
        rows(seen, reached)
    }
}

/// A size of a record, and how many bytes there are before the first.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct Period {
    size: usize,
    ahead: usize,
}

impl Period {
    /// The records of the views, to the end of each.
    fn rows(self, views: &[View]) -> Rows {
        let of_view = |view: &View| (self.ahead, (view.bytes.len() - self.ahead) / self.size);
        Rows {
            size: self.size,
            of: views.iter().map(of_view).collect(),
        }
    }
}

fn gcd(one: usize, other: usize) -> usize {
    match other {
        0 => one,
        other => gcd(other, one % other),
    }
}

/// The sizes of a record that the lengths of the views allow, each with how
/// many bytes there are before the first at least: what is left of every
/// view by the size. One view has two records.
fn sizes(views: &[View], reached: &mut Reached) -> Vec<Period> {
    let lens = || views.iter().map(|view| view.bytes.len());
    let (Some(shortest), Some(longest)) = (lens().min(), lens().max()) else {
        return Vec::new();
    };
    let apart = lens().fold(0, |apart, len| gcd(apart, len - shortest));
    let period = |size: usize| Period {
        size,
        ahead: shortest % size,
    };
    // A view of twice the size has two records after what is before them.
    let most = longest / 2;
    // Those above the bound: any, or those that divide.
    let above = |parts: usize| (parts, apart / parts);
    let longer = match apart {
        0 => most > MAX_ROW,
        apart => (1..=apart / (MAX_ROW + 1))
            .map(above)
            .any(|(parts, size)| apart % parts == 0 && size <= most),
    };
    if longer {
        reached.at(&ROW);
    }
    let sizes = (2..=MAX_ROW.min(most)).filter(|size| apart % size == 0);
    sizes.map(period).collect()
}

/// A period, by the bytes that were looked at.
struct Compared {
    period: Period,
    /// What the bytes of the leaf cost by it, each column learned apart, and
    /// the least that they can.
    apart: f64,
    least: f64,
}

/// The sizes of a record, each with where the first one starts that costs
/// least, those whose columns cost least first; and whether all the bytes of
/// the leaf were looked at: the last of each view are, [`ROWS_LOOKED`] in
/// all.
fn compared(views: &[View], shows: &Shows, reached: &mut Reached) -> (Vec<Compared>, bool) {
    let mut all = Vec::new();
    let share = ROWS_LOOKED / views.len().max(1);
    let (mut looked, mut further) = (false, false);
    let shortest = views.iter().map(|view| view.bytes.len()).min().unwrap_or(0);
    let longest = views.iter().map(|view| view.bytes.len()).max().unwrap_or(0);
    for period in sizes(views, reached) {
        let size = period.size;
        // The last records of each view: all of them, or its share.
        let mut rows = period.rows(views);
        let mut whole = vec![true; views.len()];
        for ((from, count), whole) in rows.of.iter_mut().zip(&mut whole) {
            let most = (share / size).max(1);
            if *count > most {
                *from += (*count - most) * size;
                *count = most;
                *whole = false;
                looked = true;
            }
        }
        let mut columns = rows.columns(views);
        let mut ahead = Counts::default();
        for view in views {
            ahead.add_bytes(&view.bytes[..period.ahead]);
        }
        let mut from = period.ahead;
        let mut best: Option<Compared> = None;
        loop {
            let field = before(from);
            let one = Compared {
                period: Period { size, ahead: from },
                apart: field + learned(&ahead) + shows.apart(&columns),
                least: field + own(&ahead) + shows.least(&columns),
            };
            if best.as_ref().is_none_or(|best| one.apart < best.apart) {
                best = Some(one);
            }
            // The first record of each view is before the records.
            let next = from + size;
            if next > shortest || longest - next < 2 * size {
                break;
            }
            if next > MAX_AHEAD {
                further = true;
                break;
            }
            for (view, whole) in views.iter().zip(&whole) {
                let first = &view.bytes[from..next];
                ahead.add_bytes(first);
                if *whole {
                    for (column, byte) in columns.iter_mut().zip(first) {
                        column.less_bytes(&[*byte]);
                    }
                }
            }
            from = next;
        }
        all.extend(best);
    }
    for (bound, cut) in [(&LOOKED, looked), (&AHEAD, further)] {
        if cut {
            reached.at(bound);
        }
    }
    all.sort_by(|one, other| {
        let by_cost = one.apart.total_cmp(&other.apart);
        by_cost.then(one.period.cmp(&other.period))
    });
    (all, !looked)
}

/// What a field of the bytes before the records costs to say, under the two
/// codes: nothing when there is none.
fn before(ahead: usize) -> f64 {
    match ahead {
        0 => 0.0,
        len => 2.0 * SAID.bytes(len),
    }
}

/// The records of the leaf, by the template that costs least of those that
/// have something to show.
fn rows(seen: &Seen, reached: &mut Reached) -> Vec<Draft> {
    let (leaf, views) = (seen.leaf, &seen.leaf.views);
    if matches!(leaf.reach, Reach::Fixed(_)) {
        return Vec::new();
    }
    let shows = Shows::of(&seen.all);
    let (compared, whole) = compared(views, &shows, reached);
    let said = &*SAID;
    // The best so far: what it costs, with the bytes before the records, a
    // field of their own, the size of its records, and its draft.
    let mut best: Option<(f64, usize, Draft)> = None;
    let mut tried = 0;
    for Compared { period, least, .. } in compared {
        let (cost, size) = best
            .as_ref()
            .map_or((seen.now(), 0), |best| (best.0, best.1));
        // Of the last bytes only, nothing is known of the others.
        let more = whole && least >= cost;
        if more || size > 0 && period.size % size == 0 {
            continue;
        }
        if tried == ROWS_TRIED {
            reached.at(&TRIED);
            break;
        }
        tried += 1;
        let mut ahead = Counts::default();
        for view in views {
            ahead.add_bytes(&view.bytes[..period.ahead]);
        }
        let rows = period.rows(views);
        let columns = rows.columns(views);
        let mut plain = Counts::default();
        columns.iter().for_each(|column| plain.add(column));
        let made = |constants: bool| {
            let template = Template::of(&columns, &shows, said, constants);
            let cost = before(period.ahead) + ahead.bits() + template.cost;
            let alike = rows.are_alike(views, &template, &shows, said);
            let draft = draft(period, &ahead, template, plain.bits());
            Some((cost, period.size, draft.filter(|_| alike)?))
        };
        let made = made(true).or_else(|| made(false));
        if let Some(made) = made.filter(|made| made.0 < cost) {
            best = Some(made);
        }
    }
    best.into_iter().map(|(_, _, draft)| draft).collect()
}

/// The draft of a template, when it has something to show: constants that
/// show more than the bits that say it all, or, with none, plain bytes that
/// cost less by more than these than the `plain` bits of the same with no
/// order. Nothing for records of one field of plain
/// bytes: the cut of bytes that look alike says nothing of them.
fn draft(period: Period, ahead: &Counts, template: Template, plain: f64) -> Option<Draft> {
    let Template {
        fields,
        words,
        constants,
        learned,
        determines,
        shows,
        lens: _,
        cost: _,
    } = template;
    if constants == 0 && fields.len() < 2 {
        return None;
    }
    let after = learned + ahead.bits();
    let record = Parts {
        seq: fields,
        types: Vec::new(),
    };
    let mut parts = shape::records(record, Repeat::ToEnd);
    let before = (period.ahead > 0).then(|| shape::bytes(period.ahead as u64));
    parts.seq.splice(0..0, before);
    let alone = |parts: &Parts| {
        let Parts { seq, types } = parts.clone();
        description_bits(&Library::alone(shape::ty("null", Parts { seq, types })))
    };
    let said = alone(&parts) - description_bits(&shape::start());
    let enough = match constants {
        0 => plain - learned > said,
        _ => shows > said,
    };
    let from = match period.ahead {
        0 => String::new(),
        ahead => format!("after {ahead} bytes, "),
    };
    enough.then(|| Draft {
        determines,
        claims: Some(match constants {
            0 => Says::There,
            _ => Says::Always,
        }),
        shown: (constants > 0).then_some(shows),
        at: usize::from(period.ahead > 0),
        ..Draft::new(
            format!("{from}records of {} bytes to the end: {words}", period.size),
            Change::Parts(parts),
            after,
        )
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn records_with_no_constant_save_more_than_the_bits_that_say_them() {
        // Rows of a byte of any value and one of two, after two bytes: the
        // draft is held to what the records save, and not to what the bytes
        // before them do.
        let row = |at: u32| {
            [
                (at.wrapping_mul(0x9e37_79b9) >> 13) as u8,
                (at / 3 % 2) as u8,
            ]
        };
        let bytes: Vec<u8> = (0..200).flat_map(row).collect();
        let view = View {
            file: 0,
            start: 0,
            bytes: &bytes,
            tag: None,
        };
        let period = Period { size: 2, ahead: 2 };
        let columns = period.rows(&[view]).columns(&[view]);
        let template = || {
            let shows = Shows::of(&Counts::of(&bytes));
            Template::of(&columns, &shows, &SAID, false)
        };
        assert_eq!(template().words, "1 bytes, 1 bytes");
        let ahead = Counts::of(&bytes[..2]);
        let learned = template().learned;
        let of = |saved: f64| draft(period, &ahead, template(), learned + saved);
        // What the description of the records takes, and the field before.
        let library = |seq: Vec<_>| {
            let types = Vec::new();
            description_bits(&Library::alone(shape::ty("null", Parts { seq, types })))
        };
        let field =
            library(vec![shape::bytes(2), shape::to_end()]) - library(vec![shape::to_end()]);
        assert!(of(field).is_none());
        let one = of(1000.0).expect("a draft");
        assert_eq!((one.determines, one.shown, one.at), (0.0, None, 1));
        assert!((one.after - learned - ahead.bits()).abs() < 1e-9);
        // One field of plain bytes says nothing of the records, whatever it
        // saves.
        let shows = Shows::of(&Counts::of(&bytes));
        let all = [Counts::of(&bytes), Counts::of(&bytes)];
        let plain = Template::of(&all, &shows, &SAID, false);
        assert_eq!(plain.fields.len(), 1);
        assert!(draft(period, &ahead, plain, 1e9).is_none());
    }

    #[test]
    fn constants_are_drafted_by_what_they_show_and_not_by_what_they_determine() {
        // Two hundred records of a constant determine 1600 bits, whatever
        // the bytes around them are.
        let template = |shows: f64| Template {
            lens: vec![1, 1],
            fields: vec![shape::constant(&[0]), shape::bytes(1)],
            words: String::new(),
            constants: 1,
            learned: 0.0,
            determines: 1600.0,
            shows,
            cost: 0.0,
        };
        let period = Period { size: 2, ahead: 0 };
        let of = |shows: f64| draft(period, &Counts::default(), template(shows), 0.0);
        assert!(of(20.0).is_none());
        let one = of(700.0).expect("a draft");
        assert_eq!((one.determines, one.shown), (1600.0, Some(700.0)));
        assert_eq!(one.claims, Some(Says::Always));
    }
}
