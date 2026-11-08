//! Entity colliders: a networked entity's prefab colliders, instantiated at its transform into the
//! physics world's dynamic set, owned by its net id (`GamePhysics.Verify`'s `ignoreEntity`).
//! Added on spawn, rebuilt on move, removed on kill.

use bevy_ecs::prelude::*;
use rsf_physics::{Collider, DynamicHandle, Geom, Owner};

use super::bounds::{rotation_of, scale_of};
use super::{NetId, Networkable, Transform};
use crate::physics::Physics;

#[derive(Component, Debug, Default)]
pub struct EntityColliders(pub Vec<DynamicHandle>);

/// `StagedResourceEntity.stage`: which destruction stage's collider meshes the entity has.
#[derive(Component, Debug, Clone, Copy, Default)]
pub struct ColliderStage(pub usize);

/// The physics owner of an entity's colliders.
pub fn owner(id: NetId) -> Owner {
    id.0
}

/// Instantiates `e`'s prefab colliders where it stands; nothing for a prefab without any.
pub fn add_colliders(world: &mut World, e: Entity) {
    let Some(phys) = world.get_resource::<Physics>().cloned() else {
        return;
    };
    let (Some(net), Some(tf)) = (world.get::<Networkable>(e), world.get::<Transform>(e)) else {
        return;
    };
    let mut parts = Vec::new();
    phys.library.instantiate_stage(
        net.prefab_id,
        tf.position.into(),
        rotation_of(world, e),
        scale_of(world, e),
        owner(net.id),
        world.get::<ColliderStage>(e).map_or(0, |s| s.0),
        &mut parts,
    );
    let is_player = net.prefab_id == super::player::PLAYER_PREFAB || crate::npc::is(world, e);
    if parts.is_empty() && is_player {
        parts.push(player_collider(tf.position.into(), owner(net.id)));
    }
    let corpse = world
        .get_resource::<crate::combat::data::CombatData>()
        .and_then(|d| d.corpses.get(&net.prefab_id));
    if let Some(b) = corpse.filter(|_| parts.is_empty()) {
        parts.push(b.collider(tf.position.into(), rotation_of(world, e), owner(net.id)));
    }
    if parts.is_empty() {
        return;
    }
    let handles = parts
        .into_iter()
        .map(|c| phys.world.add_dynamic(c))
        .collect();
    world.entity_mut(e).insert(EntityColliders(handles));
}

/// port: BasePlayer.EnablePlayerCollider — `playerCollider` is disabled in the prefab (so the
/// bake has none) and enabled at runtime: the standing capsule (`GetRadius` 0.5, `GetHeight` 1.8)
/// on `Player (Server)`. TODO: RefreshColliderSize (ducked, mounted), DisablePlayerCollider on death.
fn player_collider(at: rsf_physics::Vec3, owner: Owner) -> Collider {
    let (r, h) = (rsf_antihack::PLAYER_RADIUS, rsf_antihack::player_height(false));
    Collider {
        geom: Geom::Capsule {
            a: at + rsf_physics::Vec3::UP * r,
            b: at + rsf_physics::Vec3::UP * (h - r),
            radius: r,
            physx: false,
        },
        layer: rsf_physics::layers::layer::PLAYER_SERVER,
        owner,
    }
}

/// A collider disabled in the prefab (so not in the bake) that the entity's code enables at
/// runtime and keeps placed itself (`vehicle::ballista::collider`); dropped on kill with the rest.
#[derive(Component, Debug)]
pub struct ToggledCollider(pub DynamicHandle);

/// Drops the entity's prefab and toggled colliders.
pub fn remove_colliders(world: &mut World, e: Entity) {
    remove_prefab_colliders(world, e);
    let Some(ToggledCollider(h)) = world.entity_mut(e).take::<ToggledCollider>() else { return };
    if let Some(phys) = world.get_resource::<Physics>() {
        phys.world.remove_dynamic(h);
    }
}

fn remove_prefab_colliders(world: &mut World, e: Entity) {
    let Some(EntityColliders(handles)) = world.entity_mut(e).take::<EntityColliders>() else {
        return;
    };
    if let Some(phys) = world.get_resource::<Physics>() {
        for h in handles {
            phys.world.remove_dynamic(h);
        }
    }
}

/// After a transform change: the prefab colliders follow (rebuilt; entities have few parts).
pub fn move_colliders(world: &mut World, e: Entity) {
    if world.get::<EntityColliders>(e).is_some() {
        remove_prefab_colliders(world, e);
        add_colliders(world, e);
    }
}
