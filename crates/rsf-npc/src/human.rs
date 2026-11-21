//! `HumanNPC` / `NPCPlayer` methods the brain's host traits default to: `SetDucked`,
//! `AmmoFractionRemaining`, `CanSeeTarget`. Their engine leaves are host methods.

use rsf_ai::math::V3;

use crate::nav::Nav;
use crate::zone::ZoneHost;

/// `CanSeeTarget`'s `IsPlayerVisibleToUs` mask (also its base when a blocking layer is added).
pub const LOS_MASK: i32 = 1218519041;

/// port: HumanNPC.SetDucked
pub fn set_ducked<H: Nav + ?Sized>(h: &mut H, flag: bool) {
    h.set_model_state_ducked(flag);
    h.send_network_update();
}

/// port: NPCPlayer.AmmoFractionRemaining
pub fn ammo_fraction_remaining<H: Nav + ?Sized>(h: &mut H) -> f32 {
    h.attack_entity_ammo_fraction().unwrap_or(0.0)
}

/// port: HumanNPC.CanSeeTarget
/// The `(entity, fromOffset)` overload; `npc` is the HumanNPC asking.
pub fn can_see_target<H: ZoneHost + ?Sized>(h: &mut H, npc: u64, target: u64, from_offset: V3) -> bool {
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
