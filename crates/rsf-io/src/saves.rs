//! `Save(SaveInfo)` overrides of the graph's classes: each returns the message fields it writes
//! (after the base's, the host's `io/save.rs`); the host puts them on the proto.

use crate::env::Env;
use crate::graph::Io;

/// port: PaddlingPool.Save — `WaterPool.fillAmount`.
pub fn pool_save(io: &Io, id: u64) -> f32 {
    crate::trace::mark("PaddlingPool.Save");
    crate::pool::fill_level(io, id)
}

/// `LightString.StringPoint`.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct StringPoint {
    pub point: [f32; 3],
    pub normal: [f32; 3],
    pub slack: f32,
}

/// `info.msg.lightString`.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct LightString {
    pub length_used: f32,
    pub points: Vec<StringPoint>,
    /// ChristmasLights' `animationStyle` (0 for plain string lights).
    pub animation_style: i32,
}

/// port: StringLights.Save — `points` in order, `lengthUsed`.
pub fn string_lights_save(length_used: f32, points: &[StringPoint]) -> LightString {
    LightString { length_used, points: points.to_vec(), animation_style: 0 }
}

/// port: ChristmasLights.Save — StringLights', then `animationStyle`.
pub fn christmas_lights_save(length_used: f32, points: &[StringPoint], animation_style: i32) -> LightString {
    LightString { animation_style, ..string_lights_save(length_used, points) }
}

/// port: DeployableBoomBox.Save — `BoxController.Save(info)` (the host's BoomBox).
pub fn boombox_save(env: &mut dyn Env, id: u64) {
    env.boombox_controller(id, crate::host::BoomBoxCall::Save);
}

/// `info.msg.vehicleLift`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct VehicleLift {
    pub platform_is_occupied: bool,
    pub editable_occupant: bool,
    pub driveable_occupant: bool,
    pub occupant_lock_state: i32,
}

/// port: ModularCarGarage.Save
pub fn garage_save(g: &crate::garage::Garage) -> VehicleLift {
    VehicleLift {
        platform_is_occupied: g.platform_is_occupied,
        editable_occupant: g.has_editable_occupant,
        driveable_occupant: g.has_driveable_occupant,
        occupant_lock_state: g.occupant_lock_state as i32,
    }
}
