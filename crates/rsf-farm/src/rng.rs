//! The `UnityEngine.Random` draws farming makes (a subset of rsf-server's `rand::unity`, the checked
//! reference; this crate stays engine- and server-free, as rsf-io's copy).

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct UnityRandom {
    pub s: [u32; 4],
}

impl UnityRandom {
    pub fn next_u32(&mut self) -> u32 {
        let [x, y, z, w] = self.s;
        let t = x ^ (x << 11);
        let w2 = w ^ (w >> 19) ^ t ^ (t >> 8);
        self.s = [y, z, w, w2];
        w2
    }

    /// `Random.Range(float, float)`.
    pub fn range(&mut self, min: f32, max: f32) -> f32 {
        let t = (self.next_u32() & 0x007F_FFFF) as f32 * (1.0 / 8_388_607.0);
        (1.0 - t) * max + t * min
    }
}
