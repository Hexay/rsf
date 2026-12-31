//! `InvisibleVendingMachine` state — `cachedShopKeeper`, `hasCurrentPlayerPurchasedSomething` —
//! and the shopkeeper events its overrides send (the overrides: `vending`, `vending_guard`).

use bevy_ecs::prelude::*;
use rsf_proto::generated::protobuf::Entity as ProtoEntity;

use super::vending::Vending;
use crate::base::flags::RESERVED11;
use crate::deployable::ctx;
use crate::deployable::small::npc_vending_port::invisible_save;
use crate::entity::save::SaveInfo;
use crate::notify::gesture;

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

pub const CHECK_SELL_ORDER_REFRESH: &str = "InvisibleVendingMachine.CheckSellOrderRefresh";
/// `InvokeRepeating(CheckSellOrderRefresh, 30f, 30f)`
pub const REFRESH_CHECK: f32 = 30.0;

/// `nextOrderRefresh = Server.waterWellNpcSalesRefreshFrequency * 60f * 60f`, as the time it runs out.
pub fn next_order_refresh(world: &World) -> f32 {
    let hours = crate::conn::convars::float(world, "server.waterwellnpcsalesrefreshfrequency", 1.0);
    crate::determinism::start::time(world) + hours * 60.0 * 60.0
}

/// port: InvisibleVendingMachine.CheckSellOrderRefresh — a `canRefreshOrders` machine draws its orders again.
#[crate::probe::hit]
pub fn check_sell_order_refresh(world: &mut World, vm: Entity) {
    ctx::rearm(world, vm, super::timer(super::Timer::CheckSellOrderRefresh), REFRESH_CHECK);
    let now = crate::determinism::start::time(world);
    if world.get::<Vending>(vm).is_none_or(|v| v.next_order_refresh - now >= 0.0) {
        return;
    }
    let next = next_order_refresh(world);
    if let Some(mut v) = world.get_mut::<Vending>(vm) {
        v.next_order_refresh = next;
    }
    super::vending_load::run_npc(world, vm, "InstallFromVendingOrders");
}

/// port: InvisibleVendingMachine.SetAttachedNPC — the ref, Reserved11 (local: a map spawn's
/// first snapshot carries it).
#[crate::probe::hit]
pub fn set_attached_npc(world: &mut World, vm: Entity, shopkeeper: Entity) {
    let id = ctx::net_id(world, shopkeeper);
    world.entity_mut(vm).insert(AttachedNpc(id));
    ctx::set_local(world, vm, RESERVED11, true);
}

/// port: InvisibleVendingMachine.GetMachineAtPosition — the first of `allMachines` (spawn order: by id) in reach.
#[crate::probe::hit]
pub fn get_machine_at_position(world: &mut World, tolerance: f32, position: rsf_physics::Vec3) -> Option<Entity> {
    let mut all: Vec<_> = world.query::<(&crate::entity::Networkable, Entity)>().iter(world).map(|(n, e)| (n.id.0, e)).collect();
    all.retain(|&(_, e)| ctx::is(world, e, "InvisibleVendingMachine"));
    all.sort_unstable_by_key(|m| m.0);
    all.into_iter().map(|m| m.1).find(|&m| crate::entity::bounds::distance(world, m, position) < tolerance)
}

/// `InvisibleVendingMachine.Load`'s `cachedShopKeeper.uid = npcVendingMachine.attachedNpc` (the
/// rest: `vending_load::load`).
pub fn load(world: &mut World, vm: Entity, attached_npc: Option<u64>) {
    if let Some(id) = attached_npc.filter(|_| is_invisible(world, vm)) {
        world.entity_mut(vm).insert(AttachedNpc(id));
    }
}

/// port: InvisibleVendingMachine.Save — `npcVendingMachine`; after `persist::clocks::advance`, which moves a record's.
#[crate::probe::hit]
pub fn save(world: &World, vm: Entity, info: SaveInfo, msg: &mut ProtoEntity) {
    let Some(v) = world.get::<Vending>(vm).filter(|v| v.m.invisible) else { return };
    let attached = world.get::<AttachedNpc>(vm).map_or(0, |n| n.0);
    msg.npc_vending_machine = Some(Box::new(invisible_save(attached, v.next_order_refresh, info.game_time(world))));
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
        aim_at(world, k, pos);
    }
}

/// `SetAimDirection(Direction2D(pos, keeper))`.
fn aim_at(world: &mut World, k: Entity, pos: rsf_physics::Vec3) {
    let at = crate::entity::bounds::world_frame(world, k).0;
    let dir = crate::math::unity::normalized_v(rsf_physics::v3(pos.x - at.x, 0.0, pos.z - at.z));
    crate::npc::shopkeeper::set_aim_direction(world, k, dir);
}

/// `PlayerOpenLoot`'s prelude: the keeper looks at the player, the Talk event, nothing purchased
/// yet.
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

/// `CompletePendingOrder`'s prelude: `buyEffect`, the keeper's "victory" gesture and aim at the buyer, purchased,
/// the SaleSuccess event.
pub fn on_sale(world: &mut World, vm: Entity) {
    if let Some(fx) = ctx::prefab(world, vm).and_then(|p| p.io.as_ref()?.get("buyEffect")?.as_str().map(str::to_owned)) {
        let at = crate::entity::bounds::world_frame(world, vm).0;
        crate::combat::effects::run_at(world, &fx, at, rsf_physics::Vec3::UP, 0);
    }
    if let Some(k) = keeper(world, vm) {
        gesture::start_by_name(world, k, "victory", gesture::Source::ServerAction, false);
        let buyer = world.get::<Vending>(vm).and_then(|v| v.m.pending.player);
        if let Some(p) = buyer.and_then(|b| crate::farming::entity_of(world, b)) {
            let pos = crate::entity::bounds::world_frame(world, p).0;
            aim_at(world, k, pos);
        }
    }
    world.entity_mut(vm).insert(Purchased(true));
    notify_shopkeeper(world, vm, ShopkeeperEvent::SaleSuccess);
}

/// port: InvisibleVendingMachine.CanBeLooted — `false` without a keeper (`PlayerLoot.Check`
/// ends the session); `true` for anything else.
#[crate::probe::hit]
pub fn can_be_looted(world: &World, vm: Entity) -> bool {
    !is_invisible(world, vm) || keeper(world, vm).is_some()
}
