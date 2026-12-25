//! Hulls of convex MeshColliders that truth convexhulls.json lacks (a crane's), cooked from the collider library's mesh
//! as Unity cooks them. `convex-cook` checks that cooker word for word against vanilla's dumped hulls.

use std::collections::HashMap;

use bevy_ecs::prelude::*;
use rsf_physics::library::{ColliderLibrary, PartShape};
use rsf_physx::convex::{ConvexCfg, Hull};

use super::body_data::{BodyCollider, BodyPrefab, BodyShape};
use crate::truth::convex_hulls::record_tail;

fn library_mesh(lib: &ColliderLibrary, prefab: u32, c: &BodyCollider) -> Option<u32> {
    let part = crate::item_physics::physx::car_shapes::library_part(lib, prefab, c)?;
    match lib.prefab(prefab)?.get(part)?.shape {
        PartShape::Mesh { mesh, convex: true } => Some(mesh),
        _ => None,
    }
}

fn tail(h: &Hull) -> Vec<u32> {
    record_tail(&h.aabb, &h.mass_info, &h.vertices)
}

/// Gotcha: PhysX allows one live World per process, so this runs before `item_physics::physx` makes its scene.
pub fn cook_missing<'a>(world: &World, bodies: impl Iterator<Item = (u32, &'a mut BodyPrefab)>) {
    let Some(lib) = world.get_resource::<crate::physics::Physics>().map(|p| p.library.clone()) else { return };
    let mut px = None;
    let mut cooked: HashMap<u32, Option<Vec<u32>>> = HashMap::new();
    for (id, body) in bodies {
        for i in 0..body.colliders.len() {
            if !matches!(body.colliders[i].shape, BodyShape::Mesh { convex: true, hull: None, .. }) {
                continue;
            }
            let Some(mesh) = library_mesh(&lib, id, &body.colliders[i]) else {
                tracing::debug!("convex hulls: {}: no library mesh", body.colliders[i].path);
                continue;
            };
            if px.is_none() {
                px = rsf_physx::World::new(&rsf_physx::SceneCfg::default());
            }
            let Some(px) = px.as_mut() else { return tracing::warn!("convex hulls: no PhysX world to cook in") };
            let words = cooked.entry(mesh).or_insert_with(|| {
                let points: Vec<[f32; 3]> = lib.meshes()[mesh as usize].vertices().iter().map(|v| [v.x, v.y, v.z]).collect();
                px.cook_convex(&points, &ConvexCfg::default()).as_ref().map(tail)
            });
            if let BodyShape::Mesh { hull, .. } = &mut body.colliders[i].shape {
                hull.clone_from(words);
            }
        }
    }
}
