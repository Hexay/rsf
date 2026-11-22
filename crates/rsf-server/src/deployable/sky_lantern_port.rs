//! `SkyLantern` (SkyLantern.cs): ignition, the hover altitude and sinking. Breadth pass: unwired.
//! Flags (`On`, `Broken`) are the caller's; engine work (invokes, Kill, flag sends, component
//! removal) comes back as [`LanternEffect`]. FixedUpdate's flight step is not ported (needs
//! `Vector3.Lerp`, `Vector3Ex.Direction` and `Transform.Rotate`, absent from rsf-unity).

use rsf_physics::{Vec3, v3};

use crate::math::{mathf, rot, unity};

/// The prefab fields and server state `SkyLantern` keeps.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SkyLantern {
    pub gravity_scale: f32,
    pub travel_speed: f32,
    pub rand_offset: f32,
    pub life_time: f32,
    pub hover_height: f32,
    pub ideal_altitude: f32,
    pub travel_vec: Vec3,
    pub take_off_y: f32,
}

impl Default for SkyLantern {
    fn default() -> Self {
        Self {
            gravity_scale: -0.1,
            travel_speed: 2.0,
            rand_offset: 1.0,
            life_time: 120.0,
            hover_height: 14.0,
            ideal_altitude: 0.0,
            travel_vec: v3(0.0, 0.0, 1.0),
            take_off_y: 0.0,
        }
    }
}

/// Flags as SkyLantern reads them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct LanternFlags {
    pub on: bool,
    pub broken: bool,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum LanternEffect {
    /// `Invoke(StartSinking, t)`.
    InvokeStartSinking(f32),
    /// `Invoke(SelfDestroy, t)`.
    InvokeSelfDestroy(f32),
    /// `InvokeRepeating(UpdateIdealAltitude, 0, 1)`.
    RepeatUpdateIdealAltitude,
    /// Ignite: remove GroundWatch + DestroyOnGroundMissing, layer 14.
    DetachGroundChecks,
    /// `SetFlag(On|Broken, true)` with a network update.
    SetOn,
    SetBroken,
    Kill,
}

/// port: SkyLantern.GetNetworkTime — `Time.fixedTime`.
#[crate::probe::hit]
pub fn get_network_time(fixed_time: f32) -> f32 {
    fixed_time
}

/// port: SkyLantern.ServerInit — the draws after `base.ServerInit()`, in order; `range` is
/// `Random.Range(float,float)`, `range_int` `Random.Range(int,int)`.
#[crate::probe::hit]
pub fn server_init(l: &mut SkyLantern, mut range: impl FnMut(f32, f32) -> f32, mut range_int: impl FnMut(i32, i32) -> i32, out: &mut Vec<LanternEffect>) {
    let a = range(0.5, 1.0);
    let b = range_int(0, 2);
    l.rand_offset = if a * b as f32 == 1.0 { -1.0 } else { 1.0 };
    l.travel_vec = unity::normalized_v(unity::add_v(v3(0.0, 0.0, 1.0), unity::scale_v(v3(1.0, 0.0, 0.0), l.rand_offset)));
    out.push(LanternEffect::InvokeStartSinking(l.life_time - 15.0));
    out.push(LanternEffect::InvokeSelfDestroy(l.life_time));
    l.travel_speed = range(1.75, 2.25);
    l.gravity_scale *= range(1.0, 1.25);
    out.push(LanternEffect::RepeatUpdateIdealAltitude);
}

/// port: SkyLantern.Ignite — `position` is the lantern's; `surface` its UpdateIdealAltitude query.
#[crate::probe::hit]
pub fn ignite(l: &mut SkyLantern, flags: &mut LanternFlags, position: Vec3, from_pos: Vec3, surface: f32, out: &mut Vec<LanternEffect>) {
    out.push(LanternEffect::DetachGroundChecks);
    l.take_off_y = position.y;
    l.travel_vec = rot::direction_2d(position, from_pos);
    flags.on = true;
    out.push(LanternEffect::SetOn);
    update_ideal_altitude(l, *flags, surface);
}

/// port: SkyLantern.OnAttacked — after `base.OnAttacked`: heat ignites (from `PointStart`), any
/// other hit on a lit, unbroken lantern sinks it.
#[crate::probe::hit]
pub fn on_attacked(l: &mut SkyLantern, flags: &mut LanternFlags, has_heat: bool, point_start: Vec3, position: Vec3, surface: f32, out: &mut Vec<LanternEffect>) {
    if has_heat && can_ignite(*flags) {
        ignite(l, flags, position, point_start, surface, out);
    } else if flags.on && !flags.broken {
        start_sinking(l, flags, surface, out);
    }
}

/// port: SkyLantern.SelfDestroy
#[crate::probe::hit]
pub fn self_destroy(out: &mut Vec<LanternEffect>) {
    out.push(LanternEffect::Kill);
}

/// port: SkyLantern.CanIgnite
#[crate::probe::hit]
pub fn can_ignite(flags: LanternFlags) -> bool {
    !flags.on && !flags.broken
}

/// port: SkyLantern.UpdateIdealAltitude — `surface` = `WaterLevel.GetWaterOrTerrainSurface(position,
/// false, false)`.
#[crate::probe::hit]
pub fn update_ideal_altitude(l: &mut SkyLantern, flags: LanternFlags, surface: f32) {
    if !flags.on {
        return;
    }
    l.ideal_altitude = surface + l.hover_height;
    if l.take_off_y > l.ideal_altitude {
        l.ideal_altitude = l.take_off_y + l.hover_height;
    }
    if l.hover_height != 0.0 {
        l.ideal_altitude = (f64::from(l.ideal_altitude) - 2.0 * f64::from(l.rand_offset.abs())) as f32;
    }
}

/// port: SkyLantern.StartSinking
#[crate::probe::hit]
pub fn start_sinking(l: &mut SkyLantern, flags: &mut LanternFlags, surface: f32, out: &mut Vec<LanternEffect>) {
    if flags.broken {
        return;
    }
    l.hover_height = 0.0;
    l.travel_vec = Vec3::ZERO;
    update_ideal_altitude(l, *flags, surface);
    flags.broken = true;
    out.push(LanternEffect::SetBroken);
}

/// FixedUpdate's vertical factor: `InverseLerp(0, 10, |y - ideal|)`, negative below the ideal
/// altitude; 0.7 once broken.
pub fn lift_factor(l: &SkyLantern, flags: LanternFlags, y: f32) -> f32 {
    if flags.broken {
        return 0.7;
    }
    let value = (y - l.ideal_altitude).abs();
    let num = if y < l.ideal_altitude { -1.0 } else { 1.0 };
    mathf::inverse_lerp_exact(0.0, 10.0, value) * num
}
