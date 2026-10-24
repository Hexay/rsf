//! The projectile half of `HitInfo` (`ProjectileID` … `ProjectilePrefab`): set only on hits that
//! `BasePlayer.OnProjectileAttack` validated (`guns::attack`), so `HitInfo.IsProjectile()` is
//! `HitInfo::projectile.is_some()`.

use rsf_physics::Vec3 as PVec3;

use crate::truth::projectile::ProjectileDef;

#[derive(Debug, Clone, PartialEq)]
pub struct ProjectileHit {
    /// `ProjectileID`: the client's id from `CLProject`.
    pub id: i32,
    /// `ProjectileHits` before this one.
    pub hits: i32,
    /// `ProjectileDistance`: the client's travelled distance (damage falloff).
    pub distance: f32,
    pub integrity: f32,
    pub travel_time: f32,
    pub trajectory_mismatch: f32,
    /// `ProjectileVelocity`: the server-simulated velocity at the hit.
    pub velocity: PVec3,
    /// `ProjectilePrefab` (its `damageProperties` is the prefab's).
    pub prefab: ProjectileDef,
    /// The ammo item (`FiredProjectile.itemDef`) and its `ItemModProjectile.category`.
    pub ammo_itemid: i32,
    pub category: String,
}
