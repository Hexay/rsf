//! Who may edit: the `CanUpdateSign` family of checks, `OwnerID`, and the image validators the
//! update RPCs run before storing (no FileStorage here: a valid image only changes the reply).

use bevy_ecs::prelude::*;

use crate::building::Placed;
use crate::entity::player::{Player, flags as pflags};

/// `OwnerID` of an entity that is no placed construction.
#[derive(Component, Debug, Clone, Copy, Default)]
pub struct OwnerId(pub u64);

pub fn owner(world: &World, e: Entity) -> u64 {
    world
        .get::<Placed>(e)
        .map(|p| p.owner)
        .or_else(|| world.get::<OwnerId>(e).map(|o| o.0))
        .unwrap_or(0)
}

pub fn set_owner(world: &mut World, e: Entity, id: u64) {
    if let Some(mut p) = world.get_mut::<Placed>(e) {
        p.owner = id;
    } else {
        world.entity_mut(e).insert(OwnerId(id));
    }
}

/// port: Signage.LockSign(BasePlayer)
#[crate::probe::hit]
pub fn lock_for(world: &mut World, sign: Entity, user: u64) {
    super::super::ctx::set_local(world, sign, crate::base::flags::LOCKED, true);
    set_owner(world, sign, user);
    super::super::ctx::update(world, sign);
}

pub fn is_admin(world: &World, player: Entity) -> bool {
    world.get::<Player>(player).is_some_and(|p| p.has(pflags::IS_ADMIN) || p.has(pflags::IS_DEVELOPER))
}

/// `BasePlayer.CanInteract()` (not while crawling).
pub fn can_interact(world: &World, player: Entity) -> bool {
    crate::base::door::can_interact(world, player, false)
}

pub fn can_build(world: &World, player: Entity) -> bool {
    crate::privilege::lookup::can_build(world, player)
}

fn locked(world: &World, e: Entity) -> bool {
    super::super::ctx::has(world, e, crate::base::flags::LOCKED)
}

/// `Signage.AdminsCanAlwaysUpdateSigns` (a replicated convar ours does not expose).
const ADMINS_CAN_ALWAYS_UPDATE_SIGNS: bool = true;

/// port: Signage.CanUpdateSign — also CarvablePumpkin/PhotoFrame.CanUpdateSign through
/// `rsf_deploy::signs` (rentable shop parents not linked: none), and for the rest of the family
/// OrnateFrame.CanUpdateFrame, PartyBalloon.CanUpdateBalloon, WantedPoster.CanUpdateSign.
#[crate::probe::hit]
pub fn can_update(world: &World, player: Entity, e: Entity) -> bool {
    if let Some(s) = super::state::current(world, e) {
        let p = super::state::player(world, player);
        return rsf_deploy::signs::can_update_sign(&mut super::state::WorldEnv(world), &s, &p, ADMINS_CAN_ALWAYS_UPDATE_SIGNS);
    }
    if is_admin(world, player) {
        return true;
    }
    if !can_build(world, player) {
        return false;
    }
    if locked(world, e) {
        return world.get::<Player>(player).map_or(0, |p| p.userid) == owner(world, e);
    }
    true
}

/// `can_update` behind Oxide's CanUpdateSign (Signage, PhotoFrame, CarvablePumpkin): a plugin's
/// `bool` is the answer.
pub fn can_update_hooked(world: &mut World, player: Entity, e: Entity) -> bool {
    crate::plugins::interact_hooks::answer(world, rsf_plugins::Hook::CanUpdateSign, player, e)
        .unwrap_or_else(|| can_update(world, player, e))
}

/// port: Signage.CanUnlockSign — also CarvablePumpkin/PhotoFrame.CanUnlockSign
/// (`rsf_deploy::signs`); PartyBalloon's: locked and `CanUpdateBalloon`.
#[crate::probe::hit]
pub fn can_unlock(world: &World, player: Entity, e: Entity) -> bool {
    if let Some(s) = super::state::current(world, e) {
        let p = super::state::player(world, player);
        return rsf_deploy::signs::can_unlock_sign(&mut super::state::WorldEnv(world), &s, &p, ADMINS_CAN_ALWAYS_UPDATE_SIGNS);
    }
    locked(world, e) && can_update(world, player, e)
}

/// port: Signage.CanLockSign — also CarvablePumpkin/PhotoFrame.CanLockSign (`rsf_deploy::signs`;
/// vanilla's RPCs check `CanUpdateSign`, this is for the scenario and plugins).
#[crate::probe::hit]
pub fn can_lock(world: &World, player: Entity, e: Entity) -> Option<bool> {
    let s = super::state::current(world, e)?;
    let p = super::state::player(world, player);
    Some(rsf_deploy::signs::can_lock_sign(&mut super::state::WorldEnv(world), &s, &p, ADMINS_CAN_ALWAYS_UPDATE_SIGNS))
}

/// port: ImageProcessing.IsValidPNG(byte[],int,int)
#[crate::probe::hit]
pub fn is_valid_png(data: &[u8], max_w: i32, max_h: i32) -> bool {
    const SIG: [u8; 8] = [137, 80, 78, 71, 13, 10, 26, 10];
    const IHDR: [u8; 8] = [0, 0, 0, 13, 73, 72, 68, 82];
    if data.len() < 29 || data.len() as i64 > 29 + i64::from(max_w) * i64::from(max_h) * 4 {
        return false;
    }
    if data[..8] != SIG || data[8..16] != IHDR {
        return false;
    }
    let w = i32::from_be_bytes([data[16], data[17], data[18], data[19]]);
    let h = i32::from_be_bytes([data[20], data[21], data[22], data[23]]);
    (1..=max_w).contains(&w)
        && (1..=max_h).contains(&h)
        && matches!(data[24], 8 | 16)
        && matches!(data[25], 2 | 6)
        && data[26..29] == [0, 0, 0]
}

/// port: ImageProcessing.IsValidJPG(byte[],int,int,bool) — the JFIF header checks only; the segment walk and
/// baseline structure check are not ported (a header-valid image is taken).
#[crate::probe::hit]
pub fn is_valid_jpg_header(data: &[u8], max_w: i32, max_h: i32) -> bool {
    if data.len() < 30 || max_w < 1 || max_h < 1 || data.len() as i64 > 30 + i64::from(max_w) * i64::from(max_h) {
        return false;
    }
    data[..4] == [0xFF, 0xD8, 0xFF, 0xE0]
        && data[6..11] == [74, 70, 73, 70, 0]
        && data[13] == 0
        && data[14] == data[16]
        && data[15] == data[17]
}
