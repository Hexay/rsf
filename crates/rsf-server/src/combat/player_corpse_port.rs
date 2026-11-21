//! `PlayerCorpse` leftovers (PlayerCorpse.cs:9-200): the ragdoll script, buoyancy flags, the
//! worn-item lookup. Breadth pass: unwired. Ours spawns no ragdolls (`physics.serversideragdolls`
//! off), so `CorpseRagdoll` (the `Ragdoll` component) never exists yet.

use bevy_ecs::prelude::*;
use rsf_physics::Vec3 as PVec3;

use super::corpse::PlayerCorpse;
use crate::base::flags::RESERVED6;
use crate::item::Item;

/// `CorpseRagdollScript`: the ragdoll's server state.
#[derive(Component, Debug, Clone, Copy, Default, PartialEq)]
pub struct CorpseRagdoll {
    pub kinematic: bool,
    pub active: bool,
    pub sim_on_server: bool,
}

/// `PlayerCorpse.prevLocalPos`.
#[derive(Component, Debug, Clone, Copy, Default, PartialEq)]
pub struct PrevLocalPos(pub PVec3);

/// port: PlayerCorpse.get_CorpseRagdollScript
#[crate::probe::hit]
pub fn corpse_ragdoll_script(world: &World, e: Entity) -> Option<CorpseRagdoll> {
    world.get::<CorpseRagdoll>(e).copied()
}

/// port: PlayerCorpse.set_CorpseRagdollScript
#[crate::probe::hit]
pub fn set_corpse_ragdoll_script(world: &mut World, e: Entity, r: Option<CorpseRagdoll>) {
    match r {
        Some(r) => _ = world.entity_mut(e).insert(r),
        None => _ = world.entity_mut(e).remove::<CorpseRagdoll>(),
    }
}

/// port: PlayerCorpse.CorpseIsRagdoll
#[crate::probe::hit]
pub fn corpse_is_ragdoll(world: &World, e: Entity) -> bool {
    world.get::<CorpseRagdoll>(e).is_some()
}

/// port: PlayerCorpse.PositionTickRate
#[crate::probe::hit]
pub fn position_tick_rate() -> f32 {
    0.05
}

/// port: PlayerCorpse.PositionTickFixedTime
#[crate::probe::hit]
pub fn position_tick_fixed_time() -> bool {
    true
}

/// port: PlayerCorpse.IsBuoyant — `Reserved6`.
#[crate::probe::hit]
pub fn is_buoyant(world: &World, e: Entity) -> bool {
    crate::base::flags::get(world, e) & RESERVED6 != 0
}

/// port: PlayerCorpse.BuoyancyChanged — not yet buoyant: `Reserved6` = submerged (flags update).
#[crate::probe::hit]
pub fn buoyancy_changed(world: &mut World, e: Entity, is_submerged: bool) {
    if is_buoyant(world, e) {
        return;
    }
    crate::io::grid_queue::set_flag_sent(world, e, RESERVED6, is_submerged);
}

/// `transform.localPosition`: a spawned child's `Parented` offset, else the (root) position.
fn local_position(world: &World, e: Entity) -> PVec3 {
    if let Some(p) = world.get::<crate::weapons::world_object::Parented>(e) {
        return p.local_pos;
    }
    world.get::<crate::entity::Transform>(e).map_or(PVec3::ZERO, |t| t.position.into())
}

/// port: PlayerCorpse.BecomeActive — the ragdoll wakes; `prevLocalPos` = local position.
#[crate::probe::hit]
pub fn become_active(world: &mut World, e: Entity) {
    let Some(mut r) = world.get_mut::<CorpseRagdoll>(e) else { return };
    r.active = true;
    r.kinematic = false;
    let p = local_position(world, e);
    world.entity_mut(e).insert(PrevLocalPos(p));
}

/// port: PlayerCorpse.BecomeInactive
#[crate::probe::hit]
pub fn become_inactive(world: &mut World, e: Entity) {
    if let Some(mut r) = world.get_mut::<CorpseRagdoll>(e) {
        r.active = false;
        r.kinematic = true;
    }
}

/// port: PlayerCorpse.OnPhysicsNeighbourChanged
#[crate::probe::hit]
pub fn on_physics_neighbour_changed(world: &mut World, e: Entity) {
    become_active(world, e);
}

/// port: PlayerCorpse.SleepCheck — a kinematic ragdoll with nothing 0.25 m below its centre
/// wakes; a moving one that barely moved (and the rigidbody and buoyancy let it) sleeps.
/// `rb_sleeping` = `rigidBody.IsSleeping()`, `buoyancy_should_wake` = `buoyancy.ShouldWake()`.
#[crate::probe::hit]
pub fn sleep_check(world: &mut World, e: Entity, rb_sleeping: bool, buoyancy_should_wake: bool) {
    let Some(r) = corpse_ragdoll_script(world, e) else { return };
    let here = local_position(world, e);
    if r.kinematic {
        let c = crate::entity::bounds::center_point(world, e);
        let own = world.get::<crate::entity::Networkable>(e).map(|n| n.id.0);
        let grounded = crate::physics::game_port::trace_realm(world, c, rsf_physics::v3(0.0, -1.0, 0.0), 0.0, 0.25, -928_830_701, own).is_some();
        if !grounded {
            become_active(world, e);
        }
    } else {
        let prev = world.get::<PrevLocalPos>(e).map_or(PVec3::ZERO, |p| p.0);
        if !rb_sleeping && !buoyancy_should_wake && crate::math::unity::sqr_magnitude(here - prev) < 0.1 {
            become_inactive(world, e);
        }
    }
    world.entity_mut(e).insert(PrevLocalPos(here));
}

/// port: PlayerCorpse.BuoyancySleep — a ragdoll sleeps itself (true); None = `base.BuoyancySleep`.
#[crate::probe::hit]
pub fn buoyancy_sleep(world: &mut World, e: Entity, rb_sleeping: bool) -> Option<bool> {
    if !corpse_is_ragdoll(world, e) {
        return None;
    }
    if !rb_sleeping {
        become_inactive(world, e);
    }
    Some(true)
}

/// port: PlayerCorpse.BuoyancyWake — None = `base.BuoyancyWake`.
#[crate::probe::hit]
pub fn buoyancy_wake(world: &mut World, e: Entity) -> Option<bool> {
    if !corpse_is_ragdoll(world, e) {
        return None;
    }
    become_active(world, e);
    Some(true)
}

/// port: PlayerCorpse.IsWornItemPresent — the first item of that definition in a container of
/// `containerVolume` 2 (wear).
#[crate::probe::hit]
pub fn is_worn_item_present(c: &PlayerCorpse, item_def_id: i32) -> Option<&Item> {
    c.containers.iter().filter(|k| k.volume == 2).flat_map(|k| k.items.iter()).find(|i| i.itemid == item_def_id)
}

/// port: PlayerCorpse.ServerInit — after base: a ragdoll (a save's) simulates on the server and
/// `InvokeRandomized(SleepCheck, 5, 10, Random.Range(-1, 1))`; true = the caller schedules it.
/// TODO(exact): the Buoyancy hookup (`SubmergedChanged = BuoyancyChanged`) and the invoke's draw.
#[crate::probe::hit]
pub fn server_init(world: &mut World, e: Entity) -> bool {
    let Some(mut r) = world.get_mut::<CorpseRagdoll>(e) else { return false };
    r.sim_on_server = true;
    true
}

/// port: PlayerCorpse.ServerInitCorpse — the pose: a ragdoll at the death position (identity when
/// the player slept), else the player's centre and `eyes.bodyRotation` (`corpse::create` is the
/// live, non-ragdoll copy). TODO(exact): `bonePosData` skeleton copy, the spawn group.
#[crate::probe::hit]
pub fn server_init_corpse_pose(ragdoll: bool, pos_on_death: PVec3, rot_on_death: rsf_physics::Quat, slept: bool, parent_center: PVec3, body_rotation: rsf_physics::Quat) -> (PVec3, rsf_physics::Quat) {
    if ragdoll {
        (pos_on_death, if slept { rsf_physics::Quat::IDENTITY } else { rot_on_death })
    } else {
        (parent_center, body_rotation)
    }
}
