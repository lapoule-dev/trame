//! The chain: records of a tag, a length and a body, one after the other.
//!
//! From an offset in the views, a record is `[tag][length][body]`: a tag of
//! no byte, one or two, read as one number, the first byte highest; a
//! length that is a `u1`, a `u2` or a `u4` of either order; and a body of
//! `length - k` bytes, where `k` is nothing, the width of the length, or
//! that and the width of the tag. Every view is walked. A shape is proposed
//! when, in every view, the walk lands exactly on the end, or passes a
//! record whose tag is the same value in every view, for the first time in
//! each: the records then go on until that tag, and what follows is a leaf
//! to the end.
//!
//! A relation needs something that varies: a shape is proposed only when
//! the length of the records that it reads takes two values at least, all
//! views together. A length that is worth the same in every record seen is
//! not shown to be a length: bytes that are always the same would walk as
//! well, and a file where they differ would be refused.
//!
//! A chain is proposed only when its walking is worth more than saying it.
//! Bytes that have no such structure walk too, now and then: a walk is read
//! from them as from any others, and it ends somewhere. The **surprise** of
//! the walks of a shape is the sum, over the views, of `-log2` of the chance
//! that a walk over such bytes ends as this one does (`surprise`):
//!
//! - for records that stop at a tag `X`, `min(1, R * f)`: the walk read `R`
//!   records in the view, and `f` is the share of the places of the bytes of
//!   the leaf, all views together, where the bytes of a tag are worth `X`.
//!   Each record read had that chance of being the last;
//! - for records to the end, `min(1, R / size)`, `size` being the bytes of
//!   the view: the last record ends on the last byte with one chance in the
//!   mean size of a record.
//!
//! A view where no record is read shows nothing. The shape is proposed when
//! the surprise is more than the bits that the description grows by to say
//! it (`Draft::shown`). This null model is a first one, to confirm: it
//! takes the views as independent, a tag as no likelier at the start of a
//! record than anywhere, and a record as likely to end on any byte.

use std::collections::BTreeMap;
use std::num::NonZero;

use trame_core::prim::Prim;
use trame_score::code::Whole;
use trame_score::fit::{Fit, Tail};

use crate::moves::{Bound, CUT, Change, Draft, MAX_CUT, Move, Reached, Says, Seen};
use crate::outline::Signed;
use crate::shape::{self, Chain, Parts, Reach};
use crate::views::{Counts, View};

/// The most records that a chain is walked for in one view. A view that has
/// more is of no chain: [`Reached`] counts, as `records`, the shapes of
/// chain given up there.
pub const MAX_RECORDS: usize = 1 << 16;

pub(crate) const RECORDS: Bound = Bound {
    name: "max_records",
    most: MAX_RECORDS,
    reached: "records",
};

/// How many tag values are tried as the last of a chain: those that the
/// walks meet latest. [`Reached`] counts, as `stops`, the shapes of chain
/// from one offset whose walks all meet more tags.
pub const STOPS: usize = 6;

pub(crate) const STOPPED: Bound = Bound {
    name: "stops",
    most: STOPS,
    reached: "stops",
};

/// The move, as the table of the moves has it.
pub(crate) struct Engine;

impl Move for Engine {
    /// The shapes of chain from each offset are a part of their own.
    fn parts(&self) -> NonZero<usize> {
        NonZero::<usize>::MIN.saturating_add(MAX_CUT)
    }

    fn bounds(&self) -> &'static [Bound] {
        &[RECORDS, STOPPED, CUT]
    }

    fn drafts(&self, seen: &Seen, from: usize, reached: &mut Reached) -> Vec<Draft> {
        chains(seen, from, reached)
    }
}

/// One record of a walk.
#[derive(Clone, Copy)]
struct Record {
    tag: u64,
    length: u64,
    /// Where it starts in the view, and where its body starts and ends.
    start: usize,
    body: (usize, usize),
}

/// The records of one view from an offset, as far as they go, and whether
/// they end where the view does. Nothing after [`MAX_RECORDS`] records.
fn walk(bytes: &[u8], from: usize, chain: &Chain) -> Option<(Vec<Record>, bool)> {
    let width = chain.length.size();
    let mut records = Vec::new();
    let mut at = from;
    loop {
        if at == bytes.len() {
            return Some((records, true));
        }
        if records.len() == MAX_RECORDS {
            return None;
        }
        let body = at + chain.tag + width;
        let Some(head) = bytes.get(at..body) else {
            return Some((records, false));
        };
        let tag = head[..chain.tag].iter();
        let tag = tag.fold(0, |tag, byte| tag << 8 | u64::from(*byte));
        let length = chain.length.read(&head[chain.tag..]);
        let held = length.and_then(|length| length.checked_sub(chain.counted));
        let end = held.and_then(|held| body.checked_add(usize::try_from(held).ok()?));
        let (Some(length), Some(end)) = (length, end.filter(|end| *end <= bytes.len())) else {
            return Some((records, false));
        };
        records.push(Record {
            tag,
            length,
            start: at,
            body: (body, end),
        });
        at = end;
    }
}

/// The walks of every view for one shape, when they may be of a chain: all
/// of them land on the end, or all of them meet one same tag at least.
struct Walks {
    records: Vec<Vec<Record>>,
    /// Whether every walk lands on the end of its view.
    lands: bool,
    /// The tags that every walk meets, with how many records are read
    /// before each is first met, in all.
    met: BTreeMap<u64, usize>,
}

fn walks(views: &[View], from: usize, chain: &Chain, reached: &mut Reached) -> Option<Walks> {
    let mut all = Walks {
        records: Vec::new(),
        lands: true,
        met: BTreeMap::new(),
    };
    for (index, view) in views.iter().enumerate() {
        let Some((records, lands)) = walk(view.bytes, from, chain) else {
            reached.at(&RECORDS);
            return None;
        };
        all.lands &= lands;
        let mut first = BTreeMap::new();
        if chain.tag > 0 {
            for (place, record) in records.iter().enumerate() {
                first.entry(record.tag).or_insert(place);
            }
        }
        match index {
            0 => all.met = first,
            _ => {
                all.met.retain(|tag, _| first.contains_key(tag));
                for (tag, places) in &mut all.met {
                    *places += first[tag];
                }
            }
        }
        if !all.lands && all.met.is_empty() {
            return None;
        }
        all.records.push(records);
    }
    Some(all)
}

/// The records of a walk that a chain reads: all of them, or those up to
/// the first whose tag is its last.
fn read<'a>(records: &'a [Record], chain: &Chain) -> &'a [Record] {
    let last = match chain.until {
        Some(tag) => records.iter().position(|record| record.tag == tag),
        None => records.len().checked_sub(1),
    };
    last.map_or(&records[..0], |last| &records[..=last])
}

/// Whether the length of the records that a chain reads takes two values at
/// least, all views together.
fn varies(walks: &Walks, chain: &Chain) -> bool {
    let read = walks
        .records
        .iter()
        .flat_map(|records| read(records, chain));
    let mut lengths = read.map(|record| record.length);
    let first = lengths.next();
    lengths.any(|length| Some(length) != first)
}

/// What the bytes of the leaf would take as this chain: what comes before
/// the records, their tags, their lengths, their bodies, and what comes
/// after the last when they stop at a tag.
fn after(seen: &Seen, from: usize, chain: &Chain, walks: &Walks) -> f64 {
    let mut tags = Whole::new(8 * chain.tag as u32);
    let mut lengths = Whole::new(8 * chain.length.size() as u32);
    let mut bits = 0.0;
    let (mut before, mut bodies) = (Counts::default(), Counts::default());
    let mut rests = Counts::default();
    for (view, records) in seen.leaf.views.iter().zip(&walks.records) {
        let read = read(records, chain);
        let end = read.last().map_or(from, |record| record.body.1);
        before.add_bytes(&view.bytes[..from]);
        // The bodies are what the records hold that is no tag and no
        // length.
        let mut held = seen.sums.counts(view, from, end);
        for record in read {
            if chain.tag > 0 {
                bits += tags.take(record.tag);
            }
            bits += lengths.take(record.length);
            held.less_bytes(&view.bytes[record.start..record.body.0]);
        }
        bodies.add(&held);
        if chain.until.is_some() {
            rests.add(&seen.sums.counts(view, end, view.bytes.len()));
        }
    }
    bits + before.bits() + bodies.bits() + rests.bits()
}

/// What a chain determines of the bytes that its views read, in bits: each
/// length is one of the values for which its body fits in what is left of
/// the view. When the records go to the end, it leaves nothing after it, or
/// as much as a record without a body takes ([`trame_score::fit`]).
///
/// It is summed over every record of every view: a repetition inside a file
/// counts at each place where it is. A view is the whole stream that its
/// records are read in, or goes to the end of it.
fn determines(seen: &Seen, chain: &Chain, walks: &Walks) -> f64 {
    let width = 8 * chain.length.size() as u32;
    let sizes = (1, -i128::from(chain.counted));
    let Some(fit) = Fit::sizes(width, false, sizes, 1) else {
        return 0.0;
    };
    let tail = match chain.until {
        Some(_) => Tail::Any,
        None => Tail::Rounds((chain.tag + chain.length.size()) as u64),
    };
    let views = seen.leaf.views.iter().zip(&walks.records);
    let of_view = |(view, records): (&View, &Vec<Record>)| {
        let left = |record: &Record| (view.bytes.len() - record.body.0) as u64;
        let bits = |record: &Record| f64::from(width) - fit.free_bits(left(record), tail);
        read(records, chain).iter().map(bits).sum::<f64>()
    };
    views.map(of_view).sum()
}

/// The surprise of the walks of a chain, in bits: the sum, over the views,
/// of `-log2` of the chance that a walk over bytes that have no such
/// structure ends as the walk of the view does.
fn surprise(seen: &Seen, chain: &Chain, walks: &Walks) -> f64 {
    let share = chain.until.map(|tag| seen.share(chain.tag, tag));
    let views = seen.leaf.views.iter().zip(&walks.records);
    let chance = |(view, records): (&View, &Vec<Record>)| {
        let read = read(records, chain).len() as f64;
        match share {
            // No record is read: nothing is shown.
            _ if read == 0.0 => 1.0,
            Some(share) => (read * share).min(1.0),
            None => (read / view.bytes.len() as f64).min(1.0),
        }
    };
    views.map(|walk| -chance(walk).log2()).sum()
}

/// The fields of a chain from an offset: the bytes before it, the records,
/// and what follows them when they stop at a tag.
fn parts(from: usize, chain: &Chain) -> Parts {
    let Parts { seq, types } = chain.parts();
    let before = (from > 0).then(|| shape::bytes(from as u64));
    let rest = chain.until.map(|_| shape::to_end());
    Parts {
        seq: before.into_iter().chain(seq).chain(rest).collect(),
        types,
    }
}

fn words(from: usize, chain: &Chain) -> String {
    let before = match from {
        0 => String::new(),
        from => format!("after {from} bytes, "),
    };
    let tag = match chain.tag {
        0 => "",
        1 => "a tag of one byte, ",
        _ => "a tag of two bytes, ",
    };
    let body = match chain.counted {
        0 => "length".to_string(),
        counted => format!("length - {counted}"),
    };
    let end = match chain.until {
        Some(tag) => format!("until the tag {tag:#x}"),
        None => "to the end".to_string(),
    };
    let length = chain.length.name();
    format!("{before}records of {tag}a length {length} and {body} bytes, {end}")
}

/// The chains that the views of a leaf are from one offset, of all the
/// shapes: on a leaf that goes to the end of its stream, or whose size is
/// worked out.
fn chains(seen: &Seen, from: usize, reached: &mut Reached) -> Vec<Draft> {
    let views = &seen.leaf.views;
    let fits = views.iter().all(|view| view.bytes.len() >= from);
    if matches!(seen.leaf.reach, Reach::Fixed(_)) || !fits {
        return Vec::new();
    }
    let lengths = ["u1", "u2be", "u2le", "u4be", "u4le"];
    let lengths = lengths.iter().filter_map(|name| Prim::from_name(name));
    let mut drafts = Vec::new();
    for (tag, length) in lengths.flat_map(|length| (0..=2).map(move |tag| (tag, length))) {
        let mut counts = vec![0, length.size() as u64, (length.size() + tag) as u64];
        counts.dedup();
        for counted in counts {
            let mut chain = Chain {
                tag,
                length,
                counted,
                until: None,
            };
            let Some(walks) = walks(views, from, &chain, reached) else {
                continue;
            };
            // To the end, then until each tag that every walk meets: those
            // met latest first.
            let mut stops: Vec<(u64, usize)> =
                walks.met.iter().map(|(tag, at)| (*tag, *at)).collect();
            stops.sort_by_key(|(tag, at)| (std::cmp::Reverse(*at), *tag));
            if stops.len() > STOPS {
                reached.at(&STOPPED);
            }
            let stops = stops.into_iter().take(STOPS).map(|(tag, _)| Some(tag));
            for until in walks.lands.then_some(None).into_iter().chain(stops) {
                chain.until = until;
                // Nothing shows that a number which never varies is a
                // length.
                if !varies(&walks, &chain) {
                    continue;
                }
                drafts.push(Draft {
                    words: words(from, &chain),
                    change: Change::Parts(parts(from, &chain)),
                    after: after(seen, from, &chain, &walks),
                    determines: determines(seen, &chain, &walks),
                    claims: Some(Says::Always),
                    signed: Signed::default(),
                    shown: Some(surprise(seen, &chain, &walks)),
                });
            }
        }
    }
    drafts
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::shape::Place;
    use crate::views::{Leaf, Sums};

    /// A leaf that goes to the end, found once in each of these files.
    fn leaf<'f>(files: &[&'f [u8]]) -> Leaf<'f> {
        let view = |(file, bytes): (usize, &&'f [u8])| View {
            file,
            start: 0,
            bytes,
            tag: None,
        };
        Leaf {
            path: "null/f0".into(),
            place: Place {
                types: Vec::new(),
                attr: 0,
            },
            reach: Reach::ToEnd,
            room: false,
            tag: None,
            cases: 0,
            context: crate::views::Context::default(),
            determined: 0.0,
            two_places: false,
            views: files.iter().enumerate().map(view).collect(),
        }
    }

    /// Records of a tag of so many bytes, a length of one byte and as many
    /// bytes.
    fn shape(tag: usize, until: Option<u64>) -> Chain {
        Chain {
            tag,
            length: Prim::from_name("u1").unwrap(),
            counted: 0,
            until,
        }
    }

    /// The surprise of the walks of a shape from an offset in these files.
    fn surprised(files: &[&[u8]], from: usize, chain: &Chain) -> f64 {
        let leaf = leaf(files);
        let sums = Sums::of(files);
        let seen = Seen::new(&leaf, &sums);
        let walks = walks(&leaf.views, from, chain, &mut Reached::default()).expect("walks");
        surprise(&seen, chain, &walks)
    }

    /// A file of one record of each of these tags, of a tag of one byte, a
    /// length of one byte and as many bytes, each one byte longer than
    /// the one before.
    fn of_tags(tags: std::ops::RangeInclusive<u8>, first: u8) -> Vec<u8> {
        let record = |(at, tag): (usize, u8)| {
            let len = first + at as u8;
            [vec![tag, len], vec![0xff; usize::from(len)]].concat()
        };
        tags.enumerate().flat_map(record).collect()
    }

    #[test]
    fn it_is_counted_when_the_walks_meet_more_tags_than_are_tried_as_the_last() {
        let stops = |tags: std::ops::RangeInclusive<u8>| {
            let files = [of_tags(tags.clone(), 3), of_tags(tags, 5)];
            let files: Vec<&[u8]> = files.iter().map(Vec::as_slice).collect();
            let leaf = leaf(&files);
            let sums = Sums::of(&files);
            let mut reached = Reached::default();
            let drafts = chains(&Seen::new(&leaf, &sums), 0, &mut reached);
            let shape = "records of a tag of one byte, a length u1 and length bytes, until ";
            let until = |draft: &Draft| draft.words.strip_prefix(shape).map(str::to_string);
            let until: Vec<String> = drafts.iter().filter_map(until).collect();
            let first = until.contains(&"the tag 0x21".to_string());
            (until.len(), first, reached.of("stops"))
        };
        // As many tags as are tried: each is a last one, the first too.
        assert_eq!(stops(0x21..=0x26), (STOPS, true, 0));
        // One tag more: the six that are met latest are tried, and it is
        // counted that one was not, the first.
        assert_eq!(stops(0x21..=0x27), (STOPS, false, 1));
    }

    #[track_caller]
    fn close(one: f64, other: f64) {
        assert!((one - other).abs() < 1e-9, "{one} and {other}");
    }

    #[test]
    fn records_that_stop_at_a_tag_surprise_as_the_tag_is_rare() {
        // Two records, then one: the tag 0xee is 3 of the 12 bytes.
        let files: [&[u8]; 2] = [
            &[0xa0, 1, 0x55, 0xee, 0, 0x11, 0x22],
            &[0xee, 2, 1, 2, 0xee],
        ];
        // min(1, 2 * 3 / 12) is 1 / 2, and min(1, 1 * 3 / 12) is 1 / 4: one
        // bit and two.
        close(surprised(&files, 0, &shape(1, Some(0xee))), 3.0);
        // Five records in a file where five bytes in sixteen are the tag:
        // min(1, 25 / 16) is 1, and nothing is shown.
        let often: [&[u8]; 1] = [&[1, 0, 2, 0, 3, 0, 4, 0, 9, 0, 9, 9, 9, 9, 7, 7]];
        close(surprised(&often, 0, &shape(1, Some(9))), 0.0);
    }

    #[test]
    fn a_tag_of_two_bytes_is_counted_at_every_place_of_two_bytes() {
        let files: [&[u8]; 2] = [&[0xff, 0xda, 0, 0xff, 0xda], &[0xff, 0xda, 1, 7]];
        let leaf = leaf(&files);
        let sums = Sums::of(&files);
        let seen = Seen::new(&leaf, &sums);
        // Seven places of two bytes, and three hold ff da; one holds da 00.
        close(seen.share(2, 0xffda), 3.0 / 7.0);
        close(seen.share(2, 0xda00), 1.0 / 7.0);
        close(seen.share(2, 0x1234), 0.0);
        // Nine places of one byte.
        close(seen.share(1, 0xff), 3.0 / 9.0);
        close(seen.share(1, 0x07), 1.0 / 9.0);
        // No place: nothing is rare.
        let none = Leaf {
            views: Vec::new(),
            ..leaf.clone()
        };
        close(Seen::new(&none, &sums).share(2, 0xffda), 1.0);
        // One record in each file, of the tag ff da: 3 / 7 twice.
        let bits = -2.0 * (3.0f64 / 7.0).log2();
        close(surprised(&files, 0, &shape(2, Some(0xffda))), bits);
    }

    #[test]
    fn records_to_the_end_surprise_as_a_record_is_long() {
        // After one byte, two records in a file of six bytes, and one in a
        // file of eight: 2 / 6 and 1 / 8. A file of that one byte has no
        // record, and shows nothing.
        let files: [&[u8]; 3] = [
            &[9, 0xa0, 1, 0x55, 0xa1, 0],
            &[9, 0xa0, 5, 1, 2, 3, 4, 5],
            &[9],
        ];
        let bits = 3.0f64.log2() + 3.0;
        close(surprised(&files, 1, &shape(1, None)), bits);
    }
}
