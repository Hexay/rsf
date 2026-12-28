//! `ItemMod.ServerCommand` of the item menu: unwrap, open, upgrade, wrap (`reveal`), swaps (`swap`), reload, refill,
//! frequencies, pagers and phones (`device`). No item of the build has `ItemModReveal` or `ItemModRecycleInto`.
//! TODO(exact): `ItemModConversation` "squak"; an item in a worn backpack or the open loot (`FindItemByUID`).

mod device;
mod reveal;
mod swap;
mod vector;

use bevy_ecs::prelude::*;
use serde_json::Value;

use crate::entity::bounds::eyes_position;
use crate::entity::inventory::PlayerInventory;
use crate::entity::world_item;
use crate::gather::give::place;
use crate::item::Item;
use crate::item::moves::{MoveOpts, Moving};
use crate::truth::{ItemDefinition, ItemDefinitions};
use crate::truth::item_mods::Component as Fields;

/// The item a command names and who gave it.
#[derive(Clone, Copy)]
struct Cmd {
    player: Entity,
    uid: u64,
}

/// `Item.DoRepair` on `player`'s item `uid`.
pub fn repair_carried(world: &mut World, player: Entity, uid: u64, max_loss_fraction: f32) {
    device::do_repair(world, Cmd { player, uid }, max_loss_fraction);
}

/// port: Item.ServerCommand — the menu mods, in `itemMods` order.
#[crate::probe::hit]
pub fn server_command(world: &mut World, player: Entity, uid: u64, command: &str) {
    let cmd = Cmd { player, uid };
    let Some(item) = cmd.item(world) else { return };
    let Some(def) = world.resource::<ItemDefinitions>().get(item.itemid) else { return };
    let mods = menu_mods(def);
    for at in 0..mods.len() {
        run_mod(world, cmd, &mods, at, command);
    }
}

/// An item's mods with their serialized fields, in `itemMods` order.
type Mods = Vec<(String, Fields)>;

fn menu_mods(def: &ItemDefinition) -> Mods {
    def.mods.iter().filter_map(|m| Some((m.kind.clone(), m.component.clone()?))).collect()
}

/// `mods[at].ServerCommand(item, command, player)`.
fn run_mod(world: &mut World, cmd: Cmd, mods: &Mods, at: usize, command: &str) {
    let (kind, fields) = &mods[at];
    match (kind.as_str(), command) {
        ("ItemModUnwrap" | "ItemModCrackOpen" | "ItemModOpenLootBag", "unwrap") => reveal::unwrap(world, cmd, fields),
        ("ItemModOpenWrapped", "open") => reveal::open_wrapped(world, cmd, fields),
        ("ItemModUpgrade", "upgrade_item") => reveal::upgrade(world, cmd, fields),
        ("ItemModWrap", "wrap") => reveal::wrap(world, cmd, fields),
        ("ItemModMenuOption", _) if command == text(fields, "commandName") => swap::menu_option(world, cmd, fields, mods),
        ("ItemModReload", "reload") => device::reload(world, cmd, fields),
        ("ItemModRepair", "refill") => device::refill(world, cmd, fields),
        ("ItemModSetFrequency", _) => device::set_frequency(world, cmd, fields, command),
        ("ItemModPager", _) => device::pager(world, cmd, command),
        ("ItemModAssociatedEntityMobile", _) => device::phone(world, cmd, command),
        _ => {}
    }
}

impl Cmd {
    fn item(self, world: &World) -> Option<Item> {
        world.get::<PlayerInventory>(self.player)?.containers.item(self.uid).cloned()
    }

    /// `item.parent`'s index.
    fn container(self, world: &World) -> Option<usize> {
        world.get::<PlayerInventory>(self.player)?.containers.find(self.uid).map(|(c, _)| c)
    }

    /// `f` on the item, then its `MarkDirty`.
    fn edit(self, world: &mut World, f: impl FnOnce(&mut Item)) {
        let Some(mut inv) = world.get_mut::<PlayerInventory>(self.player) else { return };
        let Some((c, i)) = inv.containers.find(self.uid) else { return };
        f(&mut inv.containers.0[c].items[i]);
        inv.containers.0[c].dirty = true;
    }

    /// `item.RemoveFromContainer()`, with the `position` it had (`remove` clears it).
    fn take(self, world: &mut World) -> Option<(Item, i32)> {
        let mut inv = world.get_mut::<PlayerInventory>(self.player)?;
        let (c, i) = inv.containers.find(self.uid)?;
        let slot = inv.containers.0[c].items[i].position;
        Some((inv.containers.0[c].remove(self.uid)?, slot))
    }

    /// `successEffect` at the player's eyes.
    fn success(self, world: &mut World, fields: &Fields) {
        let at = eyes_position(world, self.player);
        crate::combat::effects::run_at(world, text(fields, "successEffect"), at, rsf_physics::Vec3::ZERO, 0);
    }

    /// `item.MoveToContainer` of a loose item into one of the player's containers; what does not fit comes back.
    fn move_into(self, world: &mut World, item: Item, container: usize, slot: i32) -> Result<(), Item> {
        place(world, self.player, item, |c, defs, item| {
            c.move_to_container(defs, Moving::Loose(item), container, slot, MoveOpts::default()).map(drop)
        })
    }

    /// `item.Drop(player.GetDropPosition(), player.GetDropVelocity())`.
    fn drop(self, world: &mut World, item: Item) {
        let at = eyes_position(world, self.player).into();
        let velocity = crate::item_physics::velocity::player_drop(world, self.player);
        world_item::drop_moving(world, item, at, velocity);
    }
}

fn text<'a>(f: &'a Fields, key: &str) -> &'a str {
    f.get(key).and_then(Value::as_str).unwrap_or_default()
}

fn int(f: &Fields, key: &str) -> i32 {
    f.get(key).and_then(Value::as_i64).and_then(|v| i32::try_from(v).ok()).unwrap_or_default()
}

fn single(v: &Value) -> f32 {
    v.as_f64().unwrap_or_default() as f32
}

/// The item an `item:<shortname>` reference names.
fn item_ref(world: &World, r: &str) -> Option<i32> {
    world.resource::<ItemDefinitions>().by_name(crate::truth::fields::ref_name(r)).map(|d| d.itemid)
}
