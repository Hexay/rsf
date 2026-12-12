//! BasePlayer's mount link, vehicle/entity building blocks, belt force-wear and the tutorial craft
//! gate (breadth pass, unwired).

use bevy_ecs::prelude::*;

use crate::vehicle::Mounted;

/// port: BasePlayer.SetMounted — the `mounted` link, then a forced collider refresh.
#[crate::probe::hit]
pub fn set_mounted(world: &mut World, player: Entity, mount: Option<Mounted>) {
    match mount {
        Some(m) => world.entity_mut(player).insert(m),
        None => world.entity_mut(player).remove::<Mounted>(),
    };
    super::colliders::refresh_player_collider(world, player);
    // PlayerStates.IsMounted/Mountables are ours' frame loop (schedule): nothing to mirror here.
}

/// port: BasePlayer.HandleMountedOnLoad — a saved mount re-seats the player; a sleeper the seat
/// won't keep is dismounted; a mount gone clears the link.
#[crate::probe::hit]
pub fn handle_mounted_on_load(world: &mut World, player: Entity) {
    let Some(m) = world.get::<Mounted>(player).copied() else { return };
    if world.get_entity(m.seat).is_err() {
        set_mounted(world, player, None);
        return;
    }
    // TODO(exact): needs BaseMountable.MountPlayer at the loaded seat's anchor and
    // BasePlayer.AllowSleeperMounting (then BaseMountable.DismountPlayer when it refuses).
}

/// port: BasePlayer.IsBuildingBlockedByVehicle(Boolean,Single,Boolean)
#[crate::probe::hit]
pub fn is_building_blocked_by_vehicle(_world: &World, _player: Entity, _cached: bool) -> bool {
    // TODO(exact): needs BoatBuildingStation.GetForPlayer / BaseVehicle.GetChildPrivilege
    // (VehiclePrivilege) and the cachedVehicleBuildingPrivilege* cache; none exist: never blocked.
    false
}

/// port: BasePlayer.IsBuildingBlockedByEntity(Boolean,Single,Boolean)
#[crate::probe::hit]
pub fn is_building_blocked_by_entity(_world: &World, _player: Entity, _cached: bool) -> bool {
    // TODO(exact): needs BaseEntity.GetEntityBuildingPrivilege (EntityPrivilege) within 3 m of the
    // bounds and the cachedEntityBuildingPrivilege* cache; none exist: never blocked.
    false
}

/// port: PlayerInventory.OnBeltItemAddedOrRemoved — an added force-wear item moves to the wear
/// container (unlocked for the move).
#[crate::probe::hit]
pub fn on_belt_item_added_or_removed(_world: &mut World, _player: Entity, added: bool) {
    if !added {
        return;
    }
    // TODO(exact): needs ItemModForceWearFromBelt (IfPlayerRestrained) and Item.MoveToContainer(wear).
}

/// port: BasePlayer.IsCraftingTutorialBlocked — outside the tutorial nothing is; inside, by
/// `tutorialAllowance`. Returns (blocked, forceUnlock).
#[crate::probe::hit]
pub fn is_crafting_tutorial_blocked(world: &World, player: Entity) -> (bool, bool) {
    if !super::player_flags::is_in_tutorial(world, player) {
        return (false, false);
    }
    // TODO(exact): needs ItemDefinition.tutorialAllowance, CurrentTutorialAllowance and Blueprint.defaultBlueprint.
    (true, false)
}
