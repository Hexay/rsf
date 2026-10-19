//! Distance LOD for the terrain: a quadtree over the height grid whose nodes split while the
//! camera is closer than `cells * cell * SPLIT` metres to them (times the LOD bias). Each
//! selected node draws one patch (`mesh`); patches are built on first use and kept.

use super::heights::Heights;
use super::material::TerrainMaterial;
use super::mesh::{NodeKey, PATCH, patch_mesh};
use crate::convert;
use crate::lod::LodSettings;
use bevy::light::NotShadowCaster;
use bevy::prelude::*;
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

/// Split distance in node widths: a node covering `w` metres splits closer than `SPLIT * w`.
const SPLIT: f32 = 2.5;
/// Re-select after the camera moved this far.
const RESELECT_METRES: f32 = 2.0;

#[derive(Resource)]
pub struct TerrainPatches {
    pub heights: Arc<Heights>,
    pub material: Handle<TerrainMaterial>,
    root: NodeKey,
    meshes: HashMap<NodeKey, Handle<Mesh>>,
    ranges: HashMap<NodeKey, (f32, f32)>,
    shown: HashMap<NodeKey, Entity>,
    last_eye: Option<Vec3>,
}

impl TerrainPatches {
    pub fn new(heights: Arc<Heights>, material: Handle<TerrainMaterial>) -> Self {
        let cells = (heights.last() as u32).next_power_of_two().max(PATCH);
        Self {
            heights,
            material,
            root: NodeKey {
                x0: 0,
                z0: 0,
                cells,
            },
            meshes: HashMap::new(),
            ranges: HashMap::new(),
            shown: HashMap::new(),
            last_eye: None,
        }
    }
}

/// Nodes to draw for a Unity-space eye: leaves of the split test, inside the grid.
pub fn select_nodes(
    h: &Heights,
    root: NodeKey,
    eye: Vec3,
    split: f32,
    ranges: &mut HashMap<NodeKey, (f32, f32)>,
) -> Vec<NodeKey> {
    let mut out = Vec::new();
    let mut stack = vec![root];
    while let Some(k) = stack.pop() {
        if k.x0 as usize >= h.last() || k.z0 as usize >= h.last() {
            continue;
        }
        let (x0, z0) = h.unity_xz(k.x0 as usize, k.z0 as usize);
        let w = k.cells as f32 * h.cell();
        let (lo, hi) = *ranges.entry(k).or_insert_with(|| {
            let (a, b) = (k.x0 as usize, k.z0 as usize);
            h.range(a, b, a + k.cells as usize, b + k.cells as usize)
        });
        let d = Vec3::new(
            eye.x - eye.x.clamp(x0, x0 + w),
            eye.y - eye.y.clamp(lo, hi),
            eye.z - eye.z.clamp(z0, z0 + w),
        )
        .length();
        if k.cells > PATCH && d < w * split {
            stack.extend(k.children());
        } else {
            out.push(k);
        }
    }
    out
}

/// Spawns the patches the camera now needs and despawns the ones it doesn't.
pub fn update_terrain_patches(
    mut commands: Commands,
    mut t: ResMut<TerrainPatches>,
    settings: Res<LodSettings>,
    camera: Query<&GlobalTransform, With<Camera3d>>,
    mut meshes: ResMut<Assets<Mesh>>,
) {
    let Ok(cam) = camera.single() else { return };
    let eye = Vec3::from_array(convert::position(cam.translation().to_array()));
    if t.last_eye
        .is_some_and(|e| e.distance(eye) < RESELECT_METRES)
    {
        return;
    }
    t.last_eye = Some(eye);
    let t = &mut *t;
    let want = select_nodes(
        &t.heights,
        t.root,
        eye,
        SPLIT * settings.bias.max(0.01),
        &mut t.ranges,
    );
    let keep: HashSet<NodeKey> = want.iter().copied().collect();
    t.shown.retain(|k, e| {
        let stay = keep.contains(k);
        if !stay {
            commands.entity(*e).despawn();
        }
        stay
    });
    for k in want {
        if t.shown.contains_key(&k) {
            continue;
        }
        let mesh = t
            .meshes
            .entry(k)
            .or_insert_with(|| meshes.add(patch_mesh(&t.heights, k)))
            .clone();
        let mut e = commands.spawn((
            Name::new(format!("terrain {}x{} {}", k.x0, k.z0, k.cells)),
            Mesh3d(mesh),
            MeshMaterial3d(t.material.clone()),
            Transform::IDENTITY,
        ));
        // Coarse far patches add nothing to the sun's cascades but cost.
        if k.step() > 8 {
            e.insert(NotShadowCaster);
        }
        t.shown.insert(k, e.id());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn flat(res: usize) -> Heights {
        let shorts = vec![0u8; res * res * 2];
        Heights::from_layer(1000, &shorts).unwrap_or_else(|| panic!("square"))
    }

    /// Selected nodes tile the grid exactly once, finest near the eye.
    #[test]
    fn selection_tiles_the_map() {
        let h = flat(1025);
        let root = NodeKey {
            x0: 0,
            z0: 0,
            cells: 1024,
        };
        let eye = Vec3::new(-400.0, -490.0, -400.0);
        let nodes = select_nodes(&h, root, eye, SPLIT, &mut HashMap::new());
        let area: u64 = nodes.iter().map(|k| (k.cells as u64).pow(2)).sum();
        assert_eq!(area, 1024 * 1024);
        let near = nodes
            .iter()
            .find(|k| k.x0 <= 100 && k.z0 <= 100 && k.x0 + k.cells > 100 && k.z0 + k.cells > 100);
        assert_eq!(near.map(|k| k.cells), Some(PATCH));
        assert!(nodes.iter().any(|k| k.cells > 128), "far nodes stay coarse");
    }
}
