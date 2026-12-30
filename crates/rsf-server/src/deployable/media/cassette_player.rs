//! `ICassettePlayer`: what recorders, boom boxes and telephones do when a cassette comes or goes.

use bevy_ecs::prelude::*;

use super::{Timer, cassette, sound, timer, voicemail};
use crate::base::flags::{DISABLED, ON, RESERVED1};
use crate::deployable::ctx::{self, Args};
use crate::entity::networkable_port::NetChildren;

const PLAYERS: [&str; 5] = ["DeployableBoomBox", "DeployedRecorder", "HeldBoomBox", "RecorderTool", "Telephone"];

pub fn is_player(world: &World, e: Entity) -> bool {
    PLAYERS.iter().any(|c| ctx::is(world, e, c))
}

fn is_boom_box(world: &World, e: Entity) -> bool {
    ctx::is(world, e, "DeployableBoomBox") || ctx::is(world, e, "HeldBoomBox")
}

/// `cachedCassette` of a recorder tool or a telephone: the one it was told of (`OnCassetteInserted`).
pub fn cached_cassette(world: &World, player: Entity) -> Option<Entity> {
    let id = ctx::net_id(world, player);
    let mut kids = world.get::<NetChildren>(player)?.0.iter().copied();
    kids.find(|&c| {
        cassette::is_cassette(world, c)
            && cassette::record(world, c).is_some_and(|r| r.holder.0 == id)
            && !ctx::is_invoking(world, c, timer(Timer::CassetteInserted))
    })
}

/// port: RecorderTool.OnCassetteInserted
/// port: DeployedRecorder.OnCassetteInserted
/// port: BoomBox.OnCassetteInserted
/// port: Telephone.OnCassetteInserted
#[crate::probe::hit]
pub fn on_cassette_inserted(world: &mut World, player: Entity, cassette: Entity) {
    let id = Args::new().u64(ctx::net_id(world, cassette));
    if ctx::is(world, player, "Telephone") {
        ctx::rpc_group(world, player, "ClientOnCassetteChanged", id);
        return;
    }
    ctx::rpc_group(world, player, "Client_OnCassetteInserted", id);
    if is_boom_box(world, player) {
        sound::set_playing(world, player, false);
        ctx::set(world, player, RESERVED1, true);
    }
    if !ctx::is(world, player, "RecorderTool") {
        ctx::update(world, player);
    }
}

/// port: RecorderTool.OnCassetteRemoved
/// port: DeployedRecorder.OnCassetteRemoved
/// port: BoomBox.OnCassetteRemoved
/// port: Telephone.OnCassetteRemoved
#[crate::probe::hit]
pub fn on_cassette_removed(world: &mut World, player: Entity) {
    if ctx::is(world, player, "Telephone") {
        voicemail::delete_all(world, player);
        ctx::rpc_group(world, player, "ClientOnCassetteChanged", Args::new().u64(0));
        return;
    }
    ctx::rpc_group(world, player, "Client_OnCassetteRemoved", Args::new());
    if is_boom_box(world, player) {
        sound::set_playing(world, player, false);
        ctx::set(world, player, RESERVED1, false);
    } else if ctx::is(world, player, "DeployedRecorder") {
        ctx::set(world, player, ON, false);
    }
}

/// port: HeldBoomBox.OnHeldChanged
/// port: RecorderTool.OnHeldChanged
/// — put away: it stops playing.
#[crate::probe::hit]
pub fn on_held_changed(world: &mut World, e: Entity) {
    let (tape, radio) = (ctx::is(world, e, "RecorderTool"), ctx::is(world, e, "HeldBoomBox"));
    if !(tape || radio) || !ctx::has(world, e, DISABLED) {
        return;
    }
    if radio {
        sound::set_playing(world, e, false);
    } else {
        ctx::set(world, e, ON, false);
    }
}

/// port: DeployableBoomBox.ItemFilter
/// port: DeployedRecorder.ItemFilter
/// — `ValidCassettes`: every cassette item. `None`: not one of theirs.
/// TODO(exact): a boom box's list is on its `BoomBox` component, which the truth dump lacks.
#[crate::probe::hit]
pub fn item_filter(world: &World, e: Entity, itemid: i32) -> Option<bool> {
    let theirs = ctx::is(world, e, "DeployableBoomBox") || ctx::is(world, e, "DeployedRecorder");
    theirs.then(|| crate::entity::associated::is_cassette(world, itemid))
}
