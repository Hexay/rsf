//! The runtime `TerrainMargin` planes around the map: Unity's built-in Plane primitive, which the
//! bundles don't carry (the bake skips it), rebuilt here bit-exact from the server install's
//! `unity default resources` (vertices, triangle order and winding).

use std::sync::Arc;

use crate::layers::layer;
use crate::math::{Quat, v3};
use crate::mesh::TriMesh;
use crate::shape::{Collider, Geom};
use crate::terrain::{SIZE_Y, Terrain};

/// Column x / row z coordinates (they share values), and per-row y: an 11x11 grid, row-major.
const AXIS: [u32; 11] = [
    0x40a00000, 0x40800000, 0x40400000, 0x3fffffff, 0x3f7fffff, 0x0, 0xbf800002, 0xbfffffff,
    0xc0400000, 0xc0800001, 0xc0a00000,
];
const ROW_Y: [u32; 11] = [
    0xa5000000, 0xa4cccccd, 0xa499999a, 0xa44ccccc, 0xa3cccccc, 0x0, 0x23ccccd0, 0x244ccccc,
    0x2499999a, 0x24ccccce, 0x25000000,
];
#[rustfmt::skip]
const INDICES: [u8; 600] = [
    9, 21, 10, 9, 20, 21, 8, 20, 9, 20, 32, 21, 8, 19, 20, 7, 19, 8, 20, 31, 32, 19, 31, 20,
    31, 43, 32, 7, 18, 19, 6, 18, 7, 19, 30, 31, 18, 30, 19, 31, 42, 43, 30, 42, 31, 42, 54, 43,
    6, 17, 18, 5, 17, 6, 18, 29, 30, 17, 29, 18, 30, 41, 42, 29, 41, 30, 42, 53, 54, 41, 53, 42,
    53, 65, 54, 5, 16, 17, 4, 16, 5, 17, 28, 29, 16, 28, 17, 29, 40, 41, 28, 40, 29, 41, 52, 53,
    40, 52, 41, 53, 64, 65, 52, 64, 53, 64, 76, 65, 4, 15, 16, 3, 15, 4, 16, 27, 28, 15, 27, 16,
    28, 39, 40, 27, 39, 28, 40, 51, 52, 39, 51, 40, 52, 63, 64, 51, 63, 52, 64, 75, 76, 63, 75, 64,
    75, 87, 76, 3, 14, 15, 2, 14, 3, 15, 26, 27, 14, 26, 15, 27, 38, 39, 26, 38, 27, 39, 50, 51,
    38, 50, 39, 51, 62, 63, 50, 62, 51, 63, 74, 75, 62, 74, 63, 75, 86, 87, 74, 86, 75, 86, 98, 87,
    86, 97, 98, 97, 109, 98, 74, 85, 86, 85, 97, 86, 62, 73, 74, 73, 85, 74, 50, 61, 62, 61, 73, 62,
    38, 49, 50, 49, 61, 50, 97, 108, 109, 108, 120, 109, 108, 119, 120, 85, 96, 97, 96, 108, 97, 107, 119, 108,
    96, 107, 108, 107, 118, 119, 73, 84, 85, 84, 96, 85, 61, 72, 73, 72, 84, 73, 95, 107, 96, 84, 95, 96,
    106, 118, 107, 95, 106, 107, 106, 117, 118, 83, 95, 84, 72, 83, 84, 60, 72, 61, 49, 60, 61, 94, 106, 95,
    83, 94, 95, 105, 117, 106, 94, 105, 106, 105, 116, 117, 71, 83, 72, 60, 71, 72, 82, 94, 83, 71, 82, 83,
    93, 105, 94, 82, 93, 94, 104, 116, 105, 93, 104, 105, 104, 115, 116, 103, 115, 104, 103, 114, 115, 92, 104, 93,
    92, 103, 104, 81, 93, 82, 81, 92, 93, 70, 82, 71, 70, 81, 82, 59, 71, 60, 59, 70, 71, 102, 114, 103,
    102, 113, 114, 91, 103, 92, 91, 102, 103, 80, 92, 81, 80, 91, 92, 69, 81, 70, 69, 80, 81, 101, 113, 102,
    101, 112, 113, 90, 102, 91, 90, 101, 102, 79, 91, 80, 79, 90, 91, 100, 112, 101, 100, 111, 112, 89, 101, 90,
    89, 100, 101, 99, 111, 100, 99, 110, 111, 88, 99, 100, 88, 100, 89, 77, 88, 89, 78, 89, 90, 77, 89, 78,
    78, 90, 79, 66, 77, 78, 66, 78, 67, 67, 78, 79, 55, 66, 67, 67, 79, 68, 68, 79, 80, 68, 80, 69,
    55, 67, 56, 56, 67, 68, 44, 55, 56, 57, 68, 69, 56, 68, 57, 44, 56, 45, 45, 56, 57, 33, 44, 45,
    57, 69, 58, 58, 69, 70, 58, 70, 59, 33, 45, 34, 22, 33, 34, 45, 57, 46, 46, 57, 58, 34, 45, 46,
    47, 58, 59, 46, 58, 47, 22, 34, 23, 11, 22, 23, 34, 46, 35, 35, 46, 47, 23, 34, 35, 47, 59, 48,
    48, 59, 60, 48, 60, 49, 11, 23, 12, 0, 11, 12, 0, 12, 1, 23, 35, 24, 12, 23, 24, 35, 47, 36,
    36, 47, 48, 24, 35, 36, 37, 48, 49, 36, 48, 37, 37, 49, 38, 26, 37, 38, 1, 12, 13, 12, 24, 13,
    1, 13, 2, 2, 13, 14, 24, 36, 25, 25, 36, 37, 25, 37, 26, 13, 24, 25, 13, 25, 14, 14, 25, 26,
];

/// `PrimitiveType.Plane`'s mesh: 10x10 units in XZ, up-facing (PhysX culls its back faces).
pub(crate) fn unity_plane() -> TriMesh {
    let f = f32::from_bits;
    let vertices = (0..121)
        .map(|i| v3(f(AXIS[i % 11]), f(ROW_Y[i / 11]), f(AXIS[i / 11])))
        .collect();
    let indices: Vec<u32> = INDICES.iter().map(|&i| u32::from(i)).collect();
    TriMesh::new(vertices, &indices).unwrap_or_else(|| unreachable!("the plane table is valid"))
}

/// port: TerrainMargin.Create() — the eight planes ringing the terrain, at the height of heightmap
/// texel (0, 0), each a terrain-sized `MeshCollider` on layer 16.
pub(crate) fn terrain_margins(terrain: &Terrain) -> Vec<Collider> {
    let mesh = Arc::new(unity_plane());
    let size = v3(terrain.size(), SIZE_Y, terrain.size());
    let center = v3(terrain.center_xz(), terrain.texel_height(0, 0), terrain.center_xz());
    let scale = size * 0.1;
    let (dx, dz) = (v3(size.x, 0.0, 0.0), v3(0.0, 0.0, size.z));
    [
        center - dz,
        center - dz - dx,
        center - dz + dx,
        center - dx,
        center + dx,
        center + dz,
        center + dz - dx,
        center + dz + dx,
    ]
    .map(|position| Collider {
        geom: Geom::Mesh {
            mesh: mesh.clone(),
            position,
            rotation: Quat::IDENTITY,
            scale,
            convex: false,
        },
        layer: layer::WORLD,
        owner: 0,
        px: None,
    })
    .into()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::world::{ColliderRef, PhysicsWorld, QueryFilter};

    #[test]
    fn the_plane_is_ten_units_up_facing() {
        let m = unity_plane();
        assert_eq!(m.triangle_count(), 200);
        let b = m.local_bounds();
        assert_eq!((b.min.x, b.max.x, b.min.z, b.max.z), (-5.0, 5.0, -5.0, 5.0));
        for i in 0..200 {
            let [a, b, c] = m.triangle(i);
            assert!((b - a).cross(c - a).y > 0.0, "triangle {i} faces down");
        }
    }

    #[test]
    fn margins_ring_the_terrain_at_texel_zero_and_are_single_sided() {
        let mut heights = vec![0i16; 65 * 65];
        heights[0] = 14_746;
        let terrain = Terrain::new(1000, heights.clone(), &heights).unwrap_or_else(|| panic!("terrain"));
        let y = terrain.texel_height(0, 0);
        let margins = terrain_margins(&terrain);
        let world = PhysicsWorld::new(Some(terrain), margins);
        let filter = QueryFilter::mask(crate::layers::bit(layer::WORLD));
        let down = v3(0.0, -1.0, 0.0);
        for (x, z) in [(-618.3, -865.4), (0.0, 1400.0), (1499.0, -1499.0), (-700.0, 0.0)] {
            let hit = world.raycast(v3(x, 10.0, z), down, 100.0, &filter);
            let hit = hit.unwrap_or_else(|| panic!("no margin hit at {x},{z}"));
            assert!((hit.point.y - y).abs() < 1e-4, "{} vs {y}", hit.point.y);
            assert_eq!(hit.layer, layer::WORLD);
            assert!(matches!(hit.collider, ColliderRef::Static(_)));
            assert!(world.raycast(v3(x, y - 10.0, z), -down, 100.0, &filter).is_none());
        }
        assert!(world.raycast(v3(0.0, 10.0, 0.0), down, 100.0, &filter).is_none());
        assert!(world.raycast(v3(1501.0, 10.0, 0.0), down, 100.0, &filter).is_none());
    }
}
