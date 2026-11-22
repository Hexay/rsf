//! `RadiationSphere.UpdateRadiation` and its helpers, and `TwoTierRadiationZone`'s setters
//! (RadiationSphere.cs, TwoTierRadiationZone.cs). Breadth pass: unwired; `radiation_sphere`
//! holds the live start/stop state.

use std::collections::BTreeSet;

use bevy_ecs::prelude::*;

use crate::radiation_sphere::RadiationSphere;

/// `RadiationSphere.All`: live spheres (ServerInit adds, DoServerDestroy removes).
#[derive(Resource, Debug, Default)]
pub struct RadiationSpheres(pub BTreeSet<Entity>);

/// port: RadiationSphere.get_All
#[crate::probe::hit]
pub fn all(world: &World) -> Vec<Entity> {
    world.get_resource::<RadiationSpheres>().map_or_else(Vec::new, |s| s.0.iter().copied().collect())
}

/// port: RadiationSphere.StopRadation
#[crate::probe::hit]
pub fn stop_radiation(s: &mut RadiationSphere) {
    s.time_started = 0.0;
}

/// `server.oilrig_radiation_*`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct OilrigRadiation {
    pub time_scale: f32,
    pub amount_scale: f32,
    pub alarm_threshold: f32,
}

/// What `UpdateRadiation` sets: every trigger's `RadiationAmountOverride`, and the lights'
/// `Reserved8` flag (`SetLights`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RadiationUpdate {
    pub amount_override: f32,
    pub lights_on: bool,
}

/// port: RadiationSphere.UpdateRadiation — `curve` is `RadiationCurve.Evaluate`.
#[crate::probe::hit]
pub fn update_radiation(s: &RadiationSphere, now: f32, cv: OilrigRadiation, curve: impl FnOnce(f32) -> f32) -> RadiationUpdate {
    let t = ((f64::from(now) - f64::from(s.time_started)) / 60.0 * f64::from(cv.time_scale)) as f32;
    let mut num = (f64::from(curve(t)) * f64::from(cv.amount_scale)) as f32;
    if s.time_started == 0.0 {
        num = 0.0;
    }
    RadiationUpdate { amount_override: num, lights_on: set_lights(num > cv.alarm_threshold) }
}

/// port: RadiationSphere.SetLights — each non-null light's `Reserved8` (network update); ours
/// returns the state for the caller to apply.
#[crate::probe::hit]
pub fn set_lights(state: bool) -> bool {
    state
}

/// One `TriggerRadiation`'s override fields.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct RadiationTriggerState {
    pub radiation_amount_override: f32,
    pub bypass_armor: bool,
    pub ignore_above_ground_players: bool,
}

/// `TwoTierRadiationZone`: its inner and outer triggers.
#[derive(Component, Debug, Clone, Copy, Default, PartialEq)]
pub struct TwoTierRadiationZone {
    pub inner: RadiationTriggerState,
    pub outer: RadiationTriggerState,
}

impl TwoTierRadiationZone {
    /// port: TwoTierRadiationZone.SetRadiationLevel
    #[crate::probe::hit]
    pub fn set_radiation_level(&mut self, inner: f32, outer: f32) {
        self.inner.radiation_amount_override = inner;
        self.outer.radiation_amount_override = outer;
    }

    /// port: TwoTierRadiationZone.SetBypassArmor
    #[crate::probe::hit]
    pub fn set_bypass_armor(&mut self, state: bool) {
        self.inner.bypass_armor = state;
        self.outer.bypass_armor = state;
    }

    /// port: TwoTierRadiationZone.SetIgnoreAboveGroundPlayers
    #[crate::probe::hit]
    pub fn set_ignore_above_ground_players(&mut self, state: bool) {
        self.inner.ignore_above_ground_players = state;
        self.outer.ignore_above_ground_players = state;
    }
}

/// port: TwoTierRadiationZone.HasPlayersInRange — any non-NPC player in the inner, then the outer
/// trigger's contents (`is_real_player` per entity).
#[crate::probe::hit]
pub fn has_players_in_range(inner: &[Entity], outer: &[Entity], is_real_player: impl Fn(Entity) -> bool) -> bool {
    inner.iter().any(|&e| is_real_player(e)) || outer.iter().any(|&e| is_real_player(e))
}
