//! `RidableHorse` in water, on a horse the PhysX scene simulates: `MovementsUpdate`'s water check, `ApplyBuoyancy`,
//! drowning. TODO(exact): float widths of the scalar expressions.

use rsf_unity::arr::{self, V3};
use rsf_unity::mathf::{clamp, inverse_lerp, sin};

use crate::Vehicle;
use crate::env::Env;
use crate::flags::RESERVED13;
use crate::horse::Horse;
use crate::horse_drive::{Drive, Rig, align};

/// `Flags.Reserved19`: wading.
pub const WADING: i32 = i32::MIN;
/// `TerrainTopology` of `onWaterTopology`.
pub const WATER_TOPOLOGY: i32 = 0x14080;
const UP: V3 = [0.0, 1.0, 0.0];

/// `WaterLevel.GetWaterInfo(WorldSpaceBounds().ToBounds(), waves, volumes, this)` and those bounds' height.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Line {
    pub valid: bool,
    pub surface: f32,
    pub bottom: f32,
    pub top: f32,
}

/// `onWaterTopology`, `lastWaterInfo.surfaceLevel`, `currentWaterFactor`, and the `Time.time` `timeSinceWaterCheck` and
/// `timeSinceDrowningDamage` count from.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Water {
    pub over: bool,
    pub surface: f32,
    pub factor: f32,
    pub checked: f32,
    pub drowned: f32,
}

/// The water block of RidableHorse.MovementsUpdate; `swims`: `IsSwimming` before it.
pub fn check(env: &mut dyn Env, v: &mut Vehicle, d: &mut Drive, rig: &Rig, swims: bool) {
    let wades = v.flags & WADING != 0;
    if !v.horse.run.water.over {
        d.wading = wades.then_some(false);
        v.horse.run.water.factor = 0.0;
        return;
    }
    let now = env.time();
    if now - v.horse.run.water.checked <= if swims { 0.05 } else { 0.25 } {
        return;
    }
    let Some(line) = env.horse_water(v.id) else { return };
    let grounded = v.horse.grounded;
    let w = &mut v.horse.run.water;
    w.surface = line.surface;
    w.factor = if line.valid { inverse_lerp(line.bottom, line.top, line.surface) } else { 0.0 };
    let swim = (w.factor > 0.5 && !grounded) || w.factor > 0.65;
    d.swimming = (swim != swims).then_some(swim);
    let wade = w.factor > 0.32;
    d.wading = (wade != wades).then_some(wade);
    d.damping = Some((rig.damping.0.max(w.factor * 3.0), rig.damping.1.max(w.factor * 2.0)));
    w.checked = now;
}

/// A horse that swam before the step's water check levels out, then `ApplyBuoyancy`.
pub fn swim(d: &mut Drive, h: &Horse, rig: &Rig, now: f32, dt: f32) {
    let swims = d.swimming.unwrap_or(true);
    let turned = Rig { rotation: d.rotation.unwrap_or(rig.rotation), ..*rig };
    d.rotation = Some(align(&turned, UP, dt));
    buoyancy(d, h, rig, swims, now, dt);
}

/// port: RidableHorse.ApplyBuoyancy()
fn buoyancy(d: &mut Drive, h: &Horse, rig: &Rig, swims: bool, now: f32, dt: f32) {
    let line = if drowning(h, swims) { rig.centre_y + 3.0 } else { rig.centre_y - 0.5 };
    let value = clamp(h.run.water.surface - line, 0.0, 5.0);
    if value <= 0.0 {
        return;
    }
    let wave = 1.0 + sin(now * 2.0) * 0.3;
    d.accelerations.push(arr::scale(UP, 10.0 * value * wave));
    let velocity = d.velocity.unwrap_or(rig.velocity);
    let level = arr::project_on_plane(velocity, UP);
    let rise = arr::scale(arr::project(velocity, UP), 1.0 - dt * 6.0);
    d.velocity = Some(arr::add(level, rise));
}

fn drowning(h: &Horse, swims: bool) -> bool {
    swims && h.stamina_fraction() < 0.02
}

/// VehicleFixedUpdate's `IsDrowning() && timeSinceDrowningDamage > 2`.
pub fn drowns(v: &mut Vehicle, now: f32) -> bool {
    let due = drowning(&v.horse, v.flags & RESERVED13 != 0) && now - v.horse.run.water.drowned > 2.0;
    if due {
        v.horse.run.water.drowned = now;
    }
    due
}
