//! The rider's `playerServerCollider`: a capsule disabled in the prefab, on while the gun is
//! mounted. It hangs under the mount anchor (the mortar's under its yaw node), so it is re-placed
//! whenever the gun's pose is committed.

use bevy_ecs::prelude::*;
use rsf_physics::math::px_bounds::PxShape;
use rsf_physics::{Collider, Geom, Vec3, v3};

use super::Gun;
use super::pose::{chain, transform_point};
use crate::entity::Networkable;
use crate::entity::colliders::{ToggledCollider, owner};
use crate::math::unity::{self as u, transform};
use crate::physics::Physics;

/// port: BallistaGun.TogglePlayerServerCollider
#[crate::probe::hit]
pub fn toggle(world: &mut World, e: Entity, active: bool) {
    let Some(phys) = world.get_resource::<Physics>().cloned() else { return };
    if let Some(ToggledCollider(h)) = world.entity_mut(e).take::<ToggledCollider>() {
        phys.world.remove_dynamic(h);
    }
    if !active {
        return;
    }
    let Some(collider) = placed(world, e) else { return };
    let h = crate::entity::collider_bodies::add(world, e, &phys, collider);
    world.entity_mut(e).insert(ToggledCollider(h));
}

/// Moves an enabled collider to the gun's current pose.
pub fn sync(world: &World, e: Entity) {
    let (Some(ToggledCollider(h)), Some(phys)) = (world.get::<ToggledCollider>(e), world.get_resource::<Physics>())
    else {
        return;
    };
    if let Some(c) = placed(world, e) {
        phys.world.set_dynamic_geom(*h, c.geom, c.px);
    }
}

/// The capsule at the gun's pose (prefab scales are one: no lossy scale).
fn placed(world: &World, e: Entity) -> Option<Collider> {
    let gun = world.get::<Gun>(e)?;
    let net = world.get::<Networkable>(e)?;
    let k = gun.def.nodes.player_collider.as_ref()?;
    let c = chain(world, e, gun, k.node);
    let center = transform_point(&c, k.center);
    let axis = match k.direction {
        0 => v3(1.0, 0.0, 0.0),
        1 => v3(0.0, 1.0, 0.0),
        _ => v3(0.0, 0.0, 1.0),
    };
    let q = transform::world_rotation(&c);
    let half: Vec3 = u::rotate(q, axis) * (k.height * 0.5 - k.radius).max(0.0);
    let half_axis = rsf_physics::library::static_capsule_axis(q, k.direction, k.height * 0.5 - k.radius);
    Some(Collider {
        geom: Geom::Capsule { a: center - half, b: center + half, radius: k.radius, physx: None },
        layer: k.layer as u8,
        owner: owner(net.id),
        px: Some(PxShape::Capsule { p: center, half_axis, radius: k.radius }),
    })
}
