//! The numbers that everything of a battery is drawn from.
//!
//! One generator of a fixed seed (SplitMix64), and nothing else: no clock, no
//! address, no order of a map. All that is drawn is whole numbers, so that
//! the same seed gives the same bytes on any machine.

/// A generator of a fixed seed: the same numbers every time.
#[derive(Clone, Debug)]
pub struct Rng(u64);

/// Two numbers made one, for the seed of what is drawn apart: a file of a
/// format, a format of a battery.
pub fn mix(seed: u64, with: u64) -> u64 {
    let mut rng = Rng(seed ^ with.wrapping_mul(0xd6e8_feb8_6659_fd93));
    rng.next() ^ with.rotate_left(32)
}

impl Rng {
    pub fn new(seed: u64) -> Rng {
        Rng(seed)
    }

    #[allow(clippy::should_implement_trait)]
    pub fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mixed = (self.0 ^ (self.0 >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        let mixed = (mixed ^ (mixed >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        mixed ^ (mixed >> 31)
    }

    /// A number below this one; 0 when it is 0.
    pub fn below(&mut self, bound: u64) -> u64 {
        ((u128::from(self.next()) * u128::from(bound)) >> 64) as u64
    }

    /// A number from one to another, both included.
    pub fn between(&mut self, least: i128, most: i128) -> i128 {
        let span = most.saturating_sub(least).max(0) as u128;
        match span.checked_add(1).and_then(|all| u64::try_from(all).ok()) {
            Some(all) => least + i128::from(self.below(all)),
            // More than a word has: any word.
            None => least.wrapping_add(i128::from(self.next())),
        }
    }

    /// A count from one to another, both included.
    pub fn count(&mut self, least: usize, most: usize) -> usize {
        least + self.below((most.saturating_sub(least) + 1) as u64) as usize
    }

    /// Whether what happens once in so many times does.
    pub fn one_in(&mut self, times: u64) -> bool {
        self.below(times) == 0
    }

    /// One of several. The list is not empty.
    pub fn pick<'a, T>(&mut self, among: &'a [T]) -> &'a T {
        &among[self.below(among.len() as u64) as usize]
    }

    /// Where one of several is, each as likely as its weight says.
    pub fn weighted(&mut self, weights: &[u32]) -> usize {
        let all: u64 = weights.iter().map(|one| u64::from(*one)).sum();
        let mut at = self.below(all.max(1));
        for (index, weight) in weights.iter().enumerate() {
            if at < u64::from(*weight) {
                return index;
            }
            at -= u64::from(*weight);
        }
        weights.len().saturating_sub(1)
    }

    pub fn byte(&mut self) -> u8 {
        self.below(256) as u8
    }

    pub fn bytes(&mut self, len: usize) -> Vec<u8> {
        (0..len).map(|_| self.byte()).collect()
    }

    /// Bytes that are each one of these.
    pub fn bytes_of(&mut self, len: usize, among: &[u8]) -> Vec<u8> {
        (0..len).map(|_| *self.pick(among)).collect()
    }

    /// The same things in another order.
    pub fn shuffle<T>(&mut self, all: &mut [T]) {
        for last in (1..all.len()).rev() {
            all.swap(last, self.below(last as u64 + 1) as usize);
        }
    }

    /// A generator of its own for something that is drawn apart.
    pub fn fork(&mut self) -> Rng {
        Rng(self.next())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_same_seed_gives_the_same_numbers() {
        let draw = |seed| {
            let mut rng = Rng::new(seed);
            (0..8).map(|_| rng.next()).collect::<Vec<u64>>()
        };
        assert_eq!(draw(7), draw(7));
        assert_ne!(draw(7), draw(8));
        // The first numbers of SplitMix64 from 0, as its authors give them.
        let mut rng = Rng::new(0);
        assert_eq!(rng.next(), 0xe220_a839_7b1d_cdaf);
        assert_eq!(rng.next(), 0x6e78_9e6a_a1b9_65f4);
    }

    #[test]
    fn a_number_is_within_what_is_asked() {
        let mut rng = Rng::new(1);
        let mut seen = [false; 5];
        for _ in 0..200 {
            let one = rng.between(-2, 2);
            assert!((-2..=2).contains(&one));
            seen[(one + 2) as usize] = true;
            assert!(rng.below(3) < 3);
            assert!((4..=6).contains(&rng.count(4, 6)));
        }
        assert_eq!(seen, [true; 5]);
        assert_eq!(rng.below(0), 0);
        assert_eq!(rng.between(9, 9), 9);
        // A span wider than a word is any number.
        rng.between(i128::MIN, i128::MAX);
    }

    #[test]
    fn a_weight_of_nothing_is_never_taken() {
        let mut rng = Rng::new(3);
        let mut taken = [0; 3];
        for _ in 0..300 {
            taken[rng.weighted(&[1, 0, 3])] += 1;
        }
        assert_eq!(taken[1], 0);
        assert!(taken[2] > taken[0] && taken[0] > 20, "{taken:?}");
    }

    #[test]
    fn a_shuffle_keeps_what_it_is_given() {
        let mut rng = Rng::new(5);
        let mut all: Vec<u32> = (0..20).collect();
        rng.shuffle(&mut all);
        assert_ne!(all, (0..20).collect::<Vec<u32>>());
        all.sort_unstable();
        assert_eq!(all, (0..20).collect::<Vec<u32>>());
    }

    #[test]
    fn two_numbers_mixed_differ_by_either() {
        assert_ne!(mix(1, 2), mix(2, 1));
        assert_ne!(mix(1, 2), mix(1, 3));
        assert_eq!(mix(1, 2), mix(1, 2));
    }
}
