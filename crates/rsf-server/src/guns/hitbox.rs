//! The hit player's skeleton (`BaseCombatEntity.SkeletonLookup` → `HitInfo.boneArea`), the seam
//! W3's player hitboxes plug into: OnProjectileAttack rejects a player hit whose bone has no
//! area ("Bone is invalid").

use bevy_ecs::prelude::*;

/// `HitArea` flags.
pub mod area {
    pub const HEAD: i32 = 1;
    pub const CHEST: i32 = 2;
    pub const STOMACH: i32 = 4;
    pub const ARM: i32 = 8;
    pub const HAND: i32 = 0x10;
    pub const LEG: i32 = 0x20;
    pub const FOOT: i32 = 0x40;
}

/// port: BaseCombatEntity.SkeletonLookup — the `HitArea` of `bone` (a `StringPool` id) on
/// `target`'s `skeletonProperties`; `None` is vanilla's `(HitArea)(-1)`.
/// TODO W3: the player prefab's SkeletonProperties; until then every non-zero bone counts as
/// chest, so only a boneless player hit is "invalid".
pub fn bone_area(_world: &World, _target: Entity, bone: u32) -> Option<i32> {
    (bone != 0).then_some(area::CHEST)
}
