//! `SpawnHandler.GetSpawnPoint`: a new player's spawn from the `CharDistribution`, drawing from
//! the unpinned stream (lockstep's shared one) under vanilla's sites.

use std::cell::RefCell;

use bevy_ecs::prelude::*;

use super::Spawner;
use super::env::Env;
use super::rng::{CallRng, WorldRng};
use crate::math::Vec3;
use crate::physics::Physics;
use crate::world::monuments::Monuments;

/// GetSpawnPointStandard's samples.
const TRIES: usize = 60;
const MONUMENT_CLEARANCE: f32 = 50.0;

#[crate::probe::hit]
/// port: SpawnHandler.GetSpawnPoint — position and yaw; `None` without a spawner or when every
/// sample failed. TODO: FloodedSpawnHandler (ocean level ≥ 0.5).
pub fn spawn_point(world: &mut World) -> Option<(Vec3, f32)> {
    spawn_point_in(world, None)
}

/// [`spawn_point`] inside vanilla's call of `call`: a recording with that site's calls pins its
/// draws (`DeepSeaManager.GetDeepSeaExitPosition`).
pub fn spawn_point_in(world: &mut World, call: Option<&'static str>) -> Option<(Vec3, f32)> {
    let s = world.remove_resource::<Spawner>()?;
    if let Some(call) = call {
        crate::rand::end_call(world, call);
    }
    let r = standard(world, &s, call);
    world.insert_resource(s);
    r
}

#[crate::probe::hit]
/// port: SpawnHandler.GetSpawnPointStandard
fn standard(world: &mut World, s: &Spawner, call: Option<&'static str>) -> Option<(Vec3, f32)> {
    let phys = world.resource::<Physics>().clone();
    let env = Env { phys: &phys, layers: &s.layers, live: None };
    let settings = &s.handler.settings;
    let filter = (&settings.character_spawn, settings.character_spawn_cutoff);
    let world = RefCell::new(world);
    let mut plain = WorldRng { world: &world, site: "" };
    let mut pinned;
    let rng: &mut dyn crate::spawn::SpawnRng = match call {
        Some(call) => {
            pinned = CallRng { inner: WorldRng { world: &world, site: "" }, call };
            &mut pinned
        }
        None => &mut plain,
    };
    for _ in 0..TRIES {
        let node = s.characters.sample_node(&mut *rng);
        let Some((pos, rot)) = s.characters.sample(&env, &mut *rng, settings, node, false, 0.0, 0.5, Some(filter)) else {
            continue;
        };
        if !world.borrow().get_resource::<Monuments>().is_some_and(|m| m.any_within(pos, MONUMENT_CLEARANCE)) {
            return Some((pos, rot.to_euler().y));
        }
    }
    None
}
