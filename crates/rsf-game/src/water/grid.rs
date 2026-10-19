//! The ocean mesh: one camera-centred square grid whose spacing grows with distance
//! (`x = c * sinh(a * u)`, u in -1..1), fine at the eye and reaching the horizon, so there is
//! no visible edge. The plugin re-centres it on the camera, snapped to the centre spacing.

use bevy::asset::RenderAssetUsages;
use bevy::mesh::{Indices, Mesh, PrimitiveTopology};

pub struct GridShape {
    pub quads: u32,
    /// Half-width in metres.
    pub radius: f32,
    /// Quad size at the centre in metres.
    pub spacing: f32,
}

pub const OCEAN_GRID: GridShape = GridShape {
    quads: 320,
    radius: 20_000.0,
    spacing: 0.5,
};

/// `a` with `sinh(a) / a = ratio` (ratio > 1), by bisection.
fn stretch(ratio: f32) -> f32 {
    let (mut lo, mut hi) = (1e-4_f32, 30.0_f32);
    for _ in 0..80 {
        let mid = 0.5 * (lo + hi);
        if mid.sinh() / mid < ratio {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    0.5 * (lo + hi)
}

/// Vertex coordinates along one axis, symmetric, `quads + 1` of them.
pub fn axis(shape: &GridShape) -> Vec<f32> {
    let du = 2.0 / shape.quads as f32;
    let a = stretch(shape.radius * du / shape.spacing);
    let c = shape.radius / a.sinh();
    (0..=shape.quads)
        .map(|i| c * (a * (i as f32 * du - 1.0)).sinh())
        .collect()
}

pub fn ocean_mesh(shape: &GridShape) -> Mesh {
    let xs = axis(shape);
    let n = xs.len() as u32;
    let pos: Vec<[f32; 3]> = xs
        .iter()
        .flat_map(|&z| xs.iter().map(move |&x| [x, 0.0, z]))
        .collect();
    let normals = vec![[0.0, 1.0, 0.0]; pos.len()];
    let mut idx = Vec::with_capacity((n as usize - 1).pow(2) * 6);
    for z in 0..n - 1 {
        for x in 0..n - 1 {
            let (a, b, c, d) = (z * n + x, z * n + x + 1, (z + 1) * n + x, (z + 1) * n + x + 1);
            idx.extend([a, c, b, b, c, d]);
        }
    }
    Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::RENDER_WORLD)
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, pos)
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, normals)
        .with_inserted_indices(Indices::U32(idx))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spacing_is_fine_at_the_centre_and_reaches_the_radius() {
        let xs = axis(&OCEAN_GRID);
        let mid = OCEAN_GRID.quads as usize / 2;
        assert!(xs[mid].abs() < 1e-3);
        assert!(((xs[mid + 1] - xs[mid]) - 0.5).abs() < 0.01);
        assert!((xs[xs.len() - 1] - 20_000.0).abs() < 1.0);
        assert!((xs[0] + 20_000.0).abs() < 1.0);
        let at_100 = xs.windows(2).find(|w| w[0] >= 100.0).map(|w| w[1] - w[0]);
        assert!(at_100.is_some_and(|s| s < 10.0), "{at_100:?}");
    }
}
