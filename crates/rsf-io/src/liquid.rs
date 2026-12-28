//! LiquidContainer (water barrels, catchers, pumps): the one-slot liquid inventory, the drain onto
//! fluid consumers (`UpdateDrainAmount` / `DeductFuel`) and the energy it reports. Pushing into
//! other containers: `liquid_push`. The host mirrors [`Liquid::item`] into its ItemContainer
//! whenever [`Liquid::dirty`] is set, and reports player moves through [`set_item`].

use crate::base;
use crate::graph::{Io, ON, Send};
use crate::kind::Kind;
use crate::trace::{flag, traced};
use crate::virt;

/// `inventory.itemList[0]`: a liquid by shortname.
#[derive(Debug, Clone, PartialEq)]
pub struct Item {
    pub short: String,
    pub amount: i32,
    /// `Item.Remove()` queued (ItemManager removes it, and calls `OnItemAddedOrRemoved`, later).
    pub removing: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Liquid {
    pub item: Option<Item>,
    /// `inventory.maxStackSize` (liquids stack to it: their `stackable` is int.MaxValue).
    pub max_stack: i32,
    /// `ValidItems` shortnames (empty: any liquid).
    pub valid_items: Vec<String>,
    pub default_liquid: Option<String>,
    pub starting_amount: i32,
    pub autofill_outputs: bool,
    pub autofill_tick_rate: f32,
    pub autofill_tick_amount: i32,
    pub max_output_flow: i32,
    pub current_drain_amount: i32,
    /// `connectedList` / `pushTargets` (HashSets never removed from but cleared: insertion order).
    pub connected_list: Vec<u64>,
    pub push_targets: Vec<u64>,
    /// `TimeUntil waterTransferStartTime` / `lastOutputDrainUpdate` (realtime).
    pub water_transfer_start_time: f32,
    pub last_output_drain_update: f32,
    pub pump: Option<crate::pump::Pump>,
    pub catcher: Option<crate::catcher::Catcher>,
    pub purifier: Option<crate::purifier::Purifier>,
    pub well: Option<crate::well::Well>,
    /// `inventory.onlyAllowedItems` (`onlyAllowedItem` shortname).
    pub only_allowed: Option<String>,
    /// The inventory changed since the host last mirrored it.
    pub dirty: bool,
    /// PaddlingPool (`crate::pool`).
    pub pool: bool,
    /// LiquidContainerCrude (`crate::crude`).
    pub crude: Option<crate::crude::Crude>,
    /// `considerConnectedTo` (a purifier's storage: its purifier).
    pub consider_connected_to: Option<u64>,
}

impl Default for Liquid {
    fn default() -> Self {
        Self {
            item: None,
            max_stack: 0,
            valid_items: Vec::new(),
            default_liquid: None,
            starting_amount: 0,
            autofill_outputs: false,
            autofill_tick_rate: 2.0,
            autofill_tick_amount: 2,
            max_output_flow: 6,
            current_drain_amount: 0,
            connected_list: Vec::new(),
            push_targets: Vec::new(),
            water_transfer_start_time: 0.0,
            last_output_drain_update: 0.0,
            pump: None,
            catcher: None,
            purifier: None,
            well: None,
            only_allowed: None,
            dirty: false,
            pool: false,
            crude: None,
            consider_connected_to: None,
        }
    }
}

/// port: LiquidContainer.SetConnectedTo
pub fn set_connected_to(io: &mut Io, id: u64, entity: u64) {
    crate::trace::mark("LiquidContainer.SetConnectedTo");
    lm(io, id).consider_connected_to = Some(entity);
}

/// port: LiquidContainer.ConsiderConnectedTo — IOEntity's is false.
pub fn consider_connected_to(io: &Io, id: u64, entity: u64) -> bool {
    matches!(&io.n(id).kind, Kind::Liquid(x) if x.consider_connected_to == Some(entity))
}

pub const UPDATE_DRAIN_AMOUNT: &str = "UpdateDrainAmount";
pub const UPDATE_PUSH_TARGETS: &str = "UpdatePushLiquidTargets";
pub const PUSH_LIQUID: &str = "PushLiquidThroughOutputs";
pub const DEDUCT_FUEL: &str = "DeductFuel";

pub fn l(io: &Io, id: u64) -> &Liquid {
    match &io.n(id).kind {
        Kind::Liquid(x) => x,
        k => panic!("{id} is not a LiquidContainer: {k:?}"),
    }
}

pub fn lm(io: &mut Io, id: u64) -> &mut Liquid {
    match &mut io.m(id).kind {
        Kind::Liquid(x) => x,
        k => panic!("{id} is not a LiquidContainer: {k:?}"),
    }
}

pub fn is_liquid(io: &Io, id: u64) -> bool {
    matches!(io.n(id).kind, Kind::Liquid(_))
}

/// port: LiquidContainer.GetLiquidItem — `itemList[0]`; a removing item stays until DoRemoves.
pub fn get_liquid_item(io: &Io, id: u64) -> Option<&Item> {
    crate::trace::mark("LiquidContainer.GetLiquidItem");
    l(io, id).item.as_ref()
}

/// port: LiquidContainer.HasLiquidItem
pub fn has_liquid_item(io: &mut Io, id: u64) -> bool {
    traced(io, "LiquidContainer.HasLiquidItem", Some(id), Vec::new, |io| get_liquid_item(io, id).is_some())
}

/// port: LiquidContainer.GetLiquidCount
pub fn get_liquid_count(io: &mut Io, id: u64) -> i32 {
    traced(io, "LiquidContainer.GetLiquidCount", Some(id), Vec::new, |io| {
        if !has_liquid_item(io, id) {
            return 0;
        }
        get_liquid_item(io, id).map_or(0, |i| i.amount)
    })
}

/// `ItemContainer.CanAcceptItem(null, item, 0)` for a liquid item of `amount` (`allowedContents`
/// = Liquid on every ported container): `canAcceptItem` (LiquidContainer's `ValidItems`, or
/// LiquidContainerCrude's), then `onlyAllowedItems`.
pub fn accepts(io: &mut Io, id: u64, short: &str, amount: i32) -> bool {
    let delegate = if crate::crude::is_crude(io, id) {
        crate::crude::can_accept_item(io, id, short, amount)
    } else {
        let x = l(io, id);
        x.valid_items.is_empty() || x.valid_items.iter().any(|s| s == short)
    };
    delegate && l(io, id).only_allowed.as_ref().is_none_or(|o| o == short)
}

/// `inventory.AddItem(def, amount)` (LimitStack.Existing, one slot): onto a stack of the same
/// liquid up to `maxStackSize`, else a new item when the slot is free (`OnItemAddedOrRemoved`).
pub fn add_item(io: &mut Io, id: u64, short: &str, amount: i32) {
    if amount == 0 {
        return;
    }
    let x = lm(io, id);
    x.dirty = true;
    match x.item.as_mut() {
        Some(i) if i.short == short => {
            if i.amount < x.max_stack {
                i.amount = (i.amount + amount).min(x.max_stack);
            }
        }
        Some(_) => {}
        None => {
            x.item = Some(Item { short: short.to_string(), amount, removing: false });
            item_added_or_removed(io, id, true);
        }
    }
}

/// The host's inventory changed under a player (looting, drinking, a jug): `item` is the new
/// slot 0; `OnItemAddedOrRemoved` when it appeared or went.
pub fn set_item(io: &mut Io, id: u64, item: Option<(String, i32)>) {
    let x = lm(io, id);
    let had = x.item.is_some();
    x.item = item.map(|(short, amount)| Item { short, amount, removing: false });
    let has = x.item.is_some();
    if had != has {
        item_added_or_removed(io, id, has);
    }
}

/// `ItemManager.DoRemoves` for queued `Item.Remove()`s (call once per frame).
pub fn do_removes(io: &mut Io) {
    let ids: Vec<u64> = io.nodes.of(|k| matches!(k, Kind::Liquid(_))).filter(|n| matches!(&n.kind, Kind::Liquid(x) if x.item.as_ref().is_some_and(|i| i.removing))).map(|n| n.id).collect();
    for id in ids {
        lm(io, id).item = None;
        lm(io, id).dirty = true;
        item_added_or_removed(io, id, false);
    }
}

/// `Item.Remove()`.
pub fn remove_item(io: &mut Io, id: u64) {
    // Item.Remove: amount 0 too (the item stays in the list until DoRemoves)
    if let Some(i) = lm(io, id).item.as_mut() {
        i.removing = true;
        i.amount = 0;
    }
}

/// The node's own `OnItemAddedOrRemoved` (a pool's, a well's and a crude tank's run LiquidContainer's first).
fn item_added_or_removed(io: &mut Io, id: u64, added: bool) {
    if l(io, id).pool {
        crate::pool::on_item_added_or_removed(io, id, added);
    } else if l(io, id).well.is_some() {
        crate::well::on_item_added_or_removed(io, id, added);
    } else if crate::crude::is_crude(io, id) {
        crate::crude::on_item_added_or_removed(io, id, added);
    } else {
        on_item_added_or_removed(io, id, added);
    }
}

/// port: LiquidContainer.OnItemAddedOrRemoved
pub fn on_item_added_or_removed(io: &mut Io, id: u64, added: bool) {
    traced(io, "LiquidContainer.OnItemAddedOrRemoved", Some(id), || vec![("added", flag(added))], |io| {
        update_on_flag(io, id);
        base::mark_dirty_force_update_outputs(io, id);
        io.invoke_in(id, UPDATE_DRAIN_AMOUNT, 0.1);
        for c in l(io, id).connected_list.clone() {
            if io.nodes.get(&c).is_some_and(|n| !n.destroyed) {
                base::send_changed_to_root(io, c, true);
            }
        }
        if has_liquid_item(io, id) && l(io, id).autofill_outputs {
            io.invoke_in(id, UPDATE_PUSH_TARGETS, 0.1);
        }
        if added {
            let t = io.clock.time;
            lm(io, id).water_transfer_start_time = t + 10.0;
        }
    });
    if virt::powered_purifier(l(io, id)) {
        crate::purifier::on_item_added_or_removed(io, id, added);
    }
}

/// port: LiquidContainer.UpdateOnFlag — On while slot 0 holds liquid.
pub fn update_on_flag(io: &mut Io, id: u64) {
    crate::trace::mark("LiquidContainer.UpdateOnFlag");
    let on = l(io, id).item.as_ref().is_some_and(|i| i.amount > 0);
    io.flags_scope(id, Some(Send::Update), |io| io.m(id).set(ON, on));
}

/// port: LiquidContainer.GetCurrentEnergy
pub fn get_current_energy(io: &mut Io, id: u64) -> i32 {
    traced(io, "LiquidContainer.GetCurrentEnergy", Some(id), Vec::new, |io| base::clamp(get_liquid_count(io, id), 0, l(io, id).max_output_flow))
}

/// port: LiquidContainer.CalculateCurrentEnergy
pub fn calculate_current_energy(io: &mut Io, id: u64, amount: i32, slot: i32) -> i32 {
    let args = || vec![("inputAmount", crate::trace::int(amount)), ("inputSlot", crate::trace::int(slot))];
    traced(io, "LiquidContainer.CalculateCurrentEnergy", Some(id), args, |io| {
        if !has_liquid_item(io, id) { base::calculate_current_energy(io, id, amount, slot) } else { virt::get_current_energy(io, id) }
    })
}

/// port: LiquidContainer.UpdateOutputs — the base pass, then (at most every 0.2 s real time) the
/// drains are dropped and recounted 0.1 s later.
pub fn update_outputs(io: &mut Io, id: u64) {
    traced(io, "LiquidContainer.UpdateOutputs", Some(id), Vec::new, |io| {
        base::update_outputs(io, id);
        let rt = io.clock.realtime;
        if rt - l(io, id).last_output_drain_update >= 0.2 {
            lm(io, id).last_output_drain_update = rt;
            clear_drains(io, id);
            io.invoke_in(id, UPDATE_DRAIN_AMOUNT, 0.1);
        }
    })
}

/// port: LiquidContainer.OnCircuitChanged (+ RefreshDrainsAndPushTargets)
pub fn on_circuit_changed(io: &mut Io, id: u64, force: bool) {
    traced(io, "LiquidContainer.OnCircuitChanged", Some(id), || vec![("forceUpdate", flag(force))], |io| {
        base::on_circuit_changed(io, id, force);
        refresh_drains_and_push_targets(io, id);
    })
}

/// port: LiquidContainer.RefreshDrainsAndPushTargets (also `OnOutputDisconnected`'s)
pub fn refresh_drains_and_push_targets(io: &mut Io, id: u64) {
    crate::trace::mark("LiquidContainer.RefreshDrainsAndPushTargets");
    clear_drains(io, id);
    io.invoke_in(id, UPDATE_DRAIN_AMOUNT, 0.1);
    if l(io, id).autofill_outputs && has_liquid_item(io, id) {
        io.invoke_in(id, UPDATE_PUSH_TARGETS, 0.1);
    }
}

/// port: LiquidContainer.ClearDrains
fn clear_drains(io: &mut Io, id: u64) {
    crate::trace::mark("LiquidContainer.ClearDrains");
    for c in std::mem::take(&mut lm(io, id).connected_list) {
        if io.nodes.get(&c).is_some_and(|n| !n.destroyed) {
            virt::set_fuel_type(io, c, None, None);
        }
    }
}
