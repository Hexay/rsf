//! `HotAirBalloon.FixedUpdate`'s part on the body: buoyancy, lift and wind. All forces are `ForceMode.Force`.

use rsf_unity::arr::{V3, lerp, normalized, scale};
use rsf_unity::mathf::{clamp, clamp01, cos, inverse_lerp_exact as inverse_lerp, lerp_exact, max, sin};

use crate::balloon::Balloon;

const UP: V3 = [0.0, 1.0, 0.0];
/// `MathF.PI / 180f`
const RAD: f32 = std::f32::consts::PI / 180.0;
/// `0f - Physics.gravity.y`
const G: f32 = 9.81;
/// The reach of the ground's SphereCast.
pub const GROUND_REACH: f32 = 5.0;

/// `HotAirBalloon`'s prefab fields.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BalloonFields {
    pub lift_amount: f32,
    pub wind_force: f32,
}

/// What the step reads of the world; heights in metres.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Around {
    pub mass: f32,
    pub health_fraction: f32,
    /// `buoyancyPoint.position.y`
    pub point_y: f32,
    /// The height map under the balloon.
    pub terrain: f32,
    /// `GetWaterOrTerrainSurface(buoyancyPoint.position)`
    pub surface: f32,
    /// The SphereCast's distance below.
    pub ground: Option<f32>,
    /// `hotairballoon.serviceceiling`, `hotairballoon.minimumaltitudeterrain`
    pub ceiling: f32,
    pub minimum_terrain: f32,
}

/// The step's forces in vanilla's order: the first three at `buoyancyPoint`, `push` on the centre of mass.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Lift {
    pub at_point: [V3; 3],
    pub push: V3,
}

/// `currentBuoyancy`'s step, `on` = `IsOn()` after the scope's engine stop.
pub fn buoyancy(b: &mut Balloon, on: bool, health_fraction: f32, dt: f32) {
    let by = |rate: f32| f64::from(dt) * f64::from(rate);
    if on {
        if b.fully_inflated() {
            b.buoyancy = (f64::from(b.buoyancy) + by(0.2)) as f32;
        }
    } else {
        b.buoyancy = (f64::from(b.buoyancy) - by(0.1)) as f32;
    }
    b.buoyancy = clamp(b.buoyancy, 0.0, share(0.8, 0.2, health_fraction));
}

/// `a + b * x`
fn share(a: f32, b: f32, x: f32) -> f32 {
    (f64::from(a) + f64::from(b) * f64::from(x)) as f32
}

/// port: HotAirBalloon.GetWindAtPos
fn wind_at(y: f32) -> V3 {
    let degrees = y * 6.0;
    let angle = (f64::from(degrees) * f64::from(RAD)) as f32;
    scale(normalized([sin(angle), 0.0, cos(angle)]), 1.0)
}

/// `FixedUpdate`'s block under `inflationLevel > 0f`.
pub fn lift(b: &mut Balloon, f: &BalloonFields, a: &Around, dt: f32) -> Lift {
    b.avg_terrain = lerp_exact(b.avg_terrain, max(a.minimum_terrain, a.terrain), dt);
    let top = f64::from(b.avg_terrain) + f64::from(a.ceiling);
    let below_top = (1.0 - f64::from(inverse_lerp((top - 20.0) as f32, top as f32, a.point_y))) as f32;
    let hold = scale(scale(scale(scale(UP, G), a.mass), 0.5), b.inflation);
    let rise = scale(scale(scale(UP, f.lift_amount), b.buoyancy), below_top);
    let height = inverse_lerp((f64::from(a.surface) + 20.0) as f32, (f64::from(a.surface) + 60.0) as f32, a.point_y);
    let clear = a.ground.map_or(1.0, |d| clamp01(d / GROUND_REACH));
    let strength = (f64::from(height) * f64::from(below_top) * f64::from(clear)) as f32;
    let strength = (f64::from(strength) * (f64::from(0.2f32) + f64::from(0.8f32) * f64::from(a.health_fraction))) as f32;
    let wind = scale(scale(normalized(wind_at(a.point_y)), strength), f.wind_force);
    b.wind = lerp(b.wind, wind, (f64::from(dt) * 0.25) as f32);
    Lift { at_point: [hold, rise, scale(wind, 0.1)], push: scale(wind, 0.9) }
}
