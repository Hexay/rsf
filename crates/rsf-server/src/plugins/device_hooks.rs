//! Oxide hooks on devices and a player's body: turrets, card readers, elevators, quarries, fall
//! damage, corpses (docs/server/PLUGINS-HOOKS.md). As `hooks`: each starts with its `subscribed`
//! bit; `true` = a plugin returned non-null (the vanilla method returns). Slots:
//! dotnet/RsfHost/DeviceHooks.cs.

use bevy_ecs::prelude::*;
use rsf_plugins::{Args, Hook, subscribed};

use super::hooks::call;

/// `hook(e, other)`: OnTurretDeauthorize / OnTurretClearList / OnTurretModeToggle(turret, player)
/// (AutoTurret.RemoveSelfAuthorize / ClearList / SERVER_Peacekeeper / SERVER_AttackAll, their
/// checks passed), OnQuarryToggle(quarry, player) (EngineSwitch.StartEngine / StopEngine, the
/// parent a quarry), OnPlayerCorpseSpawned(player, corpse) (end of BasePlayer.CreateCorpse).
pub fn pair(world: &mut World, hook: Hook, e: Entity, other: Entity) -> bool {
    subscribed(hook) && call(world, hook, e, Some(other), Args::default())
}

/// OnCardSwipe(reader, keycard, player) — CardReader.ServerCardSwiped once the card's item is the
/// player's, before the access check.
pub fn card_swipe(world: &mut World, reader: Entity, card: Entity, player: Entity) -> bool {
    if !subscribed(Hook::OnCardSwipe) {
        return false;
    }
    let third = super::view::info(world, player);
    call(world, Hook::OnCardSwipe, reader, Some(card), Args { third, ..Args::default() })
}

/// OnElevatorMove(elevator, targetFloor) — Elevator.RequestMoveLiftTo once `timeToTravel` is 0,
/// before its checks.
pub fn elevator_move(world: &mut World, e: Entity, floor: i32) -> bool {
    subscribed(Hook::OnElevatorMove) && call(world, Hook::OnElevatorMove, e, None, Args { ints: [floor, 0, 0], ..Args::default() })
}

/// OnElevatorButtonPress(lift, player, target, relative) — ElevatorLift.Server_RaiseLowerFloor
/// after its two reads.
pub fn elevator_button(world: &mut World, lift: Entity, player: Entity, target: i32, relative: bool) -> bool {
    subscribed(Hook::OnElevatorButtonPress)
        && call(world, Hook::OnElevatorButtonPress, lift, Some(player), Args { ints: [target, i32::from(relative), 0], ..Args::default() })
}

/// OnInputUpdate(entity, inputAmount, inputSlot) — top of IOEntity.UpdateFromInput (overrides that
/// skip base never fire it); from the graph (`io::plugin_hooks`).
pub fn input_update(world: &mut World, e: Entity, amount: i32, slot: i32) -> bool {
    subscribed(Hook::OnInputUpdate) && call(world, Hook::OnInputUpdate, e, None, Args { ints: [amount, slot, 0], ..Args::default() })
}

/// OnTurretToggle(turret) — AutoTurret.SetIsOnline once `online != IsOn()`; from the graph.
pub fn turret_toggle(world: &mut World, e: Entity) -> bool {
    subscribed(Hook::OnTurretToggle) && call(world, Hook::OnTurretToggle, e, None, Args::default())
}

/// OnPlayerLand(player, fraction) — BasePlayer.ApplyFallDamageFromVelocity once the
/// `InverseLerp(-15, -100, velocity)` fraction is non-zero.
pub fn player_land(world: &mut World, player: Entity, fraction: f32) -> bool {
    subscribed(Hook::OnPlayerLand) && call(world, Hook::OnPlayerLand, player, None, Args { position: [fraction, 0.0, 0.0], ..Args::default() })
}
