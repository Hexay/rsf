//! `VendingMachine` customers: the inventory, opening the shop, buying (the pending order and its
//! sounds), rotating. Admin RPCs: `vending_admin`.

use bevy_ecs::prelude::*;
use rsf_proto::Message;
use rsf_proto::generated::protobuf::{Entity as ProtoEntity, VendingMachine as VendingProto, VendingMachineSellOrder,
    VendingMachineSellOrderContainer};

use super::{Timer, timer};
use crate::base::flags::{OPEN, RESERVED1, RESERVED10};
use crate::deployable::ctx::{self, Args, ReadOr, Rpc};
use crate::entity::Transform;
use crate::entity::rpc_server::RpcError;
use crate::entity::save::SaveInfo;
use crate::entity::saved::Restored;
use crate::item::ItemContainer;
use crate::item::container::Accept;
use crate::loot::LootInventory;
use crate::loot::panel::{self, Looting};
use crate::math::Vec3;

/// `VendingMachine.customerPanel`.
const CUSTOMER_PANEL: &str = "vendingmachine.customer";
/// `VendingMachine.GetBuyDuration`.
const BUY_DURATION: f32 = 2.5;

/// `VendingMachine.sellOrders`, `shopName`, `nameLastEditedBy` and the pending order
/// (`vend_Player`, `vend_sellOrderID`, `vend_numberOfTransactions`).
#[derive(Component, Debug, Clone)]
pub struct Vending {
    pub orders: Vec<VendingMachineSellOrder>,
    pub shop_name: String,
    pub name_last_edited_by: u64,
    pub pending: Option<(Entity, usize, i32)>,
    pub npc: bool,
}

/// port: VendingMachine.ServerInit (+ ContainerIOEntity.CreateInventory / Load fromDisk) —
/// `numSlots` 30 (NPC machines 128), a loaded record's `storageBox` contents; a player machine
/// starts with no sell orders (`InstallDefaultSellOrders`), an NPC machine keeps the saved ones
/// (its `vendingOrders` asset is not in the dump).
#[crate::probe::hit]
pub fn server_init(world: &mut World, e: Entity) {
    if !ctx::is(world, e, "VendingMachine") || world.get::<Vending>(e).is_some() {
        return;
    }
    let npc = ctx::is(world, e, "NPCVendingMachine");
    let saved = world.get::<Restored>(e).and_then(|r| r.0.vending_machine.as_deref().cloned());
    if world.get::<LootInventory>(e).is_none() {
        let slots = if npc { 128 } else { 30 };
        let record = world.get::<crate::persist::load::SavedRecord>(e);
        let loading = record.is_some();
        let stored = record.and_then(|r| r.0.storage_box.as_deref()?.contents.as_deref().cloned());
        let c = match stored {
            Some(p) => {
                let mut c = crate::persist::rehydrate::container(world, &p, Accept::Any);
                c.capacity = slots;
                c
            }
            // PreServerLoad's CreateInventory(giveUID: false).
            None if loading => ItemContainer::server_initialize(0, slots, 0, 0, Accept::Any),
            None => {
                let uid = world.resource_mut::<crate::entity::NetIds>().take().0;
                ItemContainer::server_initialize(uid, slots, 0, 0, Accept::Any)
            }
        };
        world.entity_mut(e).insert(LootInventory(c));
    }
    let orders = match &saved {
        Some(v) if npc => v.sell_order_container.as_ref().map(|c| c.sell_orders.clone()).unwrap_or_default(),
        _ => Vec::new(),
    };
    let shop_name = saved.as_ref().and_then(|v| v.shop_name.clone()).unwrap_or_else(|| "A Shop".into());
    world.entity_mut(e).insert(Vending { orders, shop_name, name_last_edited_by: 0, pending: None, npc });
    ctx::set(world, e, RESERVED10, false);
}

/// port: VendingMachine.Save — `vendingMachine {shopName, sellOrderContainer}` over what a
/// restored record carried.
#[crate::probe::hit]
pub fn save(world: &World, e: Entity, info: SaveInfo, msg: &mut ProtoEntity) {
    let Some(v) = world.get::<Vending>(e) else { return };
    let vm = msg.vending_machine.get_or_insert_with(|| Box::new(VendingProto::default()));
    vm.shop_name = Some(v.shop_name.clone());
    vm.name_last_edited_by = if info.for_disk { v.name_last_edited_by } else { 0 };
    vm.sell_order_container = Some(Box::new(container(v)));
}

pub fn container(v: &Vending) -> VendingMachineSellOrderContainer {
    VendingMachineSellOrderContainer { sell_orders: v.orders.clone() }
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

/// port: VendingMachine.CanPlayerAdmin — behind the machine (`OccupiedCheck` passes: vending
/// machines are not `onlyOneUser`); NPC machines never.
#[crate::probe::hit]
pub fn can_player_admin(world: &World, vm: Entity, player: Entity) -> bool {
    world.get::<Vending>(vm).is_some_and(|v| !v.npc) && player_behind(world, vm, player)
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
    ctx::cancel(world, vm, timer(Timer::CompletePendingOrder));
    if let Some(mut v) = world.get_mut::<Vending>(vm) {
        v.pending = None;
    }
    ctx::set(world, vm, RESERVED10, false);
    ctx::rpc_group(world, vm, "CLIENT_CancelVendingSounds", Args::new());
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

/// port: VendingMachine.BuyItem — the n-th order the era allows (every order here), then
/// `SetPendingOrder` and `CompletePendingOrder` after 2.5 s. An index past the orders throws in
/// `SetPendingOrder` after its `ClearPendingOrder`: the cancel sounds go out, then the kick.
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
    clear_pending_order(world, vm);
    let n = world.get::<Vending>(vm).map_or(0, |v| v.orders.len());
    if index < 0 || index as usize >= n {
        return Err(rpc.err());
    }
    let idx = index as usize;
    if let Some(mut v) = world.get_mut::<Vending>(vm) {
        v.pending = Some((rpc.player, idx, count));
    }
    ctx::set(world, vm, RESERVED10, true);
    ctx::rpc_group(world, vm, "CLIENT_StartVendingSounds", Args::new().i32(index));
    ctx::invoke(world, vm, timer(Timer::CompletePendingOrder), BUY_DURATION);
    Ok(())
}

/// port: VendingMachine.CompletePendingOrder — `DoTransaction` (taking the currency, giving the
/// goods) is not ported: the order clears.
#[crate::probe::hit]
pub fn complete_pending_order(world: &mut World, vm: Entity) {
    clear_pending_order(world, vm);
}

/// port: VendingMachine.TransactionStart — empty.
#[crate::probe::hit]
pub fn transaction_start(_world: &mut World, _rpc: &Rpc) -> Result<(), RpcError> {
    Ok(())
}

/// port: VendingMachine.RPC_OpenShop / RPC_OpenShopNoLOS → OpenShop(customerPanel)
#[crate::probe::hit]
pub fn rpc_open_shop(world: &mut World, rpc: &Rpc) -> Result<(), RpcError> {
    open_shop(world, rpc.target, rpc.player, CUSTOMER_PANEL);
    Ok(())
}

/// port: VendingMachine.RPC_OpenAdmin
#[crate::probe::hit]
pub fn rpc_open_admin(world: &mut World, rpc: &Rpc) -> Result<(), RpcError> {
    if can_player_admin(world, rpc.target, rpc.player) {
        open_shop(world, rpc.target, rpc.player, "notCustomerPanel");
        ctx::rpc_player(world, rpc.target, rpc.player, "CLIENT_OpenAdminMenu", Args::new());
    }
    Ok(())
}

/// port: VendingMachine.OpenShop → SendSellOrders + PlayerOpenLoot (ContainerIOEntity's): the
/// customer panel always opens, any other only for an admin; `StartLootingEntity`, `Open`
/// (local), `SendImmediate`, `RPC_OpenLootPanel`, `SendNetworkUpdate`.
#[crate::probe::hit]
fn open_shop(world: &mut World, vm: Entity, player: Entity, panel_name: &str) {
    send_sell_orders(world, vm, player);
    if panel_name != CUSTOMER_PANEL && !can_player_admin(world, vm, player) {
        return;
    }
    if world.get::<LootInventory>(vm).is_none() || !crate::loot::pickup::can_interact(world, player) {
        return;
    }
    panel::clear(world, player);
    world.entity_mut(player).insert(Looting { source: Some(vm), send_at: None });
    ctx::set_local(world, vm, OPEN, true);
    panel::send_update(world, player);
    panel::open_panel(world, player, panel_name);
    ctx::update(world, vm);
}

/// port: VendingMachine.UpdateEmptyFlag — `Reserved1` while the inventory is empty.
#[crate::probe::hit]
pub fn update_empty_flag(world: &mut World, vm: Entity) {
    let empty = world.get::<LootInventory>(vm).is_none_or(|c| c.0.items.is_empty());
    ctx::set(world, vm, RESERVED1, empty);
}

/// port: VendingMachine.RPC_RotateVM — `CanRotate` (no storage monitor/adaptor children; NPC
/// machines never), `UpdateEmptyFlag`, then for a builder at an empty machine a half turn about
/// its up axis and `SendNetworkUpdate`.
#[crate::probe::hit]
pub fn rpc_rotate_vm(world: &mut World, rpc: &Rpc) -> Result<(), RpcError> {
    let vm = rpc.target;
    if world.get::<Vending>(vm).is_none_or(|v| v.npc) {
        return Ok(());
    }
    update_empty_flag(world, vm);
    if !crate::privilege::lookup::can_build(world, rpc.player) || !ctx::has(world, vm, RESERVED1) {
        return Ok(());
    }
    if let Some(mut t) = world.get_mut::<Transform>(vm) {
        use rsf_physics::math::unity::euler;
        let q = euler(t.rotation.x, t.rotation.y, t.rotation.z);
        let f = q.rotate(rsf_physics::v3(0.0, 0.0, 1.0));
        let up = q.rotate(rsf_physics::Vec3::UP);
        let e = crate::math::rot::euler_angles(crate::math::rot::look_rotation(-f, up));
        t.rotation = Vec3::new(e.x, e.y, e.z);
    }
    ctx::update(world, vm);
    Ok(())
}
