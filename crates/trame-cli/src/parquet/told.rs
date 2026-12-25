//! What is said of a file that is written, beside its bytes: what was asked
//! for and is not in it, and what was chosen where nothing said more.

/// Lines, each with the row groups that it is about, which come in their
/// order.
#[derive(Default)]
pub struct Told(Vec<(String, Vec<usize>)>);

impl Told {
    pub fn tell(&mut self, group: Option<usize>, what: impl Into<String>) {
        let what = what.into();
        match self.0.iter_mut().find(|line| line.0 == what) {
            Some((_, groups)) => {
                let new = group.filter(|group| !groups.contains(group));
                groups.extend(new);
            }
            None => self.0.push((what, group.into_iter().collect())),
        }
    }

    pub fn lines(self) -> Vec<String> {
        let line = |(what, groups): (String, Vec<usize>)| match groups[..] {
            [] => what,
            [group] => format!("row group {group}: {what}"),
            [group, _] => format!("row group {group} and another one: {what}"),
            [group, ..] => format!("row group {group} and {} others: {what}", groups.len() - 1),
        };
        self.0.into_iter().map(line).collect()
    }
}
