//! Numbers that are left in the file: a list of them is the same as that of
//! each number, for whoever looks at it.

use trame_core::contents::{Builder, Column, Contents, Item};
use trame_core::found::Found;
use trame_core::prim::{self, Prim};
use trame_testing::drawn::drawn;
use trame_testing::tag;

/// Some lists of numbers and what follows each, in a list: as columns, or as
/// values given one by one.
fn lists(all: &[(Prim, Vec<u8>)], columns: bool) -> Contents<'_> {
    let mut to = Builder::default();
    let whole = to.list();
    for (prim, bytes) in all {
        if columns {
            to.column(Column::new(*prim, bytes));
        } else {
            let list = to.list();
            let words = bytes.chunks_exact(prim.size());
            let count = words.len();
            for word in words {
                let word = prim.read(word).unwrap();
                match (prim.kind(), prim.size()) {
                    (prim::Kind::Float, 4) => to.single(f32::from_bits(word as u32)),
                    (prim::Kind::Float, _) => to.float(f64::from_bits(word)),
                    (prim::Kind::Signed, _) => to.signed(word as i64),
                    (prim::Kind::Unsigned, _) => to.unsigned(word),
                }
            }
            to.close(list, count);
        }
        to.bool(true);
    }
    to.close(whole, 2 * all.len());
    to.finish()
}

/// The words of the numbers of a column, once for each type of Rust that they
/// are given as.
fn typed(column: Column) -> Vec<Vec<u64>> {
    macro_rules! given {
        ($($type:ty: $word:expr),*) => {
            [$(column.numbers::<$type>().map(|all| all.into_iter().map($word).collect())),*]
        };
    }
    let signed = |one: i64| one as u64;
    let given = given!(
        u8: u64::from, u16: u64::from, u32: u64::from, u64: u64::from,
        i8: |one| signed(one.into()), i16: |one| signed(one.into()),
        i32: |one| signed(one.into()), i64: signed,
        f32: |one| one.to_bits().into(), f64: f64::to_bits
    );
    given.into_iter().flatten().collect()
}

#[tag(drawn)]
#[test]
fn a_column_is_the_list_of_its_numbers() {
    drawn(300, 80, |choices| {
        let mut all: Vec<(Prim, Vec<u8>)> = (0..=choices.below(3))
            .map(|_| (choices.pick(Prim::ALL), choices.bytes(24)))
            .collect();
        let before = all.clone();
        let (columns, each) = (lists(&before, true), lists(&before, false));
        assert_eq!(columns, each);
        assert_eq!(each, columns);
        assert_eq!(columns, lists(&before, true));
        assert_eq!(columns.len(), each.len());
        assert_eq!(columns.to_json(), each.to_json());
        assert_eq!(format!("{columns:?}"), format!("{each:?}"));
        assert_eq!(Found::from(columns.root()), Found::from(each.root()));
        for (index, (prim, bytes)) in all.iter().enumerate() {
            let [one, other] = [&columns, &each].map(|all| all.root().nth(2 * index).unwrap());
            let texts = |list: Item| -> Vec<String> {
                list.as_list().unwrap().map(|one| one.to_string()).collect()
            };
            let (seen, count) = (texts(one), bytes.len() / prim.size());
            assert_eq!(seen, texts(other));
            assert_eq!(one.as_list().unwrap().len(), count);
            for at in 0..count + 2 {
                assert_eq!(one.nth(at), other.nth(at));
                assert_eq!(
                    one.nth(at).map(|one| one.to_string()),
                    seen.get(at).cloned()
                );
            }
            // Who knows of columns has the numbers at once.
            let column = one.as_column().unwrap();
            assert_eq!((column.prim(), column.len()), (*prim, count));
            assert_eq!(column.is_empty(), count == 0);
            assert!(other.as_column().is_none());
            let words = bytes
                .chunks_exact(prim.size())
                .map(|word| prim.read(word).unwrap());
            assert_eq!(typed(column), [words.collect::<Vec<u64>>()], "{prim:?}");
        }
        // Another number, one less, and one more.
        let which = choices.below(all.len());
        let (prim, bytes) = &mut all[which];
        match (bytes.len() / prim.size(), choices.below(2)) {
            (0, _) | (_, 0) => bytes.extend_from_slice(&[0; 8]),
            _ => bytes[0] ^= 1,
        }
        for other in [true, false] {
            let other = lists(&all, other);
            assert_ne!(columns, other);
            assert_ne!(each, other);
        }
    });
}

/// The same bytes are the same numbers only where the two types say so.
#[tag(drawn)]
#[test]
fn columns_of_two_types_are_the_same_when_their_numbers_are() {
    drawn(300, 80, |choices| {
        // Low ones, which many types say the same of.
        let bytes: Vec<u8> = (0..choices.below(4) * 8)
            .map(|_| choices.pick(&[0, 0, 1, 0x80]))
            .collect();
        let of = |prim| [(prim, bytes.clone())];
        let [one, other] = [(); 2].map(|_| of(choices.pick(Prim::ALL)));
        assert_eq!(
            lists(&one, true) == lists(&other, true),
            lists(&one, false) == lists(&other, false),
            "{one:?} {other:?}"
        );
    });
}
