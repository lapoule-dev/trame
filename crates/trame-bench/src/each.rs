//! The files of the corpus read element by element, in pieces, beside what
//! they give when they are read whole, as a Markdown report.

use std::collections::BTreeMap;
use std::fmt::Write;
use std::path::Path;

use trame_cli::Parser;

use crate::manifest::Entry;
use crate::written::by_type;

/// How long the pieces are that a file comes in, one after the other.
const PIECES: [usize; 5] = [1, 70, 1500, 9, 1 << 16];

/// What came of the files of a type.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Tally {
    /// The files that are read whole.
    pub files: usize,
    /// The field whose elements are read, or why there is none.
    pub field: Option<Result<String, String>>,
    pub elements: usize,
    /// The files whose elements are not those of the whole, and how.
    pub other: Vec<String>,
}

/// Reads a file in pieces.
pub fn file(parser: &Parser, name: &str, input: &[u8], to: &mut Tally) {
    let Ok(Some(fields)) = parser.fields(input) else {
        return;
    };
    let Ok(values) = parser.values(input, &fields) else {
        return;
    };
    to.files += 1;
    let mut each = match parser.each(None) {
        Ok(each) => each,
        Err(why) => return to.field = Some(Err(why.to_string())),
    };
    to.field = Some(Ok(each.field().into()));
    let all = values.contents.root().get(each.field());
    let all: Vec<String> = match all.and_then(|all| all.as_list()) {
        Some(all) => all.map(|one| one.to_string()).collect(),
        None => return to.other.push(format!("{name}: it has no such field")),
    };
    let (mut left, mut count) = (input, 0);
    let mut sizes = PIECES.iter().cycle();
    let mut why = None;
    while !left.is_empty() && why.is_none() {
        let size = *sizes.next().expect("they start again");
        let (piece, after) = left.split_at(size.min(left.len()));
        left = after;
        let read = each.more(piece);
        for one in read.elements {
            if all.get(one.index) != Some(&one.json) {
                why.get_or_insert(format!("element {} is another", one.index));
            }
            count += 1;
        }
        why = why.or(read.stopped.map(|why| why.to_string()));
    }
    let why = why.or(each.end().err().map(|why| why.to_string()));
    let why = why.or((count != all.len()).then(|| format!("{count} of {}", all.len())));
    to.elements += count;
    if let Some(why) = why {
        to.other.push(format!("{name}: {why}"));
    }
}

pub fn corpus(entries: &[Entry], store: &Path, descriptions: &Path) -> BTreeMap<String, Tally> {
    by_type(
        entries,
        store,
        descriptions,
        |[_, parser], name, input, to| file(parser, name, input, to),
    )
}

/// The report.
pub fn render(all: &BTreeMap<String, Tally>) -> String {
    let mut text =
        String::from("| Type | Field | Files | The same | Elements |\n|---|---|---:|---:|---:|\n");
    let mut sum = [0; 3];
    let mut not = String::new();
    for (kind, tally) in all {
        match &tally.field {
            Some(Ok(field)) => {
                let counts = [tally.files, tally.files - tally.other.len(), tally.elements];
                let [files, same, elements] = counts;
                let _ = writeln!(
                    text,
                    "| {kind} | `{field}` | {files} | {same} | {elements} |"
                );
                let sums = sum.iter_mut().zip(counts);
                sums.for_each(|(sum, count)| *sum += count);
            }
            Some(Err(why)) => {
                let _ = writeln!(not, "| {kind} | {why} |");
            }
            None => {}
        }
    }
    let [files, same, elements] = sum;
    let _ = writeln!(text, "| **all** | | {files} | {same} | {elements} |\n");
    for (kind, tally) in all {
        for other in &tally.other {
            let _ = writeln!(text, "- {kind}/{other}");
        }
    }
    let _ = writeln!(text, "\n| Not read so | Why |\n|---|---|\n{not}");
    text
}
