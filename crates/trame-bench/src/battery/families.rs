//! The families: one for each construct that makes a format hard to find.
//!
//! A family draws a piece ([`super::piece`]) at a level: at 1 its construct
//! almost alone, at 2 nested once or two of its constructs. Level 3 is made
//! by who builds the format ([`format`]), which puts pieces of other families
//! around it.

use super::format::Format;
use super::piece::{Bound, Names, Piece, joined};
use super::rng::{Rng, mix};

pub mod bits;
pub mod checked;
pub mod counted;
pub mod ended;
pub mod layered;
pub mod mixed;
pub mod optional;
pub mod ordered;
pub mod plain;
pub mod pointed;
pub mod processed;
pub mod ranged;
pub mod rows;
pub mod shared;
pub mod sized;
pub mod strings;
pub mod switched;
pub mod tagged;
pub mod text;

/// A family of formats.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Family {
    Plain,
    Bits,
    Strings,
    Sized,
    Counted,
    Rows,
    Ended,
    Tagged,
    Switched,
    Optional,
    Pointed,
    Checked,
    Ranged,
    Processed,
    Layered,
    Text,
    Shared,
    Ordered,
    Mixed,
}

impl Family {
    pub const ALL: [Family; 19] = [
        Family::Plain,
        Family::Bits,
        Family::Strings,
        Family::Sized,
        Family::Counted,
        Family::Rows,
        Family::Ended,
        Family::Tagged,
        Family::Switched,
        Family::Optional,
        Family::Pointed,
        Family::Checked,
        Family::Ranged,
        Family::Processed,
        Family::Layered,
        Family::Text,
        Family::Shared,
        Family::Ordered,
        Family::Mixed,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Family::Plain => "plain",
            Family::Bits => "bits",
            Family::Strings => "strings",
            Family::Sized => "sized",
            Family::Counted => "counted",
            Family::Rows => "rows",
            Family::Ended => "ended",
            Family::Tagged => "tagged",
            Family::Switched => "switched",
            Family::Optional => "optional",
            Family::Pointed => "pointed",
            Family::Checked => "checked",
            Family::Ranged => "ranged",
            Family::Processed => "processed",
            Family::Layered => "layered",
            Family::Text => "text",
            Family::Shared => "shared",
            Family::Ordered => "ordered",
            Family::Mixed => "mixed",
        }
    }

    pub fn named(name: &str) -> Option<Family> {
        Family::ALL.into_iter().find(|one| one.name() == name)
    }

    /// What it draws, in a few words.
    pub fn draws(self) -> &'static str {
        match self {
            Family::Plain => {
                "numbers of every width, sign and order, floats, constants at the start and the end"
            }
            Family::Bits => "bit fields of drawn widths, both bit orders",
            Family::Strings => {
                "texts of a fixed size with padding, ended by a byte, several encodings"
            }
            Family::Sized => "a part whose size an earlier number says, sized parts in one another",
            Family::Counted => "a list whose count an earlier number says",
            Family::Rows => "records of one fixed size to the end of the file",
            Family::Ended => "a list ended by an element, bytes ended by a terminator",
            Family::Tagged => "records of tag, length and body to the end or to a tag",
            Family::Switched => "a body chosen by an earlier field",
            Family::Optional => "a field there when a bit or a value says so",
            Family::Pointed => "a table of positions and what stands there, sizes with them",
            Family::Checked => "a checksum over a region, a length or a count held as a relation",
            Family::Ranged => "enums, numbers held in a range or a list",
            Family::Processed => "bytes under a process, with structure inside",
            Family::Layered => {
                "bytes under a layer, with structure inside, two layers in one another"
            }
            Family::Text => "lines, settings, JSON and YAML that hold records of one drawn schema",
            Family::Shared => "one type used at two places, a type with parameters, a composite",
            Family::Ordered => "a byte order chosen by a field",
            Family::Mixed => "binary that holds text and text that holds binary under a layer",
        }
    }

    /// Whether a piece of it can stand among pieces of other families: one
    /// that is a whole file by itself cannot.
    pub fn mixes(self) -> bool {
        !matches!(self, Family::Text | Family::Mixed)
    }
}

/// What a family is asked to draw a piece with.
pub struct Ask<'a> {
    pub rng: &'a mut Rng,
    pub names: &'a mut Names,
    /// 1 or 2.
    pub level: u8,
    /// Whether nothing follows the piece in its stream: it may then read to
    /// the end.
    pub last: bool,
}

/// A piece of a family.
pub fn piece(family: Family, ask: &mut Ask<'_>) -> Result<Piece, Bound> {
    match family {
        Family::Plain => plain::piece(ask),
        Family::Bits => bits::piece(ask),
        Family::Strings => strings::piece(ask),
        Family::Sized => sized::piece(ask),
        Family::Counted => counted::piece(ask),
        Family::Rows => rows::piece(ask),
        Family::Ended => ended::piece(ask),
        Family::Tagged => tagged::piece(ask),
        Family::Switched => switched::piece(ask),
        Family::Optional => optional::piece(ask),
        Family::Pointed => pointed::piece(ask),
        Family::Checked => checked::piece(ask),
        Family::Ranged => ranged::piece(ask),
        Family::Processed => processed::piece(ask),
        Family::Layered => layered::piece(ask),
        Family::Text => text::piece(ask),
        Family::Mixed => mixed::piece(ask),
        Family::Shared => shared::piece(ask),
        Family::Ordered => ordered::piece(ask),
    }
}

/// The name of a format: its family, its level and its seed.
pub fn name(family: Family, level: u8, seed: u64) -> String {
    format!("{}_{level}_{seed:x}", family.name())
}

/// The format of a family, a level and a seed: the same each time.
///
/// At levels 1 and 2 it is a few plain fields, the piece of the family, and
/// a few plain fields after it when it does not read to the end. At level 3
/// two pieces of other families stand with it, in an order that is drawn.
pub fn format(family: Family, level: u8, seed: u64) -> Result<Format, Bound> {
    if !(1..=3).contains(&level) {
        return Err(Bound::NoSuchLevel(level));
    }
    let mut rng = Rng::new(mix(seed, (family as u64) << 8 | u64::from(level)));
    let about = (family, level, seed);
    // A text is a whole file by itself, with no binary field around it.
    if family == Family::Text || (family == Family::Mixed && level > 1) {
        let name = name(family, level, seed);
        if family == Family::Text && level > 1 {
            let (truth, values, note) = text::known(&mut rng, &name);
            return Format::whole(name, about, truth, values, vec![note]);
        }
        let mut ask = Ask {
            rng: &mut rng,
            names: &mut Names::default(),
            level,
            last: true,
        };
        return Format::of(name, about, piece(family, &mut ask)?);
    }
    let mut order = vec![family];
    if level == 3 {
        let mut others: Vec<Family> = Family::ALL.into_iter().collect();
        others.retain(|one| *one != family && one.mixes() && *one != Family::Plain);
        rng.shuffle(&mut others);
        order.extend(others.into_iter().take(2));
        rng.shuffle(&mut order);
    }
    made(family, level, seed, &order, &mut rng)
}

/// The format that pieces of these families make, in this order, the first
/// family at its level and the others at 1.
pub fn made(
    family: Family,
    level: u8,
    seed: u64,
    order: &[Family],
    rng: &mut Rng,
) -> Result<Format, Bound> {
    let mut names = Names::default();
    let mut pieces = vec![plain::opening(rng, &mut names)];
    for (index, one) in order.iter().enumerate() {
        let last = index + 1 == order.len();
        let mut ask = Ask {
            rng,
            names: &mut names,
            level: if *one == family { level.min(2) } else { 1 },
            last,
        };
        pieces.push(piece(*one, &mut ask)?);
        if !last && rng.one_in(2) {
            pieces.push(plain::few(rng, &mut names, 1, 2));
        }
    }
    if pieces.last().is_some_and(|last| !last.to_end) && rng.one_in(2) {
        pieces.push(plain::closing(rng, &mut names));
    }
    let name = name(family, level, seed);
    Format::of(name, (family, level, seed), joined(pieces)?)
}
