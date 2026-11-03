//! SplitMix64: a dependency-free, seedable generator, so a `--seed` replays the same choices.

#[derive(Debug, Clone)]
pub struct Rng(u64);

impl Rng {
    /// An independent stream per bot.
    pub fn for_bot(seed: u64, bot: usize) -> Self {
        let mut r = Self(seed ^ (bot as u64).wrapping_mul(0xA24B_AED4_963E_E407));
        r.next_u64();
        r
    }

    pub fn next_u64(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    /// Uniform in [0, 1).
    pub fn f32(&mut self) -> f32 {
        (self.next_u64() >> 40) as f32 / (1u64 << 24) as f32
    }

    pub fn range_f32(&mut self, lo: f32, hi: f32) -> f32 {
        lo + (hi - lo) * self.f32()
    }

    /// Uniform in [0, n); 0 when n is 0.
    pub fn below(&mut self, n: usize) -> usize {
        if n == 0 { 0 } else { (self.next_u64() % n as u64) as usize }
    }

    pub fn chance(&mut self, p: f32) -> bool {
        self.f32() < p
    }

    pub fn pick<'a, T>(&mut self, xs: &'a [T]) -> Option<&'a T> {
        (!xs.is_empty()).then(|| &xs[self.below(xs.len())])
    }

    pub fn edge_f32(&mut self) -> f32 {
        self.pick(&rsf_net::junk::FLOATS).copied().unwrap_or(f32::NAN)
    }

    pub fn edge_int(&mut self) -> i64 {
        self.pick(&rsf_net::junk::INTS).copied().unwrap_or(-1)
    }

    /// An index drawn in proportion to `weights`; `None` when they sum to 0.
    pub fn weighted(&mut self, weights: &[f32]) -> Option<usize> {
        let total: f32 = weights.iter().sum();
        if total <= 0.0 {
            return None;
        }
        let mut x = self.f32() * total;
        for (i, w) in weights.iter().enumerate() {
            if x < *w {
                return Some(i);
            }
            x -= w;
        }
        Some(weights.len() - 1)
    }
}

impl rsf_net::junk::JunkRng for Rng {
    fn next_u64(&mut self) -> u64 {
        Rng::next_u64(self)
    }
}
