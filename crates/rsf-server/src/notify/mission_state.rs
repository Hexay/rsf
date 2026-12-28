//! `BaseMission.Server_UpdateMissionValidState` for one provider's mission at once (an accept, a
//! conversation's conditions), its points, and the blockers an accepted mission keeps.

use bevy_ecs::prelude::*;
use rsf_physics::Vec3 as PVec3;

use super::mission_instance_port::remove_position_blockers;
use super::mission_positions::MissionWorld;
use super::missions::{Missions, ensure};
use crate::truth::missions::{MissionData, MissionDef};

/// `MissionValidStateData`: `points` = its instance's `missionPoints`.
#[derive(Debug, Clone)]
pub(super) struct State {
    pub(super) provider: u64,
    pub(super) mission: u32,
    pub(super) valid: bool,
    pub(super) updated: f32,
    /// `lastUpdateFrame`; `None` when a pin decided and no point was sampled.
    pub(super) frame: Option<u64>,
    pub(super) points: Vec<(String, PVec3)>,
}

/// One provider's mission; `valid` when missions.json or a pin decides it.
#[derive(Debug, Clone, Copy)]
pub(super) struct Candidate {
    pub(super) provider: u64,
    pub(super) mission: u32,
    pub(super) valid: Option<bool>,
}

/// Accepted missions' blocker handles start past the catalog's indices.
const ACCEPTED: u64 = 1 << 32;

/// The catalog index of a provider's mission, added when the provider came after the table.
fn index(world: &mut World, provider: u64, mission: u32) -> Option<usize> {
    let valid = world.get_resource::<MissionData>()?.validity(mission);
    ensure(world, Candidate { provider, mission, valid });
    let mut m = world.get_resource_mut::<Missions>()?;
    let at = m.catalog.iter().position(|c| c.provider == provider && c.mission == mission);
    Some(at.unwrap_or_else(|| {
        m.catalog.push(Candidate { provider, mission, valid });
        m.catalog.len() - 1
    }))
}

fn positions<T>(world: &mut World, run: impl FnOnce(&mut World, &mut MissionWorld) -> T) -> Option<T> {
    let taken = world.get_resource_mut::<Missions>()?.world.take();
    let mut w = taken.unwrap_or_else(|| MissionWorld::load(world));
    let out = run(world, &mut w);
    world.get_resource_mut::<Missions>()?.world = Some(w);
    Some(out)
}

/// port: BaseMission.Server_UpdateMissionValidState — once a frame per provider and mission.
#[crate::probe::hit]
pub fn update_valid_state(world: &mut World, provider: u64, mission: u32) -> bool {
    let frame = crate::determinism::start::frame_count(world);
    let Some(i) = index(world, provider, mission) else { return false };
    let Some(m) = world.get_resource::<Missions>() else { return false };
    let known = m.catalog[i].valid;
    if let Some(s) = m.states.iter().find(|s| s.provider == provider && s.mission == mission && s.frame == Some(frame)) {
        return s.valid;
    }
    let sampled = world.get_resource::<MissionData>().and_then(|d| d.missions.get(&mission)).is_some_and(|d| !d.generators.is_empty());
    let found = if sampled && known != Some(false) {
        positions(world, |world, w| w.validate(world, i as u64, provider, mission)).flatten()
    } else {
        None
    };
    // TODO(exact): a generator or objective not ported counts as valid, without points
    let (valid, points) = match found {
        Some(points) => (known.unwrap_or(points.is_some()), points.unwrap_or_default()),
        None => (known.unwrap_or(true), Vec::new()),
    };
    let updated = crate::sim::realtime(world);
    if let Some(mut m) = world.get_resource_mut::<Missions>() {
        m.store(State { provider, mission, valid, updated, frame: Some(frame), points });
    }
    valid
}

/// `server_missionInstanceValidStates[..].missionInstance.missionPoints`.
pub fn valid_points(world: &World, provider: u64, mission: u32) -> Option<Vec<(String, PVec3)>> {
    let m = world.get_resource::<Missions>()?;
    m.states.iter().find(|s| s.provider == provider && s.mission == mission).map(|s| s.points.clone())
}

/// An accepted mission's blockers at its exclusive points, `old`'s dropped (`MissionInstance.Reset`): the new handle.
pub fn block(world: &mut World, old: Option<u64>, def: &MissionDef, points: &[(String, PVec3)]) -> u64 {
    if let Some(old) = old {
        unblock(world, old);
    }
    let exclusive = |k: &str| def.generators.iter().any(|g| g.identifier == k && g.exclusive);
    let kept: Vec<PVec3> = points.iter().filter(|(k, _)| exclusive(k)).map(|p| p.1).collect();
    if kept.is_empty() {
        return 0;
    }
    positions(world, |_, w| {
        let handle = w.blocked.0.keys().max().map_or(ACCEPTED, |&k| (k + 1).max(ACCEPTED));
        w.blocked.0.insert(handle, kept);
        handle
    })
    .unwrap_or_default()
}

/// `remove_position_blockers` of an accepted mission.
pub fn unblock(world: &mut World, handle: u64) {
    if handle >= ACCEPTED {
        positions(world, |_, w| remove_position_blockers(&mut w.blocked, handle));
    }
}
