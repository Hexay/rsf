//! `ServerBuildingManager.Cycle`'s decay part: five `DecayTick`s a frame over the buildings'
//! decay entities, five over those in no building, each resuming where the last frame stopped.

use bevy_ecs::prelude::*;
use crate::math::cast::MonoClamp;

use super::decay::{DecayState, decay_tick};
use crate::building::BuildingManager;
use crate::entity::{NetId, NetIndex, Networkable};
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

impl DecayCursor {
    /// `decayTickBuildingIndex`, `decayTickEntityIndex`, `decayTickWorldIndex`.
    pub fn at(&self) -> [usize; 3] {
        [self.building, self.entity, self.world]
    }
}

/// A replay's first cycle goes on where vanilla's stood at the recording's start (static state no save holds).
// TODO(exact): buildings are visited by id, vanilla's `buildingDictionary` in insertion order
fn recorded(world: &mut World) -> DecayCursor {
    let Some((_, loose, built)) = crate::clocks::reads::decay_order(world) else { return DecayCursor::default() };
    let entity = |world: &World, id: u32| world.resource::<NetIndex>().0.get(&NetId(u64::from(id))).copied();
    let mut cur = DecayCursor::default();
    if let [at, ids @ ..] = &loose[..] {
        let order: Vec<Option<Entity>> = ids.iter().map(|&id| entity(world, id)).collect();
        world.get_resource_or_init::<BuildingManager>().loose.arrange(order.into_iter());
        cur.world = *at as usize;
    }
    if let [building, at, groups @ ..] = &built[..] {
        let mut groups = groups;
        for _ in 0..*building {
            let [n, rest @ ..] = groups else { break };
            groups = rest.get(*n as usize..).unwrap_or_default();
        }
        let next = groups.split_first().and_then(|(_, ids)| ids.get(*at as usize)).and_then(|&id| entity(world, id));
        let lists = world.get_resource::<BuildingManager>().into_iter().flat_map(|m| m.buildings.values().enumerate());
        let found = next.and_then(|e| lists.filter_map(|(i, l)| Some((i, l.iter().position(|&x| x == e)?))).next());
        (cur.building, cur.entity) = found.unwrap_or_default();
    }
    cur
}

/// One `cycle` per vanilla frame since the last one: a packet's extra step between frames runs
/// none, as five entities a frame sets when each is visited. A lockstep step is one vanilla frame.
pub fn frames(world: &mut World) {
    if world.contains_resource::<crate::determinism::start::StartFrame>() {
        return cycle(world);
    }
    // the save is older than the mark that recorded the cursors: the frames between them are vanilla's, before its record
    let mark = if world.contains_resource::<DecayCursor>() { None } else { crate::clocks::reads::decay_order(world).map(|o| o.0) };
    let due = match mark {
        Some(at) => crate::clocks::frames::due_after(world, at),
        None => crate::clocks::frames::take_due(world).map(|dts| dts.len()),
    };
    if mark.is_some() && due == Some(0) {
        return;
    }
    if !world.contains_resource::<DecayCursor>() {
        let cur = recorded(world);
        world.insert_resource(cur);
    }
    if let Some(n) = due {
        world.resource_mut::<DecayCursor>().frames_until = None;
        return (0..n).for_each(|_| cycle(world));
    }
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
    // the live list: a tick's Kill moves its last entity into the gap
    let mut num = PER_FRAME;
    let mut k = cur.world;
    while num > 0 && world.get_resource::<BuildingManager>().is_some_and(|m| k < m.loose.len()) {
        if let Some(e) = world.resource::<BuildingManager>().loose.get(k) {
            tick(world, e);
        }
        num -= 1;
        if num <= 0 {
            cur.world = k;
        }
        k += 1;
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
