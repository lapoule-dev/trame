//! Where the files seen come from: files of one source are one witness.
//!
//! The more files show a construction, the truer it is, when each shows it
//! by itself. Packets of one capture, or files that one program wrote in
//! one place, have in common what that place does, and a hundred of them
//! say it no louder than one. So what is counted as a witness is a
//! **source**, and not a file.
//!
//! A file may carry the name of its source. One that carries none is a
//! source of its own. Files that are the same bytes are one source whatever
//! is said of them: a copy shows nothing that the first did not. When
//! copies carry several names, all of them go to the source of the least of
//! the names, so that the order of the files changes nothing.

use std::collections::BTreeMap;

use serde::Serialize;

/// The source of each of the files seen.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Sources {
    /// For each file, its source: a number below `count`.
    of: Vec<usize>,
    count: usize,
    copies: usize,
}

/// How many files and how many sources a search saw, as its report tells
/// it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct Witnesses {
    pub files: usize,
    /// How many sources they are of.
    pub sources: usize,
    /// How many of the files are the bytes of another one, the first of
    /// each not counted: each is of the source of that one.
    pub copies: usize,
}

/// What tells a source apart: its name, or the bytes of the one file that
/// it is.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Key<'a> {
    Named(&'a str),
    Bytes(&'a [u8]),
}

impl Sources {
    /// The sources of files, each with the name of its source when it
    /// carries one. A file past the end of the names carries none.
    pub fn of(files: &[&[u8]], names: &[Option<&str>]) -> Sources {
        let name = |file: usize| names.get(file).copied().flatten();
        // The least name of the files that are the same bytes. A name comes
        // before none.
        let mut keys: BTreeMap<&[u8], Key> = BTreeMap::new();
        for (file, bytes) in files.iter().enumerate() {
            let key = name(file).map_or(Key::Bytes(bytes), Key::Named);
            let least = keys.entry(bytes).or_insert(key);
            *least = key.min(*least);
        }
        let mut numbers: BTreeMap<Key, usize> = BTreeMap::new();
        let mut of = Vec::with_capacity(files.len());
        for bytes in files {
            let next = numbers.len();
            of.push(*numbers.entry(keys[bytes]).or_insert(next));
        }
        Sources {
            of,
            count: numbers.len(),
            copies: files.len() - keys.len(),
        }
    }

    /// How many there are.
    pub fn count(&self) -> usize {
        self.count
    }

    /// The source of a file: a number below their count.
    pub fn of_file(&self, file: usize) -> usize {
        self.of[file]
    }

    pub fn witnesses(&self) -> Witnesses {
        Witnesses {
            files: self.of.len(),
            sources: self.count,
            copies: self.copies,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn of(files: &[&[u8]], names: &[Option<&str>]) -> (Vec<usize>, usize, usize) {
        let sources = Sources::of(files, names);
        let Witnesses {
            files: all,
            sources: count,
            copies,
        } = sources.witnesses();
        assert_eq!((all, count), (files.len(), sources.count()));
        let each = (0..files.len()).map(|file| sources.of_file(file));
        (each.collect(), count, copies)
    }

    #[test]
    fn a_file_is_of_the_source_that_it_names_and_is_one_of_its_own_without() {
        let files: [&[u8]; 4] = [b"a", b"b", b"c", b"d"];
        assert_eq!(of(&files, &[]), (vec![0, 1, 2, 3], 4, 0));
        let names = [Some("one"), None, Some("one"), Some("other")];
        assert_eq!(of(&files, &names), (vec![0, 1, 0, 2], 3, 0));
        // A file past the end of the names has none.
        assert_eq!(of(&files, &names[..1]), (vec![0, 1, 2, 3], 4, 0));
        assert_eq!(of(&[], &[]), (vec![], 0, 0));
        // A name that is the bytes of a file is not that file.
        assert_eq!(of(&[b"a", b"b"], &[None, Some("a")]), (vec![0, 1], 2, 0));
    }

    #[test]
    fn files_that_are_the_same_bytes_are_one_source_and_are_counted() {
        let files: [&[u8]; 5] = [b"same", b"b", b"same", b"same", b"b"];
        assert_eq!(of(&files, &[]), (vec![0, 1, 0, 0, 1], 2, 3));
        // The copies of a file that has a source are of that source, and
        // when they name several, of the least of the names.
        let names = [None, Some("y"), Some("x"), Some("z"), Some("y")];
        assert_eq!(of(&files, &names), (vec![0, 1, 0, 0, 1], 2, 3));
        let more: [&[u8]; 4] = [b"same", b"same", b"of x", b"of z"];
        let names = [Some("z"), Some("x"), Some("x"), Some("z")];
        assert_eq!(of(&more, &names), (vec![0, 0, 0, 1], 2, 1));
        // In any order of the files.
        let back: Vec<&[u8]> = more.iter().rev().copied().collect();
        let names: Vec<Option<&str>> = names.iter().rev().copied().collect();
        assert_eq!(of(&back, &names), (vec![0, 1, 1, 1], 2, 1));
    }
}
