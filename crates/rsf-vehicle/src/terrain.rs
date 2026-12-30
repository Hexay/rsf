//! `VehicleTerrainHandler` (bikes, snowmobiles, modular cars) and the snowmobile's terrain drag
//! (`Snowmobile.GetModifiedDrag` → `InSlowMode`, `Reserved8`). `TimeSince` fields hold their
//! origin (`Time.time - value` at the assignment).

use crate::env::{Env, traced};
use crate::flags::RESERVED8;
use crate::math::move_towards;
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

impl Surface {
    /// In vanilla's enum order.
    pub const ALL: [Surface; 6] = [Surface::Default, Surface::Road, Surface::Snow, Surface::Ice, Surface::Sand, Surface::Frictionless];
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Terrain {
    /// `CurGroundPhysicsMatName`
    pub material: Option<String>,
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

    /// port: Snowmobile.GetModifiedDrag — past `base`; the second is the `InSlowMode` it sets.
    /// TODO(exact): `snowmobile.allterrain`
    pub fn modified_drag(&mut self, base: f32, now: f32) -> (f32, bool) {
        let mut num = base;
        if self.grounded && !matches!(self.surface, Surface::Frictionless | Surface::Sand | Surface::Snow | Surface::Ice) {
            let target = if num > self.bad_drag { num } else { self.bad_drag };
            if target > self.prev_mod_drag {
                self.prev_mod_drag = move_towards(self.prev_mod_drag, target, (0.33 * f64::from(now - self.mod_check)) as f32);
            }
            num = self.prev_mod_drag;
        } else {
            self.prev_mod_drag = 0.0;
        }
        self.mod_check = now;
        (num, num >= self.bad_drag)
    }
}

const ROAD: [&str; 5] = ["rock", "concrete", "gravel", "metal", "path"];

/// port: VehicleTerrainHandler.GetOnRoad(String)
pub fn get_on_road(physic_mat: &str) -> bool {
    rsf_vectors::cover::hit("VehicleTerrainHandler.GetOnRoad");
    ROAD.contains(&physic_mat)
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
    rsf_vectors::cover::hit("VehicleTerrainHandler.FixedUpdate");
    if v.flags & crate::base::RESERVED7 != 0 || env.time() - v.terrain.check <= 0.25 {
        return;
    }
    traced(env, "VehicleTerrainHandler.DoTerrainCheck", Some(v.id), &[], |env| {
        let r = env.random_range_at("VehicleTerrainHandler.DoTerrainCheck", -0.025, 0.025);
        v.terrain.check = env.time() - r;
        let (surface, grounded, name) = match env.ground_material(v.id) {
            Some((name, ice)) => (surface_of(&name, ice), true, name),
            None => (Surface::Default, false, "concrete".into()),
        };
        (v.terrain.surface, v.terrain.grounded, v.terrain.material) = (surface, grounded, Some(name));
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
        let (_, slow) = v.terrain.modified_drag(0.0, now);
        if (v.flags & RESERVED8 != 0) != slow {
            if slow { env.set_flags(v, RESERVED8, 0) } else { env.set_flags(v, 0, RESERVED8) }
        }
    });
    v.terrain.water_check = Some(now);
}

