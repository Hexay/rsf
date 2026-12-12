//! `Vis.Entities` / `Vis.Colliders` over the physics world (an overlap's colliders mapped to their
//! owning entities, distinct, in first-hit order) and `BaseEntity.Query.Server.GetInSphere`.

use bevy_ecs::prelude::*;
use rsf_physics::{ColliderRef, QueryFilter, Vec3, Volume};

use crate::entity::{NetId, NetIndex, Networkable, Transform};
use crate::physics::Physics;

/// A collider of an overlap with its layer and owner (0 = world geometry).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Hit {
    pub collider: ColliderRef,
    pub layer: u8,
    pub owner: u64,
}

/// `GamePhysics.OverlapSphere/OBB/Capsule`'s colliders (triggers are never in the world).
pub fn colliders(phys: &Physics, volume: &Volume, mask: i32) -> Vec<Hit> {
    let mut refs = Vec::new();
    phys.world
        .overlap(volume, &QueryFilter::mask(mask), &mut refs);
    refs.into_iter()
        .filter_map(|c| {
            let (layer, owner) = phys.world.describe(c)?;
            Some(Hit {
                collider: c,
                layer,
                owner,
            })
        })
        .collect()
}

/// The entity owning a collider (`Collider.ToBaseEntity`).
pub fn entity_of(world: &World, owner: u64) -> Option<Entity> {
    (owner != 0)
        .then(|| world.resource::<NetIndex>().0.get(&NetId(owner)).copied())
        .flatten()
}

/// port: Vis.Buffer(Vector3,Single,Int32,QueryTriggerInteraction) — `colBuffer[..colCount]`: the
/// sphere's colliders on `HandleIgnoreCollision`'s mask (the 32768 cap is never reached here).
#[crate::probe::hit]
pub fn buffer(phys: &Physics, position: Vec3, radius: f32, layer_mask: i32) -> Vec<Hit> {
    let mask = phys.game().handle_ignore_collision(position, layer_mask);
    colliders(phys, &Volume::Sphere { center: position, radius }, mask)
}

/// port: Vis.Entities(Vector3,float,List,int,QueryTriggerInteraction) (position, radius, list, layerMask) — distinct owners of the colliders a
/// sphere overlaps.
#[crate::probe::hit]
pub fn entities(
    world: &World,
    phys: &Physics,
    center: Vec3,
    radius: f32,
    mask: i32,
) -> Vec<Entity> {
    let mut out = Vec::new();
    for h in buffer(phys, center, radius, mask) {
        if let Some(e) = entity_of(world, h.owner)
            && !out.contains(&e)
        {
            out.push(e);
        }
    }
    out
}

/// port: BaseEntity.Query.EntityTree.GetInSphere(Vector3,float,List,DistanceCheckType) — `Query.Server`'s; entities whose position is within `radius`, by id.
#[crate::probe::hit]
pub fn in_sphere(world: &World, center: Vec3, radius: f32) -> Vec<Entity> {
    let mut found: Vec<(u64, Entity)> = Vec::new();
    for e in world.iter_entities() {
        let (Some(n), Some(t)) = (e.get::<Networkable>(), e.get::<Transform>()) else {
            continue;
        };
        let p: Vec3 = t.position.into();
        if (p - center).length_squared() <= radius * radius {
            found.push((n.id.0, e.id()));
        }
    }
    found.sort_unstable();
    found.into_iter().map(|(_, e)| e).collect()
}
