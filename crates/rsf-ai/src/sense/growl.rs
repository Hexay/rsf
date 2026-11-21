//! `TigerSneakTelegraphGrowl` (growls at a stalked player, at most 3, nearer each time) and the
//! view-cone test it shares with `Trans_IsInTargetViewCone`.

use crate::math::{self, V3};

/// port: Rust.Ai.Gen2.Trans_IsInTargetViewCone.IsInTargetViewCone
/// port: Rust.Ai.Gen2.Trans_IsInTargetViewCone.EvaluateInternal
/// `target` = `Senses.FindTarget` (None: false); `target_forward` = a non-NPC player's
/// `eyes.BodyForward()`, else its `transform.forward`. The guard's `angle` defaults to 90.
pub fn is_in_target_view_cone(me: V3, target: Option<(V3, V3)>, test_angle: f32) -> bool {
    let Some((pos, fwd)) = target else { return false };
    let to_us = math::normalized(math::sub(me, pos));
    let c = f64::from(test_angle * (std::f32::consts::PI / 180.0)).cos() as f32;
    math::dot(math::normalized(fwd), to_us) > c
}

/// port: Rust.Ai.Gen2.TigerSneakTelegraphGrowl.InitShared
/// Server: `InvokeRepeating(Tick, 0, TICK_INTERVAL)`.
pub const TICK_INTERVAL: f32 = 0.5;

/// `growlDistances`.
pub const GROWL_DISTANCES: [f32; 3] = [50.0, 30.0, 20.0];

/// The `CL_AddPredatorHuntingPlayer` RPCs `UpdateTarget` sends: (player, hunted).
pub type HuntRpc = (u64, bool);

#[derive(Debug, Clone, PartialEq)]
pub struct Growl {
    /// Server vars `minAngle` / `minTimeBetweenGrowls`.
    pub min_angle: f32,
    pub min_time_between_growls: f32,
    pub last_growl_time: Option<f64>,
    pub target_player: Option<u64>,
    pub num_growls: usize,
}

impl Default for Growl {
    fn default() -> Self {
        Self { min_angle: 60.0, min_time_between_growls: 5.0, last_growl_time: None, target_player: None, num_growls: 0 }
    }
}

/// What `Tick` reads of the target.
pub struct GrowlTarget {
    pub id: u64,
    /// `newTarget as BasePlayer` (NPC players count).
    pub player: bool,
    pub position: V3,
    /// `GetVisibilityStatus(target).timeNotWatched` (None: no status).
    pub time_not_watched: Option<f32>,
    /// `IsInTargetViewCone(Senses, minAngle)`.
    pub in_view_cone: bool,
}

impl Growl {
    /// port: Rust.Ai.Gen2.TigerSneakTelegraphGrowl.UpdateTarget
    /// `valid(id)` = `IsValid()`. Returns the RPCs in send order.
    pub fn update_target(&mut self, new: Option<u64>, valid: impl Fn(u64) -> bool) -> Vec<HuntRpc> {
        let old = self.target_player;
        self.target_player = new;
        let mut rpcs = Vec::new();
        if old != self.target_player {
            rpcs.extend(old.filter(|&p| valid(p)).map(|p| (p, false)));
            rpcs.extend(self.target_player.filter(|&p| valid(p)).map(|p| (p, true)));
            self.last_growl_time = None;
            self.num_growls = 0;
        }
        rpcs
    }

    /// port: Rust.Ai.Gen2.TigerSneakTelegraphGrowl.Tick
    /// (every 0.5 s from `InitShared`.) `time` = `Time.time`, `now` = `timeAsDouble`. Returns the hunt
    /// RPCs and whether `CL_PlayTigerSneakTelegraphGrowl` went to the network group.
    // TODO(exact): vanilla stores timeAsDouble but compares against Time.time (both kept here).
    pub fn tick(&mut self, target: Option<&GrowlTarget>, me: V3, time: f32, now: f64, valid: impl Fn(u64) -> bool) -> (Vec<HuntRpc>, bool) {
        let rpcs = self.update_target(target.filter(|t| t.player).map(|t| t.id), valid);
        let Some(t) = target.filter(|_| self.target_player.is_some()) else { return (rpcs, false) };
        let cooled = self.last_growl_time.is_none_or(|l| f64::from(time) - l >= f64::from(self.min_time_between_growls));
        let Some(not_watched) = t.time_not_watched.filter(|_| cooled && self.num_growls < GROWL_DISTANCES.len()) else { return (rpcs, false) };
        let near = math::distance(t.position, me) <= GROWL_DISTANCES[self.num_growls];
        if near && not_watched > 0.0 && !t.in_view_cone {
            self.last_growl_time = Some(now);
            self.num_growls += 1;
            return (rpcs, true);
        }
        (rpcs, false)
    }

    /// port: Rust.Ai.Gen2.TigerSneakTelegraphGrowl.DestroyShared
    /// (server: `CancelInvoke(Tick)` is the caller's.)
    pub fn destroy_shared(&mut self, valid: impl Fn(u64) -> bool) -> Vec<HuntRpc> {
        self.update_target(None, valid)
    }
}
