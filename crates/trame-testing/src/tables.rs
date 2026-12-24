//! Tables of cases written as text, one line for each.
//!
//! The cells of a line are between `=>`, and the last one says what is
//! expected:
//!
//! ```
//! use trame_testing::tables::{bytes, table};
//!
//! table(
//!     "
//!     ## How long, and of which bytes.
//!     size: 2 => 01 'ab' 00*2 => 5
//!     => 'only this' =>
//!         9
//!     ",
//!     |cells| {
//!         assert_eq!(cells[0], "size: 2");
//!         bytes(cells[1]).len().to_string()
//!     },
//! );
//! ```
//!
//! A first cell with nothing in it is that of the line above. What is
//! further to the right than the first line goes on with the line above it.
//! A line that starts with `#` says what the next ones are about.

/// Holds a table: what is worked out from the other cells of each line is
/// its last cell. All the lines that are wrong are told at once.
#[track_caller]
pub fn table(lines: &str, answer: impl Fn(&[&str]) -> String) {
    let lines = rows(lines);
    assert!(!lines.is_empty(), "a table with no line");
    let mut above = String::new();
    let mut wrong = Vec::new();
    for line in &lines {
        let mut cells: Vec<&str> = line.split("=>").map(str::trim).collect();
        let expected = cells.pop().unwrap();
        assert!(!cells.is_empty(), "a line with one cell: {line}");
        let first = match cells[0] {
            "" => above.clone(),
            first => first.to_string(),
        };
        cells[0] = &first;
        let found = answer(&cells);
        if found != expected {
            wrong.push(format!(
                "{}\n   not {expected}\n    is {found}",
                cells.join(" => ")
            ));
        }
        above = first;
    }
    let (wrong, all) = (wrong.join("\n"), lines.len());
    assert!(wrong.is_empty(), "of {all} lines:\n{wrong}");
}

/// The lines of a table, each with those that go on with it.
fn rows(lines: &str) -> Vec<String> {
    let mut all: Vec<String> = Vec::new();
    let mut start = None;
    for line in lines.lines().filter(|line| !line.trim().is_empty()) {
        let indent = line.len() - line.trim_start().len();
        let start = *start.get_or_insert(indent);
        match line.trim() {
            said if said.starts_with('#') => {}
            more if indent > start => {
                let last = all.last_mut().expect("a line before what goes on with it");
                last.push(' ');
                last.push_str(more);
            }
            line => all.push(line.to_string()),
        }
    }
    all
}

/// A number as bytes: `f8` and what it is, the last byte first with `f8be`.
#[track_caller]
fn number(ty: &str, value: &str) -> Vec<u8> {
    let (little, big) = match ty.strip_suffix("be") {
        Some(little) => (little, true),
        None => (ty, false),
    };
    let mut bytes = match little {
        "s1" => value
            .parse::<i8>()
            .map(|one| one.to_le_bytes().to_vec())
            .ok(),
        "u8" => value
            .parse::<u64>()
            .map(|one| one.to_le_bytes().to_vec())
            .ok(),
        "s8" => value
            .parse::<i64>()
            .map(|one| one.to_le_bytes().to_vec())
            .ok(),
        "f4" => value
            .parse::<f32>()
            .map(|one| one.to_le_bytes().to_vec())
            .ok(),
        "f8" => value
            .parse::<f64>()
            .map(|one| one.to_le_bytes().to_vec())
            .ok(),
        _ => None,
    }
    .unwrap_or_else(|| panic!("{ty}:{value}"));
    if big {
        bytes.reverse();
    }
    bytes
}

/// Bytes as a table writes them, one after the other: `0a ff` in
/// hexadecimal, `'text'` as it is, a number as `f8:-2.5`, of the types `s1`,
/// `u8`, `s8`, `f4`, `f8` and `f8be`, and any of them so many times with
/// `*20` after it.
#[track_caller]
pub fn bytes(text: &str) -> Vec<u8> {
    let mut all = Vec::new();
    let mut rest = text.trim_start();
    while !rest.is_empty() {
        let mut one = Vec::new();
        if let Some(quoted) = rest.strip_prefix('\'') {
            let end = quoted.find('\'').expect("a quote that ends");
            one.extend(&quoted.as_bytes()[..end]);
            rest = &quoted[end + 1..];
        } else {
            let digits = rest.split([' ', '*', '\'']).next().unwrap();
            if let Some((ty, value)) = digits.split_once(':') {
                one = number(ty, value);
            } else {
                assert!(
                    digits.len().is_multiple_of(2) && !digits.is_empty(),
                    "{text}"
                );
                for at in (0..digits.len()).step_by(2) {
                    let byte = u8::from_str_radix(&digits[at..at + 2], 16);
                    one.push(byte.unwrap_or_else(|_| panic!("{digits} of {text}")));
                }
            }
            rest = &rest[digits.len()..];
        }
        let mut times = 1;
        if let Some(count) = rest.strip_prefix('*') {
            let digits = count.split(' ').next().unwrap();
            times = digits.parse().unwrap();
            rest = &count[digits.len()..];
        }
        all.extend(one.repeat(times));
        rest = rest.trim_start();
    }
    all
}

#[cfg(test)]
mod tests {
    use std::panic::catch_unwind;

    use super::*;

    #[test]
    fn bytes_are_written_in_hexadecimal_or_between_quotes() {
        assert_eq!(bytes(""), b"");
        assert_eq!(
            bytes("00 ff0a 'a b' 01*3 'xy'*2 7f"),
            b"\0\xff\na b\x01\x01\x01xyxy\x7f"
        );
    }

    #[test]
    fn a_number_is_written_as_what_it_is() {
        assert_eq!(
            bytes("s1:-2 f4:1.5 f8be:1.5*2 07"),
            b"\xfe\0\0\xc0\x3f\x3f\xf8\0\0\0\0\0\0\x3f\xf8\0\0\0\0\0\0\x07"
        );
        assert_eq!(bytes("u8:18446744073709551615"), bytes("s8:-1"));
    }

    #[test]
    fn every_line_that_is_wrong_is_told() {
        let failed = catch_unwind(|| {
            let lines = "\n  a => 1 => a1\n  # said\n  => 2 => a\n    3\n  b => => c\n";
            table(lines, |cells| cells.concat());
        });
        let why = failed.expect_err("it holds");
        let expected = "of 3 lines:\na => 2\n   not a 3\n    is a2\nb => \n   not c\n    is b";
        assert_eq!(why.downcast_ref::<String>().unwrap(), expected);
    }
}
