//! `NPCPlayerNavigator`'s aim helpers and `BaseNavigator.GetNavMeshAgentID`.

use rsf_ai::math::{add, normalized, sub, V3};

use crate::math::{direction_2d, distance_2d, scale};
use crate::move_host::{AimTarget, MoveHost};

const UP: V3 = [0.0, 1.0, 0.0];

/// port: BaseNavigator.GetNavMeshAgentID
/// `settings` = `NavMesh.GetSettingsByIndex(i)`'s (agentTypeID, `GetSettingsNameFromID`) in index order.
pub fn nav_mesh_agent_id(settings: &[(i32, String)], name: &str) -> i32 {
    settings.iter().find(|(_, n)| n == name).map_or(-1, |(id, _)| *id)
}

/// port: NPCPlayerNavigator.GetAimDirection
pub fn aim_direction(h: &mut dyn MoveHost, target: u64) -> V3 {
    let me = h.position();
    let Some(t) = h.aim_target(target) else {
        let fwd = h.npc_body_forward();
        return direction_2d(add(me, scale(fwd, 1000.0)), me);
    };
    if distance_2d(me, t.position) <= 0.75 {
        return direction_2d(t.position, me);
    }
    let eyes = h.npc_eyes_position();
    normalized(sub(target_aim_position_offset(&t), eyes))
}

/// port: NPCPlayerNavigator.TargetAimPositionOffset
pub fn target_aim_position_offset(t: &AimTarget) -> V3 {
    if t.is_player {
        if t.sleeping_or_wounded {
            return add(t.position, scale(UP, 0.1));
        }
        if let Some(e) = t.eyes {
            return sub(e, scale(UP, 0.15));
        }
    }
    t.center
}
