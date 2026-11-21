//! `VehicleTerrainHandler` (bikes, snowmobiles, modular cars) and the snowmobile's terrain drag
//! (`Snowmobile.GetModifiedDrag` → `InSlowMode`, `Reserved8`). `TimeSince` fields hold their
//! origin (`Time.time - value` at the assignment).

use crate::env::{Env, traced};
use crate::flags::RESERVED8;
use crate::{Kind, Vehicle};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Surface {
    #[default]
    Default,
    Road,
    Snow,
    Ice,
    Sand,
    Frictionless,
}

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Terrain {
    pub surface: Surface,
    pub grounded: bool,
    /// `timeSinceTerrainCheck`'s origin.
    pub check: f32,
    /// `CarPhysics.timeSinceWaterCheck`'s origin; `None`: `float.MaxValue` (never checked).
    pub water_check: Option<f32>,
    /// Snowmobile: `prevTerrainModDrag`, `timeSinceTerrainModCheck`'s origin, `badTerrainDrag`.
    pub prev_mod_drag: f32,
    pub mod_check: f32,
    pub bad_drag: f32,
}

impl Terrain {
    /// The `TimeSince` fields at their defaults: origin `zero` (vanilla's `Time.time` 0).
    pub fn new(zero: f32, bad_drag: f32) -> Self {
        Terrain { check: zero, mod_check: zero, bad_drag, ..Default::default() }
    }
}

const ROAD: [&str; 5] = ["rock", "concrete", "gravel", "metal", "path"];

/// port: VehicleTerrainHandler.GetOnRoad(String)
pub fn get_on_road(physic_mat: &str) -> bool {
    ROAD.iter().any(|r| *r == physic_mat)
}

/// `DoTerrainCheck`'s surface for a hit collider's material `name` (lowercase).
pub fn surface_of(name: &str, snow_as_ice: bool) -> Surface {
    match name {
        n if get_on_road(n) => Surface::Road,
        "snow" if snow_as_ice => Surface::Ice,
        "snow" => Surface::Snow,
        "sand" => Surface::Sand,
        n if n.contains("zero friction") => Surface::Frictionless,
        _ => Surface::Default,
    }
}

/// port: VehicleTerrainHandler.FixedUpdate — a check every 0.25 s (±0.025, drawn) while not
/// stationary.
pub fn fixed_update(env: &mut dyn Env, v: &mut Vehicle) {
    if v.flags & crate::base::RESERVED7 != 0 || env.time() - v.terrain.check <= 0.25 {
        return;
    }
    traced(env, "VehicleTerrainHandler.DoTerrainCheck", Some(v.id), &[], |env| {
        let r = env.random_range_at("VehicleTerrainHandler.DoTerrainCheck", -0.025, 0.025);
        v.terrain.check = env.time() - r;
        (v.terrain.surface, v.terrain.grounded) = match env.ground_material(v.id) {
            Some((name, ice)) => (surface_of(&name, ice), true),
            None => (Surface::Default, false),
        };
    })
}

/// port: CarPhysics.FixedUpdate's drag refresh (every 0.25 s while the body is awake) as far as a
/// snowmobile's `GetModifiedDrag` goes: `prevTerrainModDrag` and `InSlowMode`. The damping it sets
/// and `GroundVehicle`'s temporary drag (hurt-trigger contacts, pinned) are physics.
pub fn snowmobile_drag(env: &mut dyn Env, v: &mut Vehicle) {
    if v.kind != Kind::Snowmobile || (v.flags & crate::base::RESERVED7 != 0 && !crate::env::has_driver(env, v.id)) {
        return;
    }
    let now = env.time();
    if v.terrain.water_check.is_some_and(|o| now - o <= 0.25) {
        return;
    }
    traced(env, "Snowmobile.GetModifiedDrag", Some(v.id), &[], |env| {
        let t = &mut v.terrain;
        let mut num = 0.0f32;
        let s = t.surface;
        if t.grounded && !matches!(s, Surface::Frictionless | Surface::Sand | Surface::Snow | Surface::Ice) {
            let target = if num > t.bad_drag { num } else { t.bad_drag };
            if target > t.prev_mod_drag {
                t.prev_mod_drag = move_towards(t.prev_mod_drag, target, (0.33 * f64::from(now - t.mod_check)) as f32);
            }
            num = t.prev_mod_drag;
        } else {
            t.prev_mod_drag = 0.0;
        }
        t.mod_check = now;
        let slow = num >= t.bad_drag;
        if (v.flags & RESERVED8 != 0) != slow {
            if slow { env.set_flags(v, RESERVED8, 0) } else { env.set_flags(v, 0, RESERVED8) }
        }
    });
    v.terrain.water_check = Some(now);
}

/// `Mathf.MoveTowards`
fn move_towards(current: f32, target: f32, max_delta: f32) -> f32 {
    if (target - current).abs() <= max_delta {
        return target;
    }
    (f64::from(current) + f64::from((target - current).signum()) * f64::from(max_delta)) as f32
}
