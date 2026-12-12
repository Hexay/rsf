//! `Body::shapes` from the tools/tap PxShapes.Record words (`rigidBody.PxShapes`).

use super::bounds::Geom;
use super::closest::{Pose, Shape};
use super::mass::ConvexMass;
use crate::{quat, v3};

/// `Body::shapes` as slot 0x28's shapes; `Err(type)` for a geometry type the bounds don't port.
pub fn shape_list(words: &[Vec<u32>]) -> Result<Vec<Shape>, u32> {
    words.iter().map(|w| shape(w)).collect()
}

fn shape(w: &[u32]) -> Result<Shape, u32> {
    let kind = *w.first().ok_or(u32::MAX)?;
    let f = |i: usize| w.get(i).map(|&b| f32::from_bits(b)).ok_or(kind);
    let v = |i: usize| Ok::<_, u32>(v3(f(i)?, f(i + 1)?, f(i + 2)?));
    let q = |i: usize| Ok::<_, u32>(quat(f(i)?, f(i + 1)?, f(i + 2)?, f(i + 3)?));
    let shape_flags = *w.get(1).ok_or(kind)? as u8;
    let local = Pose { q: q(2)?, p: v(6)? };
    let geom = match kind {
        0 => Geom::Sphere { radius: f(9)? },
        2 => Geom::Capsule { radius: f(9)?, half_height: f(10)? },
        3 => Geom::Box { half: v(9)? },
        4 => {
            let flags = *w.get(9).ok_or(kind)?;
            let mass = ConvexMass { mass: f(23)?, inertia: [v(24)?, v(27)?, v(30)?], com: v(33)? };
            let n = *w.get(36).ok_or(kind)? as usize;
            let vertices = (0..n).map(|i| v(37 + 3 * i)).collect::<Result<_, _>>()?;
            Geom::Convex { center: v(17)?, extents: v(20)?, vertices, tight: flags & 1 == 1, scale: v(10)?, scale_rot: q(13)?, mass }
        }
        _ => return Err(kind),
    };
    Ok(Shape { flags: shape_flags, local, geom })
}
