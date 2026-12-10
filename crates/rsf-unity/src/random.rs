//! `UnityEngine.Random` (Unity 6000.3): xorshift128 over `Random.State`'s four words and the native
//! formulas behind its icalls. Same maths as rsf-server `rand::unity` (checked there against
//! vanilla's cal block) and rsf-io `rng`, which fix-unityrandom turns into calls into this one.

use std::f32::consts::PI;

/// `Random.State`: `s0..s3`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct State(pub [u32; 4]);

/// port: UnityEngine.Random.InitState
#[cover]
pub fn init_state(seed: i32) -> State {
    let x = seed as u32;
    let y = x.wrapping_mul(1_812_433_253).wrapping_add(1);
    let z = y.wrapping_mul(1_812_433_253).wrapping_add(1);
    let w = z.wrapping_mul(1_812_433_253).wrapping_add(1);
    State([x, y, z, w])
}

fn next_u32(s: &mut State) -> u32 {
    let [x, y, z, w] = s.0;
    let t = x ^ (x << 11);
    let w2 = w ^ (w >> 19) ^ t ^ (t >> 8);
    s.0 = [y, z, w, w2];
    w2
}

/// port: UnityEngine.Random.value — `[0, 1]` inclusive, 23 bits.
#[cover]
pub fn value(s: &mut State) -> f32 {
    (next_u32(s) & 0x007F_FFFF) as f32 * (1.0 / 8_388_607.0)
}

/// port: UnityEngine.Random.Range(float,float) — both ends inclusive; `t` weights `min`.
#[cover]
pub fn range(s: &mut State, min: f32, max: f32) -> f32 {
    let t = value(s);
    (1.0 - t) * max + t * min
}

/// port: UnityEngine.Random.RandomRangeInt — `[min, max)`, `(max, min]` reversed, `min` when equal.
#[cover]
pub fn range_int(s: &mut State, min: i32, max: i32) -> i32 {
    let span = (i64::from(max) - i64::from(min)).unsigned_abs() as u32;
    match min.cmp(&max) {
        std::cmp::Ordering::Less => (i64::from(min) + i64::from(next_u32(s) % span)) as i32,
        std::cmp::Ordering::Greater => (i64::from(min) - i64::from(next_u32(s) % span)) as i32,
        std::cmp::Ordering::Equal => min,
    }
}

/// port: UnityEngine.Random.GetRandomUnitCircle (`insideUnitCircle`)
#[cover]
pub fn inside_unit_circle(s: &mut State) -> [f32; 2] {
    let a = range(s, 0.0, 2.0 * PI);
    let r = range(s, 0.0, 1.0).sqrt();
    [r * a.cos(), r * a.sin()]
}

/// port: UnityEngine.Random.onUnitSphere
#[cover]
pub fn on_unit_sphere(s: &mut State) -> [f32; 3] {
    let z = range(s, -1.0, 1.0);
    let a = range(s, 0.0, 2.0 * PI);
    let r = (1.0 - z * z).sqrt();
    [r * a.cos(), r * a.sin(), z]
}

/// port: UnityEngine.Random.insideUnitSphere — a direction, then `value^(1/3)`.
#[cover]
pub fn inside_unit_sphere(s: &mut State) -> [f32; 3] {
    let d = on_unit_sphere(s);
    let r = (f64::from(value(s)).powf(f64::from(1.0f32 / 3.0))) as f32;
    d.map(|c| c * r)
}

/// port: UnityEngine.Random.rotation — `[x, y, z, w]`, four `Range(1, -1)` normalized.
#[cover]
pub fn rotation(s: &mut State) -> [f32; 4] {
    let q = [range(s, 1.0, -1.0), range(s, 1.0, -1.0), range(s, 1.0, -1.0), range(s, 1.0, -1.0)];
    let n = (q[0] * q[0] + q[1] * q[1] + q[2] * q[2] + q[3] * q[3]).sqrt();
    q.map(|c| c / n)
}
