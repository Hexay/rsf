//! The open deep sea's wipe steps (`ServerTick`'s `ProcessWipeSteps`): each step reached
//! toasts the players inside and sounds the floating cities' alarm. Data: deep_sea_life's
//! `LifeDefs.steps` (truth deepsea.json, sorted by `timeLeft` descending).

use bevy_ecs::prelude::*;
use rsf_physics::{Vec3 as PVec3, v3};

use crate::deep_sea_life::{LifeDefs, OpenState, WipeStep};
use crate::deep_sea_open::Content;

/// `GameTip.Styles.Blue_Long`.
const BLUE_LONG: i32 = 2;
const FLOATING_CITIES: usize = 0;

#[crate::probe::hit]
/// port: DeepSeaManager.ProcessWipeSteps — every step `TimeToWipe` has reached, in order.
pub fn process_wipe_steps(world: &mut World, e: Entity) {
    let t = crate::deep_sea::var(world, e, 0).map_or(0.0, f32::from_le_bytes);
    let steps = world.get_resource::<LifeDefs>().map(|d| d.steps.clone()).unwrap_or_default();
    let Some(mut next) = world.get::<OpenState>(e).map(|s| s.next_step) else { return };
    while let Some(step) = steps.get(next).filter(|s| t > 0.0 && t <= s.time_left) {
        on_wipe_step_reached(world, e, step.clone());
        next += 1;
    }
    if let Some(mut s) = world.get_mut::<OpenState>(e) {
        s.next_step = next;
    }
}

/// A recorded `WipeStep` arg (the tap's plain-struct encoding: `message` = {token, english},
/// `alarmEffect` = its path).
impl crate::vector::FromValue for WipeStep {
    fn from_value(v: &crate::vector::Json) -> Option<Self> {
        let s = |v: &crate::vector::Json, k: &str| v.get(k).and_then(|x| x.as_str()).map(str::to_owned);
        let message = v.get("message").and_then(|m| Some((s(m, "token")?, s(m, "english")?)));
        let alarm = v.get("triggerFloatingCityAlarm")?.as_bool()?.then(|| s(v, "alarmEffect").unwrap_or_default());
        Some(WipeStep { time_left: f32::from_value(v.get("timeLeft")?)?, message, alarm })
    }
}

#[crate::probe::hit]
/// port: DeepSeaManager.OnWipeStepReached — the toast (minutes left, rounded up, at least 1) to
/// active players inside the deep sea, then each floating city's `TriggerWipeAlarm`.
fn on_wipe_step_reached(world: &mut World, _e: Entity, step: WipeStep) {
    if let Some((token, english)) = &step.message {
        let minutes = crate::math::mathf::ceil_to_int(step.time_left / 60.0).max(1).to_string();
        for p in crate::admin::active_players(world) {
            if crate::deep_sea::is_entity_inside_deep_sea(world, p) {
                crate::base::toast_overlay(world, p, BLUE_LONG, (token, english), true, std::slice::from_ref(&minutes));
            }
        }
    }
    let Some(fx) = &step.alarm else { return };
    let mut cities = world.get_resource::<Content>().map(|c| c.0[FLOATING_CITIES].clone()).unwrap_or_default();
    cities.retain(|&c| world.get_entity(c).is_ok());
    for city in cities {
        crate::combat::effects::run_on(world, fx, city, 0, PVec3::ZERO, v3(0.0, 1.0, 0.0), 0, 0);
    }
}
