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

/// The host's positioning of the stream before vanilla's call `key` draws (lockstep fill: the
/// state vanilla's census had there); a key vanilla didn't draw that frame leaves it as is.
pub trait Seek: Send + Sync {
    fn seek(&mut self, key: &str, g: &mut UnityRandom);
    /// Before an unkeyed `TimeCachedValue.Get` draw; the default keeps the stream (the draw is
    /// then its caller's next one).
    fn seek_unkeyed(&mut self, _g: &mut UnityRandom) {}
    fn into_any(self: Box<Self>) -> Box<dyn std::any::Any>;
}

/// The farm's `Random` for a keyed draw: [`crate::model::Farm::rng`] through its seeker, if any.
pub struct Rand<'a> {
    pub g: &'a mut UnityRandom,
    pub seek: Option<&'a mut dyn Seek>,
}

impl Rand<'_> {
    /// `Random.Range(float, float)` drawn in vanilla's method `key` (`Type.Method`).
    pub fn range(&mut self, key: &str, min: f32, max: f32) -> f32 {
        if let Some(s) = self.seek.as_deref_mut() {
            s.seek(key, self.g);
        }
        self.g.range(min, max)
    }
}
