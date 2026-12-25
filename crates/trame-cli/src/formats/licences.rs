//! The licences of the formats of a pack, and what their descriptions say of
//! a copyright: what has to go with a program that carries them.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use serde::{Deserialize, Serialize};
use spdx::{Expression, LicenseItem};

use super::make::Source;

/// What goes with the formats of a pack.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Licences {
    /// Each licence once, in the order of their names.
    pub licences: Vec<Licence>,
    /// Each notice once, in the order of the formats.
    pub notices: Vec<Notice>,
}

/// A licence, or an exception to one, of the list of SPDX.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Licence {
    pub name: String,
    pub text: String,
    /// The formats that are under it, whole or in part.
    pub formats: Vec<String>,
}

/// What a description says of a copyright, as it says it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Notice {
    pub text: String,
    /// The formats that are made of that description.
    pub formats: Vec<String>,
}

/// The names and the texts of the licences that an expression of SPDX names.
/// Nothing when it is no such expression, or names one that is not in the
/// list.
pub(super) fn texts(stated: &str) -> Option<BTreeMap<&'static str, &'static str>> {
    let mut found = BTreeMap::new();
    for one in Expression::parse(stated).ok()?.requirements() {
        let LicenseItem::Spdx { id, .. } = one.req.license else {
            return None;
        };
        found.insert(id.name, id.text());
        if let Some(addition) = &one.req.addition {
            let id = addition.id()?;
            found.insert(id.name, id.text());
        }
    }
    Some(found)
}

impl Licences {
    /// What goes with these formats. The licence of each is one whose texts
    /// are known: the others are not told.
    pub(super) fn of<'a>(formats: impl Iterator<Item = &'a Source>) -> Licences {
        let mut licences: BTreeMap<&str, (&str, BTreeSet<&str>)> = BTreeMap::new();
        let mut notices: Vec<Notice> = Vec::new();
        for of in formats {
            for (name, text) in texts(&of.licence).into_iter().flatten() {
                let under = licences.entry(name).or_insert((text, BTreeSet::new()));
                under.1.insert(&of.name);
            }
            for text in &of.notices {
                match notices.iter_mut().find(|one| one.text == *text) {
                    Some(known) => known.formats.push(of.name.clone()),
                    None => notices.push(Notice {
                        text: text.clone(),
                        formats: vec![of.name.clone()],
                    }),
                }
            }
        }
        let licence = |(name, (text, formats)): (&str, (&str, BTreeSet<&str>))| Licence {
            name: name.into(),
            text: text.into(),
            formats: formats.into_iter().map(String::from).collect(),
        };
        Licences {
            licences: licences.into_iter().map(licence).collect(),
            notices,
        }
    }
}

/// The notices, then the licences, each after the formats it is of.
impl fmt::Display for Licences {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for of in &self.notices {
            let formats = of.formats.join(", ");
            write!(f, "=== {formats}\n\n{}\n\n", of.text.trim_end())?;
        }
        for of in &self.licences {
            let formats = of.formats.join(", ");
            let text = of.text.trim_end();
            write!(f, "=== {}: {formats}\n\n{text}\n\n", of.name)?;
        }
        Ok(())
    }
}
