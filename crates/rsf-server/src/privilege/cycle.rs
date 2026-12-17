//! `ServerBuildingManager.Cycle`'s decay part: five `DecayTick`s a frame over the buildings'
//! decay entities, five over those in no building, each resuming where the last frame stopped.

use bevy_ecs::prelude::*;
use crate::math::cast::MonoClamp;

use super::decay::{DecayState, decay_tick};
use crate::building::BuildingManager;
use crate::entity::Networkable;
use crate::sim::SERVER_FPS;

const PER_FRAME: i32 = 5;
/// A stall replays at most this many frames.
const MAX_FRAMES: i32 = 2400;

/// `decayTickBuildingIndex`, `decayTickEntityIndex`, `decayTickWorldIndex`, and the sim time
/// vanilla's frames have been run up to.
#[derive(Resource, Debug, Default, Clone, Copy)]
pub struct DecayCursor {
    building: usize,
    entity: usize,
    world: usize,
    frames_until: Option<f32>,
}

/// One `cycle` per vanilla frame since the last one: a packet's extra step between frames runs
/// none, as five entities a frame sets when each is visited.
pub fn frames(world: &mut World) {
    let now = world.resource::<crate::sim::SimTime>().seconds();
    let mut cur = *world.get_resource_or_init::<DecayCursor>();
    let since = cur.frames_until.unwrap_or(now - 1.0 / SERVER_FPS);
    // The epsilon keeps a frame-long step from flooring to 0 on f32 rounding.
    let n = (((now - since) * SERVER_FPS + 1e-3) as i32).mono_clamp(0, MAX_FRAMES); // as-ok: our frame stepping
    cur.frames_until = Some(if n == MAX_FRAMES { now } else { since + n as f32 / SERVER_FPS });
    world.insert_resource(cur);
    for _ in 0..n {
        cycle(world);
    }
}

/// port: ServerBuildingManager.Cycle (BuildingDecayTick + WorldDecayTick). The index a run stops
/// at is ticked again next frame, as vanilla's cursor keeps it.
#[crate::probe::hit]
pub fn cycle(world: &mut World) {
    let mut cur = *world.get_resource_or_init::<DecayCursor>();
    let buildings: Vec<Vec<Entity>> = world
        .get_resource::<BuildingManager>()
        .map_or_else(Vec::new, |m| m.buildings.values().cloned().collect());
    let mut num = PER_FRAME;
    for (i, list) in buildings.iter().enumerate().skip(cur.building) {
        if num <= 0 {
            break;
        }
        for (j, &e) in list.iter().enumerate().skip(cur.entity) {
            if num <= 0 {
                break;
            }
            tick(world, e);
            num -= 1;
            if num <= 0 {
                cur.building = i;
                cur.entity = j;
            }
        }
        if num > 0 {
            cur.entity = 0;
        }
    }
    if num > 0 {
        cur.building = 0;
    }
    let mut loose: Vec<(u64, Entity)> = crate::entity::net_cached::with_query::<(Entity, &Networkable, &DecayState, &crate::building::Decay), (), _>(world, |q, world| {
        q.iter(world).filter(|(_, _, _, d)| d.building_id == 0).map(|(e, n, _, _)| (n.id.0, e)).collect()
    });
    loose.sort_unstable();
    let mut num = PER_FRAME;
    for (k, &(_, e)) in loose.iter().enumerate().skip(cur.world) {
        if num <= 0 {
            break;
        }
        tick(world, e);
        num -= 1;
        if num <= 0 {
            cur.world = k;
        }
    }
    if num > 0 {
        cur.world = 0;
    }
    world.insert_resource(cur);
}

fn tick(world: &mut World, e: Entity) {
    if world.get_entity(e).is_ok() {
        decay_tick(world, e, false);
    }
}

/// `decay.forcedecaytick` (`admin::COMMANDS`).
pub fn force_decay_tick_command(world: &mut World, _: &crate::console::Arg) -> String {
    force_decay_tick(world);
    String::new()
}

/// port: ConVar.Decay.forcedecaytick — every decay entity, `force`.
#[crate::probe::hit]
pub fn force_decay_tick(world: &mut World) {
    let mut all: Vec<(u64, Entity)> = world
        .query_filtered::<(Entity, &Networkable), With<DecayState>>()
        .iter(world)
        .map(|(e, n)| (n.id.0, e))
        .collect();
    all.sort_unstable();
    for (_, e) in all {
        if world.get_entity(e).is_ok() {
            decay_tick(world, e, true);
        }
    }
}
