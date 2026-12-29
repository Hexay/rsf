//! Who may move items in and out of a vending machine: its `purchasingPlayers` (customer panels
//! open), `CanAcceptItem` (the inventory's `canAcceptItem`) and `ICanMoveFrom.CanMoveFrom`.

use bevy_ecs::prelude::*;

use super::vending::{Vending, can_player_admin, clear_pending_order, update_empty_flag};
use crate::deployable::ctx;
use crate::deployable::rentable::machine;

/// `VendingMachine.purchasingPlayers`.
#[derive(Component, Debug, Default)]
pub struct Purchasing(pub Vec<Entity>);

/// `VendingMachine.NotAdministratingError`.
const NOT_ADMINISTRATING: (&str, &str) = ("error.notadministrating", "Cannot move item: Not administrating!");

/// VendingMachine.PlayerOpenLoot's `purchasingPlayers.Add` for the customer panel.
pub fn add_purchasing(world: &mut World, vm: Entity, player: Entity) {
    let Ok(mut e) = world.get_entity_mut(vm) else { return };
    match e.get_mut::<Purchasing>() {
        Some(mut p) if !p.0.contains(&player) => p.0.push(player),
        Some(_) => {}
        None => _ = e.insert(Purchasing(vec![player])),
    }
}

fn purchasing(world: &World, vm: Entity, player: Entity) -> bool {
    world.get::<Purchasing>(vm).is_some_and(|p| p.0.contains(&player))
}

/// `PlayerStoppedLooting`'s virtual dispatch, after the base close. No-op on anything but a
/// vending machine.
pub fn stopped_looting(world: &mut World, vm: Entity, player: Entity) {
    if super::vending_invisible::is_invisible(world, vm) {
        invisible_player_stopped_looting(world, vm, player);
    } else {
        player_stopped_looting(world, vm, player);
    }
}

/// port: InvisibleVendingMachine.PlayerStoppedLooting — VendingMachine's, then `on_stopped_looting`.
#[crate::probe::hit]
fn invisible_player_stopped_looting(world: &mut World, vm: Entity, player: Entity) {
    player_stopped_looting(world, vm, player);
    super::vending_invisible::on_stopped_looting(world, vm);
}

/// port: VendingMachine.PlayerStoppedLooting — the base close (ContainerIOEntity's: Open off;
/// `loot::panel::clear` has done it already), `UpdateEmptyFlag`, the player's pending order
/// cleared, out of `purchasingPlayers`. No-op on anything else.
#[crate::probe::hit]
fn player_stopped_looting(world: &mut World, vm: Entity, player: Entity) {
    let Some(pending) = world.get::<Vending>(vm).map(|v| v.m.pending.player) else { return };
    crate::loot::panel::set_open(world, vm, false);
    update_empty_flag(world, vm);
    if pending.is_some_and(|p| p == ctx::net_id(world, player)) {
        clear_pending_order(world, vm);
    }
    if let Some(mut p) = world.get_mut::<Purchasing>(vm) {
        p.0.retain(|&e| e != player);
    }
}

/// port: VendingMachine.CanAcceptItem for an item `owner` moves in from their inventory (parent
/// set, not in the machine). `transactionActive`/`industrialItemIncoming` never hold here:
/// transactions and industrial moves don't take this path. `true` for anything that isn't a
/// vending machine.
#[crate::probe::hit]
pub fn can_accept_item(world: &mut World, vm: Entity, owner: Entity) -> bool {
    world.get::<Vending>(vm).is_none() || !purchasing(world, vm, owner) && can_player_admin(world, vm, owner)
}

/// port: PlayerInventory.CanMoveItemsFrom → VendingMachine.CanMoveFrom — only an admin takes
/// items out (toast otherwise); `true` for anything that isn't a vending machine. TODO other
/// `ICanMoveFrom` types.
#[crate::probe::hit]
pub fn can_move_from(world: &mut World, src: Entity, player: Entity) -> bool {
    if world.get::<Vending>(src).is_none()
        || machine::is_shop_machine(world, src) && machine::can_move_from(world, src, player)
        || can_player_admin(world, src, player)
    {
        return true;
    }
    crate::building::errors::show_toast_overlay(world, player, NOT_ADMINISTRATING, true, &[]);
    false
}
