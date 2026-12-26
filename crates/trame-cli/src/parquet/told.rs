//! What is said of a file that is written, beside its bytes: what was asked
//! for and is not in it, and what was chosen where nothing said more.

/// Lines, each with the first row group that it is about and how many there
/// are like it.
#[derive(Default)]
pub struct Told(Vec<(String, Option<usize>, usize)>);

impl Told {
    pub fn tell(&mut self, group: Option<usize>, what: impl Into<String>) {
        let what = what.into();
        match self.0.iter_mut().find(|line| line.0 == what) {
            Some(line) => line.2 += 1,
            None => self.0.push((what, group, 1)),
        }
    }

    pub fn lines(self) -> Vec<String> {
        let line = |(what, group, count): (String, Option<usize>, usize)| match (group, count) {
            (None, _) => what,
            (Some(group), 1) => format!("row group {group}: {what}"),
            (Some(group), 2) => format!("row group {group} and another one: {what}"),
            (Some(group), count) => format!("row group {group} and {} others: {what}", count - 1),
        };
        self.0.into_iter().map(line).collect()
    }
}
