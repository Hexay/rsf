//! The sun as `TOD_Sky.UpdateCelestials` places it: zenith, azimuth, `LerpValue`/`IsNight` and
//! `Components.Sun.transform.position` (the sun's local position on the dome, through the dome
//! transform), from the clock's date and hour (`super::tod`). World inputs and the dome pose:
//! truth `tod.json`, which also holds the oracle table `tests` checks against.
//! Mono semantics: a multi-op expression runs in double and narrows at its store, except four
//! locals vanilla's JIT keeps wide (`num40`, `num46`, `num52`, `num61`) — fitted to tod.json,
//! which this matches on all but 4 of 576 samples (those within 11 ulps, `tests`).

use bevy_ecs::prelude::*;
use rsf_physics::{Quat, Vec3, v3};
use serde_json::Value;

use super::tod::TodClock;

const DEG: f32 = 57.29578;
const RAD: f32 = std::f32::consts::PI / 180.0;

/// `TOD_Sky.World` and the dome's world pose.
#[derive(Resource, Debug, Clone, Copy, PartialEq)]
pub struct Sky {
    pub latitude: f32,
    pub longitude: f32,
    pub utc: f32,
    pub dome_position: Vec3,
    pub dome_rotation: Quat,
    pub dome_scale: Vec3,
}

pub(crate) fn hex(v: &Value) -> Option<f32> {
    u32::from_str_radix(v.as_str()?, 16).ok().map(f32::from_bits)
}

fn hex3(v: &Value) -> Option<Vec3> {
    Some(v3(hex(&v[0])?, hex(&v[1])?, hex(&v[2])?))
}

impl Sky {
    pub fn from_json(v: &Value) -> Option<Self> {
        let r = &v["domeRotation"];
        Some(Self {
            latitude: hex(&v["latitude"])?,
            longitude: hex(&v["longitude"])?,
            utc: hex(&v["utc"])?,
            dome_position: hex3(&v["domePosition"])?,
            dome_rotation: Quat { x: hex(&r[0])?, y: hex(&r[1])?, z: hex(&r[2])?, w: hex(&r[3])? },
            dome_scale: hex3(&v["domeScale"])?,
        })
    }
}

/// Inserts [`Sky`] from truth's `tod.json`; without it the sun stays at noon overhead (logged).
pub fn load(world: &mut World, path: &std::path::Path) {
    let sky = std::fs::read_to_string(path).ok().and_then(|t| serde_json::from_str::<Value>(&t).ok()).and_then(|v| Sky::from_json(&v));
    match sky {
        Some(s) => {
            world.insert_resource(s);
        }
        None => tracing::warn!("sun: {} missing or unreadable (task truth) — no night, sun overhead", path.display()),
    }
}

/// What `UpdateCelestials` leaves for the server's readers.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Sun {
    /// Degrees.
    pub zenith: f32,
    pub azimuth: f32,
    pub lerp: f32,
    /// `OrbitalToLocal(zenith, azimuth)` in radians.
    pub local: Vec3,
}

impl Sun {
    /// `TOD_Sky.IsNight`.
    pub fn is_night(&self) -> bool {
        self.lerp <= 0.1
    }

    /// `Components.Sun.transform.position`: `DomeTransform.TransformPoint(local)`.
    pub fn world_position(&self, sky: &Sky) -> Vec3 {
        let s = sky.dome_scale;
        let scaled = v3(self.local.x * s.x, self.local.y * s.y, self.local.z * s.z);
        sky.dome_position + rsf_physics::math::unity::rotate_native(sky.dome_rotation, scaled)
    }
}

fn w(x: f32) -> f64 {
    f64::from(x)
}
fn sin(x: f32) -> f32 {
    w(x).sin() as f32
}
fn cos(x: f32) -> f32 {
    w(x).cos() as f32
}
fn atan2(y: f32, x: f32) -> f32 {
    w(y).atan2(w(x)) as f32
}
fn sqrt(x: f32) -> f32 {
    w(x).sqrt() as f32
}

/// The sun's true anomaly (degrees, `num46`, wide), distance (`num47`) and perihelion argument
/// (`num37`) on day `d`.
fn orbit(d: f32) -> (f64, f32, f32) {
    let wp = (w(282.9404) + w(4.70935e-5) * w(d)) as f32;
    let e = (w(0.016709) - w(1.151e-9) * w(d)) as f32;
    let m = (w(356.047) + w(0.985_600_23) * w(d)) as f32;
    let mr = w(RAD) * w(m);
    let (sm, cm) = (mr.sin() as f32, mr.cos() as f32);
    let ea = (mr + w(e) * w(sm) * (1.0 + w(e) * w(cm))) as f32;
    let xv = (w(cos(ea)) - w(e)) as f32;
    let yv = (w(sqrt((1.0 - w(e) * w(e)) as f32)) * w(sin(ea))) as f32;
    let v = w(DEG) * w(atan2(yv, xv));
    let r = sqrt((w(xv) * w(xv) + w(yv) * w(yv)) as f32);
    (v, r, wp)
}

/// port: TOD_Sky.UpdateCelestials (the sun) and the `LerpValue` after it.
#[crate::probe::hit]
pub fn celestials(sky: &Sky, (year, month, day): (i32, i32, i32), hour: f32) -> Sun {
    let f = (w(RAD) * w(sky.latitude)) as f32;
    let (slat, clat) = (sin(f), cos(f));
    let num4 = (w(hour) - w(sky.utc)) as f32;
    let days = 367 * year - 7 * (year + (month + 9) / 12) / 4 + 275 * month / 9 + day - 730_530;
    let d = (w(days as f32) + w(num4) / 24.0) as f32;
    let obl = (w(23.4393) - w(3.563e-7) * w(d)) as f32;
    let f2 = (w(RAD) * w(obl)) as f32;
    let (se, ce) = (sin(f2), cos(f2));
    let (v, r, wp) = orbit(d);
    let num48 = (v + w(wp)) as f32;
    let f7 = (w(RAD) * w(num48)) as f32;
    let xs = (w(r) * w(cos(f7))) as f32;
    let ys = w(r) * w(sin(f7));
    let (ye, ze) = ((ys * w(ce)) as f32, (ys * w(se)) as f32);
    let ra = atan2(ye, xs);
    let decl = atan2(ze, sqrt((w(xs) * w(xs) + w(ye) * w(ye)) as f32));
    let (sd, cd) = (sin(decl), cos(decl));
    let num58 = (v + w(wp) + 180.0 + 15.0 * w(num4)) as f32;
    let num59 = (w(RAD) * (w(num58) + w(sky.longitude))) as f32;
    let ha = (w(num59) - w(ra)) as f32;
    let x = w(cos(ha)) * w(cd);
    let y = (w(sin(ha)) * w(cd)) as f32;
    let xh = (x * w(slat) - w(sd) * w(clat)) as f32;
    let zh = (x * w(clat) + w(sd) * w(slat)) as f32;
    let azimuth = (w(atan2(y, xh)) + std::f64::consts::PI as f32 as f64) as f32;
    let alt = atan2(zh, sqrt((w(xh) * w(xh) + w(y) * w(y)) as f32));
    let zenith = (w(std::f32::consts::FRAC_PI_2) - w(alt)) as f32;
    let deg = |x: f32| (w(DEG) * w(x)) as f32;
    let zen_deg = deg(zenith);
    let (st, ct, sp, cp) = (sin(zenith), cos(zenith), sin(azimuth), cos(azimuth));
    let local = v3((w(st) * w(sp)) as f32, ct, (w(st) * w(cp)) as f32);
    Sun { zenith: zen_deg, azimuth: deg(azimuth), lerp: inverse_lerp(105.0, 90.0, zen_deg), local }
}

/// `Mathf.InverseLerp`.
fn inverse_lerp(a: f32, b: f32, v: f32) -> f32 {
    if a == b { 0.0 } else { (((w(v) - w(a)) / (w(b) - w(a))) as f32).clamp(0.0, 1.0) }
}

/// The sun at the clock's current date and hour; `None` without the sky or the clock.
pub fn now(world: &World) -> Option<Sun> {
    let sky = world.get_resource::<Sky>()?;
    let c = world.get_resource::<TodClock>()?;
    Some(celestials(sky, c.cycle.date(), c.cycle.hour))
}

/// `TOD_Sky.IsNight` now (false without the sky or the clock).
pub fn is_night(world: &World) -> bool {
    now(world).is_some_and(|s| s.is_night())
}

/// `Components.Sun.transform.position` now; `None` without the sky or the clock.
pub fn position(world: &World) -> Option<Vec3> {
    let sky = world.get_resource::<Sky>()?;
    Some(now(world)?.world_position(sky))
}

#[cfg(test)]
#[path = "sun_tests.rs"]
mod tests;
