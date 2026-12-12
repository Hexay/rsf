//! Static guard tests other code calls directly: `Trans_TargetIsNearFire.Test`,
//! `Trans_IsTargetProtectedByMount.IsProtected`.

use crate::math::{self, V3};
use crate::senses::Facts;

/// port: Rust.Ai.Gen2.Trans_TargetIsNearFire.Test
/// `target` = `Senses.FindTarget`; `spoken_near(player)` = `NpcNoiseManager.HasPlayerSpokenNear(owner,
/// player)` (16 m); `fire` = `Senses.FindFire`'s position.
pub fn target_is_near_fire(
    owner: V3,
    target: Option<&Facts>,
    spoken_near: impl FnOnce(u64) -> bool,
    fire: impl FnOnce() -> Option<V3>,
    only_see_fire_when_close: bool,
) -> bool {
    let Some(t) = target else { return false };
    if let Some(p) = t.to_non_npc_player()
        && spoken_near(p)
    {
        return true;
    }
    let Some(f) = fire() else { return false };
    let near = math::distance(t.position, f) < 16.0;
    let close = math::distance(owner, t.position) < 18.0;
    if only_see_fire_when_close {
        return near && close;
    }
    near
}

/// port: Rust.Ai.Gen2.Trans_IsTargetProtectedByMount.IsProtected
/// `mount_protects` = the player's `GetMounted()` as a BaseMountable's `ProtectsFromAnimals` (None: not mounted).
pub fn is_target_protected_by_mount(target: &Facts, mount_protects: impl FnOnce(u64) -> Option<bool>) -> bool {
    match target.to_non_npc_player() {
        Some(p) => mount_protects(p).unwrap_or(false),
        None => false,
    }
}
