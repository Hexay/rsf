//! The machine's `VendingMachineMapMarker`: spawned while broadcasting (`Busy` = in stock), killed
//! when it stops; its machine link and what it saves.

use serde_json::Value;

use super::flags::{BUSY, RESERVED4};
use super::{Machine, SellOrder, VendingEnv, stock};
use crate::env::{traced, traced_on};

/// A map marker's state.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Marker {
    pub id: u64,
    pub flags: i32,
    /// `markerShopName`
    pub shop_name: String,
    /// `server_vendingMachine`
    pub vm: Option<u64>,
}

/// The marker entity as the engine holds it.
pub trait MarkerEnv {
    /// `CreateEntity(mapMarkerPrefab, position, identity)`: the new marker (not spawned).
    fn create_marker(&mut self, m: &Machine) -> Marker;
    fn get_marker(&mut self, id: u64) -> Option<Marker>;
    fn put_marker(&mut self, mk: &Marker);
    /// `Spawn()` of a new marker, else `SendNetworkUpdate()`.
    fn spawn_or_update_marker(&mut self, id: u64, created: bool);
    fn kill_marker(&mut self, id: u64);
}

/// port: VendingMachine.IsBroadcasting
pub fn is_broadcasting(env: &mut dyn VendingEnv, m: &Machine) -> bool {
    traced(env, "VendingMachine.IsBroadcasting", m.id, &[], |_| m.has(RESERVED4))
}

/// port: VendingMachineMapMarker.SetVendingMachine — the link, the name, and the 30 s position
/// check (`InvokeRandomized(TryUpdatePosition, 30, 30, 10)`) unless already invoking. A marker
/// not yet `spawned` has no net id.
pub fn set_vending_machine(env: &mut dyn VendingEnv, mk: &mut Marker, vm: u64, shop_name: &str, spawned: bool) {
    let args = [("vm", Value::from(vm)), ("shopName", Value::from(shop_name))];
    traced_on(env, "VendingMachineMapMarker.SetVendingMachine", spawned.then_some(mk.id), &args, |env| {
        mk.vm = Some(vm);
        mk.shop_name = shop_name.to_owned();
        if !env.is_invoking(mk.id, "TryUpdatePosition") {
            env.invoke_randomized(mk.id, "TryUpdatePosition", 30.0, 30.0, 10.0);
        }
    })
}

/// port: VendingMachine.UpdateMapMarker — the marker follows `IsBroadcasting` (not in an unopened
/// deep sea); `update_position` is unused by vanilla's body.
pub fn update_map_marker(env: &mut dyn VendingEnv, m: &mut Machine, update_position: bool) {
    traced(env, "VendingMachine.UpdateMapMarker", m.id, &[("updatePosition", Value::from(update_position))], |env| {
        if !m.has_marker_prefab {
            return;
        }
        if is_broadcasting(env, m) && !m.unopened_deep_sea {
            let existing = m.marker.and_then(|id| env.marker().get_marker(id));
            let created = existing.is_none();
            let mut mk = match existing {
                Some(mk) => mk,
                None => env.marker().create_marker(m),
            };
            m.marker = Some(mk.id);
            let busy = stock::out_of_stock(env, m);
            if busy {
                mk.flags |= BUSY;
            } else {
                mk.flags &= !BUSY;
            }
            set_vending_machine(env, &mut mk, m.id, &m.shop_name, !created);
            env.marker().put_marker(&mk);
            env.marker().spawn_or_update_marker(mk.id, created);
        } else if let Some(id) = m.marker.take() {
            env.marker().kill_marker(id);
        }
    })
}

/// port: VendingMachineMapMarker.TryUpdatePosition — only a parented machine moves its marker
/// (to the machine's position, with a position tick): whether it moves.
pub fn try_update_position(vm_has_parent: bool) -> bool {
    vm_has_parent
}

/// port: VendingMachineMapMarker.Save — the machine's orders the era allows.
pub fn marker_sell_orders(env: &mut dyn VendingEnv, m: &Machine) -> Vec<SellOrder> {
    let mut out = Vec::new();
    for o in &m.orders {
        if env.item_allowed(o.currency_id, m.restriction) && env.item_allowed(o.item_to_sell_id, m.restriction) {
            out.push(o.clone());
        }
    }
    out
}
