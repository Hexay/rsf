//! A weapon drawn in a safe zone: after 8 s its player is hostile.

use bevy_ecs::prelude::*;

use super::holster::held_hostile_score;
use super::player_flags::in_safe_zone;
use super::player_model::{WeaponDrawnDuration, mark_weapon_drawn_duration};
use crate::combat::state::mark_hostile_for;

/// Drawn seconds that make hostile, and for how long.
const DRAWN_SECONDS: f32 = 8.0;
const HOSTILE_SECONDS: f32 = 30.0;

/// port: BasePlayer.ConnectedPlayersUpdate.UpdateHostility
/// Of the alive players in game admitted this frame, `dt` as `update_metabolism`'s.
// TODO(exact): InHostileWarningZone (a peacekeeper turret's surroundings): needs TriggerHostileWarningZone
#[crate::probe::hit]
pub fn update_hostility(world: &mut World, players: &[Entity]) {
    let dt = crate::config::ServerConfig::network_period(world.resource()).as_secs_f32();
    for &e in players {
        let drawn = in_safe_zone(world, e) && held_hostile_score(world, e) > 0.0;
        let before = world.get::<WeaponDrawnDuration>(e).map_or(0.0, |d| d.0);
        if !drawn {
            if before != 0.0 {
                mark_weapon_drawn_duration(world, e, 0.0);
            }
            continue;
        }
        add_weapon_drawn_duration(world, e, before, dt);
        if before + dt >= DRAWN_SECONDS {
            mark_hostile_for(world, e, HOSTILE_SECONDS);
        }
    }
}

/// port: BasePlayer.AddWeaponDrawnDuration
// TODO(exact): a safe zone's combat zone stops the count (none are ported)
#[crate::probe::hit]
fn add_weapon_drawn_duration(world: &mut World, e: Entity, before: f32, duration: f32) {
    mark_weapon_drawn_duration(world, e, before + duration);
}
