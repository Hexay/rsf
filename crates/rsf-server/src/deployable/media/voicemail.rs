//! `PhoneController`'s answering machine: a telephone with a cassette in it plays the tape to whoever gets no answer and
//! keeps what they say after it.

use bevy_ecs::prelude::*;
use rsf_deploy::file_storage::Kind;
use rsf_proto::generated::protobuf::VoicemailEntry;

use super::cassette_player::cached_cassette;
use super::phone::{self, Phone, fail};
use super::{Timer, cassette, phone_book, timer};
use crate::deployable::ctx::{self, Args, ReadOr, Rpc};
use crate::deployable::signs::{decal::now_binary, signage::bytes_or_null};
use crate::entity::file_storage;
use crate::entity::rpc_server::RpcError;

fn list(world: &mut World, e: Entity) -> Option<Mut<'_, Vec<VoicemailEntry>>> {
    world.get_mut::<Phone>(e)?.filter_map_unchanged(|p| p.voicemail.as_mut())
}

/// `cachedCassette`: a mobile phone has none.
fn tape(world: &World, e: Entity) -> Option<Entity> {
    cached_cassette(world, e).filter(|_| ctx::is(world, e, "Telephone"))
}

/// port: PhoneController.MaxVoicemailSlots
#[crate::probe::hit]
fn slots(world: &World, e: Entity) -> usize {
    let n = tape(world, e).map_or(0, |c| crate::math::cast::f32_i32(cassette::field(world, c, "MaximumVoicemailSlots")));
    usize::try_from(n).unwrap_or(0)
}

/// port: PhoneController.ServerPlayAnsweringMessage — on the caller, whose `activeCallTo` did not answer.
#[crate::probe::hit]
pub fn play_answering_message(world: &mut World, caller: Entity, from: Entity) {
    let called = world.get::<Phone>(caller).and_then(|p| p.active_call).filter(|&c| world.get::<Phone>(c).is_some());
    let Some((called, tape)) = called.and_then(|c| Some((c, tape(world, c)?))) else {
        phone::on_dial_failed(world, caller, fail::TIMED_OUT);
        return;
    };
    let audio = cassette::record(world, tape).map_or(0, |c| c.audio_id);
    let content = if audio == 0 { cassette::sound_content_id(world, tape) } else { 0 };
    let number = world.get::<Phone>(called).map_or(0, |p| p.number);
    let has_slot = i32::from(slots(world, from) > 0);
    let args = Args::new().u64(ctx::net_id(world, tape)).u32(audio).u32(content).i32(has_slot).i32(number);
    ctx::rpc_group(world, caller, "ClientPlayAnsweringMessage", args);
    let length = cassette::field(world, tape, "MaxCassetteLength");
    ctx::invoke(world, caller, timer(Timer::PhoneTriggerTimeOut), length);
}

/// port: PhoneController.ServerSendVoicemail
#[crate::probe::hit]
pub fn send(world: &mut World, rpc: &Rpc) -> Result<(), RpcError> {
    let mut r = rpc.read();
    let data = bytes_or_null(&mut r, rpc)?;
    let number = r.i32().or_kick(rpc)?;
    let Some((to, tape)) = phone_book::telephone(world, number).and_then(|t| Some((t, tape(world, t)?))) else {
        return Ok(());
    };
    if let Some(ogg) = data.filter(|d| cassette::is_ogg_valid(world, d, tape)) {
        let name = world.get::<crate::entity::player::Player>(rpc.player).map(|p| p.name.clone());
        save(world, to, &ogg, name.unwrap_or_default());
    }
    Ok(())
}

/// port: PhoneController.SaveVoicemail — the oldest ones make room.
#[crate::probe::hit]
fn save(world: &mut World, e: Entity, ogg: &[u8], player_name: String) {
    let audio_id = file_storage::store(world, e, ogg, Kind::Ogg, 0);
    let entry = VoicemailEntry { audio_id, user_name: Some(player_name), timestamp: now_binary(world) };
    let slots = slots(world, e);
    let Some(mut p) = world.get_mut::<Phone>(e) else { return };
    let all = p.voicemail.get_or_insert_with(Vec::new);
    all.push(entry);
    let old: Vec<VoicemailEntry> = all.drain(..all.len().saturating_sub(slots)).collect();
    for v in old {
        file_storage::remove(world, e, v.audio_id, Kind::Ogg);
    }
    ctx::update(world, e);
}

/// port: PhoneController.ServerPlayVoicemail
#[crate::probe::hit]
pub fn play(world: &mut World, rpc: &Rpc) -> Result<(), RpcError> {
    if tape(world, rpc.target).is_some() {
        let id = rpc.read().u32().or_kick(rpc)?;
        ctx::rpc_group(world, rpc.target, "ClientToggleVoicemail", Args::new().i32(1).u32(id));
    }
    Ok(())
}

/// port: PhoneController.ServerStopVoicemail
#[crate::probe::hit]
pub fn stop(world: &mut World, rpc: &Rpc) -> Result<(), RpcError> {
    ctx::rpc_group(world, rpc.target, "ClientToggleVoicemail", Args::new().i32(0).i32(0));
    Ok(())
}

/// port: PhoneController.ServerDeleteVoicemail — without a `savedVoicemail` list vanilla throws: the caller is kicked.
#[crate::probe::hit]
pub fn delete(world: &mut World, rpc: &Rpc) -> Result<(), RpcError> {
    let id = rpc.read().u32().or_kick(rpc)?;
    phone::ensure(world, rpc.target);
    let mut all = list(world, rpc.target).ok_or_else(|| rpc.err())?;
    let Some(at) = all.iter().position(|v| v.audio_id == id) else { return Ok(()) };
    all.remove(at);
    file_storage::remove(world, rpc.target, id, Kind::Ogg);
    ctx::update(world, rpc.target);
    Ok(())
}

/// port: PhoneController.DeleteAllVoicemail
#[crate::probe::hit]
pub fn delete_all(world: &mut World, e: Entity) {
    let all = world.get_mut::<Phone>(e).and_then(|mut p| p.voicemail.take());
    for v in all.unwrap_or_default() {
        file_storage::remove(world, e, v.audio_id, Kind::Ogg);
    }
}
