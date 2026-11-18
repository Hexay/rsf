//! The Bradley's scientist coroutines: `DeployScientists` (smoke, 3 s, two end-of-frames, then
//! per position `SpawnScientist` → end of frame → `InitScientist` → 1 s) and
//! `RecallSpawnedScientists` (smoke, 3 s, every scientist to `MoveToVector3`). A `WaitForSeconds`
//! resumes mid-frame (`mid_frame`), a `WaitForEndOfFrame` at `end_of_frame`.

use bevy_ecs::prelude::*;
use rsf_physics::Vec3 as PVec3;

use super::data::BradleyData;
use super::scientists::{USE_SMOKE_GRENADES, with_crew};
use super::{Bradley, time};

const DEPLOY_INTERVAL: f32 = 1.0;

#[derive(Debug, Clone, Copy, PartialEq)]
enum Resume {
    Time(f32),
    /// The end of frame `n` (`Coroutines::frame`).
    End(u64),
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Step {
    /// Deploy: after the smoke's 3 s, before the first end-of-frame.
    Frames,
    /// Deploy: after the first end-of-frame.
    Frame2,
    /// Deploy: `SpawnScientist` for position `i` (at `len`, done).
    Spawn(usize),
    /// Deploy: `InitScientist` for position `i`.
    Init(usize, Option<Entity>),
    /// Recall: after the smoke's 3 s.
    Recall,
}

#[derive(Debug, Clone)]
struct Co {
    bradley: Entity,
    trigger: Entity,
    prefabs: Vec<String>,
    at: Vec<PVec3>,
    step: Step,
    resume: Resume,
}

/// Running coroutines in start order and the end-of-frame count.
#[derive(Resource, Debug, Default)]
pub struct Coroutines {
    running: Vec<Co>,
    frame: u64,
}

fn push(world: &mut World, co: Co) {
    world.get_resource_or_init::<Coroutines>().running.push(co);
}

fn end_of(world: &World, at_end: bool) -> Resume {
    let f = world.get_resource::<Coroutines>().map_or(0, |c| c.frame);
    Resume::End(if at_end { f + 1 } else { f })
}

/// `DropSmokeGrenade(position, duration)`.
fn drop_smoke(world: &mut World, at: PVec3, duration: f32) {
    let path = world.resource::<BradleyData>().s("SmokeGrenadePrefab");
    crate::events::smoke_grenade::spawn(world, &path, at.into(), duration);
}

/// port: BradleyAPC.DeployScientists (to its first yield)
#[crate::probe::hit]
pub(super) fn start(world: &mut World, e: Entity, trigger: Entity, prefabs: Vec<String>, at: Vec<PVec3>) {
    if at.is_empty() {
        return;
    }
    let now = time(world);
    with_crew(world, e, |_, c| {
        c.attacked_target_since = now;
        c.deploy_since = now;
        c.valid_target_since = now;
        // AIRoot.SetActive(true): the zone each scientist gets in `spawn_scientist`
        c.mounting = false;
        c.deployed = true;
        c.deploying = true;
    });
    let mut co = Co { bradley: e, trigger, prefabs, at, step: Step::Frames, resume: Resume::Time(now + 3.0) };
    if USE_SMOKE_GRENADES {
        drop_smoke(world, co.at[0], 6.0);
    } else {
        co.step = Step::Frame2;
        co.resume = end_of(world, false);
    }
    push(world, co);
}

/// port: BradleyAPC.RecallSpawnedScientists (to its first yield) — `numberOfScientistsToSpawn`
/// zeroed, mounting; smoke when any is alive.
#[crate::probe::hit]
pub(super) fn recall(world: &mut World, e: Entity, b: &mut Bradley) {
    let Some(c) = world.get::<super::scientists::Crew>(e).cloned() else { return };
    if !c.deployed || c.mounting {
        return;
    }
    let alive = c.active.iter().filter(|&&s| world.get_entity(s).is_ok() && !crate::combat::state::is_dead(world, s)).count();
    b.scientists_to_spawn = 0;
    with_crew(world, e, |_, c| c.mounting = true);
    let co = Co { bradley: e, trigger: e, prefabs: Vec::new(), at: Vec::new(), step: Step::Recall, resume: Resume::Time(time(world)) };
    if alive > 0 && USE_SMOKE_GRENADES {
        let first = world.resource::<BradleyData>().crew.spawn_points.first().copied().unwrap_or_default();
        drop_smoke(world, super::scientists::hull_point(b, first), 10.0);
        push(world, Co { resume: Resume::Time(time(world) + 3.0), ..co });
    } else {
        send_back(world, &c.active);
    }
}

fn send_back(world: &mut World, active: &[Entity]) {
    for &s in active {
        if world.get_entity(s).is_err() {
            continue;
        }
        crate::npc::brain::events_api::recall(world, s);
    }
}

/// Runs the coroutines due in this phase, in start order (one step each).
fn resume(world: &mut World, at_end: bool) {
    let now = time(world);
    let Some(mut cos) = world.get_resource_mut::<Coroutines>().map(|mut c| std::mem::take(&mut c.running)) else { return };
    let frame = world.resource::<Coroutines>().frame;
    let mut keep = Vec::new();
    for mut co in cos.drain(..) {
        let due = match co.resume {
            Resume::Time(t) => !at_end && now >= t,
            Resume::End(f) => at_end && f <= frame,
        };
        if !due || world.get_entity(co.bradley).is_err() {
            if world.get_entity(co.bradley).is_ok() {
                keep.push(co);
            }
            continue;
        }
        if step(world, &mut co, at_end) {
            keep.push(co);
        }
    }
    let mut c = world.resource_mut::<Coroutines>();
    keep.append(&mut c.running);
    c.running = keep;
}

/// One resume of `co`; false when it finished.
fn step(world: &mut World, co: &mut Co, at_end: bool) -> bool {
    match co.step {
        Step::Frames => {
            co.step = Step::Frame2;
            co.resume = end_of(world, at_end);
        }
        Step::Frame2 => {
            co.step = Step::Spawn(0);
            co.resume = end_of(world, at_end);
        }
        Step::Spawn(i) if i >= co.at.len() => {
            with_crew(world, co.bradley, |_, c| c.deploying = false);
            return false;
        }
        Step::Spawn(i) => {
            let s = spawn_scientist(world, co.bradley, &co.prefabs[i], co.at[i]);
            co.step = Step::Init(i, s);
            co.resume = end_of(world, at_end);
        }
        Step::Init(i, s) => {
            if let Some(s) = s {
                init_scientist(world, co.bradley, s, co.at[i], co.trigger, (i + 1) % 2 == 0);
            }
            co.step = Step::Spawn(i + 1);
            co.resume = Resume::Time(time(world) + DEPLOY_INTERVAL);
        }
        Step::Recall => {
            let active = world.get::<super::scientists::Crew>(co.bradley).map(|c| c.active.clone()).unwrap_or_default();
            send_back(world, &active);
            return false;
        }
    }
    true
}

/// port: BradleyAPC.SpawnScientist — created at the position with the AIRoot zone and the brain
/// overrides (before the brain attaches), spawned, `EquipTest`, active.
#[crate::probe::hit]
fn spawn_scientist(world: &mut World, e: Entity, path: &str, at: PVec3) -> Option<Entity> {
    let prefab = world.resource::<crate::truth::Prefabs>().id_of(path)?;
    let s = crate::spawn_group::create_spawned(world, prefab, at.into())?;
    use crate::npc::brain::overrides::{SpawnOverride, set_spawn_override, set_virtual_info_zone};
    let zone = world.resource::<super::data::BradleyData>().crew.zone.clone();
    set_virtual_info_zone(world, s, e, zone);
    let road_spawned = world.get::<super::spawner::LaunchSpawned>(e).is_none();
    set_spawn_override(world, s, SpawnOverride { movement_tick_start_delay: Some(0.0), road_spawned });
    crate::npc::brain::events_api::deployed_by(world, s, e);
    crate::npc::equip::equip_weapon(world, s);
    with_crew(world, e, |_, c| c.active.push(s));
    Some(s)
}

/// port: BradleyAPC.InitScientist — at the position; off the navmesh it is killed, else its brain
/// learns the trigger player and the APC and starts chasing or taking cover.
#[crate::probe::hit]
fn init_scientist(world: &mut World, e: Entity, s: Entity, at: PVec3, trigger: Entity, chase: bool) {
    if world.get_entity(s).is_err() {
        return;
    }
    if let Some(mut t) = world.get_mut::<crate::entity::Transform>(s) {
        t.position = at.into();
    }
    if !crate::npc::brain::events_api::place_on_navmesh(world, s, 0.2) {
        with_crew(world, e, |_, c| c.active.retain(|&x| x != s));
        crate::entity::kill::kill(world, s);
        return;
    }
    if world.get_entity(trigger).is_ok() {
        crate::npc::brain::events_api::init_deployed(world, s, e, trigger, chase);
    }
}

/// Mid-frame (`WaitForSeconds` resumes after Update).
pub fn mid_frame(world: &mut World) {
    resume(world, false);
}

/// End of frame (`WaitForEndOfFrame`), then the frame count moves on; the scientists that
/// remounted this frame are killed here (`npc::brain::events_api::flush`).
pub fn end_of_frame(world: &mut World) {
    resume(world, true);
    crate::npc::brain::events_api::flush(world);
    if let Some(mut c) = world.get_resource_mut::<Coroutines>() {
        c.frame += 1;
    }
}
