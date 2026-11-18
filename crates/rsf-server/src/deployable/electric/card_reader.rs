//! Monument card readers: the swipe RPC and the effects at `audioPosition`. The node (flags,
//! `GrantCard`/`FailCard`/`CancelAccess`, reset) is rsf-io's `monument`.

use bevy_ecs::prelude::*;
use rsf_physics::{Vec3, v3};

use crate::deployable::ctx::{self, ReadOr, Rpc};
use crate::entity::rpc_server::RpcError;
use crate::entity::held::{Held, owner_item_lose_condition, owner_player};
use crate::entity::{NetId, NetIndex, Transform};

/// `audioPos`'s local position in CardReader.prefab (rsf-assets-scan `--prefab`).
const AUDIO_POS: Vec3 = v3(0.0, 1.361, 0.12);
const UP: Vec3 = v3(0.0, 1.0, 0.0);

/// `audioPosition.position`: the reader's `TransformPoint(audioPos)`.
fn audio_position(world: &World, reader: Entity) -> Vec3 {
    let Some(t) = world.get::<Transform>(reader) else { return Vec3::ZERO };
    let q = crate::math::unity::euler(v3(t.rotation.x, t.rotation.y, t.rotation.z));
    let node = crate::math::unity::transform::local(t.position.into(), q);
    crate::math::unity::transform::transform_point(&[node], AUDIO_POS)
}

/// A reader effect by its prefab field (`accessGrantedEffect`, …) at `audioPosition`; `false`:
/// not a card reader's.
pub fn run_effect(world: &mut World, reader: Entity, field: &str) -> bool {
    if !matches!(field, "accessGrantedEffect" | "accessDeniedEffect") {
        return false;
    }
    let path = ctx::prefab(world, reader).and_then(|p| p.io.as_ref()?.get(field)?.as_str().map(str::to_owned));
    if let Some(path) = path {
        let at = audio_position(world, reader);
        crate::combat::effects::run_at(world, &path, at, UP, 0);
    }
    true
}

/// The keycard's owner item `(access level, condition > 0)` when it is `player`'s.
fn keycard(world: &World, card: Entity, player: Entity) -> Option<(i32, bool)> {
    let held = world.get::<Held>(card)?;
    (owner_player(world, card)? == player).then_some(())?;
    let inv = world.get::<crate::entity::inventory::PlayerInventory>(player)?;
    let (c, i) = inv.containers.find(held.item_uid)?;
    let item = &inv.containers.0[c].items[i];
    let level = world.resource::<crate::truth::ItemDefinitions>().get(item.itemid).map_or(0, |d| d.keycard_level);
    // conditionNormalized > 0
    let usable = item.condition.is_none_or(|(c, max)| max > 0.0 && c / max > 0.0);
    Some((level, usable))
}

/// port: CardReader.ServerCardSwiped — powered, the player within 1 m (2D), no pending
/// grant/fail and not on: the swipe effect for the player, then a matching card grants after
/// 0.5 s and loses 1 condition; any other card fails after 0.5 s.
#[crate::probe::hit]
pub fn server_card_swiped(world: &mut World, rpc: &Rpc) -> Result<(), RpcError> {
    let e = rpc.target;
    let Some(id) = crate::io::node_id(world, e) else { return Ok(()) };
    let (powered, busy, level) = {
        let io = &world.resource::<crate::io::IoState>().io;
        let n = io.n(id);
        let level = match n.kind {
            // accessLevel is a scene field; ServerInit mirrors it in AccessLevel1..3 (Reserved1..3)
            rsf_io::kind::Kind::CardReader => {
                use crate::base::flags::{RESERVED1, RESERVED2, RESERVED3};
                [(RESERVED1, 1), (RESERVED2, 2), (RESERVED3, 3)].into_iter().find(|&(f, _)| ctx::has(world, e, f)).map_or(0, |(_, l)| l)
            }
            _ => return Ok(()),
        };
        let busy = io.is_invoking(id, "GrantCard") || io.is_invoking(id, "FailCard") || n.has(rsf_io::graph::ON);
        (rsf_io::biofuel::is_powered(io, id), busy, level)
    };
    let player_at = world.get::<Transform>(rpc.player).map_or(Vec3::ZERO, |t| t.position.into());
    let reader_at = world.get::<Transform>(e).map_or(Vec3::ZERO, |t| t.position.into());
    let dist = crate::events::heli::flight::distance_2d(player_at, reader_at);
    if !powered || dist > 1.0 || busy {
        tracing::debug!("card reader {id}: swipe ignored (powered {powered}, 2D distance {dist}, busy {busy})");
        return Ok(());
    }
    let uid = rpc.read().u64().or_kick(rpc)?;
    let card = world.resource::<NetIndex>().0.get(&NetId(uid)).copied().filter(|&c| ctx::is(world, c, "Keycard"));
    let swipe = ctx::prefab(world, e).and_then(|p| p.io.as_ref()?.get("swipeEffect")?.as_str().map(str::to_owned));
    if let Some(path) = swipe {
        let at = audio_position(world, e);
        let source = ctx::userid(world, rpc.player);
        crate::combat::effects::run_at(world, &path, at, UP, source);
    }
    let Some(card) = card else { return Ok(()) };
    let Some((card_level, usable)) = keycard(world, card, rpc.player) else { return Ok(()) };
    if crate::plugins::device_hooks::card_swipe(world, e, card, rpc.player) {
        return Ok(());
    }
    if card_level == level && usable {
        crate::io::with_io(world, |io| io.invoke_in(id, "GrantCard", 0.5));
        owner_item_lose_condition(world, card, 1.0);
    } else {
        crate::io::with_io(world, |io| io.invoke_in(id, "FailCard", 0.5));
    }
    Ok(())
}
