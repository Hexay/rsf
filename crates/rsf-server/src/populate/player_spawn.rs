//! `SpawnHandler.GetSpawnPoint`: a new player's spawn from the `CharDistribution`, drawing from
//! the unpinned stream (lockstep's shared one) under vanilla's sites.

use bevy_ecs::prelude::*;

use super::Spawner;
use super::env::Env;
use crate::math::Vec3;
use crate::physics::Physics;
use crate::spawn::SpawnRng;
use crate::world::monuments::Monuments;

/// GetSpawnPointStandard's samples.
const TRIES: usize = 60;
const MONUMENT_CLEARANCE: f32 = 50.0;

/// `UnityEngine.Random` in one vanilla method (`site`).
struct WorldRng<'w> {
    world: &'w mut World,
    site: &'static str,
}

impl SpawnRng for WorldRng<'_> {
    fn value(&mut self) -> f32 {
        crate::rand::unpinned_value(self.world, self.site)
    }

    fn range_f(&mut self, min: f32, max: f32) -> f32 {
        crate::rand::unpinned_range(self.world, self.site, min, max)
    }

    fn range_i(&mut self, min: i32, max: i32) -> i32 {
        crate::rand::range_int(self.world, self.site, min, max)
    }
}

#[crate::probe::hit]
/// port: SpawnHandler.GetSpawnPoint — position and yaw; `None` without a spawner or when every
/// sample failed. TODO: FloodedSpawnHandler (ocean level ≥ 0.5).
pub fn spawn_point(world: &mut World) -> Option<(Vec3, f32)> {
    let s = world.remove_resource::<Spawner>()?;
    let r = standard(world, &s);
    world.insert_resource(s);
    r
}

#[crate::probe::hit]
/// port: SpawnHandler.GetSpawnPointStandard
fn standard(world: &mut World, s: &Spawner) -> Option<(Vec3, f32)> {
    let phys = world.resource::<Physics>().clone();
    let env = Env { phys: &phys, layers: &s.layers };
    let settings = &s.handler.settings;
    let filter = (&settings.character_spawn, settings.character_spawn_cutoff);
    for _ in 0..TRIES {
        let node = s.characters.sample_node(&mut WorldRng { world, site: "Element.get_RandChild" });
        let mut rng = WorldRng { world, site: "SpawnDistribution.Sample" };
        let Some((pos, rot)) = s.characters.sample(&env, &mut rng, settings, node, false, 0.0, 0.5, Some(filter)) else {
            continue;
        };
        if !world.get_resource::<Monuments>().is_some_and(|m| m.any_within(pos, MONUMENT_CLEARANCE)) {
            return Some((pos, rot.to_euler().y));
        }
    }
    None
}
