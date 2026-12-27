//! `BaseFishingRod.CatchProcessBudgeted`'s end: the catch goes to the player, the line comes in 6 s later.
//! Vanilla's Steam stats and `CheckCatchAllAchievement` (with its `LoadFish` draw) are behind
//! `GameInfo.HasAchievements`, an official server's; `Analytics` sends nothing to clients.

use bevy_ecs::prelude::*;

use super::catch::Line;
use super::overfished::fish_area;
use super::{CatchState, bobber, rod_mut};
use crate::deployable::ctx::{Args, rpc_group};
use crate::entity::NetIndex;
use crate::entity::bounds::position;
use crate::entity::inventory::PlayerInventory;
use crate::entity::invoke::Invoke;
use crate::entity::invoke_lockstep::{cancel, invoke};
use crate::entity::world_item::WorldItem;
use crate::gather::give::{GiveReason, create, give_item};
use crate::item::Item;
use crate::truth::ItemDefinitions;
use crate::truth::usernames::RandomUsernames;

/// `ItemOwnershipPhrases.Fishing.token`.
const OWNERSHIP: &str = "ownership.fished";
const SIGNAL_ALT_ATTACK: i32 = 1;
const RESET_AFTER: f32 = 6.0;

pub fn land(world: &mut World, rod: Entity, line: &Line, target: i32) {
    rod_mut(world, rod).state = CatchState::Caught;
    give(world, line.player, target);
    let junk = world.resource::<ItemDefinitions>().get(target).and_then(|d| d.fishable.as_ref()).is_none_or(|f| f.is_junk);
    if !junk && let Some(at) = position(world, line.bobber) {
        fish_area(world, at);
    }
    rpc_group(world, rod, "Client_OnCaughtFish", Args::new().i32(target));
    crate::entity::rpc::signal_broadcast_no_arg(world, line.player, SIGNAL_ALT_ATTACK, 0);
    invoke(world, rod, Invoke::FishingResetLine, RESET_AFTER);
    bobber::kill(world, line.bobber);
    rod_mut(world, rod).bobber = 0;
    cancel(world, rod, Invoke::CatchProcess);
}

fn give(world: &mut World, player: Entity, target: i32) {
    let Some(mut item) = create(world, target, 1) else { return };
    crate::item_create::set_ownership_by(world, &mut item, player, OWNERSHIP);
    let uid = item.uid;
    give_item(world, player, item, GiveReason::Crafted);
    if world.resource::<ItemDefinitions>().get(target).is_some_and(|d| d.shortname == "skull.human") {
        let n = crate::rand::range_int(world, "BaseFishingRod.CatchProcessBudgeted", 0, 1000);
        let name = world.get_resource::<RandomUsernames>().map(|u| u.get(u64::from(n.cast_unsigned())).to_owned());
        with_given(world, player, uid, |i| i.unmodelled.get_or_insert_default().name = name);
    }
}

/// The item `uid` where `GiveItem` left it: with the player, or dropped at full pockets.
fn with_given(world: &mut World, player: Entity, uid: u64, set: impl FnOnce(&mut Item)) {
    if let Some(mut inv) = world.get_mut::<PlayerInventory>(player)
        && let Some(item) = crate::loot::nested::item_mut(&mut inv.containers, uid)
    {
        set(item);
        return;
    }
    let holds = |e: &Entity| world.get::<WorldItem>(*e).is_some_and(|w| w.0.uid == uid);
    let dropped = world.resource::<NetIndex>().0.values().copied().find(holds);
    if let Some(mut w) = dropped.and_then(|e| world.get_mut::<WorldItem>(e)) {
        set(&mut w.0);
    }
}
