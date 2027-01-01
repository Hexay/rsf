//! `BaseMountable` lists, eye overrides and per-mount hooks (BaseMountable.cs:209, 301-390,
//! 654, 693-722, 860-873, 1101-1110, 1286-1316). Breadth pass: unwired.

use bevy_ecs::prelude::*;
use rsf_physics::{Quat, Vec3 as PVec3};

use super::mount::{Mounted, mounted_on};
use super::prefab;
use crate::entity::Networkable;
use crate::entity::bounds::world_frame;
use crate::truth::Prefabs;

/// `BaseMountable.AllMountables` (mobile seats, `FixedUpdateCycle`) and `BaseMountable.Mounted`
/// (`TryAdd`: seats with a rider), each in insertion order.
#[derive(Resource, Debug, Default)]
pub struct MountableLists {
    pub all: Vec<Entity>,
    pub mounted: Vec<Entity>,
}

fn lists(world: &mut World) -> Mut<'_, MountableLists> {
    world.get_resource_or_insert_with(MountableLists::default)
}

/// port: BaseMountable.ConvertVector — each component wrapped once into [-180, 180].
#[crate::probe::hit]
pub fn convert_vector(mut v: PVec3) -> PVec3 {
    for c in [&mut v.x, &mut v.y, &mut v.z] {
        if *c > 180.0 {
            *c -= 360.0;
        } else if *c < -180.0 {
            *c += 360.0;
        }
    }
    v
}

/// port: BaseMountable.ShouldRepositionPerFrame — not `Parent`, and not `ParentAIOnly` with a
/// HumanNPC on it (`truth::vehicle::VehicleFields::mount_parent`).
#[crate::probe::hit]
pub fn should_reposition_per_frame(world: &World, seat: Entity) -> bool {
    match prefab(world, seat).and_then(|i| i.fields.vehicle.as_ref()).and_then(|v| v.mount_parent) {
        None => true,
        Some(false) => false,
        Some(true) => !mounted_on(world, seat).is_some_and(|p| prefab(world, p).is_some_and(|i| i.is("HumanNPC"))),
    }
}

fn mount_parts(world: &World, seat: Entity) -> Option<&crate::truth::vehicle_parts::MountParts> {
    world.resource::<Prefabs>().get(world.get::<Networkable>(seat)?.prefab_id)?.components.mount.as_ref()
}

/// port: BaseMountable.GetEyeOverride — `eyePositionOverride`'s world pose, else the seat's.
#[crate::probe::hit]
pub fn get_eye_override(world: &World, seat: Entity) -> (PVec3, Quat) {
    let (pos, rot) = world_frame(world, seat);
    mount_parts(world, seat).and_then(|m| m.eye).map_or((pos, rot), |(p, q)| (pos + rot.rotate(p), rot.mul_native(q)))
}

/// port: BaseMountable.EyeCenterForPlayer — zero unless `player` rides `seat`; else
/// `eyeCenterOverride`'s position (`None`: the prefab has none, where vanilla throws).
#[crate::probe::hit]
pub fn eye_center_for_player(world: &World, seat: Entity, player: Entity, _look_rot: Quat) -> Option<PVec3> {
    if world.get::<Mounted>(player).is_none_or(|m| m.seat != seat) {
        return Some(PVec3::ZERO);
    }
    let (p, _) = mount_parts(world, seat)?.eye_center?;
    let (pos, rot) = world_frame(world, seat);
    Some(pos + rot.rotate(p))
}

/// port: BaseMountable.get_BypassClothingMountBlocks — Parachute, ParachuteSeat, BaseRagdoll.
#[crate::probe::hit]
pub fn bypass_clothing_mount_blocks(world: &World, seat: Entity) -> bool {
    prefab(world, seat).is_some_and(|i| i.is("Parachute") || i.is("ParachuteSeat") || i.is("BaseRagdoll"))
}

/// port: BaseMountable.ClothingBlocksMounting — any worn item whose `ItemModWearable` has
/// `preventsMounting`.
#[crate::probe::hit]
pub fn clothing_blocks_mounting(world: &World, seat: Entity, player: Entity) -> bool {
    if bypass_clothing_mount_blocks(world, seat) {
        return false;
    }
    let Some(inv) = world.get::<crate::entity::inventory::PlayerInventory>(player) else { return false };
    let items = world.resource::<crate::truth::ItemDefinitions>();
    let prevents_mounting = |itemid: i32| items.get(itemid).and_then(|d| d.wear.as_ref()).is_some_and(|w| w.prevents_mounting);
    inv.containers.0[crate::item::moves::WEAR].items.iter().any(|i| prevents_mounting(i.itemid))
}

/// port: BaseMountable.OnPlayerMounted — into `Mounted` while ridden, then `UpdateMountFlags`.
#[crate::probe::hit]
pub fn on_player_mounted(world: &mut World, seat: Entity) {
    if mounted_on(world, seat).is_some() {
        let mut l = lists(world);
        if !l.mounted.contains(&seat) {
            l.mounted.push(seat);
        }
    }
    super::mount::update_mount_flags(world, seat);
}

/// port: BaseMountable.OnPlayerDismounted — out of `Mounted`, then `UpdateMountFlags`.
#[crate::probe::hit]
pub fn on_player_dismounted(world: &mut World, seat: Entity, _player: Entity) {
    lists(world).mounted.retain(|&s| s != seat);
    super::mount::update_mount_flags(world, seat);
}

/// port: BaseMountable.ServerInit — a mobile seat joins `AllMountables`, unless it is a
/// `BaseVehicleMountPoint` that doesn't need the vehicle's fixed update. TODO(exact): truth
/// lacks `isMobile` and `RequiresVehicleFixedUpdateOnSeat`: the caller passes them.
#[crate::probe::hit]
pub fn server_init(world: &mut World, seat: Entity, is_mobile: bool, mount_point_skips_fixed_update: bool) {
    let mount_point = prefab(world, seat).is_some_and(|i| i.is("BaseVehicleMountPoint"));
    if is_mobile && !(mount_point && mount_point_skips_fixed_update) {
        lists(world).all.push(seat);
    }
}

/// port: BaseMountable.DoServerDestroy — riders off, out of `AllMountables`.
#[crate::probe::hit]
pub fn do_server_destroy(world: &mut World, seat: Entity) {
    if crate::deployable::ctx::is(world, seat, "PlayerBoat") {
        super::player_boat_damage::dismount_all_players(world, seat);
    } else {
        super::dismount::dismount_all_players(world, seat);
    }
    lists(world).all.retain(|&s| s != seat);
}

/// port: BaseMountable.DisableTransferProtection — BaseEntity's, then the rider's when protected.
/// TODO(exact): `BasePlayer.DisableTransferProtection` (fix-port-player); the base one here.
#[crate::probe::hit]
pub fn disable_transfer_protection(world: &mut World, seat: Entity) {
    crate::entity::transfer_port::disable_transfer_protection(world, seat);
    if let Some(p) = mounted_on(world, seat)
        && crate::entity::flags_port::is_transfer_protected(world, p)
    {
        crate::entity::transfer_port::disable_transfer_protection(world, p);
    }
}

/// port: BaseMountable.IsMounted — `AnyMounted()`: the seat's `Busy` (a vehicle's own override:
/// `base_vehicle::any_mounted`).
#[crate::probe::hit]
pub fn is_mounted(world: &World, seat: Entity) -> bool {
    if prefab(world, seat).is_some_and(|i| i.is("BaseVehicle")) {
        return super::base_vehicle::any_mounted(world, seat);
    }
    crate::entity::flags_port::is_busy(world, seat)
}

/// port: BaseMountable.CanHoldItems — `canWieldItems`.
#[crate::probe::hit]
pub fn can_hold_items(world: &World, seat: Entity) -> bool {
    prefab(world, seat).and_then(|i| i.fields.vehicle.as_ref()).is_some_and(|v| v.can_wield_items)
}

/// port: BaseMountable.get_ProtectsFromAnimals — the outermost mountable's `protectsFromAnimals`.
#[crate::probe::hit]
pub fn protects_from_animals(world: &World, seat: Entity) -> bool {
    match super::parent_of(world, seat).filter(|&p| super::mount::is_mountable(world, p)) {
        Some(parent) => protects_from_animals(world, parent),
        None => prefab(world, seat).and_then(|i| i.fields.vehicle.as_ref()).is_none_or(|v| v.protects_from_animals),
    }
}

/// `BaseMountable.allowedGestures == UpperBody` (else `None`).
pub fn allows_upper_body_gestures(world: &World, seat: Entity) -> bool {
    prefab(world, seat).and_then(|i| i.fields.vehicle.as_ref()).is_some_and(|v| v.upper_body_gestures)
}

crate::probe::inventory::submit! {
    crate::watch::Field {
        path: "canWieldItems",
        read: |w, e| prefab(w, e)?.fields.vehicle.as_ref().map(|v| crate::probe::V::Bool(v.can_wield_items)),
        set: None,
    }
}

/// `DismountCheckSkipVehicles` (virtual): PlayerBoat's override, else BaseMountable's.
pub fn dismount_skips_vehicles(world: &World, seat: Entity) -> bool {
    if prefab(world, seat).is_some_and(|i| i.is("PlayerBoat")) {
        return player_boat_dismount_check_skip_vehicles();
    }
    dismount_check_skip_vehicles(world, seat)
}

/// port: BaseMountable.DismountCheckSkipVehicles — true on BaseMountable.
#[crate::probe::hit]
pub fn dismount_check_skip_vehicles(_world: &World, _seat: Entity) -> bool {
    true
}

/// port: PlayerBoat.DismountCheckSkipVehicles
#[crate::probe::hit]
pub fn player_boat_dismount_check_skip_vehicles() -> bool {
    false
}

/// `IgnoreChildEntitiesForDismountClipChecks` (virtual): PlayerBoat's override, else BaseMountable's.
pub fn dismount_ignores_children(world: &World, seat: Entity) -> bool {
    if prefab(world, seat).is_some_and(|i| i.is("PlayerBoat")) {
        return player_boat_ignore_child_entities_for_dismount_clip_checks();
    }
    ignore_child_entities_for_dismount_clip_checks(world, seat)
}

/// port: BaseMountable.IgnoreChildEntitiesForDismountClipChecks — false on BaseMountable.
#[crate::probe::hit]
pub fn ignore_child_entities_for_dismount_clip_checks(_world: &World, _seat: Entity) -> bool {
    false
}

/// port: PlayerBoat.IgnoreChildEntitiesForDismountClipChecks
#[crate::probe::hit]
pub fn player_boat_ignore_child_entities_for_dismount_clip_checks() -> bool {
    true
}

/// port: BaseMountable.get_PositionTickRate
#[crate::probe::hit]
pub fn position_tick_rate() -> f32 {
    0.05
}

/// port: BaseMountable.AllowPlayerInstigatedDismount — true on BaseMountable. TODO(exact): overrides.
#[crate::probe::hit]
pub fn allow_player_instigated_dismount(_world: &World, _seat: Entity, _player: Entity) -> bool {
    true
}

/// port: BaseMountable.DirectlyMountable — and its overrides, by class.
#[crate::probe::hit]
pub fn directly_mountable(world: &World, seat: Entity) -> bool {
    use crate::deployable::ctx::is;
    if is(world, seat, "SteeringWheel") {
        true
    } else if is(world, seat, "BaseVehicleMountPoint") || is(world, seat, "BaseRagdoll") {
        false
    } else {
        !is(world, seat, "BaseVehicle") || super::base_vehicle::is_vehicle_root(world, seat)
    }
}

/// port: BaseMountable.GetDistanceFromMountAnchor
#[crate::probe::hit]
pub fn get_distance_from_mount_anchor(world: &World, seat: Entity, player: Entity) -> f32 {
    crate::math::unity::distance_v(world_frame(world, player).0, super::mount::anchor_position(world, seat))
}

/// port: BaseMountable.OnDied — riders off. TODO(exact): then `BaseCombatEntity.OnDied` (the caller's).
#[crate::probe::hit]
pub fn on_died(world: &mut World, seat: Entity) {
    super::dismount::dismount_all_players(world, seat);
}

/// port: BaseMountable.PostVehicleFixedUpdate — empty on BaseMountable.
#[crate::probe::hit]
pub fn post_vehicle_fixed_update(_world: &mut World, _seat: Entity) {}

/// `BaseMountable.syncsMountedPlayers`.
#[derive(Component, Debug, Clone, Copy, Default)]
pub struct SyncsMountedPlayers(pub bool);

/// port: BaseMountable.EnableMountedPlayerSync
#[crate::probe::hit]
pub fn enable_mounted_player_sync(world: &mut World, seat: Entity) {
    world.entity_mut(seat).insert(SyncsMountedPlayers(true));
}

/// port: BaseMountable.DisableMountedPlayerSync
#[crate::probe::hit]
pub fn disable_mounted_player_sync(world: &mut World, seat: Entity) {
    world.entity_mut(seat).insert(SyncsMountedPlayers(false));
}
