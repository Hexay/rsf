//! `BaseMission.MissionSuccess` to the last reward given.

use bevy_ecs::prelude::*;

use super::{MissionDef, do_mission_effect, instance, instance_mut, mission_ended, pm};
use crate::deployable::ctx::{self, Args};
use crate::entity::inventory::PlayerInventory;
use crate::gather::give::{GiveReason, create, give_item};
use crate::item::moves::{BELT, MAIN};
use crate::math::mathf;
use crate::notify::mission_instance_port::MissionStatus;
use crate::truth::ItemDefinitions;
use crate::truth::mission_rewards::Reward;

/// `GameTip.Styles.Red_Normal`.
const RED_NORMAL: i32 = 1;
/// `BasePlayer.NoSpaceInInventoryPhrase`.
const NO_SPACE: (&str, &str) = ("no_space_mission_reward", "No space for rewards in inventory, please clear some space");
/// `BasePlayer.FailedToCheckRewardsSpace`.
const CHECK_FAILED: (&str, &str) = ("failed_check_rewards_space", "Failed to get required rewards space");
/// `ItemOwnershipPhrases.MissionRewardPhrase.token`.
const MISSION_REWARD: &str = "ownership.mission_reward";

/// port: BaseMission.HasRewards
#[crate::probe::hit]
pub(super) fn has_rewards(def: &MissionDef) -> bool {
    def.rewards.iter().any(|r| !r.is_empty())
}

/// port: BaseMission.MissionReward.GetRequiredInventorySlots — `None`: an item that isn't dumped.
#[crate::probe::hit]
fn required_slots_of(world: &World, reward: &Reward) -> Option<i32> {
    match reward {
        Reward::Item { item, amount, .. } => {
            let stackable = world.resource::<ItemDefinitions>().by_name(item)?.stackable;
            Some(mathf::ceil_to_int(amount / stackable as f32)) // as-ok: C# (float)int
        }
        Reward::Undumped => None,
        Reward::SafeZoneRespawnUnlock | Reward::Nothing => Some(0),
    }
}

/// port: BaseMission.MissionInstance.TryGetTotalRequiredRewardItemSlots
#[crate::probe::hit]
fn required_reward_slots(world: &World, player: Entity, i: usize, def: &MissionDef) -> Option<i32> {
    let inst = instance(world, player, i).filter(|m| m.objective_statuses.len() == def.objectives.len())?;
    let won = def.objectives.iter().zip(&inst.objective_statuses).filter(|(o, s)| !o.required && s.completed);
    let bonus = won.flat_map(|(o, _)| o.bonus_rewards.iter().map(|b| &b.0));
    bonus.chain(def.rewards.first().into_iter().flatten()).map(|r| required_slots_of(world, r)).sum()
}

/// port: PlayerInventory.HasEmptySlots
#[crate::probe::hit]
fn has_empty_slots(world: &World, player: Entity, required: i32) -> bool {
    let Some(inv) = world.get::<PlayerInventory>(player) else { return false };
    let free = |c: usize| inv.containers.0[c].capacity - inv.containers.0[c].items.len() as i32; // as-ok: C# Count
    free(MAIN) + free(BELT) >= required
}

/// port: BasePlayer.HasSpaceForMissionRewards — with its toast.
#[crate::probe::hit]
pub(super) fn has_space_for_mission_rewards(world: &mut World, player: Entity, i: usize, def: &MissionDef) -> bool {
    let Some(slots) = required_reward_slots(world, player, i, def) else {
        crate::base::toast(world, player, RED_NORMAL, CHECK_FAILED);
        return false;
    };
    let space = has_empty_slots(world, player, slots);
    if !space {
        crate::base::toast(world, player, RED_NORMAL, NO_SPACE);
    }
    space
}

/// port: BaseMission.MissionSuccess
#[crate::probe::hit]
pub(super) fn mission_success(world: &mut World, player: Entity, i: usize, def: &MissionDef) {
    if let Some(m) = instance_mut(world, player, i) {
        m.status = MissionStatus::Accomplished;
    }
    mission_ended(world, player, i, def);
    mission_complete(world, player, i, def);
}

/// port: BaseMission.MissionComplete — TODO(exact): `followupMission`, the tutorial's cinematic; `missions_completed`
/// is counted on official servers only.
#[crate::probe::hit]
fn mission_complete(world: &mut World, player: Entity, i: usize, def: &MissionDef) {
    do_mission_effect(world, &def.victory_effect, player);
    if !def.silent {
        crate::conn::chat::chat_add(world, player, format!("You have completed the mission : {}", def.name));
    }
    if def.rewards.len() == 1 {
        dispense_rewards(world, player, i, def, 0);
    }
    for (o, entry) in def.objectives.iter().enumerate().filter(|(_, e)| !e.required) {
        let Some(s) = instance(world, player, i).and_then(|m| m.objective_statuses.get(o)).copied() else { continue };
        for (reward, incremental) in entry.bonus_rewards.iter().filter(|_| !s.failed) {
            let times = if *incremental && s.progress_current > 0.0 && s.progress_target > 0.0 {
                mathf::floor_to_int(s.progress_current)
            } else {
                i32::from(s.completed)
            };
            for _ in 0..times {
                dispense_reward(world, player, reward);
            }
        }
    }
    let mut id = 0;
    if let Some(m) = instance_mut(world, player, i) {
        m.status = MissionStatus::Completed;
        id = m.mission_id;
    }
    pm::set_active_mission_index(world, player, -1);
    pm::missions_dirty(world, player, true);
    if !def.silent {
        ctx::rpc_player(world, player, player, "Client_MissionComplete", Args::new().u32(id));
    }
}

/// port: NPCTalking.Server_RewardChoiceSelected — the first instance of the mission that still owes its reward.
#[crate::probe::hit]
pub fn reward_choice_selected(world: &mut World, player: Entity, mission: u32, choice: i32) {
    let Some(def) = super::def(world, mission) else {
        return tracing::error!("failed to retrieve a mission from ID {mission}");
    };
    let owes = |m: &super::MissionInstance| {
        m.mission_id == mission && matches!(m.status, MissionStatus::Accomplished | MissionStatus::Completed) && !m.has_dispensed_rewards
    };
    if let Some(i) = pm::of(world, player).and_then(|m| m.accepted.iter().position(owes)) {
        dispense_rewards(world, player, i, &def, usize::try_from(choice).unwrap_or(usize::MAX));
    }
}

/// port: BaseMission.DispenseRewards
#[crate::probe::hit]
fn dispense_rewards(world: &mut World, player: Entity, i: usize, def: &MissionDef, choice: usize) {
    let Some(m) = instance_mut(world, player, i) else { return };
    if m.has_dispensed_rewards || !matches!(m.status, MissionStatus::Accomplished | MissionStatus::Completed) {
        return;
    }
    m.has_dispensed_rewards = true;
    pm::missions_dirty(world, player, false);
    for reward in def.rewards.get(choice).into_iter().flatten() {
        dispense_reward(world, player, reward);
    }
}

/// port: BaseMission.DispenseReward — TODO(exact): the safe zone respawn unlock (StaticRespawnArea.Authorize).
#[crate::probe::hit]
fn dispense_reward(world: &mut World, player: Entity, reward: &Reward) {
    match reward {
        Reward::Item { item, amount, blueprint } => give_item_reward(world, player, item, *amount, *blueprint),
        Reward::Undumped => tracing::error!("mission reward not given: its item is missing from missions.json"),
        Reward::SafeZoneRespawnUnlock | Reward::Nothing => {}
    }
}

/// port: BaseMission.GiveItemReward — TODO(exact): `isBP`; a game mode's or era's `IsAllowed(EraRestriction.Mission)`.
#[crate::probe::hit]
fn give_item_reward(world: &mut World, player: Entity, shortname: &str, amount: f32, blueprint: bool) {
    let id = world.resource::<ItemDefinitions>().by_name(shortname).map(|d| d.itemid);
    let Some(id) = id.filter(|_| amount != 0.0) else { return tracing::error!("BIG REWARD SCREWUP, NULL ITEM DEF") };
    if blueprint {
        return tracing::error!("mission reward not given: a blueprint of {shortname}");
    }
    let Some(mut item) = create(world, id, mathf::ceil_to_int(amount)) else { return };
    let max = item.stackable;
    while max > 0 && item.amount > max {
        let Some(mut part) = create(world, id, max) else { break };
        item.amount -= max;
        crate::item_create::set_ownership_by(world, &mut part, player, MISSION_REWARD);
        give_item(world, player, part, GiveReason::PickedUp);
    }
    crate::item_create::set_ownership_by(world, &mut item, player, MISSION_REWARD);
    give_item(world, player, item, GiveReason::PickedUp);
}
