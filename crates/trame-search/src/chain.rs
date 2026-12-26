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

use std::collections::BTreeMap;

use trame_core::prim::Prim;
use trame_score::code::Whole;

use crate::moves::{Change, Draft, Kind, MAX_RECORDS, Reached, STOPS, Seen};
use crate::shape::{self, Chain, Parts, Reach};
use crate::views::{Counts, View};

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
            reached.records += 1;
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
pub(crate) fn chains(seen: &Seen, from: usize, reached: &mut Reached) -> Vec<Draft> {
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
            let stops = stops.into_iter().take(STOPS).map(|(tag, _)| Some(tag));
            for until in walks.lands.then_some(None).into_iter().chain(stops) {
                chain.until = until;
                // Nothing shows that a number which never varies is a
                // length.
                if !varies(&walks, &chain) {
                    continue;
                }
                drafts.push(Draft {
                    kind: Kind::Chain,
                    words: words(from, &chain),
                    change: Change::Parts(parts(from, &chain)),
                    after: after(seen, from, &chain, &walks),
                });
            }
        }
    }
    drafts
}
