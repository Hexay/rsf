//! BasePlayer's mount link, vehicle building block, belt force-wear and the tutorial craft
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

/// port: BasePlayer.IsBuildingBlockedByVehicle(Boolean,Single,Boolean)
#[crate::probe::hit]
pub fn is_building_blocked_by_vehicle(world: &World, player: Entity, _cached: bool) -> bool {
    super::bounds::world_bounds(world, player)
        .is_some_and(|o| crate::privilege::vehicle_privilege::is_building_blocked_by_vehicle(world, player, &o))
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
