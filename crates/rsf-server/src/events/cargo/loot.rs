//! The ship's loot rounds (`RespawnLoot`: a hackable, an elite, 4 military and 4 normal crates on
//! random free `crateSpawns`, parented to the ship) and its egress (radiation count, the timed
//! destroy). Not ported: the radiation volume itself (`radiation` GameObject's TriggerRadiation).

use bevy_ecs::prelude::*;

use super::data::CargoData;
use super::{CargoShip, Convars, Timer, cancel, repeating, timer, with_ship};
use crate::base::flags::RESERVED8;
use crate::math::unity::transform::{inverse_transform_point, local, local_for_world, world_position, world_rotation};
use crate::weapons::world_object::Parented;

/// `EventTimeRemaining`
pub fn event_time_remaining(world: &World, s: &CargoShip) -> f32 {
    (f64::from(world.resource::<Convars>().event_duration_minutes) * 60.0 - f64::from(s.lifetime)) as f32
}

/// port: CargoShip.GetTimeRemainingFromCrates — a hackable crate aboard: its hack time + 30 %.
#[crate::probe::hit]
pub fn time_remaining_from_crates(world: &mut World, e: Entity) -> f32 {
    let r = crate::loot::hackable::required_hack_seconds(world);
    let aboard = crate::children::children_of(world, e).into_iter().any(|c| crate::events::is(world, c, "HackableLockedCrate"));
    if aboard { (f64::from(r) + f64::from(r) * f64::from(0.3f32)) as f32 } else { 120.0 }
}

pub fn respawn_loot_tick(world: &mut World, e: Entity) {
    with_ship(world, e, |w, s| respawn_loot(w, e, s));
}

/// port: CargoShip.RespawnLoot
#[crate::probe::hit]
pub fn respawn_loot(world: &mut World, e: Entity, s: &mut CargoShip) {
    repeating(world, e, Timer::PlayHorn, 0.0, 8.0);
    let d = world.resource::<CargoData>();
    let mut paths = vec![d.locked_crate.clone(), d.elite_crate.clone()];
    paths.extend(std::iter::repeat_n(d.military_crate.clone(), 4));
    paths.extend(std::iter::repeat_n(d.junk_crate.clone(), 4));
    for p in paths {
        spawn_crate(world, e, s, &p);
    }
    s.loot_rounds_passed += 1;
    if s.loot_rounds_passed >= world.resource::<Convars>().loot_rounds {
        cancel(world, e, Timer::RespawnLoot);
    }
}

/// port: CargoShip.SpawnCrate — a random free slot, spawned there and parented to the ship
/// keeping its world pose (kinematic).
#[crate::probe::hit]
fn spawn_crate(world: &mut World, e: Entity, s: &mut CargoShip, path: &str) {
    if s.crate_slots.is_empty() {
        return;
    }
    let k = crate::rand::range_int(world, "CargoShip.SpawnCrate", 0, s.crate_slots.len() as i32) as usize;
    let slot = s.crate_slots.remove(k);
    let root = local(s.pos, s.rot);
    let chain: Vec<_> = std::iter::once(root).chain(world.resource::<CargoData>().crate_spawns[slot].iter().copied()).collect();
    let (pos, rot) = (world_position(&chain), crate::math::unity::transform::store(world_rotation(&chain)));
    let euler = crate::math::unity::euler_angles(rot);
    let Some(c) = crate::events::spawn_with(world, path, pos.into(), |w, c| {
        if let Some(mut tf) = w.get_mut::<crate::entity::Transform>(c) {
            tf.rotation = euler.into();
        }
    }) else {
        return;
    };
    let local_pos = inverse_transform_point(&[root], pos);
    let local_rot = local_for_world(&[root, local(local_pos, rot)], rot);
    world.entity_mut(c).insert((Parented { parent: e, bone: 0, local_pos, local_rot }, crate::children::SpawnedBy(e)));
    // the hackable crate's: the others have no syncPosition
    crate::item_physics::net_position::start_synced(world, c);
}

/// port: CargoShip.StartEgress — not mid-approach, once: the horn stops, Egressing, the radiation
/// count from 10 s, `DelayedDestroy` after `egress_duration_minutes`.
#[crate::probe::hit]
pub fn start_egress(world: &mut World, e: Entity) {
    let go = with_ship(world, e, |_, s| !s.approaching && !s.egressing);
    if go != Some(true) || crate::plugins::world_hooks::single(world, rsf_plugins::Hook::OnCargoShipEgress, e) {
        return;
    }
    with_ship(world, e, |_, s| s.egressing = true);
    cancel(world, e, Timer::PlayHorn);
    crate::base::flags::set(world, e, RESERVED8, true);
    repeating(world, e, Timer::UpdateRadiation, 10.0, 1.0);
    let minutes = world.resource::<Convars>().egress_duration_minutes;
    timer(world, e, Timer::DelayedDestroy, (60.0 * f64::from(minutes)) as f32);
}

/// port: CargoShip.UpdateRadiation (repeating every 1 s)
#[crate::probe::hit]
pub fn update_radiation(world: &mut World, e: Entity) {
    with_ship(world, e, |_, s| s.radiation += 1.0);
}
