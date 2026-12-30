//! `UnityEngine.Random` (Unity 6000.3): xorshift128 over `Random.State`'s four words, and the
//! native formulas of the APIs vanilla's server code calls. Checked bit for bit against vanilla's
//! own outputs (tools/tap `cal` block; `tests` below).
// TODO: duplicated in rsf_unity::random (and rsf-io rng.rs); edit both until fix-unityrandom dedupes

use std::f32::consts::PI;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct UnityRandom {
    pub s: [u32; 4],
}

impl UnityRandom {
    pub fn from_state(s: [u32; 4]) -> Self {
        Self { s }
    }

    /// `Random.InitState(seed)`.
    pub fn init_state(seed: i32) -> Self {
        let x = seed as u32;
        let y = x.wrapping_mul(1_812_433_253).wrapping_add(1);
        let z = y.wrapping_mul(1_812_433_253).wrapping_add(1);
        let w = z.wrapping_mul(1_812_433_253).wrapping_add(1);
        Self { s: [x, y, z, w] }
    }

    pub fn next_u32(&mut self) -> u32 {
        let [x, y, z, w] = self.s;
        let t = x ^ (x << 11);
        let w2 = w ^ (w >> 19) ^ t ^ (t >> 8);
        self.s = [y, z, w, w2];
        w2
    }

    /// `Random.value`: `[0, 1]` inclusive, 23 bits.
    pub fn value(&mut self) -> f32 {
        (self.next_u32() & 0x007F_FFFF) as f32 * (1.0 / 8_388_607.0)
    }

    /// `Random.Range(float, float)`: both ends inclusive; `t` weights `min`, not `max`.
    pub fn range(&mut self, min: f32, max: f32) -> f32 {
        let t = self.value();
        (1.0 - t) * max + t * min
    }

    /// `Random.Range(int, int)`: `[min, max)`, or `(max, min]` when reversed; `min` when equal.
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

    /// `Random.insideUnitCircle`.
    pub fn inside_unit_circle(&mut self) -> (f32, f32) {
        let a = self.range(0.0, 2.0 * PI);
        let r = self.range(0.0, 1.0).sqrt();
        (r * cos(a), r * sin(a))
    }

    /// `Random.onUnitSphere`.
    pub fn on_unit_sphere(&mut self) -> [f32; 3] {
        let z = self.range(-1.0, 1.0);
        let a = self.range(0.0, 2.0 * PI);
        let r = (1.0 - z * z).sqrt();
        [r * cos(a), r * sin(a), z]
    }

    /// `Random.rotation`: `[x, y, z, w]`, four `Range(1, -1)` normalized.
    pub fn rotation(&mut self) -> [f32; 4] {
        let q = [self.range(1.0, -1.0), self.range(1.0, -1.0), self.range(1.0, -1.0), self.range(1.0, -1.0)];
        let n = (q[0] * q[0] + q[1] * q[1] + q[2] * q[2] + q[3] * q[3]).sqrt();
        q.map(|c| c / n)
    }

    /// `Random.rotationUniform`, read off UnityPlayer.so (build 26139947, 0x7f9ed0).
    pub fn rotation_uniform(&mut self) -> [f32; 4] {
        let u = self.range(0.0, 1.0);
        let (a, b) = (self.range(0.0, 2.0 * PI), self.range(0.0, 2.0 * PI));
        let (i, j) = ((1.0 - u).sqrt(), u.sqrt());
        let q = [i * sin(a), i * cos(a), j * sin(b), j * cos(b)];
        if q[3] < 0.0 { q.map(|c| -c) } else { q }
    }

    /// `Random.insideUnitSphere`: a direction, then `value^(1/3)` (`value`, not `Range(0, 1)`).
    pub fn inside_unit_sphere(&mut self) -> [f32; 3] {
        let d = self.on_unit_sphere();
        let r = (f64::from(self.value()).powf(f64::from(1.0f32 / 3.0))) as f32;
        d.map(|c| c * r)
    }
}

// Unity's native Random calls the platform's f32 libm, as ours does: glibc sinf/cosf match the
// Linux server's cal block and the heli's wind draws (cap3), not the correctly rounded f64 value.
fn sin(a: f32) -> f32 {
    a.sin()
}

fn cos(a: f32) -> f32 {
    a.cos()
}
