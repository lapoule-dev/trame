//! How a file that is there is written, for others to be so.

use super::chunk;
use super::field::Schema;
use super::pages::{Codec, Dictionaries, Encoding, Older, Pages};
use super::source::Source;
use super::thrift::{self, bad};
use super::told::Told;
use super::tree::{Struct, Tree};
use super::write::{Settings, WRITER};
use super::{Error, footer};

const CODECS: [Codec; 6] = [
    Codec::None,
    Codec::Snappy,
    Codec::Gzip,
    Codec::Lz4,
    Codec::Zstd,
    Codec::Lz4Raw,
];

const ENCODINGS: [Encoding; 6] = [
    Encoding::Plain,
    Encoding::Rle,
    Encoding::Delta,
    Encoding::DeltaLengths,
    Encoding::DeltaPrefixes,
    Encoding::Split,
];

/// How a column that is there is written.
pub struct Found {
    pub pages: Pages,
    pub older: Older,
    /// What is not the same in all its pages, and what is not in any.
    pub told: Vec<String>,
    /// The first page whose checksum is not that of its bytes.
    pub wrong: Option<usize>,
}

/// How the pages of a column that is there are written, and what they say in
/// an older way.
pub fn ways(
    file: &(impl Source + ?Sized),
    column: &Struct,
    footer: &Struct,
) -> Result<Found, Error> {
    let default = Pages::default();
    let missing = || bad("a column without its metadata");
    let meta = column.structure(3).ok_or_else(missing)?;
    let number = meta.int(4);
    let codec = CODECS
        .into_iter()
        .find(|codec| Some(codec.number()) == number);
    let codec = codec.ok_or_else(|| {
        let number = number.map_or("none".into(), |number| number.to_string());
        bad(format!("refused: the codec {number}, which is not written"))
    })?;
    let (data, length) = (meta.int(9).ok_or_else(missing)?, meta.int(7));
    let start = chunk::first(data, meta.int(11));
    let pages = file.at(start, length.ok_or_else(missing)?)?;
    let mut pages = &pages[..];
    let (mut encodings, mut places, mut old_places) = (Vec::new(), false, false);
    // How many pages of data are of version 2, have statistics, and how many
    // pages of any kind have a checksum.
    let (mut two, mut said, mut checksums) = (0, 0, 0);
    let (mut told, mut wrong, mut all) = (Vec::new(), None, 0);
    // The rows of the largest page, or its values, how many pages there are,
    // and the most bytes that one holds; those of the dictionary.
    let (mut rows, mut count, mut bytes, mut dictionary) = (0, 0, 0, 0);
    let size = |number: i64| usize::try_from(number).unwrap_or(0);
    // As the reader does: what comes after the last value is no page.
    let mut left = meta.int(5).unwrap_or(0);
    while left > 0 && !pages.is_empty() {
        let used = thrift::structure(pages, |header, end| {
            let unpacked = size(header.integer(2)?);
            let size_of = size(header.integer(3)?);
            let next = end.saturating_add(size_of);
            if let Some(sum) = header.number(4)? {
                checksums += 1;
                let bytes = pages.get(end..next).unwrap_or(&[]);
                if zlib_rs::crc32::crc32(0, bytes) != sum as u32 {
                    wrong = wrong.or(Some(all));
                }
            }
            all += 1;
            let kind = header.integer(1)?;
            let head = match kind {
                0 => Some((header.structure(5)?, 2, 5, 1)),
                3 => Some((header.structure(8)?, 4, 8, 3)),
                2 => {
                    places = true;
                    dictionary = unpacked;
                    None
                }
                kind => {
                    told.push(format!("a page of the kind {kind} is left out"));
                    None
                }
            };
            if let Some((head, encoded, statistics, rows_of)) = head {
                two += usize::from(kind == 3);
                said += usize::from(head.has(statistics));
                rows = rows.max(size(head.integer(rows_of)?));
                left = left.saturating_sub(head.integer(1)?);
                bytes = bytes.max(unpacked);
                count += 1;
                let number = head.integer(encoded)?;
                match ENCODINGS.into_iter().find(|one| one.number() == number) {
                    Some(one) if encodings.contains(&one) => {}
                    Some(one) => encodings.push(one),
                    None => {
                        places |= matches!(number, 2 | 8);
                        old_places |= number == 2;
                    }
                }
            }
            Ok(next)
        })?;
        pages = pages.get(used..).unwrap_or(&[]);
    }
    if !pages.is_empty() {
        let more = pages.len();
        told.push(format!("{more} bytes after its last page are left out"));
    }
    let encoding = encodings.first().copied();
    if let [first, others @ ..] = &encodings[..]
        && !others.is_empty()
    {
        told.push(format!(
            "its values were in {others:?} too: they are all in {first:?}"
        ));
    }
    let mut some = |some: usize, all: usize, what: &str| {
        if (1..all).contains(&some) {
            told.push(format!("{some} of {all} pages {what}"));
        }
        some > 0
    };
    let two = some(two, count, "were of version 2: all of them are");
    let said = some(said, count, "had statistics: all of them have");
    let checksums = some(checksums, all, "had a checksum: all of them have");
    let pages = Pages {
        codec,
        encoding: encoding.unwrap_or(default.encoding),
        dictionary: match places {
            true => Dictionaries::Always,
            false => Dictionaries::Never,
        },
        // One that was full stays as large, any other may grow.
        dictionary_bytes: match encoding.is_some() && places {
            true => dictionary,
            false => default.dictionary_bytes.max(2 * dictionary),
        },
        version_two: two,
        // One page alone says no limit.
        rows: match count {
            0 | 1 => default.rows.max(rows),
            _ => rows,
        },
        bytes: default.bytes.max(bytes),
        statistics: meta.has(12),
        page_statistics: said,
        index: column.has(4) || column.has(6),
        checksums,
    };
    let bounds = meta.structure(12);
    let older = Older {
        dictionary: old_places,
        bounds: bounds.is_some_and(|said| said.has(1) || said.has(2)),
        named: footer.has(7),
        sizes: meta.has(16),
        counts: meta.has(13),
    };
    Ok(Found {
        pages,
        older,
        told,
        wrong,
    })
}

impl Settings {
    /// Those that give a file like this one: how the columns of its first row
    /// group are written, and what its footer says beside the schema. Then
    /// what a file that is written so does not have of this one, line by line.
    pub fn of(file: &(impl Source + ?Sized)) -> Result<(Settings, Vec<String>), Error> {
        let footer = footer(file)?;
        let schema = Schema::from(footer.list(2).cloned().collect())?;
        let mut told = Told::default();
        let mut columns: Vec<(String, Pages)> = Vec::new();
        for (at, group) in footer.list(4).enumerate() {
            for (column, chunk) in group.list(1).enumerate().take(schema.leaves.len()) {
                let name = &schema.leaves[column].name;
                let of_column = |error: Error| bad(format!("{name}: {error}"));
                let found = ways(file, chunk, &footer).map_err(of_column)?;
                let mut tell = |what: String| told.tell(Some(at), format!("{name}: {what}"));
                found.told.into_iter().for_each(&mut tell);
                if let Some(page) = found.wrong {
                    tell(format!(
                        "the checksum of page {page} is not that of its bytes"
                    ));
                }
                let filter = chunk.structure(3).filter(|meta| meta.has(14));
                if filter.is_some() {
                    tell("its Bloom filter is not written".into());
                }
                match columns.get(column) {
                    None => columns.push((name.clone(), found.pages)),
                    Some((_, first)) if *first != found.pages => {
                        tell("it is written as in row group 0, and was in another way".into());
                    }
                    Some(_) => {}
                }
            }
            if group.has(4) {
                told.tell(Some(at), "nothing says that its rows are sorted");
            }
        }
        for (leaf, order) in schema.leaves.iter().zip(footer.list(7)) {
            if order.first() != Some(1) {
                let name = &leaf.name;
                told.tell(
                    None,
                    format!("{name}: its values are in the order of its type"),
                );
            }
        }
        if let Some(Tree::Binary(writer)) = footer.get(6)
            && writer != WRITER.as_bytes()
        {
            let writer = String::from_utf8_lossy(writer);
            told.tell(
                None,
                format!("the file is no longer said to be of {writer}"),
            );
        }
        for id in footer.ids().filter(|id| !(1..=7).contains(id)) {
            told.tell(
                None,
                format!("field {id} of the footer is not known: it is left out"),
            );
        }
        let text = |tree: &Tree| match tree {
            Tree::Binary(bytes) => String::from_utf8(bytes.clone()).ok(),
            _ => None,
        };
        let metadata = footer.list(5).map(|one| {
            let not = || bad("refused: metadata under a name that are not UTF-8");
            let name = one.get(1).and_then(text).ok_or_else(not)?;
            let value = one.get(2).map(|value| text(value).ok_or_else(not));
            Ok((name, value.transpose()?))
        });
        let settings = Settings {
            columns,
            metadata: metadata.collect::<Result<_, Error>>()?,
            ..Settings::default()
        };
        Ok((settings, told.lines()))
    }
}

#[cfg(test)]
mod tests {
    use super::super::values::Values;
    use super::super::{Column, Field, Physical, RowGroup, write};
    use super::*;

    fn file(pages: &Pages) -> Vec<u8> {
        let schema = Schema::new(&[Field::column("a", Physical::Int64)]).unwrap();
        let values = Values::Int64((0..30_000).collect());
        let columns = vec![Column::new(0, "a", None, values)];
        let settings = Settings {
            pages: pages.clone(),
            ..Settings::default()
        };
        let groups = [RowGroup { index: 0, columns }];
        write(&schema, &groups, &settings).unwrap().bytes
    }

    fn found(file: &[u8]) -> Found {
        let footer = footer(file).unwrap();
        let group = footer.list(4).next().unwrap().clone();
        ways(file, group.list(1).next().unwrap(), &footer).unwrap()
    }

    /// What is written in a way is said to be in that way.
    #[test]
    fn the_way_of_a_column_is_found_in_its_pages() {
        let mut how = Pages::default();
        for codec in CODECS {
            how = Pages {
                codec,
                encoding: Encoding::Delta,
                dictionary: Dictionaries::Never,
                version_two: !how.version_two,
                rows: how.rows / 2,
                statistics: !how.statistics,
                page_statistics: !how.page_statistics,
                index: !how.index,
                checksums: !how.checksums,
                ..how
            };
            let found = found(&file(&how));
            assert_eq!(found.pages, how);
            assert_eq!((found.older.named, found.older.bounds), (true, false));
            assert_eq!((found.told, found.wrong), (vec![], None));
        }
    }

    /// Pages that are not all alike are told, and so are bytes that are not
    /// what their checksum says.
    #[test]
    fn what_is_not_the_same_in_all_pages_is_told() {
        let mut how = Pages {
            dictionary: Dictionaries::Never,
            rows: 15_000,
            checksums: true,
            ..Pages::default()
        };
        let mut wrong = file(&how);
        // The last byte of the first value, after `PAR1` and the header.
        let first = wrong
            .windows(8)
            .position(|eight| eight == 1i64.to_le_bytes());
        wrong[first.unwrap() - 1] ^= 1;
        assert_eq!(found(&wrong).wrong, Some(0));
        // The pages of one column, then those of another one that are not
        // written in the same way, in one chunk.
        let mut pages = Vec::new();
        for encoding in [Encoding::Plain, Encoding::Delta] {
            how.encoding = encoding;
            let file = file(&how);
            let footer = footer(&file[..]).unwrap();
            let group = footer.list(4).next().unwrap().clone();
            let meta = group.list(1).next().unwrap().structure(3).unwrap().clone();
            let start = meta.int(9).unwrap() as usize;
            pages.extend(&file[start..start + meta.int(7).unwrap() as usize]);
            how = Pages {
                version_two: true,
                page_statistics: true,
                checksums: false,
                ..how
            };
        }
        pages.extend([0; 3]);
        let meta = Struct::default()
            .with_int(4, 0)
            .with_long(5, 60_000)
            .with_long(7, pages.len() as i64)
            .with_long(9, 0);
        let column = Struct::default().with_struct(3, meta);
        let found = ways(&pages[..], &column, &Struct::default()).unwrap();
        assert_eq!(
            found.told,
            [
                "3 bytes after its last page are left out",
                "its values were in [Delta] too: they are all in Plain",
                "2 of 4 pages were of version 2: all of them are",
                "2 of 4 pages had statistics: all of them have",
                "2 of 4 pages had a checksum: all of them have",
            ]
        );
    }
}
