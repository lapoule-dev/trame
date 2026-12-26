//! The bytes of the windows that a file is made of.
//!
//! A window that is not encoded has the bytes that it stands on. By the
//! reference each has bytes of its own, which are put in those of what holds
//! it once it is over. With code, one that is opened where its holder ends is
//! written there at once: nothing is copied when it is over. It is given
//! bytes of its own when what holds it is written past that place before it
//! is over, or when it has to be longer afterwards. What is made is the same.

use std::collections::VecDeque;
use std::ops::{Index, IndexMut, Range};

use super::code::Page;
use super::{At, Later, Undo};

/// Bytes that are written apart from those around them.
pub(super) struct Window {
    /// Whose bytes they are among, and where they start there.
    buffer: usize,
    base: usize,
    /// How many there are: nothing when they are all that there is from
    /// there on.
    count: Option<usize>,
    /// The one that is written where it ends, until that is over.
    lent: Option<usize>,
    /// What holds it, and where it is there: nothing for the file itself.
    pub stands: Option<(usize, usize)>,
    /// How many bytes it takes there.
    pub takes: usize,
    /// Where what is read in sequence ends.
    pub end: usize,
    /// What they are decoded with, for a stream of its own.
    pub undo: Option<Undo>,
    pub closed: bool,
    /// Where others stand in it.
    pub held: Vec<Range<usize>>,
    /// Whose bytes it has: what is said of them is said of this value.
    pub of: Option<At>,
    /// Whether what no value says of it is given.
    pub is_filled: bool,
    /// The instances that stand in it, which come after all the rest.
    pub later: VecDeque<Later>,
}

/// Bytes, and the bits of each that a value says: as many.
#[derive(Default)]
struct Buffer {
    bytes: Vec<u8>,
    said: Vec<u8>,
    /// The window that they were opened for.
    owner: usize,
}

/// The windows of a file, in the order they are opened in: what stands in one
/// comes after it.
#[derive(Default)]
pub(super) struct Windows {
    all: Vec<Window>,
    buffers: Vec<Buffer>,
    /// Whether one may be written where it stands.
    shares: bool,
}

impl Index<usize> for Windows {
    type Output = Window;

    fn index(&self, window: usize) -> &Window {
        &self.all[window]
    }
}

impl IndexMut<usize> for Windows {
    fn index_mut(&mut self, window: usize) -> &mut Window {
        &mut self.all[window]
    }
}

impl Windows {
    pub fn new(shares: bool) -> Windows {
        Windows {
            shares,
            ..Windows::default()
        }
    }

    pub fn how_many(&self) -> usize {
        self.all.len()
    }

    /// Opens one, which stands at a place of another.
    pub fn open(
        &mut self,
        stands: Option<(usize, usize)>,
        undo: Option<Undo>,
        of: Option<At>,
    ) -> usize {
        let window = self.all.len();
        let around = stands.filter(|(into, at)| {
            self.shares && undo.is_none() && self.is_open(*into) && *at == self.long(*into)
        });
        let (buffer, base) = match around {
            Some((into, at)) => {
                let into = &mut self.all[into];
                (into.count, into.lent) = (Some(at), Some(window));
                (into.buffer, into.base + at)
            }
            None => {
                self.buffers.push(Buffer {
                    owner: window,
                    ..Buffer::default()
                });
                (self.buffers.len() - 1, 0)
            }
        };
        self.all.push(Window {
            buffer,
            base,
            count: None,
            lent: None,
            stands,
            takes: 0,
            end: 0,
            undo,
            closed: false,
            held: Vec::new(),
            of,
            is_filled: false,
            later: VecDeque::new(),
        });
        window
    }

    /// Whether what is added to its bytes comes after all of them and is
    /// written nowhere else.
    fn is_open(&self, window: usize) -> bool {
        let one = &self.all[window];
        !one.closed && one.count.is_none()
    }

    /// How many bytes it has.
    pub fn long(&self, window: usize) -> usize {
        let one = &self.all[window];
        let all = self.buffers[one.buffer].bytes.len();
        one.count.unwrap_or(all - one.base)
    }

    fn range(&self, window: usize) -> Range<usize> {
        let base = self.all[window].base;
        base..base + self.long(window)
    }

    pub fn bytes(&self, window: usize) -> &[u8] {
        &self.buffers[self.all[window].buffer].bytes[self.range(window)]
    }

    pub fn said(&self, window: usize) -> &[u8] {
        &self.buffers[self.all[window].buffer].said[self.range(window)]
    }

    /// Those of the bytes from a place on, and the bits that a value says.
    pub fn from(&mut self, window: usize, at: usize) -> (&mut [u8], &mut [u8]) {
        let Range { start, end } = self.range(window);
        let buffer = &mut self.buffers[self.all[window].buffer];
        let range = start + at..end;
        (&mut buffer.bytes[range.clone()], &mut buffer.said[range])
    }

    /// What code writes in. `long` is how long the window is, when that is
    /// said.
    pub fn page(&mut self, window: usize, long: Option<usize>) -> Page<'_> {
        let is_open = self.is_open(window);
        let one = &self.all[window];
        let buffer = &mut self.buffers[one.buffer];
        Page {
            bytes: &mut buffer.bytes,
            said: &mut buffer.said,
            base: one.base,
            long,
            is_open,
        }
    }

    /// The window whose own bytes those of this one are, and where it starts
    /// there.
    pub fn owner(&self, window: usize) -> (usize, usize) {
        let one = &self.all[window];
        (self.buffers[one.buffer].owner, one.base)
    }

    /// Whether what is written from this place on comes after all that is
    /// there and is written nowhere else.
    pub fn goes_on(&self, window: usize, at: usize) -> bool {
        self.is_open(window) && at >= self.long(window)
    }

    /// Adds bytes that a value says to one that goes on at this place.
    pub fn add(&mut self, window: usize, at: usize, bytes: &[u8], mask: Option<&[u8]>) {
        self.resize(window, at);
        let mut page = self.page(window, None);
        match mask {
            None => page.add(bytes),
            Some(mask) => {
                page.has_room(bytes.len());
                let both = bytes.iter().zip(mask);
                page.bytes.extend(both.map(|(byte, mask)| byte & mask));
                page.said.extend_from_slice(mask);
            }
        }
    }

    /// Makes one longer when it is not that long, with zeros that no value
    /// says.
    pub fn resize(&mut self, window: usize, long: usize) {
        if long <= self.long(window) {
            return;
        }
        if !self.is_open(window) {
            self.part(window);
        }
        let one = &self.all[window];
        let buffer = &mut self.buffers[one.buffer];
        buffer.bytes.resize(one.base + long, 0);
        buffer.said.resize(one.base + long, 0);
    }

    /// Has a window end where the bytes it is among do. What is written where
    /// it ends gets bytes of its own, with all that stands in that. One that
    /// is over gets a copy of its bytes: it is longer than where it stands,
    /// and the file is made again.
    fn part(&mut self, window: usize) {
        let one = &self.all[window];
        let Some(count) = one.count else {
            return;
        };
        let (from, to) = (one.buffer, self.buffers.len());
        let buffer = &mut self.buffers[from];
        let (own, start, moved) = match one.lent {
            Some(owner) => {
                let start = one.base + count;
                let own = Buffer {
                    bytes: buffer.bytes.split_off(start),
                    said: buffer.said.split_off(start),
                    owner,
                };
                (own, start, owner..self.all.len())
            }
            None => {
                let range = one.base..one.base + count;
                let own = Buffer {
                    bytes: buffer.bytes[range.clone()].to_vec(),
                    said: buffer.said[range].to_vec(),
                    owner: window,
                };
                (own, one.base, window..window + 1)
            }
        };
        self.buffers.push(own);
        for one in self.all[moved].iter_mut().filter(|one| one.buffer == from) {
            (one.buffer, one.base) = (to, one.base - start);
        }
        let one = &mut self.all[window];
        (one.count, one.lent) = (None, None);
    }

    /// Says that one is over, and whether it is written where it stands: it
    /// is else for who asks to put it there.
    pub fn close(&mut self, window: usize) -> bool {
        let long = self.long(window);
        self.all[window].closed = true;
        let around = self.all[window].stands;
        let Some((into, at)) = around.filter(|(into, _)| self.all[*into].lent == Some(window))
        else {
            return false;
        };
        let one = &mut self.all[window];
        (one.count, one.takes) = (Some(long), long);
        let into = &mut self.all[into];
        (into.count, into.lent) = (None, None);
        into.held.push(at..at + long);
        true
    }

    /// The bytes of one that has its own, which it does not have any more.
    pub fn take(&mut self, window: usize) -> Vec<u8> {
        std::mem::take(&mut self.buffers[self.all[window].buffer].bytes)
    }
}

/// How many bytes are looked at before they are written.
const BLOCK: usize = 1 << 12;

/// Writes the bits of the mask over others, all of them when there is none.
/// Whether that says something new: another bit, or one that nothing said.
/// Else the place of the first byte where a bit that was said is another one,
/// which is left as it was.
pub(super) fn over(
    old: &mut [u8],
    said: &mut [u8],
    new: &[u8],
    mask: Option<&[u8]>,
) -> Result<bool, usize> {
    match mask {
        None => over_by(old, said, new, |_| std::iter::repeat(0xff)),
        Some(mask) => over_by(old, said, new, |from| mask[from..].iter().copied()),
    }
}

fn over_by<M: Iterator<Item = u8>>(
    old: &mut [u8],
    said: &mut [u8],
    new: &[u8],
    mask: impl Fn(usize) -> M,
) -> Result<bool, usize> {
    let mut is_new = false;
    let blocks = old.chunks_mut(BLOCK).zip(said.chunks_mut(BLOCK));
    for (index, ((old, said), new)) in blocks.zip(new.chunks(BLOCK)).enumerate() {
        let from = index * BLOCK;
        let all = || old.iter().zip(&*said).zip(new).zip(mask(from));
        let is_other = |old: u8, said: u8, new: u8, mask: u8| (old ^ new) & mask & said;
        let (mut others, mut news) = (0, 0);
        for (((old, said), new), mask) in all() {
            others |= is_other(*old, *said, *new, mask);
            news |= (old ^ new | !said) & mask;
        }
        if others != 0 {
            let mut all = all();
            let first =
                all.position(|(((old, said), new), mask)| is_other(*old, *said, *new, mask) != 0);
            return Err(from + first.expect("one of them is another"));
        }
        is_new |= news != 0;
        let all = old.iter_mut().zip(said).zip(new).zip(mask(from));
        for (((old, said), new), mask) in all {
            *old = *old & !mask | new & mask;
            *said |= mask;
        }
    }
    Ok(is_new)
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;

    use trame_testing::drawn::drawn;
    use trame_testing::tag;

    use super::*;

    /// One byte after the other, as the blocks do.
    fn each(
        old: &mut [u8],
        said: &mut [u8],
        new: &[u8],
        mask: Option<&[u8]>,
    ) -> Result<bool, usize> {
        let mut is_new = false;
        for (at, new) in new.iter().enumerate() {
            let mask = mask.map_or(0xff, |mask| mask[at]);
            if (old[at] ^ new) & mask & said[at] != 0 {
                return Err(at);
            }
            is_new |= (old[at] ^ new) & mask != 0 || mask & !said[at] != 0;
            old[at] = old[at] & !mask | new & mask;
            said[at] |= mask;
        }
        Ok(is_new)
    }

    #[tag(drawn)]
    #[test]
    fn blocks_are_written_over_others_as_each_of_their_bytes() {
        drawn(400, 60, |c| {
            let long = c.pick(&[0, 1, 7, BLOCK - 1, BLOCK, BLOCK + 1, 2 * BLOCK + 3]);
            let mut old = vec![c.byte(); long];
            let mut said = vec![c.pick(&[0, 0xff]); long];
            let (mut new, mut mask) = (old.clone(), vec![c.pick(&[0, 0xff]); long]);
            for one in [&mut said, &mut new, &mut mask] {
                for _ in 0..c.below(3) {
                    if let Some(one) = one.get_mut(c.below(long.max(1))) {
                        *one ^= c.pick(&[1, 0x80, 0xff]);
                    }
                }
            }
            let mask = (c.below(3) > 0).then_some(&mask[..]);
            let (mut there, mut told) = (old.clone(), said.clone());
            let is = over(&mut old, &mut said, &new, mask);
            assert_eq!(is, each(&mut there, &mut told, &new, mask));
            if is.is_ok() {
                assert!((old, said) == (there, told), "{long}: {is:?}");
            }
        });
    }

    /// Writes bytes in a window, and in what holds it when that has them.
    fn put(all: &mut Windows, window: usize, at: usize, bytes: &[u8]) -> Result<(), usize> {
        if all.shares && all.goes_on(window, at) {
            all.add(window, at, bytes, None);
            return Ok(());
        }
        all.resize(window, all.long(window).max(at + bytes.len()));
        let (old, said) = all.from(window, at);
        let is_new = over(old, said, bytes, None)?;
        let (window, base) = all.owner(window);
        match all[window].stands {
            Some((into, from)) if all[window].closed && is_new => {
                put(all, into, from + base + at, bytes)
            }
            _ => Ok(()),
        }
    }

    /// Closes one, and puts it in what holds it.
    fn close(all: &mut Windows, window: usize) -> Result<(), usize> {
        if all.close(window) {
            return Ok(());
        }
        let Some((into, at)) = all[window].stands else {
            return Ok(());
        };
        let (bytes, said) = (all.bytes(window).to_vec(), all.said(window).to_vec());
        all[window].takes = bytes.len();
        let end = at + bytes.len();
        all[into].held.push(at..end);
        all.resize(into, end);
        let (old, there) = all.from(into, at);
        over(old, there, &bytes, Some(&said)).map(|_| ())
    }

    /// The bytes of a file are the same whether its windows are written in
    /// one another or each apart, in whatever order that is done.
    #[tag(drawn)]
    #[test]
    fn windows_in_one_another_are_as_those_apart() {
        let (lent, over) = (Cell::new(0), Cell::new(0));
        drawn(3000, 60, |c| {
            let mut both = [Windows::new(true), Windows::new(false)];
            both.iter_mut()
                .for_each(|all| _ = all.open(None, None, None));
            let mut open = vec![0];
            for _ in 0..c.below(14) {
                let window = c.below(both[0].how_many());
                let long = both[1].long(window);
                let bytes: Vec<u8> = (0..c.below(4)).map(|_| c.pick(&[0, 1])).collect();
                let done = match c.below(5) {
                    // One stands where the last that is open ends, most often.
                    0 | 1 => {
                        let into = open[open.len() - 1];
                        let at = both[1].long(into).saturating_sub(c.pick(&[0, 0, 0, 1]));
                        open.push(both[0].how_many());
                        both.each_mut().map(|all| {
                            all.open(Some((into, at)), None, None);
                            Ok(())
                        })
                    }
                    2 if open.len() > 1 => {
                        let last = open.pop().expect("one that is open");
                        both.each_mut().map(|all| close(all, last))
                    }
                    // One that is over has no room for more.
                    _ => {
                        let is_open = open.contains(&window);
                        let at = c.below(long + 1 + usize::from(is_open));
                        let fits = is_open || at + bytes.len() <= long;
                        let bytes = if fits { &bytes[..] } else { &[] };
                        both.each_mut().map(|all| put(all, window, at, bytes))
                    }
                };
                assert_eq!(done[0].is_err(), done[1].is_err());
                if done[0].is_err() {
                    over.set(over.get() + 1);
                    return;
                }
            }
            while let Some(last) = open.pop() {
                let done = both.each_mut().map(|all| close(all, last));
                assert_eq!(done[0].is_err(), done[1].is_err());
                if done[0].is_err() {
                    over.set(over.get() + 1);
                    return;
                }
            }
            let [one, two] = &both;
            assert_eq!((one.bytes(0), one.said(0)), (two.bytes(0), two.said(0)));
            for window in 0..one.how_many() {
                assert_eq!(one.long(window), two.long(window));
                assert_eq!(one[window].takes, two[window].takes);
                assert_eq!(one[window].held, two[window].held);
            }
            lent.set(lent.get() + usize::from(one.buffers.len() < one.how_many()));
        });
        assert!(lent.get() > 500 && over.get() > 100, "{lent:?} {over:?}");
    }
}
