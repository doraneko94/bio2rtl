//! MT19937 with the integer-seed initialization and bit sampling of the reference simulator.
use num_bigint::BigInt;
pub(crate) struct Random {
    words: [u32; 624],
    index: usize,
}
impl Random {
    pub(crate) fn new(seed: &BigInt) -> Self {
        let mut key = seed.magnitude().to_u32_digits();
        if key.is_empty() {
            key.push(0)
        }
        let mut words = [0u32; 624];
        words[0] = 19650218;
        for i in 1..624 {
            let p = words[i - 1];
            words[i] = 1812433253u32
                .wrapping_mul(p ^ (p >> 30))
                .wrapping_add(i as u32)
        }
        let (mut i, mut j) = (1, 0);
        for _ in 0..624.max(key.len()) {
            let p = words[i - 1];
            words[i] = (words[i] ^ (p ^ (p >> 30)).wrapping_mul(1664525))
                .wrapping_add(key[j])
                .wrapping_add(j as u32);
            i += 1;
            if i == 624 {
                words[0] = words[623];
                i = 1
            }
            j = (j + 1) % key.len();
        }
        for _ in 0..623 {
            let p = words[i - 1];
            words[i] = (words[i] ^ (p ^ (p >> 30)).wrapping_mul(1566083941)).wrapping_sub(i as u32);
            i += 1;
            if i == 624 {
                words[0] = words[623];
                i = 1
            }
        }
        words[0] = 0x80000000;
        Self { words, index: 624 }
    }
    pub(crate) fn word(&mut self) -> u32 {
        if self.index == 624 {
            for i in 0..624 {
                let v = (self.words[i] & 0x80000000) | (self.words[(i + 1) % 624] & 0x7fffffff);
                self.words[i] = self.words[(i + 397) % 624]
                    ^ (v >> 1)
                    ^ if v & 1 != 0 { 0x9908b0df } else { 0 };
            }
            self.index = 0;
        }
        let mut x = self.words[self.index];
        self.index += 1;
        x ^= x >> 11;
        x ^= (x << 7) & 0x9d2c5680;
        x ^= (x << 15) & 0xefc60000;
        x ^ (x >> 18)
    }
    pub(crate) fn below(&mut self, n: u32) -> u32 {
        let bits = 32 - n.leading_zeros();
        loop {
            let x = self.word() >> (32 - bits);
            if x < n {
                return x;
            }
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn integer_seeds_match_frozen_reference_words() {
        for (seed, expected) in [
            (0, [3626764237, 1654615998, 3255389356, 3823568514]),
            (0xc011ea5e, [2963470349, 1670425409, 3808100265, 1843840892]),
            (
                (1u64 << 40) + 15,
                [3556608049, 79909850, 2254005748, 1642784400],
            ),
        ] {
            let mut gen_ = Random::new(&BigInt::from(seed));
            assert_eq!(expected, std::array::from_fn(|_| gen_.word()));
        }
    }
}
