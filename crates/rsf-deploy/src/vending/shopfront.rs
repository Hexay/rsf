//! `ShopFront`: a vendor (left of the counter) and a customer (right) each fill their own side;
//! both accept → `Exchanging` and `CompleteTrade` 2 s later swaps the two sides. Any item change
//! or a cancel resets the trade.

use serde_json::Value;

use crate::env::{Env, traced};

/// `ShopFront.ShopFrontFlags`
pub mod flags {
    pub const VENDOR_ACCEPTED: i32 = 0x80;
    pub const EXCHANGING: i32 = 0x200;
    pub const CUSTOMER_ACCEPTED: i32 = 0x400;
}

/// `ItemContainer.Flag.IsLocked`
pub const CONTAINER_LOCKED: i32 = 0x10;

/// A shop front's trade state.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct ShopFront {
    pub id: u64,
    pub flags: i32,
    pub vendor: Option<u64>,
    pub customer: Option<u64>,
    /// `vendorInventory.flags` / `customerInventory.flags`
    pub vendor_inv_flags: i32,
    pub customer_inv_flags: i32,
    /// `vendorInventory.capacity` (the customer side has the same).
    pub capacity: i32,
    /// `1 - maxUseAngle / 90`
    pub angle_dot: f32,
}

impl ShopFront {
    pub fn has(&self, f: i32) -> bool {
        self.flags & f != 0
    }

    fn set(&mut self, f: i32, on: bool) {
        if on {
            self.flags |= f;
        } else {
            self.flags &= !f;
        }
    }

    fn lock(&mut self, customer: bool, on: bool) {
        let f = if customer { &mut self.customer_inv_flags } else { &mut self.vendor_inv_flags };
        if on {
            *f |= CONTAINER_LOCKED;
        } else {
            *f &= !CONTAINER_LOCKED;
        }
    }
}

/// What the shop front ports ask the engine.
pub trait ShopEnv: Env {
    /// `Vector3.Dot(transform.right, (player.position - position).normalized)`.
    fn right_dot(&mut self, sf: u64, player: u64) -> f32;
    fn invoke(&mut self, ent: u64, method: &'static str, delay: f32);
    fn cancel_invoke(&mut self, ent: u64, method: &'static str);
    /// The item uid in `slot` of the vendor (or customer) side.
    fn slot(&mut self, sf: u64, customer: bool, slot: i32) -> Option<u64>;
    /// `player.GiveItem(item)` (the swap's `swappingItems` acceptance is the engine's).
    fn give(&mut self, player: u64, sf: u64, customer: bool, uid: u64);
    /// `Effect.server.Run(transactionCompleteEffect, …)`.
    fn trade_effect(&mut self, _sf: u64) {}
    /// A container's `SetLocked` (its `MarkDirty`): `flags` is its new flags.
    fn container_flags(&mut self, _sf: u64, _customer: bool, _flags: i32) {}
}

fn player_arg(p: Option<u64>) -> [(&'static str, Value); 1] {
    [("player", p.map_or(Value::Null, Value::from))]
}

/// port: ShopFront.IsPlayerCustomer
pub fn is_player_customer(env: &mut dyn ShopEnv, s: &ShopFront, p: Option<u64>) -> bool {
    traced(env, "ShopFront.IsPlayerCustomer", s.id, &player_arg(p), |_| p == s.customer)
}

/// port: ShopFront.IsPlayerVendor
pub fn is_player_vendor(env: &mut dyn ShopEnv, s: &ShopFront, p: Option<u64>) -> bool {
    traced(env, "ShopFront.IsPlayerVendor", s.id, &player_arg(p), |_| p == s.vendor)
}

/// port: ShopFront.IsTradingPlayer
pub fn is_trading_player(env: &mut dyn ShopEnv, s: &ShopFront, p: Option<u64>) -> bool {
    traced(env, "ShopFront.IsTradingPlayer", s.id, &player_arg(p), |env| {
        p.is_some() && (is_player_customer(env, s, p) || is_player_vendor(env, s, p))
    })
}

/// port: ShopFront.PlayerInVendorPos — left of the counter within `maxUseAngle`.
pub fn player_in_vendor_pos(env: &mut dyn ShopEnv, s: &ShopFront, p: u64) -> bool {
    traced(env, "ShopFront.PlayerInVendorPos", s.id, &player_arg(Some(p)), |env| env.right_dot(s.id, p) <= -s.angle_dot)
}

/// port: ShopFront.PlayerInCustomerPos
pub fn player_in_customer_pos(env: &mut dyn ShopEnv, s: &ShopFront, p: u64) -> bool {
    traced(env, "ShopFront.PlayerInCustomerPos", s.id, &player_arg(Some(p)), |env| env.right_dot(s.id, p) >= s.angle_dot)
}

/// port: ShopFront.LootEligable — a free side the player stands at.
pub fn loot_eligable(env: &mut dyn ShopEnv, s: &ShopFront, p: Option<u64>) -> bool {
    traced(env, "ShopFront.LootEligable", s.id, &player_arg(p), |env| {
        let Some(p) = p else { return false };
        (player_in_vendor_pos(env, s, p) && s.vendor.is_none()) || (player_in_customer_pos(env, s, p) && s.customer.is_none())
    })
}

/// port: ShopFront.ResetTrade
pub fn reset_trade(env: &mut dyn ShopEnv, s: &mut ShopFront) {
    traced(env, "ShopFront.ResetTrade", s.id, &[], |env| {
        s.set(flags::VENDOR_ACCEPTED, false);
        s.set(flags::CUSTOMER_ACCEPTED, false);
        s.set(flags::EXCHANGING, false);
        for customer in [false, true] {
            s.lock(customer, false);
            let f = if customer { s.customer_inv_flags } else { s.vendor_inv_flags };
            env.container_flags(s.id, customer, f);
        }
        env.cancel_invoke(s.id, "CompleteTrade");
    })
}

/// port: ShopFront.CompleteTrade — with both traders and both accepts, slot by slot from the last:
/// the vendor's item to the customer, the customer's to the vendor; then the reset.
pub fn complete_trade(env: &mut dyn ShopEnv, s: &mut ShopFront) {
    traced(env, "ShopFront.CompleteTrade", s.id, &[], |env| {
        if let (Some(v), Some(c)) = (s.vendor, s.customer)
            && s.has(flags::VENDOR_ACCEPTED)
            && s.has(flags::CUSTOMER_ACCEPTED)
        {
            for slot in (0..s.capacity).rev() {
                let mine = env.slot(s.id, false, slot);
                let theirs = env.slot(s.id, true, slot);
                if let Some(uid) = mine {
                    env.give(c, s.id, false, uid);
                }
                if let Some(uid) = theirs {
                    env.give(v, s.id, true, uid);
                }
            }
            env.trade_effect(s.id);
        }
        reset_trade(env, s);
    })
}

/// port: ShopFront.AcceptClicked — a trader's accept locks their side; both → `Exchanging`
/// and `CompleteTrade` in 2 s.
pub fn accept_clicked(env: &mut dyn ShopEnv, s: &mut ShopFront, p: Option<u64>) {
    traced(env, "ShopFront.AcceptClicked", s.id, &[], |env| {
        if !is_trading_player(env, s, p) || s.vendor.is_none() || s.customer.is_none() {
            return;
        }
        if is_player_vendor(env, s, p) {
            s.set(flags::VENDOR_ACCEPTED, true);
            s.lock(false, true);
            env.container_flags(s.id, false, s.vendor_inv_flags);
        } else if is_player_customer(env, s, p) {
            s.set(flags::CUSTOMER_ACCEPTED, true);
            s.lock(true, true);
            env.container_flags(s.id, true, s.customer_inv_flags);
        }
        if s.has(flags::VENDOR_ACCEPTED) && s.has(flags::CUSTOMER_ACCEPTED) {
            s.set(flags::EXCHANGING, true);
            env.invoke(s.id, "CompleteTrade", 2.0);
        }
    })
}

/// port: ShopFront.CancelClicked
pub fn cancel_clicked(env: &mut dyn ShopEnv, s: &mut ShopFront, p: Option<u64>) {
    traced(env, "ShopFront.CancelClicked", s.id, &[], |env| {
        if is_trading_player(env, s, p) {
            reset_trade(env, s);
        }
    })
}

/// port: ShopFront.PlayerOpenLoot's trader assignment (after the base loot open succeeded or
/// not): the vendor side first, else the customer side; `None` when neither is free (vanilla
/// returns false without a reset).
pub fn assign_trader(env: &mut dyn ShopEnv, s: &mut ShopFront, p: u64) -> Option<()> {
    if player_in_vendor_pos(env, s, p) && s.vendor.is_none() {
        s.vendor = Some(p);
    } else if player_in_customer_pos(env, s, p) && s.customer.is_none() {
        s.customer = Some(p);
    } else {
        return None;
    }
    reset_trade(env, s);
    Some(())
}

/// port: ShopFront.PlayerStoppedLooting's trader part: a trader leaves (their side goes back
/// first, the engine's `ReturnPlayerItems`), then the reset.
pub fn trader_left(env: &mut dyn ShopEnv, s: &mut ShopFront, p: u64) -> bool {
    if !is_trading_player(env, s, Some(p)) {
        return false;
    }
    if s.vendor == Some(p) {
        s.vendor = None;
    }
    if s.customer == Some(p) {
        s.customer = None;
    }
    reset_trade(env, s);
    true
}
