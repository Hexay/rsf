/// `UnityEngine.Random` stand-in: splitmix64 with a fixed seed, so runs replay exactly; one per
/// unpinned draw site (`rand::SimStreams`).
#[derive(Debug, Clone)]
pub struct SimRng(u64);

impl Default for SimRng {
    fn default() -> Self {
        Self(0x5EED_5EED_5EED_5EED)
    }
}

/// SimRng's per-draw state increment.
pub const SIM_GAMMA: u64 = 0x9E37_79B9_7F4A_7C15;

impl SimRng {
    pub fn seeded(seed: u64) -> Self {
        Self(Self::default().0 ^ seed)
    }

    pub fn state(&self) -> u64 {
        self.0
    }

    fn next_u64(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(SIM_GAMMA);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    /// `Random.Range(min, max)` for floats: `[min, max)`.
    pub fn range(&mut self, min: f32, max: f32) -> f32 {
        min + (max - min) * self.value()
    }

    /// `Random.value`: `[0, 1)`.
    pub fn value(&mut self) -> f32 {
        (self.next_u64() >> 40) as f32 / (1u64 << 24) as f32
    }

    /// `Random.Range(int, int)`: `[min, max)`, `min` when the range is empty.
    pub fn range_int(&mut self, min: i32, max: i32) -> i32 {
        if max <= min {
            return min;
        }
        let span = (max - min) as u64;
        min + (self.next_u64() % span) as i32
    }
}
