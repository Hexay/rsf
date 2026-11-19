//! The `[RPC_Server]` methods `Telephone` and `MobilePhone` forward to their `PhoneController`
//! (guards differ per class and run in the dispatcher). Most need the caller to be the phone's
//! current user.

use bevy_ecs::prelude::*;
use rsf_proto::Message;

use super::phone::{self, Phone};
use crate::deployable::ctx::{self, Args, ReadOr, Rpc};
use crate::entity::rpc_server::RpcError;

/// `Telephone.MaxPhoneNameLength` / `MaxSavedNumbers`.
const MAX_NAME: usize = 30;
const MAX_SAVED: usize = 10;

fn phone(world: &mut World, rpc: &Rpc) -> Option<Phone> {
    phone::ensure(world, rpc.target);
    world.get::<Phone>(rpc.target).cloned()
}

/// The `msg.player != currentPlayer` early return most methods start with.
fn is_user(world: &mut World, rpc: &Rpc) -> bool {
    phone(world, rpc).is_some_and(|p| p.current_player == Some(rpc.player))
}

/// .NET `string.Length` (UTF-16 units).
fn utf16_len(s: &str) -> usize {
    s.encode_utf16().count()
}

fn truncate_utf16(s: &str, max: usize) -> String {
    String::from_utf16_lossy(&s.encode_utf16().take(max).collect::<Vec<_>>())
}

/// port: PhoneController.ClearCurrentUser(RPCMessage)
#[crate::probe::hit]
pub fn clear_current_user(world: &mut World, rpc: &Rpc) -> Result<(), RpcError> {
    if phone(world, rpc).is_some() {
        phone::clear_current_user(world, rpc.target);
    }
    Ok(())
}

/// port: PhoneController.SetCurrentUser
#[crate::probe::hit]
pub fn set_current_user(world: &mut World, rpc: &Rpc) -> Result<(), RpcError> {
    if phone(world, rpc).is_none() || is_user(world, rpc) {
        return Ok(());
    }
    phone::update_server_player(world, rpc.target, rpc.player);
    let state = world.get::<Phone>(rpc.target).map_or(phone::IDLE, |p| p.state);
    if matches!(state, phone::DIALING | phone::RINGING | phone::IN_PROCESS) {
        phone::server_hang_up(world, rpc.target);
    }
    Ok(())
}

/// port: PhoneController.InitiateCall
#[crate::probe::hit]
pub fn initiate_call(world: &mut World, rpc: &Rpc) -> Result<(), RpcError> {
    if !is_user(world, rpc) {
        return Ok(());
    }
    let number = rpc.read().i32().or_kick(rpc)?;
    phone::call_phone(world, rpc.target, number);
    Ok(())
}

/// port: PhoneController.AnswerPhone
#[crate::probe::hit]
pub fn answer_phone(world: &mut World, rpc: &Rpc) -> Result<(), RpcError> {
    if phone(world, rpc).is_some() {
        phone::answer(world, rpc.target, rpc.player);
    }
    Ok(())
}

/// port: PhoneController.ServerHangUp(RPCMessage)
#[crate::probe::hit]
pub fn server_hang_up(world: &mut World, rpc: &Rpc) -> Result<(), RpcError> {
    if is_user(world, rpc) {
        phone::server_hang_up(world, rpc.target);
    }
    Ok(())
}

/// port: PhoneController.RPC_UpdatePhoneName → UpdatePhoneName — 30 UTF-16 units kept.
#[crate::probe::hit]
pub fn update_phone_name(world: &mut World, rpc: &Rpc) -> Result<(), RpcError> {
    if !is_user(world, rpc) {
        return Ok(());
    }
    let name = rpc.read().game_string(256).or_kick(rpc)?;
    let name = if utf16_len(&name) > MAX_NAME { truncate_utf16(&name, MAX_NAME) } else { name };
    if let Some(mut p) = world.get_mut::<Phone>(rpc.target) {
        p.name = name;
    }
    ctx::update(world, rpc.target);
    Ok(())
}

/// port: PhoneController.Server_RequestPhoneDirectory — 12 per page, to the group.
#[crate::probe::hit]
pub fn request_phone_directory(world: &mut World, rpc: &Rpc) -> Result<(), RpcError> {
    if !is_user(world, rpc) {
        return Ok(());
    }
    let page = rpc.read().i32().or_kick(rpc)?;
    let me = world.get::<Phone>(rpc.target).map_or(0, |p| p.number);
    let dir = super::phone_book::directory(world, me, page, 12);
    let bytes = dir.to_bytes().unwrap_or_default();
    ctx::rpc_group(world, rpc.target, "ReceivePhoneDirectory", Args(bytes));
    Ok(())
}

/// port: PhoneController.Server_AddSavedNumber → AddSavedNumber (IsSavedContactValid).
#[crate::probe::hit]
pub fn add_saved_number(world: &mut World, rpc: &Rpc) -> Result<(), RpcError> {
    if !is_user(world, rpc) {
        return Ok(());
    }
    let mut r = rpc.read();
    let number = r.i32().or_kick(rpc)?;
    let name = r.game_string(256).or_kick(rpc)?;
    let len = utf16_len(&name);
    let valid = len > 0 && len <= MAX_NAME && (10_000_000..100_000_000).contains(&number);
    let Some(mut p) = world.get_mut::<Phone>(rpc.target) else { return Ok(()) };
    let saved = p.saved_numbers.get_or_insert_with(Vec::new);
    let added = saved.len() < MAX_SAVED && valid;
    if added {
        saved.push((number, name));
    }
    if added {
        ctx::update(world, rpc.target);
    }
    Ok(())
}

/// port: PhoneController.Server_RemoveSavedNumber — with no list yet vanilla's `RemoveAll` throws.
#[crate::probe::hit]
pub fn remove_saved_number(world: &mut World, rpc: &Rpc) -> Result<(), RpcError> {
    if !is_user(world, rpc) {
        return Ok(());
    }
    let number = rpc.read().u32().or_kick(rpc)?;
    let Some(mut p) = world.get_mut::<Phone>(rpc.target) else { return Ok(()) };
    // A fresh phone's list is null: vanilla NREs and kicks (oxide-ref run7, entity.spawn'd telephone).
    let Some(saved) = p.saved_numbers.as_mut() else { return Err(rpc.err()) };
    let before = saved.len();
    saved.retain(|(n, _)| i64::from(*n) != i64::from(number));
    let removed = saved.len() != before;
    if removed {
        ctx::update(world, rpc.target);
    }
    Ok(())
}

/// port: MobilePhone.Server_RequestCurrentState
#[crate::probe::hit]
pub fn request_current_state(world: &mut World, rpc: &Rpc) -> Result<(), RpcError> {
    if let Some(p) = phone(world, rpc) {
        phone::set_state_with_player(world, rpc.target, p.state);
    }
    Ok(())
}

/// port: PhoneController.ServerSendVoicemail — no phone here holds a cassette, so it is read
/// and dropped.
#[crate::probe::hit]
pub fn send_voicemail(world: &mut World, rpc: &Rpc) -> Result<(), RpcError> {
    let mut r = rpc.read();
    r.game_bytes(rsf_net::BYTES_MAX).or_kick(rpc)?;
    r.i32().or_kick(rpc)?;
    phone(world, rpc);
    Ok(())
}

/// port: PhoneController.ServerPlayVoicemail — needs a cassette: nothing.
#[crate::probe::hit]
pub fn play_voicemail(_world: &mut World, _rpc: &Rpc) -> Result<(), RpcError> {
    Ok(())
}

/// port: PhoneController.ServerStopVoicemail
#[crate::probe::hit]
pub fn stop_voicemail(world: &mut World, rpc: &Rpc) -> Result<(), RpcError> {
    ctx::rpc_group(world, rpc.target, "ClientToggleVoicemail", Args::new().i32(0).i32(0));
    Ok(())
}

/// port: PhoneController.ServerDeleteVoicemail — without a `savedVoicemail` list (every phone
/// but a saved telephone) vanilla throws: the caller is kicked.
#[crate::probe::hit]
pub fn delete_voicemail(world: &mut World, rpc: &Rpc) -> Result<(), RpcError> {
    rpc.read().u32().or_kick(rpc)?;
    match phone(world, rpc) {
        Some(p) if p.voicemail_list => Ok(()),
        _ => Err(rpc.err()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A fresh phone (no list) kicks like vanilla's NRE; an empty list does not.
    #[test]
    fn remove_saved_number_kicks_without_a_list() {
        let mut world = World::new();
        let player = world.spawn_empty().id();
        let target = world.spawn(Phone { current_player: Some(player), ..Default::default() }).id();
        let args = 3u32.to_le_bytes();
        let rpc = Rpc { player, target, key: "Telephone.Server_RemoveSavedNumber", args: &args };
        assert!(matches!(remove_saved_number(&mut world, &rpc), Err(RpcError::InHandler("Server_RemoveSavedNumber"))));
        world.get_mut::<Phone>(target).unwrap().saved_numbers = Some(Vec::new());
        assert!(remove_saved_number(&mut world, &rpc).is_ok());
    }
}
