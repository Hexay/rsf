//! The pending order: `BuyItem` sets it, `CompletePendingOrder` runs it `GetBuyDuration` later.

use super::flags::RESERVED10;
use super::{Machine, Pending, VendingEnv, transaction};
use crate::env::traced;

/// port: VendingMachine.ClearPendingOrder
pub fn clear_pending_order(env: &mut dyn VendingEnv, m: &mut Machine) {
    traced(env, "VendingMachine.ClearPendingOrder", m.id, &[], |env| {
        env.cancel_invoke(m.id, "CompletePendingOrder");
        m.pending = Pending::default();
        m.set(RESERVED10, false);
        set_pending_item_id(env, m, 0);
        env.client_rpc(m.id, "CLIENT_CancelVendingSounds", None);
    })
}

/// port: VendingMachine.set_PendingItemId — a changed value is sent at once (`SV_SyncVarSend`;
/// network only: VendingMachine auto-saves no sync vars).
pub fn set_pending_item_id(env: &mut dyn VendingEnv, m: &mut Machine, value: i32) {
    crate::env::mark("VendingMachine.set_PendingItemId");
    if m.pending_item_id != value {
        m.pending_item_id = value;
        env.send_pending_item_id(m.id, value);
    }
}

/// port: VendingMachine.InstallDefaultSellOrders — a new, empty order list.
pub fn install_default_sell_orders(m: &mut Machine) {
    crate::env::mark("VendingMachine.InstallDefaultSellOrders");
    m.orders = Vec::new();
}

/// port: VendingMachine.GetBuyDuration (InvisibleVendingMachine: 0.5 s).
pub fn buy_duration(m: &Machine) -> f32 {
    if m.invisible { 0.5 } else { 2.5 }
}

/// port: VendingMachine.SetPendingOrder — false where vanilla throws (an index past the orders,
/// after the clear).
pub fn set_pending_order(env: &mut dyn VendingEnv, m: &mut Machine, buyer: u64, index: i32, transactions: i32) -> bool {
    clear_pending_order(env, m);
    let Some(item) = usize::try_from(index).ok().and_then(|i| m.orders.get(i)).map(|o| o.item_to_sell_id) else { return false };
    set_pending_item_id(env, m, item);
    m.pending =Pending { player: Some(buyer), sell_order_id: index, transactions };
    m.set(RESERVED10, true);
    if !m.invisible {
        env.client_rpc(m.id, "CLIENT_StartVendingSounds", Some(index));
    }
    true
}

/// port: VendingMachine.CompletePendingOrder — the transaction, the clear, the decay touch.
pub fn complete_pending_order(env: &mut dyn VendingEnv, m: &mut Machine) -> bool {
    let p = m.pending;
    let ok = p.player.is_some_and(|b| transaction::do_transaction(env, m, b, p.sell_order_id, p.transactions));
    clear_pending_order(env, m);
    env.decay_touch(m.id);
    ok
}
