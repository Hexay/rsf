//! `BasePlayer.ScheduledDeath`: a player asleep in a safe zone dies there after
//! `npcautoturret.sleeperhostiledelay`. `StartSleeping` schedules it, `EndSleeping` cancels it
//! (`player::end_sleeping_invokes`). On `InvokeHandler` only: a pinned replay has none, its
//! recording's deaths come as recorded.

use bevy_ecs::prelude::*;
use rsf_proto::generated::protobuf::PlayerLifeStoryDeathInfo;

use super::Networkable;
use super::bounds::{position, world_bounds};
use super::invoke_handler::{invoke_randomized, is_invoking};
use super::player::{Player, flags};
use super::saved::Restored;
use crate::clocks::sentry::scan::sleeper_hostile_delay;
use crate::combat::{damage, hurt_call::hurt_amount, state::state};
use crate::math::unity::{Bounds, structs::bounds_intersects};
use crate::world::safe_zone_trigger::in_safe_zone;
use crate::world::safe_zones::{SafeZones, is_bounds_inside};

pub const SCHEDULED_DEATH: &str = "BasePlayer.ScheduledDeath";

/// `ApartmentBuilding.MaxRadiusSearch`.
const MAX_RADIUS_SEARCH: f32 = 300.0;
/// ApartmentBuilding.ServerInit's `OverlapSphere` radius for its safe zones.
const ZONE_SEARCH: f32 = 1.0;

/// BasePlayer.StartSleeping's safe-zone part. While a save loads no trigger holds the player yet:
/// its bounds decide, at 4 × the delay.
pub fn schedule(world: &mut World, e: Entity, loading_save: bool) {
    let times = if in_safe_zone(world, e) {
        1.0
    } else if loading_save && world_bounds(world, e).is_some_and(|b| is_bounds_inside(world, &b)) {
        4.0
    } else {
        return;
    };
    if !is_invoking(world, e, SCHEDULED_DEATH) {
        let delay = sleeper_hostile_delay(world) * times;
        invoke_randomized(world, e, SCHEDULED_DEATH, delay, -1.0, 0.0);
    }
}

/// [`schedule`] for a record `Load(fromDisk)` puts to sleep: a player's (it keeps no [`Restored`]) or
/// a player-type NPC's.
pub fn loaded_sleeper(world: &mut World, e: Entity) {
    let asleep = match world.get::<Player>(e) {
        Some(p) => p.has(flags::SLEEPING),
        None => world.get::<Restored>(e).is_some(),
    };
    if asleep && crate::deployable::ctx::is(world, e, "BasePlayer") {
        schedule(world, e, true);
    }
}

/// port: BasePlayer.ScheduledDeath
#[crate::probe::hit]
pub fn scheduled_death(world: &mut World, e: Entity) {
    if in_own_apartment(world, e) {
        return;
    }
    let info = PlayerLifeStoryDeathInfo { attacker_name: Some("safezone".into()), ..Default::default() };
    state(world, e).override_death_info = Some(info);
    hurt_amount(world, e, 999.0, damage::SUICIDE, None, false);
}

/// Whether `e` is in its own room of an apartment building whose safe zone its bounds touch.
/// Renting isn't ported, so the rooms' owners are their save records'.
fn in_own_apartment(world: &mut World, e: Entity) -> bool {
    let Some(userid) = world.get::<Player>(e).map(|p| p.userid) else { return false };
    let (Some(at), Some(own)) = (position(world, e), crate::stability::queue::aabb_bounds(world, e)) else { return false };
    let mut records = world.query_filtered::<(Entity, &Restored), With<Networkable>>();
    let mut buildings = Vec::new();
    let mut rooms = Vec::new();
    for (r, rec) in records.iter(world) {
        let Some(at) = position(world, r) else { continue };
        if rec.0.apartment_building.is_some() {
            buildings.push(at);
        }
        if rec.0.apartment_room.as_ref().is_some_and(|a| a.owners.contains(&userid)) {
            rooms.push((at, world_bounds(world, r)));
        }
    }
    let Some(zones) = world.get_resource::<SafeZones>() else { return false };
    let unity = |b: rsf_physics::vanilla::Bounds| Bounds { center: b.center, extents: b.extents };
    let mut touched = zones.0.iter().filter(|z| bounds_intersects(unity(z.collider_bounds()), unity(own)));
    touched.any(|z| {
        buildings.iter().filter(|&&b| z.touches(b, ZONE_SEARCH)).any(|&b| {
            let mut near = rooms.iter().filter(|r| super::tick_history::magnitude(r.0 - b) <= MAX_RADIUS_SEARCH);
            near.any(|r| r.1.is_some_and(|o| o.contains(at)))
        })
    })
}
