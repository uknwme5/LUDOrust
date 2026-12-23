//! Tiny dependency-free random number generator (SplitMix64).

use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Clone, Debug)]
pub struct Rng {
    state: u64,
}

impl Rng {
    /// Seed from `/dev/urandom` when available, with time and address entropy as
    /// a fallback. Ludo is casual, so this is plenty for dice.
    pub fn new() -> Self {
        let mut seed = [0u8; 8];
        let mut ok = false;
        if let Ok(mut f) = std::fs::File::open("/dev/urandom") {
            use std::io::Read;
            ok = f.read_exact(&mut seed).is_ok();
        }
        let mut value = if ok {
            u64::from_le_bytes(seed)
        } else {
            let nanos = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map(|d| d.as_nanos() as u64)
                .unwrap_or(0x1234_5678_9abc_def0);
            let stack = &seed as *const _ as u64;
            nanos ^ stack.rotate_left(17) ^ 0xA5A5_5A5A_DEAD_BEEF
        };
        if value == 0 {
            value = 0x9E37_79B9_7F4A_7C15;
        }
        Self { state: value }
    }

    pub fn from_seed(seed: u64) -> Self {
        Self {
            state: if seed == 0 { 0x9E37_79B9_7F4A_7C15 } else { seed },
        }
    }

    pub fn next_u64(&mut self) -> u64 {
        self.state = self.state.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.state;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    /// Uniform integer in `0..n` (n must be > 0).
    pub fn range(&mut self, n: usize) -> usize {
        debug_assert!(n > 0);
        // Rejection sampling removes modulo bias.
        let n64 = n as u64;
        let zone = u64::MAX - (u64::MAX % n64);
        loop {
            let v = self.next_u64();
            if v < zone {
                return (v % n64) as usize;
            }
        }
    }

    /// Uniform float in `[0, 1)`.
    pub fn next_f32(&mut self) -> f32 {
        ((self.next_u64() >> 40) as f32) / ((1u32 << 24) as f32)
    }

    /// Fair six-sided die.
    pub fn roll_die(&mut self) -> u8 {
        (self.range(6) + 1) as u8
    }
}

impl Default for Rng {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dice_are_in_range_and_not_constant() {
        let mut rng = Rng::from_seed(42);
        let mut counts = [0usize; 7];
        for _ in 0..6000 {
            let v = rng.roll_die() as usize;
            assert!((1..=6).contains(&v));
            counts[v] += 1;
        }
        for face in 1..=6 {
            assert!(counts[face] > 850, "face {face} appeared only {} times", counts[face]);
        }
    }

    #[test]
    fn range_stays_in_bounds() {
        let mut rng = Rng::from_seed(7);
        for _ in 0..1000 {
            assert!(rng.range(3) < 3);
            assert!(rng.range(1) == 0);
        }
    }
}
