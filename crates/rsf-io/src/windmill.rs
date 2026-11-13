//! ElectricWindmill: a root whose energy follows Perlin wind over position and time, refreshed by
//! its `WindUpdate` invoke. Float expressions run wide and narrow at stores, as Mono does.

use crate::base::mark_dirty;
use crate::env::Env;
use crate::graph::{Io, Send};
use crate::kind::Kind;
use crate::perlin::perlin_noise;
use crate::solar::{inverse_lerp, is_visible};
use crate::trace::{int, traced};

#[derive(Debug, Clone, PartialEq)]
pub struct Windmill {
    pub max_power_generation: i32,
    /// Height over the ground below (ServerInit's physics trace, the host's).
    pub cached_height: f32,
    pub server_wind_speed: f32,
    /// The transform's position and up (the host's).
    pub position: [f32; 3],
    pub up: [f32; 3],
}

impl Default for Windmill {
    fn default() -> Self {
        Self { max_power_generation: 100, cached_height: 0.0, server_wind_speed: 0.0, position: [0.0; 3], up: [0.0, 1.0, 0.0] }
    }
}

pub const WIND_UPDATE: &str = "WindUpdate";

fn w(io: &Io, id: u64) -> &Windmill {
    match &io.n(id).kind {
        Kind::Windmill(w) => w,
        k => panic!("{id} is not an ElectricWindmill: {k:?}"),
    }
}

/// port: ElectricWindmill.ServerInit — `InvokeRandomized(WindUpdate, 1, 20, 2)`; `cachedHeight`
/// (a ground trace) comes from the host.
pub fn server_init(io: &mut Io, id: u64, cached_height: f32) {
    if let Kind::Windmill(w) = &mut io.m(id).kind {
        w.cached_height = cached_height;
    }
    io.invoke_randomized(id, WIND_UPDATE, 1.0, 20.0, 2.0);
}

/// port: ElectricWindmill.GetWindAimDir
pub fn wind_aim_dir(io: &mut Io, id: u64, time: f32) -> [f32; 3] {
    traced(io, "ElectricWindmill.GetWindAimDir", Some(id), || vec![("time", crate::trace::float(time))], |_| {
        let num = (time as f64 / 3600.0 * 360.0) as f32;
        let a = num * (std::f32::consts::PI / 180.0);
        let (x, z) = (((a as f64).sin() as f32) * 10.0, ((a as f64).cos() as f32) * 10.0);
        normalized([x, 0.0, z])
    })
}

/// `Vector3.normalized` under Mono (rsf_physics::math::unity::normalized_managed).
fn normalized(v: [f32; 3]) -> [f32; 3] {
    let [x, y, z] = v.map(f64::from);
    let m = (x * x + y * y + z * z).sqrt() as f32;
    if m.is_nan() || m <= 1e-5 {
        return [0.0; 3];
    }
    let m = m as f64;
    [(x / m) as f32, (y / m) as f32, (z / m) as f32]
}

fn add_scaled(a: [f32; 3], d: [f32; 3], s: f32) -> [f32; 3] {
    [0, 1, 2].map(|k| a[k] + d[k] * s)
}

/// port: ElectricWindmill.AmIVisible — clear 15 m straight up and 15 m upwind from 6 m up.
pub fn am_i_visible(io: &mut Io, env: &mut dyn Env, id: u64) -> bool {
    traced(io, "ElectricWindmill.AmIVisible", Some(id), Vec::new, |io| {
        let p = w(io, id).clone();
        let eye = add_scaled(p.position, [0.0, 1.0, 0.0], 6.0);
        if !is_visible(io, env, id, add_scaled(eye, p.up, 15.0), 16.0) {
            return false;
        }
        let t = io.clock.time;
        let dir = wind_aim_dir(io, id, t);
        is_visible(io, env, id, add_scaled(eye, dir, 15.0), 16.0)
    })
}

/// port: ElectricWindmill.GetWindSpeedScale — Perlin over position/512 drifting with time, plus
/// up to 0.5 for height (full at 50 m).
pub fn wind_speed_scale(io: &mut Io, id: u64) -> f32 {
    traced(io, "ElectricWindmill.GetWindSpeedScale", Some(id), Vec::new, |io| {
        let p = w(io, id);
        let num = io.clock.time / 600.0;
        let (num2, num3) = (p.position[0] / 512.0, p.position[2] / 512.0);
        let y = (num as f64 * 0.1f32 as f64 + num3 as f64) as f32;
        let num4 = perlin_noise(num2 + num, y);
        let h = p.cached_height.max(0.0);
        (inverse_lerp(0.0, 50.0, h) * 0.5 + num4).clamp(0.0, 1.0)
    })
}

/// port: ElectricWindmill.WindUpdate
pub fn wind_update(io: &mut Io, env: &mut dyn Env, id: u64) {
    traced(io, "ElectricWindmill.WindUpdate", Some(id), Vec::new, |io| {
        let speed = if am_i_visible(io, env, id) { wind_speed_scale(io, id) } else { 0.0 };
        let max = w(io, id).max_power_generation;
        if let Kind::Windmill(w) = &mut io.m(id).kind {
            w.server_wind_speed = speed;
        }
        let num = (max as f32 * speed).floor() as i32;
        let changed = io.n(id).current_energy != num;
        io.m(id).current_energy = num;
        if changed {
            mark_dirty(io, id);
        }
        io.send(id, Send::Update);
    })
}

/// port: ElectricWindmill.GetPassthroughAmount — output 0 carries `currentEnergy`.
pub fn get_passthrough_amount(io: &mut Io, id: u64, slot: i32) -> i32 {
    traced(io, "ElectricWindmill.GetPassthroughAmount", Some(id), || vec![("outputSlot", int(slot))], |io| {
        if slot != 0 { 0 } else { io.n(id).current_energy }
    })
}

/// `Save`'s network-only fields: `genericFloat1` = the save's time, `genericFloat2` = wind speed.
pub fn net_fields(io: &Io, id: u64) -> f32 {
    w(io, id).server_wind_speed
}
