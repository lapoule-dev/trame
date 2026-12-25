//! Files made of the lines that are printed of others: they print the same.

use trame_cli::parquet::{Edits, Selection, extract, from_lines, to_json};
use trame_testing::drawn::{Choices, drawn};

use crate::common::{Value, properties, table};

/// Gives some of the floats any bits: zeros below 0, and those that take
/// the most digits.
fn any_floats(c: &mut Choices, value: &mut Value) {
    match value {
        Value::List(all) => all.iter_mut().for_each(|one| any_floats(c, one)),
        Value::Float(value) if c.one_in(2) => {
            let bits = std::array::from_fn(|_| c.byte());
            *value = c.pick(&[-0.0, f32::from_le_bytes(bits)]);
        }
        Value::Double(value) if c.one_in(2) => {
            let bits = std::array::from_fn(|_| c.byte());
            *value = c.pick(&[-0.0, f64::from_le_bytes(bits)]);
        }
        _ => {}
    }
}

#[test]
fn a_file_made_of_the_lines_of_another_prints_the_same() {
    let line = |file: &[u8]| to_json(&extract(file, &Selection::default()).unwrap());
    drawn(150, 1500, |c| {
        let mut table = table(c);
        let all = table.groups.iter_mut().flatten().flatten();
        all.for_each(|value| any_floats(c, value));
        let file = table.write(properties(c, &table));
        let lines = line(&file);
        let made = from_lines(&file, &lines).unwrap();
        assert_eq!(line(&made.bytes), lines, "{table:?}");
        let is_rounded = |told: &String| told.contains("rounded");
        assert!(!made.told.iter().any(is_rounded), "{:?}", made.told);

        // And so do the rows that are added to a file that has no others.
        let mut edits = Edits::new(&file).unwrap();
        let rows: usize = table.groups.iter().map(|group| group[0].len()).sum();
        (0..rows).for_each(|row| edits.remove(row as i64).unwrap());
        edits.add(None, &lines).unwrap();
        let values = |line: &str| -> Vec<String> {
            let columns = table.kinds.len();
            let mut all = vec![String::new(); columns];
            for (at, part) in line.split("\"values\":[").skip(1).enumerate() {
                let end = part.find("]}").unwrap();
                all[at % columns] += &part[..end];
                all[at % columns] += ",";
            }
            all
        };
        let added = line(&edits.write().unwrap().bytes);
        assert_eq!(values(&added), values(&lines), "{table:?}");
    });
}
