//! One fill of the populations and the spawn of each decision.

use bevy_ecs::prelude::*;

use super::env::Env;
use super::{Spawner, decor_scale};
use crate::entity::bounds::EntityScale;
use crate::entity::spawn::{Spawnable, spawn_prefab_as};
use crate::entity::{NetId, Transform, colliders};
use crate::math::Vec3;
use crate::physics::Physics;
use crate::spawn::{SpawnContext, SpawnConvars};
use crate::world::WorldInfo;

/// One fill of every population: `SpawnInitial` or `SpawnRepeating`, each decision spawned now.
pub(super) fn run(world: &mut World, initial: bool) {
    let Some(mut s) = world.remove_resource::<Spawner>() else {
        return;
    };
    let phys = world.resource::<Physics>().clone();
    let players = world
        .resource::<crate::entity::groups::SubscriberIndex>()
        .0
        .len() as u32;
    let layers = s.layers.clone();
    let w = Env {
        phys: &phys,
        layers: &layers,
    };
    let mut rng = s.rng.clone();
    let settings = s.handler.settings.clone();
    let convars = SpawnConvars::default();
    let mut ctx = SpawnContext {
        world: &w,
        rng: &mut rng,
        handler: &settings,
        convars: &convars,
        players,
    };
    let ids: Vec<u32> = s
        .handler
        .populations
        .iter()
        .map(|p| p.def.filename_string_id)
        .collect();
    let mut try_spawn = |d: &crate::spawn::SpawnDecision| -> bool {
        let tf = Transform { position: d.position, rotation: d.rotation.to_euler() };
        place(world, None, d.prefab_id, tf, ids[d.population], &w, !initial)
    };
    let placed = if initial {
        s.handler.fill_populations(&mut ctx, &mut try_spawn)
    } else {
        s.handler.spawn_tick(&mut ctx, &mut try_spawn)
    };
    if !placed.is_empty() {
        tracing::info!(
            "spawn: {} entities placed ({})",
            placed.len(),
            if initial { "initial fill" } else { "tick" }
        );
    }
    s.rng = rng;
    world.insert_resource(s);
}

/// Spawns a population's prefab (`id`: a net id taken beforehand) with its decor scale; at runtime
/// (`children`) its `ServerInit` children too — at startup `children::spawn_for_restored` makes
/// what the save lacks.
pub(super) fn place(world: &mut World, id: Option<NetId>, prefab: u32, tf: Transform, population: u32, w: &Env, children: bool) -> bool {
    let seed = world.resource::<WorldInfo>().seed;
    let scale = decor_scale(world, prefab, tf.position, tf.rotation, seed, w)
        .unwrap_or(Vec3::new(1.0, 1.0, 1.0));
    let Some(e) = spawn_prefab_as(world, id, prefab, tf.position, tf.rotation, scale) else {
        return false;
    };
    if scale != Vec3::new(1.0, 1.0, 1.0) {
        world.entity_mut(e).insert(EntityScale(scale.into()));
        colliders::move_colliders(world, e);
    }
    world.entity_mut(e).insert(Spawnable {
        population,
        prefab,
        position: tf.position,
    });
    crate::lifecycle::server_init(world, e);
    if children {
        crate::children::spawn_for(world, e);
    }
    true
}
