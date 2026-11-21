//! The `UnityEngine.Random` draws the AI makes (a subset of rsf-server's `rand::unity`, the checked
//! reference; this crate stays engine- and server-free, as rsf-io's and rsf-farm's copies).

/// `UnityEngine.Random` as a host answers it: `site` is the drawing vanilla method (`Type.Method`,
/// rsf-server's rand sites).
pub trait Draws {
    /// `Random.value`.
    fn draw_value(&mut self, site: &'static str) -> f32;
    /// `Random.Range(float, float)`.
    fn draw_range(&mut self, site: &'static str, min: f32, max: f32) -> f32;
    /// `Random.Range(int, int)`.
    fn draw_int(&mut self, site: &'static str, min: i32, max: i32) -> i32;
}

impl Draws for UnityRandom {
    fn draw_value(&mut self, _site: &'static str) -> f32 {
        self.value()
    }
    fn draw_range(&mut self, _site: &'static str, min: f32, max: f32) -> f32 {
        self.range(min, max)
    }
    fn draw_int(&mut self, _site: &'static str, min: i32, max: i32) -> i32 {
        self.range_int(min, max)
    }
}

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

    /// `Random.value`.
    pub fn value(&mut self) -> f32 {
        (self.next_u32() & 0x007F_FFFF) as f32 * (1.0 / 8_388_607.0)
    }

    /// `Random.Range(float, float)`.
    pub fn range(&mut self, min: f32, max: f32) -> f32 {
        let t = self.value();
        (1.0 - t) * max + t * min
    }

    /// `Random.Range(int, int)`.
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
