//! `VendingMachine` customers: opening the shop, buying (the pending order, `DoTransaction` on
//! `rsf_deploy::vending`), rotating. Life and saves: `vending_load` / `vending_save`; admin RPCs:
//! `vending_admin`; the engine side: `vending_env`.

use bevy_ecs::prelude::*;
use rsf_deploy::vending::{self as vend, Machine};
use rsf_plugins::Hook;
use rsf_proto::Message;

use crate::base::flags::{OPEN, RESERVED1, RESERVED10};
use crate::deployable::ctx::{self, Args, ReadOr, Rpc};
use crate::deployable::rentable::machine;
use crate::entity::Transform;
use crate::entity::rpc_server::RpcError;
use crate::loot::LootInventory;
use crate::loot::panel;
use crate::math::Vec3;

use super::vending_env::with_machine;
use super::vending_invisible as invisible;
use super::vending_save::container;
use super::timer;

/// `VendingMachine.customerPanel`.
pub const CUSTOMER_PANEL: &str = "vendingmachine.customer";

/// A vending machine's model (`rsf_deploy::vending`), `nameLastEditedBy` and
/// `NPCVendingMachine.lastHourCheck` (`Time.time`).
#[derive(Component, Debug, Clone)]
pub struct Vending {
    pub m: Machine,
    pub name_last_edited_by: u64,
    pub last_hour_check: f32,
    /// `InvisibleVendingMachine.nextOrderRefresh`'s target `Time.time`
    pub next_order_refresh: f32,
}

/// port: VendingMachine.PlayerBehind — the player's feet behind the machine's back (dot ≤ −0.7).
#[crate::probe::hit]
fn player_behind(world: &World, vm: Entity, player: Entity) -> bool {
    let (Some(m), Some(p)) = (world.get::<Transform>(vm), world.get::<Transform>(player)) else {
        return false;
    };
    let forward = Vec3::forward_from_euler(m.rotation);
    let d = Vec3::new(p.position.x - m.position.x, p.position.y - m.position.y, p.position.z - m.position.z);
    let len = (d.x * d.x + d.y * d.y + d.z * d.z).sqrt();
    if len < 1e-5 {
        return false;
    }
    (forward.x * d.x + forward.y * d.y + forward.z * d.z) / len <= -0.7
}

/// `CanPlayerAdmin`'s virtual dispatch: a rented shop's machine has its own.
pub fn can_player_admin(world: &mut World, vm: Entity, player: Entity) -> bool {
    if machine::is_shop_machine(world, vm) {
        machine::can_player_admin(world, vm, player)
    } else {
        vending_can_player_admin(world, vm, player)
    }
}

/// port: VendingMachine.CanPlayerAdmin — behind the machine (`OccupiedCheck` passes: vending
/// machines are not `onlyOneUser`); NPC machines never.
#[crate::probe::hit]
fn vending_can_player_admin(world: &mut World, vm: Entity, player: Entity) -> bool {
    if let Some(answer) = crate::plugins::interact_hooks::answer(world, Hook::CanAdministerVending, player, vm) {
        return answer;
    }
    world.get::<Vending>(vm).is_some_and(|v| v.m.npc.is_none()) && player_behind(world, vm, player)
}

/// port: VendingMachine.SendSellOrders — `CLIENT_ReceiveSellOrders(sellOrders)` to the player.
#[crate::probe::hit]
pub fn send_sell_orders(world: &mut World, vm: Entity, player: Entity) {
    let Some(v) = world.get::<Vending>(vm) else { return };
    let bytes = container(v).to_bytes().unwrap_or_default();
    ctx::rpc_player(world, vm, player, "CLIENT_ReceiveSellOrders", Args(bytes));
}

/// port: VendingMachine.ClearPendingOrder
#[crate::probe::hit]
pub fn clear_pending_order(world: &mut World, vm: Entity) {
    with_machine(world, vm, vend::clear_pending_order);
}

/// port: VendingMachine.BuyItemRentableShop — only under a `RentableShop` parent.
#[crate::probe::hit]
pub fn buy_item_rentable_shop(world: &mut World, rpc: &Rpc) -> Result<(), RpcError> {
    let parent = crate::children::parent_of(world, rpc.target);
    if parent.is_some_and(|p| ctx::is(world, p, "RentableShop")) {
        return buy_item(world, rpc);
    }
    Ok(())
}

/// port: VendingMachine.BuyItem — the n-th order the era allows (every order: `Server.Era`
/// None), then `SetPendingOrder` and `CompletePendingOrder` after `GetBuyDuration`. An index past
/// the orders throws in `SetPendingOrder` after its `ClearPendingOrder`: the cancel sounds go
/// out, then the kick.
#[crate::probe::hit]
pub fn buy_item(world: &mut World, rpc: &Rpc) -> Result<(), RpcError> {
    let vm = rpc.target;
    let mut r = rpc.read();
    let index = r.i32().or_kick(rpc)?;
    let count = r.i32().or_kick(rpc)?;
    if ctx::has(world, vm, RESERVED10) {
        ctx::toast(world, rpc.player, 1, "vendingmachine.wait", "Please wait...");
        return Ok(());
    }
    if crate::plugins::interact_hooks::buy_vending_item(world, vm, rpc.player, index, count) {
        return Ok(());
    }
    let buyer = ctx::net_id(world, rpc.player);
    let set = with_machine(world, vm, |env, m| vend::set_pending_order(env, m, buyer, index, count).then(|| vend::buy_duration(m)));
    let Some(Some(delay)) = set else { return Err(rpc.err()) };
    ctx::invoke(world, vm, timer(super::order_timer(world, vm)), delay);
    Ok(())
}

/// `CompletePendingOrder`'s virtual dispatch (the order timer).
pub fn complete_pending_order(world: &mut World, vm: Entity) {
    if invisible::is_invisible(world, vm) {
        invisible_complete_pending_order(world, vm);
    } else {
        vending_complete_pending_order(world, vm);
    }
}

/// port: InvisibleVendingMachine.CompletePendingOrder — `on_sale`, then VendingMachine's.
#[crate::probe::hit]
fn invisible_complete_pending_order(world: &mut World, vm: Entity) {
    invisible::on_sale(world, vm);
    vending_complete_pending_order(world, vm);
}

/// port: VendingMachine.CompletePendingOrder — `DoTransaction`, the clear, the decay touch.
#[crate::probe::hit]
fn vending_complete_pending_order(world: &mut World, vm: Entity) {
    with_machine(world, vm, vend::complete_pending_order);
}

/// port: VendingMachine.TransactionStart — empty.
#[crate::probe::hit]
pub fn transaction_start(_world: &mut World, _rpc: &Rpc) -> Result<(), RpcError> {
    Ok(())
}

/// port: VendingMachine.RPC_OpenShop → OpenShop(customerPanel)
/// port: VendingMachine.RPC_OpenShopNoLOS
#[crate::probe::hit]
pub fn rpc_open_shop(world: &mut World, rpc: &Rpc) -> Result<(), RpcError> {
    open_shop(world, rpc.target, rpc.player, CUSTOMER_PANEL);
    crate::plugins::interact_hooks::pair(world, Hook::OnVendingShopOpened, rpc.target, rpc.player);
    Ok(())
}

/// port: VendingMachine.RPC_OpenAdmin
#[crate::probe::hit]
pub fn open_admin(world: &mut World, vm: Entity, player: Entity) -> Result<(), RpcError> {
    if can_player_admin(world, vm, player) {
        open_shop(world, vm, player, "notCustomerPanel");
        ctx::rpc_player(world, vm, player, "CLIENT_OpenAdminMenu", Args::new());
    }
    Ok(())
}

pub fn rpc_open_admin(world: &mut World, rpc: &Rpc) -> Result<(), RpcError> {
    open_admin(world, rpc.target, rpc.player)
}

/// port: VendingMachine.OpenShop → SendSellOrders + PlayerOpenLoot (ContainerIOEntity's): the
/// customer panel always opens, any other only for an admin; `StartLootingEntity`, `Open`
/// (local), `SendImmediate`, `RPC_OpenLootPanel`, `SendNetworkUpdate`.
#[crate::probe::hit]
pub fn open_shop(world: &mut World, vm: Entity, player: Entity, panel_name: &str) {
    send_sell_orders(world, vm, player);
    open_loot(world, vm, player, panel_name);
}

/// A talking shopkeeper's "openvending" (NPCTalking.OnConversationAction): its machine's
/// customer panel (`InvisibleVendingMachine.PlayerOpenLoot` drops `doPositionChecks: false`).
pub fn open_for_shopkeeper(world: &mut World, vm: Entity, player: Entity) {
    open_loot(world, vm, player, CUSTOMER_PANEL);
}

/// `PlayerOpenLoot(player)`: the machine's own `lootPanelName`.
pub fn open_inventory(world: &mut World, vm: Entity, player: Entity) {
    let panel_name = ctx::prefab(world, vm).and_then(|p| p.io.as_ref()?.get("lootPanelName")?.as_str().map(str::to_owned));
    open_loot(world, vm, player, panel_name.as_deref().unwrap_or("generic_resizable"));
}

/// port: ContainerIOEntity.RPC_OpenLoot (guard IsVisible(3)) on a VendingMachine →
/// `PlayerOpenLoot(lootPanelName)`: the admin panel from behind. `false`: no vending machine.
#[crate::probe::hit]
pub fn rpc_open_loot(world: &mut World, player: Entity, vm: Entity) -> bool {
    if world.get::<Vending>(vm).is_none() {
        return false;
    }
    if crate::rpc_surface::guards::test(world, player, vm, crate::loot::panel::RPC_OPEN_LOOT, crate::rpc_surface::Guard::IsVisible(3.0)) {
        open_inventory(world, vm, player);
    }
    true
}

/// `PlayerOpenLoot`'s virtual dispatch.
fn open_loot(world: &mut World, vm: Entity, player: Entity, panel_name: &str) {
    if invisible::is_invisible(world, vm) {
        invisible_player_open_loot(world, vm, player, panel_name);
    } else {
        player_open_loot(world, vm, player, panel_name);
    }
}

/// port: InvisibleVendingMachine.PlayerOpenLoot — `on_open`, then VendingMachine's (it drops
/// `doPositionChecks: false`).
#[crate::probe::hit]
fn invisible_player_open_loot(world: &mut World, vm: Entity, player: Entity, panel_to_open: &str) -> bool {
    invisible::on_open(world, vm, player);
    player_open_loot(world, vm, player, panel_to_open)
}

/// port: VendingMachine.CanOpenLootPanel — the customer panel, else `CanPlayerAdmin`; a plugin's `CanUseVending` answers first.
#[crate::probe::hit]
pub fn can_open_loot_panel(world: &mut World, vm: Entity, player: Entity, panel_name: &str) -> bool {
    let hook = crate::plugins::interact_hooks::answer(world, Hook::CanUseVending, player, vm);
    hook.unwrap_or_else(|| panel_name == CUSTOMER_PANEL || can_player_admin(world, vm, player))
}

/// port: VendingMachine.PlayerOpenLoot — the customer panel's player into `purchasingPlayers`,
/// CanOpenLootPanel (customer panel, else `CanPlayerAdmin`) → StorageContainer's open.
#[crate::probe::hit]
fn player_open_loot(world: &mut World, vm: Entity, player: Entity, panel_to_open: &str) -> bool {
    if panel_to_open == CUSTOMER_PANEL {
        super::vending_guard::add_purchasing(world, vm, player);
    }
    let allowed = if machine::is_shop_machine(world, vm) {
        machine::can_open_loot_panel(world, vm, player, panel_to_open)
    } else {
        can_open_loot_panel(world, vm, player, panel_to_open)
    };
    if !allowed {
        return false;
    }
    if world.get::<LootInventory>(vm).is_none() || !crate::loot::pickup::can_interact(world, player) {
        return false;
    }
    panel::clear(world, player);
    panel::start_looting(world, player, vm);
    ctx::set_local(world, vm, OPEN, true);
    crate::loot::player_loot::add_container(world, player, crate::loot::player_loot::LootRef::Inventory(vm));
    panel::send_update(world, player);
    panel::open_panel(world, player, panel_to_open);
    ctx::update(world, vm);
    true
}

/// port: VendingMachine.UpdateEmptyFlag — `Reserved1` while the inventory is empty.
#[crate::probe::hit]
pub fn update_empty_flag(world: &mut World, vm: Entity) {
    with_machine(world, vm, vend::update_empty_flag);
}

/// port: VendingMachine.RPC_RotateVM — `CanRotate` (no storage monitor/adaptor children; NPC
/// machines never), `UpdateEmptyFlag`, then for a builder at an empty machine a half turn about
/// its up axis and `SendNetworkUpdate`.
#[crate::probe::hit]
pub fn rpc_rotate_vm(world: &mut World, rpc: &Rpc) -> Result<(), RpcError> {
    let vm = rpc.target;
    if crate::plugins::interact_hooks::pair(world, Hook::OnRotateVendingMachine, vm, rpc.player) {
        return Ok(());
    }
    if world.get::<Vending>(vm).is_none_or(|v| v.m.npc.is_some()) {
        return Ok(());
    }
    update_empty_flag(world, vm);
    if !crate::privilege::lookup::can_build(world, rpc.player) || !ctx::has(world, vm, RESERVED1) {
        return Ok(());
    }
    if let Some(mut t) = world.get_mut::<Transform>(vm) {
        use crate::math::unity::builtins::euler3 as euler;
        let q = euler(t.rotation.x, t.rotation.y, t.rotation.z);
        let f = q.rotate(rsf_physics::v3(0.0, 0.0, 1.0));
        let up = q.rotate(rsf_physics::Vec3::UP);
        let e = crate::math::rot::euler_angles(crate::math::rot::look_rotation(-f, up));
        t.rotation = Vec3::new(e.x, e.y, e.z);
    }
    ctx::update(world, vm);
    Ok(())
}
