//! The fills of the populations and the spawn of each decision.

use std::cell::RefCell;

use bevy_ecs::prelude::*;

use super::env::Env;
use super::rng::WorldRng;
use super::{Spawner, decor_scale};
use crate::entity::spawn::Spawnable;
use crate::entity::{NetId, Transform, colliders};
use crate::math::Vec3;
use crate::physics::Physics;
use crate::spawn::{SpawnContext, SpawnConvars, SpawnDecision, SpawnRng};
use crate::spawn_group::junk;
use crate::world::WorldInfo;

/// `SpawnHandler.FillPopulations` at startup, over the seeded spawner stream.
pub(super) fn initial(world: &mut World) {
    let Some(mut s) = world.remove_resource::<Spawner>() else {
        return;
    };
    // a recording with SubFill calls pins the fill (populate::rng)
    let pinned = crate::rand::recorded(world, super::SUB_FILL);
    let mut rng = s.rng.clone();
    let world = RefCell::new(world);
    let placed = if pinned {
        with_ctx(&world, &mut s, &mut WorldRng { world: &world, site: "" }, None)
    } else {
        with_ctx(&world, &mut s, &mut rng, None)
    };
    s.rng = rng;
    log_placed(placed, "initial fill");
    world.into_inner().insert_resource(s);
}

/// `SpawnHandler.SpawnRepeating` of population `pop`, drawing from the unpinned stream.
pub(super) fn repeat(world: &mut World, pop: usize) {
    let Some(mut s) = world.remove_resource::<Spawner>() else {
        return;
    };
    let world = RefCell::new(world);
    let mut rng = WorldRng { world: &world, site: "" };
    let placed = with_ctx(&world, &mut s, &mut rng, Some(pop));
    log_placed(placed, &s.handler.populations[pop].def.name);
    world.into_inner().insert_resource(s);
}

/// port: ConVar.Spawn.fill_populations — `SpawnHandler.FillPopulations` when the handler exists.
#[crate::probe::hit]
pub fn fill_populations_command(world: &mut World, _: &crate::console::Arg) -> String {
    fill_all(world);
    String::new()
}

/// `SpawnHandler.FillPopulations` called at runtime (the command, a plugin). In a recorded world
/// it draws vanilla's SubFill calls and each spawn takes the pin of vanilla's same spawn
/// ([`super::claim`]).
pub(super) fn fill_all(world: &mut World) {
    if super::pinned::active(world) && !crate::rand::recorded(world, super::SUB_FILL) {
        // TODO(exact): without recorded SubFill calls the fill's draws are unknown; the pins place its spawns.
        tracing::debug!("spawn: FillPopulations left to the pins (no SubFill calls recorded)");
        return;
    }
    let Some(mut s) = world.remove_resource::<Spawner>() else {
        return;
    };
    let world = RefCell::new(world);
    let mut rng = WorldRng { world: &world, site: "" };
    let placed = with_ctx(&world, &mut s, &mut rng, None);
    log_placed(placed, "FillPopulations");
    world.into_inner().insert_resource(s);
}

fn log_placed(placed: usize, what: &str) {
    if placed > 0 {
        tracing::info!("spawn: {placed} entities placed ({what})");
    }
}

/// Runs every population's initial fill (`pop` None) or one population's repeating fill; the
/// number placed.
fn with_ctx(world: &RefCell<&mut World>, s: &mut Spawner, rng: &mut dyn SpawnRng, pop: Option<usize>) -> usize {
    let phys = world.borrow().resource::<Physics>().clone();
    let players = world.borrow().resource::<crate::entity::groups::SubscriberIndex>().0.len() as u32;
    let layers = s.layers.clone();
    let w = Env { phys: &phys, layers: &layers, live: Some(world) };
    let settings = s.handler.settings.clone();
    let convars = SpawnConvars::default();
    let mut ctx = SpawnContext { world: &w, rng, handler: &settings, convars: &convars, players };
    let ids: Vec<u32> = s.handler.populations.iter().map(|p| p.def.filename_string_id).collect();
    let filters: Vec<_> = s.handler.populations.iter().map(|p| p.def.filter).collect();
    let checks = s.checks.clone();
    let mut try_spawn = |d: &SpawnDecision| -> bool {
        if !super::validate::validate(&world.borrow(), &checks, &filters[d.population], d, &w) {
            tracing::debug!("spawn: prefab {} rejected at {:?}", d.prefab_id, d.position);
            return false;
        }
        let mut world = world.borrow_mut();
        // the spawn's draws (ServerInit, junk pile timers, group clocks) are the SubFill call's
        crate::rand::with_nested(&mut world, super::SUB_FILL, |world| {
            let call = crate::rand::open_call(world, super::SUB_FILL);
            let recorded = call.and_then(|c| crate::entity::id_pins::subfill_uid(world, c));
            if recorded.is_none() && super::pinned::active(world) && crate::entity::id_pins::subfill_recorded(world) {
                // TODO(exact): vanilla's SubFill call made no more spawns (ours' port diverged): not placed
                tracing::debug!(target: "rsf_server::validate", "spawn: fill spawn of prefab {} at {:?} past the recorded ones; not placed", d.prefab_id, d.position);
                return true;
            }
            if recorded.is_some_and(|id| world.resource::<crate::entity::NetIndex>().0.contains_key(&id)) {
                // TODO(exact): its pin (`at` = its first snapshot, this frame) placed it before the command ran
                return true;
            }
            // a recorded spawn a client saw: its pin's prefab and pose (ours' differ only where the port does)
            let seen = recorded.and_then(|id| super::claim::claim_uid(world, id.0)).map(|p| (p.prefab, p.pose()));
            // an unseen one's: its herd FSM's first recorded pose
            let unseen = || recorded.and_then(|id| crate::livestock::herd::spawn_pose(world, id.0)).map(|p| (d.prefab_id, p));
            let (prefab, (position, rotation)) = seen.or_else(unseen).unwrap_or((d.prefab_id, (d.position, d.rotation.to_euler())));
            if super::live_only(world, prefab) {
                let d = SpawnDecision { prefab_id: prefab, position, rotation: crate::spawn::quat::Quat::euler(rotation), ..d.clone() };
                return place_live(world, recorded, &d, ids[d.population]);
            }
            let tf = Transform { position, rotation };
            let id = recorded.or_else(|| super::claim::claim(world, prefab, position).map(NetId));
            if let Some(id) = id {
                // its children's ids follow it, as vanilla's (spawn_group::create_in)
                world.resource_mut::<crate::entity::NetIds>().take_next_as(id.0);
            }
            place(world, id, prefab, tf, ids[d.population], &w, true, true).is_some()
        })
    };
    let placed = match pop {
        None => s.handler.fill_populations(&mut ctx, &mut try_spawn).len(),
        Some(i) => s.handler.populations[i].spawn_repeating(&mut ctx, &mut try_spawn).len(),
    };
    let mut w = world.borrow_mut();
    crate::rand::end_call(&mut w, super::SUB_FILL);
    crate::rand::set_label(&mut w, "", "");
    if let Some(n) = w.get_resource::<crate::rand::Draws>().map(|d| d.spills).filter(|&n| n > 0) {
        tracing::warn!("spawn: {n} SubFill calls overdrawn (rsf_server::rand spill lines)");
    }
    placed
}

/// port: SpawnHandler.TrySpawn of an NPC or animal: `SpawnEntity(active: false)`,
/// `AwakeFromInstantiate`, `Spawn` — as a spawn group's ([`crate::spawn_group::create`]).
#[crate::probe::hit]
fn place_live(world: &mut World, id: Option<NetId>, d: &SpawnDecision, population: u32) -> bool {
    crate::spawn_group::create_in_as(world, id, d.prefab_id, d.position, d.rotation, false, Some(population)).is_some()
}

/// Spawns a population's prefab (`id`: a net id taken beforehand) with its decor scale; with
/// `children` its `ServerInit` children too (a pinned restore's come from the save); with `live_pile`
/// a junk pile's groups and timers (a pinned pile's spawns are pins themselves).
#[allow(clippy::too_many_arguments)]
pub(super) fn place(world: &mut World, id: Option<NetId>, prefab: u32, tf: Transform, population: u32, w: &Env, children: bool, live_pile: bool) -> Option<Entity> {
    let seed = world.resource::<WorldInfo>().seed;
    let scale = decor_scale(world, prefab, tf.position, tf.rotation, seed, w)
        .unwrap_or_else(|| crate::entity::bounds::prefab_scale(world, prefab).into());
    // a pinned spawn's position is vanilla's own already
    let at = if id.is_none() { junk::spawn_position(world, prefab, tf.position) } else { tf.position };
    let e = crate::entity::spawn::create_prefab_as(world, id, prefab, at, tf.rotation, scale)?;
    if scale != Vec3::new(1.0, 1.0, 1.0) {
        colliders::move_colliders(world, e);
    }
    world.entity_mut(e).insert(Spawnable {
        population,
        prefab,
        position: tf.position,
    });
    let pile = live_pile.then(|| junk::awake(world, e)).flatten();
    crate::spawn_group::position_tick_spawned(world, e);
    crate::lifecycle::server_init(world, e);
    if let Some(p) = &pile {
        junk::server_init(world, e, p);
    }
    crate::entity::network::send_network_update_immediate(world, e);
    crate::lifecycle::spawned(world, e);
    crate::gather::tree_addition::link_pinned(world, e);
    if children {
        crate::children::spawn_for(world, e);
    }
    crate::vehicle::spawned::after_base_spawn(world, e, children);
    if pile.is_some() {
        junk::spawned(world, e);
    }
    Some(e)
}
