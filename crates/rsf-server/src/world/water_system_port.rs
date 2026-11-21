//! `WaterSystem`'s static state: wave clock, ocean level, registered bodies and the mainland /
//! deep-sea simulation pick (WaterSystem.cs:47-100, 125-230, 387-445). Breadth pass: unwired; the
//! sea surface itself is rsf-physics `water::Ocean` (calm, `WaterSystem.Trace`).

use bevy_ecs::prelude::*;
use rsf_physics::Vec3;

/// Which `OceanSimulation` of the wrapper.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OceanSim {
    Mainland,
    DeepSea,
}

/// `WaterSystem.Instance` present, with the statics. Bodies are `WaterBody` net ids or
/// object ids; `ocean` is the registered Ocean body.
#[derive(Resource, Debug, Clone, Default, PartialEq)]
pub struct WaterSystemState {
    pub wave_time: f32,
    pub ocean_level: f32,
    pub ocean: Option<u64>,
    pub bodies: Vec<u64>,
    /// `WaterSystem.Collision` (the instance's `WaterCollision`) present.
    pub has_collision: bool,
}

/// port: WaterSystem.get_Instance
#[crate::probe::hit]
pub fn instance(world: &World) -> Option<&WaterSystemState> {
    world.get_resource::<WaterSystemState>()
}

/// port: WaterSystem.get_Collision
#[crate::probe::hit]
pub fn has_collision(world: &World) -> bool {
    instance(world).is_some_and(|w| w.has_collision)
}

/// port: WaterSystem.get_Ocean
#[crate::probe::hit]
pub fn ocean(w: &WaterSystemState) -> Option<u64> {
    w.ocean
}

/// port: WaterSystem.get_WaterBodies
#[crate::probe::hit]
pub fn water_bodies(w: &WaterSystemState) -> &[u64] {
    &w.bodies
}

/// port: WaterSystem.get_WaveTime
#[crate::probe::hit]
pub fn wave_time(w: &WaterSystemState) -> f32 {
    w.wave_time
}

/// port: WaterSystem.set_WaveTime
#[crate::probe::hit]
pub fn set_wave_time(w: &mut WaterSystemState, v: f32) {
    w.wave_time = v;
}

/// port: WaterSystem.get_OceanLevel
#[crate::probe::hit]
pub fn ocean_level(w: &WaterSystemState) -> f32 {
    w.ocean_level
}

/// port: WaterSystem.get_SuspendProcessing
#[crate::probe::hit]
pub fn suspend_processing() -> bool {
    false
}

/// port: WaterSystem.UnregisterBody
#[crate::probe::hit]
pub fn unregister_body(w: &mut WaterSystemState, body: u64) {
    if w.ocean == Some(body) {
        w.ocean = None;
    }
    w.bodies.retain(|&b| b != body);
}

/// port: WaterSystem.GetOceanSimulation(Boolean)
#[crate::probe::hit]
pub fn get_ocean_simulation_deep(is_deep: bool) -> OceanSim {
    if is_deep { OceanSim::DeepSea } else { OceanSim::Mainland }
}

/// port: WaterSystem.GetOceanSimulation(Vector3) — deep sea inside `DeepSeaManager.IsInsideDeepSea`.
#[crate::probe::hit]
pub fn get_ocean_simulation(world_position: Vec3) -> OceanSim {
    let p = world_position;
    get_ocean_simulation_deep(rsf_physics::terrain::deep_sea::contains(p.x, p.y, p.z))
}

/// The clock inputs `UpdateOceanSimulation` reads.
#[derive(Debug, Clone, Copy)]
pub struct WaveClock {
    /// `Water.scaled_time` (default false).
    pub scaled_time: bool,
    pub delta_time: f32,
    pub realtime_since_startup: f32,
    /// `Weather.ocean_time` (default -1).
    pub ocean_time: f32,
}

/// port: WaterSystem.UpdateOceanSimulation — the wave clock, then each simulation's beaufort
/// (`(mainland, deep sea)`: the Climate's `WeatherState` / `DeepSeaWeatherState.OceanScale`, 4
/// without one).
// TODO(exact): OceanSimulation.Update(waveTime, deltaTime, beaufort) is not ported.
#[crate::probe::hit]
pub fn update_ocean_simulation(w: &mut WaterSystemState, clock: WaveClock, climate: Option<&rsf_farm::climate_state::Climate>) -> (f32, f32) {
    if clock.scaled_time {
        w.wave_time += clock.delta_time;
    } else {
        w.wave_time = clock.realtime_since_startup;
    }
    if clock.ocean_time >= 0.0 {
        w.wave_time = clock.ocean_time;
    }
    let main = climate.map_or(4.0, |c| c.weather_state().ocean_scale);
    let deep = climate.map_or(4.0, |c| c.deep_sea_weather_state().ocean_scale);
    (main, deep)
}

/// port: WaterSystem.Update — `UpdateOceanSimulation` unless `SuspendProcessing`.
#[crate::probe::hit]
pub fn update(w: &mut WaterSystemState, clock: WaveClock, climate: Option<&rsf_farm::climate_state::Climate>) -> Option<(f32, f32)> {
    if suspend_processing() {
        return None;
    }
    Some(update_ocean_simulation(w, clock, climate))
}
