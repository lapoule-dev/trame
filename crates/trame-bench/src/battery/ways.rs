//! How an earlier number says a size or a count: `a * n + b`.

use trame_core::prim::Prim;

use super::piece::Draw;
use super::rng::Rng;
use super::say::prim_of;
use super::values::most;

/// A number, and what is made of it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Way {
    pub prim: Prim,
    pub a: u64,
    pub b: i64,
}

/// The types of a number that says a size or a count.
const WIDE: [&str; 4] = ["u2le", "u2be", "u4le", "u4be"];

impl Way {
    /// The number itself, of two bytes or of four.
    pub fn itself(rng: &mut Rng) -> Way {
        Way {
            prim: prim_of(rng.pick(&WIDE)),
            a: 1,
            b: 0,
        }
    }

    /// A way that says every size from some one on: the number itself, or
    /// the number less what it counts besides, as its own bytes.
    pub fn every(rng: &mut Rng) -> Way {
        let prim = prim_of(rng.pick(&WIDE));
        let besides = [0, 0, 0, prim.size() as i64, 1, 2, 4, 8];
        Way {
            prim,
            a: 1,
            b: -rng.pick(&besides),
        }
    }

    /// Any way: one byte too, and sizes that are multiples.
    pub fn any(rng: &mut Rng) -> Way {
        if rng.one_in(2) {
            return Way::every(rng);
        }
        let prims = ["u1", "u1", "u2le", "u2be", "u4le", "u4be"];
        let (a, b) = *rng.pick(&[(1, 0), (1, 1), (2, 0), (4, 0), (2, 2), (1, 3), (8, 0)]);
        Way {
            prim: prim_of(rng.pick(&prims)),
            a,
            b,
        }
    }

    /// The expression of what the number named `id` says.
    pub fn expr(&self, id: &str) -> String {
        let scaled = match self.a {
            1 => id.to_string(),
            a => format!("{id} * {a}"),
        };
        match self.b {
            0 => scaled,
            b if b > 0 => format!("{scaled} + {b}"),
            b => format!("{scaled} - {}", -b),
        }
    }

    /// What the number says when it is `n`.
    fn says(&self, n: u64) -> i128 {
        i128::from(self.a) * i128::from(n) + i128::from(self.b)
    }

    /// The least that it can say, which is not below zero.
    pub fn least(&self) -> usize {
        let b = i128::from(self.b);
        let a = i128::from(self.a);
        // The least `n` that gives no less than zero.
        let n = if b < 0 { (-b + a - 1) / a } else { 0 };
        self.says(n as u64) as usize
    }

    /// The most that it can say.
    pub fn most(&self) -> usize {
        let n = most(self.prim).min(i128::from(u32::MAX)) as u64;
        self.says(n).clamp(0, 1 << 30) as usize
    }

    /// Something that it can say for this file, `most` at most when it can
    /// say that little.
    pub fn some(&self, draw: &mut Draw<'_>, most: usize) -> usize {
        let least = self.least();
        let most = most.min(self.most()).max(least);
        let steps = (most - least) / self.a as usize;
        least + self.a as usize * draw.some(0, steps)
    }

    /// Whether it can say this.
    pub fn can_say(&self, what: usize) -> bool {
        let least = self.least();
        what >= least && what <= self.most() && (what - least).is_multiple_of(self.a as usize)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn way(prim: &str, a: u64, b: i64) -> Way {
        Way {
            prim: prim_of(prim),
            a,
            b,
        }
    }

    #[test]
    fn a_way_is_written_as_an_expression() {
        assert_eq!(way("u1", 1, 0).expr("n"), "n");
        assert_eq!(way("u1", 4, 0).expr("n"), "n * 4");
        assert_eq!(way("u1", 1, 3).expr("n"), "n + 3");
        assert_eq!(way("u1", 1, -2).expr("n"), "n - 2");
        assert_eq!(way("u1", 2, 2).expr("len"), "len * 2 + 2");
    }

    #[test]
    fn what_a_way_says_is_between_its_least_and_its_most() {
        assert_eq!((way("u1", 1, 0).least(), way("u1", 1, 0).most()), (0, 255));
        assert_eq!((way("u1", 2, 2).least(), way("u1", 2, 2).most()), (2, 512));
        // With `n - 2`, 2 is the least number and says nothing.
        assert_eq!(
            (way("u1", 1, -2).least(), way("u1", 1, -2).most()),
            (0, 253)
        );
        // With `n * 4 - 2`, 1 is the least number and says 2.
        assert_eq!(way("u1", 4, -2).least(), 2);
        assert!(way("u1", 4, -2).can_say(6) && !way("u1", 4, -2).can_say(4));
        assert!(!way("u1", 1, 0).can_say(256));
    }

    #[test]
    fn what_is_drawn_for_a_way_is_something_that_it_says() {
        let mut rng = Rng::new(4);
        for _ in 0..200 {
            let way = Way::any(&mut rng);
            let mut draw = Draw {
                scale: rng.below(8) as u32,
                rng: &mut rng,
                rare: false,
            };
            let size = way.some(&mut draw, 300);
            assert!(way.can_say(size), "{way:?} {size}");
            assert!(size <= 300.max(way.least()), "{way:?} {size}");
        }
    }
}
