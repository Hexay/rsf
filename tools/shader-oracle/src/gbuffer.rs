//! Rust's G-buffer terms for the per-draw comparison; the encoding itself is shared with
//! `fidelity passes` (`fidelity::gbuffer`). The reference normal is decoded and ours goes through
//! the same quantisation, so equal normals compare exactly.

use crate::scene::Target;
use fidelity::gbuffer;

fn map(t: &Target, f: impl Fn([f32; 4]) -> [f32; 4]) -> Target {
    Target {
        width: t.width,
        height: t.height,
        pixels: t.pixels.iter().map(|&p| f(p)).collect(),
    }
}

/// True when the reference wrote the foliage layout (RT2.w tag).
pub fn is_foliage(rt2: &Target) -> bool {
    rt2.pixels.iter().any(|p| gbuffer::is_foliage_tag(p[3]))
}

/// Reference RT2 -> (decoded normal, 0); cleared pixels stay zero.
pub fn reference_normals(t: &Target) -> Target {
    map(t, |p| match gbuffer::decode_rt2(p) {
        Some([x, y, z]) => [x, y, z, 0.0],
        None => p,
    })
}

/// Our normal target through the reference layout's quantisation (none for foliage).
pub fn our_normals(t: &Target, foliage: bool) -> Target {
    map(t, |p| {
        if p == [0.0; 4] || foliage {
            return [p[0], p[1], p[2], 0.0];
        }
        let [x, y, z] = gbuffer::decode(gbuffer::encode([p[0], p[1], p[2]]));
        [x, y, z, 0.0]
    })
}

/// RGB only (alpha zeroed): RT3's alpha is Rust's rendering-layer bits, not a surface term.
pub fn rgb(t: &Target) -> Target {
    map(t, |p| [p[0], p[1], p[2], 0.0])
}
