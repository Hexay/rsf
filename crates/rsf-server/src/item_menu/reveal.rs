//! Presents, loot bags and eggs: unwrapped, upgraded to the next tier, wrapped and opened.

use bevy_ecs::prelude::*;

use super::{Cmd, Fields, int, item_ref, single, text};
use crate::building::pay::{remove_item, use_items};
use crate::gather::give::{GiveReason, create, give_item};
use crate::item::moves::{BELT, MAIN};
use crate::item_create::set_ownership_by;
use crate::rand;
use crate::truth::ItemDefinitions;

/// `ItemOwnershipPhrases.UpgradeItem`.
const UPGRADED: &str = "ownership.upgrade_item";
/// `ItemOwnershipPhrases.Wrap`.
const WRAPPED: &str = "ownership.wrapped";

/// port: ItemModUnwrap.ServerCommand — one used, then `revealList` rolled into main, else the belt, else dropped.
#[crate::probe::hit]
pub(super) fn unwrap(world: &mut World, cmd: Cmd, fields: &Fields) {
    let Some(item) = cmd.item(world).filter(|i| i.amount > 0) else { return };
    let defs = world.resource::<ItemDefinitions>();
    let loot = defs.get(item.itemid).and_then(|d| defs.item_loot.get(&d.shortname)).cloned();
    let Some((loot, list)) = loot.and_then(|l| Some((l.unwrap_token, l.reveal?))) else {
        tracing::error!("unwrap {}: no revealList in {}", item.itemid, crate::truth::item_loot::FILE);
        return;
    };
    use_items(world, cmd.player, cmd.uid, 1);
    let tries = rand::range_int(world, "ItemModUnwrap.ServerCommand", int(fields, "minTries"), int(fields, "maxTries") + 1);
    for _ in 0..tries {
        crate::loot::spawn_items(world, &list, 0, &mut |world, mut item| {
            if !loot.is_empty() {
                set_ownership_by(world, &mut item, cmd.player, &loot);
            }
            let rest = cmd.move_into(world, item, MAIN, -1).or_else(|item| cmd.move_into(world, item, BELT, -1));
            if let Err(item) = rest {
                cmd.drop(world, item);
            }
        });
    }
    cmd.success(world, fields);
}

/// port: ItemModUpgrade.ServerCommand
#[crate::probe::hit]
pub(super) fn upgrade(world: &mut World, cmd: Cmd, fields: &Fields) {
    let needed = int(fields, "numForUpgrade");
    if cmd.item(world).is_none_or(|i| i.amount < needed) {
        return;
    }
    let chance = fields.get("upgradeSuccessChance").map_or(1.0, single);
    if rand::range(world, "ItemModUpgrade.ServerCommand", 0.0, 1.0) > chance {
        use_items(world, cmd.player, cmd.uid, int(fields, "numToLoseOnFail"));
        let at = crate::entity::bounds::eyes_position(world, cmd.player);
        return crate::combat::effects::run_at(world, text(fields, "failEffect"), at, rsf_physics::Vec3::ZERO, 0);
    }
    use_items(world, cmd.player, cmd.uid, needed);
    let made = item_ref(world, text(fields, "upgradedItem")).and_then(|id| create(world, id, int(fields, "numUpgradedItem")));
    if let Some(mut item) = made {
        set_ownership_by(world, &mut item, cmd.player, UPGRADED);
        if let Err(item) = cmd.move_into(world, item, MAIN, -1) {
            cmd.drop(world, item);
        }
    }
    cmd.success(world, fields);
}

/// port: ItemModOpenWrapped.ServerCommand — the content takes the gift's slot.
#[crate::probe::hit]
pub(super) fn open_wrapped(world: &mut World, cmd: Cmd, fields: &Fields) {
    let Some(to) = cmd.container(world) else { return };
    if cmd.item(world).is_none_or(|i| i.amount <= 0 || i.contents.as_ref().is_none_or(|c| c.slot(0).is_none())) {
        return;
    }
    let Some((mut gift, slot)) = cmd.take(world) else { return };
    let Some(content) = take_content(&mut gift) else { return };
    if let Err(content) = cmd.move_into(world, content, to, slot) {
        give_item(world, cmd.player, content, GiveReason::Generic);
    }
    remove_item(world, &gift);
    cmd.success(world, fields);
}

/// port: ItemModWrap.ServerCommand — a `wrappedDefinition` with the paper's content in the paper's slot.
#[crate::probe::hit]
pub(super) fn wrap(world: &mut World, cmd: Cmd, fields: &Fields) {
    let Some(to) = cmd.container(world) else { return };
    if cmd.item(world).is_none_or(|i| i.amount <= 0 || i.contents.as_ref().is_none_or(|c| c.slot(0).is_none())) {
        return;
    }
    let Some(gift) = item_ref(world, text(fields, "wrappedDefinition")) else { return };
    let Some((mut paper, slot)) = cmd.take(world) else { return };
    let Some(mut gift) = create(world, gift, 1) else { return };
    set_ownership_by(world, &mut gift, cmd.player, WRAPPED);
    if let (Some(content), Some(mut inside)) = (take_content(&mut paper), gift.contents.take()) {
        // MoveToContainer's failure leaves the content in the paper, which goes away with it
        if let Some(lost) = crate::loot::move_to(world, &mut inside, content) {
            remove_item(world, &lost);
        }
        gift.contents = Some(inside);
    }
    if let Err(gift) = cmd.move_into(world, gift, to, slot) {
        tracing::debug!(target: "rsf_server::validate", "wrap: gift {} found no slot", gift.uid);
    }
    remove_item(world, &paper);
    cmd.success(world, fields);
}

/// `item.contents.GetSlot(0)`, out of it.
fn take_content(item: &mut crate::item::Item) -> Option<crate::item::Item> {
    let inside = item.contents.as_mut()?;
    let uid = inside.items[inside.slot(0)?].uid;
    inside.remove(uid)
}
