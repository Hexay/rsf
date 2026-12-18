//! `Unity.Mathematics.math` scalar helpers, f32 at each op (Burst code, and Mono's `-O=float32`
//! for a lone op). Untagged: Unity.Mathematics isn't in the port ledger's assemblies.

/// `math.lerp(float,float,float)`: `x + s * (y - x)`.
pub fn lerp(x: f32, y: f32, s: f32) -> f32 {
    x + s * (y - x)
}

/// `math.unlerp(float,float,float)`: unclamped, no `a == b` guard.
pub fn unlerp(a: f32, b: f32, x: f32) -> f32 {
    (x - a) / (b - a)
}

/// `math.remap(float,float,float,float,float)`.
pub fn remap(src_a: f32, src_b: f32, dst_a: f32, dst_b: f32, x: f32) -> f32 {
    lerp(dst_a, dst_b, unlerp(src_a, src_b, x))
}

/// `math.floor(float)`.
pub fn floor(x: f32) -> f32 {
    x.floor()
}
