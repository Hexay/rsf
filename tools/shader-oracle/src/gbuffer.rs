//! Rust's deferred G-buffer as written by its material shaders' DEFERRED pass (read from the
//! disassembly): RT0 = (diffuse, occlusion), RT1 = (F0, smoothness), RT2 = world normal,
//! octahedral, 12 bits per axis split into three 10-bit UNORM channels (x hi, y hi, x lo:2 |
//! y lo:2), RT3 = indirect light + emission, RT4 = uint rendering layer (not captured).
//! Comparisons decode the reference normal and pass ours through the same quantisation, so equal
//! normals compare exactly.

use crate::scene::Target;

fn sign(x: f32) -> f32 {
    if x >= 0.0 { 1.0 } else { -1.0 }
}

/// The shader's encoder: (x hi, y hi, lo bits) as the three UNORM values it writes.
pub fn encode(n: [f32; 3]) -> [f32; 3] {
    let zs = if n[2] > 0.0 {
        1.0
    } else if n[2] < 0.0 {
        -1.0
    } else {
        0.0
    };
    let z = zs * n[2].abs().max(1.0 / 512.0);
    let l1 = n[0].abs() + n[1].abs() + z.abs();
    let (mut px, mut py) = (n[0] / l1, n[1] / l1);
    if z < 0.0 {
        (px, py) = ((1.0 - py.abs()) * sign(px), (1.0 - px.abs()) * sign(py));
    }
    let q = |p: f32| ((p * 0.5 + 0.5) * 4095.0 + 0.5) as u32;
    let (ux, uy) = (q(px), q(py));
    let lo = ((ux & 3) << 2) | (uy & 3);
    let k = 1.0 / 1023.0;
    [
        ((ux >> 2) & 1023) as f32 * k,
        ((uy >> 2) & 1023) as f32 * k,
        lo as f32 * k,
    ]
}

pub fn decode(e: [f32; 3]) -> [f32; 3] {
    let r = |v: f32| (v * 1023.0).round() as u32;
    let (hx, hy, lo) = (r(e[0]), r(e[1]), r(e[2]));
    let ux = (hx << 2) | ((lo >> 2) & 3);
    let uy = (hy << 2) | (lo & 3);
    let p = |u: u32| u as f32 / 4095.0 * 2.0 - 1.0;
    let (mut x, mut y) = (p(ux), p(uy));
    let z = 1.0 - x.abs() - y.abs();
    if z < 0.0 {
        (x, y) = ((1.0 - y.abs()) * sign(x), (1.0 - x.abs()) * sign(y));
    }
    let len = (x * x + y * y + z * z).sqrt();
    [x / len, y / len, z / len]
}

fn map(t: &Target, f: impl Fn([f32; 4]) -> [f32; 4]) -> Target {
    Target {
        width: t.width,
        height: t.height,
        pixels: t.pixels.iter().map(|&p| f(p)).collect(),
    }
}

/// Plain octahedral decode of `(x, y)` in 0..1 (the foliage encoding).
fn decode_oct(u: f32, v: f32) -> [f32; 3] {
    let (mut x, mut y) = (u * 2.0 - 1.0, v * 2.0 - 1.0);
    let z = 1.0 - x.abs() - y.abs();
    if z < 0.0 {
        (x, y) = ((1.0 - y.abs()) * sign(x), (1.0 - x.abs()) * sign(y));
    }
    let len = (x * x + y * y + z * z).sqrt();
    [x / len, y / len, z / len]
}

/// RT2.w tags the material type: 0 standard (10-bit split normal), 1/3 foliage (full-precision
/// octahedral in xy). True when the reference wrote the foliage layout.
pub fn is_foliage(rt2: &Target) -> bool {
    rt2.pixels.iter().any(|p| (p[3] - 1.0 / 3.0).abs() < 1e-3)
}

/// Reference RT2 -> (decoded normal, 0); cleared pixels stay zero.
pub fn reference_normals(t: &Target) -> Target {
    map(t, |p| {
        if p == [0.0; 4] {
            return p;
        }
        let [x, y, z] = if (p[3] - 1.0 / 3.0).abs() < 1e-3 {
            decode_oct(p[0], p[1])
        } else {
            decode([p[0], p[1], p[2]])
        };
        [x, y, z, 0.0]
    })
}

/// Our normal target through the reference layout's quantisation (none for foliage).
pub fn our_normals(t: &Target, foliage: bool) -> Target {
    map(t, |p| {
        if p == [0.0; 4] || foliage {
            return [p[0], p[1], p[2], 0.0];
        }
        let [x, y, z] = decode(encode([p[0], p[1], p[2]]));
        [x, y, z, 0.0]
    })
}

/// RGB only (alpha zeroed): RT3's alpha is Rust's rendering-layer bits, not a surface term.
pub fn rgb(t: &Target) -> Target {
    map(t, |p| [p[0], p[1], p[2], 0.0])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip_is_close() {
        let cases: [[f32; 3]; 4] = [
            [0.0, 1.0, 0.0],
            [0.3, -0.2, 0.93],
            [-0.5, 0.1, -0.86],
            [0.0, 0.0, 1.0],
        ];
        for n in cases {
            let l = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
            let n = [n[0] / l, n[1] / l, n[2] / l];
            let d = decode(encode(n));
            let dot = n[0] * d[0] + n[1] * d[1] + n[2] * d[2];
            assert!(dot > 0.99999, "{n:?} -> {d:?}");
        }
    }
}
