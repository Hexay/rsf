//! Who may loot another player's things in a safe zone: nobody but their owner.

use bevy_ecs::prelude::*;

use crate::building::errors::{Phrase, show_toast};
use crate::deployable::signs::access::is_admin;
use crate::entity::player::Player;
use crate::world::safe_zone_trigger::{entity_in_safe_zone, in_safe_zone};

/// `PlayerCorpse.CantLootSafeZoneError`.
pub const CANT_LOOT_SAFE_ZONE: Phrase = ("error_cantlootsafezone", "Cannot loot other players in safe zones");
/// `player.adminsafezonelooting` (default).
const ADMIN_SAFE_ZONE_LOOTING: bool = false;

/// `Player.adminsafezonelooting && IsAdmin`.
pub fn admin_loots(world: &World, looter: Entity) -> bool {
    ADMIN_SAFE_ZONE_LOOTING && is_admin(world, looter)
}

/// Whether a safe zone keeps `looter` from what is `owner`'s: either stands in one (`there`: the looted).
pub fn refuses_looter(world: &World, looter: Entity, owner: u64, there: bool) -> bool {
    !admin_loots(world, looter) && (there || in_safe_zone(world, looter)) && world.get::<Player>(looter).map_or(0, |p| p.userid) != owner
}

/// port: PlayerCorpse.OnStartBeingLooted
/// An NPC's corpse too; false with a toast: refused.
#[crate::probe::hit]
pub fn corpse_on_start_being_looted(world: &mut World, looter: Entity, corpse: Entity, owner: u64) -> bool {
    let refused = refuses_looter(world, looter, owner, entity_in_safe_zone(world, corpse));
    if refused {
        show_toast(world, looter, CANT_LOOT_SAFE_ZONE, &[]);
    }
    !refused
}
