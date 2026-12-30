//! `BaseProjectile`'s magazine queries, scale getters, reload cooldown and network-cache rule
//! (BaseProjectile.cs:17-70, 274-276, 615-660, 700-722, 963-971, 1120-1176, 1465, 1855-1898).
//! Breadth pass: unwired; the live gun is `magazine::Magazine` + `reload::ReloadState`.

use bevy_ecs::prelude::*;
use rsf_proto::generated::protobuf::Magazine as ProtoMagazine;

use super::magazine::{Magazine, set_ammo_count, weapon_fields};
use super::reload::ReloadState;
use crate::entity::attack::{calculate_cooldown_time, desync_clamped};
use crate::entity::held_port::{get_owner_connection, get_owner_player};
use crate::entity::save::SaveInfo;
use crate::net::ConnId;
use crate::sim::SimTime;

/// port: BaseProjectile.Magazine.ServerInit — `builtInSize > 0` sets the capacity.
#[crate::probe::hit]
pub fn magazine_server_init(m: &mut Magazine, built_in_size: i32) {
    if built_in_size > 0 {
        m.capacity = built_in_size;
    }
}

/// port: BaseProjectile.Magazine.Save — no ammo type saves contents and type 0.
#[crate::probe::hit]
pub fn magazine_save(m: &Magazine) -> ProtoMagazine {
    if m.ammo_type == 0 {
        ProtoMagazine { capacity: m.capacity, contents: 0, ammo_type: 0 }
    } else {
        ProtoMagazine { capacity: m.capacity, contents: m.contents, ammo_type: m.ammo_type }
    }
}

/// port: BaseProjectile.Magazine.Load — an unknown itemid loads as no ammo type
/// (`ItemManager.FindItemDefinition` → null).
#[crate::probe::hit]
pub fn magazine_load(world: &World, m: &mut Magazine, mag: &ProtoMagazine) {
    m.contents = mag.contents;
    m.capacity = mag.capacity;
    let known = world.get_resource::<crate::truth::ItemDefinitions>().is_some_and(|d| d.get(mag.ammo_type).is_some());
    m.ammo_type = if known { mag.ammo_type } else { 0 };
}

/// port: BaseProjectile.get_PrimaryMagazineAmmo — `primaryMagazine.ammoType` (0 = null).
#[crate::probe::hit]
pub fn primary_magazine_ammo(world: &World, gun: Entity) -> i32 {
    world.get::<Magazine>(gun).map_or(0, |m| m.ammo_type)
}

/// port: BaseProjectile.get_CanRefundAmmo — true on BaseProjectile. TODO(exact): overrides.
#[crate::probe::hit]
pub fn can_refund_ammo(_world: &World, _gun: Entity) -> bool {
    true
}

/// port: BaseProjectile.AmmoFraction — `(float)contents / (float)capacity`.
#[crate::probe::hit]
pub fn ammo_fraction(world: &World, gun: Entity) -> f32 {
    world.get::<Magazine>(gun).map_or(0.0, |m| m.contents as f32 / m.capacity as f32)
}

/// port: BaseProjectile.CanReload
#[crate::probe::hit]
pub fn can_reload(world: &World, gun: Entity) -> bool {
    world.get::<Magazine>(gun).is_some_and(|m| m.contents < m.capacity)
}

/// port: BaseProjectile.TopUpAmmo
#[crate::probe::hit]
pub fn top_up_ammo(world: &mut World, gun: Entity) {
    let Some(cap) = world.get::<Magazine>(gun).map(|m| m.capacity) else { return };
    set_ammo_count(world, gun, cap);
}

/// port: BaseProjectile.DidAttackServerside — empty on BaseProjectile.
/// TODO(exact): the crossbows' and blow pipe's `SendNetworkUpdateImmediate`, PaintballGun's, SpinUpWeapon's.
#[crate::probe::hit]
pub fn did_attack_serverside(world: &mut World, gun: Entity) {
    if super::compound_bow::string(world, gun).is_some() {
        super::compound_bow::did_attack_serverside(world, gun);
    }
}

/// port: BaseProjectile.GetDamageScale
#[crate::probe::hit]
pub fn damage_scale(world: &World, gun: Entity) -> Option<f32> {
    weapon_fields(world, gun).map(|f| f.damage_scale)
}

/// port: BaseProjectile.GetDistanceScale
#[crate::probe::hit]
pub fn distance_scale(world: &World, gun: Entity) -> Option<f32> {
    weapon_fields(world, gun).map(|f| f.distance_scale)
}

/// port: BaseProjectile.GetFarDamageScale
#[crate::probe::hit]
pub fn far_damage_scale(world: &World, gun: Entity) -> Option<f32> {
    weapon_fields(world, gun).map(|f| f.far_damage_scale)
}

/// port: BaseProjectile.GetFarDistanceScale
#[crate::probe::hit]
pub fn far_distance_scale(world: &World, gun: Entity) -> Option<f32> {
    weapon_fields(world, gun).map(|f| f.far_distance_scale)
}

/// port: BaseProjectile.GetProjectileVelocityScale
#[crate::probe::hit]
pub fn projectile_velocity_scale(world: &World, gun: Entity) -> Option<f32> {
    weapon_fields(world, gun).map(|f| f.projectile_velocity_scale)
}

/// port: BaseProjectile.GetOverrideProjectileThickness — the projectile's `thickness`, 0 for none.
#[crate::probe::hit]
pub fn override_projectile_thickness(thickness: Option<f32>) -> f32 {
    thickness.unwrap_or(0.0)
}

/// port: BaseProjectile.StartReloadCooldown — `CalculateCooldownTime(next, cooldown, catchup:
/// false, unscaled)`; `startReloadTime = next - cooldown`.
#[crate::probe::hit]
pub fn start_reload_cooldown(world: &mut World, gun: Entity, cooldown: f32) {
    let owner = get_owner_player(world, gun);
    let desync = if owner.is_some() { desync_clamped(world, owner).unwrap_or(0.1) } else { 0.1 };
    let (now, delta) = (crate::sim::unscaled_time(world), world.get_resource::<SimTime>().map_or(0.0, SimTime::slack_delta));
    let mut s = world.get::<ReloadState>(gun).copied().unwrap_or_default();
    s.next_reload_time = calculate_cooldown_time(s.next_reload_time, cooldown, now, desync, delta);
    s.start_reload_time = s.next_reload_time - cooldown;
    world.entity_mut(gun).insert(s);
}

/// port: BaseProjectile.AssignInitiator — the owner player, else the parent entity.
#[crate::probe::hit]
pub fn assign_initiator(world: &World, gun: Entity) -> Option<Entity> {
    get_owner_player(world, gun).or_else(|| crate::entity::hierarchy_port::get_parent_entity(world, gun))
}

/// port: BaseProjectile.SetLightsOn — `HeldEntity.SetLightsOn`, then `UpdateAttachmentsState`.
#[crate::probe::hit]
pub fn set_lights_on(world: &mut World, gun: Entity, is_on: bool) {
    crate::npc::weapon::set_lights_on(world, gun, is_on);
}

/// port: BaseProjectile.OnReloadStarted — `UpdateShieldState(false)`.
#[crate::probe::hit]
pub fn on_reload_started(world: &mut World, gun: Entity) {
    crate::entity::holster::update_shield_state(world, gun, false);
}

/// port: BaseProjectile.CanUseNetworkCache — the owner's own connection never shares the cache.
// TODO(exact): `IsBeingSpectated` (spectators not modelled) is taken as false.
#[crate::probe::hit]
pub fn can_use_network_cache(world: &World, gun: Entity, sending_to: Option<ConnId>) -> bool {
    if get_owner_player(world, gun).is_none() {
        return true;
    }
    let Some(conn) = get_owner_connection(world, gun) else { return true };
    sending_to.is_none_or(|s| s != conn)
}

/// port: BaseProjectile.ForceSendMagazine — a spectator of the owner gets the magazine.
// TODO(exact): spectators are not modelled, so never.
#[crate::probe::hit]
pub fn force_send_magazine(_world: &World, _gun: Entity, _info: SaveInfo) -> bool {
    false
}
