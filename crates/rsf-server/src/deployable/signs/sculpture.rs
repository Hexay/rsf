//! Sculptures (`BaseSculpture`): the lock, and what a sent sculpt is refused for.

use bevy_ecs::prelude::*;
use rsf_proto::Limits;
use rsf_proto::generated::protobuf::Sculpt;

use super::access::{self, can_interact};
use crate::base::flags::LOCKED;
use crate::deployable::ctx::{self, Rpc};
use crate::entity::rpc_server::RpcError;

const MAX_MESSAGE: usize = 2_000_000;
/// The type byte, entity and name id before an RPC's arguments: `NetRead.Length` counts them.
const RPC_HEAD: usize = 13;
/// `SculptFormat._decompressArr`
const DECODED_MAX: usize = 81_920;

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

/// port: BaseSculpture.SV_SendSculptureUpdate — a block vanilla's LZ4 or protobuf decoder throws on kicks.
// TODO(exact): the voxels (`SDFSet`, `MarkServerSculptureDirty`): the stored sculpt, its crc and the collider.
#[crate::probe::hit]
pub fn send_sculpture_update(world: &mut World, rpc: &Rpc) -> Result<(), RpcError> {
    if rpc.args.len() + RPC_HEAD > MAX_MESSAGE || !can_update_sculpture(world, rpc.player, rpc.target, false) {
        return Ok(());
    }
    let Some((size, rest)) = rpc.args.split_first_chunk::<4>() else { return Err(rpc.err()) };
    let size = u32::from_le_bytes(*size) as usize;
    if size == 0 {
        return Ok(());
    }
    let Some(block) = rest.get(..size) else { return Ok(()) };
    let sculpt = lz4_decode(block, DECODED_MAX).ok_or_else(|| rpc.err())?;
    rsf_net::NetReader::new(&sculpt).proto::<Sculpt>(Limits::rpc()).map_err(|_| rpc.err())?;
    Ok(())
}

/// lz4net's `LZ4Codec.Decode` with an unknown output length (LZ4pn `LZ4_uncompress_unknownOutputSize_64`),
/// `None` where it throws. Not today's LZ4: a block must end in literals, its last 8 bytes and the
/// output's last 12 hold no other sequence start, and a zero offset passes.
// TODO(exact): a zero offset copies what the last decode left in `_decompressArr`; zeros here.
fn lz4_decode(src: &[u8], max: usize) -> Option<Vec<u8>> {
    let mut out: Vec<u8> = Vec::new();
    let mut at = 0;
    if src.is_empty() {
        return Some(out);
    }
    loop {
        let token = usize::from(*src.get(at)?);
        at += 1;
        let mut literals = token >> 4;
        if literals == 15 {
            literals += run_length(src, &mut at, src.len());
        }
        let end = out.len() + literals;
        if end + 12 > max || at + literals + 8 > src.len() {
            if end > max || at + literals != src.len() {
                return None;
            }
            out.extend_from_slice(&src[at..]);
            return Some(out);
        }
        out.extend_from_slice(&src[at..at + literals]);
        at += literals;
        let offset = usize::from(u16::from_le_bytes([src[at], src[at + 1]]));
        at += 2;
        let from = out.len().checked_sub(offset)?;
        let mut length = token & 15;
        if length == 15 {
            length += run_length(src, &mut at, src.len() - 6);
        }
        let end = out.len() + length + 4;
        if end + 5 > max {
            return None;
        }
        for i in from..from + length + 4 {
            out.push(out.get(i).copied().unwrap_or(0));
        }
    }
}

/// The bytes added to a length of 15, read below `end`: 255s and the first other one.
fn run_length(src: &[u8], at: &mut usize, end: usize) -> usize {
    let mut sum = 0;
    while *at < end {
        let b = src[*at];
        *at += 1;
        sum += usize::from(b);
        if b != 255 {
            break;
        }
    }
    sum
}
