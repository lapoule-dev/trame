//! How long the files of the corpus take to read and to make again from their
//! values, type by type, as a Markdown report: where a construct of the
//! grammar is slow shows in the types that have it.
//!
//! Compiled code runs, in one thread. A time is the best of several runs,
//! and that of a type is the sum over its files. Reading goes as far as the
//! values. Making a file reads it again and compares, as it always does.

use std::collections::BTreeMap;
use std::fmt::Write;
use std::hint::black_box;
use std::num::NonZero;
use std::path::Path;
use std::time::{Duration, Instant};

use trame_cli::{Making, Parser, Put};

use crate::manifest::Entry;
use crate::written::by_type_on;

/// What the files of a type took.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Tally {
    /// Those that are read and made again.
    pub files: usize,
    pub bytes: u64,
    pub values: u64,
    pub read: Duration,
    pub made: Duration,
}

/// The best time of what runs for `long`, or once.
fn best(long: Duration, mut run: impl FnMut()) -> Duration {
    let (start, mut best) = (Instant::now(), Duration::MAX);
    loop {
        let from = Instant::now();
        run();
        best = best.min(from.elapsed());
        if start.elapsed() >= long {
            return best;
        }
    }
}

/// Times one file, both ways, each for `long`.
pub fn file(parser: &Parser, input: &[u8], long: Duration, to: &mut Tally) {
    let Ok(Some(fields)) = parser.fields(input) else {
        return;
    };
    let (Ok(values), Ok(rest)) = (parser.values(input, &fields), parser.rest(input, &fields))
    else {
        return;
    };
    let data = Put::from(values.contents.root());
    let how = Making {
        rest: Some(&rest),
        adjust: false,
    };
    if parser.make_with(&data, &how).is_err() {
        return;
    }
    to.files += 1;
    to.bytes += input.len() as u64;
    to.values += data.count();
    to.read += best(long, || {
        let fields = parser.fields(black_box(input)).expect("read above");
        let fields = fields.expect("read above");
        black_box(parser.values(input, &fields).expect("read above"));
    });
    to.made += best(long, || {
        black_box(
            parser
                .make_with(black_box(&data), &how)
                .expect("made above"),
        );
    });
}

pub fn corpus(
    entries: &[Entry],
    store: &Path,
    descriptions: &Path,
    long: Duration,
) -> BTreeMap<String, Tally> {
    by_type_on(
        NonZero::<usize>::MIN,
        entries,
        store,
        descriptions,
        |[_, parser], _, input, to| file(parser, input, long, to),
    )
}

/// The report, the types whose files take the longest to make first.
pub fn render(all: &BTreeMap<String, Tally>) -> String {
    let mut text = String::from(
        "| Type | Files | Bytes | Values | Read, µs | ns a value | Made, µs | ns a value \
         | Made over read |\n|---|---:|---:|---:|---:|---:|---:|---:|---:|\n",
    );
    let mut all: Vec<_> = all.iter().filter(|(_, tally)| tally.files > 0).collect();
    all.sort_by_key(|(kind, tally)| (std::cmp::Reverse(tally.made), *kind));
    for (kind, tally) in all {
        let Tally {
            files,
            bytes,
            values,
            read,
            made,
        } = tally;
        let each = |time: &Duration| time.as_secs_f64() * 1e9 / (*values).max(1) as f64;
        let _ = writeln!(
            text,
            "| {kind} | {files} | {bytes} | {values} | {:.1} | {:.1} | {:.1} | {:.1} | {:.1} |",
            read.as_secs_f64() * 1e6,
            each(read),
            made.as_secs_f64() * 1e6,
            each(made),
            made.as_secs_f64() / read.as_secs_f64().max(1e-9),
        );
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_longest_to_make_comes_first_and_what_was_not_made_is_left_out() {
        let of = |files, made| Tally {
            files,
            bytes: 8,
            values: 4,
            read: Duration::from_micros(2),
            made: Duration::from_micros(made),
        };
        let all = [("a", of(1, 3)), ("b", of(2, 6)), ("c", of(0, 9))];
        let all = all.map(|(kind, tally)| (kind.to_string(), tally)).into();
        let text = render(&all);
        let lines: Vec<&str> = text.lines().skip(2).collect();
        assert_eq!(
            lines,
            [
                "| b | 2 | 8 | 4 | 2.0 | 500.0 | 6.0 | 1500.0 | 3.0 |",
                "| a | 1 | 8 | 4 | 2.0 | 500.0 | 3.0 | 750.0 | 1.5 |",
            ]
        );
    }
}
