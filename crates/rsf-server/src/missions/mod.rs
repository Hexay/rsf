//! `BaseMission` on one player's accepted mission: assigned, started, thought once a second, failed.
//! An instance is `(player, index in acceptedMissions)`; its objectives are `objective`'s.

pub mod acquire;
pub mod boombox;
pub mod load;
pub mod objective;
mod reward;
pub mod save;
mod speak_with;
pub mod tasks;
pub mod whitelist;

pub use reward::reward_choice_selected;

use std::sync::Arc;

use bevy_ecs::prelude::*;
use rsf_proto::generated::global::{EffectData, NetworkableId};
use rsf_proto::generated::unityengine::Vector3;

use crate::deployable::ctx::{self, Args};
use crate::entity::player::Player;
use crate::entity::player_missions::{self as pm, MissionEventPayload};
use crate::notify::mission_instance_port::{MissionInstance, MissionStatus, ObjectiveStatus};
use crate::notify::mission_state;
use crate::truth::missions::{MissionData, MissionDef};

/// `BaseMission.MissionFailReason`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(i32)]
pub enum FailReason {
    TimeOut = 0,
    Disconnect = 1,
    ResetPlayerState = 2,
    Abandon = 3,
    ObjectiveFailed = 4,
}

pub fn def(world: &World, mission: u32) -> Option<Arc<MissionDef>> {
    world.get_resource::<MissionData>()?.missions.get(&mission).cloned()
}

fn instance(world: &World, player: Entity, i: usize) -> Option<&MissionInstance> {
    pm::of(world, player)?.accepted.get(i)
}

fn instance_mut(world: &mut World, player: Entity, i: usize) -> Option<&mut MissionInstance> {
    pm::of_mut(world, player)?.accepted.get_mut(i)
}

fn def_of(world: &World, player: Entity, i: usize) -> Option<Arc<MissionDef>> {
    def(world, instance(world, player, i)?.mission_id)
}

/// port: BasePlayer.Server_CanAcceptMission(NetworkableId,BaseMission)
#[crate::probe::hit]
pub fn server_can_accept_mission(world: &mut World, player: Entity, provider: u64, mission: u32) -> bool {
    let Some(def) = def(world, mission) else { return false };
    mission_state::update_valid_state(world, provider, mission) && pm::can_accept_mission(world, player, mission, &def)
}

/// port: BaseMission.DoMissionEffect — on the player's head, to that player only.
#[crate::probe::hit]
fn do_mission_effect(world: &mut World, path: &str, player: Entity) {
    let fx = EffectData {
        entity: NetworkableId(ctx::net_id(world, player)),
        bone: world.resource::<crate::truth::StringPool>().get("head"),
        normal: Vector3 { x: 0.0, y: 0.0, z: 1.0 },
        ..Default::default()
    };
    crate::combat::effects::send_to_player(world, path, fx, player);
}

/// port: BaseMission.AssignMission
#[crate::probe::hit]
pub fn assign_mission(world: &mut World, player: Entity, provider: u64, mission: u32) -> bool {
    if !pm::enabled(world) || !server_can_accept_mission(world, player, provider, mission) {
        return false;
    }
    let (Some(def), Some(points)) = (def(world, mission), mission_state::valid_points(world, provider, mission)) else { return false };
    let userid = world.get::<Player>(player).map_or(0, |p| p.userid);
    let points = crate::entity::player_pins::take_accepted_points(world, userid, mission).unwrap_or(points);
    let now = i64::from(crate::persist::epoch_now(world));
    let Some(m) = pm::of(world, player) else { return false };
    let known = m.accepted.iter().position(|a| a.mission_id == mission);
    let index = known.unwrap_or(m.accepted.len());
    let old = known.map(|i| m.accepted[i].blocker);
    let blocker = mission_state::block(world, old, &def, &points);
    let mut new = MissionInstance::default();
    new.mission_id = mission;
    new.start_time_utc_seconds = now;
    new.end_time_utc_seconds = i64::MIN;
    new.provider_id = provider;
    new.status = MissionStatus::Active;
    new.mission_points = points;
    new.blocker = blocker;
    new.objective_statuses = vec![ObjectiveStatus::default(); def.objectives.len()];
    if let Some(m) = pm::of_mut(world, player) {
        match m.accepted.get_mut(index) {
            Some(slot) => *slot = new,
            None => m.accepted.push(new),
        }
    }
    mission_start(world, player, index, &def);
    pm::set_active_mission_index(world, player, index as i32);
    pm::missions_dirty(world, player, true);
    true
}

/// port: BaseMission.MissionStart
#[crate::probe::hit]
fn mission_start(world: &mut World, player: Entity, i: usize, def: &MissionDef) {
    for o in 0..def.objectives.len() {
        objective::mission_started(world, player, i, o, def);
    }
    if !def.accept_effect.is_empty() {
        do_mission_effect(world, &def.accept_effect, player);
    }
    for e in def.entities.iter().filter(|e| e.on_start) {
        spawned_mission_entity(world, player, i, &e.identifier, def);
    }
}

/// port: BaseMission.MissionInstance.GetSpawnedMissionEntity — TODO(exact): `overrideLootOnItem`,
/// IMissionEntityListener.MissionStarted and a point the valid state lacked (TryGetMissionPoint's generator).
#[crate::probe::hit]
fn spawned_mission_entity(world: &mut World, player: Entity, i: usize, identifier: &str, def: &MissionDef) -> Option<u64> {
    let inst = instance(world, player, i)?;
    if let Some(&(_, id)) = inst.spawned_mission_entities.iter().find(|(k, _)| k == identifier) {
        return Some(id);
    }
    let entry = def.entities.iter().find(|e| e.identifier == identifier)?;
    let at = inst.point(&entry.position)?;
    let prefab = world.resource::<crate::truth::Prefabs>().id_of(&entry.prefab)?;
    let uid = crate::populate::claim::claim(world, prefab, at.into()).map(crate::entity::NetId);
    if let Some(uid) = uid {
        world.resource_mut::<crate::entity::NetIds>().take_next_as(uid.0);
    }
    let scale = crate::math::Vec3::new(1.0, 1.0, 1.0);
    let e = crate::entity::spawn::create_prefab_as(world, uid, prefab, at.into(), crate::math::Vec3::ZERO, scale)?;
    let id = ctx::net_id(world, e);
    instance_mut(world, player, i)?.spawned_mission_entities.push((identifier.to_owned(), id));
    crate::entity::spawn::finish_entity(world, e);
    Some(id)
}

/// port: BaseMission.MissionInstance.ProcessMissionEvent
#[crate::probe::hit]
pub fn process_mission_event(world: &mut World, player: Entity, i: usize, kind: i32, payload: &MissionEventPayload, amount: f32) {
    if instance(world, player, i).is_none_or(|m| m.status != MissionStatus::Active) {
        return;
    }
    let Some(def) = def_of(world, player, i) else { return };
    for o in 0..def.objectives.len() {
        objective::process_mission_event(world, player, i, o, &def, kind, payload, amount);
    }
}

/// port: BasePlayer.ServerThinkMissions — each accepted mission thinks once a second.
#[crate::probe::hit]
pub fn server_think_missions(world: &mut World, player: Entity, delta: f32) {
    let Some(m) = pm::of_mut(world, player) else { return };
    if m.time_since_think < 1.0 {
        m.time_since_think += delta;
        return;
    }
    for i in 0..m.accepted.len() {
        server_think(world, player, i);
    }
    if let Some(m) = pm::of_mut(world, player) {
        m.time_since_think = 0.0;
    }
}

/// port: BaseMission.MissionInstance.ServerThink
#[crate::probe::hit]
fn server_think(world: &mut World, player: Entity, i: usize) {
    let Some(inst) = instance(world, player, i).filter(|m| m.is_active()) else { return };
    let passed = pm::scaled_seconds_since(world, inst.start_time_utc_seconds);
    let Some(def) = def_of(world, player, i) else { return };
    if let Some(m) = instance_mut(world, player, i) {
        m.time_passed = passed;
    }
    for o in 0..def.objectives.len() {
        objective::server_think(world, player, i, o, &def);
    }
    check_objectives(world, player, i, &def);
    pm::save_missions_if_dirty(world, player);
    if def.time_limit > 0 && passed >= def.time_limit as f32 {
        mission_failed(world, player, i, FailReason::TimeOut);
    }
}

/// port: BaseMission.CheckObjectives
#[crate::probe::hit]
fn check_objectives(world: &mut World, player: Entity, i: usize, def: &MissionDef) {
    let Some(inst) = instance(world, player, i).filter(|m| m.status == MissionStatus::Active) else { return };
    let statuses = inst.objective_statuses.clone();
    let mut done = true;
    for (s, _) in statuses.iter().zip(&def.objectives).filter(|(_, o)| o.required) {
        if s.failed {
            // Gotcha: vanilla only breaks: with every earlier one completed the mission also succeeds.
            mission_failed(world, player, i, FailReason::ObjectiveFailed);
            break;
        }
        done &= s.completed;
    }
    if done {
        reward::mission_success(world, player, i, def);
    }
}

/// port: BaseMission.MissionFailed
#[crate::probe::hit]
pub fn mission_failed(world: &mut World, player: Entity, i: usize, reason: FailReason) {
    fail_unsaved(world, player, i, reason);
    pm::missions_dirty(world, player, true);
}

/// `MissionFailed` with `saveImmediately` false; the caller marks the missions dirty.
fn fail_unsaved(world: &mut World, player: Entity, i: usize, reason: FailReason) {
    let Some(def) = def_of(world, player, i) else { return };
    if !def.silent {
        let id = instance(world, player, i).map_or(0, |m| m.mission_id);
        // port: BasePlayer.Server_SendMissionFailed
        ctx::rpc_player(world, player, player, "Client_ReceiveMissionFailed", Args::new().u32(id).i32(reason as i32));
        if reason != FailReason::ResetPlayerState {
            do_mission_effect(world, &def.failed_effect, player);
        }
    }
    if let Some(m) = instance_mut(world, player, i) {
        m.status = MissionStatus::Failed;
    }
    mission_ended(world, player, i, &def);
}

/// port: BaseMission.MissionEnded — and MissionEntity.MissionEnded; TODO(exact): IMissionEntityListener.MissionEnded.
#[crate::probe::hit]
fn mission_ended(world: &mut World, player: Entity, i: usize, def: &MissionDef) {
    let now = i64::from(crate::persist::epoch_now(world));
    let Some(m) = instance_mut(world, player, i) else { return };
    m.end_time_utc_seconds = now;
    let failed = m.status == MissionStatus::Failed;
    let blocker = m.blocker;
    for (identifier, id) in std::mem::take(&mut m.spawned_mission_entities) {
        let entry = def.entities.iter().find(|e| e.identifier == identifier);
        let cleanup = entry.is_none_or(|e| if failed { e.cleanup_failed } else { e.cleanup_success });
        let e = world.resource::<crate::entity::NetIndex>().0.get(&crate::entity::NetId(id)).copied();
        if let Some(e) = e.filter(|_| cleanup) {
            crate::entity::kill::kill(world, e);
        }
    }
    mission_state::unblock(world, blocker);
    pm::set_active_mission_index(world, player, -1);
}

/// port: BasePlayer.AbandonActiveMission
#[crate::probe::hit]
pub fn abandon_active_mission(world: &mut World, player: Entity) {
    fail_active(world, player, FailReason::Abandon);
}

fn fail_active(world: &mut World, player: Entity, reason: FailReason) {
    if pm::get_active_mission_instance(world, player).is_some()
        && let Ok(i) = usize::try_from(pm::get_active_mission_index(world, player))
    {
        mission_failed(world, player, i, reason);
    }
}

/// port: BaseMission.PlayerDisconnected — an active mission that spawns entities fails.
#[crate::probe::hit]
pub fn player_disconnected(world: &mut World, player: Entity) {
    let mission = pm::get_active_mission_instance(world, player).map(|m| m.mission_id);
    if mission.and_then(|m| def(world, m)).is_some_and(|d| !d.entities.is_empty()) {
        fail_active(world, player, FailReason::Disconnect);
    }
}

/// `ServerThinkMissionsParallel`: every connected player, before the frame's other player updates.
pub fn frame(world: &mut World) {
    if !pm::enabled(world) {
        return;
    }
    let delta = crate::determinism::start::delta(world);
    let mut q = world.query::<(Entity, &Player)>();
    let players: Vec<Entity> = q.iter(world).filter(|(_, p)| p.owner.is_some()).map(|(e, _)| e).collect();
    for p in players {
        server_think_missions(world, p, delta);
    }
}
