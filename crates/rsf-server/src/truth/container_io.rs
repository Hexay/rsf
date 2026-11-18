//! Inventories of entities that are no `StorageContainer`: `ContainerIOEntity` (liquid
//! containers, fog/snow machines, fridges, generators…) and the fuse boxes
//! (`ItemBasedFlowRestrictor`, `PowergridFuseBox`), from entities.json.

use serde_json::Value;

use super::fields::ref_name;
use super::items::contents;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IoKind {
    ContainerIo,
    /// `ItemBasedFlowRestrictor` / `PowergridFuseBox`: no gates but `CanInteract`, and
    /// `PlayerStoppedLooting` leaves `Open` set.
    FuseBox,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ContainerIoFields {
    pub kind: IoKind,
    /// `numSlots` (`PowergridFuseBox.fuses.Length`).
    pub num_slots: i32,
    pub loot_panel_name: String,
    pub max_stack_size: i32,
    /// `allowedContents`, 0 already turned into `Generic` (`CreateInventory`).
    pub allowed_contents: i32,
    /// `onlyAllowedItem` / `validPassthroughItems` (shortnames).
    pub allowed_items: Vec<String>,
    /// `Telephone.ValidCassettes` (shortnames): its `canAcceptItem`. TODO DeployableBoomBox's
    /// (on its `BoomBox` component, not in the dump).
    pub accept_only: Vec<String>,
    /// `LiquidContainer.startingAmount` of `defaultLiquid` (shortname).
    pub starting_liquid: Option<(String, i32)>,
    /// A type whose loot overrides are not ported ([`OWN_LOOT`]): its inventory is made (the
    /// uid, the save's `storageBox`), never opened.
    pub own_loot: bool,
}

fn i(v: &Value, key: &str, default: i32) -> i32 {
    v.get(key).and_then(Value::as_f64).map_or(default, |x| x as i32)
}

fn item(v: &Value, key: &str) -> Option<String> {
    v.get(key).and_then(Value::as_str).filter(|s| !s.is_empty()).map(|r| ref_name(r).to_owned())
}

fn allowed_contents(v: &Value) -> i32 {
    let bits = v.get("allowedContents").and_then(Value::as_str).map_or(contents::GENERIC, |s| {
        s.split(',')
            .map(str::trim)
            .map(|n| match n {
                "Generic" => contents::GENERIC,
                "Liquid" => contents::LIQUID,
                n => n.parse().unwrap_or(0),
            })
            .fold(0, |a, b| a | b)
    });
    if bits == 0 { contents::GENERIC } else { bits }
}

/// Types whose loot overrides are not ported; `IndustrialCrafter` is no `ContainerIOEntity` but
/// makes its 13-slot inventory the same way.
const OWN_LOOT: [&str; 3] = ["ModularCarGarage", "RespawnableLootFridge", "IndustrialCrafter"];

pub fn parse(v: &Value, chain: &[String]) -> Option<ContainerIoFields> {
    let is = |t: &str| chain.iter().any(|c| c == t);
    // Vending machines have `deployable::display`.
    if is("VendingMachine") {
        return None;
    }
    let own_loot = OWN_LOOT.iter().any(|t| is(t));
    let fuse = is("PowergridFuseBox");
    let kind = if is("ContainerIOEntity") || is("IndustrialCrafter") {
        IoKind::ContainerIo
    } else if fuse || is("ItemBasedFlowRestrictor") {
        IoKind::FuseBox
    } else {
        return None;
    };
    let list = |k: &str| -> Vec<String> {
        v.get(k)
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .map(|r| ref_name(r).to_owned())
            .collect()
    };
    let allowed_items = match kind {
        IoKind::ContainerIo => item(v, "onlyAllowedItem").into_iter().collect(),
        IoKind::FuseBox => list("validPassthroughItems"),
    };
    let starting = i(v, "startingAmount", 0);
    Some(ContainerIoFields {
        kind,
        num_slots: match () {
            _ if fuse => list("fuses").len() as i32,
            _ if is("IndustrialCrafter") => 13,
            _ => i(v, "numSlots", 0),
        },
        // IndustrialCrafter's field is `LootPanelName`
        loot_panel_name: item(v, "lootPanelName").or_else(|| item(v, "LootPanelName")).unwrap_or_else(|| "generic".into()),
        max_stack_size: if fuse { 1 } else { i(v, "maxStackSize", i32::from(!is("IndustrialCrafter"))) },
        allowed_contents: if fuse { contents::GENERIC } else { allowed_contents(v) },
        allowed_items,
        accept_only: if is("Telephone") { list("ValidCassettes") } else { Vec::new() },
        starting_liquid: item(v, "defaultLiquid").filter(|_| is("LiquidContainer") && starting > 0).map(|l| (l, starting)),
        own_loot,
    })
}
