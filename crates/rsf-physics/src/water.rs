//! The ocean as `GamePhysics.TraceAllUnordered` sees it: `WaterSystem.Trace` on a calm sea (the
//! `OceanSimulation` plane branch; waves are not simulated) over Ocean | Oceanside topology.
//! Water-collision ignore volumes (`WaterSystem.Collision`) are not modelled.

use crate::math::{Vec3, v3};
use rsf_cast::MonoClamp;
use crate::terrain::Terrain;

/// `WaterSystem.OceanLevel` at rest.
pub const OCEAN_LEVEL: f32 = 0.0;
/// `TerrainTopology.OCEAN | OCEANSIDE`: `WaterSystem.Trace`'s topology mask.
const OCEAN_TOPOLOGY: i32 = 384;

/// The map's topology texels that hold ocean.
#[derive(Debug)]
pub struct Ocean {
    res: usize,
    cells: Vec<bool>,
}

impl Ocean {
    /// From the `.map` "topology" layer (one little-endian `int` per texel).
    pub fn from_map(map: &rsf_map::Map) -> Option<Ocean> {
        let bytes = map.layer("topology")?;
        let res = rsf_map::square_res(bytes.len(), 4)?;
        let cells = bytes
            .as_chunks::<4>()
            .0
            .iter()
            .map(|b| i32::from_le_bytes(*b) & OCEAN_TOPOLOGY != 0)
            .collect();
        Some(Ocean { res, cells })
    }

    /// port: TerrainTopologyMap.GetTopology(Vector3,int) (Vector3, mask) for the ocean mask.
    fn contains(&self, terrain: &Terrain, p: Vec3) -> bool {
        let index = |n: f32| rsf_cast::f32_i32(n * self.res as f32).mono_clamp(0, self.res as i32 - 1) as usize;
        let (x, z) = (index(terrain.normalize_x(p.x)), index(terrain.normalize_z(p.z)));
        self.cells[z * self.res + x]
    }

    /// port: WaterSystem.Trace(Ray,out Vector3,out Vector3,float) (ray, out position, out normal, maxDist) — `OceanSimulation.Trace`'s
    /// `Plane.Raycast` on the calm sea, kept where the point is ocean. `dir` is the `Ray`'s
    /// (normalised) direction. Returns the point (normal = up).
    pub fn trace(&self, terrain: &Terrain, origin: Vec3, dir: Vec3, max_distance: f32) -> Option<Vec3> {
        let enter = plane_raycast(origin, dir)?;
        if enter >= max_distance {
            return None;
        }
        let point = v3(origin.x + dir.x * enter, origin.y + dir.y * enter, origin.z + dir.z * enter);
        self.contains(terrain, point).then_some(point)
    }
}

/// port: Plane.Raycast for `new Plane(Vector3.up, -OceanLevel)`.
fn plane_raycast(origin: Vec3, dir: Vec3) -> Option<f32> {
    let a = dir.y;
    let b = -origin.y + OCEAN_LEVEL;
    // Mathf.Approximately(a, 0)
    if a.abs() < (1e-6 * a.abs()).max(f32::from_bits(1) * 8.0) {
        return None;
    }
    let enter = b / a;
    (enter > 0.0).then_some(enter)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn half_ocean() -> (Ocean, Terrain) {
        let terrain = Terrain::new(100, vec![0; 4], &[0; 4]).unwrap_or_else(|| panic!("terrain"));
        (Ocean { res: 2, cells: vec![true, false, true, false] }, terrain)
    }

    #[test]
    fn calm_sea_hits_ocean_texels_only() {
        let (ocean, terrain) = half_ocean();
        let down = v3(1.0, -1.0, 0.0);
        assert_eq!(ocean.trace(&terrain, v3(-30.0, 8.0, 0.0), down, 20.0), Some(v3(-22.0, 0.0, 0.0)));
        assert_eq!(ocean.trace(&terrain, v3(-30.0, 8.0, 0.0), down, 8.0), None);
        assert_eq!(ocean.trace(&terrain, v3(20.0, 8.0, 0.0), down, 20.0), None);
        assert_eq!(ocean.trace(&terrain, v3(-30.0, 8.0, 0.0), v3(0.0, 1.0, 0.0), 20.0), None);
    }
}
