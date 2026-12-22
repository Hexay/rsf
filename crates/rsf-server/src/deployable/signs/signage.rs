//! Lockable editable surfaces: signs (and neon signs, spinner wheels, pumpkins), photo and ornate
//! frames, party balloons, wanted posters, sculptures. Uploads get FileStorage's CRC
//! (`rsf_deploy::file_storage`); the files themselves are not kept.

use bevy_ecs::prelude::*;
use rsf_net::NetReader;

use rsf_deploy::{file_storage, signs};

use super::access::{self, can_interact, can_update, can_update_hooked};
use super::{fields, state, sync};
use crate::base::flags::{LOCKED, RESERVED1};
use crate::deployable::ctx::{self, ReadOr, Rpc};
use crate::entity::rpc_server::RpcError;

/// `NetRead.BytesWithSize()`.
pub fn bytes_or_null(r: &mut NetReader, rpc: &Rpc) -> Result<Option<Vec<u8>>, RpcError> {
    Ok(r.game_bytes(rsf_net::BYTES_MAX).or_kick(rpc)?.map(<[u8]>::to_vec))
}

/// `NetRead.Color()`.
fn read_color(r: &mut NetReader, rpc: &Rpc) -> Result<[f32; 4], RpcError> {
    Ok([r.f32().or_kick(rpc)?, r.f32().or_kick(rpc)?, r.f32().or_kick(rpc)?, r.f32().or_kick(rpc)?])
}

/// port: Signage.LockSign(RPCMessage) — also PhotoFrame.LockSign and PartyBalloon.LockBalloon: `Locked`
/// (local), an update, `OwnerID` = the locker.
#[crate::probe::hit]
pub fn lock_sign(world: &mut World, rpc: &Rpc) -> Result<(), RpcError> {
    if !can_interact(world, rpc.player) || !can_update_hooked(world, rpc.player, rpc.target) {
        rpc.reject("CanUpdateSign");
        return Ok(());
    }
    ctx::set_local(world, rpc.target, LOCKED, true);
    ctx::update(world, rpc.target);
    let id = ctx::userid(world, rpc.player);
    access::set_owner(world, rpc.target, id);
    Ok(())
}

/// port: Signage.UnLockSign — also PhotoFrame.UnLockSign and PartyBalloon.UnLockBalloon.
#[crate::probe::hit]
pub fn unlock_sign(world: &mut World, rpc: &Rpc) -> Result<(), RpcError> {
    if !can_interact(world, rpc.player) || !access::can_unlock(world, rpc.player, rpc.target) {
        rpc.reject("CanUnlockSign");
        return Ok(());
    }
    ctx::set_local(world, rpc.target, LOCKED, false);
    ctx::update(world, rpc.target);
    Ok(())
}

/// port: Signage.UpdateSign — frame index within `paintableSources`, a PNG within the prefab's
/// limits (or none: the frame is cleared), `LogEdit`, then an update. The admin-only "from file"
/// bit is honoured; the slot takes the upload's FileStorage CRC (0 when cleared).
#[crate::probe::hit]
pub fn update_sign(world: &mut World, rpc: &Rpc) -> Result<(), RpcError> {
    if !can_update_hooked(world, rpc.player, rpc.target) {
        rpc.reject("CanUpdateSign");
        return Ok(());
    }
    let mut r = rpc.read();
    let frame = r.i32().or_kick(rpc)?;
    if frame < 0 || frame as usize >= fields::paintable_sources(world, rpc.target) {
        rpc.reject("frame out of range");
        return Ok(());
    }
    let image = bytes_or_null(&mut r, rpc)?;
    if r.remaining() > 0 && r.bool().or_kick(rpc)? && !crate::entity::player_flags::is_admin(world, rpc.player) {
        return Ok(());
    }
    if let Some(png) = &image {
        let w = fields::i32_or(world, rpc.target, "overrideMaxImageWidth", 0);
        let h = fields::i32_or(world, rpc.target, "overrideMaxImageHeight", 0);
        let (w, h) = (if w > 0 { w } else { 1024 }, if h > 0 { h } else { 1024 });
        if !access::is_valid_png(png, w, h) {
            rpc.reject("IsValidPNG");
            return Ok(());
        }
    }
    let crc = image.as_deref().map_or(0, |png| file_storage::crc(png, file_storage::Kind::Png));
    log_edit(world, rpc, |env, s, p| signs::update_slot(env, s, frame as usize, Some(crc), p.id, p.userid));
    ctx::update(world, rpc.target);
    crate::plugins::interact_hooks::sign_updated(world, rpc.target, rpc.player, Some(frame));
    Ok(())
}

/// The family's edit with the RPC's player.
fn log_edit(world: &mut World, rpc: &Rpc, f: impl FnOnce(&mut dyn rsf_deploy::env::Env, &mut signs::Sign, signs::Player)) {
    let p = state::player(world, rpc.player);
    state::edit(world, rpc.target, |env, s| f(env, s, p));
}

/// port: PhotoFrame.UpdateSign — a valid 1024² PNG replaces the overlay (its FileStorage CRC),
/// `LogEdit`, then an update.
#[crate::probe::hit]
pub fn photo_frame_update_sign(world: &mut World, rpc: &Rpc) -> Result<(), RpcError> {
    if !can_update_hooked(world, rpc.player, rpc.target) {
        rpc.reject("CanUpdateSign");
        return Ok(());
    }
    let image = bytes_or_null(&mut rpc.read(), rpc)?;
    if let Some(png) = image.filter(|png| access::is_valid_png(png, 1024, 1024)) {
        let crc = file_storage::crc(&png, file_storage::Kind::Png);
        log_edit(world, rpc, |env, s, p| {
            s.overlay_crc = crc;
            signs::log_edit(env, s, p.id, p.userid)
        });
        ctx::update(world, rpc.target);
        crate::plugins::interact_hooks::sign_updated(world, rpc.target, rpc.player, None);
    }
    Ok(())
}

/// port: NeonSign.SetAnimationSpeed — clamped to 0.5..5 s, the frame loop restarted while
/// animating (`rsf_io::neon`), then an update.
#[crate::probe::hit]
pub fn neon_set_animation_speed(world: &mut World, rpc: &Rpc) -> Result<(), RpcError> {
    let speed = rpc.read().f32().or_kick(rpc)?;
    let mut set = None;
    state::edit(world, rpc.target, |_, s| {
        if let Some(n) = s.neon.as_mut()
            && signs::set_animation_speed(n, speed)
        {
            set = Some(n.animation_speed);
        }
    });
    if let Some(speed) = set {
        crate::io::neon::set_animation_speed(world, rpc.target, speed);
        ctx::update(world, rpc.target);
    }
    Ok(())
}

/// port: NeonSign.UpdateNeonColors — a frame within `paintableSources`, four clamped colours into
/// its lights, an update.
#[crate::probe::hit]
pub fn neon_update_colors(world: &mut World, rpc: &Rpc) -> Result<(), RpcError> {
    if !can_update_hooked(world, rpc.player, rpc.target) {
        rpc.reject("CanUpdateSign");
        return Ok(());
    }
    let mut r = rpc.read();
    let frame = r.i32().or_kick(rpc)?;
    let frames = fields::paintable_sources(world, rpc.target);
    if frame < 0 || frame as usize >= frames {
        return Ok(());
    }
    let mut c = [[0.0; 4]; 4];
    for x in &mut c {
        *x = signs::clamp_color(read_color(&mut r, rpc)?);
    }
    state::edit(world, rpc.target, |_, s| {
        if let Some(l) = s.neon.as_mut().and_then(|n| signs::ensure_lights(n, frames).get_mut(frame as usize)) {
            *l = signs::Lights { top_left: c[0], top_right: c[1], bottom_left: c[2], bottom_right: c[3] };
        }
    });
    ctx::update(world, rpc.target);
    Ok(())
}

/// port: OrnateFrame.RPC_ConfigureFrame — text and colour go out as sync vars, not an update.
#[crate::probe::hit]
pub fn configure_frame(world: &mut World, rpc: &Rpc) -> Result<(), RpcError> {
    let mut r = rpc.read();
    let text = r.game_string(256).or_kick(rpc)?;
    let colour = read_color(&mut r, rpc)?;
    sync::edit(world, rpc.target, |env, s| {
        signs::ornate_set_frame_text(env, s, Some(text));
        signs::ornate_set_text_colour(env, s, colour);
    });
    Ok(())
}

/// port: ShutterFrame.RPC_ToggleShutter — a sync var, not an update.
#[crate::probe::hit]
pub fn toggle_shutter(world: &mut World, rpc: &Rpc) -> Result<(), RpcError> {
    sync::edit(world, rpc.target, signs::toggle_shutter);
    Ok(())
}

/// port: PartyBalloon.RPC_ConfigureBalloon — text and two colours, as sync vars.
#[crate::probe::hit]
pub fn configure_balloon(_world: &mut World, rpc: &Rpc) -> Result<(), RpcError> {
    let mut r = rpc.read();
    r.game_string(256).or_kick(rpc)?;
    read_color(&mut r, rpc)?;
    read_color(&mut r, rpc)?;
    Ok(())
}

/// port: WantedPoster.UpdatePoster — target id and name, `Reserved1` (local), the JPG (or none),
/// then an update.
#[crate::probe::hit]
pub fn update_poster(world: &mut World, rpc: &Rpc) -> Result<(), RpcError> {
    if !can_update(world, rpc.player, rpc.target) {
        return Ok(());
    }
    let mut r = rpc.read();
    let id = r.u64().or_kick(rpc)?;
    let name = r.game_string(256).or_kick(rpc)?.to_owned();
    let image = bytes_or_null(&mut r, rpc)?;
    poster(world, rpc.target, |p| (p.player_id, p.player_name) = (id, Some(name)));
    ctx::set_local(world, rpc.target, RESERVED1, true);
    let mut crc = 0;
    if let Some(jpg) = image {
        let size = fields::field(world, rpc.target, "TextureSize");
        let dim = |k: &str| size.as_ref().and_then(|s| s[k].as_i64()).unwrap_or(0) as i32;
        if !access::is_valid_jpg_header(&jpg, dim("x"), dim("y")) {
            rpc.reject("IsValidJPG");
            return Ok(());
        }
        crc = file_storage::crc(&jpg, file_storage::Kind::Jpg);
    }
    poster(world, rpc.target, |p| p.image_crc = crc);
    ctx::update(world, rpc.target);
    Ok(())
}

/// `WantedPoster`'s fields, kept in its record's `wantedPoster` (`entity::class_saves`).
fn poster(world: &mut World, e: Entity, set: impl FnOnce(&mut rsf_proto::generated::protobuf::WantedPoster)) {
    if let Some(mut r) = world.get_mut::<crate::entity::saved::Restored>(e) {
        set(r.0.wanted_poster.get_or_insert_with(Default::default));
    }
}

fn poster_of(w: &World, e: Entity) -> Option<rsf_proto::generated::protobuf::WantedPoster> {
    ctx::is(w, e, "WantedPoster").then(|| w.get::<crate::entity::saved::Restored>(e).and_then(|r| r.0.wanted_poster.as_deref().cloned()).unwrap_or_default())
}

macro_rules! poster_field {
    ($path:literal, $f:ident, $ty:ty, |$x:ident| $v:expr) => {
        crate::probe::inventory::submit! {
            crate::watch::Field {
                path: $path,
                read: |w, e| poster_of(w, e).map(|p| { let $x = p.$f; $v }),
                set: Some(|w, e, v| {
                    let new = <$ty as crate::vector::FromValue>::from_value(v).ok_or_else(|| format!("can't decode {v}"))?;
                    poster(w, e, |p| p.$f = new);
                    Ok(())
                }),
            }
        }
    };
}

poster_field!("playerId", player_id, u64, |x| crate::probe::V::Id(x));
poster_field!("playerName", player_name, Option<String>, |x| x.map_or(crate::probe::V::Null, crate::probe::V::Str));
poster_field!("imageCrc", image_crc, u32, |x| crate::probe::V::Int(x.into()));

/// port: WantedPoster.ClearPlayer
#[crate::probe::hit]
pub fn clear_poster(world: &mut World, rpc: &Rpc) -> Result<(), RpcError> {
    if can_update(world, rpc.player, rpc.target) {
        poster(world, rpc.target, |p| *p = rsf_proto::generated::protobuf::WantedPoster { player_name: Some(String::new()), ..Default::default() });
        ctx::set_local(world, rpc.target, RESERVED1, false);
        ctx::update(world, rpc.target);
    }
    Ok(())
}

/// `CanUpdateSculpture`: never while locked unless unlocking; admins; else `CanBuild`.
fn can_update_sculpture(world: &World, player: Entity, e: Entity, ignore_lock: bool) -> bool {
    if !ignore_lock && ctx::has(world, e, LOCKED) {
        return false;
    }
    access::is_admin(world, player) || access::can_build(world, player)
}

fn set_sculpture_lock(world: &mut World, rpc: &Rpc, lock: bool) {
    if !can_interact(world, rpc.player) || !can_update_sculpture(world, rpc.player, rpc.target, !lock) {
        rpc.reject("CanUpdateSculpture");
        return;
    }
    if ctx::set_local(world, rpc.target, LOCKED, lock) {
        let flags = ctx::flags(world, rpc.target);
        crate::guns::broadcast::send_flags(world, rpc.target, flags);
    }
}

/// port: BaseSculpture.SV_LockSculpture — `SendNetworkUpdate_Flags`.
#[crate::probe::hit]
pub fn lock_sculpture(world: &mut World, rpc: &Rpc) -> Result<(), RpcError> {
    set_sculpture_lock(world, rpc, true);
    Ok(())
}

/// port: BaseSculpture.SV_UnlockSculpture
#[crate::probe::hit]
pub fn unlock_sculpture(world: &mut World, rpc: &Rpc) -> Result<(), RpcError> {
    set_sculpture_lock(world, rpc, false);
    Ok(())
}

/// port: BaseSculpture.SV_SendSculptureUpdate — the voxel data goes to FileStorage only (the
/// collider and marching-cubes refresh are not simulated): no reply, no update.
#[crate::probe::hit]
pub fn send_sculpture_update(_world: &mut World, _rpc: &Rpc) -> Result<(), RpcError> {
    Ok(())
}
