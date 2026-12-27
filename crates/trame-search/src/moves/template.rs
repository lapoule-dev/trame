//! What the moves that read rows share: a row of so many bytes, cut into
//! fields by what its columns show. It is no move.
//!
//! # The template of a row
//!
//! Rows of `k` bytes, one after the other, have `k` columns: a column is
//! the bytes at one place of every row. A **template** cuts the row into
//! fields next to each other, each a constant or plain bytes, and is what
//! makes a period worth something: a field has a coder of its own, which
//! learns what its columns show, where bytes with no order have one for all
//! of them; and a constant is determined at every row.
//!
//! What a template gains is counted as a search values a candidate
//! ([`crate::worth`]): what it saves under the code that learns, and what
//! it determines, each less the bits that say it. So a cut of a row costs
//!
//! ```text
//! 2 * said + learned - determined
//! ```
//!
//! where `said` is what its fields add to the description, `learned` what
//! its plain bytes take, and `determined` what its constants show. The
//! template starts with a field for each column, and joins the two
//! neighbours that lower the cost the most, until none does: columns that
//! look alike are one field, as two coders learn the same thing twice, and
//! a column is apart when it saves more than the field costs to say.
//! Nothing says beforehand how alike is alike.
//!
//! # Rows that are alike
//!
//! Files of one length that all have the same fields at the same places,
//! and nothing that comes again, have a template too: cut in two rows, each
//! column learns what two fields of the files show, and that is less than
//! the bytes with no order. What says that the rows are one thing that
//! comes again is that one template for all of them costs less than the
//! same bytes taken as one long row, by the best template of that
//! ([`Rows::are_alike`]). That is the description of files where nothing
//! comes again, and the two are compared by what they cost.
//!
//! # What a constant shows
//!
//! Bytes that are worth 0 most of the time make columns of zeros by chance,
//! and a constant determines 8 bits of each byte whatever the others are.
//! So what a constant shows is counted against the bytes of the leaf: a
//! byte that is a share `p` of them shows `-log2 p` bits at each row, and
//! 8 at most. It is that which is held against the bits that say it, here
//! and at the gate ([`Draft::shown`](crate::moves::Draft::shown)).

use std::sync::LazyLock;

use trame_core::model::{Attr, Library};
use trame_score::description_bits;

use crate::moves::hex;
use crate::shape::{self, Parts};
use crate::views::{Counts, View};

/// The rows of each view: where the first starts, and how many there are,
/// each of so many bytes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Rows {
    pub size: usize,
    pub of: Vec<(usize, usize)>,
}

impl Rows {
    /// The bytes of the rows of each view.
    pub fn bytes<'f>(&self, views: &[View<'f>]) -> Vec<&'f [u8]> {
        let of_view = |(view, (from, count)): (&View<'f>, &(usize, usize))| {
            &view.bytes[*from..from + count * self.size]
        };
        views.iter().zip(&self.of).map(of_view).collect()
    }

    /// How many bytes of each value each column has.
    pub fn columns(&self, views: &[View]) -> Vec<Counts> {
        let mut columns = vec![Counts::default(); self.size];
        for bytes in self.bytes(views) {
            for row in bytes.chunks_exact(self.size) {
                for (column, byte) in columns.iter_mut().zip(row) {
                    column.0[usize::from(*byte)] += 1;
                }
            }
        }
        columns
    }
}

/// How many bytes of a view, those of its first rows, are compared as rows
/// and as bytes where nothing comes again ([`Rows::are_alike`]): two rows at
/// least.
const COMPARED: usize = 256;

impl Rows {
    /// Whether the first rows of the views cost less by the template than
    /// the same bytes by the best template of one row for them all.
    pub fn are_alike(&self, views: &[View], template: &Template, by: &Shows, said: &Said) -> bool {
        let most = self.of.iter().map(|(_, count)| *count).max().unwrap_or(0);
        let most = most.min((COMPARED / self.size).max(2));
        // The columns of the first row of each view that has one, then of
        // the second.
        let nth = |at: usize| Rows {
            size: self.size,
            of: self
                .of
                .iter()
                .map(|(from, count)| match at < *count {
                    true => (from + at * self.size, 1),
                    false => (*from, 0),
                })
                .collect(),
        };
        let each: Vec<Counts> = (0..most).flat_map(|at| nth(at).columns(views)).collect();
        let mut rows = vec![Counts::default(); self.size];
        for (at, column) in each.iter().enumerate() {
            rows[at % self.size].add(column);
        }
        template.cost_of(&rows, by, said) < Template::of(&each, by, said, true).cost
    }
}

/// The value of a column that has one value only.
fn constant(column: &Counts) -> Option<u8> {
    let mut values = (0..=255u8).filter(|value| column.0[usize::from(*value)] > 0);
    let first = values.next();
    first.filter(|_| values.next().is_none())
}

/// What each byte of the leaf shows where it is a constant, in bits: the
/// `-log2` of its share of the bytes of the leaf, and 8 at most.
pub(super) struct Shows([f64; 256]);

impl Shows {
    pub fn of(leaf: &Counts) -> Shows {
        let all = leaf.0.iter().sum::<u64>() as f64;
        let bits = |count: u64| match count {
            0 => 8.0,
            count => (all / count as f64).log2().min(8.0),
        };
        Shows(leaf.0.map(bits))
    }

    /// The least that the columns can cost, whatever the template: the code
    /// that learns takes no less than each column by its own frequencies, or
    /// what a constant shows is taken off, and nothing is counted for the
    /// fields.
    pub fn least(&self, columns: &[Counts]) -> f64 {
        self.each(columns, own)
    }

    /// What the columns cost when each is a field, and nothing is counted
    /// for the fields. It is what the sizes of a row are compared by before
    /// any template is made: a longer row has fewer bytes in each column,
    /// and learns more columns.
    pub fn apart(&self, columns: &[Counts]) -> f64 {
        self.each(columns, learned)
    }

    fn each(&self, columns: &[Counts], plain: fn(&Counts) -> f64) -> f64 {
        let of_column = |column: &Counts| match constant(column) {
            Some(value) => -self.0[usize::from(value)] * column.0[usize::from(value)] as f64,
            None => plain(column),
        };
        columns.iter().map(of_column).sum()
    }
}

/// What bytes take by their own frequencies, told for nothing: no code that
/// learns them as they come takes less.
pub(super) fn own(counts: &Counts) -> f64 {
    let all = counts.0.iter().sum::<u64>() as f64;
    let bits = |count: &u64| match count {
        0 => 0.0,
        count => *count as f64 * (all / *count as f64).log2(),
    };
    counts.0.iter().map(bits).sum()
}

/// How many numbers the logarithms of [`RISING`] are kept for.
const KEPT: usize = 1 << 16;

/// The logarithms of `1/2 * 3/2 * ...` and of `128 * 129 * ...`, so many
/// numbers of each: what the coder of bytes sums over the bytes that it
/// learned ([`trame_score::code::Bytes`]).
static RISING: LazyLock<[Vec<f64>; 2]> = LazyLock::new(|| {
    [0.5f64, 128.0].map(|from| {
        let mut sum = 0.0;
        let next = |at: usize| {
            let so_far = sum;
            sum += (from + at as f64).ln();
            so_far
        };
        (0..=KEPT).map(next).collect()
    })
});

/// What bytes cost the coder of bytes of the scorer, as [`Counts::bits`]
/// says, from logarithms that are kept: a search over the cuts of a row
/// asks it many times. Bytes of more than [`KEPT`] are asked of the scorer.
pub(super) fn learned(counts: &Counts) -> f64 {
    let all = counts.0.iter().sum::<u64>() as usize;
    if all > KEPT {
        return counts.bits();
    }
    let [halves, wholes] = &*RISING;
    let seen: f64 = counts.0.iter().map(|count| halves[*count as usize]).sum();
    let learned = (wholes[all] - seen) / std::f64::consts::LN_2;
    // The mean of the code that learns and of the one that does not.
    let (least, most) = match learned < 8.0 * all as f64 {
        true => (learned, 8.0 * all as f64),
        false => (8.0 * all as f64, learned),
    };
    least + 1.0 - (1.0 + (least - most).exp2()).log2()
}

/// What saying a field of so many bytes adds to a description: of plain
/// bytes, and of a constant.
pub(super) struct Said {
    bytes: Vec<f64>,
    constants: Vec<f64>,
}

impl Said {
    /// For every field of a row of so many bytes at most.
    pub fn of(most: usize) -> Said {
        let bits = |seq: Vec<Attr>| {
            let types = Vec::new();
            description_bits(&Library::alone(shape::ty("null", Parts { seq, types })))
        };
        // One field beside another costs what it says and no more: one
        // field or two are as many to tell.
        let alone = bits(vec![shape::to_end()]);
        let beside = |attr: Attr| bits(vec![attr, shape::to_end()]) - alone;
        // Room for the joined field of the bytes compared.
        let most = most.max(COMPARED);
        Said {
            bytes: (1..=most)
                .map(|len| beside(shape::bytes(len as u64)))
                .collect(),
            constants: (1..=most)
                .map(|len| beside(shape::constant(&vec![0; len])))
                .collect(),
        }
    }

    pub fn bytes(&self, len: usize) -> f64 {
        self.bytes[len - 1]
    }

    fn constant(&self, len: usize) -> f64 {
        self.constants[len - 1]
    }
}

/// A field of a row: some columns next to each other.
#[derive(Clone)]
struct Field {
    len: usize,
    counts: Counts,
    /// Its bytes, when each of its columns has one value.
    same: Option<Vec<u8>>,
    /// What these show.
    shows: f64,
    /// Whether it is said as a constant, and what it costs so, or as plain
    /// bytes.
    fixed: bool,
    cost: f64,
}

impl Field {
    /// The field of these columns, cheaper as a constant or as plain bytes.
    fn over(columns: &[Counts], by: &Shows, said: &Said, constants: bool) -> Field {
        let mut counts = Counts::default();
        columns.iter().for_each(|column| counts.add(column));
        let same: Option<Vec<u8>> = columns.iter().map(constant).collect();
        let shows = |column: &Counts| {
            let value = usize::from(constant(column)?);
            Some(by.0[value] * column.0[value] as f64)
        };
        Field {
            len: columns.len(),
            counts,
            shows: columns.iter().filter_map(shows).sum(),
            same,
            fixed: false,
            cost: 0.0,
        }
        .priced(said, constants)
    }

    /// The cheaper of the two ways to say it. A constant only where they
    /// may be said.
    fn priced(mut self, said: &Said, constants: bool) -> Field {
        let plain = 2.0 * said.bytes(self.len) + learned(&self.counts);
        let fixed = 2.0 * said.constant(self.len) - self.shows;
        self.fixed = constants && self.same.is_some() && fixed < plain;
        self.cost = if self.fixed { fixed } else { plain };
        self
    }

    /// The bytes that it says, when it is a constant.
    fn says(&self) -> Option<&[u8]> {
        self.same.as_deref().filter(|_| self.fixed)
    }

    fn attr(&self) -> Attr {
        match self.says() {
            Some(bytes) => shape::constant(bytes),
            None => shape::bytes(self.len as u64),
        }
    }

    fn told(&self) -> String {
        match self.says() {
            Some(bytes) => format!("constant {}", hex(bytes)),
            None => format!("{} bytes", self.len),
        }
    }

    fn joined(&self, next: &Field, said: &Said, constants: bool) -> Field {
        let mut counts = self.counts.clone();
        counts.add(&next.counts);
        let same = self.same.as_ref().zip(next.same.as_ref());
        Field {
            len: self.len + next.len,
            counts,
            same: same.map(|(one, other)| [&one[..], other].concat()),
            shows: self.shows + next.shows,
            fixed: false,
            cost: 0.0,
        }
        .priced(said, constants)
    }
}

/// A row cut into fields.
pub(super) struct Template {
    /// How many columns each of its fields has.
    pub lens: Vec<usize>,
    /// Its fields, in their order.
    pub fields: Vec<Attr>,
    /// The same in words: `4 bytes, constant 00 00`.
    pub words: String,
    /// How many of them are constants.
    pub constants: usize,
    /// What its plain bytes take under the code that learns, over all the
    /// rows.
    pub learned: f64,
    /// What its constants determine, over all the rows, and what they show
    /// against the bytes of the leaf.
    pub determines: f64,
    pub shows: f64,
    /// `2 * said + learned - shows`.
    pub cost: f64,
}

impl Template {
    /// What rows with these columns cost, cut where the template cuts: each
    /// field a constant or plain bytes, whichever costs less.
    fn cost_of(&self, columns: &[Counts], by: &Shows, said: &Said) -> f64 {
        let mut left = columns;
        let of_field = |len: &usize| {
            let (field, after) = left.split_at(*len);
            left = after;
            Field::over(field, by, said, true).cost
        };
        self.lens.iter().map(of_field).sum()
    }

    /// The template of a row whose columns are these, with constants or
    /// without any.
    pub fn of(columns: &[Counts], shows: &Shows, said: &Said, constants: bool) -> Template {
        let rows = columns
            .first()
            .map_or(0, |column| column.0.iter().sum::<u64>());
        let of_column =
            |column: &Counts| Field::over(std::slice::from_ref(column), shows, said, constants);
        let mut fields: Vec<Field> = columns.iter().map(of_column).collect();
        // Each field joined to the next, and what joining the two saves.
        let join = |one: &Field, next: &Field| {
            let joined = one.joined(next, said, constants);
            (one.cost + next.cost - joined.cost, joined)
        };
        let mut joins: Vec<(f64, Field)> = fields
            .windows(2)
            .map(|pair| join(&pair[0], &pair[1]))
            .collect();
        loop {
            // The first of those that save the most.
            let most = joins.iter().enumerate().rev();
            let most = most.max_by(|one, other| one.1.0.total_cmp(&other.1.0));
            let Some((at, _)) = most.filter(|(_, (saved, _))| *saved > 0.0) else {
                break;
            };
            let (_, joined) = joins.remove(at);
            fields.splice(at..=at + 1, [joined]);
            if let Some(after) = fields.get(at + 1) {
                joins[at] = join(&fields[at], after);
            }
            if at > 0 {
                joins[at - 1] = join(&fields[at - 1], &fields[at]);
            }
        }
        let fixed = |field: &&Field| field.fixed;
        let of_fixed = || fields.iter().filter(fixed);
        let plain = fields.iter().filter(|field| !field.fixed);
        Template {
            lens: fields.iter().map(|field| field.len).collect(),
            constants: of_fixed().count(),
            learned: plain.map(|field| field.counts.bits()).sum(),
            determines: of_fixed()
                .map(|field| 8.0 * field.len as f64 * rows as f64)
                .sum(),
            shows: of_fixed().map(|field| field.shows).sum(),
            cost: fields.iter().map(|field| field.cost).sum(),
            words: fields
                .iter()
                .map(Field::told)
                .collect::<Vec<String>>()
                .join(", "),
            fields: fields.iter().map(Field::attr).collect(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The columns of rows of so many bytes.
    fn columns(rows: &[u8], size: usize) -> Vec<Counts> {
        let view = View {
            file: 0,
            start: 0,
            bytes: rows,
            tag: None,
        };
        let of = vec![(0, rows.len() / size)];
        Rows { size, of }.columns(&[view])
    }

    fn told(rows: &[u8], size: usize, constants: bool) -> String {
        let shows = Shows::of(&Counts::of(rows));
        Template::of(&columns(rows, size), &shows, &Said::of(size), constants).words
    }

    /// Rows of two bytes of any value, two that are always the same, and
    /// one that is one of two.
    fn rows(count: u32) -> Vec<u8> {
        let row = |at: u32| {
            let any = at.wrapping_mul(0x9e37_79b9).rotate_left(11).to_le_bytes();
            [any[0], any[2], 0xc3, 0x5a, 0x10 + (any[1] & 1)]
        };
        (0..count).flat_map(row).collect()
    }

    #[test]
    fn a_row_is_cut_where_its_columns_are_not_alike() {
        let rows = rows(400);
        assert_eq!(told(&rows, 5, true), "2 bytes, constant c3 5a, 1 bytes");
        // Without constants the two are a field of plain bytes.
        assert!(!told(&rows, 5, false).contains("constant"));
        // By another period, no column is unlike the others: one field.
        assert_eq!(told(&rows[..1996], 4, true), "4 bytes");
        // Of few rows, nothing is worth a field of its own.
        assert_eq!(told(&rows[..10], 5, true), "5 bytes");
    }

    #[test]
    fn what_bytes_cost_is_what_the_scorer_says() {
        let rows = rows(100);
        let long = vec![7; KEPT + 1];
        for bytes in [&[][..], b"a", b"abab", &rows, &long[..KEPT], &long] {
            let counts = Counts::of(bytes);
            let (kept, scorer) = (learned(&counts), counts.bits());
            assert!((kept - scorer).abs() < 1e-6, "{kept} and {scorer}");
            assert!(own(&counts) <= kept);
        }
    }

    #[test]
    fn a_template_costs_what_its_fields_do_and_no_less_than_the_least() {
        let rows = rows(300);
        let columns = columns(&rows, 5);
        let shows = Shows::of(&Counts::of(&rows));
        let said = Said::of(5);
        let template = Template::of(&columns, &shows, &said, true);
        assert_eq!((template.constants, template.fields.len()), (1, 3));
        // Two bytes that are always the same, in each of 300 rows.
        assert_eq!(template.determines, 16.0 * 300.0);
        // Each is a fifth of the bytes of the leaf, or little more.
        let fifth = 2.0 * 300.0 * 5f64.log2();
        assert!(template.shows <= fifth && template.shows > 0.95 * fifth);
        assert!(shows.least(&columns) < template.learned - template.shows);
        assert!(template.learned - template.shows < template.cost);
        // What a byte that the leaf does not have would show: 8 bits.
        assert_eq!(shows.0[0xee], shows.0[0xef]);
        assert_eq!(Shows::of(&Counts::default()).0[0], 8.0);
    }

    #[test]
    fn bytes_that_are_mostly_the_same_show_little_where_they_are_always_so() {
        // One byte in ten is not 0, and never the first of a row: the
        // column of zeros is one that chance makes.
        let mut rows = vec![0u8; 5 * 12];
        for at in [7, 18, 23, 34, 41, 59] {
            rows[at] = at as u8;
        }
        assert_eq!(told(&rows, 5, true), "5 bytes");
    }
}
