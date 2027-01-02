//! Boomboxes (`BoomBox` on `DeployableBoomBox`, `HeldBoomBox`, `ModularCarRadio`), megaphones,
//! microphone stands and instruments.

use bevy_ecs::prelude::*;
use crate::math::cast::MonoClamp;
use rsf_proto::generated::protobuf::{BoomBox as ProtoBoomBox, Entity as ProtoEntity, MicrophoneStand};

use super::stations::{BoomBox, boom_box, is_station_valid};
use super::{Timer, timer};
use crate::base::flags::{ON, RESERVED8};
use crate::conn::convars::ConsoleVars;
use crate::deployable::ctx::{self, Args, ReadOr, Rpc};
use crate::entity::rpc_server::RpcError;
use crate::entity::save::SaveInfo;
use crate::entity::saved::Restored;
use crate::entity::sync_vars;

/// `DeployableBoomBox.MinVolume` / `MaxVolume` / `VolumeStep` (consts).
const VOLUME: (f32, f32, f32) = (0.2, 1.0, 0.2);

fn is_static_box(world: &World, e: Entity) -> bool {
    ctx::is(world, e, "DeployableBoomBox")
        && ctx::prefab(world, e).is_some_and(|p| p.path.to_ascii_lowercase().ends_with("/boombox.static.prefab"))
}

/// `BoomBox.ConditionLossRate`, by prefab (the component's fields are not in the truth dump).
fn condition_loss_rate(world: &World, e: Entity) -> f32 {
    if ctx::is(world, e, "ModularCarRadio") {
        0.25
    } else if ctx::is(world, e, "DeployableBoomBox") && !is_static_box(world, e) {
        0.0
    } else {
        0.025
    }
}

fn volume_layout(b: &[u8]) -> Option<Vec<std::ops::Range<usize>>> {
    (b.len() >= 4).then(|| std::iter::once(0..4).collect())
}

fn volume(world: &World, e: Entity) -> f32 {
    sync_vars::bytes(world, e).and_then(|b| b.get(..4)?.try_into().ok()).map_or(VOLUME.1, f32::from_le_bytes)
}

crate::probe::inventory::submit! {
    crate::watch::Field {
        path: "__sync_Volume",
        read: |w, e| ctx::is(w, e, "DeployableBoomBox").then(|| crate::probe::V::F32(volume(w, e))),
        set: Some(|w, e, v| {
            let v = <f32 as crate::vector::FromValue>::from_value(v).ok_or_else(|| format!("not a float: {v}"))?;
            let b = sync_vars::bytes_mut(w, e).filter(|b| b.len() >= 4).ok_or("no sync vars")?;
            b[..4].copy_from_slice(&v.to_le_bytes());
            Ok(())
        }),
    }
}

/// `MicrophoneStand.currentSpeechMode`.
#[derive(Component, Debug, Clone, Copy, Default)]
pub struct SpeechMode(pub i32);

/// port: DeployableBoomBox.ServerInit — a static boombox is powered (`Reserved8`).
#[crate::probe::hit]
pub fn server_init(world: &mut World, e: Entity) {
    if is_static_box(world, e) {
        ctx::set(world, e, RESERVED8, true);
    }
    if ctx::is(world, e, "DeployableBoomBox")
        && let Some(mut rec) = world.get_mut::<Restored>(e)
        && let Some(b) = rec.0.base_entity.as_deref_mut()
        && b.sync_vars.as_ref().is_none_or(|v| v.len() < 4)
    {
        b.sync_vars = Some(VOLUME.1.to_le_bytes().to_vec());
    }
}

/// port: BoomBox.ServerTogglePlay(RPCMessage,bool) — `bypassPower`: a deployed box needs power (none
/// without a circuit, so it never reads the argument); held boxes and car radios play.
#[crate::probe::hit]
pub fn toggle_play(world: &mut World, rpc: &Rpc) -> Result<(), RpcError> {
    let e = rpc.target;
    let powered = ctx::has(world, e, RESERVED8) || ctx::is(world, e, "HeldBoomBox") || ctx::is(world, e, "ModularCarRadio");
    if !powered {
        return Ok(());
    }
    // Stream.ReadByte: -1 past the end, never a throw.
    let play = rpc.read().u8().ok() == Some(1);
    if play && ctx::is(world, e, "DeployableBoomBox") {
        let ip = boom_box(world, e).unwrap_or_default().radio_ip;
        crate::missions::boombox::played(world, rpc.player, e, ip, is_static_box(world, e));
    }
    set_playing(world, e, play);
    Ok(())
}

/// port: BoomBox.ServerTogglePlay(bool) — `On`, and `DeductCondition` every second while on. A
/// deployed box's `On` and outputs are the IO graph's (`rsf_io::device::media::box_toggle_play`).
#[crate::probe::hit]
pub fn set_playing(world: &mut World, e: Entity, play: bool) {
    if let Some(id) = crate::io::node_id(world, e) {
        crate::io::with_io(world, |io| rsf_io::device::media::box_toggle_play(io, id, play));
        return;
    }
    if ctx::has(world, e, ON) == play {
        return;
    }
    ctx::set(world, e, ON, play);
    condition_clock(world, e, play);
}

/// `DeductCondition` every second while a box plays (`ServerTogglePlay`'s invoke part).
pub fn condition_clock(world: &mut World, e: Entity, play: bool) {
    let t = timer(Timer::BoomBoxCondition);
    let invoking = ctx::is_invoking(world, e, t);
    if play && !invoking && condition_loss_rate(world, e) > 0.0 {
        ctx::invoke_repeating(world, e, t, 1.0, 1.0);
    } else if invoking {
        ctx::cancel(world, e, t);
    }
}

/// port: BoomBox.DeductCondition → the box's HurtCallback; a car radio has none.
#[crate::probe::hit]
pub fn deduct_condition(world: &mut World, e: Entity) {
    ctx::rearm(world, e, timer(Timer::BoomBoxCondition), 1.0);
    let vars = world.get_resource::<ConsoleVars>();
    let scale = vars.and_then(|v| v.get("decay.scale")).and_then(rsf_vectors::cs_parse::single).unwrap_or(1.0);
    let amount = condition_loss_rate(world, e) * scale;
    if ctx::is(world, e, "HeldBoomBox") {
        hurt_held(world, e, amount);
    } else if ctx::is(world, e, "DeployableBoomBox") {
        hurt_deployed(world, e, amount);
    }
}

/// port: DeployableBoomBox.HurtCallback
#[crate::probe::hit]
fn hurt_deployed(world: &mut World, e: Entity, amount: f32) {
    crate::combat::hurt_call::hurt_amount(world, e, amount, crate::combat::damage::DECAY, None, true);
}

/// port: HeldBoomBox.HurtCallback — a sleeping owner stops it, else the item wears.
#[crate::probe::hit]
fn hurt_held(world: &mut World, e: Entity, amount: f32) {
    let asleep = crate::entity::held::owner_player(world, e)
        .and_then(|o| world.get::<crate::entity::player::Player>(o))
        .is_some_and(|p| p.has(crate::entity::player::flags::SLEEPING));
    if asleep {
        set_playing(world, e, false);
    } else {
        lose_item_condition(world, e, amount);
    }
}

/// `GetOwnerItem()?.LoseCondition(amount)` on a held entity: a whole-point change dirties its
/// container.
fn lose_item_condition(world: &mut World, held: Entity, amount: f32) {
    crate::entity::held::owner_item_lose_condition(world, held, amount);
}

/// port: BoomBox.Server_UpdateRadioIP — a station of the server's: who set it, its address, playback off.
#[crate::probe::hit]
pub fn update_radio_ip(world: &mut World, rpc: &Rpc) -> Result<(), RpcError> {
    let url = rpc.read().game_string(256).or_kick(rpc)?;
    if !is_station_valid(world, &url) {
        return Ok(());
    }
    let assigned_by = ctx::userid(world, rpc.player);
    world.entity_mut(rpc.target).insert(BoomBox { radio_ip: url.clone(), assigned_by });
    ctx::rpc_group(world, rpc.target, "OnRadioIPChanged", Args::new().string(&url));
    if ctx::has(world, rpc.target, ON) {
        set_playing(world, rpc.target, false);
    }
    Ok(())
}

/// port: DeployableBoomBox.Server_UpdateVolume — only while playing; the `Volume` sync var.
#[crate::probe::hit]
pub fn update_volume(world: &mut World, rpc: &Rpc) -> Result<(), RpcError> {
    if !ctx::has(world, rpc.target, ON) {
        return Ok(());
    }
    let up = rpc.read().bool().or_kick(rpc)?;
    let old = volume(world, rpc.target);
    let v = old + if up { VOLUME.2 } else { -VOLUME.2 };
    let new = ((v / VOLUME.2).round_ties_even() * VOLUME.2).mono_clamp(VOLUME.0, VOLUME.1);
    if new != old
        && let Some(b) = sync_vars::bytes_mut(world, rpc.target).filter(|b| b.len() >= 4)
    {
        b[..4].copy_from_slice(&new.to_le_bytes());
        sync_vars::queue(world, rpc.target, 0, volume_layout);
    }
    Ok(())
}

/// The megaphone `e`'s prefab field (`VoiceDamageMinFrequency`, `VoiceDamageAmount`).
fn megaphone_field(world: &World, e: Entity, name: &str) -> Option<f32> {
    ctx::prefab(world, e)?.io.as_ref()?.get(name)?.as_f64().map(|v| v as f32)
}

/// port: Megaphone.Server_ToggleBroadcasting — `On`, and `UpdateItemCondition` every 2 s from now
/// while on.
#[crate::probe::hit]
pub fn toggle_broadcasting(world: &mut World, rpc: &Rpc) -> Result<(), RpcError> {
    let on = rpc.read().i8().or_kick(rpc)? == 1;
    ctx::set(world, rpc.target, ON, on);
    let t = timer(Timer::MegaphoneCondition);
    if on {
        let Some(every) = megaphone_field(world, rpc.target, "VoiceDamageMinFrequency") else { return Ok(()) };
        if !ctx::is_invoking(world, rpc.target, t) {
            ctx::invoke_repeating(world, rpc.target, t, 0.0, every);
        }
    } else {
        ctx::cancel(world, rpc.target, t);
    }
    Ok(())
}

/// port: Megaphone.UpdateItemCondition
#[crate::probe::hit]
pub fn megaphone_condition(world: &mut World, e: Entity) {
    let (Some(amount), Some(every)) = (megaphone_field(world, e, "VoiceDamageAmount"), megaphone_field(world, e, "VoiceDamageMinFrequency")) else { return };
    lose_item_condition(world, e, amount);
    ctx::rearm(world, e, timer(Timer::MegaphoneCondition), every);
}

/// port: MicrophoneStand.SetMode — only its mounted player.
#[crate::probe::hit]
pub fn set_mode(world: &mut World, rpc: &Rpc) -> Result<(), RpcError> {
    if crate::vehicle::mount::mounted_on(world, rpc.target) != Some(rpc.player) {
        return Ok(());
    }
    let mode = rpc.read().i32().or_kick(rpc)?;
    if world.get::<SpeechMode>(rpc.target).map_or(0, |m| m.0) != mode {
        world.entity_mut(rpc.target).insert(SpeechMode(mode));
        ctx::update(world, rpc.target);
    }
    Ok(())
}

/// port: InstrumentTool.Server_PlayNote — the owner's played-note stats, then `Client_PlayNote`
/// to the group.
/// port: StaticInstrument.Server_PlayNote — the same for the mounted player.
#[crate::probe::hit]
pub fn play_note(world: &mut World, rpc: &Rpc) -> Result<(), RpcError> {
    let mut r = rpc.read();
    let (note, kind, octave) = (r.i32().or_kick(rpc)?, r.i32().or_kick(rpc)?, r.i32().or_kick(rpc)?);
    let velocity = r.f32().or_kick(rpc)?;
    let player = if ctx::is(world, rpc.target, "StaticInstrument") {
        crate::vehicle::mount::mounted_on(world, rpc.target)
    } else {
        crate::entity::held::owner_player(world, rpc.target)
    };
    process_server_played_note(world, rpc.target, player);
    let args = Args::new().i32(note).i32(kind).i32(octave).f32(velocity);
    ctx::rpc_group(world, rpc.target, "Client_PlayNote", args);
    Ok(())
}

/// port: InstrumentKeyController.ProcessServerPlayedNote — the binding's note stat, then
/// `played_notes` (Steam and Life).
#[crate::probe::hit]
fn process_server_played_note(world: &mut World, instrument: Entity, for_player: Option<Entity>) {
    let Some(p) = for_player else { return };
    let prefabs = world.resource::<crate::truth::Prefabs>();
    let stat = world.get::<crate::entity::Networkable>(instrument).and_then(|n| prefabs.get(n.prefab_id)?.fields.note_played_stat.clone());
    if let Some(stat) = stat {
        crate::entity::life_story::add_life_stat(world, p, &stat, 1);
    }
    crate::entity::life_story::add_life_stat(world, p, "played_notes", 1);
}

/// port: InstrumentTool.Server_StopNote
/// port: StaticInstrument.Server_StopNote
#[crate::probe::hit]
pub fn stop_note(world: &mut World, rpc: &Rpc) -> Result<(), RpcError> {
    let mut r = rpc.read();
    let args = Args::new()
        .i32(r.i32().or_kick(rpc)?)
        .i32(r.i32().or_kick(rpc)?)
        .i32(r.i32().or_kick(rpc)?);
    ctx::rpc_group(world, rpc.target, "Client_StopNote", args);
    Ok(())
}

/// port: BoomBox.Save (the parts ours keeps).
/// port: MicrophoneStand.Save
#[crate::probe::hit]
pub fn save(world: &World, e: Entity, _info: SaveInfo, msg: &mut ProtoEntity) {
    if let Some(b) = boom_box(world, e) {
        msg.boom_box = Some(Box::new(ProtoBoomBox { radio_ip: Some(b.radio_ip), assigned_radio_by: b.assigned_by }));
    }
    if let Some(m) = world.get::<SpeechMode>(e) {
        let mut s = msg.microphone_stand.as_deref().cloned().unwrap_or_default();
        s.microphone_mode = m.0;
        msg.microphone_stand = Some(Box::new(MicrophoneStand { ..s }));
    }
}
