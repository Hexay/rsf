//! `NPCNetworking`: the look direction, swim depth and alert flag a Gen2 NPC's client animates
//! from. The host ticks it after the FSM (`TickFSMWorkQueue.RunJob`) and saves it into network
//! snapshots (`npcTargetState`).

use crate::math::{self, V3};

/// `NPCNetworking.FLAG_IS_ALERT` (`BaseEntity.Flags.Reserved6`).
pub const FLAG_IS_ALERT: i32 = 0x4000;

#[derive(Debug, Clone, Default, PartialEq)]
pub struct NpcNetworking {
    /// port: NPCNetworking.get_LookDirection
    /// port: NPCNetworking.set_LookDirection
    pub look_direction: V3,
    /// port: NPCNetworking.get_DesiredSwimDepth
    /// port: NPCNetworking.set_DesiredSwimDepth
    pub desired_swim_depth: f32,
}

/// What `Tick` reads off the senses and agent.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Inputs {
    /// `Senses.GetEyeTransform().rotation`.
    pub eye_rotation: [f32; 4],
    /// `Agent.desiredSwimDepth.Value`.
    pub desired_swim_depth: f32,
    /// `Senses.FindTarget(out _)`.
    pub has_target: bool,
}

impl NpcNetworking {
    /// See NPCNetworking.InitShared.
    /// `forward` = the owner's `transform.forward`.
    pub fn init_shared(forward: V3) -> Self {
        Self { look_direction: forward, desired_swim_depth: 0.0 }
    }

    /// See NPCNetworking.Tick.
    /// `alert` = `HasFlag(Reserved6)`; `subscribed` = the owner's network group has subscribers.
    /// `Some(flag)` = `SetFlagLocal(Reserved6, flag); SendNetworkUpdate()`.
    pub fn tick(&mut self, i: &Inputs, alert: bool, subscribed: bool) -> Option<bool> {
        let (look, depth) = (self.look_direction, self.desired_swim_depth);
        self.look_direction = math::rotate(i.eye_rotation, [0.0, 0.0, 1.0]);
        self.desired_swim_depth = i.desired_swim_depth;
        let changed = !math::approx_eq(look, self.look_direction) || depth != self.desired_swim_depth || alert != i.has_target;
        (subscribed && changed).then_some(i.has_target)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ID: [f32; 4] = [0.0, 0.0, 0.0, 1.0];

    fn inputs(has_target: bool) -> Inputs {
        Inputs { eye_rotation: ID, desired_swim_depth: 0.7, has_target }
    }

    #[test]
    fn sends_only_on_change_with_subscribers() {
        let mut n = NpcNetworking::init_shared([0.0, 0.0, 1.0]);
        assert_eq!(n.tick(&inputs(false), false, false), None);
        assert_eq!(n.desired_swim_depth, 0.7);
        assert_eq!(n.tick(&inputs(false), false, true), None);
        assert_eq!(n.tick(&inputs(true), false, true), Some(true));
        // Unity's Vector3 != is approximate: a sub-1e-5 turn is no change
        n.look_direction[0] += 1e-6;
        assert_eq!(n.tick(&inputs(true), true, true), None);
    }
}
