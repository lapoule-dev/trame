//! Metadata written by hand, for what the `parquet` crate does not write:
//! fields in another order, fields of every type that are passed over, an
//! index page, and what is refused.

use crate::common::{Value, extract};
use trame_cli::parquet::Selection;

/// The types of the compact protocol.
const I32: u8 = 5;
const I64: u8 = 6;
const BINARY: u8 = 8;
const LIST: u8 = 9;
const STRUCT: u8 = 12;

fn varint(mut n: u64, out: &mut Vec<u8>) {
    while n >= 128 {
        out.push(n as u8 | 128);
        n >>= 7;
    }
    out.push(n as u8);
}

fn zigzag(n: i64) -> Vec<u8> {
    let mut out = Vec::new();
    varint((n << 1 ^ n >> 63) as u64, &mut out);
    out
}

fn text(text: &str) -> Vec<u8> {
    let mut out = Vec::new();
    varint(text.len() as u64, &mut out);
    out.extend(text.as_bytes());
    out
}

type Field = (i64, u8, Vec<u8>);

fn int(id: i64, n: i64) -> Field {
    (id, I32, zigzag(n))
}

/// A structure, its fields in the order given.
fn structure(fields: &[Field]) -> Vec<u8> {
    let (mut out, mut last) = (Vec::new(), 0);
    for (id, kind, value) in fields {
        match id - last {
            delta @ 1..=15 => out.push((delta as u8) << 4 | kind),
            _ => {
                out.push(*kind);
                out.extend(zigzag(*id));
            }
        }
        out.extend(value);
        last = *id;
    }
    out.push(0);
    out
}

fn list(kind: u8, items: &[Vec<u8>]) -> Vec<u8> {
    let mut out = Vec::new();
    match items.len() {
        n @ 0..15 => out.push((n as u8) << 4 | kind),
        n => {
            out.push(0xf0 | kind);
            varint(n as u64, &mut out);
        }
    }
    out.extend(items.concat());
    out
}

/// A field of each type that there is, under numbers that mean nothing here.
fn unknown() -> Vec<Field> {
    let entry = [text("a"), zigzag(3)].concat();
    vec![
        (100, 1, vec![]),
        (101, 2, vec![]),
        (102, 3, vec![7]),
        (103, 4, zigzag(-2)),
        (104, I64, zigzag(i64::MIN)),
        (105, 7, vec![0; 8]),
        (106, BINARY, text("warp")),
        (107, LIST, list(1, &vec![vec![1]; 20])),
        (108, 10, list(I32, &[zigzag(1)])),
        (109, 11, [vec![2, 0x85], entry.clone(), entry].concat()),
        (110, 11, vec![0]),
        (
            111,
            STRUCT,
            structure(&[(1, STRUCT, structure(&[int(2, 3)]))]),
        ),
        (112, 13, vec![9; 16]),
    ]
}

/// What may be changed in the file.
#[derive(Default)]
struct Change {
    /// How many groups stand above the column.
    groups: usize,
    /// The path that the chunk says, when it is not that of the schema.
    path: Option<&'static str>,
    /// How many rows more than there are the row group says.
    rows_more: i64,
    /// Whether the column is a list, and how many values more than there are
    /// its chunk says.
    list: Option<i64>,
    /// Whether the page of data is of version 2, with levels of repetition.
    version_two: bool,
    /// How many bytes more than there are the pages say.
    bytes_more: i64,
    /// How many times more the chunk stands in the row group.
    chunks_more: usize,
    file_meta: Vec<Field>,
    chunk: Vec<Field>,
}

/// One column, `a`, of the values 5 and 6 behind a dictionary and an index
/// page. Every structure has its fields from the last to the first, among
/// fields that mean nothing.
fn file(change: Change) -> Vec<u8> {
    let shuffled = |mut fields: Vec<Field>| {
        fields.reverse();
        fields.extend(unknown());
        structure(&fields)
    };
    let page = |kind: i64, detail: Option<Field>, body: &[u8]| {
        let size = body.len() as i64;
        let mut fields = vec![int(1, kind), int(2, size + change.bytes_more), int(3, size)];
        fields.extend(detail);
        [shuffled(fields), body.to_vec()].concat()
    };
    let dictionary = [5i32.to_le_bytes(), 6i32.to_le_bytes()].concat();
    let head = structure(&[int(1, 2), int(2, 0)]);
    let dictionary = page(2, Some((7, STRUCT, head)), &dictionary);
    let index = page(1, None, b"index");
    // The width of an index, then a group of packed bits.
    let head = structure(&[int(1, 2), int(2, 8), int(3, 3)]);
    let data = match change.version_two {
        false => page(0, Some((5, STRUCT, head)), &[1, 3, 0b10]),
        true => {
            let of = [(1, 2), (2, 0), (3, 2), (4, 8), (5, 0), (6, 2)];
            let head = structure(&of.map(|(id, n)| int(id, n)));
            page(3, Some((8, STRUCT, head)), &[9, 9, 1, 3, 0b10])
        }
    };
    let start = 4 + dictionary.len() + index.len();
    let size = (dictionary.len() + index.len() + data.len()) as i64;
    let meta = shuffled(vec![
        int(1, 1),
        (3, LIST, list(BINARY, &[text(change.path.unwrap_or("a"))])),
        int(4, 0),
        (5, I64, zigzag(2 + change.list.unwrap_or(0))),
        (7, I64, zigzag(size)),
        (9, I64, zigzag(start as i64)),
        (11, I64, zigzag(4)),
    ]);
    let mut chunk = vec![(3, STRUCT, meta)];
    chunk.extend(change.chunk);
    let group = shuffled(vec![
        (
            1,
            LIST,
            list(STRUCT, &vec![shuffled(chunk); 1 + change.chunks_more]),
        ),
        (3, I64, zigzag(2 + change.rows_more)),
    ]);
    let root = structure(&[(4, BINARY, text("m")), int(5, 1)]);
    let leaf = shuffled(vec![
        int(1, 1),
        int(3, if change.list.is_some() { 2 } else { 0 }),
        (4, BINARY, text("a")),
    ]);
    let group_of = structure(&[(4, BINARY, text("g")), int(5, 1)]);
    let mut schema = vec![root];
    schema.extend(std::iter::repeat_n(group_of, change.groups));
    schema.push(leaf);
    let mut meta = vec![
        (2, LIST, list(STRUCT, &schema)),
        (4, LIST, list(STRUCT, &[group])),
    ];
    meta.extend(change.file_meta);
    let footer = shuffled(meta);
    let length = (footer.len() as u32).to_le_bytes();
    [
        b"PAR1",
        &dictionary[..],
        &index,
        &data,
        &footer,
        &length,
        b"PAR1",
    ]
    .concat()
}

#[test]
fn fields_are_found_by_their_numbers_whatever_their_order() {
    let groups = extract(&file(Change::default()), &Selection::default()).unwrap();
    assert_eq!(groups.len(), 1);
    assert_eq!(
        groups[0].columns[0].values,
        [Value::Int32(5), Value::Int32(6)]
    );
}

/// The levels of repetition of a column that does not repeat, and the pages
/// of a row group that has no row.
#[test]
fn what_says_nothing_is_passed_over() {
    let of = |change| extract(&file(change), &Selection::default()).unwrap();
    let two = of(Change {
        version_two: true,
        ..Change::default()
    });
    assert_eq!(two, of(Change::default()));
    let none = of(Change {
        rows_more: -2,
        ..Change::default()
    });
    assert_eq!(none[0].columns[0].values, []);
}

#[test]
fn a_chunk_elsewhere_and_encryption_are_refused() {
    let chunk = |field| Change {
        chunk: vec![field],
        ..Change::default()
    };
    let union = || structure(&[(1, STRUCT, structure(&[]))]);
    let cases = [
        (
            chunk((1, BINARY, text("other"))),
            "column a, row group 0: refused: a chunk in another file",
        ),
        (
            chunk((8, STRUCT, union())),
            "column a, row group 0: refused: an encrypted column",
        ),
        (
            chunk((9, BINARY, text("x"))),
            "column a, row group 0: refused: an encrypted column",
        ),
        (
            Change {
                file_meta: vec![(8, STRUCT, union())],
                ..Change::default()
            },
            "refused: an encrypted file",
        ),
    ];
    for (change, expected) in cases {
        let error = extract(&file(change), &Selection::default()).unwrap_err();
        assert_eq!(error.to_string(), expected);
    }
}

#[test]
fn metadata_that_do_not_agree_are_an_error() {
    let cases = [
        (
            Change {
                path: Some("b"),
                ..Change::default()
            },
            "column a, row group 0: its chunk is not of the column that the schema says",
        ),
        (
            Change {
                rows_more: 1,
                ..Change::default()
            },
            "column a, row group 0: fewer values than there should be",
        ),
        (
            Change {
                rows_more: -1,
                ..Change::default()
            },
            "column a, row group 0: a page says more values than there are",
        ),
        (
            Change {
                rows_more: 1 << 26,
                ..Change::default()
            },
            "refused: a row group of too many rows",
        ),
        (
            Change {
                list: Some(1 << 26),
                ..Change::default()
            },
            "column a, row group 0: refused: a chunk of too many values",
        ),
        (
            Change {
                bytes_more: 1,
                ..Change::default()
            },
            "column a, row group 0: a page of another size than it says",
        ),
        (
            Change {
                bytes_more: 1 << 28,
                ..Change::default()
            },
            "column a, row group 0: a page of a size that cannot be",
        ),
        (
            Change {
                chunks_more: 1,
                ..Change::default()
            },
            "a row group without a chunk for each column",
        ),
    ];
    for (change, expected) in cases {
        let error = extract(&file(change), &Selection::default()).unwrap_err();
        assert_eq!(error.to_string(), expected);
    }
}

/// What holds what it holds is bounded: past the bound it is an error.
#[test]
fn what_is_too_deep_is_an_error() {
    let deep = Change {
        groups: 64,
        ..Change::default()
    };
    let error = extract(&file(deep), &Selection::default()).unwrap_err();
    assert_eq!(error.to_string(), "refused: a schema too deep");
    // Structures one in the other, in a field that is passed over.
    let nested = [vec![0x1c; 100_000], vec![0; 100_000]].concat();
    let deep = Change {
        file_meta: vec![(200, STRUCT, nested)],
        ..Change::default()
    };
    assert!(extract(&file(deep), &Selection::default()).is_err());
}
