//! A `DroppedItem` under a moving parent: `OnParentChanging`, `SleepCheck`, `BecomeActive` / `BecomeInactive` and
//! `OnParentRemoved`. What parents it: `parent::trigger`.
//! Inactive (kinematic, on a layer that collides with nothing) it has no body here and hangs on its parent's pose.

use bevy_ecs::prelude::*;
use rsf_physics::Vec3;

use super::ItemBody;
use super::valid_position::LastGood;
use crate::base::flags::{self, RESERVED1};
use crate::children::{parent_of, parenting};
use crate::entity::invoke::Invoke;
use crate::entity::world_item::WorldItem;
use crate::entity::{Networkable, Transform, bounds, invoke_lockstep};
use crate::parent::trigger::Contacts;
use crate::physics::{Physics, game_port::trace_realm};

pub const SLEEP_CHECK: &str = "DroppedItem.SleepCheck";
/// `SLEEP_CHECK_FREQUENCY` and the random part of its `InvokeRandomized`.
const SLEEP_EVERY: f32 = 11.0;
const SLEEP_FIRST: f32 = 5.5;
const SLEEP_RANDOM: f32 = 1.1;
/// `SleepCheck`'s and `OnParentRemoved`'s trace masks.
const UNDER_MASK: i32 = -928_830_719;
const GROUND_MASK: i32 = 161_546_240;

/// `DroppedItem`'s own state.
#[derive(Debug, Clone, Default)]
pub struct Dropped {
    /// `lastGood…`; `None`: `!hasLastPos`.
    pub last_good: Option<LastGood>,
    /// `Rigidbody.isKinematic`
    pub kinematic: bool,
    prev_local: Vec3,
    /// `BaseEntity.triggers`' parenting ones.
    pub contacts: Contacts,
}

fn local_position(world: &World, e: Entity) -> Option<Vec3> {
    match parenting::local_pose_of(world, e) {
        Some((p, _)) => Some(p),
        None => world.get::<Transform>(e).map(|t| t.position.into()),
    }
}

pub fn is_kinematic(world: &World, e: Entity) -> bool {
    world.get::<WorldItem>(e).is_some_and(|w| w.3.kinematic)
}

fn stuck(world: &World, e: Entity) -> bool {
    flags::has(world, e, RESERVED1)
}

/// Whether the parent has a Rigidbody the simulation moves; under any other the child's body goes with the transform.
/// TODO(exact): the prefab's `isKinematic`; a boat made kinematic at run time counts as dynamic
fn on_dynamic(world: &World, parent: Entity) -> bool {
    let Some(n) = world.get::<Networkable>(parent) else { return false };
    let prefabs = world.resource::<crate::truth::Prefabs>();
    prefabs.get(n.prefab_id).and_then(|p| p.components.root_body()).is_some_and(|b| !b.kinematic)
}

fn velocity(world: &World, e: Entity) -> Option<(Vec3, Vec3)> {
    #[cfg(feature = "physx")]
    if let Some(v) = super::physx::velocities(world, e) {
        return Some(v);
    }
    world.get::<ItemBody>(e).map(|b| (b.velocity, Vec3::ZERO))
}

fn set_velocity(world: &mut World, e: Entity, v: Vec3, w: Vec3) {
    #[cfg(feature = "physx")]
    super::physx::set_velocities(world, e, v, w);
    #[cfg(not(feature = "physx"))]
    let _ = w;
    if let Some(mut b) = world.get_mut::<ItemBody>(e) {
        b.velocity = v;
    }
}

/// `BaseEntity.OnParentChanging`: a body under a parent without a moving Rigidbody has its velocity in that parent's space.
fn shift_velocity(world: &mut World, e: Entity, old: Option<Entity>, new: Option<Entity>) {
    if let Some((mut v, w)) = velocity(world, e).filter(|_| !is_kinematic(world, e)) {
        let before = v;
        if let Some(o) = old.filter(|&o| !on_dynamic(world, o)) {
            v = v + crate::deployable::sam::velocity::world_velocity(world, o);
        }
        if let Some(n) = new.filter(|&n| !on_dynamic(world, n)) {
            v = v - crate::deployable::sam::velocity::world_velocity(world, n);
        }
        if v != before {
            set_velocity(world, e, v, w);
        }
    }
}

/// port: DroppedItem.OnParentChanging, with BaseEntity's.
#[crate::probe::hit]
fn on_dropped_parent_changing(world: &mut World, e: Entity, old: Option<Entity>, new: Option<Entity>) {
    shift_velocity(world, e, old, new);
    if new.is_some() && new != old {
        on_parented(world, e);
    } else if new.is_none() && old.is_some() {
        on_unparented(world, e);
    }
}

/// Every `SetParent` passes here; only a world item reaches the tagged fn.
pub fn on_parent_changing(world: &mut World, e: Entity, old: Option<Entity>, new: Option<Entity>) {
    if world.get::<WorldItem>(e).is_some() {
        on_dropped_parent_changing(world, e, old, new);
    } else if world.get::<Contacts>(e).is_some() {
        shift_velocity(world, e, old, new);
    }
}

/// `DroppedItem.ServerInit`'s `prevLocalPos`.
pub fn server_init(world: &mut World, e: Entity) {
    let Some(at) = local_position(world, e) else { return };
    if let Some(mut w) = world.get_mut::<WorldItem>(e) {
        w.3.prev_local = at;
    }
}

fn forget_last_good(world: &mut World, e: Entity) {
    if let Some(mut w) = world.get_mut::<WorldItem>(e) {
        w.3.last_good = None;
    }
}

/// port: DroppedItem.OnParented
#[crate::probe::hit]
pub fn on_parented(world: &mut World, e: Entity) {
    if stuck(world, e) || super::world_model::model_of(world, e).is_none() {
        return;
    }
    forget_last_good(world, e);
    let random = crate::rand::range(world, "DroppedItem.OnParented", -SLEEP_RANDOM, SLEEP_RANDOM);
    invoke_lockstep::invoke_randomized(world, e, Invoke::ItemSleepCheck, SLEEP_FIRST, SLEEP_EVERY, random);
}

/// port: DroppedItem.OnUnparented
#[crate::probe::hit]
fn on_unparented(world: &mut World, e: Entity) {
    invoke_lockstep::cancel(world, e, Invoke::ItemSleepCheck);
    forget_last_good(world, e);
}

/// The `SleepCheck` invoke's run. TODO(exact): the repeat's random is `OnParented`'s own draw in vanilla
pub fn sleep_check_due(world: &mut World, e: Entity) {
    invoke_lockstep::rearm_randomized(world, e, Invoke::ItemSleepCheck, SLEEP_EVERY, (SLEEP_CHECK, SLEEP_RANDOM));
    sleep_check(world, e);
}

/// `childCollider.bounds.extents.Max()`
fn max_extent(world: &World, e: Entity) -> Option<f32> {
    let model = super::world_model::model_of(world, e)?;
    let (pos, rot) = bounds::world_frame(world, e);
    let parts = world.get_resource::<Physics>()?.world_models.placed_parts(model, pos, rot, Vec3::ONE);
    let b = parts.first()?.geom.aabb();
    let half = (b.max - b.min) * 0.5;
    Some(half.x.max(half.y).max(half.z))
}

/// port: DroppedItem.SleepCheck
/// TODO(exact): vanilla keeps the first `maxBoundsExtent` it takes; this one is of the item as it lies
#[crate::probe::hit]
fn sleep_check(world: &mut World, e: Entity) {
    if parent_of(world, e).is_none() || stuck(world, e) {
        return;
    }
    let Some(prev) = world.get::<WorldItem>(e).map(|w| w.3.prev_local) else { return };
    let Some(at) = local_position(world, e) else { return };
    if is_kinematic(world, e) {
        let own = world.get::<Networkable>(e).map(|n| n.id.0);
        let centre = bounds::world_bounds(world, e).map(|b| b.position);
        if let Some((from, extent)) = centre.zip(max_extent(world, e))
            && trace_realm(world, from, Vec3::UP * -1.0, 0.0, extent + 0.1, UNDER_MASK, own).is_none()
        {
            become_active(world, e);
        }
    } else {
        let d = at - prev;
        if d.x * d.x + d.y * d.y + d.z * d.z < 0.075 {
            become_inactive(world, e);
        }
    }
    let now = local_position(world, e).unwrap_or(at);
    if let Some(mut w) = world.get_mut::<WorldItem>(e) {
        w.3.prev_local = now;
    }
}

/// port: DroppedItem.BecomeActive — TODO(exact): its `CheckUnderwaterStatus` and drag wait for the next check
#[crate::probe::hit]
pub(super) fn become_active(world: &mut World, e: Entity) {
    let (v, w) = match parent_of(world, e).filter(|&p| on_dynamic(world, p)) {
        Some(p) => (crate::deployable::sam::velocity::world_velocity(world, p), parent_spin(world, p)),
        None => (Vec3::ZERO, Vec3::ZERO),
    };
    let Some(at) = local_position(world, e) else { return };
    settle_in_parent(world, e);
    let Some(mut item) = world.get_mut::<WorldItem>(e) else { return };
    item.3.kinematic = false;
    item.3.prev_local = at;
    super::insert_body(world, e, v, w);
    forget_last_good(world, e);
}

fn parent_spin(world: &World, parent: Entity) -> Vec3 {
    #[cfg(feature = "physx")]
    if let Some((_, w)) = super::physx::velocities(world, parent) {
        return w;
    }
    let _ = (world, parent);
    Vec3::ZERO
}

/// port: DroppedItem.BecomeInactive (`remove_rb_on_sleep` off)
#[crate::probe::hit]
pub fn become_inactive(world: &mut World, e: Entity) {
    if let Some(mut w) = world.get_mut::<WorldItem>(e) {
        w.3.kinematic = true;
    }
    world.entity_mut(e).remove::<ItemBody>();
    #[cfg(feature = "physx")]
    super::physx::drop_body(world, e);
}

/// `Transform` of a parented item takes the pose its parent gives it.
fn settle_in_parent(world: &mut World, e: Entity) {
    if let Some((pos, rot)) = parenting::world_pose(world, e) {
        parenting::set_pose(world, e, pos, rot);
    }
}

/// Every entity a `TriggerParent` can hold by its body, under a parent.
type InParent = (Or<(With<WorldItem>, With<Contacts>)>, With<crate::weapons::world_object::Parented>);

fn parented_bodies(world: &mut World) -> Vec<Entity> {
    let mut v: Vec<(u64, Entity)> = crate::entity::net_cached::with_query::<(Entity, &Networkable), InParent, _>(world, |q, w| {
        q.iter(w).map(|(e, n)| (n.id.0, e)).collect()
    });
    v.sort_unstable();
    v.into_iter().map(|(_, e)| e).collect()
}

/// Before a fixed step: an item goes with a parent the simulation doesn't move, and lies on any parent while it has no
/// awake body of its own (`Physics.SyncTransforms`).
pub fn carry(world: &mut World) {
    for e in parented_bodies(world) {
        let Some(p) = parent_of(world, e) else { continue };
        let asleep = velocity(world, e).is_none() || super::is_sleeping(world, e);
        if !asleep && on_dynamic(world, p) {
            continue;
        }
        let Some((pos, rot)) = parenting::world_pose(world, e) else { continue };
        if world.get::<Transform>(e).is_none_or(|t| Vec3::from(t.position) == pos) {
            continue;
        }
        parenting::set_pose(world, e, pos, rot);
        #[cfg(feature = "physx")]
        super::physx::move_body(world, e, pos, rot);
    }
}

/// After the step: what a body's own world pose is in its parent's space.
pub fn after_step(world: &mut World) {
    for e in parented_bodies(world) {
        if velocity(world, e).is_none() || super::is_sleeping(world, e) {
            continue;
        }
        let Some(pos) = world.get::<Transform>(e).map(|t| Vec3::from(t.position)) else { continue };
        let rot = super::valid_position::pose(world, e).1;
        parenting::set_world_pose(world, e, pos, rot);
    }
    // a parent the step moved: its Transform's children are there at once
    carry(world);
}

/// port: DroppedItem.OnParentRemoved
#[crate::probe::hit]
pub fn on_parent_removed(world: &mut World, e: Entity) {
    settle_in_parent(world, e);
    let (mut pos, rot) = bounds::world_frame(world, e);
    parenting::set_parent(world, e, None, 0, true, false);
    let hit = trace_realm(world, pos + Vec3::UP * 2.0, Vec3::UP * -1.0, 0.0, 2.0, GROUND_MASK, None);
    if hit.is_some_and(|h| pos.y < h.point.y) {
        pos = pos + Vec3::UP * 1.5;
    }
    parenting::set_pose(world, e, pos, rot);
    #[cfg(feature = "physx")]
    super::physx::move_body(world, e, pos, rot);
    super::stick::unstick(world, e);
    // Gotcha: one that SleepCheck made kinematic and that wasn't stuck stays hanging where its parent died, as in vanilla
    crate::entity::world_item::start_despawn(world, e);
}
