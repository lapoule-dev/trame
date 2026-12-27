//! A battery of generated formats, each with its truth, and the measure of
//! a search on it (brief, section 9).
//!
//! - [`rng`]: the numbers that all of it is drawn from, by a seed;
//! - [`say`], [`values`], [`ways`]: what descriptions and values are made
//!   with;
//! - [`piece`]: some fields of a structure with what draws their values;
//! - [`families`]: a piece for each construct that makes a format hard to
//!   find;
//! - [`format`]: a format, its truth and its files;
//! - [`labels`]: what is known of each byte of a file;
//! - [`wrong`]: files that are almost of a format;
//! - [`none`]: files that are of no format;
//! - [`table`]: the formats of the battery;
//! - [`written`]: a battery written to a directory;
//! - [`measure`]: what is measured of a description against the truth;
//! - [`figures`]: the figures that the scorer gives of a description;
//! - [`run`]: the search run on a battery that was written, and measured;
//! - [`near`]: descriptions that are one change away from a truth;
//! - [`told`]: how the files of a format tell a description from its truth;
//! - [`neighbours`]: the truths of a battery against their neighbours;
//! - [`chance`]: the evidence of descriptions on bytes that chance made.
//!
//! No format of the battery is an existing one. The two syntaxes of text
//! that the model knows as descriptions are the truth of the formats of
//! text that hold records in them ([`families::text`]).

pub mod chance;
pub mod families;
pub mod figures;
pub mod format;
pub mod labels;
pub mod measure;
pub mod near;
pub mod neighbours;
pub mod none;
pub mod piece;
pub mod rng;
pub mod run;
pub mod say;
pub mod table;
pub mod told;
pub mod values;
pub mod ways;
pub mod written;
pub mod wrong;
