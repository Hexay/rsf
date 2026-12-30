//! `DroppedItem.CheckValidPosition`: a thin or fast body slips through the ground in vanilla's PhysX too
//! (docs/server/PHYSX.md § Through the ground); each position tick puts it back.

use bevy_ecs::prelude::*;
use rsf_physics::{Quat, Vec3};

use super::ItemBody;
use crate::base::flags::{self, RESERVED3};
use crate::children::{parent_of, parenting};
use crate::entity::bounds::world_frame;
use crate::entity::world_item::WorldItem;
use crate::entity::{Networkable, Transform};
use crate::math::unity::{euler_angles, magnitude, normalized_v};
use crate::physics::Physics;

/// `smallVerticalOffset`
const LIFT: Vec3 = Vec3 { x: 0.0, y: 0.05, z: 0.0 };

/// `lastGoodColliderCentre`, `lastGoodPos` and `lastGoodRot`, in the space of `parentRef`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LastGood {
    centre: Vec3,
    pos: Vec3,
    rot: Quat,
    parent: Option<Entity>,
}

pub(super) fn pose(world: &World, e: Entity) -> (Vec3, Quat) {
    #[cfg(feature = "physx")]
    if let Some(p) = super::physx::live_pose(world, e) {
        return p;
    }
    world_frame(world, e)
}

/// port: DroppedItem.GetColliderCentre — `None`: its world model has no collider. In world space; [`good_now`] takes
/// it into the parent's.
#[crate::probe::hit]
fn collider_centre(world: &World, e: Entity, (pos, rot): (Vec3, Quat)) -> Option<Vec3> {
    let model = super::world_model::model_of(world, e)?;
    let parts = world.get_resource::<Physics>()?.world_models.placed_parts(model, pos, rot, Vec3::ONE);
    // TODO(exact): GetComponentInChildren's first collider, a trigger included
    let b = parts.first()?.geom.aabb();
    Some((b.min + b.max) * 0.5 + LIFT)
}

/// TODO(exact): the parent's matrices are taken as a pose (no scale)
fn good_now(world: &World, e: Entity) -> Option<LastGood> {
    let (pos, rot) = pose(world, e);
    let centre = collider_centre(world, e, (pos, rot))?;
    let Some((parent, (lp, lr))) = parent_of(world, e).zip(parenting::local_pose_of(world, e)) else {
        return Some(LastGood { centre, pos, rot, parent: None });
    };
    Some(LastGood { centre: crate::parent::to_local(world, parent, centre), pos: lp, rot: lr, parent: Some(parent) })
}

/// `hasLastPos = false` and a check, as `PostInitShared` and `SettleOnGround` do: where `e` is now is good.
pub fn start(world: &mut World, e: Entity) {
    if world.get::<WorldItem>(e).is_none() {
        return;
    }
    let good = good_now(world, e);
    if let Some(mut w) = world.get_mut::<WorldItem>(e) {
        w.3.last_good = good;
    }
}

/// port: DroppedItem.OnPositionalNetworkUpdate
#[crate::probe::hit]
fn on_dropped_item(world: &mut World, e: Entity) {
    if !flags::has(world, e, RESERVED3) {
        check(world, e);
    }
}

/// Every positional update passes here; only a world item reaches the tagged fn.
pub fn on_positional_network_update(world: &mut World, e: Entity) {
    if world.get::<WorldItem>(e).is_some() {
        on_dropped_item(world, e);
    }
}

/// port: DroppedItem.CheckValidPosition
#[crate::probe::hit]
fn check(world: &mut World, e: Entity) {
    if !has_body(world, e) {
        return;
    }
    let Some(now) = good_now(world, e) else { return };
    let own = world.get::<Networkable>(e).map(|n| n.id.0);
    let last = world.get::<WorldItem>(e).and_then(|w| w.3.last_good).filter(|l| l.parent == now.parent);
    let in_world = |c: Vec3| now.parent.map_or(c, |p| crate::parent::to_world(world, p, c));
    let through = last.and_then(|l| {
        let from = in_world(l.centre);
        let d = in_world(now.centre) - from;
        let hit = crate::physics::game_port::trace_realm(world, from, normalized_v(d), 0.0, magnitude(d), super::MASK, own)?;
        Some((l, hit.owner))
    });
    match through {
        Some((l, owner)) => {
            put_back(world, e, &l);
            stop(world, e, now.parent, owner);
        }
        None => {
            if let Some(mut w) = world.get_mut::<WorldItem>(e) {
                w.3.last_good = Some(now);
            }
        }
    }
}

/// `hitInfo.rigidbody`: a parented item that went through a body keeps its velocity, and is made kinematic when the
/// body is its parent's or stands on it. Any other stops.
fn stop(world: &mut World, e: Entity, parent: Option<Entity>, owner: u64) {
    let hit = world.resource::<crate::entity::NetIndex>().0.get(&crate::entity::NetId(owner)).copied().filter(|_| owner != 0);
    if let Some((parent, hit)) = parent.zip(hit)
        && has_rigidbody(world, hit)
    {
        if hit == parent || crate::vehicle::ballista::pose::root_parent(world, hit) == parent {
            super::parented::become_inactive(world, e);
        }
        return;
    }
    if let Some(mut b) = world.get_mut::<ItemBody>(e) {
        b.velocity = Vec3::ZERO;
    }
    #[cfg(feature = "physx")]
    {
        let (pos, rot) = world_frame(world, e);
        super::physx::stop_at(world, e, pos, rot);
    }
}

/// `Collider.attachedRigidbody`: the entity's own or one above it.
/// TODO(exact): prefab bodies at the root only
fn has_rigidbody(world: &World, e: Entity) -> bool {
    let prefabs = world.resource::<crate::truth::Prefabs>();
    let mut at = Some(e);
    while let Some(x) = at {
        if world.get::<Networkable>(x).and_then(|n| prefabs.get(n.prefab_id)).is_some_and(|p| p.components.root_body().is_some()) {
            return true;
        }
        at = parent_of(world, x);
    }
    false
}

/// The last good local pose, `LIFT` up in the parent's axes. Gotcha: no `hasChanged` for the tick:
/// `NetworkPositionTick` clears it after this.
fn put_back(world: &mut World, e: Entity, l: &LastGood) {
    let local = l.pos + LIFT;
    if let Some(p) = l.parent {
        let (at, turn) = crate::parent::frame(world, p);
        parenting::set_world_pose(world, e, at + turn.rotate(local), turn.mul_native(l.rot));
    } else {
        if let Some(mut tf) = world.get_mut::<Transform>(e) {
            tf.position = local.into();
            tf.rotation = euler_angles(l.rot).into();
        }
        crate::entity::colliders::move_colliders(world, e);
    }
    #[cfg(feature = "physx")]
    {
        let (pos, rot) = if l.parent.is_some() { world_frame(world, e) } else { (local, l.rot) };
        super::physx::move_body(world, e, pos, rot);
    }
}

fn has_body(world: &World, e: Entity) -> bool {
    #[cfg(feature = "physx")]
    if super::physx::has_body(world, e) {
        return true;
    }
    world.get::<ItemBody>(e).is_some()
}
