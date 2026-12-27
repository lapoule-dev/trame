//! The formats of a battery: a table of family, level and seed.
//!
//! The battery that a search is worked on is a table written here. The
//! sealed one is drawn from a seed of its own when it is asked for by name,
//! and nothing here says what it holds.

use super::families::{self, Family};
use super::format::Format;
use super::piece::Bound;
use super::rng::Rng;

/// A battery of formats.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Battery {
    /// The one that a search is worked on.
    Development,
    /// The one that is kept apart, to measure what was not looked at.
    Sealed,
}

impl Battery {
    pub fn name(self) -> &'static str {
        match self {
            Battery::Development => "development",
            Battery::Sealed => "sealed",
        }
    }

    pub fn named(name: &str) -> Option<Battery> {
        [Battery::Development, Battery::Sealed]
            .into_iter()
            .find(|battery| battery.name() == name)
    }

    /// The seed that all of a battery is drawn from but its table.
    pub fn seed(self) -> u64 {
        match self {
            Battery::Development => 0x0dec_0de0_0000_0001,
            Battery::Sealed => 0x5ea1_ed00_0000_0002,
        }
    }

    /// Its formats.
    pub fn entries(self) -> Vec<Entry> {
        match self {
            Battery::Development => DEVELOPMENT.to_vec(),
            Battery::Sealed => sealed(Battery::Sealed.seed()),
        }
    }
}

/// How many formats of the sealed battery are of one family, and how many
/// mix three.
pub const SEALED: (usize, usize) = (10, 10);

/// The formats of the sealed battery: some of one family each at a level of
/// the first two, of families that differ, then some that mix three
/// families, each with a seed that no format of the development battery
/// has.
fn sealed(seed: u64) -> Vec<Entry> {
    let mut rng = Rng::new(seed);
    let mut families = Family::ALL.to_vec();
    rng.shuffle(&mut families);
    let mut entries = Vec::new();
    for (index, family) in families.into_iter().take(SEALED.0).enumerate() {
        let level = 1 + rng.below(2) as u8;
        let seed = 0x1_0000 + 0x100 * index as u64 + rng.below(0x100);
        entries.push(entry(family, level, seed));
    }
    let mixing: Vec<Family> = Family::ALL
        .into_iter()
        .filter(|family| family.mixes() && *family != Family::Plain)
        .collect();
    for index in 0..SEALED.1 {
        let family = *rng.pick(&mixing);
        let seed = 0x2_0000 + 0x100 * index as u64 + rng.below(0x100);
        entries.push(entry(family, 3, seed));
    }
    entries
}

/// One line of a battery.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Entry {
    pub family: Family,
    pub level: u8,
    pub seed: u64,
}

impl Entry {
    pub fn name(&self) -> String {
        families::name(self.family, self.level, self.seed)
    }

    pub fn format(&self) -> Result<Format, Bound> {
        families::format(self.family, self.level, self.seed)
    }
}

const fn entry(family: Family, level: u8, seed: u64) -> Entry {
    Entry {
        family,
        level,
        seed,
    }
}

/// The battery that a search is worked on.
pub const DEVELOPMENT: &[Entry] = &[
    entry(Family::Plain, 1, 0x101),
    entry(Family::Plain, 2, 0x102),
    entry(Family::Bits, 1, 0x111),
    entry(Family::Bits, 2, 0x112),
    entry(Family::Strings, 1, 0x121),
    entry(Family::Strings, 2, 0x122),
    entry(Family::Sized, 1, 0x131),
    entry(Family::Sized, 2, 0x132),
    entry(Family::Sized, 3, 0x133),
    entry(Family::Counted, 1, 0x141),
    entry(Family::Counted, 2, 0x142),
    entry(Family::Counted, 3, 0x143),
    entry(Family::Rows, 1, 0x151),
    entry(Family::Rows, 2, 0x152),
    entry(Family::Rows, 3, 0x153),
    entry(Family::Ended, 1, 0x161),
    entry(Family::Ended, 2, 0x162),
    entry(Family::Ended, 3, 0x163),
    entry(Family::Tagged, 1, 0x171),
    entry(Family::Tagged, 2, 0x172),
    entry(Family::Tagged, 3, 0x173),
    entry(Family::Switched, 1, 0x181),
    entry(Family::Switched, 2, 0x182),
    entry(Family::Switched, 3, 0x183),
    entry(Family::Optional, 1, 0x191),
    entry(Family::Optional, 2, 0x192),
    entry(Family::Optional, 3, 0x193),
    entry(Family::Pointed, 1, 0x1a1),
    entry(Family::Pointed, 2, 0x1a2),
    entry(Family::Pointed, 3, 0x1a3),
    entry(Family::Checked, 1, 0x1b1),
    entry(Family::Checked, 2, 0x1b2),
    entry(Family::Checked, 3, 0x1b3),
    entry(Family::Ranged, 1, 0x1c1),
    entry(Family::Ranged, 2, 0x1c2),
    entry(Family::Processed, 1, 0x1d1),
    entry(Family::Processed, 2, 0x1d2),
    entry(Family::Processed, 3, 0x1d3),
    entry(Family::Layered, 1, 0x1e1),
    entry(Family::Layered, 2, 0x1e2),
    entry(Family::Layered, 3, 0x1e3),
    entry(Family::Text, 1, 0x1f1),
    entry(Family::Text, 2, 0x1f2),
    entry(Family::Text, 2, 0x1f3),
    entry(Family::Shared, 1, 0x201),
    entry(Family::Shared, 2, 0x202),
    entry(Family::Ordered, 1, 0x211),
    entry(Family::Ordered, 2, 0x212),
    entry(Family::Mixed, 1, 0x221),
    entry(Family::Mixed, 2, 0x222),
];
