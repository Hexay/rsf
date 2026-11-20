//! `InvisibleVendingMachine` state — `cachedShopKeeper`, `hasCurrentPlayerPurchasedSomething` —
//! and the shopkeeper events its overrides send (the overrides: `vending`, `vending_guard`).

use bevy_ecs::prelude::*;

use super::vending::Vending;
use crate::base::flags::RESERVED11;
use crate::deployable::ctx;

/// `cachedShopKeeper`'s net id, set by `SetAttachedNPC` (`entity::init_flags::attach_shopkeepers`)
/// or `Load`.
#[derive(Component, Debug, Clone, Copy)]
pub struct AttachedNpc(pub u64);

/// `hasCurrentPlayerPurchasedSomething`.
#[derive(Component, Debug, Clone, Copy)]
struct Purchased(bool);

/// `NPCShopKeeper.ShopkeeperEvent`.
#[derive(Debug, Clone, Copy)]
enum ShopkeeperEvent {
    SaleSuccess = 0,
    EndConvoBoughtNothing = 1,
    Talk = 2,
    EndConvoBoughtSomething = 3,
}

pub fn is_invisible(world: &World, vm: Entity) -> bool {
    world.get::<Vending>(vm).is_some_and(|v| v.m.invisible)
}

/// port: InvisibleVendingMachine.SetAttachedNPC — the ref, Reserved11 (local: a map spawn's
/// first snapshot carries it).
#[crate::probe::hit]
pub fn set_attached_npc(world: &mut World, vm: Entity, shopkeeper: Entity) {
    let id = ctx::net_id(world, shopkeeper);
    world.entity_mut(vm).insert(AttachedNpc(id));
    ctx::set_local(world, vm, RESERVED11, true);
}

/// `InvisibleVendingMachine.Load`'s `cachedShopKeeper.uid = npcVendingMachine.attachedNpc` (the
/// rest: `vending_load::load`).
pub fn load(world: &mut World, vm: Entity, attached_npc: Option<u64>) {
    if let Some(id) = attached_npc.filter(|_| is_invisible(world, vm)) {
        world.entity_mut(vm).insert(AttachedNpc(id));
    }
}

/// `cachedShopKeeper.Get`.
fn keeper(world: &World, vm: Entity) -> Option<Entity> {
    crate::farming::entity_of(world, world.get::<AttachedNpc>(vm)?.0)
}

pub fn purchased(world: &World, vm: Entity) -> bool {
    world.get::<Purchased>(vm).is_some_and(|p| p.0)
}

pub fn set_purchased(world: &mut World, vm: Entity, bought: bool) {
    world.entity_mut(vm).insert(Purchased(bought));
}

/// port: InvisibleVendingMachine.NotifyShopkeeper
#[crate::probe::hit]
fn notify_shopkeeper(world: &mut World, vm: Entity, event: ShopkeeperEvent) {
    if let Some(k) = keeper(world, vm) {
        crate::npc::shopkeeper::notify_event(world, k, event as i32);
    }
}

/// port: InvisibleVendingMachine.KeeperLookAt — the keeper turns to `pos` (flat).
#[crate::probe::hit]
fn keeper_look_at(world: &mut World, vm: Entity, pos: rsf_physics::Vec3) {
    if let Some(k) = keeper(world, vm) {
        let at = crate::entity::bounds::world_frame(world, k).0;
        let dir = crate::math::unity::normalized_v(rsf_physics::v3(pos.x - at.x, 0.0, pos.z - at.z));
        crate::npc::shopkeeper::set_aim_direction(world, k, dir);
    }
}

/// `PlayerOpenLoot`'s prelude: the keeper looks at the player, the Talk event, nothing purchased
/// yet. TODO `NPCShopKeeper.Greeting` (the wave and its aim) is unported.
pub fn on_open(world: &mut World, vm: Entity, player: Entity) {
    let pos = crate::entity::bounds::world_frame(world, player).0;
    keeper_look_at(world, vm, pos);
    notify_shopkeeper(world, vm, ShopkeeperEvent::Talk);
    world.entity_mut(vm).insert(Purchased(false));
}

/// `PlayerStoppedLooting`'s tail: the end-of-talk event.
pub fn on_stopped_looting(world: &mut World, vm: Entity) {
    let bought = world.get::<Purchased>(vm).is_some_and(|p| p.0);
    let event = if bought { ShopkeeperEvent::EndConvoBoughtSomething } else { ShopkeeperEvent::EndConvoBoughtNothing };
    notify_shopkeeper(world, vm, event);
}

/// `CompletePendingOrder`'s prelude: purchased, the SaleSuccess event. TODO `buyEffect`, the
/// keeper's "victory" gesture and aim (gestures unported: `notify::gesture`).
pub fn on_sale(world: &mut World, vm: Entity) {
    world.entity_mut(vm).insert(Purchased(true));
    notify_shopkeeper(world, vm, ShopkeeperEvent::SaleSuccess);
}

/// port: InvisibleVendingMachine.CanBeLooted — `false` without a keeper (`PlayerLoot.Check`
/// ends the session); `true` for anything else.
#[crate::probe::hit]
pub fn can_be_looted(world: &World, vm: Entity) -> bool {
    !is_invisible(world, vm) || keeper(world, vm).is_some()
}
