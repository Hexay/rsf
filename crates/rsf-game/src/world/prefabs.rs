//! The `.map`'s placed prefabs (monuments, rocks, cliffs, decor) spawned through the prefab
//! pipeline, streamed by distance: the ones within `radius` (XZ) of the camera are pending or
//! spawned instances, the ones past `radius * HYSTERESIS` are despawned.

use crate::assets::AssetDb;
use crate::convert;
use crate::spawn::{PendingPrefab, RootPose};
use bevy::prelude::*;
use std::collections::{BTreeMap, HashMap, HashSet};

/// Streaming grid cell in metres.
const CELL: f32 = 64.0;
const HYSTERESIS: f32 = 1.15;
const RESTREAM_METRES: f32 = 8.0;

pub struct Placed {
    pub path: String,
    pub category: String,
    /// Bevy space.
    pub transform: Transform,
}

#[derive(Resource)]
pub struct WorldPrefabs {
    pub placed: Vec<Placed>,
    /// Prefab id -> instances, for ids with no catalog prefab.
    pub unresolved: BTreeMap<u32, usize>,
    grid: HashMap<(i32, i32), Vec<usize>>,
    spawned: HashMap<usize, Entity>,
    radius: f32,
    last_eye: Option<Vec3>,
}

fn cell_of(x: f32, z: f32) -> (i32, i32) {
    ((x / CELL).floor() as i32, (z / CELL).floor() as i32) // as-ok: render
}

impl WorldPrefabs {
    /// Resolves every map prefab id to a catalog path (StringPool hash, `manifest.asset`).
    pub fn resolve(map: &rsf_map::Map, db: &AssetDb, radius: f32) -> Self {
        let mut placed = Vec::new();
        let mut unresolved = BTreeMap::new();
        for p in &map.world.prefabs {
            let path = db
                .catalog
                .pool_path(p.id)
                .filter(|path| db.catalog.find(path).is_some());
            let Some(path) = path else {
                *unresolved.entry(p.id).or_default() += 1;
                continue;
            };
            let (pos, rot, s) = (p.position, p.rotation, p.scale);
            placed.push(Placed {
                path,
                category: p.category.clone(),
                transform: Transform {
                    translation: Vec3::from_array(convert::position([pos.x, pos.y, pos.z])),
                    rotation: convert::euler_degrees([rot.x, rot.y, rot.z]),
                    scale: Vec3::new(s.x, s.y, s.z),
                },
            });
        }
        Self::from_placed(placed, unresolved, radius)
    }

    fn from_placed(placed: Vec<Placed>, unresolved: BTreeMap<u32, usize>, radius: f32) -> Self {
        let mut grid: HashMap<(i32, i32), Vec<usize>> = HashMap::new();
        for (i, p) in placed.iter().enumerate() {
            let t = p.transform.translation;
            grid.entry(cell_of(t.x, t.z)).or_default().push(i);
        }
        Self {
            placed,
            unresolved,
            grid,
            spawned: HashMap::new(),
            radius,
            last_eye: None,
        }
    }

    /// Instances within `r` metres (XZ) of a Bevy-space point.
    fn within(&self, eye: Vec3, r: f32) -> Vec<usize> {
        let (lo, hi) = (cell_of(eye.x - r, eye.z - r), cell_of(eye.x + r, eye.z + r));
        let mut out = Vec::new();
        for cx in lo.0..=hi.0 {
            for cz in lo.1..=hi.1 {
                for &i in self.grid.get(&(cx, cz)).into_iter().flatten() {
                    let t = self.placed[i].transform.translation;
                    if (t.x - eye.x).hypot(t.z - eye.z) <= r {
                        out.push(i);
                    }
                }
            }
        }
        out
    }

    pub fn summary(&self) -> String {
        let mut by_cat: BTreeMap<&str, usize> = BTreeMap::new();
        for p in &self.placed {
            *by_cat.entry(p.category.as_str()).or_default() += 1;
        }
        let paths: HashSet<&str> = self.placed.iter().map(|p| p.path.as_str()).collect();
        format!(
            "map prefabs: {} resolved ({} distinct paths), {} unresolved in {} ids; by category {:?}",
            self.placed.len(),
            paths.len(),
            self.unresolved.values().sum::<usize>(),
            self.unresolved.len(),
            by_cat
        )
    }
}

/// `--map-prefabs <substr>`: prints each placement whose catalog path contains `needle`, at its
/// Unity position (for picking `+rsf.spawn` / autopilot targets).
pub fn print_map_prefabs(map: &rsf_map::Map, db: &AssetDb, needle: &str) {
    for p in &map.world.prefabs {
        let Some(path) = db.catalog.pool_path(p.id) else {
            continue;
        };
        if path.contains(needle) {
            let (pos, rot) = (p.position, p.rotation);
            println!(
                "{:.2},{:.2},{:.2}\try {:.1}\t{}",
                pos.x, pos.y, pos.z, rot.y, path
            );
        }
    }
}

/// Spawns pending instances for map prefabs entering the radius, despawns those far outside.
pub fn stream_world_prefabs(
    mut commands: Commands,
    mut w: ResMut<WorldPrefabs>,
    camera: Query<&GlobalTransform, With<Camera3d>>,
) {
    let Ok(cam) = camera.single() else { return };
    let eye = cam.translation();
    if w.last_eye
        .is_some_and(|e| e.distance(eye) < RESTREAM_METRES)
    {
        return;
    }
    w.last_eye = Some(eye);
    let w = &mut *w;
    let keep: HashSet<usize> = w.within(eye, w.radius * HYSTERESIS).into_iter().collect();
    w.spawned.retain(|i, e| {
        let stay = keep.contains(i);
        if !stay {
            commands.entity(*e).despawn();
        }
        stay
    });
    for i in w.within(eye, w.radius) {
        if w.spawned.contains_key(&i) {
            continue;
        }
        let p = &w.placed[i];
        let e = commands
            .spawn((
                p.transform,
                Visibility::default(),
                PendingPrefab {
                    path: p.path.clone(),
                    chain: Vec::new(),
                    root: RootPose::Replace,
                },
            ))
            .id();
        w.spawned.insert(i, e);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn within_uses_xz_distance_across_cells() {
        let at = |x: f32, y: f32, z: f32| Placed {
            path: String::new(),
            category: String::new(),
            transform: Transform::from_xyz(x, y, z),
        };
        let placed = vec![
            at(10.0, 0.0, 0.0),
            at(-70.0, 500.0, 0.0),
            at(0.0, 0.0, 130.0),
        ];
        let w = WorldPrefabs::from_placed(placed, BTreeMap::new(), 100.0);
        let mut near = w.within(Vec3::new(0.0, 300.0, 0.0), 100.0);
        near.sort_unstable();
        assert_eq!(near, vec![0, 1], "height ignored, 130 m away excluded");
    }
}
