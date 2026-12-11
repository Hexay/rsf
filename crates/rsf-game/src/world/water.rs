//! The map's path splines: river ribbons at their nodes' height (placeholder water material),
//! road ribbons draped on the terrain. The ocean is `crate::water`; the flat plane here is only
//! its fallback when the install's water data can't be read.

use crate::convert;
use crate::terrain::heights::Heights;
pub use crate::water::OCEAN_LEVEL;
use bevy::asset::RenderAssetUsages;
use bevy::light::NotShadowCaster;
use bevy::mesh::{Indices, PrimitiveTopology};
use bevy::prelude::*;

/// Roads float this far above the terrain mesh (plus a depth bias) so they don't z-fight.
const ROAD_LIFT: f32 = 0.08;

/// The flat stand-in ocean, four terrain sizes across.
pub fn spawn_placeholder_ocean(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
    terrain_size: f32,
) {
    let span = terrain_size * 4.0;
    commands.spawn((
        Name::new("ocean (placeholder)"),
        Mesh3d(meshes.add(Plane3d::default().mesh().size(span, span))),
        MeshMaterial3d(materials.add(water_material())),
        Transform::from_xyz(0.0, OCEAN_LEVEL, 0.0),
        NotShadowCaster,
    ));
}

fn water_material() -> StandardMaterial {
    StandardMaterial {
        base_color: Color::srgba(0.07, 0.22, 0.27, 0.82),
        perceptual_roughness: 0.08,
        reflectance: 0.3,
        alpha_mode: AlphaMode::Blend,
        ..default()
    }
}

fn road_material() -> StandardMaterial {
    StandardMaterial {
        base_color: Color::srgb(0.27, 0.25, 0.22),
        perceptual_roughness: 0.95,
        depth_bias: 50.0,
        ..default()
    }
}

/// Ribbon mesh along Unity-space nodes; `y` gives each side vertex's Unity height.
pub fn ribbon(nodes: &[[f32; 3]], width: f32, y: &dyn Fn(f32, f32, f32) -> f32) -> Option<Mesh> {
    if nodes.len() < 2 {
        return None;
    }
    let mut pos = Vec::with_capacity(nodes.len() * 2);
    for (i, p) in nodes.iter().enumerate() {
        let (a, b) = (
            nodes[i.saturating_sub(1)],
            nodes[(i + 1).min(nodes.len() - 1)],
        );
        let (dx, dz) = (b[0] - a[0], b[2] - a[2]);
        let len = dx.hypot(dz).max(1e-4);
        let (sx, sz) = (-dz / len * width * 0.5, dx / len * width * 0.5);
        for side in [1.0, -1.0] {
            let (x, z) = (p[0] + sx * side, p[2] + sz * side);
            pos.push(convert::position([x, y(x, z, p[1]), z]));
        }
    }
    let mut idx = Vec::with_capacity((nodes.len() - 1) * 12);
    for i in 0..nodes.len() as u32 - 1 {
        let (l0, r0, l1, r1) = (2 * i, 2 * i + 1, 2 * i + 2, 2 * i + 3);
        // Both windings: the side order flips with the direction of travel.
        idx.extend([l0, r0, l1, r0, r1, l1, l0, l1, r0, r0, l1, r1]);
    }
    let normals = vec![[0.0, 1.0, 0.0]; pos.len()];
    Some(
        Mesh::new(
            PrimitiveTopology::TriangleList,
            RenderAssetUsages::RENDER_WORLD,
        )
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, pos)
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, normals)
        .with_inserted_indices(Indices::U32(idx)),
    )
}

/// Inserts points so no segment is longer than `step` (a draped ribbon follows the terrain).
fn densify(nodes: &[[f32; 3]], step: f32) -> Vec<[f32; 3]> {
    let mut out = Vec::with_capacity(nodes.len());
    for w in nodes.windows(2) {
        let (a, b) = (w[0], w[1]);
        let n = ((a[0] - b[0]).hypot(a[2] - b[2]) / step).ceil().max(1.0) as usize; // as-ok: render
        out.extend((0..n).map(|k| {
            let t = k as f32 / n as f32;
            [0, 1, 2].map(|c| a[c] + (b[c] - a[c]) * t)
        }));
    }
    out.extend(nodes.last());
    out
}

/// Spawns the river/road ribbons; returns (rivers, roads) drawn.
pub fn spawn_water_and_paths(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
    map: &rsf_map::Map,
    terrain: &Heights,
) -> (usize, usize) {
    let water = materials.add(water_material());
    let road = materials.add(road_material());
    let (mut rivers, mut roads) = (0, 0);
    for p in &map.world.paths {
        let nodes: Vec<[f32; 3]> = p.nodes.iter().map(|n| [n.x, n.y, n.z]).collect();
        let name = p.name.to_ascii_lowercase();
        let (mesh, material) = if name.starts_with("river") {
            rivers += 1;
            (ribbon(&nodes, p.width, &|_, _, ny| ny), water.clone())
        } else if name.starts_with("road") {
            roads += 1;
            let drape = |x: f32, z: f32, _| terrain.mesh_height(x, z) + ROAD_LIFT;
            let nodes = densify(&nodes, terrain.cell());
            (ribbon(&nodes, p.width, &drape), road.clone())
        } else {
            continue;
        };
        if let Some(m) = mesh {
            commands.spawn((
                Name::new(p.name.clone()),
                Mesh3d(meshes.add(m)),
                MeshMaterial3d(material),
                NotShadowCaster,
            ));
        }
    }
    (rivers, roads)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn densify_caps_segment_length_and_keeps_ends() {
        let d = densify(&[[0.0, 0.0, 0.0], [10.0, 5.0, 0.0]], 1.0);
        assert_eq!(d.len(), 11);
        assert_eq!(d[5], [5.0, 2.5, 0.0]);
        assert_eq!(d.last(), Some(&[10.0, 5.0, 0.0]));
    }

    #[test]
    fn ribbon_has_two_vertices_per_node() {
        let m = ribbon(&[[0.0, 1.0, 0.0], [0.0, 1.0, 10.0]], 4.0, &|_, _, y| y);
        let Some(m) = m else { panic!("ribbon") };
        assert_eq!(m.count_vertices(), 4);
        assert!(ribbon(&[[0.0; 3]], 4.0, &|_, _, y| y).is_none());
    }
}
