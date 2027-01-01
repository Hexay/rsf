//! The engine side of `rsf_deploy::vending` (docs/server/DEPLOYABLES.md § Vending): a machine's
//! model from its [`Vending`] component and flags, run, its flag changes sent; the inventory
//! moves (`vending_items`), invokes, clock and draws.

use bevy_ecs::prelude::*;
use rsf_deploy::env::Env;
use rsf_deploy::vending::{Machine, MarkerEnv, Stack, VendingEnv};

use super::vending::Vending;
use super::vending_items::{SoldPart, give_sold_item, move_into_gated, stack_of};
use super::{Timer, timer, vending_marker};
use crate::deployable::ctx::{self, Args};
use crate::deployable::rentable::machine;
use crate::entity::inventory::PlayerInventory;
use crate::entity::Transform;
use crate::item::moves::{BELT, MAIN, WEAR};
use crate::loot::LootInventory;
use crate::truth::ItemDefinitions;

/// The draws' site (the census keys a draw by its innermost probed method).
const DRAW_SITE: &str = "NPCVendingMachine.InstallFromVendingOrders";

/// `ItemOwnershipPhrases.VendorSale`
const VENDOR_SALE: &str = "ownership.vendor_purchase";

pub struct WorldEnv<'w>(pub &'w mut World);

/// `f` on `e`'s machine: flags read before, the changed ones set (with a network update) after.
pub fn with_machine<R>(world: &mut World, e: Entity, f: impl FnOnce(&mut dyn VendingEnv, &mut Machine) -> R) -> Option<R> {
    let mut m = world.get::<Vending>(e)?.m.clone();
    let before = ctx::flags(world, e);
    m.flags = before;
    if m.marker.is_none() {
        m.marker = vending_marker::template_marker(world, e);
    }
    // IsInDeepSeaCached is NPCVendingMachine's only
    let at = world.get::<crate::entity::Transform>(e).map(|t| t.position.into());
    m.unopened_deep_sea = m.npc.is_some() && at.is_some_and(|p| vending_marker::in_unopened_deep_sea(world, p));
    let r = f(&mut WorldEnv(world), &mut m);
    for bit in 0..31 {
        let flag = 1 << bit;
        if (before ^ m.flags) & flag != 0 {
            ctx::set(world, e, flag, m.flags & flag != 0);
        }
    }
    if let Some(mut v) = world.get_mut::<Vending>(e) {
        v.m = m;
    }
    Some(r)
}

impl WorldEnv<'_> {
    /// `onCurrencyRemoved` / `onItemPurchased`, which only a drone order passes.
    fn notice(&mut self, m: &Machine, buyer: u64, itemid: i32, amount: i32, bought: bool) {
        if let (Some(t), Some(p)) = (m.target.and_then(|t| self.entity(t)), self.entity(buyer)) {
            crate::deployable::market::purchase::show_item_notice(self.0, t, p, itemid, amount, bought);
        }
    }
}

impl Env for WorldEnv<'_> {
    fn can_build(&mut self, player: u64) -> bool {
        self.entity(player).is_some_and(|p| crate::privilege::lookup::can_build(self.0, p))
    }
}

impl VendingEnv for WorldEnv<'_> {
    fn stackable(&mut self, itemid: i32) -> Option<i32> {
        self.0.resource::<ItemDefinitions>().get(itemid).map(|d| d.stackable)
    }

    /// `Server.Era` None: every item is allowed.
    fn item_allowed(&mut self, _itemid: i32, _restriction: i32) -> bool {
        true
    }

    fn stock(&mut self, m: u64) -> Vec<Stack> {
        let Some(e) = self.entity(m) else { return Vec::new() };
        self.0.get::<LootInventory>(e).map(|c| c.0.items.iter().map(|i| stack_of(self.0, i)).collect()).unwrap_or_default()
    }

    fn invoke(&mut self, ent: u64, method: &'static str, delay: f32) {
        let Some(e) = self.entity(ent) else { return };
        if let Some(t) = vending_timer(self.0, e, method) {
            ctx::invoke(self.0, e, timer(t), delay);
        }
    }

    fn cancel_invoke(&mut self, ent: u64, method: &'static str) {
        let Some(e) = self.entity(ent) else { return };
        if let Some(t) = vending_timer(self.0, e, method) {
            ctx::cancel(self.0, e, timer(t));
        }
    }

    fn is_invoking(&mut self, ent: u64, method: &'static str) -> bool {
        let Some(e) = self.entity(ent) else { return false };
        match vending_timer(self.0, e, method) {
            Some(t) => ctx::is_invoking(self.0, e, timer(t)),
            None => crate::entity::invoke_handler::is_invoking(self.0, e, handler_method(method)),
        }
    }

    fn invoke_randomized(&mut self, ent: u64, method: &'static str, delay: f32, repeat: f32, variance: f32) {
        if let Some(e) = self.entity(ent) {
            crate::entity::invoke_handler::invoke_randomized(self.0, e, handler_method(method), delay, repeat, variance);
        }
    }

    fn realtime(&mut self) -> f32 {
        crate::sim::realtime(self.0)
    }

    fn random_value(&mut self) -> f32 {
        crate::rand::value(self.0, DRAW_SITE)
    }

    fn random_range(&mut self, min: f32, max: f32) -> f32 {
        crate::rand::range(self.0, DRAW_SITE, min, max)
    }

    fn random_range_int(&mut self, min: i32, max: i32) -> i32 {
        crate::rand::range_int(self.0, DRAW_SITE, min, max)
    }

    fn send_network_update(&mut self, ent: u64) {
        if let Some(e) = self.entity(ent) {
            ctx::update(self.0, e);
        }
    }

    fn send_pending_item_id(&mut self, ent: u64, value: i32) {
        let Some(e) = self.entity(ent) else { return };
        self.0.entity_mut(e).insert(crate::entity::sync_vars::NetOnly(value.to_le_bytes().to_vec()));
        crate::entity::sync_vars::send_now(self.0, e, 0, |b| (b.len() >= 4).then(|| std::iter::once(0..4).collect()));
    }

    fn client_rpc(&mut self, ent: u64, name: &'static str, arg: Option<i32>) {
        let Some(e) = self.entity(ent) else { return };
        let args = arg.map_or_else(Args::new, |a| Args::new().i32(a));
        ctx::rpc_group(self.0, e, name, args);
    }

    // TODO(exact): a blueprint order is never stocked; no order list of 26139947 sells one (truth vending.json)
    fn create_into(&mut self, m: u64, itemid: i32, amount: i32, bp_target: i32) {
        if bp_target != 0 {
            return;
        }
        let Some(item) = self.new_item(itemid, amount) else { return };
        let held = item.held_entity;
        let mut gate = self.stock_gate(m, &item);
        if self.with_stock(m, |c, defs| move_into_gated(c, defs, item, &mut gate).is_err()) != Some(false) {
            self.kill_held(held);
        }
    }

    fn insert_new(&mut self, m: u64, itemid: i32, bp_target: i32) {
        self.create_into(m, itemid, 1, bp_target);
    }

    fn add_item(&mut self, m: u64, itemid: i32, amount: i32) {
        let mut left = amount;
        self.with_stock(m, |c, _| {
            for s in c.items.iter_mut().filter(|s| s.itemid == itemid) {
                let room = (s.stackable - s.amount).max(0);
                let n = room.min(left);
                s.amount += n;
                left -= n;
            }
        });
        if left > 0
            && let Some(item) = self.new_item(itemid, left)
        {
            let held = item.held_entity;
            if self.with_stock(m, |c, _| c.insert(item).is_err()) != Some(false) {
                self.kill_held(held);
            }
        }
    }

    fn clear_inventory(&mut self, m: u64) {
        let any = self.entity(m).and_then(|e| self.0.get::<LootInventory>(e)).is_some_and(|c| !c.0.items.is_empty());
        if any {
            let held = self.with_stock(m, |c, _| c.items.drain(..).map(|i| i.held_entity).collect::<Vec<_>>()).unwrap_or_default();
            for h in held {
                self.kill_held(h);
            }
        }
    }

    fn buyer_items(&mut self, buyer: u64, itemid: i32) -> Vec<Stack> {
        let Some(p) = self.entity(buyer) else { return Vec::new() };
        let Some(inv) = self.0.get::<PlayerInventory>(p) else { return Vec::new() };
        [MAIN, BELT, WEAR].iter().flat_map(|&c| inv.containers.0[c].items.iter()).filter(|i| i.itemid == itemid).map(|i| stack_of(self.0, i)).collect()
    }

    fn distance(&mut self, a: u64, b: u64) -> f32 {
        let pos = |id| self.entity(id).and_then(|e| self.0.get::<Transform>(e)).map(|t| t.position);
        let (Some(p), Some(q)) = (pos(a), pos(b)) else { return f32::MAX };
        let d = [p.x - q.x, p.y - q.y, p.z - q.z];
        (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt()
    }

    fn on_transaction(&mut self, m: u64, buyer: u64, index: i32, n: i32) -> Option<bool> {
        let (vm, player) = (self.entity(m)?, self.entity(buyer)?);
        crate::plugins::interact_hooks::vending_transaction(self.0, vm, player, index, n)
    }

    fn take_currency(&mut self, m: &Machine, buyer: u64, uid: u64, n: i32, whole: bool) {
        let worn = self.entity(buyer).filter(|&p| whole && self.0.get::<PlayerInventory>(p).is_some_and(|i| i.containers.0[WEAR].find(uid).is_some()));
        let Some(item) = self.take_from_player(buyer, uid, n, whole) else { return };
        if let Some(p) = worn {
            crate::entity::player_inv_events::on_clothing_changed(self.0, p);
        }
        let destroyed = m.npc.is_some() && !self.entity(m.id).is_some_and(|vm| machine::is_shop_machine(self.0, vm));
        let mut gate = self.stock_gate(m.id, &item);
        let itemid = item.itemid;
        let taken = self.with_stock(m.id, |c, defs| {
            let id = item.uid;
            if let Err(refused) = move_into_gated(c, defs, item, &mut gate) {
                return (refused.amount, Some(refused));
            }
            // 0: merged into another stack
            let left = c.find(id).map_or(0, |i| c.items[i].amount);
            if destroyed {
                c.remove(id);
            }
            (left, None)
        });
        let (left, refused) = taken.unwrap_or_default();
        if let Some(refused) = refused.filter(|_| !destroyed) {
            self.drop_at_machine(m.id, refused);
        }
        self.notice(m, buyer, itemid, left.wrapping_neg(), false);
    }

    fn give_sold(&mut self, m: &Machine, buyer: u64, uid: u64, n: i32, whole: bool) {
        let item = match self.0.remove_resource::<SoldPart>() {
            Some(SoldPart(part)) => Some(part),
            None => self.sold_part(m.id, uid, n, whole),
        };
        let Some(mut item) = item else { return };
        if let Some(terminal) = m.target.and_then(|t| self.entity(t)) {
            let itemid = item.itemid;
            let left = crate::deployable::market::terminal::take_in(self.0, terminal, item);
            self.notice(m, buyer, itemid, left, true);
        } else if let Some(p) = self.entity(buyer) {
            // NPCVendingMachine.GiveSoldItem
            if m.npc.is_some() {
                crate::item_create::set_ownership_by(self.0, &mut item, p, VENDOR_SALE);
            }
            give_sold_item(self.0, item, p);
        }
    }

    fn can_purchase(&mut self, m: &Machine, buyer: u64, uid: u64, n: i32, whole: bool) -> Option<bool> {
        if !rsf_plugins::subscribed(rsf_plugins::Hook::CanPurchaseItem) {
            return None;
        }
        let (vm, player) = (self.entity(m.id)?, self.entity(buyer)?);
        let item = (if whole { self.stock_item(m.id, uid) } else { self.sold_part(m.id, uid, n, false) })?;
        let answer = crate::plugins::interact_hooks::can_purchase_item(self.0, vm, player, &item);
        if answer.is_none() && !whole {
            self.0.insert_resource(SoldPart(item));
        }
        answer
    }

    /// `Epoch.Current` (lockstep: vanilla det mode's fixed start date plus sim time).
    fn epoch(&mut self) -> i32 {
        crate::persist::epoch_now(self.0) as i32
    }

    fn userid(&mut self, player: u64) -> u64 {
        self.entity(player).map_or(0, |p| ctx::userid(self.0, p))
    }

    fn marker(&mut self) -> &mut dyn MarkerEnv {
        self
    }
}

/// The repeating invokes' `Type.Method` on lockstep's handler.
fn handler_method(method: &'static str) -> &'static str {
    match method {
        "TryUpdatePosition" => super::vending_marker::TRY_UPDATE_POSITION,
        "Refill" => "NPCVendingMachine.Refill",
        "HourCheck" => "NPCVendingMachine.HourCheck",
        m => m,
    }
}

/// The vending invokes ours schedules as display timers.
fn vending_timer(world: &World, e: Entity, method: &str) -> Option<Timer> {
    Some(match method {
        "FullUpdate" => Timer::FullUpdate,
        "CompletePendingOrder" => super::order_timer(world, e),
        "InstallFromVendingOrders" => Timer::InstallFromVendingOrders,
        _ => return None,
    })
}
