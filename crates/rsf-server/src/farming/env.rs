//! The engine leaves rsf-farm asks, answered from the server's world.

use bevy_ecs::prelude::*;
use rsf_farm::model::{Env, Leaf};
use rsf_physics::{QueryFilter, Vec3 as PVec3, v3};

use crate::populate::Spawner;

/// `GrowableEntity.SunRaycast`'s layer mask.
const SUN_MASK: i32 = 144_769_025;
const SUN_RANGE: f32 = 100.0;

pub struct ServerEnv<'w> {
    pub world: &'w World,
}

impl Env for ServerEnv<'_> {
    fn leaf(&mut self, leaf: Leaf, _ent: u64, pos: [f32; 3]) -> f32 {
        let at = v3(pos[0], pos[1], pos[2]);
        match leaf {
            Leaf::SunRaycast => sun_raycast(self.world, at),
            Leaf::ArtificialLight => super::artificial::light(self.world, at),
            Leaf::ArtificialTemperature => super::artificial::temperature(self.world, at),
            Leaf::Temperature => crate::metabolism::climate::temperature(self.world, at).unwrap_or(15.0),
            Leaf::Rain => rain(self.world, at),
            Leaf::Outside => 1.0,
            Leaf::GroundType => ground_type_value(self.world, at),
            Leaf::Biome => biome(self.world, at) as f32,
            Leaf::UnderWater => f32::from(u8::from(crate::liquid::water::test(self.world, at))),
        }
    }
}

/// port: GrowableEntity.SunRaycast(Vector3) — toward `Components.Sun.transform.position`
/// (`metabolism::sun`; straight up without the sky).
#[crate::probe::hit]
fn sun_raycast(world: &World, at: PVec3) -> f32 {
    let Some(phys) = world.get_resource::<crate::physics::Physics>() else { return 1.0 };
    let dir = crate::metabolism::sun::position(world).map_or(v3(0.0, 1.0, 0.0), |s| rsf_physics::math::unity::normalized_managed(s - at));
    let hit = phys.world.raycast(at, dir, SUN_RANGE, &QueryFilter::mask(SUN_MASK));
    if hit.is_some() { 0.0 } else { 1.0 }
}

/// port: GrowableEntity.GetGroundTypeValue — by `TerrainSplat.Enum` of the dominant splat.
#[crate::probe::hit]
fn ground_type_value(world: &World, at: PVec3) -> f32 {
    let Some(sp) = world.get_resource::<Spawner>() else { return 0.5 };
    let l = sp.layers();
    match l.splat.max_type(l.normalize(at.x), l.normalize(at.z), -1) {
        16 | 1 => 0.3,
        2 | 8 | 64 | 4 | 128 => 0.0,
        32 => 0.2,
        _ => 0.5,
    }
}

/// port: Climate.GetRain — `WeatherState.Rain` here is only the `weather.rain` override (≥ 0):
/// weather presets and their fades are not modelled (0 without the override).
#[crate::probe::hit]
fn rain(world: &World, at: PVec3) -> f32 {
    let vars = world.get_resource::<crate::conn::convars::ConsoleVars>();
    let rain = vars.and_then(|v| v.get("weather.rain")).and_then(|v| v.parse::<f32>().ok()).unwrap_or(-1.0);
    if rain < 0.0 {
        return 0.0;
    }
    let (t, arctic) = world.get_resource::<Spawner>().map_or((0.0, 0.0), |sp| {
        let l = sp.layers();
        let (x, z) = (l.normalize(at.x), l.normalize(at.z));
        (l.biome.biome(x, z, 1), l.biome.biome(x, z, 8))
    });
    let lerp = (1.0 + (0.5 - 1.0) * f64::from(t.clamp(0.0, 1.0))) as f32;
    (f64::from(rain) * f64::from(lerp) * (1.0 - f64::from(arctic))) as f32
}

/// `TerrainMeta.BiomeMap.GetBiomeMaxType(pos)` (Temperate when no map is loaded).
fn biome(world: &World, at: PVec3) -> i32 {
    let Some(sp) = world.get_resource::<Spawner>() else { return 2 };
    let l = sp.layers();
    l.biome.max_type(l.normalize(at.x), l.normalize(at.z), -1)
}
