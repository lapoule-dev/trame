//! Where the bytes of a file are.

use std::borrow::Cow;
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};

use crate::Error;
use crate::thrift::bad;

/// The bytes of a file: in memory, or on disk, where only those asked for are
/// read.
pub trait Source {
    /// How many bytes there are.
    fn size(&self) -> Result<u64, Error>;

    /// The bytes from `start`, `length` of them: all of them are there.
    fn within(&self, start: u64, length: usize) -> Result<Cow<'_, [u8]>, Error>;

    /// As [`Source::within`], from what a file says of itself: what is not in
    /// it is an error, and nothing is reserved for it.
    fn at(&self, start: i64, length: i64) -> Result<Cow<'_, [u8]>, Error> {
        let size = self.size()?;
        let (from, long) = (u64::try_from(start).ok(), u64::try_from(length).ok());
        let place = from.zip(long).filter(|(from, long)| {
            let end = from.checked_add(*long);
            end.is_some_and(|end| end <= size)
        });
        let place = place.and_then(|(from, long)| Some((from, usize::try_from(long).ok()?)));
        let (from, long) = place.ok_or_else(|| bad("bytes that are not in the file"))?;
        self.within(from, long)
    }
}

impl Source for [u8] {
    fn size(&self) -> Result<u64, Error> {
        Ok(self.len() as u64)
    }

    fn within(&self, start: u64, length: usize) -> Result<Cow<'_, [u8]>, Error> {
        Ok(Cow::Borrowed(&self[start as usize..][..length]))
    }
}

impl Source for File {
    fn size(&self) -> Result<u64, Error> {
        let size = self.metadata().map(|about| about.len());
        size.map_err(|error| bad(error.to_string()))
    }

    fn within(&self, start: u64, length: usize) -> Result<Cow<'_, [u8]>, Error> {
        let mut file = self;
        let mut bytes = vec![0; length];
        let read = file.seek(SeekFrom::Start(start));
        let read = read.and_then(|_| file.read_exact(&mut bytes));
        read.map_err(|error| bad(error.to_string()))?;
        Ok(Cow::Owned(bytes))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_not_in_the_file_is_an_error() {
        let file = &b"warp"[..];
        assert_eq!(file.at(1, 3).as_deref(), Ok(&b"arp"[..]));
        assert_eq!(file.at(4, 0).as_deref(), Ok(&b""[..]));
        for (start, length) in [
            (-1, 2),
            (1, -1),
            (1, 4),
            (5, 0),
            (1, i64::MAX),
            (i64::MAX, 1),
        ] {
            assert!(file.at(start, length).is_err(), "{start} {length}");
        }
    }
}
