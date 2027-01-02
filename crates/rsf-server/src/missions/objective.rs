//! `MissionObjective` and the types `truth::mission_objectives::ObjectiveKind` ports. An objective is
//! `(player, mission index i, objective index o)`.

use bevy_ecs::prelude::*;

use super::{MissionDef, MissionEventPayload, check_objectives, instance, instance_mut, pm, spawned_mission_entity};
use crate::math::unity;
use crate::notify::mission_instance_port::ObjectiveStatus;
use crate::truth::ItemDefinitions;
use crate::truth::mission_objectives::ObjectiveKind;

pub(super) fn status(world: &World, player: Entity, i: usize, o: usize) -> ObjectiveStatus {
    instance(world, player, i).and_then(|m| m.objective_statuses.get(o)).copied().unwrap_or_default()
}

pub(super) fn update(world: &mut World, player: Entity, i: usize, o: usize, change: impl FnOnce(&mut ObjectiveStatus)) {
    if let Some(s) = instance_mut(world, player, i).and_then(|m| m.objective_statuses.get_mut(o)) {
        change(s);
    }
}

pub(super) fn itemid(world: &World, shortname: &str) -> Option<i32> {
    world.resource::<ItemDefinitions>().by_name(shortname).map(|d| d.itemid)
}

/// port: MissionObjective.IsCompleted — or failed.
#[crate::probe::hit]
pub(super) fn is_completed(world: &World, player: Entity, i: usize, o: usize) -> bool {
    let s = status(world, player, i, o);
    s.completed || s.failed
}

/// port: MissionObjective.CanProgress
#[crate::probe::hit]
pub(super) fn can_progress(world: &World, player: Entity, i: usize, o: usize, def: &MissionDef) -> bool {
    !def.objectives[o].only_if_started || status(world, player, i, o).started
}

/// port: MissionObjective.ArePrerequisiteObjectivesMet
#[crate::probe::hit]
fn are_prerequisites_met(world: &World, player: Entity, i: usize, o: usize, def: &MissionDef) -> bool {
    let entry = &def.objectives[o];
    let done = |j: usize| is_completed(world, player, i, j) || def.objectives.get(j).is_none_or(|e| !e.required);
    if entry.after_prior { (0..o).all(done) } else { entry.after.iter().copied().all(done) }
}

/// port: MissionObjective.MissionStarted — AcquireItem's override, the counted kinds' and the boombox bonus'.
#[crate::probe::hit]
pub(super) fn mission_started(world: &mut World, player: Entity, i: usize, o: usize, def: &MissionDef) {
    match &def.objectives[o].kind {
        ObjectiveKind::Count { amount, .. } => {
            return update(world, player, i, o, |s| (s.progress_current, s.progress_target) = (0.0, *amount as f32));
        }
        ObjectiveKind::BoomboxBonus { .. } => return super::boombox::bonus_started(world, player, i, o, def),
        _ => {}
    }
    let ObjectiveKind::AcquireItem { item, amount, accept_existing, position, .. } = &def.objectives[o].kind else { return };
    let at = instance(world, player, i).and_then(|m| m.point(position)).filter(|_| !position.trim().is_empty());
    update(world, player, i, o, |s| {
        s.progress_current = 0.0;
        s.progress_target = *amount as f32;
        if let Some(p) = at {
            s.world_location = p;
        }
    });
    if let Some(id) = itemid(world, item).filter(|_| *accept_existing) {
        let have = crate::building::pay::get_amount(world, player, id);
        if have > 0 {
            let payload = MissionEventPayload { int_identifier: id, ..Default::default() };
            process_mission_event(world, player, i, o, def, pm::event::ACQUIRE_ITEM, &payload, have as f32);
        }
    }
}

/// port: MissionObjective.ServerObjectiveStarted — the overrides that set the location; TODO(exact): their tutorial pings.
#[crate::probe::hit]
fn server_objective_started(world: &mut World, player: Entity, i: usize, o: usize, def: &MissionDef) {
    update(world, player, i, o, |s| s.started = true);
    for id in &def.objectives[o].required_entities {
        spawned_mission_entity(world, player, i, id, def);
    }
    let inst = instance(world, player, i);
    let at = match &def.objectives[o].kind {
        ObjectiveKind::Move { position, .. }
        | ObjectiveKind::GoToLab { position, .. }
        | ObjectiveKind::PlayStation { near: position, .. }
        | ObjectiveKind::BoomboxBonus { near: position, .. } => Some(inst.and_then(|m| m.point(position)).unwrap_or_default()),
        ObjectiveKind::OpenStorage { location, .. } if !location.trim().is_empty() => inst.and_then(|m| m.point(location)),
        ObjectiveKind::SpeakWith { .. } => inst.and_then(|m| crate::notify::mission_positions::provider_position(world, m.provider_id)),
        _ => None,
    };
    if let Some(at) = at {
        update(world, player, i, o, |s| s.world_location = at);
    }
    pm::missions_dirty(world, player, false);
}

/// port: MissionObjective.ServerThink
#[crate::probe::hit]
pub(super) fn server_think(world: &mut World, player: Entity, i: usize, o: usize, def: &MissionDef) {
    if are_prerequisites_met(world, player, i, o, def) && !status(world, player, i, o).started {
        server_objective_started(world, player, i, o, def);
    }
    match &def.objectives[o].kind {
        ObjectiveKind::Move { .. } => move_think(world, player, i, o, def),
        ObjectiveKind::GoToLab { .. } => super::boombox::go_to_lab_think(world, player, i, o, def),
        ObjectiveKind::AcquireItem { item, amount, can_reset: true, .. } => {
            let s = status(world, player, i, o);
            if !can_progress(world, player, i, o, def) || (is_completed(world, player, i, o) && s.block_reset) {
                return;
            }
            let have = itemid(world, item).map_or(0, |id| crate::building::pay::get_amount(world, player, id));
            if s.completed && have < *amount {
                reset_objective(world, player, i, o, false);
            }
        }
        _ => {}
    }
}

/// port: MissionObjective_Move.DoServerThink — TODO(exact): `requiredMountable` never counts as mounted.
#[crate::probe::hit]
fn move_think(world: &mut World, player: Entity, i: usize, o: usize, def: &MissionDef) {
    let ObjectiveKind::Move { position, dist, reset_dist, can_reset, use_2d, mountable } = &def.objectives[o].kind else { return };
    let s = status(world, player, i, o);
    let done = s.completed || s.failed;
    if !can_progress(world, player, i, o, def) || (done && (!can_reset || s.block_reset)) || *mountable {
        return;
    }
    let point = instance(world, player, i).and_then(|m| m.point(position)).unwrap_or_default();
    let mut d = point - crate::entity::bounds::world_frame(world, player).0;
    if *use_2d {
        d.y = 0.0;
    }
    let sqr = unity::sqr_magnitude(d);
    let near = sqr <= dist * dist;
    if s.completed == near {
        return;
    }
    if near {
        complete_objective(world, player, i, o, def);
    } else if *can_reset && sqr >= reset_dist * reset_dist {
        reset_objective(world, player, i, o, true);
    }
}

/// port: MissionObjective.ResetObjective — `newProgressCurrent` 0, the started status kept.
#[crate::probe::hit]
pub(super) fn reset_objective(world: &mut World, player: Entity, i: usize, o: usize, reset_soft: bool) {
    update(world, player, i, o, |s| {
        s.soft_completed &= !reset_soft;
        s.completed = false;
        s.failed = false;
        s.progress_current = 0.0;
    });
    pm::missions_dirty(world, player, true);
}

/// port: MissionObjective.CompleteObjective — with BaseMission.OnObjectiveCompleted.
#[crate::probe::hit]
pub(super) fn complete_objective(world: &mut World, player: Entity, i: usize, o: usize, def: &MissionDef) {
    if is_completed(world, player, i, o) {
        return;
    }
    update(world, player, i, o, |s| s.completed = true);
    for &j in &def.objectives[o].auto_complete {
        update(world, player, i, j, |s| s.block_reset = true);
        if !status(world, player, i, j).completed {
            complete_objective(world, player, i, j, def);
        }
    }
    check_objectives(world, player, i, def);
    pm::missions_dirty(world, player, true);
}

/// port: MissionObjective.ProcessMissionEvent — AcquireItem's, the others in their own modules.
#[allow(clippy::too_many_arguments)]
#[crate::probe::hit]
pub(super) fn process_mission_event(
    world: &mut World,
    player: Entity,
    i: usize,
    o: usize,
    def: &MissionDef,
    kind: i32,
    payload: &MissionEventPayload,
    amount: f32,
) {
    super::speak_with::process_mission_event(world, player, i, o, def, kind, payload, amount);
    super::tasks::process_mission_event(world, player, i, o, def, kind, payload, amount);
    if kind == pm::event::PLAY_BOOMBOX {
        super::boombox::process_mission_event(world, player, i, o, def, payload, amount);
    }
    let ObjectiveKind::AcquireItem { item, amount: target, allow_stack, can_reset, .. } = &def.objectives[o].kind else { return };
    let heard = kind == pm::event::ACQUIRE_ITEM || (kind == pm::event::ACQUIRE_ITEM_STACK && *allow_stack);
    if !heard || is_completed(world, player, i, o) || !can_progress(world, player, i, o, def) || itemid(world, item) != Some(payload.int_identifier) {
        return;
    }
    update(world, player, i, o, |s| s.progress_current += amount.trunc());
    if status(world, player, i, o).progress_current >= *target as f32 {
        complete_objective(world, player, i, o, def);
        if *can_reset {
            update(world, player, i, o, |s| s.soft_completed = true);
        }
    }
    pm::missions_dirty(world, player, true);
}
