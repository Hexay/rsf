//! SolarPanel: a root whose energy follows the sun, refreshed from `SolarPanel.WorkQueue`.

use crate::base::mark_dirty;
use crate::env::Env;
use crate::graph::Io;
use crate::kind::Kind;
use crate::trace::traced;
use crate::workq::Which;

#[derive(Debug, Clone, PartialEq)]
pub struct Solar {
    pub maximal_power_output: i32,
    pub dot_minimum: f32,
    pub dot_maximum: f32,
    /// `TimeSince lastSunUpdate`'s stored `Time.time`.
    pub last_sun_update: f32,
    /// `sunSampler`'s world forward and position (the host's transform).
    pub sampler_forward: [f32; 3],
    pub sampler_position: [f32; 3],
    /// `healthFraction` (the host's health).
    pub health_fraction: f32,
}

impl Default for Solar {
    fn default() -> Self {
        Self {
            maximal_power_output: 10,
            dot_minimum: 0.1,
            dot_maximum: 0.6,
            last_sun_update: 0.0,
            sampler_forward: [0.0, 0.0, 1.0],
            sampler_position: [0.0; 3],
            health_fraction: 1.0,
        }
    }
}

fn s(io: &Io, id: u64) -> &Solar {
    match &io.n(id).kind {
        Kind::Solar(s) => s,
        k => panic!("{id} is not a SolarPanel: {k:?}"),
    }
}

fn sm(io: &mut Io, id: u64) -> &mut Solar {
    match &mut io.m(id).kind {
        Kind::Solar(s) => s,
        _ => unreachable!(),
    }
}

/// port: SolarPanel.ServerInit — `lastSunUpdate = -4` (first update within a second), queued.
pub fn server_init(io: &mut Io, id: u64) {
    let t = io.clock.time;
    sm(io, id).last_sun_update = t - -4.0;
    io.work.get(Which::Solar).add(id);
}

/// port: SolarPanel.SunUpdateWorkQueue.RunJob — every 5–7 s (the next one jittered back up to 2 s).
pub fn run_job(io: &mut Io, env: &mut dyn Env, id: u64) {
    let t = io.clock.time;
    if t - s(io, id).last_sun_update < 5.0 {
        return;
    }
    let r = io.range(env, "SunUpdateWorkQueue.RunJob", id, -2.0, 0.0);
    sm(io, id).last_sun_update = t - r;
    sun_update(io, env, id);
}

/// port: SolarPanel.SunUpdate — `maximalPowerOutput` scaled by how square the sampler faces a
/// visible sun and by health, 0 at night; a change marks the circuit dirty.
pub fn sun_update(io: &mut Io, env: &mut dyn Env, id: u64) {
    traced(io, "SolarPanel.SunUpdate", Some(id), Vec::new, |io| {
        let p = s(io, id).clone();
        let num = match env.sun() {
            Some(sun) if !sun.night => {
                let d = sun.direction;
                let value = dot(p.sampler_forward, d);
                let mut f = inverse_lerp(p.dot_minimum, p.dot_maximum, value);
                if f > 0.0 {
                    let at = [0, 1, 2].map(|k| p.sampler_position[k] + d[k] * 100.0);
                    if !is_visible(io, env, id, at, 101.0) {
                        f = 0.0;
                    }
                }
                (p.maximal_power_output as f32 * f * p.health_fraction).floor() as i32
            }
            _ => 0,
        };
        let changed = io.n(id).current_energy != num;
        io.m(id).current_energy = num;
        if changed {
            mark_dirty(io, id);
        }
    })
}

/// `BaseEntity.IsVisible(Vector3, float)`, the host's physics.
pub fn is_visible(io: &mut Io, env: &mut dyn Env, id: u64, at: [f32; 3], max: f32) -> bool {
    let args = || vec![("position", crate::trace::vec3(at)), ("maxDistance", crate::trace::float(max))];
    traced(io, "BaseEntity.IsVisible", Some(id), args, |_| env.is_visible(id, at, max))
}

/// `Vector3.Dot`.
pub fn dot(a: [f32; 3], b: [f32; 3]) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

/// `Mathf.InverseLerp`.
pub fn inverse_lerp(a: f32, b: f32, v: f32) -> f32 {
    if a != b { ((v - a) / (b - a)).clamp(0.0, 1.0) } else { 0.0 }
}

/// port: SolarPanel.GetPassthroughAmount — output 0 carries `currentEnergy`.
pub fn get_passthrough_amount(io: &mut Io, id: u64, slot: i32) -> i32 {
    let args = || vec![("outputSlot", crate::trace::int(slot))];
    traced(io, "SolarPanel.GetPassthroughAmount", Some(id), args, |io| if slot != 0 { 0 } else { io.n(id).current_energy })
}
