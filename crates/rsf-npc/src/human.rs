//! `HumanNPC` / `NPCPlayer` methods behind [`crate::nav::Nav`]'s `set_ducked` /
//! `ammo_fraction_remaining` and [`ZoneHost::can_see_target`]; their engine leaves are
//! [`HumanBody`] / [`HumanSight`].

use rsf_ai::math::V3;

use crate::zone::ZoneHost;

/// `CanSeeTarget`'s `IsPlayerVisibleToUs` mask (also its base when a blocking layer is added).
pub const LOS_MASK: i32 = 1218519041;

/// The NPC's own entity state the `HumanNPC` actions write.
pub trait HumanBody {
    /// `modelState.ducked = flag`.
    fn set_model_state_ducked(&mut self, flag: bool);
    /// `BaseEntity.SendNetworkUpdate()`.
    fn send_network_update(&mut self);
    /// `GetAttackEntity()?.AmmoFraction()` (None: no attack entity).
    fn attack_entity_ammo_fraction(&mut self) -> Option<f32>;
}

/// What `CanSeeTarget` asks beyond the zone host.
pub trait HumanSight: ZoneHost {
    /// `HumanNPC.AdditionalLosBlockingLayer`.
    fn additional_los_blocking_layer(&mut self, npc: u64) -> i32;
    /// `BasePlayer.IsPlayerVisibleToUs(player, fromOffset, mask)` asked by `npc`.
    fn is_player_visible_to_us(&mut self, npc: u64, player: u64, from_offset: V3, mask: i32) -> bool;
}

/// port: HumanNPC.ServerInit — after `NPCPlayer.ServerInit` (the host's); `Brain =
/// GetComponent<ScientistBrain>()` is the host's lookup, then the NPC joins the human think queue.
pub fn server_init(think: &mut crate::think::ThinkManager, npc: u64) {
    think.add(npc);
}

/// port: HumanNPC.SetDucked
pub fn set_ducked<H: HumanBody + ?Sized>(h: &mut H, flag: bool) {
    h.set_model_state_ducked(flag);
    h.send_network_update();
}

/// port: NPCPlayer.AmmoFractionRemaining
pub fn ammo_fraction_remaining<H: HumanBody + ?Sized>(h: &mut H) -> f32 {
    h.attack_entity_ammo_fraction().unwrap_or(0.0)
}

/// port: HumanNPC.CanSeeTarget(BaseEntity)
pub fn can_see_target_entity<H: HumanSight + ?Sized>(h: &mut H, npc: u64, target: u64) -> bool {
    can_see_target(h, npc, target, [0.0; 3])
}

/// port: HumanNPC.CanSeeTarget(BaseEntity,Vector3)
/// `npc` is the HumanNPC asking.
pub fn can_see_target<H: HumanSight + ?Sized>(h: &mut H, npc: u64, target: u64, from_offset: V3) -> bool {
    if !h.is_player(target) {
        return true;
    }
    let layer = h.additional_los_blocking_layer(npc);
    if layer == 0 {
        return h.is_player_visible_to_us(npc, target, from_offset, LOS_MASK);
    }
    // C# masks the shift count to 5 bits.
    h.is_player_visible_to_us(npc, target, from_offset, LOS_MASK | 1i32.wrapping_shl(layer as u32))
}
