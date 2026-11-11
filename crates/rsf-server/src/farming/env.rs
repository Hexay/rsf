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
            // TODO: ceiling lights and GrowableHeatSource in range (docs/server/FARMING.md § Deferred)
            Leaf::ArtificialLight | Leaf::ArtificialTemperature => 0.0,
            Leaf::Temperature => crate::metabolism::climate::temperature(self.world, at).unwrap_or(15.0),
            // TODO: weather (Climate.GetRain) is not modelled: no rain
            Leaf::Rain => 0.0,
            Leaf::Outside => 1.0,
            Leaf::GroundType => ground_type_value(self.world, at),
            Leaf::Biome => biome(self.world, at) as f32,
            Leaf::UnderWater => f32::from(u8::from(crate::liquid::water::test(self.world, at))),
        }
    }
}

/// port: GrowableEntity.SunRaycast(Vector3) — the sun's direction is straight up: TOD_Sky's sun
/// position is not modelled (docs/server/FARMING.md § Deferred).
#[crate::probe::hit]
fn sun_raycast(world: &World, at: PVec3) -> f32 {
    let Some(phys) = world.get_resource::<crate::physics::Physics>() else { return 1.0 };
    let hit = phys.world.raycast(at, v3(0.0, 1.0, 0.0), SUN_RANGE, &QueryFilter::mask(SUN_MASK));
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

/// `TerrainMeta.BiomeMap.GetBiomeMaxType(pos)` (Temperate when no map is loaded).
fn biome(world: &World, at: PVec3) -> i32 {
    let Some(sp) = world.get_resource::<Spawner>() else { return 2 };
    let l = sp.layers();
    l.biome.max_type(l.normalize(at.x), l.normalize(at.z), -1)
}
