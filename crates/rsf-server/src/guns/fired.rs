//! `BasePlayer.firedProjectiles`: every projectile a client fired (`NoteFiredProjectile`), which
//! its later `OnProjectileUpdate` / `OnProjectileRicochet` / `OnProjectileAttack` must match.

use std::collections::BTreeMap;

use bevy_ecs::prelude::*;
use rsf_physics::Vec3 as PVec3;

use super::verify::log;
use crate::entity::tick_history::magnitude;
use crate::sim::SimTime;
use crate::truth::projectile::{AmmoDef, WeaponFields};

/// `Projectile.lifeTime`.
pub const LIFETIME: f32 = 8.0;
/// `antihack.projectile_protection` / `projectile_forgiveness`.
pub const PROTECTION: i32 = 6;
pub const FORGIVENESS: f32 = 0.5;

/// `Projectile.Modifier` (no weapon mods yet: the weapon's own scales).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Modifier {
    pub damage_scale: f32,
    pub damage_offset: f32,
    pub distance_scale: f32,
    pub distance_offset: f32,
    pub far_damage_scale: f32,
    pub far_distance_scale: f32,
}

impl Modifier {
    /// `Projectile.Modifier.Default`: what a thrown melee weapon's projectile carries.
    pub const DEFAULT: Self = Self {
        damage_scale: 1.0,
        damage_offset: 0.0,
        distance_scale: 1.0,
        distance_offset: 0.0,
        far_damage_scale: -1.0,
        far_distance_scale: -1.0,
    };

    /// port: BaseProjectile.GetProjectileModifier (`ProjectileWeaponMod` sums/products are 0/1).
    #[crate::probe::hit]
    pub fn of(w: &WeaponFields) -> Self {
        Self {
            damage_scale: w.damage_scale,
            damage_offset: 0.0,
            distance_scale: w.distance_scale,
            distance_offset: 0.0,
            far_damage_scale: w.far_damage_scale,
            far_distance_scale: w.far_distance_scale,
        }
    }
}

/// `BasePlayer.FiredProjectile`.
#[derive(Debug, Clone, PartialEq)]
pub struct FiredProjectile {
    pub ammo_itemid: i32,
    pub ammo: AmmoDef,
    /// The weapon's held entity (`weaponSource`).
    pub weapon: Option<Entity>,
    pub modifier: Modifier,
    pub fired_time: f32,
    pub travel_time: f32,
    pub partial_time: f32,
    pub integrity: f32,
    pub trajectory_mismatch: f32,
    pub start_point_mismatch: f32,
    pub end_point_mismatch: f32,
    pub entity_distance: f32,
    pub position: PVec3,
    pub initial_position_offset: PVec3,
    pub position_offset: PVec3,
    pub velocity: PVec3,
    pub initial_position: PVec3,
    pub initial_velocity: PVec3,
    pub inherited_velocity: PVec3,
    pub protection: i32,
    pub ricochets: i32,
    pub hits: i32,
    pub last_entity_hit: Option<Entity>,
    pub desync_life_time: f32,
    pub simulated_positions: Vec<PVec3>,
    /// `updates` (analytics only) is not kept.
    pub updates: usize,
    /// `pickupItem`: the thrown melee item that `CreateWorldProjectile` puts back in the world.
    pub pickup_item: Option<crate::item::Item>,
}

#[derive(Component, Debug, Clone, Default)]
pub struct FiredProjectiles(pub BTreeMap<i32, FiredProjectile>);

/// port: BasePlayer.HasFiredProjectile
#[crate::probe::hit]
pub fn has_fired(world: &World, player: Entity, id: i32) -> bool {
    world
        .get::<FiredProjectiles>(player)
        .is_some_and(|f| f.0.contains_key(&id))
}

/// port: BasePlayer.CleanupExpiredProjectiles — those fired over `lifeTime + 1` s ago.
#[crate::probe::hit]
pub fn cleanup_expired(world: &mut World, player: Entity) {
    let cutoff = world.resource::<SimTime>().seconds() - LIFETIME - 1.0;
    if let Some(mut f) = world.get_mut::<FiredProjectiles>(player) {
        f.0.retain(|_, p| p.fired_time >= cutoff);
    }
}

/// What `NoteFiredProjectile` is told about one shot.
pub struct Shot<'a> {
    pub id: i32,
    pub start_pos: PVec3,
    pub start_vel: PVec3,
    /// `attackEnt`; `None` (a mounted gun's shot, `BallistaGun`) records velocity scale 1 and
    /// `Modifier::DEFAULT` whatever the two fields below say.
    pub weapon: Option<Entity>,
    /// `BaseProjectile.GetProjectileVelocityScale` (1 for a thrown melee weapon).
    pub velocity_scale: f32,
    pub modifier: Modifier,
    pub ammo_itemid: i32,
    pub ammo: &'a AmmoDef,
    pub position_offset: PVec3,
    pub pickup_item: Option<crate::item::Item>,
}

/// port: BasePlayer.NoteFiredProjectile — NaN and (protection ≥ 1) start speed checks, then the
/// record at full integrity. `GetInheritedVelocity` is the player's (zero: no parents/mounts).
#[crate::probe::hit]
pub fn note_fired(world: &mut World, player: Entity, shot: Shot) {
    let name = &shot.ammo.projectile.name;
    if !shot.start_pos.is_finite() || !shot.start_vel.is_finite() {
        return log("ProjectileHack", &format!("Contains NaN ({name})"));
    }
    let (scale, modifier) = match shot.weapon {
        Some(_) => (shot.velocity_scale, shot.modifier),
        None => (1.0, Modifier::DEFAULT),
    };
    if PROTECTION >= 1 {
        let speed = magnitude(shot.start_vel);
        let min = (shot.ammo.projectile_velocity - shot.ammo.projectile_velocity_spread)
            * scale
            * (1.0 - FORGIVENESS);
        let max = (shot.ammo.projectile_velocity + shot.ammo.projectile_velocity_spread)
            * scale
            * (1.0 + FORGIVENESS);
        if speed < min {
            return log(
                "ProjectileHack",
                &format!("Velocity ({name} with {speed} < {min})"),
            );
        }
        if speed > max {
            return log(
                "ProjectileHack",
                &format!("Velocity ({name} with {speed} > {max})"),
            );
        }
    }
    let p = FiredProjectile {
        ammo_itemid: shot.ammo_itemid,
        ammo: shot.ammo.clone(),
        weapon: shot.weapon,
        modifier,
        fired_time: world.resource::<SimTime>().seconds(),
        travel_time: 0.0,
        partial_time: 0.0,
        integrity: 1.0,
        trajectory_mismatch: 0.0,
        start_point_mismatch: 0.0,
        end_point_mismatch: 0.0,
        entity_distance: 0.0,
        position: shot.start_pos,
        initial_position_offset: shot.position_offset,
        position_offset: shot.position_offset,
        velocity: shot.start_vel,
        initial_position: shot.start_pos,
        initial_velocity: shot.start_vel,
        inherited_velocity: PVec3::ZERO,
        protection: PROTECTION,
        ricochets: 0,
        hits: 0,
        last_entity_hit: None,
        desync_life_time: 0.0,
        simulated_positions: vec![shot.start_pos],
        updates: 0,
        pickup_item: shot.pickup_item,
    };
    if world.get::<FiredProjectiles>(player).is_none() {
        world.entity_mut(player).insert(FiredProjectiles::default());
    }
    put(world, player, shot.id, p);
}

/// A recorded projectile, if the id is known.
pub fn get(world: &World, player: Entity, id: i32) -> Option<FiredProjectile> {
    world.get::<FiredProjectiles>(player)?.0.get(&id).cloned()
}

pub fn put(world: &mut World, player: Entity, id: i32, p: FiredProjectile) {
    if let Some(mut f) = world.get_mut::<FiredProjectiles>(player) {
        f.0.insert(id, p);
    }
}

/// The shared lifetime guard of the three projectile reports: `firedTime < now − 8`.
pub fn expired(world: &World, p: &FiredProjectile) -> bool {
    p.fired_time < world.resource::<SimTime>().seconds() - LIFETIME
}
