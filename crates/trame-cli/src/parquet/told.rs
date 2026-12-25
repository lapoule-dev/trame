//! What is said of a file that is written, beside its bytes: what was asked
//! for and is not in it, and what was chosen where nothing said more.

use std::collections::HashMap;

/// Lines in the order in which they were first told, each with the row groups
/// that it is about.
#[derive(Default)]
pub struct Told {
    lines: Vec<(String, Vec<usize>)>,
    /// Where each line is: a file may have many of them in many row groups.
    places: HashMap<String, usize>,
}

impl Told {
    pub fn tell(&mut self, group: Option<usize>, what: impl Into<String>) {
        let what = what.into();
        let at = *self.places.entry(what).or_insert_with_key(|what| {
            self.lines.push((what.clone(), Vec::new()));
            self.lines.len() - 1
        });
        let groups = &mut self.lines[at].1;
        if let Some(group) = group
            && let Err(at) = groups.binary_search(&group)
        {
            groups.insert(at, group);
        }
    }

    pub fn lines(self) -> Vec<String> {
        let line = |(what, groups): (String, Vec<usize>)| match groups[..] {
            [] => what,
            [group] => format!("row group {group}: {what}"),
            [group, _] => format!("row group {group} and another one: {what}"),
            [group, ..] => format!("row group {group} and {} others: {what}", groups.len() - 1),
        };
        self.lines.into_iter().map(line).collect()
    }
}
