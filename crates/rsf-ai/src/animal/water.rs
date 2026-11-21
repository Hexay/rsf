//! `SwimmingNPC`'s flag helpers and swim test, and `Frog`'s `NavTarget` sync var.

use crate::livestock::sync::SyncQueue;
use crate::math::V3;

/// `BaseEntity.Flags.Reserved12` (deactivated).
pub const DEACTIVATED: u32 = 0x200000;

pub trait SwimEnv {
    /// `StartSetFlags(FlagsUpdateMode.SendNetworkUpdate).Set(flag, value)`.
    fn set_flag_networked(&mut self, flag: u32, value: bool);
    /// `WaterLevel.GetOverallWaterDepth(point, waves: false, volumes: false)`.
    fn overall_water_depth(&mut self, point: V3) -> f32;
}

/// port: SwimmingNPC.SetNetworkedFlag
pub fn set_networked_flag(env: &mut impl SwimEnv, flag: u32, value: bool) {
    env.set_flag_networked(flag, value);
}

/// port: SwimmingNPC.SetDeactivatedFlag
pub fn set_deactivated_flag(env: &mut impl SwimEnv, toggle: bool) {
    set_networked_flag(env, DEACTIVATED, toggle);
}

/// port: SwimmingNPC.CanSwimAt
pub fn can_swim_at(env: &mut impl SwimEnv, point: V3) -> bool {
    env.overall_water_depth(point) >= 0.2
}

/// port: Rust.Ai.Gen2.Frog.__GetWeaverID
pub fn frog_weaver_id(property: &str) -> u8 {
    if property == "NavTarget" { 1 } else { u8::MAX }
}

/// `Frog.__sync_NavTarget`.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct FrogSync {
    pub nav_target: V3,
}

impl FrogSync {
    /// port: Rust.Ai.Gen2.Frog.set_NavTarget
    pub fn set_nav_target(&mut self, q: &mut impl SyncQueue, v: V3) {
        // TODO(exact): Env → rsf_server::math::unity (no Vector3.Equals port; per-component float.Equals assumed)
        let same = (0..3).all(|i| self.nav_target[i] == v[i] || (self.nav_target[i].is_nan() && v[i].is_nan()));
        if !same {
            self.nav_target = v;
            q.queue_sync_var(frog_weaver_id("NavTarget"));
        }
    }

    /// port: Rust.Ai.Gen2.Frog.SetNavTarget
    pub fn set_nav_target_ws(&mut self, q: &mut impl SyncQueue, next_position_ws: V3) {
        self.set_nav_target(q, next_position_ws);
    }
}
