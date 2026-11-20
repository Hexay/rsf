//! The locks' parts of `Save`: CodeLock's `codeLock`, KeyLock's `keyLock` and owner info.

use bevy_ecs::prelude::*;
use rsf_proto::generated::protobuf::{CodeLock as ProtoCodeLock, CodeLockPrivate, Entity as ProtoEntity, KeyLock as ProtoKeyLock, OwnerInfo};

use super::code_lock::Code;
use super::key_lock::Key;
use super::lock::{Kind, LockState};
use crate::entity::save::SaveInfo;

/// port: CodeLock.Save — `hasCode`, `hasGuestCode`, the viewer's `hasAuth`/`hasGuestAuth`; on
/// disk the codes and lists (`pv`) instead of the viewer's.
#[crate::probe::hit]
pub fn code_lock(world: &World, l: Entity, info: SaveInfo, msg: &mut ProtoEntity) {
    let Some(Kind::Code(c)) = world.get::<LockState>(l).map(|s| &s.kind) else { return };
    let uid = if info.for_disk { None } else { Some(super::viewer_userid(world, info.for_connection)) };
    msg.code_lock = Some(Box::new(ProtoCodeLock {
        has_code: !c.code.is_empty(),
        has_guest_code: !c.guest_code.is_empty(),
        has_auth: uid.is_some_and(|u| c.whitelist.contains(&u)),
        has_guest_auth: uid.is_some_and(|u| c.guests.contains(&u)),
        pv: info.for_disk.then(|| {
            Box::new(CodeLockPrivate {
                code: Some(c.code.clone()),
                users: c.whitelist.clone(),
                guest_code: Some(c.guest_code.clone()),
                guest_users: c.guests.clone(),
            })
        }),
    }));
}

/// port: CodeLock.Load (and BaseEntity.Load's `ownerInfo`, skin) — a restored
/// lock's state from its record: the codes and lists (`pv`), or the key code.
/// port: KeyLock.Load
#[crate::probe::hit]
pub fn load(rec: &ProtoEntity, key: bool) -> LockState {
    let kind = if key {
        Kind::Key(Key { key_code: rec.key_lock.as_ref().map_or(0, |k| k.code), first_key_created: false })
    } else {
        let mut c = Code::default();
        if let Some(cl) = rec.code_lock.as_deref() {
            c.has_code = cl.has_code;
            c.has_guest_code = cl.has_guest_code;
            if let Some(pv) = cl.pv.as_deref() {
                c.code = pv.code.clone().unwrap_or_default();
                c.whitelist = pv.users.clone();
                c.guest_code = pv.guest_code.clone().unwrap_or_default();
                c.guests = pv.guest_users.clone();
            }
        }
        Kind::Code(Box::new(c))
    };
    LockState {
        owner: rec.owner_info.as_ref().map_or(0, |o| o.steamid),
        skin: rec.base_entity.as_ref().map_or(0, |b| b.skinid),
        kind,
    }
}

/// port: KeyLock.Save — `keyLock.code` on disk (its `ownerInfo` there: `persist::disk`).
/// port: BaseEntity.Save's `ownerInfo` (`KeyLock.ShouldNetworkOwnerInfo`): the viewer's own id
/// when it is the owner, else 0.
#[crate::probe::hit]
pub fn key_lock(world: &World, l: Entity, info: SaveInfo, msg: &mut ProtoEntity) {
    let Some(s) = world.get::<LockState>(l) else { return };
    let Kind::Key(k) = &s.kind else { return };
    if info.for_disk {
        msg.key_lock = Some(Box::new(ProtoKeyLock { code: k.key_code }));
        return;
    }
    let uid = super::viewer_userid(world, info.for_connection);
    msg.owner_info = Some(Box::new(OwnerInfo { steamid: if s.owner == uid { uid } else { 0 } }));
}
