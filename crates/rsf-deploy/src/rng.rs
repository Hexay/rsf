//! The `UnityEngine.Random` draws the vending vectors replay (a subset of rsf-server's
//! `rand::unity`, the checked reference; this crate stays server-free, as rsf-farm's copy).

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

    /// `Random.value`
    pub fn value(&mut self) -> f32 {
        (self.next_u32() & 0x007F_FFFF) as f32 * (1.0 / 8_388_607.0)
    }

    /// `Random.Range(float, float)`
    pub fn range(&mut self, min: f32, max: f32) -> f32 {
        let t = self.value();
        (1.0 - t) * max + t * min
    }

    /// `Random.Range(int, int)`: `[min, max)`, `(max, min]` reversed, `min` when equal.
    pub fn range_int(&mut self, min: i32, max: i32) -> i32 {
        if min < max {
            let span = (max as i64 - min as i64) as u32;
            (min as i64 + (self.next_u32() % span) as i64) as i32
        } else if min > max {
            let span = (min as i64 - max as i64) as u32;
            (min as i64 - (self.next_u32() % span) as i64) as i32
        } else {
            min
        }
    }
}
