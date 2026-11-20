//! `CargoShipContainer`: a harbor crane's container — its dressing variant (drawn at spawn,
//! saved), the Targeted / Descending (hurt collider) flags, and the pose the crane moves it by.

use bevy_ecs::prelude::*;
use rsf_physics::vanilla::{Bounds, Obb};
use rsf_physics::{Quat, Vec3 as PVec3, v3};

use super::data::{CraneData, Stack};
use crate::base::flags::{RESERVED1, RESERVED2};
use crate::deployable::ctx;
use crate::entity::NetId;

/// `ReplenishContainers`' `Vis.Entities` mask over a stack slot.
const BLOCK_MASK: i32 = 1_218_685_185;
/// `ContainerSize`
const SIZE: f32 = 3.0;

#[derive(Component, Debug, Clone, Copy, Default)]
pub struct Container {
    /// `dressingVariant`
    pub variant: i32,
}

/// port: CargoShipContainer.ServerInit — PreInitShared's `AssignVariant` draw (a loaded one
/// keeps its save's), the position tick.
#[crate::probe::hit]
pub fn server_init(world: &mut World, e: Entity) {
    if !super::super::super::is(world, e, "CargoShipContainer") || world.get::<Container>(e).is_some() {
        return;
    }
    let saved = world.get::<crate::entity::saved::Restored>(e).and_then(|r| r.0.cargo_ship_container.as_deref().map(|c| c.dressing_variant));
    let variant = match saved {
        Some(v) => v,
        None => assign_variant(world),
    };
    world.entity_mut(e).insert(Container { variant });
    crate::item_physics::net_position::start_synced(world, e);
}

/// port: CargoShipContainer.AssignVariant
#[crate::probe::hit]
fn assign_variant(world: &mut World) -> i32 {
    let n = world.resource::<CraneData>().container_variants;
    crate::rand::range_int(world, "CargoShipContainer.AssignVariant", 0, n)
}

/// port: CargoShipContainer.Save
#[crate::probe::hit]
pub fn save(world: &World, e: Entity, msg: &mut rsf_proto::generated::protobuf::Entity) {
    let Some(c) = world.get::<Container>(e) else { return };
    msg.cargo_ship_container = Some(Box::new(rsf_proto::generated::protobuf::CargoShipContainer { dressing_variant: c.variant }));
}

/// port: CargoShipContainer.SetTargeted
#[crate::probe::hit]
pub fn set_targeted(world: &mut World, e: Entity, state: bool) {
    ctx::set(world, e, RESERVED2, state);
}

/// port: CargoShipContainer.ToggleHurtCollider
#[crate::probe::hit]
pub fn toggle_hurt_collider(world: &mut World, e: Entity, state: bool) {
    ctx::set(world, e, RESERVED1, state);
}

/// ReplenishContainers' `SpawnContainerOnStack`: the slot `size` containers up, unless full or
/// something on `BLOCK_MASK` overlaps its (0.8-scaled) box; the new container's net id.
pub fn spawn_on_stack(world: &mut World, stack: &Stack, size: i32) -> Option<NetId> {
    let d = world.resource::<CraneData>();
    if size >= d.max_stack || size >= stack.max {
        return None;
    }
    let path = d.container_prefab.clone();
    let mut position = stack.position;
    position.y += size as f32 * SIZE;
    let half = v3(4.5, 1.5, 1.5);
    let obb = Obb::new(position, PVec3::ONE, stack.rotation, Bounds::from_size(v3(0.0, 1.5, 0.0), v3(half.x * 0.8, half.y * 0.8, half.z * 0.8)));
    let blocked = world.get_resource::<crate::physics::Physics>().is_some_and(|p| {
        !crate::building::vis::colliders(p, &crate::building::geom::obb_volume(&obb), BLOCK_MASK).is_empty()
    });
    if blocked {
        return None;
    }
    let prefab = world.resource::<crate::truth::Prefabs>().id_of(&path)?;
    let e = crate::entity::spawn::create_entity_rotated(world, prefab, position.into(), stack.rotation)?;
    world.get::<crate::entity::Networkable>(e).map(|n| n.id)
}

/// The container's world pose (`transform.position` / `rotation`).
pub fn pose(world: &World, e: Entity) -> (PVec3, Quat) {
    if let Some(p) = crate::children::parenting::world_pose(world, e) {
        return p;
    }
    let p = world.get::<crate::entity::Transform>(e).map_or(PVec3::ZERO, |t| t.position.into());
    (p, crate::entity::bounds::transform_rotation(world, e))
}

/// `transform.SetPositionAndRotation` in world space (a parented container keeps it as a local
/// pose under the ship): colliders follow, the position tick sends it.
pub fn set_pose(world: &mut World, e: Entity, pos: PVec3, rot: Quat) {
    if crate::children::parenting::set_world_pose(world, e, pos, rot).is_none() {
        crate::children::parenting::set_pose(world, e, pos, rot);
    }
    moved(world, e);
}

/// `transform.position` in world space: a parented container keeps its local rotation.
pub fn set_position(world: &mut World, e: Entity, pos: PVec3) {
    if crate::children::parenting::set_world_position(world, e, pos).is_none() {
        let rot = crate::entity::bounds::transform_rotation(world, e);
        crate::children::parenting::set_pose(world, e, pos, rot);
    }
    moved(world, e);
}

/// Colliders follow, the position tick sends it.
fn moved(world: &mut World, e: Entity) {
    crate::entity::colliders::move_colliders(world, e);
    if let Some(mut t) = world.get_mut::<crate::item_physics::net_position::PositionTick>(e) {
        t.changed = true;
    }
}

/// port: CargoShipContainer.ShouldInheritNetworkGroup — set down on a ship, it keeps its grid cell.
#[crate::probe::hit(vector = should_inherit_network_group_vector)]
pub fn should_inherit_network_group() -> bool {
    false
}

fn should_inherit_network_group_vector(world: &mut World, v: &crate::vector::Vector) -> Result<Option<crate::vector::Json>, String> {
    use crate::vector::FromProbe;
    let e = Entity::from_probe(&mut crate::vector::Cx::new(world, v), "this")?;
    world.get::<Container>(e).ok_or("no Container")?;
    Ok(crate::vector::ret_json(world, Some(crate::probe::V::Bool(should_inherit_network_group()))))
}

/// `bounds.max.y` and `bounds.size.y` of the container prefab.
pub fn heights(world: &World) -> (f32, f32) {
    let (c, s) = world.resource::<CraneData>().container_bounds;
    (c.y + s.y * 0.5, s.y)
}
