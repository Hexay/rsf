//! RF devices (detonators, broadcasters, receivers, pagers) and tin-can alarms. Signals run
//! through rsf-io's RFManager (broadcasters, receivers, detonators); pagers and alarms only
//! remember their frequency.

use crate::base::flags::{RESERVED5};
use crate::math::cast::MonoClamp;
use bevy_ecs::prelude::*;

use super::can_build;
use crate::base::flags::ON;
use crate::deployable::ctx::{self, Args, ReadOr, Rpc};
use crate::entity::held::Held;
use crate::entity::rpc_server::RpcError;

/// `RFManager.reserveRangeMin/Max`.
const RESERVED_FREQS: std::ops::RangeInclusive<i32> = 4760..=4790;

/// `frequency` and `nextChangeTime` of an RF object; the detonator's item's `itemsOnCooldown` time (`rf_menu`).
#[derive(Component, Debug, Clone, Copy, Default)]
pub struct Rf {
    pub(super) frequency: i32,
    pub(super) next_change: f32,
    pub(super) menu_change: Option<f32>,
}

fn rf(world: &World, e: Entity) -> Rf {
    world.get::<Rf>(e).copied().unwrap_or_default()
}

/// port: RFManager.ClampFrequency
#[crate::probe::hit]
fn clamp(freq: i32) -> i32 {
    freq.mono_clamp(*FREQS.start(), *FREQS.end())
}

/// `RFManager.minFreq..=maxFreq`.
pub const FREQS: std::ops::RangeInclusive<i32> = 1..=999_999;

/// port: RFManager.ReserveErrorPrint
#[crate::probe::hit]
fn reserved_toast(world: &mut World, player: Entity) {
    let args = [RESERVED_FREQS.start().to_string(), RESERVED_FREQS.end().to_string()];
    crate::base::toast_args(world, player, 5, ("rf.reservedfrequency", "Channels {0} to {1} are restricted"), &args);
}

/// The 2 s `nextChangeTime` gate; `true` (and armed again) when a change may go ahead.
fn change_allowed(world: &mut World, e: Entity) -> bool {
    let now = ctx::now(world);
    let mut s = rf(world, e);
    if now < s.next_change {
        return false;
    }
    s.next_change = now + 2.0;
    world.entity_mut(e).insert(s);
    true
}

fn set_frequency(world: &mut World, e: Entity, f: i32) {
    let s = Rf { frequency: f, ..rf(world, e) };
    world.entity_mut(e).insert(s);
    if let Some(id) = crate::io::node_id(world, e) {
        crate::io::with_io(world, |io| rsf_io::rf::set_frequency(io, id, f));
    }
}

/// port: Detonator.SetPressed — the owner only; `On` (queued) and the attack / unpress effect on
/// a change.
#[crate::probe::hit]
pub fn detonator_set_pressed(world: &mut World, rpc: &Rpc) -> Result<(), RpcError> {
    if crate::entity::held::owner_player(world, rpc.target) != Some(rpc.player) {
        return Ok(());
    }
    let was = ctx::has(world, rpc.target, ON);
    let pressed = rpc.read().bool().or_kick(rpc)?;
    internal_set_pressed(world, rpc.target, pressed);
    if was != pressed {
        let fx = if pressed {
            "assets/prefabs/tools/detonator/effects/attack.prefab"
        } else {
            "assets/prefabs/tools/detonator/effects/unpress.prefab"
        };
        let zero = rsf_physics::v3(0.0, 0.0, 0.0);
        crate::combat::effects::run_on(world, fx, rpc.target, 0, zero, zero, 0, 0);
    }
    Ok(())
}

/// port: Detonator.InternalSetPressed — `On` (queued), then the detonator broadcasts on its
/// frequency while pressed (rsf-io's RFManager).
#[crate::probe::hit]
fn internal_set_pressed(world: &mut World, e: Entity, pressed: bool) {
    ctx::set(world, e, ON, pressed);
    let Some(id) = world.get::<crate::entity::Networkable>(e).map(|n| n.id.0) else { return };
    let f = rf(world, e).frequency;
    crate::io::with_io(world, |io| {
        if pressed {
            rsf_io::rf::add_broadcaster(io, f, id);
        } else {
            rsf_io::rf::remove_broadcaster(io, f, id);
        }
    });
}

/// port: Detonator.SetHeld — put away, it lets go.
#[crate::probe::hit]
pub fn detonator_set_held(world: &mut World, e: Entity, held: bool) {
    if !held && ctx::is(world, e, "Detonator") {
        internal_set_pressed(world, e, false);
    }
}

pub fn detonator_set_frequency(world: &mut World, rpc: &Rpc) -> Result<(), RpcError> {
    let freq = rpc.read().i32().or_kick(rpc)?;
    detonator_change(world, rpc.player, rpc.target, freq);
    Ok(())
}

/// port: Detonator.ServerSetFrequency(BasePlayer, int) — the owner, 2 s apart; the item keeps
/// the frequency (`instanceData.dataInt`) and loses 1 % condition, which re-sends its container.
#[crate::probe::hit]
pub(crate) fn detonator_change(world: &mut World, player: Entity, e: Entity, freq: i32) {
    if crate::entity::held::owner_player(world, e) != Some(player) || !change_allowed(world, e) {
        return;
    }
    if RESERVED_FREQS.contains(&freq) {
        return reserved_toast(world, player);
    }
    let (old, on) = (rf(world, e).frequency, ctx::has(world, e, ON));
    if let Some(id) = world.get::<crate::entity::Networkable>(e).map(|n| n.id.0) {
        crate::io::with_io(world, |io| rsf_io::rf::change_frequency(io, old, freq, id, false, on));
    }
    set_frequency(world, e, freq);
    ctx::update(world, e);
    let Some(uid) = world.get::<Held>(e).map(|h| h.item_uid) else { return };
    let max = world
        .get::<crate::entity::inventory::PlayerInventory>(player)
        .and_then(|inv| inv.containers.find(uid).and_then(|(c, i)| inv.containers.0[c].items[i].condition))
        .map(|(_, max)| max);
    let Some(mut inv) = world.get_mut::<crate::entity::inventory::PlayerInventory>(player) else { return };
    let Some((c, i)) = inv.containers.find(uid) else { return };
    inv.containers.0[c].items[i].instance_data.get_or_insert_with(Default::default).data_int = freq;
    inv.containers.0[c].dirty = true;
    if let Some(max) = max {
        crate::entity::held::item_lose_condition(world, player, uid, max * 0.01);
    }
}

/// port: RFBroadcaster.ServerSetFrequency — `playerUsable` (not the static monument one) and
/// `CanBuild`, 2 s apart; the 1 % decay hurt is not ported.
#[crate::probe::hit]
pub fn broadcaster_set_frequency(world: &mut World, rpc: &Rpc) -> Result<(), RpcError> {
    if !broadcaster_usable(world, rpc) || !change_allowed(world, rpc.target) {
        return Ok(());
    }
    let freq = clamp(rpc.read().i32().or_kick(rpc)?);
    if RESERVED_FREQS.contains(&freq) {
        reserved_toast(world, rpc.player);
        return Ok(());
    }
    set_frequency(world, rpc.target, freq);
    ctx::update(world, rpc.target);
    Ok(())
}

/// port: RFBroadcaster.CanChangeFrequency
#[crate::probe::hit]
fn broadcaster_usable(world: &World, rpc: &Rpc) -> bool {
    let fixed = ctx::prefab(world, rpc.target).is_some_and(|p| p.path.to_ascii_lowercase().contains(".static."));
    !fixed && can_build(world, rpc.player)
}

/// port: RFBroadcaster.SERVER_RequestOpenPanel — `CLIENT_OpenPanel(frequency)` to the asker.
#[crate::probe::hit]
pub fn broadcaster_open_panel(world: &mut World, rpc: &Rpc) -> Result<(), RpcError> {
    if broadcaster_usable(world, rpc) {
        open_panel(world, rpc);
    }
    Ok(())
}

fn open_panel(world: &mut World, rpc: &Rpc) {
    let f = rf(world, rpc.target).frequency;
    ctx::rpc_player(world, rpc.target, rpc.player, "CLIENT_OpenPanel", Args::new().i32(f));
}

/// port: RFReceiver.ServerSetFrequency
#[crate::probe::hit]
pub fn receiver_set_frequency(world: &mut World, rpc: &Rpc) -> Result<(), RpcError> {
    if can_build(world, rpc.player) {
        let freq = clamp(rpc.read().i32().or_kick(rpc)?);
        set_frequency(world, rpc.target, freq);
        ctx::update(world, rpc.target);
    }
    Ok(())
}

/// port: RFReceiver.SERVER_RequestOpenPanel
#[crate::probe::hit]
pub fn receiver_open_panel(world: &mut World, rpc: &Rpc) -> Result<(), RpcError> {
    if can_build(world, rpc.player) {
        open_panel(world, rpc);
    }
    Ok(())
}

/// port: PagerEntity.ServerSetFrequency — `CanBuild`, 2 s apart, an immediate update.
#[crate::probe::hit]
pub fn pager_set_frequency(world: &mut World, rpc: &Rpc) -> Result<(), RpcError> {
    if !can_build(world, rpc.player) || !change_allowed(world, rpc.target) {
        return Ok(());
    }
    let freq = rpc.read().i32().or_kick(rpc)?;
    set_frequency(world, rpc.target, freq);
    ctx::update_now(world, rpc.target);
    Ok(())
}

/// `PagerEntity.frequency`'s initializer.
const PAGER_FREQUENCY: i32 = 55;

/// port: PagerEntity.ServerInit (+ Load: `ioEntity.genericInt1`) — the frequency; listening is
/// not ported.
#[crate::probe::hit]
pub fn pager_server_init(world: &mut World, e: Entity) {
    if !ctx::is(world, e, "PagerEntity") {
        return;
    }
    let saved = world.get::<crate::persist::load::SavedRecord>(e).and_then(|r| r.0.io_entity.as_ref().map(|io| io.generic_int1));
    let s = Rf { frequency: saved.unwrap_or(PAGER_FREQUENCY), ..rf(world, e) };
    world.entity_mut(e).insert(s);
}

/// port: PagerEntity.Save — `ioEntity.genericInt1` = the frequency (network and disk).
#[crate::probe::hit]
pub fn pager_save(world: &World, e: Entity, msg: &mut rsf_proto::generated::protobuf::Entity) {
    if ctx::is(world, e, "PagerEntity") {
        msg.io_entity.get_or_insert_default().generic_int1 = rf(world, e).frequency;
    }
}

/// port: Detonator.Save — as the pager's.
#[crate::probe::hit]
pub fn detonator_save(world: &World, e: Entity, msg: &mut rsf_proto::generated::protobuf::Entity) {
    if ctx::is(world, e, "Detonator") {
        msg.io_entity.get_or_insert_default().generic_int1 = rf(world, e).frequency;
    }
}

/// port: Detonator.Load
#[crate::probe::hit]
pub fn detonator_load(world: &mut World, e: Entity, rec: &rsf_proto::generated::protobuf::Entity) {
    if let Some(io) = rec.io_entity.as_ref().filter(|_| ctx::is(world, e, "Detonator")) {
        let s = Rf { frequency: io.generic_int1, ..rf(world, e) };
        world.entity_mut(e).insert(s);
    }
}

/// `usingPlayer` of a TinCanAlarm or a StringLights.
#[derive(Component, Debug, Clone, Copy)]
pub struct ArmingPlayer(pub(super) Entity);

/// port: TinCanAlarm.PlayerStartsArming — unless in use.
/// TODO(exact): `ServerOnWireDeploying` (a player who leaves stops arming).
#[crate::probe::hit]
pub(super) fn player_starts_arming(world: &mut World, can: Entity, player: Entity) {
    if ctx::has(world, can, RESERVED5) {
        return;
    }
    world.entity_mut(can).insert(ArmingPlayer(player));
    ctx::set(world, can, RESERVED5, true);
    ctx::rpc_player(world, can, player, "CLIENT_StartArming", Args::new());
}

/// port: TinCanAlarm.PlayerStopsArming
#[crate::probe::hit]
pub(super) fn player_stops_arming(world: &mut World, can: Entity, player: Entity) {
    world.entity_mut(can).remove::<ArmingPlayer>();
    ctx::set(world, can, RESERVED5, false);
    ctx::rpc_player(world, can, player, "CLIENT_StopArming", Args::new());
}

/// port: TinCanAlarm.SERVER_StartArming
#[crate::probe::hit]
pub fn start_arming(world: &mut World, rpc: &Rpc) -> Result<(), RpcError> {
    if can_build(world, rpc.player) {
        player_starts_arming(world, rpc.target, rpc.player);
    }
    Ok(())
}

/// port: TinCanAlarm.SERVER_StopArming — the arming player only.
#[crate::probe::hit]
pub fn stop_arming(world: &mut World, rpc: &Rpc) -> Result<(), RpcError> {
    let using = world.get::<ArmingPlayer>(rpc.target).map(|a| a.0);
    if using == Some(rpc.player) && can_build(world, rpc.player) {
        player_stops_arming(world, rpc.target, rpc.player);
    }
    Ok(())
}
