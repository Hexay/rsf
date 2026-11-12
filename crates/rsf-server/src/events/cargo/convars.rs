//! CargoShip's `[ServerVar]`s (`cargoship.*`). `docking_debug` (logs only) and
//! `cargo_escape_boat_rhib` (the children template spawns the RHIB) are not read.

use bevy_ecs::prelude::*;

#[derive(Resource, Debug, Clone, Copy)]
pub struct Convars {
    pub should_dock: bool,
    pub dock_time: f32,
    pub event_enabled: bool,
    pub event_duration_minutes: f32,
    pub egress_duration_minutes: f32,
    pub loot_rounds: i32,
    pub loot_round_spacing_minutes: f32,
    pub refresh_loot_on_dock: bool,
}

impl Default for Convars {
    fn default() -> Self {
        Self {
            should_dock: true,
            dock_time: 480.0,
            event_enabled: true,
            event_duration_minutes: 50.0,
            egress_duration_minutes: 10.0,
            loot_rounds: 3,
            loot_round_spacing_minutes: 10.0,
            refresh_loot_on_dock: true,
        }
    }
}

impl Convars {
    /// `cargoship.*`: whether `name` is one (then set from `value`).
    pub fn set(world: &mut World, name: &str, value: &str) -> bool {
        let Some(field) = name.strip_prefix("cargoship.") else { return false };
        let mut c = world.get_resource_or_insert_with(Convars::default);
        let fl = value.parse::<f32>().ok();
        let on = crate::conn::convars::to_bool(value);
        match field {
            "should_dock" => c.should_dock = on,
            "dock_time" => c.dock_time = fl.unwrap_or(c.dock_time),
            "event_enabled" => c.event_enabled = on,
            "event_duration_minutes" => c.event_duration_minutes = fl.unwrap_or(c.event_duration_minutes),
            "egress_duration_minutes" => c.egress_duration_minutes = fl.unwrap_or(c.egress_duration_minutes),
            "loot_rounds" => c.loot_rounds = value.parse().unwrap_or(c.loot_rounds),
            "loot_round_spacing_minutes" => c.loot_round_spacing_minutes = fl.unwrap_or(c.loot_round_spacing_minutes),
            "refresh_loot_on_dock" => c.refresh_loot_on_dock = on,
            _ => return false,
        }
        true
    }
}
