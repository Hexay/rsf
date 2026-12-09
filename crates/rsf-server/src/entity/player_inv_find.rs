//! `PlayerInventory` lookups, the birthday/xmas gates and inventory radioactivity (breadth pass, unwired).

use bevy_ecs::prelude::*;

use super::inventory::PlayerInventory;
use crate::item::Item;
use crate::item::moves::{BELT, MAIN, WEAR};

/// `containerMain`, `containerBelt`, `containerWear`: the search order of the finders below.
const ORDER: [usize; 3] = [MAIN, BELT, WEAR];

fn first(inv: &PlayerInventory, hit: impl Fn(&Item) -> bool) -> Option<&Item> {
    // TODO(exact): needs Item.IsValid (ours drops removed items at once, so every listed one is valid).
    ORDER.iter().find_map(|&c| inv.containers.0[c].items.iter().find(|i| hit(i)))
}

/// port: PlayerInventory.FindItemByItemID(Int32)
#[crate::probe::hit]
pub fn find_item_by_item_id(world: &World, player: Entity, id: i32) -> Option<&Item> {
    // TODO(exact): needs ItemContainer.FindItemByItemID (this is its first-match loop).
    first(world.get::<PlayerInventory>(player)?, |i| i.itemid == id)
}

/// port: PlayerInventory.FindItemByItemName
#[crate::probe::hit]
pub fn find_item_by_item_name<'a>(world: &'a World, player: Entity, name: &str) -> Option<&'a Item> {
    // TODO(exact): needs ItemContainer.FindItemByItemName (definition by shortname, then first match).
    let id = world.resource::<crate::truth::ItemDefinitions>().by_name(name)?.itemid;
    first(world.get::<PlayerInventory>(player)?, |i| i.itemid == id)
}

/// port: PlayerInventory.GetAllItems — main, belt, wear (the list's count is its `len`).
#[crate::probe::hit]
pub fn get_all_items(inv: &PlayerInventory) -> Vec<&Item> {
    ORDER.iter().flat_map(|&c| inv.containers.0[c].items.iter()).collect()
}

/// port: PlayerInventory.AddBackpackContentsToList
#[crate::probe::hit]
pub fn add_backpack_contents_to_list<'a>(inv: &'a PlayerInventory, items: &mut Vec<&'a Item>) {
    if let Some(contents) = crate::item::take::backpack_with_inventory(&inv.containers).and_then(|b| b.contents.as_deref()) {
        items.extend(contents.items.iter());
    }
}

/// `PlayerInventory`'s statics behind `IsBirthday` (`forceBirthday`, `nextCheckTime`,
/// `wasBirthday`), kept on `Persist`.
#[derive(Debug, Clone, Copy, Default)]
pub struct BirthdayCheck {
    pub force_birthday: bool,
    pub next_check_time: f32,
    pub was_birthday: bool,
}

/// port: PlayerInventory.IsBirthday — 7–16 December, re-read once a minute.
/// `today` is `DateTime.Now`'s (month, day) ([`vanilla_today`]; `None`: not a birthday).
#[crate::probe::hit]
pub fn is_birthday(world: &mut World, today: Option<(u32, u32)>) -> bool {
    let time = crate::determinism::start::time(world);
    let Some(mut p) = world.get_resource_mut::<crate::persist::Persist>() else { return false };
    let c = &mut p.birthday;
    if c.force_birthday {
        return true;
    }
    if time < c.next_check_time {
        return c.was_birthday;
    }
    c.next_check_time = time + 60.0;
    let (month, day) = today.unwrap_or_default();
    c.was_birthday = month == 12 && (7..=16).contains(&day);
    c.was_birthday
}

/// Vanilla's `DateTime.Now` (month, day): in a replay the capture's recorded wall clock (`wall`
/// pins through `persist::epoch_now`), never the replaying machine's; `None` when the capture
/// recorded none (pre-`frames` captures, all from November) or off a live server
/// (`Persist::host_date`; tests).
/// Gotcha: `DateTime.Now` is local time; the capture hosts (and the devbox) run UTC.
pub fn vanilla_today(world: &World) -> Option<(u32, u32)> {
    let known = match world.get_resource::<crate::gather::pins::SpawnPins>() {
        Some(p) => !p.clocks.wall.is_empty(),
        None => world.get_resource::<crate::persist::Persist>().is_some_and(|p| p.host_date),
    };
    known.then(|| month_day(crate::persist::epoch_now(world)))
}

/// (month, day) of a Unix time, UTC.
pub fn month_day(unix: u32) -> (u32, u32) {
    let epoch_day = crate::plugins::effects::days_from_civil(1970, 1, 1);
    let (_, m, d) = crate::metabolism::tod::Cycle { day: epoch_day + i64::from(unix / 86_400), hour: 0.0 }.date();
    (m as u32, d as u32)
}

/// `XMas.enabled` (default false).
#[derive(Resource, Debug, Clone, Copy, Default)]
pub struct XMasEnabled(pub bool);

/// port: PlayerInventory.IsChristmas
#[crate::probe::hit]
pub fn is_christmas(world: &World) -> bool {
    world.get_resource::<XMasEnabled>().is_some_and(|x| x.0)
}

/// `inventoryRadioactivity` and `containsRadioactiveItems`.
#[derive(Component, Debug, Clone, Copy, Default)]
pub struct InventoryRadioactivity {
    pub amount: f32,
    pub contains_radioactive_items: bool,
}

/// port: PlayerInventory.CalculateInventoryRadioactivity — the three containers' radioactive
/// material summed; returns `(num, containsRadioactiveItems)`, `onRadioactivityChanged`'s args.
#[crate::probe::hit]
pub fn calculate_inventory_radioactivity(world: &mut World, player: Entity) -> (f32, bool) {
    // TODO(exact): needs ItemContainer.GetRadioactiveMaterialInContainer; 0 per container until then.
    let num = 0.0f32;
    let arg = num > 0.0;
    world.entity_mut(player).insert(InventoryRadioactivity { amount: num, contains_radioactive_items: arg });
    // TODO(exact): onRadioactivityChanged's subscribers (PlayerMetabolism) are not invoked.
    (num, arg)
}

/// port: PlayerInventory.OnItemRadiationChanged
#[crate::probe::hit]
pub fn on_item_radiation_changed(world: &mut World, player: Entity, _rads: f32) {
    calculate_inventory_radioactivity(world, player);
}

#[cfg(test)]
mod tests {
    use bevy_ecs::prelude::*;

    use super::{is_birthday, month_day};

    /// 2026-12-<d> 00:00:00 UTC, or its 23:59:59.
    fn at(d: u32, end: bool) -> u32 {
        1_796_083_200 + (d - 1) * 86_400 + if end { 86_399 } else { 0 }
    }

    fn birthday(today: Option<(u32, u32)>) -> bool {
        let mut w = World::new();
        w.insert_resource(crate::sim::SimTime::default());
        w.insert_resource(crate::persist::Persist::default());
        is_birthday(&mut w, today)
    }

    #[test]
    fn birthday_runs_7_to_16_december_on_vanillas_date() {
        assert_eq!(month_day(at(1, false)), (12, 1));
        assert_eq!(month_day(1_793_404_800), (10, 31));
        for (t, want) in [(at(6, true), false), (at(7, false), true), (at(16, true), true), (at(17, false), false), (1_793_404_800, false)] {
            assert_eq!(birthday(Some(month_day(t))), want, "{t} = {:?}", month_day(t));
        }
        assert!(!birthday(None), "an unrecorded date is no birthday");
    }
}
