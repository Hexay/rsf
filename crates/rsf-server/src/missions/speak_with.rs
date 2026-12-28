//! `MissionObjective_SpeakWith`: the return items handed over in the conversation.

use bevy_ecs::prelude::*;

use super::objective::{can_progress, complete_objective, is_completed, itemid};
use super::{MissionDef, MissionEventPayload, instance, pm, reward};
use crate::math::mathf;
use crate::truth::mission_objectives::ObjectiveKind;

/// port: MissionObjective_SpeakWith.ProcessMissionEvent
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
    let ObjectiveKind::SpeakWith { return_items, destroy } = &def.objectives[o].kind else { return };
    if kind != pm::event::CONVERSATION || is_completed(world, player, i, o) || !can_progress(world, player, i, o, def) {
        return;
    }
    let provider = instance(world, player, i).map_or(0, |m| m.provider_id);
    let present = crate::notify::mission_positions::provider_position(world, provider).is_some();
    if !present || provider != payload.network_identifier || !mathf::approximately(amount, 1.0) {
        return;
    }
    let items: Vec<(Option<i32>, f32)> = return_items.iter().map(|(name, n)| (itemid(world, name), *n)).collect();
    let has_all = items.iter().all(|&(id, n)| {
        let have = id.map_or(0, |id| crate::building::pay::get_amount(world, player, id));
        have as f32 >= n // as-ok: C# (float)int
    });
    if reward::has_rewards(def) {
        if has_all && *destroy {
            if !reward::has_space_for_mission_rewards(world, player, i, def) {
                return;
            }
            for &(id, n) in &items {
                if let Some(id) = id {
                    crate::building::pay::take(world, player, id, crate::math::cast::f32_i32(n));
                }
            }
        }
        if !reward::has_space_for_mission_rewards(world, player, i, def) {
            return;
        }
    }
    if has_all {
        complete_objective(world, player, i, o, def);
    }
}
