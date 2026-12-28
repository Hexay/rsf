//! missions.json's rewards: `defaultRewardChoices` and an objective's `bonusRewards`.
//! TODO(exact): `eraSpecificRewardChoices` (`server.era` is None here).

use serde_json::Value;

use super::mission_objectives::{flag, number, rows, text};

/// `BaseMission.MissionReward`.
#[derive(Debug, Clone, PartialEq)]
pub enum Reward {
    Item { item: String, amount: f32, blueprint: bool },
    SafeZoneRespawnUnlock,
    /// `NonItemRewardType.None`.
    Nothing,
    /// An item reward the dump cut off (`<depth>`).
    Undumped,
}

fn reward(r: &Value) -> Reward {
    if text(r, "RewardType") != "Item" {
        let unlock = r.get("NonItem").is_some_and(|n| text(n, "RewardType") == "SafeZoneRespawnUnlock");
        return if unlock { Reward::SafeZoneRespawnUnlock } else { Reward::Nothing };
    }
    match r.get("Item").filter(|i| i.is_object()) {
        Some(i) => Reward::Item {
            item: text(i, "itemDef").trim_start_matches("item:").to_owned(),
            amount: number(i, "amount"),
            blueprint: flag(i, "isBP"),
        },
        None => Reward::Undumped,
    }
}

/// `defaultRewardChoices[].rewards`.
pub(super) fn choices(m: &Value) -> Vec<Vec<Reward>> {
    rows(m, "defaultRewardChoices").map(|c| rows(c, "rewards").map(reward).collect()).collect()
}

/// `bonusRewards`, each with `isIncremental`.
pub(super) fn bonus(entry: &Value) -> Vec<(Reward, bool)> {
    rows(entry, "bonusRewards").map(|r| (reward(r), flag(r, "isIncremental"))).collect()
}
