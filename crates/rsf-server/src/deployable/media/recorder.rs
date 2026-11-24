//! A thrown cassette recorder (`DeployedRecorder`) sticks where its body first lands.

use bevy_ecs::prelude::*;
use rsf_physics::Vec3 as PVec3;

use crate::children::bone_id::HitCollider;
use crate::entity::Transform;
use crate::weapons::explosive::stick::{is_own_child, place_on, through_explosive};
use crate::weapons::flight::Body;

/// Whether `e`'s prefab is a `DeployedRecorder`.
pub fn is_recorder(world: &World, e: Entity) -> bool {
    world
        .get::<crate::entity::Networkable>(e)
        .and_then(|n| world.resource::<crate::truth::Prefabs>().get(n.prefab_id))
        .is_some_and(|p| p.is("DeployedRecorder"))
}

/// port: DeployedRecorder.OnCollision — `DoCollisionStick` with the first contact.
/// port: DeployedRecorder.DoCollisionStick
#[crate::probe::hit]
pub fn on_collision(world: &mut World, e: Entity, h: &rsf_physics::Hit, target: Option<Entity>) {
    let c = HitCollider::of(world, h.collider);
    do_stick(world, e, h.point, h.normal, target, c);
}

/// port: DeployedRecorder.DoStick — as `TimedExplosive.DoStick` (stick::place_on), but on any
/// entity or none: motion off first, and nothing hit (terrain) still takes the contact pose and
/// `SetParent(null, closest)`. No SetJustAttacked, no stick effect.
#[crate::probe::hit]
pub fn do_stick(world: &mut World, e: Entity, position: PVec3, normal: PVec3, ent: Option<Entity>, collider: Option<HitCollider>) {
    let (target, position) = match ent {
        Some(t) => match through_explosive(world, t, position) {
            Some((t, p)) => (Some(t), p),
            None => return,
        },
        None => (None, position),
    };
    if let Some(mut b) = world.get_mut::<Body>(e) {
        b.stop();
    }
    match target {
        Some(t) if is_own_child(world, e, t) => {}
        Some(t) => place_on(world, e, position, normal, t, collider),
        None => {
            let up = crate::entity::bounds::rotation_of(world, e).rotate(PVec3::UP);
            let rotation = crate::weapons::world_object::euler_of(crate::building::geom::look_rotation(normal, up));
            world.entity_mut(e).insert(Transform { position: position.into(), rotation: rotation.into() });
            let closest = world.resource::<crate::truth::StringPool>().get("closest");
            crate::children::parenting::set_parent(world, e, None, closest, true, false);
        }
    }
}
