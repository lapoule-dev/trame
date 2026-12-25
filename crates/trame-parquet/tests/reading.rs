//! Whatever is selected of whatever file, the values are those that the
//! `parquet` crate reads.

mod common;

use common::{extract, properties, reference, selection, table};
use trame_testing::drawn::drawn;

#[test]
fn what_is_selected_is_what_the_parquet_crate_reads() {
    drawn(50, 3000, |c| {
        let table = table(c);
        let properties = properties(c, &table);
        let file = table.write(properties.clone());
        let selection = selection(c, &table);
        let expected = reference(&table, &file, &selection);
        let what = || format!("{table:?}\n{properties:?}\n{selection:?}");
        match extract(&file, &selection) {
            Ok(groups) => assert_eq!(groups, expected, "{}", what()),
            Err(error) => panic!("{error}\n{}", what()),
        }
    });
}
