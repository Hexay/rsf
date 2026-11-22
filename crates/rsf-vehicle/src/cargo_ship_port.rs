//! Small `CargoShip` answers (CargoShip.cs; split from boat_port for size). Breadth pass: unwired.

use rsf_physics::v3;
use rsf_unity::arr::{arr4, distance};
use rsf_unity::unity::euler;

use crate::math::{Quat, V3};

/// port: CargoShip.BlocksWaterFor — the ship always blocks water for a player on it.
pub fn cargo_blocks_water_for(_player: u64) -> bool {
    true
}

/// port: CargoShip.GetNetworkTime — `Time.fixedTime`.
pub fn cargo_get_network_time(fixed_time: f32) -> f32 {
    fixed_time
}

/// port: CargoShip.GetLocalVelocityServer — `currentVelocity`.
pub fn cargo_local_velocity_server(current_velocity: V3) -> V3 {
    current_velocity
}

/// port: CargoShip.GetAngularVelocityServer — `Quaternion.Euler(0, currentTurnSpeed, 0)`.
pub fn cargo_angular_velocity_server(current_turn_speed: f32) -> Quat {
    arr4(euler(v3(0.0, current_turn_speed, 0.0)))
}

/// port: CargoShip.GetHackableCrateCount — `children_are_hackable`: each child `is HackableLockedCrate`.
pub fn cargo_hackable_crate_count(children_are_hackable: &[bool]) -> i32 {
    children_are_hackable.iter().filter(|h| **h).count() as i32
}

/// One child the ship gained, as `CargoShip.OnChildAdded` reads it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum CargoChild {
    /// An `RHIB` child: its `localPosition` and the escape-boat point in ship space
    /// (`transform.InverseTransformPoint(escapeBoatPoint.position)`).
    Rhib { local_position: V3, escape_point_local: V3 },
    Other,
}

/// A `BasePlayer` under the child (`GetComponentsInChildren`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BoardingPlayer {
    pub user_id: u64,
    pub is_bot: bool,
    pub is_npc: bool,
    pub is_connected: bool,
    pub has_clan: bool,
}

/// What `CargoShip.OnChildAdded` does after `base.OnChildAdded(child)`.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct CargoChildAdded {
    /// `rHIB.SetToKinematic()`
    pub rhib_to_kinematic: bool,
    /// `AddClanScore(ReachedCargoShip)` for these players.
    pub clan_score: Vec<u64>,
}

/// port: CargoShip.OnChildAdded — `boarded` is `boardedPlayerIds`.
pub fn cargo_on_child_added(child: CargoChild, players: &[BoardingPlayer], loading_save: bool, boarded: &mut std::collections::HashSet<u64>) -> CargoChildAdded {
    let mut out = CargoChildAdded::default();
    if loading_save {
        if let CargoChild::Rhib { local_position, escape_point_local } = child
            && distance(local_position, escape_point_local) < 1.0
        {
            out.rhib_to_kinematic = true;
        }
        return out;
    }
    for p in players {
        if !p.is_bot && !p.is_npc && p.is_connected && boarded.insert(p.user_id) && p.has_clan {
            out.clan_score.push(p.user_id);
        }
    }
    out
}

/// port: CargoShip.GetCargoApproachPath — `approach_point`: `OceanPatrolFar[harbor.approachNode]`
/// after `CalculateHarborApproachNodes()`; `None` past the available docking paths.
pub fn cargo_approach_path(index: i32, total_available: i32, approach_point: &mut dyn FnMut(i32) -> V3, harbor_path: &mut dyn FnMut(i32) -> Vec<V3>) -> Option<Vec<V3>> {
    if index >= total_available {
        return None;
    }
    let mut list = vec![approach_point(index)];
    list.extend(harbor_path(index));
    Some(list)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cargo_boarding_scores_once() {
        let mut boarded = Default::default();
        let p = BoardingPlayer { user_id: 7, is_bot: false, is_npc: false, is_connected: true, has_clan: true };
        assert_eq!(cargo_on_child_added(CargoChild::Other, &[p], false, &mut boarded).clan_score, vec![7]);
        assert!(cargo_on_child_added(CargoChild::Other, &[p], false, &mut boarded).clan_score.is_empty());
        let r = CargoChild::Rhib { local_position: [0.0; 3], escape_point_local: [0.5, 0.0, 0.0] };
        assert!(cargo_on_child_added(r, &[], true, &mut boarded).rhib_to_kinematic);
        assert_eq!(cargo_hackable_crate_count(&[true, false, true]), 2);
    }
}
