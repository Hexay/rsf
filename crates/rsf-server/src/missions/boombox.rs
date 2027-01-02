//! The underwater lab mission: the lab to enter (`MissionObjective_GoToUnderwaterLab`), a static boombox there tuned to a
//! station (`_PlayBoomboxStation`), and the lab's others (`_UnderwaterLabsBoomboxBonus`).

use bevy_ecs::prelude::*;
use rsf_physics::Vec3;

use super::objective::{can_progress, complete_objective, is_completed, reset_objective, status, update};
use super::{MissionDef, MissionEventPayload, instance, instance_mut, pm};
use crate::math::{mathf, unity};
use crate::notify::mission_positions::{in_underwater_lab, static_boomboxes};
use crate::truth::mission_objectives::ObjectiveKind;

/// A player started deployed box `e` (`BoomBox.ServerTogglePlay(RPCMessage,bool)`).
pub fn played(world: &mut World, player: Entity, e: Entity, radio_ip: String, is_static: bool) {
    if crate::entity::hierarchy_port::is_npc(world, player) {
        return;
    }
    let payload = MissionEventPayload {
        network_identifier: crate::deployable::ctx::net_id(world, e),
        world_position: crate::entity::bounds::world_frame(world, e).0,
        string_identifier: Some(radio_ip),
        ..Default::default()
    };
    pm::process_mission_event(world, player, pm::event::PLAY_BOOMBOX, &payload, if is_static { 1.0 } else { 0.0 });
}

/// port: MissionObjective_GoToUnderwaterLab.DoServerThink
#[crate::probe::hit]
pub(super) fn go_to_lab_think(world: &mut World, player: Entity, i: usize, o: usize, def: &MissionDef) {
    let ObjectiveKind::GoToLab { min_dist, .. } = &def.objectives[o].kind else { return };
    let s = status(world, player, i, o);
    if !can_progress(world, player, i, o, def) || ((s.completed || s.failed) && s.block_reset) {
        return;
    }
    let at = crate::entity::bounds::world_frame(world, player).0;
    let inside = unity::sqr_magnitude(s.world_location - at) < min_dist * min_dist && in_underwater_lab(world, at);
    if inside == s.completed {
        return;
    }
    if inside {
        complete_objective(world, player, i, o, def);
    } else {
        reset_objective(world, player, i, o, true);
    }
}

fn near(world: &World, player: Entity, i: usize, point: &str, dist: f32, at: Vec3) -> bool {
    let point = instance(world, player, i).and_then(|m| m.point(point)).unwrap_or_default();
    unity::sqr_magnitude(point - at) <= dist * dist
}

/// port: MissionObjective_UnderwaterLabsBoomboxBonus.IsBoomboxPositionValid
#[crate::probe::hit]
fn is_boombox_position_valid(world: &World, player: Entity, i: usize, point: &str, dist: f32, at: Vec3) -> bool {
    let known = || instance(world, player, i).is_some_and(|m| m.point(point).is_some());
    (point.trim().is_empty() || (known() && near(world, player, i, point, dist, at))) && in_underwater_lab(world, at)
}

/// port: MissionObjective_UnderwaterLabsBoomboxBonus.MissionStarted — every box but the one the mission itself asks for.
#[crate::probe::hit]
pub(super) fn bonus_started(world: &mut World, player: Entity, i: usize, o: usize, def: &MissionDef) {
    let ObjectiveKind::BoomboxBonus { near: point, min_dist, .. } = &def.objectives[o].kind else { return };
    let boxes = static_boomboxes(world);
    let others = boxes.into_iter().filter(|&b| is_boombox_position_valid(world, player, i, point, *min_dist, b)).count().saturating_sub(1);
    if others == 0 {
        return complete_objective(world, player, i, o, def);
    }
    update(world, player, i, o, |s| s.progress_target = others as f32); // as-ok: C# (float)int
}

/// port: MissionObjective_PlayBoomboxStation.ProcessMissionEvent
/// port: MissionObjective_UnderwaterLabsBoomboxBonus.ProcessMissionEvent
#[crate::probe::hit]
pub(super) fn process_mission_event(world: &mut World, player: Entity, i: usize, o: usize, def: &MissionDef, payload: &MissionEventPayload, amount: f32) {
    if is_completed(world, player, i, o) || !can_progress(world, player, i, o, def) {
        return;
    }
    let is_static = mathf::approximately(amount, 1.0);
    let plays = |ip: &str| payload.string_identifier.as_deref().is_some_and(|s| !s.trim().is_empty() && s == ip);
    let (at, id) = (payload.world_position, payload.network_identifier);
    match &def.objectives[o].kind {
        ObjectiveKind::PlayStation { ip, must_be_static, near: point, min_dist } => {
            let placed = point.trim().is_empty() || near(world, player, i, point, *min_dist, at);
            if (*must_be_static && !is_static) || !plays(ip) || !placed {
                return;
            }
            if let Some(m) = instance_mut(world, player, i).filter(|m| !m.persistent_mission_entities.contains(&id)) {
                m.persistent_mission_entities.push(id);
            }
            complete_objective(world, player, i, o, def);
        }
        ObjectiveKind::BoomboxBonus { ip, near: point, min_dist } => {
            if !is_static || !plays(ip) || !is_boombox_position_valid(world, player, i, point, *min_dist, at) {
                return;
            }
            let Some(m) = instance_mut(world, player, i).filter(|m| !m.persistent_mission_entities.contains(&id)) else { return };
            m.persistent_mission_entities.push(id);
            update(world, player, i, o, |s| s.progress_current += 1.0);
            let s = status(world, player, i, o);
            if s.progress_current >= s.progress_target {
                complete_objective(world, player, i, o, def);
            }
            pm::missions_dirty(world, player, true);
        }
        _ => {}
    }
}
