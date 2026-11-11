//! `BowWeapon` (hunting bow; the crossbow is a plain `ArrowWeapon` that reloads through
//! `BaseProjectile.Reload`). Draw and aim are client-side; the arrow is a `CLProject` shot
//! through the gun path, its world arrow `weapons::world_projectile`.

use bevy_ecs::prelude::*;

use crate::entity::held::owner_player;

/// `BowWeapon.BowReload`.
pub const BOW_RELOAD: u32 = 4_228_048_190;

/// port: BowWeapon.BowReload (guard `IsActiveItem`) — `TryReloadMagazine(owner.inventory)`: no
/// reload clock, the magazine fills from the inventory at once. TODO `UpdateFireFlag` (fire
/// arrows: OnFire while aiming one; needs the tick's `modelState.aiming`).
#[crate::probe::hit]
pub fn bow_reload(world: &mut World, w: Entity) {
    if let Some(owner) = owner_player(world, w) {
        crate::guns::load::try_reload_magazine(world, owner, w, -1);
    }
}
