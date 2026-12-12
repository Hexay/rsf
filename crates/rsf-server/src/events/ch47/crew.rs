//! What the CH47 carries: its gunners (`SpawnScientists`, mounted on the seat nearest a metre ahead
//! of their eyes), the dismount on landing, `DelayedKill`, the anger invokes (the riders' brain
//! toggles), the drop door and the locked crate.

use bevy_ecs::prelude::*;
use rsf_physics::{Vec3 as PVec3, v3};

use super::{Ch47, Timer, cancel, timer};
use crate::events::heli::flight::distance;
use crate::vehicle::mount::mounted_on;

/// `mountPoints.Count`
const MOUNT_POINTS: i32 = 12;
/// HackableLockedCrate.LandCheck's ray mask.
const LAND_MASK: i32 = 1084293377;

/// port: CH47HelicopterAIController.CheckSpawnScientists
#[crate::probe::hit]
pub fn check_spawn_scientists(world: &mut World, e: Entity) {
    let t = if crate::entity::valid_bounds::test(world, e) { Timer::SpawnScientists } else { Timer::CheckSpawnScientists };
    timer(world, e, t, 2.0);
}

/// port: CH47HelicopterAIController.SpawnScientists — landing: `dismountablePrefab`s by the zone's
/// dropoff scale; else four `scientistPrefab`s ahead; one behind either way.
#[crate::probe::hit]
pub fn spawn_scientists(world: &mut World, e: Entity) {
    let Some(h) = world.get::<Ch47>(e).cloned() else { return };
    let fwd = super::flight::forward(&h);
    let ahead = if h.should_land {
        let scale = super::brain::closest_landing_zone(world, h.landing_target).map_or(1.0, |z| z.dropoff_scale);
        crate::math::mathf::floor_to_int((MOUNT_POINTS - 2) as f32 * scale)
    } else {
        4
    };
    for at in std::iter::repeat_n(h.pos + fwd * 10.0, ahead.max(0) as usize).chain([h.pos - fwd * 15.0]) {
        if h.should_land {
            spawn_passenger(world, e, at);
        } else {
            spawn_internal(world, e, at, Passenger::Scientist);
        }
    }
}

/// Which GameObjectRef SpawnInternal got (`prefab == scientistPrefab` is reference equality).
#[derive(Clone, Copy, PartialEq)]
enum Passenger {
    Scientist,
    Dismountable,
}

/// port: CH47HelicopterAIController.SpawnPassenger
#[crate::probe::hit]
fn spawn_passenger(world: &mut World, e: Entity, spawn_pos: PVec3) {
    spawn_internal(world, e, spawn_pos, Passenger::Dismountable);
}

/// port: CH47HelicopterAIController.SpawnInternal (HumanNPC branch) — spawned, then
/// `BaseVehicle.AttemptMount`.
#[crate::probe::hit]
fn spawn_internal(world: &mut World, e: Entity, at: PVec3, which: Passenger) {
    let p = super::data::params(world, e);
    let path = if which == Passenger::Scientist { p.scientist } else { p.dismountable };
    // TODO(exact): the BaseNPC2 branch (a non-HumanNPC prefab) isn't ported.
    let prefabs = world.resource::<crate::truth::Prefabs>();
    let Some(prefab) = prefabs.get_entity(&path).filter(|e| e.is("HumanNPC")).and_then(|_| prefabs.id_of(&path)) else { return };
    let Some(npc) = crate::spawn_group::create_spawned(world, prefab, at.into()) else { return };
    if let Some(seat) = ideal_seat(world, e, at) {
        crate::vehicle::npc_mount::attempt_mount_unchecked(world, npc, seat);
    }
    if which == Passenger::Scientist {
        crate::npc::brain::overrides::set_enabled(world, npc, false);
    }
    on_spawned_human(world, e, npc);
}

/// `Brain.SetEnabled(flag)` on each mounted ScientistNPC (InitiateAnger / UnHostile).
fn set_riders_enabled(world: &mut World, e: Entity, flag: bool) {
    for seat in crate::vehicle::seats_of(world, e) {
        let Some(rider) = mounted_on(world, seat) else { continue };
        let prefab = world.get::<crate::entity::Networkable>(rider).map(|n| n.prefab_id);
        if prefab.and_then(|p| world.resource::<crate::truth::Prefabs>().get(p)).is_some_and(|i| i.is("ScientistNPC")) {
            crate::npc::brain::overrides::set_enabled(world, rider, flag);
        }
    }
}

/// port: CH47HelicopterAIController.OnSpawnedHuman
#[crate::probe::hit]
fn on_spawned_human(world: &mut World, _e: Entity, human: Entity) {
    crate::npc::brain::overrides::set_ignore_tutorial_players(world, human);
}

/// port: BaseVehicle.GetIdealMountPoint(Vector3,Vector3,BasePlayer) — `(eyes, eyes + HeadForward)` for a just-spawned NPC (eyes
/// 1.5 m up, facing +z): the free seat whose anchor is nearest (later seats win ties), not clipping.
/// `IsSeatVisible` is off for the CH47 (`clippingAndVisChecks`).
#[crate::probe::hit]
fn ideal_seat(world: &mut World, e: Entity, at: PVec3) -> Option<Entity> {
    let aim = at + v3(0.0, 1.5, 1.0);
    let mut best = (f32::INFINITY, None);
    for s in crate::vehicle::seats_of(world, e) {
        if mounted_on(world, s).is_some() {
            continue;
        }
        let d = distance(crate::vehicle::npc_mount::mount_anchor(world, s).into(), aim);
        if d > best.0 || crate::vehicle::clipping::is_seat_clipping(world, e, s) {
            continue;
        }
        best = (d, Some(s));
    }
    best.1
}

/// port: CH47HelicopterAIController.TryDismountOne — the first occupied seat in mount point order.
#[crate::probe::hit]
pub fn try_dismount_one(world: &mut World, e: Entity) -> bool {
    let Some(seat) = crate::vehicle::seats_of(world, e).into_iter().find(|&s| mounted_on(world, s).is_some()) else { return false };
    crate::vehicle::dismount::dismount_all_players(world, seat);
    true
}

/// port: CH47HelicopterAIController.DelayedKill — `DismountAllPlayers` (each living rider hurt for
/// 10000 Explosion, unprotected), then `Kill`.
#[crate::probe::hit]
pub fn delayed_kill(world: &mut World, e: Entity) {
    for seat in crate::vehicle::seats_of(world, e) {
        let Some(rider) = mounted_on(world, seat) else { continue };
        let at = crate::entity::bounds::position(world, rider).unwrap_or_default();
        let mut info = crate::combat::hit::HitInfo::new_damage(Some(e), rider, crate::combat::damage::EXPLOSION, 10000.0, at, at);
        info.use_protection = false;
        crate::npc::damage::hurt(world, rider, &mut info);
    }
    crate::entity::kill::kill(world, e);
}

/// port: CH47HelicopterAIController.InitiateAnger — `UnHostile` in 120 s, the riders' brains on.
#[crate::probe::hit]
pub fn initiate_anger(world: &mut World, e: Entity) {
    cancel(world, e, Timer::UnHostile);
    timer(world, e, Timer::UnHostile, 120.0);
    set_riders_enabled(world, e, true);
}

/// port: CH47HelicopterAIController.CancelAnger — never attacked: `SecondsSinceAttacked` is ∞.
#[crate::probe::hit]
pub fn cancel_anger(world: &mut World, e: Entity) {
    un_hostile(world, e);
    cancel(world, e, Timer::UnHostile);
}

/// port: CH47HelicopterAIController.UnHostile — the riders' brains off.
#[crate::probe::hit]
pub fn un_hostile(world: &mut World, e: Entity) {
    set_riders_enabled(world, e, false);
}

/// port: CH47HelicopterAIController.SetDropDoorOpen
#[crate::probe::hit]
pub fn set_drop_door(world: &mut World, e: Entity, open: bool) {
    crate::base::flags::set(world, e, crate::base::flags::RESERVED8, open);
}

/// port: CH47HelicopterAIController.DropCrate — the locked crate 5 m below at a random yaw,
/// `SetWasDropped`; it falls (`events::fall`) and lands where LandCheck's ray would.
#[crate::probe::hit]
pub fn drop_crate(world: &mut World, e: Entity, h: &mut Ch47) {
    crate::plugins::combat_hooks::simple(world, rsf_plugins::Hook::OnHelicopterDropCrate, e);
    if h.num_crates <= 0 {
        return;
    }
    let yaw = crate::rand::range(world, "CH47HelicopterAIController.DropCrate", 0.0, 360.0);
    let path = super::data::params(world, e).locked_crate;
    let rot = crate::entity::bounds::StoredRotation::new(crate::math::unity::euler(v3(0.0, yaw, 0.0)));
    let pos = h.pos + v3(0.0, -1.0, 0.0) * 5.0;
    let crate_e = crate::events::spawn_with(world, &path, pos.into(), |w, c| {
        if let Some(mut tf) = w.get_mut::<crate::entity::Transform>(c) {
            tf.rotation = rot.euler;
        }
        w.entity_mut(c).insert(rot);
        crate::loot::hackable::set_was_dropped(w, c);
    });
    if let (Some(c), Some(body)) = (crate_e, world.resource::<super::data::Ch47Data>().crate_body) {
        crate::events::fall::start(world, c, &body, LAND_MASK, crate::loot::hackable::land);
    }
    h.num_crates -= 1;
}
