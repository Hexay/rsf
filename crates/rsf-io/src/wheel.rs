//! ElectricWaterWheel: a root powered by river/ocean flow or by a player turning it, refreshed
//! from `ElectricWaterWheel.UpdateWorkQueue`. `GetWaterInfo` (water level, topology, flow) is the
//! host's, made at `ServerInit`.

use crate::base::mark_dirty;
use rsf_unity::cast::MonoClamp;
use crate::env::Env;
use crate::graph::{Io, Send};
use crate::kind::{self, Kind};
use crate::solar::{dot, is_visible};
use crate::trace::traced;
use crate::workq::Which;

#[derive(Debug, Clone, PartialEq)]
pub struct Wheel {
    pub max_power_generation_from_water: i32,
    pub max_power_generation_from_manual_use: i32,
    pub manual_power_lerp_speed: f32,
    pub fetched_water_info: bool,
    pub is_in_water: bool,
    pub server_water_speed: f32,
    pub water_flow_direction: [f32; 3],
    pub topology: i32,
    /// `_waterAlignment` once `waterFlowAlignment` cached it.
    pub water_alignment: Option<f32>,
    /// `TimeSince` stored `Time.time`s.
    pub time_since_water_update: f32,
    pub time_since_power_update: f32,
    pub is_in_open_water: bool,
    /// `alignWithWaterDirectionAnchor.forward`, `waterSamplePoint.position` (the host's transforms).
    pub anchor_forward: [f32; 3],
    pub sample_position: [f32; 3],
    /// `waterWheelMountableRef` (set by `OnChildAdded`) and `wwm`, its cache (net ids).
    pub mountable_ref: Option<u64>,
    pub wwm: Option<u64>,
}

impl Default for Wheel {
    fn default() -> Self {
        Self {
            max_power_generation_from_water: 100,
            max_power_generation_from_manual_use: 100,
            manual_power_lerp_speed: 0.25,
            fetched_water_info: false,
            is_in_water: false,
            server_water_speed: 0.0,
            water_flow_direction: [0.0; 3],
            topology: 0,
            water_alignment: None,
            time_since_water_update: 0.0,
            time_since_power_update: 0.0,
            is_in_open_water: true,
            anchor_forward: [0.0, 0.0, 1.0],
            sample_position: [0.0; 3],
            mountable_ref: None,
            wwm: None,
        }
    }
}

fn w(io: &Io, id: u64) -> &Wheel {
    match &io.n(id).kind {
        Kind::Wheel(w) => w,
        k => panic!("{id} is not an ElectricWaterWheel: {k:?}"),
    }
}

fn wm(io: &mut Io, id: u64) -> &mut Wheel {
    match &mut io.m(id).kind {
        Kind::Wheel(w) => w,
        _ => unreachable!(),
    }
}

impl Wheel {
    /// `IsInOcean`: Ocean, Oceanside, Offshore or Beach topology.
    pub fn in_ocean(&self) -> bool {
        self.topology & (0x80 | 0x10 | 0x100 | 0x8) != 0
    }

    /// `IsInRiver`: River or Riverside.
    pub fn in_river(&self) -> bool {
        self.topology & (0x4000 | 0x8000) != 0
    }
}

/// port: ElectricWaterWheel.GetWaterInfo — once: in water at `waterSamplePoint`, then its
/// topology and the flow at `alignWithWaterDirectionAnchor`.
pub fn get_water_info(io: &mut Io, env: &mut dyn Env, id: u64) {
    traced(io, "ElectricWaterWheel.GetWaterInfo", Some(id), Vec::new, |io| {
        if w(io, id).fetched_water_info {
            return;
        }
        let p = w(io, id).sample_position;
        let in_water = env.water_info_valid(id, p);
        wm(io, id).is_in_water = in_water;
        if in_water {
            let topology = env.topology(p);
            let flow = env.water_flow_direction(id, "alignWithWaterDirectionAnchor");
            (wm(io, id).topology, wm(io, id).water_flow_direction) = (topology, flow);
        }
        wm(io, id).fetched_water_info = true;
    })
}

/// port: ElectricWaterWheel.ServerInit (after the host's `GetWaterInfo`) — speed 1, queued.
pub fn server_init(io: &mut Io, id: u64) {
    crate::trace::mark("ElectricWaterWheel.ServerInit");
    wm(io, id).server_water_speed = 1.0;
    io.work.get(Which::Wheel).add(id);
}

/// port: ElectricWaterWheel.WaterWheelUpdateWorkQueue.RunJob
pub fn run_job(io: &mut Io, env: &mut dyn Env, id: u64) {
    crate::trace::mark("ElectricWaterWheel.WaterWheelUpdateWorkQueue.RunJob");
    power_update(io, env, id);
    if w(io, id).is_in_water {
        water_update(io, env, id);
    }
}

/// port: ElectricWaterWheel.get_waterWheelMountable — `wwm`, resolved from the ref while unset
/// (or gone); `(AnyMounted(), HasFlag(Reserved11))` of it.
fn water_wheel_mountable(io: &mut Io, env: &mut dyn Env, id: u64) -> Option<(bool, bool)> {
    crate::trace::mark("ElectricWaterWheel.get_waterWheelMountable");
    let p = w(io, id);
    if let Some(s) = p.wwm.and_then(|m| env.wheel_mountable(m)) {
        return Some(s);
    }
    let found = p.mountable_ref.filter(|&m| env.wheel_mountable(m).is_some());
    wm(io, id).wwm = found;
    found.and_then(|m| env.wheel_mountable(m))
}

/// port: ElectricWaterWheel.GetWaterFlowAlignment (cached by `waterFlowAlignment`)
fn water_flow_alignment(io: &mut Io, id: u64) -> f32 {
    let p = wm(io, id);
    if let Some(a) = p.water_alignment {
        return a;
    }
    let a = if p.water_flow_direction == [0.0; 3] || (!p.in_river() && !p.in_ocean()) {
        0.0
    } else {
        dot(p.water_flow_direction, p.anchor_forward)
    };
    p.water_alignment = Some(a);
    a
}

pub(crate) use rsf_unity::mathf::lerp_exact as lerp;

/// port: ElectricWaterWheel.PowerUpdate — once a second: a turned wheel eases toward its manual
/// maximum, an unmounted one in water takes flow × alignment, else it eases to 0.
pub fn power_update(io: &mut Io, env: &mut dyn Env, id: u64) {
    traced(io, "ElectricWaterWheel.PowerUpdate", Some(id), Vec::new, |io| {
        let t = io.clock.time;
        if t - w(io, id).time_since_power_update < 1.0 {
            return;
        }
        if !w(io, id).fetched_water_info {
            std::panic::panic_any(format!("{}ElectricWaterWheel.GetWaterInfo outside ServerInit", kind::UNPORTED));
        }
        let cur = io.n(id).current_energy;
        let p = w(io, id).clone();
        let (mounted, turning) = water_wheel_mountable(io, env, id).unwrap_or((false, false));
        let num = if mounted && turning {
            let dt = io.clock.delta * p.manual_power_lerp_speed;
            rsf_unity::mathf::ceil_to_int(lerp(cur as f32, p.max_power_generation_from_manual_use as f32, dt))
        } else if !mounted && p.is_in_water {
            let mut n = water_flow_alignment(io, id).abs() * p.max_power_generation_from_water as f32;
            if !p.is_in_open_water {
                n *= 0.1;
            }
            if p.in_ocean() {
                n *= p.server_water_speed.abs();
            } else if !p.in_river() {
                n = 0.0;
            }
            rsf_unity::mathf::ceil_to_int(n.mono_clamp(0.0, p.max_power_generation_from_water as f32))
        } else {
            rsf_unity::mathf::floor_to_int(lerp(cur as f32, 0.0, io.clock.delta * 5.0))
        };
        let changed = cur != num;
        io.m(id).current_energy = num;
        if changed {
            mark_dirty(io, id);
            io.send(id, Send::Update);
        }
        wm(io, id).time_since_power_update = t;
    })
}

/// port: ElectricWaterWheel.WaterUpdate — every 15 s: open water (nothing within 10 m upstream)
/// runs at full speed, else a tenth; the open ocean scales it by noise.
pub fn water_update(io: &mut Io, env: &mut dyn Env, id: u64) {
    traced(io, "ElectricWaterWheel.WaterUpdate", Some(id), Vec::new, |io| {
        let t = io.clock.time;
        if t - w(io, id).time_since_water_update < 15.0 {
            return;
        }
        let open = is_in_open_water(io, env, id);
        let mut speed = if open { 1.0 } else { 0.1 };
        let p = w(io, id);
        if p.in_ocean() && !p.in_river() {
            speed *= env.ocean_noise_speed(id);
        }
        let p = wm(io, id);
        p.is_in_open_water = open;
        p.server_water_speed = speed;
        if speed < 1.0 {
            io.send(id, Send::Update);
        }
        wm(io, id).time_since_water_update = t;
    })
}

/// port: ElectricWaterWheel.IsInOpenWater
fn is_in_open_water(io: &mut Io, env: &mut dyn Env, id: u64) -> bool {
    let p = w(io, id);
    let d = normalized(p.water_flow_direction);
    let at = [0, 1, 2].map(|k| p.sample_position[k] - d[k] * 10.0);
    is_visible(io, env, id, at, 11.0)
}

/// port: ElectricWaterWheel.GetOceanNoiseSpeed — Perlin over position/512 drifting with time,
/// centred on 0 (wide intermediates, as Mono).
pub fn ocean_noise_speed(time: f32, position: [f32; 3], ocean_power_scaling: f32) -> f32 {
    let num = time / 60.0;
    let (num2, num3) = (position[0] / 512.0, position[2] / 512.0);
    let y = (num as f64 * 0.1f32 as f64 + num3 as f64) as f32;
    let n = crate::perlin::perlin_noise(num2 + num, y);
    ((n as f64 - 0.5) * ocean_power_scaling as f64) as f32
}

pub use rsf_unity::arr::normalized;

/// port: ElectricWaterWheel.GetPassthroughAmount — output 0 carries `currentEnergy`.
pub fn get_passthrough_amount(io: &mut Io, id: u64, slot: i32) -> i32 {
    let args = || vec![("outputSlot", crate::trace::int(slot))];
    traced(io, "ElectricWaterWheel.GetPassthroughAmount", Some(id), args, |io| if slot != 0 { 0 } else { io.n(id).current_energy })
}
