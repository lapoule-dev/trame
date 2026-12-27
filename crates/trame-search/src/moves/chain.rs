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
//! And a repetition needs something that comes again: when no view has two
//! records, nothing is shown of one, however much the length determines. A
//! number that says how many bytes follow it is told by the moves that say
//! that alone. Such a chain is withheld, as any claim that the files do not
//! show.
//!
//! Bytes that have no such structure walk too, now and then: a walk is read
//! from them as from any others, and it ends somewhere. What tells a chain
//! from those is what it determines (`determines`). At each record the
//! length is one of the values for which the body fits in what is left of
//! the stream, and in a chain that goes to the end, for which what is left
//! after the body is nothing, or enough for one more record. That is the
//! rule of the scorer ([`trame_score::fit`]), and it counts at every record
//! of every file: a structure that comes again inside one file is worth
//! more, as one that comes again from file to file. A length of one byte
//! where more than 255 bytes are left determines nothing: any value fits.
//! So the walk over bytes drawn at random determines little, near the end
//! of each file, and less than the bits that say the chain, and the chain
//! is withheld, by the rule that holds for every claim
//! ([`Proposed::withheld`](crate::Proposed::withheld)).
//!
//! The scorer takes every value of a length for as likely. Bytes that are
//! drawn without order and are worth 0 or 1 are small sizes wherever they
//! are read: under that rule each of them determines bits, though no file
//! holds a record. So a chain has to show as much against the bytes that
//! are there (`surprise`): at each record, the chance that a value drawn
//! among those that the same number of bytes is worth at every place of the
//! leaf fits as well. The sum of the `-log2` of these has to be more than
//! the bits that say the chain too. On bytes of any value the two are the
//! same but for what the draw gives. This stands in for a scorer that would
//! count against the frequencies of the bytes of the files: until it does,
//! it is the move that asks.

use std::collections::BTreeMap;
use std::num::NonZero;

use trame_core::prim::Prim;
use trame_score::code::Whole;
use trame_score::fit::{Fit, Tail};

use crate::moves::{Bound, CUT, Change, Draft, MAX_CUT, Move, Reached, Says, Seen};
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

/// The most bytes that a length counts besides those of the body: its own,
/// four at most, and two of the tag.
const MOST_COUNTED: u64 = 6;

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

/// Whether one view at least has two records that the chain reads: one after
/// another is what a repetition is.
fn repeats(walks: &Walks, chain: &Chain) -> bool {
    let mut views = walks.records.iter();
    views.any(|records| read(records, chain).len() > 1)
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

/// What a length read at any place of the views of a leaf is worth: how
/// many places there are, and how many of them are worth less than each
/// value that may fit, which is no more than the longest view has bytes. So
/// it takes the room of one view, however many the leaf has.
struct Places {
    all: usize,
    /// How many places are worth less than the index.
    under: Vec<usize>,
}

impl Places {
    fn of(views: &[View], length: Prim) -> Places {
        let longest = views.iter().map(|view| view.bytes.len()).max();
        let greatest = u64::MAX >> (64 - 8 * length.size().clamp(1, 8));
        // A length may count itself and its tag.
        let most = (longest.unwrap_or(0) as u64 + MOST_COUNTED).min(greatest);
        let mut under = vec![0; most as usize + 2];
        let mut all = 0;
        for view in views {
            for place in view.bytes.windows(length.size()) {
                all += 1;
                if let Some(value) = length.read(place).filter(|value| *value <= most) {
                    under[value as usize + 1] += 1;
                }
            }
        }
        let mut so_far = 0;
        for count in &mut under {
            so_far += *count;
            *count = so_far;
        }
        Places { all, under }
    }

    /// How many places are worth something from one value to another.
    fn among(&self, from: u64, to: u64) -> usize {
        let last = self.under.len() - 1;
        let under = |value: u64| self.under[usize::try_from(value).map_or(last, |at| at.min(last))];
        under(to.saturating_add(1)).saturating_sub(under(from))
    }

    /// The share of the places whose value, as a length that counts so many
    /// bytes more than the body, fits where so many bytes are left after
    /// it. In records that go to the end, `least` is what one more takes at
    /// least: what is left after the body is nothing, or that. A length
    /// that was read is at a place of the views, so that one fits.
    fn fit(&self, counted: u64, left: u64, least: Option<u64>) -> f64 {
        let to_the_end = counted + left;
        let fit = match least {
            None => self.among(counted, to_the_end),
            Some(least) => {
                let more = match left.checked_sub(least) {
                    Some(body) => self.among(counted, counted + body),
                    None => 0,
                };
                more + self.among(to_the_end, to_the_end)
            }
        };
        fit.max(1) as f64 / self.all.max(1) as f64
    }
}

/// How surprising it is that every length of a chain fits, in bits, when
/// what the bytes of the leaf are worth at any place is known: the sum over
/// the records read of `-log2` of the share of the places whose value fits
/// there as well ([`Places::fit`]).
fn surprise(seen: &Seen, chain: &Chain, walks: &Walks, places: &Places) -> f64 {
    let least = match chain.until {
        Some(_) => None,
        None => Some((chain.tag + chain.length.size()) as u64),
    };
    let views = seen.leaf.views.iter().zip(&walks.records);
    let of_view = |(view, records): (&View, &Vec<Record>)| {
        let fits = |record: &Record| {
            let left = (view.bytes.len() - record.body.0) as u64;
            places.fit(chain.counted, left, least)
        };
        let bits = |record: &Record| -fits(record).log2();
        read(records, chain).iter().map(bits).sum::<f64>()
    };
    views.map(of_view).sum()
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
    // What each length is worth at every place, for the shapes that walk.
    let mut places: Option<(Prim, Places)> = None;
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
                let known = places.take().filter(|(of, _)| *of == length);
                let known = known.unwrap_or_else(|| (length, Places::of(views, length)));
                let surprise = match repeats(&walks, &chain) {
                    true => surprise(seen, &chain, &walks, &known.1),
                    false => 0.0,
                };
                places = Some(known);
                let determines = determines(seen, &chain, &walks);
                drafts.push(Draft {
                    determines,
                    claims: Some(Says::Always),
                    shown: Some(surprise.min(determines)),
                    at: usize::from(from > 0),
                    ..Draft::new(
                        words(from, &chain),
                        Change::Parts(parts(from, &chain)),
                        after(seen, from, &chain, &walks),
                    )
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

    /// What a chain of a tag of one byte and a length of so many
    /// determines of these files, and what they show of it.
    fn of(files: &[&[u8]], length: &str, until: Option<u64>) -> (f64, f64) {
        let leaf = leaf(files);
        let sums = Sums::of(files);
        let seen = Seen::new(&leaf, &sums);
        let length = Prim::from_name(length).unwrap();
        let chain = Chain {
            tag: 1,
            length,
            counted: 0,
            until,
        };
        let walks = walks(&leaf.views, 0, &chain, &mut Reached::default()).expect("walks");
        let places = Places::of(&leaf.views, length);
        (
            determines(&seen, &chain, &walks),
            surprise(&seen, &chain, &walks, &places),
        )
    }

    #[track_caller]
    fn close(one: f64, other: f64) {
        assert!((one - other).abs() < 1e-9, "{one} and {other}");
    }

    #[test]
    fn a_length_is_one_of_the_values_that_fit_and_that_other_places_seldom_have() {
        // Until the tag 0xee: five bytes are left after the first length,
        // and two after the second: one of six values, then one of three.
        let files: [&[u8]; 1] = [&[0xa0, 1, 0x55, 0xee, 0, 0x11, 2]];
        let (determined, shown) = of(&files, "u1", Some(0xee));
        close(determined, 16.0 - 6f64.log2() - 3f64.log2());
        // Of the seven bytes, 1, 0 and 2 fit in both places.
        close(shown, -2.0 * (3.0 / 7f64).log2());
        // To the end, a record more takes two bytes. After the first length
        // three bytes are left: 3, or 1 at most. After the last, none.
        let files: [&[u8]; 1] = [&[0xa0, 1, 0x55, 0xa1, 0]];
        let (determined, shown) = of(&files, "u1", None);
        close(determined, 16.0 - 3f64.log2());
        // Of the five bytes, 1 and 0 fit in the first place, and 0 alone in
        // the second.
        close(shown, -(2.0 / 5f64).log2() - (1.0 / 5f64).log2());
        // Twice the file, twice as much: it is of the same share of places.
        let (twice, shown_twice) = of(&[files[0], files[0]], "u1", None);
        close(twice, 2.0 * determined);
        close(shown_twice, 2.0 * shown);
        // Bytes that are all small are sizes that fit wherever they are.
        let files: [&[u8]; 1] = [&[1, 1, 0, 0, 0, 1, 1, 0, 1, 1]];
        let (determined, shown) = of(&files, "u1", Some(0));
        assert!(determined > 9.0 && shown == 0.0, "{determined} and {shown}");
    }

    #[test]
    fn the_places_of_a_value_are_counted_in_the_room_of_one_view() {
        // Bytes of a few values, so that lengths of every width fit.
        let views: Vec<Vec<u8>> = (0..40u32)
            .map(|view| {
                let byte = |at: u32| (at * at * 7 + view * 13) % 11 % 4;
                (0..30 + view).map(|at| byte(at) as u8).collect()
            })
            .collect();
        let files: Vec<&[u8]> = views.iter().map(Vec::as_slice).collect();
        let leaf = leaf(&files);
        let longest = files.iter().map(|file| file.len()).max().unwrap();
        for name in ["u1", "u2be", "u2le", "u4be", "u4le"] {
            let length = Prim::from_name(name).unwrap();
            let places = Places::of(&leaf.views, length);
            assert!(places.under.len() <= longest + 8, "{name}");
            let worth = |file: &&[u8]| {
                let all = file.windows(length.size()).map(|place| length.read(place));
                all.collect::<Vec<_>>()
            };
            let worth: Vec<u64> = files.iter().flat_map(worth).flatten().collect();
            assert_eq!(places.all, worth.len());
            for (from, to) in [(0, 0), (0, 3), (2, 2), (1, 60), (3, 1), (0, longest as u64)] {
                let fit = worth.iter().filter(|value| (from..=to).contains(*value));
                assert_eq!(
                    places.among(from, to),
                    fit.count(),
                    "{name}: {from} to {to}"
                );
            }
        }
        // A value that no length of one byte says, and none that it says.
        let all = Places::of(&leaf.views, Prim::from_name("u1").unwrap());
        assert_eq!((all.among(0, u64::MAX), all.among(300, 400)), (all.all, 0));
    }

    #[test]
    fn a_length_that_any_value_fits_determines_nothing() {
        // One record of one byte, then a record of the last tag, then more
        // bytes than its length may say, by one or by none.
        let file = |length: &[u8], rest: usize| {
            let head = [&[0xa0], length, &[0x55, 0xee], length].concat();
            [head, vec![0x33; rest]].concat()
        };
        let (long, short) = (file(&[1], 255), file(&[1], 254));
        assert_eq!(of(&[&long], "u1", Some(0xee)).0, 0.0);
        close(of(&[&short], "u1", Some(0xee)).0, 8.0 - 255f64.log2());
        let most = usize::from(u16::MAX);
        let (long, short) = (file(&[0, 1], most), file(&[0, 1], most - 1));
        assert_eq!(of(&[&long], "u2be", Some(0xee)).0, 0.0);
        close(of(&[&short], "u2be", Some(0xee)).0, 16.0 - 65_535f64.log2());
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
}
