//! What the values of a column are between, by the order that the format
//! gives to its type, and how many are missing or are no number.

use std::cmp::Ordering;
use std::ops::Range;

use super::encode::start;
use super::schema::Annotation;
use super::tree::Struct;
use super::values::Values;

/// The longest bound that is written as it is, where a shorter one can stand
/// for it.
pub const CUT: usize = 64;

/// The longest one of the types whose values cannot be cut: past it, there
/// are no bounds.
pub const MOST_BOUND: usize = 4096;

/// How the values of a column are compared.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Way {
    /// Numbers, or booleans.
    Signed,
    Unsigned,
    Float,
    /// Floats of 16 bits, which are bytes.
    Half,
    /// Byte by byte.
    Bytes,
    /// Whole numbers of any length, the highest byte first.
    Decimal,
    /// The same, the lowest byte first.
    Little,
    /// Those of 96 bits: the days, which are last, then the nanoseconds.
    Days,
}

/// The order of the values of a column.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Order {
    way: Way,
    /// Whether floats are in the total order of IEEE 754, where those that
    /// are no number have a place.
    total: bool,
    /// Whether a bound may be the start of a value, and whether that is text.
    cut: Option<bool>,
}

/// The least and the greatest of some values, as the format writes them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Bounds {
    pub least: Vec<u8>,
    pub most: Vec<u8>,
}

/// What is known of some values.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Known {
    /// None for a type that has no order, and where nothing has one.
    pub bounds: Option<Bounds>,
    /// How many are no number: said of floats alone.
    pub nans: Option<usize>,
}

/// The number of an order in the union that the footer has for each column.
const TOTAL: i64 = 2;
const CHRONOLOGICAL: i64 = 3;

/// A float of 16 bits as a number that is in the total order.
fn half(bytes: &[u8]) -> i16 {
    let bits = i16::from_le_bytes([bytes[0], bytes[1]]);
    bits ^ ((bits >> 15) as u16 >> 1) as i16
}

fn half_nan(bytes: &[u8]) -> bool {
    u16::from_le_bytes([bytes[0], bytes[1]]) & 0x7fff > 0x7c00
}

/// The order of whole numbers of several bytes, given from the highest one.
/// Each has as many as it needs or more.
pub fn wholes(one: &[u8], other: &[u8]) -> Ordering {
    let negative = |bytes: &[u8]| bytes.first().is_some_and(|first| *first > 127);
    if negative(one) != negative(other) {
        return negative(other).cmp(&negative(one));
    }
    let fill = if negative(one) { 0xff } else { 0 };
    let long = one.len().max(other.len());
    let whole = |bytes: &[u8]| {
        let first = std::iter::repeat_n(fill, long - bytes.len());
        first.chain(bytes.iter().copied()).collect::<Vec<u8>>()
    };
    match one.len() == other.len() {
        true => one.cmp(other),
        false => whole(one).cmp(&whole(other)),
    }
}

fn reversed(bytes: &[u8]) -> Vec<u8> {
    bytes.iter().rev().copied().collect()
}

/// The days, then the nanoseconds, of a date in 96 bits.
fn days(bytes: &[u8]) -> (i32, i64) {
    let (time, days) = bytes.split_first_chunk().expect("twelve bytes");
    let days = days.first_chunk().expect("twelve bytes");
    (i32::from_le_bytes(*days), i64::from_le_bytes(*time))
}

impl Order {
    /// The order of a column, from what its schema says and from the order
    /// that the footer names, if one is. None where the format has none.
    pub fn of(physical: i64, said: Annotation, width: i64, named: Option<i64>) -> Option<Order> {
        // The logical type is what holds where both are there.
        let (way, cut) = match (physical, said.logical, said.converted) {
            (1 | 2, Some((10, signed)), _) => match signed {
                true => (Way::Signed, None),
                false => (Way::Unsigned, None),
            },
            (1 | 2, None, Some(11..=14)) => (Way::Unsigned, None),
            // Reserved for the interval, those of a place on Earth, and what
            // was not there yet when this was written.
            (_, Some((9 | 11 | 16.., _)), _) => return None,
            (0..=2, ..) => (Way::Signed, None),
            (4 | 5, ..) => (Way::Float, None),
            (3, ..) => (Way::Days, None),
            (7, Some((15, _)), _) if width == 2 => (Way::Half, None),
            (7, Some((8, _)), _) => (Way::Little, None),
            (6 | 7, Some((5, _)), _) | (6 | 7, None, Some(5)) => (Way::Decimal, None),
            (7, None, Some(21)) => return None,
            (6, Some((1, _)), _) | (6, None, Some(0)) => (Way::Bytes, Some(true)),
            (6, None, None) => (Way::Bytes, Some(false)),
            (6 | 7, ..) => (Way::Bytes, None),
            _ => return None,
        };
        let total = named == Some(TOTAL);
        match named {
            None | Some(1) if way != Way::Days => {}
            Some(TOTAL) if matches!(way, Way::Float | Way::Half) => {}
            Some(CHRONOLOGICAL) if way == Way::Days => {}
            _ => return None,
        }
        Some(Order { way, total, cut })
    }

    /// Whether the oldest fields for the bounds of a column, where every
    /// type is compared as if it had a sign, say the same.
    pub fn is_signed(&self) -> bool {
        matches!(self.way, Way::Signed | Way::Float) && !self.total
    }

    /// The order of two values as they are written.
    pub fn compare(&self, one: &[u8], other: &[u8]) -> Ordering {
        fn word(bytes: &[u8]) -> u64 {
            let bytes = bytes.iter().rev();
            bytes.fold(0, |all, byte| all << 8 | u64::from(*byte))
        }
        fn signed(bytes: &[u8]) -> i64 {
            match bytes.len() {
                4 => i64::from(word(bytes) as i32),
                _ => word(bytes) as i64,
            }
        }
        match self.way {
            Way::Signed => signed(one).cmp(&signed(other)),
            Way::Unsigned => word(one).cmp(&word(other)),
            Way::Float if one.len() == 4 => {
                let float = |bytes| f32::from_bits(word(bytes) as u32);
                float(one).total_cmp(&float(other))
            }
            Way::Float => {
                let float = |bytes| f64::from_bits(word(bytes));
                float(one).total_cmp(&float(other))
            }
            Way::Half => half(one).cmp(&half(other)),
            Way::Bytes => one.cmp(other),
            Way::Decimal => wholes(one, other),
            Way::Little => wholes(&reversed(one), &reversed(other)),
            Way::Days => days(one).cmp(&days(other)),
        }
    }

    /// What these values are between.
    pub fn known(&self, values: &Values, range: Range<usize>) -> Known {
        let of = |least: &[u8], most: &[u8]| {
            Some(Bounds {
                least: least.to_vec(),
                most: most.to_vec(),
            })
        };
        /// The least and the greatest, found over all at once.
        macro_rules! numbers {
            ($all:expr, $as:ty) => {{
                let all = &$all[range];
                let least = all.iter().map(|one| *one as $as).min();
                let most = all.iter().map(|one| *one as $as).max();
                let bounds = least.zip(most);
                Known {
                    bounds: bounds
                        .and_then(|(least, most)| of(&least.to_le_bytes(), &most.to_le_bytes())),
                    nans: None,
                }
            }};
        }
        macro_rules! floats {
            ($all:expr, $type:ident) => {{
                let all = &$all[range];
                let mut nans = 0;
                let (mut least, mut most) = ([$type::INFINITY; 8], [$type::NEG_INFINITY; 8]);
                let (eights, last) = all.as_chunks::<8>();
                let rest = std::array::from_fn(|at| *last.get(at).unwrap_or(&$type::NAN));
                for eight in eights.iter().chain([&rest]) {
                    for at in 0..8 {
                        let one = eight[at];
                        nans += usize::from(one.is_nan());
                        least[at] = if one < least[at] { one } else { least[at] };
                        most[at] = if one > most[at] { one } else { most[at] };
                    }
                }
                nans -= 8 - last.len();
                let least = least.into_iter().fold($type::INFINITY, $type::min);
                let most = most.into_iter().fold($type::NEG_INFINITY, $type::max);
                let bounds = match (nans < all.len(), self.total) {
                    // Which zero it is is not told by this order: both are in.
                    (true, false) => {
                        let least = if least == 0.0 { -0.0 } else { least };
                        let most = if most == 0.0 { 0.0 } else { most };
                        of(&least.to_le_bytes(), &most.to_le_bytes())
                    }
                    (false, false) => None,
                    (some, true) => {
                        let all = all.iter().filter(|one| !(some && one.is_nan()));
                        let least = all.clone().min_by(|one, other| one.total_cmp(other));
                        let most = all.max_by(|one, other| one.total_cmp(other));
                        let bounds = least.zip(most);
                        bounds
                            .and_then(|(least, most)| of(&least.to_le_bytes(), &most.to_le_bytes()))
                    }
                };
                Known {
                    bounds,
                    nans: Some(nans),
                }
            }};
        }
        let (ends, all) = match values {
            Values::Boolean(all) => return numbers!(all, u8),
            Values::Int32(all) if self.way == Way::Unsigned => return numbers!(all, u32),
            Values::Int32(all) => return numbers!(all, i32),
            Values::Int64(all) if self.way == Way::Unsigned => return numbers!(all, u64),
            Values::Int64(all) => return numbers!(all, i64),
            Values::Float(all) => return floats!(all, f32),
            Values::Double(all) => return floats!(all, f64),
            Values::Int96(all) => return self.slices(all[range].iter().map(|one| &one[..])),
            Values::Bytes { ends, all } => (ends, &all[..]),
            Values::Text { ends, all } => (ends, all.as_bytes()),
        };
        let mut from = start(ends, range.start);
        self.slices(ends[range].iter().map(|end| {
            let one = &all[from..*end];
            from = *end;
            one
        }))
    }

    fn slices<'v>(&self, values: impl Iterator<Item = &'v [u8]>) -> Known {
        let (mut nans, mut nan) = (0, None);
        let mut bounds: Option<(&[u8], &[u8])> = None;
        let wider = |bounds: Option<(&'v [u8], &'v [u8])>, one: &'v [u8]| match bounds {
            None => (one, one),
            Some((least, _)) if self.compare(one, least).is_lt() => (one, bounds.expect("both").1),
            Some((least, most)) if self.compare(one, most).is_gt() => (least, one),
            Some(bounds) => bounds,
        };
        for one in values {
            if self.way == Way::Half && half_nan(one) {
                nans += 1;
                nan = Some(wider(nan, one));
                continue;
            }
            bounds = Some(wider(bounds, one));
        }
        let bounds = bounds.or(nan.filter(|_| self.total));
        let mut bounds = bounds.map(|(least, most)| Bounds {
            least: least.to_vec(),
            most: most.to_vec(),
        });
        if self.way != Way::Half {
            return Known { bounds, nans: None };
        }
        if let Some(bounds) = bounds.as_mut().filter(|_| !self.total) {
            if half(&bounds.least) == 0 {
                bounds.least = vec![0, 0x80];
            }
            if half(&bounds.most) == -1 {
                bounds.most = vec![0, 0];
            }
        }
        Known {
            bounds,
            nans: Some(nans),
        }
    }

    /// What both are between.
    pub fn both(&self, one: Known, other: &Known) -> Known {
        let nans = one.nans.zip(other.nans).map(|(one, other)| one + other);
        // With numbers on one side, what is no number is out of the bounds.
        let is_nan = |bounds: &Bounds| match (self.way, bounds.least.len()) {
            (Way::Half, _) => half_nan(&bounds.least),
            (Way::Float, 4) => {
                f32::from_le_bytes(*bounds.least.first_chunk().expect("four")).is_nan()
            }
            (Way::Float, _) => {
                f64::from_le_bytes(*bounds.least.first_chunk().expect("eight")).is_nan()
            }
            _ => false,
        };
        let bounds = match (one.bounds, &other.bounds) {
            (None, other) => other.clone(),
            (one, None) => one,
            (Some(one), Some(other)) if is_nan(&one) && !is_nan(other) => Some(other.clone()),
            (Some(one), Some(other)) if is_nan(other) && !is_nan(&one) => Some(one),
            (Some(mut one), Some(other)) => {
                if self.compare(&other.least, &one.least).is_lt() {
                    one.least.clone_from(&other.least);
                }
                if self.compare(&other.most, &one.most).is_gt() {
                    one.most.clone_from(&other.most);
                }
                Some(one)
            }
        };
        Known { bounds, nans }
    }

    /// The bounds as they are written, and whether each is a value that is
    /// there: a long one is cut. None when one is too long and cannot be.
    pub fn cut(&self, bounds: &Bounds) -> Option<(Bounds, [bool; 2])> {
        let whole = |one: &[u8]| one.len() <= MOST_BOUND;
        let long = |one: &[u8]| self.cut.is_some() && one.len() > CUT;
        let text = self.cut == Some(true);
        let mut cut = bounds.clone();
        if long(&cut.least) {
            cut.least.truncate(kept(&cut.least, text));
        }
        if long(&cut.most)
            && let Some(above) = above(&cut.most, text)
        {
            cut.most = above;
        }
        let exact = [cut.least == bounds.least, cut.most == bounds.most];
        (whole(&cut.least) && whole(&cut.most)).then_some((cut, exact))
    }
}

/// How much of a long value its start is: whole characters, if it is text.
fn kept(bytes: &[u8], text: bool) -> usize {
    let inside = |at: &usize| text && bytes[*at] & 0xc0 == 0x80;
    (0..=CUT).rev().find(|at| !inside(at)).unwrap_or(0)
}

/// Something short that is above every value which starts as this one does.
/// None when it only has the greatest bytes, or characters, that there are.
fn above(bytes: &[u8], text: bool) -> Option<Vec<u8>> {
    let start = &bytes[..kept(bytes, text)];
    if !text {
        let last = start.iter().rposition(|byte| *byte < 0xff)?;
        let mut above = start[..=last].to_vec();
        above[last] += 1;
        return Some(above);
    }
    let mut left = str::from_utf8(start).ok()?;
    while let Some(last) = left.chars().next_back() {
        left = &left[..left.len() - last.len_utf8()];
        // What follows the last one before those that are no character.
        let next = match last {
            '\u{d7ff}' => Some('\u{e000}'),
            last => char::from_u32(last as u32 + 1),
        };
        if let Some(next) = next {
            return Some(format!("{left}{next}").into_bytes());
        }
    }
    None
}

/// What is known of values and `nulls` places without one, as the format
/// writes it. `named` says whether the file says the order of its columns,
/// without which the bounds mean nothing, and `old` whether the fields that
/// these replaced are written too.
pub fn statistics(
    order: Option<&Order>,
    known: &Known,
    nulls: usize,
    named: bool,
    old: bool,
) -> Struct {
    let mut all = Struct::default().with_long(3, nulls as i64);
    let bounds = order.zip(known.bounds.as_ref());
    if let Some((order, bounds)) = bounds {
        if old && order.is_signed() {
            all = all.with_bytes(1, &bounds.most[..]);
            all = all.with_bytes(2, &bounds.least[..]);
        }
        if let Some((bounds, [least, most])) = order.cut(bounds).filter(|_| named) {
            all = all.with_bytes(5, bounds.most).with_bytes(6, bounds.least);
            all = all.with_flag(7, most).with_flag(8, least);
        }
    }
    match known.nans {
        Some(nans) => all.with_long(9, nans as i64),
        None => all,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn order(physical: i64, logical: Option<(i64, bool)>, converted: Option<i64>) -> Order {
        let said = Annotation {
            logical,
            converted,
            limit: None,
        };
        Order::of(physical, said, 2, Some(1)).unwrap()
    }

    /// What all of them are between, found at once or from two parts.
    fn known(order: &Order, values: &Values) -> Known {
        let count = values.len();
        let all = order.known(values, 0..count);
        for middle in 0..=count {
            let [one, other] = [0..middle, middle..count].map(|part| order.known(values, part));
            assert_eq!(order.both(one, &other), all, "{values:?} at {middle}");
        }
        all
    }

    #[test]
    fn bounds_are_those_of_the_order_of_the_type() {
        let bytes = |all: &[&[u8]]| Values::bytes(all);
        let decimal = Some((5, false));
        let cases: [(Order, Values, &[u8], &[u8]); 13] = [
            (
                order(0, None, None),
                Values::Boolean(vec![true, false]),
                &[0],
                &[1],
            ),
            (
                order(1, None, Some(15)),
                Values::Int32(vec![1, -1]),
                &[0xff; 4],
                &[1, 0, 0, 0],
            ),
            (
                order(1, Some((10, false)), None),
                Values::Int32(vec![1, -1]),
                &[1, 0, 0, 0],
                &[0xff; 4],
            ),
            (
                order(2, None, Some(14)),
                Values::Int64(vec![1, -1]),
                &[1, 0, 0, 0, 0, 0, 0, 0],
                &[0xff; 8],
            ),
            // The logical type is what holds.
            (
                order(2, Some((10, true)), Some(14)),
                Values::Int64(vec![1, -1]),
                &[0xff; 8],
                &[1, 0, 0, 0, 0, 0, 0, 0],
            ),
            (
                order(6, None, None),
                bytes(&[b"b", b"", b"\xff", b"a"]),
                b"",
                b"\xff",
            ),
            // -2 and -256 on one byte and on two, 1 on three.
            (
                order(6, decimal, None),
                bytes(&[b"\xfe", b"\x00\x00\x01", b"\xff\x00"]),
                b"\xff\x00",
                b"\x00\x00\x01",
            ),
            (
                order(7, None, Some(5)),
                bytes(&[b"\x01\x00", b"\xff\x00"]),
                b"\xff\x00",
                b"\x01\x00",
            ),
            (
                order(7, None, None),
                bytes(&[b"\x01\x00", b"\xff\x00"]),
                b"\x01\x00",
                b"\xff\x00",
            ),
            // 1.0, -2.0 and what is no number.
            (
                order(7, Some((15, false)), None),
                bytes(&[b"\x00\x7e", b"\x00\x3c", b"\x00\xc0"]),
                b"\x00\xc0",
                b"\x00\x3c",
            ),
            // Zeros are both between bounds that are one.
            (
                order(7, Some((15, false)), None),
                bytes(&[b"\x00\x00"]),
                b"\x00\x80",
                b"\x00\x00",
            ),
            (
                order(5, None, None),
                Values::Double(vec![f64::NAN, 0.0]),
                &(-0f64).to_le_bytes(),
                &0f64.to_le_bytes(),
            ),
            (
                order(4, None, None),
                Values::Float((0..99).map(|at| ((at * 7) % 99) as f32 - 9.0).collect()),
                &(-9f32).to_le_bytes(),
                &89f32.to_le_bytes(),
            ),
        ];
        for (order, values, least, most) in cases {
            let bounds = known(&order, &values).bounds.unwrap();
            assert_eq!(
                (&bounds.least[..], &bounds.most[..]),
                (least, most),
                "{values:?}"
            );
        }
    }

    #[test]
    fn what_is_no_number_is_in_the_total_order_alone() {
        let of = |physical, named| Order::of(physical, Annotation::default(), 2, Some(named));
        let (usual, total) = (of(5, 1).unwrap(), of(5, 2).unwrap());
        let [least, nan] = [-f64::NAN, f64::NAN].map(|one| one.to_le_bytes().to_vec());
        let nans = Values::Double(vec![f64::NAN, -f64::NAN]);
        let none = Known {
            bounds: None,
            nans: Some(2),
        };
        assert_eq!(known(&usual, &nans), none);
        let both = Bounds { least, most: nan };
        assert_eq!(known(&total, &nans).bounds, Some(both));
        // Those that are numbers are the bounds of both.
        let some = Values::Double(vec![f64::NAN, 0.0, -0.0, 3.0]);
        let bounds = |least: f64| {
            let [least, most] = [least, 3.0].map(|one| one.to_le_bytes().to_vec());
            Some(Bounds { least, most })
        };
        assert_eq!(known(&total, &some).bounds, bounds(-0.0));
        assert_eq!(known(&usual, &some).nans, Some(1));
        let above = Values::Double(vec![0.0, 3.0]);
        assert_eq!(known(&total, &above).bounds, bounds(0.0));
        assert_eq!(known(&usual, &above).bounds, bounds(-0.0));
        let half = Annotation {
            logical: Some((15, false)),
            ..Annotation::default()
        };
        let half = Order::of(7, half, 2, Some(2)).unwrap();
        let nans = Values::bytes([b"\x00\x7e", b"\x00\xfe"]);
        let bounds = known(&half, &nans).bounds.unwrap();
        assert_eq!(
            (&bounds.least[..], &bounds.most[..]),
            (&b"\x00\xfe"[..], &b"\x00\x7e"[..])
        );
        // Dates of 96 bits have one that has to be named: the days are last.
        assert_eq!(of(3, 1), None);
        let days = |time: u8, day| [time, 0, 0, 0, 0, 0, 0, 0, day, 0, 0, 0];
        let dates = Values::Int96(vec![days(9, 1), days(1, 2)]);
        let bounds = known(&of(3, 3).unwrap(), &dates).bounds.unwrap();
        assert_eq!(
            (bounds.least, bounds.most),
            (days(9, 1).into(), days(1, 2).into())
        );
        // An order that nothing here knows, and types that have none.
        assert_eq!(of(1, 7), None);
        for (logical, converted) in [(Some((11, false)), None), (None, Some(21))] {
            let said = Annotation {
                logical,
                converted,
                limit: None,
            };
            assert_eq!(Order::of(7, said, 12, Some(1)), None);
        }
    }

    #[test]
    fn long_bounds_are_cut_where_that_is_still_one() {
        let text = order(6, Some((1, false)), None);
        let bytes = order(6, None, None);
        let decimal = order(6, Some((5, false)), None);
        let cut = |order: &Order, one: &[u8]| {
            let bounds = Bounds {
                least: one.to_vec(),
                most: one.to_vec(),
            };
            order
                .cut(&bounds)
                .map(|(cut, exact)| (cut.least, cut.most, exact))
        };
        let a = |count: usize| vec![b'a'; count];
        let with = |last: &[u8]| [&a(63), last].concat();
        let both = Some((a(64), a(64), [true; 2]));
        assert_eq!(cut(&text, &a(64)), both);
        assert_eq!(cut(&text, &a(65)), Some((a(64), with(b"b"), [false; 2])));
        // A character is whole, and the next one is a character.
        let long = with("\u{e9}".as_bytes());
        assert_eq!(cut(&text, &long).unwrap().0, a(63));
        assert_eq!(cut(&bytes, &long).unwrap().0, with(b"\xc3"));
        let long = with(b"\x7fz");
        assert_eq!(cut(&text, &long).unwrap().1, with("\u{80}".as_bytes()));
        assert_eq!(cut(&bytes, &long).unwrap().1, with(b"\x80"));
        let long = with(b"\xffz");
        assert_eq!(cut(&bytes, &long).unwrap().1, [&a(62)[..], b"b"].concat());
        let all = vec![0xff; 70];
        assert_eq!(
            cut(&bytes, &all),
            Some((all[..64].into(), all.clone(), [false, true]))
        );
        let last = "\u{10ffff}".repeat(20);
        let last = last.as_bytes();
        assert_eq!(
            cut(&text, last),
            Some((last[..64].into(), last.into(), [false, true]))
        );
        // Numbers cannot be cut, and are left out past a size.
        assert_eq!(cut(&decimal, &all).unwrap().2, [true; 2]);
        assert_eq!(cut(&decimal, &a(MOST_BOUND + 1)), None);
    }

    #[test]
    fn the_fields_of_before_have_the_bounds_of_what_has_a_sign() {
        let of = |order: &Order, values, named, old| {
            let known = order.known(&values, 0..values.len());
            let said = statistics(Some(order), &known, 2, named, old);
            (1..10).filter(|id| said.has(*id)).collect::<Vec<i64>>()
        };
        let (signed, unsigned) = (order(1, None, None), order(1, None, Some(13)));
        let one = || Values::Int32(vec![1]);
        assert_eq!(of(&signed, one(), true, false), [3, 5, 6, 7, 8]);
        assert_eq!(of(&signed, one(), true, true), [1, 2, 3, 5, 6, 7, 8]);
        assert_eq!(of(&unsigned, one(), true, true), [3, 5, 6, 7, 8]);
        // Without an order, the new ones say nothing.
        assert_eq!(of(&signed, one(), false, true), [1, 2, 3]);
        assert_eq!(of(&signed, Values::Int32(vec![]), true, true), [3]);
        let nan = Values::Double(vec![f64::NAN]);
        assert_eq!(of(&order(5, None, None), nan, true, true), [3, 9]);
    }
}
